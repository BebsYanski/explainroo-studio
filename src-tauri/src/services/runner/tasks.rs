//! Built-in diagnostic tasks: the only processes the UI can start in M4.1.
//!
//! They run Studio's own executable in a helper mode (`--studio-selftest <task>`, see
//! `crate::selftest`), so no shell, script file or external tool is involved, they work the same
//! on every platform, and they never read or write project files.

use super::CommandSpec;
use crate::db::AppError;
use serde::Serialize;
use std::path::Path;

pub const SELFTEST_FLAG: &str = "--studio-selftest";
pub const STAGE_PREFIX: &str = "diagnostic:";

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct TaskInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
}

pub const TASKS: &[TaskInfo] = &[
    TaskInfo {
        id: "output",
        label: "Output test",
        description: "Prints 30 lines over about 3 seconds on standard output and standard error, then succeeds.",
    },
    TaskInfo {
        id: "long",
        label: "Long task",
        description: "Runs for 2 minutes with a helper child process. Use it to try cancelling.",
    },
    TaskInfo {
        id: "stubborn",
        label: "Stubborn task",
        description: "Ignores the interrupt signal, so cancelling escalates to terminate.",
    },
    TaskInfo {
        id: "fail",
        label: "Failing task",
        description: "Reports an error and exits with code 3.",
    },
];

pub fn stage_name(task: &str) -> String {
    format!("{STAGE_PREFIX}{task}")
}

/// Builds the command for a task. Unknown ids are refused; the UI cannot name a program.
pub fn spec(task: &str, cwd: &Path) -> Result<CommandSpec, AppError> {
    let info = TASKS
        .iter()
        .find(|t| t.id == task)
        .ok_or_else(|| AppError::Invalid(format!("unknown task: {task}")))?;
    let exe = std::env::current_exe()
        .map_err(|e| AppError::Invalid(format!("cannot locate Studio's executable: {e}")))?;
    Ok(CommandSpec {
        program: exe,
        args: vec![SELFTEST_FLAG.into(), info.id.into()],
        cwd: cwd.to_path_buf(),
        env: vec![],
        secret_env: vec![],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_tasks_produce_a_command() {
        let cwd = std::env::temp_dir();
        assert!(spec("rm -rf /", &cwd).is_err());
        let s = spec("output", &cwd).unwrap();
        assert_eq!(s.args, [SELFTEST_FLAG, "output"]);
        assert_eq!(stage_name("output"), "diagnostic:output");
    }
}
