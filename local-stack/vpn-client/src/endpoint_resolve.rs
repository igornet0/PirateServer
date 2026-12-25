//! Endpoint resolution: general commands keep scheme; board always prefers HTTPS.

use crate::config::normalize_endpoint;
use crate::settings::SettingsSnapshot;
use crate::grpc_transport::{
    deploy_service_client, deploy_service_endpoint, direct_tls_grpc_url, endpoint_channel,
    is_catalog_grpc_ingress_error, uses_catalog_grpc_path,
};
use crate::settings::BoardConfig;
use crate::transport_security::{
    allow_plaintext_grpc_host, effective_tls_domain, grpc_connect_ips_from_board, is_ip_literal,
    is_loopback_host, scheme_host_port,
};
use crate::grpc_auth::attach_vpn_auth_metadata;
use deploy_proto::deploy::StatusRequest;
use ed25519_dalek::SigningKey;
use std::net::IpAddr;
use std::time::Duration;
use tokio::time::timeout;
use tonic::Request;

const DEFAULT_PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_WARM_TIMEOUT: Duration = Duration::from_secs(15);
const DNS_LOOKUP_TIMEOUT: Duration = Duration::from_secs(3);

async fn resolve_domain_ips(domain: &str, connect_port: u16, board: &BoardConfig) -> Vec<IpAddr> {
    let lookup = timeout(
        DNS_LOOKUP_TIMEOUT,
        tokio::net::lookup_host(format!("{domain}:{connect_port}")),
    )
    .await;
    if let Ok(Ok(iter)) = lookup {
        let ips: Vec<IpAddr> = iter.map(|a| a.ip()).collect();
        if !ips.is_empty() {
            return ips;
        }
    }
    grpc_connect_ips_from_board(board)
        .into_iter()
        .filter_map(|s| s.parse().ok())
        .collect()
}

fn ip_url(https: bool, ip: &IpAddr, port: u16) -> String {
    let scheme = if https { "https" } else { "http" };
    format!("{scheme}://{ip}:{port}")
}

/// Resolve gRPC hostname to an IP while system DNS still works; preserve TLS SNI.
///
/// Skips loopback. When DNS fails, uses `grpc_connect_ips` / `PIRATE_GRPC_CONNECT_IPS`.
/// Catalog stealth keeps the domain in the URL and sets `grpc_bypass_ip` for TCP + sing-box.
pub async fn pin_grpc_endpoint(
    endpoint: &str,
    board: &BoardConfig,
) -> Result<(String, BoardConfig), String> {
    let normalized = normalize_endpoint(endpoint);
    let (https, host, port) = scheme_host_port(&normalized)?;
    let connect_port = port.unwrap_or(if https { 443 } else { 80 });

    if is_loopback_host(&host) {
        return Ok((normalized, board.clone()));
    }

    let domain = effective_tls_domain(board, &normalized)?;

    if is_ip_literal(&host) {
        let mut board = board.clone();
        if domain != host {
            board.grpc_tls_sni = Some(domain.clone());
            board.grpc_tls_host = Some(domain.clone());
        }
        board.grpc_bypass_ip = Some(host.clone());
        return Ok((normalized, board));
    }

    let ips = resolve_domain_ips(&domain, connect_port, board).await;
    if ips.is_empty() {
        return Err(format!("no A/AAAA or fallback IP for {domain}"));
    }

    let chosen_ip = if ips.len() == 1 {
        ips[0]
    } else {
        let mut errors = Vec::new();
        let mut picked = None;
        for ip in &ips {
            let probe_url = ip_url(https, ip, connect_port);
            let mut probe_board = board.clone();
            probe_board.grpc_tls_sni = Some(domain.clone());
            probe_board.grpc_tls_host = Some(domain.clone());
            probe_board.grpc_bypass_ip = Some(ip.to_string());
            match probe_grpc_tls_board(&probe_url, &probe_board, DEFAULT_PROBE_TIMEOUT).await {
                Ok(()) => {
                    picked = Some(*ip);
                    break;
                }
                Err(e) => errors.push(format!("{ip}: {e}")),
            }
        }
        picked.ok_or_else(|| {
            format!(
                "no reachable gRPC IP for {domain}: {}",
                errors.join("; ")
            )
        })?
    };

    if uses_catalog_grpc_path(board) {
        let mut board = board.clone();
        board.url = Some(normalized.clone());
        board.grpc_tls_sni = Some(domain.clone());
        board.grpc_tls_host = Some(domain.clone());
        board.grpc_bypass_ip = Some(chosen_ip.to_string());
        eprintln!(
            "pirate-vpn board: catalog stealth keeps hostname {domain} (sing-box bypass {chosen_ip})"
        );
        return Ok((normalized, board));
    }

    let pinned = ip_url(https, &chosen_ip, connect_port);
    let mut board = board.clone();
    board.url = Some(pinned.clone());
    board.grpc_tls_sni = Some(domain.clone());
    board.grpc_tls_host = Some(domain.clone());

    eprintln!(
        "pirate-vpn board: gRPC endpoint pinned {domain} → {chosen_ip}"
    );
    Ok((pinned, board))
}

/// Force TCP+TLS+h2 on a pooled gRPC channel before system DNS is hijacked.
pub async fn warm_grpc_channel(
    pool: &crate::connection_manager::ConnectionManager,
    endpoint: &str,
    board: &BoardConfig,
    sk: &SigningKey,
    project_id: &str,
    warm_timeout: Duration,
) -> Result<(), String> {
    let channel = pool.channel_for(endpoint, board)?;
    let grpc_ep = deploy_service_endpoint(endpoint, board);
    let mut client = deploy_service_client(channel, &grpc_ep)?;
    let mut req = Request::new(StatusRequest {
        project_id: project_id.to_string(),
    });
    attach_vpn_auth_metadata(&mut req, sk, "GetStatus", project_id, "")
        .map_err(|e| e.to_string())?;
    timeout(warm_timeout, client.get_status(req))
        .await
        .map_err(|_| "gRPC warm timeout".to_string())?
        .map_err(|e| format!("gRPC warm failed: {e}"))?;
    eprintln!("pirate-vpn board: gRPC channel ready");
    Ok(())
}

/// Warm gRPC; if stealth catalog on :443 fails, fall back to direct TLS on :50051.
pub async fn warm_grpc_channel_with_fallback(
    pool: &crate::connection_manager::ConnectionManager,
    endpoint: &str,
    board: &BoardConfig,
    sk: &SigningKey,
    project_id: &str,
    warm_timeout: Duration,
) -> Result<(String, BoardConfig), String> {
    match warm_grpc_channel(pool, endpoint, board, sk, project_id, warm_timeout).await {
        Ok(()) => Ok((endpoint.to_string(), board.clone())),
        Err(e) if uses_catalog_grpc_path(board) && is_catalog_grpc_ingress_error(&e) => {
            let Some(direct) = direct_tls_grpc_url(endpoint) else {
                return Err(e);
            };
            eprintln!(
                "pirate-vpn board: catalog gRPC on :443 failed; using direct TLS gRPC {direct}"
            );
            let mut board_direct = board.clone();
            board_direct.grpc_direct_tls_port = Some(50051);
            board_direct.url = Some(direct.clone());
            warm_grpc_channel(pool, &direct, &board_direct, sk, project_id, warm_timeout).await?;
            Ok((direct, board_direct))
        }
        Err(e) => Err(e),
    }
}

/// Default warm timeout for sing-box bootstrap.
pub fn default_warm_timeout() -> Duration {
    DEFAULT_WARM_TIMEOUT
}

/// Trim/normalize without changing scheme (for auth, deploy, status, …).
pub fn resolve_general_endpoint(url: &str) -> String {
    normalize_endpoint(url)
}

/// Build candidate HTTPS URLs to probe when upgrading from HTTP.
pub fn board_https_candidates(http_url: &str) -> Result<Vec<String>, String> {
    let (_, host, port) = scheme_host_port(http_url)?;
    if is_loopback_host(&host) {
        return Ok(vec![]);
    }
    let port = port.unwrap_or(80);
    let mut out = vec![format!("https://{host}:{port}")];
    if port != 443 {
        out.push(format!("https://{host}:443"));
    }
    Ok(out)
}

async fn probe_grpc_tls_board(
    endpoint: &str,
    board: &BoardConfig,
    probe_timeout: Duration,
) -> Result<(), String> {
    let channel = endpoint_channel(endpoint, board)?;
    let grpc_ep = deploy_service_endpoint(endpoint, board);
    let mut client = deploy_service_client(channel, &grpc_ep)?;
    let req = Request::new(StatusRequest {
        project_id: String::new(),
    });
    timeout(probe_timeout, client.get_status(req))
        .await
        .map_err(|_| format!("timeout probing {endpoint}"))?
        .map_err(|e| format!("{endpoint}: {e}"))?;
    Ok(())
}

async fn probe_grpc_tls(endpoint: &str, probe_timeout: Duration) -> Result<(), String> {
    probe_grpc_tls_board(endpoint, &BoardConfig::default(), probe_timeout).await
}

/// Origin `scheme://host[:port]` without path (catalog stealth URLs keep path elsewhere).
pub fn traffic_base_from_endpoint(url: &str) -> String {
    let normalized = normalize_endpoint(url);
    if let Ok(u) = url::Url::parse(&normalized) {
        if let Some(host) = u.host_str() {
            let scheme = u.scheme();
            let mut out = format!("{scheme}://{host}");
            if let Some(port) = u.port() {
                let default = if scheme == "https" { 443 } else { 80 };
                if port != default {
                    out.push(':');
                    out.push_str(&port.to_string());
                }
            }
            return out;
        }
    }
    if let Some(idx) = normalized.find("/catalog/") {
        return normalized[..idx].to_string();
    }
    normalized
}

fn board_traffic_base_from_settings(
    snap: &SettingsSnapshot,
    board_id: &str,
) -> Option<String> {
    let id = board_id.trim();
    let pick = |cfg: &crate::settings::BoardConfig| {
        cfg.traffic_base
            .as_deref()
            .or(cfg.url.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(traffic_base_from_endpoint)
    };
    if !id.is_empty() {
        if let Some(cfg) = snap.data.boards.get(id) {
            if let Some(u) = pick(cfg) {
                return Some(u);
            }
        }
    }
    let def = snap.data.default_board.trim();
    if !def.is_empty() {
        snap.data.boards.get(def).and_then(pick)
    } else {
        None
    }
}

/// gRPC traffic base for board/TUN: settings `traffic_base` / `url`, else strip `/catalog/` from connection URL.
pub fn board_grpc_traffic_base(
    snap: &SettingsSnapshot,
    board_id: &str,
    connection_url: &str,
) -> String {
    board_traffic_base_from_settings(snap, board_id)
        .unwrap_or_else(|| traffic_base_from_endpoint(connection_url))
}

/// Resolve endpoint for `pirate-vpn board` / system tunnel: HTTPS-only for remote hosts.
///
/// - `https://` → returned as-is.
/// - `http://` loopback → returned as-is (dev).
/// - `http://` remote → probe `https://host:port` then `https://host:443`.
pub async fn resolve_board_endpoint(url: &str) -> Result<String, String> {
    resolve_board_endpoint_with_timeout(url, DEFAULT_PROBE_TIMEOUT).await
}

pub async fn resolve_board_endpoint_with_timeout(
    url: &str,
    probe_timeout: Duration,
) -> Result<String, String> {
    let normalized = normalize_endpoint(url);
    let (https, host, _) = scheme_host_port(&normalized)?;

    if https {
        return Ok(normalized);
    }

    if allow_plaintext_grpc_host(&host) {
        return Ok(normalized);
    }

    let candidates = board_https_candidates(&normalized)?;
    let mut errors = Vec::new();
    for candidate in &candidates {
        match probe_grpc_tls(candidate, probe_timeout).await {
            Ok(()) => {
                if candidate != &normalized {
                    eprintln!("board: upgraded {normalized} → {candidate}");
                }
                return Ok(candidate.clone());
            }
            Err(e) => errors.push(e),
        }
    }

    let tried = candidates.join(" and ");
    Err(format!(
        "board requires HTTPS: tried {tried} — TLS gRPC unavailable ({}). \
         Pair/auth can still use http://…; configure TLS termination (nginx stream) for encrypted board traffic.",
        errors.join("; ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn general_endpoint_passthrough() {
        assert_eq!(
            resolve_general_endpoint(" http://host:50051/ "),
            "http://host:50051"
        );
    }

    #[test]
    fn https_candidates_same_port_then_443() {
        let c = board_https_candidates("http://shop.example.com:50051").unwrap();
        assert_eq!(
            c,
            vec![
                "https://shop.example.com:50051".to_string(),
                "https://shop.example.com:443".to_string(),
            ]
        );
    }

    #[test]
    fn https_candidates_port_443_only_one() {
        let c = board_https_candidates("http://shop.example.com:443").unwrap();
        assert_eq!(c, vec!["https://shop.example.com:443".to_string()]);
    }

    #[test]
    fn https_candidates_loopback_empty() {
        assert!(board_https_candidates("http://127.0.0.1:50051")
            .unwrap()
            .is_empty());
    }

    #[test]
    fn ip_url_formats_ipv4() {
        let ip: IpAddr = "94.241.172.100".parse().unwrap();
        assert_eq!(ip_url(true, &ip, 443), "https://94.241.172.100:443");
    }

    #[tokio::test]
    async fn pin_skips_loopback() {
        let board = BoardConfig::default();
        let (ep, cfg) = pin_grpc_endpoint("https://127.0.0.1:50051", &board)
            .await
            .unwrap();
        assert_eq!(ep, "https://127.0.0.1:50051");
        assert!(cfg.grpc_tls_sni.is_none());
    }

    #[tokio::test]
    async fn pin_ip_literal_sets_sni_when_tls_host_configured() {
        let mut board = BoardConfig::default();
        board.grpc_tls_host = Some("shop.example.com".to_string());
        let (ep, cfg) = pin_grpc_endpoint("https://94.241.172.100/g4xn5nkpoq", &board)
            .await
            .unwrap();
        assert_eq!(ep, "https://94.241.172.100/g4xn5nkpoq");
        assert_eq!(cfg.grpc_tls_sni.as_deref(), Some("shop.example.com"));
        assert_eq!(cfg.grpc_bypass_ip.as_deref(), Some("94.241.172.100"));
    }
}
