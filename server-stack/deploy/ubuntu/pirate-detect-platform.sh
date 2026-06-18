#!/usr/bin/env bash
# Detect OS/arch for sing-box downloads and server ingress install.
# Source from install scripts: . "$(dirname "$0")/pirate-detect-platform.sh"
#
# Exports after pirate_detect_platform:
#   PIRATE_OS, PIRATE_ARCH, PIRATE_SINGBOX_TRIPLE, PIRATE_SINGBOX_ARCHIVE_EXT
#
# Optional inputs:
#   PLATFORM (auto|darwin|linux|windows), ARCH (auto|amd64|arm64)

pirate_detect_platform() {
  local uname_m
  uname_m="$(uname -m)"
  case "${ARCH:-auto}" in
  auto)
    case "$uname_m" in
    arm64 | aarch64) PIRATE_ARCH=arm64 ;;
    x86_64 | amd64) PIRATE_ARCH=amd64 ;;
    *)
      echo "pirate-detect-platform: unsupported machine: $uname_m (set ARCH=arm64|amd64)" >&2
      return 1
      ;;
    esac
    ;;
  arm64 | aarch64) PIRATE_ARCH=arm64 ;;
  amd64 | x86_64) PIRATE_ARCH=amd64 ;;
  *)
    echo "pirate-detect-platform: ARCH must be arm64 or amd64" >&2
    return 1
    ;;
  esac

  local os_raw
  os_raw="$(uname -s)"
  case "${PLATFORM:-auto}" in
  auto)
    case "$os_raw" in
    Darwin) PIRATE_OS=darwin ;;
    Linux) PIRATE_OS=linux ;;
    MINGW* | MSYS* | CYGWIN* | Windows_NT) PIRATE_OS=windows ;;
    *)
      echo "pirate-detect-platform: unsupported OS: $os_raw (set PLATFORM=darwin|linux|windows)" >&2
      return 1
      ;;
    esac
    ;;
  darwin | linux | windows) PIRATE_OS="${PLATFORM:-auto}" ;;
  *)
    echo "pirate-detect-platform: PLATFORM must be darwin, linux, or windows" >&2
    return 1
    ;;
  esac

  case "$PIRATE_OS" in
  darwin)
    if [[ "$PIRATE_ARCH" == "arm64" ]]; then
      PIRATE_SINGBOX_TRIPLE=darwin-arm64
    else
      PIRATE_SINGBOX_TRIPLE=darwin-amd64
    fi
    PIRATE_SINGBOX_ARCHIVE_EXT=tar.gz
    ;;
  linux)
    if [[ "$PIRATE_ARCH" == "arm64" ]]; then
      PIRATE_SINGBOX_TRIPLE=linux-arm64
    else
      PIRATE_SINGBOX_TRIPLE=linux-amd64
    fi
    PIRATE_SINGBOX_ARCHIVE_EXT=tar.gz
    ;;
  windows)
    if [[ "$PIRATE_ARCH" == "arm64" ]]; then
      PIRATE_SINGBOX_TRIPLE=windows-arm64
    else
      PIRATE_SINGBOX_TRIPLE=windows-amd64
    fi
    PIRATE_SINGBOX_ARCHIVE_EXT=zip
    ;;
  esac

  export PIRATE_OS PIRATE_ARCH PIRATE_SINGBOX_TRIPLE PIRATE_SINGBOX_ARCHIVE_EXT
}

# URL for sing-box release archive (version without leading v).
pirate_singbox_download_url() {
  local version="${1:?version required}"
  echo "https://github.com/Sagernet/sing-box/releases/download/v${version}/sing-box-${version}-${PIRATE_SINGBOX_TRIPLE}.${PIRATE_SINGBOX_ARCHIVE_EXT}"
}

# Require Linux (host-services ingress install).
pirate_require_linux() {
  pirate_detect_platform || return 1
  if [[ "$PIRATE_OS" != "linux" ]]; then
    echo "pirate-detect-platform: sing-box ingress host-service requires Linux (got $PIRATE_OS)" >&2
    return 1
  fi
}
