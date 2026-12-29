//! Password hashing for the web UI login.

use pbkdf2::pbkdf2_hmac;
use sha2::Sha256;

const SCHEME: &str = "pbkdf2-sha256";
const ITERATIONS: u32 = 120_000;
const MAX_ITERATIONS: u32 = 5_000_000;
const SALT_LEN: usize = 16;
const HASH_LEN: usize = 32;

/// Lowercase hex of `bytes`.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// Compares two byte strings without stopping at the first difference.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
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
}
