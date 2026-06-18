//! VPN provisioning commands (bundle apply, profiles, pubkey).

use crate::connection::show_identity_pubkey;
use crate::internet_proxy::{
    default_listen_addr, internet_proxy_status, internet_proxy_stop, reload_settings_snapshot,
    sync_session_limits_if_possible,
};
use crate::tokio_runtime;
use parking_lot::Mutex;
use serde::Serialize;
use std::time::{Duration, Instant};
use vpn_client::auth_vpn::{apply_bundle, load_vpn_profiles, remove_vpn_profile};
use vpn_client::client_update::{
    local_client_version, update_origin_from_url, update_required_message, UpdateCheck,
    UpdateReleaseInfo,
};
use vpn_client::http_ping::{run_http_ping, HttpPingOptions};
use vpn_client::settings::default_settings_path;

const INTERNAL_TUNNEL_PROXY: &str = "http://127.0.0.1:3129";
const SPEED_TEST_DOWNLOAD_BYTES: u64 = 262_144;
const SPEED_TEST_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelSpeedTestResult {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtt_min_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtt_avg_ms: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_mbps: Option<f64>,
    pub via_proxy: bool,
    pub tested_at_ms: i64,
}

fn vpn_tunnel_running() -> bool {
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        return vpn_mobile_core::pirate_mobile_tunnel_running() == 1;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        internet_proxy_status().running
    }
}

fn tunnel_proxy_url() -> String {
    let status = internet_proxy_status();
    if status.mode == "connect" {
        format!("http://{}", default_listen_addr())
    } else {
        INTERNAL_TUNNEL_PROXY.to_string()
    }
}

pub fn ensure_client_updated() -> Result<(), String> {
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        return Ok(());
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let Some(base) = vpn_client::client_update::resolve_update_base() else {
            return Ok(());
        };
        let check =
            tokio_runtime::block_on(async { vpn_client::client_update::check_update(&base).await })?;
        if check.update_required {
            return Err(update_required_message(&check));
        }
        Ok(())
    }
}

/// Mobile dev/sideload: skip desktop OTA gate until store artifacts exist.
pub fn ensure_client_updated_mobile() -> Result<(), String> {
    ensure_client_updated()
}

pub fn vpn_check_update() -> Result<UpdateCheck, String> {
    if let Some(base) = vpn_client::client_update::resolve_update_base() {
        return tokio_runtime::block_on(async { vpn_client::client_update::check_update(&base).await });
    }
    Ok(UpdateCheck {
        update_required: false,
        min_version: "0.0.0".to_string(),
        current_version: local_client_version().to_string(),
        release: None,
        vpn_client_update_url: String::new(),
    })
}

pub fn vpn_apply_update(release_json: &str) -> Result<(), String> {
    let release: UpdateReleaseInfo =
        serde_json::from_str(release_json).map_err(|e| format!("parse release: {e}"))?;
    tokio_runtime::block_on(async {
        crate::client_update_apply::apply_update(&release, |_r, _t| {}).await
    })
}

pub fn vpn_local_version() -> String {
    local_client_version().to_string()
}

pub fn vpn_apply_bundle(bundle_json: &str) -> Result<String, String> {
    ensure_client_updated()?;
    let settings = default_settings_path();
    let profile = tokio_runtime::block_on(async { apply_bundle(bundle_json, &settings).await })?;
    serde_json::to_string(&profile).map_err(|e| e.to_string())
}

pub fn vpn_list_profiles_json() -> Result<String, String> {
    let store = load_vpn_profiles()?;
    serde_json::to_string(&store).map_err(|e| e.to_string())
}

pub fn vpn_remove_profile(profile_id: &str) -> Result<(), String> {
    let id = profile_id.trim();
    if id.is_empty() {
        return Err("empty profile id".into());
    }
    let settings = default_settings_path();
    let store = load_vpn_profiles()?;
    let was_active = store.active_id.as_deref() == Some(id);
    if was_active && internet_proxy_status().running {
        internet_proxy_stop()?;
    }
    remove_vpn_profile(id, &settings)
}

pub fn vpn_set_active_profile(profile_id: &str) -> Result<(), String> {
    let id = profile_id.trim();
    if id.is_empty() {
        return Err("empty profile id".into());
    }
    let mut store = load_vpn_profiles()?;
    if !store.profiles.iter().any(|p| p.id == id) {
        return Err(format!("profile not found: {id}"));
    }
    store.active_id = Some(id.to_string());
    vpn_client::auth_vpn::save_vpn_profiles(&store)
}

pub fn vpn_show_pubkey() -> Result<String, String> {
    show_identity_pubkey()
}

/// Restore macOS system DNS from `dns-backup.json` after a stuck TUN session.
pub fn vpn_restore_system_dns() -> Result<bool, String> {
    vpn_client::system_dns::restore_system_dns()
}

const SESSION_LIMITS_SYNC_INTERVAL: Duration = Duration::from_secs(15);
static LAST_SESSION_LIMITS_SYNC: Mutex<Option<Instant>> = Mutex::new(None);

pub fn vpn_session_expiry(board_id: Option<String>) -> Result<vpn_client::session_expiry::SessionExpiryInfo, String> {
    let id = board_id.unwrap_or_default();
    let running = internet_proxy_status().running;
    let connected_at = crate::internet_proxy::vpn_connected_at();

    let should_sync = LAST_SESSION_LIMITS_SYNC
        .lock()
        .as_ref()
        .map(|t| t.elapsed() >= SESSION_LIMITS_SYNC_INTERVAL)
        .unwrap_or(true);
    if should_sync && sync_session_limits_if_possible(&id) {
        let _ = reload_settings_snapshot();
        *LAST_SESSION_LIMITS_SYNC.lock() = Some(Instant::now());
    }

    vpn_client::session_expiry::session_expiry_info_with_inflight(
        &id,
        &default_settings_path(),
        running,
        connected_at,
    )
}

/// Measure RTT and download speed through the active VPN tunnel (internal CONNECT proxy).
pub fn vpn_tunnel_speed_test(profile_id: &str) -> Result<TunnelSpeedTestResult, String> {
    let id = profile_id.trim();
    if id.is_empty() {
        return Err("empty profile id".into());
    }
    if !vpn_tunnel_running() {
        return Err("connect to this server first".into());
    }

    let store = load_vpn_profiles()?;
    if store.active_id.as_deref() != Some(id) {
        return Err("speed test is only available for the connected profile".into());
    }
    let profile = store
        .profiles
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("profile not found: {id}"))?;

    let http_base = update_origin_from_url(&profile.url)
        .ok_or_else(|| "could not resolve control-api URL for this profile".to_string())?;

    let proxy_url = tunnel_proxy_url();
    let ping = tokio_runtime::block_on(async {
        run_http_ping(HttpPingOptions {
            http_base,
            proxy_url: Some(proxy_url),
            download_bytes: SPEED_TEST_DOWNLOAD_BYTES,
            timeout_secs: SPEED_TEST_TIMEOUT_SECS,
        })
        .await
    });

    let tested_at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    Ok(TunnelSpeedTestResult {
        ok: ping.ok,
        error: ping.error,
        rtt_min_ms: ping.rtt_min_ms,
        rtt_avg_ms: ping.rtt_avg_ms,
        download_mbps: ping.download_mbps,
        via_proxy: ping.via_proxy,
        tested_at_ms,
    })
}
