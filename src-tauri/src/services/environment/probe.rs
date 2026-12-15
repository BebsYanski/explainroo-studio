//! Runs a short read-only command (`--version`, `doctor --json`) with a timeout. No shell; the
//! process leads its own group, which is killed if it overruns.

use crate::services::runner::process::{self, Signal};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const MAX_CAPTURE: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ProbeOutput {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

pub struct Probe<'a> {
    pub program: &'a Path,
    pub args: &'a [&'a str],
    pub cwd: Option<&'a Path>,
    /// Replaces PATH for the child when set (absolute tool paths do not depend on it).
    pub path_env: Option<OsString>,
    pub extra_env: Vec<(String, String)>,
    pub timeout: Duration,
}

fn read_capped(mut r: impl Read + Send + 'static) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if buf.len() < MAX_CAPTURE {
                        let take = n.min(MAX_CAPTURE - buf.len());
                        buf.extend_from_slice(&chunk[..take]);
                    }
                }
            }
        }
        String::from_utf8_lossy(&buf).into_owned()
    })
}

pub fn run(p: &Probe<'_>) -> std::io::Result<ProbeOutput> {
    run_with_secrets(p, &[])
}

/// [`run`] with credentials for this probe only. Inherited credentials are scrubbed first (as for
/// every probe); the given ones are added after, and removed exactly from stdout and stderr before
/// anything else sees them.
pub fn run_with_secrets(
    p: &Probe<'_>,
    secrets: &[(&str, &crate::services::credentials::Secret)],
) -> std::io::Result<ProbeOutput> {
    let redactor =
        crate::services::runner::output::Redactor::new(secrets.iter().map(|(_, v)| (*v).clone()));
    let mut cmd = Command::new(p.program);
    cmd.args(p.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = p.cwd {
        cmd.current_dir(cwd);
    }
    if let Some(path) = &p.path_env {
        cmd.env("PATH", path);
    }
    crate::services::runner::child_env::scrub(&mut cmd);
    for (k, v) in &p.extra_env {
        cmd.env(k, v);
    }
    for (k, v) in secrets {
        cmd.env(k, v.expose());
    }
    process::configure(&mut cmd);
    let mut child = cmd.spawn()?;
    let out = read_capped(child.stdout.take().expect("piped"));
    let err = read_capped(child.stderr.take().expect("piped"));
    let deadline = Instant::now() + p.timeout;
    let mut timed_out = false;
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break Some(s);
        }
        if Instant::now() >= deadline {
            timed_out = true;
            process::signal_group(child.id(), Signal::Kill);
            let _ = child.kill();
            break child.wait().ok();
        }
        thread::sleep(Duration::from_millis(15));
    };
    // A grandchild may keep the pipes open; do not wait for it after a timeout.
    let join = |h: thread::JoinHandle<String>| {
        if timed_out {
            String::new()
        } else {
            h.join().unwrap_or_default()
        }
    };
    Ok(ProbeOutput {
        code: status.and_then(|s| s.code()),
        stdout: redactor.exact(&join(out)),
        stderr: redactor.exact(&join(err)),
        timed_out,
    })
}

/// Finds an executable by name on PATH (with `.exe`/`.cmd` on Windows).
pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let exts: &[&str] = if cfg!(windows) {
        &[".exe", ".cmd", ".bat", ""]
    } else {
        &[""]
    };
    std::env::split_paths(&path).find_map(|dir| {
        exts.iter()
            .map(|e| dir.join(format!("{name}{e}")))
            .find(|p| is_executable(p))
    })
}

pub fn is_executable(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn captures_output_and_exit_code() {
        let out = run(&Probe {
            program: Path::new("/bin/sh"),
            args: &["-c", "echo hi; echo err >&2; exit 4"],
            cwd: None,
            path_env: None,
            extra_env: vec![],
            timeout: Duration::from_secs(5),
        })
        .unwrap();
        assert_eq!(
            (
                out.code,
                out.stdout.trim(),
                out.stderr.trim(),
                out.timed_out
            ),
            (Some(4), "hi", "err", false)
        );
    }

    #[test]
    fn kills_a_command_that_overruns() {
        let t0 = Instant::now();
        let out = run(&Probe {
            program: Path::new("/bin/sh"),
            args: &["-c", "sleep 30 & sleep 30"],
            cwd: None,
            path_env: None,
            extra_env: vec![],
            timeout: Duration::from_millis(300),
        })
        .unwrap();
        assert!(out.timed_out);
        assert!(t0.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn finds_executables_on_path() {
        assert!(which("sh").is_some());
        assert!(which("definitely-not-a-real-tool-xyz").is_none());
        assert!(!is_executable(Path::new("/etc/hostname")));
    }
}
