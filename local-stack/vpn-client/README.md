# pirate-vpn — terminal VPN client

Terminal client for using a Pirate deploy-server as an outbound VPN proxy. No deploy — pairing and VPN connection via CLI or the standalone **PirateVPN** UI (`local-stack/vpn-ui`).

## Quick start

Admin creates a proxy session and shares JSON `{id, url, key, auth?}`.

```bash
# 1. Apply admin bundle (pair gRPC + claim session + merge settings)
pirate-vpn auth '{"id":"user1","url":"https://shop.example.com/abc","key":"<session_token>","auth":{"token":"…","url":"…","pairing":"…"}}'

# 2. Connect (sing-box TUN; macOS/Linux need root)
sudo -E HOME="$HOME" pirate-vpn board --settings ~/pirate-vpn.conf --url https://shop.example.com/abc
```

Optional: show your Ed25519 pubkey for admin pre-bind:

```bash
pirate-vpn auth --init
```

Manual gRPC pairing only (install JSON without VPN bundle):

```bash
pirate-vpn pair '{"token":"…","url":"…","pairing":"…"}'
```

## Config layout

Shared with the full `pirate` CLI:

- `~/.config/pirate-client/identity.json` — Ed25519 key
- `~/.config/pirate-client/connection.json` — paired gRPC server
- `~/.config/pirate-client/settings.json` — board rules (or `--settings ~/pirate-vpn.conf`)
- `~/.config/pirate-client/vpn-profiles.json` — saved VPN profiles

## Commands

| Command | Purpose |
|---------|---------|
| `auth` | Apply admin bundle or `--init` for pubkey |
| `board` | VPN/proxy (default mode: sing-box TUN) |
| `pair` | gRPC install JSON pairing only |
| `show-pubkey` | Print identity public key |
| `bootstrap-apply` | Merge bootstrap JSON into settings |
| `test-proxy`, `ping` | Diagnostics |

Global flags: `--url` / `--endpoint` for gRPC host on `board`.

## Example settings

- `examples/pirate-vpn-full.conf` — full VPN (non-RU via tunnel)
- `examples/pirate-vpn-rf.conf` — RF split-tunnel (`@ru-block-domain`)
- `examples/pirate-vpn-stealth-shop.conf` — catalog stealth + `shop.tgcryptomarket.ru` hairpin bypass
- `examples/pirate-board-full.sh` — wrapper with tuned env vars

Copy a conf to `~/pirate-vpn.conf` and edit board URL / rules.

Bundled `@anti-torrent` is merged automatically into block lists (no need to add it to `block_json`).

## DNS blocked (connect by IP, domain SNI)

When the shop domain does not resolve (ISP DNS block), the client can still reach the server by IP while keeping TLS SNI, HTTP `Host`, and gRPC catalog paths on the domain:

1. **First pairing** — use `pirate-vpn auth` with the admin bundle once (domain or IP with `--bootstrap-host`).
2. **Bootstrap JSON** includes `grpc_connect_ips` when the server sets `DEPLOY_GRPC_CONNECT_IPS` in `/etc/pirate-deploy.env`.
3. **Board by IP**:

```bash
sudo -E pirate-vpn board \
  --url https://94.241.172.100/g4xn5nkpoq \
  --bootstrap-host shop.tgcryptomarket.ru \
  --settings ~/pirate-vpn.conf
```

Override / debug env:

| Variable | Role |
|----------|------|
| `PIRATE_GRPC_CONNECT_IPS` | Comma-separated fallback IPs when DNS fails |
| `PIRATE_GRPC_TLS_HOST` | Domain for SNI/Host when URL uses an IP |

After bootstrap, gRPC uses TCP to the pinned IP (`grpc_bypass_ip`) with catalog stealth hostname in the URL; sing-box adds direct routes for all fallback IPs.

## P2P / BitTorrent

By default, BitTorrent and common torrent tracker hosts do **not** go through the VPN tunnel:

- **Full VPN** (`our_json` absent): sing-box sniffs `bittorrent` protocol and rejects it; the board HTTP CONNECT proxy returns `403` for well-known P2P TCP ports and tracker hosts before opening a gRPC tunnel.
- **Split-tunnel** (RF preset with `@ru-block-domain`): tracker hosts are blocked; other torrent traffic may use **direct** egress (outside the tunnel). BitTorrent tracker UDP/TCP is blocked by P2P guards on client and server.

To reference the bundled list explicitly: `@anti-torrent` (optional — it is always merged at compile time).

## UDP / VoIP (Discord, WebRTC)

By default **`udp_relay_enabled: true`** (full UDP): non-DNS UDP from the TUN is sent via local SOCKS5 (`127.0.0.1:3130`) → gRPC `ProxyTunnel` with `transport=UDP` → upstream datagram relay on deploy-server.

| Variable | Default | Role |
|----------|---------|------|
| `PIRATE_UDP_RELAY_PORT` | 3130 | Local SOCKS5 TCP (UDP ASSOCIATE) |
| `PIRATE_UDP_TUNNELS` | 32 | Max concurrent UDP gRPC tunnels |
| `PIRATE_UDP_IDLE_TIMEOUT_SEC` | 120 | Idle tunnel eviction |

Settings: `global.udp_relay_enabled`, `global.udp_relay_mode` (`full` \| `allowlist` with `@voip-discord`). Bootstrap `client_settings` from control-api includes UDP defaults.

Server: `DEPLOY_PROXY_UDP_ENABLED=1` (see [`server-stack/deploy/ubuntu/env.example`](../../server-stack/deploy/ubuntu/env.example)).

Use **`--mode singbox`** (default) for full bidirectional VoIP; `--mode system` is best-effort for UDP.

## Admin: maximum stealth session (catalog traffic)

Traffic to the server must use HTTPS catalog paths, not bare gRPC port:

```text
https://shop.tgcryptomarket.ru/catalog/{catalog}/{item_id}/...
```

- **`catalog`** — random slug from [`assets/catalog-names.json`](assets/catalog-names.json) per gRPC channel (`catalog_rotate: true`)
- **`item_id`** — `{public_id}-{random8}` where `public_id` is assigned by the server at session create

### Server env (single domain)

```bash
DEPLOY_BOOTSTRAP_PUBLIC_HOST=https://shop.tgcryptomarket.ru
DEPLOY_TRAFFIC_PUBLIC_HOST=https://shop.tgcryptomarket.ru
DEPLOY_GRPC_PUBLIC_URL=https://shop.tgcryptomarket.ru
```

Nginx must serve bootstrap on `/{public_id}` and proxy gRPC under `/catalog/{slug}/{item}/...`.

### Create template (desktop UI or server dashboard)

Import [`examples/pirate-vpn-create-stealth.template.json`](examples/pirate-vpn-create-stealth.template.json):

1. VPN / Inbounds → **Импорт шаблона**
2. **Создать** — `board_label` is auto-generated (`vpn-xxxxxxxx`) when `board_label_random: true`
3. Share `auth_vpn_bundle` or QR with the user

Template uses preset **stealth-rf** (RAW TCP relay, no wire crypto, no public ingress). Do not send `wire_mode` / `wire_config` for this preset.

**Active time budget (default 4 h):** VPN usage time counts only while the user is connected (`limit_duration_by_active_time`). Disconnect pauses the meter; reconnect continues from the same balance. When the budget is exhausted, the server rejects new tunnels with `session active time budget exhausted` and closes active ones with `proxy session active time budget exhausted`. An admin can extend the budget from VPN / Inbounds → **Add time** (desktop UI or web dashboard).

### Client flow

```bash
cp examples/pirate-vpn-stealth-shop.conf ~/pirate-vpn.conf

pirate-vpn auth '<bundle from admin>'
sudo -E HOME="$HOME" pirate-vpn board \
  --settings ~/pirate-vpn.conf \
  --url https://shop.tgcryptomarket.ru/{public_id}
```

After bootstrap, gRPC connects via `/catalog/...` only; bootstrap overwrites `traffic_base` and sets `stealth_mode`, `catalog_item_base`, `catalog_rotate`.

## sing-box

TUN mode requires [sing-box](https://github.com/SAGNET/sing-box) on PATH or:

```bash
export PIRATE_SINGBOX_PATH=/path/to/sing-box
```

From repo root: `scripts/fetch-sing-box.sh`

## PirateVPN UI

Standalone Tauri app (import bundle, connect/disconnect, profiles, QR, pubkey):

```bash
make pirate-vpn-ui-dev
make dist-vpn-ui-macos-dmg ARCH=arm64
```

See [`../vpn-ui/README.md`](../vpn-ui/README.md).

## Build

```bash
cargo build -p vpn-client --release
# binary: target/release/pirate-vpn

make pirate-vpn-release
make dist-vpn-macos ARCH=arm64
make dist-vpn-all
```

Bundles land in `dist/pirate-vpn-{linux,macos,windows}-<arch>-<version>-<date>.*`

## Environment variables

| Variable | Role |
|----------|------|
| `PIRATE_GRPC_CHANNELS` | gRPC HTTP/2 shard count (use `4` under heavy Telegram/Cursor load) |
| `PIRATE_SINGBOX_MAX_TUNNELS` | App TCP tunnel slots |
| `PIRATE_DNS_TUNNELS` | DNS gRPC pool size |
| `PIRATE_SINGBOX_PATH` | sing-box binary path |
| `PIRATE_SETTINGS` | Override settings path in shell scripts |
| `PIRATE_PASS_DNS_SERVERS` | Direct DNS for `_pass` routes (RF script) |

**Server (deploy-server on VPS):** if board logs show `upstream connect failed: connect timeout` to Telegram DC IPs (`194.221.250.50`, etc.), set in `/etc/pirate-deploy.env`: `DEPLOY_PROXY_CONNECT_TIMEOUT_SEC=10`, `DEPLOY_PROXY_PREFER_IPV6=1`, and valid `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON` (see [`server-stack/deploy/ubuntu/env.example`](../../server-stack/deploy/ubuntu/env.example)). New deploy-server builds include built-in Telegram DC fallbacks. Run `sudo ./scripts/verify-vpn-ingress-server.sh` on the host.

## macOS LaunchDaemon

See `deploy/macos/launchd/` and `scripts/install-pirate-board-macos.sh` (set `PIRATE_VPN_BIN` to `pirate-vpn`).

## Relation to `pirate` (deploy-client)

VPN logic is duplicated in [`local-stack/client`](../client) for the full deploy CLI and desktop app. When changing VPN behavior, update both crates.
