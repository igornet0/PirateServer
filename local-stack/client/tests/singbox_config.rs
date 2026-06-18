//! Integration: generated sing-box config passes `sing-box check` when binary is present.

use deploy_client::dns_relay::DNS_RELAY_PORT;
use deploy_client::singbox_tunnel::{build_singbox_config, check_singbox_config};
use deploy_client::udp_relay::DEFAULT_UDP_RELAY_PORT;
use std::path::PathBuf;

fn bundled_singbox_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("PIRATE_SINGBOX_PATH") {
        out.push(PathBuf::from(p));
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    out.push(
        root.join("../desktop-ui/src-tauri/bundled/cli/sing-box"),
    );
    out
}

#[test]
fn singbox_config_passes_check_when_binary_available() {
    let singbox = bundled_singbox_candidates()
        .into_iter()
        .find(|p| p.is_file());
    let Some(singbox) = singbox else {
        eprintln!("skip singbox_config_passes_check: sing-box binary not found");
        return;
    };
    let cfg = build_singbox_config(
        "1.1.1.1",
        1400,
        Some("https://93.184.216.34:50051"),
        None,
        true,
        "full",
        DEFAULT_UDP_RELAY_PORT,
    );
    let board_dns = &cfg["dns"]["servers"][0];
    assert_eq!(board_dns["server"], "127.0.0.1");
    assert_eq!(board_dns["server_port"], DNS_RELAY_PORT);
    assert!(board_dns.get("detour").is_none());
    check_singbox_config(&singbox, &cfg).expect("sing-box check should pass");
}
