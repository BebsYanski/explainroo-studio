//! Helper mode for the built-in diagnostic tasks (`explainroo-studio --studio-selftest <task>`).
//! Harmless by design: prints text, sleeps, spawns a sleeping copy of itself. No files are touched.

use std::io::Write;
use std::thread::sleep;
use std::time::Duration;

/// Returns an exit code when the process was started in helper mode, otherwise `None`.
pub fn from_args() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(crate::services::runner::tasks::SELFTEST_FLAG) {
        return None;
    }
    Some(run(args.next().as_deref().unwrap_or("")))
}

fn out(line: &str) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{line}");
    let _ = o.flush();
}

fn err(line: &str) {
    let mut e = std::io::stderr().lock();
    let _ = writeln!(e, "{line}");
    let _ = e.flush();
}

fn run(task: &str) -> i32 {
    match task {
        "output" => {
            for i in 1..=30 {
                out(&format!("step {i}/30: working"));
                if i % 6 == 0 {
                    err(&format!("note {i}: this line is on standard error"));
                }
                sleep(Duration::from_millis(100));
            }
            out("done");
            0
        }
        "long" | "stubborn" => {
            #[cfg(unix)]
            if task == "stubborn" {
                // SAFETY: ignoring SIGINT for this helper process only.
                unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN) };
                out("ignoring interrupt signals; cancel will need to escalate");
            }
            match std::env::current_exe().and_then(|exe| {
                std::process::Command::new(exe)
                    .args([crate::services::runner::tasks::SELFTEST_FLAG, "sleeper"])
                    .spawn()
            }) {
                Ok(child) => out(&format!("started helper process {}", child.id())),
                Err(e) => err(&format!("could not start the helper process: {e}")),
            }
            for i in 1..=240 {
                out(&format!("tick {i}: {:.1} s elapsed", i as f32 / 2.0));
                sleep(Duration::from_millis(500));
            }
            out("done");
            0
        }
        "fail" => {
            out("checking something");
            sleep(Duration::from_millis(300));
            err("error: simulated failure (this task always fails)");
            3
        }
        "sleeper" => {
            sleep(Duration::from_secs(300));
            0
        }
        other => {
            err(&format!("unknown self-test task: {other}"));
            2
        }
    }
}
