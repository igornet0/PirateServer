#!/usr/bin/env bash
# Install terminal `pirate-vpn` from an extracted DMG/tar.gz bundle to /usr/local/bin.
set -euo pipefail

DEST="${PIRATE_VPN_BIN:-/usr/local/bin/pirate-vpn}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC="${PIRATE_VPN_SRC:-$SCRIPT_DIR/../bin/pirate-vpn}"

if [[ ! -f "$SRC" ]]; then
  # When run from repo: target/release/pirate-vpn
  REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
  if [[ -f "$REPO_ROOT/target/release/pirate-vpn" ]]; then
    SRC="$REPO_ROOT/target/release/pirate-vpn"
  elif [[ -f "$SCRIPT_DIR/bin/pirate-vpn" ]]; then
    SRC="$SCRIPT_DIR/bin/pirate-vpn"
  else
    echo "error: pirate-vpn binary not found (set PIRATE_VPN_SRC)" >&2
    exit 1
  fi
fi

SINGBOX_SRC="${PIRATE_SINGBOX_SRC:-}"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
if [[ -z "$SINGBOX_SRC" ]]; then
  for cand in \
    "$REPO_ROOT/target/release/bundled/cli/sing-box" \
    "$REPO_ROOT/local-stack/desktop-ui/src-tauri/bundled/cli/sing-box" \
    "${HOME}/Library/Application Support/pirate-client/bin/sing-box"; do
    if [[ -f "$cand" ]]; then
      SINGBOX_SRC="$cand"
      break
    fi
  done
fi

SINGBOX_DEST_DIR="/usr/local/lib/pirate-vpn"
SINGBOX_DEST="${SINGBOX_DEST_DIR}/sing-box"

echo "Installing $SRC -> $DEST"
sudo install -m 0755 "$SRC" "$DEST"

if [[ -n "$SINGBOX_SRC" && -f "$SINGBOX_SRC" ]]; then
  echo "Installing $SINGBOX_SRC -> $SINGBOX_DEST"
  sudo mkdir -p "$SINGBOX_DEST_DIR"
  sudo install -m 0755 "$SINGBOX_SRC" "$SINGBOX_DEST"
else
  echo "note: sing-box not bundled; run VPN setup in PirateVPN app or:"
  echo "  ./scripts/fetch-sing-box.sh"
  echo "  (binary will also be picked up from ~/Library/Application Support/pirate-client/bin/sing-box under sudo)"
fi

echo "Done. Run: pirate-vpn --help"
echo "Config: ~/Library/Application Support/pirate-client/"
