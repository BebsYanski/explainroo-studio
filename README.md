# Explainroo Studio

A local-first desktop workspace for producing educational videos with [Explainroo](../explainroo). Studio registers your existing Explainroo projects where they are (nothing is copied or moved), shows their state, and, as development continues, runs and monitors production stages safely.

> **Status: early development (pre-release).** Project registration and management work today, the process runner is in place, and Every Explainroo stage runs end to end with verification, up to a verified final render. Automatic mode runs the stages you choose one after another. See [docs/PRODUCT_ROADMAP.md](docs/PRODUCT_ROADMAP.md).

## What works now
- Dashboard with your real project counts, recently opened projects, Explainroo and dependency status.
- Diagnostics: finds Explainroo, Node.js, FFmpeg, ffprobe, Chrome and VS Code, explains how to fix what is missing, and runs Explainroo's own `doctor` check (read-only).
- Add scan folders and find projects (folders containing `video.json`). Scanning is read-only and never follows symbolic links.
- Create a new project with Explainroo (new folders only), import found projects, or add a single project folder. Duplicates are prevented by canonical path.
- Project list with archived/missing/template flags; detail page with a `video.json` summary, paid-voice hint, on-disk check, display-name rename (the folder is never renamed), archive, Studio-only note, open folder.
- Production stages on each project page with readiness checks; **Every stage** (Estimate, Voice, Check, Contact sheet, Stills, Render, Verify) runs with verified results; image previews and an embedded video player; a project is **Completed** once its final render is verified; spend is read from Explainroo's history. Paid voices are blocked by default.
- **Files** page per project: edit `script.md`, `scenes.js`, `video.json` and other text files with syntax highlighting. Every save backs up the previous version first (restorable from **Backups**); changes made in another editor are detected and never silently overwritten; invalid JSON is not saved.
- **Assets** page per project (read-only): thumbnails and previews of images, audio and video with their size, format, dimensions and duration; which files the project uses, which are missing, and which nothing names; filters, sorting, open in the default app.
- Runner diagnostics on each project page: harmless built-in tasks with live output, Cancel and run history.
- Dark (default), light or system theme; collapsible sidebar; keyboard shortcuts (Ctrl+B, Ctrl+K, Ctrl+,). Settings stored in a local SQLite database.

Studio writes into a project folder only when you save a file on the Files page (after backing up the previous version to `backups/files/` in its own data folder; asset thumbnails are cached in `cache/thumbnails/` there too) or when Explainroo itself runs a stage. Before upgrading its own database to a new version, Studio saves a backup copy in `backups/` next to `studio.db`.

## Install (Linux, local build)
Build output is in `src-tauri/target/release/bundle/`:
- **Debian/Ubuntu:** `sudo apt install ./src-tauri/target/release/bundle/deb/Explainroo\ Studio_0.16.1_amd64.deb`, then start "Explainroo Studio" from the app menu.
- **AppImage:** `chmod +x Explainroo\ Studio_0.16.1_amd64.AppImage && ./Explainroo\ Studio_0.16.1_amd64.AppImage`
  If it reports "Cannot mount AppImage" (no FUSE 2: `sudo apt install libfuse2t64`), run it with `APPIMAGE_EXTRACT_AND_RUN=1` in front.

Uninstall the .deb with `sudo apt remove explainroo-studio`. Your data stays in `~/.local/share/com.yan.explainroostudio/` (`studio.db`) until you delete it.

Windows and macOS installers will come from the GitHub release workflow; they are not available yet.

## Develop
Requirements: Node.js >= 20 (nvm is fine), Rust stable, and the [Tauri 2 Linux prerequisites](https://tauri.app/start/prerequisites/) (`libwebkit2gtk-4.1-dev` etc.).

```bash
npm install
npm run app:dev      # run the app with hot reload (safe inside the VS Code snap terminal)
npm run check        # typecheck, lint, frontend tests, rustfmt, clippy, Rust tests
npm run test:e2e     # drive the release build through tauri-driver (needs webkitgtk-webdriver)
npm run app:build    # release bundles (.deb, .AppImage, ...)
```

Use `scripts/dev.sh` (via `app:dev`) rather than `npm run tauri dev` when your terminal is inside the VS Code snap: the snap injects GTK variables that crash WebKitGTK.

## Documentation
- [CLAUDE.md](CLAUDE.md): master brief and engineering standards
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): design, decisions and verified Explainroo facts
- [docs/IMPLEMENTATION_PROGRESS.md](docs/IMPLEMENTATION_PROGRESS.md): current state and audit
- [docs/PRODUCT_ROADMAP.md](docs/PRODUCT_ROADMAP.md): plan and proposals
- [docs/CHANGELOG.md](docs/CHANGELOG.md)

## License
MIT, see [LICENSE](LICENSE).
