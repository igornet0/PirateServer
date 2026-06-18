//! In-process board + DNS relay for mobile VPN extension/service.

use crate::config_paths::mobile_config_dir;
use ed25519_dalek::SigningKey;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use vpn_client::board::run_board;
use vpn_client::config::{load_connection, load_or_create_identity, use_signed_requests};
use vpn_client::connection_manager::ConnectionManager;
use vpn_client::dns_relay;
use vpn_client::endpoint_resolve::{board_grpc_traffic_base, resolve_board_endpoint};
use vpn_client::proxy_trace::ProxyTraceBuffer;
use vpn_client::settings::init_global_settings;
use vpn_client::singbox_tunnel::build_singbox_config_for_mobile;
use vpn_client::udp_relay::DEFAULT_UDP_RELAY_PORT;

const INTERNAL_PROXY: &str = "127.0.0.1:3129";

static RUNTIME: Mutex<Option<Arc<tokio::runtime::Runtime>>> = Mutex::new(None);
static BOARD_TASK: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);
static RUNNING: Mutex<bool> = Mutex::new(false);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileTunnelStatus {
    pub running: bool,
    pub mode: String,
    pub listen: String,
    pub last_error: Option<String>,
}

fn settings_path() -> Result<std::path::PathBuf, String> {
    let dir = mobile_config_dir().ok_or_else(|| "mobile config dir not set".to_string())?;
    Ok(dir.join("settings.json"))
}

fn load_signing_key(endpoint: &str) -> Result<SigningKey, String> {
    if !use_signed_requests(endpoint) {
        return Err("pair with server first (signed gRPC required)".into());
    }
    load_or_create_identity().map_err(|e| e.to_string())
}

pub fn build_singbox_config_json(board_id: &str) -> Result<String, String> {
    let _ = board_id;
    let path = settings_path()?;
    let snap = init_global_settings(path).map_err(|e| e.to_string())?;
    let read = snap.read();
    let compiled = read.compiled_default_rules.clone();
    let udp_relay_enabled = read.data.global.udp_relay_enabled;
    let udp_relay_mode = read.data.global.udp_relay_mode.clone();
    let udp_relay_port = read
        .data
        .global
        .udp_relay_port
        .unwrap_or(DEFAULT_UDP_RELAY_PORT);
    let cfg = build_singbox_config_for_mobile(
        "1.1.1.1",
        1400,
        None,
        compiled.as_ref(),
        udp_relay_enabled,
        &udp_relay_mode,
        udp_relay_port,
    );
    serde_json::to_string(&cfg).map_err(|e| e.to_string())
}

pub fn start_tunnel(board_id: &str, _tun_fd: i32) -> Result<(), String> {
    if *RUNNING.lock() {
        return Err("VPN already running".into());
    }
    *LAST_ERROR.lock() = None;

    let settings_path = settings_path()?;
    let snap = init_global_settings(settings_path.clone()).map_err(|e| e.to_string())?;
    let conn = load_connection().ok_or_else(|| "pair with server first".to_string())?;
    let endpoint = conn.url.trim().to_string();
    if endpoint.is_empty() {
        return Err("connection endpoint missing".into());
    }
    let sk = load_signing_key(&endpoint)?;

    vpn_client::session_expiry::check_board_session_not_expired(board_id, &settings_path)?;

    let pool = Arc::new(ConnectionManager::new(512));
    let trace = Arc::new(ProxyTraceBuffer::new(200));
    let board_label = board_id.to_string();
    let conn_url = endpoint.clone();
    let raw_ep = endpoint;
    let project_raw = conn.project_id.trim();
    let project_id = if project_raw.is_empty() {
        "default".to_string()
    } else {
        project_raw.to_string()
    };

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?,
    );

    let snap_dns = snap.clone();
    let pool_dns = pool.clone();
    let sk_dns = sk.clone();
    let board_id_dns = board_label.clone();
    let conn_url_dns = conn_url.clone();
    let project_dns = project_id.clone();
    let (board_cfg_dns, board_id_resolved) = {
        let read = snap_dns.read();
        vpn_client::board::board_config_for_id(&read, &board_id_dns)
    };

    let handle = {
        let rt2 = rt.clone();
        let snap2 = snap.clone();
        let sk_board = sk.clone();
        let board_id_board = board_label.clone();
        let conn_url_board = conn_url.clone();
        let project_board = project_id.clone();
        let board_cfg_dns = board_cfg_dns.clone();
        let board_id_resolved = board_id_resolved.clone();
        rt2.spawn(async move {
            let grpc_raw = {
                let snap_r = snap2.read();
                board_grpc_traffic_base(&snap_r, &board_id_board, &raw_ep)
            };
            let grpc_ep = match resolve_board_endpoint(&grpc_raw).await {
                Ok(u) => u,
                Err(e) => {
                    *LAST_ERROR.lock() = Some(e.clone());
                    *RUNNING.lock() = false;
                    return;
                }
            };

            let grpc_ep_dns = grpc_ep.clone();
            let dns_relay_handle = tokio::spawn(async move {
                if let Err(e) = dns_relay::run_dns_relay(
                    &grpc_ep_dns,
                    &conn_url_dns,
                    &board_cfg_dns,
                    &board_id_resolved,
                    &sk_dns,
                    &project_dns,
                    pool_dns,
                    None,
                    "1.1.1.1",
                )
                .await
                {
                    *LAST_ERROR.lock() = Some(format!("dns relay: {e}"));
                }
            });

            if let Err(e) = run_board(
                INTERNAL_PROXY,
                &grpc_ep,
                &conn_url_board,
                &sk_board,
                &project_board,
                &board_id_board,
                snap2,
                pool,
                None,
                Some(trace),
                false,
                None,
            )
            .await
            {
                *LAST_ERROR.lock() = Some(e.to_string());
                *RUNNING.lock() = false;
            }
            dns_relay_handle.abort();
        })
    };

    *RUNTIME.lock() = Some(rt);
    *BOARD_TASK.lock() = Some(handle);
    *RUNNING.lock() = true;
    Ok(())
}

pub fn stop_tunnel() -> Result<(), String> {
    if let Some(h) = BOARD_TASK.lock().take() {
        h.abort();
    }
    RUNTIME.lock().take();
    *RUNNING.lock() = false;
    Ok(())
}

pub fn tunnel_status() -> MobileTunnelStatus {
    let running = *RUNNING.lock()
        && BOARD_TASK
            .lock()
            .as_ref()
            .map(|h| !h.is_finished())
            .unwrap_or(false);
    MobileTunnelStatus {
        running,
        mode: "mobile-libbox".into(),
        listen: "tun".into(),
        last_error: LAST_ERROR.lock().clone(),
    }
}

pub fn last_error() -> Option<String> {
    LAST_ERROR.lock().clone()
}

pub fn set_last_error(msg: String) {
    *LAST_ERROR.lock() = Some(msg);
}
