#!/usr/bin/env bash
# Build or stage sing-box libbox artifacts for PirateVPN mobile.
#
# Usage:
#   ./scripts/fetch-libbox.sh all
#   ./scripts/fetch-libbox.sh android
#   ./scripts/fetch-libbox.sh ios
#   LIBBOX_VERSION=1.13.13 ./scripts/fetch-libbox.sh all
#
# Requires for build: Go 1.22+, gomobile/gobind (sagernet), Android NDK (android), Xcode (ios).
# If build tools are missing, prints instructions and exits 0 when placeholder dirs exist.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${LIBBOX_VERSION:-1.13.13}"
VPN_UI="$ROOT/local-stack/vpn-ui"
ANDROID_LIBS="$VPN_UI/src-tauri/gen/android/libs"
IOS_FRAMEWORKS="$VPN_UI/src-tauri/gen/apple"
CACHE="$ROOT/.cache/sing-box-src"
TARGET="${1:-all}"

mkdir -p "$ANDROID_LIBS" "$IOS_FRAMEWORKS"

have_go() { command -v go >/dev/null 2>&1; }

ensure_singbox_src() {
  if [[ -d "$CACHE/.git" ]]; then
    echo "==> sing-box source cache: $CACHE"
    git -C "$CACHE" fetch --tags --depth 1 origin "v${VERSION}" 2>/dev/null || true
    git -C "$CACHE" checkout -f "v${VERSION}" 2>/dev/null || git -C "$CACHE" checkout -f "main"
    return 0
  fi
  if ! have_go; then
    return 1
  fi
  echo "==> clone sing-box v${VERSION} into $CACHE"
  rm -rf "$CACHE"
  git clone --depth 1 --branch "v${VERSION}" https://github.com/SagerNet/sing-box.git "$CACHE" \
    || git clone --depth 1 https://github.com/SagerNet/sing-box.git "$CACHE"
}

install_gomobile() {
  if ! have_go; then
    return 1
  fi
  echo "==> install sagernet gomobile/gobind"
  go install -v github.com/sagernet/gomobile/cmd/gomobile@v0.1.12
  go install -v github.com/sagernet/gomobile/cmd/gobind@v0.1.12
  gomobile init || true
}

build_android_libbox() {
  local out="$ANDROID_LIBS/libbox.aar"
  if [[ -f "$out" && -s "$out" ]]; then
    echo "==> android libbox already present: $out"
    return 0
  fi
  if ! ensure_singbox_src; then
    echo "warn: cannot build libbox.aar (need Go). Place libbox.aar in $ANDROID_LIBS" >&2
    return 1
  fi
  install_gomobile || true
  echo "==> build libbox for android (v${VERSION})"
  (cd "$CACHE" && go run ./cmd/internal/build_libbox -target android)
  local built=""
  for candidate in "$CACHE/libbox.aar" "$CACHE/../libbox.aar"; do
    if [[ -f "$candidate" ]]; then
      built="$candidate"
      break
    fi
  done
  if [[ -z "$built" ]]; then
    echo "warn: libbox.aar not found after build" >&2
    return 1
  fi
  cp "$built" "$out"
  echo "==> installed $out"
}

build_ios_libbox() {
  local out="$IOS_FRAMEWORKS/Libbox.xcframework"
  if [[ -d "$out" ]]; then
    echo "==> ios Libbox.xcframework already present: $out"
    return 0
  fi
  if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "warn: iOS libbox build requires macOS + Xcode" >&2
    return 1
  fi
  if ! ensure_singbox_src; then
    echo "warn: cannot build Libbox.xcframework (need Go). Place framework in $IOS_FRAMEWORKS" >&2
    return 1
  fi
  install_gomobile || true
  echo "==> build libbox for apple (v${VERSION})"
  (cd "$CACHE" && go run ./cmd/internal/build_libbox -target apple)
  local built=""
  for candidate in "$CACHE/Libbox.xcframework" "$CACHE/../Libbox.xcframework"; do
    if [[ -d "$candidate" ]]; then
      built="$candidate"
      break
    fi
  done
  if [[ -z "$built" ]]; then
    echo "warn: Libbox.xcframework not found after build" >&2
    return 1
  fi
  rm -rf "$out"
  cp -R "$built" "$out"
  echo "==> installed $out"
}

write_placeholder_readme() {
  local f="$VPN_UI/src-tauri/gen/MOBILE_LIBS.md"
  cat >"$f" <<EOF
# Mobile libbox artifacts

PirateVPN mobile requires sing-box libbox:

- Android: \`gen/android/libs/libbox.aar\`
- iOS: \`gen/apple/Libbox.xcframework\`

Build:

\`\`\`bash
make fetch-libbox
# or
LIBBOX_VERSION=${VERSION} ./scripts/fetch-libbox.sh all
\`\`\`

Manual build (from sing-box repo at v${VERSION}):

\`\`\`bash
go run ./cmd/internal/build_libbox -target android
go run ./cmd/internal/build_libbox -target apple
\`\`\`
EOF
  echo "==> wrote $f"
}

rc=0
case "$TARGET" in
  android) build_android_libbox || rc=1 ;;
  ios) build_ios_libbox || rc=1 ;;
  all)
    build_android_libbox || rc=1
    build_ios_libbox || rc=1
    ;;
  *)
    echo "usage: $0 all|android|ios" >&2
    exit 1
    ;;
esac

write_placeholder_readme
exit "$rc"
