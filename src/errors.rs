//! User-visible error catalogue (PRD 5.5). Message text is contractual: tests match it.
use std::fmt;

/// Catalogue codes. Display renders the exact user message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TyplarkError {
    /// E1: no tinymist anywhere.
    TinymistNotFound,
    /// E2: found version differs from pin (warning; caller may continue).
    VersionMismatch { found: String, expected: String },
    /// E3: tinymist could not bind its server port.
    PortBusy,
    /// E4: preview process died (after restart budget exhausted).
    PreviewCrashed { file: String },
    /// E5: file is outside the Zed worktree.
    OutsideWorkspace { file: String },
    /// E6: browser opener failed; URL included so the user can open manually.
    BrowserFailed { url: String, detail: String },
    /// Non-catalogue failures (config, IO, usage). No E-code by design.
    Other(String),
}

impl TyplarkError {
    pub fn code(&self) -> &'static str {
        match self {
            TyplarkError::TinymistNotFound => "E1",
            TyplarkError::VersionMismatch { .. } => "E2",
            TyplarkError::PortBusy => "E3",
            TyplarkError::PreviewCrashed { .. } => "E4",
            TyplarkError::OutsideWorkspace { .. } => "E5",
            TyplarkError::BrowserFailed { .. } => "E6",
            TyplarkError::Other(_) => "",
        }
    }
}

impl fmt::Display for TyplarkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TyplarkError::TinymistNotFound => write!(
                f,
                "tinymist not found. Install it or set typst_preview.tinymist_path."
            ),
            TyplarkError::VersionMismatch { found, expected } => write!(
                f,
                "tinymist {found} found, extension expects {expected}. Preview may not work."
            ),
            TyplarkError::PortBusy => write!(
                f,
                "Could not start preview server. Another process may be using the port."
            ),
            TyplarkError::PreviewCrashed { file } => write!(
                f,
                "Preview stopped unexpectedly. Restart? File: {file} (re-run `typlark preview`)"
            ),
            TyplarkError::OutsideWorkspace { file } => {
                write!(
                    f,
                    "Open this file in a Zed project to preview it. File: {file}"
                )
            }
            TyplarkError::BrowserFailed { url, detail } => write!(
                f,
                "Preview is running at {url}. Open it manually. (browser opener failed: {detail})"
            ),
            TyplarkError::Other(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for TyplarkError {}

/// Heuristic: does tinymist's early stderr indicate a bind failure (E3)?
pub fn looks_like_bind_failure(stderr_sample: &str) -> bool {
    let lower = stderr_sample.to_lowercase();
    // NOTE: tinymist reports "Address already in use" (os error 48); the plain
    // "address in use" substring does NOT match that, so list both.
    lower.contains("address already in use")
        || lower.contains("address in use")
        || lower.contains("addr in use")
        || (lower.contains("bind") && lower.contains("failed"))
        || lower.contains("eaddrinuse")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_messages_match_prd_wording() {
        assert_eq!(
            TyplarkError::TinymistNotFound.to_string(),
            "tinymist not found. Install it or set typst_preview.tinymist_path."
        );
        assert_eq!(
            TyplarkError::PortBusy.to_string(),
            "Could not start preview server. Another process may be using the port."
        );
        let e2 = TyplarkError::VersionMismatch {
            found: "0.14.0".to_string(),
            expected: "0.15.12".to_string(),
        };
        assert!(e2.to_string().contains("0.14.0 found"));
        assert!(e2.to_string().contains("expects 0.15.12"));
        let e6 = TyplarkError::BrowserFailed {
            url: "http://127.0.0.1:23625/".to_string(),
            detail: "exit 1".to_string(),
        };
        assert!(e6.to_string().contains("http://127.0.0.1:23625/"));
    }

    #[test]
    fn catalogue_messages_keep_prd_sentences_verbatim() {
        // E4/E5 append details AFTER the contractual sentence, never inside it.
        let e4 = TyplarkError::PreviewCrashed {
            file: "a.typ".to_string(),
        };
        assert!(e4
            .to_string()
            .contains("Preview stopped unexpectedly. Restart?"));
        let e5 = TyplarkError::OutsideWorkspace {
            file: "a.typ".to_string(),
        };
        assert!(e5
            .to_string()
            .contains("Open this file in a Zed project to preview it."));
    }

    #[test]
    fn bind_failure_matcher() {
        assert!(looks_like_bind_failure(
            "Error: Address in use (os error 48)"
        ));
        // Exact tinymist v0.15.12 panic text (verified probe, BUILD_LOG.md).
        assert!(looks_like_bind_failure(
            "called `Result::unwrap()` on an `Err` value: Os { code: 48, kind: AddrInUse, message: \"Address already in use\" }"
        ));
        assert!(looks_like_bind_failure("failed to bind 127.0.0.1:23625"));
        assert!(!looks_like_bind_failure(
            "preview server listening on 127.0.0.1:23625"
        ));
    }
}
