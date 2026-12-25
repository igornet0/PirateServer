#!/usr/bin/env bash
# Disable sing-box ingress service. Keeps /etc/sing-box and binaries by default.
set -euo pipefail

systemctl disable --now pirate-sing-box.service 2>/dev/null || true
systemctl disable --now pirate-ingress-stats.timer 2>/dev/null || true
echo "remove-sing-box-ingress: pirate-sing-box disabled (config and binaries kept)"
