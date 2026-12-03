//! Config file + defaults (PRD 5.4). Precedence: CLI flag > env > config file > default.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PreviewConfig {
    pub enabled: bool,
    pub tinymist_path: String,
    pub update_on_save: bool,
    pub update_on_type: bool,
    pub syntax_only: bool,
    pub open_browser: bool,
    pub partial_rendering: bool,
}

impl Default for PreviewConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            tinymist_path: String::new(),
            update_on_save: true,
            // Decided ON by human (DECISIONS.md Q3); backed by Zed autosave + tinymist watcher.
            update_on_type: true,
            syntax_only: false,
            open_browser: true,
            // Render only the visible part of the document (less work per frame).
            partial_rendering: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct FileConfig {
    pub preview: PreviewConfig,
}

/// Config file path: `$TYPLARK_CONFIG`, else `~/.config/typlark/config.toml`.
pub fn config_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("TYPLARK_CONFIG") {
        return Some(PathBuf::from(p));
    }
    home_dir().map(|h| h.join(".config").join("typlark").join("config.toml"))
}

pub fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
}

/// Cache dir for the pinned tinymist download: `$TYPLARK_CACHE`, else platform cache.
pub fn cache_dir() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("TYPLARK_CACHE") {
        return Some(PathBuf::from(p));
    }
    #[cfg(target_os = "macos")]
    {
        home_dir().map(|h| h.join("Library").join("Caches").join("typlark"))
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
            return Some(PathBuf::from(xdg).join("typlark"));
        }
        home_dir().map(|h| h.join(".cache").join("typlark"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        home_dir().map(|h| h.join(".cache").join("typlark"))
    }
}

pub fn load_file_config() -> Result<FileConfig, String> {
    let Some(path) = config_path() else {
        return Ok(FileConfig::default());
    };
    if !path.exists() {
        return Ok(FileConfig::default());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("cannot parse {}: {e}", path.display()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_prd_with_decided_keystroke_on() {
        let c = PreviewConfig::default();
        assert!(c.enabled && c.update_on_save && c.update_on_type && c.open_browser);
        assert!(c.partial_rendering);
        assert!(c.tinymist_path.is_empty() && !c.syntax_only);
    }

    #[test]
    fn parses_toml_override() {
        let cfg: FileConfig = toml::from_str(
            "[preview]\nenabled = false\ntinymist_path = \"/tmp/t\"\nopen_browser = false\n",
        )
        .unwrap();
        assert!(!cfg.preview.enabled);
        assert_eq!(cfg.preview.tinymist_path, "/tmp/t");
        assert!(!cfg.preview.open_browser);
        assert!(cfg.preview.update_on_save);
    }
}
