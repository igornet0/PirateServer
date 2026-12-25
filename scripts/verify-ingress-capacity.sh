#!/usr/bin/env bash
# Smoke / capacity check for sing-box ingress + ingress-stats-sync on a live host.
# Usage: sudo ./scripts/verify-ingress-capacity.sh [--skip-sync]
set -euo pipefail

SKIP_SYNC=0
for arg in "$@"; do
  case "$arg" in
    --skip-sync) SKIP_SYNC=1 ;;
    -h|--help)
      echo "Usage: sudo $0 [--skip-sync]"
      exit 0
      ;;
    *) echo "unknown arg: $arg" >&2; exit 1 ;;
  esac
done

[[ "${EUID:-0}" -eq 0 ]] || {
  echo "run with sudo" >&2
  exit 1
}

fail=0
warn() { echo "WARN: $*" >&2; }
ok() { echo "OK: $*"; }
check() {
  local label="$1"
  shift
  if "$@"; then
    ok "$label"
  else
    warn "$label"
    fail=1
  fi
}

ENV_INGRESS=/etc/pirate-ingress.env
ENV_DEPLOY=/etc/pirate-deploy.env

check "pirate-sing-box active" systemctl is-active --quiet pirate-sing-box
check "sing-box binary" command -v sing-box
check "ingress-stats-sync binary" command -v ingress-stats-sync
check "ingress-manager binary" command -v ingress-manager

if [[ -f "$ENV_INGRESS" ]]; then
  # shellcheck disable=SC1090
  set -a
  # shellcheck source=/dev/null
  . "$ENV_INGRESS"
  set +a
fi

CFG="${INGRESS_OUTPUT:-/etc/sing-box/config.json}"
check "sing-box config exists" test -f "$CFG"
check "sing-box config valid" sing-box check -c "$CFG"

if command -v python3 >/dev/null 2>&1 && [[ -f "$CFG" ]]; then
  PORTS="$(python3 - "$CFG" <<'PY'
import json, sys
with open(sys.argv[1]) as f:
    doc = json.load(f)
ports = sorted({
    int(ib["listen_port"])
    for ib in doc.get("inbounds") or []
    if isinstance(ib, dict) and isinstance(ib.get("listen_port"), int)
})
print(len(ports))
PY
)"
  ok "ingress inbounds in config: ${PORTS}"
  if [[ "${PORTS:-0}" -gt 2000 ]]; then
    warn "more than 2000 inbounds — consider INGRESS_MAX_SESSIONS / host sizing"
  fi
fi

STATE="${INGRESS_STATS_STATE_PATH:-/var/lib/pirate/ingress-stats-state.json}"
if [[ -f "$STATE" ]]; then
  sz="$(wc -c <"$STATE" | tr -d ' ')"
  ok "ingress-stats state size: ${sz} bytes"
  if [[ "$sz" -gt 50000000 ]]; then
    warn "ingress-stats state >50MB — lower INGRESS_STATS_MAX_CONNECTIONS_TRACKED or prune"
  fi
fi

if [[ -f /proc/sys/net/netfilter/nf_conntrack_max ]]; then
  ct_max="$(cat /proc/sys/net/netfilter/nf_conntrack_max)"
  ok "nf_conntrack_max=${ct_max}"
  if [[ "$ct_max" -lt 131072 ]]; then
    warn "nf_conntrack_max < 131072 — run pirate-ingress-capacity-sysctl.sh"
  fi
else
  warn "nf_conntrack not available (non-nft host?)"
fi

if pidof sing-box >/dev/null 2>&1; then
  sb_pid="$(pidof sing-box | awk '{print $1}')"
  if [[ -d "/proc/$sb_pid/fd" ]]; then
    fd_count="$(ls -1 "/proc/$sb_pid/fd" 2>/dev/null | wc -l | tr -d ' ')"
    ok "sing-box open fds: ${fd_count}"
    if [[ "$fd_count" -gt 50000 ]]; then
      warn "sing-box fd count high — approaching LimitNOFILE"
    fi
  fi
  if [[ -f "/proc/$sb_pid/status" ]]; then
    rss_kb="$(awk '/VmRSS:/ {print $2}' "/proc/$sb_pid/status")"
    ok "sing-box RSS: $(( rss_kb / 1024 )) MiB"
  fi
fi

CLASH="${INGRESS_CLASH_API_LISTEN:-127.0.0.1:19090}"
if [[ "$CLASH" == http://* || "$CLASH" == https://* ]]; then
  CLASH_URL="${CLASH%/}/connections"
else
  CLASH_URL="http://${CLASH}/connections"
fi

if command -v curl >/dev/null 2>&1; then
  t0="$(date +%s%N)"
  if curl -fsS --max-time "${INGRESS_STATS_CLASH_TIMEOUT_SEC:-10}" "$CLASH_URL" -o /tmp/pirate-clash-connections.json 2>/dev/null; then
    t1="$(date +%s%N)"
    ms=$(( (t1 - t0) / 1000000 ))
    conn="$(python3 - <<'PY' 2>/dev/null || echo 0
import json
with open("/tmp/pirate-clash-connections.json") as f:
    d = json.load(f)
print(len(d.get("connections") or []))
PY
)"
    ok "Clash API /connections: ${conn} active, ${ms}ms"
    if [[ "$ms" -gt 15000 ]]; then
      warn "Clash API slow (>${ms}ms) — raise INGRESS_STATS_INTERVAL_SEC or reduce load"
    fi
  else
    warn "Clash API unreachable at ${CLASH_URL}"
    fail=1
  fi
fi

if [[ "$SKIP_SYNC" -eq 0 ]] && command -v ingress-stats-sync >/dev/null 2>&1; then
  t0="$(date +%s)"
  if ingress-stats-sync; then
    t1="$(date +%s)"
    ok "ingress-stats-sync completed in $((t1 - t0))s"
    if [[ $((t1 - t0)) -gt 15 ]]; then
      warn "ingress-stats-sync took >15s — consider PostgreSQL or INGRESS_STATS_MAX_CONNECTIONS_TRACKED"
    fi
  else
    warn "ingress-stats-sync failed"
    fail=1
  fi
fi

if nft list table inet pirate_ingress >/dev/null 2>&1; then
  ok "nft ingress firewall table present"
else
  warn "nft ingress firewall not applied — run pirate-ingress-firewall.sh"
fi

for unit in deploy-server control-api pirate-sing-box; do
  if systemctl cat "$unit" 2>/dev/null | grep -q 'LimitNOFILE=65535'; then
    ok "${unit}: LimitNOFILE=65535"
  else
    warn "${unit}: missing LimitNOFILE=65535 in systemd unit"
  fi
done

if [[ "$fail" -ne 0 ]]; then
  echo "verify-ingress-capacity: FAILED (see warnings above)" >&2
  exit 1
fi
echo "verify-ingress-capacity: all checks passed"
