//! Which files have a job or a deletion in progress. The desktop and web front ends share one registry,
//! so neither can change a file the other is working on.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// Shared by every clone.
#[derive(Debug, Clone, Default)]
pub struct FileClaims(Arc<Mutex<HashSet<PathBuf>>>);

/// The files one operation holds; dropping it frees them.
#[derive(Debug)]
pub struct Claim {
    held: Vec<PathBuf>,
    claims: FileClaims,
}

/// One spelling for a file however it was reached. A file that does not exist yet is resolved through
/// its folder.
fn key(path: &Path) -> PathBuf {
    if let Ok(p) = path.canonicalize() {
        return p;
    }
    match (path.parent().and_then(|d| d.canonicalize().ok()), path.file_name()) {
        (Some(dir), Some(name)) => dir.join(name),
        _ => path.to_path_buf(),
    }
}

impl FileClaims {
    fn lock(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Takes every one of `paths`, or none; `None` when any of them is already held.
    pub fn claim(&self, paths: &[&Path]) -> Option<Claim> {
        let mut keys: Vec<PathBuf> = paths.iter().map(|p| key(p)).collect();
        keys.sort();
        keys.dedup();
        let mut held = self.lock();
        if keys.iter().any(|k| held.contains(k)) {
            return None;
        }
        held.extend(keys.iter().cloned());
        Some(Claim { held: keys, claims: self.clone() })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut all = self.claims.lock();
        for k in &self.held {
            all.remove(k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_file_cannot_be_claimed_again_until_released() {
        let claims = FileClaims::default();
        let (a, b) = (Path::new("/no/such/a"), Path::new("/no/such/b"));
        let first = claims.claim(&[a]).unwrap();
        assert!(claims.clone().claim(&[b, a]).is_none());
        assert!(claims.claim(&[b]).is_some());
        drop(first);
        assert!(claims.claim(&[a, b]).is_some());
    }
}
