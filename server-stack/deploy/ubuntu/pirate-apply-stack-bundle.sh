#!/usr/bin/env bash
# Apply a staged Pirate server-stack bundle (root only). Invoked via sudo from deploy-server.
# Usage: pirate-apply-stack-bundle.sh <bundle_root_abs> <version_label> [apply_options.json]
# bundle_root: directory containing bin/deploy-server, bin/control-api (e.g. .../pirate-linux-amd64).
# Optional apply_options.json (OTA UI transitions): written by deploy-server; mode enable_ui|disable_ui.

set -euo pipefail

if [[ "${EUID:-0}" -ne 0 ]]; then
  echo "pirate-apply-stack-bundle.sh: must run as root" >&2
  exit 1
fi

BUNDLE_ROOT="${1:-}"
VERSION_LABEL="${2:-}"
APPLY_JSON_PATH="${3:-}"

if [[ -z "$BUNDLE_ROOT" || -z "$VERSION_LABEL" ]]; then
  echo "usage: pirate-apply-stack-bundle.sh <bundle_root_abs> <version_label> [apply_options.json]" >&2
  exit 1
fi

if [[ -n "$APPLY_JSON_PATH" ]]; then
  case "$APPLY_JSON_PATH" in
    /var/lib/pirate/*) ;;
    *)
      echo "pirate-apply-stack-bundle.sh: apply json must be under /var/lib/pirate/" >&2
      exit 1
      ;;
  esac
  if [[ ! -f "$APPLY_JSON_PATH" ]]; then
    echo "pirate-apply-stack-bundle.sh: not found: $APPLY_JSON_PATH" >&2
    exit 1
  fi
fi

# Reject path traversal / unexpected roots (deploy-server only passes paths under /var/lib/pirate).
case "$BUNDLE_ROOT" in
  /var/lib/pirate/*) ;;
  *)
    echo "pirate-apply-stack-bundle.sh: bundle_root must be under /var/lib/pirate/" >&2
    exit 1
    ;;
esac

if [[ ! -d "$BUNDLE_ROOT" ]]; then
  echo "pirate-apply-stack-bundle.sh: not a directory: $BUNDLE_ROOT" >&2
  exit 1
fi

BIN_DIR="$BUNDLE_ROOT/bin"
for b in deploy-server control-api client; do
  if [[ ! -f "$BIN_DIR/$b" ]]; then
    echo "pirate-apply-stack-bundle.sh: missing $BIN_DIR/$b" >&2
    exit 1
  fi
done

HOST_ARCH="$(uname -m)"
BIN_ARCH="$(file -b "$BIN_DIR/deploy-server" 2>/dev/null || true)"
if [[ "$HOST_ARCH" == "aarch64" ]] && [[ "$BIN_ARCH" == *"x86-64"* ]]; then
  echo "pirate-apply-stack-bundle.sh: bundle is x86_64 but host is aarch64" >&2
  exit 1
fi

echo "==> install binaries -> /usr/local/bin"
install -m 0755 "$BIN_DIR/deploy-server" /usr/local/bin/deploy-server
install -m 0755 "$BIN_DIR/control-api" /usr/local/bin/control-api
if command -v strings >/dev/null 2>&1; then
  if ! strings /usr/local/bin/control-api 2>/dev/null | grep -q 'sing_box_ingress'; then
    echo "warning: control-api lacks sing_box_ingress (bundle built from outdated server-stack); host-services Install for sing-box will fail until you rebuild and re-apply OTA" >&2
  fi
fi
install -m 0755 "$BIN_DIR/client" /usr/local/bin/client
# Must match install.sh: OTA previously refreshed only `client`, leaving a stale `pirate` ELF
# when the host was installed from a bundle that shipped both names.
if [[ -f "$BIN_DIR/pirate" ]]; then
  install -m 0755 "$BIN_DIR/pirate" /usr/local/bin/pirate
else
  ( cd /usr/local/bin && ln -sf client pirate )
fi
# Out-of-band lifecycle agent (same binary as in fresh install.sh); optional in older bundles.
if [[ -f "$BIN_DIR/pirate-host-agent" ]]; then
  echo "==> install pirate-host-agent -> /usr/local/bin"
  install -m 0755 "$BIN_DIR/pirate-host-agent" /usr/local/bin/pirate-host-agent
fi
# Stack tunnel API (HTTP control + gRPC relay); must match install.sh — OTA previously skipped this binary/unit.
if [[ -f "$BIN_DIR/stack-tun-api" ]]; then
  echo "==> install stack-tun-api (tunnel relay) -> /usr/local/bin"
  install -m 0755 "$BIN_DIR/stack-tun-api" /usr/local/bin/stack-tun-api
  mkdir -p /var/lib/pirate/stack-tun-api
  chown pirate:pirate /var/lib/pirate/stack-tun-api
  chmod 0750 /var/lib/pirate/stack-tun-api
fi
if [[ -f "$BIN_DIR/ingress-manager" ]]; then
  echo "==> install ingress-manager (sing-box config gen) -> /usr/local/bin"
  install -m 0755 "$BIN_DIR/ingress-manager" /usr/local/bin/ingress-manager
  mkdir -p /etc/sing-box/certs
  chmod 750 /etc/sing-box /etc/sing-box/certs 2>/dev/null || true
  chown root:pirate /etc/sing-box /etc/sing-box/certs 2>/dev/null || true
fi
if [[ -f "$BIN_DIR/ingress-stats-sync" ]]; then
  echo "==> install ingress-stats-sync -> /usr/local/bin"
  install -m 0755 "$BIN_DIR/ingress-stats-sync" /usr/local/bin/ingress-stats-sync
  mkdir -p /var/lib/pirate
  chmod 750 /var/lib/pirate 2>/dev/null || true
  chown root:pirate /var/lib/pirate 2>/dev/null || true
fi

UI_SRC="$BUNDLE_ROOT/share/ui/dist"
if [[ -f "$UI_SRC/index.html" ]]; then
  echo "==> frontend -> /var/lib/pirate/ui/dist"
  rm -rf /var/lib/pirate/ui/dist
  install -d -o pirate -g pirate -m 0755 /var/lib/pirate/ui
  cp -a "$UI_SRC" /var/lib/pirate/ui/dist
  chown -R pirate:pirate /var/lib/pirate/ui
  if command -v nginx >/dev/null 2>&1; then
    chmod o+x /var/lib/pirate 2>/dev/null || true
  fi
fi

SYSTEMD_SRC="$BUNDLE_ROOT/systemd"
if [[ -d "$SYSTEMD_SRC" ]]; then
  for u in deploy-server.service control-api.service pirate-host-agent.service pirate-stack-tun-api.service pirate-sing-box.service pirate-ingress-stats.service pirate-ingress-stats.timer; do
    if [[ ! -f "$SYSTEMD_SRC/$u" ]]; then
      continue
    fi
    if [[ "$u" == "pirate-stack-tun-api.service" ]] && [[ ! -f /usr/local/bin/stack-tun-api ]]; then
      continue
    fi
    if [[ "$u" == "pirate-sing-box.service" ]] && [[ ! -f /usr/local/bin/ingress-manager ]]; then
      continue
    fi
    if [[ "$u" == "pirate-ingress-stats.service" || "$u" == "pirate-ingress-stats.timer" ]] && [[ ! -f /usr/local/bin/ingress-stats-sync ]]; then
      continue
    fi
    install -m 0644 "$SYSTEMD_SRC/$u" "/etc/systemd/system/$u"
  done
  systemctl daemon-reload
  if [[ -f /usr/local/bin/ingress-stats-sync ]] \
    && [[ -f /etc/systemd/system/pirate-ingress-stats.service ]] \
    && [[ -f /etc/systemd/system/pirate-ingress-stats.timer ]]; then
    echo "==> ingress-stats-sync timer"
    systemctl enable --now pirate-ingress-stats.timer 2>/dev/null || true
  fi
fi

# First-time token + enable when the new bundle ships pirate-host-agent (OTA on hosts installed before host-agent existed).
if [[ -f /usr/local/bin/pirate-host-agent ]] && [[ -f /etc/systemd/system/pirate-host-agent.service ]]; then
  echo "==> pirate-host-agent (env + enable)"
  if [[ ! -f /etc/pirate-host-agent.env ]]; then
    if command -v openssl >/dev/null 2>&1; then
      _HA_TOKEN="$(openssl rand -hex 32)"
    elif command -v python3 >/dev/null 2>&1; then
      _HA_TOKEN="$(python3 -c "import secrets; print(secrets.token_hex(32))")"
    else
      _HA_TOKEN=""
    fi
    if [[ -n "${_HA_TOKEN:-}" ]]; then
      umask 077
      {
        echo "PIRATE_HOST_AGENT_TOKEN=${_HA_TOKEN}"
        echo "PIRATE_HOST_AGENT_BIND=127.0.0.1:9443"
      } >/etc/pirate-host-agent.env
      chmod 0600 /etc/pirate-host-agent.env
      echo "created /etc/pirate-host-agent.env — save the token for Pirate Client (host-agent)." >&2
    else
      echo "warning: could not generate /etc/pirate-host-agent.env (install openssl or python3), host-agent may fail to start" >&2
    fi
  fi
  systemctl enable pirate-host-agent.service 2>/dev/null || true
fi

echo "$VERSION_LABEL" > /var/lib/pirate/server-stack-version
chown pirate:pirate /var/lib/pirate/server-stack-version
chmod 0644 /var/lib/pirate/server-stack-version

if [[ -f "$BUNDLE_ROOT/server-stack-manifest.json" ]]; then
  install -m 0644 "$BUNDLE_ROOT/server-stack-manifest.json" /var/lib/pirate/server-stack-manifest.json
  chown pirate:pirate /var/lib/pirate/server-stack-manifest.json
fi

# Sync helper scripts from bundle to host (SMB, host-env writer, nginx helpers, OTA apply script itself).
LIB_SRC="$BUNDLE_ROOT/lib/pirate"
SUDOERS_FRAG_NAME=99-pirate-smb.sudoers.fragment
if [[ -d "$LIB_SRC" ]]; then
  echo "==> sync helper scripts -> /usr/local/lib/pirate"
  install -d -m 0755 /usr/local/lib/pirate
  shopt -s nullglob
  for _pf in "$LIB_SRC"/*.sh; do
    _bn="$(basename "$_pf")"
    install -m 0755 "$_pf" "/usr/local/lib/pirate/$_bn"
  done
  for _pf in "$LIB_SRC"/*.service "$LIB_SRC"/*.timer; do
    _bn="$(basename "$_pf")"
    install -m 0644 "$_pf" "/usr/local/lib/pirate/$_bn"
  done
  shopt -u nullglob
  if [[ -f "$LIB_SRC/$SUDOERS_FRAG_NAME" ]]; then
    install -m 0644 "$LIB_SRC/$SUDOERS_FRAG_NAME" "/usr/local/lib/pirate/$SUDOERS_FRAG_NAME"
  fi
fi

if [[ -f /usr/local/bin/stack-tun-api ]] && [[ -f /etc/systemd/system/pirate-stack-tun-api.service ]]; then
  ENSURE=/usr/local/lib/pirate/pirate-ensure-stack-tun-env.sh
  if [[ ! -f "$ENSURE" ]] && [[ -f "$BUNDLE_ROOT/lib/pirate/pirate-ensure-stack-tun-env.sh" ]]; then
    ENSURE="$BUNDLE_ROOT/lib/pirate/pirate-ensure-stack-tun-env.sh"
  fi
  if [[ -f "$ENSURE" ]]; then
    echo "==> stack-tun-api env (/etc/pirate-stack-tun-api.env)"
    bash "$ENSURE"
    systemctl daemon-reload
    if systemctl is-active --quiet pirate-stack-tun-api.service 2>/dev/null; then
      systemctl restart pirate-stack-tun-api.service || true
    fi
  fi
fi

# Desktop file storage: PIRATE_STORAGE_ROOT + .pirate-tmp, optional line in /etc/pirate-deploy.env
if [[ -x /usr/local/lib/pirate/pirate-ensure-file-storage.sh ]]; then
  echo "==> file storage (PIRATE_STORAGE_ROOT / pirate-ensure-file-storage.sh)"
  /usr/local/lib/pirate/pirate-ensure-file-storage.sh
fi

# Sudoers must match install.sh: canonical file is 99-pirate-smb.sudoers.fragment (bundled under lib/pirate).
SUDOERS_PIRATE=/etc/sudoers.d/99-pirate-smb
FRAG_BUNDLE="$LIB_SRC/$SUDOERS_FRAG_NAME"
FRAG_HOST="/usr/local/lib/pirate/$SUDOERS_FRAG_NAME"
if [[ -f "$FRAG_BUNDLE" ]]; then
  install -m 0440 "$FRAG_BUNDLE" "$SUDOERS_PIRATE"
elif [[ -f "$FRAG_HOST" ]]; then
  install -m 0440 "$FRAG_HOST" "$SUDOERS_PIRATE"
else
  cat >"$SUDOERS_PIRATE" <<'SUDOERS'
# Pirate: non-interactive sudo for SMB helpers, stack OTA, and dashboard host env writer (control-api).
# Legacy bundle without 99-pirate-smb.sudoers.fragment — NOPASSWD list must match install.sh.
pirate ALL=(root) NOPASSWD: /usr/local/lib/pirate/pirate-smb-mount.sh, /usr/local/lib/pirate/pirate-smb-umount.sh, /usr/local/lib/pirate/pirate-storage-bind.sh, /usr/local/lib/pirate/pirate-apply-stack-bundle.sh, /usr/local/lib/pirate/pirate-write-deploy-env.sh, /usr/local/lib/pirate/pirate-ensure-nginx.sh, /usr/local/lib/pirate/pirate-nginx-apply-site.sh, /usr/local/lib/pirate/pirate-nginx-ops.sh, /usr/local/lib/pirate/pirate-antiddos-apply.sh, /usr/local/lib/pirate/pirate-host-agent-reboot.sh, /usr/bin/certbot, /usr/bin/test, /usr/bin/openssl
pirate ALL=(root) NOPASSWD:SETENV: /usr/local/lib/pirate/pirate-host-service.sh
SUDOERS
  chmod 0440 "$SUDOERS_PIRATE"
fi
if command -v visudo >/dev/null 2>&1; then
  visudo -c -f "$SUDOERS_PIRATE" >/dev/null
fi

if [[ -n "$APPLY_JSON_PATH" ]] && command -v python3 >/dev/null 2>&1; then
  echo "==> stack apply options (OTA UI transition)"
  export PIRATE_BUNDLE_ROOT="$BUNDLE_ROOT"
  export PIRATE_APPLY_JSON="$APPLY_JSON_PATH"
  python3 <<'PY'
import json, os, subprocess, sys

bundle = os.environ["PIRATE_BUNDLE_ROOT"]
with open(os.environ["PIRATE_APPLY_JSON"], "r", encoding="utf-8") as f:
    j = json.load(f)
mode = j.get("mode") or ""

def read_env(path):
    out = {}
    try:
        with open(path, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if not line or line.startswith("#") or "=" not in line:
                    continue
                k, v = line.split("=", 1)
                out[k.strip()] = v
    except FileNotFoundError:
        pass
    return out

def write_env(path, d):
    order = [
        "DEPLOY_SQLITE_URL", "DEPLOY_ROOT", "GRPC_ENDPOINT", "CONTROL_API_PORT", "RUST_LOG",
        "CONTROL_API_BIND", "DEPLOY_ALLOW_SERVER_STACK_UPDATE", "CONTROL_API_HOST_STATS_SERIES",
        "CONTROL_API_HOST_STATS_STREAM", "CONTROL_UI_ADMIN_USERNAME", "CONTROL_UI_ADMIN_PASSWORD",
        "CONTROL_API_JWT_SECRET", "DEPLOY_GRPC_PUBLIC_URL", "GRPC_SIGNING_KEY_PATH",
    ]
    lines = []
    seen = set()
    for k in order:
        if k in d:
            lines.append(f"{k}={d[k]}")
            seen.add(k)
    for k in sorted(d.keys()):
        if k not in seen:
            lines.append(f"{k}={d[k]}")
    with open(path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    os.chmod(path, 0o640)
    subprocess.run(["chown", "root:pirate", path], check=False)

ENV_PATH = "/etc/pirate-deploy.env"

if mode == "disable_ui":
    subprocess.run(["rm", "-rf", "/var/lib/pirate/ui/dist"], check=False)
    d = read_env(ENV_PATH)
    for k in ("CONTROL_UI_ADMIN_USERNAME", "CONTROL_UI_ADMIN_PASSWORD", "CONTROL_API_JWT_SECRET"):
        d.pop(k, None)
    nginx_keep = bool(j.get("nginx_keep_api_proxy"))
    if not nginx_keep:
        subprocess.run(["rm", "-f", "/etc/nginx/sites-enabled/pirate"], check=False)
        subprocess.run(["systemctl", "try-reload-or-restart", "nginx"], check=False)
    else:
        ng = os.path.join(bundle, "nginx")
        src = os.path.join(ng, "nginx-pirate-api-only.conf")
        if os.path.isfile(src):
            subprocess.run(["install", "-m", "0644", src, "/etc/nginx/sites-available/pirate"], check=True)
            subprocess.run(["ln", "-sf", "/etc/nginx/sites-available/pirate",
                            "/etc/nginx/sites-enabled/pirate"], check=False)
            subprocess.run(["nginx", "-t"], check=True)
            subprocess.run(["systemctl", "reload", "nginx"], check=False)
    write_env(ENV_PATH, d)
    sys.exit(0)

if mode == "enable_ui":
    domain = (j.get("domain") or "").strip()
    user = (j.get("ui_admin_username") or "admin").strip()
    pw = (j.get("ui_admin_password") or "").strip()
    if not pw:
        pw = subprocess.check_output(["openssl", "rand", "-base64", "24"]).decode().strip()
    jwt = subprocess.check_output(["openssl", "rand", "-base64", "48"]).decode().replace("\n", "")
    d = read_env(ENV_PATH)
    d.setdefault("DEPLOY_SQLITE_URL", "sqlite:///var/lib/pirate/deploy/deploy.db")
    d.setdefault("DEPLOY_ROOT", "/var/lib/pirate/deploy")
    d.setdefault("GRPC_ENDPOINT", "http://[::1]:50051")
    d.setdefault("CONTROL_API_PORT", "8080")
    d.setdefault("RUST_LOG", "info")
    d.setdefault("CONTROL_API_BIND", "127.0.0.1")
    d["DEPLOY_ALLOW_SERVER_STACK_UPDATE"] = "1" if j.get("deploy_allow_server_stack_update") else "0"
    d["CONTROL_API_HOST_STATS_SERIES"] = "1" if j.get("control_api_host_stats_series") else "0"
    d["CONTROL_API_HOST_STATS_STREAM"] = "1" if j.get("control_api_host_stats_stream") else "0"
    d["CONTROL_UI_ADMIN_USERNAME"] = user
    d["CONTROL_UI_ADMIN_PASSWORD"] = pw
    d["CONTROL_API_JWT_SECRET"] = jwt
    if domain:
        d["DEPLOY_GRPC_PUBLIC_URL"] = f"http://{domain}:50051"
    else:
        try:
            ip = subprocess.check_output(["hostname", "-I"]).decode().split()[0].strip()
        except Exception:
            ip = "127.0.0.1"
        d["DEPLOY_GRPC_PUBLIC_URL"] = f"http://{ip}:50051"
    write_env(ENV_PATH, d)
    install_nginx = bool(j.get("install_nginx"))
    if install_nginx:
        _env = {**os.environ, "DEBIAN_FRONTEND": "noninteractive"}
        subprocess.run(["apt-get", "update", "-qq"], env=_env, check=True)
        subprocess.run(
            ["apt-get", "install", "-y", "-qq", "nginx", "openssl", "ca-certificates"],
            env=_env,
            check=True,
        )
        ng = os.path.join(bundle, "nginx")
        if domain and os.path.isfile(os.path.join(ng, "nginx-pirate-site-domain.conf.in")):
            names = domain if domain.startswith("www.") else f"{domain} www.{domain}"
            tmpl = open(os.path.join(ng, "nginx-pirate-site-domain.conf.in"), "r", encoding="utf-8").read()
            open("/etc/nginx/sites-available/pirate", "w", encoding="utf-8").write(
                tmpl.replace("__pirate_SERVER_NAMES__", names)
            )
        elif os.path.isfile(os.path.join(ng, "nginx-pirate-site.conf")):
            subprocess.run(
                ["install", "-m", "0644", os.path.join(ng, "nginx-pirate-site.conf"),
                 "/etc/nginx/sites-available/pirate"],
                check=True,
            )
        if os.path.isfile("/etc/nginx/sites-enabled/default"):
            try:
                os.remove("/etc/nginx/sites-enabled/default")
            except FileNotFoundError:
                pass
        subprocess.run(["ln", "-sf", "/etc/nginx/sites-available/pirate", "/etc/nginx/sites-enabled/pirate"], check=False)
        subprocess.run(["nginx", "-t"], check=True)
        subprocess.run(["systemctl", "enable", "nginx"], check=False)
        subprocess.run(["systemctl", "restart", "nginx"], check=True)
        subprocess.run(["chmod", "o+x", "/var/lib/pirate"], check=False)
    sys.exit(0)

sys.exit(0)
PY
  _py_st=$?
  if [[ "$_py_st" -ne 0 ]]; then
    echo "pirate-apply-stack-bundle.sh: apply json handler failed" >&2
    exit 1
  fi
  _mode="$(python3 -c "import json; print(json.load(open('$APPLY_JSON_PATH')).get('mode',''))")"
  if [[ "$_mode" == "enable_ui" ]]; then
    echo "==> control-api bootstrap-grpc-key (enable_ui)"
    sudo -u pirate env DEPLOY_ROOT=/var/lib/pirate/deploy /usr/local/bin/control-api bootstrap-grpc-key || true
    GRPC_KEY_LINE='GRPC_SIGNING_KEY_PATH=/var/lib/pirate/deploy/.keys/control_api_ed25519.json'
    if grep -q '^GRPC_SIGNING_KEY_PATH=' /etc/pirate-deploy.env 2>/dev/null; then
      sed -i "s|^GRPC_SIGNING_KEY_PATH=.*|${GRPC_KEY_LINE}|" /etc/pirate-deploy.env
    else
      echo "$GRPC_KEY_LINE" >> /etc/pirate-deploy.env
    fi
    chmod 0640 /etc/pirate-deploy.env
    chown root:pirate /etc/pirate-deploy.env
  fi
fi

echo "==> schedule service restarts (delayed so gRPC client can read OK first)"
# Restart deploy-server first (gRPC), then control-api (HTTP).
STAMP="$(date +%s%N)"
systemd-run --unit="pirate-restart-stack-${STAMP}" --on-active=2s \
  /usr/bin/systemctl restart deploy-server.service

systemd-run --unit="pirate-restart-ca-${STAMP}" --on-active=5s \
  /usr/bin/systemctl restart control-api.service

if [[ -f /etc/systemd/system/pirate-host-agent.service ]] && [[ -f /usr/local/bin/pirate-host-agent ]]; then
  systemd-run --unit="pirate-restart-ha-${STAMP}" --on-active=7s \
    /usr/bin/systemctl restart pirate-host-agent.service
fi

echo "ok: server-stack $VERSION_LABEL staged; services will restart shortly"
