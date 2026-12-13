//! Which assets a project names (ARCHITECTURE, D.2 addendum).
//!
//! Explainroo finds assets by the strings in `scenes.js` (`s.image('assets/a.png')`, or the bare
//! `'a.png'`, which it also looks up under `assets/`) and in `video.json` (music, voice, logo,
//! fonts). Studio reads the string literals of the project's JavaScript and JSON files, outside
//! comments, and only claims what those literals establish:
//! - a literal naming an existing file (or folder) under `assets/` = **referenced**;
//! - a literal starting with `assets/` and naming a file that does not exist = **missing**;
//! - a path built at run time (template with `${}`, or a string joined with `+`) makes every file it
//!   could match **unknown**, so "no reference found" is only shown where it is reliable;
//! - simple constants are followed: `const DIR = 'assets/p/'` then `DIR + 'a.png'` or `${DIR}a.png`
//!   names `assets/p/a.png` exactly. A folder string in JavaScript is only a prefix, so the files it
//!   could name are unknown unless every use of the constant was followed. In JSON (`video.json`) a
//!   folder value is a real folder reference (a recording folder) and covers its files.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Literal {
    /// Static text; for templates the text with each `${...}` removed.
    pub text: String,
    /// Text before the first `${...}` (templates) or the literal itself (joined with `+`).
    pub prefix: String,
    pub line: u32,
    /// Built at run time: a template with `${}`, or a string next to `+`.
    pub dynamic: bool,
}

/// String literals of JavaScript or JSON source, skipping comments. Regular-expression literals are
/// not recognised; a quote inside one can at worst misread the rest of that line.
pub fn string_literals(src: &str) -> Vec<Literal> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line = 1u32;
    let mut last_code: Option<char> = None; // last non-space character outside strings and comments
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            line += 1;
            i += 1;
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                if chars[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
            continue;
        }
        if c == '\'' || c == '"' || c == '`' {
            let start_line = line;
            let mut text = String::new();
            let mut prefix: Option<String> = None;
            let mut dynamic = false;
            i += 1;
            while i < chars.len() {
                let d = chars[i];
                if d == '\\' {
                    if let Some(&n) = chars.get(i + 1) {
                        if n == '\n' {
                            line += 1;
                        }
                        text.push(n);
                    }
                    i += 2;
                    continue;
                }
                if d == c {
                    i += 1;
                    break;
                }
                if d == '\n' {
                    if c != '`' {
                        break; // unterminated: stop at the line end
                    }
                    line += 1;
                }
                if c == '`' && d == '$' && chars.get(i + 1) == Some(&'{') {
                    dynamic = true;
                    prefix.get_or_insert_with(|| text.clone());
                    let mut depth = 0;
                    i += 1;
                    while i < chars.len() {
                        match chars[i] {
                            '{' => depth += 1,
                            '}' => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            '\n' => line += 1,
                            _ => {}
                        }
                        i += 1;
                    }
                    i += 1;
                    continue;
                }
                text.push(d);
                i += 1;
            }
            let mut j = i;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            let joined = last_code == Some('+') || chars.get(j) == Some(&'+');
            if joined && !dynamic {
                dynamic = true;
                // `x + '.png'` has no usable prefix; `'assets/a/' + x` does.
                prefix = Some(if last_code == Some('+') {
                    String::new()
                } else {
                    text.clone()
                });
            }
            out.push(Literal {
                prefix: prefix.unwrap_or_else(|| text.clone()),
                text,
                line: start_line,
                dynamic,
            });
            last_code = Some(c);
            continue;
        }
        if !c.is_whitespace() {
            last_code = Some(c);
        }
        i += 1;
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefSite {
    pub file: String,
    pub line: u32,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicRef {
    pub file: String,
    pub line: u32,
    /// The literal as written, with `…` for the parts built at run time.
    pub pattern: String,
    /// Folder whose files it could name (`assets/brand/`), or `None` for any asset.
    pub scope: Option<String>,
}

/// What the project's sources say about assets.
#[derive(Debug, Default)]
pub struct Analysis {
    /// `assets/...` paths named exactly. `explicit` = written with the `assets/` prefix.
    pub exact: BTreeMap<String, (bool, Vec<RefSite>)>,
    /// Folders named (`assets/presenter/`); everything inside counts as referenced.
    pub folders: BTreeMap<String, Vec<RefSite>>,
    pub dynamic: Vec<DynamicRef>,
}

const MEDIA_EXT: &[&str] = &[
    "png", "jpg", "jpeg", "webp", "gif", "svg", "avif", "bmp", "ico", "wav", "mp3", "m4a", "aac",
    "flac", "ogg", "opus", "mp4", "mov", "webm", "m4v", "mkv", "woff2", "woff", "ttf", "otf",
];

fn has_media_ext(s: &str) -> bool {
    s.rsplit_once('.')
        .is_some_and(|(_, e)| MEDIA_EXT.contains(&e.to_ascii_lowercase().as_str()))
}

fn plausible(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 300
        && !s.contains("://")
        && !s.chars().any(|c| c.is_control() || c == '\\')
        && !s.split('/').any(|p| p == "..")
}

fn normalize(s: &str) -> &str {
    s.trim_start_matches("./").trim_start_matches('/')
}

/// A `NAME + 'x'` or `${NAME}x` whose `NAME` is a string constant of the same file.
#[derive(Debug)]
struct Followed {
    line: u32,
    /// The literal part after the constant, as the lexer reports it.
    suffix: String,
    full: String,
}

fn line_at(src: &str, byte: usize) -> u32 {
    1 + src[..byte].bytes().filter(|b| *b == b'\n').count() as u32
}

/// Follows `const NAME = '...'` into `NAME + '...'` and `` `${NAME}...` ``. Returns the followed
/// paths and the constant values whose every use was followed (fully explained prefixes).
fn follow_constants(src: &str) -> (Vec<Followed>, Vec<String>) {
    let decl = regex::Regex::new(
        r#"(?m)^[ \t]*(export\s+)?(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=\s*(['"])([^'"\n]*)['"]\s*;?"#,
    )
    .expect("valid regex");
    let mut followed = Vec::new();
    let mut explained = Vec::new();
    for c in decl.captures_iter(src) {
        let (exported, name, value) = (c.get(1).is_some(), &c[2], c[4].to_string());
        let n = regex::escape(name);
        let plus = regex::Regex::new(&format!(r#"(?:^|[^\w$.]){n}\s*\+\s*(['"])([^'"\n]*)['"]"#))
            .expect("valid regex");
        let tpl =
            regex::Regex::new(&format!(r"`\$\{{\s*{n}\s*\}}([^`$\n]*)`")).expect("valid regex");
        let uses =
            regex::Regex::new(&format!(r"(?:^|[^\w$.]){n}(?:[^\w$]|$)")).expect("valid regex");
        let mut count = 0;
        for m in plus.captures_iter(src) {
            count += 1;
            let suffix = m[2].to_string();
            followed.push(Followed {
                line: line_at(src, m.get(0).expect("match").start()),
                full: format!("{value}{suffix}"),
                suffix,
            });
        }
        for m in tpl.captures_iter(src) {
            count += 1;
            let suffix = m[1].to_string();
            followed.push(Followed {
                line: line_at(src, m.get(0).expect("match").start()),
                full: format!("{value}{suffix}"),
                suffix,
            });
        }
        // Uses other than the declaration itself; all of them followed means nothing is hidden.
        let all_uses = uses.find_iter(src).count().saturating_sub(1);
        if !exported && count > 0 && count == all_uses {
            explained.push(value);
        }
    }
    (followed, explained)
}

impl Analysis {
    /// Adds one source file. `exists(path)` / `is_dir(path)` look at `assets/...` paths.
    pub fn add_source(
        &mut self,
        file: &str,
        src: &str,
        exists: &dyn Fn(&str) -> bool,
        is_dir: &dyn Fn(&str) -> bool,
    ) {
        let json = file.to_ascii_lowercase().ends_with(".json");
        let (followed, explained) = if json {
            (Vec::new(), Vec::new())
        } else {
            follow_constants(src)
        };
        let mut literals = string_literals(src);
        // Followed constants replace the half-literals the lexer saw.
        literals.retain(|l| {
            !(l.dynamic
                && followed
                    .iter()
                    .any(|f| f.line == l.line && f.suffix == l.text))
        });
        literals.extend(followed.into_iter().map(|f| Literal {
            prefix: f.full.clone(),
            text: f.full,
            line: f.line,
            dynamic: false,
        }));
        for lit in literals {
            let site = RefSite {
                file: file.to_string(),
                line: lit.line,
            };
            if lit.dynamic {
                let p = normalize(&lit.prefix);
                let relevant = p.starts_with("assets/")
                    || lit.text.contains("assets/")
                    || has_media_ext(&lit.text)
                    || (lit.prefix == lit.text && lit.text.ends_with('/') && plausible(&lit.text));
                if !relevant {
                    continue;
                }
                let scope = p
                    .starts_with("assets/")
                    .then(|| p.rfind('/').map(|k| p[..=k].to_string()))
                    .flatten()
                    .filter(|f| f != "assets/");
                self.dynamic.push(DynamicRef {
                    file: site.file,
                    line: site.line,
                    pattern: pattern_of(&lit),
                    scope,
                });
                continue;
            }
            let t = normalize(&lit.text);
            if !plausible(t) {
                continue;
            }
            let explicit = t.starts_with("assets/");
            let candidate = if explicit {
                t.to_string()
            } else if has_media_ext(t) || t.ends_with('/') {
                format!("assets/{t}")
            } else {
                continue;
            };
            if candidate == "assets/" {
                continue;
            }
            let folder = candidate.trim_end_matches('/');
            if candidate.ends_with('/') || (!has_media_ext(&candidate) && is_dir(folder)) {
                if !is_dir(folder) || explained.contains(&lit.text) {
                    continue;
                }
                if json {
                    self.folders
                        .entry(format!("{folder}/"))
                        .or_default()
                        .push(site);
                } else {
                    // In code a folder string is a prefix for names built elsewhere.
                    self.dynamic.push(DynamicRef {
                        file: site.file,
                        line: site.line,
                        pattern: format!("{folder}/…"),
                        scope: Some(format!("{folder}/")),
                    });
                }
                continue;
            }
            // A bare name only counts when the file is there (Explainroo's own fallback).
            if explicit || exists(&candidate) {
                let e = self.exact.entry(candidate).or_insert((false, Vec::new()));
                e.0 |= explicit;
                e.1.push(site);
            }
        }
    }

    pub fn usage(&self, rel: &str) -> Usage {
        if let Some((_, sites)) = self.exact.get(rel) {
            return Usage::Referenced {
                sites: sites.clone(),
                via_folder: None,
            };
        }
        if let Some((f, sites)) = self
            .folders
            .iter()
            .find(|(f, _)| rel.starts_with(f.as_str()))
        {
            return Usage::Referenced {
                sites: sites.clone(),
                via_folder: Some(f.clone()),
            };
        }
        let could: Vec<_> = self
            .dynamic
            .iter()
            .filter(|d| d.scope.as_ref().is_none_or(|s| rel.starts_with(s.as_str())))
            .cloned()
            .collect();
        if could.is_empty() {
            Usage::NoReferenceFound
        } else {
            Usage::Unknown { built_by: could }
        }
    }
}

fn pattern_of(lit: &Literal) -> String {
    if lit.prefix == lit.text && !lit.text.is_empty() {
        format!("{}…", lit.text)
    } else if lit.prefix.is_empty() {
        format!("…{}", lit.text)
    } else {
        format!(
            "{}…{}",
            lit.prefix,
            &lit.text[lit.prefix.len().min(lit.text.len())..]
        )
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum Usage {
    Referenced {
        sites: Vec<RefSite>,
        via_folder: Option<String>,
    },
    /// Paths built at run time could name this file; Studio cannot tell.
    Unknown {
        built_by: Vec<DynamicRef>,
    },
    NoReferenceFound,
}
