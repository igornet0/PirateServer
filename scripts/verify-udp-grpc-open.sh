#!/usr/bin/env bash
# Verify UDP relay: unit tests + optional live gRPC ProxyOpen (transport=UDP).
#
# Usage:
#   ./scripts/verify-udp-grpc-open.sh
#   PIRATE_ENDPOINT=https://shop.example.com/3lr2ey6ocz ./scripts/verify-udp-grpc-open.sh --live
#
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

LIVE=0
for arg in "$@"; do
  case "$arg" in
    --live) LIVE=1 ;;
  esac
done

echo "==> wire-protocol + sing-box UDP config tests"
"$ROOT/scripts/udp-relay-docker-e2e.sh"

if [[ "$LIVE" == "1" ]]; then
  : "${PIRATE_ENDPOINT:?set PIRATE_ENDPOINT for --live}"
  echo "==> live gRPC UDP open probe → $PIRATE_ENDPOINT"
  cargo test -p deploy-client --test udp_live_open -- --ignored --nocapture
else
  echo "==> skip live probe (pass --live and PIRATE_ENDPOINT to test deploy-server UDP open)"
fi

echo "verify-udp-grpc-open: OK"
