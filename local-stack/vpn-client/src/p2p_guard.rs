//! BitTorrent / P2P guard for VPN tunnel path only (not direct egress).

use crate::default_rules::CompiledDefaultRules;
use crate::routing_rules::TunnelDecision;

const BITTORRENT_PORT_RANGES: &[(u16, u16)] = &[(6881, 6999), (16881, 16887)];
const BITTORRENT_PORTS: &[u16] = &[51413];

const TRACKER_HOST_SUFFIXES: &[&str] = &[
    "rutracker.org",
    "rutracker.net",
    "thepiratebay.org",
    "1337x.to",
    "nyaa.si",
    "torrentgalaxy.to",
    "bittorrent.com",
];

/// Well-known BitTorrent / DHT TCP ports (CONNECT target).
pub fn is_bittorrent_port(port: u16) -> bool {
    if BITTORRENT_PORTS.contains(&port) {
        return true;
    }
    BITTORRENT_PORT_RANGES
        .iter()
        .any(|(lo, hi)| port >= *lo && port <= *hi)
}

/// Tracker / torrent site suffixes (lowercase host match).
pub fn is_torrent_tracker_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    TRACKER_HOST_SUFFIXES.iter().any(|suf| {
        h == *suf || h.ends_with(&format!(".{suf}"))
    })
}

/// Block only VPN tunnel path (not Direct / Block routing decisions).
pub fn should_block_vpn_p2p(
    host: &str,
    port: u16,
    decision: TunnelDecision,
    rules: Option<&CompiledDefaultRules>,
) -> bool {
    if decision != TunnelDecision::Tunnel {
        return false;
    }
    if is_bittorrent_port(port) {
        return true;
    }
    if is_torrent_tracker_host(host) {
        return true;
    }
    if let Some(r) = rules {
        if r.p2p_block_matches_host(host) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

    #[test]
    fn bittorrent_ports_blocked() {
        assert!(is_bittorrent_port(6881));
        assert!(is_bittorrent_port(6999));
        assert!(is_bittorrent_port(51413));
        assert!(is_bittorrent_port(16881));
        assert!(!is_bittorrent_port(443));
        assert!(!is_bittorrent_port(80));
    }

    #[test]
    fn tracker_host_suffixes() {
        assert!(is_torrent_tracker_host("rutracker.org"));
        assert!(is_torrent_tracker_host("forum.rutracker.org"));
        assert!(is_torrent_tracker_host("NYAA.SI"));
        assert!(!is_torrent_tracker_host("example.com"));
        assert!(!is_torrent_tracker_host("142.251.1.1"));
    }

    #[test]
    fn should_block_only_on_tunnel() {
        assert!(should_block_vpn_p2p(
            "example.com",
            6881,
            TunnelDecision::Tunnel,
            None
        ));
        assert!(!should_block_vpn_p2p(
            "example.com",
            6881,
            TunnelDecision::Direct,
            None
        ));
        assert!(!should_block_vpn_p2p(
            "example.com",
            443,
            TunnelDecision::Tunnel,
            None
        ));
        assert!(should_block_vpn_p2p(
            "rutracker.org",
            443,
            TunnelDecision::Tunnel,
            None
        ));
    }

    #[test]
    fn bundled_p2p_rules_block_tracker_host() {
        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: None,
            our_json: None,
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        assert!(rules.p2p_block_matches_host("rutracker.org"));
        assert!(should_block_vpn_p2p(
            "rutracker.org",
            443,
            TunnelDecision::Tunnel,
            Some(&rules)
        ));
    }
}
