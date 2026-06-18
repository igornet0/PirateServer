#!/usr/bin/env bash
# Docker integration: parallel ProxyTunnel boards must not multiply active_ms in DB.
#
# Usage (repo root):
#   ./scripts/active-time-docker-e2e.sh
# Teardown:
#   docker compose -f tests/docker/docker-compose.test.yml -f tests/docker/docker-compose.active-time-e2e.yml down -v
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export DOCKER_E2E_CONTROL_API_PORT="${DOCKER_E2E_CONTROL_API_PORT:-18081}"

COMPOSE=(docker compose -f tests/docker/docker-compose.test.yml -f tests/docker/docker-compose.active-time-e2e.yml)

echo "==> build / start postgres + deploy-server"
"${COMPOSE[@]}" up -d --build --quiet-build postgres deploy-server

echo "==> wait for deploy-server keys"
for _ in $(seq 1 90); do
  if "${COMPOSE[@]}" exec -T deploy-server test -f /data/.keys/server_ed25519.json 2>/dev/null; then
    break
  fi
  sleep 1
done
if ! "${COMPOSE[@]}" exec -T deploy-server test -f /data/.keys/server_ed25519.json; then
  echo "timeout: server keys missing" >&2
  exit 1
fi

echo "==> bootstrap control-api gRPC key"
"${COMPOSE[@]}" --profile active-time-e2e run --rm bootstrap-grpc-keys

echo "==> restart deploy-server (reload authorized_peers.json)"
"${COMPOSE[@]}" restart deploy-server
sleep 4

echo "==> start bench-upstream + control-api"
"${COMPOSE[@]}" up -d --quiet-build bench-upstream control-api

echo "==> wait for control-api health"
for _ in $(seq 1 90); do
  if curl -sf "http://127.0.0.1:${DOCKER_E2E_CONTROL_API_PORT}/health" | grep -q ok; then
    break
  fi
  sleep 1
done
curl -sf "http://127.0.0.1:${DOCKER_E2E_CONTROL_API_PORT}/health" | grep -q ok

echo "==> install bundle for inner runner"
BUNDLE_JSON="$("${COMPOSE[@]}" exec -T -u deploy deploy-server \
  deploy-server --root /data print-install-bundle)"
if ! echo "$BUNDLE_JSON" | jq -e . >/dev/null 2>&1; then
  echo "expected JSON install bundle" >&2
  exit 1
fi

echo "==> run parallel-tunnel active time test"
"${COMPOSE[@]}" --profile active-time-e2e run --rm \
  -e BUNDLE_JSON="$BUNDLE_JSON" \
  -e SESSION_BUDGET_SEC="${SESSION_BUDGET_SEC:-3600}" \
  -e ACTIVE_TIME_HOLD_SEC="${ACTIVE_TIME_HOLD_SEC:-70}" \
  -e ACTIVE_TIME_STREAM_SEC="${ACTIVE_TIME_STREAM_SEC:-}" \
  -e ACTIVE_TIME_MIN_MS="${ACTIVE_TIME_MIN_MS:-0}" \
  -e ACTIVE_TIME_MAX_MS="${ACTIVE_TIME_MAX_MS:-120000}" \
  -e ACTIVE_TIME_PARALLEL="${ACTIVE_TIME_PARALLEL:-3}" \
  -e ACTIVE_TIME_IDLE_SEC="${ACTIVE_TIME_IDLE_SEC:-0}" \
  active-time-runner

echo "OK: active-time docker e2e finished"
