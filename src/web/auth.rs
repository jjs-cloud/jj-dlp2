//! Password hashing, Basic-auth parsing and the persisted login sessions.

use crate::api::now_secs;
use pbkdf2::pbkdf2_hmac;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

const SCHEME: &str = "pbkdf2-sha256";
const ITERATIONS: u32 = 120_000;
const MAX_ITERATIONS: u32 = 5_000_000;
const SALT_LEN: usize = 16;
const HASH_LEN: usize = 32;

/// Seconds a login stays valid after its last use.
pub const SESSION_TTL: u64 = 30 * 24 * 3600;
/// Fewest seconds between disk writes for sliding expiry.
const SAVE_INTERVAL: u64 = 60;

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// Compares two byte strings without stopping at the first difference.
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn random_hex(len: usize) -> Option<String> {
    let mut buf = vec![0u8; len];
    getrandom::getrandom(&mut buf).ok()?;
    Some(to_hex(&buf))
}

/// Hashes a password with a fresh random salt; `None` when no random source is available.
pub fn hash_password(password: &str) -> Option<String> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::getrandom(&mut salt).ok()?;
    let mut out = [0u8; HASH_LEN];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, ITERATIONS, &mut out);
    Some(format!("{SCHEME}${ITERATIONS}${}${}", to_hex(&salt), to_hex(&out)))
}

/// Whether `password` matches a hash made by `hash_password`.
pub fn verify_password(password: &str, stored: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    let &[scheme, iters, salt, hash] = parts.as_slice() else { return false };
    if scheme != SCHEME {
        return false;
    }
    let Ok(iters) = iters.parse::<u32>() else { return false };
    let (Some(salt), Some(expected)) = (from_hex(salt), from_hex(hash)) else { return false };
    if iters == 0 || iters > MAX_ITERATIONS || expected.is_empty() {
        return false;
    }
    let mut out = vec![0u8; expected.len()];
    pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, iters, &mut out);
    ct_eq(&out, &expected)
}

/// Whether the typed login matches the configured user and password hash.
pub fn check_login(user: &str, password: &str, want_user: &str, want_hash: &str) -> bool {
    let user_ok = ct_eq(user.as_bytes(), want_user.as_bytes());
    let pass_ok = verify_password(password, want_hash);
    user_ok && pass_ok
}

fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for c in s.trim().bytes() {
        let v: u32 = match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The user and password in an `Authorization: Basic` header value.
pub fn parse_basic(header: &str) -> Option<(String, String)> {
    let (scheme, data) = header.trim().split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let text = String::from_utf8(b64_decode(data)?).ok()?;
    let (user, pass) = text.split_once(':')?;
    Some((user.to_string(), pass.to_string()))
}

fn token_key(token: &str) -> String {
    to_hex(&Sha256::digest(token.as_bytes()))
}

struct Inner {
    /// SHA-256 of each session token to its expiry time.
    map: HashMap<String, u64>,
    last_save: u64,
}

/// Login sessions kept across restarts in web_sessions.json.
pub struct Sessions {
    inner: Mutex<Inner>,
    path: PathBuf,
}

impl Sessions {
    /// Loads the saved sessions, dropping any that have expired.
    pub fn load(path: PathBuf) -> Self {
        let now = now_secs();
        let mut map: HashMap<String, u64> =
            std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        map.retain(|_, exp| *exp > now);
        Self { inner: Mutex::new(Inner { map, last_save: now }), path }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, inner: &mut Inner) {
        inner.last_save = now_secs();
        let Ok(json) = serde_json::to_string(&inner.map) else { return };
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = self.path.with_extension("json.tmp");
        if std::fs::write(&tmp, json).is_ok() {
            let _ = std::fs::rename(&tmp, &self.path);
        }
    }

    /// Starts a session and returns its token.
    pub fn create(&self) -> Option<String> {
        let token = random_hex(32)?;
        let mut g = self.lock();
        g.map.insert(token_key(&token), now_secs() + SESSION_TTL);
        self.save(&mut g);
        Some(token)
    }

    /// Whether the token is a live session; each use extends it.
    pub fn validate(&self, token: &str) -> bool {
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return false;
        }
        let key = token_key(token);
        let now = now_secs();
        let mut g = self.lock();
        match g.map.get(&key).copied() {
            Some(exp) if exp > now => {
                g.map.insert(key, now + SESSION_TTL);
                if now.saturating_sub(g.last_save) >= SAVE_INTERVAL {
                    self.save(&mut g);
                }
                true
            }
            Some(_) => {
                g.map.remove(&key);
                self.save(&mut g);
                false
            }
            None => false,
        }
    }

    /// Ends every session.
    pub fn clear(&self) {
        let mut g = self.lock();
        g.map.clear();
        self.save(&mut g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_round_trip() {
        let h = hash_password("hunter2").unwrap();
        assert!(h.starts_with("pbkdf2-sha256$"));
        assert!(verify_password("hunter2", &h));
        assert!(!verify_password("hunter3", &h));
        assert_ne!(h, hash_password("hunter2").unwrap());
    }

    #[test]
    fn bad_hashes_never_verify() {
        assert!(!verify_password("x", ""));
        assert!(!verify_password("x", "pbkdf2-sha256$0$00$00"));
        assert!(!verify_password("x", "other$1$00$00"));
        assert!(!verify_password("x", "pbkdf2-sha256$abc$00$00"));
    }

    #[test]
    fn basic_header_parses() {
        assert_eq!(parse_basic("Basic dXNlcjpwYXNz"), Some(("user".into(), "pass".into())));
        assert_eq!(parse_basic("basic dXNlcjpwOnc="), Some(("user".into(), "p:w".into())));
        assert_eq!(parse_basic("Bearer abc"), None);
        assert_eq!(parse_basic("Basic !!!"), None);
    }

    #[test]
    fn sessions_validate_and_clear() {
        let path = std::env::temp_dir().join(format!("jjdlp_sess_{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let s = Sessions::load(path.clone());
        let token = s.create().unwrap();
        assert!(s.validate(&token));
        assert!(!s.validate("deadbeef"));
        assert!(Sessions::load(path.clone()).validate(&token));
        s.clear();
        assert!(!s.validate(&token));
        let _ = std::fs::remove_file(&path);
    }
}
