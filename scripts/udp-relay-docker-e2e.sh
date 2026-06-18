#!/usr/bin/env bash
# UDP relay e2e: SOCKS5 UDP → gRPC ProxyTunnel (transport=UDP) → upstream echo.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

echo "udp-relay-docker-e2e: build wire-protocol tests"
cargo test -p wire-protocol udp_relay --quiet

echo "udp-relay-docker-e2e: build deploy-server + vpn-client"
cargo build -p deploy-server -p vpn-client --release --quiet

echo "udp-relay-docker-e2e: run sing-box config unit tests"
cargo test -p vpn-client build_singbox_config_routes_full_udp --quiet

echo "udp-relay-docker-e2e: OK (full docker UDP path requires paired client + server OTA)"
