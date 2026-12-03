//! Preview lifecycle: spawn, supervise, reuse, stop, list (PRD 5.2).
use crate::constants::MAX_AUTO_RESTARTS;
use crate::errors::{looks_like_bind_failure, TyplarkError};
use crate::registry::{
    list_live, load_entry, lock_path_for, now_unix, pid_alive, remove_entry, store_entry,
    PreviewEntry,
};
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub struct PreviewRequest {
    pub file: PathBuf,
    pub tinymist: PathBuf,
    pub open_browser: bool,
    pub partial_rendering: bool,
}

/// Run a preview in the foreground until stopped or crashed (supervisor loop).
pub fn run_preview(req: &PreviewRequest) -> Result<(), TyplarkError> {
    let canonical = canonical_file(&req.file)?;
    enforce_workspace(&canonical)?;
    let lock = lock_path_for(&canonical);

    // Reuse: a live preview for this file already runs (AC-06).
    if let Some(entry) = load_entry(&lock) {
        if pid_alive(entry.pid) && entry.partial_rendering == Some(req.partial_rendering) {
            // A supervisor torn down by a concurrent run may still hold the lock briefly; let it settle.
            std::thread::sleep(Duration::from_millis(150));
            let live = load_entry(&lock).filter(|fresh| {
                fresh.pid == entry.pid
                    && pid_alive(fresh.pid)
                    && fresh.supervisor_pid.is_none_or(pid_alive)
            });
            if let Some(live) = live {
                if live.url.is_empty() {
                    println!("Preview is starting for {} (pid {}).", canonical, live.pid);
                } else {
                    println!(
                        "Preview already running at {} (pid {}).",
                        live.url, live.pid
                    );
                    if req.open_browser {
                        open_browser_best_effort(&live.url);
                    }
                }
                return Ok(());
            }
        } else if pid_alive(entry.pid) {
            eprintln!(
                "typlark: restarting preview (pid {}) to apply partial_rendering={}",
                entry.pid, req.partial_rendering
            );
        }
        // Lock goes first so the dying supervisor sees it as intentional, not a crash to restart.
        remove_entry_if_owned(&lock, entry.pid);
        if pid_alive(entry.pid) {
            terminate_pid(entry.pid);
        }
    }

    // Single-instance guard: tinymist v0.15.12 `preview` binds FIXED ports
    // (23625/23626); a second instance panics with AddrInUse (verified probe,
    // BUILD_LOG.md). Refuse with E3 rather than crash (AC-07 blocked upstream).
    for (_, other) in list_live() {
        if other.file != canonical {
            eprintln!(
                "hint: a preview for {} (pid {}) already holds the port; stop it first: typlark stop \"{}\"",
                other.file, other.pid, other.file
            );
            return Err(TyplarkError::PortBusy);
        }
    }

    let stop = Arc::new((Mutex::new(false), Condvar::new()));
    {
        let handler_stop = stop.clone();
        let _ = ctrlc::set_handler(move || {
            if let Ok(mut g) = handler_stop.0.lock() {
                *g = true;
            }
            handler_stop.1.notify_all();
        });
    }

    let mut restarts: u32 = 0;
    loop {
        if is_stopped(&stop) {
            return Ok(());
        }
        let outcome = supervise_once(req, &canonical, &lock, &stop)?;
        match outcome {
            RunOutcome::Stopped => {
                // supervise_once already removed its own lock.
                return Ok(());
            }
            RunOutcome::ExitedClean => {
                remove_entry(&lock);
                return Ok(());
            }
            RunOutcome::IntentionalStop => {
                // Lock removed externally (`typlark stop`): do not restart.
                return Ok(());
            }
            RunOutcome::CrashedEarly { log_sample } => {
                if looks_like_bind_failure(&log_sample) {
                    remove_entry(&lock);
                    return Err(TyplarkError::PortBusy);
                }
                if restarts < MAX_AUTO_RESTARTS {
                    restarts += 1;
                    eprintln!("typlark: preview exited during startup; restarting ({restarts}/{MAX_AUTO_RESTARTS}) ...");
                    continue;
                }
                remove_entry(&lock);
                return Err(TyplarkError::PreviewCrashed {
                    file: canonical.clone(),
                });
            }
            RunOutcome::Crashed => {
                if restarts < MAX_AUTO_RESTARTS {
                    restarts += 1;
                    eprintln!("typlark: preview stopped unexpectedly; restarting ({restarts}/{MAX_AUTO_RESTARTS}) ...");
                    continue;
                }
                remove_entry(&lock);
                return Err(TyplarkError::PreviewCrashed {
                    file: canonical.clone(),
                });
            }
        }
    }
}

enum RunOutcome {
    Stopped,
    ExitedClean,
    IntentionalStop,
    CrashedEarly { log_sample: String },
    Crashed,
}

fn canonical_file(file: &Path) -> Result<String, TyplarkError> {
    std::fs::canonicalize(file)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|_| TyplarkError::Other(format!("file not found: {}", file.display())))
}

/// E5: when Zed tells us the worktree root, the file must live under it.
fn enforce_workspace(canonical: &str) -> Result<(), TyplarkError> {
    let Ok(root) = std::env::var("ZED_WORKTREE_ROOT") else {
        return Ok(());
    };
    if root.is_empty() {
        return Ok(());
    }
    let canonical_root = std::fs::canonicalize(&root).map(|p| p.to_string_lossy().to_string());
    let under = match canonical_root {
        Ok(r) => canonical == r || canonical.starts_with(format!("{r}/").as_str()),
        Err(_) => canonical.starts_with(root.as_str()),
    };
    if under {
        Ok(())
    } else {
        Err(TyplarkError::OutsideWorkspace {
            file: canonical.to_string(),
        })
    }
}

/// Spawn once and supervise until exit or stop request.
fn supervise_once(
    req: &PreviewRequest,
    canonical: &str,
    lock: &Path,
    stop: &(Mutex<bool>, Condvar),
) -> Result<RunOutcome, TyplarkError> {
    let mut child = spawn_tinymist(req, canonical)?;
    let pid = child.id();
    store_entry(
        lock,
        &PreviewEntry {
            file: canonical.to_string(),
            pid,
            url: String::new(),
            started_unix: now_unix(),
            partial_rendering: Some(req.partial_rendering),
            supervisor_pid: Some(std::process::id()),
        },
    )
    .map_err(TyplarkError::Other)?;

    // Forward tinymist's stderr (its log channel) through a reader thread.
    let stderr = child.stderr.take();
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        if let Some(stderr) = stderr {
            let reader = std::io::BufReader::new(stderr);
            for line in reader.lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        }
    });

    let mut url = String::new();
    let mut stored_url = String::new();
    let mut browser_done = false;
    let mut early_log = String::new();
    let start = Instant::now();
    let url_timeout = Duration::from_secs(60);

    loop {
        if is_stopped(stop) {
            remove_entry_if_owned(lock, pid);
            kill_child(&mut child);
            let _ = child.wait();
            return Ok(RunOutcome::Stopped);
        }
        // Drain available log lines (echo to our stderr so the Zed task pane shows them).
        while let Ok(line) = rx.try_recv() {
            eprintln!("{line}");
            if url.is_empty() {
                if early_log.len() < 8192 {
                    early_log.push_str(&line);
                    early_log.push('\n');
                }
                // Data-plane lines arriving later still win via the branch below.
                if let Some(found) = parse_preview_url(&line, None) {
                    url = found;
                }
            } else if let Some(better) = parse_preview_url(&line, Some(url.clone())) {
                url = better;
            }
        }
        // Store the lock only when the URL is new: re-storing every iteration
        // would resurrect the lock after `typlark stop` removes it and turn an
        // intentional stop into a crash-restart.
        if !url.is_empty() && stored_url != url {
            stored_url = url.clone();
            store_entry(
                lock,
                &PreviewEntry {
                    file: canonical.to_string(),
                    pid,
                    url: url.clone(),
                    started_unix: now_unix(),
                    partial_rendering: Some(req.partial_rendering),
                    supervisor_pid: Some(std::process::id()),
                },
            )
            .map_err(TyplarkError::Other)?;
        }
        if !url.is_empty() && !browser_done {
            browser_done = true;
            println!("Preview at {url}");
            if req.open_browser {
                if let Err(e) = open_browser(&url) {
                    // E6: preview keeps running; user opens the URL manually.
                    eprintln!("typlark: [E6] {e}");
                }
            }
        } else if url.is_empty() && start.elapsed() > url_timeout {
            remove_entry_if_owned(lock, pid);
            kill_child(&mut child);
            let _ = child.wait();
            return Err(TyplarkError::Other(
                "timed out waiting for the preview URL; see tinymist output above".to_string(),
            ));
        }
        match child
            .try_wait()
            .map_err(|e| TyplarkError::Other(format!("wait: {e}")))?
        {
            None => {
                let _ = wait_or_stop(stop, Duration::from_millis(150));
            }
            Some(status) => {
                // Drain remaining lines for the failure sample.
                while let Ok(line) = rx.try_recv() {
                    eprintln!("{line}");
                    if early_log.len() < 8192 {
                        early_log.push_str(&line);
                        early_log.push('\n');
                    }
                }
                if is_stopped(stop) || !load_entry(lock).is_some_and(|e| e.pid == pid) {
                    return Ok(RunOutcome::IntentionalStop);
                }
                if status.success() {
                    // tinymist exiting 0 on its own: clean end, do not restart-loop.
                    if load_entry(lock).is_some() {
                        return Ok(RunOutcome::ExitedClean);
                    }
                    return Ok(RunOutcome::IntentionalStop);
                }
                if url.is_empty() {
                    return Ok(RunOutcome::CrashedEarly {
                        log_sample: early_log,
                    });
                }
                return Ok(RunOutcome::Crashed);
            }
        }
    }
}

/// Argument vector for `tinymist preview`, factored out for testing.
fn preview_argv(canonical: &str, partial_rendering: bool, verbose_upstream: bool) -> Vec<String> {
    let mut args = vec![
        "preview".to_string(),
        canonical.to_string(),
        "--no-open".to_string(),
        "--partial-rendering".to_string(),
        if partial_rendering {
            "true".to_string()
        } else {
            "false".to_string()
        },
    ];
    if verbose_upstream {
        args.push("--verbose".to_string());
    }
    args
}

fn spawn_tinymist(req: &PreviewRequest, canonical: &str) -> Result<Child, TyplarkError> {
    // Note: `--no-open` always: Typlark opens the browser itself so E6 (opener
    // failure with URL) is detectable; tinymist's internal open is opaque.
    // `TYPLARK_VERBOSE_UPSTREAM=1` adds tinymist `--verbose` (per-compile log
    // lines; used by tests and debugging, off by default to keep task output quiet).
    let mut cmd = Command::new(&req.tinymist);
    // Partial rendering sends only the visible part of the document over the
    // data plane, which keeps scroll frame rates up on long documents.
    let verbose = std::env::var("TYPLARK_VERBOSE_UPSTREAM").is_ok();
    for arg in preview_argv(canonical, req.partial_rendering, verbose) {
        cmd.arg(arg);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                TyplarkError::TinymistNotFound
            } else {
                TyplarkError::Other(format!("cannot start tinymist: {e}"))
            }
        })
}

fn kill_child(child: &mut Child) {
    // Best effort; the process may already be gone.
    let _ = child.kill();
}

fn is_stopped(stop: &(Mutex<bool>, Condvar)) -> bool {
    stop.0.lock().map(|g| *g).unwrap_or(false)
}

fn wait_or_stop(stop: &(Mutex<bool>, Condvar), dur: Duration) -> bool {
    let Ok(guard) = stop.0.lock() else {
        std::thread::sleep(dur);
        return false;
    };
    if *guard {
        return true;
    }
    match stop.1.wait_timeout(guard, dur) {
        Ok((g, _)) => *g,
        Err(_) => false,
    }
}

/// Remove the lock only if this supervisor still owns it (a newer run may have replaced it).
fn remove_entry_if_owned(lock: &Path, pid: u32) {
    if load_entry(lock).is_some_and(|e| e.pid == pid) {
        remove_entry(lock);
    }
}

/// Extract the user-facing preview URL from tinymist log lines.
/// Prefers the data-plane line (verified to serve the page); falls back to the
/// generic "listening on" URL. `current` lets a later data-plane line win.
pub fn parse_preview_url(line: &str, current: Option<String>) -> Option<String> {
    const DATA_MARK: &str = "Data plane server listening on:";
    if let Some(idx) = line.find(DATA_MARK) {
        let addr = line[idx + DATA_MARK.len()..].trim();
        let addr = addr.trim_end_matches(|c: char| c.is_whitespace() || c == '/');
        if !addr.is_empty() {
            return Some(format!("http://{addr}/"));
        }
    }
    if current.as_ref().is_some_and(|u| !u.is_empty()) {
        return current;
    }
    const LISTEN_MARK: &str = "preview server listening on ";
    if let Some(idx) = line.find(LISTEN_MARK) {
        let rest = line[idx + LISTEN_MARK.len()..].trim();
        let token: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
        if token.starts_with("http://") || token.starts_with("https://") {
            return Some(token);
        }
    }
    current
}

/// Open a URL in the default browser. `$TYPLARK_OPENER` overrides the platform
/// opener (used by tests; power-user escape hatch).
pub fn open_browser(url: &str) -> Result<(), TyplarkError> {
    let opener = std::env::var("TYPLARK_OPENER").unwrap_or_else(|_| default_opener().to_string());
    let (cmd, args): (&str, Vec<&str>) = if opener == "open" {
        ("open", vec![url])
    } else if opener == "xdg-open" {
        ("xdg-open", vec![url])
    } else if opener.contains(' ') {
        // Escape hatch with args, e.g. "firefox --new-tab".
        let mut parts = opener.split_whitespace();
        let first = parts.next().unwrap_or(opener.as_str());
        let mut rest: Vec<&str> = parts.collect();
        rest.push(url);
        (first, rest)
    } else {
        (opener.as_str(), vec![url])
    };
    let status = Command::new(cmd)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| TyplarkError::BrowserFailed {
            url: url.to_string(),
            detail: e.to_string(),
        })?;
    if status.success() {
        Ok(())
    } else {
        Err(TyplarkError::BrowserFailed {
            url: url.to_string(),
            detail: format!("exit {}", status.code().unwrap_or(-1)),
        })
    }
}

fn open_browser_best_effort(url: &str) {
    if let Err(e) = open_browser(url) {
        eprintln!("typlark: [E6] {e}");
    }
}

fn default_opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(target_os = "windows") {
        "explorer"
    } else {
        "xdg-open"
    }
}

/// Stop one preview (by file) or all. Removes the lock first so the supervisor
/// treats the death as intentional and does not restart (no E4).
pub fn stop_previews(file: Option<&Path>, all: bool) -> Result<Vec<String>, String> {
    let mut stopped = Vec::new();
    if all {
        for (lock, entry) in list_live() {
            remove_entry(&lock);
            terminate_pid(entry.pid);
            stopped.push(format!("{} (pid {})", entry.file, entry.pid));
        }
        // Also sweep dead locks list_live already reaped; nothing more to do.
        return Ok(stopped);
    }
    let Some(file) = file else {
        return Err("specify a file or --all".to_string());
    };
    let canonical = std::fs::canonicalize(file)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(|_| format!("file not found: {}", file.display()))?;
    let lock = lock_path_for(&canonical);
    match load_entry(&lock) {
        Some(entry) if pid_alive(entry.pid) => {
            remove_entry(&lock);
            terminate_pid(entry.pid);
            stopped.push(format!("{} (pid {})", entry.file, entry.pid));
        }
        _ => {
            remove_entry(&lock);
        }
    }
    Ok(stopped)
}

fn terminate_pid(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(unix)]
    {
        unsafe {
            libc::kill(pid as libc::pid_t, libc::SIGTERM);
        }
        let start = Instant::now();
        while pid_alive(pid) && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(100));
        }
        if pid_alive(pid) {
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGKILL);
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // Captured from tinymist v0.15.12 (BUILD_LOG.md probe).
    #[test]
    fn url_parse_prefers_data_plane() {
        let mut current = None;
        current = parse_preview_url(
            "[INFO] preview server listening on http://127.0.0.1:23626",
            current,
        );
        assert_eq!(current.clone().unwrap(), "http://127.0.0.1:23626");
        current = parse_preview_url(
            "[INFO] Data plane server listening on: 127.0.0.1:23625",
            current,
        );
        assert_eq!(current.unwrap(), "http://127.0.0.1:23625/");
    }

    #[test]
    fn spawn_args_carry_partial_rendering_flag() {
        let on = super::preview_argv("/x/a.typ", true, false);
        let off = super::preview_argv("/x/a.typ", false, false);
        let verbose = super::preview_argv("/x/a.typ", true, true);
        assert_eq!(
            on,
            vec![
                "preview",
                "/x/a.typ",
                "--no-open",
                "--partial-rendering",
                "true"
            ]
        );
        assert!(off.contains(&"false".to_string()));
        assert!(verbose.contains(&"--verbose".to_string()));
        assert!(!on.contains(&"--verbose".to_string()));
    }

    #[test]
    fn url_parse_ignores_noise() {
        assert_eq!(
            parse_preview_url("NotifyActor: start watching files...", None),
            None
        );
        assert_eq!(parse_preview_url("", None), None);
    }

    #[test]
    fn opener_failure_is_e6_with_url() {
        std::env::set_var("TYPLARK_OPENER", "false");
        let err = open_browser("http://127.0.0.1:9/").unwrap_err();
        std::env::remove_var("TYPLARK_OPENER");
        assert_eq!(err.code(), "E6");
        assert!(err.to_string().contains("http://127.0.0.1:9/"));
    }
}
