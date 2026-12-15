# Explainroo Studio: Product Roadmap

Last updated: 2026-12-03 (takeover). Order follows real dependencies. Each milestone ends with tests passing, docs updated, a commit, and a build the owner can run.

Legend: **Done** · **Next** · Planned · Proposed (needs owner decision) · Idea (recorded only)

## Phase A: Foundation and projects
| ID | Milestone | State |
|---|---|---|
| M2.1–M2.3 | Scaffold, shell, SQLite + migrations + settings | **Done** |
| M3.1 | Scan roots, read-only scan, import, list | **Done** |
| M3.2 | Detail, display rename, archive, note, open folder | **Done** |
| M3.3 | Engineering baseline: tests, lint, CI, dev launcher, least-privilege capabilities | **Done** |
| M3.4 | UI foundation and dashboard | **Done** |

**M3.4 acceptance criteria** (all met; recently opened uses `last_opened_at`; production counts deliberately absent until M5)
- Small design system in `src/components/ui/`: Button, IconButton, Input, Card, Badge, Dialog (focus-trapped, Esc), ConfirmDialog, EmptyState, Skeleton, Tabs, Tooltip. Existing pages migrated; no duplicated class strings.
- Collapsible sidebar (state persisted through the settings table), dark theme as default, light/system optional.
- Dashboard as the start page, with real counts only: total/active/archived/missing/template projects, recent projects (by `last_opened_at`, set when a detail page opens), quick actions (add project, scan). Production counts are shown as "not tracked yet" until M5, never invented.
- Project list as cards or table (toggle), search and filter.
- Loading skeletons, error states with a retry button, keyboard shortcuts (`Ctrl+K` search, `Ctrl+,` settings, `Ctrl+B` sidebar).
- Component tests for each UI primitive and the dashboard.

## Phase B: Explainroo integration (critical path)
| ID | Milestone | State |
|---|---|---|
| M4.1 | **Done.** Runner core: argv-only spawn, own process group, streamed stdout/stderr via Channel, per-run log file with cap, SIGINT→SIGTERM→SIGKILL cancel, per-project mutex, `runs` table + startup `interrupted` sweep. Tested only on harmless commands (`sleep`, `echo`, a child that spawns grandchildren). Includes the planned `commands/`+`services/` restructure. | **Done** |
| M4.2 | **Done.** Environment locator (Explainroo dir, nvm node scan, ffmpeg/ffprobe, Chrome), `doctor --json`, version pin check, Diagnostics page with remediation text. Windows path normalisation (`dunce`). | **Done** |
| M4.3 | **Done.** Stage definitions as data, verification engine, cost gate (fixtures copied from real output). External-process detection before runs (owner works in the terminal in parallel). | **Done** (Estimate runnable end to end) |
| M4.4 | **Done (0.5.1).** Execution console UI: live log, stream tags, copy/save, exit code, duration, cancel state. | **Done** |
| M4.5 | **Done (0.6.0).** Create project via `explainroo init` (new folders only). | **Done** |

## Phase C: Production workspace (throwaway test project first, never an episode)
**M5.1 Estimate + Voice (done, 0.7.0)** · **M5.2 Check (done, 0.8.0)** · **M5.3 Sheet + Stills (done, 0.9.0)** · **M5.4 Render + Verify (done, 0.10.0; S4 resolved with a loopback media server)** · **M5.5 Automatic mode (done, 0.11.0; S3 resolved)** (section 4.10). Production status on dashboard and cards becomes real here, reconciled with `history --json` so manual renders count.

## Phase D: Files and assets
**D.1 File workspace (done, 0.12.0):** file list and editor with backup-before-save, restore, external-modification detection, atomic write, JSON validation; CodeMirror 6 lazy-loaded (see ARCHITECTURE, D.1 addendum). **D.2 Asset browser (done, 0.13.0):** read-only grid with thumbnails (cached in Studio's folder), image/audio/video previews, metadata, filters and sorting, reference states (referenced, missing, can't tell, no reference found), outside-change refresh, open and show in folder. Still open: duplicate project (ARCHITECTURE section 5).

**Proposed next (owner decision):**
- ~~*Set a Content Security Policy*~~ **Done (0.14.0, owner-approved 2026-12-15):** application-wide policy with no `unsafe-inline`/`unsafe-eval` and the media server's exact origin, navigation and new-window refusal, E2E-verified (ARCHITECTURE, CSP addendum).
- *Asset usage per scene* (useful, medium): show which scene uses each asset by mapping reference lines to the scene functions in scenes.js.
- *Font preview* (nice to have, small): render a sample line with the font file.

## Phase E: Video review
Embedded player and metadata are done (M5.4, loopback media server). Remaining: production history view per project, review notes.

## Phase F: Providers and credentials
**F.1 key vault: done (0.15.0). F.2 ElevenLabs through Studio: implemented and verified with fakes (0.16.0).** Its single real test narration waits for the owner to review and merge the Explainroo isolation change and to save their key. Cartesia, F.3 and F.4 need explicit approval. Optional: the Explainroo env-only switch ([proposals/EXPLAINROO_ENV_ONLY.md](proposals/EXPLAINROO_ENV_ONLY.md)), which needs separate authorization. **Design (approved 2026-12-15): [PHASE_F_DESIGN.md](PHASE_F_DESIGN.md).** Its main finding: Explainroo already calls the providers, with buying rules and a cost history. Studio adds an OS-keychain vault, a catalogue from `explainroo services --json`, per-run key injection and usage reporting. Recommended first: ElevenLabs voice. The bullets below are the original outline, refined by the proposal.
- Provider abstraction in Rust: capability-typed traits per category (voice, LLM, image), error normalisation, timeouts, rate limits, usage records.
- Credentials in the OS keychain (`keyring` crate: Secret Service / Windows Credential Manager / macOS Keychain); never in SQLite, logs or projects; the frontend only sees "configured / not configured".
- First adapter chosen by workflow value (see proposals). All paid calls behind explicit consent and reliable price data only.

## Phase G: Extensions
Declarative manifest (metadata, version range, capabilities, permissions, config schema), installed per user, disabled until explicitly trusted. No arbitrary executable code in v1.

## Phase H: Polish
- **Kept (owner request, 2026-12-15):** automated UI tests on Windows (WebView2 through Edge WebDriver) and macOS (tauri-driver has no macOS support, so another approach is needed).
- **Kept (owner request, 2026-12-15):** a development-mode security review. `tauri dev` serves the page from Vite without the CSP, and the dev-server origin is allowed for navigation; decide whether dev runs should get a dev CSP.
Accessibility pass, onboarding (first-run: locate Explainroo, add scan folder), performance. (Content Security Policy done in 0.14.0.) Possible later hardening: E2E for WebView2 on Windows, so the policy is also verified at runtime there.

## Phase I: Delivery
Linux `.deb` + AppImage (built locally now), Windows NSIS/MSI and macOS DMG via `release.yml`, installation guides per OS, signing/notarisation investigation, GitHub releases with checksums.

---

## Proposals and ideas

| Item | User problem | Benefit | Complexity | Risks | Priority |
|---|---|---|---|---|---|
| **E2E UI tests** with `tauri-driver` + `webkitgtk-webdriver` | UI regressions only caught by hand | Real click-through tests; enables safe CSP tightening | Medium | Owner installs the driver package | High, **Done: 12 scenarios, passing** |
| **Spend panel** from `history --json` (`spend.usd`, unknown prices) | Paid voice cost is invisible until after a run | Transparent costs, no invented prices | Low | None | **Done (M5.1)** as a spend line on the project page; dashboard total later |
| **Scan-root watcher** (notify new projects) | Owner creates projects in the terminal | New projects appear as candidates without a manual rescan | Medium | File watcher limits on large trees | Medium, Idea |
| **"Open in VS Code"** with detected `code` binary | Context switch to editor | One click from project | Low | Snap env leakage (see dev.sh) | **Done (M4.2)** |
| **Per-project activity timeline** (runs, renames, archive) | "What happened to this project?" | Audit trail | Low | DB growth (small) | Medium, Idea |
| **Script readability metrics** (words/min, scene lengths from `voice --estimate`) | Pacing problems found late | Early feedback, free | Low | Estimate is ~2% off; show as estimate | Medium, Idea |
| LLM-assisted script review (provider adapter) | Writing quality | Faster iteration | High | Cost, privacy; needs Phase F | Low, Idea |

**M4.1 acceptance criteria (owner, 2026-12-03)**
- Live stdout/stderr streamed to the UI; the window stays responsive during execution.
- Cancellation through process groups (SIGINT, then SIGTERM, then SIGKILL), including grandchildren.
- At most one active run per project, enforced in Rust.
- Tested exclusively with harmless commands (echo, sleep, a script that spawns children). No Explainroo commands.
- Runs recorded in a `runs` table via a new migration; unfinished runs become `interrupted` on startup.

## Owner decisions (2026-12-03)
1. License: **MIT** (LICENSE added).
2. GitHub: private repository `git@github.com:BebsYanski/explainroo-studio.git`. Visibility must not change without explicit owner approval.
3. Automated UI testing approved. On Ubuntu 26.04 the package is `webkitgtk-webdriver` (the old name `webkit2gtk-driver` is gone); the owner runs `sudo apt install webkitgtk-webdriver` (Claude has no sudo).
4. Order: M3.4 before M4.1.
