#!/usr/bin/env bash
# Replace running PirateVPN .app from OTA artifact (tar.gz with .app or dmg).
set -euo pipefail

ARTIFACT="${1:?artifact}"
APP_TARGET="${2:?app target}"
KIND="${3:-tgz}"
PID="${4:?pid}"

WORKDIR="$(mktemp -d)"
trap 'rm -rf "$WORKDIR"' EXIT

extract_artifact() {
  case "$KIND" in
    tgz|tar.gz)
      tar -xzf "$ARTIFACT" -C "$WORKDIR"
      ;;
    dmg)
      hdiutil attach -nobrowse -mountpoint "$WORKDIR/mnt" "$ARTIFACT" >/dev/null
      cp -R "$WORKDIR/mnt"/*.app "$WORKDIR/" 2>/dev/null || cp -R "$WORKDIR/mnt"/PirateVPN.app "$WORKDIR/" 2>/dev/null || true
      hdiutil detach "$WORKDIR/mnt" >/dev/null 2>&1 || true
      ;;
    *)
      echo "unsupported macOS artifact kind: $KIND" >&2
      exit 1
      ;;
  esac
}

extract_artifact
NEW_APP="$(find "$WORKDIR" -maxdepth 2 -name '*.app' -print | head -n 1 || true)"
[[ -n "$NEW_APP" && -d "$NEW_APP" ]] || { echo "no .app in artifact" >&2; exit 1; }

(
  while kill -0 "$PID" 2>/dev/null; do sleep 0.5; done
  ditto "$NEW_APP" "$APP_TARGET"
  open "$APP_TARGET"
) &

exit 0
