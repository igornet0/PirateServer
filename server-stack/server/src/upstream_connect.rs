//! Upstream TCP connect: IPv6 bracket normalization, DNS lookup, optional IPv6 preference.

use crate::tunnel_admission;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::OnceLock;
use tokio::net::{TcpStream, UdpSocket};

pub fn prefer_ipv6_from_env() -> bool {
    std::env::var("DEPLOY_PROXY_PREFER_IPV6")
        .ok()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
}

/// Build a `ToSocketAddrs`-compatible target string.
pub fn format_connect_target(host: &str, port: u16) -> String {
    let h = host.trim();
    if h.starts_with('[') {
        return format!("{h}:{port}");
    }
    if let Ok(ip) = h.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => format!("{v4}:{port}"),
            IpAddr::V6(v6) => format!("[{v6}]:{port}"),
        };
    }
    format!("{h}:{port}")
}

fn order_addrs(mut addrs: Vec<SocketAddr>, prefer_v6: bool) -> Vec<SocketAddr> {
    if prefer_v6 {
        addrs.sort_by_key(|a| !matches!(a.ip(), IpAddr::V6(_)));
    } else {
        addrs.sort_by_key(|a| !matches!(a.ip(), IpAddr::V4(_)));
    }
    addrs
}

/// Connect to upstream with timeout; tries resolved addresses in family-preference order.
pub async fn connect_upstream(host: &str, port: u16) -> Result<TcpStream, UpstreamConnectError> {
    let timeout = tunnel_admission::connect_timeout_from_env();
    let prefer_v6 = prefer_ipv6_from_env();
    let h = host.trim();

    if let Ok(ip) = h.parse::<IpAddr>() {
        let target = match ip {
            IpAddr::V4(v4) => format!("{v4}:{port}"),
            IpAddr::V6(v6) => format!("[{v6}]:{port}"),
        };
        return match tokio::time::timeout(timeout, TcpStream::connect(&target)).await {
            Ok(Ok(s)) => Ok(s),
            Ok(Err(e)) => Err(UpstreamConnectError::Io(e)),
            Err(_) => Err(UpstreamConnectError::Timeout),
        };
    }

    let addrs: Vec<SocketAddr> = match tokio::net::lookup_host((h, port)).await {
        Ok(iter) => iter.collect(),
        Err(e) => return Err(UpstreamConnectError::Io(e)),
    };
    if addrs.is_empty() {
        return Err(UpstreamConnectError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no addresses resolved",
        )));
    }

    let mut last_err: Option<std::io::Error> = None;
    for addr in order_addrs(addrs, prefer_v6) {
        match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
            Ok(Ok(s)) => return Ok(s),
            Ok(Err(e)) => last_err = Some(e),
            Err(_) => return Err(UpstreamConnectError::Timeout),
        }
    }
    Err(UpstreamConnectError::Io(last_err.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "connect failed")
    })))
}

/// Resolve host/IP to a single upstream UDP destination (respects hostname fallback + A/AAAA order).
async fn resolve_udp_target(
    host: &str,
    port: u16,
    prefer_v6: bool,
) -> Result<SocketAddr, UpstreamConnectError> {
    let h = host.trim();
    if let Ok(ip) = h.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    let addrs: Vec<SocketAddr> = match tokio::net::lookup_host((h, port)).await {
        Ok(iter) => iter.collect(),
        Err(e) => return Err(UpstreamConnectError::Io(e)),
    };
    if addrs.is_empty() {
        return Err(UpstreamConnectError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "no addresses resolved",
        )));
    }
    Ok(order_addrs(addrs, prefer_v6)
        .into_iter()
        .next()
        .expect("non-empty addrs"))
}

/// Bind UDP for relay without `connect()`.
///
/// WebRTC/VoIP peers (Discord, etc.) often answer an idle `connect()` probe with ICMP port
/// unreachable, which surfaces as `Connection refused`. Datagrams are sent with `send_to` after open.
pub async fn open_upstream_udp(
    host: &str,
    port: u16,
) -> Result<(UdpSocket, SocketAddr), UpstreamConnectError> {
    let prefer_v6 = prefer_ipv6_from_env();
    let resolved = resolve_connect_host(host, port);
    let target = resolve_udp_target(&resolved, port, prefer_v6).await?;
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(UpstreamConnectError::Io)?;
    Ok((socket, target))
}

/// Accept upstream replies for a tunnel opened to `expected`.
pub(crate) fn accept_udp_reply(expected: SocketAddr, from: SocketAddr) -> bool {
    if from == expected {
        return true;
    }
    // Symmetric RTP / VoIP: reply port may differ; same remote IP is enough for ephemeral targets.
    from.ip() == expected.ip() && expected.port() >= 1024
}

/// Connect UDP socket to upstream (connected mode, one peer per tunnel).
///
/// Prefer [`open_upstream_udp`] for VoIP; this remains for callers that need connected sockets.
pub async fn connect_upstream_udp(host: &str, port: u16) -> Result<UdpSocket, UpstreamConnectError> {
    let timeout = tunnel_admission::connect_timeout_from_env();
    let prefer_v6 = prefer_ipv6_from_env();
    let resolved = resolve_connect_host(host, port);
    let target = resolve_udp_target(&resolved, port, prefer_v6).await?;

    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(UpstreamConnectError::Io)?;
    match tokio::time::timeout(timeout, socket.connect(target)).await {
        Ok(Ok(())) => Ok(socket),
        Ok(Err(e)) => Err(UpstreamConnectError::Io(e)),
        Err(_) => Err(UpstreamConnectError::Timeout),
    }
}

pub fn udp_relay_enabled_from_env() -> bool {
    std::env::var("DEPLOY_PROXY_UDP_ENABLED")
        .ok()
        .map(|v| v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true)
}

pub fn udp_max_datagram_from_env() -> usize {
    std::env::var("DEPLOY_PROXY_UDP_MAX_DATAGRAM")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(wire_protocol::DEFAULT_MAX_DATAGRAM)
        .clamp(512, 65507)
}

pub fn udp_idle_timeout_from_env() -> std::time::Duration {
    let secs = std::env::var("DEPLOY_PROXY_UDP_IDLE_TIMEOUT_SEC")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(120)
        .max(5);
    std::time::Duration::from_secs(secs)
}

#[derive(Debug)]
pub enum UpstreamConnectError {
    Timeout,
    Io(std::io::Error),
}

impl UpstreamConnectError {
    pub fn display_message(&self) -> String {
        match self {
            Self::Timeout => "connect timeout".to_string(),
            Self::Io(e) => e.to_string(),
        }
    }
}

/// Whether Telegram DC IP→hostname rewrite applies for this destination port.
///
/// MTProto uses `:5222` to specific DC IPs; `web.telegram.org:5222` is not a valid endpoint
/// on many EU hosts. Fallback is for HTTPS/web egress (443/80) where DNS may yield IPv6.
fn hostname_fallback_applies(port: u16) -> bool {
    matches!(port, 80 | 443)
}

/// IP → hostname map from `DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON` (ports 80/443 only).
pub fn resolve_connect_host(host: &str, port: u16) -> String {
    if !hostname_fallback_applies(port) {
        return host.trim().to_string();
    }
    hostname_fallback(host).unwrap_or_else(|| host.trim().to_string())
}

/// Known Telegram DC IPv4 addresses → hostname for DNS (often IPv6 on EU hosts).
fn default_hostname_fallback_map() -> &'static [(&'static str, &'static str)] {
    &[
        ("194.221.250.50", "web.telegram.org"),
        ("95.161.76.100", "web.telegram.org"),
        ("91.105.192.100", "web.telegram.org"),
        ("149.154.167.50", "web.telegram.org"),
        ("149.154.167.41", "web.telegram.org"),
        ("149.154.167.51", "web.telegram.org"),
        ("149.154.175.50", "web.telegram.org"),
        ("149.154.175.100", "web.telegram.org"),
        // Discord voice/media (best-effort; ICE may use raw IPs).
        ("162.159.128.233", "discord.com"),
        ("162.159.129.233", "discord.com"),
        ("162.159.130.234", "discord.com"),
        ("162.159.133.234", "discord.com"),
        ("162.159.135.232", "discord.com"),
    ]
}

fn hostname_fallback_from_env(key: &str) -> Option<String> {
    static ENV_MAP: OnceLock<Option<HashMap<String, String>>> = OnceLock::new();
    let map = ENV_MAP.get_or_init(|| {
        let raw = std::env::var("DEPLOY_PROXY_HOSTNAME_FALLBACK_JSON").ok()?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(trimmed).ok()?;
        let obj = v.as_object()?;
        let mut out = HashMap::new();
        for (k, v) in obj {
            if let Some(s) = v.as_str() {
                let h = s.trim();
                if !h.is_empty() {
                    out.insert(k.clone(), h.to_string());
                }
            }
        }
        if out.is_empty() {
            None
        } else {
            Some(out)
        }
    });
    map.as_ref()?.get(key).cloned()
}

fn hostname_fallback(host: &str) -> Option<String> {
    let key = host.trim();
    if key.is_empty() {
        return None;
    }
    if let Some(h) = hostname_fallback_from_env(key) {
        return Some(h);
    }
    for (ip, hostname) in default_hostname_fallback_map() {
        if key == *ip {
            return Some(hostname.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_ipv6_brackets() {
        assert_eq!(
            format_connect_target("2001:db8::1", 443),
            "[2001:db8::1]:443"
        );
        assert_eq!(format_connect_target("1.2.3.4", 80), "1.2.3.4:80");
    }

    #[test]
    fn default_telegram_dc_fallback_without_env() {
        assert_eq!(
            resolve_connect_host("194.221.250.50", 443),
            "web.telegram.org"
        );
        assert_eq!(
            resolve_connect_host("194.221.250.50", 5222),
            "194.221.250.50"
        );
        assert_eq!(resolve_connect_host("example.com", 443), "example.com");
    }

    #[test]
    fn accept_udp_reply_allows_same_ip_ephemeral() {
        use std::net::{Ipv4Addr, SocketAddr};
        let expected = SocketAddr::from(([104, 29, 153, 182], 19325));
        let from = SocketAddr::from(([104, 29, 153, 182], 19326));
        assert!(accept_udp_reply(expected, expected));
        assert!(accept_udp_reply(expected, from));
        let other = SocketAddr::from(([1, 2, 3, 4], 19325));
        assert!(!accept_udp_reply(expected, other));
    }
}
