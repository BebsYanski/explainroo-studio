#!/usr/bin/env bash
# Runs a command inside a private D-Bus session with a throwaway, unlocked GNOME Keyring, so tests
# can use a real Secret Service without touching the user's own keyring (PHASE_F_DESIGN 12.7).
#
# Usage: scripts/with-test-keyring.sh <command> [args...]
# Needs: dbus-run-session (dbus), gnome-keyring-daemon (gnome-keyring). Linux only.
set -euo pipefail

if [[ "${STUDIO_TEST_KEYRING_INNER:-}" != "1" ]]; then
  command -v dbus-run-session >/dev/null || { echo "dbus-run-session not found" >&2; exit 1; }
  command -v gnome-keyring-daemon >/dev/null || { echo "gnome-keyring-daemon not found" >&2; exit 1; }
  export STUDIO_TEST_KEYRING_HOME
  STUDIO_TEST_KEYRING_HOME="$(mktemp -d)"
  trap 'rm -rf "$STUDIO_TEST_KEYRING_HOME"' EXIT
  STUDIO_TEST_KEYRING_INNER=1 dbus-run-session -- "$0" "$@"
  exit $?
fi

# Inside the private session: the keyring files live in the throwaway folder.
export XDG_DATA_HOME="$STUDIO_TEST_KEYRING_HOME/data"
mkdir -p "$XDG_DATA_HOME/keyrings"
# The private bus is not the user's: refuse to continue if it somehow is.
if [[ "${DBUS_SESSION_BUS_ADDRESS:-}" == "unix:path=/run/user/$(id -u)/bus" ]]; then
  echo "refusing: still on the user's own session bus" >&2
  exit 1
fi
eval "$(printf 'studio-test-keyring' | gnome-keyring-daemon --unlock --components=secrets 2>/dev/null)"
eval "$(gnome-keyring-daemon --start --components=secrets 2>/dev/null)"
export GNOME_KEYRING_CONTROL
unset XDG_DATA_HOME
exec "$@"
