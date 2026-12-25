#!/usr/bin/env bash
# Regenerate sing-box config from metadata DB and reload pirate-sing-box if enabled.
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ENV=/etc/pirate-ingress.env

[[ -f "$ENV" ]] || {
  echo "pirate-ingress-reload: missing ${ENV}" >&2
  exit 1
}

# shellcheck disable=SC1090
set -a
# shellcheck source=pirate-ensure-ingress-env.sh
. "$ENV"
set +a

[[ -x /usr/local/bin/ingress-manager ]] || {
  echo "pirate-ingress-reload: /usr/local/bin/ingress-manager missing (update server-stack bundle)" >&2
  exit 1
}

bash "$DIR/pirate-ingress-sync-certs.sh"

OUT="${INGRESS_OUTPUT:-/etc/sing-box/config.json}"
mkdir -p "$(dirname "$OUT")"
chmod 750 "$(dirname "$OUT")" 2>/dev/null || true

export DATABASE_URL
export INGRESS_LISTEN_ADDRESS
export INGRESS_LOG_LEVEL

ARGS=(--database-url "$DATABASE_URL" --output "$OUT" --no-reload)

/usr/local/bin/ingress-manager "${ARGS[@]}"

NORMALIZE="$DIR/pirate-ingress-normalize-config.py"
if [[ -f "$NORMALIZE" ]] && command -v python3 >/dev/null 2>&1; then
  python3 "$NORMALIZE" "$OUT"
fi

if ! CHECK_OUT=$(/usr/local/bin/sing-box check -c "$OUT" 2>&1); then
  echo "$CHECK_OUT" >&2
  echo "pirate-ingress-reload: sing-box check failed for ${OUT}" >&2
  exit 1
fi

ingress_ports_missing() {
  python3 - "$OUT" <<'PY'
import json, socket, sys

def listen_ports(path):
    with open(path) as f:
        doc = json.load(f)
    out = []
    for ib in doc.get("inbounds") or []:
        if not isinstance(ib, dict):
            continue
        p = ib.get("listen_port")
        if isinstance(p, bool) or p is None:
            continue
        try:
            p = int(p)
        except (TypeError, ValueError):
            continue
        if 0 < p <= 65535:
            out.append(p)
    return sorted(set(out))

def port_open(port):
    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    s.settimeout(0.4)
    try:
        return s.connect_ex(("127.0.0.1", port)) == 0
    except OSError:
        return False
    finally:
        s.close()

ports = listen_ports(sys.argv[1])
if not ports:
    raise SystemExit(0)
missing = [str(p) for p in ports if not port_open(p)]
if missing:
    print(" ".join(missing))
PY
}

run_singbox_reload() {
  local reload_sh="/usr/local/lib/pirate/pirate-singbox-reload.sh"
  if [[ -x "$reload_sh" ]]; then
    bash "$reload_sh"
    return
  fi
  if [[ -n "${INGRESS_RELOAD_CMD:-}" ]]; then
    sh -c "$INGRESS_RELOAD_CMD"
  else
    systemctl restart pirate-sing-box
  fi
}

# Reload only after sing-box check passes (never restart from ingress-manager before check).
if systemctl is-active --quiet pirate-sing-box 2>/dev/null \
  || systemctl is-enabled --quiet pirate-sing-box 2>/dev/null; then
  run_singbox_reload
  sleep 1
fi

# Post-reload verify: TCP connect to 127.0.0.1 (ss -tlnp is unreliable in sudo/minimal PATH).
if command -v python3 >/dev/null 2>&1 && [[ -f "$OUT" ]]; then
  PORT_COUNT="$(python3 - "$OUT" <<'PY' || true
import json, sys
try:
    with open(sys.argv[1]) as f:
        doc = json.load(f)
    ports = {ib.get("listen_port") for ib in doc.get("inbounds") or [] if isinstance(ib, dict)}
    ports = {p for p in ports if isinstance(p, int) and p > 0}
    print(len(ports))
except Exception:
    print(5)
PY
)"
  PORT_COUNT="${PORT_COUNT:-5}"
  MAX_ATTEMPTS=$((PORT_COUNT * 2 + 20))
  if [[ "$MAX_ATTEMPTS" -lt 30 ]]; then
    MAX_ATTEMPTS=30
  fi
  if [[ "$MAX_ATTEMPTS" -gt 120 ]]; then
    MAX_ATTEMPTS=120
  fi
  MISSING=""
  for _attempt in $(seq 1 "$MAX_ATTEMPTS"); do
    if ! systemctl is-active --quiet pirate-sing-box 2>/dev/null; then
      sleep 0.5
      continue
    fi
    MISSING="$(ingress_ports_missing || true)"
    if [[ -z "${MISSING// }" ]]; then
      break
    fi
    sleep 0.5
  done
  if [[ -n "${MISSING// }" ]]; then
    echo "pirate-ingress-reload: port(s) not listening after reload: ${MISSING}" >&2
    echo "pirate-ingress-reload: pirate-sing-box journal (last 30 lines):" >&2
    journalctl -u pirate-sing-box -n 30 --no-pager 2>/dev/null || true
    if systemctl is-active --quiet pirate-sing-box 2>/dev/null; then
      echo "pirate-ingress-reload: sing-box is active but some ports missing — retrying restart once" >&2
      systemctl restart pirate-sing-box
      sleep 3
      MISSING="$(ingress_ports_missing || true)"
    fi
    if [[ -n "${MISSING// }" ]]; then
      echo "pirate-ingress-reload: still missing after retry: ${MISSING}" >&2
      echo "pirate-ingress-reload: check: systemctl status pirate-sing-box; ss -tlnp | grep sing-box" >&2
      exit 1
    fi
  fi
fi

echo "pirate-ingress-reload: wrote ${OUT}"

# nftables per-IP limits on ingress ports (non-fatal).
if [[ -x /usr/local/lib/pirate/pirate-ingress-firewall.sh ]]; then
  /usr/local/lib/pirate/pirate-ingress-firewall.sh || true
fi

# Hint firewall ports from generated config (non-fatal; must not change exit code).
(
if command -v python3 >/dev/null 2>&1 && [[ -f "$OUT" ]]; then
  PORTS="$(python3 - "$OUT" <<'PY'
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
  if [[ -n "${PORTS// }" ]]; then
    echo "pirate-ingress-reload: ingress listen ports: ${PORTS}"
    UFW_HINT=""
    for p in $PORTS; do
      UFW_HINT+=" ufw allow ${p}/tcp"
      if [[ "${INGRESS_UFW_AUTO:-0}" == "1" ]] && command -v ufw >/dev/null 2>&1; then
        if ufw status 2>/dev/null | grep -qi "Status: active"; then
          if ! ufw status 2>/dev/null | grep -qE "${p}/tcp"; then
            echo "pirate-ingress-reload: ufw allow ${p}/tcp (INGRESS_UFW_AUTO=1)" >&2
            ufw allow "${p}/tcp" >/dev/null 2>&1 || true
          fi
        fi
      fi
    done
    echo "pirate-ingress-reload: open firewall (example): sudo${UFW_HINT}"
    echo "pirate-ingress-reload: verify: ss -tlnp | grep sing-box"
    echo "pirate-ingress-reload: diagnose: sudo bash /usr/local/lib/pirate/pirate-ingress-doctor.sh"
  fi
fi
) || true
