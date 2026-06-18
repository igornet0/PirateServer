#!/usr/bin/env bash
# Generate self-signed TLS certs for ingress TLS server_name values in metadata DB.
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ENV=/etc/pirate-ingress.env

[[ -f "$ENV" ]] || {
  echo "pirate-ingress-sync-certs: missing ${ENV} (run install-sing-box-ingress first)" >&2
  exit 1
}

# shellcheck disable=SC1090
set -a
# shellcheck source=pirate-ensure-ingress-env.sh
. "$ENV"
set +a

CERT_DIR="${INGRESS_TLS_CERT_DIR:-/etc/sing-box/certs}"
DB_URL="${DATABASE_URL:?DATABASE_URL missing in pirate-ingress.env}"

mkdir -p "$CERT_DIR"
chown root:pirate "$CERT_DIR" 2>/dev/null || true
chmod 750 "$CERT_DIR"

sanitize_sni() {
  echo "$1" | tr '/:' '__'
}

ensure_cert_for_sni() {
  local sni="$1"
  [[ -n "$sni" ]] || return 0
  local base
  base="$(sanitize_sni "$sni")"
  local crt="${CERT_DIR}/${base}.crt"
  local key="${CERT_DIR}/${base}.key"
  if [[ -f "$crt" && -f "$key" ]]; then
    return 0
  fi
  # Prefer Let's Encrypt (same hostname as nginx) before self-signed.
  local le_dir="/etc/letsencrypt/live/${sni}"
  if [[ -f "${le_dir}/fullchain.pem" && -f "${le_dir}/privkey.pem" ]]; then
    echo "pirate-ingress-sync-certs: linking LE cert for ${sni}" >&2
    ln -sf "${le_dir}/fullchain.pem" "$crt"
    ln -sf "${le_dir}/privkey.pem" "$key"
    chmod 640 "$crt" "$key" 2>/dev/null || true
    chown root:pirate "$crt" "$key" 2>/dev/null || true
    return 0
  fi
  echo "pirate-ingress-sync-certs: generating self-signed cert for ${sni}" >&2
  openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -keyout "$key" -out "$crt" \
    -subj "/CN=${sni}" >/dev/null 2>&1
  chmod 640 "$crt" "$key"
  chown root:pirate "$crt" "$key" 2>/dev/null || chmod 640 "$crt" "$key"
}

collect_snis_from_db() {
  if [[ "$DB_URL" == sqlite:* ]]; then
    local path="${DB_URL#sqlite://}"
    path="${path#//}"
    if [[ ! -f "$path" ]]; then
      echo "pirate-ingress-sync-certs: sqlite db not found: $path" >&2
      return 0
    fi
    if ! command -v sqlite3 >/dev/null 2>&1; then
      echo "pirate-ingress-sync-certs: sqlite3 required for cert sync" >&2
      return 1
    fi
    sqlite3 "$path" \
      "SELECT ingress_tls_json FROM grpc_proxy_session WHERE revoked = 0 AND ingress_protocol IS NOT NULL AND ingress_tls_json IS NOT NULL AND ingress_tls_json != '';" \
      2>/dev/null || true
    return 0
  fi

  if command -v psql >/dev/null 2>&1; then
    psql "$DB_URL" -At -c \
      "SELECT ingress_tls_json FROM grpc_proxy_session WHERE revoked = false AND ingress_protocol IS NOT NULL AND ingress_tls_json IS NOT NULL AND ingress_tls_json <> '';" \
      2>/dev/null || true
    return 0
  fi

  echo "pirate-ingress-sync-certs: unsupported DATABASE_URL (need sqlite file or psql)" >&2
  return 1
}

extract_server_names() {
  local json_line="$1"
  if command -v python3 >/dev/null 2>&1; then
    python3 -c "
import json, sys
try:
    o = json.loads(sys.argv[1])
    sn = o.get('server_name') or o.get('serverName') or ''
    if sn: print(sn.strip())
except Exception:
    pass
" "$json_line" 2>/dev/null || true
  elif command -v jq >/dev/null 2>&1; then
    echo "$json_line" | jq -r '.server_name // .serverName // empty' 2>/dev/null || true
  fi
}

while IFS= read -r tls_json || [[ -n "$tls_json" ]]; do
  [[ -z "${tls_json// }" ]] && continue
  sni="$(extract_server_names "$tls_json")"
  [[ -n "$sni" ]] || continue
  ensure_cert_for_sni "$sni"
done < <(collect_snis_from_db)

echo "pirate-ingress-sync-certs: done (${CERT_DIR})"
