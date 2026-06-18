//! Apply downloaded PirateVPN update artifact and relaunch.

use std::path::{Path, PathBuf};
use std::process::Command;

use vpn_client::client_update::{download_release, UpdateReleaseInfo};

pub async fn apply_update<F>(release: &UpdateReleaseInfo, mut on_progress: F) -> Result<(), String>
where
    F: FnMut(u64, u64),
{
    let artifact = vpn_client::client_update::update_download_path(release)?;
    download_release(release, &artifact, |r, t| on_progress(r, t)).await?;
    dispatch_apply(&artifact, &release.artifact_kind)?;
    Ok(())
}

fn dispatch_apply(artifact: &Path, kind: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        return apply_macos(artifact, kind);
    }
    #[cfg(target_os = "windows")]
    {
        return apply_windows(artifact, kind);
    }
    #[cfg(target_os = "linux")]
    {
        return apply_linux(artifact, kind);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (artifact, kind);
        Err("unsupported platform for auto-update".into())
    }
}

#[cfg(target_os = "macos")]
fn apply_macos(artifact: &Path, kind: &str) -> Result<(), String> {
    let script = bundled_updater_script("macos-apply.sh")?;
    let app_target = current_app_bundle()?;
    let pid = std::process::id();
    let status = Command::new("bash")
        .arg(&script)
        .arg(artifact)
        .arg(&app_target)
        .arg(kind)
        .arg(pid.to_string())
        .status()
        .map_err(|e| format!("spawn macOS updater: {e}"))?;
    if !status.success() {
        return Err(format!("macOS updater exited with {status}"));
    }
    std::process::exit(0);
}

#[cfg(target_os = "windows")]
fn apply_windows(artifact: &Path, kind: &str) -> Result<(), String> {
    let script = bundled_updater_script("windows-apply.ps1")?;
    let pid = std::process::id();
    let status = Command::new("powershell")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
            script.to_string_lossy().as_ref(),
            &artifact.to_string_lossy(),
            kind,
            &pid.to_string(),
        ])
        .status()
        .map_err(|e| format!("spawn Windows updater: {e}"))?;
    if !status.success() {
        return Err(format!("Windows updater exited with {status:?}"));
    }
    std::process::exit(0);
}

#[cfg(target_os = "linux")]
fn apply_linux(artifact: &Path, kind: &str) -> Result<(), String> {
    let script = bundled_updater_script("linux-apply.sh")?;
    let pid = std::process::id();
    let status = Command::new("bash")
        .arg(&script)
        .arg(artifact)
        .arg(kind)
        .arg(pid.to_string())
        .status()
        .map_err(|e| format!("spawn Linux updater: {e}"))?;
    if !status.success() {
        return Err(format!("Linux updater exited with {status}"));
    }
    std::process::exit(0);
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn bundled_updater_script(name: &str) -> Result<PathBuf, String> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            #[cfg(target_os = "macos")]
            {
                if let Some(contents) = parent.parent() {
                    let p = contents.join(format!("Resources/updater/{name}"));
                    if p.is_file() {
                        return Ok(p);
                    }
                }
            }
            #[cfg(not(target_os = "macos"))]
            {
                let p = parent.join(format!("updater/{name}"));
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("resources/updater/{name}"));
    if dev.is_file() {
        return Ok(dev);
    }
    Err(format!("updater script {name} not found"))
}

#[cfg(target_os = "macos")]
fn current_app_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut p = exe.as_path();
    loop {
        if p.extension().and_then(|s| s.to_str()) == Some("app") {
            return Ok(p.to_path_buf());
        }
        p = p.parent().ok_or("could not locate .app bundle")?;
    }
}
