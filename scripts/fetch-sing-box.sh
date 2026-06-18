#!/usr/bin/env bash
# Download sing-box release binary into bundled/cli/sing-box (or sing-box.exe on Windows).
#
# Usage:
#   ./scripts/fetch-sing-box.sh
#   SINGBOX_VERSION=1.11.7 ARCH=arm64 ./scripts/fetch-sing-box.sh
#   PLATFORM=windows ARCH=amd64 SINGBOX_OUT=.../sing-box.exe ./scripts/fetch-sing-box.sh
#
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${SINGBOX_VERSION:-1.13.13}"

# shellcheck source=../server-stack/deploy/ubuntu/pirate-detect-platform.sh
. "$ROOT/server-stack/deploy/ubuntu/pirate-detect-platform.sh"
pirate_detect_platform

if [[ "$PIRATE_OS" == "windows" ]]; then
  OUT="${SINGBOX_OUT:-$ROOT/local-stack/vpn-ui/src-tauri/bundled/cli/sing-box.exe}"
  ARCHIVE="sing-box-${VERSION}-${PIRATE_SINGBOX_TRIPLE}.zip"
else
  OUT="${SINGBOX_OUT:-$ROOT/local-stack/desktop-ui/src-tauri/bundled/cli/sing-box}"
  ARCHIVE="sing-box-${VERSION}-${PIRATE_SINGBOX_TRIPLE}.tar.gz"
fi

URL="$(pirate_singbox_download_url "$VERSION")"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "==> fetch $URL"
curl -fsSL "$URL" -o "$TMP/$ARCHIVE"

if [[ "$PIRATE_OS" == "windows" ]]; then
  if command -v unzip >/dev/null 2>&1; then
    unzip -q "$TMP/$ARCHIVE" -d "$TMP"
  elif command -v powershell.exe >/dev/null 2>&1; then
    powershell.exe -NoProfile -Command "Expand-Archive -Path '$TMP/$ARCHIVE' -DestinationPath '$TMP' -Force"
  else
    echo "need unzip or powershell to extract Windows archive" >&2
    exit 1
  fi
  BIN=""
  for d in "$TMP"/sing-box-*; do
    if [[ -f "$d/sing-box.exe" ]]; then
      BIN="$d/sing-box.exe"
      break
    fi
  done
  [[ -n "$BIN" && -f "$BIN" ]] || { echo "missing sing-box.exe in archive" >&2; exit 1; }
else
  tar -xzf "$TMP/$ARCHIVE" -C "$TMP"
  BIN="$TMP/sing-box-${VERSION}-${PIRATE_SINGBOX_TRIPLE}/sing-box"
  if [[ ! -f "$BIN" ]]; then
    for d in "$TMP"/sing-box-*; do
      if [[ -f "$d/sing-box" ]]; then
        BIN="$d/sing-box"
        break
      fi
    done
  fi
  [[ -f "$BIN" ]] || { echo "missing $BIN in archive" >&2; exit 1; }
fi

mkdir -p "$(dirname "$OUT")"
cp "$BIN" "$OUT"
chmod 755 "$OUT" 2>/dev/null || true
echo "==> installed $(file "$OUT" 2>/dev/null || echo binary) -> $OUT"
