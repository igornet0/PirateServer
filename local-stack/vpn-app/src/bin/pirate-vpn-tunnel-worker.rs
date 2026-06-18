//! Root-only tunnel worker (sing-box TUN). Bundled in PirateVPN.app, not the GUI binary.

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
    for rel in ["sing-box", "../Resources/bundled/cli/sing-box"] {
        let p = parent.join(rel);
        if p.is_file() {
            std::env::set_var("PIRATE_SINGBOX_PATH", p);
            return;
        }
    }
}

fn parse_board_id() -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--board-id" {
            return args.get(i + 1).cloned();
        }
        i += 1;
    }
    None
}

fn main() {
    pirate_vpn_app::privileged_tunnel::append_tunnel_log_line("tunnel worker process started");
    setup_singbox_env_from_exe();
    let board_id = parse_board_id();
    if let Err(e) = pirate_vpn_app::run_tunnel_worker_blocking(board_id) {
        pirate_vpn_app::privileged_tunnel::append_tunnel_log_line(&format!("FAILED: {e}"));
        eprintln!("pirate-vpn tunnel worker failed: {e}");
        std::process::exit(1);
    }
}
