//! Counts what a checker process printed without parsing the whole JSON.

/// What a checker's stdout holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub bytes: u64,
    pub lines: u32,
    /// yt-dlp: lines that start a JSON object.
    pub json_lines: u32,
    /// gallery-dl: post (Directory) messages.
    pub posts: u32,
    /// gallery-dl: file (Url) messages.
    pub files: u32,
    /// gallery-dl: links handed to other extractors.
    pub queued: u32,
    /// Requests counted from the verbose output, when it was read.
    pub requests: Option<u32>,
    /// Page script requests counted apart from `requests`.
    pub scripts: u32,
}

impl Counts {
    /// True when the output is a gallery-dl message list.
    pub fn is_gallery(&self) -> bool {
        self.posts + self.files + self.queued > 0
    }

    /// Entries printed: gallery-dl files and queued links, else yt-dlp JSON lines.
    pub fn entries(&self) -> u32 {
        if self.is_gallery() { self.files + self.queued } else { self.json_lines }
    }
}

/// Counts the lines and entries of `out`.
pub fn count(out: &[u8]) -> Counts {
    let mut c = Counts { bytes: out.len() as u64, ..Default::default() };
    let Some(first) = out.iter().position(|b| !b.is_ascii_whitespace()) else { return c };
    let newlines = out.iter().filter(|b| **b == b'\n').count();
    c.lines = (newlines + usize::from(out.last() != Some(&b'\n'))) as u32;
    if out[first] == b'[' {
        count_messages(&out[first..], &mut c);
    } else {
        let objects = out.split(|b| *b == b'\n').filter(|l| l.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{')).count();
        c.json_lines = objects as u32;
    }
    c
}

/// Walks a gallery-dl JSON array and tallies the type number that opens each message.
fn count_messages(data: &[u8], c: &mut Counts) {
    let (mut depth, mut in_str, mut esc, mut want_type) = (0u32, false, false, false);
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if want_type && depth == 2 && !b.is_ascii_whitespace() && b != b'-' && !b.is_ascii_digit() {
            want_type = false;
        }
        match b {
            b'"' => in_str = true,
            b'[' | b'{' => {
                depth += 1;
                if b == b'[' && depth == 2 {
                    want_type = true;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            b'-' | b'0'..=b'9' if want_type && depth == 2 => {
                let start = i;
                let mut j = i + 1;
                while j < data.len() && data[j].is_ascii_digit() {
                    j += 1;
                }
                let n = std::str::from_utf8(&data[start..j]).ok().and_then(|s| s.parse::<i64>().ok());
                match n {
                    Some(2) => c.posts += 1,
                    Some(3) => c.files += 1,
                    Some(6) => c.queued += 1,
                    _ => {}
                }
                want_type = false;
                i = j;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_gallery_messages() {
        let out = b"[\n  [\n    2,\n    {\"a\": \"x]\"}\n  ],\n  [\n    3,\n    \"http://a\",\n    {}\n  ],\n  [\n    3,\n    \"http://b\",\n    {}\n  ]\n]\n";
        let c = count(out);
        assert_eq!((c.posts, c.files, c.queued), (1, 2, 0));
        assert_eq!(c.entries(), 2);
    }

    #[test]
    fn counts_ytdlp_json_lines() {
        let c = count(b"{\"id\": 1}\n\n{\"id\": 2}\nWARNING: x\n");
        assert_eq!(c.json_lines, 2);
        assert_eq!(c.entries(), 2);
        assert_eq!(c.lines, 4);
    }

    #[test]
    fn empty_output_is_zero() {
        assert_eq!(count(b"  \n"), Counts { bytes: 3, ..Default::default() });
    }
}
