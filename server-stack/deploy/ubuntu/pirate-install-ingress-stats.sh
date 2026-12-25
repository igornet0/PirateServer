#!/usr/bin/env bash
# Install ingress-stats-sync binary + systemd timer (OTA bundle or manual copy).
# Safe to re-run after server-stack bundle apply.
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

install_unit() {
  local name="$1"
  if [[ -f "/etc/systemd/system/$name" ]]; then
    return 0
  fi
  local src=""
  local bundle_root=""
  if [[ -f /var/lib/pirate/original-bundle-path ]]; then
    bundle_root="$(tr -d '\n' </var/lib/pirate/original-bundle-path)"
  fi
  for candidate in \
    "$DIR/$name" \
    "/usr/local/lib/pirate/$name" \
    "${bundle_root:+$bundle_root/systemd/$name}" \
    "${bundle_root:+$bundle_root/lib/pirate/$name}"; do
    if [[ -n "$candidate" && -f "$candidate" ]]; then
      src="$candidate"
      break
    fi
  done
  if [[ -z "$src" ]]; then
    echo "pirate-install-ingress-stats: missing ${name} (re-run OTA or install from bundle systemd/)" >&2
    return 1
  fi
  install -m 0644 "$src" "/etc/systemd/system/$name"
}

if [[ ! -x /usr/local/bin/ingress-stats-sync ]]; then
  echo "pirate-install-ingress-stats: /usr/local/bin/ingress-stats-sync missing" >&2
  echo "hint: apply server-stack OTA bundle, then re-run this script" >&2
  exit 1
fi

bash "$DIR/pirate-ensure-ingress-env.sh"

install_unit pirate-ingress-stats.service
install_unit pirate-ingress-stats.timer

mkdir -p /var/lib/pirate
chmod 750 /var/lib/pirate
chown root:pirate /var/lib/pirate 2>/dev/null || true

systemctl daemon-reload
systemctl enable --now pirate-ingress-stats.timer

echo "pirate-install-ingress-stats: timer enabled (30s poll)"
echo "pirate-install-ingress-stats: ensure sing-box config has clash_api — run: sudo bash $DIR/pirate-ingress-reload.sh"
