//! Merge `pirate-bootstrap` / `pirate-proxy-session` JSON into `settings.json` (per-board gRPC URL + session token).

use crate::settings::{load_settings_from_path, BoardConfig, SettingsFile};
use serde_json::Value;
use std::path::Path;

fn policy_i64(policy: &Value, key: &str) -> Option<i64> {
    policy.get(key).and_then(|v| v.as_i64())
}

fn policy_positive_limit(policy: &Value, key: &str) -> Option<i64> {
    policy_i64(policy, key).and_then(|n| if n > 0 { Some(n) } else { None })
}

fn apply_policy_limits_from_bootstrap(board: &mut BoardConfig, policy: &Value) {
    board.session_active_time_budget_sec = if board.session_limit_by_active_time {
        policy_positive_limit(policy, "max_session_duration_sec")
    } else {
        None
    };
    board.session_traffic_total_bytes_limit = policy_positive_limit(policy, "traffic_total_bytes");
    board.session_traffic_in_bytes_limit =
        policy_positive_limit(policy, "traffic_bytes_in_limit");
    board.session_traffic_out_bytes_limit =
        policy_positive_limit(policy, "traffic_bytes_out_limit");
}

/// Refresh session policy / active_ms from a live bootstrap JSON (admin time extensions, usage).
pub fn merge_session_policy_from_bootstrap(board: &mut BoardConfig, json: &Value) {
    apply_session_expiry_from_bootstrap(board, json);
}

fn apply_session_expiry_from_bootstrap(board: &mut BoardConfig, json: &Value) {
    let policy = json.get("policy");
    board.session_never_expires = policy
        .and_then(|p| p.get("never_expires").and_then(|v| v.as_bool()))
        .unwrap_or(false);
    board.session_limit_by_active_time = policy
        .and_then(|p| p.get("limit_duration_by_active_time").and_then(|v| v.as_bool()))
        .unwrap_or(false);

    if let Some(p) = policy {
        apply_policy_limits_from_bootstrap(board, p);
    } else {
        board.session_active_time_budget_sec = None;
        board.session_traffic_total_bytes_limit = None;
        board.session_traffic_in_bytes_limit = None;
        board.session_traffic_out_bytes_limit = None;
    }

    apply_active_ms_from_bootstrap(board, json);

    if let Some(sid) = json.get("session_id").and_then(|v| v.as_str()) {
        let t = sid.trim();
        if !t.is_empty() {
            board.session_id = Some(t.to_string());
        }
    }

    let max_duration = policy.and_then(|p| policy_i64(p, "max_session_duration_sec"));
    let calendar_unlimited = board.session_never_expires
        || board.session_limit_by_active_time
        || max_duration == Some(-1)
        || max_duration.is_none();

    if calendar_unlimited {
        board.session_expires_at_ms = None;
        return;
    }

    if let Some(exp) = json.get("expires_at_unix_ms").and_then(|v| v.as_i64()) {
        board.session_expires_at_ms = if exp <= 0 { None } else { Some(exp) };
    }
}

/// Server wins: never lower persisted used time after re-import.
fn apply_active_ms_from_bootstrap(board: &mut BoardConfig, json: &Value) {
    if let Some(ms) = json.get("active_ms").and_then(|v| v.as_i64()) {
        let server = ms.max(0);
        let local = board.session_active_time_used_ms.unwrap_or(0).max(0);
        board.session_active_time_used_ms = Some(local.max(server));
    }
}

fn merge_optional_string_field(target: &mut Option<String>, key: &str, dr: &serde_json::Map<String, Value>) {
    if let Some(v) = dr.get(key) {
        if v.is_null() {
            *target = None;
        } else if let Some(s) = v.as_str() {
            let t = s.trim();
            *target = if t.is_empty() { None } else { Some(t.to_string()) };
        }
    }
}

fn merge_string_list_field(target: &mut Vec<String>, key: &str, dr: &serde_json::Map<String, Value>) {
    if let Some(v) = dr.get(key).and_then(|v| v.as_array()) {
        *target = v
            .iter()
            .filter_map(|item| item.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect();
    }
}

/// Merge optional `client_settings` from auth bundle into `settings.json` `global` section.
pub fn apply_client_settings_json(settings_path: &Path, client_settings: &Value) -> Result<(), String> {
    let mut file: SettingsFile = load_settings_from_path(settings_path)
        .map_err(|e| format!("load settings: {e}"))?;

    if let Some(s) = client_settings
        .get("traffic_rule_source")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        file.global.traffic_rule_source = s.to_string();
    }
    if let Some(b) = client_settings.get("fail_closed").and_then(|v| v.as_bool()) {
        file.global.fail_closed = b;
    }
    if let Some(b) = client_settings.get("udp_relay_enabled").and_then(|v| v.as_bool()) {
        file.global.udp_relay_enabled = b;
    }
    if let Some(s) = client_settings
        .get("udp_relay_mode")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        file.global.udp_relay_mode = s.to_string();
    }
    if let Some(p) = client_settings.get("udp_relay_port").and_then(|v| v.as_u64()) {
        if p > 0 && p <= u16::MAX as u64 {
            file.global.udp_relay_port = Some(p as u16);
        }
    }
    if let Some(dr) = client_settings.get("default_rules").and_then(|v| v.as_object()) {
        merge_optional_string_field(&mut file.global.default_rules.block_json, "block_json", dr);
        merge_optional_string_field(&mut file.global.default_rules.pass_json, "pass_json", dr);
        merge_optional_string_field(&mut file.global.default_rules.our_json, "our_json", dr);
        merge_string_list_field(&mut file.global.default_rules.our_extra, "our_extra", dr);
        merge_string_list_field(&mut file.global.default_rules.pass_extra, "pass_extra", dr);
    }

    std::fs::write(
        settings_path,
        serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("write settings: {e}"))?;
    Ok(())
}

pub fn apply_bootstrap_json(
    json: &Value,
    session_token_override: Option<&str>,
    settings_path: &Path,
) -> Result<(), String> {
    let typ = json.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if typ != "pirate-bootstrap" && typ != "pirate-proxy-session" {
        return Err(format!(
            "unsupported type {typ:?}: expected pirate-bootstrap or pirate-proxy-session"
        ));
    }
    let board_label = json
        .get("board_label")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing board_label".to_string())?
        .to_string();
    let grpc_url = json
        .get("grpc_url")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let session_token = session_token_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            json.get("session_token")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .ok_or_else(|| {
            "missing session_token: pass --session-token or include non-null session_token in JSON"
                .to_string()
        })?;
    let mut file: SettingsFile = load_settings_from_path(settings_path)
        .map_err(|e| format!("load settings: {e}"))?;
    const VPN_BOOTSTRAP_MAX_TUNNELS: usize = 192;
    let inherited_max_tunnels = file
        .boards
        .get("default")
        .and_then(|b| b.max_concurrent_tunnels)
        .map(|n| n.max(VPN_BOOTSTRAP_MAX_TUNNELS))
        .or(Some(VPN_BOOTSTRAP_MAX_TUNNELS));
    let board = file.boards.entry(board_label.clone()).or_default();
    board.enabled = true;
    if board.max_concurrent_tunnels.is_none() {
        board.max_concurrent_tunnels = inherited_max_tunnels;
    }
    if let Some(u) = grpc_url {
        board.url = Some(u);
    }
    board.session_token = Some(session_token);
    apply_session_expiry_from_bootstrap(board, json);
    if let Some(u) = json
        .get("traffic_base")
        .or_else(|| json.get("grpc_url"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        board.traffic_base = Some(u.clone());
        board.url = Some(u);
    }
    if let Some(s) = json
        .get("catalog_name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        board.catalog_name = Some(s);
    }
    if let Some(s) = json
        .get("catalog_item_base")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        board.catalog_item_base = Some(s);
    }
    if json.get("stealth_mode").and_then(|v| v.as_bool()) == Some(true) {
        board.stealth_mode = true;
        board.stealth = Some(crate::settings::StealthConfig {
            jitter_ms_min: 50,
            jitter_ms_max: 300,
        });
    }
    // gRPC+TCP relay proxies any host reliably; QUIC handoff needs `quic_tls_cert_sha256`
    // (hex SHA-256 of the server QUIC cert) or explicit `transport_mode: "quic"`.
    let transport = json
        .get("transport_mode")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "auto");
    board.transport_mode = Some(transport.unwrap_or_else(|| "tcp".to_string()));
    if let Some(s) = json
        .get("quic_tls_cert_sha256")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
    {
        board.quic_tls_cert_sha256 = Some(s);
    }
    if let Some(s) = json
        .get("grpc_tls_sni")
        .or_else(|| json.get("grpc_tls_host"))
        .and_then(|v| v.as_str())
        .map(|s| crate::transport_security::normalize_tls_sni(s))
        .filter(|s| !s.is_empty())
    {
        board.grpc_tls_sni = Some(s.clone());
        board.grpc_tls_host = Some(s);
    }
    if let Some(arr) = json.get("grpc_connect_ips").and_then(|v| v.as_array()) {
        let ips: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !ips.is_empty() {
            board.grpc_connect_ips = Some(ips);
        }
    }
    if board.grpc_tls_host.is_none() {
        if let Some(tb) = board.traffic_base.as_deref() {
            if let Ok((_, h, _)) = crate::transport_security::scheme_host_port(tb) {
                if !crate::transport_security::is_ip_literal(&h) {
                    board.grpc_tls_host = Some(h);
                }
            }
        }
    }
    if let Some(n) = json
        .get("grpc_keep_alive_interval_secs")
        .and_then(|v| v.as_u64())
    {
        board.grpc_keep_alive_interval_secs = Some(n.max(1));
    }
    board.catalog_rotate = Some(true);
    file.default_board = board_label.clone();
    std::fs::write(
        settings_path,
        serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("write settings: {e}"))?;
    Ok(())
}

pub async fn load_json_from_file_or_url(
    file: Option<&Path>,
    url: Option<&str>,
) -> Result<Value, String> {
    load_json_with_opts(file, url, &BootstrapFetchOpts::default()).await
}

#[derive(Debug, Clone, Default)]
pub struct BootstrapFetchOpts {
    /// TLS SNI / HTTP Host when bootstrap URL uses an IP literal.
    pub tls_host: Option<String>,
}

pub async fn load_json_with_opts(
    file: Option<&Path>,
    url: Option<&str>,
    opts: &BootstrapFetchOpts,
) -> Result<Value, String> {
    if let Some(p) = file {
        let text = std::fs::read_to_string(p).map_err(|e| format!("read file: {e}"))?;
        return serde_json::from_str(&text).map_err(|e| format!("parse JSON: {e}"));
    }
    if let Some(u) = url {
        let text = fetch_url_body(u, opts.tls_host.as_deref()).await?;
        return serde_json::from_str(&text).map_err(|e| format!("parse JSON: {e}"));
    }
    Err("provide --file PATH or --url URL".to_string())
}

fn bootstrap_tls_host_override(explicit: Option<&str>) -> Option<String> {
    explicit
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(crate::transport_security::normalize_tls_sni)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("PIRATE_GRPC_TLS_HOST")
                .ok()
                .map(|s| crate::transport_security::normalize_tls_sni(&s))
                .filter(|s| !s.is_empty())
        })
}

async fn fetch_url_body(url: &str, tls_host: Option<&str>) -> Result<String, String> {
    let parsed = url::Url::parse(url.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL missing host".to_string())?;
    let is_ip = crate::transport_security::is_ip_literal(host);
    let tls_host = if is_ip {
        bootstrap_tls_host_override(tls_host).ok_or_else(|| {
            format!(
                "bootstrap URL uses IP {host}; set --bootstrap-host or PIRATE_GRPC_TLS_HOST for TLS SNI / HTTP Host"
            )
        })?
    } else {
        String::new()
    };

    if is_ip {
        return fetch_http_ip_with_host(&parsed, &tls_host).await;
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    let r = client.get(url).send().await.map_err(|e| e.to_string())?;
    let status = r.status();
    let text = r.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("HTTP {status}: {text}"));
    }
    Ok(text)
}

async fn fetch_http_ip_with_host(parsed: &url::Url, tls_host: &str) -> Result<String, String> {
    use rustls::pki_types::ServerName;
    use rustls::{ClientConfig, RootCertStore};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio_rustls::TlsConnector;

    let host = parsed.host_str().ok_or("URL missing host")?;
    let scheme = parsed.scheme();
    let port = parsed.port_or_known_default().unwrap_or(if scheme == "https" { 443 } else { 80 });
    let path = if parsed.path().is_empty() {
        "/"
    } else {
        parsed.path()
    };
    let query = parsed
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let target = format!("{path}{query}");

    let stream = TcpStream::connect(format!("{host}:{port}"))
        .await
        .map_err(|e| format!("tcp connect {host}:{port}: {e}"))?;

    let req = format!(
        "GET {target} HTTP/1.1\r\nHost: {tls_host}\r\nConnection: close\r\nUser-Agent: pirate-vpn-bootstrap\r\nAccept: application/json\r\n\r\n"
    );

    let response = if scheme == "https" {
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let cfg = ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let connector = TlsConnector::from(Arc::new(cfg));
        let sni = ServerName::try_from(tls_host.to_string())
            .map_err(|e| format!("invalid TLS host {tls_host}: {e}"))?;
        let mut tls = connector
            .connect(sni, stream)
            .await
            .map_err(|e| format!("tls handshake to {host} (SNI {tls_host}): {e}"))?;
        tls.write_all(req.as_bytes())
            .await
            .map_err(|e| format!("http write: {e}"))?;
        let mut buf = Vec::new();
        tls.read_to_end(&mut buf)
            .await
            .map_err(|e| format!("http read: {e}"))?;
        String::from_utf8_lossy(&buf).into_owned()
    } else {
        let mut stream = stream;
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| format!("http write: {e}"))?;
        let mut buf = Vec::new();
        stream
            .read_to_end(&mut buf)
            .await
            .map_err(|e| format!("http read: {e}"))?;
        String::from_utf8_lossy(&buf).into_owned()
    };

    let status_line = response.lines().next().unwrap_or("");
    let (_, body) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| format!("invalid HTTP response from {host}"))?;
    if !status_line.contains(" 200 ") && !status_line.contains(" 201 ") {
        return Err(format!("HTTP {status_line}: {body}"));
    }
    Ok(body.to_string())
}

/// True when `--url` is a short bootstrap link (`https://host/{public_id}`), not a gRPC endpoint.
pub fn is_bootstrap_launch_url(url: &str) -> bool {
    is_bootstrap_launch_url_with_host(url, None)
}

/// Like [`is_bootstrap_launch_url`]; IP hosts are allowed when `tls_host` or `PIRATE_GRPC_TLS_HOST` is set.
pub fn is_bootstrap_launch_url_with_host(url: &str, tls_host: Option<&str>) -> bool {
    let u = url.trim();
    let Ok(parsed) = url::Url::parse(u) else {
        return false;
    };
    let path = parsed.path().trim_matches('/');
    if path.is_empty() || path.contains('/') {
        return false;
    }
    if path.starts_with("api") || path.starts_with("catalog") {
        return false;
    }
    if !(6..=16).contains(&path.len()) {
        return false;
    }
    if !path
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return false;
    }
    if let Some(port) = parsed.port() {
        if port == 50051 {
            return false;
        }
    }
    if let Some(host) = parsed.host_str() {
        if crate::transport_security::is_ip_literal(host) {
            return bootstrap_tls_host_override(tls_host).is_some();
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_rules::DefaultRulesPaths;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn apply_bootstrap_stores_policy_limits() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("vpn-bootstrap-limits-{stamp}"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let settings_path = dir.join("settings.json");
        std::fs::write(
            &settings_path,
            serde_json::to_string_pretty(&serde_json::json!({
                "global": {},
                "default_board": "",
                "boards": {}
            }))
            .expect("json"),
        )
        .expect("write");

        let bootstrap = serde_json::json!({
            "type": "pirate-bootstrap",
            "board_label": "user1",
            "session_token": "tok",
            "policy": {
                "max_session_duration_sec": 14400,
                "traffic_total_bytes": 1000000000,
                "traffic_bytes_in_limit": -1,
                "traffic_bytes_out_limit": 500000000,
                "limit_duration_by_active_time": true,
                "never_expires": false
            }
        });
        apply_bootstrap_json(&bootstrap, None, &settings_path).expect("apply");

        let file: SettingsFile = load_settings_from_path(&settings_path).expect("reload");
        let board = file.boards.get("user1").expect("board");
        assert!(board.session_limit_by_active_time);
        assert_eq!(board.session_active_time_budget_sec, Some(14_400));
        assert_eq!(board.session_traffic_total_bytes_limit, Some(1_000_000_000));
        assert_eq!(board.session_traffic_in_bytes_limit, None);
        assert_eq!(board.session_traffic_out_bytes_limit, Some(500_000_000));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_bootstrap_stores_active_ms_with_active_time_limit() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("vpn-bootstrap-active-ms-{stamp}"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let settings_path = dir.join("settings.json");
        std::fs::write(
            &settings_path,
            serde_json::to_string_pretty(&serde_json::json!({
                "global": {},
                "default_board": "",
                "boards": {
                    "user1": {
                        "session_active_time_used_ms": 900_000
                    }
                }
            }))
            .expect("json"),
        )
        .expect("write");

        let bootstrap = serde_json::json!({
            "type": "pirate-bootstrap",
            "board_label": "user1",
            "session_token": "tok",
            "session_id": "sess-abc",
            "active_ms": 3_600_000,
            "policy": {
                "max_session_duration_sec": 14400,
                "limit_duration_by_active_time": true,
                "never_expires": false
            }
        });
        apply_bootstrap_json(&bootstrap, None, &settings_path).expect("apply");

        let file: SettingsFile = load_settings_from_path(&settings_path).expect("reload");
        let board = file.boards.get("user1").expect("board");
        assert!(board.session_limit_by_active_time);
        assert_eq!(board.session_expires_at_ms, None);
        assert_eq!(board.session_active_time_used_ms, Some(3_600_000));
        assert_eq!(board.session_id.as_deref(), Some("sess-abc"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_client_settings_merges_default_rules() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("vpn-client-settings-{stamp}"));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let settings_path = dir.join("settings.json");
        let initial = serde_json::json!({
            "global": {
                "default_rules": {
                    "pass_extra": ["keep.me"]
                }
            },
            "default_board": "",
            "boards": {}
        });
        std::fs::write(
            &settings_path,
            serde_json::to_string_pretty(&initial).expect("json"),
        )
        .expect("write");

        let client_settings = serde_json::json!({
            "traffic_rule_source": "bundles",
            "fail_closed": false,
            "default_rules": {
                "block_json": "@anti-adw",
                "pass_json": "@ru-full",
                "our_json": "@ru-block-domain",
                "our_extra": ["accounts.google.com"],
                "pass_extra": ["cursor.sh"]
            }
        });
        apply_client_settings_json(&settings_path, &client_settings).expect("apply");

        let file: SettingsFile = load_settings_from_path(&settings_path).expect("reload");
        assert_eq!(file.global.traffic_rule_source, "bundles");
        assert!(!file.global.fail_closed);
        let dr = &file.global.default_rules;
        assert_eq!(dr.block_json.as_deref(), Some("@anti-adw"));
        assert_eq!(dr.pass_json.as_deref(), Some("@ru-full"));
        assert_eq!(dr.our_json.as_deref(), Some("@ru-block-domain"));
        assert_eq!(dr.our_extra, vec!["accounts.google.com".to_string()]);
        assert_eq!(dr.pass_extra, vec!["cursor.sh".to_string()]);

        let compiled = crate::default_rules::compile_default_rules(
            &DefaultRulesPaths {
                block_json: dr.block_json.clone(),
                pass_json: dr.pass_json.clone(),
                our_json: dr.our_json.clone(),
                our_extra: dr.our_extra.clone(),
                pass_extra: dr.pass_extra.clone(),
            },
            &dir,
        )
        .expect("compile")
        .expect("compiled rules");
        assert!(compiled.our_has_rules());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bootstrap_launch_url_allows_ip_with_tls_host() {
        assert!(!is_bootstrap_launch_url_with_host(
            "https://94.241.172.100/g4xn5nkpoq",
            None
        ));
        assert!(is_bootstrap_launch_url_with_host(
            "https://94.241.172.100/g4xn5nkpoq",
            Some("shop.example.com")
        ));
        assert!(!is_bootstrap_launch_url("https://94.241.172.100/g4xn5nkpoq"));
    }
}
