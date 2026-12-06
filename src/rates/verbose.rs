//! Verbose output of yt-dlp and gallery-dl: counts its request lines and strips it for callers.

use super::args::Tool;
use super::store::{self, YtCount};
use std::process::Output;

/// What a tracked run's output holds after the verbose lines are removed.
pub struct Tidy {
    /// Requests the output shows.
    pub requests: u32,
    /// Page script requests the output shows, apart from `requests`.
    pub scripts: u32,
    /// The output without verbose lines, for the caller.
    pub clean: Output,
    /// The full output, kept only while unfiltered logs are on.
    pub raw: Option<Output>,
}

impl Tidy {
    /// The output the log files receive.
    pub fn for_log(&self) -> &Output {
        self.raw.as_ref().unwrap_or(&self.clean)
    }
}

/// Hosts of page scripts, counted apart from the other requests: Instagram's script files, which gallery-dl reads about once a day.
const SCRIPT_HOSTS: [&str; 1] = ["https://static.cdninstagram.com"];

/// True for a request line of gallery-dl's debug output.
fn is_http_line(l: &str) -> bool {
    l.contains(" HTTP/1.1\"") || l.contains(" HTTP/2\"")
}

/// True for a line only verbose output adds: debug lines, printed HTTP traffic and yt-dlp's request log.
pub fn is_verbose_line(line: &str) -> bool {
    let l = line.trim_start();
    l.starts_with("[debug]")
        || l.contains("][debug]")
        || ["send: ", "reply: ", "header: ", "director: ", "requests: ", "urllib3: "].iter().any(|p| l.starts_with(p))
}

/// True for the line yt-dlp's request director logs for every request, whichever handler sends it.
fn is_director_send(l: &str) -> bool {
    l.starts_with("director: Sending request via")
}

/// True for a printed HTTP request line such as `send: b'GET /path HTTP/1.1...'`.
fn is_traffic_request(l: &str) -> bool {
    let Some(rest) = l.strip_prefix("send: ") else { return false };
    let rest = rest.trim_start_matches(['b', '\'', '"']);
    ["GET ", "POST ", "HEAD ", "PUT ", "DELETE ", "PATCH ", "OPTIONS "].iter().any(|m| rest.starts_with(m))
}

/// True when `line` of verbose output shows one request.
pub fn is_request_line(tool: Tool, mode: YtCount, line: &str) -> bool {
    let l = line.trim();
    match (tool, mode) {
        (Tool::GalleryDl, _) => is_http_line(l) && !SCRIPT_HOSTS.iter().any(|h| l.contains(h)),
        (Tool::YtDlp, YtCount::Traffic) => is_director_send(l) || is_traffic_request(l),
        (Tool::YtDlp, YtCount::Notes) => {
            l.starts_with('[') && l.contains("Downloading") && !l.starts_with("[download]") && !l.contains("Downloading item") && !l.contains(" items of ")
        }
    }
}

/// Requests among `lines`. With yt-dlp's printed traffic each request is named twice, by its request director and by the HTTP client, so the larger count is taken.
pub fn count_lines<'a>(tool: Tool, mode: YtCount, lines: impl Iterator<Item = &'a str>) -> u32 {
    if tool == Tool::YtDlp && mode == YtCount::Traffic {
        let (mut directed, mut printed) = (0u32, 0u32);
        for line in lines {
            let l = line.trim();
            if is_director_send(l) {
                directed += 1;
            } else if is_traffic_request(l) {
                printed += 1;
            }
        }
        return directed.max(printed);
    }
    lines.filter(|l| is_request_line(tool, mode, l)).count() as u32
}

/// Page script requests among `lines`, which `count_lines` leaves out; only gallery-dl shows them.
pub fn count_scripts<'a>(tool: Tool, lines: impl Iterator<Item = &'a str>) -> u32 {
    if tool != Tool::GalleryDl {
        return 0;
    }
    lines.filter(|l| is_http_line(l.trim()) && SCRIPT_HOSTS.iter().any(|h| l.contains(h))).count() as u32
}

/// The options a tracked run or probe adds: `--verbose`, and `--print-traffic` when yt-dlp requests are counted from it.
pub fn flags(tool: Tool) -> Vec<String> {
    let mut flags = vec!["--verbose".to_string()];
    if tool == Tool::YtDlp && store::settings().ytdlp_count == YtCount::Traffic {
        flags.push("--print-traffic".to_string());
    }
    flags
}

/// `args` with the verbose options added in front when they are not there yet.
pub fn inject(tool: Tool, mut args: Vec<String>) -> Vec<String> {
    let missing: Vec<String> = flags(tool).into_iter().filter(|f| !args.iter().any(|a| a == f || (f == "--verbose" && a == "-v"))).collect();
    for (at, flag) in missing.into_iter().enumerate() {
        args.insert(at, flag);
    }
    args
}

/// Lines of `bytes` that are not verbose output.
fn without_verbose(bytes: &[u8]) -> Vec<u8> {
    let mut kept = Vec::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if !is_verbose_line(&String::from_utf8_lossy(line)) {
            kept.extend_from_slice(line);
        }
    }
    kept
}

/// Counts the requests in a tracked run's output and removes its verbose lines; `track` false leaves the output untouched.
pub fn tidy(track: bool, tool: Tool, out: Output) -> Tidy {
    if !track {
        return Tidy { requests: 0, scripts: 0, clean: out, raw: None };
    }
    let settings = store::settings();
    let traffic_on_stdout = tool == Tool::YtDlp && settings.ytdlp_count == YtCount::Traffic;
    let (err_text, out_text) = (String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    let requests = if traffic_on_stdout {
        count_lines(tool, settings.ytdlp_count, err_text.lines().chain(out_text.lines()))
    } else {
        count_lines(tool, settings.ytdlp_count, err_text.lines())
    };
    let clean = Output {
        status: out.status,
        stdout: if traffic_on_stdout { without_verbose(&out.stdout) } else { out.stdout.clone() },
        stderr: without_verbose(&out.stderr),
    };
    let scripts = count_scripts(tool, err_text.lines());
    Tidy { requests, scripts, clean, raw: settings.unfiltered_logs.then_some(out) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbose_lines_are_told_from_normal_output() {
        assert!(is_verbose_line("[debug] Command-line config: ['-v']"));
        assert!(is_verbose_line("[urllib3.connectionpool][debug] https://a:443 \"GET / HTTP/1.1\" 200 None"));
        assert!(is_verbose_line("send: b'GET / HTTP/1.1\\r\\n'"));
        assert!(!is_verbose_line("ERROR: [twitch] x: gone"));
        assert!(!is_verbose_line("[instagram][error] NotFound"));
    }

    #[test]
    fn counts_each_tool_in_its_own_way() {
        let g = "[urllib3.connectionpool][debug] https://www.instagram.com:443 \"POST /graphql/query HTTP/1.1\" 200 None";
        assert!(is_request_line(Tool::GalleryDl, YtCount::Notes, g));
        let note = "[youtube:tab] x: Downloading webpage";
        assert!(is_request_line(Tool::YtDlp, YtCount::Notes, note));
        assert!(!is_request_line(Tool::YtDlp, YtCount::Traffic, note));
        assert!(!is_request_line(Tool::YtDlp, YtCount::Notes, "[download] Downloading item 1 of 2"));
        assert!(is_request_line(Tool::YtDlp, YtCount::Traffic, "send: b'GET /watch HTTP/1.1\\r\\nHost: a\\r\\n'"));
        assert!(!is_request_line(Tool::YtDlp, YtCount::Traffic, "send: b'{\"q\":1}'"));
    }

    #[test]
    fn a_real_yt_dlp_traffic_run_counts_each_request_once() {
        let out = "[twitch:stream] w: Downloading stream GraphQL\n\
director: Handler preferences for this request: urllib=0, requests=100\n\
director: Sending request via \"requests\"\n\
requests: Starting new HTTPS connection (1): gql.twitch.tv:443\n\
send: b'POST /gql HTTP/1.1\\r\\nHost: gql.twitch.tv\\r\\n\\r\\n'\n\
send: b'[{\"operationName\": \"StreamMetadata\"}]'\n\
reply: 'HTTP/1.1 200 OK\\r\\n'\n\
header: Content-Length: 651\n\
director: Sending request via \"requests\"\n\
send: b'POST /gql HTTP/1.1\\r\\n'\n\
director: Sending request via \"requests\"\n\
send: b'GET /api/channel/hls/w.m3u8?token=x HTTP/1.1\\r\\n'";
        assert_eq!(count_lines(Tool::YtDlp, YtCount::Traffic, out.lines()), 3);
        let without_director: String = out.lines().filter(|l| !l.starts_with("director: ")).collect::<Vec<_>>().join("\n");
        assert_eq!(count_lines(Tool::YtDlp, YtCount::Traffic, without_director.lines()), 3);
        assert_eq!(count_lines(Tool::YtDlp, YtCount::Notes, out.lines()), 1);
        let clean: Vec<&str> = out.lines().filter(|l| !is_verbose_line(l)).collect();
        assert_eq!(clean, ["[twitch:stream] w: Downloading stream GraphQL"]);
    }

    #[test]
    fn instagram_script_requests_are_not_counted_for_gallery_dl() {
        let out = "[urllib3.connectionpool][debug] https://www.instagram.com:443 \"GET /a/ HTTP/1.1\" 200 None\n\
[urllib3.connectionpool][debug] https://static.cdninstagram.com:443 \"GET /rsrc.php/x.js HTTP/1.1\" 200 81276\n\
[urllib3.connectionpool][debug] https://static.cdninstagram.com:443 \"GET /rsrc.php/y.js HTTP/1.1\" 200 1138182\n\
[urllib3.connectionpool][debug] https://www.instagram.com:443 \"POST /graphql/query HTTP/1.1\" 200 None";
        assert_eq!(count_lines(Tool::GalleryDl, YtCount::Notes, out.lines()), 2);
        assert_eq!(count_scripts(Tool::GalleryDl, out.lines()), 2);
        assert_eq!(count_scripts(Tool::YtDlp, out.lines()), 0);
    }

    #[test]
    fn inject_adds_missing_flags_once() {
        let args = inject(Tool::GalleryDl, vec!["--dump-json".into(), "u".into()]);
        assert_eq!(args, ["--verbose", "--dump-json", "u"]);
        assert_eq!(inject(Tool::GalleryDl, args.clone()), args);
        assert_eq!(inject(Tool::YtDlp, vec!["-v".into(), "u".into()]), ["-v", "u"]);
    }

    #[test]
    fn without_verbose_keeps_other_lines() {
        let text = b"ok\n[debug] x\nERROR: bad\n";
        assert_eq!(without_verbose(text), b"ok\nERROR: bad\n");
    }
}
