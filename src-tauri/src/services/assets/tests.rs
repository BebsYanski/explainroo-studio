use super::refs::{Analysis, Usage, string_literals};
use super::thumbs::Thumbs;
use super::*;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::symlink;

/// Every file under `dir` with its bytes, to prove nothing in a project changed.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    fn walk(root: &Path, d: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut es: Vec<_> = fs::read_dir(d).unwrap().flatten().collect();
        es.sort_by_key(|e| e.file_name());
        for e in es {
            let p = e.path();
            let ft = e.file_type().unwrap();
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .display()
                .to_string()
                .replace('\\', "/");
            if ft.is_symlink() {
                out.push((
                    rel,
                    fs::read_link(&p)
                        .unwrap()
                        .display()
                        .to_string()
                        .into_bytes(),
                ));
            } else if ft.is_dir() {
                out.push((rel.clone() + "/", vec![]));
                walk(root, &p, out);
            } else {
                out.push((rel, fs::read(&p).unwrap()));
            }
        }
    }
    walk(dir, dir, &mut out);
    out
}

fn png(path: &Path, w: u32, h: u32) {
    // Noisy pixels so large test images are also large files (not inlined as they are).
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let n = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)).wrapping_mul(97);
        image::Rgb([n as u8, (n >> 8) as u8, (n >> 16) as u8])
    });
    img.save(path).unwrap();
}

fn project() -> (tempfile::TempDir, PathBuf) {
    let t = tempfile::tempdir().unwrap();
    let p = t.path().join("p");
    fs::create_dir_all(p.join("assets/brand")).unwrap();
    fs::create_dir_all(p.join("assets/presenter")).unwrap();
    fs::create_dir_all(p.join("assets/bg")).unwrap();
    png(&p.join("assets/logo.png"), 8, 8);
    png(&p.join("assets/cables.png"), 8, 8);
    png(&p.join("assets/spare.png"), 8, 8);
    png(&p.join("assets/brand/mark.png"), 8, 8);
    png(&p.join("assets/presenter/face.png"), 8, 8);
    png(&p.join("assets/bg/bg-dark.png"), 8, 8);
    fs::write(p.join("assets/music.mp3"), "not really audio").unwrap();
    fs::write(p.join("assets/.DS_Store"), "x").unwrap();
    fs::write(
        p.join("scenes.js"),
        "// s.image('assets/commented-out.png')\n\
         /* s.clip('assets/old.mp4') */\n\
         export default {\n\
           intro(s) { s.image('assets/logo.png'); s.image(\"cables.png\"); },\n\
           outro(s) { s.clip('assets/clips/gone.mp4'); s.image(`assets/bg/bg-${kind}.png`); },\n\
         };\n",
    )
    .unwrap();
    fs::write(
        p.join("video.json"),
        r#"{"title":"T","music":{"src":"assets/music.mp3"},"voice":{"provider":"recording","src":"assets/presenter/"},"brand":{"logo":"assets/brand/missing-logo.svg"}}"#,
    )
    .unwrap();
    let p = dunce::canonicalize(&p).unwrap();
    (t, p)
}

#[test]
fn literals_skip_comments_and_mark_built_paths() {
    let l = string_literals(
        "// 'a.png'\n/* \"b.png\" */ x('c.png'); y(`d/${e}.png`); z('f/' + g); w(h + '.svg'); `plain`",
    );
    let got: Vec<_> = l
        .iter()
        .map(|l| (l.text.as_str(), l.prefix.as_str(), l.dynamic, l.line))
        .collect();
    assert_eq!(
        got,
        vec![
            ("c.png", "c.png", false, 2),
            ("d/.png", "d/", true, 2),
            ("f/", "f/", true, 2),
            (".svg", "", true, 2),
            ("plain", "plain", false, 2),
        ]
    );
    // Escapes and unterminated strings do not derail the rest.
    let l = string_literals("a('it\\'s.png');\nb('broken\nc('ok.png')");
    assert!(l.iter().any(|x| x.text == "it's.png"));
    assert!(l.iter().any(|x| x.text == "ok.png" && x.line == 3));
}

#[test]
fn states_are_only_claimed_where_the_sources_establish_them() {
    let (_t, p) = project();
    let before = snapshot(&p);
    let l = list(&p);
    let usage = |rel: &str| {
        l.entries
            .iter()
            .find(|e| e.rel_path == rel)
            .map(|e| e.usage.clone())
            .unwrap()
    };
    let state = |rel: &str| match usage(rel) {
        Usage::Referenced { .. } => "referenced",
        Usage::Unknown { .. } => "unknown",
        Usage::NoReferenceFound => "none",
    };
    assert!(l.has_assets_dir);
    assert_eq!(state("assets/logo.png"), "referenced");
    assert_eq!(
        state("assets/cables.png"),
        "referenced",
        "bare names resolve under assets/ like Explainroo"
    );
    assert_eq!(state("assets/music.mp3"), "referenced", "video.json counts");
    assert_eq!(
        state("assets/presenter/face.png"),
        "referenced",
        "folder references cover their files"
    );
    assert_eq!(
        state("assets/bg/bg-dark.png"),
        "unknown",
        "a built path could name it"
    );
    assert_eq!(state("assets/spare.png"), "none");
    assert_eq!(state("assets/brand/mark.png"), "none");
    if let Usage::Referenced { sites, .. } = usage("assets/logo.png") {
        assert_eq!(
            sites,
            vec![RefSite {
                file: "scenes.js".into(),
                line: 4
            }]
        );
    }
    let missing: Vec<_> = l.missing.iter().map(|m| m.rel_path.as_str()).collect();
    assert_eq!(
        missing,
        vec!["assets/brand/missing-logo.svg", "assets/clips/gone.mp4"]
    );
    assert!(
        !l.entries.iter().any(|e| e.rel_path.contains("DS_Store")),
        "hidden files are skipped"
    );
    assert!(!l.entries.iter().any(|e| e.rel_path.contains("commented")));
    assert_eq!(l.dynamic.len(), 1);
    assert_eq!(l.dynamic[0].scope.as_deref(), Some("assets/bg/"));
    assert_eq!(l.sources, vec!["scenes.js", "video.json"]);
    assert_eq!(snapshot(&p), before, "listing never changes the project");
}

#[test]
fn a_path_built_from_anything_makes_every_unreferenced_state_unknown() {
    let (_t, p) = project();
    fs::write(p.join("extra.js"), "export const f = (n) => n + '.png';\n").unwrap();
    let l = list(&p);
    for e in &l.entries {
        assert!(
            !matches!(e.usage, Usage::NoReferenceFound),
            "{} must not be called unreferenced",
            e.rel_path
        );
    }
}

#[test]
#[cfg(unix)]
fn links_are_listed_but_never_followed_previewed_or_opened() {
    let (t, p) = project();
    let outside = t.path().join("secret.png");
    png(&outside, 4, 4);
    symlink(&outside, p.join("assets/link.png")).unwrap();
    symlink(t.path(), p.join("assets/linkdir")).unwrap();
    let l = list(&p);
    let link = l
        .entries
        .iter()
        .find(|e| e.rel_path == "assets/link.png")
        .unwrap();
    assert!(link.link);
    assert!(
        !l.entries
            .iter()
            .any(|e| e.rel_path.starts_with("assets/linkdir/")),
        "linked folders are not walked"
    );
    assert!(resolve(&p, "assets/link.png").is_err());
}

#[test]
fn resolve_refuses_anything_outside_assets_or_not_a_file() {
    let (_t, p) = project();
    for bad in [
        "assets/../scenes.js",
        "scenes.js",
        "assets/.DS_Store",
        "/etc/passwd",
        "assets",
        "assets/brand",
    ] {
        assert!(resolve(&p, bad).is_err(), "{bad} must be refused");
    }
    assert!(resolve(&p, "assets/logo.png").is_ok());
}

#[test]
fn a_project_without_an_assets_folder_is_reported_not_created() {
    let t = tempfile::tempdir().unwrap();
    fs::write(t.path().join("scenes.js"), "s.image('assets/a.png')").unwrap();
    let l = list(t.path());
    assert!(!l.has_assets_dir);
    assert!(l.entries.is_empty());
    assert_eq!(l.missing.len(), 1);
    assert!(!t.path().join("assets").exists());
}

#[test]
fn the_signature_changes_with_assets_and_sources_only() {
    let (_t, p) = project();
    let a = signature(&p);
    assert_eq!(a, signature(&p));
    fs::write(p.join("script.md"), "# changed narration\n").unwrap();
    assert_eq!(a, signature(&p), "narration is not a reference source");
    png(&p.join("assets/new.png"), 2, 2);
    let b = signature(&p);
    assert_ne!(a, b);
    fs::write(p.join("scenes.js"), "s.image('assets/new.png')\n").unwrap();
    assert_ne!(b, signature(&p));
}

#[test]
fn image_details_come_from_the_file_and_svg_from_its_root_element() {
    let (_t, p) = project();
    png(&p.join("assets/wide.png"), 40, 10);
    let d = details(&p.join("assets/wide.png"), "assets/wide.png", None);
    assert_eq!(
        (d.width, d.height, d.format.as_deref()),
        (Some(40), Some(10), Some("PNG"))
    );
    fs::write(p.join("assets/a.svg"), r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" width="120px" height="30">"#).unwrap();
    assert_eq!(svg_size(&p.join("assets/a.svg")), Some((120, 30)));
    fs::write(
        p.join("assets/b.svg"),
        r#"<svg viewBox="0 0 64.4 32" xmlns="x">"#,
    )
    .unwrap();
    assert_eq!(svg_size(&p.join("assets/b.svg")), Some((64, 32)));
    let d = details(&p.join("assets/music.mp3"), "assets/music.mp3", None);
    assert!(d.note.unwrap().contains("ffprobe"));
}

#[test]
fn thumbnails_are_cached_outside_the_project_and_keyed_by_content_state() {
    let (t, p) = project();
    let before_small = snapshot(&p);
    let cache = t.path().join("studio-data/cache/thumbnails");
    let thumbs = Thumbs::new(cache.clone());
    // Small images are shown as they are; nothing is written anywhere.
    let small = thumbs
        .get(&p.join("assets/logo.png"), None)
        .unwrap()
        .unwrap();
    assert!(small.starts_with("data:image/png;base64,"));
    assert!(!cache.exists());
    // A large image is scaled down once, stored in the cache, then reused.
    png(&p.join("assets/big.png"), 1600, 900);
    let before = snapshot(&p);
    let first = thumbs
        .get(&p.join("assets/big.png"), None)
        .unwrap()
        .unwrap();
    assert!(first.starts_with("data:image/jpeg;base64,"));
    let names: Vec<_> = fs::read_dir(&cache)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 1);
    assert!(super::thumbs::is_thumb_name_for_tests(&names[0]));
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::STANDARD,
        first.split(',').nth(1).unwrap(),
    )
    .unwrap();
    let decoded = image::load_from_memory(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (320, 180));
    assert_eq!(
        thumbs
            .get(&p.join("assets/big.png"), None)
            .unwrap()
            .unwrap(),
        first
    );
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
    // A changed file gets a new thumbnail.
    std::thread::sleep(std::time::Duration::from_millis(20));
    png(&p.join("assets/big.png"), 1000, 1000);
    let changed = thumbs
        .get(&p.join("assets/big.png"), None)
        .unwrap()
        .unwrap();
    assert_ne!(changed, first);
    // Audio has none; a broken image gives none instead of an error page.
    assert!(
        thumbs
            .get(&p.join("assets/music.mp3"), None)
            .unwrap()
            .is_none()
    );
    fs::write(p.join("assets/broken.jpg"), vec![0u8; 200_000]).unwrap();
    assert!(
        thumbs
            .get(&p.join("assets/broken.jpg"), None)
            .unwrap()
            .is_none()
    );
    let mut after = snapshot(&p);
    after.retain(|(n, _)| n != "assets/big.png" && n != "assets/broken.jpg");
    let mut expected = before.clone();
    expected.retain(|(n, _)| n != "assets/big.png");
    assert_eq!(after, expected, "thumbnails never write into the project");
    assert!(before_small.len() < before.len());
}

#[test]
fn pruning_removes_only_old_thumbnails() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("thumbs");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("notes.txt"), "keep").unwrap();
    let thumbs = Thumbs::new(dir.clone());
    thumbs.prune();
    assert!(dir.join("notes.txt").exists());
}

/// Real ffmpeg when installed (skipped on CI machines without it).
#[test]
fn video_thumbnail_and_audio_details_with_ffmpeg() {
    let (Some(ffmpeg), Some(ffprobe)) = (
        crate::services::environment::locate::find_tool("ffmpeg"),
        crate::services::environment::locate::find_tool("ffprobe"),
    ) else {
        eprintln!("ffmpeg/ffprobe not installed: skipped");
        return;
    };
    let (t, p) = project();
    let run = |args: &[&str]| {
        assert!(
            std::process::Command::new(&ffmpeg)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    let clip = p.join("assets/clip.mp4");
    let tone = p.join("assets/tone.wav");
    run(&[
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "testsrc=s=640x360:d=2",
        "-pix_fmt",
        "yuv420p",
        clip.to_str().unwrap(),
    ]);
    run(&[
        "-v",
        "error",
        "-f",
        "lavfi",
        "-i",
        "sine=d=1.5",
        tone.to_str().unwrap(),
    ]);
    let before = snapshot(&p);
    let d = details(&clip, "assets/clip.mp4", Some(&ffprobe));
    assert_eq!((d.width, d.height), (Some(640), Some(360)));
    assert!((d.duration_seconds.unwrap() - 2.0).abs() < 0.2);
    let a = details(&tone, "assets/tone.wav", Some(&ffprobe));
    assert!((a.duration_seconds.unwrap() - 1.5).abs() < 0.2);
    assert_eq!((a.width, a.video_codec.as_deref()), (None, None));
    assert!(a.audio_codec.is_some());
    let thumbs = Thumbs::new(t.path().join("cache"));
    let th = thumbs.get(&clip, Some(&ffmpeg)).unwrap().unwrap();
    assert!(th.starts_with("data:image/jpeg;base64,"));
    assert_eq!(
        snapshot(&p),
        before,
        "probing and thumbnails never touch the project"
    );
}

#[test]
fn ffprobe_any_handles_audio_without_video_and_cover_art() {
    let j = r#"{"streams":[{"codec_type":"audio","codec_name":"mp3"},{"codec_type":"video","codec_name":"mjpeg","width":500,"height":500,"disposition":{"attached_pic":1}}],"format":{"duration":"3.5","format_long_name":"MP2/3 (MPEG audio layer 2/3)"}}"#;
    let (m, f) = crate::services::media::parse_ffprobe_any(j).unwrap();
    assert_eq!(
        (m.width, m.video_codec, m.audio_codec.as_deref()),
        (None, None, Some("mp3"))
    );
    assert_eq!(m.duration_seconds, Some(3.5));
    assert_eq!(f.as_deref(), Some("MP2/3 (MPEG audio layer 2/3)"));
    assert!(crate::services::media::parse_ffprobe_any(r#"{"streams":[],"format":{}}"#).is_none());
}

#[test]
fn analysis_ignores_urls_and_parent_paths() {
    let mut a = Analysis::default();
    let no = |_: &str| false;
    a.add_source(
        "scenes.js",
        "x('https://e.com/a.png'); y('assets/../video.json'); z('assets/');",
        &no,
        &no,
    );
    assert!(a.exact.is_empty() && a.folders.is_empty() && a.dynamic.is_empty());
}

#[test]
fn media_types_cover_previewable_assets() {
    use crate::services::media_server::content_type;
    for (f, t) in [
        ("a.mp3", "audio/mpeg"),
        ("a.WAV", "audio/wav"),
        ("a.svg", "image/svg+xml"),
        ("a.mov", "video/quicktime"),
        ("a.bin", "application/octet-stream"),
    ] {
        assert_eq!(content_type(Path::new(f)), t);
    }
}

#[test]
fn constants_are_followed_and_code_folder_strings_are_only_prefixes() {
    let (_t, p) = project();
    png(&p.join("assets/presenter/avatar.png"), 4, 4);
    png(&p.join("assets/presenter/unused.png"), 4, 4);
    fs::write(p.join("video.json"), "{}").unwrap();
    fs::write(
        p.join("presenter.js"),
        "const DIR = 'assets/presenter/';\nexport const CLEM = {\n  avatar: DIR + 'avatar.png',\n  face: `${DIR}face.png`,\n};\n",
    )
    .unwrap();
    let l = list(&p);
    let state = |rel: &str| match &l.entries.iter().find(|e| e.rel_path == rel).unwrap().usage {
        Usage::Referenced { sites, .. } => format!("ref:{}", sites[0].line),
        Usage::Unknown { .. } => "unknown".into(),
        Usage::NoReferenceFound => "none".into(),
    };
    assert_eq!(state("assets/presenter/avatar.png"), "ref:3");
    assert_eq!(state("assets/presenter/face.png"), "ref:4");
    assert_eq!(
        state("assets/presenter/unused.png"),
        "none",
        "every use of DIR was followed"
    );
    assert!(!l.dynamic.iter().any(|d| d.file == "presenter.js"));

    // A constant also used in a way Studio cannot follow leaves its folder unknown.
    fs::write(
        p.join("presenter.js"),
        "const DIR = 'assets/presenter/';\nexport const a = DIR + 'avatar.png';\nexport const pick = (n) => DIR + n;\n",
    )
    .unwrap();
    let l = list(&p);
    let usage = |rel: &str| {
        l.entries
            .iter()
            .find(|e| e.rel_path == rel)
            .unwrap()
            .usage
            .clone()
    };
    assert!(matches!(
        usage("assets/presenter/avatar.png"),
        Usage::Referenced { .. }
    ));
    assert!(matches!(
        usage("assets/presenter/unused.png"),
        Usage::Unknown { .. }
    ));
    assert!(
        matches!(usage("assets/spare.png"), Usage::NoReferenceFound),
        "outside the folder stays reliable"
    );
}
