#!/usr/bin/env bash
# Install PirateVPN .deb from OTA tar.gz and relaunch.
set -euo pipefail

ARTIFACT="${1:?artifact}"
KIND="${2:-tgz}"
PID="${3:?pid}"

WORKDIR="$(mktemp -d)"
trap 'rm -rf "$WORKDIR"' EXIT

case "$KIND" in
  tgz|tar.gz)
    tar -xzf "$ARTIFACT" -C "$WORKDIR"
    ;;
  *)
    echo "unsupported Linux artifact kind: $KIND" >&2
    exit 1
    ;;
esac

DEB="$(find "$WORKDIR" -maxdepth 2 -name '*.deb' -print | head -n 1 || true)"
[[ -n "$DEB" && -f "$DEB" ]] || { echo "no .deb in artifact" >&2; exit 1; }

(
  while kill -0 "$PID" 2>/dev/null; do sleep 0.5; done
  if command -v pkexec >/dev/null 2>&1; then
    pkexec dpkg -i "$DEB"
  else
    sudo dpkg -i "$DEB"
  fi
  if command -v pirate-vpn-ui >/dev/null 2>&1; then
    nohup pirate-vpn-ui >/dev/null 2>&1 &
  fi
) &

exit 0
