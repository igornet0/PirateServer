# PirateVPN — standalone UI

Lightweight Tauri app for importing VPN bundles and connecting via sing-box TUN.

## First connect / setup

On the first connection, PirateVPN:

1. Opens a **setup progress** window with a live log
2. Installs **sing-box** into `~/.config/pirate-client/bin/` (same config dir on Windows/macOS/Linux) if not bundled in the app
3. Then requests **administrator privileges** for TUN mode

Repeat connects skip setup and go straight to the tunnel steps.

## TUN / administrator privileges

On macOS, Linux, and Windows, system VPN (sing-box TUN) needs elevated privileges. When you tap **Connect**, PirateVPN:

1. Runs first-time setup if needed (see above)
2. Shows a native **administrator password** dialog (macOS), **pkexec** prompt (Linux), or **UAC** (Windows)
3. Starts a privileged `--tunnel-worker` subprocess with sing-box
4. On **Disconnect**, stops that process (macOS may ask for the password again)

No manual `sudo pirate-vpn board` in Terminal is required.

## Dev

```bash
cd local-stack/vpn-ui
npm install
npm run tauri:dev
```

Requires sing-box for connect (TUN mode):

```bash
# from repo root
SINGBOX_OUT=local-stack/vpn-ui/src-tauri/bundled/cli/sing-box ./scripts/fetch-sing-box.sh
```

Windows build fetch:

```bash
PLATFORM=windows ARCH=amd64 SINGBOX_OUT=local-stack/vpn-ui/src-tauri/bundled/cli/sing-box.exe ./scripts/fetch-sing-box.sh
```

## Build

```bash
make pirate-vpn-ui-release    # debug cargo + vite
make dist-vpn-ui-macos-dmg    # release DMG (macOS)
```

## Mobile (iOS + Android)

PirateVPN mobile uses **Tauri 2 Mobile** with a native VPN layer:

- **Android**: `VpnService` + sing-box **libbox** + Rust `vpn-mobile-core` (board proxy, DNS relay)
- **iOS**: Network Extension (`PacketTunnelProvider`) + libbox + shared App Group config

### Prerequisites

| Platform | Tools |
|----------|-------|
| **iOS** | macOS, Xcode 15+, Apple Developer account (Network Extension entitlement) |
| **Android** | Android Studio, NDK r28, JDK 17 |
| **Both** | Rust mobile targets, sing-box libbox (`make fetch-libbox`) |

### One-time init

```bash
make pirate-vpn-ui-ios-init       # generates src-tauri/gen/apple Xcode project
make pirate-vpn-ui-android-init   # generates src-tauri/gen/android Gradle project
```

After `ios init`, add the **Packet Tunnel** extension target in Xcode using
`local-stack/tauri-plugin-pirate-vpn/ios/PacketTunnelProvider/` and entitlements from
`local-stack/tauri-plugin-pirate-vpn/permissions/ios/network-extension.entitlements`.

Set `bundle.iOS.developmentTeam` in `src-tauri/tauri.conf.json` to your Apple team ID.

### Dev / sideload

```bash
make fetch-libbox
make pirate-vpn-ui-android-dev    # install debug APK on connected device
make pirate-vpn-ui-ios-dev        # deploy to iPhone / simulator
```

### Release artifacts

```bash
make dist-vpn-ui-android          # dist/pirate-vpn-ui-android-arm64-<version>-<date>.apk
make dist-vpn-ui-ios              # dist/pirate-vpn-ui-ios-arm64-<version>-<date>.ipa
make dist-vpn-ui-mobile-all       # both
```

libbox artifacts: see `src-tauri/gen/MOBILE_LIBS.md` (created by `make fetch-libbox`).

### Mobile UI differences

- No administrator password dialog (OS grants TUN via VPN permission)
- Connect uses `vpn_mobile_start` / `vpn_mobile_stop`
- Rules editor opens in-app (`?rulesWindow=1`) instead of a second window
- QR import uses camera scanner on mobile; desktop keeps file picker

## Troubleshooting

### `tunnel start timeout`

Usually means the UI could not detect the privileged tunnel worker. Check:

```bash
cat ~/Library/Logs/pirate-vpn-tunnel.log
cat ~/Library/Application\ Support/pirate-client/privileged-tunnel.status.json
```

On macOS the worker runs as root; PirateVPN detects it via PID file and `privileged-tunnel.status.json`.

### `signature verification failed`

gRPC requests are rejected by the server. Typical fixes:

1. Stop any old `pirate board` using a different settings path (`~/pirate-vpn.conf`)
2. Re-import a **fresh** VPN bundle that includes the `auth` field
3. Compare **Public key** in the app with the key bound to your VPN session on the server

Config lives in `~/Library/Application Support/pirate-client/` on macOS (same as `pirate-vpn` CLI).

## Stack

- **UI**: React + Vite + Tailwind (`src/`)
- **Tauri**: `src-tauri/` → `pirate-vpn-app` → `vpn_client`
- **Config**: `~/.config/pirate-client/` (shared with `pirate-vpn` CLI)

## Commands (Tauri invoke)

| Command | Purpose |
|---------|---------|
| `vpn_apply_bundle` | Import `pirate-vpn-auth` JSON |
| `vpn_list_profiles` | List saved profiles |
| `vpn_check_setup` | Check if first-run setup is needed |
| `vpn_run_setup` | Install sing-box; emits `setup-log` events |
| `vpn_start` / `vpn_stop` | Connect / disconnect TUN (desktop) |
| `vpn_mobile_start` / `vpn_mobile_stop` | Connect / disconnect (iOS/Android) |
| `vpn_mobile_request_permission` | Android VPN consent / iOS profile setup |
| `vpn_status` / `vpn_mobile_status` | Running state + last error |
| `vpn_tunnel_speed_test` | RTT + download Mbps through active VPN tunnel |
| `vpn_tunnel_log_tail` | Last N lines of tunnel worker log |
| `vpn_show_pubkey` | Ed25519 public key |
| `pick_and_read_json_file` | Import JSON file |
| `pick_qr_image_file` | Import QR image (decoded in UI) |
