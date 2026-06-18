//! PirateVPN Tauri shell — thin invoke bridge to `pirate_vpn_app`.

#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod tray;

use serde::Serialize;
use tauri::path::BaseDirectory;
use tauri::{Emitter, Manager};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetupLogEvent {
    line: String,
    level: String,
}

fn is_mobile() -> bool {
    cfg!(any(target_os = "ios", target_os = "android"))
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn setup_singbox_env(app: &tauri::App) {
    if std::env::var("PIRATE_SINGBOX_PATH").is_ok() {
        return;
    }
    if let Ok(path) = pirate_vpn_app::user_singbox_path() {
        if path.is_file() {
            pirate_vpn_app::apply_singbox_env(&path);
            return;
        }
    }
    if let Ok(path) = app.path().resolve("bundled/cli/sing-box", BaseDirectory::Resource) {
        if path.is_file() {
            std::env::set_var("PIRATE_SINGBOX_PATH", path);
        }
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn setup_singbox_env_from_exe() {
    if std::env::var("PIRATE_SINGBOX_PATH").is_ok() {
        return;
    }
    if let Ok(path) = pirate_vpn_app::user_singbox_path() {
        if path.is_file() {
            pirate_vpn_app::apply_singbox_env(&path);
            return;
        }
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(parent) = exe.parent() else {
        return;
    };
    if let Some(contents) = parent.parent() {
        let p = contents.join("Resources/bundled/cli/sing-box");
        if p.is_file() {
            std::env::set_var("PIRATE_SINGBOX_PATH", p);
        }
    }
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn parse_tunnel_worker_args() -> Option<Option<String>> {
    let args: Vec<String> = std::env::args().collect();
    if !args.iter().any(|a| a == "--tunnel-worker") {
        return None;
    }
    let mut board_id = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--board-id" {
            board_id = args.get(i + 1).cloned();
        }
        i += 1;
    }
    Some(board_id)
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn try_run_tunnel_worker() -> bool {
    let Some(board_id) = parse_tunnel_worker_args() else {
        return false;
    };
    setup_singbox_env_from_exe();
    if let Err(e) = pirate_vpn_app::run_tunnel_worker_blocking(board_id) {
        eprintln!("pirate-vpn tunnel worker failed: {e}");
        std::process::exit(1);
    }
    true
}

#[tauri::command]
async fn vpn_apply_bundle(bundle_json: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || pirate_vpn_app::vpn_apply_bundle(&bundle_json))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn vpn_list_profiles() -> Result<String, String> {
    pirate_vpn_app::vpn_list_profiles_json()
}

#[tauri::command]
fn vpn_set_active_profile(profile_id: String) -> Result<(), String> {
    pirate_vpn_app::vpn_set_active_profile(&profile_id)
}

#[tauri::command]
fn vpn_remove_profile(profile_id: String) -> Result<(), String> {
    pirate_vpn_app::vpn_remove_profile(&profile_id)
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[tauri::command]
fn vpn_tray_set_locale(locale: String, app: tauri::AppHandle) -> Result<(), String> {
    tray::set_tray_locale(&app, locale);
    Ok(())
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[tauri::command]
fn vpn_refresh_tray(app: tauri::AppHandle) -> Result<(), String> {
    tray::refresh_tray_menu(&app);
    Ok(())
}

#[tauri::command]
fn vpn_show_pubkey() -> Result<String, String> {
    pirate_vpn_app::vpn_show_pubkey()
}

#[tauri::command]
fn vpn_restore_system_dns() -> Result<bool, String> {
    pirate_vpn_app::vpn_restore_system_dns()
}

#[tauri::command]
fn vpn_session_expiry(board_id: Option<String>) -> Result<serde_json::Value, String> {
    let info = pirate_vpn_app::vpn_session_expiry(board_id)?;
    serde_json::to_value(info).map_err(|e| e.to_string())
}

#[tauri::command]
fn vpn_start(board_id: Option<String>) -> Result<(), String> {
    if is_mobile() {
        return Err("use vpn_mobile_start on mobile".into());
    }
    pirate_vpn_app::internet_proxy_start(None, board_id)
}

#[tauri::command]
fn vpn_stop() -> Result<(), String> {
    if is_mobile() {
        return Err("use vpn_mobile_stop on mobile".into());
    }
    pirate_vpn_app::internet_proxy_stop()
}

#[tauri::command]
fn vpn_needs_admin() -> bool {
    if is_mobile() {
        return false;
    }
    pirate_vpn_app::needs_privileged_tunnel()
}

#[tauri::command]
fn vpn_has_admin_password() -> bool {
    if is_mobile() {
        return true;
    }
    pirate_vpn_app::has_admin_password()
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[tauri::command]
fn vpn_admin_uses_native_prompt() -> bool {
    pirate_vpn_app::admin_uses_native_prompt()
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[tauri::command]
fn vpn_set_admin_password(password: String) -> Result<(), String> {
    if password.trim().is_empty() {
        return Err("empty password".into());
    }
    pirate_vpn_app::validate_admin_password(&password)?;
    pirate_vpn_app::set_admin_password(password);
    Ok(())
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[tauri::command]
fn vpn_clear_admin_password() {
    pirate_vpn_app::clear_admin_password();
}

#[tauri::command]
fn vpn_status() -> pirate_vpn_app::InternetProxyStatus {
    pirate_vpn_app::internet_proxy_status()
}

#[tauri::command]
fn vpn_tunnel_log_tail(lines: Option<usize>) -> String {
    pirate_vpn_app::tunnel_log_tail(lines.unwrap_or(30))
}

#[tauri::command]
fn vpn_check_setup() -> pirate_vpn_app::SetupCheck {
    pirate_vpn_app::check_setup()
}

#[tauri::command]
fn vpn_check_update() -> Result<serde_json::Value, String> {
    let check = pirate_vpn_app::vpn_check_update()?;
    serde_json::to_value(check).map_err(|e| e.to_string())
}

#[tauri::command]
async fn vpn_apply_update(release_json: String) -> Result<(), String> {
    if is_mobile() {
        return Err("mobile updates are not supported in dev/sideload builds".into());
    }
    tauri::async_runtime::spawn_blocking(move || pirate_vpn_app::vpn_apply_update(&release_json))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn vpn_local_version() -> String {
    pirate_vpn_app::vpn_local_version()
}

#[tauri::command]
async fn vpn_run_setup(app: tauri::AppHandle) -> Result<(), String> {
    if is_mobile() {
        return Ok(());
    }
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        pirate_vpn_app::run_setup(Box::new(move |line, level| {
            let _ = handle.emit(
                "setup-log",
                SetupLogEvent {
                    line: line.to_string(),
                    level: level.to_string(),
                },
            );
        }))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[tauri::command]
fn pick_and_read_json_file() -> Result<Option<String>, String> {
    let path = rfd::FileDialog::new()
        .add_filter("JSON", &["json"])
        .pick_file();
    match path {
        Some(p) => {
            let text = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
            Ok(Some(text))
        }
        None => Ok(None),
    }
}

#[tauri::command]
fn vpn_load_rules_form() -> Result<pirate_vpn_app::DefaultRulesBundlesForm, String> {
    pirate_vpn_app::load_default_rules_bundles_form()
}

#[tauri::command]
fn vpn_load_rules_preset(preset: String) -> Result<pirate_vpn_app::DefaultRulesBundlesForm, String> {
    pirate_vpn_app::load_preset_rules_form(&preset)
}

#[tauri::command]
fn vpn_load_rules_meta() -> Result<pirate_vpn_app::DefaultRulesMeta, String> {
    pirate_vpn_app::load_default_rules_meta()
}

#[tauri::command]
async fn vpn_save_rules_form(
    form: pirate_vpn_app::DefaultRulesBundlesForm,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        pirate_vpn_app::save_default_rules_bundles_form(form)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn vpn_restart_if_running(board_id: Option<String>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        pirate_vpn_app::internet_proxy_restart_if_running(board_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn vpn_tunnel_speed_test(profile_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let result = pirate_vpn_app::vpn_tunnel_speed_test(&profile_id)?;
        serde_json::to_string(&result).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn allowlist_list_suggestions() -> Result<String, String> {
    pirate_vpn_app::allowlist_list_suggestions_json()
}

#[tauri::command]
fn allowlist_get_config() -> Result<serde_json::Value, String> {
    let cfg = pirate_vpn_app::allowlist_get_config()?;
    serde_json::to_value(cfg).map_err(|e| e.to_string())
}

#[tauri::command]
fn allowlist_set_config(config: serde_json::Value) -> Result<(), String> {
    let cfg: vpn_client::settings::AutoAllowlistSettings =
        serde_json::from_value(config).map_err(|e| e.to_string())?;
    pirate_vpn_app::allowlist_set_config(cfg)
}

#[tauri::command]
async fn allowlist_accept(id: String, board_id: Option<String>) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        pirate_vpn_app::allowlist_accept_and_restart(&id, board_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn allowlist_dismiss(id: String) -> Result<(), String> {
    pirate_vpn_app::allowlist_dismiss(&id)
}

#[tauri::command]
fn bypass_groups_list_options() -> Result<Vec<pirate_vpn_app::BypassGroupOption>, String> {
    Ok(pirate_vpn_app::bypass_groups_list_options())
}

#[tauri::command]
fn bypass_groups_get_config() -> Result<serde_json::Value, String> {
    let cfg = pirate_vpn_app::bypass_groups_get_config()?;
    serde_json::to_value(cfg).map_err(|e| e.to_string())
}

#[tauri::command]
async fn bypass_groups_set_config(
    config: serde_json::Value,
    board_id: Option<String>,
) -> Result<bool, String> {
    let cfg: vpn_client::bypass_groups::BypassGroupsSettings =
        serde_json::from_value(config).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        pirate_vpn_app::bypass_groups_set_and_restart(cfg, board_id)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
#[tauri::command]
fn pick_qr_image_file() -> Result<Option<String>, String> {
    let path = rfd::FileDialog::new()
        .add_filter("Image", &["png", "jpg", "jpeg", "webp", "gif"])
        .pick_file();
    match path {
        Some(p) => {
            let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
            Ok(Some(base64_encode(&bytes)))
        }
        None => Ok(None),
    }
}

#[tauri::command]
fn vpn_is_mobile() -> bool {
    is_mobile()
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn main() {
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    if try_run_tunnel_worker() {
        return;
    }

    let mut builder = tauri::Builder::default().plugin(tauri_plugin_pirate_vpn::init());

    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        builder = builder.setup(|app| {
            setup_singbox_env(app);
            tray::setup_tray(&app.handle())?;
            tray::setup_window_close_to_tray(&app.handle());
            Ok(())
        });
    }

    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        builder = builder.setup(|app| {
            if let Ok(dir) = app.path().app_data_dir() {
                let cfg = dir.join("pirate-client");
                vpn_mobile_core::set_mobile_config_dir(cfg);
            }
            Ok(())
        });
    }

    let app = builder
        .invoke_handler(tauri::generate_handler![
            vpn_apply_bundle,
            vpn_list_profiles,
            vpn_set_active_profile,
            vpn_remove_profile,
            vpn_show_pubkey,
            vpn_restore_system_dns,
            vpn_session_expiry,
            vpn_start,
            vpn_stop,
            vpn_needs_admin,
            vpn_has_admin_password,
            vpn_status,
            vpn_tunnel_log_tail,
            vpn_check_setup,
            vpn_check_update,
            vpn_apply_update,
            vpn_local_version,
            vpn_run_setup,
            vpn_load_rules_form,
            vpn_load_rules_preset,
            vpn_load_rules_meta,
            vpn_save_rules_form,
            vpn_restart_if_running,
            vpn_tunnel_speed_test,
            allowlist_list_suggestions,
            allowlist_get_config,
            allowlist_set_config,
            allowlist_accept,
            allowlist_dismiss,
            bypass_groups_list_options,
            bypass_groups_get_config,
            bypass_groups_set_config,
            vpn_is_mobile,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            vpn_tray_set_locale,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            vpn_refresh_tray,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            vpn_admin_uses_native_prompt,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            vpn_set_admin_password,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            vpn_clear_admin_password,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            pick_and_read_json_file,
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            pick_qr_image_file,
        ])
        .build(tauri::generate_context!())
        .expect("error building PirateVPN");

    app.run(|_app, event| {
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) {
            pirate_vpn_app::clear_admin_password();
        }
    });
}
