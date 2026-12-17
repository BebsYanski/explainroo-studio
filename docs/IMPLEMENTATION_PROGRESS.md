# Explainroo Studio: Implementation Progress (restore point)

Last updated: 2026-12-15, application-wide CSP. Governing brief: `CLAUDE.md` (repo root). Design: `docs/ARCHITECTURE.md`. Plan: `docs/PRODUCT_ROADMAP.md`.

## Working agreement (since 2026-12-03)
- Claude Code is the primary implementation agent (CLAUDE.md section 1): it edits, builds, tests, packages and commits directly, and reports real results only. The owner reviews builds and makes product, security, cost and irreversible decisions.
- Never modify `~/Projects/AI-Video-Projects/explainroo` (production dependency). Never test against real episodes first; never run paid operations without explicit approval.
- Superseded: the earlier "owner runs every command, free plan, short answers" agreement.

## Current state
| Milestone | State | Evidence |
|---|---|---|
| M2.1 scaffold | Done | commit d6d2abd |
| M2.2 shell, routing, theme, toasts | Done | commit 47b0ca9 |
| M2.3 SQLite, migrations, settings | Done | commit d04eb8d; migration tests |
| M3.1 scan roots, scan, import, list | Done | commit 1482af0; scanner/import tests |
| M3.2 detail, rename, archive, note, open folder | Done (UI partly owner-verified) | commit 7dd4429; component tests |
| M3.3 engineering baseline | Done | this cycle, see below |
| M3.4 UI foundation + dashboard | Done | see below |
| M4.1 runner core | Done | see below |
| M4.2 environment and diagnostics | Done | see below |
| M4.3 stages, verification, cost gate | Done | see below |
| M4.4 console polish (save log, findings view) | Done (0.5.1) | save log, verification panel |
| M4.5 create project via init | Done (0.6.0) | see below |
| M5.1 Voice (+ spend from history) on a throwaway project | Done (0.7.0) | see below |
| M5.2 Check (findings review) | Done (0.8.0) | see below |
| M5.3 Contact sheet and stills | Done (0.9.0) | see below |
| M5.4 Render and Verify (Completed status) | Done (0.10.0) | see below |
| M5.5 Automatic mode | Done (0.11.0) | see below |
| D.1 File workspace (editor, backups, outside changes) | Done (0.12.0) | see below |
| D.2 Asset browser (read-only) | Done (0.13.0) | see below |
| Application-wide Content Security Policy | Done (0.14.0) | see below |
| F.1 Provider key vault (OS key store, isolation, redaction) | Done (0.15.0) | see below |
| F.2 ElevenLabs through Studio | Implemented (0.16.0); real test pending owner steps | see below |

## Takeover audit (2026-12-03)
**Implemented and working:** Tauri 2 + React 19 + TS + Vite 8 + Tailwind 4; Rust-owned SQLite (rusqlite, WAL, `user_version` migrations, schema v2); settings allowlist; read-only scanner (no symlinks, depth 8, caps, skip lists); import with canonical paths and `ON CONFLICT DO NOTHING`; detail page; display-name rename, archive flag, note; `missing` flag; native folder pickers in Rust (UI never supplies paths to register).
**Preserved decisions:** everything in ARCHITECTURE sections 2, 4, 5, 15 and the M3.1/M3.2 addenda.
**Broken / found:**
1. Launching from the VS Code (snap) terminal aborted the app: the snap injects `GSETTINGS_SCHEMA_DIR`, `GTK_PATH`, etc. Not an app bug; fixed for development with `scripts/dev.sh`.
2. No automated tests at all; no linter; no CI; template README; stale progress doc.
3. Scanner double-counted a symlinked `video.json` in "symlinks skipped" (found by a new test, fixed).
4. File-system-touching Tauri commands were synchronous, so they ran on the main thread (UI freeze risk on slow or unmounted drives). Made async.
5. Webview had `opener:default` permission it never used. Removed (least privilege); the npm opener package was unused and removed.
6. Rust code was not rustfmt-formatted.
**Deviations from the planned layout (accepted, documented):** flat Rust modules instead of `commands/` + `services/`; migrations inline in `db.rs`; setting key `explainroo_path` (plan said `explainroo_dir`); theme kept in localStorage (UI preference only). Restructure into `services/` when M4 adds the runner, not before.
**Real database:** the owner's `studio.db` (schema v2, 5 projects, 1 scan root) is user data. Automated tests use temporary databases only.

## M3.3 engineering baseline (2026-12-03)
- Rust: 30 unit tests (migrations incl. v1 to v2 upgrade and newer-schema refusal; settings allowlist; scanner skip/depth/symlink/malformed/template/overlap rules; import canonicalisation, symlink dedupe, rejection, folder never modified; rename/archive/note validation; missing flag; paid-voice classification).
- Frontend: Vitest + Testing Library + jsdom, 10 tests (empty state, archive filter, error toast, rejected import, bulk select excludes templates/registered, import call contents, rename flow, missing project, toast a11y). ESLint (typescript-eslint + react-hooks).
- `npm run check` = typecheck + lint + frontend tests + rustfmt + clippy `-D warnings` + Rust tests.
- GitHub Actions: `ci.yml` (frontend checks; Rust on Linux/Windows/macOS), `release.yml` (tag to draft release with installers and SHA256SUMS). Written, not yet run: no GitHub remote exists.
- App metadata: product name "Explainroo Studio", window 1280x800 (min 900x600). Identifier `com.yan.explainroostudio` kept on purpose: changing it would move the app data directory and orphan the existing `studio.db`.

## Environment (re-checked 2026-12-03)
Ubuntu 26.04, GNOME 50, Wayland. Node 22.23.3 via nvm (also a distro `/usr/bin/node` without npm). Rust 1.100.0. libwebkit2gtk-4.1-dev 2.52.6. ffmpeg/ffprobe `/usr/bin`. Chrome `/usr/bin/google-chrome`. No `gh` CLI, no `WebKitWebDriver`. Explainroo still 0.5.0 (`v0.5.0-1-g1916129`), working tree clean.

## Known limitations
- E2E runs on Linux only (tauri-driver has no macOS support; Windows needs Edge WebDriver, not set up).
- Runner cancellation on Windows is implemented (taskkill /T) but untested.
- The Content Security Policy (0.14.0) is runtime-verified on Linux only; Windows and macOS rely on the same policy and unit tests.
- Windows canonical paths carry the `\\?\` prefix; must be normalised (e.g. `dunce`) before Windows users register projects.
- Studio cannot see Explainroo commands started from a terminal (see ARCHITECTURE addendum M3.2).

## M3.4 UI foundation and dashboard (2026-12-03)
- Design system (`src/components/ui`), design tokens, dark default, collapsible sidebar persisted in SQLite, icon rail below 960 px, shortcuts Ctrl+B / Ctrl+K / Ctrl+,.
- Dashboard with real data only (`get_dashboard`); recently opened via `mark_project_opened`; read-only Explainroo detection; production explicitly "not tracked yet".
- Projects page: grid/list, search, lifecycle filter, loading/empty/error states with retry. Detail page: separate Lifecycle and Production rows, unsaved-note indicator. Scan folder removal now asks for confirmation.
- Tests: Rust 34 (new: dashboard counts and recents, Explainroo detection, preference validation). Frontend 44 in 10 files (new: UI primitives incl. dialog focus trap, app shell collapse/persistence/shortcuts, theme default and persistence, dashboard incl. "no fabricated production numbers", search, retry, format).
- Visual check: screens rendered in headless Chrome against fixture data (dark, light, empty, narrow 900 px, detail, settings).
- E2E suite written (`npm run test:e2e`, 8 scenarios + real-DB-untouched assertion). **Not yet run**: needs `sudo apt install webkitgtk-webdriver` (owner; Claude has no sudo). `tauri-driver` 2.x installed in `~/.cargo/bin`.
- GitHub: pushed to the private repo `BebsYanski/explainroo-studio`. CI results cannot be read from here (no `gh`/token).

## M4.1 process runner (2026-12-03)
- Restructure into `commands/` + `services/` (own commit, no behaviour change).
- Runner with process groups, live batched output, redaction, capped logs, SIGINT/SIGTERM/SIGKILL escalation, one active run per project, runs table (migration 3), interrupted sweep, stop-on-exit. Built-in harmless diagnostic tasks via `--studio-selftest`.
- Pre-migration database backup (`backups/studio-v<old>-<time>.db`).
- UI: runner diagnostics card with live console (copy, cancel, follow/jump to latest, elapsed time, exit code, summary), recent runs, sidebar active-run indicator.
- Tests: Rust 57 (runner 16: streams, failure, missing program, per-project lock, non-blocking start, live streaming, grandchild kill, escalation, double cancel, lingering grandchild, redaction, log cap, interrupted sweep, shutdown, listing; plus output, tasks, backup). Frontend 55 in 12 files. E2E 12/12 against the release binary (3 new runner scenarios, `/proc` check that no helper survives a cancel).
- E2E first ran this cycle (driver installed by the owner); fixed two test-client bugs (W3C element key, visible-text vs textContent).

## M4.2 environment and diagnostics (2026-12-03)
- Diagnostics page: Explainroo folder (choose, suggestion, typed path; version vs tested 0.5.0), Node/FFmpeg/ffprobe/Chrome/VS Code with versions, Detected vs Chosen, Confirm / Choose / Use detection, all Node copies with "Use this", platform remedies, `explainroo doctor --json`, copyable report. Dashboard shows dependency status; Settings links here; project page has Open in VS Code.
- On the owner's machine: Node v22.23.3 (nvm default, 5 copies found), FFmpeg/ffprobe 8.0.1, Chrome 156, VS Code; real doctor: all checks passed in 369 ms; Explainroo repo unchanged.
- Tests: Rust 69 (probe timeout/kill, version parsing, Node selection rules, doctor parsing incl. garbage and redaction, tool path validation, child PATH). Frontend 67 in 13 files. E2E 14/14 (new: folder detection, real tool detection with confirm/clear, unreadable doctor output = failure).
- E2E found a real usability bug: toasts covered the last button on a page; fixed with bottom padding.

## M4.3 stages, verification, cost gate, preflight (2026-12-05)
- Stage definitions as data (stages.json, pinned to 0.5.0), verification engine for all seven stages, cost gate, preflight with external-process detection, migration 4, verifier hook in the runner.
- Production card on the project page: stages in order, latest run, readiness (blockers with fix actions, warnings, confirmations, exact command). Estimate runs end to end; other stages are readiness-only. Settings: paid voices Blocked / Allowed with confirmation.
- Real-world check: real `voice --estimate --json` through the release app on a copy of rust-chapter-3: 284.5 s (4:45), verified; copy byte-identical; Explainroo repo unchanged. Upgrade rehearsal on a copy of the real DB (schema 3 to 4): 5 projects kept, v3 backup written, original untouched.
- Tests: Rust 100 (definitions validation, argv building, scene ids, all verification rules incl. check classification and render/history hash, cost gate, preflight rules, /proc scan with a live stand-in process, verifier hook, cancel skips verification, ffprobe on a generated video). Frontend 74 in 15 files. E2E 15/15 (new: Estimate end to end with Node confirmation and version acknowledgement).

## M4.4 console polish (2026-12-05)
- Save log via native dialog (finished runs only; never onto the log itself), verification panel (checks, findings by severity). CI fix for macOS/Windows (dead code outside Linux; /proc-only test helper). Rust 101, frontend 78.
- CI results on GitHub cannot be read from this environment (no gh/token); the owner reported macOS/Windows failures for 91f1890 by screenshot.

## M4.5 create project via init (2026-12-05)
- New project dialog (Projects page and Dashboard): title, location (scan folders, remembered folder, Choose…), folder name suggested from the title with a path preview, language, free Kokoro voice, theme, size, all listed by the installed Explainroo. Created with `explainroo init`, verified, registered and opened. Existing folders are refused; nothing is ever deleted.
- Real check: real init through the release app created `studio-proof-video` (title, midnight theme), registered it, and a real Estimate on it gave about 0:15; Explainroo repo unchanged.
- Tests: Rust 106 (catalog parsing, folder-name rules, existing-target refusal, choice validation, single-token args, init verification with a stand-in incl. failure and partial output). Frontend 83 in 17 files. E2E 16/16 (create + refuse the same folder again).

## M5.1 Voice, spend, production status (2026-12-05)
- Voice runnable (live output, per-scene verification, `--force` option with confirmation), spend line from `history --json`, production status derived from stage runs, dashboard production counts, console colours by content.
- Real checks on a scratch project made with init: Voice 43 s, verified; cancelled `--force` run left no process; Explainroo repo unchanged.
- CI: green on Linux, macOS and Windows since 3562930 (checked with gh; earlier failures were a shared Condvar in a test helper and two platform-only lint issues).
- Tests: Rust 108, frontend 88, E2E 17/17.

## M5.2 Check (2026-12-05)
- Check runnable (JSON mode note), Review required status, explicit continue decision for later stages recorded in the run log, View run for past runs, spend line no longer shifts the layout.
- Real outputs captured as fixtures (clean, overflow error, syntax-error crash) and classified correctly. Real Check through the app: overflow copy = Review required with the real finding at main @ 0.25s and the sheet decision prompt; clean copy = "No problems found in 3 scenes".
- Tests: Rust 110, frontend 89, E2E 18/18.

## M5.3 Contact sheet and Stills (2026-12-09)
- Both runnable; stills verified per scene; previews via validated data URLs (no new webview permissions); gallery with full-size view and "Open in image viewer".
- Real checks via the app on an init-made scratch project: Voice, Contact sheet and Stills succeeded; all images rendered. Explainroo repo unchanged.
- Tests: Rust 114 (incl. still naming, out/-only image resolution, symlink refusals), frontend 92, E2E 19/19.

## M5.4 Render, Verify, Completed (2026-12-09)
- Render and Verify runnable and verified against Explainroo's history hash; Completed status; embedded player via a loopback media server (S4: WebKitGTK cannot play from app schemes); video panel with details and Verify result.
- Real checks: final render 40 s verified, Verify ok, Completed; embedded playback works. Explainroo repo unchanged.
- CI: macOS jobs for 0.9.0 could not get a GitHub runner (GitHub capacity annotation); re-run queued.
- Tests: Rust 118 (incl. media server refusals and ranges, Completed rules, video path rules), frontend 95, E2E 20/20.

## M5.5 Automatic mode (2026-12-10)
- Batch engine, whole-batch preflight, recorded decisions, migration 5, Automatic run panel.
- Real checks on an init-made scratch project: six stages in 97 s, all succeeded; Render cancelled mid-run in 0.7 s with no leftover Chrome/ffmpeg (S3). Upgrade rehearsal on a copy of the owner's database (4 to 5): 7 projects kept.
- Tests: Rust 128, frontend 101, E2E 23/23.

## D.1 File workspace (2026-12-13)
- `services/files.rs` (listing, path safety, sha256 stamps, atomic save, backups, restore), migration 6 (`file_backups`), Files page with a lazy-loaded CodeMirror 6 editor.
- Real checks: upgrade rehearsal on a copy of the owner's database (5 to 6): 7 projects kept, pre-upgrade backup written, the original unchanged.
- Tests: Rust 135, frontend 108, E2E 25/25 (edit and save with backup; clean reload after an outside change; conflict blocks the save and "Load their version" recovers).

## D.2 Asset browser (2026-12-13)
- Shared walker and path checks extracted from the file workspace (`files::walk_tree`, `files::safe_path`); `services/assets.rs` (listing, signature, details), `assets/refs.rs` (reference analysis), `assets/thumbs.rs` (thumbnail cache), Assets page.
- Real checks: reference analysis run read-only over all 21 real projects with an `assets/` folder; every project byte-identical afterwards. It found a false "referenced" (a folder constant in presenter.js), fixed by following constants and treating folder strings in code as prefixes. Scratch project from `explainroo init`: empty assets folder handled.
- The development disk was full (100%) during this cycle; Studio's own debug build cache (49 GB, regenerable) was removed. Nothing else was deleted.
- Tests: Rust 149, frontend 121, E2E 28/28.

## Application-wide Content Security Policy (2026-12-15, 0.14.0)
- Owner-approved security change. The audit, the policy, its exceptions and the tests are in the ARCHITECTURE addendum.
- **Code:** policy in `tauri.conf.json`; `services/csp.rs` (adds the media server's exact origin at start-up, navigation allow-list); main window built in `lib.rs` with `on_navigation` and `on_new_window`; media server started eagerly; `src/lib/csp.ts` (style nonce for CodeMirror, violation recorder).
- **Tests:** Rust 157, frontend 123, E2E 31/31 on the release build.
  - The full normal-use session records no refusals.
  - Inline script, `eval`, `new Function`, string timers, unnonced styles, other origins (including another loopback port), plugins, frames, form posts, `<base>`, workers, and `fetch` to the network or the media server are all refused.
  - `window.open` and navigation away are refused.
- **First E2E run:** one failure, in the test's own matching. WebKit reports `style-src-elem` and `script-src-elem`; the test now accepts the specific directive names.

## F.1 Provider key vault (2026-12-15, 0.15.0)
- **Design:** PHASE_F_DESIGN revision 1 (owner requirements: environment isolation, lifecycle reliability, secret handling, no paid operations, catalogue compatibility, boundaries). Explainroo's `.env` loading was inspected read-only; the change that would also isolate stage runs from a project's own `.env` is a separate proposal (`proposals/EXPLAINROO_ENV_ONLY.md`), not applied.
- **Code:**
  - `services/credentials` (Secret, key store trait plus `keyring` 4, vault lifecycle);
  - `runner/child_env.rs` (credential scrub for every child);
  - `Redactor` (exact secrets in runs and probes);
  - `services/providers.rs` (catalogue, allow-listed free checks, isolated key check);
  - migration 7 (`credential_meta`, metadata only);
  - the Settings › Provider keys page;
  - key states in the Diagnostics report.
- **Tests:** Rust 182, frontend 131, E2E 34/34 on the release build. The whole E2E suite now runs in a private D-Bus session with a throwaway GNOME Keyring; the owner's keyring files were unchanged (modification times checked).
- **Real-store and isolation checks on this machine:**
  - a real-keyring round trip in a private session passes;
  - with no Secret Service (a bus that cannot start services), the store is reported unavailable and nothing is saved;
  - a plain private bus auto-starts GNOME Keyring through D-Bus activation, which is why the no-service test needs its own bus configuration.
- **No real provider was contacted.** Key checks in tests go to a fake Explainroo.
- **Not done this cycle:**
  - the upgrade rehearsal on a copy of the owner's database;
  - a separate AppImage launch smoke test.

  Both were blocked by the session's permission rules. Migration 7 only adds a table and is covered by the migration-chain tests; the E2E suite launched the same release binary.

## F.1 verification completed (2026-12-15)
- **Migration rehearsal** on a copy of the owner's real `studio.db` (with its WAL), through Studio's own `db::open` (`rehearse_migration_on_a_copy`, which refuses the real data folder):
  - schema 6 → 7, with a pre-upgrade backup `studio-v6-….db` written;
  - every table's row count identical (7 projects, 20 runs, 34 verifications, 1 scan root, 7 settings), and the projects unchanged;
  - integrity `ok`;
  - the original database and WAL checksums unchanged.
- **CI key store proof:** each test writes a marker only when it really ran, and the step fails without one. The job summary names the store per platform.

## F.2 ElevenLabs through Studio (2026-12-15, 0.16.0)
- **Explainroo change:**
  - separate clone `../explainroo-env-only`, branch `studio-env-only`, commit `5ebd7a4`, not merged;
  - patch in `docs/proposals/EXPLAINROO_ENV_ONLY.patch`;
  - Explainroo suite: 890 passed, 6 skipped, 4 failed (the same 4 fail on the unchanged code, for environment reasons); its 6 new tests pass.
- **Studio:**
  - isolation probe by behaviour;
  - the switch on every stage run;
  - the ElevenLabs key injected only into paid ElevenLabs runs;
  - preflight blockers (`isolationUnsupported`, `keyMissing`, `providerNotInStudio`);
  - the voice list;
  - characters in spend.
- **Tests:** Rust 188, frontend 134, E2E 35/35. The new E2E test covers:
  - a paid run blocked without a key;
  - the per-run confirmation required;
  - refusal by an Explainroo without the switch;
  - the run gets exactly `ELEVENLABS_API_KEY` with `.env` files off;
  - the key redacted from the run's output.

  The suite audit confirms every other run got no credential and every stage run had the switch.
- **Real isolation probe, read-only:** production checkout unsupported; patched clone supported.
- **Scratch project for the single real test:**
  - made with `explainroo init` at `../studio-scratch/elevenlabs-first-test`;
  - one scene, one sentence of 66 characters;
  - voice still Kokoro until the owner sets the ElevenLabs voice.
- **No provider call has been made.**

## F.2 conditions (2026-12-17, 0.16.1)
- **Explainroo patch** (clone `../explainroo-env-only`, branch `studio-env-only`, not merged): commits `5ebd7a4` (`.env` files off) and `3a5c340` (ElevenLabs sends each request once). The full diff is in `docs/proposals/EXPLAINROO_ENV_ONLY.patch`.
- **`.env` audit:**
  - every key or setting read goes through `findEnvSource` (also used by `findEnv` and `settingValue`), which returns nothing from files under the switch;
  - the only direct file reads (`oauth.js`) use the file that `findEnvSource` returned, which is none under the switch;
  - every write goes through `writeKeys` (also used by `saveKey`, `saveKeys`, `connect`, `doctor --fetch` and OAuth renewal), which refuses under the switch;
  - there is no dotenv loader.
- **Explainroo suite on a quiet machine:** baseline 894 tests, 884 passed, 4 failed, 6 skipped; patched 903, 893 passed, 4 failed, 6 skipped. The same 4 fail in both (an installed espeak-ng; three npm-packaging tests), with no new failure. All 9 new tests pass.
- **Studio:** both switches go to every Explainroo process (except the offline catalogue run); `probe_no_retry`; the `retriesUnsupported` blocker; the runner drain fix. Real-code probes (read-only, local stand-in only): the production checkout supports neither switch, the patched clone both.
- **Owner instructions for the one real test:** [F2_REAL_TEST.md](F2_REAL_TEST.md).

## Explainroo isolation patch merged (2026-12-17, owner-approved)
- **Before:** the production checkout was clean on `main` at `1916129`. Recovery point: local tag `studio-recovery-before-env-only`.
- **Merge:** a fast-forward to `099b6c3`, keeping the reviewed commits `5ebd7a4`, `3a5c340` and `099b6c3` exactly (7 files, nothing else). Working tree clean afterwards; nothing pushed; no `.env` file, credential or project touched (none exist in the checkout or settings folder; no project file changed).
- **Regression tests in production:** 216/216 (the patch's own tests plus keys, connect, services, voice providers, paid speech, connected CLI and Cartesia).
- **Studio 0.16.1 probes on production:** isolation supported = true, no-retry supported = true (both false before the merge).

## Next step
The owner runs the single real ElevenLabs test following [F2_REAL_TEST.md](F2_REAL_TEST.md); afterwards Studio's results are reported read-only. F.3, F.4 and Cartesia stay on hold.
