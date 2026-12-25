#!/usr/bin/env bash
# Install sing-box + enable pirate-sing-box ingress (public VLESS/VMess listeners from DB).
# Requires ingress-manager from server-stack OTA bundle.
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=pirate-detect-platform.sh
. "$DIR/pirate-detect-platform.sh"
pirate_require_linux

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq curl ca-certificates openssl

bash "$DIR/pirate-ensure-ingress-env.sh"

# shellcheck disable=SC1090
set -a
# shellcheck source=pirate-ensure-ingress-env.sh
. /etc/pirate-ingress.env
set +a

VERSION="${PIRATE_SINGBOX_VERSION:-1.13.13}"
URL="$(pirate_singbox_download_url "$VERSION")"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

echo "==> fetch sing-box v${VERSION} (${PIRATE_SINGBOX_TRIPLE})"
ARCHIVE="sing-box-${VERSION}-${PIRATE_SINGBOX_TRIPLE}.tar.gz"
curl -fsSL "$URL" -o "$TMP/$ARCHIVE"
tar -xzf "$TMP/$ARCHIVE" -C "$TMP"
BIN="$TMP/sing-box-${VERSION}-${PIRATE_SINGBOX_TRIPLE}/sing-box"
if [[ ! -f "$BIN" ]]; then
  for d in "$TMP"/sing-box-*; do
    if [[ -f "$d/sing-box" ]]; then
      BIN="$d/sing-box"
      break
    fi
  done
fi
[[ -f "$BIN" ]] || {
  echo "install-sing-box-ingress: sing-box binary not found in archive" >&2
  exit 1
}
install -m 0755 "$BIN" /usr/local/bin/sing-box

[[ -x /usr/local/bin/ingress-manager ]] || {
  echo "install-sing-box-ingress: /usr/local/bin/ingress-manager missing" >&2
  echo "hint: update server-stack via Pirate Client OTA, then retry Install in Services tab" >&2
  exit 1
}

UNIT=/etc/systemd/system/pirate-sing-box.service
if [[ ! -f "$UNIT" ]]; then
  if [[ -f "$DIR/pirate-sing-box.service" ]]; then
    install -m 0644 "$DIR/pirate-sing-box.service" "$UNIT"
  else
    echo "install-sing-box-ingress: ${UNIT} missing (update server-stack OTA first)" >&2
    exit 1
  fi
fi

mkdir -p /etc/sing-box/certs
chmod 750 /etc/sing-box
chmod 750 /etc/sing-box/certs
chown root:pirate /etc/sing-box /etc/sing-box/certs 2>/dev/null || true

systemctl daemon-reload
bash "$DIR/pirate-ingress-capacity-sysctl.sh" || true
bash "$DIR/pirate-ingress-reload.sh"
systemctl enable --now pirate-sing-box.service
if [[ -x /usr/local/lib/pirate/pirate-ingress-firewall.sh ]]; then
  /usr/local/lib/pirate/pirate-ingress-firewall.sh || true
fi
if [[ -x /usr/local/bin/ingress-stats-sync ]]; then
  bash "$DIR/pirate-install-ingress-stats.sh"
else
  echo "install-sing-box-ingress: ingress-stats-sync not in bundle yet — traffic metering after OTA + pirate-install-ingress-stats.sh"
fi

echo "install-sing-box-ingress: sing-box $(/usr/local/bin/sing-box version 2>/dev/null | head -1 || echo installed)"
if systemctl is-enabled --quiet pirate-ingress-stats.timer 2>/dev/null; then
  echo "install-sing-box-ingress: ingress-stats-sync timer enabled (30s poll)"
fi
echo "install-sing-box-ingress: open ingress listen ports in firewall (see pirate-ingress-reload output or: ss -tlnp | grep sing-box)"
echo "install-sing-box-ingress: create VPN session with ingress enabled — config reloads automatically"
