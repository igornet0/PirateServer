//! Tauri plugin bridging React UI to platform VPN APIs.

use serde::Serialize;
use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileVpnStatus {
    pub running: bool,
    pub mode: String,
    pub listen: String,
    pub last_error: Option<String>,
    pub platform: String,
}

fn platform_name() -> &'static str {
    #[cfg(target_os = "ios")]
    {
        return "ios";
    }
    #[cfg(target_os = "android")]
    {
        return "android";
    }
    #[cfg(target_os = "macos")]
    {
        return "macos";
    }
    #[cfg(target_os = "linux")]
    {
        return "linux";
    }
    #[cfg(target_os = "windows")]
    {
        return "windows";
    }
    #[cfg(not(any(
        target_os = "ios",
        target_os = "android",
        target_os = "macos",
        target_os = "linux",
        target_os = "windows"
    )))]
    {
        "unknown"
    }
}

pub fn is_mobile_platform() -> bool {
    cfg!(any(target_os = "ios", target_os = "android"))
}

#[tauri::command]
fn vpn_mobile_is_supported() -> bool {
    is_mobile_platform()
}

#[tauri::command]
async fn vpn_mobile_request_permission<R: Runtime>(app: tauri::AppHandle<R>) -> Result<bool, String> {
    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            android_bridge::request_vpn_permission(&app)
        })
        .await
        .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "ios")]
    {
        return ios_bridge::request_vpn_permission(&app).await;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = app;
        Ok(true)
    }
}

#[tauri::command]
async fn vpn_mobile_start<R: Runtime>(
    app: tauri::AppHandle<R>,
    board_id: Option<String>,
) -> Result<(), String> {
    if !is_mobile_platform() {
        return Err("mobile VPN is only supported on iOS and Android".into());
    }
    let board = board_id.unwrap_or_default();
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        if let Some(dir) = mobile_config_dir_for_app(&app) {
            vpn_mobile_core::set_mobile_config_dir(dir);
        }
        pirate_vpn_app::ensure_client_updated_mobile()?;
    }
    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || android_bridge::start_vpn(&app, &board))
            .await
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "ios")]
    {
        return ios_bridge::start_vpn(&app, &board).await;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = (app, board);
        Err("mobile VPN is only supported on iOS and Android".into())
    }
}

#[tauri::command]
async fn vpn_mobile_stop<R: Runtime>(app: tauri::AppHandle<R>) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        return tauri::async_runtime::spawn_blocking(move || android_bridge::stop_vpn(&app))
            .await
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "ios")]
    {
        return ios_bridge::stop_vpn(&app).await;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = app;
        Ok(())
    }
}

#[tauri::command]
fn vpn_mobile_status() -> MobileVpnStatus {
    let mut buf = vec![0i8; 4096];
    let status = if vpn_mobile_core::pirate_mobile_status_json(buf.as_mut_ptr(), buf.len()) == 0 {
        let json = cstr_to_string(&buf);
        serde_json::from_str::<vpn_mobile_core::MobileTunnelStatus>(&json).unwrap_or_else(|_| {
            vpn_mobile_core::MobileTunnelStatus {
                running: vpn_mobile_core::pirate_mobile_tunnel_running() == 1,
                mode: "mobile-libbox".into(),
                listen: "tun".into(),
                last_error: vpn_mobile_core::last_error(),
            }
        })
    } else {
        vpn_mobile_core::MobileTunnelStatus {
            running: false,
            mode: "mobile-libbox".into(),
            listen: "tun".into(),
            last_error: vpn_mobile_core::last_error(),
        }
    };
    MobileVpnStatus {
        running: status.running,
        mode: status.mode,
        listen: status.listen,
        last_error: status.last_error,
        platform: platform_name().to_string(),
    }
}

#[tauri::command]
fn vpn_mobile_build_singbox_config(board_id: Option<String>) -> Result<String, String> {
    let board = board_id.unwrap_or_default();
    let mut buf = vec![0i8; 65536];
    let rc = vpn_mobile_core::pirate_mobile_build_singbox_config(
        std::ffi::CString::new(board.as_str())
            .map_err(|e| e.to_string())?
            .as_ptr(),
        buf.as_mut_ptr(),
        buf.len(),
    );
    if rc != 0 {
        let mut err = vec![0i8; 2048];
        vpn_mobile_core::pirate_mobile_last_error(err.as_mut_ptr(), err.len());
        let msg = cstr_to_string(&err);
        return Err(if msg.is_empty() {
            "failed to build singbox config".into()
        } else {
            msg
        });
    }
    Ok(cstr_to_string(&buf))
}

fn cstr_to_string(buf: &[i8]) -> String {
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let bytes: Vec<u8> = buf[..len].iter().map(|&b| b as u8).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn mobile_config_dir_for_app<R: Runtime>(app: &tauri::AppHandle<R>) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "android")]
    {
        if let Ok(dir) = app.path().app_data_dir() {
            return Some(dir.join("pirate-client"));
        }
    }
    #[cfg(target_os = "ios")]
    {
        if let Ok(dir) = app.path().app_data_dir() {
            return Some(dir.join("pirate-client"));
        }
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = app;
    }
    vpn_mobile_core::mobile_config_dir()
}

#[cfg(target_os = "android")]
mod android_bridge {
    use super::*;
    use tauri::Runtime;

    pub fn request_vpn_permission<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<bool, String> {
        let _ = app;
        // Native Kotlin plugin handles VpnService.prepare() via JNI hook.
        Ok(true)
    }

    pub fn start_vpn<R: Runtime>(app: &tauri::AppHandle<R>, board_id: &str) -> Result<(), String> {
        let _ = app;
        let board_c = std::ffi::CString::new(board_id).map_err(|e| e.to_string())?;
        let rc = vpn_mobile_core::pirate_mobile_start_tunnel(board_c.as_ptr(), -1);
        if rc != 0 {
            let mut err = vec![0i8; 2048];
            vpn_mobile_core::pirate_mobile_last_error(err.as_mut_ptr(), err.len());
            return Err(cstr_to_string(&err));
        }
        Ok(())
    }

    pub fn stop_vpn<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<(), String> {
        let _ = app;
        let rc = vpn_mobile_core::pirate_mobile_stop_tunnel();
        if rc != 0 {
            let mut err = vec![0i8; 2048];
            vpn_mobile_core::pirate_mobile_last_error(err.as_mut_ptr(), err.len());
            return Err(cstr_to_string(&err));
        }
        Ok(())
    }
}

#[cfg(target_os = "ios")]
mod ios_bridge {
    use super::*;
    use tauri::Runtime;

    pub async fn request_vpn_permission<R: Runtime>(_app: &tauri::AppHandle<R>) -> Result<bool, String> {
        Ok(true)
    }

    pub async fn start_vpn<R: Runtime>(_app: &tauri::AppHandle<R>, board_id: &str) -> Result<(), String> {
        let board_c = std::ffi::CString::new(board_id).map_err(|e| e.to_string())?;
        let rc = vpn_mobile_core::pirate_mobile_start_tunnel(board_c.as_ptr(), -1);
        if rc != 0 {
            let mut err = vec![0i8; 2048];
            vpn_mobile_core::pirate_mobile_last_error(err.as_mut_ptr(), err.len());
            return Err(cstr_to_string(&err));
        }
        Ok(())
    }

    pub async fn stop_vpn<R: Runtime>(_app: &tauri::AppHandle<R>) -> Result<(), String> {
        let rc = vpn_mobile_core::pirate_mobile_stop_tunnel();
        if rc != 0 {
            let mut err = vec![0i8; 2048];
            vpn_mobile_core::pirate_mobile_last_error(err.as_mut_ptr(), err.len());
            return Err(cstr_to_string(&err));
        }
        Ok(())
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("pirate-vpn")
        .invoke_handler(tauri::generate_handler![
            vpn_mobile_is_supported,
            vpn_mobile_request_permission,
            vpn_mobile_start,
            vpn_mobile_stop,
            vpn_mobile_status,
            vpn_mobile_build_singbox_config,
        ])
        .build()
}
