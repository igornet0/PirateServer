//! PirateVPN Tauri backend — thin wrapper over `vpn_client`.

pub mod admin_session;
pub mod allowlist_commands;
pub mod bypass_groups_commands;
pub mod client_update_apply;
pub mod connection;
pub mod internet_proxy;
pub mod traffic_rules;
pub mod privileged_tunnel;
pub mod tokio_runtime;
pub mod tunnel_worker;
pub mod vpn_commands;
pub mod vpn_setup;

pub use connection::{load_endpoint, load_project_id, load_signing_key_for_endpoint};
pub use internet_proxy::{
    internet_proxy_restart_if_running, internet_proxy_start, internet_proxy_status,
    internet_proxy_stop, reload_settings_snapshot, InternetProxyStatus,
};
pub use traffic_rules::{
    apply_default_rules_preset_to_disk, load_default_rules_bundles_form,
    load_default_rules_meta, load_preset_rules_form, save_default_rules_bundles_form,
    DefaultRulesBundlesForm, DefaultRulesMeta,
};
pub use allowlist_commands::{
    allowlist_accept, allowlist_accept_and_restart, allowlist_dismiss, allowlist_get_config,
    allowlist_list_active_json, allowlist_list_suggestions_json, allowlist_set_config,
};
pub use bypass_groups_commands::{
    bypass_groups_get_config, bypass_groups_list_options, bypass_groups_set_and_restart,
    bypass_groups_set_config, BypassGroupOption,
};
pub use admin_session::{
    admin_uses_native_prompt, clear_admin_password, has_admin_password, set_admin_password,
    validate_admin_password,
};
pub use privileged_tunnel::{needs_privileged_tunnel, tunnel_log_tail};
pub use vpn_setup::{
    apply_singbox_env, check_setup, run_setup, user_singbox_path, SetupCheck, SetupLogPayload,
};
pub use tunnel_worker::run_tunnel_worker_blocking;
pub use vpn_commands::{
    ensure_client_updated, ensure_client_updated_mobile, vpn_apply_bundle, vpn_apply_update,
    vpn_check_update,
    vpn_list_profiles_json, vpn_local_version, vpn_remove_profile, vpn_session_expiry,
    vpn_set_active_profile, vpn_tunnel_speed_test,
    vpn_restore_system_dns, vpn_show_pubkey, TunnelSpeedTestResult,
};
