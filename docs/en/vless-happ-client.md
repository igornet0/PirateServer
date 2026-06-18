# VLESS on mobile (Happ, v2rayNG)

Pirate exports **public sing-box ingress** for third-party clients. This is **not** the same path as the Pirate VPN app (gRPC bootstrap).

## Import (recommended)

1. In admin **Inbounds**, copy the **subscription URL**:
   `https://<host>/api/v1/public/proxy-subscription/<token>`
2. In **Happ**: add subscription → paste URL → update.
3. Happ expects **plain `vless://` lines** (default). Do not paste full Xray JSON unless your client explicitly asks for it.

## If connection fails

| Symptom | Likely cause | Fix |
|---------|--------------|-----|
| Timeout / no connection | Port not listening or firewall | Admin: enable **sing-box ingress**, reload, `ufw allow <port>/tcp` |
| TLS / certificate error | Self-signed ingress cert | Re-import subscription (includes `allowInsecure=1` in URI), or enable **Allow insecure** in Happ |
| Worked before, broken now | Stale port in old profile | Delete profile, re-import subscription (port changes per session) |

## Admin checklist (server)

```bash
sudo /usr/local/lib/pirate/pirate-host-service.sh reload sing_box_ingress
sudo bash /usr/local/lib/pirate/pirate-ingress-doctor.sh
ss -tlnp | grep sing-box
```

Set `INGRESS_UFW_AUTO=1` in `/etc/pirate-ingress.env` to auto-open UFW rules on reload (optional).

## Pirate VPN app vs Happ

- **Pirate VPN** — `pirate-bootstrap` / gRPC `ProxyTunnel`, session limits on deploy-server.
- **Happ / Xray** — direct TCP to `ingress_listen_port` on sing-box (e.g. `:37686`).
