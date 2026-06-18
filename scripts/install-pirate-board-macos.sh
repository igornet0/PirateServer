#!/usr/bin/env bash
# Install pirate board as macOS LaunchDaemon (root TUN + user's identity via HOME).
# Usage:
#   ./scripts/install-pirate-board-macos.sh
#   ./scripts/install-pirate-board-macos.sh --url https://shop.example.com:50051 --settings ~/pirate-vpn.conf
#   ./scripts/install-pirate-board-macos.sh stop|start|status|uninstall
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LABEL="com.pirate.board"
PLIST_SRC="${ROOT}/local-stack/vpn-client/deploy/macos/launchd/com.pirate.board.plist"
WRAPPER_SRC="${ROOT}/local-stack/vpn-client/deploy/macos/launchd/run-board.sh"
PLIST_DST="/Library/LaunchDaemons/${LABEL}.plist"
WRAPPER_DST="/usr/local/libexec/pirate/run-board.sh"
LOG_DIR="/var/log/pirate"

PIRATE_VPN_BIN="${PIRATE_VPN_BIN:-${PIRATE_BIN:-/usr/local/bin/pirate-vpn}}"
SETTINGS="${PIRATE_BOARD_SETTINGS:-${HOME}/pirate-vpn.conf}"
GRPC_URL="${PIRATE_BOARD_URL:-}"
SINGBOX="${PIRATE_SINGBOX_PATH:-${ROOT}/local-stack/desktop-ui/src-tauri/bundled/cli/sing-box}"
BOARD_HOME="${PIRATE_BOARD_HOME:-${HOME}}"

usage() {
  cat <<'EOF'
Install / manage pirate-vpn board LaunchDaemon (sing-box TUN).

  install   (default)  Install and start the service
  start                Start loaded service
  stop                 Stop service
  status               Print launchctl status
  uninstall            Stop and remove plist + wrapper

Options (install):
  --pirate-vpn-bin PATH  pirate-vpn binary (default: /usr/local/bin/pirate-vpn)
  --pirate-bin PATH      alias for --pirate-vpn-bin
  --settings PATH      board settings JSON (default: ~/pirate-vpn.conf)
  --url URL            gRPC endpoint (required if not in settings / connection.json)
  --singbox PATH       sing-box binary
  --home PATH          User HOME for identity.json (default: installer's $HOME)

Requires: pirate-vpn auth (identity.json), sing-box binary, sudo for LaunchDaemon.
EOF
}

cmd="${1:-install}"
shift || true

while [[ $# -gt 0 ]]; do
  case "$1" in
    --pirate-vpn-bin) PIRATE_VPN_BIN="$2"; shift 2 ;;
    --pirate-bin) PIRATE_VPN_BIN="$2"; shift 2 ;;
    --settings) SETTINGS="$2"; shift 2 ;;
    --url) GRPC_URL="$2"; shift 2 ;;
    --singbox) SINGBOX="$2"; shift 2 ;;
    --home) BOARD_HOME="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown arg: $1" >&2; usage >&2; exit 2 ;;
  esac
done

SETTINGS="$(cd "$(dirname "${SETTINGS}")" && pwd)/$(basename "${SETTINGS}")"
BOARD_HOME="$(cd "${BOARD_HOME}" && pwd)"

require_files() {
  if [[ ! -x "${PIRATE_VPN_BIN}" ]]; then
    echo "error: pirate-vpn binary not found: ${PIRATE_VPN_BIN}" >&2
    echo "hint: make pirate-vpn-release && sudo cp target/release/pirate-vpn /usr/local/bin/" >&2
    exit 1
  fi
  if [[ ! -f "${SINGBOX}" ]]; then
    echo "error: sing-box not found: ${SINGBOX}" >&2
    echo "hint: ./scripts/fetch-sing-box.sh" >&2
    exit 1
  fi
  if [[ ! -f "${SETTINGS}" ]]; then
    echo "error: settings not found: ${SETTINGS}" >&2
    exit 1
  fi
  local identity="${BOARD_HOME}/Library/Application Support/pirate-client/identity.json"
  if [[ ! -f "${identity}" ]]; then
    echo "error: identity.json missing (${identity}) — run: pirate-vpn auth" >&2
    exit 1
  fi
  if [[ -z "${GRPC_URL}" ]]; then
    local conn="${BOARD_HOME}/Library/Application Support/pirate-client/connection.json"
    if [[ -f "${conn}" ]]; then
      GRPC_URL="$(python3 -c "import json; print(json.load(open('${conn}'))['url'])" 2>/dev/null || true)"
    fi
  fi
  if [[ -z "${GRPC_URL}" ]]; then
    echo "error: --url required (or connection.json with url)" >&2
    exit 1
  fi
}

do_stop() {
  sudo launchctl bootout system "${PLIST_DST}" 2>/dev/null || \
    sudo launchctl unload "${PLIST_DST}" 2>/dev/null || true
}

do_status() {
  sudo launchctl print "system/${LABEL}" 2>/dev/null || echo "not loaded"
}

do_uninstall() {
  do_stop
  sudo rm -f "${PLIST_DST}" "${WRAPPER_DST}"
  echo "removed ${PLIST_DST}"
}

do_install() {
  require_files
  sudo mkdir -p /usr/local/libexec/pirate "${LOG_DIR}"
  sudo install -m 0755 "${WRAPPER_SRC}" "${WRAPPER_DST}"

  local tmp
  tmp="$(mktemp)"
  sed \
    -e "s|__PIRATE_BOARD_HOME__|${BOARD_HOME}|g" \
    -e "s|__PIRATE_SINGBOX_PATH__|${SINGBOX}|g" \
    -e "s|__PIRATE_BOARD_SETTINGS__|${SETTINGS}|g" \
    -e "s|__PIRATE_BOARD_URL__|${GRPC_URL}|g" \
    -e "s|__PIRATE_VPN_BIN__|${PIRATE_VPN_BIN}|g" \
    -e "s|__PIRATE_BIN__|${PIRATE_VPN_BIN}|g" \
    "${PLIST_SRC}" > "${tmp}"
  sudo install -m 0644 "${tmp}" "${PLIST_DST}"
  rm -f "${tmp}"

  do_stop
  if sudo launchctl bootstrap system "${PLIST_DST}" 2>/dev/null; then
    sudo launchctl kickstart -k "system/${LABEL}" || true
  else
    sudo launchctl load "${PLIST_DST}"
  fi

  echo "installed ${LABEL}"
  echo "  pirate-vpn: ${PIRATE_VPN_BIN}"
  echo "  sing-box: ${SINGBOX}"
  echo "  settings: ${SETTINGS}"
  echo "  url:      ${GRPC_URL}"
  echo "  home:     ${BOARD_HOME}"
  echo "  logs:     ${LOG_DIR}/board.log"
  do_status
}

case "${cmd}" in
  install) do_install ;;
  start)
    sudo launchctl kickstart -k "system/${LABEL}" 2>/dev/null || \
      sudo launchctl load "${PLIST_DST}"
    ;;
  stop) do_stop ;;
  status) do_status ;;
  uninstall) do_uninstall ;;
  -h|--help) usage ;;
  *) echo "unknown command: ${cmd}" >&2; usage >&2; exit 2 ;;
esac
