#!/usr/bin/env bash
# Debian nginx + pirate-antiddos apply for Docker e2e (tests/docker/docker-compose.antiddos-e2e.yml).
set -euo pipefail

mkdir -p /var/lib/pirate/antiddos/projects \
  /etc/nginx/conf.d /etc/nginx/snippets /etc/nginx/sites-enabled \
  /var/log/nginx

chmod +x /usr/local/lib/pirate/pirate-antiddos-*.sh 2>/dev/null || true

SITE="${NGINX_SITE:-/etc/nginx/conf.d/pirate-server.conf}"
BUNDLED_SITE="/usr/share/pirate/nginx-site.conf"
if [[ ! -f "$SITE" && -f "$BUNDLED_SITE" ]]; then
  cp "$BUNDLED_SITE" "$SITE"
fi
if [[ ! -f "$SITE" ]]; then
  echo "entrypoint-antiddos-nginx: missing site config: $SITE" >&2
  exit 1
fi
ln -sf "$SITE" /etc/nginx/sites-enabled/pirate 2>/dev/null || true

HOST_JSON="/var/lib/pirate/antiddos/host.json"
APPLY="/usr/local/lib/pirate/pirate-antiddos-apply.sh"

antiddos_enabled_in_json() {
  [[ -f "$HOST_JSON" ]] || return 1
  python3 -c "import json,sys; sys.exit(0 if json.load(open('$HOST_JSON')).get('enabled') else 1)" 2>/dev/null
}

write_enabled_host_json() {
  python3 - <<'PY'
import json
from pathlib import Path

cfg = {
    "schema_version": 1,
    "engine": "nginx_nft_fail2ban",
    "enabled": True,
    "aggressive": False,
    "rate_limit_rps": 10.0,
    "burst": 20,
    "max_connections_per_ip": 30,
    "client_body_timeout_sec": 12,
    "keepalive_timeout_sec": 20,
    "send_timeout_sec": 10,
    "whitelist_cidrs": ["127.0.0.1/32", "::1/128"],
    "fail2ban": {"enabled": False},
    "firewall": {"enabled": True, "syn_tuning": True},
    "lockdown_app_ports": {"enabled": False, "tcp_ports": []},
}
Path("/var/lib/pirate/antiddos/host.json").write_text(
    json.dumps(cfg, indent=2) + "\n", encoding="utf-8"
)
PY
}

if [[ "${ANTIDDOS_AUTO_ENABLE:-0}" == "1" ]]; then
  if ! antiddos_enabled_in_json; then
    write_enabled_host_json
  fi
  if antiddos_enabled_in_json && [[ -x "$APPLY" ]]; then
    "$APPLY" /var/lib/pirate/antiddos "$SITE"
  fi
fi

touch /var/log/nginx/pirate-antiddos-error.log
chmod 0644 /var/log/nginx/pirate-antiddos-error.log 2>/dev/null || true
chown -R 1000:1000 /var/lib/pirate/antiddos 2>/dev/null || true

nginx -t
exec nginx -g 'daemon off;'
