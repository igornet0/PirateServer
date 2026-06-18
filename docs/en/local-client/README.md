# Local Client (EN)

The local client stack powers operator workflows on a workstation: artifact packaging, gRPC server connectivity, and deployment control.

## Modules

- [`local-stack/client`](../../../local-stack/client/README.md) - CLI for pair/status/upload/deploy.
- [`local-stack/desktop-client`](../../../local-stack/desktop-client/README.md) - Rust desktop command backend for Tauri.
- [`local-stack/desktop-ui`](../../../local-stack/desktop-ui/README.md) - `pirate-client` UI application.
- [`local-stack/local-agent`](../../../local-stack/local-agent/README.md) - local agent module for future automation flows.

## Primary Flow

1. Build project artifacts on the workstation.
2. Pair with the target server and validate status.
3. Upload artifact and trigger deploy through gRPC/control API.

## Release updates (`[update]` in `pirate.toml`)

On redeploy when the server already has an active app release:

- **Client** packs `[update].output_path(s)` when set, otherwise `[build]` paths. Force a full artifact: `pirate deploy --full`.
- **Server** with `strategy = "merge"`: keeps files not in the tarball, copies `carry_paths` from the previous release, runs `[update].cmd` before switching `current`.
- **`[update.shared]`** stores durable data under `{project_root}/shared/` with optional symlinks into each release.

Server env for `[update].cmd`: `PIRATE_PROJECT_ROOT`, `PIRATE_RELEASE_DIR`, `PIRATE_PREV_VERSION`, `PIRATE_PREV_RELEASE_DIR`.

## Terminal `pirate` version

After updating the desktop app, `pirate --version` in a shell may still show an older `client=` if an old binary remains on `PATH`. Diagnosis and fix: [client README (Pirate CLI version and PATH)](../../../local-stack/client/README.md#pirate-cli-version-and-path).
