#!/usr/bin/env bash
# Mac/Linux: verify VPN gRPC path to a Pirate deploy host after importing a fresh bundle.
# Usage:
#   ./scripts/vpn-client-test-connect.sh https://shop.tgcryptomarket.ru
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

ENDPOINT="${1:-}"
if [[ -z "$ENDPOINT" ]]; then
  echo "usage: $0 <grpc-endpoint-url>" >&2
  echo "example: $0 https://shop.tgcryptomarket.ru" >&2
  exit 2
fi

CFG="${PIRATE_SETTINGS:-}"
if [[ -z "$CFG" ]]; then
  for candidate in \
    "$HOME/pirate-vpn/pirate-vpn.conf" \
    "${XDG_CONFIG_HOME:-$HOME/.config}/pirate-client/settings.json"; do
    if [[ -f "$candidate" ]]; then
      CFG="$candidate"
      break
    fi
  done
fi

if [[ -n "$CFG" && -f "$CFG" ]]; then
  echo "==> check settings"
  "$ROOT/scripts/vpn-check-settings.sh" "$CFG" || true
  echo ""
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "cargo required" >&2
  exit 1
fi

echo "==> build pirate-vpn"
cargo build -q -p vpn-client --bin pirate-vpn

BIN="$ROOT/target/debug/pirate-vpn"
if [[ ! -x "$BIN" ]]; then
  BIN="$ROOT/target/release/pirate-vpn"
fi

CFG="${XDG_CONFIG_HOME:-$HOME/.config}/pirate-client"
if [[ ! -f "$CFG/connection.json" ]]; then
  echo "FAIL: no $CFG/connection.json — import a VPN bundle first (PirateVPN or: pirate-vpn auth '<json>')" >&2
  exit 1
fi

echo "==> test-connect (GetStatus + ConnectionProbe)"
echo "    endpoint: $ENDPOINT"
echo "    config:   $CFG"
"$BIN" board \
  --settings "$CFG" \
  --test-connect --probe-json \
  --endpoint "$ENDPOINT"
