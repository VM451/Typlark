//! tinymist binary resolution, pin check, and pinned download.
use crate::config::cache_dir;
use crate::constants::{tinymist_download_url, TINYMIST_TAG, TINYMIST_VERSION};
use crate::errors::TyplarkError;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Resolve the tinymist binary. Precedence:
/// explicit flag > `$TYPLARK_TINYMIST_PATH` > config `tinymist_path` > PATH > pinned download.
/// Returns the path; on version mismatch prints the E2 warning and continues (PRD 5.5).
pub fn resolve_tinymist(explicit: Option<&str>, configured: &str) -> Result<PathBuf, TyplarkError> {
    if let Some(p) = explicit.filter(|s| !s.is_empty()) {
        let pb = PathBuf::from(p);
        maybe_warn(&pb);
        return Ok(pb);
    }
    if let Ok(p) = std::env::var("TYPLARK_TINYMIST_PATH") {
        if !p.is_empty() {
            let pb = PathBuf::from(p);
            maybe_warn(&pb);
            return Ok(pb);
        }
    }
    if !configured.is_empty() {
        let pb = PathBuf::from(configured);
        maybe_warn(&pb);
        return Ok(pb);
    }
    if let Some(found) = which_tinymist() {
        check_version_warn(&found);
        return Ok(found);
    }
    // Not on PATH: use cached pinned copy or download it (official release only).
    if let Some(cached) = cached_pinned_binary() {
        return Ok(cached);
    }
    if std::env::var("TYPLARK_OFFLINE").is_ok() {
        return Err(TyplarkError::TinymistNotFound);
    }
    download_pinned().map_err(|_| TyplarkError::TinymistNotFound)
}

/// Minimal `which` over PATH (no extra dependency).
pub fn which_tinymist() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    let exe = if cfg!(windows) {
        "tinymist.exe"
    } else {
        "tinymist"
    };
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Warn on mismatch when the path points at a real file (missing explicit paths
/// surface as E1 at spawn time instead).
fn maybe_warn(binary: &Path) {
    if binary.is_file() {
        check_version_warn(binary);
    }
}

/// Print the E2 warning when the found binary is not the pinned version. Never fails.
fn check_version_warn(binary: &Path) {
    match tinymist_version_string(binary) {
        Ok(found) if found == TINYMIST_VERSION => {}
        Ok(found) => eprintln!(
            "{}",
            TyplarkError::VersionMismatch {
                found,
                expected: TINYMIST_VERSION.to_string(),
            }
        ),
        Err(_) => eprintln!(
            "{}",
            TyplarkError::VersionMismatch {
                found: "unknown".to_string(),
                expected: TINYMIST_VERSION.to_string(),
            }
        ),
    }
}

/// Extract `x.y.z` from `tinymist --version` output ("Build Git Describe:  v0.15.12").
pub fn tinymist_version_string(binary: &Path) -> Result<String, String> {
    let out = Command::new(binary)
        .arg("--version")
        .output()
        .map_err(|e| format!("cannot run {}: {e}", binary.display()))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    parse_version(&text).ok_or_else(|| "cannot parse tinymist version".to_string())
}

fn parse_version(text: &str) -> Option<String> {
    // Prefer the "vX.Y.Z" token (Git Describe line); fall back to first X.Y.Z token.
    for token in text.split(|c: char| c.is_whitespace() || c == ',') {
        let t = token.strip_prefix('v').unwrap_or(token);
        if t.len() >= 5
            && t.chars().filter(|c| *c == '.').count() >= 2
            && t.chars().all(|c| c.is_ascii_digit() || c == '.')
        {
            return Some(t.to_string());
        }
    }
    None
}

fn cached_pinned_binary() -> Option<PathBuf> {
    let dir = cache_dir()?;
    let bin = dir
        .join(format!("tinymist-{TINYMIST_VERSION}"))
        .join(exe_name());
    if bin.is_file() {
        check_version_warn(&bin);
        return Some(bin);
    }
    None
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "tinymist.exe"
    } else {
        "tinymist"
    }
}

/// Download the pinned binary from the official release into the cache dir.
fn download_pinned() -> Result<PathBuf, String> {
    let url = tinymist_download_url().ok_or_else(|| "unsupported platform".to_string())?;
    let dir = cache_dir().ok_or_else(|| "no cache dir".to_string())?;
    let dest_dir = dir.join(format!("tinymist-{TINYMIST_VERSION}"));
    std::fs::create_dir_all(&dest_dir).map_err(|e| format!("cache dir: {e}"))?;
    let dest = dest_dir.join(exe_name());
    eprintln!("typlark: downloading pinned tinymist {TINYMIST_TAG} ...");
    let mut resp = ureq::get(&url)
        .call()
        .map_err(|e| format!("download failed: {e}"))?;
    let mut file = std::fs::File::create(&dest).map_err(|e| format!("cache file: {e}"))?;
    let mut reader = resp.body_mut().as_reader();
    std::io::copy(&mut reader, &mut file).map_err(|e| format!("write: {e}"))?;
    drop(file);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dest)
            .map_err(|e| format!("chmod: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dest, perms).map_err(|e| format!("chmod: {e}"))?;
    }
    Ok(dest)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_pinned_version_output() {
        let sample = "tinymist \nBuild Timestamp: 2026-11-03\nBuild Git Describe:  v0.15.12\nTypst Version: 0.15.1\n";
        assert_eq!(parse_version(sample).unwrap(), "0.15.12");
    }

    // One test for all process-env scenarios: Rust runs tests in threads and env is
    // process-global, so env mutation must not span multiple test fns.
    #[test]
    fn env_precedence_and_offline_e1() {
        // Explicit flag wins over env and config.
        std::env::set_var("TYPLARK_TINYMIST_PATH", "/tmp/env-tinymist");
        let got = resolve_tinymist(Some("/tmp/flag-tinymist"), "/tmp/cfg-tinymist").unwrap();
        assert_eq!(got, PathBuf::from("/tmp/flag-tinymist"));
        // Env wins over config.
        let got = resolve_tinymist(None, "/tmp/cfg-tinymist").unwrap();
        assert_eq!(got, PathBuf::from("/tmp/env-tinymist"));
        std::env::remove_var("TYPLARK_TINYMIST_PATH");
        // Missing everywhere + offline => E1.
        std::env::set_var("TYPLARK_OFFLINE", "1");
        std::env::set_var("TYPLARK_CACHE", "/nonexistent-typlark-cache");
        let old_path = std::env::var_os("PATH");
        std::env::set_var("PATH", "/nonexistent-typlark-path");
        let err = resolve_tinymist(None, "").unwrap_err();
        if let Some(p) = old_path {
            std::env::set_var("PATH", p);
        } else {
            std::env::remove_var("PATH");
        }
        std::env::remove_var("TYPLARK_OFFLINE");
        std::env::remove_var("TYPLARK_CACHE");
        assert_eq!(err, TyplarkError::TinymistNotFound);
    }
}
