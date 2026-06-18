# VLESS на телефоне (Happ, v2rayNG)

Pirate отдаёт **публичный sing-box ingress** для сторонних клиентов. Это **не** тот же путь, что приложение Pirate VPN (gRPC bootstrap).

## Импорт (рекомендуется)

1. В админке **Inbounds** скопируйте **subscription URL**:
   `https://<host>/api/v1/public/proxy-subscription/<token>`
2. В **Happ**: добавить подписку → вставить URL → обновить.
3. Happ ожидает **plain `vless://` строки** (по умолчанию). Не вставляйте полный Xray JSON, если клиент явно этого не просит.

## Если не подключается

| Симптом | Причина | Решение |
|---------|---------|---------|
| Таймаут / нет соединения | Порт не слушает или firewall | Админ: включить **sing-box ingress**, reload, `ufw allow <port>/tcp` |
| Ошибка TLS / сертификата | Self-signed на ingress | Заново импортировать subscription (`allowInsecure=1` в URI) или **Allow insecure** в Happ |
| Раньше работало | Устаревший порт в профиле | Удалить профиль, импортировать subscription заново |

## Чеклист для админа (сервер)

```bash
sudo /usr/local/lib/pirate/pirate-host-service.sh reload sing_box_ingress
sudo bash /usr/local/lib/pirate/pirate-ingress-doctor.sh
ss -tlnp | grep sing-box
```

В `/etc/pirate-ingress.env` можно задать `INGRESS_UFW_AUTO=1` для автоматического `ufw allow` при reload.

## Pirate VPN vs Happ

- **Pirate VPN** — `pirate-bootstrap` / gRPC `ProxyTunnel`, лимиты на deploy-server.
- **Happ / Xray** — прямой TCP на `ingress_listen_port` sing-box (например `:37686`).
