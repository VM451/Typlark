//! Single source of truth for pinned versions (PRD: no "latest" anywhere).

/// Pinned tinymist version (no leading `v`).
pub const TINYMIST_VERSION: &str = "0.15.12";
/// Full release tag.
pub const TINYMIST_TAG: &str = "v0.15.12";
/// Official release base URL. The only network source Typlark ever fetches from.
pub const TINYMIST_RELEASE_BASE: &str =
    "https://github.com/Myriad-Dreamin/tinymist/releases/download";
/// Major format marker for the on-disk preview registry.
pub const REGISTRY_DIR_NAME: &str = "typlark";
/// Max automatic restarts of a crashed preview per invocation (PRD 5.2).
pub const MAX_AUTO_RESTARTS: u32 = 3;

/// Asset file name for the current platform, or None where unsupported.
/// Names follow the tinymist release convention `tinymist-{os}-{arch}` (uncompressed).
pub fn tinymist_asset_name() -> Option<&'static str> {
    if cfg!(target_os = "macos") && cfg!(target_arch = "aarch64") {
        Some("tinymist-darwin-arm64")
    } else if cfg!(target_os = "macos") && cfg!(target_arch = "x86_64") {
        Some("tinymist-darwin-x64")
    } else if cfg!(target_os = "linux") && cfg!(target_arch = "x86_64") {
        Some("tinymist-linux-x64")
    } else if cfg!(target_os = "linux") && cfg!(target_arch = "aarch64") {
        Some("tinymist-linux-arm64")
    } else if cfg!(target_os = "windows") && cfg!(target_arch = "x86_64") {
        Some("tinymist-win32-x64.exe")
    } else {
        None
    }
}

pub fn tinymist_download_url() -> Option<String> {
    tinymist_asset_name().map(|asset| format!("{TINYMIST_RELEASE_BASE}/{TINYMIST_TAG}/{asset}"))
}
