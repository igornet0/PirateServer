#!/usr/bin/env bash
# Release artifacts for PirateVPN Tauri app (local-stack/vpn-ui).
#
# Usage: ./scripts/build-vpn-ui-dist.sh macos-tgz|macos-dmg|linux-tgz|windows-zip|ios-ipa|android-apk
# Env: ARCH=amd64|arm64, CARGO_TARGET_DIR
#
# Windows cross (Darwin/Linux): clang + cargo-xwin + NSIS (makensis) + llvm-rc.
# Do not pass --bundles nsis on Unix hosts — default Windows target bundle set still produces NSIS.
set -euo pipefail

MODE="${1:?usage: $0 macos-tgz|macos-dmg|linux-tgz|windows-zip|ios-ipa|android-apk}"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$REPO_ROOT/target}"
VPN_UI="$REPO_ROOT/local-stack/vpn-ui"
SINGBOX_DEST="$VPN_UI/src-tauri/bundled/cli/sing-box"
DIST_ARTIFACT_PREFIX="pirate-vpn-ui"
WIN_EXE="pirate-vpn-ui.exe"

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

sync_pkg_version() {
  local file="$1"
  local field="${2:-version}"
  if [[ -f "$file" ]]; then
    if [[ "$file" == *.toml ]]; then
      sed -i.bak "s/^version = \".*\"/version = \"$REL\"/" "$file" && rm -f "${file}.bak"
    elif [[ "$file" == package.json ]]; then
      node -e "const fs=require('fs');const p='$file';const j=JSON.parse(fs.readFileSync(p,'utf8'));j.version='$REL';fs.writeFileSync(p,JSON.stringify(j,null,2)+'\n');"
    fi
  fi
}

echo "==> sync PirateVPN package versions to $REL"
sync_pkg_version "$VPN_UI/package.json"
sync_pkg_version "$VPN_UI/src-tauri/Cargo.toml"
sync_pkg_version "$REPO_ROOT/local-stack/vpn-app/Cargo.toml"
sync_pkg_version "$REPO_ROOT/local-stack/vpn-client/Cargo.toml"
chmod +x "$REPO_ROOT/local-stack/vpn-app/resources/updater/"*.sh 2>/dev/null || true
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

ensure_npm_deps() {
  ( cd "$VPN_UI" && npm install )
}

ensure_libbox() {
  chmod +x scripts/fetch-libbox.sh
  ./scripts/fetch-libbox.sh all || true
}

ensure_mobile_core() {
  local target="$1"
  echo "==> cargo build vpn-mobile-core target=$target"
  ( cd "$REPO_ROOT" && cargo build -p vpn-mobile-core --release --target "$target" )
}

ensure_singbox() {
  local platform="${1:-auto}"
  if [[ -f "$SINGBOX_DEST" && -s "$SINGBOX_DEST" ]]; then
    return 0
  fi
  echo "==> fetch sing-box for bundled resources (platform=$platform)"
  chmod +x scripts/fetch-sing-box.sh
  PLATFORM="$platform" SINGBOX_OUT="$SINGBOX_DEST" ARCH="$ARCH_N" ./scripts/fetch-sing-box.sh
}

tunnel_worker_paths() {
  local target="$1"
  local bin_name="pirate-vpn-tunnel-worker"
  local worker_name="$bin_name"
  if [[ "$target" == *-pc-windows-* ]]; then
    worker_name="${worker_name}.exe"
  fi
  # One line: macOS bash 3.2 `read` only consumes the first line from a here-string.
  printf '%s %s\n' "$bin_name" "$worker_name"
}

ensure_tunnel_worker() {
  local target="$1"
  local bin_name worker_name worker_dest worker_src
  read -r bin_name worker_name < <(tunnel_worker_paths "$target")
  worker_dest="$VPN_UI/src-tauri/bundled/cli/$worker_name"
  echo "==> cargo build $worker_name target=$target"
  ( cd "$REPO_ROOT" && cargo build -p pirate-vpn-app --bin "$bin_name" --release --target "$target" )
  worker_src="$CARGO_TARGET_DIR/$target/release/$worker_name"
  [[ -f "$worker_src" ]] || { echo "error: missing $worker_src" >&2; exit 1; }
  mkdir -p "$(dirname "$worker_dest")"
  cp -f "$worker_src" "$worker_dest"
  chmod +x "$worker_dest"
}

ensure_clang_for_win_cross() {
  local p
  for p in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin; do
    if [[ -x "$p/clang" ]]; then
      export PATH="$p:$PATH"
      return 0
    fi
  done
  if command -v clang >/dev/null 2>&1; then
    return 0
  fi
  echo "error: clang not in PATH (required for cargo-xwin Windows cross-build)." >&2
  echo "  macOS: xcode-select --install  or  brew install llvm" >&2
  echo "  Linux: sudo apt install clang" >&2
  exit 1
}

ensure_cargo_xwin() {
  if cargo xwin --help >/dev/null 2>&1; then
    return 0
  fi
  if [[ -n "${PIRATE_SKIP_CARGO_XWIN_INSTALL:-}" ]]; then
    echo "error: cargo-xwin not found; install: cargo install --locked cargo-xwin" >&2
    exit 1
  fi
  echo "==> installing cargo-xwin (Windows MSVC SDK; Microsoft license applies)"
  cargo install --locked cargo-xwin
}

ensure_makensis_for_win_cross() {
  if command -v makensis >/dev/null 2>&1; then
    return 0
  fi
  echo "error: makensis (NSIS) not in PATH — required for Windows installer cross-build." >&2
  echo "  macOS: brew install nsis" >&2
  echo "  Linux: sudo apt install nsis" >&2
  exit 1
}

ensure_llvm_rc_for_win_cross() {
  if command -v llvm-rc >/dev/null 2>&1; then
    return 0
  fi
  local p
  for p in /opt/homebrew/opt/llvm/bin /usr/local/opt/llvm/bin; do
    if [[ -x "$p/llvm-rc" ]]; then
      export PATH="$p:$PATH"
      return 0
    fi
  done
  echo "error: llvm-rc not in PATH — required for Windows resources (tauri-winres) when cross-building." >&2
  echo "  macOS: brew install llvm" >&2
  echo "  Linux: sudo apt install llvm" >&2
  exit 1
}

prepare_windows_cross_nsis_build() {
  ensure_clang_for_win_cross
  ensure_llvm_rc_for_win_cross
  rustup component add llvm-tools >/dev/null 2>&1 || true
  ensure_cargo_xwin
  ensure_makensis_for_win_cross
  export XWIN_CROSS_COMPILER="clang"
}

ensure_tunnel_worker_win_cross() {
  local target="$1"
  local bin_name worker_name worker_dest worker_src
  read -r bin_name worker_name < <(tunnel_worker_paths "$target")
  worker_dest="$VPN_UI/src-tauri/bundled/cli/$worker_name"
  export XWIN_CROSS_COMPILER="clang"
  echo "==> cargo xwin build $worker_name target=$target"
  ( cd "$REPO_ROOT" && cargo xwin build -p pirate-vpn-app --bin "$bin_name" --release --target "$target" )
  worker_src="$CARGO_TARGET_DIR/$target/release/$worker_name"
  [[ -f "$worker_src" ]] || { echo "error: missing $worker_src" >&2; exit 1; }
  mkdir -p "$(dirname "$worker_dest")"
  cp -f "$worker_src" "$worker_dest"
  chmod +x "$worker_dest"
}

tauri_cfg_version() {
  printf '{"version":"%s"}' "$REL"
}

run_tauri_build() {
  local target="$1"
  shift
  ( cd "$VPN_UI" && npx tauri build --ci --target "$target" --config "$(tauri_cfg_version)" "$@" )
}

run_tauri_build_win_cross() {
  local target="$1"
  shift
  export XWIN_CROSS_COMPILER="clang"
  ( cd "$VPN_UI" && npx tauri build --ci --runner cargo-xwin --target "$target" --config "$(tauri_cfg_version)" "$@" )
}

bundle_win_nsis_dir() {
  local target="$1"
  echo "$CARGO_TARGET_DIR/$target/release/bundle/nsis"
}

package_win_nsis_or_exe_into_zip() {
  local TARGET="$1"
  local OUT_ZIP="$2"
  local NSIS_DIR SETUP
  NSIS_DIR="$(bundle_win_nsis_dir "$TARGET")"
  SETUP="$(find "$NSIS_DIR" -maxdepth 1 -name '*setup.exe' -print | head -n 1 || true)"
  rm -f "$OUT_ZIP"
  if [[ -n "$SETUP" && -f "$SETUP" ]]; then
    ( cd "$NSIS_DIR" && zip -q "$OUT_ZIP" "$(basename "$SETUP")" )
  else
    local BIN_DIR="$CARGO_TARGET_DIR/$TARGET/release"
    if [[ ! -f "$BIN_DIR/$WIN_EXE" ]]; then
      echo "error: missing NSIS setup under $NSIS_DIR and no $BIN_DIR/$WIN_EXE" >&2
      exit 1
    fi
    (
      cd "$BIN_DIR"
      zip -q "$OUT_ZIP" "$WIN_EXE" *.dll 2>/dev/null || zip -q "$OUT_ZIP" "$WIN_EXE"
    )
  fi
}

bundle_macos_app_dir() {
  echo "$CARGO_TARGET_DIR/$1/release/bundle/macos"
}

bundle_macos_dmg_dir() {
  echo "$CARGO_TARGET_DIR/$1/release/bundle/dmg"
}

export VITE_APP_RELEASE="$REL"
ensure_npm_deps

case "$MODE" in
  macos-tgz)
    is_darwin || { echo "error: macOS bundle requires Darwin" >&2; exit 1; }
    ensure_singbox darwin
    TARGET="$(rust_triple_mac)"
    rustup_target_add "$TARGET"
    ensure_tunnel_worker "$TARGET"
    echo "==> tauri build (app) target=$TARGET"
    run_tauri_build "$TARGET" --bundles app
    MAC_DIR="$(bundle_macos_app_dir "$TARGET")"
    APP_PATH="$(find "$MAC_DIR" -maxdepth 1 -name '*.app' -print | head -n 1 || true)"
    [[ -n "$APP_PATH" && -d "$APP_PATH" ]] || { echo "error: no .app under $MAC_DIR" >&2; exit 1; }
    OUT_TGZ="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-macos-${ARCH_N}-${REL}-${DATE_TAG}.tar.gz"
    rm -f "$OUT_TGZ"
    export COPYFILE_DISABLE=1
    tar -czf "$OUT_TGZ" -C "$MAC_DIR" "$(basename "$APP_PATH")"
    echo "Done: $OUT_TGZ"
    ;;

  macos-dmg)
    is_darwin || { echo "error: macOS DMG requires Darwin" >&2; exit 1; }
    ensure_singbox darwin
    TARGET="$(rust_triple_mac)"
    rustup_target_add "$TARGET"
    ensure_tunnel_worker "$TARGET"
    echo "==> tauri build (dmg) target=$TARGET"
    run_tauri_build "$TARGET" --bundles dmg
    DMG_DIR="$(bundle_macos_dmg_dir "$TARGET")"
    DMG_SRC="$(find "$DMG_DIR" -maxdepth 1 -name '*.dmg' -print | head -n 1 || true)"
    [[ -n "$DMG_SRC" && -f "$DMG_SRC" ]] || { echo "error: no .dmg under $DMG_DIR" >&2; exit 1; }
    OUT_DMG="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-macos-${ARCH_N}-${REL}-${DATE_TAG}.dmg"
    rm -f "$OUT_DMG"
    cp -f "$DMG_SRC" "$OUT_DMG"
    echo "Done: $OUT_DMG"
    ;;

  linux-tgz)
    is_linux || {
      echo "error: Linux bundle — run on Linux (or extend with Docker like build-desktop-client-dist.sh)" >&2
      exit 1
    }
    ensure_singbox linux
    TARGET="$(rust_triple_linux)"
    rustup_target_add "$TARGET"
    ensure_tunnel_worker "$TARGET"
    echo "==> tauri build (deb) target=$TARGET"
    run_tauri_build "$TARGET" --bundles deb
    DEB_DIR="$CARGO_TARGET_DIR/$TARGET/release/bundle/deb"
    DEB_PATH="$(find "$DEB_DIR" -maxdepth 1 -name '*.deb' -print | head -n 1 || true)"
    [[ -n "$DEB_PATH" && -f "$DEB_PATH" ]] || { echo "error: no .deb under $DEB_DIR" >&2; exit 1; }
    OUT_TGZ="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-linux-${ARCH_N}-${REL}-${DATE_TAG}.tar.gz"
    rm -f "$OUT_TGZ"
    tar -czf "$OUT_TGZ" -C "$(dirname "$DEB_PATH")" "$(basename "$DEB_PATH")"
    echo "Done: $OUT_TGZ"
    ;;

  windows-zip)
    ensure_singbox windows
    TARGET="$(rust_triple_win)"
    rustup_target_add "$TARGET"
    if is_windows_shell; then
      ensure_tunnel_worker "$TARGET"
      echo "==> tauri build (nsis → zip) target=$TARGET version=$REL"
      run_tauri_build "$TARGET" --bundles nsis
    elif host_unix_for_win_cross; then
      prepare_windows_cross_nsis_build
      ensure_tunnel_worker_win_cross "$TARGET"
      echo "==> tauri cross-build (cargo-xwin + NSIS → zip) target=$TARGET version=$REL"
      run_tauri_build_win_cross "$TARGET"
    else
      echo "error: Windows installer ZIP — run on Windows, macOS, or Linux." >&2
      exit 1
    fi
    OUT_ZIP="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-windows-${ARCH_N}-${REL}-${DATE_TAG}.zip"
    package_win_nsis_or_exe_into_zip "$TARGET" "$OUT_ZIP"
    echo "Done: $OUT_ZIP"
    ;;

  ios-ipa)
    is_darwin || { echo "error: iOS IPA build requires macOS + Xcode" >&2; exit 1; }
    ensure_libbox
    TARGET="aarch64-apple-ios"
    rustup_target_add "$TARGET"
    ensure_mobile_core "$TARGET"
    echo "==> tauri ios build"
    ( cd "$VPN_UI" && npx tauri ios build --ci )
    IPA_DIR="$CARGO_TARGET_DIR/$TARGET/release/bundle/ios"
    IPA_SRC="$(find "$IPA_DIR" -maxdepth 2 -name '*.ipa' -print | head -n 1 || true)"
    if [[ -z "$IPA_SRC" || ! -f "$IPA_SRC" ]]; then
      APP_DIR="$(find "$IPA_DIR" -maxdepth 2 -name '*.app' -print | head -n 1 || true)"
      if [[ -n "$APP_DIR" && -d "$APP_DIR" ]]; then
        OUT_TGZ="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-ios-arm64-${REL}-${DATE_TAG}.tar.gz"
        rm -f "$OUT_TGZ"
        tar -czf "$OUT_TGZ" -C "$(dirname "$APP_DIR")" "$(basename "$APP_DIR")"
        echo "Done (app tarball, no IPA): $OUT_TGZ"
        exit 0
      fi
      echo "error: no .ipa or .app under $IPA_DIR" >&2
      exit 1
    fi
    OUT_IPA="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-ios-arm64-${REL}-${DATE_TAG}.ipa"
    rm -f "$OUT_IPA"
    cp -f "$IPA_SRC" "$OUT_IPA"
    echo "Done: $OUT_IPA"
    ;;

  android-apk)
    ensure_libbox
    TARGET="aarch64-linux-android"
    rustup_target_add "$TARGET"
    ensure_mobile_core "$TARGET"
    echo "==> tauri android build (apk)"
    ( cd "$VPN_UI" && npx tauri android build --ci --apk true )
    APK_DIR="$CARGO_TARGET_DIR/$TARGET/release/bundle/android"
    APK_SRC="$(find "$APK_DIR" -maxdepth 3 -name '*.apk' -print | head -n 1 || true)"
    [[ -n "$APK_SRC" && -f "$APK_SRC" ]] || { echo "error: no .apk under $APK_DIR" >&2; exit 1; }
    OUT_APK="$DIST_DIR/${DIST_ARTIFACT_PREFIX}-android-arm64-${REL}-${DATE_TAG}.apk"
    rm -f "$OUT_APK"
    cp -f "$APK_SRC" "$OUT_APK"
    echo "Done: $OUT_APK"
    ;;

  *)
    echo "unknown mode: $MODE" >&2
    exit 2
    ;;
esac
