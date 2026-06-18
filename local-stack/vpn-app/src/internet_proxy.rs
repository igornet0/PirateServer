//! Local sing-box TUN / HTTP CONNECT proxy from PirateVPN UI.

use crate::connection::{load_endpoint, load_project_id, load_signing_key_for_endpoint};
use crate::vpn_commands::ensure_client_updated;
use crate::privileged_tunnel::{
    board_proxy_listening, cleanup_stale_tunnel, clear_tunnel_status, needs_privileged_tunnel,
    privileged_child_running, privileged_worker_pid_alive, read_tunnel_status, running_as_root,
    spawn_privileged_tunnel, stale_tunnel_artifacts_present, stop_privileged_tunnel,
    write_tunnel_status,
};
use parking_lot::Mutex;
use serde::Serialize;
use std::sync::Arc;
use vpn_client::board::run_board;
use vpn_client::connection_manager::ConnectionManager;
use vpn_client::endpoint_resolve::{board_grpc_traffic_base, resolve_board_endpoint};
use vpn_client::proxy_trace::{ProxyTraceBuffer, ProxyTraceEntry};
use vpn_client::settings::{
    default_settings_path, init_global_settings, load_settings_from_path, SettingsSnapshot,
};
use ed25519_dalek::SigningKey;
use std::time::{Duration, Instant};
use vpn_client::singbox_tunnel::run_singbox_tunnel;

static BOARD_TASK: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);
static PROXY_MODE: Mutex<String> = Mutex::new(String::new());
static PROXY_TRACE: Mutex<Option<Arc<ProxyTraceBuffer>>> = Mutex::new(None);
static PROXY_RUNTIME: Mutex<Option<Arc<tokio::runtime::Runtime>>> = Mutex::new(None);
static SETTINGS_SNAPSHOT: Mutex<Option<Arc<parking_lot::RwLock<SettingsSnapshot>>>> =
    Mutex::new(None);
static CONNECTION_POOL: Mutex<Option<Arc<ConnectionManager>>> = Mutex::new(None);
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);
static VPN_CONNECTED: Mutex<Option<(String, Instant)>> = Mutex::new(None);
static ACTIVE_TIME_SYNC: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);

const ACTIVE_TIME_SYNC_INTERVAL: Duration = Duration::from_secs(60);

fn reload_settings_into_snapshot(path: &std::path::Path) {
    if let Ok(data) = load_settings_from_path(path) {
        if let Some(snap) = SETTINGS_SNAPSHOT.lock().as_ref() {
            let mut g = snap.write();
            g.data = data;
            g.loaded_at = Instant::now();
        }
    }
}

fn resolve_board_id(board_id: &str) -> String {
    let trimmed = board_id.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    load_settings_from_path(&default_settings_path())
        .ok()
        .map(|f| f.default_board)
        .filter(|s| !s.is_empty())
        .unwrap_or_default()
}

/// Best-effort pull of session policy / active time from server into settings.json.
pub fn sync_session_limits_if_possible(board_id: &str) -> bool {
    let id = resolve_board_id(board_id);
    if id.is_empty() {
        return false;
    }
    try_sync_session_limits_from_server(&id, &default_settings_path())
}

fn try_sync_session_limits_from_server(board_id: &str, settings_path: &std::path::Path) -> bool {
    let Some(endpoint) = load_endpoint() else {
        return false;
    };
    let Ok(Some(sk)) = load_signing_key_for_endpoint(endpoint.trim()) else {
        return false;
    };
    let project = load_project_id();
    let ep = endpoint.trim().to_string();
    let bid = board_id.to_string();
    let path = settings_path.to_path_buf();

    let run = async move {
        vpn_client::session_expiry::sync_session_limits_from_server(
            &bid,
            &path,
            &ep,
            &sk,
            &project,
        )
        .await
    };

    if let Some(rt) = PROXY_RUNTIME.lock().as_ref() {
        return rt.block_on(run).is_ok();
    }
    if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        return rt.block_on(run).is_ok();
    }
    false
}

fn start_active_time_sync(
    rt: &Arc<tokio::runtime::Runtime>,
    board_id: String,
    endpoint: String,
    sk: &SigningKey,
    project: String,
) {
    let sk = sk.clone();
    let handle = rt.spawn(async move {
        let path = default_settings_path();
        let sync_once = || async {
            if vpn_client::session_expiry::sync_session_limits_from_server(
                &board_id,
                &path,
                endpoint.trim(),
                &sk,
                &project,
            )
            .await
            .is_ok()
            {
                reload_settings_into_snapshot(&path);
            }
        };
        sync_once().await;
        let mut interval = tokio::time::interval(ACTIVE_TIME_SYNC_INTERVAL);
        loop {
            interval.tick().await;
            sync_once().await;
        }
    });
    *ACTIVE_TIME_SYNC.lock() = Some(handle);
}

fn stop_active_time_sync() {
    if let Some(h) = ACTIVE_TIME_SYNC.lock().take() {
        h.abort();
    }
}

fn mark_vpn_connected(board_id: &str) {
    *VPN_CONNECTED.lock() = Some((board_id.to_string(), Instant::now()));
}

fn clear_vpn_connected_persist(board_id: &str) {
    let connected = VPN_CONNECTED.lock().take();
    let Some((id, at)) = connected else {
        return;
    };
    if id != board_id {
        return;
    }
    let path = default_settings_path();
    if !try_sync_session_limits_from_server(board_id, &path) {
        let ms = at.elapsed().as_millis() as u64;
        if ms > 0 {
            let _ = vpn_client::session_expiry::persist_session_active_time_used(
                board_id,
                &path,
                ms,
            );
        }
    }
    reload_settings_into_snapshot(&path);
}

pub fn vpn_connected_at() -> Option<Instant> {
    VPN_CONNECTED.lock().as_ref().map(|(_, t)| *t)
}

fn ensure_settings_loaded() -> Result<Arc<parking_lot::RwLock<SettingsSnapshot>>, String> {
    let mut g = SETTINGS_SNAPSHOT.lock();
    if let Some(ref s) = *g {
        return Ok(s.clone());
    }
    let path = default_settings_path();
    let snap = init_global_settings(path).map_err(|e| e.to_string())?;
    *g = Some(snap.clone());
    Ok(snap)
}

fn pool() -> Arc<ConnectionManager> {
    let mut g = CONNECTION_POOL.lock();
    g.get_or_insert_with(|| Arc::new(ConnectionManager::new(512)))
        .clone()
}

pub fn default_listen_addr() -> &'static str {
    "127.0.0.1:3128"
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InternetProxyStatus {
    pub running: bool,
    pub mode: String,
    pub listen: String,
    pub last_error: Option<String>,
}

fn record_last_error(msg: String) {
    eprintln!("pirate-vpn tunnel error: {msg}");
    *LAST_ERROR.lock() = Some(msg.clone());
    write_tunnel_status(false, Some(msg));
}

fn board_task_running_in_process() -> bool {
    BOARD_TASK
        .lock()
        .as_ref()
        .map(|h| !h.is_finished())
        .unwrap_or(false)
}

/// Whether the in-process sing-box/board task is still running (tunnel worker health).
pub fn board_task_alive() -> bool {
    board_task_running_in_process()
}

/// True when the async board task finished with an error recorded.
pub fn board_task_failed() -> bool {
    let finished = BOARD_TASK
        .lock()
        .as_ref()
        .map(|h| h.is_finished())
        .unwrap_or(true);
    finished && LAST_ERROR.lock().is_some()
}

pub fn internet_proxy_status() -> InternetProxyStatus {
    let local_running = privileged_child_running() || board_task_running_in_process();
    let file_status = read_tunnel_status();
    let running = if tunnel_worker_mode() {
        local_running
    } else {
        local_running
            || (file_status.as_ref().is_some_and(|s| s.running)
                && (privileged_worker_pid_alive() || board_proxy_listening()))
    };
    let mode = PROXY_MODE.lock().clone();
    let mode = if mode.is_empty() {
        "singbox".to_string()
    } else {
        mode
    };
    let listen = if mode == "connect" {
        default_listen_addr().to_string()
    } else {
        "tun".to_string()
    };
    let last_error = LAST_ERROR
        .lock()
        .clone()
        .or_else(|| file_status.and_then(|s| s.last_error));
    InternetProxyStatus {
        running,
        mode,
        listen,
        last_error,
    }
}

fn tunnel_worker_exe_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "pirate-vpn-tunnel-worker.exe"
    } else {
        "pirate-vpn-tunnel-worker"
    }
}

fn tunnel_worker_mode() -> bool {
    std::env::args().any(|a| a == "--tunnel-worker")
        || std::env::current_exe()
            .ok()
            .and_then(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n == tunnel_worker_exe_name())
            })
            .unwrap_or(false)
}

pub fn internet_proxy_start(listen: Option<String>, board_id: Option<String>) -> Result<(), String> {
    if !tunnel_worker_mode() && !running_as_root() {
        if board_task_running_in_process() {
            return Err("VPN already running".into());
        }
        if privileged_worker_pid_alive() {
            return Err("VPN already running".into());
        }
        if stale_tunnel_artifacts_present() {
            let _ = cleanup_stale_tunnel();
        }
    } else if tunnel_worker_mode() && stale_tunnel_artifacts_present() && !privileged_worker_pid_alive()
    {
        // Overlapping worker spawn: tear down orphaned listeners before starting board.
        let _ = cleanup_stale_tunnel();
    }

    if !tunnel_worker_mode() {
        ensure_client_updated()?;
    }

    let endpoint = load_endpoint().ok_or_else(|| "pair with server first (apply a bundle)".to_string())?;
    let ep = endpoint.trim();
    if !ep.starts_with("http://") && !ep.starts_with("https://") {
        return Err("gRPC URL must start with http:// or https://".into());
    }

    let sk = load_signing_key_for_endpoint(ep)?.ok_or_else(|| {
        "pair with the server first (signed gRPC required for ProxyTunnel)".to_string()
    })?;

    let board_label = board_id.as_deref().unwrap_or("");
    vpn_client::session_expiry::check_board_session_not_expired(
        board_label,
        &default_settings_path(),
    )?;

    let use_connect = listen.as_ref().is_some_and(|s| !s.trim().is_empty());
    let project = load_project_id();
    if !use_connect && needs_privileged_tunnel() && !tunnel_worker_mode() {
        *LAST_ERROR.lock() = None;
        *PROXY_MODE.lock() = "singbox".to_string();
        let board_for_sync = resolve_board_id(board_label);
        let rt = Arc::new(
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())?,
        );
        *PROXY_RUNTIME.lock() = Some(rt.clone());
        start_active_time_sync(
            &rt,
            board_for_sync,
            endpoint.clone(),
            &sk,
            project.clone(),
        );
        match spawn_privileged_tunnel(&board_id.clone().unwrap_or_default()) {
            Ok(_) => {
                mark_vpn_connected(board_label);
                return Ok(());
            }
            Err(e) => {
                stop_active_time_sync();
                *PROXY_RUNTIME.lock() = None;
                *LAST_ERROR.lock() = Some(e.clone());
                return Err(e);
            }
        }
    }

    let snap = ensure_settings_loaded()?;
    let mode = if use_connect {
        "connect".to_string()
    } else {
        "singbox".to_string()
    };
    let listen_addr = listen
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_listen_addr().to_string());

    let pool = pool();
    let conn_url = endpoint.clone();
    let raw_ep = endpoint.clone();
    let board_label = board_id.unwrap_or_default();
    mark_vpn_connected(&board_label);

    *LAST_ERROR.lock() = None;
    *PROXY_MODE.lock() = mode.clone();

    let trace = Arc::new(ProxyTraceBuffer::new(400));
    *PROXY_TRACE.lock() = Some(trace.clone());

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?,
    );
    *PROXY_RUNTIME.lock() = Some(rt.clone());
    start_active_time_sync(
        &rt,
        board_label.clone(),
        endpoint.clone(),
        &sk,
        project.clone(),
    );
    let handle = {
        let rt2 = rt.clone();
        let mode_run = mode.clone();
        rt2.spawn(async move {
            let grpc_raw = {
                let snap_r = snap.read();
                board_grpc_traffic_base(&snap_r, &board_label, &raw_ep)
            };
            let grpc_ep = match resolve_board_endpoint(&grpc_raw).await {
                Ok(u) => u,
                Err(e) => {
                    record_last_error(e);
                    return;
                }
            };
            let dns = "1.1.1.1";
            let allowlist = {
                let snap_r = snap.read();
                let cfg = &snap_r.data.global.auto_allowlist;
                if cfg.enabled && !snap_r.data.global.fail_closed {
                    Some(vpn_client::allowlist_advisor::AllowlistAdvisor::new(
                        cfg.clone(),
                    ))
                } else {
                    None
                }
            };
            let result = if mode_run == "connect" {
                run_board(
                    &listen_addr,
                    &grpc_ep,
                    &conn_url,
                    &sk,
                    &project,
                    &board_label,
                    snap,
                    pool,
                    None,
                    Some(trace),
                    false,
                    allowlist,
                )
                .await
            } else {
                run_singbox_tunnel(
                    &grpc_ep,
                    &conn_url,
                    &sk,
                    &project,
                    &board_label,
                    snap,
                    pool,
                    None,
                    Some(trace),
                    dns,
                )
                .await
            };
            if let Err(e) = result {
                record_last_error(e.to_string());
            }
        })
    };

    *BOARD_TASK.lock() = Some(handle);
    if tunnel_worker_mode() {
        write_tunnel_status(true, None);
    }
    Ok(())
}

/// Reload `settings.json` and compiled default rules into the in-memory snapshot.
pub fn reload_settings_snapshot() -> Result<(), String> {
    let path = default_settings_path();
    let data = load_settings_from_path(&path).map_err(|e| e.to_string())?;
    let parent = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let rules = vpn_client::default_rules::compile_settings_rules(
        &data.global.default_rules,
        &data.global.bypass_groups,
        parent,
    )
        .map_err(|e| e.to_string())?;
    if let Some(snap) = SETTINGS_SNAPSHOT.lock().as_ref() {
        let mut g = snap.write();
        g.data = data;
        g.compiled_default_rules = rules;
        g.loaded_at = Instant::now();
    }
    Ok(())
}

/// Stop and start VPN when it was running (applies new traffic rules in sing-box).
pub fn internet_proxy_restart_if_running(board_id: Option<String>) -> Result<bool, String> {
    reload_settings_snapshot()?;
    if !internet_proxy_status().running {
        return Ok(false);
    }
    internet_proxy_stop()?;
    std::thread::sleep(Duration::from_millis(800));
    internet_proxy_start(None, board_id)?;
    Ok(true)
}

pub fn internet_proxy_stop() -> Result<(), String> {
    let board_id = VPN_CONNECTED.lock().as_ref().map(|(b, _)| b.clone());
    #[cfg(target_os = "macos")]
    {
        let _ = vpn_client::system_dns::restore_system_dns();
    }
    if needs_privileged_tunnel() || privileged_child_running() {
        stop_privileged_tunnel()?;
    }
    stop_active_time_sync();
    if let Some(h) = BOARD_TASK.lock().take() {
        h.abort();
    }
    if PROXY_RUNTIME.lock().take().is_some() {
        std::thread::sleep(Duration::from_millis(500));
    }
    *PROXY_MODE.lock() = String::new();
    clear_tunnel_status();
    if let Some(id) = board_id {
        clear_vpn_connected_persist(&id);
    }
    if privileged_child_running() {
        return Err(
            "VPN process still running — administrator password required to stop privileged tunnel"
                .into(),
        );
    }
    Ok(())
}

pub fn internet_proxy_logs() -> Vec<ProxyTraceEntry> {
    PROXY_TRACE
        .lock()
        .as_ref()
        .map(|b| b.snapshot())
        .unwrap_or_default()
}
