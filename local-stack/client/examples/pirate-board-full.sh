#!/bin/bash
# Full VPN board launch: tuned env + pirate-vpn-full.conf
set -euo pipefail

export PIRATE_GRPC_CHANNELS=6
export PIRATE_SINGBOX_MAX_TUNNELS=192
export PIRATE_DNS_TUNNELS=8
export PIRATE_DNS_PREWARM_COUNT=2
export PIRATE_BOARD_TUNNEL_WAIT_MS=5000
ulimit -n 65536

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CONF="${PIRATE_SETTINGS:-$HOME/pirate-vpn.conf}"
if [[ ! -f "$CONF" ]]; then
  CONF="$SCRIPT_DIR/pirate-vpn-full.conf"
fi

PIRATE_BIN="${PIRATE_BIN:-$(command -v pirate || echo "$SCRIPT_DIR/../../../target/release/pirate")}"

sudo -E HOME="$HOME" "$PIRATE_BIN" board \
  --settings "$CONF" \
  --url https://shop.tgcryptomarket.ru/REPLACE_PUBLIC_ID \
  "$@"
