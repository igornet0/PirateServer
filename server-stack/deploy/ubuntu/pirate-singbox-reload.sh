#!/usr/bin/env bash
# Graceful sing-box config reload: SIGHUP to running process when check passes, else full restart.
set -euo pipefail

ENV=/etc/pirate-ingress.env
[[ -f "$ENV" ]] || {
  echo "pirate-singbox-reload: missing ${ENV}" >&2
  exit 1
}

# shellcheck disable=SC1090
set -a
# shellcheck source=/dev/null
. "$ENV"
set +a

OUT="${INGRESS_OUTPUT:-/etc/sing-box/config.json}"
UNIT=pirate-sing-box

if [[ ! -f "$OUT" ]]; then
  echo "pirate-singbox-reload: config missing: ${OUT}" >&2
  exit 1
fi

if ! /usr/local/bin/sing-box check -c "$OUT" 2>&1; then
  echo "pirate-singbox-reload: sing-box check failed for ${OUT}" >&2
  exit 1
fi

if systemctl is-active --quiet "$UNIT" 2>/dev/null; then
  MAINPID="$(systemctl show "$UNIT" -p MainPID --value 2>/dev/null || true)"
  if [[ -n "${MAINPID:-}" && "$MAINPID" != "0" ]]; then
    if kill -HUP "$MAINPID" 2>/dev/null; then
      echo "pirate-singbox-reload: sent SIGHUP to sing-box (pid ${MAINPID})"
      exit 0
    fi
  fi
  if command -v sing-box >/dev/null 2>&1; then
    if sing-box reload -c "$OUT" 2>/dev/null; then
      echo "pirate-singbox-reload: sing-box reload succeeded"
      exit 0
    fi
  fi
fi

systemctl restart "$UNIT"
echo "pirate-singbox-reload: restarted ${UNIT}"
