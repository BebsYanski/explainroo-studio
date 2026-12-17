# Explainroo Studio: Architecture (Phase 1, approved, rev 3)

Status: APPROVED by the owner on 2026-11-17, with the refinements recorded in section 15. Implemented through M3.2 plus the M3.3 baseline; see the addenda at the end and `IMPLEMENTATION_PROGRESS.md`.
Everything marked CONFIRMED comes from output the owner pasted. Everything marked ASSUMED or OPEN has not been verified.

---

## 1. Verified facts that shape the design

| # | Fact | Source |
|---|------|--------|
| F1 | Explainroo 0.5.0 (tag v0.5.0, HEAD one commit ahead), ESM, Node >= 20.11. Entry: `bin/explainroo.js`. | package.json, git log |
| F2 | Node is at `/home/yan/.nvm/versions/node/v22.23.3/bin/node` (nvm). ffmpeg `/usr/bin/ffmpeg`. Chrome `/usr/bin/google-chrome` (reported by `doctor`). | shell output, doctor --json |
| F3 | Invocation: `node bin/explainroo.js <command> [project] [options]`. Project is a positional path, defaults to cwd. Every command accepts `--json`. | help text, docs |
| F4 | `bin/explainroo.js` sets `process.exitCode` from `main()`'s return value; an uncaught error prints a stack to stderr and exits 1. A 5 s unref'd timer forces exit if handles linger. | bin/explainroo.js |
| F5 | `check` exits 1 when it finds an error (findings, not a crash). | `check --help` |
| F6 | `src/browser.js` registers a one-time SIGINT/SIGTERM handler, but only once Chrome is launched (`launch()` calls `hookExit()`). The handler closes every open browser, then exits 130. It does not touch ffmpeg or other children. Before Chrome launches (e.g. during `voice`), no handler exists. | browser.js lines 50-80 |
| F20 | Chrome lookup order: `EXPLAINROO_CHROME` or `CHROME_PATH` env, then playwright-installed Chromium, then `/usr/bin/google-chrome`, `/usr/bin/google-chrome-stable`, `/usr/bin/chromium`, `/usr/bin/chromium-browser`, `/snap/bin/chromium`. Chrome is launched with `--no-sandbox`. | browser.js |
| F21 | `doctor --json` run with `env -i HOME=$HOME PATH=/usr/bin:/bin` and absolute node path succeeded: node, ffmpeg and Chrome reported ready. Output was cut at 1200 bytes, so only the first ~8 checks were seen. Doctor proves presence only, not a real render. | S1 |
| F22 | CONFIRMED from `cli.js`: `main()` returns 0 on success; 1 when a command throws (ProjectError, ScriptError or any other error: message on stderr as `error: <msg>`, or `{ "error": ... }` on stdout with `--json`) and when a publish fails; 2 only for an unknown command. So `check` findings (F5) and an execution error BOTH exit 1 and must be told apart by output (see 4.5). | cli.js lines 310-320, 452-472 |
| F7 | `voice`, `check`, `still`, `sheet`, `render`, `export`, `package` all call `prepare()`, which synthesizes missing narration and writes `build/timeline.json`. | grep of `prepare(` |
| F8 | `lock.js` is imported by ai-clips, env, history, oauth, publish. NOT directly by cli, qa, render, pipeline. Whether voice/render are protected indirectly via history.js is OPEN. | grep -l |
| F9 | Frame commands start a local HTTP server and headless Chrome (playwright-core). A documented failure on busy machines: closed browser / EPIPE, mitigated with `render --workers 2`. | pipeline.js, troubleshooting |
| F10 | `voice --estimate --json` prints `{ "estimate": { seconds, words, perMinute, speechSeconds, perScene, scenes, pauses, end, other } }`. Estimate 237.7 s vs actual render 232.37 s on the sample episode. | pasted output |
| F11 | `history --json` prints `{ open[], spend{usd,attempts,unknown_price,may_have_cost_usd,characters}, versions[], jobs[] }`. Each version has: time, file, format, draft, full, range, width, height, fps, size, lang, script, duration, sha256, version, identity, and a `verify` block `{ ok, warnings, loudness, understood, report }`. | pasted output |
| F12 | `doctor --json` prints `{ ok, project, languages, setup[], checks[{name,state,ok,detail,info?}] }`. Check names seen: node, ffmpeg, chrome, espeak-ng, misaki ja, misaki zh, voice model, speech check model, language model, keys file, runs from, examples. States: ready, not needed, (missing). | pasted output |
| F13 | Project layout (docs settings): video.json, script.md, scenes.js, assets/, build/ (regenerable), out/, history/ (keep), optional post.json, .gitignore. Real projects add extras (brand.js, README.md, research-notes.md, publishing/). | docs, real project |
| F14 | `video.json` `theme` can be a relative path outside the project (`../../brand/copper-code-look.json`). | real project |
| F15 | 18 projects with video.json under `videos/`, depth up to 6. Two `_template`. Two never rendered. | survey output |
| F16 | `voice` field in video.json: a string = Kokoro (free). An object with `provider` of `elevenlabs` or `cartesia` = paid; `recording` = free. `languages.<code>.voice` can override per language. | docs voices, languages |
| F17 | Paid voice: `voice --force` rebuys all, `--new` rebuys uncertain sentences. Because of F7, other commands could also buy missing speech. | docs voices + F7 |
| F18 | Output names vary with `--size`, `--platform`, `--lang`, `--out` (suffixes, `build/<lang>/`, `out/<lang>/`). | docs sizes, languages |
| F19 | Doctor settings file: `/home/yan/.config/explainroo/.env`. Model cache: `~/.cache/explainroo/`. | doctor, docs |

ASSUMED (to be tested): exit 0 means success for all commands except check; `--json` behaviour while a command is still running; a SIGINT to the process group cleans up Chrome and ffmpeg; Explainroo finds Chrome without a login-shell environment; WebKitGTK can play the rendered MP4.

---

## 2. Key decisions

D1. **Separate repository**: `~/Projects/AI-Video-Projects/explainroo-studio`, sibling of `explainroo`. Studio never writes into the Explainroo repo.
D2. **Stack unchanged**: Tauri 2, React, TypeScript, Vite, Tailwind, Rust, SQLite, Lucide. SQLite is owned by Rust via `rusqlite` (bundled). The frontend never touches the database or the filesystem directly.
D3. **Explainroo is a black box behind a runner.** Studio calls `node <entry> <command> ...` with absolute paths. It reads documented `--json` output for structured facts and never parses Explainroo's internal files except for existence checks.
D4. **Stage definitions are data** (`stages.json`, bundled with Studio and pinned to a tested Explainroo version), not code. No Explainroo command strings in the frontend.
D5. **Success is never inferred from the exit code alone.** Each stage has verification rules (section 4.5).
D6. **Studio's own files live outside project folders**: database, logs and backups go in the app data directory, so projects (possibly under git) stay clean.
D7. **Archive** = a flag in the database. **Rename** = display name in the database. Renaming or moving a folder on disk is not in the MVP.
D8. **Live console uses text mode; verification uses `--json`/files afterwards.** Reason: live progress lines are meant for humans, and the interaction of `--json` with progress output is unverified (spike S2).

---

## 3. System overview

```
React UI (WebKitGTK webview)
   |  typed invoke() + event Channel (log lines, run state)
Tauri commands (thin: validate, call service, map errors)
   |
Rust services
   |-- environment   locate node/entry/ffmpeg, run doctor, version
   |-- projects      scan, import, status derivation, metadata read
   |-- stages        stage definitions, preflight, cost gate
   |-- runner        spawn in own process group, stream, cancel, per-project mutex
   |-- verify        post-run output checks, history --json cross-check, ffprobe
   |-- files         sandboxed list/read/save with backup + conflict check
   |-- assets        listing, media probe (ffprobe), missing-asset detection
   |-- db            rusqlite, migrations
   +-- logs          per-run log files on disk
        |
Explainroo CLI (node)   Filesystem   SQLite   ffprobe/ffmpeg
```

---

## 4. Explainroo integration

### 4.1 Locating things
Settings hold absolute paths: `explainroo_dir`, `node_path`, `ffmpeg_path`, `ffprobe_path`, `editor_command`. Defaults are proposed by detection and confirmed by the user, never silently assumed. Node detection scans `~/.nvm/versions/node/*` and picks the highest version >= 20.11. If a stored node path stops existing (nvm upgrade), Studio rescans and asks.

### 4.2 Process environment
Spawn with `Command::new(node_path).args([entry, command, project_dir, ...flags])`. No shell is involved. `cwd` = project dir. `PATH` = `dirname(node_path)` + a fixed system path (`/usr/local/bin:/usr/bin:/bin`) + the inherited PATH. `HOME` is kept so `~/.cache/explainroo` and `~/.config/explainroo` resolve. No environment variable is changed globally. Studio sets `EXPLAINROO_CHROME` only if the owner configures a Chrome path in Settings; otherwise Explainroo's own lookup (F20) is used, and `/usr/bin/google-chrome` was found under a minimal environment (F21).

### 4.3 Preflight (before every run)
1. Project path exists and still looks like a project (`video.json` present).
2. Explainroo version equals the tested version or the user has acknowledged a mismatch.
3. No other run is active for that project (section 4.7).
4. Scene ids in `script.md` (`## id` headings) match function names in `scenes.js` where cheaply checkable; otherwise leave it to `check`.
5. Cost gate (4.6).

### 4.4 Stage definitions (initial, MVP)

| Stage | Command | Flags exposed | Reads | Expected writes |
|---|---|---|---|---|
| Estimate | `voice --estimate --json` | none | script.md, video.json | nothing (free, safe) |
| Voice | `voice` | `--force` (confirm) | script.md, video.json | `build/voice/<scene>.wav` + `.json`, `build/timeline.json` |
| Validate | `check` | none | scenes.js, script.md, build/ | nothing documented |
| Sheet | `sheet` | none | same | `out/sheet.jpg` |
| Stills | `still` | none | same | `out/stills/<scene>@end.png` |
| Render | `render` | `--draft`, `--quality fast` | same | `out/video.mp4` (or `out/draft.mp4`), `.srt`, `.vtt`, `.cover.jpg`, `.chapters.txt` |
| Verify | `verify` | none | out/video.mp4 | `out/report.json` |

Soft ordering shown in the UI: Voice, Validate, (Sheet/Stills), Render, Verify. Nothing in Explainroo enforces it (F7), so Studio warns instead of blocking, except where verification data proves a prerequisite is missing. `--size`, `--platform`, `--lang`, `--out`, `--format`, `--from/--to`, `--workers` are post-MVP; the UI detects and displays such projects but only runs default-variant stages. Exception: if a render fails with the documented browser/EPIPE symptom, Studio may offer a retry with `--workers 2` as an explicit user action.

### 4.5 Verification (what "succeeded" means)

| Stage | Succeeded when |
|---|---|
| Estimate | exit 0 and JSON parses with `estimate.seconds` |
| Voice | exit 0 AND for every scene id in script.md, `build/voice/<id>.wav` and `<id>.json` exist AND `build/timeline.json` mtime >= run start |
| Validate | Exit 0 = passed. Exit 1 is ambiguous (findings OR execution error, F22), so Studio runs `check --json` and classifies the parsed output: an `error` key = execution error (`failed`); a result with findings = `findings`. Output that cannot be classified is `unverified`, never `findings`. The exact JSON shape is confirmed in M5.2 with fixtures (one deliberate finding, one deliberate error). Other exit codes = `failed`. |
| Sheet | exit 0 AND `out/sheet.jpg` mtime >= run start and size > 0 |
| Stills | exit 0 AND at least one `out/stills/*.png` with mtime >= run start |
| Render | exit 0 AND `out/video.mp4` (draft: `out/draft.mp4`) exists with mtime >= start AND ffprobe reads duration/resolution AND, for a final, `history --json` has a version whose `file` matches, `full == true`, and `sha256` equals the file's hash |
| Verify | exit 0 AND `history --json` shows a `verify` block for the current file hash with `ok == true` (warnings shown) |

Statuses stored: `succeeded`, `failed`, `findings`, `cancelled`, `interrupted`, `unverified` (exit 0 but a verification rule failed). Only `succeeded` counts as done. Exit codes other than F5 are unverified (open question O2).

### 4.6 Cost gate
Read `video.json` `voice` (and `languages.*.voice`). Free: string, `provider: kokoro`, `provider: recording`. Paid: `elevenlabs`, `cartesia`. For paid projects, every stage that can synthesize (voice, check, sheet, still, render) requires a confirmation dialog stating that speech may be bought and showing current spend from `history --json`. `--force` always requires confirmation with an explicit "rebuys every sentence" warning. Setting "block paid providers" defaults to ON for the MVP (owner can switch off). `image`, `clip`, `share`, `publish`, `connect` are never exposed in the MVP.

### 4.7 Concurrency
A per-project mutex keyed by canonical path, held in memory. On startup, any `runs` row still `running` becomes `interrupted`. Studio cannot see an Explainroo command started from a terminal; the UI states this limitation, and the docs already warn not to run `voice` alongside frame commands.

### 4.8 Cancellation
Spawn each run with `process_group(0)`. Cancel = SIGINT to the group, wait 5 s, SIGTERM, wait 3 s, SIGKILL. Why the group matters: Explainroo's own handler (F6) only closes Chrome and only exists after Chrome has launched; ffmpeg children are not handled by it. Because the handler uses `process.once`, a second signal falls back to default termination, which is what the escalation relies on. Exit code 130 or death by signal, with a cancel requested, is recorded `cancelled`. Partial outputs are left alone and reported, never deleted. After cancel, Studio checks the group for surviving Chrome/ffmpeg processes. Real-world cleanup is still spike S3.

### 4.9 Console streaming
stdout and stderr read on separate tasks, tagged by stream, batched to the UI every ~50 ms through a Tauri Channel, and appended to `logs/run-<id>.log` as they arrive. Log files are capped per run (default 20 MB, tail kept) with a note in the UI if truncated. Secrets: Explainroo masks keys itself; Studio additionally never passes keys on the command line.

### 4.10 Automatic mode (owner decision Q7)
- The owner ticks stages. Studio sorts them into the fixed dependency order: Voice, Validate, Sheet, Stills, Render, Verify. Estimate is not part of batches.
- Preflight warns about soft prerequisites: Render selected without Voice and with no `build/voice` outputs warns that Render will synthesize narration itself (F7). Verify selected without Render and with no `out/video.mp4` is blocked, because it has nothing to check.
- Outcome classes:
  - Execution error or verification failure (`failed`, `unverified`): the batch is `halted`. No automatic retry. The owner may explicitly retry that stage or end the batch. The stage is never skipped.
  - Quality findings (`findings` from `check`): the batch is `paused`. Studio shows the findings and requires an explicit Continue or Stop. The decision and its time are stored in `batch_decisions`.
  - `cancelled`: the batch is `cancelled`.
- Findings are never treated as execution errors, and execution errors are never offered a "continue anyway".
- The cost gate (4.6) is evaluated for the whole batch before it starts and again before any stage with a new cost implication. Paid-voice operations need the opt-in setting plus an explicit confirmation that shows the cost implications.
- A halted or paused batch is never resumed silently. A new batch is a fresh decision.

---

## 5. Project model

**Identification.** A project is a directory containing `video.json`. This is Studio's own scan rule, not an Explainroo rule (assumption A5). Scan skips `node_modules`, `.git`, `build`, `out`, `history`, `assets`, and caps depth at 8. Scan roots are user-managed (the Explainroo `videos/` folder is just one root; any other folder can be added or imported individually). Scanning is read-only and only produces candidates; the user imports the ones they want. Folders whose name starts with `_` are labelled "template?" but not hidden.

**Registry.** Stores the canonical absolute path only. Nothing is copied into the database or moved.

**Two separate status dimensions (owner decision Q1).**

Lifecycle (stored): `active` or `archived` (the `archived` flag). Archiving says nothing about production. A project path that no longer exists is shown as "missing" (the `missing` flag), which is a file-system fact, not a production status.

Production status (derived from `runs`, never stored, never invented). Evaluate the latest run first:
- *Not started*: the project has no runs.
- *Running*: a run is `running` and holds the project mutex.
- *Review required*: the latest run is a `check` with status `findings`.
- *Failed*: the latest run is `failed` or `unverified`. A later successful run clears it. It never changes the lifecycle status.
- *Cancelled*: the latest run is `cancelled` or `interrupted`.
- If the latest run `succeeded`: *Completed* when a final render succeeded AND `verify` is ok for the same file hash (from `history --json`); otherwise *In progress*.

*In progress* is an addition by Claude that the owner has not yet confirmed. Without it, a project with a finished voice stage would read as "Not started". Dashboard counts: lifecycle counts (active, archived) and production counts per status, all from the database and these rules.

**External dependencies.** On import, resolve `theme` if it is a relative `.json` path and flag projects whose theme (or other relative references) point outside the folder. Duplicate shows a warning about this.

**Create** uses `explainroo init <dir> --title --theme --size --pace --language --voice` through the runner (so it depends on runner milestones). Studio refuses to run it into an existing non-empty directory. Metadata not supported by `init` (description, target duration) are written through `explainroo set` (`targetSeconds`) or kept only in Studio's database (description). Studio invents no new project files.

**Duplicate** (later milestone): copies source files only (video.json, script*.md, scenes.js, strings*.json, assets/, root extras), excludes `build/`, `out/`, `history/`, `node_modules`, `.env`. Refuses an existing destination. Warns that paid-speech history is not copied.

**Archive** = database flag. **Rename** = display name.

---

## 6. Storage

App data dir (Tauri path resolver, expected `~/.local/share/<app-id>/`):
```
studio.db
logs/run-<id>.log
backups/<project-id>/<yyyyMMdd-HHmmss>/<relative path>
```

### 6.1 SQLite schema v1
```sql
PRAGMA foreign_keys = ON;
PRAGMA user_version = 1;

CREATE TABLE settings (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

CREATE TABLE scan_roots (
  id       INTEGER PRIMARY KEY,
  path     TEXT NOT NULL UNIQUE,
  added_at TEXT NOT NULL
);

CREATE TABLE projects (
  id             INTEGER PRIMARY KEY,
  path           TEXT NOT NULL UNIQUE,         -- canonical absolute path
  display_name   TEXT NOT NULL,
  video_title    TEXT,                         -- cached from video.json
  description    TEXT,                         -- Studio-only note
  archived       INTEGER NOT NULL DEFAULT 0,
  missing        INTEGER NOT NULL DEFAULT 0,
  added_at       TEXT NOT NULL,
  last_opened_at TEXT,
  last_scanned_at TEXT
);

CREATE TABLE runs (
  id                 INTEGER PRIMARY KEY,
  project_id         INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  batch_id           TEXT,                     -- groups stages of one automatic run
  mode               TEXT NOT NULL CHECK (mode IN ('guided','automatic')),
  stage              TEXT NOT NULL,
  argv_json          TEXT NOT NULL,            -- exact argv, for the console and audit
  status             TEXT NOT NULL CHECK (status IN
                       ('running','succeeded','failed','findings','cancelled','interrupted','unverified')),
  exit_code          INTEGER,
  started_at         TEXT NOT NULL,
  finished_at        TEXT,
  duration_ms        INTEGER,
  explainroo_version TEXT,
  log_path           TEXT,
  log_truncated      INTEGER NOT NULL DEFAULT 0,
  summary            TEXT
);
CREATE INDEX idx_runs_project_stage ON runs(project_id, stage, started_at DESC);

CREATE TABLE run_verifications (
  id         INTEGER PRIMARY KEY,
  run_id     INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  check_name TEXT NOT NULL,
  passed     INTEGER NOT NULL,
  detail     TEXT
);

CREATE TABLE run_outputs (
  id         INTEGER PRIMARY KEY,
  run_id     INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  rel_path   TEXT NOT NULL,
  size_bytes INTEGER,
  mtime      TEXT
);

CREATE TABLE batches (
  id          TEXT PRIMARY KEY,
  project_id  INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  stages_json TEXT NOT NULL,                  -- the stages the owner selected
  status      TEXT NOT NULL CHECK (status IN ('running','paused','halted','completed','cancelled')),
  started_at  TEXT NOT NULL,
  finished_at TEXT
);

CREATE TABLE batch_decisions (
  id         INTEGER PRIMARY KEY,
  batch_id   TEXT NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
  run_id     INTEGER NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
  decision   TEXT NOT NULL CHECK (decision IN ('continue','stop','retry')),
  decided_at TEXT NOT NULL
);

CREATE TABLE file_backups (
  id          INTEGER PRIMARY KEY,
  project_id  INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  rel_path    TEXT NOT NULL,
  backup_path TEXT NOT NULL,
  reason      TEXT NOT NULL,                  -- 'save', 'restore'
  created_at  TEXT NOT NULL
);
```
Stage status in the UI = latest `runs` row per (project, stage). Migrations are numbered SQL files applied in order using `user_version`. Settings keys: `explainroo_dir`, `node_path`, `ffmpeg_path`, `ffprobe_path`, `default_project_dir`, `editor_command`, `theme`, `block_paid_voice`, `backup_keep_count`, `log_max_mb`, `sidebar_collapsed`.

---

## 7. Backend layout (Rust)
```
src-tauri/
  Cargo.toml  tauri.conf.json  capabilities/default.json
  migrations/0001_init.sql
  resources/stages.json
  src/
    main.rs  lib.rs  state.rs  error.rs
    commands/   environment.rs projects.rs production.rs files.rs assets.rs settings.rs
    services/
      environment/  locate.rs doctor.rs
      projects/     scan.rs import.rs metadata.rs status.rs
      stages/       definitions.rs preflight.rs cost_gate.rs
      runner/       spawn.rs stream.rs cancel.rs mutex.rs
      verify/       rules.rs history.rs media.rs
      files/        sandbox.rs backup.rs
      assets/       list.rs probe.rs
    db/             mod.rs migrate.rs repo_*.rs
    logs.rs
```
Dependencies (proposed, minimal): tauri 2, serde/serde_json, rusqlite (bundled), tokio (process, io, sync, time), thiserror, anyhow (internal), chrono, libc (killpg), walkdir, sha2. Nothing else without discussion.

Commands (all typed, camelCase in TS): `get_environment`, `run_diagnostics`, `get_settings`, `set_setting`, `list_scan_roots`, `add_scan_root`, `scan_roots`, `import_projects`, `list_projects`, `get_project`, `open_project_folder`, `open_project_in_editor`, `start_stage`, `cancel_run`, `list_runs`, `read_run_log`, `list_dir`, `read_file`, `save_file`, `list_backups`, `restore_backup`, `probe_media`. Events (Channel): `run-output {runId, stream, text}`, `run-state {runId, status, exitCode?}`.

## 8. Frontend layout (React + TS)
```
src/
  main.tsx  App.tsx  router.tsx
  lib/ api.ts (typed invoke wrappers) types.ts events.ts format.ts
  components/ui/ Button Card Badge Dialog Toast Tabs Spinner EmptyState StatusDot
  components/layout/ Sidebar AppShell TopBar
  features/
    dashboard/  DashboardPage StatCards ProjectCard EnvironmentPanel RecentActivity
    projects/   ProjectsPage ProjectDetail ImportDialog NewProjectDialog
    production/ ProductionPage StageCard StageTimeline ModeToggle RunConfirmDialog
    console/    ConsolePanel useRunStream
    files/      FilesPage, CodeEditor (CodeMirror 6, lazy; see the D.1 addendum)
    assets/     AssetGrid AssetViewer
    preview/    VideoPlayer OutputInfo
    settings/   SettingsPage DiagnosticsPage
  styles/ index.css (Tailwind, dark default via class strategy)
```
State: React state + a small store (Zustand only if needed). No router/state libraries beyond what is necessary.

## 9. Security
- Tauri capabilities minimal; no shell or fs plugin exposed to the webview.
- All path arguments are canonicalized and must lie inside a registered project directory (or an explicitly chosen directory for import). `..` and symlink escapes are rejected.
- Only the runner can start processes, only from `stages.json` templates, with argv arrays. No generic command endpoint.
- External opens use `xdg-open <path>` and the configured editor command via argv, never a shell string.
- Media preview uses a loopback media server (127.0.0.1, random port, per-file random tokens, Host check), not Tauri's asset protocol (WebKitGTK cannot play media from custom schemes).
- Content Security Policy and navigation rules for the webview: see the addendum "Application-wide Content Security Policy".

## 10. File editing safety
Save = (1) re-stat and compare mtime/size to what the editor loaded; if changed externally (VS Code), prompt "overwrite / reload / save as"; (2) copy the current file to `backups/...`; (3) write to a temp file in the same directory and rename. JSON files are validated before save. `video.json` is the only file Studio may also change through `explainroo set` (never by hand-patching). Nothing is deleted.

## 11. MVP scope

IN: environment detection and diagnostics (doctor); project scan/import from any folder; project list and detail; open in file manager / VS Code; create via `init`; guided stages (estimate, voice, check, sheet, still, render, verify) with live console, cancel, per-project mutex, verified results and SQLite history; automatic mode (explicit stage selection, stop on first non-success); file browser with backed-up editing for script.md, scenes.js, video.json; asset browser with previews and missing-asset hints; video info and playback with external fallback; settings; dark/light; toasts; shortcuts.

OUT (later): image, clip, capture, package, share, publish, connect, services, preview, export, `--size`/`--lang`/`--platform` variants, folder rename/move, duplicate (scheduled after the core), Monaco, templates, analytics, scheduling, batch ops, branding presets.

## 12. Milestones

**Phase 2 Foundation**
- M2.1 Install the Tauri 2 Linux system packages (list taken from the official Tauri prerequisites page; availability on Ubuntu 26.04 is checked by an apt simulation first). Scaffold `explainroo-studio` with create-tauri-app (React + TypeScript, npm). Initialize git, place the two docs under `docs/`, run the stock template and see the window. No Tailwind, SQLite or custom code in this milestone.
- M2.2 App shell: sidebar, routes, theme, toasts, empty pages.
- M2.3 SQLite, migrations, settings read/write, app data dir.

**Phase 3 Projects (read-only first)**
- M3.1 Scan roots, scan, import, list.
- M3.2 Project detail (metadata from video.json, derived status), open folder/editor, archive, display rename.

**Phase 4 Integration**
- M4.1 Runner core, tested on harmless commands (`sleep`, `echo`): streaming, process group, cancel, mutex.
- M4.2 Environment locator, `doctor --json` integration, version check, Diagnostics page.
- M4.3 Stage definitions, verification engine, cost gate (unit tests with fixtures copied from real output).
- M4.4 Console UI with live log, copy/save/clear.
- M4.5 Create project via `init` (test in a scratch directory).

**Phase 5 Production** (throwaway test project only; never an episode)
- M5.1 Estimate and Voice. M5.2 Check. M5.3 Sheet and Stills. M5.4 Render and Verify. M5.5 Automatic mode.

**Phase 6** File browser/editor/backups; asset manager. **Phase 7** Video preview and review. **Phase 8** Tests, packaging (.deb/AppImage), docs.

## 13. Spikes (small experiments that answer open questions)
- S1 DONE (partial): `doctor --json` works under a minimal environment (F21). Still to prove: an actual `render` under the same environment (M5.4).
- S2 (M5.1): what `--json` prints during a run; whether progress still appears.
- S3 (M5.4): SIGINT on a real render; check for orphan Chrome/ffmpeg.
- S4 (M2.x, early): can WebKitGTK play the MP4 produced by Explainroo? Check codecs with `ffprobe` and test an `<video>` element; fall back to "open externally".

## 14. Risks (ranked)
1. Accidental spending on paid voices (cost gate, default block).
2. Orphan Chrome/ffmpeg after cancel (process groups, S3).
3. Concurrent runs from outside Studio (documented limitation).
4. GUI launched without nvm PATH (absolute paths, S1).
5. False success (verification rules, hash cross-check).
6. Explainroo update changes output names/flags (version pin, data-driven stages, `unverified` status).
7. Projects with external relative references (detection, warnings).
8. WebKitGTK video codecs (S4).
9. Estimate error: the sample estimate was ~2.3% off the actual length; do not present estimates as exact.

## 15. Owner decisions (2026-11-17)
- Q1 Status model: separate lifecycle (active, archived) from production status (not started, running, completed, failed, cancelled, review required). A failed run never marks the project itself as errored. Claude added "in progress" (section 5), pending owner confirmation.
- Q2 Backups, logs and execution history live in Studio's app data directory. APPROVED.
- Q3 Rename changes the display name only, never the directory. APPROVED.
- Q4 Paid voices blocked by default; explicit opt-in before anything that could incur charges; cost implications shown before execution. APPROVED.
- Q5 Default variants only in the MVP. APPROVED.
- Q6 Studio repo: `~/Projects/AI-Video-Projects/explainroo-studio`, completely separate from the Explainroo repo. APPROVED.
- Q7 Automatic mode: selected stages in dependency order; stop on verification failure or `check` findings; findings are distinguished from execution errors and the owner decides explicitly whether to continue; nothing failed or gated is ever silently skipped. APPROVED (see 4.10).

Original questions, for reference:
Q1 Definitions: Active = not archived; Completed = verified final render; Error = latest run failed. Acceptable?
Q2 Backups and logs in the app data directory rather than inside projects. OK?
Q3 Rename = display name only for now. OK?
Q4 Paid voices blocked by default with an opt-in setting. OK?
Q5 MVP runs default-variant stages only (no size/lang/platform). OK?
Q6 Studio repo location `~/Projects/AI-Video-Projects/explainroo-studio`. OK?
Q7 Automatic mode runs only the stages you tick, in the fixed order, stops at the first non-`succeeded` stage (including `findings` from check). OK?

## Addendum: M3.1 as implemented (2026-11-25)

- **Depth:** the scan root is depth 0; each path component below it adds 1. Maximum depth is 8: a folder at depth 8 is inspected for `video.json` but its children are not entered. Folders skipped for depth are counted and shown.
- **Candidates:** a folder containing a regular `video.json` file. The scanner does not descend into a candidate. It skips symlinks (counted), hidden folders and folders named `node_modules`, `.git`, `build`, `out`, `history`. Caps: 100,000 folders visited, 5,000 candidates, `video.json` read only up to 1 MiB.
- **Templates:** a project is a template if any folder in its canonical path is named exactly `_template` (same rule in scan and import). Bulk select excludes templates; individual selection is allowed.
- **Scanning writes nothing**, not even to the database. Candidates exist only in memory; registered projects exist only in the database.
- **Import** re-validates every path in Rust (absolute, real folder, regular `video.json`), canonicalizes it, and inserts with `ON CONFLICT(path) DO NOTHING`. Nothing in a project folder is touched.
- **Schema:** migration 2 adds `scan_roots` and `projects` (with an extra `is_template` column). There is no foreign key between them, so removing a scan root never affects registered projects.
- **Folder pickers run in Rust** (`tauri-plugin-dialog`); the UI cannot supply a path to register. No capability change was needed.
- **Default display name** is the folder name; the `video.json` `title` is cached separately in `video_title`. The title key is `title` (confirmed).
- **Correction to F15:** the survey on 2026-11-25 finds 25 `video.json` files under `videos/` (23 projects and 2 templates), deepest at depth 7 by the rule above. The earlier count of 18 is superseded.
- The `missing` flag exists in the schema but is not updated until M3.2.

## Addendum: M3.2 as implemented, and manual use (2026-11-28)

- **Detail page** reads only existence of `video.json`, `script.md`, `scenes.js`, `post.json`, `assets/`, `build/`, `out/`, `history/` and a size-capped (1 MiB) parse of `video.json`. The paid-voice line is a hint from `video.json` (providers elevenlabs and cartesia, including `languages.*.voice`); the real check is `voice --estimate`.
- **Rename** changes `display_name` in Studio's database only. **Archive** is a flag. The **note** lives in Studio's database. Nothing is written into a project folder.
- **`missing`** is refreshed on every project list from a read-only check (folder exists, regular `video.json`).
- **Production status** is "Not started" whenever Studio has no runs. It does not infer status from files.
- **Owner works manually with Explainroo in parallel** (owner statement 2026-11-28; observed edits and renders in a project that is not registered in Studio). Consequences:
  1. Studio's per-project mutex cannot see manual CLI runs. Before any run (M4/M5), preflight must also look for a running `explainroo` or headless Chrome process that uses the same project and warn or refuse.
  2. "Completed" must use `explainroo history --json` (render hashes and verify results), so manual renders count. "Not started" is only correct for projects with no Studio runs and no manual renders; this must be reconciled in M5.
  3. Project folders can change under Studio at any time; Studio must re-read before acting and never cache file contents as truth.

## Addendum: takeover and M3.3 baseline (2026-12-03)

- **Governing document:** `CLAUDE.md` now governs scope. It widens the plan beyond this document with a dashboard, design system, provider/credential architecture (OS keychain), a declarative extension system, cross-platform packaging and GitHub delivery. Those are scheduled in `PRODUCT_ROADMAP.md`; nothing in sections 2 to 15 is reversed.
- **Tauri commands that touch the file system or block are `async`** (Tauri 2 runs synchronous commands on the main thread). Rule for new commands: `async` unless trivially in-memory.
- **Webview capabilities:** `core:default` only. Opening folders, dialogs, processes and file access are Rust-side calls, which do not need webview permissions. Any new permission needs a written reason here.
- **Tests:** Rust unit tests live next to the code (`#[cfg(test)]`, temp dirs via `tempfile`). Frontend tests use Vitest + jsdom with `@tauri-apps/api/core` mocked (`src/test/utils.tsx: mockInvoke`).
- **Dev environment:** `scripts/dev.sh` strips VS Code snap variables that break WebKitGTK.
- **Planned restructure:** when M4.1 adds the runner, move to `src-tauri/src/{commands,services}/` as section 7 intended, with no behaviour change, in its own commit.

## Addendum: M3.4 UI foundation and dashboard (2026-12-03)

- **Frontend layout** now follows section 8: `src/components/ui` (design system), `src/components/layout` (AppShell), `src/features/{dashboard,projects,settings}`, `src/lib` (api, hooks, format, theme, preferences).
- **Design tokens:** semantic CSS variables in `src/index.css` (`canvas, surface, raised, hover, line, fg, muted, subtle, accent, success, warning, danger, info`), exposed as Tailwind colours. Components never use raw palette colours. Dark is the default (`<html class="dark">` before any script runs).
- **UI preferences** (`theme`, `sidebar_collapsed`) are stored in the SQLite settings table (values validated in Rust). localStorage keeps a synchronous startup cache only, to avoid a flash on launch; the database wins when they differ.
- **Status separation:** lifecycle is always a pill badge (`LifecycleBadge`); production status is always a dot with a label (`ProductionStatusDot`); file-system flags (Missing, Template) are separate badges. `Project.production` is derived in Rust (`ProductionStatus`); until runs exist it is `notStarted` for every project, with the explanation that terminal runs are not tracked yet.
- **Dashboard** (`get_dashboard`): counts (total, active, archived, missing, templates), recently opened (`last_opened_at`, set by `mark_project_opened` when a detail page opens; archived excluded), recently added, scan-folder count, and a read-only Explainroo check (folder exists, `bin/explainroo.js` exists, `package.json` name is `explainroo`; version read from it). Production is reported as `tracked: false`; the UI shows no production numbers.
- **Missing-flag refresh** runs its file-system checks outside the database lock (`Db::query_projects`).
- **E2E tests** (`e2e/run.mjs`, `npm run test:e2e`) drive the release binary through `tauri-driver` + WebKitWebDriver using raw WebDriver HTTP (no extra npm dependencies). Isolation is by `XDG_DATA_HOME`/`XDG_CONFIG_HOME`/`XDG_CACHE_HOME` in a temporary folder, which isolates both `studio.db` and WebKit storage; the suite asserts the real `studio.db` hash is unchanged.
- **Responsive rules:** sidebar becomes a 56 px icon rail at window widths up to 960 px (the user's choice returns when wider); content max width 72 rem; grids drop to fewer columns at `sm`/`lg`/`xl` breakpoints. Minimum window 900x600.

## Addendum: M4.1 process runner (2026-12-03)

- **Backend layout:** `src-tauri/src/commands/{settings,projects,dashboard,runs}.rs` (thin Tauri commands) and `src-tauri/src/services/{projects,dashboard,runner}` (logic), as section 7 planned. `Db` is a cheap `Clone` handle over one `Arc<Mutex<Connection>>`, so runner threads can record results.
- **Runner (`services/runner`):** `CommandSpec { program, args, cwd, env }`, argv only, no shell form exists. Each run leads its own process group (`process_group(0)`); stdin is null. Separate reader threads per pipe (lines split at `\n`, very long lines split at 64 KiB), output cleaned (lossy UTF-8, last `\r` segment, ANSI and control characters removed, 8,000-char cap) and **redacted** (bearer tokens, provider key shapes, `*key/secret/token/password/authorization*` assignments) before it reaches the UI, the log or the database (stored argv is redacted too). Lines get sequence numbers; a batcher thread emits `run-output` every 50 ms; state changes emit `run-state`.
- **Outcome** is decided when the main process exits (`wait()`), after at most 1 s of pipe draining, so a grandchild holding stdout cannot keep a run open. Group members still alive 300 ms later are stopped (SIGTERM, then SIGKILL) if the run was cancelled, otherwise reported as a warning and left alone.
- **Cancel:** SIGINT to the group; after 5 s SIGTERM; after 3 more s SIGKILL; each step is written to the console as a `studio` line. Idempotent. Windows: every step is `taskkill /PID <pid> /T /F` (tree kill); written but not yet tested on Windows.
- **One active run per project:** in-memory map keyed by project id, checked and filled under one lock (`AppError::Busy`). Different projects may run in parallel.
- **Persistence:** migration 3 adds the `runs` table of section 6.1 plus `idx_runs_status`. At startup rows still `running` become `interrupted`. Logs: `<app data>/logs/run-<id>.log`, `[stdout] / [stderr] / [studio]` prefixes, capped at 20 MB keeping the head, plus the last 5,000 lines appended at the end. The UI view shows at most 5,000 lines.
- **App exit:** `RunEvent::Exit` stops all active runs (SIGTERM, up to 2 s, then SIGKILL).
- **What the UI may start (M4.1):** only built-in diagnostic tasks (`output`, `long`, `stubborn`, `fail`). They run Studio's own executable with `--studio-selftest <task>` (handled in `main.rs` before Tauri starts): no shell, cross-platform, no file access. Stage names `diagnostic:*`; they never affect production status. Explainroo stages arrive in M4.3 through `stages.json` templates, still via `CommandSpec`.
- **Database backups before migrations:** when an existing database (schema >= 1) is older than the app, `VACUUM INTO <data dir>/backups/studio-v<old>-<timestamp>.db` runs first; if the copy fails, the upgrade does not run.
- **UI:** `features/runs` (`useRunOutput` subscribes before loading the snapshot and merges by sequence number; `RunConsole`; `DiagnosticsCard` on the project page); the sidebar shows active runs app-wide.
- **Known gaps:** Studio still cannot see Explainroo commands started in a terminal (preflight detection is M4.3). No orphan detection across a Studio crash (no PID stored); the run is marked interrupted on the next start.

## Addendum: M4.2 environment and diagnostics (2026-12-03)

- **`services/environment`** (read-only): `locate` discovers tools, `probe` runs `--version` / `doctor --json` with a timeout (own process group, killed on overrun, output capped at 2 MiB), `mod` builds the `EnvironmentReport` and parses doctor output.
- **Node selection (refines section 4.1):** a Node chosen in Studio (`node_path`) always wins; if it is invalid it is reported, never silently replaced. Otherwise **nvm's default alias** (the Node the user's terminal runs, here `22` → v22.23.3) when it meets `engines.node` from Explainroo's package.json (`>=20.11`); otherwise the highest compatible nvm version; otherwise the first compatible copy on PATH / in common folders. Reason: "highest" picked v25.8.1 (non-LTS, never tested) on the owner's machine. Detected values are proposals labelled "Detected"; confirming stores them. M4.3 will require a confirmed Node before stages run.
- **Other tools:** ffmpeg/ffprobe (configured, PATH, common folders), Chrome (configured, then Explainroo's own lookup order F20, then macOS/Windows defaults), VS Code (detection only). Choices are stored only after validation (absolute, executable, Node version check) via `set_tool_path` / native pickers; they never pass through the generic `set_setting` allowlist.
- **Explainroo:** folder validated as before; version compared with `TESTED_EXPLAINROO_VERSION = "0.5.0"`; suggestions from an `explainroo` command on PATH and usual folders (incl. one level inside `~/Projects`).
- **doctor:** `node <dir>/bin/explainroo.js doctor --json`, cwd = Explainroo folder, PATH = chosen Node's folder + `/usr/local/bin:/usr/bin:/bin` + inherited (section 4.2), `EXPLAINROO_CHROME` only if a Chrome path is chosen. `--fetch` (the only mode that downloads or writes, confirmed in `src/doctor.js`) is never passed. Output must parse; anything else is shown as an error, never as a pass. Details are redacted.
- **Remedies** are platform-specific text (apt/brew/winget/nvm) shown to the user; Studio never runs them.
- **Cache:** `EnvironmentCache` (shared `Arc`) holds the last report; the dashboard uses it, Diagnostics "Re-check" refreshes it, changing the Explainroo folder invalidates it.
- **Windows paths:** project and scan-root canonicalisation uses `dunce` (no `\\?\` prefix).
- **Open in VS Code:** detected `code` started with the project path as its only argument, detached, reaped by a thread.
- **Layout:** pages have 10 rem bottom padding so the last controls can always scroll clear of the toast stack (found by E2E).

## Addendum: M4.3 stages, verification, cost gate, preflight (2026-12-05)

- **Verified facts from Explainroo 0.5.0 source (read-only):**
  - F23: under `--json` Explainroo silences its progress log entirely (`log` is a no-op); only `notice` lines reach stderr. Spike S2 is resolved: JSON runs show no live progress. Long stages therefore run in text mode (D8); `check` and `estimate` run with `--json` because their verdict must be read structurally.
  - F24: `voice --estimate` returns before `prepare()`; project loading, script parsing and timeline code contain no writes. Estimate is free and writes nothing (also confirmed empirically: a project copy was byte-identical after a real run).
  - F25: `check --json` prints `{ issues: [{ level: error|warn|hint, scene, t, message }], scenes, duration }` and exits 1 only when an issue has level `error`. Crashes print `{ error, stack? }` and exit 1.
  - F26: a render whose only change is the cover setting re-makes the cover and leaves the identical video file untouched (`coverOnly` in render.js), so "output newer than the run" cannot be required for renders.
  - F27: flags accept `--key=value` (cli.js `parseArgs`); stage options use the single-token form.
- **Stage definitions** (`src-tauri/resources/stages.json`, embedded): estimate, voice, check, sheet, still, render, verify with argument templates (`{project}` only), `json`, order, `mayBuySpeech`, required tools, outputs, verification rule and options (`--force` with a rebuy confirmation, `--draft`, `--quality=fast`). Validated at startup: only `voice/check/sheet/still/render/verify` commands; `--fetch` and `--yes` refused.
- **Verification (refines 4.5):** a failed exit uses Explainroo's `{error}` message. `check`: exit 0 with an issue list = succeeded (warnings and hints kept and shown); exit 1 with errors = `findings`; `{error}` = failed; any other combination = `unverified`. Render (final): file exists, ffprobe reads duration and resolution, and `history --json` has a full version with this file's SHA-256; the file may be older than the run (F26). Drafts: fresh readable file. Verify: the current file's history entry has `verify.ok == true` (warnings shown). The verifier runs in the runner after exit (never after a cancel) and its verdict replaces the exit-code outcome; checks go to `run_verifications`, findings and facts to `runs.result_json` (migration 4).
- **Cost gate:** voices classified from `voice` and `languages.*.voice`: string, `kokoro`, `recording` = free; `elevenlabs`, `cartesia` = paid; anything else = unknown, treated as paid. A stage with `mayBuySpeech` on a paid/unknown project is blocked unless `allow_paid_voice = true` (Settings; enabling needs a dialog), and then needs the `maySpend` confirmation per run. `--force` needs its own confirmation.
- **Preflight** (`services/stages/preflight.rs`, pure function): blockers = project/script/video.json unreadable, Explainroo missing, untested version not acknowledged (`acknowledged_explainroo_version` must equal the installed version), required tool not ready, Node not confirmed (Studio invokes Node, so detection alone is not enough), active Studio run, external Explainroo process on the same project, verify without `out/video.mp4`, paid voice blocked. Warnings: acknowledged untested version, scenes without narration for stages that would make it (F7), extra sizes/languages (default variant only), external scan unsupported (non-Linux). `start_stage` re-runs preflight in Rust and refuses unaccepted confirmations.
- **External processes** (Linux): `/proc/*/cmdline` naming `explainroo.js`/`explainroo`, whose cwd or a non-flag argument resolves to the project; Studio's own run groups are excluded.
- **Runnable in M4.3:** only `estimate`. Other stages show readiness until M5. Estimate does not affect production status.
- **Environment of stage processes:** program = confirmed Node; argv = entry script + stage args; cwd = project; PATH per 4.2; `EXPLAINROO_CHROME` only when a Chrome path is chosen.

## Addendum: M4.5 create a project with explainroo init (2026-12-05)

- **Facts (cli.js `init`, 0.5.0):** F28: init refuses a folder that has `video.json`, but in any other existing folder it would overwrite `script.md`, `scenes.js` and `.gitignore`; it validates theme, language, voice and size before creating anything; it sets only free Kokoro voices; with `--json` it prints `{ "dir": <absolute path> }`. F29: `themes --json` (`{themes: {id: description}}`), `formats --json` (`{formats: [{name, width, height, use}]}`) and `voices --provider kokoro --json` (`{voices: {id: description}, languages: {id: code}}`, defaults marked "(default)") are read-only listings.
- **Studio only creates brand-new folders.** `services/create.rs` validates the folder name (1 to 100 characters; no separators, control characters, `<>:"|?*`, leading dot, trailing dot or space, Windows reserved names) and refuses any existing path (file or folder). The parent may come from the UI (a scan folder, the remembered `default_project_dir`, or the native picker); Rust canonicalises it and requires an existing directory.
- **Choices are data from the installed Explainroo** (the three listings above), so the dialog never offers a theme, size or voice that version lacks. The default size `16:9` is offered first; voices are filtered by language.
- **Run:** confirmed Node + entry script, `init <dir> --title=… --theme=… --size=… --language=… --voice=… --json` (single-token flags, so a title can never become a flag), cwd = parent, timeout 60 s, PATH per 4.2. Requirements as for stages: Explainroo found, Node confirmed, untested version acknowledged.
- **Verification:** exit 0, `{dir}` resolves to the target, `video.json`, `script.md`, `scenes.js` exist and `video.json` has the requested title. On any mismatch Studio reports it and **deletes nothing**.
- **Then** the folder is registered like an import and `default_project_dir` remembers the parent. Description and target duration (section 5) are not set at creation in this version.

## Addendum: M5.1 Voice, spend, production status (2026-12-05)

- **F30:** `history <project> --json` is read-only: `historyReport` and its helpers (`listJobs`, `isOpen`, `stopReason`, `readVersions`) and the CLI helpers (`allSpeechKeys`, `oldImageLog`) call no writer and no `prepare()`. Its `spend` block has `usd`, `attempts`, `unknown_price`, `may_have_cost_usd`; `open` lists unfinished paid jobs.
- **F31:** in text mode Explainroo writes its progress to **stderr** ("voice scene 2/3 main: timing words", "made in 12.8 s, about 10 s left") and the final table to stdout. The console therefore colours by content (error/warning lines) rather than by stream.
- **Voice is runnable:** text mode with live output; verified by the voice rule (every scene's `.wav` and `.json`, `build/timeline.json` written by the run). Option `--force` ("Make every scene again") needs its own confirmation; with a paid voice, the cost gate applies on top.
- **Spend** (`get_project_spend`): `history --json` with a ready Node (read-only, so confirmation is not required); missing fields are an error, never shown as zero.
- **Production status is derived** from the latest production stage run per project (stages other than `estimate`; diagnostics excluded): running = Running, findings = Review required, failed/unverified = Failed, cancelled/interrupted = Cancelled, succeeded = In progress. Completed requires a verified final render (M5.4). The dashboard shows counts per status for active projects once Studio has recorded a production run, and says that terminal runs are not counted yet.
- **Real-world checks (scratch project made with init, free Kokoro voice):** Voice ran in 43 s with live progress, 3 scenes verified, status In progress; a second run with `--force` was cancelled after 11 s: SIGINT to the group stopped it (Explainroo has no SIGINT handler before Chrome, F6), no Explainroo process remained, status Cancelled.

## Addendum: M5.2 Check (2026-12-05)

- **F32 (confirms F25 with real output, closing the M5.2 open question):** `check --json` on Explainroo 0.5.0 printed, for a clean project, exit 0 with `{issues: [], duration, scenes, speech: [{scene, matchRate, nearly}]}`; for a deliberate overflow, exit 1 with `issues: [{level: "error", scene: "main", t: 0.25, message: "... runs off the frame (...)"}]`; for a scenes.js syntax error, exit 1 with `{error: "engine failed to start: Unexpected token '{'", stack}`. These outputs (paths scrubbed) are test fixtures in `src-tauri/src/services/stages/fixtures/`.
- **Check is runnable** in JSON mode; the console states that Explainroo prints no progress in that mode. Findings make the run `findings`, shown as **Review required** (run and production status).
- **No silent bypass (4.10 in guided mode):** while the latest Check run is `findings`, Contact sheet, Stills, Render and Verify need the explicit confirmation `checkFindings`; when accepted, the run's log records "You chose to continue although ...". Running Check again needs no confirmation. Accepted paid-voice confirmations are recorded the same way. (Batch decisions for automatic mode stay planned for M5.5.)
- **Run notes:** `RunExtras.notes` are Studio lines written to the console and log right after the command line.
- **UI:** each stage row with a past run has **View run** (console, verification and findings of that run). The spend line keeps its space while loading, so rows never shift under the pointer (found by E2E as a misclick).

## Addendum: M5.3 Contact sheet and Stills (2026-12-09)

- **F33 (qa.js):** `sheet` writes `out/sheet.jpg` (other names only with `--scene`/`--times`, which Studio does not pass); `still` without times writes one PNG per scene at `out/stills/<label>.png` where label = `<scene>@end` with characters outside `[\w@.-]` replaced by `_`. Both call `prepare()` (may make missing narration; the cost gate covers them).
- **Runnable:** Contact sheet and Stills (text mode). The stills rule now requires every scene's `@end` still to be written by the run (previously at least one PNG).
- **Image previews without new webview permissions:** `services/outputs.rs` resolves a relative path only to a regular PNG/JPEG file inside the project's `out/` folder (no `..`, no absolute paths, no symlinked files, `out/` itself must not be a symlink, at most 25 MB) and returns it as a base64 data URL; `open_output_image` opens the same validated file in the system viewer. No asset protocol or filesystem capability was added. Commands: `list_stage_images`, `read_output_image`, `open_output_image`.
- **UI:** an Images toggle on the Contact sheet and Stills rows shows thumbnails (loaded one by one through Rust), missing stills by name, and a full-size dialog with "Open in image viewer".
- **Real checks (scratch project made with init after the machine's /tmp was cleared by a reboot):** Voice 69 s, Contact sheet 5 s (1976x1198, 237 KB), Stills 5 s (3 x 1920x1080, verified per scene), all four images rendered in the app; Explainroo repo unchanged.

## Addendum: M5.4 Render, Verify, Completed, embedded playback (2026-12-09)

- **F34:** a passing `verify` appends a `verify` event line to history (qa.js), which `readVersions` attaches to the version with the same `sha256`; `verify` exits 1 when an issue has level error. MP4 renders use `libx264` / `yuv420p` (ffmpeg.js).
- **Render and Verify are runnable.** Their verifier runs `history --json` itself after the process exits. Final render: file exists, ffprobe reads it, history has a full version with this file's SHA-256 (an older file is accepted when history confirms it, F26). Draft: fresh readable file. Verify: history's `verify.ok` for the current file's hash. Render results store `{file, draft, media, sha256}`.
- **Completed** (refines section 5): the latest production run succeeded and a successful `stage:verify` run started after the newest successful final (non-draft) `stage:render` run. Computed from run records in the project query, so listing projects never hashes videos. A newer final render returns the project to In progress; a draft does not replace a verified final.
- **Spike S4 resolved:** WebKitGTK (2.52) reports `canPlayType("video/mp4; avc1/mp4a") = "probably"`, `fetch()` of `asset://` works (206 + Range), but the `<video>` element fails with MEDIA_ERR_SRC_NOT_SUPPORTED on `asset://` and stalls on `blob:`; it plays over plain HTTP (readyState 4, playback advancing). Measured in the release app on 2026-12-09.
- **Decision: loopback media server** (`services/media_server.rs`, `tiny_http`), replacing a briefly tried asset-protocol change (reverted: no `protocol-asset` feature, no `assetProtocol` config). Bound to `127.0.0.1:<random port>`, started on first use; serves only files that Rust validated (`out/video.mp4` / `out/draft.mp4` of a registered project, regular file inside a real `out/` folder) under a random 128-bit token at `/media/<token>`; GET/HEAD only; Range (single range) supported; the Host header must be exactly `127.0.0.1:<port>` (DNS-rebinding guard); no listing; `Cache-Control: no-store`. Another local process could fetch a registered video only by knowing its token. External playback ("Open in video player") stays available.
- **UI:** a Video toggle on the Render row: player (Final / Draft), duration, resolution, codecs, size, path, and the latest Verify result.
- **Real checks** (scratch project made with init): final render 40 s (14.9 s, 1920x1080, H.264+AAC, history hash matched), Verify 16 s ok, project Completed; embedded player loaded and played the video.

## Addendum: M5.5 automatic mode (2026-12-10)

- **Engine** (`services/batch.rs`): one thread per automatic run, stages launched through the `StageLauncher` trait (`commands/batches.rs: AppLauncher` uses the same `launch` as guided mode, so every stage gets a fresh preflight). Rules of 4.10: failed, unverified, interrupted or refused = `halted` (retry or end; continuing is refused); findings = `paused` (continue, run Check again, stop); a cancelled run cancels the batch. One open batch per project; guided runs and diagnostics are refused while it is open.
- **Whole-batch preflight** merges the stages' reports. Waived only when the batch itself provides it: "no video to verify" (a final, not draft, render is included), "narration missing" (Voice is included), and the confirmation about old findings (Check is included and gives its own verdict). Only confirmations that preflight showed count, so findings can never be approved in advance.
- **Never resumed silently:** at startup every unfinished batch is closed as `halted`.
- **Migration 5:** `batches` (plus a `reason` column) and `batch_decisions`. Deviation from 6.1: `batch_decisions.run_id` may be NULL, because a stage can be refused before it has a run. Runs carry `mode = 'automatic'` and `batch_id`.
- **Spike S3 resolved:** cancelling a real Render with 19 Chrome/ffmpeg processes running took 0.7 s (Explainroo exit code 130) and left none.
- **CI (owner decision):** macOS runs on `macos-26-intel` and does not block. A real macOS failure is therefore not visible in the overall result; read that job separately.

## Addendum: D.1 file workspace (2026-12-13)

- **Editor: CodeMirror 6, not Monaco.** This departs from section 4 and the brief. Reasons: Monaco needs its own web workers served from URLs, which complicates the Tauri bundle and any future CSP; it adds about 3 MB, against about 210 kB gzipped for CodeMirror with the three languages used here; and Studio needs editing with highlighting, not an IDE. CodeMirror is themed from the app's own colour tokens, so it follows the light and dark themes. It is loaded with `React.lazy` only when the Files page opens (a separate chunk). Swapping to Monaco later would touch only `features/files/CodeEditor.tsx`.
- **Change detection uses a sha256 of the content**, not mtime and size as section 10 planned: mtime is coarse on some file systems and editors may restore it. The editor keeps the hash it loaded; saving sends it back, and the backend refuses with `conflict` if the file on disk hashes differently. The page polls the hash every 3 s, reloads a clean file, and shows the conflict for a dirty one.
- **Save** (`services/files.rs`): resolve the path (normal components only, no hidden parts, no symlinks at any step, canonical path inside the project) → compare the hash → validate JSON → keep the file's line endings → if the text is unchanged, do nothing → copy the current file to `<app data>/backups/files/<project>/<timestamp>/<path>` and record it (migration 6, `file_backups`, reason `save` or `restore`) → write a temp file next to the target and rename it. Backups live in Studio's data folder, never in the project. Restore backs up the current file first and only reads backups under that folder that belong to the same project.
- **Owner decision (2026-12-13):** keep CodeMirror 6; do not replace it with Monaco.
- **Scope:** text files up to 2 MB, at most 500 files, four levels deep; `build`, `out`, `history`, `assets` and `node_modules` are skipped (assets get their own browser). "Save as" from section 10 is not provided; the backup list covers the same need.

## Addendum: D.2 asset browser (2026-12-13)

- **Strictly read-only towards projects** (owner requirement). No command in `commands/assets.rs` creates, changes, renames, moves or deletes anything in a project; references are never rewritten. A project without `assets/` is reported, not given one. Tests compare a byte-level snapshot of the project before and after listing, probing and thumbnailing; E2E does the same on the release build.
- **One walker:** `files::walk_tree` (shared with the file workspace) walks `assets/` up to 8 levels and 5000 files: hidden entries skipped, symbolic links listed with a link marker but never followed, previewed or opened. UI paths go through the shared `files::safe_path` and must stay inside `assets/`. Reference sources are the JavaScript and JSON files that `files::list` already returns.
- **Reference analysis** (`services/assets/refs.rs`): a small lexer reads the string literals of those files, skipping comments. Explainroo resolves `s.image('a.png')` to `assets/a.png` too, so bare names count when the file exists. Simple constants are followed (`const DIR = 'assets/p/'; DIR + 'a.png'` or `` `${DIR}a.png` ``). States, and only where the sources establish them:
  - **Referenced**: named exactly, or inside a folder named in JSON (`voice.src` recording folders);
  - **Missing**: a literal starting with `assets/` and naming a file that is not there;
  - **Can't tell**: a path built at run time (a template with `${}`, a string joined with `+`, or a folder string in code) could name it. Its scope is the folder the static prefix names, or all assets when there is none;
  - **No reference found**: none of the above. Deliberately not called "unused": Explainroo may still see a file in ways Studio cannot (another tool, a manual render). Studio never deletes anything either way.
  Checked read-only against every real project with an `assets/` folder in the Explainroo repo (21): the flagged files (a white logo variant, a font licence, a README) are indeed named nowhere.
- **Metadata:** images from their header (`image` crate, PNG/JPEG/WebP/GIF/BMP; SVG size from the root element); audio and video through ffprobe (`media::ffprobe_any`, which allows audio-only files and ignores cover art). Results are cached in memory by path, size and modification time.
- **Thumbnails** (`services/assets/thumbs.rs`) live in `<app data>/cache/thumbnails/` (Studio's own data folder, never the project). Key = hash of path, size and modification time. Small images and SVGs are shown as they are, without a copy. Larger images are decoded with size limits (16384 px sides, 512 MB allocation) and scaled to 320 px. Videos get one frame from ffmpeg. Writes are a temporary file then a rename; at most three thumbnails are made at once; the folder is pruned oldest-first above 200 MB, removing only files named like thumbnails.
- **Previews:** full images, audio and video are served by the existing loopback media server (now with media types by extension, `nosniff`, and a sandboxing CSP header so an SVG opened directly cannot run script). Audio and video playback in WebKitGTK is verified by E2E.
- **Lazy UI:** tiles render 120 at a time (more when the end scrolls into view); each tile asks for its thumbnail and details only when near the viewport, through a queue of four, cached per file version.
- **Outside changes:** the page polls a signature (names, sizes and times of assets and reference sources) every 4 s and reloads the listing when it changes.
- **Open / Show in folder** use the opener plugin from Rust after the same validation; the webview still has no file-system permission.
- **Note (superseded in 0.14.0):** the app ran without a Content Security Policy at this point. See the next addendum.

## Addendum: Application-wide Content Security Policy (2026-12-15, 0.14.0)

Owner decision (2026-12-15): add a restrictive application-wide CSP before Phase F.

### Audit (before the change)

- **Configuration:** `app.security.csp` was `null` (no policy at all). Capabilities grant the webview `core:default` only; no fs, shell or http plugin. Dialogs and the opener are called from Rust commands.
- **Origins the frontend uses:**
  - **The app itself:** `tauri://localhost` on Linux and macOS; `http://tauri.localhost` on Windows.
  - **Tauri IPC:** commands go through `fetch` to `ipc://localhost` (`http://ipc.localhost` on Windows). If that fetch fails, Tauri silently falls back to `postMessage`, so a mistake here would not show up as a broken app.
  - **Events:** Rust-to-page events are injected natively (`evaluate_script`) and are not subject to the CSP.
  - **Media server:** `http://127.0.0.1:<random port>`. Used by `<img>` (full asset previews), `<audio>` and `<video>`. Nothing calls `fetch()` on it.
  - **`data:` images:** asset thumbnails, small images and SVGs (inlined by Rust), and stage output images (`read_output_image`).
  - **Nothing else:** no external origins, no web fonts (system font stack), no workers, no iframes, no `blob:` URLs.
- **Scripts:** one Vite module bundle plus one lazily imported chunk (the CodeMirror editor), both from the app's own assets. No inline scripts and no `eval`/`new Function` in the bundle (checked in `dist/`). Tauri's own initialisation scripts are injected natively.
- **Styles:**
  - Tailwind compiles to one linked stylesheet.
  - React `style={}` props and CodeMirror's per-element styles are set through the style API, which the CSP does not restrict.
  - **CodeMirror theme:** CodeMirror (`style-mod`) writes its theme into a `<style>` element. That would need `'unsafe-inline'` unless the element carries a nonce.
  - React's `<style precedence>` hoisting appears in the bundle but is unused.
- **Navigation:** the CSP does not cover top-level navigation or `window.open`. The window was created from the config with no navigation handler.

### Policy

The policy is in `src-tauri/tauri.conf.json`. `services/csp.rs` adds only the media server's origin at start-up.

| Directive | Sources | Why |
|---|---|---|
| `default-src` | `'none'` | Anything not listed below is refused. |
| `script-src` | `'self'` | The app's bundle only. No `'unsafe-inline'`, no `'unsafe-eval'`. |
| `style-src` | `'self'` + per-load nonce | Tailwind stylesheet; CodeMirror's sheet via the nonce (below). No `'unsafe-inline'`. |
| `img-src` | `'self'` `data:` *media origin* | App icon; Rust-made `data:` thumbnails and output images; full previews. |
| `media-src` | *media origin* | Audio and video previews only. |
| `font-src` | `'self'` | No web fonts today; nothing external. |
| `connect-src` | `ipc:` `http://ipc.localhost` | Tauri IPC only (the second form is Windows). Not the media server, not the network. |
| `object-src` | `'none'` | No plugins. |
| `base-uri` | `'none'` | A `<base>` element cannot redirect relative URLs. |
| `form-action` | `'none'` | No form posts anywhere. |
| `frame-src` / `frame-ancestors` | `'none'` | No frames, and the app cannot be framed. |
| `worker-src` / `manifest-src` | `'none'` | Unused. |

### Exceptions and how they are kept narrow

1. **The media origin is decided at runtime.** The media server's port is random.
   - Allowing every loopback port (`http://127.0.0.1:*`) would let the page reach any local service.
   - Instead, the server now starts before the app is built (`MediaServer::start`), and `csp::apply` adds its exact origin, `http://127.0.0.1:<port>`, to `img-src` and `media-src` only.
   - If the server cannot start, the policy stays as configured (`media-src 'none'`), and previews say why.
2. **`data:` in `img-src`.** Thumbnails and output images are sent by Rust as data URLs. `data:` images cannot run script. `data:` is allowed in no other directive; a test enforces this.
3. **The style nonce.** `index.html` has an empty `<style id="csp-nonce">`.
   - Whenever it serves `index.html`, Tauri gives that element a fresh random nonce and adds the nonce to `style-src`.
   - `src/lib/csp.ts` reads it, and the editor passes it to CodeMirror (`EditorView.cspNonce`).
   - This avoids `'unsafe-inline'` for styles.
4. **IPC has two forms** (`ipc:` and `http://ipc.localhost`), because Windows uses the second.

### Navigation and windows

The main window is built in `lib.rs` (`create: false` in the config) so that it can have handlers:
- `on_navigation` allows only the app's own URLs (`csp::is_app_url`), plus the Vite dev server under `tauri dev`. Links and `location` changes to anything else are refused and logged.
- `on_new_window` refuses every `window.open`.
- External pages and files are still opened only by Rust commands through the opener.

### Diagnostics

`src/lib/csp.ts` records every refusal (`securitypolicyviolation`) in `window.__STUDIO_CSP_VIOLATIONS__` (at most 50) and logs it to the console, so a missing exception shows up instead of failing silently. E2E asserts that this list is empty after a full session of normal use.

### Tests

- **Rust (`services/csp.rs`):**
  - the configured and the runtime policy contain no unsafe keywords, wildcards, scheme-wide sources or stray `data:`;
  - the required `'none'` directives are present;
  - only `img-src` and `media-src` change at runtime, and the media origin matches the server's URLs;
  - the main window is not auto-created;
  - the navigation allow-list.
- **Frontend:** the nonce reader and the violation recorder.
- **E2E on the release build (WebKitGTK):**
  - the policy is active (a nonce is present);
  - CodeMirror's sheet carries the nonce and applies;
  - a full session (IPC on every page, editing and saving, image, audio and video previews, thumbnails) records no refusals;
  - inline script, `eval`, `new Function`, string timers, unnonced styles, images and media from other origins (including another loopback port), plugins, frames, form posts, `<base>` and `fetch` to the network or the media server are refused;
  - `window.open` and navigation away are refused.

### Limits

- **Platform coverage:** behaviour is verified at runtime on Linux (WebKitGTK). Windows (WebView2) and macOS (WKWebView) run the Rust and frontend tests in CI, but no E2E, because tauri-driver does not support macOS.
- **Dev mode:** the Vite dev server (`npm run tauri dev`) is loaded directly and gets no policy. Only built apps are protected.
- **Media server responses:** these keep their own stricter policy (`default-src 'none'; sandbox`), so an SVG opened directly cannot run script.

## Addendum: F.1 provider key vault (2026-12-15, 0.15.0)

Design: [PHASE_F_DESIGN.md](PHASE_F_DESIGN.md), owner-approved with revision 1 (section 12). Only F.1 is built. No stage receives a stored key, and no real provider was contacted.

- **Key store** (`services/credentials`):
  - Library: the `keyring` 4 crate (Secret Service over zbus on Linux, Credential Manager on Windows, login Keychain on macOS) behind a small `CredentialStore` trait.
  - Entries: service `com.yan.explainroostudio`, account = the variable name (`ELEVENLABS_API_KEY`).
  - No fallback: without a store, Studio refuses to keep keys.
  - Errors that carry stored bytes (`BadEncoding`, `BadDataFormat`) are never formatted.
- **`Secret`:** zeroed on drop (`zeroize`), with a `Debug` that hides the value, no `Display`, and a constant-time comparison. A key from IPC becomes a `Secret` before anything else touches it, and no long-lived state holds one.
- **Lifecycle** (`vault.rs`):
  - **Saving or replacing:** the free check runs first. Then Studio reads the old key, writes the new one, and **reads it back and compares**. If the write fails, the old key is still there, and the reply says so. If the read-back differs, the old key is written back.
  - **Removing:** delete, confirm the entry is gone, then delete the record.
  - **`credential_meta`** (migration 7) holds times and results only, is written after the store, and is reconciled on every listing (the store is the truth).
  - One operation at a time.
- **Environment isolation** (`runner/child_env.rs`, lever A):
  - Every child Studio starts (stage runs and probes alike) loses inherited credentials: Explainroo's credential variables, `*_API_KEY`, `*_TOKEN`, `*_SECRET`, `*_PASSWORD` and similar names, and `EXPLAINROO_*_URL` address overrides.
  - A key check adds exactly one key, an empty Studio-owned `EXPLAINROO_CONFIG` and an empty working folder (levers B and C), all under `<app data>/isolation/run-<random>/`. These are removed after each check, and leftovers are cleared at start-up.
  - Explainroo's `.env` files are never read, edited or imported. The change that would also exclude a project's own `.env` from stage runs is a separate proposal (`proposals/EXPLAINROO_ENV_ONLY.md`), not applied.
- **Redaction** (`runner/output.rs`, `Redactor`):
  - A run's or probe's exact secrets are removed before and after line cleaning, then the pattern rules run, then the length cap.
  - Over-long lines are split only where no secret could straddle the cut (`safe_cut`).
  - The same redaction covers Studio's own lines, stored argv, verifier verdicts, run summaries, captured stdout and the log file.
  - Probe stdout and stderr are redacted before they are parsed.
- **Catalogue and checks** (`services/providers.rs`):
  - `explainroo services --json` runs offline from an empty folder. Its `connected` flags show whether Explainroo has its own key; Studio never reads that file.
  - Parsing tolerates unknown fields, merges multi-step services, and skips and counts broken entries; an older or broken Explainroo is reported.
  - The only commands run with a key are `voices --provider elevenlabs|cartesia --json`, which were verified free in Explainroo 0.5.0's connectors.
  - A service is storable only if Explainroo names the same single variable for it.
- **UI:** Settings › Provider keys (`/settings/providers`).
  - A password field that is cleared once the save finishes. Keys are never returned over IPC, never rendered, and never kept in React state beyond the open dialog.
  - "Save without checking" is offered only when the provider could not be reached.
  - Remove asks first.
  - The Diagnostics report adds key states, without values.
- **Tests:**
  - **Rust:** a lifecycle suite on an in-memory store with injected faults; a real-store round trip (a throwaway keyring in a private D-Bus session on Linux, and the native stores on Windows and macOS in CI); "no Secret Service" on a bus that cannot start services; isolation and redaction through a fake Explainroo and real runs.
  - **E2E:** the whole suite now runs inside a private D-Bus session with its own keyring, so the owner's keyring is never touched. It checks every child's environment across the session, and searches every file the run produced for each key and each planted credential.

## Addendum: F.2 ElevenLabs through Studio (2026-12-15, 0.16.0)

Authorized by the owner with conditions: ElevenLabs only (Cartesia later); the owner's existing key and Free plan; no real call before isolation is implemented and verified; exactly one short test narration in a disposable scratch project; no automatic retries; cost gate unchanged; no production project changed.

- **Explainroo isolation switch (lever D):**
  - The `EXPLAINROO_ENV_FILES=0` change lives in a separate local clone (`../explainroo-env-only`, branch `studio-env-only`, push disabled). It is **not merged**: the owner reviews the patch (`docs/proposals/EXPLAINROO_ENV_ONLY.patch`) first.
  - Explainroo's suite: 890 passed, 6 skipped, 4 failed. The same 4 fail on the unchanged code (an installed espeak-ng and the packaging environment); 6 new tests.
- **Isolation is proven by behaviour, not by version:**
  - `providers::probe_isolation` gives an empty Studio-owned settings folder a `.env` holding a dummy ElevenLabs value (not a key), then runs `services voice --json` offline with the switch. If ElevenLabs still shows as connected, Explainroo read the file, so the switch is not supported.
  - The result is cached per Explainroo entry and the modification time of its `src/env.js`.
  - Verified read-only against real code: the production checkout reports unsupported, the patched clone supported.
- **Stage runs** (`StageKeys`, `commands/stages.rs`):
  - Every stage run (guided and automatic) gets `EXPLAINROO_ENV_FILES=0` when supported.
  - A stored key goes only to a run whose cost assessment names its provider (ElevenLabs), loaded from the key store at launch and passed as `RunSpec.secret_env`, so it is redacted exactly from everything the run produces.
  - The run's console says which variable was passed and that `.env` files were off (names only).
- **Preflight** (paid voice, stage that may buy speech):
  - `isolationUnsupported`: Explainroo without the switch, or unknown.
  - `keyMissing`: no Studio key. Explainroo's own key files are never a fallback.
  - `providerNotInStudio`: Cartesia or an unknown provider.

  All of these come on top of the unchanged `paidVoiceBlocked` and `maySpend` (per-run confirmation). A key never lifts either.
- **Voices:** Provider keys › Voices lists the voices a stored key may use (the same free, isolated command as the check) and copies a ready `"voice": {...}` setting. Studio does not edit `video.json` itself; the owner pastes it in the Files editor, which backs the file up before saving.
- **Spend:** the project's spend line now also shows characters per provider from Explainroo's history (ElevenLabs bills per character).
- **Retries (corrected in 0.16.1):**
  - Unpatched, Explainroo's ElevenLabs connector makes up to **3 attempts** on a 429 or 5xx answer. It never re-sends after a timeout or a dropped connection.
  - The opt-in `EXPLAINROO_ELEVENLABS_RETRIES=0` (second commit of the Explainroo patch) sends each request once.
  - Studio sends it to every Explainroo process, and a paid ElevenLabs run is allowed only after `providers::probe_no_retry` proves it. That probe points Explainroo at a local 503 server inside Studio, with a dummy value instead of a key, and counts the requests (1 = supported).
  - Studio itself never retries a stage.
- **Switch coverage (0.16.1):** both switches go to every Explainroo process Studio starts (stages, doctor, history, `init` and catalogs, key checks, both probes). The one exception is the offline catalogue run behind "Explainroo also has its own key": no credential, read-only, a yes/no flag.
- **Runner fix (0.16.1):** after a process exits, output is read until the pipes end (cap 30 s). The short `drain_timeout` applies only while leftover processes hold them open; Windows, which cannot see leftovers, keeps a fixed 5 s window. Previously, final output could be lost on a busy machine.
