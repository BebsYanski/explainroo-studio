use super::*;
use std::fs;

struct Fx {
    _t: tempfile::TempDir,
    db: Db,
    project: PathBuf,
    id: i64,
    backups: Backups,
}

fn fx() -> Fx {
    let t = tempfile::tempdir().unwrap();
    let db = crate::db::open(&t.path().join("data/studio.db")).unwrap();
    let project = t.path().join("p");
    fs::create_dir_all(project.join("build")).unwrap();
    fs::create_dir_all(project.join("lib/deep")).unwrap();
    fs::write(project.join("video.json"), "{\"title\":\"T\"}\n").unwrap();
    fs::write(project.join("script.md"), "# T\n\n## intro\nHello.\n").unwrap();
    fs::write(project.join("scenes.js"), "export default {};\n").unwrap();
    fs::write(project.join("lib/deep/helper.js"), "x\n").unwrap();
    fs::write(project.join("build/timeline.json"), "{}").unwrap();
    fs::write(project.join("cover.png"), "png").unwrap();
    fs::write(project.join(".env"), "SECRET=1").unwrap();
    db.import_paths(&[project.display().to_string()]).unwrap();
    let id = db.list_projects().unwrap()[0].id;
    let project = dunce::canonicalize(&project).unwrap();
    Fx {
        backups: Backups {
            root: t.path().join("data/backups"),
        },
        _t: t,
        db,
        project,
        id,
    }
}

impl Fx {
    fn t(&self) -> Target<'_> {
        Target {
            db: &self.db,
            project_id: self.id,
            dir: &self.project,
        }
    }
}

fn sha(f: &Fx, rel: &str) -> String {
    read(&f.project, rel).unwrap().stamp.sha256
}

#[test]
fn lists_editable_files_main_first_and_skips_generated_hidden_and_binary() {
    let f = fx();
    let names: Vec<String> = list(&f.project).into_iter().map(|e| e.rel_path).collect();
    assert_eq!(
        names,
        ["script.md", "scenes.js", "video.json", "lib/deep/helper.js"]
    );
}

#[test]
fn refuses_paths_outside_hidden_binary_or_through_links() {
    let f = fx();
    for bad in [
        "",
        "/etc/passwd.md",
        "../x.md",
        "lib/../video.json",
        ".env",
        "cover.png",
        "missing.md",
        "lib",
    ] {
        assert!(resolve(&f.project, bad).is_err(), "{bad:?}");
    }
    #[cfg(unix)]
    {
        let outside = f._t.path().join("outside.md");
        fs::write(&outside, "x").unwrap();
        std::os::unix::fs::symlink(&outside, f.project.join("link.md")).unwrap();
        std::os::unix::fs::symlink(f._t.path(), f.project.join("dirlink")).unwrap();
        assert!(resolve(&f.project, "link.md").is_err());
        assert!(resolve(&f.project, "dirlink/outside.md").is_err());
        assert!(!list(&f.project).iter().any(|e| e.rel_path.contains("link")));
    }
}

#[test]
fn saves_with_a_backup_and_never_over_an_outside_change() {
    let f = fx();
    let base = sha(&f, "script.md");
    let out = f
        .backups
        .save(
            &f.t(),
            "script.md",
            "# T\n\n## intro\nHi there.\n",
            &base,
            "save",
        )
        .unwrap();
    let SaveOutcome::Saved {
        backup_id: Some(b), ..
    } = out
    else {
        panic!("{out:?}")
    };
    assert_eq!(
        fs::read_to_string(f.project.join("script.md")).unwrap(),
        "# T\n\n## intro\nHi there.\n"
    );
    let backups = f.db.list_backups(f.id, "script.md").unwrap();
    assert_eq!((backups[0].id, backups[0].reason.as_str()), (b, "save"));
    assert!(
        !f.project
            .join("build")
            .read_dir()
            .unwrap()
            .any(|e| e.unwrap().file_name() != "timeline.json"),
        "nothing written into the project but the file"
    );

    // Someone edits the file in VS Code; Studio's save with the old stamp must not overwrite it.
    fs::write(f.project.join("script.md"), "changed outside\n").unwrap();
    let out = f
        .backups
        .save(&f.t(), "script.md", "mine\n", &base, "save")
        .unwrap();
    assert!(matches!(out, SaveOutcome::Conflict { .. }));
    assert_eq!(
        fs::read_to_string(f.project.join("script.md")).unwrap(),
        "changed outside\n"
    );
    // No temporary files left behind.
    assert!(
        fs::read_dir(&f.project).unwrap().all(|e| !e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("studio-"))
    );
}

#[test]
fn invalid_json_is_never_saved() {
    let f = fx();
    let base = sha(&f, "video.json");
    let err = f
        .backups
        .save(&f.t(), "video.json", "{ \"title\": ", &base, "save")
        .unwrap_err();
    assert!(err.to_string().contains("not valid JSON"));
    assert_eq!(
        fs::read_to_string(f.project.join("video.json")).unwrap(),
        "{\"title\":\"T\"}\n"
    );
    assert!(f.db.list_backups(f.id, "video.json").unwrap().is_empty());
}

#[test]
fn keeps_crlf_line_endings_and_skips_unchanged_saves() {
    let f = fx();
    fs::write(f.project.join("script.md"), "a\r\nb\r\n").unwrap();
    let base = sha(&f, "script.md");
    // An editor that normalised to \n gets the file's own line endings back.
    f.backups
        .save(&f.t(), "script.md", "a\nb\nc\n", &base, "save")
        .unwrap();
    assert_eq!(
        fs::read(f.project.join("script.md")).unwrap(),
        b"a\r\nb\r\nc\r\n"
    );
    let base = sha(&f, "script.md");
    let out = f
        .backups
        .save(&f.t(), "script.md", "a\nb\nc\n", &base, "save")
        .unwrap();
    assert!(
        matches!(
            out,
            SaveOutcome::Saved {
                backup_id: None,
                ..
            }
        ),
        "no change, no backup"
    );
}

#[test]
fn restoring_a_backup_backs_up_the_current_file_first() {
    let f = fx();
    let base = sha(&f, "scenes.js");
    f.backups
        .save(&f.t(), "scenes.js", "v2\n", &base, "save")
        .unwrap();
    let first = f.db.list_backups(f.id, "scenes.js").unwrap()[0].id;
    let now = sha(&f, "scenes.js");
    std::thread::sleep(std::time::Duration::from_millis(5));
    f.backups.restore(&f.t(), first, &now).unwrap();
    assert_eq!(
        fs::read_to_string(f.project.join("scenes.js")).unwrap(),
        "export default {};\n"
    );
    let list = f.db.list_backups(f.id, "scenes.js").unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].reason, "restore");
    // A backup id of another project is refused.
    assert!(
        f.backups
            .restore(
                &Target {
                    project_id: f.id + 1,
                    ..f.t()
                },
                first,
                &now
            )
            .is_err()
    );
}

#[test]
fn reports_non_utf8_files_instead_of_garbling_them() {
    let f = fx();
    fs::write(f.project.join("notes.txt"), [0xff, 0xfe, 0x00]).unwrap();
    assert!(
        read(&f.project, "notes.txt")
            .unwrap_err()
            .to_string()
            .contains("not UTF-8")
    );
}
