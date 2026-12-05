//! Finds Explainroo processes working on a project that Studio did not start (the owner also runs
//! Explainroo from a terminal; two runs on one project can corrupt its build). Linux reads /proc;
//! elsewhere the scan reports that it cannot check, which preflight shows as a warning.

use serde::Serialize;
use std::path::Path;

// Only the Linux scanner calls this; elsewhere the scan reports "unsupported".
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExternalProcess {
    pub pid: u32,
    pub command: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub supported: bool,
    pub processes: Vec<ExternalProcess>,
}

// Only the Linux scanner calls this; elsewhere the scan reports "unsupported".
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// True if an argv looks like Explainroo: an argument naming its entry script or command.
fn is_explainroo(args: &[String]) -> bool {
    args.iter().any(|a| {
        let base = Path::new(a)
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        base == "explainroo.js" || base == "explainroo" || base == "explainroo.cmd"
    })
}

// Only the Linux scanner calls this; elsewhere the scan reports "unsupported".
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
/// Pure decision used by the scanner and tests: does this process work on `project`?
pub fn matches_project(args: &[String], cwd: Option<&Path>, project: &Path) -> bool {
    if !is_explainroo(args) {
        return false;
    }
    let canon = |p: &Path| dunce::canonicalize(p).ok();
    let target = canon(project).unwrap_or_else(|| project.to_path_buf());
    let base = cwd.map(Path::to_path_buf);
    let cwd_hit = cwd.and_then(canon).is_some_and(|c| c == target);
    let arg_hit = args.iter().skip(1).any(|a| {
        if a.starts_with('-') {
            return false;
        }
        let p = Path::new(a);
        let full = if p.is_absolute() {
            p.to_path_buf()
        } else if let Some(b) = &base {
            b.join(p)
        } else {
            return false;
        };
        canon(&full).is_some_and(|c| c == target)
    });
    // `explainroo voice` with no project argument works on its current folder.
    cwd_hit || arg_hit
}

#[cfg(target_os = "linux")]
pub fn scan(project: &Path, exclude_groups: &[u32]) -> ScanResult {
    let own = std::process::id();
    let mut processes = Vec::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == own {
            continue;
        }
        let Ok(raw) = std::fs::read(format!("/proc/{pid}/cmdline")) else {
            continue;
        };
        let args: Vec<String> = raw
            .split(|b| *b == 0)
            .filter(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect();
        if !is_explainroo(&args) {
            continue;
        }
        // Skip runs Studio started itself: they are tracked by the runner.
        if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            let fields: Vec<&str> = stat
                .rsplit(')')
                .next()
                .unwrap_or("")
                .split_whitespace()
                .collect();
            if fields.first() == Some(&"Z") {
                continue;
            }
            if let Some(pgid) = fields.get(2).and_then(|g| g.parse::<u32>().ok())
                && exclude_groups.contains(&pgid)
            {
                continue;
            }
        }
        let cwd = std::fs::read_link(format!("/proc/{pid}/cwd")).ok();
        if matches_project(&args, cwd.as_deref(), project) {
            let command: String = crate::services::runner::output::redact(&args.join(" "))
                .chars()
                .take(300)
                .collect();
            processes.push(ExternalProcess { pid, command });
        }
    }
    ScanResult {
        supported: true,
        processes,
    }
}

#[cfg(not(target_os = "linux"))]
pub fn scan(_project: &Path, _exclude_groups: &[u32]) -> ScanResult {
    ScanResult {
        supported: false,
        processes: vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn recognises_explainroo_working_on_a_project() {
        let t = tempfile::tempdir().unwrap();
        let proj = t.path().join("videos/demo");
        std::fs::create_dir_all(&proj).unwrap();
        let p = proj.display().to_string();
        assert!(matches_project(
            &s(&["node", "/e/bin/explainroo.js", "render", &p]),
            None,
            &proj
        ));
        assert!(
            matches_project(
                &s(&["node", "/e/bin/explainroo.js", "voice"]),
                Some(&proj),
                &proj
            ),
            "no project arg: its cwd"
        );
        assert!(
            matches_project(
                &s(&["node", "/usr/bin/explainroo", "check", "demo"]),
                Some(&t.path().join("videos")),
                &proj
            ),
            "relative project arg"
        );
        assert!(!matches_project(
            &s(&["node", "/e/bin/explainroo.js", "render", "/elsewhere"]),
            Some(t.path()),
            &proj
        ));
        assert!(
            !matches_project(&s(&["vim", &p]), Some(&proj), &proj),
            "not explainroo"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn finds_a_live_process_and_honours_exclusions() {
        let t = tempfile::tempdir().unwrap();
        let proj = t.path().join("demo");
        std::fs::create_dir_all(&proj).unwrap();
        // A harmless stand-in: `sh -c 'sleep 5' explainroo.js` has explainroo.js in its argv.
        let mut child = std::process::Command::new("/bin/sh")
            .args(["-c", "sleep 5", "explainroo.js"])
            .current_dir(&proj)
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(100));
        let found = scan(&proj, &[]);
        assert!(found.supported);
        assert!(
            found.processes.iter().any(|p| p.pid == child.id()),
            "{found:?}"
        );
        let other = t.path().join("other");
        std::fs::create_dir_all(&other).unwrap();
        assert!(
            scan(&other, &[])
                .processes
                .iter()
                .all(|p| p.pid != child.id())
        );
        // Its group (its own pid when it leads one; here it shares ours) can be excluded.
        let stat = std::fs::read_to_string(format!("/proc/{}/stat", child.id())).unwrap();
        let pgid: u32 = stat
            .rsplit(')')
            .next()
            .unwrap()
            .split_whitespace()
            .nth(2)
            .unwrap()
            .parse()
            .unwrap();
        assert!(
            scan(&proj, &[pgid])
                .processes
                .iter()
                .all(|p| p.pid != child.id())
        );
        child.kill().unwrap();
        child.wait().unwrap();
    }
}
