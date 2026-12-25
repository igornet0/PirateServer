#!/usr/bin/env bash
# nftables per-IP rate limit on sing-box ingress TCP ports (from metadata DB or config JSON).
# Idempotent. Root only. Invoked from install-sing-box-ingress.sh and pirate-ingress-reload.sh.
set -euo pipefail

[[ "${EUID:-0}" -eq 0 ]] || {
  echo "pirate-ingress-firewall: must run as root" >&2
  exit 1
}

if ! command -v nft >/dev/null 2>&1; then
  echo "pirate-ingress-firewall: nft not installed; skipping" >&2
  exit 0
fi

ENV=/etc/pirate-ingress.env
DEPLOY_ENV=/etc/pirate-deploy.env
CFG="${INGRESS_OUTPUT:-/etc/sing-box/config.json}"
ENABLED="${INGRESS_FIREWALL_ENABLED:-1}"
CONN_PER_IP="${INGRESS_FIREWALL_CONN_PER_IP:-120}"

if [[ -f "$ENV" ]]; then
  # shellcheck disable=SC1090
  set -a
  # shellcheck source=/dev/null
  . "$ENV"
  set +a
  CFG="${INGRESS_OUTPUT:-$CFG}"
  ENABLED="${INGRESS_FIREWALL_ENABLED:-$ENABLED}"
  CONN_PER_IP="${INGRESS_FIREWALL_CONN_PER_IP:-$CONN_PER_IP}"
fi

if [[ "$ENABLED" != "1" ]]; then
  nft delete table inet pirate_ingress 2>/dev/null || true
  echo "pirate-ingress-firewall: disabled (INGRESS_FIREWALL_ENABLED!=1)"
  exit 0
fi

if [[ ! -f "$CFG" ]]; then
  echo "pirate-ingress-firewall: config missing: $CFG" >&2
  exit 1
fi

PORTS="$(python3 - "$CFG" <<'PY'
import json, sys
try:
    with open(sys.argv[1]) as f:
        doc = json.load(f)
    ports = sorted({
        int(ib["listen_port"])
        for ib in doc.get("inbounds") or []
        if isinstance(ib, dict) and isinstance(ib.get("listen_port"), int)
        and 0 < int(ib["listen_port"]) <= 65535
    })
    print(" ".join(str(p) for p in ports))
except Exception as e:
    print("", end="")
    sys.exit(0)
PY
)"

if [[ -z "${PORTS// }" ]]; then
  nft delete table inet pirate_ingress 2>/dev/null || true
  echo "pirate-ingress-firewall: no ingress ports in config"
  exit 0
fi

CONN_PER_IP="$(python3 - <<PY
n = int("${CONN_PER_IP}")
print(max(1, min(n, 10000)))
PY
)"

python3 <<PY
import subprocess

ports = [int(p) for p in "${PORTS}".split()]
pd = "{ " + ", ".join(str(p) for p in sorted(set(ports))) + " }"
limit = ${CONN_PER_IP}
TABLE = "inet pirate_ingress"
CHAIN = "input"
subprocess.run(
    ["nft", "delete", "table", "inet", "pirate_ingress"],
    stderr=subprocess.DEVNULL,
    stdout=subprocess.DEVNULL,
)
# Per-IP rate limit: dynamic set + "add @set { ip saddr limit rate ... } drop"
# (nft 0.9.x on Ubuntu does not support "limit ... per ip" inline.)
lines = [
    f"add table {TABLE}",
    f"add set {TABLE} rate4 {{ type ipv4_addr; flags dynamic,timeout; timeout 2m; size 65536; }}",
    f"add set {TABLE} rate6 {{ type ipv6_addr; flags dynamic,timeout; timeout 2m; size 65536; }}",
    f"add chain {TABLE} {CHAIN} {{ type filter hook input priority -45; policy accept; }}",
    f"add rule {TABLE} {CHAIN} iifname lo accept",
    f"add rule {TABLE} {CHAIN} tcp dport {pd} ct state established,related accept",
    (
        f"add rule {TABLE} {CHAIN} tcp dport {pd} ct state new "
        f"add @rate4 {{ ip saddr limit rate over {limit}/minute burst 64 packets }} drop"
    ),
    (
        f"add rule {TABLE} {CHAIN} tcp dport {pd} ct state new "
        f"add @rate6 {{ ip6 saddr limit rate over {limit}/minute burst 64 packets }} drop"
    ),
    f"add rule {TABLE} {CHAIN} tcp dport {pd} ct state new accept",
]
script = "\n".join(lines) + "\n"
subprocess.run(["nft", "-f", "-"], input=script.encode(), check=True)
print(f"ok: ingress firewall applied ({len(ports)} ports, {limit}/min per IP)")
PY
