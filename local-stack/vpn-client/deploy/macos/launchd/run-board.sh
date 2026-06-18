#!/usr/bin/env bash
# LaunchDaemon wrapper: TUN needs root; identity/settings live under the install user's HOME.
set -euo pipefail

: "${PIRATE_BOARD_HOME:?PIRATE_BOARD_HOME not set}"
: "${PIRATE_BIN:?PIRATE_BIN not set}"
: "${PIRATE_BOARD_SETTINGS:?PIRATE_BOARD_SETTINGS not set}"
: "${PIRATE_BOARD_URL:?PIRATE_BOARD_URL not set}"

export HOME="${PIRATE_BOARD_HOME}"
if [[ -n "${PIRATE_SINGBOX_PATH:-}" ]]; then
  export PIRATE_SINGBOX_PATH
fi

exec "${PIRATE_VPN_BIN:-${PIRATE_BIN:?PIRATE_VPN_BIN or PIRATE_BIN not set}}" board \
  --settings "${PIRATE_BOARD_SETTINGS}" \
  --url "${PIRATE_BOARD_URL}"
