#!/usr/bin/env bash
# Release bundles for terminal-only VPN client (`pirate-vpn`).
# Usage: ./scripts/build-vpn-client-dist.sh linux-tgz|macos-tgz|macos-dmg|windows-zip
# Env: ARCH=amd64|arm64, CARGO_TARGET_DIR, PIRATE_LINUX_BUILD_NO_DOCKER=1
set -euo pipefail

MODE="${1:?usage: $0 linux-tgz|macos-tgz|macos-dmg|windows-zip}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
VPN_EXAMPLES="$REPO_ROOT/local-stack/vpn-client/examples"
DIST_ARTIFACT_PREFIX="pirate-vpn"

ARCH_RAW="${ARCH:-amd64}"
case "${ARCH_RAW,,}" in
  amd64|x86_64) ARCH_N=amd64 ;;
  arm64|aarch64) ARCH_N=arm64 ;;
  *)
    echo "error: ARCH=$ARCH_RAW — expected amd64 or arm64" >&2
    exit 1
    ;;
esac

REL="$("$REPO_ROOT/scripts/read-version.sh")"
DATE_TAG="$(date +%Y%m%d)"
DIST_DIR="$REPO_ROOT/dist"
mkdir -p "$DIST_DIR"

rust_triple_mac() {
  case "$ARCH_N" in
    amd64) echo "x86_64-apple-darwin" ;;
    arm64) echo "aarch64-apple-darwin" ;;
  esac
}

rust_triple_win() {
  case "$ARCH_N" in
    amd64) echo "x86_64-pc-windows-msvc" ;;
    arm64) echo "aarch64-pc-windows-msvc" ;;
  esac
}

rust_triple_linux() {
  case "$ARCH_N" in
    amd64) echo "x86_64-unknown-linux-gnu" ;;
    arm64) echo "aarch64-unknown-linux-gnu" ;;
  esac
}

is_darwin() { [[ "$(uname -s)" == "Darwin" ]]; }
is_linux() { [[ "$(uname -s)" == "Linux" ]]; }

is_windows_shell() {
  case "$(uname -s)" in
    MINGW* | MSYS* | CYGWIN*) return 0 ;;
  esac
  return 1
}

host_unix_for_win_cross() {
  is_darwin || is_linux
}

rustup_target_add() {
  rustup target add "$1" >/dev/null 2>&1 || true
}

pirate_vpn_release_path() {
  local target="$1"
  if [[ "$target" == *-pc-windows-* ]]; then
    echo "$CARGO_TARGET_DIR/$target/release/pirate-vpn.exe"
  else
    echo "$CARGO_TARGET_DIR/$target/release/pirate-vpn"
  fi
}

build_pirate_vpn_release() {
  local target="$1"
  echo "==> cargo build pirate-vpn target=$target"
  ( cd "$REPO_ROOT" && cargo build -p vpn-client --bin pirate-vpn --release --target "$target" )
  local bin
  bin="$(pirate_vpn_release_path "$target")"
  [[ -f "$bin" ]] || { echo "error: missing $bin" >&2; exit 1; }
}

ensure_clang_for_win_cross() {
  local p
  for p in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin; do
    if [[ -x "$p/clang" ]]; then
      export PATH="$p:$PATH"
      return 0
    fi
  done
  command -v clang >/dev/null 2>&1 || {
    echo "error: clang required for Windows cross-build" >&2
    exit 1
  }
}

ensure_cargo_xwin() {
  if cargo xwin --help >/dev/null 2>&1; then
    return 0
  fi
  echo "error: cargo-xwin not found; cargo install --locked cargo-xwin" >&2
  exit 1
}

build_pirate_vpn_win_cross() {
  local target="$1"
  ensure_clang_for_win_cross
  ensure_cargo_xwin
  export XWIN_CROSS_COMPILER=clang
  echo "==> cargo xwin build pirate-vpn target=$target"
  ( cd "$REPO_ROOT" && cargo xwin build -p vpn-client --bin pirate-vpn --release --target "$target" )
}

write_bundle_readme() {
  local dest="$1"
  cat >"$dest" <<EOF
Pirate VPN client (terminal-only) v${REL}
=========================================

1. Install CLI to PATH (macOS):

   ./install.sh

   Or manually: sudo install -m 0755 bin/pirate-vpn /usr/local/bin/pirate-vpn

2. Admin gives you a JSON bundle {id, url, key, auth?}:

   pirate-vpn auth '<json>'

3. Connect (sing-box TUN; requires root/admin on macOS/Linux):

   sudo -E HOME="\$HOME" pirate-vpn board --settings ~/pirate-vpn.conf --url https://YOUR_BOOTSTRAP_HOST/ID

Examples in examples/ — copy pirate-vpn-full.conf to ~/pirate-vpn.conf.

sing-box is external: set PIRATE_SINGBOX_PATH or run scripts/fetch-sing-box.sh from the repo.

Config dir: ~/.config/pirate-client/ (identity.json, connection.json, settings.json).
EOF
}

stage_vpn_bundle() {
  local stage="$1"
  local target="$2"
  local bin
  bin="$(pirate_vpn_release_path "$target")"
  mkdir -p "$stage/bin" "$stage/examples"
  cp -f "$bin" "$stage/bin/"
  chmod +x "$stage/bin/"*
  cp -f "$REPO_ROOT/scripts/install-pirate-vpn-macos.sh" "$stage/install.sh"
  chmod +x "$stage/install.sh"
  cp -f "$VPN_EXAMPLES"/pirate-vpn-full.conf "$VPN_EXAMPLES"/pirate-vpn-rf.conf "$VPN_EXAMPLES"/pirate-vpn-stealth-shop.conf "$stage/examples/" 2>/dev/null || true
  cp -f "$VPN_EXAMPLES"/pirate-vpn-create-stealth.template.json "$stage/examples/" 2>/dev/null || true
  cp -f "$VPN_EXAMPLES"/pirate-board-full.sh "$VPN_EXAMPLES"/pirate-board-rf.sh "$stage/examples/" 2>/dev/null || true
  echo "$REL" >"$stage/VERSION"
  write_bundle_readme "$stage/README.txt"
}

docker_linux_platform_for_arch() {
  case "$ARCH_N" in
    amd64) echo "linux/amd64" ;;
    arm64) echo "linux/arm64" ;;
  esac
}

linux_tgz_via_docker() {
  local platform image
  platform="$(docker_linux_platform_for_arch)"
  image="${PIRATE_LINUX_VPN_BUILD_IMAGE:-rust:bookworm}"
  command -v docker >/dev/null 2>&1 || {
    echo "error: Linux bundle on macOS needs Docker" >&2
    exit 1
  }
  echo "==> Linux VPN build via Docker ($image, $platform)"
  docker run --rm -i \
    --platform "$platform" \
    -v "$REPO_ROOT:/work" \
    -w /work \
    -e ARCH="$ARCH_N" \
    -e CARGO_TARGET_DIR=/work/target \
    -e PIRATE_LINUX_BUILD_NO_DOCKER=1 \
    "$image" \
    bash -s <<'DOCKER'
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends pkg-config libssl-dev ca-certificates
chmod +x scripts/build-vpn-client-dist.sh scripts/read-version.sh
./scripts/build-vpn-client-dist.sh linux-tgz
DOCKER
}

case "$MODE" in
  linux-tgz)
    if is_darwin && [[ -z "${PIRATE_LINUX_BUILD_NO_DOCKER:-}" ]]; then
      linux_tgz_via_docker
      exit 0
    fi
    is_linux || {
      echo "error: Linux bundle — run on Linux or macOS+Docker" >&2
      exit 1
    }
    TARGET="$(rust_triple_linux)"
    rustup_target_add "$TARGET"
    build_pirate_vpn_release "$TARGET"
    OUT_TGZ="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-linux-${ARCH_N}-${REL}-${DATE_TAG}.tar.gz"
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/pirate-vpn-linux.XXXXXX")"
    trap 'rm -rf "$STAGE"' EXIT
    stage_vpn_bundle "$STAGE" "$TARGET"
    rm -f "$OUT_TGZ"
    tar -czf "$OUT_TGZ" -C "$STAGE" .
    echo "Done: $OUT_TGZ"
    ;;

  macos-tgz)
    is_darwin || {
      echo "error: macOS bundle — run on Darwin" >&2
      exit 1
    }
    TARGET="$(rust_triple_mac)"
    rustup_target_add "$TARGET"
    build_pirate_vpn_release "$TARGET"
    OUT_TGZ="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-macos-${ARCH_N}-${REL}-${DATE_TAG}.tar.gz"
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/pirate-vpn-macos.XXXXXX")"
    trap 'rm -rf "$STAGE"' EXIT
    export COPYFILE_DISABLE=1
    stage_vpn_bundle "$STAGE" "$TARGET"
    rm -f "$OUT_TGZ"
    tar -czf "$OUT_TGZ" -C "$STAGE" .
    echo "Done: $OUT_TGZ"
    ;;

  macos-dmg)
    is_darwin || {
      echo "error: macOS DMG — run on Darwin" >&2
      exit 1
    }
    command -v hdiutil >/dev/null 2>&1 || {
      echo "error: hdiutil not found" >&2
      exit 1
    }
    TARGET="$(rust_triple_mac)"
    rustup_target_add "$TARGET"
    build_pirate_vpn_release "$TARGET"
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/pirate-vpn-dmg.XXXXXX")"
    trap 'rm -rf "$STAGE"' EXIT
    stage_vpn_bundle "$STAGE" "$TARGET"
    OUT_DMG="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-macos-${ARCH_N}-${REL}-${DATE_TAG}.dmg"
    rm -f "$OUT_DMG"
    hdiutil create -volname "Pirate VPN" -srcfolder "$STAGE" -ov -format UDZO "$OUT_DMG" >/dev/null
    echo "Done: $OUT_DMG"
    ;;

  windows-zip)
    TARGET="$(rust_triple_win)"
    rustup_target_add "$TARGET"
    if is_windows_shell; then
      build_pirate_vpn_release "$TARGET"
    elif host_unix_for_win_cross; then
      build_pirate_vpn_win_cross "$TARGET"
    else
      echo "error: unsupported host for Windows zip" >&2
      exit 1
    fi
    OUT_ZIP="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-windows-${ARCH_N}-${REL}-${DATE_TAG}.zip"
    STAGE="$(mktemp -d "${TMPDIR:-/tmp}/pirate-vpn-win.XXXXXX")"
    trap 'rm -rf "$STAGE"' EXIT
    stage_vpn_bundle "$STAGE" "$TARGET"
    rm -f "$OUT_ZIP"
    ( cd "$STAGE" && zip -qr "$OUT_ZIP" . )
    echo "Done: $OUT_ZIP"
    ;;

  *)
    echo "error: unknown mode $MODE" >&2
    exit 1
    ;;
esac
