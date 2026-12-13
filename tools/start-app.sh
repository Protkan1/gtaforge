#!/usr/bin/env sh
# Starts the app in dev mode (`npx tauri dev`) in the background and waits
# at most 2 minutes until it is up. Used by Claude and by hand.
#
#   sh tools/start-app.sh [log file]
#
# - An app or dev server that already runs is reported and left alone: a
#   second Vite would break the running window (white screen, see
#   apps/desktop/scripts/dev-guard.mjs).
# - "Up" is the app's own log line "GTAForge starting", read with colour
#   codes removed (cargo and tauri colour their lines).
# - Exits 0 when up, 1 on a build error, an early exit or the time limit,
#   printing the last log lines.
set -u
root=$(cd "$(dirname "$0")/.." && pwd)
log=${1:-"${TMPDIR:-${TEMP:-/tmp}}/gtaforge-dev.log"}
limit=120

running() {
  tasklist //FI "IMAGENAME eq gtaforge-desktop.exe" 2>/dev/null | grep -qi gtaforge-desktop
}
plain() { sed 's/\x1b\[[0-9;]*[A-Za-z]//g' "$log" 2>/dev/null; }

if running; then
  echo "GTAForge already runs; nothing started."
  exit 0
fi
if (netstat -ano 2>/dev/null || true) | grep -q ':1420 .*LISTENING'; then
  echo "Port 1420 is in use by another dev server; close it first. Nothing started."
  exit 1
fi

: >"$log"
(cd "$root/apps/desktop" && nohup npx tauri dev >"$log" 2>&1 &)

waited=0
while [ "$waited" -lt "$limit" ]; do
  if plain | grep -q 'GTAForge starting'; then
    echo "GTAForge is up after ${waited}s (log: $log)."
    exit 0
  fi
  if plain | grep -qE '^error(\[|:)|\[dev-guard\]|failed to run'; then
    echo "GTAForge did not start (log: $log):"
    plain | tail -n 20
    exit 1
  fi
  sleep 2
  waited=$((waited + 2))
done
echo "GTAForge was not up after ${limit}s (log: $log); last lines:"
plain | tail -n 20
exit 1
