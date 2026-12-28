//! Enforces the dependency rules of `docs/ARCHITECTURE.md`: who may name whom through `crate::`.
//!
//! Test modules are not checked: those written inline at the end of a file, and files named `tests.rs`
//! or `e2e.rs`, which hold a module declared with `#[cfg(test)]`. A failure means a change added a dependency that points the wrong way;
//! move the shared piece down a layer or pass it in from above instead of editing the rules.

use std::path::{Path, PathBuf};

/// Modules nothing outside the front ends may name.
const PRESENTATION: &[&str] = &["gui", "web"];
/// Policy and the one-time config jobs.
const APPLICATION: &[&str] = &["policy", "resets"];
/// Feature domains and the file library.
const DOMAINS: &[&str] = &["livestreams", "posts", "filemgr"];
/// Building blocks every layer may use; they know nothing about features.
const FOUNDATION: &[&str] = &[
    "api", "checkqueue", "crash", "delay", "disabled", "disks", "experimental", "instance", "layout", "logfile", "logwords", "netinfo", "notify", "outpath",
    "partname", "password", "perf", "persist", "prefs", "reset_rules", "settings", "sites", "template", "uilog",
];

/// The top-level modules that the module `owner` must not name.
fn forbidden(owner: &str) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    if FOUNDATION.contains(&owner) || owner == "engine" {
        out.extend(PRESENTATION.iter().chain(APPLICATION).chain(DOMAINS));
        if owner != "engine" {
            out.push("engine");
        }
    } else if DOMAINS.contains(&owner) {
        // Domains do not name each other, except that Posts uses the file library.
        out.extend(PRESENTATION.iter().chain(APPLICATION));
        out.extend(DOMAINS.iter().filter(|d| **d != owner && !(owner == "posts" && **d == "filemgr")));
    } else if owner == "policy" {
        out.extend(PRESENTATION);
        out.push("resets");
    } else if owner == "resets" || owner == "changelog" {
        out.extend(PRESENTATION);
    } else if owner == "web" {
        out.push("gui");
    }
    out
}

fn is_test_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == "tests.rs" || name == "e2e.rs")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("source folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !is_test_file(&path) {
            out.push(path);
        }
    }
}

/// The source without comment lines and without the test modules at the end of the file.
fn code_of(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let test_attr = line.starts_with("#[cfg(test)]") || line.starts_with("#[cfg(all(test");
        if test_attr && lines.get(i + 1).is_some_and(|next| next.starts_with("mod ") && next.ends_with('{')) {
            break;
        }
        if !line.trim_start().starts_with("//") {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn leading_ident(s: &str) -> &str {
    let end = s.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(s.len());
    &s[..end]
}

/// The top-level modules named by `crate::x` and `crate::{x, y}` in `code`.
fn named_modules(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for (at, _) in code.match_indices("crate::") {
        let rest = &code[at + "crate::".len()..];
        let Some(group) = rest.strip_prefix('{') else {
            out.push(leading_ident(rest));
            continue;
        };
        let (mut depth, mut start) = (0, true);
        for (i, c) in group.char_indices() {
            if start && !c.is_whitespace() {
                out.push(leading_ident(&group[i..]));
                start = false;
            }
            match c {
                '{' => depth += 1,
                '}' if depth == 0 => break,
                '}' => depth -= 1,
                ',' if depth == 0 => start = true,
                _ => {}
            }
        }
    }
    out
}

#[test]
fn modules_only_depend_downwards() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    let mut broken = Vec::new();
    for file in files {
        let relative = file.strip_prefix(&src).expect("inside src");
        let first = relative.components().next().expect("a file name").as_os_str().to_string_lossy();
        let owner = first.trim_end_matches(".rs");
        let banned = forbidden(owner);
        let text = std::fs::read_to_string(&file).expect("readable source");
        for named in named_modules(&code_of(&text)) {
            if banned.contains(&named) {
                broken.push(format!("{} must not depend on crate::{named}", relative.display()));
            }
        }
    }
    broken.sort();
    broken.dedup();
    assert!(broken.is_empty(), "layering rules broken:\n{}", broken.join("\n"));
}

#[test]
fn every_module_has_a_layer() {
    let main = include_str!("main.rs");
    let others = ["architecture_tests", "changelog", "engine", "testutil", "watcher"];
    for name in main.lines().filter_map(|l| l.strip_prefix("mod ")?.strip_suffix(';')) {
        let known = [PRESENTATION, APPLICATION, DOMAINS, FOUNDATION, &others].iter().any(|layer| layer.contains(&name));
        assert!(known, "add `{name}` to a layer in architecture_tests.rs and docs/ARCHITECTURE.md");
    }
}
