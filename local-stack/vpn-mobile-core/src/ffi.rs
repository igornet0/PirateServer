//! C ABI exports for JNI (Android) and Swift (iOS).

use crate::config_paths::set_mobile_config_dir;
use crate::tunnel::{self, MobileTunnelStatus};
use std::ffi::{CStr, CString};
use std::os::raw::c_char;

fn copy_string_out(s: &str, out: *mut c_char, out_len: usize) -> i32 {
    if out.is_null() || out_len == 0 {
        return -1;
    }
    let bytes = s.as_bytes();
    let n = bytes.len().min(out_len.saturating_sub(1));
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, n);
        *out.add(n) = 0;
    }
    0
}

#[no_mangle]
pub extern "C" fn pirate_mobile_set_config_dir(path: *const c_char) -> i32 {
    if path.is_null() {
        return -1;
    }
    let s = unsafe { CStr::from_ptr(path) };
    let Ok(text) = s.to_str() else {
        return -1;
    };
    set_mobile_config_dir(std::path::PathBuf::from(text));
    0
}

#[no_mangle]
pub extern "C" fn pirate_mobile_apply_bundle(json: *const c_char) -> i32 {
    if json.is_null() {
        return -1;
    }
    let s = unsafe { CStr::from_ptr(json) };
    let Ok(text) = s.to_str() else {
        return -1;
    };
    let settings = vpn_client::settings::default_settings_path();
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string());
    let Ok(rt) = rt else {
        tunnel::set_last_error("tokio runtime init failed".into());
        return -1;
    };
    match rt.block_on(vpn_client::auth_vpn::apply_bundle(text, &settings)) {
        Ok(_) => 0,
        Err(e) => {
            tunnel::set_last_error(e);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn pirate_mobile_build_singbox_config(
    board_id: *const c_char,
    out: *mut c_char,
    out_len: usize,
) -> i32 {
    let board = if board_id.is_null() {
        ""
    } else {
        unsafe { CStr::from_ptr(board_id) }
            .to_str()
            .unwrap_or("")
    };
    match tunnel::build_singbox_config_json(board) {
        Ok(json) => copy_string_out(&json, out, out_len),
        Err(e) => {
            tunnel::set_last_error(e);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn pirate_mobile_start_tunnel(board_id: *const c_char, tun_fd: i32) -> i32 {
    let board = if board_id.is_null() {
        ""
    } else {
        unsafe { CStr::from_ptr(board_id) }
            .to_str()
            .unwrap_or("")
    };
    match tunnel::start_tunnel(board, tun_fd) {
        Ok(()) => 0,
        Err(e) => {
            tunnel::set_last_error(e);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn pirate_mobile_stop_tunnel() -> i32 {
    match tunnel::stop_tunnel() {
        Ok(()) => 0,
        Err(e) => {
            tunnel::set_last_error(e);
            -1
        }
    }
}

#[no_mangle]
pub extern "C" fn pirate_mobile_tunnel_running() -> i32 {
    if tunnel::tunnel_status().running {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn pirate_mobile_status_json(out: *mut c_char, out_len: usize) -> i32 {
    let status: MobileTunnelStatus = tunnel::tunnel_status();
    let json = serde_json::to_string(&status).unwrap_or_else(|_| "{}".into());
    copy_string_out(&json, out, out_len)
}

#[no_mangle]
pub extern "C" fn pirate_mobile_last_error(out: *mut c_char, out_len: usize) -> i32 {
    let msg = tunnel::last_error().unwrap_or_default();
    copy_string_out(&msg, out, out_len)
}

#[no_mangle]
pub extern "C" fn pirate_mobile_free_string(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    unsafe {
        let _ = CString::from_raw(ptr);
    }
}
