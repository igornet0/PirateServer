//! CLI worker entry — runs sing-box TUN in a root subprocess.

use std::time::Duration;

fn fail(msg: String) -> Result<(), String> {
    crate::privileged_tunnel::append_tunnel_log_line(&format!("tunnel worker failed: {msg}"));
    crate::privileged_tunnel::write_tunnel_status(false, Some(msg.clone()));
    Err(msg)
}

pub fn run_tunnel_worker_blocking(board_id: Option<String>) -> Result<(), String> {
    crate::privileged_tunnel::append_tunnel_log_line("tunnel worker starting");

    #[cfg(unix)]
    {
        let uid = unsafe { libc::geteuid() };
        crate::privileged_tunnel::append_tunnel_log_line(&format!("tunnel worker euid={uid}"));
        if uid != 0 {
            return fail(
                "tunnel worker must run as root (administrator). \
                 Reinstall PirateVPN from the latest DMG and try Connect again."
                    .into(),
            );
        }
    }

    if let Some(cfg) = vpn_client::config::config_dir() {
        crate::privileged_tunnel::append_tunnel_log_line(&format!(
            "tunnel worker config_dir={}",
            cfg.display()
        ));
    } else {
        return fail("no config directory (set PIRATE_CLIENT_CONFIG_DIR)".into());
    }
    if let Ok(sb) = std::env::var("PIRATE_SINGBOX_PATH") {
        crate::privileged_tunnel::append_tunnel_log_line(&format!("tunnel worker sing-box={sb}"));
    }

    if let Err(e) = crate::privileged_tunnel::register_self_pid() {
        return fail(e);
    }
    if let Err(e) = crate::internet_proxy::internet_proxy_start(None, board_id) {
        return fail(e);
    }

    crate::privileged_tunnel::write_tunnel_status(true, None);
    crate::privileged_tunnel::append_tunnel_log_line("tunnel worker running");
    loop {
        std::thread::sleep(Duration::from_secs(2));
        if !crate::internet_proxy::board_task_alive() {
            break;
        }
        if crate::internet_proxy::board_task_failed() {
            break;
        }
    }
    let _ = crate::internet_proxy::internet_proxy_stop();
    crate::privileged_tunnel::clear_tunnel_status();
    Ok(())
}
