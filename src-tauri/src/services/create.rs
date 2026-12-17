//! Creating a project with `explainroo init` (ARCHITECTURE section 5 "Create").
//!
//! Facts (Explainroo 0.5.0 cli.js `init`): it refuses a folder that has video.json, but in any
//! other existing folder it would overwrite script.md, scenes.js and .gitignore. Studio therefore
//! only ever creates a brand-new folder. init validates every setting before it creates anything,
//! sets only free Kokoro voices, and prints `{ "dir": ... }` with --json. Choices come from
//! `themes --json`, `formats --json` and `voices --provider kokoro --json`, so they match the
//! installed Explainroo.

use crate::db::AppError;
use crate::services::environment::probe::{self, Probe};
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_FOLDER_CHARS: usize = 100;
const MAX_TITLE_CHARS: usize = 200;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    pub label: String,
    pub description: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceChoice {
    pub id: String,
    pub description: String,
    pub language: String,
    pub is_default: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub themes: Vec<Choice>,
    pub sizes: Vec<Choice>,
    pub languages: Vec<Choice>,
    pub voices: Vec<VoiceChoice>,
}

fn language_name(code: &str) -> String {
    match code {
        "en" => "English",
        "es" => "Spanish",
        "fr" => "French",
        "it" => "Italian",
        "pt-br" => "Brazilian Portuguese",
        "hi" => "Hindi",
        "ja" => "Japanese",
        "zh" => "Chinese",
        other => other,
    }
    .to_string()
}

/// Builds the catalog from the three JSON listings. Missing parts make it an error, not a guess.
pub fn parse_catalog(themes: &str, formats: &str, voices: &str) -> Result<Catalog, String> {
    let json = |text: &str, what: &str| -> Result<Value, String> {
        let start = text.find('{').ok_or(format!("{what} printed no JSON"))?;
        serde_json::from_str(text[start..].trim()).map_err(|e| format!("{what}: {e}"))
    };
    let t = json(themes, "themes")?;
    let themes: Vec<Choice> = t
        .get("themes")
        .and_then(|x| x.as_object())
        .ok_or("themes: no list")?
        .iter()
        .map(|(id, d)| Choice {
            id: id.clone(),
            label: id.clone(),
            description: d.as_str().unwrap_or("").to_string(),
        })
        .collect();

    let f = json(formats, "formats")?;
    let mut sizes = vec![Choice {
        id: "16:9".into(),
        label: "16:9 (default)".into(),
        description: "1920×1080, wide".into(),
    }];
    for x in f
        .get("formats")
        .and_then(|x| x.as_array())
        .ok_or("formats: no list")?
    {
        let (Some(name), Some(w), Some(h)) = (
            x.get("name").and_then(|n| n.as_str()),
            x.get("width").and_then(|n| n.as_u64()),
            x.get("height").and_then(|n| n.as_u64()),
        ) else {
            continue;
        };
        sizes.push(Choice {
            id: name.into(),
            label: name.into(),
            description: format!(
                "{w}×{h}, {}",
                x.get("use").and_then(|u| u.as_str()).unwrap_or("")
            ),
        });
    }

    let v = json(voices, "voices")?;
    let names = v
        .get("voices")
        .and_then(|x| x.as_object())
        .ok_or("voices: no list")?;
    let langs = v
        .get("languages")
        .and_then(|x| x.as_object())
        .ok_or("voices: no languages")?;
    let mut voices: Vec<VoiceChoice> = names
        .iter()
        .filter_map(|(id, d)| {
            let description = d.as_str()?.to_string();
            Some(VoiceChoice {
                id: id.clone(),
                is_default: description.contains("(default)"),
                language: langs.get(id)?.as_str()?.to_string(),
                description,
            })
        })
        .collect();
    voices.sort_by(|a, b| {
        a.language
            .cmp(&b.language)
            .then(b.is_default.cmp(&a.is_default))
            .then(a.id.cmp(&b.id))
    });
    let mut codes: Vec<String> = voices.iter().map(|v| v.language.clone()).collect();
    codes.dedup();
    // English first, then by name.
    codes.sort_by_key(|c| (c != "en", language_name(c)));
    let languages = codes
        .into_iter()
        .map(|c| Choice {
            label: language_name(&c),
            description: String::new(),
            id: c,
        })
        .collect();
    if themes.is_empty() || voices.is_empty() {
        return Err("Explainroo listed no themes or voices".into());
    }
    Ok(Catalog {
        themes,
        sizes,
        languages,
        voices,
    })
}

/// A new folder name: no separators or traversal, nothing hidden, nothing Windows cannot store.
pub fn validate_folder_name(name: &str) -> Result<&str, String> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > MAX_FOLDER_CHARS {
        return Err(format!(
            "the folder name must be 1 to {MAX_FOLDER_CHARS} characters"
        ));
    }
    if n != name {
        return Err("the folder name cannot start or end with spaces".into());
    }
    if n == "." || n == ".." || n.starts_with('.') {
        return Err("the folder name cannot start with a dot".into());
    }
    if n.ends_with('.') {
        return Err("the folder name cannot end with a dot".into());
    }
    if let Some(c) = n
        .chars()
        .find(|c| c.is_control() || "/\\<>:\"|?*".contains(*c))
    {
        return Err(format!("the folder name cannot contain {c:?}"));
    }
    let stem = n.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if reserved.contains(&stem.as_str()) {
        return Err(format!("{n} is a reserved name on Windows"));
    }
    Ok(n)
}

#[derive(Debug, Clone)]
pub struct NewProject {
    pub parent: PathBuf,
    pub folder: String,
    pub title: String,
    pub theme: String,
    pub size: String,
    pub language: String,
    pub voice: String,
}

/// Checks a request against the catalog and the file system. Returns the folder to create.
pub fn validate(req: &NewProject, catalog: &Catalog) -> Result<PathBuf, AppError> {
    let invalid = |m: String| AppError::Invalid(m);
    let parent = dunce::canonicalize(&req.parent)
        .map_err(|e| invalid(format!("cannot open {}: {e}", req.parent.display())))?;
    if !std::fs::metadata(&parent)
        .map(|m| m.is_dir())
        .unwrap_or(false)
    {
        return Err(invalid(format!("{} is not a folder", parent.display())));
    }
    let folder = validate_folder_name(&req.folder).map_err(invalid)?;
    let target = parent.join(folder);
    match std::fs::symlink_metadata(&target) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) => {
            return Err(invalid(format!(
                "{} already exists. Studio only creates new folders, so nothing is ever overwritten.",
                target.display()
            )));
        }
        Err(e) => return Err(invalid(format!("cannot check {}: {e}", target.display()))),
    }
    let title = req.title.trim();
    if title.is_empty()
        || title.chars().count() > MAX_TITLE_CHARS
        || title.chars().any(char::is_control)
    {
        return Err(invalid(format!(
            "the title must be 1 to {MAX_TITLE_CHARS} characters, without line breaks"
        )));
    }
    if !catalog.themes.iter().any(|t| t.id == req.theme) {
        return Err(invalid(format!("unknown theme {}", req.theme)));
    }
    if !catalog.sizes.iter().any(|s| s.id == req.size) {
        return Err(invalid(format!("unknown size {}", req.size)));
    }
    if !catalog.languages.iter().any(|l| l.id == req.language) {
        return Err(invalid(format!("unknown language {}", req.language)));
    }
    match catalog.voices.iter().find(|v| v.id == req.voice) {
        Some(v) if v.language == req.language => {}
        Some(_) => {
            return Err(invalid(format!(
                "voice {} does not speak this language",
                req.voice
            )));
        }
        None => return Err(invalid(format!("unknown voice {}", req.voice))),
    }
    Ok(target)
}

/// Arguments after the entry script. `--key=value` form, so no value is read as a flag.
pub fn init_args(target: &Path, req: &NewProject) -> Vec<String> {
    let mut args = vec!["init".to_string(), target.display().to_string()];
    args.push(format!("--title={}", req.title.trim()));
    args.push(format!("--theme={}", req.theme));
    args.push(format!("--size={}", req.size));
    args.push(format!("--language={}", req.language));
    args.push(format!("--voice={}", req.voice));
    args.push("--json".into());
    args
}

/// Runs a read-only listing (`themes --json` etc.).
pub fn listing(
    node: &Path,
    entry: &Path,
    args: &[&str],
    path_env: OsString,
) -> Result<String, String> {
    let entry_text = entry.to_str().ok_or("path is not valid UTF-8")?;
    let mut all = vec![entry_text];
    all.extend_from_slice(args);
    let out = probe::run(&Probe {
        program: node,
        args: &all,
        cwd: entry.parent(),
        path_env: Some(path_env),
        extra_env: crate::services::providers::studio_switches(),
        timeout: Duration::from_secs(30),
    })
    .map_err(|e| format!("could not run Explainroo: {e}"))?;
    if out.timed_out {
        return Err(format!("{} did not finish", args.join(" ")));
    }
    Ok(out.stdout)
}

/// Runs init and checks the result: exit 0, `{dir}` naming the target, and the files it writes.
pub fn run_init(
    program: &Path,
    entry: &Path,
    target: &Path,
    req: &NewProject,
    path_env: OsString,
) -> Result<(), AppError> {
    let entry_text = entry
        .to_str()
        .ok_or_else(|| AppError::Invalid("path is not valid UTF-8".into()))?;
    let args = init_args(target, req);
    let mut all: Vec<&str> = vec![entry_text];
    all.extend(args.iter().map(String::as_str));
    let out = probe::run(&Probe {
        program,
        args: &all,
        cwd: target.parent(),
        path_env: Some(path_env),
        extra_env: crate::services::providers::studio_switches(),
        timeout: Duration::from_secs(60),
    })
    .map_err(|e| AppError::Invalid(format!("could not run Explainroo: {e}")))?;
    let parsed: Option<Value> = out
        .stdout
        .find('{')
        .and_then(|i| serde_json::from_str(out.stdout[i..].trim()).ok());
    if out.timed_out {
        return Err(AppError::Invalid(
            "explainroo init did not finish within 60 s".into(),
        ));
    }
    if out.code != Some(0) {
        let reason = parsed
            .as_ref()
            .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_string))
            .unwrap_or_else(|| {
                out.stderr
                    .lines()
                    .last()
                    .unwrap_or("no message")
                    .to_string()
            });
        return Err(AppError::Invalid(format!(
            "explainroo init failed: {}",
            crate::services::runner::output::redact(&reason)
        )));
    }
    let dir = parsed
        .as_ref()
        .and_then(|v| v.get("dir"))
        .and_then(|d| d.as_str())
        .map(PathBuf::from);
    let same = dir.as_deref().and_then(|d| dunce::canonicalize(d).ok())
        == dunce::canonicalize(target).ok();
    let mut missing: Vec<&str> = ["video.json", "script.md", "scenes.js"]
        .into_iter()
        .filter(|f| !target.join(f).is_file())
        .collect();
    if !same {
        missing.push("the folder Explainroo reported");
    }
    let title_ok = std::fs::read_to_string(target.join("video.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            v.get("title")
                .and_then(|t| t.as_str())
                .map(|t| t == req.title.trim())
        })
        .unwrap_or(false);
    if !missing.is_empty() || !title_ok {
        return Err(AppError::Invalid(format!(
            "explainroo init finished, but the new project is not as expected ({}). Nothing was deleted; check {}.",
            if missing.is_empty() {
                "the title in video.json differs".to_string()
            } else {
                format!("missing: {}", missing.join(", "))
            },
            target.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEMES: &str = r#"{"themes":{"paper":"hand-drawn marker","midnight":"dark developer look"},"music":["warm"]}"#;
    const FORMATS: &str = r#"{"formats":[{"name":"youtube","width":1920,"height":1080,"use":"YouTube"},{"name":"shorts","width":1080,"height":1920,"use":"Shorts"}]}"#;
    const VOICES: &str = r#"{"voices":{"am_eric":"American English, male","af_heart":"American English, female (default)","ef_dora":"Spanish, female (default)"},"languages":{"am_eric":"en","af_heart":"en","ef_dora":"es"}}"#;

    fn catalog() -> Catalog {
        parse_catalog(THEMES, FORMATS, VOICES).unwrap()
    }

    #[test]
    fn builds_the_catalog_from_explainroo_listings() {
        let c = catalog();
        assert_eq!(
            c.themes.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["midnight", "paper"]
        );
        assert_eq!(c.sizes[0].id, "16:9");
        assert_eq!(c.sizes[2].description, "1080×1920, Shorts");
        assert_eq!(
            c.languages
                .iter()
                .map(|l| l.label.as_str())
                .collect::<Vec<_>>(),
            ["English", "Spanish"]
        );
        assert_eq!(
            c.voices[0].id, "af_heart",
            "the default voice comes first in its language"
        );
        assert!(c.voices[0].is_default);
        assert!(parse_catalog("nope", FORMATS, VOICES).is_err());
        assert!(parse_catalog(r#"{"themes":{}}"#, FORMATS, VOICES).is_err());
    }

    #[test]
    fn folder_names_are_safe() {
        for ok in ["rust-chapter-4", "My Video 2", "épisode_1", "v1.2"] {
            assert!(validate_folder_name(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            " lead",
            "trail ",
            ".hidden",
            "..",
            "a/b",
            "a\\b",
            "x:y",
            "what?",
            "con",
            "LPT1.txt",
            "end.",
            "tab\there",
        ] {
            assert!(validate_folder_name(bad).is_err(), "{bad:?}");
        }
        assert!(validate_folder_name(&"x".repeat(MAX_FOLDER_CHARS + 1)).is_err());
    }

    fn req(parent: &Path) -> NewProject {
        NewProject {
            parent: parent.to_path_buf(),
            folder: "new-video".into(),
            title: "New video".into(),
            theme: "paper".into(),
            size: "16:9".into(),
            language: "en".into(),
            voice: "af_heart".into(),
        }
    }

    #[test]
    fn refuses_existing_targets_and_bad_choices() {
        let t = tempfile::tempdir().unwrap();
        let c = catalog();
        let target = validate(&req(t.path()), &c).unwrap();
        assert_eq!(
            target,
            dunce::canonicalize(t.path()).unwrap().join("new-video")
        );

        std::fs::create_dir(t.path().join("new-video")).unwrap();
        let err = validate(&req(t.path()), &c).unwrap_err().to_string();
        assert!(err.contains("already exists"), "{err}");
        std::fs::write(t.path().join("file"), "x").unwrap();
        assert!(
            validate(
                &NewProject {
                    folder: "file".into(),
                    ..req(t.path())
                },
                &c
            )
            .is_err(),
            "a file is never replaced"
        );

        let ok = NewProject {
            folder: "other".into(),
            ..req(t.path())
        };
        assert!(
            validate(
                &NewProject {
                    theme: "neon".into(),
                    ..ok.clone()
                },
                &c
            )
            .is_err()
        );
        assert!(
            validate(
                &NewProject {
                    size: "8k".into(),
                    ..ok.clone()
                },
                &c
            )
            .is_err()
        );
        assert!(
            validate(
                &NewProject {
                    voice: "ef_dora".into(),
                    ..ok.clone()
                },
                &c
            )
            .is_err(),
            "Spanish voice for English"
        );
        assert!(
            validate(
                &NewProject {
                    language: "es".into(),
                    voice: "ef_dora".into(),
                    ..ok.clone()
                },
                &c
            )
            .is_ok()
        );
        assert!(
            validate(
                &NewProject {
                    title: "  ".into(),
                    ..ok.clone()
                },
                &c
            )
            .is_err()
        );
        assert!(
            validate(
                &NewProject {
                    title: "a\nb".into(),
                    ..ok.clone()
                },
                &c
            )
            .is_err()
        );
        assert!(
            validate(
                &NewProject {
                    parent: t.path().join("missing"),
                    ..ok
                },
                &c
            )
            .is_err()
        );
    }

    #[test]
    fn init_arguments_use_single_tokens() {
        let r = NewProject {
            title: "--force me".into(),
            ..req(Path::new("/p"))
        };
        let args = init_args(Path::new("/p/new-video"), &r);
        assert_eq!(args[..2], ["init", "/p/new-video"]);
        assert!(
            args.contains(&"--title=--force me".to_string()),
            "a title can never become a flag"
        );
        assert_eq!(args.last().unwrap(), "--json");
    }

    /// A stand-in for `node explainroo.js init`: /bin/sh running a script that writes the files.
    #[cfg(unix)]
    fn fake_entry(dir: &Path, body: &str) -> PathBuf {
        let p = dir.join("fake-init.sh");
        std::fs::write(&p, body).unwrap();
        p
    }

    #[cfg(unix)]
    #[test]
    fn run_init_accepts_a_real_looking_project_and_rejects_a_broken_one() {
        let t = tempfile::tempdir().unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let good = fake_entry(
            t.path(),
            r#"dir="$2"; mkdir -p "$dir/assets"; printf '{"title": "New video"}' > "$dir/video.json"; : > "$dir/script.md"; : > "$dir/scenes.js"; printf '{"dir": "%s"}\n' "$dir""#,
        );
        let target = t.path().join("new-video");
        run_init(
            Path::new("/bin/sh"),
            &good,
            &target,
            &req(t.path()),
            path.clone(),
        )
        .unwrap();

        let failing = fake_entry(
            t.path(),
            r#"printf '{"error": "theme must be one of paper"}\n'; exit 1"#,
        );
        let err = run_init(
            Path::new("/bin/sh"),
            &failing,
            &t.path().join("x"),
            &req(t.path()),
            path.clone(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("theme must be one of paper"), "{err}");

        let partial = fake_entry(
            t.path(),
            r#"mkdir -p "$2"; printf '{"title": "New video"}' > "$2/video.json"; printf '{"dir": "%s"}\n' "$2""#,
        );
        let target2 = t.path().join("partial");
        let err = run_init(
            Path::new("/bin/sh"),
            &partial,
            &target2,
            &req(t.path()),
            path,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err.contains("script.md") && err.contains("Nothing was deleted"),
            "{err}"
        );
        assert!(
            target2.join("video.json").exists(),
            "Studio never deletes what init made"
        );
    }
}
