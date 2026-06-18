#!/usr/bin/env bash
# Diagnose sing-box public ingress (VLESS/VMess for Happ, v2rayNG).
# Run on the deploy host: sudo bash pirate-ingress-doctor.sh
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ENV=/etc/pirate-ingress.env
FAIL=0

warn() { echo "WARN: $*" >&2; FAIL=1; }
ok() { echo "OK: $*"; }
info() { echo "==> $*"; }

info "sing-box ingress doctor"

if ! systemctl is-enabled --quiet pirate-sing-box 2>/dev/null; then
  warn "pirate-sing-box is not enabled — enable via Pirate Client → Services → sing-box ingress"
else
  ok "pirate-sing-box unit enabled"
fi

if ! systemctl is-active --quiet pirate-sing-box 2>/dev/null; then
  warn "pirate-sing-box is not running — run: sudo systemctl start pirate-sing-box"
else
  ok "pirate-sing-box active"
fi

if [[ ! -x /usr/local/bin/ingress-manager ]]; then
  warn "missing /usr/local/bin/ingress-manager (update server-stack OTA)"
fi

if [[ ! -x /usr/local/bin/sing-box ]]; then
  warn "missing /usr/local/bin/sing-box (Install sing_box_ingress service)"
fi

CFG="${INGRESS_OUTPUT:-/etc/sing-box/config.json}"
if [[ -f "$ENV" ]]; then
  # shellcheck disable=SC1090
  set -a
  . "$ENV"
  set +a
  CFG="${INGRESS_OUTPUT:-/etc/sing-box/config.json}"
fi

if [[ ! -f "$CFG" ]]; then
  warn "config missing: $CFG — run: sudo /usr/local/lib/pirate/pirate-host-service.sh reload sing_box_ingress"
else
  ok "config present: $CFG"
  if command -v /usr/local/bin/sing-box >/dev/null 2>&1; then
    if /usr/local/bin/sing-box check -c "$CFG" >/dev/null 2>&1; then
      ok "sing-box check passed"
    else
      warn "sing-box check failed for $CFG"
    fi
  fi
fi

PORTS=""
if [[ -f "$CFG" ]] && command -v python3 >/dev/null 2>&1; then
  PORTS="$(python3 - "$CFG" <<'PY'
import json, sys

def listen_port(ib):
    p = ib.get("listen_port")
    if isinstance(p, bool) or p is None:
        return None
    try:
        return int(p)
    except (TypeError, ValueError):
        return None

try:
    with open(sys.argv[1]) as f:
        doc = json.load(f)
    ports = sorted({p for ib in doc.get("inbounds") or [] if isinstance(ib, dict) for p in [listen_port(ib)] if p})
    print(" ".join(str(p) for p in ports))
except Exception:
    pass
PY
)"
fi

if [[ -z "${PORTS// }" ]]; then
  warn "no ingress inbounds in config — create a proxy session with ingress enabled, then reload"
else
  ok "ingress listen ports in config: $PORTS"
  if command -v ss >/dev/null 2>&1; then
    for p in $PORTS; do
      if ss -tlnp 2>/dev/null | grep -q ":${p} "; then
        ok "listening on TCP :$p"
      else
        warn "nothing listening on TCP :$p (sing-box down or reload needed)"
      fi
    done
  fi
  if command -v ufw >/dev/null 2>&1 && ufw status 2>/dev/null | grep -qi "Status: active"; then
    for p in $PORTS; do
      if ufw status 2>/dev/null | grep -qE "${p}/tcp"; then
        ok "ufw allows ${p}/tcp"
      else
        warn "ufw may block ${p}/tcp — run: sudo ufw allow ${p}/tcp"
      fi
    done
  fi
fi

PUBLIC_HOST="${DEPLOY_SUBSCRIPTION_PUBLIC_HOST:-${DEPLOY_CONTROL_API_PUBLIC_URL:-}}"
PUBLIC_HOST="${PUBLIC_HOST#https://}"
PUBLIC_HOST="${PUBLIC_HOST#http://}"
PUBLIC_HOST="${PUBLIC_HOST%%/*}"

if [[ -n "$PUBLIC_HOST" && -n "${PORTS// }" ]]; then
  info "external TCP probe (best-effort) to ${PUBLIC_HOST}"
  for p in $PORTS; do
    if command -v nc >/dev/null 2>&1; then
      if nc -zv -w 3 "$PUBLIC_HOST" "$p" 2>&1 | grep -qi "succeeded\|open"; then
        ok "remote ${PUBLIC_HOST}:${p} reachable"
      else
        warn "remote ${PUBLIC_HOST}:${p} not reachable (firewall, cloud SG, or wrong DNS)"
      fi
    fi
  done
fi

info "Happ / v2rayNG: use subscription URL (plain vless:// lines), not hand-built JSON"
info "After server fix: re-import subscription; self-signed TLS needs allowInsecure (exported automatically)"

exit "$FAIL"
