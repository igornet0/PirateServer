//! Paths and JSON for client identity and server connection (shared layout with desktop).

use deploy_auth::endpoints_equivalent_for_signing;
use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub fn config_dir() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("PIRATE_CLIENT_CONFIG_DIR") {
        let t = v.trim();
        if !t.is_empty() {
            return Some(PathBuf::from(t));
        }
    }
    #[cfg(target_os = "ios")]
    {
        if let Ok(v) = std::env::var("PIRATE_IOS_APP_GROUP_CONTAINER") {
            let t = v.trim();
            if !t.is_empty() {
                return Some(PathBuf::from(t).join("pirate-client"));
            }
        }
    }
    #[cfg(target_os = "android")]
    {
        if let Ok(v) = std::env::var("PIRATE_ANDROID_DATA_DIR") {
            let t = v.trim();
            if !t.is_empty() {
                return Some(PathBuf::from(t).join("pirate-client"));
            }
        }
    }
    dirs::config_dir().map(|d| d.join("pirate-client"))
}

/// `~/Library/Application Support/pirate-client` (macOS) or `~/.config/pirate-client` (Linux).
pub fn config_dir_for_home(home: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        return home
            .join("Library")
            .join("Application Support")
            .join("pirate-client");
    }
    #[cfg(not(target_os = "macos"))]
    {
        home.join(".config").join("pirate-client")
    }
}

fn is_root_euid() -> bool {
    #[cfg(unix)]
    {
        return unsafe { libc::geteuid() } == 0;
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn home_for_os_user(username: &str) -> Option<PathBuf> {
    let user = username.trim();
    if user.is_empty() || user == "root" {
        return None;
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("dscl")
            .args([".", "-read", &format!("/Users/{user}"), "NFSHomeDirectory"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Some(rest) = line.strip_prefix("NFSHomeDirectory: ") {
                let home = rest.trim();
                if !home.is_empty() {
                    return Some(PathBuf::from(home));
                }
            }
        }
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        return Some(PathBuf::from(format!("/home/{user}")));
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

fn root_like_home(home: &Path) -> bool {
    let s = home.to_string_lossy();
    s == "/var/root" || s == "/root"
}

/// When `sudo pirate-vpn board` runs without `-E HOME=…`, point HOME / config / sing-box at the invoking user.
pub fn prepare_sudo_board_env() {
    if !is_root_euid() {
        return;
    }
    if std::env::var("PIRATE_CLIENT_CONFIG_DIR")
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false)
        && std::env::var("PIRATE_SINGBOX_PATH")
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    {
        return;
    }

    let sudo_user = std::env::var("SUDO_USER")
        .ok()
        .filter(|s| !s.trim().is_empty() && s != "root");
    let Some(user_home) = sudo_user
        .as_deref()
        .and_then(home_for_os_user)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .map(PathBuf::from)
                .filter(|h| h.is_dir() && !root_like_home(h))
        })
    else {
        return;
    };

    if std::env::var("HOME")
        .ok()
        .map(|h| root_like_home(Path::new(&h)))
        .unwrap_or(true)
    {
        std::env::set_var("HOME", &user_home);
    }

    if std::env::var("PIRATE_CLIENT_CONFIG_DIR")
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        let cfg = config_dir_for_home(&user_home);
        std::env::set_var("PIRATE_CLIENT_CONFIG_DIR", &cfg);
    }

    if std::env::var("PIRATE_SINGBOX_PATH")
        .map(|s| s.trim().is_empty())
        .unwrap_or(true)
    {
        let sb = config_dir_for_home(&user_home).join("bin").join("sing-box");
        if sb.is_file() {
            std::env::set_var("PIRATE_SINGBOX_PATH", &sb);
        }
    }
}

/// Extra sing-box locations (user setup dir, system install paths).
pub fn singbox_install_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = config_dir() {
        out.push(dir.join("bin").join("sing-box"));
    }
    out.push(PathBuf::from("/usr/local/lib/pirate-vpn/sing-box"));
    out.push(PathBuf::from("/usr/local/libexec/pirate/sing-box"));
    out
}

pub fn identity_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("identity.json"))
}

pub fn connection_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("connection.json"))
}

pub fn settings_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("settings.json"))
}

/// Normalize gRPC URL for comparison and storage (trim, strip trailing `/`).
pub fn normalize_endpoint(s: &str) -> String {
    s.trim().trim_end_matches('/').to_string()
}

pub fn load_or_create_identity() -> Result<SigningKey, Box<dyn std::error::Error>> {
    let path = identity_path().ok_or("no config directory")?;
    deploy_auth::load_or_create_identity(&path).map_err(|e| e.into())
}

fn default_project_id() -> String {
    "default".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredConnection {
    pub url: String,
    pub server_pubkey_b64: String,
    #[serde(default)]
    pub paired: bool,
    /// `deploy.proto` `ConnectionKind` as i32 (0 unspecified, 1 proxy, 2 resource).
    #[serde(default)]
    pub connection_kind: i32,
    /// Active deploy project id (shared with Pirate Client GUI).
    #[serde(default = "default_project_id")]
    pub project_id: String,
}

pub fn load_connection() -> Option<StoredConnection> {
    let path = connection_path()?;
    let data = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

/// True when `connection.json` matches this endpoint and is paired (signed gRPC).
pub fn use_signed_requests(endpoint: &str) -> bool {
    let ep = normalize_endpoint(endpoint);
    load_connection()
        .map(|c| c.paired && endpoints_equivalent_for_signing(&normalize_endpoint(&c.url), &ep))
        .unwrap_or(false)
}

/// Extra context when [`use_signed_requests`] fails (wrong port, sudo, missing file).
pub fn explain_pairing_mismatch(want_endpoint: &str) {
    let want = normalize_endpoint(want_endpoint);
    if let Some(conn) = load_connection() {
        if conn.paired {
            let saved = normalize_endpoint(&conn.url);
            if !endpoints_equivalent_for_signing(&saved, &want) {
                eprintln!("note: connection.json is paired for `{saved}` but board expects `{want}`");
                eprintln!(
                    "hint: re-run `pirate-vpn auth '<bundle>'` (without sudo) so connection.json matches traffic_base"
                );
            }
        } else {
            eprintln!("note: connection.json exists but paired=false; run `pirate-vpn auth` first");
        }
        return;
    }
    if std::env::var("SUDO_USER")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .is_some()
    {
        eprintln!(
            "hint: you ran board with sudo — pairing is under the normal user's \
             ~/.config/pirate-client/connection.json, not /root/. Run without sudo."
        );
        return;
    }
    if let Some(path) = connection_path() {
        eprintln!("note: no connection.json at {}", path.display());
    }
}

pub fn save_connection(c: &StoredConnection) -> Result<(), Box<dyn std::error::Error>> {
    let dir = config_dir().ok_or("no config directory")?;
    std::fs::create_dir_all(&dir)?;
    let path = connection_path().ok_or("no config directory")?;
    std::fs::write(path, serde_json::to_string_pretty(c)?)?;
    Ok(())
}
