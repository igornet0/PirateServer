#!/bin/bash
# RF VPN launch via pirate-vpn (sing-box TUN)
set -euo pipefail

export PIRATE_GRPC_CHANNELS=4
export PIRATE_SINGBOX_MAX_TUNNELS=128
export PIRATE_DNS_TUNNELS=6
export PIRATE_DNS_PREWARM_COUNT=2
export PIRATE_BOARD_TUNNEL_WAIT_MS=3000
export PIRATE_PASS_DNS_SERVERS=77.88.8.8
ulimit -n 65536

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CONF="${PIRATE_SETTINGS:-$HOME/pirate-vpn.conf}"
if [[ ! -f "$CONF" ]]; then
  CONF="$SCRIPT_DIR/pirate-vpn-rf.conf"
fi

PIRATE_VPN_BIN="${PIRATE_VPN_BIN:-$(command -v pirate-vpn || echo "$SCRIPT_DIR/../../../target/release/pirate-vpn")}"

sudo -E HOME="$HOME" "$PIRATE_VPN_BIN" board \
  --settings "$CONF" \
  --url https://shop.tgcryptomarket.ru/REPLACE_PUBLIC_ID \
  "$@"
