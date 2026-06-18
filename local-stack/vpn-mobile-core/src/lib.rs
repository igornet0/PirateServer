//! Mobile VPN core — C ABI for Android JNI / iOS Swift bridges.

mod config_paths;
mod ffi;
mod tunnel;

pub use config_paths::{mobile_config_dir, set_mobile_config_dir};
pub use ffi::{
    pirate_mobile_apply_bundle, pirate_mobile_build_singbox_config, pirate_mobile_last_error,
    pirate_mobile_set_config_dir, pirate_mobile_start_tunnel, pirate_mobile_status_json,
    pirate_mobile_stop_tunnel, pirate_mobile_tunnel_running,
};
pub use tunnel::{last_error, set_last_error, MobileTunnelStatus};
