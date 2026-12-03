//! Read-only discovery of the tools Explainroo needs. Nothing here installs or configures anything.

use super::probe::{self, Probe};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// (major, minor, patch)
pub type Version = (u32, u32, u32);

/// Parses "v22.23.3", "22.23", "ffmpeg version 8.0.1-3ubuntu2 ..." (first dotted number).
pub fn parse_version(text: &str) -> Option<Version> {
    let start = text.find(|c: char| c.is_ascii_digit())?;
    let token: String = text[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = token
        .split('.')
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<u32>().ok());
    let major = parts.next()??;
    let minor = parts.next().flatten().unwrap_or(0);
    let patch = parts.next().flatten().unwrap_or(0);
    Some((major, minor, patch))
}

pub fn version_text(v: Version) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

/// Reads the minimum from a simple engines range such as ">=20.11" or "^20.11.0".
pub fn parse_min_requirement(range: &str) -> Option<Version> {
    let r = range.trim().trim_start_matches(['>', '=', '^', '~', ' ']);
    parse_version(r)
}

pub const DEFAULT_NODE_MIN: Version = (20, 11, 0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Configured,
    NvmDefault,
    Nvm,
    VersionManager,
    Path,
    Common,
}

#[derive(Debug, Clone)]
pub struct NodeCandidate {
    pub path: PathBuf,
    pub version: Option<Version>,
    pub origin: Origin,
}

/// Chooses the Node to use: a valid configured one first; otherwise nvm's default alias (what the
/// user's terminal runs) when it meets the minimum; otherwise the highest nvm version that does;
/// otherwise the first other candidate that does. Returns the index into `candidates`.
pub fn choose_node(candidates: &[NodeCandidate], min: Version) -> Option<usize> {
    let ok = |c: &NodeCandidate| c.version.is_some_and(|v| v >= min);
    if let Some(i) = candidates
        .iter()
        .position(|c| c.origin == Origin::Configured)
    {
        return ok(&candidates[i]).then_some(i);
    }
    if let Some(i) = candidates
        .iter()
        .position(|c| c.origin == Origin::NvmDefault && ok(c))
    {
        return Some(i);
    }
    let best_nvm = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| c.origin == Origin::Nvm && ok(c))
        .max_by_key(|(_, c)| c.version)
        .map(|(i, _)| i);
    best_nvm.or_else(|| candidates.iter().position(ok))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub fn version_of(program: &Path, flag: &str, timeout: Duration) -> Option<(Version, String)> {
    let out = probe::run(&Probe {
        program,
        args: &[flag],
        cwd: None,
        path_env: None,
        extra_env: vec![],
        timeout,
    })
    .ok()?;
    if out.timed_out {
        return None;
    }
    let text = if out.stdout.trim().is_empty() {
        out.stderr
    } else {
        out.stdout
    };
    let first = text.lines().next().unwrap_or("").trim().to_string();
    parse_version(&first).map(|v| (v, first))
}

/// nvm's default alias ("22", "v22.23.3", "node"); "lts/*" style aliases are not resolved.
fn nvm_default_prefix(nvm_dir: &Path) -> Option<String> {
    let alias = std::fs::read_to_string(nvm_dir.join("alias/default")).ok()?;
    let alias = alias.trim().trim_start_matches('v');
    if alias.is_empty() || alias.contains('/') || alias == "node" || alias == "stable" {
        return None;
    }
    Some(alias.to_string())
}

/// Every Node found, with versions. `configured` comes first when given.
pub fn node_candidates(configured: Option<&Path>) -> Vec<NodeCandidate> {
    let mut found: Vec<(PathBuf, Origin)> = Vec::new();
    if let Some(c) = configured {
        found.push((c.to_path_buf(), Origin::Configured));
    }
    let nvm_dir = std::env::var_os("NVM_DIR")
        .map(PathBuf::from)
        .or_else(|| home().map(|h| h.join(".nvm")));
    if let Some(nvm) = &nvm_dir {
        let default = nvm_default_prefix(nvm);
        let mut versions: Vec<(Version, PathBuf)> = std::fs::read_dir(nvm.join("versions/node"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let bin = e.path().join(if cfg!(windows) {
                    "node.exe"
                } else {
                    "bin/node"
                });
                Some((parse_version(&name)?, bin))
            })
            .collect();
        versions.sort();
        let default_pick = default.as_ref().and_then(|d| {
            versions
                .iter()
                .rev()
                .find(|(v, _)| {
                    version_text(*v) == *d || version_text(*v).starts_with(&format!("{d}."))
                })
                .map(|(_, p)| p.clone())
        });
        for (_, p) in versions.into_iter().rev() {
            let origin = if Some(&p) == default_pick.as_ref() {
                Origin::NvmDefault
            } else {
                Origin::Nvm
            };
            found.push((p, origin));
        }
    }
    if let Some(h) = home() {
        found.push((h.join(".volta/bin/node"), Origin::VersionManager));
        if let Ok(dir) = std::fs::read_dir(h.join(".local/share/fnm/node-versions")) {
            for e in dir.flatten() {
                found.push((
                    e.path().join("installation/bin/node"),
                    Origin::VersionManager,
                ));
            }
        }
    }
    if let Some(p) = probe::which("node") {
        found.push((p, Origin::Path));
    }
    for p in common_dirs().iter().map(|d| d.join(exe("node"))) {
        found.push((p, Origin::Common));
    }

    let mut seen = HashSet::new();
    found
        .into_iter()
        .filter(|(p, origin)| *origin == Origin::Configured || probe::is_executable(p))
        .filter(|(p, _)| seen.insert(dunce::canonicalize(p).unwrap_or_else(|_| p.clone())))
        .map(|(path, origin)| {
            let version = probe::is_executable(&path)
                .then(|| version_of(&path, "--version", Duration::from_secs(5)).map(|(v, _)| v))
                .flatten();
            NodeCandidate {
                path,
                version,
                origin,
            }
        })
        .collect()
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn common_dirs() -> Vec<PathBuf> {
    if cfg!(windows) {
        let pf = std::env::var_os("ProgramFiles")
            .map(PathBuf::from)
            .unwrap_or_else(|| "C:\\Program Files".into());
        vec![pf.join("nodejs"), pf.join("ffmpeg\\bin")]
    } else {
        [
            "/usr/local/bin",
            "/usr/bin",
            "/opt/homebrew/bin",
            "/snap/bin",
        ]
        .iter()
        .map(PathBuf::from)
        .collect()
    }
}

/// First executable named `name` on PATH or in common folders.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    probe::which(name).or_else(|| {
        common_dirs()
            .into_iter()
            .map(|d| d.join(exe(name)))
            .find(|p| probe::is_executable(p))
    })
}

/// Chrome in the order Explainroo itself looks (ARCHITECTURE F20), then other platforms' defaults.
pub fn chrome_candidates() -> Vec<(PathBuf, &'static str)> {
    let mut out: Vec<(PathBuf, &'static str)> = Vec::new();
    for var in ["EXPLAINROO_CHROME", "CHROME_PATH"] {
        if let Some(v) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            out.push((PathBuf::from(v), "environment variable"));
        }
    }
    if let Some(h) = home()
        && let Ok(dir) = std::fs::read_dir(h.join(".cache/ms-playwright"))
    {
        let mut dirs: Vec<PathBuf> = dir
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with("chromium"))
            })
            .collect();
        dirs.sort();
        for d in dirs.into_iter().rev() {
            out.push((d.join("chrome-linux/chrome"), "Playwright"));
        }
    }
    for p in [
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/snap/bin/chromium",
    ] {
        out.push((PathBuf::from(p), "system"));
    }
    out.push((
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into(),
        "system",
    ));
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            out.push((
                PathBuf::from(base).join("Google\\Chrome\\Application\\chrome.exe"),
                "system",
            ));
        }
    }
    out
}

pub fn vscode_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = probe::which("code").into_iter().collect();
    out.extend(
        ["/snap/bin/code", "/usr/bin/code", "/usr/local/bin/code"]
            .iter()
            .map(PathBuf::from),
    );
    out.push("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code".into());
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        out.push(PathBuf::from(local).join("Programs\\Microsoft VS Code\\bin\\code.cmd"));
    }
    out
}

/// Likely Explainroo folders when none is configured: the folder behind an `explainroo` command on
/// PATH, then a few usual places (and one level inside ~/Projects).
pub fn explainroo_suggestions() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(cmd) = probe::which("explainroo")
        && let Ok(real) = dunce::canonicalize(cmd)
        && real.ends_with("bin/explainroo.js")
        && let Some(root) = real.parent().and_then(Path::parent)
    {
        out.push(root.to_path_buf());
    }
    if let Some(h) = home() {
        out.push(h.join("explainroo"));
        out.push(h.join("Projects/explainroo"));
        if let Ok(dir) = std::fs::read_dir(h.join("Projects")) {
            let mut nested: Vec<PathBuf> =
                dir.flatten().map(|e| e.path().join("explainroo")).collect();
            nested.sort();
            out.extend(nested);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(v: Option<Version>, origin: Origin) -> NodeCandidate {
        NodeCandidate {
            path: format!("/n/{v:?}/{origin:?}").into(),
            version: v,
            origin,
        }
    }

    #[test]
    fn parses_versions_from_tool_output() {
        assert_eq!(parse_version("v22.23.3"), Some((22, 23, 3)));
        assert_eq!(
            parse_version("ffmpeg version 8.0.1-3ubuntu2 Copyright"),
            Some((8, 0, 1))
        );
        assert_eq!(
            parse_version("Google Chrome 143.0.7499.40 "),
            Some((143, 0, 7499))
        );
        assert_eq!(parse_version("22"), Some((22, 0, 0)));
        assert_eq!(parse_version("no digits"), None);
        assert_eq!(parse_min_requirement(">=20.11"), Some((20, 11, 0)));
        assert_eq!(parse_min_requirement("^18.0.0"), Some((18, 0, 0)));
    }

    #[test]
    fn prefers_a_valid_configured_node_and_never_overrides_an_invalid_one() {
        let c = vec![
            cand(Some((22, 1, 0)), Origin::Configured),
            cand(Some((25, 0, 0)), Origin::Nvm),
        ];
        assert_eq!(choose_node(&c, DEFAULT_NODE_MIN), Some(0));
        let bad = vec![
            cand(Some((18, 0, 0)), Origin::Configured),
            cand(Some((25, 0, 0)), Origin::Nvm),
        ];
        assert_eq!(
            choose_node(&bad, DEFAULT_NODE_MIN),
            None,
            "a configured choice is the user's; report it, do not replace it"
        );
    }

    #[test]
    fn prefers_nvm_default_over_highest_then_highest_nvm_then_others() {
        let c = vec![
            cand(Some((25, 8, 1)), Origin::Nvm),
            cand(Some((22, 23, 3)), Origin::NvmDefault),
            cand(Some((22, 22, 1)), Origin::Path),
        ];
        assert_eq!(choose_node(&c, DEFAULT_NODE_MIN), Some(1));
        let no_default = vec![
            cand(Some((22, 19, 0)), Origin::Nvm),
            cand(Some((24, 11, 0)), Origin::Nvm),
            cand(Some((22, 0, 0)), Origin::Path),
        ];
        assert_eq!(choose_node(&no_default, DEFAULT_NODE_MIN), Some(1));
        let old_default = vec![
            cand(Some((18, 0, 0)), Origin::NvmDefault),
            cand(Some((22, 0, 0)), Origin::Path),
        ];
        assert_eq!(choose_node(&old_default, DEFAULT_NODE_MIN), Some(1));
        let only_old = vec![
            cand(Some((18, 0, 0)), Origin::Path),
            cand(None, Origin::Common),
        ];
        assert_eq!(choose_node(&only_old, DEFAULT_NODE_MIN), None);
    }

    #[test]
    fn discovery_on_this_machine_does_not_panic_and_versions_parse() {
        for c in node_candidates(None) {
            assert!(c.path.is_absolute());
        }
        let _ = find_tool("ffmpeg");
        let _ = chrome_candidates();
        let _ = explainroo_suggestions();
    }
}
