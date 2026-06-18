//! Build [sing-box](https://sing-box.sagernet.org/) configuration from `grpc_proxy_session` rows.
//!
//! **Limits bridge:** outbound is `direct`; DB traffic caps apply to the gRPC `ProxyTunnel` path only.
//! Revoking a session and re-running [`build_singbox_config`] (or `ingress-manager`) removes its inbound.

use deploy_db::GrpcProxySessionRow;
use serde_json::{json, Value};

pub mod reality;

pub const SINGBOX_TEMPLATE_VERSION: u32 = 1;

/// Template version stored in `grpc_proxy_session.ingress_template_version` (config generator revisions).
#[must_use]
pub fn singbox_template_version() -> u32 {
    SINGBOX_TEMPLATE_VERSION
}

fn proto_to_type(p: i16) -> Option<&'static str> {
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

/// Overlay `fixed` keys on top of `inner` (fixed wins for listen/tag/type).
fn overlay_inbound(inner: Value, fixed: serde_json::Map<String, Value>) -> Value {
    match inner {
        Value::Object(mut m) => {
            for (k, v) in fixed {
                m.insert(k, v);
            }
            Value::Object(m)
        }
        _ => Value::Object(fixed),
    }
}

/// DB/UI store protocol fields as shorthand (`{"uuid":"…"}`); sing-box expects `users` arrays.
fn normalize_ingress_inner(typ: &str, inner: Value) -> Value {
    let Value::Object(mut m) = inner else {
        return inner;
    };
    if m.contains_key("users") {
        return Value::Object(m);
    }
    match typ {
        "vless" => {
            if let Some(uuid) = m.remove("uuid") {
                let mut user = json!({ "uuid": uuid });
                if let Some(flow) = m.remove("flow") {
                    if !flow.is_null() {
                        user["flow"] = flow;
                    }
                }
                m.insert("users".into(), json!([user]));
            }
        }
        "vmess" => {
            if let Some(uuid) = m.remove("uuid") {
                let mut user = json!({ "uuid": uuid });
                if let Some(alter) = m.remove("alterId").or_else(|| m.remove("alter_id")) {
                    user["alterId"] = alter;
                }
                if let Some(sec) = m.remove("security") {
                    user["security"] = sec;
                }
                m.insert("users".into(), json!([user]));
            }
        }
        "trojan" | "hysteria2" => {
            if let Some(password) = m.remove("password") {
                m.insert("users".into(), json!([{ "password": password }]));
            }
        }
        "socks" => {
            let username = m.remove("username");
            let password = m.remove("password");
            if username.is_some() || password.is_some() {
                m.insert(
                    "users".into(),
                    json!([{
                        "username": username.unwrap_or(json!("")),
                        "password": password.unwrap_or(json!("")),
                    }]),
                );
            }
        }
        _ => {}
    }
    Value::Object(m)
}

/// Options for the generated document (listen address, log level).
#[derive(Debug, Clone)]
pub struct SingboxBuildOptions {
    pub listen_address: String,
    pub log_level: String,
    pub tls_cert_dir: String,
}

impl Default for SingboxBuildOptions {
    fn default() -> Self {
        Self {
            listen_address: std::env::var("INGRESS_LISTEN_ADDRESS")
                .unwrap_or_else(|_| "0.0.0.0".to_string()),
            log_level: std::env::var("INGRESS_LOG_LEVEL").unwrap_or_else(|_| "info".to_string()),
            tls_cert_dir: std::env::var("INGRESS_TLS_CERT_DIR")
                .unwrap_or_else(|_| "/etc/sing-box/certs".to_string()),
        }
    }
}

fn sanitize_tls_filename(raw: &str) -> String {
    raw.trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
            c
        } else {
            '_'
        })
        .collect()
}

fn inject_tls_cert_paths(tls: &mut Value, cert_dir: &str) {
    let Some(obj) = tls.as_object_mut() else {
        return;
    };
    let enabled = obj
        .get("enabled")
        .and_then(|x| x.as_bool())
        .unwrap_or(true);
    if !enabled {
        return;
    }
    if obj
        .get("reality")
        .and_then(|r| r.get("enabled"))
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        return;
    }
    if obj.contains_key("certificate_path") || obj.contains_key("key_path") {
        return;
    }
    let sni = obj
        .get("server_name")
        .or_else(|| obj.get("serverName"))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(sni) = sni else {
        return;
    };
    let base = sanitize_tls_filename(sni);
    if base.is_empty() {
        return;
    }
    let dir = cert_dir.trim().trim_end_matches('/');
    obj.insert(
        "certificate_path".into(),
        json!(format!("{dir}/{base}.crt")),
    );
    obj.insert("key_path".into(), json!(format!("{dir}/{base}.key")));
}

/// One sing-box inbound from a session row (`ingress_protocol` set, not revoked).
pub fn inbound_from_row(row: &GrpcProxySessionRow, opts: &SingboxBuildOptions) -> Result<Value, String> {
    let proto = row.ingress_protocol.ok_or_else(|| {
        "ingress_protocol is NULL".to_string()
    })?;
    let typ = proto_to_type(proto).ok_or_else(|| format!("unknown ingress_protocol {proto}"))?;
    let port = row
        .ingress_listen_port
        .ok_or_else(|| "ingress_listen_port is NULL".to_string())?;
    
    if port <= 0 || port > 65535 {
        return Err("invalid ingress_listen_port".to_string());
    }
    let cfg = row
        .ingress_config_json
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "ingress_config_json is empty".to_string())?;
    let inner: Value =
        serde_json::from_str(cfg).map_err(|e| format!("ingress_config_json: {e}"))?;
    let inner = normalize_ingress_inner(typ, inner);
    let tag = format!("in-{}", row.session_id.replace('-', ""));
    let mut base = serde_json::Map::new();
    base.insert("type".into(), json!(typ));
    base.insert("tag".into(), json!(tag));
    base.insert("listen".into(), json!(&opts.listen_address));
    base.insert("listen_port".into(), json!(port));
    if let Some(ref tls) = row.ingress_tls_json {
        let t = tls.trim();
        if !t.is_empty() {
            let mut v: Value =
                serde_json::from_str(t).map_err(|e| format!("ingress_tls_json: {e}"))?;
            reality::sanitize_tls_for_singbox(&mut v);
            inject_tls_cert_paths(&mut v, &opts.tls_cert_dir);
            base.insert("tls".into(), v);
        }
    }
    Ok(overlay_inbound(inner, base))
}

/// Full sing-box JSON with `inbounds` for all active ingress sessions, `outbounds` = direct.
pub fn build_singbox_config(
    rows: &[GrpcProxySessionRow],
    opts: &SingboxBuildOptions,
) -> Result<Value, String> {
    let mut inbounds = Vec::new();
    for r in rows {
        if r.revoked {
            continue;
        }
        if r.ingress_protocol.is_none() {
            continue;
        }
        inbounds.push(inbound_from_row(r, opts)?);
    }
    Ok(json!({
        "log": { "level": opts.log_level },
        "inbounds": inbounds,
        "outbounds": [
            { "type": "direct", "tag": "direct" }
        ],
        "route": {
            "final": "direct"
        }
    }))
}

pub mod limits_bridge {
    /// Explains that per-session traffic limits from `grpc_proxy_session` are enforced on the
    /// deploy-server `ProxyTunnel` path; sing-box ingress uses a `direct` outbound unless extended.
    pub const DIRECT_OUTBOUND_LIMITS_NOTE: &str =
        "Pirate DB traffic/active-time limits apply to gRPC tunnel usage. Full ingress (sing-box) uses direct outbound; revoke sessions via control-api to drop inbounds.";
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use deploy_db::GrpcProxySessionRow;

    fn sample_ingress_row(tls: Option<&str>) -> GrpcProxySessionRow {
        GrpcProxySessionRow {
            session_id: "sid-1".into(),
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
            ingress_config_json: Some(r#"{"uuid":"11111111-1111-1111-1111-111111111111"}"#.into()),
            ingress_tls_json: tls.map(str::to_string),
            ingress_template_version: 1,
            public_id: None,
            catalog_slug: None,
            catalog_item_base: None,
        }
    }

    #[test]
    fn inject_tls_cert_paths_for_stealth_sni() {
        let row = sample_ingress_row(Some(
            r#"{"enabled":true,"server_name":"dst2ee41.local"}"#,
        ));
        let opts = SingboxBuildOptions {
            listen_address: "0.0.0.0".into(),
            log_level: "info".into(),
            tls_cert_dir: "/etc/sing-box/certs".into(),
        };
        let inbound = inbound_from_row(&row, &opts).unwrap();
        let tls = inbound.get("tls").unwrap();
        assert_eq!(
            tls["certificate_path"],
            "/etc/sing-box/certs/dst2ee41.local.crt"
        );
        assert_eq!(tls["key_path"], "/etc/sing-box/certs/dst2ee41.local.key");
    }

    #[test]
    fn reality_tls_skips_cert_paths() {
        let p = reality::RealityTlsParams::generate("www.oracle.com", "random", "/");
        let tls_str = serde_json::to_string(&reality::build_reality_tls_json(&p)).unwrap();
        let row = sample_ingress_row(Some(&tls_str));
        let opts = SingboxBuildOptions {
            listen_address: "0.0.0.0".into(),
            log_level: "info".into(),
            tls_cert_dir: "/etc/sing-box/certs".into(),
        };
        let inbound = inbound_from_row(&row, &opts).unwrap();
        let tls = inbound.get("tls").unwrap();
        assert!(tls.get("certificate_path").is_none());
        assert!(tls.get("key_path").is_none());
        assert_eq!(tls["reality"]["enabled"], true);
        assert!(tls.get("public_key").is_none());
    }

    #[test]
    fn vless_shorthand_uuid_becomes_users_array() {
        let row = sample_ingress_row(None);
        let opts = SingboxBuildOptions::default();
        let inbound = inbound_from_row(&row, &opts).unwrap();
        assert_eq!(inbound["type"], "vless");
        assert!(inbound.get("uuid").is_none());
        let users = inbound["users"].as_array().unwrap();
        assert_eq!(users.len(), 1);
        assert_eq!(
            users[0]["uuid"],
            "11111111-1111-1111-1111-111111111111"
        );
    }
}
