//! Spawn sing-box TUN as a root subprocess when the UI process lacks privileges.

use crate::admin_session;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

static PRIVILEGED_PID: parking_lot::Mutex<Option<u32>> = parking_lot::Mutex::new(None);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TunnelStatusFile {
    pub running: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pid: Option<u32>,
    pub updated_at_ms: i64,
}

pub fn privileged_pid_path() -> Option<PathBuf> {
    vpn_client::config::config_dir().map(|d| d.join("privileged-tunnel.pid"))
}

pub fn tunnel_status_path() -> Option<PathBuf> {
    vpn_client::config::config_dir().map(|d| d.join("privileged-tunnel.status.json"))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn write_tunnel_status(running: bool, last_error: Option<String>) {
    let Some(path) = tunnel_status_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let status = TunnelStatusFile {
        running,
        last_error,
        pid: Some(std::process::id()),
        updated_at_ms: now_ms(),
    };
    if let Ok(json) = serde_json::to_string_pretty(&status) {
        let _ = std::fs::write(path, json);
    }
}

pub fn read_tunnel_status() -> Option<TunnelStatusFile> {
    let path = tunnel_status_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn clear_tunnel_status() {
    if let Some(path) = tunnel_status_path() {
        let _ = std::fs::remove_file(path);
    }
}

pub fn tunnel_log_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
            std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\Public".into())
        });
        return PathBuf::from(base).join("pirate-vpn").join("tunnel.log");
    }
    #[cfg(not(target_os = "windows"))]
    {
        let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
        PathBuf::from(home).join("Library/Logs/pirate-vpn-tunnel.log")
    }
}

pub fn tunnel_log_tail(max_lines: usize) -> String {
    let path = tunnel_log_path();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return String::new();
    };
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= max_lines {
        return text.trim().to_string();
    }
    lines[lines.len() - max_lines..].join("\n")
}

/// Append a line to the tunnel log (works when stderr is not connected, e.g. osascript + nohup).
pub fn append_tunnel_log_line(line: &str) {
    let paths = [
        tunnel_log_path(),
        vpn_client::config::config_dir()
            .map(|d| d.join("tunnel.log"))
            .unwrap_or_else(|| std::path::PathBuf::from("/tmp/pirate-vpn-tunnel.log")),
    ];
    use std::io::Write;
    for path in paths {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(f, "{line}");
            return;
        }
    }
}

fn write_pid_file(pid: u32) -> Result<(), String> {
    let path = privileged_pid_path().ok_or("no config directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    match std::fs::write(&path, pid.to_string()) {
        Ok(()) => Ok(()),
        Err(e) => {
            if read_pid_file() == Some(pid) {
                return Ok(());
            }
            Err(format!(
                "write pid file {}: {e}. If root-owned, run: sudo chown -R \"$USER\" \"{}\"",
                path.display(),
                path.parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ))
        }
    }
}

fn read_pid_file() -> Option<u32> {
    let path = privileged_pid_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    text.trim().parse().ok()
}

fn clear_pid_file() {
    if let Some(path) = privileged_pid_path() {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(unix)]
pub fn running_as_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

#[cfg(target_os = "windows")]
pub fn running_as_root() -> bool {
    Command::new("net")
        .arg("session")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

#[cfg(not(any(unix, target_os = "windows")))]
pub fn running_as_root() -> bool {
    false
}

pub fn needs_privileged_tunnel() -> bool {
    #[cfg(any(target_os = "ios", target_os = "android"))]
    {
        return false;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        (cfg!(unix) || cfg!(target_os = "windows")) && !running_as_root()
    }
}

pub fn register_self_pid() -> Result<(), String> {
    let pid = std::process::id();
    *PRIVILEGED_PID.lock() = Some(pid);
    write_pid_file(pid)
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        if libc::kill(pid as i32, 0) == 0 {
            return true;
        }
        // EPERM: process exists but we cannot signal it (e.g. root worker from user UI).
        std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

#[cfg(target_os = "windows")]
fn process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .map(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout).contains(&pid.to_string())
        })
        .unwrap_or(false)
}

#[cfg(not(any(unix, target_os = "windows")))]
fn process_alive(_pid: u32) -> bool {
    false
}

const BOARD_HTTP_PORT: u16 = 3129;

#[cfg(unix)]
fn listener_pids_on_port(port: u16) -> Vec<u32> {
    Command::new("lsof")
        .args(["-ti", &format!("tcp:{port}"), "-sTCP:LISTEN"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| l.trim().parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(not(unix))]
fn listener_pids_on_port(_port: u16) -> Vec<u32> {
    vec![]
}

#[cfg(unix)]
fn process_command_line(pid: u32) -> Option<String> {
    let out = Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "command="])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let cmd = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if cmd.is_empty() {
        None
    } else {
        Some(cmd)
    }
}

#[cfg(not(unix))]
fn process_command_line(_pid: u32) -> Option<String> {
    None
}

/// True when the process looks like our tunnel worker, sing-box TUN, or bundled board proxy.
fn is_our_tunnel_process(pid: u32) -> bool {
    let Some(cmd) = process_command_line(pid) else {
        return false;
    };
    cmd.contains("pirate-vpn-tunnel-worker")
        || cmd.contains("pirate-vpn-ui --tunnel-worker")
        || cmd.contains("sing-box run")
        || cmd.contains("singbox-run.json")
}

#[cfg(unix)]
fn our_board_listening() -> bool {
    listener_pids_on_port(BOARD_HTTP_PORT)
        .into_iter()
        .any(is_our_tunnel_process)
}

#[cfg(not(unix))]
fn our_board_listening() -> bool {
    false
}

#[cfg(unix)]
pub fn board_proxy_listening() -> bool {
    our_board_listening()
}

#[cfg(not(unix))]
pub fn board_proxy_listening() -> bool {
    false
}

pub fn privileged_worker_pid_alive() -> bool {
    if let Some(pid) = *PRIVILEGED_PID.lock() {
        if process_alive(pid) {
            return true;
        }
    }
    if let Some(pid) = read_pid_file() {
        if process_alive(pid) {
            *PRIVILEGED_PID.lock() = Some(pid);
            return true;
        }
        clear_pid_file();
    }
    find_tunnel_worker_pid().is_some_and(process_alive)
}

/// Stale listeners or status files left after a crash (no live worker PID).
pub fn stale_tunnel_artifacts_present() -> bool {
    if privileged_worker_pid_alive() {
        return false;
    }
    our_board_listening() || read_tunnel_status().is_some_and(|s| s.running)
}

/// Tear down orphaned board/sing-box listeners when the worker PID is gone.
pub fn cleanup_stale_tunnel() -> Result<(), String> {
    if privileged_worker_pid_alive() {
        return Ok(());
    }
    if !board_proxy_listening() && read_tunnel_status().is_none_or(|s| !s.running) {
        clear_tunnel_status();
        return Ok(());
    }
    *PRIVILEGED_PID.lock() = None;
    if running_as_root() {
        run_tunnel_teardown_shell()?;
        clear_pid_file();
        clear_tunnel_status();
        Ok(())
    } else {
        stop_privileged_tunnel()
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run_tunnel_teardown_shell() -> Result<(), String> {
    let script = build_tunnel_teardown_script();
    let out = Command::new("/bin/bash")
        .arg("-c")
        .arg(&script)
        .output()
        .map_err(|e| format!("tunnel teardown: {e}"))?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if detail.is_empty() {
            return Err("tunnel teardown failed".into());
        }
        return Err(format!("tunnel teardown failed: {detail}"));
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn run_tunnel_teardown_shell() -> Result<(), String> {
    Err("tunnel teardown not supported on this platform".into())
}

pub fn privileged_child_running() -> bool {
    if privileged_worker_pid_alive() {
        return true;
    }
    #[cfg(unix)]
    {
        if our_board_listening() {
            return true;
        }
    }
    false
}

fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

fn privileged_script_path(name: &str) -> Result<PathBuf, String> {
    let base = std::env::temp_dir().join("pirate-vpn-privileged");
    std::fs::create_dir_all(&base).map_err(|e| e.to_string())?;
    Ok(base.join(name))
}

fn write_privileged_script(name: &str, content: &str) -> Result<PathBuf, String> {
    let path = privileged_script_path(name)?;
    let parent_hint = path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    // Drop stale root-owned script from a previous broken privileged run.
    let _ = std::fs::remove_file(&path);
    std::fs::write(&path, content).map_err(|e| {
        format!(
            "write {}: {e}. If files are root-owned, run: sudo chown -R \"$USER\" \"{parent_hint}\"",
            path.display()
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&path).map_err(|e| e.to_string())?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).map_err(|e| e.to_string())?;
    }
    Ok(path)
}

fn resolve_worker_singbox() -> Result<String, String> {
    if let Ok(p) = std::env::var("PIRATE_SINGBOX_PATH") {
        if !p.trim().is_empty() {
            return Ok(p);
        }
    }
    crate::vpn_setup::resolved_singbox_path()
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|_| {
            crate::vpn_setup::find_bundled_singbox()
                .map(|p| p.to_string_lossy().into_owned())
                .ok_or_else(|| "sing-box binary not found for privileged tunnel".into())
        })
}

fn tunnel_worker_filename() -> &'static str {
    if cfg!(target_os = "windows") {
        "pirate-vpn-tunnel-worker.exe"
    } else {
        "pirate-vpn-tunnel-worker"
    }
}

/// CLI worker binary (not the Tauri GUI) — root can exec this on macOS.
fn resolve_tunnel_worker_exe() -> Result<PathBuf, String> {
    let name = tunnel_worker_filename();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let candidates = [
                parent.join(name),
                parent.join("bundled/cli").join(name),
                parent.join("../Resources/bundled/cli").join(name),
            ];
            for c in candidates {
                if c.is_file() {
                    return Ok(c);
                }
            }
            if let Some(contents) = parent.parent() {
                let p = contents
                    .join("Resources")
                    .join("bundled/cli")
                    .join(name);
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
    }
    Err(format!(
        "{name} not found in app bundle — rebuild PirateVPN from the latest DMG"
    ))
}

fn owner_for_home(home: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(o) = Command::new("stat").args(["-f", "%Su", home]).output() {
            if o.status.success() {
                let name = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !name.is_empty() {
                    return name;
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(o) = Command::new("stat").args(["-c", "%U", home]).output() {
            if o.status.success() {
                let name = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if !name.is_empty() {
                    return name;
                }
            }
        }
    }
    std::env::var("USER").unwrap_or_else(|_| "root".into())
}

fn build_worker_launch_script(board_id: &str) -> Result<String, String> {
    let home = std::env::var("HOME").map_err(|e| e.to_string())?;
    let owner = owner_for_home(&home);
    let config_dir = vpn_client::config::config_dir().ok_or("no config directory")?;
    let config_dir = config_dir.to_string_lossy().into_owned();
    let singbox = resolve_worker_singbox()?;
    let exe = resolve_tunnel_worker_exe()?;
    let log = tunnel_log_path().to_string_lossy().into_owned();
    let pid_file = privileged_pid_path()
        .ok_or("no config directory")?
        .to_string_lossy()
        .into_owned();
    Ok(format!(
        "#!/bin/bash\n\
         set -u\n\
         export HOME={home}\n\
         export PIRATE_CLIENT_CONFIG_DIR={cfg}\n\
         export PIRATE_SINGBOX_PATH={sb}\n\
         PID_FILE={pid}\n\
         LOG={log}\n\
         EXE={exe}\n\
         BOARD={bid}\n\
         OWNER={owner}\n\
         echo \"pirate-vpn privileged launch uid=$(id -u) exe=$EXE\" >> \"$LOG\"\n\
         touch \"$LOG\"\n\
         chown \"$OWNER\" \"$LOG\" 2>/dev/null || true\n\
         rm -f \"$PID_FILE\"\n\
         RUNTIME_DIR=/tmp/pirate-vpn-privileged\n\
         RUNTIME=\"$RUNTIME_DIR/pirate-vpn-tunnel-worker\"\n\
         mkdir -p \"$RUNTIME_DIR\"\n\
         cp -f \"$EXE\" \"$RUNTIME\"\n\
         chmod 755 \"$RUNTIME\"\n\
         xattr -cr \"$RUNTIME\" 2>/dev/null || true\n\
         echo \"pirate-vpn privileged launch runtime=$RUNTIME\" >> \"$LOG\"\n\
         if command -v setsid >/dev/null 2>&1; then\n\
           setsid \"$RUNTIME\" --tunnel-worker --board-id \"$BOARD\" </dev/null >>\"$LOG\" 2>&1 &\n\
         else\n\
           \"$RUNTIME\" --tunnel-worker --board-id \"$BOARD\" </dev/null >>\"$LOG\" 2>&1 &\n\
         fi\n\
         WPID=$!\n\
         disown \"$WPID\" 2>/dev/null || true\n\
         sleep 1\n\
         if ! kill -0 \"$WPID\" 2>/dev/null; then\n\
           echo \"pirate-vpn privileged launch: worker $WPID exited immediately\" >> \"$LOG\"\n\
           ERR=$(grep -E 'tunnel worker failed:|FAILED:|tunnel error:' \"$LOG\" 2>/dev/null | tail -1)\n\
           if [ -n \"$ERR\" ]; then\n\
             echo \"$ERR\" >&2\n\
           else\n\
             echo \"tunnel worker exited immediately (see $LOG)\" >&2\n\
           fi\n\
           exit 1\n\
         fi\n\
         echo \"$WPID\" > \"$PID_FILE\"\n\
         chown \"$OWNER\" \"$PID_FILE\" 2>/dev/null || true\n\
         echo \"$WPID\"\n",
        home = sh_single_quote(&home),
        cfg = sh_single_quote(&config_dir),
        sb = sh_single_quote(&singbox),
        exe = sh_single_quote(&exe.to_string_lossy()),
        bid = sh_single_quote(board_id),
        log = sh_single_quote(&log),
        pid = sh_single_quote(&pid_file),
        owner = sh_single_quote(&owner),
    ))
}

/// Kill tunnel worker, sing-box, and internal board listeners left from a previous session.
fn build_tunnel_teardown_script() -> String {
    let pid_file = privileged_pid_path()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut script = String::from("#!/bin/bash\n");
    #[cfg(target_os = "macos")]
    {
        if let Some(backup) = vpn_client::system_dns::dns_backup_path() {
            let bp = sh_single_quote(&backup.to_string_lossy());
            script.push_str(&format!(
                "DNS_BACKUP={bp}\n\
                 if [ -f \"$DNS_BACKUP\" ]; then\n\
                   python3 - \"$DNS_BACKUP\" <<'PY'\n\
import json, subprocess, sys\n\
with open(sys.argv[1]) as f:\n\
    d = json.load(f)\n\
svc = d['service']\n\
prev = d.get('previous') or []\n\
if not prev:\n\
    subprocess.run(['networksetup', '-setdnsservers', svc, 'Empty'], check=False)\n\
else:\n\
    subprocess.run(['networksetup', '-setdnsservers', svc, *prev], check=False)\n\
PY\n\
                   rm -f \"$DNS_BACKUP\"\n\
                 fi\n\
                 \n",
            ));
        }
    }
    script.push_str(
        "# [x] patterns avoid pkill matching this shell's own argv.\n\
         terminate_pattern() {\n\
           local pat=\"$1\"\n\
           for pid in $(pgrep -f \"$pat\" 2>/dev/null); do\n\
             kill -TERM \"$pid\" 2>/dev/null || true\n\
           done\n\
         }\n\
         kill_pattern() {\n\
           local pat=\"$1\"\n\
           for pid in $(pgrep -f \"$pat\" 2>/dev/null); do\n\
             kill -9 \"$pid\" 2>/dev/null || true\n\
           done\n\
         }\n\
         terminate_pattern '[/]pirate-vpn-tunnel-worker --board-id'\n\
         terminate_pattern '[/]tmp/pirate-vpn-privileged/pirate-vpn-tunnel-worker'\n\
         terminate_pattern '[/]pirate-vpn-ui --tunnel-worker'\n\
         terminate_pattern '[/]PirateVPN.app/Contents/MacOS/pirate-vpn-ui --tunnel-worker'\n\
         terminate_pattern '[/]PirateVPN.app/Contents/Resources/bundled/cli/pirate-vpn-tunnel-worker'\n\
         pkill -TERM -f '[s]ing-box run.*singbox-run.json' 2>/dev/null || true\n\
         for port in 3129 5353; do\n\
           for pid in $(lsof -ti tcp:$port -sTCP:LISTEN 2>/dev/null); do\n\
             kill -TERM \"$pid\" 2>/dev/null || true\n\
           done\n\
         done\n\
         sleep 2\n\
         kill_pattern '[/]pirate-vpn-tunnel-worker --board-id'\n\
         kill_pattern '[/]tmp/pirate-vpn-privileged/pirate-vpn-tunnel-worker'\n\
         kill_pattern '[/]pirate-vpn-ui --tunnel-worker'\n\
         kill_pattern '[/]PirateVPN.app/Contents/MacOS/pirate-vpn-ui --tunnel-worker'\n\
         kill_pattern '[/]PirateVPN.app/Contents/Resources/bundled/cli/pirate-vpn-tunnel-worker'\n\
         pkill -f '[s]ing-box run.*singbox-run.json' 2>/dev/null || true\n\
         for port in 3129 5353; do\n\
           for pid in $(lsof -ti tcp:$port -sTCP:LISTEN 2>/dev/null); do\n\
             kill -9 \"$pid\" 2>/dev/null || true\n\
           done\n\
         done\n",
    );
    if !pid_file.is_empty() {
        script.push_str(&format!(
            "if [ -f {pf} ]; then\n\
               WPID=$(cat {pf} 2>/dev/null)\n\
               if [ -n \"$WPID\" ]; then\n\
                 pkill -TERM -P \"$WPID\" 2>/dev/null || true\n\
                 kill -TERM \"$WPID\" 2>/dev/null || true\n\
                 sleep 2\n\
                 pkill -P \"$WPID\" 2>/dev/null || true\n\
                 kill \"$WPID\" 2>/dev/null || true\n\
                 kill -9 \"$WPID\" 2>/dev/null || true\n\
               fi\n\
               rm -f {pf}\n\
             fi\n",
            pf = sh_single_quote(&pid_file),
        ));
    }
    script
}

fn find_tunnel_worker_pid() -> Option<u32> {
    for pattern in [
        "[/]tmp/pirate-vpn-privileged/pirate-vpn-tunnel-worker",
        "[/]PirateVPN.app/Contents/Resources/bundled/cli/pirate-vpn-tunnel-worker",
        "[/]pirate-vpn-tunnel-worker --board-id",
        "[/]PirateVPN.app/Contents/MacOS/pirate-vpn-ui --tunnel-worker",
        "[/]pirate-vpn-ui --tunnel-worker",
    ] {
        let out = Command::new("pgrep")
            .args(["-f", pattern])
            .output()
            .ok()?;
        if !out.status.success() {
            continue;
        }
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            if let Ok(pid) = line.trim().parse::<u32>() {
                if process_alive(pid) {
                    return Some(pid);
                }
            }
        }
    }
    None
}

fn parse_worker_pid_from_launch_output(out: &str) -> Option<u32> {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .and_then(|l| l.parse().ok())
        .filter(|&pid| pid > 0 && process_alive(pid))
}

fn wait_for_worker_pid(timeout: Duration) -> Option<u32> {
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if let Some(pid) = read_pid_file() {
            if process_alive(pid) {
                return Some(pid);
            }
        }
        if our_board_listening() {
            if let Some(pid) = find_tunnel_worker_pid() {
                let _ = write_pid_file(pid);
                return Some(pid);
            }
        }
        if let Some(pid) = find_tunnel_worker_pid() {
            let _ = write_pid_file(pid);
            if process_alive(pid) {
                return Some(pid);
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    read_pid_file()
        .filter(|&pid| process_alive(pid))
        .or_else(find_tunnel_worker_pid)
}

fn ensure_tunnel_log_writable() {
    let path = tunnel_log_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path);
    if let Ok(meta) = std::fs::metadata(&path) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if meta.uid() == 0 {
                // Previous privileged run left a root-owned log; launch script chowns it too.
                let _ = append_tunnel_log_line(
                    "(log was root-owned — launch script will chown before worker start)",
                );
            }
        }
    }
}

fn strip_script_header(script: &str) -> String {
    let lines: Vec<&str> = script.lines().collect();
    let mut start = 0usize;
    if lines.first().is_some_and(|l| l.starts_with("#!")) {
        start = 1;
    }
    if lines.get(start).is_some_and(|l| l.trim() == "set -u") {
        start += 1;
    }
    lines[start..].join("\n")
}

fn build_privileged_connect_script(board_id: &str) -> Result<String, String> {
    let teardown = strip_script_header(&build_tunnel_teardown_script());
    let launch = strip_script_header(&build_worker_launch_script(board_id)?);
    Ok(format!("#!/bin/bash\nset -u\n{teardown}\n{launch}\n"))
}

fn launch_privileged_worker(board_id: &str) -> Result<u32, String> {
    ensure_tunnel_log_writable();
    clear_pid_file();
    clear_tunnel_status();

    let connect_body = build_privileged_connect_script(board_id)?;
    let connect_script = write_privileged_script("privileged-connect.sh", &connect_body)?;
    let out = admin_session::run_privileged_script(&connect_script)?;
    if let Some(pid) = parse_worker_pid_from_launch_output(&out) {
        let _ = write_pid_file(pid);
    }
    if let Some(pid) = wait_for_worker_pid(Duration::from_secs(20)) {
        *PRIVILEGED_PID.lock() = Some(pid);
        write_pid_file(pid)?;
        return Ok(pid);
    }
    let tail = tunnel_log_tail(20);
    let detail = if tail.is_empty() {
        "no log output".into()
    } else {
        tail
    };
    Err(format!(
        "privileged tunnel did not start (timeout waiting for worker). Last log lines:\n{detail}"
    ))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn spawn_privileged_tunnel(board_id: &str) -> Result<u32, String> {
    launch_privileged_worker(board_id)
}

#[cfg(target_os = "windows")]
fn windows_tunnel_log_path() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| {
        std::env::var("USERPROFILE").unwrap_or_else(|_| "C:\\Users\\Public".into())
    });
    PathBuf::from(base).join("pirate-vpn").join("tunnel.log")
}

#[cfg(target_os = "windows")]
fn ps_single_quote(s: &str) -> String {
    s.replace('\'', "''")
}

#[cfg(target_os = "windows")]
pub fn spawn_privileged_tunnel(board_id: &str) -> Result<u32, String> {
    let singbox = resolve_worker_singbox()?;
    let exe = resolve_tunnel_worker_exe()?;
    let log = windows_tunnel_log_path();
    if let Some(parent) = log.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    clear_pid_file();
    clear_tunnel_status();
    let ps = format!(
        "$exe = '{}'; $sb = '{}'; $bid = '{}'; $log = '{}'; \
         $env:PIRATE_SINGBOX_PATH = $sb; \
         New-Item -ItemType Directory -Force -Path (Split-Path $log) | Out-Null; \
         Start-Process -FilePath $exe -ArgumentList @('--board-id',$bid) \
         -Verb RunAs -WindowStyle Hidden",
        ps_single_quote(&exe.to_string_lossy()),
        ps_single_quote(&singbox),
        ps_single_quote(board_id),
        ps_single_quote(&log.to_string_lossy()),
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("UAC launch failed: {e}"))?;
    if !out.status.success() {
        let detail = String::from_utf8_lossy(&out.stderr);
        if detail.to_lowercase().contains("canceled") || detail.contains("1223") {
            return Err("administrator privileges required (UAC cancelled)".into());
        }
        return Err(format!("privileged tunnel launch failed: {detail}"));
    }
    for _ in 0..24 {
        if let Some(pid) = read_pid_file() {
            if process_alive(pid) {
                *PRIVILEGED_PID.lock() = Some(pid);
                return Ok(pid);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    Err("privileged tunnel did not start (UAC denied or timeout)".into())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub fn spawn_privileged_tunnel(_board_id: &str) -> Result<u32, String> {
    Err("privileged TUN is not supported on this platform".into())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn stop_privileged_tunnel() -> Result<(), String> {
    *PRIVILEGED_PID.lock() = None;
    #[cfg(target_os = "macos")]
    {
        let _ = vpn_client::system_dns::restore_system_dns();
    }
    let teardown_script = write_privileged_script("privileged-teardown.sh", &build_tunnel_teardown_script())?;
    admin_session::run_privileged_script(&teardown_script)?;
    clear_pid_file();
    clear_tunnel_status();
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn stop_privileged_tunnel() -> Result<(), String> {
    let pid = PRIVILEGED_PID.lock().take().or_else(read_pid_file);
    let Some(pid) = pid else {
        clear_pid_file();
        return Ok(());
    };
    if process_alive(pid) {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/F"])
            .status();
    }
    clear_pid_file();
    clear_tunnel_status();
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub fn stop_privileged_tunnel() -> Result<(), String> {
    clear_tunnel_status();
    Ok(())
}
