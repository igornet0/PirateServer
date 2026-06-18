const COMMANDS: &[&str] = &[
    "vpn_mobile_start",
    "vpn_mobile_stop",
    "vpn_mobile_status",
    "vpn_mobile_request_permission",
    "vpn_mobile_is_supported",
    "vpn_mobile_build_singbox_config",
];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).build();
}
