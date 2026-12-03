//! One-preview-per-file registry: lock files under the temp dir, stale-PID reaping.
use crate::constants::REGISTRY_DIR_NAME;
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PreviewEntry {
    pub file: String,
    pub pid: u32,
    pub url: String,
    pub started_unix: u64,
    #[serde(default)]
    pub partial_rendering: Option<bool>,
    #[serde(default)]
    pub supervisor_pid: Option<u32>,
}

pub fn registry_dir() -> PathBuf {
    if let Ok(p) = std::env::var("TYPLARK_REGISTRY") {
        return PathBuf::from(p);
    }
    std::env::temp_dir().join(REGISTRY_DIR_NAME)
}

/// Stable lock-file name for a canonical file path (16 hex chars of a std hash).
pub fn lock_path_for(canonical_file: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    canonical_file.hash(&mut h);
    registry_dir().join(format!("{:016x}.json", h.finish()))
}

pub fn load_entry(lock: &Path) -> Option<PreviewEntry> {
    let text = std::fs::read_to_string(lock).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn store_entry(lock: &Path, entry: &PreviewEntry) -> Result<(), String> {
    if let Some(parent) = lock.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("registry dir: {e}"))?;
    }
    let text = serde_json::to_string_pretty(entry).map_err(|e| format!("encode: {e}"))?;
    std::fs::write(lock, text).map_err(|e| format!("registry write: {e}"))
}

pub fn remove_entry(lock: &Path) {
    std::fs::remove_file(lock).ok();
}

/// All live entries; reaps locks whose PID is dead (returns live ones only).
pub fn list_live() -> Vec<(PathBuf, PreviewEntry)> {
    let dir = registry_dir();
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(&dir) else {
        return out;
    };
    for entry in read.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(rec) = load_entry(&path) else {
            continue;
        };
        if pid_alive(rec.pid) {
            out.push((path, rec));
        } else {
            remove_entry(&path);
        }
    }
    out.sort_by(|a, b| a.1.file.cmp(&b.1.file));
    out
}

/// True when a process with this PID exists (best-effort on Windows: trusts the lock).
pub fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // Guard the pid_t cast: huge values would wrap to -1/0 and make kill(2)
    // test the wrong thing (kill(-1, 0) checks *all* processes).
    if pid > i32::MAX as u32 {
        return false;
    }
    #[cfg(unix)]
    {
        // kill(pid, 0) performs existence check without signalling.
        let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
        if r == 0 {
            return true;
        }
        let err = std::io::Error::last_os_error();
        // EPERM means the process exists but we may not signal it.
        err.raw_os_error() == Some(libc::EPERM)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        true
    }
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // One test for all process-env scenarios (env is process-global).
    #[test]
    fn registry_paths_and_reaping() {
        std::env::set_var("TYPLARK_REGISTRY", "/tmp/typlark-test-reg");
        let a = lock_path_for("/x/a.typ");
        let b = lock_path_for("/x/a.typ");
        let c = lock_path_for("/x/b.typ");
        assert_eq!(a, b);
        assert_ne!(a, c);

        // list_live reaps locks whose PID is dead (AC-09 stale-lock half).
        let dir = std::env::temp_dir().join(format!("typlark-reap-{}", std::process::id()));
        std::env::set_var("TYPLARK_REGISTRY", &dir);
        let lock = lock_path_for("/nonexistent/x.typ");
        store_entry(
            &lock,
            &PreviewEntry {
                file: "/nonexistent/x.typ".to_string(),
                pid: 2_147_483_646, // positive, unallocatable
                url: String::new(),
                started_unix: 1,
                partial_rendering: Some(true),
                supervisor_pid: None,
            },
        )
        .unwrap();
        assert!(lock.is_file());
        assert!(list_live().is_empty());
        assert!(!lock.is_file());
        std::env::remove_var("TYPLARK_REGISTRY");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn deserializes_legacy_entry_without_partial_rendering() {
        let json = r#"{"file":"/x/a.typ","pid":1,"url":"","started_unix":1}"#;
        let entry: PreviewEntry = serde_json::from_str(json).unwrap();
        assert_eq!(entry.partial_rendering, None);
        assert_eq!(entry.supervisor_pid, None);
    }

    #[test]
    fn self_pid_is_alive_dead_pid_is_not() {
        assert!(pid_alive(std::process::id()));
        assert!(!pid_alive(0));
        assert!(!pid_alive(u32::MAX));
    }
}
