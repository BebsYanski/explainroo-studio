use super::*;
use crate::services::runner::child_env::is_withheld;
use serde_json::json;
use sha2::{Digest, Sha256};

const FIXTURE: &str = include_str!("fixtures/services-0.5.0.json");

#[test]
fn the_real_0_5_catalogue_is_read_merged_and_marks_only_verified_keys_storable() {
    let c = parse_catalogue(FIXTURE).unwrap();
    assert_eq!(c.skipped, 0);
    assert_eq!(
        c.steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        [
            "voice", "timing", "images", "clips", "music", "sharing", "posting"
        ]
    );
    let by = |id: &str| c.services.iter().find(|s| s.id == id).unwrap();
    // OpenRouter is listed under images and clips: one service, two uses with their own words.
    let or = by("openrouter");
    assert_eq!(
        c.services.iter().filter(|s| s.id == "openrouter").count(),
        1
    );
    assert_eq!(
        or.uses.iter().map(|u| u.step.as_str()).collect::<Vec<_>>(),
        ["images", "clips"]
    );
    assert_ne!(or.uses[0].cost, or.uses[1].cost);
    assert_eq!(or.env, ["OPENROUTER_API_KEY"]);
    assert!(!or.storable, "no verified free check for OpenRouter");
    let el = by("elevenlabs");
    assert!(el.storable && !el.free && el.env == ["ELEVENLABS_API_KEY"]);
    assert_eq!(el.explainroo_has_key, Some(false));
    assert!(by("cartesia").storable);
    let yt = by("youtube");
    assert_eq!(yt.login.as_deref(), Some("oauth"));
    assert!(!yt.storable);
    assert!(by("kokoro").free && by("kokoro").env.is_empty() && !by("kokoro").storable);
    assert_eq!(by("kokoro").explainroo_has_key, None);
    assert_eq!(by("cloud").status, "coming");
    assert_eq!(c.services.iter().filter(|s| s.storable).count(), 2);
}

#[test]
fn the_catalogue_tolerates_newer_and_older_shapes() {
    let doc = json!({
        "steps": [{"id": "voice"}, {"name": "no id"}],
        "services": [
            {"id": "elevenlabs", "step": "voice", "setup": {"env": ["ELEVENLABS_API_KEY"]}, "brand_new_field": {"x": 1}},
            {"id": "future", "step": ["voice", "translation"], "status": "beta", "free": true},
            {"step": "voice"},
            {"id": "nostep"},
            {"id": "weird-env", "step": "voice", "setup": {"env": ["lower-case", "OK_NAME"]}},
            {"id": "cartesia", "step": "voice", "setup": {"env": ["CARTESIA_KEY_RENAMED"]}}
        ],
        "extra": true
    });
    let c = parse_catalogue(&format!("progress text first\n{doc}")).unwrap();
    assert_eq!(c.skipped, 2);
    assert_eq!(c.steps.len(), 1);
    let future = c.services.iter().find(|s| s.id == "future").unwrap();
    assert_eq!(future.status, "beta");
    assert_eq!(future.uses.len(), 2);
    assert_eq!(
        c.services.iter().find(|s| s.id == "weird-env").unwrap().env,
        ["OK_NAME"]
    );
    assert!(
        c.services
            .iter()
            .find(|s| s.id == "elevenlabs")
            .unwrap()
            .storable
    );
    // A renamed variable means Studio's check no longer matches: not storable.
    assert!(
        !c.services
            .iter()
            .find(|s| s.id == "cartesia")
            .unwrap()
            .storable
    );

    for bad in [
        "",
        "no json here",
        "{not json",
        "{\"steps\": []}",
        "{\"services\": 3}",
    ] {
        assert!(parse_catalogue(bad).is_err(), "{bad}");
    }
}

#[test]
fn check_results_are_classified_without_the_key() {
    let ok = classify(Some(0), false, "{\"voices\": [{}, {}, {}]}", "");
    assert_eq!(ok, CheckOutcome::Accepted { voices: 3 });
    let refused = classify(
        Some(1),
        false,
        "{\"error\": \"ElevenLabs rejected the API key. Ask the user to check the key and its permissions.\"}",
        "",
    );
    assert!(matches!(refused, CheckOutcome::Refused { .. }));
    let cartesia = classify(
        Some(1),
        false,
        "",
        "Cartesia rejected the key. Check the key at play.cartesia.ai/keys.\n",
    );
    assert!(matches!(cartesia, CheckOutcome::Refused { .. }));
    let offline = classify(
        Some(1),
        false,
        "{\"error\": \"ElevenLabs did not answer. Check your connection and try again.\"}",
        "",
    );
    assert!(matches!(offline, CheckOutcome::Unreachable { .. }));
    assert!(matches!(
        classify(None, true, "", ""),
        CheckOutcome::Unreachable { .. }
    ));
    assert!(matches!(
        classify(Some(0), false, "{\"other\": 1}", ""),
        CheckOutcome::Failed { .. }
    ));
    assert!(matches!(
        classify(Some(1), false, "", ""),
        CheckOutcome::Failed { .. }
    ));
    // Pattern redaction applies to whatever Explainroo says.
    let CheckOutcome::Failed { message } = classify(
        Some(1),
        false,
        "{\"error\": \"boom Authorization: Bearer abcdefgh12345678\"}",
        "",
    ) else {
        panic!()
    };
    assert!(!message.contains("abcdefgh12345678"), "{message}");
}

#[test]
fn only_voice_listing_commands_are_allowed_as_checks() {
    assert_eq!(FREE_CHECKS.len(), 2);
    for c in FREE_CHECKS {
        assert_eq!(c.args[0], "voices", "{c:?}");
        assert_eq!(c.args, ["voices", "--provider", c.provider, "--json"]);
        assert!(c.env.ends_with("_API_KEY"));
    }
    assert!(free_check("openrouter").is_none());
    assert!(free_check("blotato").is_none());
}

// ---------- with a fake Explainroo (needs Node, like Explainroo itself) ----------

const FAKE: &str = r#"
(function () {
const fs = require('fs'), path = require('path'), crypto = require('crypto');
const args = process.argv.slice(2);
const here = __dirname;
const names = Object.keys(process.env);
const cfg = process.env.EXPLAINROO_CONFIG || null;
const key = process.env.ELEVENLABS_API_KEY || process.env.CARTESIA_API_KEY || '';
fs.writeFileSync(path.join(here, 'report-' + args[0] + '.json'), JSON.stringify({
  args, cwd: process.cwd(), cwdEntries: fs.readdirSync(process.cwd()),
  config: cfg, configEntries: cfg && fs.existsSync(cfg) ? fs.readdirSync(cfg) : null,
  names, offline: process.env.EXPLAINROO_OFFLINE || null,
  keyHash: key ? crypto.createHash('sha256').update(key).digest('hex') : null,
}));
const mode = fs.existsSync(path.join(here, 'mode')) ? fs.readFileSync(path.join(here, 'mode'), 'utf8').trim() : 'ok';
if (args[0] === 'services') {
  if (mode === 'old') { console.log(JSON.stringify({ error: 'unknown command "services"' })); process.exit(1); }
  if (mode === 'garbage') { console.log('not json {'); process.exit(0); }
  // Like Explainroo: connected = the environment, else (unless EXPLAINROO_ENV_FILES=0 is honoured)
  // the settings folder's .env. Mode 'no-switch' is an Explainroo without the switch.
  const doc = JSON.parse(fs.readFileSync(path.join(here, 'services.json'), 'utf8'));
  const cfgEnv = cfg && fs.existsSync(path.join(cfg, '.env')) ? fs.readFileSync(path.join(cfg, '.env'), 'utf8') : '';
  const filesOff = process.env.EXPLAINROO_ENV_FILES === '0' && mode !== 'no-switch';
  for (const s of doc.services) if (s.connected !== undefined) {
    const v = s.setup.env[0];
    s.connected = !!process.env[v] || (!filesOff && cfgEnv.includes(v + '='));
  }
  console.log(JSON.stringify(doc));
  process.exit(0);
}
if (args[0] === 'voices' && process.env.EXPLAINROO_ELEVENLABS_URL) {
  // Like the real connector: up to 3 tries on 503, one with the switch (mode 'retries' ignores it).
  (async () => {
    const tries = process.env.EXPLAINROO_ELEVENLABS_RETRIES === '0' && mode !== 'retries' ? 1 : 3;
    for (let i = 0; i < tries; i++) {
      const r = await fetch(process.env.EXPLAINROO_ELEVENLABS_URL + '/v2/voices').catch(() => null);
      if (r && r.ok) break;
    }
    console.log(JSON.stringify({ error: 'ElevenLabs is busy. Try again in a moment.' }));
    process.exit(1);
  })();
  return;
}
if (args[0] === 'voices') {
  console.error('debug: using key ' + key);
  if (key.endsWith('-good')) { console.log(JSON.stringify({ voices: [{ name: 'A', id: '1', labels: {} }, { name: 'B', id: '2', labels: {} }], echo: key })); process.exit(0); }
  if (key.endsWith('-bad')) { console.log(JSON.stringify({ error: 'ElevenLabs rejected the API key ' + key + '. Ask the user to check the key and its permissions.' })); process.exit(1); }
  if (key.endsWith('-offline')) { console.log(JSON.stringify({ error: 'ElevenLabs did not answer. Check your connection and try again.' })); process.exit(1); }
  console.log(JSON.stringify({ error: 'something else went wrong with ' + key })); process.exit(1);
}
process.exit(2);
})();
"#;

struct Fake {
    _t: tempfile::TempDir,
    er: Explainroo,
    bin: PathBuf,
    iso: PathBuf,
}

fn fake() -> Option<Fake> {
    let Some(node) = probe::which("node") else {
        eprintln!("skipped: Node.js is not on PATH");
        return None;
    };
    let t = tempfile::tempdir().unwrap();
    let bin = t.path().join("explainroo/bin");
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(bin.join("explainroo.js"), FAKE).unwrap();
    std::fs::write(bin.join("services.json"), FIXTURE).unwrap();
    let iso = t.path().join("data/isolation");
    Some(Fake {
        er: Explainroo {
            path_env: crate::services::environment::child_path(&node),
            entry: bin.join("explainroo.js"),
            node,
        },
        bin,
        iso,
        _t: t,
    })
}

fn report(f: &Fake, cmd: &str) -> serde_json::Value {
    serde_json::from_str(
        &std::fs::read_to_string(f.bin.join(format!("report-{cmd}.json"))).unwrap(),
    )
    .unwrap()
}

fn sha(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn names(r: &serde_json::Value) -> Vec<String> {
    r["names"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap().to_string())
        .collect()
}

fn empty_dir(p: &Path) -> bool {
    !p.exists() || std::fs::read_dir(p).unwrap().next().is_none()
}

#[test]
fn a_key_check_gets_exactly_one_key_and_empty_studio_owned_folders() {
    let Some(f) = fake() else { return };
    let key = Secret::new("sk-canary-0123456789-good".into());
    let out = check_key(&f.er, &f.iso, "elevenlabs", &key).unwrap();
    assert_eq!(out, CheckOutcome::Accepted { voices: 2 });
    let r = report(&f, "voices");
    assert_eq!(
        r["args"],
        json!(["voices", "--provider", "elevenlabs", "--json"])
    );
    assert_eq!(
        r["keyHash"],
        json!(sha(key.expose())),
        "the child got this key"
    );
    let creds: Vec<String> = names(&r).into_iter().filter(|n| is_withheld(n)).collect();
    assert_eq!(
        creds,
        ["ELEVENLABS_API_KEY"],
        "exactly one credential reached the child"
    );
    // Levers B and C: an empty settings folder and an empty working folder, both Studio's own.
    // (The folders are gone by now; compare paths. Node reports the real path, e.g. /private/var.)
    let data = f.iso.parent().unwrap();
    let real = std::fs::canonicalize(data).unwrap();
    for (dir, entries) in [("config", "configEntries"), ("cwd", "cwdEntries")] {
        let p = PathBuf::from(r[dir].as_str().unwrap());
        assert!(
            p.starts_with(data.join("isolation")) || p.starts_with(real.join("isolation")),
            "{dir} {p:?} is not inside Studio's folder"
        );
        assert_eq!(r[entries], json!([]), "{dir} was not empty");
    }
    assert!(empty_dir(&f.iso), "the isolated folders were removed");
}

#[test]
fn a_refused_or_failed_check_never_returns_the_key() {
    let Some(f) = fake() else { return };
    for (suffix, kind) in [
        ("-bad", "refused"),
        ("-offline", "unreachable"),
        ("-other", "failed"),
    ] {
        let key = Secret::new(format!("sk-canary-abcdefghij{suffix}"));
        let out = check_key(&f.er, &f.iso, "elevenlabs", &key).unwrap();
        let text = serde_json::to_string(&out).unwrap();
        assert!(text.contains(kind), "{text}");
        assert!(!text.contains(key.expose()), "the key came back: {text}");
        assert!(
            !text.contains("abcdefghij"),
            "part of the key came back: {text}"
        );
    }
}

#[test]
fn checks_are_allow_listed() {
    let Some(f) = fake() else { return };
    let key = Secret::new("sk-canary-0123456789-good".into());
    assert!(check_key(&f.er, &f.iso, "openrouter", &key).is_err());
    assert!(!f.bin.join("report-voices.json").exists(), "nothing ran");
}

#[test]
fn the_catalogue_runs_offline_without_credentials_and_reports_old_or_broken_explainroo() {
    let Some(f) = fake() else { return };
    let c = load_catalogue(&f.er, &f.iso).unwrap();
    assert!(
        c.services
            .iter()
            .any(|s| s.id == "elevenlabs" && s.storable)
    );
    let r = report(&f, "services");
    assert_eq!(r["offline"], json!("1"), "no price list download");
    assert!(names(&r).iter().all(|n| !is_withheld(n)), "{:?}", names(&r));
    assert_eq!(r["cwdEntries"], json!([]));

    std::fs::write(f.bin.join("mode"), "old").unwrap();
    let e = load_catalogue(&f.er, &f.iso).unwrap_err();
    assert!(
        e.contains("did not list its services") && e.contains("0.5"),
        "{e}"
    );
    std::fs::write(f.bin.join("mode"), "garbage").unwrap();
    assert!(
        load_catalogue(&f.er, &f.iso)
            .unwrap_err()
            .contains("could not be read")
    );

    let missing = Explainroo {
        entry: f.bin.join("nope.js"),
        ..f.er.clone()
    };
    assert!(
        load_catalogue(&missing, &f.iso)
            .unwrap_err()
            .contains("did not list")
    );
    let no_node = Explainroo {
        node: f.bin.join("no-node-here"),
        ..f.er.clone()
    };
    assert!(
        load_catalogue(&no_node, &f.iso)
            .unwrap_err()
            .contains("could not be started")
    );
    assert!(empty_dir(&f.iso));
}

#[test]
fn isolation_support_is_proven_by_behaviour_not_by_version() {
    let Some(f) = fake() else { return };
    assert_eq!(probe_isolation(&f.er, &f.iso), Ok(true));
    let r = report(&f, "services");
    assert_eq!(r["args"], json!(["services", "voice", "--json"]));
    for (k, _) in studio_switches() {
        assert!(
            names(&r).contains(&k),
            "{k} missing from the isolation probe"
        );
    }
    assert!(
        names(&r).iter().all(|n| !is_withheld(n)),
        "no credential in the probe"
    );
    std::fs::write(f.bin.join("mode"), "no-switch").unwrap();
    assert_eq!(probe_isolation(&f.er, &f.iso), Ok(false));
    std::fs::write(f.bin.join("mode"), "old").unwrap();
    assert!(probe_isolation(&f.er, &f.iso).is_err());
    assert!(
        empty_dir(&f.iso),
        "the dummy .env is removed with its folder"
    );
}

#[test]
fn voices_are_listed_with_the_stored_key_and_failures_never_return_it() {
    let Some(f) = fake() else { return };
    let good = Secret::new("sk-canary-0123456789-good".into());
    let v = list_voices(&f.er, &f.iso, "elevenlabs", &good).unwrap();
    assert_eq!(
        v.iter()
            .map(|x| (x.name.as_str(), x.id.as_str()))
            .collect::<Vec<_>>(),
        [("A", "1"), ("B", "2")]
    );
    let bad = Secret::new("sk-canary-abcdefghij-bad".into());
    let e = list_voices(&f.er, &f.iso, "elevenlabs", &bad).unwrap_err();
    assert!(!e.contains("abcdefghij"), "{e}");
    assert_eq!(parse_voices("{\"voices\": [{\"name\": \"N\", \"id\": \"i\", \"labels\": {\"accent\": \"us\"}}, {\"id\": \"no-name\"}]}").len(), 1);
}

#[test]
fn the_stage_key_plan_sees_isolation_and_stored_keys_without_reading_them() {
    use crate::services::credentials::stage_keys::StageKeys;
    use crate::services::credentials::store::memory::MemoryStore;
    use crate::services::credentials::vault::{CheckResult, Vault};
    let Some(f) = fake() else { return };
    let t = tempfile::tempdir().unwrap();
    let db = crate::db::open(&t.path().join("studio.db")).unwrap();
    let store = std::sync::Arc::new(MemoryStore::default());
    let vault = std::sync::Arc::new(Vault::new(store.clone(), db));
    let keys = StageKeys::new(vault.clone(), f.iso.clone());
    let plan = keys.plan(Some(&f.er));
    assert_eq!((plan.isolation, plan.no_retry), (Some(true), Some(true)));
    assert!(plan.keys.is_empty());
    vault
        .save(
            "ELEVENLABS_API_KEY",
            "elevenlabs",
            &Secret::new("sk-canary-0123456789-good".into()),
            CheckResult::Ok,
        )
        .unwrap();
    assert_eq!(keys.plan(Some(&f.er)).keys, ["elevenlabs"]);
    // Cached per Explainroo: changing the fake's behaviour does not re-run the probe...
    std::fs::write(f.bin.join("mode"), "no-switch").unwrap();
    assert_eq!(keys.plan(Some(&f.er)).isolation, Some(true));
    // (the cache key is the entry path and the modification time of its src/env.js).
    let same = Explainroo {
        entry: f.bin.join("explainroo.js"),
        ..f.er.clone()
    };
    assert_eq!(keys.plan(Some(&same)).isolation, Some(true));
    assert_eq!(
        keys.plan(None).isolation,
        None,
        "no Explainroo: unknown, which blocks paid voices"
    );
}

/// Against a real Explainroo, offline and read-only (a dummy .env in a Studio-owned folder only):
/// `STUDIO_REAL_EXPLAINROO=<folder> STUDIO_EXPECT_ISOLATION=true|false cargo test --lib real_explainroo_isolation`.
#[test]
fn real_explainroo_isolation() {
    let (Ok(root), Ok(expect)) = (
        std::env::var("STUDIO_REAL_EXPLAINROO"),
        std::env::var("STUDIO_EXPECT_ISOLATION"),
    ) else {
        eprintln!("skipped: set STUDIO_REAL_EXPLAINROO and STUDIO_EXPECT_ISOLATION");
        return;
    };
    let node = probe::which("node").expect("node on PATH");
    let er = Explainroo {
        path_env: crate::services::environment::child_path(&node),
        entry: PathBuf::from(&root).join("bin/explainroo.js"),
        node,
    };
    let t = tempfile::tempdir().unwrap();
    let got = probe_isolation(&er, t.path()).unwrap();
    println!("REAL EXPLAINROO {root}: isolation supported = {got}");
    assert_eq!(got.to_string(), expect);
}

#[test]
fn no_retry_support_is_proven_against_a_local_stand_in_never_elevenlabs() {
    let Some(f) = fake() else { return };
    assert_eq!(probe_no_retry(&f.er, &f.iso), Ok(true));
    let r = report(&f, "voices");
    assert!(
        r["names"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n == "EXPLAINROO_ELEVENLABS_RETRIES")
    );
    std::fs::write(f.bin.join("mode"), "retries").unwrap();
    assert_eq!(probe_no_retry(&f.er, &f.iso), Ok(false));
    assert!(empty_dir(&f.iso));
}

#[test]
fn every_studio_switch_is_sent_to_key_checks() {
    let Some(f) = fake() else { return };
    let key = Secret::new("sk-canary-0123456789-good".into());
    check_key(&f.er, &f.iso, "elevenlabs", &key).unwrap();
    let n = names(&report(&f, "voices"));
    for (k, _) in studio_switches() {
        assert!(n.contains(&k), "{k} missing");
    }
}

/// `STUDIO_REAL_EXPLAINROO=<folder> STUDIO_EXPECT_NO_RETRY=true|false cargo test --lib real_explainroo_no_retry`
#[test]
fn real_explainroo_no_retry() {
    let (Ok(root), Ok(expect)) = (
        std::env::var("STUDIO_REAL_EXPLAINROO"),
        std::env::var("STUDIO_EXPECT_NO_RETRY"),
    ) else {
        eprintln!("skipped: set STUDIO_REAL_EXPLAINROO and STUDIO_EXPECT_NO_RETRY");
        return;
    };
    let node = probe::which("node").expect("node on PATH");
    let er = Explainroo {
        path_env: crate::services::environment::child_path(&node),
        entry: PathBuf::from(&root).join("bin/explainroo.js"),
        node,
    };
    let t = tempfile::tempdir().unwrap();
    let got = probe_no_retry(&er, t.path()).unwrap();
    println!("REAL EXPLAINROO {root}: no-retry supported = {got}");
    assert_eq!(got.to_string(), expect);
}
