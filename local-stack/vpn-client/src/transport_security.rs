//! Strict TLS policy for remote deploy-server endpoints.

use crate::settings::{BoardConfig, GlobalSettings};

fn normalize_host(host: &str) -> String {
    host.trim()
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase()
}

/// Loopback hosts allowed to use plaintext `http://` when strict TLS is enabled.
pub fn is_loopback_host(host: &str) -> bool {
    matches!(
        normalize_host(host).as_str(),
        "127.0.0.1" | "::1" | "localhost" | "0.0.0.0"
    )
}

/// Hosts allowed to use plaintext `http://` gRPC (loopback + `PIRATE_PLAINTEXT_GRPC_HOSTS`, comma-separated).
pub fn allow_plaintext_grpc_host(host: &str) -> bool {
    if is_loopback_host(host) {
        return true;
    }
    std::env::var("PIRATE_PLAINTEXT_GRPC_HOSTS")
        .ok()
        .map(|v| {
            let h = normalize_host(host);
            v.split(',')
                .map(normalize_host)
                .any(|entry| !entry.is_empty() && entry == h)
        })
        .unwrap_or(false)
}

/// Parse `http(s)://host[:port]` from a gRPC endpoint URL (path/query ignored).
pub fn scheme_host_port(endpoint: &str) -> Result<(bool, String, Option<u16>), String> {
    let e = endpoint.trim();
    if let Ok(u) = url::Url::parse(e) {
        let scheme = u.scheme();
        if scheme == "http" || scheme == "https" {
            let https = scheme == "https";
            let host = u
                .host_str()
                .ok_or_else(|| format!("endpoint missing host: {e}"))?
                .to_string();
            return Ok((https, host, u.port()));
        }
    }
    let (https, rest) = if let Some(r) = e.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = e.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!("endpoint must start with http:// or https://: {e}"));
    };
    let rest = rest.trim_end_matches('/');
    let rest = rest.split(&['/', '?', '#'][..]).next().unwrap_or(rest);
    if rest.starts_with('[') {
        let end = rest.find(']').ok_or("invalid IPv6 in endpoint")?;
        let host = rest[1..end].to_string();
        let after = rest[end + 1..].trim_start_matches(':');
        let port = if after.is_empty() {
            None
        } else {
            Some(after.parse().map_err(|_| "invalid port")?)
        };
        return Ok((https, host, port));
    }
    if let Some((h, p)) = rest.rsplit_once(':') {
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) {
            return Ok((https, h.to_string(), Some(p.parse().map_err(|_| "invalid port")?)));
        }
    }
    Ok((https, rest.to_string(), None))
}

pub fn is_ip_literal(host: &str) -> bool {
    let h = host.trim().trim_matches(|c| c == '[' || c == ']');
    h.parse::<std::net::IpAddr>().is_ok()
}

/// Fallback connect IPs from board settings and `PIRATE_GRPC_CONNECT_IPS` (comma-separated).
pub fn grpc_connect_ips_from_board(board: &crate::settings::BoardConfig) -> Vec<String> {
    let mut ips = board.grpc_connect_ips.clone().unwrap_or_default();
    if let Ok(env) = std::env::var("PIRATE_GRPC_CONNECT_IPS") {
        for part in env.split(',') {
            let t = part.trim();
            if !t.is_empty() && !ips.iter().any(|x| x == t) {
                ips.push(t.to_string());
            }
        }
    }
    ips
}

/// Domain for TLS SNI / HTTP Host: `grpc_tls_host` → `grpc_tls_sni` → `traffic_base` → endpoint host.
pub fn effective_tls_domain(
    board: &crate::settings::BoardConfig,
    endpoint: &str,
) -> Result<String, String> {
    for raw in [
        board.grpc_tls_host.as_deref(),
        board.grpc_tls_sni.as_deref(),
    ] {
        if let Some(s) = raw {
            let t = normalize_tls_sni(s);
            if !t.is_empty() && !is_ip_literal(&t) {
                return Ok(t);
            }
        }
    }
    if let Some(tb) = board.traffic_base.as_deref() {
        if let Ok((_, h, _)) = scheme_host_port(tb) {
            if !is_ip_literal(&h) {
                return Ok(h);
            }
        }
    }
    let (_, host, _) = scheme_host_port(endpoint)?;
    if is_ip_literal(&host) {
        return Err(
            "endpoint uses IP but no grpc_tls_host/grpc_tls_sni/traffic_base domain is set".into(),
        );
    }
    Ok(host)
}

/// Hostname for TLS SNI: strip scheme, path, and port from URL-like values.
pub fn normalize_tls_sni(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.contains("://") {
        if let Ok(u) = url::Url::parse(t) {
            if let Some(h) = u.host_str() {
                return h.to_string();
            }
        }
    }
    t.trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(t)
        .split(':')
        .next()
        .unwrap_or(t)
        .to_string()
}

/// Whether strict TLS enforcement is active (default: true).
pub fn strict_tls_enabled(global: &GlobalSettings) -> bool {
    global.strict_tls
}

/// Reject remote plaintext gRPC endpoints when strict TLS is on.
pub fn enforce_remote_tls(endpoint: &str, strict_tls: bool) -> Result<(), String> {
    if !strict_tls {
        return Ok(());
    }
    let (https, host, _) = scheme_host_port(endpoint)?;
    if !https && !allow_plaintext_grpc_host(&host) {
        return Err(format!(
            "strict TLS: remote endpoint must use https:// (plaintext http:// only allowed for loopback or PIRATE_PLAINTEXT_GRPC_HOSTS); got http:// for {host}"
        ));
    }
    Ok(())
}

/// Effective QUIC TLS insecure flag: never true when strict TLS is enabled.
pub fn quic_tls_insecure_effective(board: &BoardConfig, strict_tls: bool) -> bool {
    if strict_tls {
        false
    } else {
        board.quic_tls_insecure
    }
}

/// Reject insecure QUIC when strict TLS is on and board explicitly requests it.
pub fn enforce_quic_tls_policy(board: &BoardConfig, strict_tls: bool) -> Result<(), String> {
    if strict_tls && board.quic_tls_insecure {
        return Err(
            "strict TLS: quic_tls_insecure must be false (remove it from settings or disable strict_tls)"
                .into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_hosts() {
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("[::1]"));
        assert!(is_loopback_host("localhost"));
        assert!(!is_loopback_host("shop.example.com"));
    }

    #[test]
    fn enforce_remote_tls_blocks_remote_http() {
        let err = enforce_remote_tls("http://shop.example.com:50051", true).unwrap_err();
        assert!(err.contains("strict TLS"));
        assert!(enforce_remote_tls("http://127.0.0.1:50051", true).is_ok());
        assert!(enforce_remote_tls("https://shop.example.com:50051", true).is_ok());
    }

    #[test]
    fn normalize_tls_sni_strips_url_scheme() {
        assert_eq!(
            normalize_tls_sni("https://shop.tgcryptomarket.ru"),
            "shop.tgcryptomarket.ru"
        );
        assert_eq!(normalize_tls_sni("shop.example.com"), "shop.example.com");
        assert_eq!(
            normalize_tls_sni("https://shop.example.com:443/path"),
            "shop.example.com"
        );
    }

    #[test]
    fn grpc_connect_ips_merges_env() {
        std::env::set_var("PIRATE_GRPC_CONNECT_IPS", "1.2.3.4,5.6.7.8");
        let mut b = crate::settings::BoardConfig::default();
        b.grpc_connect_ips = Some(vec!["9.9.9.9".to_string()]);
        let ips = grpc_connect_ips_from_board(&b);
        assert_eq!(ips, vec!["9.9.9.9", "1.2.3.4", "5.6.7.8"]);
        std::env::remove_var("PIRATE_GRPC_CONNECT_IPS");
    }

    #[test]
    fn effective_tls_domain_prefers_grpc_tls_host() {
        let mut b = crate::settings::BoardConfig::default();
        b.grpc_tls_host = Some("shop.example.com".to_string());
        let d = effective_tls_domain(&b, "https://94.241.172.100").unwrap();
        assert_eq!(d, "shop.example.com");
    }
}
