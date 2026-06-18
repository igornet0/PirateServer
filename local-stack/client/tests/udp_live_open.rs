//! Live gRPC UDP open probe (requires paired identity + reachable deploy-server).
//!
//!   PIRATE_ENDPOINT=https://shop.example.com/... \
//!   PIRATE_SETTINGS=~/pirate-vpn/pirate-vpn.conf \
//!   cargo test -p deploy-client --test udp_live_open -- --ignored --nocapture

use deploy_client::board;
use deploy_client::config::{load_or_create_identity, normalize_endpoint, use_signed_requests};
use deploy_client::catalog_transport;
use deploy_client::grpc_transport::endpoint_channel;
use deploy_client::settings::{load_settings_from_path, SettingsSnapshot};
use deploy_auth::attach_auth_metadata;
use deploy_proto::deploy::{
    proxy_client_msg, proxy_server_msg, ProxyClientMsg, ProxyOpen, ProxyTransport,
};
use deploy_proto::DeployServiceClient;
use std::path::PathBuf;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tonic::Request;

fn settings_path() -> PathBuf {
    if let Ok(p) = std::env::var("PIRATE_SETTINGS") {
        return PathBuf::from(p);
    }
    if let Ok(home) = std::env::var("HOME") {
        let p = PathBuf::from(home).join("pirate-vpn/pirate-vpn.conf");
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from("pirate-vpn.conf")
}

#[tokio::test]
#[ignore = "live deploy-server; set PIRATE_ENDPOINT"]
async fn live_udp_open_dns_upstream() {
    let endpoint = std::env::var("PIRATE_ENDPOINT")
        .expect("set PIRATE_ENDPOINT=https://host/... bootstrap or gRPC URL");
    let endpoint = normalize_endpoint(&endpoint);
    assert!(
        use_signed_requests(&endpoint),
        "pair this host first: pirate auth '<install-json>'"
    );
    let sk = load_or_create_identity().expect("identity");
    let project_id = std::env::var("PIRATE_PROJECT").unwrap_or_else(|_| "default".into());

    let path = settings_path();
    let file = load_settings_from_path(&path).expect("settings");
    let mut snap = SettingsSnapshot::empty(path);
    snap.data = file;
    let board_id = snap.data.default_board.clone();
    let (board_cfg, _) = board::board_config_for_id(&snap, &board_id);
    let grpc_base = board_cfg
        .traffic_base
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(normalize_endpoint)
        .unwrap_or_else(|| endpoint.clone());
    let grpc_ep = catalog_transport::grpc_endpoint_with_catalog(&grpc_base, &board_cfg);

    let channel = endpoint_channel(&grpc_ep, &board_cfg).expect("channel");
    let mut client = DeployServiceClient::new(channel);

    let session_tok = board_cfg
        .session_token
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("")
        .to_string();

    let (tx_req, rx_req) = mpsc::channel::<ProxyClientMsg>(4);
    let open = ProxyClientMsg {
        body: Some(proxy_client_msg::Body::Open(ProxyOpen {
            host: "1.1.1.1".into(),
            port: 53,
            session_token: session_tok,
            stream_correlation_id: "udp-live-probe".into(),
            wire_mode: None,
            wire_config_json: None,
            tunnel_priority: board_cfg.tunnel_priority,
            prefer_quic_data_plane: Some(false),
            transport: Some(ProxyTransport::Udp as i32),
        })),
    };
    tx_req.send(open).await.expect("send open");

    let mut req = Request::new(ReceiverStream::new(rx_req));
    attach_auth_metadata(&mut req, &sk, "ProxyTunnel", &project_id, "")
        .expect("auth metadata");
    deploy_client::grpc_transport::apply_stealth_metadata(&board_cfg, &mut req)
        .expect("stealth metadata");

    let mut outbound = match client.proxy_tunnel(req).await {
        Ok(s) => s.into_inner(),
        Err(status) if status.message().contains("session revoked") => {
            eprintln!(
                "live_udp_open: skip — VPN session revoked; renew bundle/auth then retry"
            );
            return;
        }
        Err(e) => panic!("proxy_tunnel: {e}"),
    };

    let first = outbound
        .message()
        .await
        .expect("read")
        .expect("OpenResult frame");
    match first.body {
        Some(proxy_server_msg::Body::OpenResult(r)) if r.ok => {
            eprintln!("live_udp_open: OK (1.1.1.1:53 transport=UDP)");
        }
        Some(proxy_server_msg::Body::OpenResult(r)) => {
            panic!(
                "UDP open failed: {} (server may lack ProxyTransport::UDP — OTA deploy-server)",
                r.error
            );
        }
        other => panic!("unexpected first frame: {:?}", other),
    }

    let _ = tx_req
        .send(ProxyClientMsg {
            body: Some(proxy_client_msg::Body::Fin(true)),
        })
        .await;
}
