# Changelog

All notable changes to Explainroo Studio. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versions follow semantic versioning once releases start.

## [Unreleased]

### Added
- MIT license.
- Automated tests: 30 Rust unit tests (migrations, scanner, import, path safety, detail parsing) and 10 frontend component tests (Vitest + Testing Library).
- ESLint, `npm run check` (typecheck, lint, tests, rustfmt, clippy, cargo test).
- GitHub Actions: CI on Linux/Windows/macOS; tag-triggered draft releases with installers and checksums.
- `scripts/dev.sh`: launches dev/build with a clean GTK environment (fixes crashes from the VS Code snap terminal).
- Product roadmap, rewritten README, refreshed progress and architecture docs.

### Changed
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
