#!/usr/bin/env bash
# Run on the Pirate deploy host (root or sudo) to verify sing-box ingress + VPN gRPC path.
# Usage: sudo ./scripts/verify-vpn-ingress-server.sh [public_host]
#   public_host — e.g. shop.tgcryptomarket.ru (default: first server_name from nginx site)
set -euo pipefail

fail=0
ok() { echo "OK: $*"; }
warn() { echo "WARN: $*" >&2; }
bad() { echo "FAIL: $*" >&2; fail=1; }

PUBLIC_HOST="${1:-}"
if [[ -z "${PUBLIC_HOST// }" ]]; then
  PUBLIC_HOST="$(grep -rh 'server_name' /etc/nginx/sites-enabled/ 2>/dev/null \
    | grep -v '_' | head -1 | awk '{print $2}' | tr -d ';' || true)"
fi
if [[ -z "${PUBLIC_HOST// }" ]]; then
  PUBLIC_HOST="shop.tgcryptomarket.ru"
fi

GRPC_PROBE_BODY=$'\x00\x00\x00\x00\x00'

echo "==> services"
for u in deploy-server control-api nginx pirate-sing-box; do
  if systemctl is-active --quiet "$u" 2>/dev/null; then
    ok "$u active"
  else
    if [[ "$u" == "pirate-sing-box" ]]; then
      warn "$u not active (enable via host-services if needed)"
    else
      bad "$u not active"
    fi
  fi
done

echo "==> control-api sing_box_ingress"
if strings /usr/local/bin/control-api 2>/dev/null | grep -q sing_box_ingress; then
  ok "control-api binary includes sing_box_ingress"
elif systemctl is-active --quiet pirate-sing-box 2>/dev/null \
  && [[ -x /usr/local/bin/ingress-manager ]]; then
  warn "control-api binary is old (no sing_box_ingress in API) — sing-box already running; OTA + restart control-api for dashboard host-services"
else
  bad "control-api missing sing_box_ingress — upload server-stack OTA and: sudo systemctl restart control-api"
fi

echo "==> deploy-server gRPC (internal)"
if ss -tlnp 2>/dev/null | grep -qE '127\.0\.0\.1:50052'; then
  ok "deploy-server listening on 127.0.0.1:50052"
else
  bad "deploy-server not on 127.0.0.1:50052"
fi

echo "==> nginx public gRPC ports"
ss -tlnp 2>/dev/null | grep -E ':443|:50051' | head -5 || bad "nginx not listening on 443/50051"

echo "==> nginx upstream pirate_grpc_h2c"
if grep -rq 'upstream pirate_grpc_h2c' /etc/nginx/ 2>/dev/null; then
  ok "upstream pirate_grpc_h2c defined (ngix-grpc-http)"
else
  warn "upstream pirate_grpc_h2c missing — catalog grpc_pass should use it; see ngix-grpc-http in repo"
fi

echo "==> nginx catalog grpc_pass"
if grep -rq 'catalog' /etc/nginx/ 2>/dev/null && grep -rq 'grpc_pass' /etc/nginx/ 2>/dev/null; then
  if grep -rqE 'grpc_pass grpc://pirate_grpc_h2c/\$' /etc/nginx/ 2>/dev/null \
    || grep -rqE 'grpc_pass grpc://pirate_grpc_h2c/[^;]+' /etc/nginx/sites-enabled/ 2>/dev/null; then
    bad "nginx catalog uses grpc_pass grpc://pirate_grpc_h2c/\$uri — invalid; use rewrite break + grpc_pass grpc://pirate_grpc_h2c;"
  elif grep -rq 'rewrite.*/catalog/.*break' /etc/nginx/ 2>/dev/null \
    && grep -rq 'grpc_pass grpc://pirate_grpc_h2c' /etc/nginx/ 2>/dev/null; then
    ok "nginx catalog → rewrite + grpc://pirate_grpc_h2c"
  elif grep -rq 'grpc_pass.*50052' /etc/nginx/ 2>/dev/null; then
    ok "nginx catalog → grpc://127.0.0.1:50052 (direct; OK alternative)"
  else
    warn "nginx catalog grpc_pass present but pattern not recognized — run live probe below"
  fi
else
  bad "nginx missing catalog grpc_pass — re-run install.sh --nginx or pirate-nginx-apply-site"
fi

echo "==> nginx :443 http2 (required for gRPC on catalog path)"
if grep -rE 'http2 on|listen[[:space:]].*http2' /etc/nginx/sites-enabled/ /etc/nginx/conf.d/ 2>/dev/null | grep -q .; then
  ok "nginx enables HTTP/2 (http2 on or listen ... http2)"
else
  bad "nginx missing HTTP/2 on :443 — gRPC catalog path may return 500/405 HTML"
fi

echo "==> live gRPC probes ($PUBLIC_HOST)"
if command -v curl >/dev/null 2>&1; then
  CODE_ADMIN="$(curl -sS -o /dev/null -w '%{http_code} %{content_type}' \
    -X POST "https://${PUBLIC_HOST}/deploy.DeployService/Pair" \
    -H 'content-type: application/grpc' -H 'te: trailers' \
    --data-binary "$GRPC_PROBE_BODY" 2>/dev/null || echo '000 -')"
  echo "    :443/deploy.DeployService/Pair → $CODE_ADMIN"
  if [[ "$CODE_ADMIN" == *application/grpc* ]] || [[ "$CODE_ADMIN" == 200* ]]; then
    ok "admin gRPC on :443 (/deploy.DeployService) returns application/grpc"
  else
    bad "admin gRPC on :443 failed ($CODE_ADMIN) — add location ~ ^/deploy\\.DeployService/ { grpc_pass grpc://pirate_grpc_h2c; }"
  fi

  CODE_50051="$(curl -sS -o /dev/null -w '%{http_code} %{content_type}' \
    -X POST "https://${PUBLIC_HOST}:50051/deploy.DeployService/Pair" \
    -H 'content-type: application/grpc' -H 'te: trailers' \
    --data-binary "$GRPC_PROBE_BODY" 2>/dev/null || echo '000 -')"
  echo "    :50051/deploy.DeployService/Pair → $CODE_50051"
  if [[ "$CODE_50051" == *application/grpc* ]] || [[ "$CODE_50051" == 200* ]]; then
    ok "direct gRPC on :50051 returns application/grpc"
  else
    bad "direct gRPC on :50051 failed ($CODE_50051)"
  fi

  # Pick any catalog slug/item from control-api DB or use probe path (404 JSON still proves HTTP route).
  CATALOG_SLUG="appointment-setting"
  CATALOG_ITEM="probe-grpc-check"
  CODE_CATALOG="$(curl -sS -o /dev/null -w '%{http_code} %{content_type}' \
    -X POST "https://${PUBLIC_HOST}/catalog/${CATALOG_SLUG}/${CATALOG_ITEM}/deploy.DeployService/Pair" \
    -H 'content-type: application/grpc' -H 'te: trailers' \
    --data-binary "$GRPC_PROBE_BODY" 2>/dev/null || echo '000 -')"
  echo "    :443/catalog/.../deploy.DeployService/Pair → $CODE_CATALOG"
  if [[ "$CODE_CATALOG" == *application/grpc* ]] || [[ "$CODE_CATALOG" == 200* ]]; then
    ok "stealth catalog gRPC on :443 returns application/grpc"
  else
    bad "stealth catalog gRPC on :443 failed ($CODE_CATALOG) — nginx grpc_pass or http2 on :443"
    if [[ -f /var/log/nginx/error.log ]]; then
      echo "    last nginx errors:" >&2
      tail -5 /var/log/nginx/error.log >&2 || true
    fi
    echo "    fix: catalog location must rewrite path then grpc_pass upstream name only:" >&2
    echo "      rewrite ^/catalog/[^/]+/[^/]+/(.*)$ /\$1 break;" >&2
    echo "      grpc_pass grpc://pirate_grpc_h2c;" >&2
    echo "    (grpc_pass grpc://pirate_grpc_h2c/\$1 is invalid — nginx error: invalid host in upstream)" >&2
    echo "    then: sudo nginx -t && sudo systemctl reload nginx" >&2
  fi
else
  warn "curl not installed — skipping live gRPC probes"
fi

echo "==> sing-box ingress"
if [[ -f /etc/sing-box/config.json ]]; then
  if /usr/local/bin/sing-box check -c /etc/sing-box/config.json >/dev/null 2>&1; then
    ok "sing-box config valid"
  else
    bad "sing-box check failed for /etc/sing-box/config.json"
  fi
  if command -v python3 >/dev/null 2>&1; then
    PORTS="$(python3 -c "
import json
with open('/etc/sing-box/config.json') as f:
    d=json.load(f)
ports=sorted({ib.get('listen_port') for ib in d.get('inbounds',[]) if isinstance(ib,dict) and ib.get('listen_port')})
print(' '.join(str(p) for p in ports))
")"
    if [[ -n "${PORTS// }" ]]; then
      ok "ingress listen ports: $PORTS"
      UFW_HINT=""
      for p in $PORTS; do UFW_HINT+=" ufw allow ${p}/tcp"; done
      echo "    firewall hint: sudo${UFW_HINT}"
      for p in $PORTS; do
        if ss -tlnp 2>/dev/null | grep -q ":${p} "; then
          ok "sing-box listening on :$p"
        else
          bad "sing-box not listening on :$p"
        fi
      done
    else
      warn "no inbounds in sing-box config (no ingress sessions in DB?)"
    fi
    if command -v python3 >/dev/null 2>&1; then
      if python3 -c "
import json, sys
with open('/etc/sing-box/config.json') as f:
    d=json.load(f)
clash=d.get('experimental',{}).get('clash_api',{})
if not clash.get('external_controller'):
    sys.exit(1)
" 2>/dev/null; then
        ok "sing-box config includes experimental.clash_api (ingress stats)"
      elif [[ -x /usr/local/bin/ingress-stats-sync ]]; then
        bad "sing-box config missing experimental.clash_api — run: sudo /usr/local/lib/pirate/pirate-ingress-reload.sh"
      else
        warn "sing-box config missing clash_api (optional until ingress-stats-sync is installed)"
      fi
    fi
  fi
else
  warn "/etc/sing-box/config.json missing"
fi

if [[ -x /usr/local/bin/ingress-stats-sync ]]; then
  ok "ingress-stats-sync binary present"
  if systemctl is-enabled --quiet pirate-ingress-stats.timer 2>/dev/null; then
    ok "pirate-ingress-stats.timer enabled"
  elif systemctl is-active --quiet pirate-sing-box 2>/dev/null; then
    warn "pirate-ingress-stats.timer not enabled — run: sudo systemctl enable --now pirate-ingress-stats.timer"
  fi
else
  warn "ingress-stats-sync missing — public ingress traffic is not metered until OTA bundle is applied"
  echo "    install: sudo bash /usr/local/lib/pirate/pirate-install-ingress-stats.sh (after OTA)"
fi

DB="${DATABASE_URL:-sqlite:///var/lib/pirate/deploy/deploy.db}"
if [[ -f /etc/pirate-ingress.env ]]; then
  # shellcheck disable=SC1091
  set -a && source /etc/pirate-ingress.env && set +a
  DB="${DATABASE_URL:-$DB}"
fi
if [[ "$DB" == sqlite:* ]]; then
  DBPATH="${DB#sqlite://}"
  DBPATH="${DBPATH#//}"
  if [[ -f "$DBPATH" ]] && command -v sqlite3 >/dev/null 2>&1; then
    echo "==> ingress sessions (DB)"
    sqlite3 "$DBPATH" \
      "SELECT board_label, ingress_listen_port, revoked FROM grpc_proxy_session WHERE ingress_protocol IS NOT NULL;" \
      2>/dev/null || true
  fi
fi

echo "==> proxy egress (Telegram DC / IPv6)"
DEPLOY_ENV="/etc/pirate-deploy.env"
if [[ -f "$DEPLOY_ENV" ]]; then
  if grep -qE '^DEPLOY_PROXY_CONNECT_TIMEOUT_SEC=' "$DEPLOY_ENV" 2>/dev/null; then
    ok "DEPLOY_PROXY_CONNECT_TIMEOUT_SEC set in $DEPLOY_ENV"
  else
    warn "DEPLOY_PROXY_CONNECT_TIMEOUT_SEC unset — default 30s; set 10 for faster fail on blocked targets"
  fi
  if grep -qE '^DEPLOY_PROXY_PREFER_IPV6=1' "$DEPLOY_ENV" 2>/dev/null; then
    ok "DEPLOY_PROXY_PREFER_IPV6=1"
  else
    warn "DEPLOY_PROXY_PREFER_IPV6 not 1 — Telegram hostname fallback may prefer unreachable IPv4"
  fi
  FB_LINE="$(grep -E '^DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON=' "$DEPLOY_ENV" 2>/dev/null | tail -1 || true)"
  if [[ -n "$FB_LINE" ]]; then
    FB_VAL="${FB_LINE#DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON=}"
    FB_VAL="${FB_VAL#\'}"; FB_VAL="${FB_VAL%\'}"
    FB_VAL="${FB_VAL#\"}"; FB_VAL="${FB_VAL%\"}"
    if command -v python3 >/dev/null 2>&1; then
      if python3 -c "import json,sys; json.loads(sys.argv[1])" "$FB_VAL" 2>/dev/null; then
        ok "DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON parses as JSON"
      else
        bad "DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON is not valid JSON — remove extra quotes around the object"
      fi
    else
      warn "python3 missing — cannot validate DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON"
    fi
  else
    warn "DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON unset — deploy-server uses built-in Telegram DC defaults"
  fi
else
  warn "$DEPLOY_ENV missing — proxy egress env not checked"
fi

if command -v nc >/dev/null 2>&1; then
  if nc -zv -w 5 194.221.250.50 443 >/dev/null 2>&1; then
    ok "direct TCP to Telegram DC 194.221.250.50:443 reachable (IPv4 OK)"
  else
    warn "direct TCP to 194.221.250.50:443 failed — expected on many EU hosts; need hostname fallback + IPv6"
  fi
else
  warn "nc not installed — skipping Telegram DC probe"
fi

if command -v getent >/dev/null 2>&1; then
  if getent ahosts web.telegram.org 2>/dev/null | grep -q ':'; then
    ok "web.telegram.org resolves with IPv6 (getent ahosts)"
  elif getent ahosts web.telegram.org >/dev/null 2>&1; then
    warn "web.telegram.org has no IPv6 in getent — DEPLOY_PROXY_PREFER_IPV6 may not help"
  else
    warn "web.telegram.org DNS lookup failed"
  fi
fi

if [[ "$fail" -ne 0 ]]; then
  echo "verify-vpn-ingress-server: one or more checks failed" >&2
  exit 1
fi
echo "verify-vpn-ingress-server: all critical checks passed"
