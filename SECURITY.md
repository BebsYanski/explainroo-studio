# Security

## Reporting a problem

This is a private repository. Report security problems privately to the maintainer (repository owner on GitHub), not in a public issue. Include the version (Settings > About), the operating system and the steps to reproduce.

## Security model (summary)

Explainroo Studio is a local desktop app. Details are in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), sections 9 and 10 and the addenda.

- **The webview has no direct system access.**
  - It gets only Tauri's core IPC (`capabilities/default.json`).
  - The Rust backend does all file, database and process work.
  - The backend validates every path: it must be inside a registered project, with no `..` and no symbolic-link escapes.
- **Content Security Policy** (since 0.14.0):
  - Scripts and styles come only from the app; no `unsafe-inline`, no `unsafe-eval`.
  - Network access is limited to Tauri IPC.
  - Images and media may also come from the loopback media server's exact address.
  - Plugins, frames, form posts and `<base>` are refused.
  - The window cannot navigate away from the app or open new windows.
- **Processes:** started only by the runner, from fixed templates with argument arrays; never through a shell or from user-typed commands.
- **Local media server:**
  - It listens on 127.0.0.1 only, on a random port.
  - It serves only files that Rust validated, under random 128-bit tokens.
  - It checks the Host header and answers GET/HEAD only.
  - Responses carry `nosniff` and a sandboxing policy.
- **Project data:**
  - Files are backed up before they are saved.
  - Saves never silently overwrite changes made outside Studio.
  - The asset browser is read-only.
  - Studio never deletes project assets.
- **Credentials** (provider integrations, Phase F) will be kept in the operating system's credential store. They will never be written to SQLite, logs, project files or git.

## Known limits

- The Content Security Policy is verified at runtime on Linux (WebKitGTK); Windows and macOS builds use the same policy, but the end-to-end tests do not run there yet.
- Builds are not code-signed yet.
