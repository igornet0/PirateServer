//! System tray / menu bar for PirateVPN (macOS, Windows, Linux).

use std::sync::Mutex;
use std::time::Duration;

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, Runtime,
};

const TRAY_ID: &str = "pirate-vpn-tray";

pub struct TrayState {
    pub locale: Mutex<String>,
}

impl TrayState {
    pub fn new(locale: String) -> Self {
        Self {
            locale: Mutex::new(locale),
        }
    }
}

fn load_profiles_store() -> vpn_client::auth_vpn::VpnProfilesFile {
    vpn_client::auth_vpn::load_vpn_profiles().unwrap_or(vpn_client::auth_vpn::VpnProfilesFile {
        profiles: Vec::new(),
        active_id: None,
    })
}

fn is_ru(locale: &str) -> bool {
    locale.starts_with("ru")
}

fn tr(locale: &str, ru: &str, en: &str) -> String {
    if is_ru(locale) {
        ru.to_string()
    } else {
        en.to_string()
    }
}

fn default_locale() -> String {
    std::env::var("LANG")
        .or_else(|_| std::env::var("LC_ALL"))
        .unwrap_or_else(|_| "en".into())
        .split('.')
        .next()
        .unwrap_or("en")
        .split('_')
        .next()
        .unwrap_or("en")
        .to_lowercase()
}

fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn active_profile_board_label() -> Option<String> {
    let store = vpn_client::auth_vpn::load_vpn_profiles().ok()?;
    let active_id = store
        .active_id
        .as_deref()
        .or_else(|| store.profiles.first().map(|p| p.id.as_str()))?;
    store
        .profiles
        .iter()
        .find(|p| p.id == active_id)
        .map(|p| p.board_label.clone())
}

pub fn set_tray_locale<R: Runtime>(app: &AppHandle<R>, locale: String) {
    if let Some(state) = app.try_state::<TrayState>() {
        *state.locale.lock().unwrap() = locale;
        refresh_tray_menu(app);
    }
}

fn build_tray_menu<R: Runtime>(app: &AppHandle<R>) -> Result<Menu<R>, String> {
    let locale = app
        .try_state::<TrayState>()
        .map(|s| s.locale.lock().unwrap().clone())
        .unwrap_or_else(default_locale);

    let status = pirate_vpn_app::internet_proxy_status();
    let store = load_profiles_store();
    let active_id = store
        .active_id
        .as_deref()
        .or_else(|| store.profiles.first().map(|p| p.id.as_str()));

    let menu = Menu::new(app).map_err(|e| e.to_string())?;

    let status_text = if status.running {
        tr(&locale, "Подключено", "Connected")
    } else {
        tr(&locale, "Отключено", "Disconnected")
    };
    let status_item = MenuItem::with_id(
        app,
        "tray::status",
        &status_text,
        false,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    menu.append(&status_item).map_err(|e| e.to_string())?;
    menu.append(&PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;

    if store.profiles.len() > 1 {
        let header = MenuItem::with_id(
            app,
            "tray::profiles_header",
            &tr(&locale, "Соединение", "Connection"),
            false,
            None::<&str>,
        )
        .map_err(|e| e.to_string())?;
        menu.append(&header).map_err(|e| e.to_string())?;

        for profile in &store.profiles {
            let checked = active_id == Some(profile.id.as_str());
            let label = if checked {
                format!("✓ {}", profile.id)
            } else {
                profile.id.clone()
            };
            let item = MenuItem::with_id(
                app,
                format!("tray::profile::{}", profile.id),
                &label,
                true,
                None::<&str>,
            )
            .map_err(|e| e.to_string())?;
            menu.append(&item).map_err(|e| e.to_string())?;
        }
        menu.append(&PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }

    if status.running {
        let disconnect = MenuItem::with_id(
            app,
            "tray::disconnect",
            &tr(&locale, "Выключить VPN", "Disconnect VPN"),
            true,
            None::<&str>,
        )
        .map_err(|e| e.to_string())?;
        menu.append(&disconnect).map_err(|e| e.to_string())?;
    } else if !store.profiles.is_empty() {
        let connect = MenuItem::with_id(
            app,
            "tray::connect",
            &tr(&locale, "Включить VPN", "Connect VPN"),
            true,
            None::<&str>,
        )
        .map_err(|e| e.to_string())?;
        menu.append(&connect).map_err(|e| e.to_string())?;
    }

    if has_gui_shell() {
        menu.append(&PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let show = MenuItem::with_id(
            app,
            "tray::show",
            &tr(&locale, "Показать окно", "Show window"),
            true,
            None::<&str>,
        )
        .map_err(|e| e.to_string())?;
        menu.append(&show).map_err(|e| e.to_string())?;
    }

    menu.append(&PredefinedMenuItem::separator(app).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let quit = MenuItem::with_id(
        app,
        "tray::quit",
        &tr(&locale, "Выход", "Quit"),
        true,
        None::<&str>,
    )
    .map_err(|e| e.to_string())?;
    menu.append(&quit).map_err(|e| e.to_string())?;

    Ok(menu)
}

fn tray_tooltip(locale: &str, running: bool) -> String {
    let status = if running {
        tr(locale, "подключено", "connected")
    } else {
        tr(locale, "отключено", "disconnected")
    };
    format!("PirateVPN — {status}")
}

pub fn refresh_tray_menu<R: Runtime>(app: &AppHandle<R>) {
    let Ok(menu) = build_tray_menu(app) else {
        return;
    };
    let locale = app
        .try_state::<TrayState>()
        .map(|s| s.locale.lock().unwrap().clone())
        .unwrap_or_else(default_locale);
    let running = pirate_vpn_app::internet_proxy_status().running;

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_menu(Some(menu));
        let _ = tray.set_tooltip(Some(&tray_tooltip(&locale, running)));
    }
}

fn handle_profile_select<R: Runtime>(app: &AppHandle<R>, profile_id: &str) {
    if let Err(e) = pirate_vpn_app::vpn_set_active_profile(profile_id) {
        eprintln!("tray: set active profile failed: {e}");
        return;
    }
    let _ = app.emit("tray-profile-changed", profile_id);
    if pirate_vpn_app::internet_proxy_status().running {
        let board = active_profile_board_label();
        let _ = pirate_vpn_app::internet_proxy_restart_if_running(board);
    }
    refresh_tray_menu(app);
}

fn handle_connect<R: Runtime>(app: &AppHandle<R>) {
    if pirate_vpn_app::internet_proxy_status().running {
        return;
    }
    let store = load_profiles_store();
    if store.profiles.is_empty() {
        show_main_window(app);
        return;
    }

    if pirate_vpn_app::needs_privileged_tunnel() && !pirate_vpn_app::has_admin_password() {
        show_main_window(app);
        let _ = app.emit("tray-connect-request", ());
        return;
    }

    let board = active_profile_board_label();
    match pirate_vpn_app::internet_proxy_start(None, board) {
        Ok(()) => {
            refresh_tray_menu(app);
            let _ = app.emit("tray-status-changed", true);
        }
        Err(e) => {
            eprintln!("tray connect failed: {e}");
            let el = e.to_lowercase();
            if el.contains("password") || el.contains("admin") || el.contains("privilege")
            {
                show_main_window(app);
                let _ = app.emit("tray-connect-request", ());
            }
        }
    }
}

fn handle_disconnect<R: Runtime>(app: &AppHandle<R>) {
    if !pirate_vpn_app::internet_proxy_status().running {
        return;
    }
    if pirate_vpn_app::needs_privileged_tunnel() && !pirate_vpn_app::has_admin_password() {
        show_main_window(app);
        let _ = app.emit("tray-disconnect-request", ());
        return;
    }
    match pirate_vpn_app::internet_proxy_stop() {
        Ok(()) => {
            refresh_tray_menu(app);
            let _ = app.emit("tray-status-changed", false);
        }
        Err(e) => {
            eprintln!("tray disconnect failed: {e}");
            show_main_window(app);
            let _ = app.emit("tray-disconnect-request", ());
        }
    }
}

fn handle_menu_event<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if id == "tray::connect" {
        handle_connect(app);
    } else if id == "tray::disconnect" {
        handle_disconnect(app);
    } else if id == "tray::show" {
        show_main_window(app);
    } else if id == "tray::quit" {
        pirate_vpn_app::clear_admin_password();
        app.exit(0);
    } else if let Some(profile_id) = id.strip_prefix("tray::profile::") {
        handle_profile_select(app, profile_id);
    }
}

/// Tauri GUI builds always expose the main window.
fn has_gui_shell() -> bool {
    true
}

pub fn setup_tray<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let locale = default_locale();
    app.manage(TrayState::new(locale.clone()));

    let menu = build_tray_menu(app)?;
    let running = pirate_vpn_app::internet_proxy_status().running;
    let tooltip = tray_tooltip(&locale, running);

    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or("missing default window icon")?;

    let _tray = TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .icon_as_template(true)
        .tooltip(&tooltip)
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event({
            let app_handle = app.clone();
            move |_tray, event| {
                handle_menu_event(&app_handle, event.id.as_ref());
            }
        })
        .build(app)
        .map_err(|e| e.to_string())?;

    let poll_app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let handle = poll_app.clone();
            let handle2 = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                refresh_tray_menu(&handle2);
            });
        }
    });

    Ok(())
}

pub fn setup_window_close_to_tray<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let w = window.clone();
        window.on_window_event(move |event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = w.hide();
            }
        });
    }
}
