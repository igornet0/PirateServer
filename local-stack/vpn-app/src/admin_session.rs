//! In-memory admin password cache for privileged tunnel start/stop.

use parking_lot::Mutex;
use std::path::Path;
use std::process::Command;
#[cfg(unix)]
use std::io::Write;
#[cfg(unix)]
use std::process::Stdio;

static ADMIN_PASSWORD: Mutex<Option<String>> = Mutex::new(None);

pub fn admin_uses_native_prompt() -> bool {
    false
}

pub fn set_admin_password(password: String) {
    let t = password.trim();
    if t.is_empty() {
        *ADMIN_PASSWORD.lock() = None;
    } else {
        *ADMIN_PASSWORD.lock() = Some(t.to_string());
    }
}

pub fn has_admin_password() -> bool {
    ADMIN_PASSWORD.lock().is_some()
}

pub fn clear_admin_password() {
    *ADMIN_PASSWORD.lock() = None;
}

/// macOS/Linux: validate with `sudo -S true` and cache password for the app session.
pub fn validate_admin_password(password: &str) -> Result<(), String> {
    let pw = password.trim();
    if pw.is_empty() {
        return Err("empty password".into());
    }
    let out = run_sudo_shell("true", pw)?;
    if out.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(if detail.is_empty() {
        "incorrect administrator password".into()
    } else {
        detail
    })
}

#[cfg(unix)]
fn run_sudo_shell(shell: &str, password: &str) -> Result<std::process::Output, String> {
    let mut child = Command::new("/usr/bin/sudo")
        .args(["-S", "-p", "", "/bin/bash", "-c", shell])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("sudo failed: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(password.as_bytes());
        let _ = stdin.write_all(b"\n");
    }
    child.wait_with_output().map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn run_sudo_shell(_shell: &str, _password: &str) -> Result<std::process::Output, String> {
    Err("sudo not supported on this platform".into())
}

#[cfg(unix)]
fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

#[cfg(target_os = "linux")]
fn run_pkexec(shell: &str) -> Result<String, String> {
    let out = Command::new("pkexec")
        .args(["/bin/bash", "-c", shell])
        .output()
        .map_err(|e| format!("pkexec failed: {e}"))?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr);
        return Err(format!("pkexec failed: {detail}"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn sudo_failure_detail(out: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !stderr.is_empty() {
        return stderr;
    }
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn is_incorrect_sudo_password(detail: &str) -> bool {
    let lower = detail.to_lowercase();
    lower.contains("incorrect password")
        || lower.contains("sorry")
        || lower.contains("try again")
}

/// Run a bash script as root (`script` must be readable by the admin user).
#[cfg(unix)]
pub fn run_privileged_script(script: &Path) -> Result<String, String> {
    let path = script.to_string_lossy();
    run_privileged_shell(&format!("/bin/bash {}", sh_single_quote(&path)))
}

#[cfg(not(unix))]
pub fn run_privileged_script(_script: &Path) -> Result<String, String> {
    Err("privileged script not supported on this platform".into())
}

/// Run a shell command as root. Uses cached password when set.
pub fn run_privileged_shell(shell: &str) -> Result<String, String> {
    #[cfg(unix)]
    {
        if let Some(password) = ADMIN_PASSWORD.lock().clone() {
            match run_sudo_shell(shell, &password) {
                Ok(out) if out.status.success() => {
                    return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
                }
                Ok(out) => {
                    let detail = sudo_failure_detail(&out);
                    if is_incorrect_sudo_password(&detail) {
                        clear_admin_password();
                    }
                    return Err(if detail.is_empty() {
                        "sudo command failed".into()
                    } else {
                        detail
                    });
                }
                Err(e) => {
                    clear_admin_password();
                    return Err(e);
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            return run_pkexec(shell);
        }
        #[cfg(target_os = "macos")]
        {
            return Err(
                "administrator password required — enter it when connecting (once per app session)"
                    .into(),
            );
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = shell;
            return Err("privileged shell not supported on this platform".into());
        }
    }
    #[cfg(not(unix))]
    {
        let _ = shell;
        Err("privileged shell not supported on this platform".into())
    }
}
