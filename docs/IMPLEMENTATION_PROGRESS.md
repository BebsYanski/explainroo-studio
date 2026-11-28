# Explainroo Studio: Implementation Progress (restore point)

Last updated: 2026-11-25, M3.2 built; UI partly verified. Paste this file plus `ARCHITECTURE.md` into a new Claude conversation to continue.

## Working agreement (summary of the master brief)
- Claude advises and writes code; the owner runs every command and reports real output. Never fabricate output or claim anything was compiled or tested.
- Small verified milestones; wait for results before proceeding. Do not touch the Explainroo repo (`~/Projects/AI-Video-Projects/explainroo`) or reorganize existing projects.
- Stack: Tauri 2, React, TypeScript, Vite, Tailwind, Rust, SQLite (rusqlite), Lucide. Free Claude plan: keep responses short.

## Current phase
Phase 1 (discovery) complete. Architecture APPROVED by the owner on 2026-11-17 with refinements. M2.1 to M2.3 DONE (scaffold, app shell, SQLite with migrations and settings). M3.1 DONE (scan roots, scan, import, list). M3.2 DONE (detail page, archive, rename, note, open folder; some UI checks pending, see M3.2 verification). Next: M4.1 (runner core).

## Environment (CONFIRMED 2026-11-17)
Ubuntu 26.04.1 LTS, Wayland. Node 22.23.3 and npm 10.9.9 via nvm (`/home/yan/.nvm/versions/node/v22.23.3/bin/`). ffmpeg 8.0.1 at `/usr/bin/ffmpeg`. Chrome `/usr/bin/google-chrome`. Rust/Cargo 1.99.1 installed. `webkit2gtk-4.1` dev package NOT installed (needed for Phase 2).

## Confirmed facts about Explainroo 0.5.0
See `ARCHITECTURE.md` section 1 (F1 to F19). Highlights: CLI is `node bin/explainroo.js <cmd> [project] [opts]`; all commands accept `--json`; `check` exits 1 on findings; voice/check/still/sheet/render all synthesize missing narration; `history --json` carries render hashes and verify results; `doctor --json` and `voice --estimate --json` shapes are known.

## Assumptions not yet verified
Meaning of exit codes 1 and 2 outside check; `--json` behaviour during runs; real SIGINT cleanup of Chrome/ffmpeg; a real render under a minimal environment; WebKitGTK MP4 playback; whether `lock.js` protects voice/render indirectly.
Resolved 2026-11-17: doctor works under `env -i` (F21); Chrome lookup order known (F20); SIGINT handler exists only after Chrome launches (F6).
Open: the exact `check --json` shape for findings vs errors (M5.2); real `render` under a minimal environment (M5.4).

## Decisions made (approved 2026-11-17)
D1 to D8 in `ARCHITECTURE.md` section 2, plus the owner decisions in section 15:
- Two status dimensions. Lifecycle: active/archived. Production: not started, running, completed (final render verified), failed, cancelled, review required. A failed run never marks the project as errored. "In progress" (a stage succeeded, no verified final render yet) was CONFIRMED by the owner on 2026-11-24.
- Backups, logs and run history in the app data directory. Rename = display name only. Paid voices blocked by default with explicit opt-in and visible cost. Default variants only. Studio repo at `~/Projects/AI-Video-Projects/explainroo-studio`, separate from Explainroo.
- Automatic mode: selected stages in dependency order; execution/verification failure halts the batch; `check` findings pause it and the owner explicitly chooses continue or stop (recorded); nothing is silently skipped (section 4.10).
- Exit codes (F22): 1 = any caught error (and failed publish), 2 = unknown command. `check` findings and errors both exit 1, so Studio classifies via `check --json` output (confirmed in M5.2).

## Milestones
Completed: M2.1 to M3.2 (M3.2 = detail page, archive, rename, note, open folder). Earlier: M2.1 to M3.1 (M3.1 = scan roots, scan, import, list; migration 2). Earlier: M2.1 to M2.3 (stock scaffold; app shell; SQLite, migrations and settings via rusqlite; first migration = settings table). Earlier: M2.1 (apt packages: libwebkit2gtk-4.1-dev 2.52.6 etc.; stock `tauri dev` window opened). Phase 1 discovery reading (docs, CLI help, pipeline.js, errors.js, JSON shapes, one real project layout).
Pending: M4.1 to M4.5, M5.1 to M5.5, Phases 6 to 8.

## Files created in the project
Stock Tauri 2 + React + TS scaffold at `~/Projects/AI-Video-Projects/explainroo-studio` (git initialised, no commits yet) plus `docs/` (only `ARCHITECTURE.md` and this file, intended for `docs/` in the Studio repo).

## Known bugs
None (no code).

## Outstanding technical risks
Spending on paid voices; orphan processes on cancel; GUI PATH under nvm; false success; version drift; external theme references; WebKitGTK codecs.

## Next step
1. Owner replaces `docs/` copies with these two files and makes the first commit.
2. M4.1: runner core, tested on harmless commands only. Claude proposes the exact scope first.

## M3.1 verification (2026-11-25)
`cargo check` and `npm run build` pass. Scan of `videos/`: 25 found, 76 folders visited, 0 symlinks, 0 depth-limited. Select all = candidates minus templates minus registered. Import, rescan (no duplicates), scan-root removal (projects kept) and rejection toast verified in the app. `user_version` = 2. `find -newermt/-newerct` over `videos/` found nothing modified today; Explainroo repo status clean.

## M3.2 verification (2026-11-28)
`cargo check` and `npm run build` pass. Detail page for rust-chapter-3 verified by screenshot (video.json summary, on-disk list). Registered projects (5) unmodified since 2026-11-26 (find -newermt/-newerct); other changes under videos/ were the owner's manual work in an unregistered project. Registered: jira-beginners-guide, rust-chapter-3, ocpp-network, ocpp-offline, and the copper-and-code `_template` (archive it to hide it).
Not yet verified in the app: Open folder, rename (folder must not be renamed), archive/restore, saving a note, paid-voice hint on other projects.
Owner works manually with Explainroo in parallel: see the ARCHITECTURE addendum (preflight process detection, status via history --json).
