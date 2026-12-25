#!/usr/bin/env bash
# End-to-end Anti-DDoS verification in Docker: shared nginx/antiddos volumes, API enable, nft, load harness.
#
# From repo root:
#   ./scripts/verify-antiddos-docker.sh
#   ./scripts/verify-antiddos-docker.sh --down
#   PARALLEL=40 BURST_N=400 ./scripts/verify-antiddos-docker.sh
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

COMPOSE_FILES=(
  -f tests/docker/docker-compose.test.yml
  -f tests/docker/docker-compose.anti-ddos.yml
  -f tests/docker/docker-compose.antiddos-e2e.yml
)
PROJECT="${COMPOSE_PROJECT_NAME:-pirateserver-antiddos-e2e}"
COMPOSE=(docker compose "${COMPOSE_FILES[@]}" -p "$PROJECT")

DOWN=0
for arg in "$@"; do
  case "$arg" in
    --down) DOWN=1 ;;
  esac
done

if [[ "$DOWN" == "1" ]]; then
  "${COMPOSE[@]}" down -v
  exit 0
fi

die() {
  echo "verify-antiddos-docker: $*" >&2
  exit 1
}

curl_api() {
  local method="$1"
  local path="$2"
  local body="${3:-}"
  local url="http://127.0.0.1:8080${path}"
  local opts=(-sfS -X "$method" -H "Authorization: Bearer ${API_TOKEN}" -H "Content-Type: application/json")
  if [[ -n "$body" ]]; then
    opts+=(-d "$body")
  fi
  "${COMPOSE[@]}" exec -T control-api curl "${opts[@]}" "$url"
}

reload_nginx() {
  "${COMPOSE[@]}" exec -T nginx /usr/local/lib/pirate/pirate-antiddos-apply.sh \
    /var/lib/pirate/antiddos /etc/nginx/conf.d/pirate-server.conf
  "${COMPOSE[@]}" exec -T nginx nginx -s reload
}

echo "==> Building and starting Anti-DDoS e2e stack (project: $PROJECT)"
UP_ARGS=(-d)
if [[ "${VERIFY_ANTIDDOS_SKIP_BUILD:-0}" != "1" ]]; then
  UP_ARGS+=(--build)
fi
"${COMPOSE[@]}" up "${UP_ARGS[@]}"

echo ""
echo "==> Smoke: PC client (gRPC + nginx health)"
"${COMPOSE[@]}" --profile anti-ddos run --rm pc-client-smoke

echo ""
echo "==> Wait for nginx antiddos bootstrap"
for _ in $(seq 1 60); do
  if "${COMPOSE[@]}" exec -T nginx test -s /etc/nginx/conf.d/99-pirate-antiddos-zones.conf 2>/dev/null \
    && "${COMPOSE[@]}" exec -T nginx grep -q pirate_rl_main /etc/nginx/conf.d/99-pirate-antiddos-zones.conf 2>/dev/null; then
    break
  fi
  sleep 1
done
"${COMPOSE[@]}" exec -T nginx grep -q pirate_rl_main /etc/nginx/conf.d/99-pirate-antiddos-zones.conf \
  || die "nginx zones not applied (99-pirate-antiddos-zones.conf missing pirate_rl_main)"

echo ""
echo "==> nft table inet pirate_antiddos"
if ! "${COMPOSE[@]}" exec -T nginx nft list table inet pirate_antiddos >/dev/null 2>&1; then
  die "nft table inet pirate_antiddos not present"
fi
echo "ok: nft table present"

echo ""
echo "==> control-api JWT login"
LOGIN="$("${COMPOSE[@]}" exec -T control-api curl -sfS -X POST http://127.0.0.1:8080/api/v1/auth/login \
  -H "Content-Type: application/json" \
  -d '{"username":"admin","password":"testpass"}')"
API_TOKEN="$(echo "$LOGIN" | sed -n 's/.*"access_token":"\([^"]*\)".*/\1/p')"
[[ -n "$API_TOKEN" ]] || die "failed to obtain JWT access_token"

echo ""
echo "==> GET /api/v1/antiddos (expect enabled after nginx bootstrap)"
CFG_JSON="$(curl_api GET /api/v1/antiddos)"
echo "$CFG_JSON" | grep -q '"enabled":true' || die "expected config.enabled=true after bootstrap"
echo "ok: antiddos enabled in API config"

echo ""
echo "==> POST /api/v1/antiddos/disable then /enable (API apply path)"
DISABLE_RES="$(curl_api POST /api/v1/antiddos/disable)"
echo "$DISABLE_RES" | grep -q '"ok":true' || die "disable apply failed: $DISABLE_RES"
reload_nginx

ENABLE_RES="$(curl_api POST /api/v1/antiddos/enable)"
echo "$ENABLE_RES" | grep -q '"ok":true' || die "enable apply failed: $ENABLE_RES"
reload_nginx

echo ""
echo "==> GET /api/v1/antiddos/stats"
STATS_JSON="$(curl_api GET /api/v1/antiddos/stats)"
echo "$STATS_JSON" | grep -q '"fail2ban_jail"' || die "unexpected stats response: $STATS_JSON"
# nft_table_present reflects control-api host; in Docker e2e nft rules run in nginx.
"${COMPOSE[@]}" exec -T nginx nft list table inet pirate_antiddos >/dev/null \
  || die "nft table missing in nginx after API enable"
echo "ok: stats API reachable; nft verified in nginx container"

echo ""
echo "==> Load harness (EXPECT_RATE_LIMIT=1)"
"${COMPOSE[@]}" --profile anti-ddos run --rm anti-ddos-runner

echo ""
echo "OK: verify-antiddos-docker finished (project: $PROJECT)"
echo "Teardown: COMPOSE_PROJECT_NAME=$PROJECT ./scripts/verify-antiddos-docker.sh --down"
