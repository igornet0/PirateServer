//! control-api HTTP: JWT auth and REST endpoints (domain split for maintainability).

mod auth;
mod client;
mod proxy_sessions;
mod rest;

pub use auth::{
    control_api_bearer_token, control_api_bearer_token_for_base, control_api_health_probe,
    control_api_login, control_api_logout, control_api_logout_for_base, control_api_session_active,
    control_api_session_active_for_base,
};
pub use client::ControlApiClient;
pub use proxy_sessions::{
    control_api_apply_auth_vpn_bundle, control_api_create_proxy_session_json,
    control_api_fetch_bootstrap_hints_json, control_api_fetch_proxy_session_ingress_export_json,
    control_api_fetch_proxy_sessions_json,
    control_api_list_vpn_profiles_json, control_api_patch_proxy_session_json,
    control_api_revoke_proxy_session_json,
};
pub use rest::*;
