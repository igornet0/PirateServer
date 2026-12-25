#!/usr/bin/env bash
# Verify deploy-server in a Linux server-stack bundle includes UDP relay code.
#
# Usage: ./scripts/verify-deploy-server-bundle.sh path/to/pirate-linux-amd64-*.tar.gz
set -euo pipefail

BUNDLE="${1:?usage: $0 bundle.tar.gz}"
if [[ ! -f "$BUNDLE" ]]; then
  echo "error: not a file: $BUNDLE" >&2
  exit 1
fi

case "$BUNDLE" in
  *aarch64*|*arm64*) STAGE_PREFIX="pirate-linux-aarch64" ;;
  *) STAGE_PREFIX="pirate-linux-amd64" ;;
esac

BIN_PATH="$STAGE_PREFIX/bin/deploy-server"
MANIFEST_PATH="$STAGE_PREFIX/server-stack-manifest.json"

if ! tar -tzf "$BUNDLE" "$BIN_PATH" >/dev/null 2>&1; then
  echo "error: $BUNDLE missing $BIN_PATH" >&2
  exit 1
fi

set +o pipefail
if ! tar -xOf "$BUNDLE" "$BIN_PATH" | strings | grep -qE 'UDP relay disabled on server|server-stack/server/src/udp_relay\.rs|DEPLOY_PROXY_UDP_IDLE_TIMEOUT_SEC'; then
  set -o pipefail
  echo "FAIL: deploy-server in bundle lacks UDP relay code (stale docker cache?)" >&2
  echo "hint: rm -rf target/x86_64-unknown-linux-gnu/release/deploy-server && make dist-linux" >&2
  exit 1
fi
set -o pipefail

if tar -tzf "$BUNDLE" "$MANIFEST_PATH" >/dev/null 2>&1; then
  MANIFEST="$(tar -xOf "$BUNDLE" "$MANIFEST_PATH")"
  DS_VER="$(echo "$MANIFEST" | awk -F'"' '/"deploy_server"/ {print $4; exit}')"
  GIT="$(echo "$MANIFEST" | awk -F'"' '/"git"/ {print $4; exit}')"
  echo "manifest: deploy_server=$DS_VER git=$GIT"
  ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
  EXPECT_DS="$(awk -F '"' '/^version/ {print $2; exit}' "$ROOT/server-stack/server/Cargo.toml")"
  if [[ "$DS_VER" != "$EXPECT_DS" ]]; then
    echo "WARN: manifest deploy_server=$DS_VER (expected $EXPECT_DS from Cargo.toml)" >&2
  fi
fi

echo "OK: bundle contains UDP-capable deploy-server ($BUNDLE)"
