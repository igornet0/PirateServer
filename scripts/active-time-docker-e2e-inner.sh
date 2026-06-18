#!/usr/bin/env bash
# Runs inside active-time-runner (pirate-test-runtime). Requires BUNDLE_JSON from host.
set -euo pipefail

API="${CONTROL_API_DIRECT:-http://control-api:8080}"
GRPC="${GRPC_ENDPOINT:-http://deploy-server:50051}"
HOLD_SEC="${ACTIVE_TIME_HOLD_SEC:-70}"
STREAM_SEC="${ACTIVE_TIME_STREAM_SEC:-}"
MAX_MS="${ACTIVE_TIME_MAX_MS:-120000}"
MIN_MS="${ACTIVE_TIME_MIN_MS:-0}"
BUDGET_SEC="${SESSION_BUDGET_SEC:-3600}"
PARALLEL="${ACTIVE_TIME_PARALLEL:-3}"
IDLE_AFTER_STREAM_SEC="${ACTIVE_TIME_IDLE_SEC:-0}"
export XDG_CONFIG_HOME="${XDG_CONFIG_HOME:-/tmp/pirate-active-time-test}"
CFG_DIR="$XDG_CONFIG_HOME/pirate-client"
mkdir -p "$CFG_DIR"

if [[ -z "${BUNDLE_JSON:-}" ]]; then
  echo "active-time-docker-e2e-inner: BUNDLE_JSON is not set" >&2
  exit 1
fi

echo "==> client auth (install bundle)"
echo "$BUNDLE_JSON" | client --endpoint "$GRPC" auth

PUB="$(client show-pubkey | tr -d '\n\r' | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')"
if [[ -z "$PUB" ]]; then
  echo "empty pubkey after auth" >&2
  exit 1
fi

POLICY_JSON="$(jq -n \
  --argjson budget "$BUDGET_SEC" \
  '{max_session_duration_sec: $budget, traffic_total_bytes: -1, traffic_bytes_in_limit: -1, traffic_bytes_out_limit: -1, active_idle_timeout_sec: 300, limit_duration_by_active_time: true, never_expires: false}')"

echo "==> control-api JWT (login)"
API_TOKEN="$(
  curl -sf -X POST "${API}/api/v1/auth/login" \
    -H "Content-Type: application/json" \
    -d "$(jq -n \
      --arg u "${CONTROL_API_LOGIN_USER:-admin}" \
      --arg p "${CONTROL_API_LOGIN_PASSWORD:-testpass}" \
      '{username:$u,password:$p}')" \
  | jq -r '.access_token'
)"
[[ -n "$API_TOKEN" && "$API_TOKEN" != "null" ]]

echo "==> create managed proxy session (${BUDGET_SEC}s active-time budget)"
CREATE_RESP="$(curl -sf -X POST "${API}/api/v1/proxy-sessions?project=default" \
  -H "Authorization: Bearer ${API_TOKEN}" \
  -H "Content-Type: application/json" \
  -d "$(jq -n \
    --arg lab "active-time-e2e" \
    --arg pk "$PUB" \
    --argjson pol "$POLICY_JSON" \
    '{"board_label":$lab,"policy":$pol,"recipient_client_pubkey_b64":$pk}')")"
TOK="$(echo "$CREATE_RESP" | jq -r '.session_token')"
SESSION_ID="$(echo "$CREATE_RESP" | jq -r '.session_id')"
if [[ -z "$TOK" || "$TOK" == "null" || -z "$SESSION_ID" || "$SESSION_ID" == "null" ]]; then
  echo "failed to obtain session_token / session_id" >&2
  echo "$CREATE_RESP" >&2
  exit 1
fi

jq -n --arg grpc "$GRPC" \
  '{default_board: "default", boards: {default: {enabled: true, url: $grpc}}}' >"$CFG_DIR/settings.json"

BASE_PORT=18801
PIDS=()
cleanup() {
  for pid in "${PIDS[@]:-}"; do
    kill "$pid" 2>/dev/null || true
  done
  wait 2>/dev/null || true
}
trap cleanup EXIT

echo "==> start ${PARALLEL} parallel ProxyTunnel boards"
for i in $(seq 1 "$PARALLEL"); do
  PORT=$((BASE_PORT + i - 1))
  client board --mode connect --listen "127.0.0.1:${PORT}" --endpoint "$GRPC" \
    --session-token "$TOK" --settings "$CFG_DIR/settings.json" &
  PIDS+=("$!")
done
sleep 5

CURL_OK=0
if [[ -n "$STREAM_SEC" ]]; then
  echo "==> sustained download through one tunnel (~${STREAM_SEC}s stream)"
  PORT=$BASE_PORT
  if curl -sfS -o /dev/null --max-time $((STREAM_SEC + 45)) -p \
    --proxy "http://127.0.0.1:${PORT}" \
    "http://bench-upstream:9000/stream?seconds=${STREAM_SEC}"; then
    CURL_OK=1
  fi
  HOLD_SEC="$STREAM_SEC"
  if [[ "$IDLE_AFTER_STREAM_SEC" -gt 0 ]]; then
    echo "==> idle ${IDLE_AFTER_STREAM_SEC}s (board up, no traffic — must not add active time)"
    sleep "$IDLE_AFTER_STREAM_SEC"
  fi
else
  echo "==> bursty traffic (~${HOLD_SEC}s, many short CONNECT tunnels)"
  END=$((SECONDS + HOLD_SEC))
  while [[ $SECONDS -lt $END ]]; do
    for i in $(seq 1 "$PARALLEL"); do
      PORT=$((BASE_PORT + i - 1))
      if curl -sfS -o /dev/null --max-time 15 -p \
        --proxy "http://127.0.0.1:${PORT}" \
        "http://bench-upstream:9000/size?bytes=4096"; then
        CURL_OK=$((CURL_OK + 1))
      fi
    done
    sleep 2
  done
fi

if [[ "$CURL_OK" -eq 0 ]]; then
  echo "FAIL: no successful proxied HTTP requests" >&2
  exit 1
fi

echo "==> stop parallel boards (final flush)"
cleanup
trap - EXIT
sleep 5

echo "==> GET session active_ms (list API)"
ROW="$(curl -sf "${API}/api/v1/proxy-sessions?project=default&limit=50" \
  -H "Authorization: Bearer ${API_TOKEN}" \
  | jq -c --arg sid "$SESSION_ID" '.items[] | select(.session_id == $sid)')"
if [[ -z "$ROW" ]]; then
  echo "session not found in list" >&2
  exit 1
fi
ACTIVE_MS="$(echo "$ROW" | jq -r '.active_ms // 0')"
BYTES_IN="$(echo "$ROW" | jq -r '.bytes_in // 0')"
BYTES_OUT="$(echo "$ROW" | jq -r '.bytes_out // 0')"
BUDGET_MS=$((BUDGET_SEC * 1000))
echo "active_ms=${ACTIVE_MS} bytes_in=${BYTES_IN} bytes_out=${BYTES_OUT}"
echo "budget_ms=${BUDGET_MS} hold/stream_sec=${HOLD_SEC} min=${MIN_MS} max=${MAX_MS} curl_ok=${CURL_OK}"

if [[ "$MIN_MS" -gt 0 && "$ACTIVE_MS" -lt "$MIN_MS" ]]; then
  echo "FAIL: active_ms too low (${ACTIVE_MS} < ${MIN_MS}); usage time under-counted" >&2
  echo "$ROW" | jq . >&2
  exit 1
fi

if [[ "$ACTIVE_MS" -gt "$MAX_MS" ]]; then
  echo "FAIL: active_ms too high (${ACTIVE_MS} > ${MAX_MS}); wall clock or parallel inflation" >&2
  echo "$ROW" | jq . >&2
  exit 1
fi

if [[ "$ACTIVE_MS" -gt "$BUDGET_MS" ]]; then
  echo "FAIL: active_ms exceeds session budget (${ACTIVE_MS} > ${BUDGET_MS})" >&2
  echo "$ROW" | jq . >&2
  exit 1
fi

EXHAUSTED="$(echo "$ROW" | jq -r '.policy.limit_duration_by_active_time as $l | if $l then (.active_ms // 0) >= (.policy.max_session_duration_sec * 1000) else false end')"
if [[ "$EXHAUSTED" == "true" ]]; then
  echo "FAIL: session marked exhausted after short test run" >&2
  exit 1
fi

echo "OK: active_ms=${ACTIVE_MS} within [${MIN_MS}, ${MAX_MS}] for ${HOLD_SEC}s usage (${BUDGET_SEC}s budget)"
