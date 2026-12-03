#![cfg(unix)]
#![allow(clippy::unwrap_used)]
#![allow(clippy::expect_used)]
//! Integration tests mapped to PRD acceptance criteria (see ACCEPTANCE.md).
//! A fake tinymist shell stub covers lifecycle/error paths; one test uses the
//! real pinned tinymist when available (else it skips with a notice).
use assert_cmd::Command as AssertCommand;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tempfile::TempDir;

fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_typlark"))
}

fn base_env(cmd: &mut Command, tmp: &TempDir) {
    cmd.env("TYPLARK_REGISTRY", tmp.path().join("reg"))
        .env("TYPLARK_CACHE", tmp.path().join("cache"))
        .env("TYPLARK_CONFIG", tmp.path().join("nonexistent.toml"))
        .env("TYPLARK_OPENER", "true")
        .env_remove("TYPLARK_TINYMIST_PATH")
        .env_remove("ZED_WORKTREE_ROOT")
        .env_remove("TYPLARK_OFFLINE")
        .env_remove("FAKE_MODE")
        .env_remove("FAKE_VERSION")
        .env_remove("FAKE_PORT");
}

/// Best-effort `stop --all` on drop so a failed test leaves no stub sleeping.
struct Guard {
    reg: PathBuf,
}
impl Drop for Guard {
    fn drop(&mut self) {
        let _ = Command::new(bin())
            .arg("stop")
            .arg("--all")
            .env("TYPLARK_REGISTRY", &self.reg)
            .env("TYPLARK_CONFIG", "/nonexistent-typlark.toml")
            .output();
    }
}

const STUB: &str = r#"#!/bin/sh
if [ "$1" = "--version" ]; then
  echo "tinymist"
  echo "Build Git Describe:  v${FAKE_VERSION:-0.15.12}"
  exit 0
fi
if [ "$1" = "preview" ]; then
  if [ "$FAKE_MODE" = "crash" ]; then echo "fake: boom" >&2; exit 1; fi
  if [ "$FAKE_MODE" = "bindfail" ]; then echo "fake: Address already in use" >&2; exit 1; fi
  PORT="${FAKE_PORT:-29251}"
  echo "[fake] preview server listening on http://127.0.0.1:$PORT" >&2
  echo "[fake] Data plane server listening on: 127.0.0.1:$PORT" >&2
  exec sleep 300
fi
echo "fake: unknown args $*" >&2; exit 2
"#;

fn write_stub(dir: &Path) -> PathBuf {
    let p = dir.join("fake-tinymist");
    std::fs::write(&p, STUB).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn write_doc(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, body).unwrap();
    p
}

fn run_list(reg: &Path) -> String {
    let out = Command::new(bin())
        .arg("list")
        .env("TYPLARK_REGISTRY", reg)
        .env("TYPLARK_CONFIG", "/nonexistent-typlark.toml")
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn run_stop_all(reg: &Path) -> String {
    let out = Command::new(bin())
        .arg("stop")
        .arg("--all")
        .env("TYPLARK_REGISTRY", reg)
        .env("TYPLARK_CONFIG", "/nonexistent-typlark.toml")
        .output()
        .unwrap();
    assert!(out.status.success());
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// Spawned supervisor with both pipes drained on threads (real deadlines).
struct Spawned {
    child: Child,
    stderr_lines: Arc<Mutex<Vec<String>>>,
    stdout_rx: std::sync::mpsc::Receiver<String>,
}

fn spawn_preview(file: &Path, tmp: &TempDir, extra: &[(&str, &str)]) -> Spawned {
    let mut cmd = Command::new(bin());
    base_env(&mut cmd, tmp);
    cmd.arg("preview").arg(file);
    for (k, v) in extra {
        cmd.env(k, v);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let stderr_lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    {
        let lines = stderr_lines.clone();
        let err = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(err).lines().map_while(Result::ok) {
                lines.lock().unwrap().push(line);
            }
        });
    }
    let (tx, rx) = std::sync::mpsc::channel();
    {
        let out = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
    }
    Spawned {
        child,
        stderr_lines,
        stdout_rx: rx,
    }
}

/// Read stdout until a line contains `needle` (or timeout). Returns that line.
fn wait_stdout(sp: &mut Spawned, needle: &str, timeout: Duration) -> String {
    let start = Instant::now();
    loop {
        let remain = timeout.saturating_sub(start.elapsed());
        if remain.is_zero() {
            let err = sp.stderr_lines.lock().unwrap().join("\n");
            panic!("timed out waiting for `{needle}` in preview stdout. stderr:\n{err}");
        }
        match sp.stdout_rx.recv_timeout(remain) {
            Ok(line) => {
                if line.contains(needle) {
                    return line.trim().to_string();
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => {
                let err = sp.stderr_lines.lock().unwrap().join("\n");
                panic!("preview exited before `{needle}`. stderr:\n{err}");
            }
        }
    }
}

fn parse_pid(s: &str) -> u32 {
    let i = s.find("(pid ").unwrap() + 5;
    s[i..].split(')').next().unwrap().parse().unwrap()
}

// AC-20: E1 shown when tinymist is missing (empty PATH, offline, empty cache).
#[test]
fn e1_missing_binary() {
    let tmp = TempDir::new().unwrap();
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let mut cmd = AssertCommand::new(bin());
    cmd.arg("preview")
        .arg(&doc)
        .env("TYPLARK_REGISTRY", tmp.path().join("reg"))
        .env("TYPLARK_CACHE", tmp.path().join("cache"))
        .env("TYPLARK_CONFIG", tmp.path().join("nonexistent.toml"))
        .env("TYPLARK_OFFLINE", "1")
        .env("PATH", "/nonexistent-typlark-path")
        .env_remove("TYPLARK_TINYMIST_PATH");
    cmd.assert().failure().stderr(predicates::str::contains(
        "tinymist not found. Install it or set typst_preview.tinymist_path.",
    ));
}

// AC-24: E5 for a file outside the Zed worktree; no process starts.
#[test]
fn e5_outside_workspace() {
    let tmp = TempDir::new().unwrap();
    let proj = tmp.path().join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    let elsewhere = tmp.path().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let doc = write_doc(&elsewhere, "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let mut cmd = AssertCommand::new(bin());
    cmd.arg("preview")
        .arg(&doc)
        .env("TYPLARK_REGISTRY", tmp.path().join("reg"))
        .env("TYPLARK_CACHE", tmp.path().join("cache"))
        .env("TYPLARK_CONFIG", tmp.path().join("nonexistent.toml"))
        .env("TYPLARK_TINYMIST_PATH", &stub)
        .env("ZED_WORKTREE_ROOT", &proj);
    cmd.assert().failure().stderr(predicates::str::contains(
        "Open this file in a Zed project to preview it.",
    ));
    // No lock file => no process was started.
    let reg = tmp.path().join("reg");
    let leftovers = std::fs::read_dir(&reg).map(|r| r.count()).unwrap_or(0);
    assert_eq!(leftovers, 0);
}

// AC-21: E2 warning on version mismatch, preview still starts.
#[test]
fn e2_version_mismatch_warns_but_starts() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let mut sp = spawn_preview(
        &doc,
        &tmp,
        &[
            ("TYPLARK_TINYMIST_PATH", stub.to_str().unwrap()),
            ("FAKE_VERSION", "0.0.0"),
        ],
    );
    let marker = wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));
    assert!(marker.contains("http://127.0.0.1:29251/"));
    run_stop_all(&tmp.path().join("reg"));
    let _ = sp.child.wait();
    let err = sp.stderr_lines.lock().unwrap().join("\n");
    assert!(
        err.contains("0.0.0 found") && err.contains("expects 0.15.12"),
        "E2 missing in:\n{err}"
    );
}

// AC-06: second open of the same file reuses the one process.
#[test]
fn reuse_same_file_single_process() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let stub = stub.to_str().unwrap().to_string();
    let mut sp = spawn_preview(&doc, &tmp, &[("TYPLARK_TINYMIST_PATH", &stub)]);
    let first = wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));
    assert!(first.contains("http://127.0.0.1:29251/"));

    let mut cmd = Command::new(bin());
    base_env(&mut cmd, &tmp);
    cmd.arg("preview")
        .arg(&doc)
        .env("TYPLARK_TINYMIST_PATH", &stub);
    let out = cmd.output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("already running"), "got: {stdout}");

    // Exactly one live entry, same pid in both reports.
    let list = run_list(&tmp.path().join("reg"));
    let lines: Vec<&str> = list.lines().collect();
    assert_eq!(lines.len(), 1, "list: {list}");
    assert_eq!(parse_pid(&stdout), parse_pid(lines[0]));

    run_stop_all(&tmp.path().join("reg"));
    let _ = sp.child.wait();
}

// AC-08: stopping removes the process, the lock, and ends the supervisor cleanly.
#[test]
fn stop_removes_process_and_lock() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let mut sp = spawn_preview(
        &doc,
        &tmp,
        &[("TYPLARK_TINYMIST_PATH", stub.to_str().unwrap())],
    );
    wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));

    let mut cmd = Command::new(bin());
    base_env(&mut cmd, &tmp);
    cmd.arg("stop").arg(&doc);
    let out = cmd.output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("Stopped"), "got: {stdout}");

    assert_eq!(
        run_list(&tmp.path().join("reg")).trim(),
        "No running previews."
    );
    let status = sp.child.wait().unwrap();
    assert!(
        status.success(),
        "supervisor should exit 0 on intentional stop"
    );
}

// AC-25: E6 names the URL when the browser opener fails; preview keeps running.
#[test]
fn e6_opener_failure_keeps_running() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let mut sp = spawn_preview(
        &doc,
        &tmp,
        &[
            ("TYPLARK_TINYMIST_PATH", stub.to_str().unwrap()),
            ("TYPLARK_OPENER", "false"),
        ],
    );
    wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));
    // Still live.
    assert!(run_list(&tmp.path().join("reg")).contains("a.typ"));
    run_stop_all(&tmp.path().join("reg"));
    let _ = sp.child.wait();
    let err = sp.stderr_lines.lock().unwrap().join("\n");
    assert!(err.contains("[E6]"), "E6 missing in:\n{err}");
    assert!(
        err.contains("http://127.0.0.1:29251/"),
        "URL missing in:\n{err}"
    );
}

// AC-23: crash => 3 automatic restarts, then E4 stop notice.
#[test]
fn e4_crash_restarts_three_times_then_stops() {
    let tmp = TempDir::new().unwrap();
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let mut cmd = AssertCommand::new(bin());
    cmd.arg("preview")
        .arg(&doc)
        .env("TYPLARK_REGISTRY", tmp.path().join("reg"))
        .env("TYPLARK_CACHE", tmp.path().join("cache"))
        .env("TYPLARK_CONFIG", tmp.path().join("nonexistent.toml"))
        .env("TYPLARK_OPENER", "true")
        .env("TYPLARK_TINYMIST_PATH", &stub)
        .env("FAKE_MODE", "crash");
    let assert = cmd.assert().failure();
    let err = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(err.contains("restarting (1/3)"), "in:\n{err}");
    assert!(err.contains("restarting (2/3)"), "in:\n{err}");
    assert!(err.contains("restarting (3/3)"), "in:\n{err}");
    assert!(
        !err.contains("restarting (4/3)"),
        "must stop at 3, in:\n{err}"
    );
    assert!(
        err.contains("Preview stopped unexpectedly"),
        "E4 missing in:\n{err}"
    );
}

// AC-22a: bind failure maps to E3 immediately (no restart loop).
#[test]
fn e3_bind_failure_message() {
    let tmp = TempDir::new().unwrap();
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let mut cmd = AssertCommand::new(bin());
    cmd.arg("preview")
        .arg(&doc)
        .env("TYPLARK_REGISTRY", tmp.path().join("reg"))
        .env("TYPLARK_CACHE", tmp.path().join("cache"))
        .env("TYPLARK_CONFIG", tmp.path().join("nonexistent.toml"))
        .env("TYPLARK_OPENER", "true")
        .env("TYPLARK_TINYMIST_PATH", &stub)
        .env("FAKE_MODE", "bindfail");
    let assert = cmd.assert().failure();
    let err = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(
        err.contains("Could not start preview server. Another process may be using the port."),
        "E3 missing in:\n{err}"
    );
    assert!(
        !err.contains("restarting"),
        "E3 must not restart, in:\n{err}"
    );
}

// AC-22b: a second file is refused with E3 while one preview holds the port
// (tinymist CLI uses fixed ports; AC-07 blocked upstream — see DECISIONS.md).
#[test]
fn e3_second_file_refused_with_hint() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let a = write_doc(tmp.path(), "a.typ", "= A\n");
    let b = write_doc(tmp.path(), "b.typ", "= B\n");
    let stub = write_stub(tmp.path());
    let stub = stub.to_str().unwrap().to_string();
    let mut sp = spawn_preview(&a, &tmp, &[("TYPLARK_TINYMIST_PATH", &stub)]);
    wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));

    let mut cmd = AssertCommand::new(bin());
    cmd.arg("preview")
        .arg(&b)
        .env("TYPLARK_REGISTRY", tmp.path().join("reg"))
        .env("TYPLARK_CACHE", tmp.path().join("cache"))
        .env("TYPLARK_CONFIG", tmp.path().join("nonexistent.toml"))
        .env("TYPLARK_OPENER", "true")
        .env("TYPLARK_TINYMIST_PATH", &stub);
    let assert = cmd.assert().failure();
    let err = String::from_utf8_lossy(&assert.get_output().stderr).to_string();
    assert!(
        err.contains("Could not start preview server. Another process may be using the port."),
        "E3 missing in:\n{err}"
    );
    assert!(
        err.contains("a.typ"),
        "hint should name the running file, in:\n{err}"
    );
    // First preview untouched.
    assert!(run_list(&tmp.path().join("reg")).contains("a.typ"));
    run_stop_all(&tmp.path().join("reg"));
    let _ = sp.child.wait();
}

// AC-12: config tinymist_path overrides PATH lookup (PATH scrubbed + offline here).
#[test]
fn config_tinymist_path_overrides_lookup() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let cfg = tmp.path().join("typlark.toml");
    std::fs::write(
        &cfg,
        format!("[preview]\ntinymist_path = \"{}\"\n", stub.display()),
    )
    .unwrap();
    // Offline: no download fallback possible. The stub's fake port in the marker
    // proves the configured path won (a PATH binary would print tinymist ports).
    let mut sp = spawn_preview(
        &doc,
        &tmp,
        &[
            ("TYPLARK_CONFIG", cfg.to_str().unwrap()),
            ("TYPLARK_OFFLINE", "1"),
        ],
    );
    let marker = wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));
    assert!(marker.contains("http://127.0.0.1:29251/"));
    run_stop_all(&tmp.path().join("reg"));
    let _ = sp.child.wait();
}

// AC-11: syntax_only is warned + ignored (`tinymist preview` offers no such
// flag — it is an LSP-layer option). Locks the documented behavior.
#[test]
fn syntax_only_warns_and_ignores() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let cfg = tmp.path().join("typlark.toml");
    std::fs::write(
        &cfg,
        format!(
            "[preview]\ntinymist_path = \"{}\"\nsyntax_only = true\n",
            stub.display()
        ),
    )
    .unwrap();
    let mut sp = spawn_preview(&doc, &tmp, &[("TYPLARK_CONFIG", cfg.to_str().unwrap())]);
    let marker = wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));
    assert!(marker.contains("http://127.0.0.1:29251/"));
    run_stop_all(&tmp.path().join("reg"));
    let _ = sp.child.wait();
    let err = sp.stderr_lines.lock().unwrap().join("\n");
    assert!(
        err.contains("syntax-only") && err.contains("ignoring"),
        "warn-and-ignore note missing in:\n{err}"
    );
}

// A live preview started with a different partial_rendering setting is restarted.
#[test]
fn restarts_stale_preview_when_partial_rendering_differs() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let cfg = tmp.path().join("typlark.toml");
    std::fs::write(
        &cfg,
        format!(
            "[preview]\ntinymist_path = \"{}\"\npartial_rendering = false\n",
            stub.display()
        ),
    )
    .unwrap();
    let mut sp1 = spawn_preview(&doc, &tmp, &[("TYPLARK_CONFIG", cfg.to_str().unwrap())]);
    wait_stdout(&mut sp1, "Preview at", Duration::from_secs(20));
    let pid1 = parse_pid(&run_list(&tmp.path().join("reg")));

    let mut sp2 = spawn_preview(
        &doc,
        &tmp,
        &[("TYPLARK_TINYMIST_PATH", stub.to_str().unwrap())],
    );
    wait_stdout(&mut sp2, "Preview at", Duration::from_secs(20));
    let list = run_list(&tmp.path().join("reg"));
    let pid2 = parse_pid(&list);
    assert_ne!(pid1, pid2, "preview was not restarted");
    assert_eq!(list.lines().count(), 1, "list: {list}");
    assert!(list.contains(&pid2.to_string()), "list: {list}");

    let status1 = sp1.child.wait().unwrap();
    assert!(status1.success(), "old supervisor should exit 0");

    run_stop_all(&tmp.path().join("reg"));
    let _ = sp2.child.wait();
}

// SIGTERM to typlark stops tinymist and removes the lock (no orphaned preview).
#[test]
fn sigterm_stops_child_and_removes_lock() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let mut sp = spawn_preview(
        &doc,
        &tmp,
        &[("TYPLARK_TINYMIST_PATH", stub.to_str().unwrap())],
    );
    wait_stdout(&mut sp, "Preview at", Duration::from_secs(20));

    Command::new("kill")
        .args(["-TERM", &sp.child.id().to_string()])
        .status()
        .unwrap();
    let status = sp.child.wait().unwrap();
    assert!(status.success(), "supervisor should exit 0 on SIGTERM");
    assert_eq!(
        run_list(&tmp.path().join("reg")).trim(),
        "No running previews."
    );
}

// Zed re-runs the task: SIGTERM to the old run plus an immediate respawn must
// start a fresh preview, not falsely reuse the dying one.
#[test]
fn concurrent_sigterm_and_respawn_starts_fresh_preview() {
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "a.typ", "= Hi\n");
    let stub = write_stub(tmp.path());
    let stub = stub.to_str().unwrap().to_string();
    let mut sp1 = spawn_preview(&doc, &tmp, &[("TYPLARK_TINYMIST_PATH", &stub)]);
    wait_stdout(&mut sp1, "Preview at", Duration::from_secs(20));
    let pid1 = parse_pid(&run_list(&tmp.path().join("reg")));

    Command::new("kill")
        .args(["-TERM", &sp1.child.id().to_string()])
        .status()
        .unwrap();
    let mut sp2 = spawn_preview(&doc, &tmp, &[("TYPLARK_TINYMIST_PATH", &stub)]);
    wait_stdout(&mut sp2, "Preview at", Duration::from_secs(20));

    let list = run_list(&tmp.path().join("reg"));
    let pid2 = parse_pid(&list);
    assert_ne!(pid1, pid2, "respawn reused the dying preview");
    assert_eq!(list.lines().count(), 1, "list: {list}");

    let status1 = sp1.child.wait().unwrap();
    assert!(status1.success(), "old supervisor should exit 0 on SIGTERM");

    run_stop_all(&tmp.path().join("reg"));
    let _ = sp2.child.wait();
}

// ---- real tinymist coverage (AC-03/04/05/10/33) ----

fn find_real_tinymist() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("TYPLARK_TEST_TINYMIST") {
        if Path::new(&p).is_file() {
            return Some(PathBuf::from(p));
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join("tinymist"))
            .find(|c| c.is_file())
    })
}

/// Minimal blocking GET for http://host:port/ URLs (test helper, no deps).
fn http_get(url: &str) -> Option<(u16, Vec<u8>)> {
    let rest = url.strip_prefix("http://")?;
    let (hostport, _) = rest.split_once('/')?;
    let (host, port) = hostport.split_once(':')?;
    let port: u16 = port.parse().ok()?;
    let sock = format!("{host}:{port}").to_socket_addrs().ok()?.next()?;
    let mut stream = TcpStream::connect_timeout(&sock, Duration::from_secs(3)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    write!(
        stream,
        "GET / HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    let head_end = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&raw[..head_end]).to_string();
    let code: u16 = head.split_whitespace().nth(1)?.parse().ok()?;
    Some((code, raw[head_end + 4..].to_vec()))
}

// ---- headless-chrome pixel proofs (AC-03/04/05) ----

fn find_chrome() -> Option<PathBuf> {
    for c in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
    ] {
        if Path::new(c).is_file() {
            return Some(PathBuf::from(c));
        }
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths).find_map(|d| {
            ["google-chrome", "chromium", "chromium-browser"]
                .iter()
                .map(|b| d.join(b))
                .find(|c| c.is_file())
        })
    })
}

/// Screenshot `url` headless (real-time mode: no virtual-time budget, so the
/// WS-driven canvas actually paints). Returns the PNG path.
fn screenshot(chrome: &Path, url: &str, path: &Path, profile: &Path) {
    let out = Command::new(chrome)
        .args([
            "--headless=new",
            "--disable-gpu",
            "--no-first-run",
            "--no-default-browser-check",
            "--hide-scrollbars",
            &format!("--user-data-dir={}", profile.display()),
            &format!("--screenshot={}", path.display()),
            "--window-size=1280,800",
            "--timeout=30000",
            url,
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success() && path.is_file(),
        "chrome screenshot failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct PngStats {
    width: u32,
    height: u32,
    luma_std: f64,
    #[allow(dead_code)]
    luma_mean: f64,
}

fn png_stats(path: &Path) -> PngStats {
    let img = image::open(path).unwrap().to_luma8();
    let (w, h) = (img.width(), img.height());
    // Sample every 4th pixel for speed.
    let mut n = 0u64;
    let mut sum = 0u64;
    let mut sumsq = 0u64;
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            let v = img.get_pixel(x, y)[0] as u64;
            n += 1;
            sum += v;
            sumsq += v * v;
        }
    }
    let mean = sum as f64 / n as f64;
    let var = sumsq as f64 / n as f64 - mean * mean;
    PngStats {
        width: w,
        height: h,
        luma_std: var.max(0.0).sqrt(),
        luma_mean: mean,
    }
}

/// Fraction of sampled pixels differing by more than 12 grey levels.
fn png_diff_frac(a: &Path, b: &Path) -> f64 {
    let ia = image::open(a).unwrap().to_luma8();
    let ib = image::open(b).unwrap().to_luma8();
    assert_eq!((ia.width(), ia.height()), (ib.width(), ib.height()));
    let (w, h) = (ia.width(), ia.height());
    let mut diff = 0u64;
    let mut n = 0u64;
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            n += 1;
            let d = ia.get_pixel(x, y)[0].abs_diff(ib.get_pixel(x, y)[0]);
            if d > 12 {
                diff += 1;
            }
        }
    }
    diff as f64 / n as f64
}

/// Screenshot until pixels differ from `prev` (paint lags the compile log by a
/// WS round-trip). Returns the final diff fraction; panics on timeout.
fn screenshot_until_changed(
    chrome: &Path,
    url: &str,
    prev: &Path,
    next: &Path,
    profile: &Path,
    timeout: Duration,
) -> f64 {
    let start = Instant::now();
    loop {
        screenshot(chrome, url, next, profile);
        let frac = png_diff_frac(prev, next);
        if frac > 0.0002 {
            return frac;
        }
        if start.elapsed() > timeout {
            panic!("pixels unchanged {frac} after {timeout:?}");
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn count_compiles(sp: &Spawned) -> usize {
    sp.stderr_lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("compilation succeeded"))
        .count()
}

fn wait_for_compile(sp: &Spawned, before: usize, timeout: Duration) -> Duration {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if count_compiles(sp) > before {
            return start.elapsed();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("no recompile within {timeout:?} after save");
}

#[test]
fn real_tinymist_serves_renders_and_updates() {
    let Some(tinymist) = find_real_tinymist() else {
        eprintln!("SKIP: no tinymist on PATH and TYPLARK_TEST_TINYMIST unset");
        return;
    };
    let chrome = find_chrome();
    if chrome.is_none() {
        eprintln!("SKIP pixel proofs: no Chrome/Chromium found");
    }
    let tmp = TempDir::new().unwrap();
    let _guard = Guard {
        reg: tmp.path().join("reg"),
    };
    let doc = write_doc(tmp.path(), "doc.typ", "= Hello Typlark\n\n#lorem(40)\n");
    let mut sp = spawn_preview(
        &doc,
        &tmp,
        &[
            ("TYPLARK_TINYMIST_PATH", tinymist.to_str().unwrap()),
            ("TYPLARK_VERBOSE_UPSTREAM", "1"),
        ],
    );
    let marker = wait_stdout(&mut sp, "Preview at", Duration::from_secs(60));
    let url = marker.split_whitespace().last().unwrap().to_string();
    assert!(
        url.starts_with("http://127.0.0.1:"),
        "localhost only: {url}"
    );

    // AC-03 automated: 200 + tinymist frontend shell (doc pixels arrive over
    // WebSocket, so HTTP text checks cannot apply; pixels are proven below).
    let (code, body) = http_get(&url).expect("GET preview");
    assert_eq!(code, 200);
    assert!(
        body.len() > 50_000,
        "page suspiciously small: {}",
        body.len()
    );
    let shell = String::from_utf8_lossy(&body).to_string();
    for needle in ["typst-preview", "canvas", "<svg"] {
        assert!(shell.contains(needle), "shell lacks `{needle}`");
    }

    // AC-10: binds 127.0.0.1 only (lsof; skipped where unavailable).
    match Command::new("lsof").arg("-v").output() {
        Ok(_) => {
            let out = Command::new("lsof")
                .args(["-iTCP", "-sTCP:LISTEN", "-P", "-n"])
                .output()
                .unwrap();
            let listen = String::from_utf8_lossy(&out.stdout).to_string();
            for line in listen.lines().filter(|l| l.contains("tinymist")) {
                assert!(line.contains("127.0.0.1"), "non-localhost bind: {line}");
            }
        }
        Err(_) => eprintln!("SKIP AC-10 lsof check: lsof missing"),
    }

    // AC-03 pixel proof + AC-04 end-to-end coupling: each save produces a
    // recompile log line AND changed pixels (validates the log signal used for
    // the 20 fast rounds below).
    if let Some(chrome) = &chrome {
        let profile = tmp.path().join("chrome-profile");
        // Warm up until non-blank: the first load races WASM compile + WS push,
        // so a fixed shot count flakes under CPU contention.
        let mut prev = tmp.path().join("shot_prev.png");
        let warm_start = Instant::now();
        let st = loop {
            screenshot(chrome, &url, &prev, &profile);
            let st = png_stats(&prev);
            if st.luma_std > 5.0 {
                break st;
            }
            if warm_start.elapsed() > Duration::from_secs(120) {
                panic!("preview never rendered (std {})", st.luma_std);
            }
            std::thread::sleep(Duration::from_secs(2));
        };
        assert_eq!((st.width, st.height), (1280, 800));
        for i in 0..3 {
            let before = count_compiles(&sp);
            std::fs::write(
                &doc,
                format!("= Hello Typlark v{i}\n\n#lorem({})\n", 40 + i * 20),
            )
            .unwrap();
            let dt = wait_for_compile(&sp, before, Duration::from_secs(5));
            assert!(dt < Duration::from_secs(1), "e2e round {i} took {dt:?}");
            let next = tmp.path().join(format!("shot_{i}.png"));
            let frac = screenshot_until_changed(
                chrome,
                &url,
                &prev,
                &next,
                &profile,
                Duration::from_secs(20),
            );
            eprintln!("e2e round {i}: compile {dt:?}, pixel-diff {frac:.4}");
            prev = next;
        }
    }

    // AC-04: 20 fast save rounds via the validated compile-log signal, 95% < 1s.
    let mut under = 0;
    for i in 0..20 {
        let before = count_compiles(&sp);
        std::fs::write(
            &doc,
            format!("= Hello Typlark\n\nRound {i:02}.\n\n#lorem(20)\n"),
        )
        .unwrap();
        let dt = wait_for_compile(&sp, before, Duration::from_secs(5));
        if dt < Duration::from_secs(1) {
            under += 1;
        }
        eprintln!("round {i}: {dt:?}");
    }
    assert!(under >= 19, "only {under}/20 rounds under 1s");

    // AC-33: idle RSS under 100MB (server pid from list).
    let list = run_list(&tmp.path().join("reg"));
    let pid = parse_pid(list.lines().next().unwrap());
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let rss_kb: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert!(rss_kb < 100 * 1024, "RSS {rss_kb}KB >= 100MB");

    // AC-05: same Typst toolchain both sides + coherent change on edit.
    let tver = Command::new(&tinymist).arg("--version").output().unwrap();
    let tver =
        String::from_utf8_lossy(&tver.stdout).to_string() + &String::from_utf8_lossy(&tver.stderr);
    let tinymist_typst = tver
        .lines()
        .find_map(|l| l.strip_prefix("Typst Version:"))
        .map(str::trim)
        .unwrap_or("?")
        .to_string();
    match Command::new("typst").arg("--version").output() {
        Ok(o) if o.status.success() => {
            let cver = String::from_utf8_lossy(&o.stdout).to_string();
            assert!(
                cver.contains(&tinymist_typst) && tinymist_typst != "?",
                "toolchain mismatch: tinymist Typst {tinymist_typst} vs {cver}"
            );
            // Coherent change: one edit moves BOTH direct-png bytes and preview pixels.
            let png1 = tmp.path().join("r1.png");
            let o = Command::new("typst")
                .arg("compile")
                .arg(&doc)
                .arg(&png1)
                .output()
                .unwrap();
            assert!(o.status.success(), "typst compile failed");
            let h1 = std::fs::read(&png1).unwrap();
            let s0 = tmp.path().join("coh0.png");
            if let Some(chrome) = &chrome {
                screenshot(chrome, &url, &s0, &tmp.path().join("chrome-profile"));
            }
            let before = count_compiles(&sp);
            std::fs::write(
                &doc,
                "= Hello Typlark\n\nChanged for coherence.\n\n#lorem(30)\n",
            )
            .unwrap();
            wait_for_compile(&sp, before, Duration::from_secs(5));
            let png2 = tmp.path().join("r2.png");
            let o = Command::new("typst")
                .arg("compile")
                .arg(&doc)
                .arg(&png2)
                .output()
                .unwrap();
            assert!(o.status.success(), "typst compile failed");
            let h2 = std::fs::read(&png2).unwrap();
            assert!(h1 != h2, "direct compile insensitive to edit");
            if let Some(chrome) = &chrome {
                let s1 = tmp.path().join("coh1.png");
                let frac = screenshot_until_changed(
                    chrome,
                    &url,
                    &s0,
                    &s1,
                    &tmp.path().join("chrome-profile"),
                    Duration::from_secs(20),
                );
                eprintln!("coherence pixel-diff {frac:.4}");
            }
        }
        _ => eprintln!("SKIP AC-05: typst not on PATH"),
    }

    run_stop_all(&tmp.path().join("reg"));
    let _ = sp.child.wait();
}
