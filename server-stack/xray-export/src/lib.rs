//! Xray-core client config from `grpc_proxy_session` (public ingress on host).
//!
//! Maps sing-box-shaped `ingress_config_json` / `ingress_tls_json` to common Xray fields where possible.

mod routing;

use base64::Engine;
use deploy_db::GrpcProxySessionRow;
use serde_json::{json, Value};

/// Public address clients use to reach the host ingress (DNS / TLS).
#[derive(Debug, Clone)]
pub struct XrayExportOptions {
    pub server_address: String,
    /// Optional SNI / Reality server name override (`DEPLOY_SUBSCRIPTION_TLS_SNI`).
    pub tls_server_name: Option<String>,
}

fn proto_to_xray_protocol(p: i16) -> Option<&'static str> {
    match p {
        1 => Some("vless"),
        2 => Some("vmess"),
        3 => Some("trojan"),
        4 => Some("shadowsocks"),
        5 => Some("socks"),
        6 => Some("hysteria2"),
        _ => None,
    }
}

fn normalize_tls_sni(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return String::new();
    }
    let without_scheme = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .unwrap_or(s);
    without_scheme
        .split(&['/', '?', '#'][..])
        .next()
        .unwrap_or(without_scheme)
        .trim()
        .to_string()
}

/// Pirate ingress TLS is self-signed by default (`pirate-ingress-sync-certs.sh`); third-party
/// clients (Happ, v2rayNG) need `allowInsecure` unless `public_ca: true` in ingress_tls_json.
fn apply_ingress_tls_client_options(
    tls_settings: &mut Value,
    ingress_tls: Option<&serde_json::Map<String, Value>>,
) {
    if ingress_tls
        .and_then(|o| o.get("public_ca"))
        .and_then(|x| x.as_bool())
        == Some(true)
    {
        return;
    }
    if ingress_tls
        .and_then(|o| o.get("allow_insecure"))
        .and_then(|x| x.as_bool())
        == Some(false)
    {
        return;
    }
    tls_settings["allowInsecure"] = json!(true);
}

fn singbox_reality_to_xray_settings(obj: &serde_json::Map<String, Value>) -> Result<Value, String> {
    let reality = obj
        .get("reality")
        .and_then(|v| v.as_object())
        .ok_or_else(|| "reality block missing".to_string())?;
    if reality.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
        return Err("reality not enabled".to_string());
    }
    let server_name = obj
        .get("server_name")
        .and_then(|v| v.as_str())
        .or_else(|| reality.get("handshake").and_then(|h| h.get("server")).and_then(|v| v.as_str()))
        .map(normalize_tls_sni)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "reality server_name missing".to_string())?;
    let public_key = if let Some(pk) = obj.get("public_key").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        pk.to_string()
    } else if let Some(priv_b64) = reality.get("private_key").and_then(|v| v.as_str()) {
        ingress_config::reality::public_key_from_private_b64(priv_b64)?
    } else {
        return Err("reality public_key missing".to_string());
    };
    let short_id = reality
        .get("short_id")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let fingerprint = obj
        .get("fingerprint")
        .and_then(|v| v.as_str())
        .unwrap_or("random");
    let spider_x = obj
        .get("spider_x")
        .and_then(|v| v.as_str())
        .unwrap_or("/");
    Ok(json!({
        "serverName": server_name,
        "publicKey": public_key,
        "shortId": short_id,
        "fingerprint": fingerprint,
        "spiderX": spider_x,
    }))
}

fn merge_stream_settings(
    ingress_tls_json: Option<&str>,
    tls_sni_override: Option<&str>,
) -> Result<Value, String> {
    let mut base = json!({
        "network": "tcp",
        "security": "none"
    });
    let tls_raw = ingress_tls_json
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(t) = tls_raw {
        let v: Value = serde_json::from_str(t).map_err(|e| format!("ingress_tls_json: {e}"))?;
        if let Some(obj) = v.as_object() {
            let enabled = obj
                .get("enabled")
                .and_then(|x| x.as_bool())
                .unwrap_or(true);
            if enabled {
                let reality_enabled = obj
                    .get("reality")
                    .and_then(|r| r.get("enabled"))
                    .and_then(|x| x.as_bool())
                    .unwrap_or(false);
                if reality_enabled {
                    base["security"] = json!("reality");
                    base["realitySettings"] = singbox_reality_to_xray_settings(obj)?;
                } else {
                    base["security"] = json!("tls");
                    let mut tls_settings = json!({});
                    if let Some(sn) = obj
                        .get("server_name")
                        .and_then(|x| x.as_str())
                        .map(normalize_tls_sni)
                        .filter(|s| !s.is_empty())
                    {
                        tls_settings["serverName"] = json!(sn);
                    } else if let Some(sn) = tls_sni_override.map(normalize_tls_sni).filter(|s| !s.is_empty()) {
                        tls_settings["serverName"] = json!(sn);
                    }
                    if let Some(fp) = obj.get("fingerprint").and_then(|x| x.as_str()) {
                        tls_settings["fingerprint"] = json!(fp);
                    }
                    if let Some(alpn) = obj.get("alpn").and_then(|x| x.as_array()) {
                        tls_settings["alpn"] = json!(alpn);
                    }
                    if let Some(u) = obj.get("utls") {
                        tls_settings["utls"] = u.clone();
                    }
                    if tls_settings != json!({}) {
                        apply_ingress_tls_client_options(&mut tls_settings, Some(obj));
                        base["tlsSettings"] = tls_settings;
                    }
                }
            }
        }
    }
    Ok(base)
}

fn outbound_from_row(
    row: &GrpcProxySessionRow,
    addr: &str,
    port: i32,
    stream: Value,
) -> Result<Value, String> {
    let proto = row
        .ingress_protocol
        .ok_or_else(|| "ingress_protocol is NULL".to_string())?;
    let x = proto_to_xray_protocol(proto).ok_or_else(|| format!("unknown ingress_protocol {proto}"))?;
    let cfg = row
        .ingress_config_json
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "ingress_config_json is empty".to_string())?;
    let inner: Value = serde_json::from_str(cfg).map_err(|e| format!("ingress_config_json: {e}"))?;

    match x {
        "vless" => {
            let uuid = inner
                .get("uuid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let flow = inner.get("flow").cloned().unwrap_or(json!(null));
            Ok(json!({
                "protocol": "vless",
                "settings": {
                    "vnext": [{
                        "address": addr,
                        "port": port,
                        "users": [{
                            "id": uuid,
                            "encryption": "none",
                            "flow": flow
                        }]
                    }]
                },
                "streamSettings": stream,
                "tag": "proxy-out"
            }))
        }
        "vmess" => {
            let uuid = inner
                .get("uuid")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let mut user = json!({
                "id": uuid,
                "alterId": inner.get("alterId").and_then(|v| v.as_u64()).unwrap_or(0),
                "security": inner.get("security").cloned().unwrap_or(json!("auto")),
            });
            if let Some(a) = inner.get("alter_id").and_then(|v| v.as_u64()) {
                user["alterId"] = json!(a);
            }
            Ok(json!({
                "protocol": "vmess",
                "settings": {
                    "vnext": [{
                        "address": addr,
                        "port": port,
                        "users": [user]
                    }]
                },
                "streamSettings": stream,
                "tag": "proxy-out"
            }))
        }
        "trojan" => {
            let password = inner
                .get("password")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            Ok(json!({
                "protocol": "trojan",
                "settings": {
                    "servers": [{
                        "address": addr,
                        "port": port,
                        "password": password
                    }]
                },
                "streamSettings": stream,
                "tag": "proxy-out"
            }))
        }
        "shadowsocks" => {
            let method = inner
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("2022-blake3-aes-128-gcm");
            let password = inner
                .get("password")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Ok(json!({
                "protocol": "shadowsocks",
                "settings": {
                    "servers": [{
                        "address": addr,
                        "port": port,
                        "method": method,
                        "password": password
                    }]
                },
                "streamSettings": stream,
                "tag": "proxy-out"
            }))
        }
        "socks" => {
            let mut u = inner.get("username").and_then(|v| v.as_str()).unwrap_or("");
            let mut p = inner.get("password").and_then(|v| v.as_str()).unwrap_or("");
            if u.is_empty() {
                if let Some(up) = inner.get("users").and_then(|v| v.as_array()).and_then(|a| a.first()) {
                    u = up.get("username").and_then(|v| v.as_str()).unwrap_or("");
                    p = up.get("password").and_then(|v| v.as_str()).unwrap_or("");
                }
            }
            Ok(json!({
                "protocol": "socks",
                "settings": {
                    "servers": [{
                        "address": addr,
                        "port": port,
                        "users": [{
                            "user": u,
                            "pass": p
                        }]
                    }]
                },
                "streamSettings": stream,
                "tag": "proxy-out"
            }))
        }
        "hysteria2" => {
            let password = inner
                .get("password")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            Ok(json!({
                "protocol": "hysteria2",
                "settings": {
                    "servers": [{
                        "address": addr,
                        "port": port,
                        "password": password
                    }]
                },
                "streamSettings": stream,
                "tag": "proxy-out"
            }))
        }
        _ => Err(format!("unsupported xray protocol {x}")),
    }
}

fn fragment_name(row: &GrpcProxySessionRow) -> String {
    let label = row.board_label.trim();
    if !label.is_empty() {
        return label.to_string();
    }
    row.public_id.clone().unwrap_or_default()
}

fn stream_query_params(stream: &Value) -> Vec<(String, String)> {
    let mut q = Vec::new();
    let network = stream
        .get("network")
        .and_then(|v| v.as_str())
        .unwrap_or("tcp");
    q.push(("type".into(), network.into()));
    if network == "tcp" {
        q.push(("headerType".into(), "none".into()));
    }

    let security = stream
        .get("security")
        .and_then(|v| v.as_str())
        .unwrap_or("none");
    if security != "none" {
        q.push(("security".into(), security.into()));
    }

    if security == "tls" {
        if let Some(tls) = stream.get("tlsSettings").and_then(|v| v.as_object()) {
            if let Some(sn) = tls.get("serverName").and_then(|v| v.as_str()) {
                q.push(("sni".into(), sn.into()));
            }
            if let Some(fp) = tls.get("fingerprint").and_then(|v| v.as_str()) {
                q.push(("fp".into(), fp.into()));
            }
            if let Some(alpn) = tls.get("alpn").and_then(|v| v.as_array()) {
                let joined = alpn
                    .iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                if !joined.is_empty() {
                    q.push(("alpn".into(), joined));
                }
            }
            if tls.get("allowInsecure").and_then(|v| v.as_bool()) == Some(true) {
                q.push(("allowInsecure".into(), "1".into()));
            }
        }
    } else if security == "reality" {
        if let Some(r) = stream.get("realitySettings").and_then(|v| v.as_object()) {
            if let Some(sn) = r.get("serverName").and_then(|v| v.as_str()) {
                q.push(("sni".into(), sn.into()));
            }
            if let Some(fp) = r.get("fingerprint").and_then(|v| v.as_str()) {
                q.push(("fp".into(), fp.into()));
            }
            if let Some(pbk) = r.get("publicKey").and_then(|v| v.as_str()) {
                q.push(("pbk".into(), pbk.into()));
            }
            if let Some(sid) = r.get("shortId").and_then(|v| v.as_str()) {
                q.push(("sid".into(), sid.into()));
            }
            if let Some(spx) = r.get("spiderX").and_then(|v| v.as_str()) {
                q.push(("spx".into(), spx.into()));
            }
        }
    }
    q
}

fn format_query(params: &[(String, String)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Build a share URI (`vless://`, `vmess://`, `trojan://`, `ss://`) for third-party clients.
pub fn build_share_uri(row: &GrpcProxySessionRow, opts: &XrayExportOptions) -> Result<String, String> {
    if row.revoked {
        return Err("session revoked".into());
    }
    let addr = opts.server_address.trim();
    if addr.is_empty() {
        return Err("server address is empty".into());
    }
    let port = row
        .ingress_listen_port
        .ok_or_else(|| "ingress_listen_port is NULL".to_string())?;
    if port <= 0 || port > 65535 {
        return Err("invalid ingress_listen_port".into());
    }
    let proto = row
        .ingress_protocol
        .ok_or_else(|| "ingress_protocol is NULL".to_string())?;
    let x = proto_to_xray_protocol(proto).ok_or_else(|| format!("unknown ingress_protocol {proto}"))?;
    if matches!(x, "socks" | "hysteria2") {
        return Err("no standard share URI for this protocol".into());
    }
    let cfg = row
        .ingress_config_json
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "ingress_config_json is empty".to_string())?;
    let inner: Value = serde_json::from_str(cfg).map_err(|e| format!("ingress_config_json: {e}"))?;
    let stream = merge_stream_settings(
        row.ingress_tls_json.as_deref(),
        opts.tls_server_name.as_deref(),
    )?;
    let name = fragment_name(row);
    let port_u16 = port as u16;

    match x {
        "vless" => {
            let uuid = inner
                .get("uuid")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "vless uuid missing".to_string())?;
            let mut q = vec![("encryption".into(), "none".into())];
            q.extend(stream_query_params(&stream));
            if let Some(flow) = inner.get("flow").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                q.push(("flow".into(), flow.into()));
            }
            let query = format_query(&q);
            let mut uri = format!("vless://{uuid}@{addr}:{port}");
            if !query.is_empty() {
                uri.push('?');
                uri.push_str(&query);
            }
            if !name.is_empty() {
                uri.push('#');
                uri.push_str(&urlencoding::encode(&name));
            }
            Ok(uri)
        }
        "vmess" => {
            let uuid = inner
                .get("uuid")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "vmess uuid missing".to_string())?;
            let aid = inner
                .get("alterId")
                .or_else(|| inner.get("alter_id"))
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let security = stream
                .get("security")
                .and_then(|v| v.as_str())
                .unwrap_or("none");
            let tls = if security == "tls" || security == "reality" {
                "tls"
            } else {
                ""
            };
            let sni = if security == "tls" {
                stream
                    .get("tlsSettings")
                    .and_then(|v| v.get("serverName"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
            } else if security == "reality" {
                stream
                    .get("realitySettings")
                    .and_then(|v| v.get("serverName"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
            } else {
                ""
            };
            let vmess_obj = json!({
                "v": "2",
                "ps": name,
                "add": addr,
                "port": port_u16.to_string(),
                "id": uuid,
                "aid": aid.to_string(),
                "net": stream.get("network").and_then(|v| v.as_str()).unwrap_or("tcp"),
                "type": "none",
                "host": "",
                "path": "",
                "tls": tls,
                "sni": sni,
            });
            let raw = serde_json::to_string(&vmess_obj).map_err(|e| e.to_string())?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
            Ok(format!("vmess://{b64}"))
        }
        "trojan" => {
            let password = inner
                .get("password")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "trojan password missing".to_string())?;
            let mut q = stream_query_params(&stream);
            q.retain(|(k, _)| k == "sni" || k == "fp" || k == "alpn");
            let query = format_query(&q);
            let mut uri = format!("trojan://{password}@{addr}:{port}");
            if !query.is_empty() {
                uri.push('?');
                uri.push_str(&query);
            }
            if !name.is_empty() {
                uri.push('#');
                uri.push_str(&urlencoding::encode(&name));
            }
            Ok(uri)
        }
        "shadowsocks" => {
            let method = inner
                .get("method")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "shadowsocks method missing".to_string())?;
            let password = inner
                .get("password")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "shadowsocks password missing".to_string())?;
            let cred = format!("{method}:{password}");
            let cred_b64 = base64::engine::general_purpose::STANDARD.encode(cred.as_bytes());
            let mut uri = format!("ss://{cred_b64}@{addr}:{port}");
            if !name.is_empty() {
                uri.push('#');
                uri.push_str(&urlencoding::encode(&name));
            }
            Ok(uri)
        }
        _ => Err(format!("unsupported share URI protocol {x}")),
    }
}

/// Subscription body format for third-party clients (Happ, v2rayN, Shadowrocket).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubscriptionFormat {
    /// Plain `vless://` / `vmess://` lines (Happ, per happ.su docs).
    PlainUri,
    /// Base64-encoded URI list (v2rayN, Shadowrocket).
    Base64Uri,
    /// Full Xray JSON (`?format=json` or `Accept: application/json`).
    XrayJson,
}

/// Pick subscription format from optional `?format=`, `Accept`, and `User-Agent`.
pub fn detect_subscription_format(
    user_agent: Option<&str>,
    accept: Option<&str>,
    format_query: Option<&str>,
) -> SubscriptionFormat {
    if let Some(f) = format_query {
        match f.trim().to_ascii_lowercase().as_str() {
            "json" | "xray" => return SubscriptionFormat::XrayJson,
            "plain" | "uri" | "happ" => return SubscriptionFormat::PlainUri,
            "base64" | "v2rayn" | "shadowrocket" => return SubscriptionFormat::Base64Uri,
            _ => {}
        }
    }
    if let Some(a) = accept {
        let lower = a.to_ascii_lowercase();
        if lower.contains("application/json") && !lower.contains("text/plain") {
            return SubscriptionFormat::XrayJson;
        }
    }
    let ua = user_agent.unwrap_or("").to_ascii_lowercase();
    if ua.contains("happ") {
        return SubscriptionFormat::PlainUri;
    }
    if ua.contains("shadowrocket")
        || ua.contains("v2rayn")
        || ua.contains("v2rayng")
        || ua.contains("nekoray")
    {
        return SubscriptionFormat::Base64Uri;
    }
    SubscriptionFormat::PlainUri
}

/// Build subscription HTTP body (not full Xray JSON).
pub fn build_subscription_body(
    row: &GrpcProxySessionRow,
    opts: &XrayExportOptions,
    format: SubscriptionFormat,
) -> Result<String, String> {
    if format == SubscriptionFormat::XrayJson {
        return Err("use build_xray_client_config for JSON format".into());
    }
    let uri = build_share_uri(row, opts)?;
    let plain = format!("{uri}\n");
    Ok(match format {
        SubscriptionFormat::PlainUri => plain,
        SubscriptionFormat::Base64Uri => {
            base64::engine::general_purpose::STANDARD.encode(plain.as_bytes())
        }
        SubscriptionFormat::XrayJson => unreachable!(),
    })
}

/// Build a full Xray JSON document for importing into Xray / v2rayN clients.
pub fn build_xray_client_config(
    row: &GrpcProxySessionRow,
    opts: &XrayExportOptions,
) -> Result<Value, String> {
    if row.revoked {
        return Err("session revoked".into());
    }
    let addr = opts.server_address.trim();
    if addr.is_empty() {
        return Err("server address is empty".into());
    }
    let port = row
        .ingress_listen_port
        .ok_or_else(|| "ingress_listen_port is NULL".to_string())?;
    if port <= 0 || port > 65535 {
        return Err("invalid ingress_listen_port".into());
    }
    let stream = merge_stream_settings(
        row.ingress_tls_json.as_deref(),
        opts.tls_server_name.as_deref(),
    )?;
    let outbound = outbound_from_row(row, addr, port, stream)?;
    let routing_plan = routing::routing_from_policy_json(&row.policy_json);
    let mut outbounds = vec![outbound, json!({
        "protocol": "freedom",
        "tag": "direct"
    })];
    outbounds.extend(routing::extra_outbounds(&routing_plan));
    Ok(json!({
        "log": { "loglevel": "warning" },
        "inbounds": [{
            "listen": "127.0.0.1",
            "port": 10808,
            "protocol": "socks",
            "settings": { "udp": true },
            "tag": "socks-in"
        }],
        "outbounds": outbounds,
        "routing": routing::build_routing_section(&routing_plan)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn normalize_tls_sni_strips_url_scheme() {
        assert_eq!(
            normalize_tls_sni("https://shop.example.com/path"),
            "shop.example.com"
        );
        assert_eq!(normalize_tls_sni("shop.example.com"), "shop.example.com");
    }

    #[test]
    fn stealth_local_sni_sets_allow_insecure() {
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111"}"#,
            Some(r#"{"enabled":true,"server_name":"abc12345.local"}"#),
        );
        let v = build_xray_client_config(&row, &sample_opts()).unwrap();
        let tls = &v["outbounds"][0]["streamSettings"]["tlsSettings"];
        assert_eq!(tls["serverName"], "abc12345.local");
        assert_eq!(tls["allowInsecure"], true);
    }

    #[test]
    fn public_domain_self_signed_sets_allow_insecure() {
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111"}"#,
            Some(r#"{"enabled":true,"server_name":"shop.example.com"}"#),
        );
        let v = build_xray_client_config(&row, &sample_opts()).unwrap();
        let tls = &v["outbounds"][0]["streamSettings"]["tlsSettings"];
        assert_eq!(tls["serverName"], "shop.example.com");
        assert_eq!(tls["allowInsecure"], true);
    }

    #[test]
    fn public_ca_skips_allow_insecure() {
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111"}"#,
            Some(r#"{"enabled":true,"server_name":"shop.example.com","public_ca":true}"#),
        );
        let v = build_xray_client_config(&row, &sample_opts()).unwrap();
        let tls = &v["outbounds"][0]["streamSettings"]["tlsSettings"];
        assert!(tls.get("allowInsecure").is_none());
    }

    #[test]
    fn vless_minimal_snapshot() {
        let row = GrpcProxySessionRow {
            session_id: "sid".into(),
            client_pubkey_b64: "pk".into(),
            board_label: "b".into(),
            token_sha256_hex: "00".into(),
            subscription_token: None,
            created_at: Utc::now(),
            expires_at: Utc::now(),
            policy_json: "{}".into(),
            bytes_in: 0,
            bytes_out: 0,
            active_ms: 0,
            last_activity_at: None,
            first_open_at: None,
            revoked: false,
            wire_mode: None,
            wire_config_json: None,
            ingress_protocol: Some(1),
            ingress_listen_port: Some(443),
            ingress_listen_udp_port: None,
            ingress_config_json: Some(r#"{"uuid":"11111111-1111-1111-1111-111111111111","flow":"xtls-rprx-vision"}"#.into()),
            ingress_tls_json: Some(r#"{"enabled":true,"server_name":"example.com","alpn":["h2"]}"#.into()),
            ingress_template_version: 1,
            public_id: None,
            catalog_slug: None,
            catalog_item_base: None,
        };
        let v = build_xray_client_config(
            &row,
            &XrayExportOptions {
                server_address: "ingress.example.com".into(),
                tls_server_name: None,
            },
        )
        .unwrap();
        let out = v["outbounds"][0]["protocol"].as_str().unwrap();
        assert_eq!(out, "vless");
        let addr = v["outbounds"][0]["settings"]["vnext"][0]["address"].as_str().unwrap();
        assert_eq!(addr, "ingress.example.com");
    }

    fn sample_row(proto: i16, cfg: &str, tls: Option<&str>) -> GrpcProxySessionRow {
        GrpcProxySessionRow {
            session_id: "sid".into(),
            client_pubkey_b64: "pk".into(),
            board_label: "test-user".into(),
            token_sha256_hex: "00".into(),
            subscription_token: None,
            created_at: Utc::now(),
            expires_at: Utc::now(),
            policy_json: "{}".into(),
            bytes_in: 0,
            bytes_out: 0,
            active_ms: 0,
            last_activity_at: None,
            first_open_at: None,
            revoked: false,
            wire_mode: None,
            wire_config_json: None,
            ingress_protocol: Some(proto),
            ingress_listen_port: Some(443),
            ingress_listen_udp_port: None,
            ingress_config_json: Some(cfg.into()),
            ingress_tls_json: tls.map(str::to_string),
            ingress_template_version: 1,
            public_id: None,
            catalog_slug: None,
            catalog_item_base: None,
        }
    }

    fn sample_opts() -> XrayExportOptions {
        XrayExportOptions {
            server_address: "ingress.example.com".into(),
            tls_server_name: None,
        }
    }

    #[test]
    fn vless_share_uri_reality() {
        let p = ingress_config::reality::RealityTlsParams::generate("www.oracle.com", "random", "/");
        let tls = serde_json::to_string(&ingress_config::reality::build_reality_tls_json(&p)).unwrap();
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111","flow":"xtls-rprx-vision"}"#,
            Some(&tls),
        );
        let uri = build_share_uri(&row, &sample_opts()).unwrap();
        assert!(uri.contains("security=reality"));
        assert!(uri.contains("sni=www.oracle.com"));
        assert!(uri.contains("fp=random"));
        assert!(uri.contains("pbk="));
        assert!(uri.contains(&format!("sid={}", p.short_id)));
        assert!(uri.contains("spx="));
        assert!(uri.contains("flow=xtls-rprx-vision"));
        assert!(!uri.contains("pqv="));
        assert!(!uri.contains("allowInsecure"));
    }

    #[test]
    fn vless_share_uri_tls() {
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111","flow":"xtls-rprx-vision"}"#,
            Some(r#"{"enabled":true,"server_name":"example.com","fingerprint":"chrome"}"#),
        );
        let uri = build_share_uri(&row, &sample_opts()).unwrap();
        assert!(uri.starts_with("vless://11111111-1111-1111-1111-111111111111@ingress.example.com:443?"));
        assert!(uri.contains("encryption=none"));
        assert!(uri.contains("security=tls"));
        assert!(uri.contains("sni=example.com"));
        assert!(uri.contains("allowInsecure=1"));
        assert!(uri.contains("flow=xtls-rprx-vision"));
        assert!(uri.ends_with("#test-user"));
    }

    #[test]
    fn vmess_share_uri() {
        let row = sample_row(
            2,
            r#"{"uuid":"22222222-2222-2222-2222-222222222222","alterId":0}"#,
            Some(r#"{"enabled":true,"server_name":"example.com"}"#),
        );
        let uri = build_share_uri(&row, &sample_opts()).unwrap();
        assert!(uri.starts_with("vmess://"));
        let b64 = uri.trim_start_matches("vmess://");
        let raw = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        let j: Value = serde_json::from_slice(&raw).unwrap();
        assert_eq!(j["add"], "ingress.example.com");
        assert_eq!(j["id"], "22222222-2222-2222-2222-222222222222");
        assert_eq!(j["ps"], "test-user");
    }

    #[test]
    fn trojan_share_uri() {
        let row = sample_row(
            3,
            r#"{"password":"secret-pass"}"#,
            Some(r#"{"enabled":true,"server_name":"example.com"}"#),
        );
        let uri = build_share_uri(&row, &sample_opts()).unwrap();
        assert!(uri.starts_with("trojan://secret-pass@ingress.example.com:443"));
        assert!(uri.contains("sni=example.com"));
    }

    #[test]
    fn export_plain_tcp_when_no_ingress_tls_even_with_sni_override() {
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111"}"#,
            None,
        );
        let opts = XrayExportOptions {
            server_address: "ingress.example.com".into(),
            tls_server_name: Some("shop.example.com".into()),
        };
        let v = build_xray_client_config(&row, &opts).unwrap();
        assert_eq!(
            v["outbounds"][0]["streamSettings"]["security"].as_str(),
            Some("none")
        );
        let uri = build_share_uri(&row, &opts).unwrap();
        assert!(uri.contains("security=none") || !uri.contains("security=tls"));
    }

    #[test]
    fn shadowsocks_share_uri() {
        let row = sample_row(
            4,
            r#"{"method":"aes-256-gcm","password":"ss-secret"}"#,
            None,
        );
        let uri = build_share_uri(&row, &sample_opts()).unwrap();
        assert!(uri.starts_with("ss://"));
        assert!(uri.contains("@ingress.example.com:443"));
        assert!(uri.ends_with("#test-user"));
    }

    #[test]
    fn socks_no_share_uri() {
        let row = sample_row(5, r#"{"username":"u","password":"p"}"#, None);
        assert!(build_share_uri(&row, &sample_opts()).is_err());
    }

    #[test]
    fn detect_happ_plain_subscription() {
        assert_eq!(
            detect_subscription_format(Some("Happ/1.0"), None, None),
            SubscriptionFormat::PlainUri
        );
    }

    #[test]
    fn detect_v2rayn_base64_subscription() {
        assert_eq!(
            detect_subscription_format(Some("v2rayN/6.0"), None, None),
            SubscriptionFormat::Base64Uri
        );
    }

    #[test]
    fn subscription_plain_body_vless() {
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111"}"#,
            Some(r#"{"enabled":true,"server_name":"example.com"}"#),
        );
        let body = build_subscription_body(&row, &sample_opts(), SubscriptionFormat::PlainUri).unwrap();
        assert!(body.starts_with("vless://11111111-1111-1111-1111-111111111111@"));
        assert!(body.contains("headerType=none"));
        assert!(body.ends_with('\n'));
    }

    #[test]
    fn subscription_base64_body() {
        let row = sample_row(
            1,
            r#"{"uuid":"11111111-1111-1111-1111-111111111111"}"#,
            Some(r#"{"enabled":true,"server_name":"example.com"}"#),
        );
        let body = build_subscription_body(&row, &sample_opts(), SubscriptionFormat::Base64Uri).unwrap();
        let plain = base64::engine::general_purpose::STANDARD.decode(body).unwrap();
        let text = String::from_utf8(plain).unwrap();
        assert!(text.starts_with("vless://"));
    }
}
