#!/usr/bin/env bash
# Ensure CONTROL_API_CORS_ORIGINS in /etc/pirate-deploy.env from dashboard public URL or gRPC host.
# Usage: sudo pirate-ensure-cors-origins.sh [/etc/pirate-deploy.env]
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=pirate-env-common.sh
source "$HERE/pirate-env-common.sh"

ENVF="${1:-/etc/pirate-deploy.env}"

if [[ "$(id -u)" -ne 0 ]]; then
  echo "Запустите с sudo: sudo $0" >&2
  exit 1
fi

if [[ ! -f "$ENVF" ]]; then
  echo "Нет $ENVF" >&2
  exit 1
fi

if ! command -v python3 >/dev/null 2>&1; then
  echo "Нужен python3." >&2
  exit 1
fi

PUBLIC_URL="$(pirate_env_get_raw "$ENVF" DEPLOY_CONTROL_API_PUBLIC_URL 2>/dev/null || true)"
if [[ -z "${PUBLIC_URL// }" ]]; then
  PUBLIC_URL="$(pirate_env_get_raw "$ENVF" DEPLOY_GRPC_PUBLIC_URL 2>/dev/null || true)"
fi

ORIGINS="$(python3 - "$PUBLIC_URL" <<'PY'
import sys, urllib.parse

def origins_for(url: str) -> str:
    u = urllib.parse.urlparse(url.strip())
    if not u.scheme or not u.hostname:
        return ""
    host = u.hostname.lower()
    bare = host[4:] if host.startswith("www.") else host
    names = {host, bare, f"www.{bare}"}
    out: list[str] = []
    for h in sorted(names):
        for sch in ("http", "https"):
            out.append(f"{sch}://{h}")
    return ",".join(out)

print(origins_for(sys.argv[1]))
PY
)"

if [[ -z "${ORIGINS// }" ]]; then
  echo "Не удалось вывести CONTROL_API_CORS_ORIGINS (задайте DEPLOY_CONTROL_API_PUBLIC_URL или DEPLOY_GRPC_PUBLIC_URL)." >&2
  exit 1
fi

pirate_env_upsert "$ENVF" CONTROL_API_CORS_ORIGINS "$ORIGINS"
chmod 0640 "$ENVF"
chown root:pirate "$ENVF" 2>/dev/null || true

echo "CONTROL_API_CORS_ORIGINS=$ORIGINS"
echo "Перезапуск control-api…"
systemctl restart control-api.service
echo "Готово."
