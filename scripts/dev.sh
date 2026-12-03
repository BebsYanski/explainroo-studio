#!/usr/bin/env bash
# Launch Tauri dev/build with a clean GTK environment.
#
# Why: a terminal inside the VS Code *snap* injects GSETTINGS_SCHEMA_DIR, GTK_PATH, GIO_MODULE_DIR,
# LOCPATH, etc. that point into the snap. WebKitGTK then reads stale GSettings schemas and aborts
# ("Settings schema 'org.gnome.settings-daemon.plugins.xsettings' does not contain a key named
# 'antialiasing'") or loads the snap's libpthread. Installed builds are not affected.
#
# Usage: scripts/dev.sh          -> npm run tauri dev
#        scripts/dev.sh build    -> npm run tauri build (extra args are passed through)
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ -n "${SNAP:-}" || -n "${GTK_PATH:-}" || "${GSETTINGS_SCHEMA_DIR:-}" == */snap/* ]]; then
  for v in GSETTINGS_SCHEMA_DIR GTK_PATH GTK_EXE_PREFIX GTK_IM_MODULE_FILE GIO_MODULE_DIR \
           GDK_PIXBUF_MODULE_FILE GDK_PIXBUF_MODULEDIR LOCPATH GIO_LAUNCHED_DESKTOP_FILE \
           GIO_LAUNCHED_DESKTOP_FILE_PID; do
    unset "$v"
  done
  # VS Code keeps the pre-snap values in *_VSCODE_SNAP_ORIG.
  for v in XDG_DATA_DIRS XDG_CONFIG_DIRS GDK_BACKEND; do
    orig="${v}_VSCODE_SNAP_ORIG"
    if [[ -n "${!orig+x}" ]]; then
      if [[ -n "${!orig}" ]]; then export "$v=${!orig}"; else unset "$v"; fi
    fi
  done
  while IFS= read -r v; do unset "$v"; done < <(env | sed -n 's/^\(SNAP[A-Z_]*\)=.*/\1/p')
fi

# A GUI-launched shell may not have nvm's node/npm on PATH (a distro node without npm can exist).
if ! command -v npm >/dev/null 2>&1 && [[ -d "$HOME/.nvm/versions/node" ]]; then
  want="$(cat "$HOME/.nvm/alias/default" 2>/dev/null || true)"
  pick="$(ls -1 "$HOME/.nvm/versions/node" | grep -E "^v?${want#v}" | sort -V | tail -1 || true)"
  [[ -z "$pick" ]] && pick="$(ls -1 "$HOME/.nvm/versions/node" | sort -V | tail -1)"
  export PATH="$HOME/.nvm/versions/node/$pick/bin:$PATH"
fi
command -v npm >/dev/null 2>&1 || { echo "npm not found: install Node.js >= 20 (nvm recommended)" >&2; exit 1; }
[[ -d "$HOME/.cargo/bin" ]] && export PATH="$HOME/.cargo/bin:$PATH"

if [[ "${1:-}" == "build" ]]; then
  shift
  exec npm run tauri build -- "$@"
fi
exec npm run tauri dev -- "$@"
