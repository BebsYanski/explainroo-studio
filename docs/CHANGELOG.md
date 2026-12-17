# Changelog

All notable changes to Explainroo Studio. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow semantic versioning once releases start.

## [Unreleased]

_Local build 0.16.1 (not a published release)._

### Security (0.16.1)
- **Both isolation switches on every Explainroo process Studio starts:** stages, doctor, history, project creation, catalogs and key checks all get `EXPLAINROO_ENV_FILES=0` and `EXPLAINROO_ELEVENLABS_RETRIES=0`. An Explainroo that doesn't know them ignores them.
  - The one exception is the offline catalogue run behind "Explainroo also has its own key". It receives no credential and only reports yes or no.
- **A paid ElevenLabs run now also needs proof that each request is sent once.** Studio checks against its own local stand-in server; nothing reaches ElevenLabs. Otherwise preflight blocks the run (`retriesUnsupported`).

### Fixed (0.16.1)
- **Lost output at the end of a run.** A run's last output lines could be lost when the computer was busy: Studio stopped reading 1 second after the process ended, even while it was still reading normally.
  - It now keeps reading until the output ends, capped at 30 seconds.
  - The short limit applies only when leftover processes hold the output open.
  - Windows can't see leftover processes, so it keeps a fixed 5-second window.
  - Found by an intermittently failing redaction test; present since the process runner was built (M4.1).

_0.16.0:_

### Added (0.16.0)
- **ElevenLabs voices through Studio (Phase F.2).**
  - A project whose voice is ElevenLabs can make its narration from Studio with the key saved in Settings › Provider keys.
  - Only when you have allowed paid voices and confirmed that run, as before.
  - Only when Explainroo can be kept from reading its own key files.
- **Provider keys › Voices** lists the voices your ElevenLabs key may use (free) and copies the setting to paste into a project's `video.json`.
- The project's spend line shows the characters bought per provider.

### Security (0.16.0)
- **Stage runs are isolated from `.env` key files.** When the installed Explainroo supports `EXPLAINROO_ENV_FILES=0`, every stage run Studio starts uses it, so no project, source-checkout or settings `.env` file can supply a key.
- **A stored key goes only to the run that needs it,** and is removed exactly from its console, log and records.
- **Paid voices are refused in Studio when:**
  - Explainroo lacks the switch;
  - there is no Studio key;
  - the voice is from a provider Studio does not handle yet (Cartesia).

  Terminal runs are unaffected.
- **Behaviour change:** with an Explainroo that supports the switch, runs started in Studio no longer read settings from Explainroo's settings file (such as `EXPLAINROO_ESPEAK`). English with Kokoro needs none.

### Added (0.15.0)
- **Settings › Provider keys** (Phase F.1):
  - Add an ElevenLabs or Cartesia API key. Studio checks it for free (it lists the voices the key can use) and keeps it only if the check passes, in your operating system's key store: Secret Service / GNOME Keyring or KWallet on Linux, Credential Manager on Windows, Keychain on macOS.
  - Replace a key (the old one stays until the new one passes), check it again, or remove it (asks first).
  - If the provider can't be reached, you can choose to save the key marked as not checked.
- The page shows each service's cost and what data leaves your computer, and whether Explainroo also has its own key. Studio never reads or changes Explainroo's key files.
- Other services (OpenRouter, Blotato, YouTube, Buffer) are listed with the `explainroo connect` command to use in a terminal.
- The Diagnostics report lists which keys are saved (names and states only).

### Security (0.15.0)
- **No plaintext keys.** A key is never written to Studio's database, logs, project files or settings. Without a secure key store, Studio refuses to keep keys.
- **No unrelated credentials reach Explainroo.**
  - Every process Studio starts no longer inherits credentials from Studio's own environment (`*_API_KEY`, `*_TOKEN`, Explainroo's credential variables, and the `EXPLAINROO_*_URL` address overrides).
  - A key check passes exactly one key, and uses empty Studio-owned settings and working folders, so no `.env` file is consulted.
  - This is a behaviour change: a key exported in the shell that launched Studio no longer reaches Studio's runs. Explainroo's own key file works as before.
- **Exact-value redaction.** A run's own secrets are removed from everything it produces (console, saved log, run records, summaries, error messages) before anything is shown or stored. Long lines are never split inside a secret.
- **Saving a key cannot spend money.** Only verified free checks use it; no stage receives a stored key; the paid-voice block and per-run confirmation are unchanged.

### Security (0.14.0)
- **Application-wide Content Security Policy:**
  - The app's window loads scripts and styles only from the app itself, with no `unsafe-inline` and no `unsafe-eval`.
  - It talks to the backend only through Tauri IPC and loads media only from Studio's own local media server (its exact address, not any local port).
  - Plugins, frames, form posts and `<base>` are refused. The previous build had no policy at all.
  - CodeMirror's style sheet is allowed through a per-load nonce instead of `unsafe-inline`.
- The window can no longer navigate away from the app (links, `location` changes) or open new windows; such attempts are refused and logged. External files and pages are still opened by Studio through the system's opener.
- Refusals are recorded for diagnostics (`window.__STUDIO_CSP_VIOLATIONS__`, logged to the console); the end-to-end tests require that normal use causes none.
- Added `SECURITY.md` (reporting and the security model in brief).

### Changed (0.14.0)
- The local media server now starts when Studio starts, instead of on the first preview, so the policy can name its address.

### Added (0.13.0)
- **Assets** page for each project (the **Assets** button on the project page): every file in `assets/` as a grid with thumbnails, size and format, image dimensions, and audio/video duration.
- Click an asset for a full preview (image, audio player, video player), its details (format, dimensions, duration, codecs, modified time), where it is used (`scenes.js:12`, linking to the Files page), **Open** in its default app and **Show in folder**.
- Each asset shows what Studio can establish: **Referenced**, **Missing** (named in the project but not on disk; listed at the top), **Can't tell** (a path built while rendering could name it), or **No reference found**.
- Filter by type, status and folder, search, and sort by name, size, date, type or status. Large libraries load in pages, and thumbnails only when they scroll into view.
- Changes made outside Studio (new, changed or removed files, edited `scenes.js`) appear by themselves within a few seconds.

### Fixed (0.13.0)
- Starting a stage right after another one finished could be refused with "Explainroo is already working on this project outside Studio", because the earlier run's process was still exiting. A short read-only Explainroo command that Studio itself runs (such as reading the project's history for spend) could cause the same refusal. Studio now treats every process it started, and the process groups of its recently finished runs, as its own. (Found by the end-to-end tests; it could also halt an automatic run.)

### Security (0.13.0)
- The asset browser is read-only: it never changes, renames, moves or deletes project files and never rewrites references. Thumbnails are cached in Studio's own data folder (`cache/thumbnails`, pruned above 200 MB). Symbolic links are listed but not followed.

_Local build 0.12.0:_

### Added (0.12.0)
- **Files** page for each project (the **Files** button on the project page). It lists the project's text files (`script.md`, `scenes.js`, `video.json`, `post.json` first) and opens them in an editor with syntax highlighting for Markdown, JavaScript and JSON.
- Save with the button or Ctrl+S. Studio backs up the previous version before every save, and the **Backups** list restores any of them (the version being replaced is backed up too).
- Studio notices changes made outside it (VS Code, Explainroo, git). A file with no unsaved edits reloads by itself. If you have unsaved edits, Studio refuses to save over the outside change: load their version, or overwrite after confirming (their version is backed up first).
- Invalid JSON is never saved. Line endings (CRLF or LF) are kept. Unsaved edits survive moving to another page in the same session.

### Changed (0.12.0)
- Database upgraded to schema 6 (a record of file backups); a backup of the database is written first.

_Local build 0.11.0:_

### Added (0.11.0)
- **Automatic run**: tick stages and Studio runs them in order. It stops if a stage fails (retry or end, never skip) and pauses on Check findings (run Check again, continue, or stop; the choice is recorded). Readiness and cost are checked for the whole run first and again before every stage.

### Changed (0.11.0)
- Database upgraded to schema 5; a backup is written first.

_Local build 0.10.0:_

### Added (0.10.0)
- **Render and Verify run from Studio.** A final render counts only when Explainroo's own history has it with the same file hash; Verify must pass for that exact file.
- **Completed** status: shown once the latest final render has been verified.
- **Video** panel on the Render stage: embedded player (final or draft), duration, resolution, codecs, size, and the Verify result; "Open in video player".

### Security (0.10.0)
- The embedded player is fed by a small media server inside Studio that listens only on 127.0.0.1, serves only the validated video files under a random token, and refuses other hosts, paths and methods. (WebKitGTK cannot play videos from the app's own URL schemes.)

_Local build 0.9.0:_

### Added (0.9.0)
- **Contact sheet and Stills run from Studio**, verified (one still per scene), with an **Images** gallery on each stage: thumbnails, a full-size view and "Open in image viewer".

### Security (0.9.0)
- Image previews read only PNG/JPEG files inside the project's own `out/` folder (no links out of it, size-limited); the window still has no file-system access of its own.

_Local build 0.8.0:_

### Added (0.8.0)
- **Check runs from Studio.** Errors it finds put the project in **Review required** and are listed by scene and time; a crash is shown as a failure, not as findings.
- While the latest Check needs review, later stages ask you to confirm that you want to continue, and the run's log records that choice.
- **View run** on each stage shows that stage's latest console, verification and findings.

### Fixed (0.8.0)
- The stage list no longer jumps when the spend line loads (could cause a click on the wrong row).

_Local build 0.7.0:_

### Added (0.7.0)
- **Voice runs from Studio** with live progress, a per-scene check of the narration files, and the option to make every scene again (asks first).
- **Recorded spend** on each project page, read from Explainroo's history (never estimated).
- **Production status is real**: In progress, Running, Failed, Cancelled or Review required, from Studio's stage runs; the dashboard counts projects per status.

### Changed (0.7.0)
- The run console colours lines by meaning: Explainroo's normal progress (written to stderr) no longer looks like a warning.

### Fixed
- CI on macOS (test helper shared one condition variable between two locks) and Windows (lint); all platforms green.

_Local build 0.6.0:_

### Added (0.6.0)
- **New project**: create a project with Explainroo in a new folder (title, location, folder name, language, free voice, theme, size, all offered by your installed Explainroo), then Studio registers and opens it. Existing folders are refused, so nothing is overwritten.
- "Add project" is now "Add existing…" next to **New project** on the Projects page and Dashboard.

_Local build 0.5.1:_

### Added (0.5.1)
- Run console: **Save log…** (native save dialog; available once a run has finished) and a verification panel showing how Studio checked the result, plus findings sorted by severity with scene and time.

### Fixed (0.5.1)
- CI on macOS and Windows: code used only by the Linux process scanner failed the strict lint there; a test helper read /proc, which macOS lacks.

_Local build 0.5.0:_

### Added (0.5.0)
- **Production stages** on each project page: Estimate, Voice, Check, Contact sheet, Stills, Render and Verify in order, with each stage's latest run and a readiness check that lists what blocks it (with a button or link to fix it), warnings, what you must confirm, and the exact command.
- **Estimate runs from Studio**: free, writes nothing, and the result is verified ("About 4:45 long").
- **Paid voices** setting: blocked by default; when allowed, every run that could buy speech asks first.
- Studio refuses to run while Explainroo is already working on the same project from a terminal (Linux).
- Results of stage runs are verified, never taken from the exit code alone.

### Changed (0.5.0)
- Database upgraded to schema 4 (verification results); a backup is written first.

_Local build 0.4.0:_

### Added (0.4.0)
- **Diagnostics page**: finds Explainroo, Node.js (all copies, nvm default preferred), FFmpeg, ffprobe, Chrome/Chromium and VS Code, with versions; confirm a detected tool, choose your own, or go back to detection; how-to-fix guidance per platform; runs Explainroo's own `doctor` (read-only) and shows every check; copyable report.
- Explainroo folder suggestion ("Use this folder") and a warning when the Explainroo version differs from the tested 0.5.0.
- Dashboard shows dependency status; project page has **Open in VS Code**.

### Fixed (0.4.0)
- Notifications could cover the last button on a page.

_Local build 0.3.0:_

### Added (0.3.0)
- **Process runner**: live output from running processes, Cancel (interrupt, then terminate, then kill, including child processes), one active run per project, run history with exit codes and durations, log files with secrets redacted.
- Runner diagnostics on each project page: four harmless built-in tasks to try live output, cancelling, escalation and failures. They do not run Explainroo or touch project files.
- Sidebar shows when a run is active, from any page.
- Database backup before any schema upgrade (`backups/` next to `studio.db`).
- E2E tests now run against the real app (12 scenarios).

### Changed (0.3.0)
- Runs still marked running after an unexpected exit are shown as Interrupted on the next start; active runs are stopped when Studio closes.

_Local build 0.2.0:_

### Added
- **Dashboard** (new start page) with real data from SQLite: project counts (total, active, archived, needing attention, templates), recently opened and recently added projects, scan folders, Explainroo detection with version. Production is shown as not tracked rather than invented.
- **Design system**: tokens for dark (default) and light themes; buttons, inputs, cards, badges, status dots, dialogs with focus trap, tabs, segmented controls, skeletons, empty and error states, toasts.
- **Collapsible sidebar** remembered between sessions; compact icon rail in narrow windows. Shortcuts: Ctrl+B (sidebar), Ctrl+K (search projects), Ctrl+, (settings).
- Projects page: grid and list views, search, Active/Archived/All filter, loading skeletons, retry on errors.
- Confirmation before removing a scan folder.
- End-to-end test suite (`npm run test:e2e`) against the real app, isolated from your data.
- MIT license.
- Automated tests: 30 Rust unit tests (migrations, scanner, import, path safety, detail parsing) and 10 frontend component tests (Vitest + Testing Library).
- ESLint, `npm run check` (typecheck, lint, tests, rustfmt, clippy, cargo test).
- GitHub Actions: CI on Linux/Windows/macOS; tag-triggered draft releases with installers and checksums.
- `scripts/dev.sh`: launches dev/build with a clean GTK environment (fixes crashes from the VS Code snap terminal).
- Product roadmap, rewritten README, refreshed progress and architecture docs.

### Changed
- Lifecycle (Active/Archived badge) and production status (dot) are now visually distinct everywhere.
- Theme and sidebar preferences are stored in Studio's database.
- File-system-touching backend commands run off the UI thread (async).
- Window opens at 1280x800 with a 900x600 minimum; product name "Explainroo Studio".

### Fixed
- Scanner counted a symlinked `video.json` twice in "symlinks skipped".

### Security
- Webview capability reduced to `core:default` (unused opener permission and npm package removed).
- `.gitignore` excludes databases, environment files, keys and media.

## 0.1.0-dev (2026-11-17 to 2026-11-28, pre-takeover)
- M2.1 Tauri 2 + React + TypeScript scaffold. M2.2 app shell, routing, theme, toasts. M2.3 SQLite with migrations and settings.
- M3.1 scan folders, read-only scan, import, project list. M3.2 project detail, display rename, archive, note, open folder.
