# local-stack/client

Rust CLI crate (`deploy-client`) with binaries `client` and `pirate`.

## Responsibilities

- Pairing and secure handshake with deploy server.
- Artifact upload and deployment commands over gRPC.
- Local operator utilities (status checks, diagnostics, helper flows).

## Project deploy (`check-deploy` / `deploy`)

From a directory that contains `pirate.toml`:

```bash
cd /path/to/your-project

# Pair once (install JSON from server)
pirate auth '{"url":"http://192.168.0.10:50051",...}'

# Pre-deploy checks: manifest, tests, server conflicts
pirate check-deploy --url http://192.168.0.10:50051

# Deploy (runs check-deploy first unless --skip-check)
pirate deploy --url http://192.168.0.10:50051 --release 0.1.0

# Build then deploy
pirate deploy --url http://192.168.0.10:50051 --build --release 0.1.0

# Incremental update (pack [update] paths when server already has a release)
pirate deploy --url http://192.168.0.10:50051 --release 0.1.1

# Force full pack from [build] paths
pirate deploy --url http://192.168.0.10:50051 --full --release 0.1.1
```

Use the full gRPC URL including port (typically `:50051`). Global `--url` / `--endpoint` overrides `connection.json`; signed requests require a paired URL.

Legacy pack-any-directory upload (no `pirate.toml` required):

```bash
pirate pack-deploy ./build --release v1
```

Exit codes for `check-deploy`: `0` = ready, `1` = blockers, `2` = usage/connection error.

## Pirate CLI version and PATH

The line `client=…` from `pirate --version` is the **`deploy-client` crate version compiled into that binary** ([`src/version_info.rs`](src/version_info.rs): `CARGO_PKG_VERSION`).

**Local project build** (`pirate deploy --build`, desktop «Сборка»): `[build].cmd` runs in the project directory with an augmented `PATH` from [`deploy-core` `path_for_dev_shell`](../../server-stack/deploy-core/src/dev_shell_path.rs) — includes `~/.cargo/bin`, Homebrew, Docker. GUI apps often start with a stripped `PATH`; if `cargo not found` persists, install [rustup](https://rustup.rs/) and rebuild the Pirate client after updating `deploy-core`.

### Default: user-local install (no administrator password)

The **PirateClient** desktop app keeps a **managed copy** of the bundled `pirate` under the user data directory and (once) appends that directory to your **user** `PATH`:

- **Windows:** `%LOCALAPPDATA%\PirateClient\bin` (and user `PATH` via PowerShell).
- **macOS:** `~/Library/Application Support/PirateClient/bin` (and a marked `export PATH=…` block in `~/.zprofile`, `~/.zshrc`, `~/.zlogin`, `~/.profile`, `~/.bash_profile`, `~/.bashrc` as needed; `~/.zlogin` runs last on login zsh so the managed `bin` stays ahead of `/usr/local/bin` after Oh My Zsh and similar).
- **Linux:** `$XDG_DATA_HOME/PirateClient/bin` or `~/.local/share/PirateClient/bin`, with the same shell rc files as macOS.

On each app launch the client **silently** copies the bundled CLI into that folder when the bundle is newer or the file is missing, then ensures the PATH snippet exists. **Existing** terminal windows do not reload `PATH` automatically; open a **new** terminal (or run `hash -r` / `rehash` in zsh) so `command -v pirate` points at the updated binary.

### Optional: system-wide install (password)

From the app you can still choose **install to `/usr/local/bin`** on macOS (Terminal + `sudo`) or Linux (`pkexec`). That path requires elevation and is only needed if you want a global `pirate` outside the managed user layout.

**Diagnose which binary the shell runs**

- macOS / Linux: `which -a pirate` then run each path with `--version` (e.g. `/usr/local/bin/pirate --version`).
- Windows: `where pirate` and the same for each path.

**Compare with the CLI bundled inside the app** (macOS example; adjust app name if needed):

`PirateClient.app/Contents/Resources/bundled/cli/pirate --version`

If the first `pirate` on your `PATH` is still an older copy (for example an old `/usr/local/bin/pirate` ahead of the user bin), either open a new shell after the user-local sync, use the in-app **user** install again, or use the optional system-wide install.

**Developers (repo clone):** `git pull` does not replace `/usr/local/bin/pirate`. Rebuild and reinstall from the repo root:

```bash
./scripts/install-pirate-cli-from-repo-macos.sh
```

Or manually: `cargo build -p deploy-client --bin pirate --release` then `sudo install -m 0755 target/release/pirate /usr/local/bin/pirate`. Check with `which -a pirate` and each path’s `--version`.

**macOS (optional system-wide from app):** choosing install to `/usr/local/bin` opens **Terminal** and runs `sudo install` so you type your Mac password **in the Terminal window**. The bundle must include `NSAppleEventsUsageDescription` so macOS allows controlling Terminal. The default in-app flow does **not** use Terminal or sudo.

Release builds must keep the repo-root [`VERSION`](../../VERSION) file in sync with the `version` in this `Cargo.toml`; CI runs [`scripts/check-deploy-client-version-matches-root-version.sh`](../../scripts/check-deploy-client-version-matches-root-version.sh).

## `pirate board` (proxy / VPN)

Default mode is **sing-box TUN** (system-wide proxy; no `HTTPS_PROXY` needed):

```bash
sudo HOME="$HOME" pirate board --settings ~/pirate-vpn.conf --url https://shop.example.com:50051
```

Requires **root/admin** for TUN (port 53 + utun). On macOS, `pirate board` sets system DNS to `127.0.0.1` (sing-box DNS inbound) and restores it on exit.

**Bootstrap order (before DNS hijack):** pin gRPC endpoint to IP, warm board + DNS gRPC channels, bootstrap one DNS `ProxyTunnel` to `:53`, start DNS relay (prewarms shared tunnels), then redirect macOS DNS and start sing-box.

DNS queries: `127.0.0.1:5353` (RFC 7766) → **direct gRPC** `ProxyTunnel` → upstream (`1.1.1.1:53`, fallback `8.8.8.8` / `1.0.0.1`). App TCP uses board HTTP CONNECT (`127.0.0.1:3129`) only — DNS does not consume board slots. PTR/mDNS noise is rejected in sing-box config. Verify:

Run these **while `pirate board` is still running** (not after `Ctrl+C`):

```bash
# DNS path (sing-box → dns relay :5353)
dig +time=3 @127.0.0.1 api.ipify.org A

# Board TCP path (bypasses sing-box TUN; tests gRPC → server egress)
pirate test-proxy ping --http-url https://api.ipify.org --proxy http://127.0.0.1:3129 --bytes 0

# Full path through TUN
curl -fsS --max-time 15 https://api.ipify.org
curl -fsS --max-time 15 https://api2.cursor.sh
```

| Result | Likely cause |
|--------|----------------|
| `dig` fails | DNS relay saturated or upstream `:53` blocked — raise `PIRATE_DNS_TUNNELS` / check server egress |
| `test-proxy` OK, `curl` fails | sing-box TUN routing (not server egress) |
| Both fail with `connect timeout` in board log | Server egress or admission queue — see server checks below |
| Instant `503 Service Unavailable` from board | gRPC tunnel pool full — поднять `max_concurrent_tunnels` (128+) и `PIRATE_GRPC_CHANNELS=4`; Telegram DC без server fallback держит слоты 10s |
| `dns relay: client reply timeout` + mass 503 | DNS/worker overload — снизить `PIRATE_DNS_TUNNELS`, проверить server `DEPLOY_PROXY_*` |
| `h2 protocol error` in board log | gRPC HTTP/2 overload on a single connection — raise `PIRATE_GRPC_CHANNELS` |

Under heavy background load (Telegram, Cursor, etc.), slow upstream connects (30s server timeout) can cascade: board slots fill → DNS relay backs up → sing-box `:5353` read timeouts. **Redeploy the server** with `DEPLOY_PROXY_CONNECT_TIMEOUT_SEC=10` so blocked destinations fail fast.

**Server egress** (run on the deploy-server host, e.g. SSH to your gRPC endpoint):

```bash
nc -zv -w 5 1.1.1.1 53
curl -fsS --max-time 10 https://api.ipify.org
nc -zv -w 5 194.221.250.50 443   # example Telegram IP from board logs

echo "DEPLOY_PROXY_MAX_CONCURRENT_TUNNELS=$DEPLOY_PROXY_MAX_CONCURRENT_TUNNELS"
echo "DEPLOY_PROXY_TUNNEL_WAIT_TIMEOUT_SEC=$DEPLOY_PROXY_TUNNEL_WAIT_TIMEOUT_SEC"
echo "DEPLOY_PROXY_CONNECT_TIMEOUT_SEC=$DEPLOY_PROXY_CONNECT_TIMEOUT_SEC"
```

If `curl https://api.ipify.org` fails on the server directly, fix server routing/firewall first — no client change will make TUN `curl` work.

**Server redeploy** (required when board logs show 30s `connect timeout` for blocked targets):

```bash
export DEPLOY_PROXY_CONNECT_TIMEOUT_SEC=10
# optional if admission queue is tight:
export DEPLOY_PROXY_MAX_CONCURRENT_TUNNELS=128
# restart deploy-server after setting env
```

After redeploy, blocked Telegram IPs should fail in ~10s instead of 30s, freeing board slots sooner.

Bundled `sing-box` ships with PirateClient; for CLI-only dev run `./scripts/fetch-sing-box.sh` or set `PIRATE_SINGBOX_PATH`.

Example `pirate-vpn.conf`:

```json
{
  "default_board": "default",
  "boards": {
    "default": {
      "enabled": true,
      "url": "https://shop.example.com:50051",
      "transport_mode": "tcp",
      "max_concurrent_tunnels": 64
    }
  }
}
```

### РФ: split-tunnel (рекомендуется)

При `"fail_closed": false` и `@ru-block-domain` sing-box включает **split-tunnel**: `final=direct` (Яндекс, `.ru` и прочее минуют board), в board-http попадают только `_our` (Telegram, YouTube…) и `_block` (anti-adw → 403).

```mermaid
flowchart LR
    traffic[Трафик] --> our{_our?}
    our -->|да| tunnel[board-http VPN]
    our -->|нет| block{_block домен?}
    block -->|да| forbid[403]
    block -->|нет| direct[direct]
```

| Правило | Алиас / файл | Эффект |
|---------|--------------|--------|
| `_our` | `@ru-block-domain` | Telegram, YouTube, Grok, ChatGPT, OpenAI, Meta… → **Tunnel** (проверяется **до** `_block`) |
| `_block` | `@anti-adw` | Реклама/трекеры по **доменам** → 403 (без Google IP CIDR) |
| `_pass` | `@ru-full` + `pass_extra` | Яндекс, `.ru`, VK… → **Direct** + DNS через `pass-dns` (UDP 77.88.8.8 direct, не `local`) |

Алиасы `@…` встроены в бинарник `pirate` — не нужен каталог `server-stack` рядом с установкой. Для своих правил по-прежнему можно указать относительный или абсолютный путь к JSON.

```json
"default_rules": {
  "block_json": "@anti-adw",
  "pass_json": "@ru-full",
  "our_json": "@ru-block-domain",
  "our_extra": [
    "accounts.google.com",
    "auth0.com",
    "challenges.cloudflare.com",
    "*.auth0.com"
  ],
  "pass_extra": [
    "cursor.sh",
    "*.cursor.sh",
    "shop.tgcryptomarket.ru"
  ]
}
```

`our_extra` / `pass_extra` — inline-списки доменов (без отдельных JSON): merge с `@`-алиасами. Логин ChatGPT/Grok → `our_extra`; Cursor/shop → `pass_extra` (direct + local-dns).

Готовый пример: [`examples/pirate-vpn-rf.conf`](examples/pirate-vpn-rf.conf) (`url` по IP, `max_concurrent_tunnels`: 128). Запуск с tuned env:

```bash
cp local-stack/client/examples/pirate-vpn-rf.conf ~/pirate-vpn.conf
chmod +x local-stack/client/examples/pirate-board-rf.sh
./local-stack/client/examples/pirate-board-rf.sh &> board.log
```

Или вручную:

```bash
export PIRATE_GRPC_CHANNELS=4 PIRATE_SINGBOX_MAX_TUNNELS=128 PIRATE_DNS_TUNNELS=6
sudo -E HOME="$HOME" pirate board --settings ~/pirate-vpn.conf --url https://94.241.172.100:50051
```

Проверка из РФ (пока board запущен):

```bash
dig +time=3 @127.0.0.1 yandex.ru A                                              # <2s, local-dns (не gRPC)
dig +time=3 @127.0.0.1 chatgpt.com A                                            # board-dns relay
curl -fsS --max-time 10 https://yandex.ru -o /dev/null -w "%{http_code}\n"      # direct (минует board)
curl -fsS --max-time 20 https://telegram.org -o /dev/null -w "%{http_code}\n"   # tunnel (через VPN)
curl -fsS --max-time 20 https://grok.com -o /dev/null -w "%{http_code}\n"
curl -fsS --max-time 20 https://chatgpt.com -o /dev/null -w "%{http_code}\n"
curl -fsS --max-time 20 https://openai.com -o /dev/null -w "%{http_code}\n"
curl -fsS --max-time 20 https://www.youtube.com -o /dev/null -w "%{http_code}\n"
```

В логе board для Grok/ChatGPT/OpenAI/YouTube — `outbound/http[board-http]`, не `direct`. Google CDN IP (`142.250.0.0/15` в `ips_our`) идёт в tunnel, не в 403.

`api.ipify.org` при RF preset **не** в `_our` → идёт **direct** (ваш обычный IP). Для проверки egress сервера используйте хост из `_our` или full VPN preset ниже.

Рекомендации против DPI: `transport_mode: "tcp"`, не отключать TLS на gRPC, endpoint pin включён автоматически.

### РФ: full VPN (весь трафик через VPN, `.ru` direct)

Без `our_json` sing-box ставит `final=board-http`: **весь** TCP идёт в board, кроме `_pass` и `_block`. Обязательно `"fail_closed": false` — иначе `.ru` из `_pass` тоже уйдёт в tunnel.

```mermaid
flowchart LR
    traffic[Трафик] --> block{_block?}
    block -->|да| forbid[403]
    block -->|нет| pass{_pass .ru РФ?}
    pass -->|да| direct[direct]
    pass -->|нет| tunnel[board-http VPN]
```

| Режим | `our_json` | По умолчанию | Через VPN |
|-------|------------|--------------|-----------|
| split-tunnel | `@ru-block-domain` | direct | только `_our` (Telegram, YouTube…) |
| full VPN | не задавать | tunnel | всё, кроме `_pass` / `_block` |

| Правило | Алиас / файл | Эффект |
|---------|--------------|--------|
| `_pass` | `@ru-full` + `pass_extra` | Яндекс, `*.ru`, VK… → **Direct** |
| `_block` | `@anti-adw` | Реклама/трекеры → 403 |
| остальное | — | **Tunnel** (ChatGPT, Grok, Google, зарубежные сайты…) |

```json
"default_rules": {
  "block_json": "@anti-adw",
  "pass_json": "@ru-full",
  "pass_extra": [
    "shop.tgcryptomarket.ru",
    "94.241.172.100"
  ]
}
```

`pass_extra` — endpoint board/shop и прочие хосты, которые должны идти direct (без gRPC hairpin).

Готовый пример: [`examples/pirate-vpn-full.conf`](examples/pirate-vpn-full.conf) (`max_concurrent_tunnels`: 192). Запуск:

```bash
cp local-stack/client/examples/pirate-vpn-full.conf ~/pirate-vpn.conf
chmod +x local-stack/client/examples/pirate-board-full.sh
./local-stack/client/examples/pirate-board-full.sh &> board.log
```

Или вручную:

```bash
export PIRATE_GRPC_CHANNELS=6 PIRATE_SINGBOX_MAX_TUNNELS=192 PIRATE_DNS_TUNNELS=8 PIRATE_BOARD_TUNNEL_WAIT_MS=5000
sudo -E HOME="$HOME" pirate board --settings ~/pirate-vpn.conf --url https://94.241.172.100:50051
```

Проверка (пока board запущен):

```bash
curl -fsS --max-time 15 https://api.ipify.org                    # IP VPN-сервера (не домашний)
curl -fsS --max-time 10 https://2ip.ru                           # домашний IP (direct, не VPN)
curl -fsS --max-time 10 https://yandex.ru -o /dev/null -w "%{http_code}\n"   # direct, 200
curl -fsS --max-time 20 https://chatgpt.com -o /dev/null -w "%{http_code}\n" # tunnel
curl -fsS --max-time 20 https://www.youtube.com -o /dev/null -w "%{http_code}\n"
```

`_pass` (`.ru`, `2ip.ru`, Яндекс…) маршрутизируется в **direct** на уровне sing-box (по sniffed domain, даже если TCP идёт на resolved IP) и на уровне board. `api.ipify.org` не в `_pass` → tunnel → IP сервера VPN.

В логе board: `full VPN (final=board-http, _pass → direct in sing-box)`; **нет** `split-tunnel active`. DNS — только `board-dns` (gRPC relay), без `pass-dns`.

**Telegram:** приложение подключается к IPv4 DC (`194.221.250.50`, `95.161.76.100`, `91.105.192.100`), не к `telegram.org`. В `@ru-block-domain` (`ips_our`) — CIDR из [core.telegram.org/resources/cidr.txt](https://core.telegram.org/resources/cidr.txt) плюс `194.221.0.0/16` и `95.161.64.0/20` из DC-логов; при split-tunnel эти IP идут в `board-http`, не в direct. После изменения JSON пересоберите `pirate` (`@`-алиасы вшиты через `include_str!`).

**Сервер AMS (чеклист egress):** если в логе `upstream connect failed: connect timeout` на Telegram DC IP — на deploy-server:

```bash
export DEPLOY_PROXY_CONNECT_TIMEOUT_SEC=10
export DEPLOY_PROXY_PREFER_IPV6=1
export DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON='{
  "194.221.250.50": "web.telegram.org",
  "95.161.76.100": "web.telegram.org",
  "91.105.192.100": "web.telegram.org",
  "149.154.167.50": "web.telegram.org"
}'
# restart deploy-server
nc -zv -w 5 194.221.250.50 443   # часто timeout с AMS (IPv4)
curl -fsS --max-time 10 https://api.ipify.org
```

Подробнее: [`server-stack/server/README.md`](../server/README.md).

`max_concurrent_tunnels` is auto-set to 64 in sing-box mode when omitted. При split-tunnel только `_our`/`_block` TCP держат слот board; direct-трафик board не нагружает. DNS — отдельный gRPC pool.

| `--mode` | Behavior |
|----------|----------|
| `singbox` (default) | sing-box TUN + internal board → gRPC `ProxyTunnel` |
| `connect` | HTTP CONNECT on `127.0.0.1:3128` (manual proxy) |
| `system` | ipstack TUN (no sing-box) |

TCP and DNS-over-TCP are encrypted via TLS gRPC (`ProxyTunnel`). UDP/ICMP are blocked (fail-closed) because HTTP CONNECT is TCP-only.

If you hit `Too many open files` under heavy background DNS load, raise the limit before starting:

```bash
ulimit -n 65536
sudo HOME="$HOME" pirate board ...
```

Or use `--mode system` as a fallback (ipstack TUN with built-in DNS relay).

DNS / tunnel tuning (optional env vars):

| Variable | Default | Meaning |
|----------|---------|---------|
| `PIRATE_BOARD_MAX_CONNECTIONS` | 512 | Max simultaneous HTTP CONNECT clients on board `:3129` |
| `PIRATE_GRPC_CHANNELS` | 2 | gRPC HTTP/2 channel shards per endpoint (board pool) |
| `PIRATE_SINGBOX_MAX_TUNNELS` | 64 | Board gRPC tunnel slots (app TCP only) |
| `PIRATE_DNS_MAX_TUNNELS` | 16 | DNS gRPC pool concurrency limit |
| `PIRATE_DNS_TUNNELS` | 8 | Dedicated DNS tunnel workers (one persistent gRPC tunnel each) |
| `PIRATE_DNS_PREWARM_COUNT` | 4 | How many DNS workers pre-open gRPC tunnels at start (capped by `PIRATE_DNS_TUNNELS`) |
| `PIRATE_DNS_TUNNEL_TIMEOUT` | 15 | Per-query timeout (seconds) on DNS gRPC upstream |
| `PIRATE_DNS_CLIENT_TIMEOUT_SEC` | 9 | Max wait (seconds) for dns relay to reply to sing-box TCP client |
| `PIRATE_DNS_TUNNEL_PRIORITY` | 100 | gRPC admission priority for DNS tunnels (higher = first) |
| `PIRATE_DNS_PREWARM` | 1 | Set `0` to skip all DNS prewarm at relay start |
| `PIRATE_PASS_DNS_SERVERS` | 77.88.8.8 | Resolver for `_pass` / `.ru` (UDP via direct; avoids macOS 127.0.0.1 DNS loop) |
| `PIRATE_BOARD_TUNNEL_WAIT_MS` | 2000 | Wait for gRPC tunnel slot before 503 (YouTube opens many parallel connections) |

Server-side proxy env (deploy-server):

| Variable | Default | Meaning |
|----------|---------|---------|
| `DEPLOY_PROXY_MAX_CONCURRENT_TUNNELS` | (unset) | Max simultaneous upstream connects |
| `DEPLOY_PROXY_TUNNEL_WAIT_TIMEOUT_SEC` | (unset) | How long clients wait for an admission slot |
| `DEPLOY_PROXY_CONNECT_TIMEOUT_SEC` | 30 | Upstream `TcpStream::connect` timeout (seconds) |
| `DEPLOY_PROXY_PREFER_IPV6` | 0 | Set `1` to try AAAA before A on hostname connects |
| `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON` | (unset) | Map IP→hostname for RAW connects, e.g. Telegram DC |
| `DEPLOY_EGRESS_POLICY_JSON` | (unset) | Route matched hosts/CIDRs via wire egress (VLESS/SOCKS5) |

Expected startup logs: `gRPC channel ready`, `bootstrap tunnel → 1.1.1.1:53 via gRPC`, `N tunnel workers`, `prewarmed N gRPC DNS tunnels`. If bootstrap fails with `upstream DNS connect failed`, check server egress to `:53`.

### macOS service (LaunchDaemon)

Auto-start `pirate board` at login (requires `pirate auth` and sing-box):

```bash
./scripts/install-pirate-board-macos.sh \
  --url https://shop.example.com:50051 \
  --settings ~/pirate-vpn.conf

# manage
./scripts/install-pirate-board-macos.sh status
./scripts/install-pirate-board-macos.sh stop
./scripts/install-pirate-board-macos.sh uninstall
```

Logs: `/var/log/pirate/board.log`. The daemon runs as root (TUN) but uses your `HOME` for `identity.json`.

## VPN consumer flow (`pirate auth-vpn`)

Admin creates a proxy session and shares a compact bundle `{id, url, key, auth}`.

```bash
# 1. Apply bundle from admin (pairing + claim + settings in one step)
pirate auth-vpn '{"id":"user32","url":"https://shop.example.com/abc","key":"<session_token>","auth":{"token":"...","url":"...","pairing":"..."}}'

# 2. Connect — session_token is read from settings when --url matches the saved profile
pirate board --settings ~/pirate-vpn.conf --url https://shop.example.com/abc
```

The `auth` field is gRPC install JSON from the server dashboard (token, url, pairing). Without `auth`, run `pirate auth '<install-json>'` once before `pirate board`.

Optional advanced flow: `pirate auth-vpn --init` to show your pubkey for admin pre-binding.

Profiles are stored in `~/.config/pirate-client/vpn-profiles.json`.

## Related docs

- RU: [`docs/ru/local-client/README.md`](../../docs/ru/local-client/README.md)
- EN: [`docs/en/local-client/README.md`](../../docs/en/local-client/README.md)
