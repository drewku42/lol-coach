#!/usr/bin/env bash
# Live HUD prototype sync watcher for local `cargo tauri dev` sessions.
# Polls origin/<branch> (default: dev/hud) every 3s and fast-forward pulls UI updates
# so Tact's built-in dev hot-reloader morphs your in-game overlay automatically.
set -u

BRANCH="${1:-dev/hud}"
INTERVAL="${2:-3}"

echo "[tact dev-sync] Watching origin/${BRANCH} every ${INTERVAL}s (Ctrl+C to stop)..."

while true; do
  if git fetch -q origin "${BRANCH}" 2>/dev/null; then
    LOCAL="$(git rev-parse HEAD 2>/dev/null)"
    REMOTE="$(git rev-parse "origin/${BRANCH}" 2>/dev/null)"
    if [ -n "${REMOTE}" ] && [ "${LOCAL}" != "${REMOTE}" ]; then
      if git pull --ff-only -q origin "${BRANCH}" 2>/dev/null; then
        MSG="$(git log -1 --pretty='%h %s')"
        echo "[$(date +%H:%M:%S)] Synced -> ${MSG}"
      else
        echo "[$(date +%H:%M:%S)] Skipped pull (local changes present — commit or stash to resume)"
      fi
    fi
  fi
  sleep "${INTERVAL}"
done
