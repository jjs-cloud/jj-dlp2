//! Verbose output of yt-dlp and gallery-dl: counts its request lines and strips them for callers.

use super::rates::Tool;
use std::process::Output;

/// What a run's output holds apart from its verbose lines.
pub struct Tidy {
    /// Requests the output shows.
    pub requests: u32,
    /// The output without verbose lines, for the caller.
    pub clean: Output,
    /// The full output, for the log files.
    pub raw: Output,
}

/// Hosts of page scripts, which are not counted: Instagram's script files, which gallery-dl reads about once a day.
const SCRIPT_HOSTS: [&str; 1] = ["https://static.cdninstagram.com"];

/// True for a request line of gallery-dl's debug output.
fn is_http_line(l: &str) -> bool {
    l.contains(" HTTP/1.1\"") || l.contains(" HTTP/2\"")
}

/// True for a line only verbose output adds: debug lines, printed HTTP traffic and yt-dlp's request log.
pub fn is_verbose_line(line: &str) -> bool {
    let l = line.trim_start();
    l.starts_with("[debug]") || l.contains("][debug]") || ["send: ", "reply: ", "header: ", "director: ", "requests: ", "urllib3: "].iter().any(|p| l.starts_with(p))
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

/// Requests among `lines`. yt-dlp's `--print-traffic` names each request twice, by its request director and by the HTTP client, so the larger count is taken.
pub fn count_lines<'a>(tool: Tool, lines: impl Iterator<Item = &'a str>) -> u32 {
    match tool {
        Tool::GalleryDl => lines.filter(|l| is_http_line(l.trim()) && !SCRIPT_HOSTS.iter().any(|h| l.contains(h))).count() as u32,
        Tool::YtDlp => {
            let (mut directed, mut printed) = (0u32, 0u32);
            for line in lines {
                let l = line.trim();
                if is_director_send(l) {
                    directed += 1;
                } else if is_traffic_request(l) {
                    printed += 1;
                }
            }
            directed.max(printed)
        }
    }
}

/// The JSON object a verbose line ends with, as `--print-traffic` can leave a dump line glued to a traffic line.
fn glued_json(line: &str) -> Option<&str> {
    let text = line.trim_end();
    text.match_indices('{')
        .filter(|(i, _)| *i > 0 && !text[..*i].ends_with(char::is_whitespace))
        .find(|(i, _)| serde_json::from_str::<serde_json::Value>(&text[*i..]).is_ok_and(|v| v.is_object()))
        .map(|(i, _)| &text[i..])
}

/// Lines of `bytes` that are not verbose output, plus any JSON object glued to a verbose line.
fn without_verbose(bytes: &[u8]) -> Vec<u8> {
    let mut kept = Vec::with_capacity(bytes.len());
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        let text = String::from_utf8_lossy(line);
        if !is_verbose_line(&text) {
            kept.extend_from_slice(line);
        } else if let Some(json) = glued_json(&text) {
            kept.extend_from_slice(json.as_bytes());
            kept.push(b'\n');
        }
    }
    kept
}

/// Counts the requests in a run's output and splits it into the output for the caller and the full output for the log.
pub fn tidy(tool: Tool, out: Output) -> Tidy {
    let (err_text, out_text) = (String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    let requests = match tool {
        Tool::YtDlp => count_lines(tool, err_text.lines().chain(out_text.lines())),
        Tool::GalleryDl => count_lines(tool, err_text.lines()),
    };
    let clean = Output { status: out.status, stdout: without_verbose(&out.stdout), stderr: without_verbose(&out.stderr) };
    Tidy { requests, clean, raw: out }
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
        assert_eq!(count_lines(Tool::YtDlp, out.lines()), 3);
        let without_director: String = out.lines().filter(|l| !l.starts_with("director: ")).collect::<Vec<_>>().join("\n");
        assert_eq!(count_lines(Tool::YtDlp, without_director.lines()), 3);
        let clean: Vec<&str> = out.lines().filter(|l| !is_verbose_line(l)).collect();
        assert_eq!(clean, ["[twitch:stream] w: Downloading stream GraphQL"]);
    }

    #[test]
    fn instagram_script_requests_are_not_counted_for_gallery_dl() {
        let out = "[urllib3.connectionpool][debug] https://www.instagram.com:443 \"GET /a/ HTTP/1.1\" 200 None\n\
[urllib3.connectionpool][debug] https://static.cdninstagram.com:443 \"GET /rsrc.php/x.js HTTP/1.1\" 200 81276\n\
[urllib3.connectionpool][debug] https://www.instagram.com:443 \"POST /graphql/query HTTP/1.1\" 200 None";
        assert_eq!(count_lines(Tool::GalleryDl, out.lines()), 2);
    }

    #[test]
    fn without_verbose_keeps_other_lines() {
        let text = b"ok\n[debug] x\nERROR: bad\n";
        assert_eq!(without_verbose(text), b"ok\nERROR: bad\n");
    }

    #[test]
    fn json_glued_to_a_traffic_line_is_kept() {
        let json = r#"{"id":"abc","url":"https://x.test/v"}"#;
        let text = format!("header: CSP: img-src a;report-uri https://x.test/image{json}\n\nheader: Report-To: {{\"group\":\"g\"}}\nsend: b'[{{\"a\": 1}}]'\nok\n");
        assert_eq!(without_verbose(text.as_bytes()), format!("{json}\n\nok\n").into_bytes());
    }
}
