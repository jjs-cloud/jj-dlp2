//! Gets the high-quality file of a TikTok video from tikwm.com.

use super::model::DEFAULT_TIKWM_CHECKS;
use serde_json::Value;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

const SUBMIT_URL: &str = "https://tikwm.com/api/video/task/submit";
const RESULT_URL: &str = "https://tikwm.com/api/video/task/result";
const ORIGIN: &str = "https://tikwm.com";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:153.0) Gecko/20100101 Firefox/153.0";
/// Longest check time that can be set, in seconds.
pub const MAX_CHECK_SECS: u64 = 600;
/// Most check times that can be set.
const MAX_CHECKS: usize = 10;
/// Longest gap between two requests that can be set, in seconds.
pub const MAX_GAP_SECS: u64 = 600;

/// When the last request to tikwm ended; the lock also lets one request run at a time.
static GATE: Mutex<Option<Instant>> = Mutex::const_new(None);

/// How tikwm's task stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    Pending,
    /// Finished; the link of the video.
    Done(String),
    Failed,
}

/// The check times of `DEFAULT_TIKWM_CHECKS`.
pub fn default_checks() -> Vec<u64> {
    parse_checks(DEFAULT_TIKWM_CHECKS).unwrap_or_else(|_| vec![10, 60])
}

/// The seconds in a comma separated list of check times; blank gives the default. They must increase.
pub fn parse_checks(text: &str) -> Result<Vec<u64>, String> {
    let text = if text.trim().is_empty() { DEFAULT_TIKWM_CHECKS } else { text };
    let mut times: Vec<u64> = Vec::new();
    for part in text.split(',') {
        let part = part.trim();
        let n = part.parse::<u64>().map_err(|_| format!("\"{part}\" is not a whole number of seconds"))?;
        if n == 0 || n > MAX_CHECK_SECS {
            return Err(format!("{n} is not between 1 and {MAX_CHECK_SECS} seconds"));
        }
        if times.last().is_some_and(|last| n <= *last) {
            return Err("the check times must increase".into());
        }
        times.push(n);
    }
    if times.len() > MAX_CHECKS {
        return Err(format!("at most {MAX_CHECKS} check times"));
    }
    Ok(times)
}

fn refusal(body: &Value) -> String {
    match body["msg"].as_str().map(str::trim).filter(|m| !m.is_empty()) {
        Some(msg) => format!("tikwm: {msg}"),
        None => "tikwm refused the request".into(),
    }
}

/// The task id in tikwm's answer to a submit.
pub fn parse_submit(body: &Value) -> Result<String, String> {
    if body["code"].as_i64() != Some(0) {
        return Err(refusal(body));
    }
    match &body["data"]["task_id"] {
        Value::String(s) if !s.is_empty() => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err("tikwm sent no task id".into()),
    }
}

fn absolute(url: &str) -> String {
    if url.starts_with("//") {
        format!("https:{url}")
    } else if url.starts_with('/') {
        format!("{ORIGIN}{url}")
    } else {
        url.to_string()
    }
}

/// How the task stands, from tikwm's answer to a result request.
pub fn parse_result(body: &Value) -> Result<Task, String> {
    if body["code"].as_i64() != Some(0) {
        return Err(refusal(body));
    }
    let data = &body["data"];
    match data["status"].as_i64() {
        Some(2) => match data["detail"]["play_url"].as_str().map(str::trim).filter(|u| !u.is_empty()) {
            Some(url) => Ok(Task::Done(absolute(url))),
            None => Err("tikwm finished without a video link".into()),
        },
        Some(3) => Ok(Task::Failed),
        _ => Ok(Task::Pending),
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(20)).build()
}

/// Runs one request to tikwm, alone and at least `gap` after the previous one.
async fn request<F>(gap: Duration, call: F) -> Result<Value, String>
where
    F: FnOnce() -> Result<Value, String> + Send + 'static,
{
    let mut last = GATE.lock().await;
    if let Some(at) = *last {
        if let Some(wait) = (at + gap).checked_duration_since(Instant::now()) {
            tokio::time::sleep(wait).await;
        }
    }
    let out = tokio::task::spawn_blocking(call).await.unwrap_or_else(|e| Err(e.to_string()));
    *last = Some(Instant::now());
    out
}

async fn submit(id: String, gap: Duration) -> Result<String, String> {
    let body = request(gap, move || {
        let resp = agent()
            .post(SUBMIT_URL)
            .set("User-Agent", USER_AGENT)
            .send_form(&[("web", "1"), ("url", id.as_str())])
            .map_err(|e| format!("could not reach tikwm: {e}"))?;
        resp.into_json::<Value>().map_err(|e| format!("tikwm sent an unreadable answer: {e}"))
    })
    .await?;
    parse_submit(&body)
}

async fn check(task: String, gap: Duration) -> Result<Task, String> {
    let body = request(gap, move || {
        let resp = agent()
            .get(RESULT_URL)
            .query("task_id", &task)
            .set("User-Agent", USER_AGENT)
            .call()
            .map_err(|e| format!("could not reach tikwm: {e}"))?;
        resp.into_json::<Value>().map_err(|e| format!("tikwm sent an unreadable answer: {e}"))
    })
    .await?;
    parse_result(&body)
}

/// Asks tikwm for the high-quality file of video `id`, checking at each of `checks` seconds after the submit; returns its link.
pub async fn resolve(id: &str, checks: &[u64], gap: Duration) -> Result<String, String> {
    let task = submit(id.to_string(), gap).await?;
    let start = Instant::now();
    let mut error: Option<String> = None;
    for secs in checks {
        if let Some(wait) = (start + Duration::from_secs(*secs)).checked_duration_since(Instant::now()) {
            tokio::time::sleep(wait).await;
        }
        match check(task.clone(), gap).await {
            Ok(Task::Done(url)) => return Ok(url),
            Ok(Task::Failed) => return Err("tikwm could not make the video".into()),
            Ok(Task::Pending) => error = None,
            Err(e) => error = Some(e),
        }
    }
    let last = checks.last().copied().unwrap_or(0);
    Err(match error {
        Some(e) => format!("tikwm did not finish within {last}s ({e})"),
        None => format!("tikwm did not finish within {last}s"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blank_check_times_use_the_default() {
        assert_eq!(parse_checks(""), Ok(vec![10, 60]));
        assert_eq!(parse_checks("  "), Ok(vec![10, 60]));
        assert_eq!(default_checks(), vec![10, 60]);
    }

    #[test]
    fn check_times_are_comma_separated_and_increasing() {
        assert_eq!(parse_checks("5,20, 90"), Ok(vec![5, 20, 90]));
        assert!(parse_checks("60, 10").is_err());
        assert!(parse_checks("10, 10").is_err());
        assert!(parse_checks("10,,60").is_err());
        assert!(parse_checks("ten").is_err());
    }

    #[test]
    fn check_times_are_bounded() {
        assert!(parse_checks("0, 10").is_err());
        assert!(parse_checks("601").is_err());
        assert_eq!(parse_checks("600"), Ok(vec![600]));
        assert!(parse_checks("1,2,3,4,5,6,7,8,9,10,11").is_err());
        assert!(parse_checks("1,2,3,4,5,6,7,8,9,10").is_ok());
    }

    #[test]
    fn a_submit_gives_the_task_id() {
        assert_eq!(parse_submit(&json!({"code": 0, "data": {"task_id": "abc"}})), Ok("abc".into()));
        assert_eq!(parse_submit(&json!({"code": 0, "data": {"task_id": 42}})), Ok("42".into()));
        assert!(parse_submit(&json!({"code": 0, "data": {}})).is_err());
        assert_eq!(parse_submit(&json!({"code": -1, "msg": "Free Api Limit"})), Err("tikwm: Free Api Limit".into()));
    }

    #[test]
    fn a_result_is_pending_done_or_failed() {
        assert_eq!(parse_result(&json!({"code": 0, "data": {"status": 0}})), Ok(Task::Pending));
        assert_eq!(parse_result(&json!({"code": 0, "data": {"status": 1}})), Ok(Task::Pending));
        assert_eq!(parse_result(&json!({"code": 0, "data": {"status": 3}})), Ok(Task::Failed));
        let done = json!({"code": 0, "data": {"status": 2, "detail": {"play_url": "https://cdn.example/v.mp4"}}});
        assert_eq!(parse_result(&done), Ok(Task::Done("https://cdn.example/v.mp4".into())));
        assert!(parse_result(&json!({"code": 0, "data": {"status": 2, "detail": {}}})).is_err());
        assert!(parse_result(&json!({"code": 5, "msg": "bad"})).is_err());
    }

    #[test]
    fn a_relative_video_link_gets_the_site_address() {
        let done = json!({"code": 0, "data": {"status": 2, "detail": {"play_url": "/video/media/x.mp4"}}});
        assert_eq!(parse_result(&done), Ok(Task::Done("https://tikwm.com/video/media/x.mp4".into())));
    }
}
