//! First-run VPN dependency setup (sing-box per OS).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

const SETUP_MARKER: &str = "vpn-ui-setup.json";
const SINGBOX_VERSION: &str = "1.13.13";

pub type SetupLogFn = Box<dyn Fn(&str, &str) + Send>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupCheck {
    pub needs_setup: bool,
    pub platform: String,
    pub singbox_ready: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SetupMarker {
    version: u32,
    platform: String,
    completed_at_ms: i64,
    singbox_path: String,
}

#[derive(Clone)]
pub struct SetupLogPayload {
    pub line: String,
    pub level: String,
}

pub fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else {
        "unknown"
    }
}

pub fn user_bin_dir() -> Result<PathBuf, String> {
    let dir = vpn_client::config::config_dir().ok_or("no config directory")?;
    Ok(dir.join("bin"))
}

pub fn singbox_filename() -> &'static str {
    if cfg!(target_os = "windows") {
        "sing-box.exe"
    } else {
        "sing-box"
    }
}

pub fn user_singbox_path() -> Result<PathBuf, String> {
    Ok(user_bin_dir()?.join(singbox_filename()))
}

fn setup_marker_path() -> Option<PathBuf> {
    vpn_client::config::config_dir().map(|d| d.join(SETUP_MARKER))
}

fn load_marker() -> Option<SetupMarker> {
    let path = setup_marker_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_marker(singbox_path: &Path) -> Result<(), String> {
    let marker = SetupMarker {
        version: 1,
        platform: platform_name().to_string(),
        completed_at_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
        singbox_path: singbox_path.to_string_lossy().into_owned(),
    };
    let path = setup_marker_path().ok_or("no config directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&marker).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

pub fn apply_singbox_env(path: &Path) {
    if path.is_file() {
        std::env::set_var("PIRATE_SINGBOX_PATH", path);
    }
}

pub fn find_bundled_singbox() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("PIRATE_SINGBOX_PATH") {
        let path = PathBuf::from(p.trim());
        if path.is_file() {
            return Some(path);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let candidates = [
                parent.join("bundled/cli").join(singbox_filename()),
                parent.join("../Resources/bundled/cli").join(singbox_filename()),
            ];
            for c in candidates {
                if c.is_file() {
                    return Some(c);
                }
            }
            if let Some(contents) = parent.parent() {
                let p = contents
                    .join("Resources")
                    .join("bundled/cli")
                    .join(singbox_filename());
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn resolved_singbox_path() -> Result<PathBuf, String> {
    let user = user_singbox_path()?;
    if user.is_file() {
        return Ok(user);
    }
    if let Some(b) = find_bundled_singbox() {
        return Ok(b);
    }
    Err("sing-box not found — run setup first".into())
}

fn detect_arch() -> Result<&'static str, String> {
    #[cfg(target_arch = "aarch64")]
    {
        return Ok("arm64");
    }
    #[cfg(target_arch = "x86_64")]
    {
        return Ok("amd64");
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        Err("unsupported CPU architecture".into())
    }
}

fn singbox_triple() -> Result<String, String> {
    let arch = detect_arch()?;
    Ok(match (platform_name(), arch) {
        ("macos", "arm64") => "darwin-arm64".to_string(),
        ("macos", "amd64") => "darwin-amd64".to_string(),
        ("linux", "arm64") => "linux-arm64".to_string(),
        ("linux", "amd64") => "linux-amd64".to_string(),
        ("windows", "arm64") => "windows-arm64".to_string(),
        ("windows", "amd64") => "windows-amd64".to_string(),
        (p, a) => return Err(format!("unsupported platform {p}/{a}")),
    })
}

fn download_url() -> Result<String, String> {
    let triple = singbox_triple()?;
    Ok(format!(
        "https://github.com/Sagernet/sing-box/releases/download/v{SINGBOX_VERSION}/sing-box-{SINGBOX_VERSION}-{triple}.tar.gz"
    ))
}

#[cfg(not(target_os = "windows"))]
fn download_url_archive() -> Result<(String, bool), String> {
    Ok((download_url()?, false))
}

#[cfg(target_os = "windows")]
fn download_url_archive() -> Result<(String, bool), String> {
    let triple = singbox_triple()?;
    Ok((
        format!(
            "https://github.com/Sagernet/sing-box/releases/download/v{SINGBOX_VERSION}/sing-box-{SINGBOX_VERSION}-{triple}.zip"
        ),
        true,
    ))
}

fn copy_executable(src: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::copy(src, dest).map_err(|e| format!("copy sing-box: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(dest).map_err(|e| e.to_string())?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(dest, perms).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn extract_singbox_from_tar_gz(archive: &Path, dest: &Path, log: &SetupLogFn) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("pirate-vpn-singbox-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let status = Command::new("tar")
        .args(["-xzf", &archive.to_string_lossy(), "-C", &tmp.to_string_lossy()])
        .status()
        .map_err(|e| format!("tar failed: {e}"))?;
    if !status.success() {
        return Err("failed to extract sing-box archive".into());
    }
    let mut found = None;
    for entry in std::fs::read_dir(&tmp).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let p = entry.path().join(singbox_filename());
        if p.is_file() {
            found = Some(p);
            break;
        }
    }
    let Some(src) = found else {
        return Err("sing-box binary not found in archive".into());
    };
    log(&format!("Installing sing-box to {}", dest.display()), "info");
    copy_executable(&src, dest)?;
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

#[cfg(target_os = "windows")]
fn extract_singbox_from_zip(archive: &Path, dest: &Path, log: &SetupLogFn) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("pirate-vpn-singbox-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let ps = format!(
        "Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
        archive.display(),
        tmp.display()
    );
    let status = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .status()
        .map_err(|e| format!("powershell extract failed: {e}"))?;
    if !status.success() {
        return Err("failed to extract sing-box zip".into());
    }
    let mut found = None;
    fn walk(dir: &Path, found: &mut Option<PathBuf>) -> Result<(), String> {
        for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let p = entry.path();
            if p.is_dir() {
                walk(&p, found)?;
            } else if p.file_name().and_then(|n| n.to_str()) == Some(singbox_filename()) {
                *found = Some(p);
                return Ok(());
            }
            if found.is_some() {
                return Ok(());
            }
        }
        Ok(())
    }
    walk(&tmp, &mut found)?;
    let Some(src) = found else {
        return Err("sing-box.exe not found in archive".into());
    };
    log(&format!("Installing sing-box to {}", dest.display()), "info");
    copy_executable(&src, dest)?;
    let _ = std::fs::remove_dir_all(&tmp);
    Ok(())
}

fn download_singbox(dest: &Path, log: &SetupLogFn) -> Result<(), String> {
    let (url, is_zip) = download_url_archive()?;
    log(&format!("Downloading sing-box from {url}"), "info");
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let bytes = client
        .get(&url)
        .send()
        .map_err(|e| format!("download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("download HTTP error: {e}"))?
        .bytes()
        .map_err(|e| e.to_string())?;
    let ext = if is_zip { "zip" } else { "tar.gz" };
    let archive = std::env::temp_dir().join(format!(
        "pirate-vpn-singbox-dl-{}.{}",
        std::process::id(),
        ext
    ));
    std::fs::write(&archive, &bytes).map_err(|e| e.to_string())?;
    log("Extracting sing-box…", "info");
    #[cfg(target_os = "windows")]
    extract_singbox_from_zip(&archive, dest, log)?;
    #[cfg(not(target_os = "windows"))]
    extract_singbox_from_tar_gz(&archive, dest, log)?;
    let _ = std::fs::remove_file(&archive);
    Ok(())
}

fn ensure_singbox(log: &SetupLogFn) -> Result<PathBuf, String> {
    let dest = user_singbox_path()?;
    if dest.is_file() {
        log(&format!("sing-box already installed: {}", dest.display()), "info");
        return Ok(dest);
    }
    if let Some(bundled) = find_bundled_singbox() {
        log(&format!("Copying bundled sing-box from {}", bundled.display()), "info");
        copy_executable(&bundled, &dest)?;
        return Ok(dest);
    }
    log("Bundled sing-box not found — downloading from GitHub", "warn");
    download_singbox(&dest, log)?;
    Ok(dest)
}

#[cfg(target_os = "linux")]
fn check_linux_tun(log: &SetupLogFn) {
    if Path::new("/dev/net/tun").exists() {
        log("TUN device /dev/net/tun is available", "info");
    } else {
        log(
            "TUN device not found — VPN may require kernel module 'tun' (modprobe tun)",
            "warn",
        );
    }
    if Command::new("which")
        .arg("pkexec")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        log("pkexec available for privileged tunnel", "info");
    } else {
        log("pkexec not found — install polkit for admin prompts", "warn");
    }
}

#[cfg(target_os = "macos")]
fn check_macos_deps(log: &SetupLogFn) {
    log("macOS: administrator password will be requested for TUN", "info");
    if vpn_client::config::identity_path()
        .map(|p| p.exists())
        .unwrap_or(false)
    {
        log("Client identity found", "info");
    } else {
        log("No identity yet — import a VPN bundle first", "warn");
    }
}

#[cfg(target_os = "windows")]
fn check_windows_deps(log: &SetupLogFn) {
    log("Windows: UAC prompt will appear for TUN mode", "info");
}

pub fn check_setup() -> SetupCheck {
    let platform = platform_name().to_string();
    let singbox_ready = user_singbox_path()
        .ok()
        .map(|p| p.is_file())
        .unwrap_or(false)
        || find_bundled_singbox().is_some();
    let marker_ok = load_marker()
        .map(|m| m.platform == platform && PathBuf::from(&m.singbox_path).is_file())
        .unwrap_or(false);
    SetupCheck {
        needs_setup: !marker_ok || !singbox_ready,
        platform,
        singbox_ready,
    }
}

pub fn run_setup(log_fn: SetupLogFn) -> Result<(), String> {
    let log = &log_fn;
    log(&format!("Starting VPN setup ({})", platform_name()), "info");

    #[cfg(target_os = "macos")]
    check_macos_deps(log);
    #[cfg(target_os = "linux")]
    check_linux_tun(log);
    #[cfg(target_os = "windows")]
    check_windows_deps(log);

    log("Checking sing-box…", "info");
    let path = ensure_singbox(log)?;
    apply_singbox_env(&path);
    save_marker(&path)?;
    log("VPN setup complete", "info");
    Ok(())
}
