//! What a child process inherits (PHASE_F_DESIGN 12.1, lever A).
//!
//! Every process Studio starts loses inherited credentials: Explainroo's own credential variables,
//! anything named like a key or token, and the `EXPLAINROO_*_URL` base-address overrides, which
//! could send a key elsewhere. A credential reaches a child only when Studio passes it on purpose
//! (a key check), after this scrub.

use std::process::Command;

/// Credential variables of Explainroo 0.5.0's services (`src/services.json`, `setup.env`).
pub const EXPLAINROO_CREDENTIALS: &[&str] = &[
    "ELEVENLABS_API_KEY",
    "CARTESIA_API_KEY",
    "OPENROUTER_API_KEY",
    "BLOTATO_API_KEY",
    "YOUTUBE_CLIENT_ID",
    "YOUTUBE_CLIENT_SECRET",
    "YOUTUBE_REFRESH_TOKEN",
    "BUFFER_ACCESS_TOKEN",
    "BUFFER_REFRESH_TOKEN",
];

const SECRET_SUFFIXES: &[&str] = &[
    "_API_KEY",
    "_APIKEY",
    "_TOKEN",
    "_SECRET",
    "_SECRET_KEY",
    "_ACCESS_KEY",
    "_PRIVATE_KEY",
    "_PASSWORD",
    "_PASSWD",
    "_CREDENTIALS",
];

/// Whether an inherited variable must not reach a child.
pub fn is_withheld(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    EXPLAINROO_CREDENTIALS.contains(&upper.as_str())
        || SECRET_SUFFIXES.iter().any(|s| upper.ends_with(s))
        || (upper.starts_with("EXPLAINROO_") && upper.ends_with("_URL"))
}

/// Names in this process's environment that are withheld from children.
pub fn withheld_names() -> Vec<std::ffi::OsString> {
    std::env::vars_os()
        .map(|(k, _)| k)
        .filter(|k| k.to_str().is_some_and(is_withheld))
        .collect()
}

/// Removes the withheld variables from what `cmd` inherits. Call before adding the variables
/// the child should get.
pub fn scrub(cmd: &mut Command) {
    scrub_names(cmd, withheld_names());
}

fn scrub_names(cmd: &mut Command, names: impl IntoIterator<Item = std::ffi::OsString>) {
    for name in names {
        cmd.env_remove(&name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubbing_removes_exactly_the_withheld_names_from_what_a_child_inherits() {
        let mut cmd = Command::new("true");
        let inherited = [
            "ELEVENLABS_API_KEY",
            "PATH",
            "GITHUB_TOKEN",
            "HOME",
            "EXPLAINROO_OPENROUTER_URL",
        ];
        scrub_names(
            &mut cmd,
            inherited
                .iter()
                .filter(|n| is_withheld(n))
                .map(std::ffi::OsString::from),
        );
        let removed: Vec<String> = cmd
            .get_envs()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert_eq!(removed.len(), 3, "{removed:?}");
        for n in [
            "ELEVENLABS_API_KEY",
            "GITHUB_TOKEN",
            "EXPLAINROO_OPENROUTER_URL",
        ] {
            assert!(removed.iter().any(|r| r == n), "{n}");
        }
    }

    #[test]
    fn credentials_and_address_overrides_are_withheld_but_tool_settings_are_not() {
        for name in [
            "ELEVENLABS_API_KEY",
            "openrouter_api_key",
            "YOUTUBE_CLIENT_ID",
            "GITHUB_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "SOME_SERVICE_PASSWORD",
            "EXPLAINROO_ELEVENLABS_URL",
            "EXPLAINROO_OPENROUTER_URL",
        ] {
            assert!(is_withheld(name), "{name}");
        }
        for name in [
            "PATH",
            "HOME",
            "XDG_DATA_HOME",
            "EXPLAINROO_CONFIG",
            "EXPLAINROO_CACHE",
            "EXPLAINROO_ESPEAK",
            "EXPLAINROO_OFFLINE",
            "DBUS_SESSION_BUS_ADDRESS",
            "TOKENIZERS_PARALLELISM",
            "KEYBOARD",
        ] {
            assert!(!is_withheld(name), "{name}");
        }
    }
}
