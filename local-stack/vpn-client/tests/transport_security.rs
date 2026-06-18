//! Integration tests for strict TLS, endpoint equivalence, and fail-closed routing.

use deploy_auth::endpoints_equivalent_for_signing;
use vpn_client::endpoint_resolve::board_https_candidates;
use vpn_client::routing_rules::{apply_fail_closed, tunnel_decision, TunnelDecision};
use vpn_client::settings::{BoardConfig, GlobalSettings};
use vpn_client::transport_security::{
    enforce_quic_tls_policy, enforce_remote_tls, quic_tls_insecure_effective,
};

#[test]
fn paired_http_matches_board_https() {
    assert!(endpoints_equivalent_for_signing(
        "http://shop.tgcryptomarket.ru:50051",
        "https://shop.tgcryptomarket.ru:50051"
    ));
}

#[test]
fn board_https_probe_order() {
    let c = board_https_candidates("http://shop.tgcryptomarket.ru:50051").unwrap();
    assert_eq!(c[0], "https://shop.tgcryptomarket.ru:50051");
    assert_eq!(c[1], "https://shop.tgcryptomarket.ru:443");
}

#[test]
fn enforce_remote_tls_still_blocks_remote_http_when_called() {
    let err = enforce_remote_tls("http://shop.tgcryptomarket.ru:50051", true).unwrap_err();
    assert!(err.contains("strict TLS"));
}

#[test]
fn strict_tls_allows_loopback_http() {
    assert!(enforce_remote_tls("http://127.0.0.1:50051", true).is_ok());
    assert!(enforce_remote_tls("http://[::1]:50051", true).is_ok());
}

#[test]
fn strict_tls_accepts_remote_https() {
    assert!(enforce_remote_tls("https://shop.tgcryptomarket.ru:50051", true).is_ok());
}

#[test]
fn quic_insecure_blocked_under_strict_tls() {
    let mut board = BoardConfig::default();
    board.quic_tls_insecure = true;
    assert!(enforce_quic_tls_policy(&board, true).is_err());
    assert!(!quic_tls_insecure_effective(&board, true));
}

#[test]
fn fail_closed_forces_tunnel_over_bypass() {
    let mut global = GlobalSettings::default();
    global.bypass = vec!["bypass.example".into()];
    global.fail_closed = true;
    let board = BoardConfig::default();
    assert_eq!(
        tunnel_decision("bypass.example", &board, &global, None).unwrap(),
        TunnelDecision::Tunnel
    );
    assert_eq!(
        apply_fail_closed(TunnelDecision::Direct, true),
        TunnelDecision::Tunnel
    );
}

#[test]
fn scheme_host_port_strips_catalog_path() {
    let (https, host, port) = vpn_client::transport_security::scheme_host_port(
        "https://shop.tgcryptomarket.ru/catalog/telegram-groups/nx746sion8",
    )
    .unwrap();
    assert!(https);
    assert_eq!(host, "shop.tgcryptomarket.ru");
    assert_eq!(port, None);
}

#[test]
fn traffic_base_from_catalog_connection_url() {
    let base = vpn_client::endpoint_resolve::traffic_base_from_endpoint(
        "https://shop.tgcryptomarket.ru/catalog/telegram-groups/nx746sion8",
    );
    assert_eq!(base, "https://shop.tgcryptomarket.ru");
}
