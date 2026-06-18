//! BitTorrent / P2P guard for server-side UDP (and shared TCP checks).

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

pub fn is_bittorrent_port(port: u16) -> bool {
    if BITTORRENT_PORTS.contains(&port) {
        return true;
    }
    BITTORRENT_PORT_RANGES
        .iter()
        .any(|(lo, hi)| port >= *lo && port <= *hi)
}

pub fn is_torrent_tracker_host(host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    TRACKER_HOST_SUFFIXES
        .iter()
        .any(|suf| h == *suf || h.ends_with(&format!(".{suf}")))
}

pub fn should_block_udp_open(host: &str, port: u16) -> bool {
    if is_bittorrent_port(port) {
        return true;
    }
    if is_torrent_tracker_host(host) {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_bittorrent_udp_ports() {
        assert!(should_block_udp_open("example.com", 6881));
        assert!(!should_block_udp_open("example.com", 443));
    }
}
