//! Platform process control. Unix: every run leads its own process group, so signals reach
//! grandchildren (Chrome, ffmpeg) too. Windows: the process tree is ended with taskkill /T.

use std::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Interrupt,
    Terminate,
    Kill,
}

impl Signal {
    pub fn label(self) -> &'static str {
        match self {
            Signal::Interrupt => "interrupt (SIGINT)",
            Signal::Terminate => "terminate (SIGTERM)",
            Signal::Kill => "kill (SIGKILL)",
        }
    }
}

/// Makes the child the leader of a new process group (Unix). No-op elsewhere.
pub fn configure(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
}

/// Sends a signal to the whole process group led by `pid`. Returns false if no process was found.
#[cfg(unix)]
pub fn signal_group(pid: u32, signal: Signal) -> bool {
    let sig = match signal {
        Signal::Interrupt => libc::SIGINT,
        Signal::Terminate => libc::SIGTERM,
        Signal::Kill => libc::SIGKILL,
    };
    let Ok(pgid) = i32::try_from(pid) else {
        return false;
    };
    if pgid <= 1 {
        return false; // never signal init or "every process"
    }
    // SAFETY: plain syscall; a negative pid addresses the process group.
    unsafe { libc::kill(-pgid, sig) == 0 }
}

/// Windows has no SIGINT for GUI-spawned processes; every step ends the tree.
#[cfg(windows)]
pub fn signal_group(pid: u32, _signal: Signal) -> bool {
    use std::os::windows::process::CommandExt;
    Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .creation_flags(0x0800_0000)
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// True while any process of the group led by `pid` still exists (Unix).
#[cfg(unix)]
pub fn group_alive(pid: u32) -> bool {
    let Ok(pgid) = i32::try_from(pid) else {
        return false;
    };
    if pgid <= 1 {
        return false;
    }
    // SAFETY: signal 0 only checks for existence.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

#[cfg(windows)]
pub fn group_alive(_pid: u32) -> bool {
    false // not observable without job objects; documented limitation
}

/// True while the process `pid` exists and is not a zombie (used by tests to check grandchildren).
#[cfg(all(target_os = "linux", test))]
pub fn process_alive(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => !stat
            .rsplit(')')
            .next()
            .unwrap_or("")
            .trim_start()
            .starts_with('Z'),
        Err(_) => false,
    }
}

/// macOS and other Unix systems have no /proc: ask `ps` for the state (empty = gone, Z = zombie).
#[cfg(all(unix, not(target_os = "linux"), test))]
pub fn process_alive(pid: u32) -> bool {
    Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .map(|o| {
            let state = String::from_utf8_lossy(&o.stdout).trim().to_string();
            !state.is_empty() && !state.starts_with('Z')
        })
        .unwrap_or(false)
}
