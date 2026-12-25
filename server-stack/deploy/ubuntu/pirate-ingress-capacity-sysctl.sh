#!/usr/bin/env bash
# Sysctl tuning for sing-box ingress (conntrack, listen backlog, file descriptors).
# Idempotent. Invoked from install-sing-box-ingress.sh and install.sh.
set -euo pipefail

[[ "${EUID:-0}" -eq 0 ]] || {
  echo "pirate-ingress-capacity-sysctl: must run as root" >&2
  exit 1
}

SYSCTL=/etc/sysctl.d/99-pirate-ingress.conf

cat >"$SYSCTL" <<'EOF'
# Pirate sing-box ingress capacity (see server-stack/deploy/ubuntu/env.example)
fs.file-max = 200000
net.core.somaxconn = 4096
net.ipv4.tcp_max_syn_backlog = 8192
net.ipv4.tcp_syncookies = 1
net.netfilter.nf_conntrack_max = 262144
EOF

sysctl --system >/dev/null 2>&1 || true
echo "pirate-ingress-capacity-sysctl: applied ${SYSCTL}"
