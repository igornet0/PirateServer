#!/usr/bin/env bash
# Validate VPN settings before `pirate board` / PirateVPN connect.
# Usage: ./scripts/vpn-check-settings.sh [settings.json]
set -euo pipefail

CFG="${1:-${PIRATE_SETTINGS:-$HOME/pirate-vpn/pirate-vpn.conf}}"
if [[ ! -f "$CFG" ]]; then
  echo "FAIL: settings not found: $CFG" >&2
  exit 1
fi

echo "==> settings: $CFG"
DEFAULT_BOARD="$(jq -r '.default_board // "default"' "$CFG")"
echo "    default_board: $DEFAULT_BOARD"

HAS_TOKEN=0
VPN_BOARD=""
while IFS= read -r line; do
  board="${line%% *}"
  tok_len="${line#* }"
  if [[ "$tok_len" != "0" ]]; then
    HAS_TOKEN=1
    if [[ -z "$VPN_BOARD" && "$board" == vpn-* ]]; then
      VPN_BOARD="$board"
    fi
    echo "OK: board $board has session_token (${tok_len} chars)"
  else
    echo "WARN: board $board has no session_token"
  fi
done < <(jq -r '.boards | to_entries[] | "\(.key) \(.value.session_token // "" | length)"' "$CFG")

DEF_TOK="$(jq -r --arg b "$DEFAULT_BOARD" '.boards[$b].session_token // "" | length' "$CFG")"
if [[ "$DEF_TOK" == "0" && "$HAS_TOKEN" == "1" ]]; then
  echo ""
  echo "HINT: default board '$DEFAULT_BOARD' has no session_token."
  if [[ -n "$VPN_BOARD" ]]; then
    echo "      Use: --board $VPN_BOARD"
    echo "      Or set: \"default_board\": \"$VPN_BOARD\""
  fi
fi

if [[ "$HAS_TOKEN" == "0" ]]; then
  echo ""
  echo "FAIL: no board with session_token — import a fresh VPN bundle (admin → export → PirateVPN import)" >&2
  exit 1
fi

echo ""
echo "vpn-check-settings: OK (re-import bundle if connect fails with session revoked/expired)"
