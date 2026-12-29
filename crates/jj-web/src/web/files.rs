//! The Files tab API of the Svelte Web UI: lists recorded media, runs Fixup, deletes files and resolves a file id back to its path.

use super::server::{bad, ActionError, Ctx};
use super::state::Shared;
use crate::filemgr::jobs::{self, FixupSpec, Outcome, Token};
use crate::filemgr::ops::{self, DeleteMode};
use crate::filemgr::player::Kind;
use crate::filemgr::{file_name, owners, scan};
use crate::policy::PolicyCommand;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a finished Fixup stays in the list of jobs.
const KEEP_FINISHED: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Running,
    Done,
    Cancelled,
    Failed,
}

/// One Fixup started from the web page.
struct Job {
    name: String,
    phase: Phase,
    message: String,
    since: Instant,
    token: Arc<Token>,
}

/// The web Fixup jobs, keyed by file id.
#[derive(Default, Clone)]
pub(super) struct Jobs(Arc<Mutex<HashMap<String, Job>>>);

impl Jobs {
    fn map(&self) -> MutexGuard<'_, HashMap<String, Job>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Hex-encodes the bytes of `text` so it is safe in a URL.
fn hex(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

/// Reverses `hex`; `None` for anything that is not valid hex text.
fn unhex(id: &str) -> Option<String> {
    if id.is_empty() || id.len() % 2 != 0 {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..id.len()).step_by(2).map(|i| id.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok())).collect();
    String::from_utf8(bytes?).ok()
}

/// The opaque id of a file: its folder index and relative path.
fn make_id(root: usize, rel: &Path) -> String {
    let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    hex(&format!("{root}:{}", parts.join("/")))
}

/// Every video and audio file in the output folders with its site and streamer, leaving out post files.
pub fn list_json(shared: &Shared) -> Value {
    let (roots, known, hidden) = {
        let snap = shared.lock();
        (snap.files_roots.clone(), snap.files_known.clone(), crate::posts::post_files(&snap.posts.posts))
    };
    let stored = owners::snapshot();
    let (running, job_rows) = {
        let mut map = shared.jobs.map();
        map.retain(|_, j| j.phase == Phase::Running || j.since.elapsed() < KEEP_FINISHED);
        let running: Vec<String> = map.iter().filter(|(_, j)| j.phase == Phase::Running).map(|(id, _)| id.clone()).collect();
        let mut rows: Vec<(Instant, Value)> = map
            .values()
            .map(|j| {
                let state = match j.phase {
                    Phase::Running => "running",
                    Phase::Done => "done",
                    Phase::Cancelled => "cancelled",
                    Phase::Failed => "failed",
                };
                (j.since, json!({ "name": j.name, "state": state, "message": j.message }))
            })
            .collect();
        rows.sort_by_key(|(at, _)| *at);
        (running, rows.into_iter().map(|(_, v)| v).collect::<Vec<_>>())
    };
    let files: Vec<Value> = scan::scan(&roots, None)
        .files
        .into_iter()
        .filter(|f| Kind::of(&f.path) == Some(Kind::Video) && !hidden.hides(&f.path))
        .filter_map(|f| {
            let idx = roots.iter().position(|r| r.dir == f.root)?;
            let rel = f.path.strip_prefix(&f.root).ok()?;
            let who = owners::resolve(&f.path, &f.root, &stored, &known);
            let id = make_id(idx, rel);
            Some(json!({
                "fixing": running.contains(&id),
                "id": id,
                "name": file_name(&f.path).to_string(),
                "size": f.size,
                "mtime": f.mtime,
                "site": who.site,
                "streamer": who.streamer,
            }))
        })
        .collect();
    json!({ "ok": true, "files": files, "jobs": job_rows })
}

/// The media file an id names, only when it is a video or audio file inside an output folder.
pub fn resolve(shared: &Shared, id: &str) -> Option<PathBuf> {
    let text = unhex(id)?;
    let (idx, rel) = text.split_once(':')?;
    let root = shared.lock().files_roots.get(idx.parse::<usize>().ok()?)?.dir.clone();
    let mut path = root.clone();
    for part in rel.split('/') {
        let mut comps = Path::new(part).components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(_)), None) => path.push(part),
            _ => return None,
        }
    }
    let canon = path.canonicalize().ok()?;
    let canon_root = root.canonicalize().ok()?;
    (canon.starts_with(&canon_root) && canon.is_file() && Kind::of(&canon) == Some(Kind::Video)).then_some(canon)
}

/// Runs a Files action from the Svelte GUI: `fixup`, `cancel` or `delete`.
pub(super) fn files_action(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    match payload.get("action").and_then(Value::as_str) {
        Some("fixup") => start_fixup(ctx, payload, ip),
        Some("cancel") => cancel_fixup(ctx, ip),
        Some("delete") => delete_file(ctx, payload, ip),
        _ => Err(bad(400, "unknown files action")),
    }
}

/// Sends the file the payload names to the recycle bin.
fn delete_file(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    let id = payload.get("id").and_then(Value::as_str).ok_or_else(|| bad(400, "missing file"))?;
    let path = resolve(&ctx.shared, id).ok_or_else(|| bad(404, "file not found"))?;
    if ctx.shared.jobs.map().get(id).is_some_and(|j| j.phase == Phase::Running) {
        return Err(bad(409, "That file has a Fixup running - cancel it first"));
    }
    let claims = ctx.client.file_claims();
    let Some(_claim) = claims.claim(&[&path]) else { return Err(bad(409, "That file has a job running - wait for it or cancel it first")) };
    let name = file_name(&path).into_owned();
    ops::delete(&path, DeleteMode::Trash).map_err(|e| bad(500, format!("Delete failed: {e}")))?;
    let message = format!("Moved to recycle bin: {name}");
    ctx.client.send(PolicyCommand::WebLog(format!("[WebUI {ip}] {message}")));
    Ok(message)
}

/// Asks the running Fixup to stop.
fn cancel_fixup(ctx: &Ctx, ip: &str) -> Result<String, ActionError> {
    let (name, token) = {
        let map = ctx.shared.jobs.map();
        let job = map.values().find(|j| j.phase == Phase::Running).ok_or_else(|| bad(404, "no Fixup is running"))?;
        (job.name.clone(), job.token.clone())
    };
    if !token.cancel() {
        let why = if token.is_cancelled() { "Fixup is already being cancelled" } else { "Fixup is finishing and can no longer be cancelled" };
        return Err(bad(409, why));
    }
    let message = format!("Cancelling Fixup: {name}");
    ctx.client.send(PolicyCommand::WebLog(format!("[WebUI {ip}] {message}")));
    Ok(message)
}

/// Starts a Fixup of the file the payload names.
fn start_fixup(ctx: &Ctx, payload: &Value, ip: &str) -> Result<String, ActionError> {
    let id = payload.get("id").and_then(Value::as_str).ok_or_else(|| bad(400, "missing file"))?.to_string();
    let path = resolve(&ctx.shared, &id).ok_or_else(|| bad(404, "file not found"))?;
    let name = file_name(&path).into_owned();
    let token = Arc::new(Token::default());
    let claim = ctx.client.file_claims().claim(&[&path]).ok_or_else(|| bad(409, "That file already has a job running"))?;
    {
        let mut map = ctx.shared.jobs.map();
        if map.values().any(|j| j.phase == Phase::Running) {
            return Err(bad(409, "A Fixup is already running - please wait"));
        }
        map.insert(id.clone(), Job { name: name.clone(), phase: Phase::Running, message: String::new(), since: Instant::now(), token: token.clone() });
    }
    let spec = FixupSpec { path, delete_original: true, convert_mp4: true };
    let client = ctx.client.clone();
    let fixups = ctx.shared.jobs.clone();
    let (job_id, tag) = (id.clone(), format!("[WebUI {ip}]"));
    let spawned = std::thread::Builder::new().name("web-fixup".into()).spawn(move || {
        let outcome = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(rt) => rt.block_on(jobs::fixup(spec, token)),
            Err(e) => Outcome::Failed(format!("Fixup failed: {e}")),
        };
        drop(claim);
        let (phase, message) = match outcome {
            Outcome::Done(m) => (Phase::Done, m),
            Outcome::Cancelled(m) => (Phase::Cancelled, m),
            Outcome::Failed(m) => (Phase::Failed, m),
        };
        if let Some(job) = fixups.map().get_mut(&job_id) {
            job.phase = phase;
            job.message = message.clone();
            job.since = Instant::now();
        }
        client.send(PolicyCommand::WebLog(format!("{tag} {message}")));
    });
    if spawned.is_err() {
        ctx.shared.jobs.map().remove(&id);
        return Err(bad(500, "could not start Fixup"));
    }
    let message = format!("Fixup started: {name}");
    ctx.client.send(PolicyCommand::WebLog(format!("[WebUI {ip}] {message}")));
    Ok(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips() {
        assert_eq!(unhex(&hex("0:a b/ü.ts")).as_deref(), Some("0:a b/ü.ts"));
        assert_eq!(unhex("zz"), None);
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex(""), None);
    }

    #[test]
    fn id_names_folder_and_relative_path() {
        assert_eq!(unhex(&make_id(2, Path::new("site").join("a.ts").as_path())).as_deref(), Some("2:site/a.ts"));
    }
}
