# server-stack/server

Core gRPC deployment service crate (`deploy-server`).

## Responsibilities

- Accepts pair, status, upload, and deploy RPC calls.
- Coordinates release apply flows with `deploy-control`.
- Collects process/resource state for runtime visibility.
- `ProxyTunnel` RAW and wire egress to upstream targets.

## Proxy egress env (deploy-server)

| Variable | Default | Meaning |
|----------|---------|---------|
| `DEPLOY_PROXY_CONNECT_TIMEOUT_SEC` | 30 | Upstream TCP connect timeout (seconds) |
| `DEPLOY_PROXY_MAX_CONCURRENT_TUNNELS` | (unset) | Max simultaneous open tunnels |
| `DEPLOY_PROXY_TUNNEL_WAIT_TIMEOUT_SEC` | (unset) | Client wait for admission slot |
| `DEPLOY_PROXY_PREFER_IPV6` | 0 | Set `1` to prefer AAAA on hostname `lookup_host` |
| `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON` | (unset) | IP→hostname rewrite before connect (Telegram DC). **Built-in defaults** for common Telegram DC IPs apply when unset. |
| `DEPLOY_PROXY_UDP_ENABLED` | 1 | When `0`/`false`, reject `ProxyTunnel` opens with `transport=UDP` |
| `DEPLOY_PROXY_UDP_IDLE_TIMEOUT_SEC` | 120 | Idle upstream UDP recv timeout per tunnel |
| `DEPLOY_PROXY_UDP_MAX_DATAGRAM` | 1400 | Max UDP payload per gRPC `data` frame |
| `DEPLOY_EGRESS_POLICY_JSON` | (unset) | Per-host/CIDR wire egress chain (future nodes) |

### Telegram / IPv4 DC blocked on AMS

If `nc 194.221.250.50 443` times out but `ping telegram.org` works (IPv6), enable hostname fallback and IPv6 preference:

```bash
export DEPLOY_PROXY_CONNECT_TIMEOUT_SEC=10
export DEPLOY_PROXY_PREFER_IPV6=1
export DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON='{
  "194.221.250.50": "web.telegram.org",
  "95.161.76.100": "web.telegram.org",
  "91.105.192.100": "web.telegram.org",
  "149.154.167.50": "web.telegram.org",
  "149.154.167.41": "web.telegram.org",
  "149.154.167.51": "web.telegram.org"
}'
# restart deploy-server
```

RAW `ProxyOpen` to a listed IP connects via hostname (DNS may return IPv6).

### Egress policy chain (multiple nodes)

Route specific destinations through a wire upstream (VLESS/Trojan/SOCKS5) instead of raw TCP. Useful when AMS cannot reach a target but another EU node can.

```bash
export DEPLOY_EGRESS_POLICY_JSON='[
  {
    "match_cidr": ["149.154.160.0/20", "91.108.4.0/22"],
    "match_host_suffix": ["telegram.org"],
    "egress_mode": 5,
    "wire_config_json": "{\"type\":\"socks5\",\"host\":\"eu-node.example\",\"port\":1080}"
  }
]'
```

`egress_mode`: `1` VLESS, `2` Trojan, `3` VMess, `4` Shadowsocks, `5` SOCKS5 (see `wire-protocol`). First matching rule wins. Unmatched traffic uses RAW egress.

To add egress nodes later: deploy a second `pirate` / wire inbound on another host, add a policy entry with that node's `wire_config_json` — Mac client config unchanged.

### Linux bundle build (macOS + Docker)

After changing `deploy-server` sources, clear stale cross-target artifacts before `make dist-linux` or the Docker build may ship an old binary (no UDP relay, etc.):

```bash
rm -rf target/x86_64-unknown-linux-gnu/release/deploy-server
# or: cargo clean -p deploy-server
make dist-linux ARCH=amd64 UI_BUILD=1
./scripts/verify-deploy-server-bundle.sh dist/pirate-linux-amd64-*.tar.gz
```

## Related docs

- RU: [`docs/ru/server-client/README.md`](../../docs/ru/server-client/README.md)
- EN: [`docs/en/server-client/README.md`](../../docs/en/server-client/README.md)
- Client split-tunnel: [`local-stack/client/README.md`](../../local-stack/client/README.md)
