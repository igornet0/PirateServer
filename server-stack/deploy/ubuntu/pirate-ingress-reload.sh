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

ARGS=(--database-url "$DATABASE_URL" --output "$OUT")
if [[ -n "${INGRESS_RELOAD_CMD:-}" ]]; then
  ARGS+=(--reload-cmd "$INGRESS_RELOAD_CMD")
fi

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

# If service is running but reload cmd was empty, restart manually.
if systemctl is-active --quiet pirate-sing-box 2>/dev/null; then
  if [[ -z "${INGRESS_RELOAD_CMD:-}" ]]; then
    systemctl reload-or-restart pirate-sing-box
  fi
fi

# Post-reload verify: every listen_port in config must be bound (when sing-box is active).
if command -v python3 >/dev/null 2>&1 && [[ -f "$OUT" ]] && systemctl is-active --quiet pirate-sing-box 2>/dev/null; then
  MISSING="$(python3 - "$OUT" <<'PY' || true
import json, re, subprocess, sys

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
    if not ports:
        raise SystemExit(0)
    ss = subprocess.run(["ss", "-tlnp"], capture_output=True, text=True)
    ss_out = ss.stdout or ""
    missing = [str(p) for p in ports if not re.search(rf":{p}\\s", ss_out)]
    if missing:
        print(" ".join(missing))
except Exception:
    pass
PY
)"
  if [[ -n "${MISSING// }" ]]; then
    echo "pirate-ingress-reload: port(s) not listening: ${MISSING}" >&2
    exit 1
  fi
fi

echo "pirate-ingress-reload: wrote ${OUT}"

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
