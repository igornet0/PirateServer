//! macOS system DNS backup/restore for sing-box TUN mode.

#[cfg(target_os = "macos")]
use crate::config::config_dir;
#[cfg(target_os = "macos")]
use serde::{Deserialize, Serialize};
#[cfg(target_os = "macos")]
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::process::Command;

#[cfg(target_os = "macos")]
const DNS_BACKUP_FILE: &str = "dns-backup.json";

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsBackup {
    pub service: String,
    pub previous: Vec<String>,
}

#[cfg(target_os = "macos")]
pub fn dns_backup_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join(DNS_BACKUP_FILE))
}

#[cfg(target_os = "macos")]
fn run_capture(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(target_os = "macos")]
fn default_interface() -> Option<String> {
    let text = run_capture("route", &["-n", "get", "default"])?;
    for line in text.lines() {
        let line = line.trim();
        if let Some(iface) = line.strip_prefix("interface:") {
            return Some(iface.trim().to_string());
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn service_for_interface(iface: &str) -> Option<String> {
    let text = run_capture("networksetup", &["-listallhardwareports"])?;
    let mut current_service: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("Hardware Port:") {
            current_service = Some(name.trim().to_string());
        } else if let Some(dev) = line.strip_prefix("Device:") {
            if dev.trim() == iface {
                return current_service;
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn primary_network_service() -> Option<String> {
    if let Some(iface) = default_interface() {
        if let Some(svc) = service_for_interface(&iface) {
            return Some(svc);
        }
    }
    for candidate in ["Wi-Fi", "Ethernet", "USB 10/100/1000 LAN"] {
        let args = ["-getdnsservers", candidate];
        if Command::new("networksetup")
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
        {
            return Some(candidate.to_string());
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn read_dns_servers(service: &str) -> Vec<String> {
    let Some(text) = run_capture("networksetup", &["-getdnsservers", service]) else {
        return Vec::new();
    };
    if text.contains("There aren't any DNS Servers") {
        return Vec::new();
    }
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(target_os = "macos")]
pub fn restore_dns_servers(service: &str, previous: &[String]) {
    if previous.is_empty() {
        let _ = Command::new("networksetup")
            .args(["-setdnsservers", service, "Empty"])
            .status();
        return;
    }
    let mut args = vec!["-setdnsservers", service];
    for s in previous {
        args.push(s.as_str());
    }
    let _ = Command::new("networksetup").args(args).status();
}

#[cfg(target_os = "macos")]
pub fn persist_dns_backup(service: &str, previous: &[String]) -> Result<(), String> {
    let path = dns_backup_path().ok_or("no config directory")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let backup = DnsBackup {
        service: service.to_string(),
        previous: previous.to_vec(),
    };
    let json = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
    std::fs::write(&path, json).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn clear_dns_backup() {
    if let Some(path) = dns_backup_path() {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(target_os = "macos")]
pub fn load_dns_backup() -> Option<DnsBackup> {
    let path = dns_backup_path()?;
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Restore macOS DNS from `dns-backup.json` if present. Returns `true` when a backup was applied.
#[cfg(target_os = "macos")]
pub fn restore_system_dns() -> Result<bool, String> {
    let Some(backup) = load_dns_backup() else {
        return Ok(false);
    };
    restore_dns_servers(&backup.service, &backup.previous);
    clear_dns_backup();
    eprintln!(
        "pirate-vpn: restored macOS DNS for {} ({})",
        backup.service,
        if backup.previous.is_empty() {
            "DHCP".to_string()
        } else {
            backup.previous.join(", ")
        }
    );
    Ok(true)
}

#[cfg(not(target_os = "macos"))]
pub fn restore_system_dns() -> Result<bool, String> {
    Ok(false)
}

#[cfg(target_os = "macos")]
pub struct SystemDnsGuard {
    service: String,
    previous: Vec<String>,
    active: bool,
}

#[cfg(target_os = "macos")]
impl Drop for SystemDnsGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        restore_dns_servers(&self.service, &self.previous);
        clear_dns_backup();
    }
}

#[cfg(target_os = "macos")]
pub fn apply_tun_dns(dns_ip: &str) -> Result<SystemDnsGuard, String> {
    let service = primary_network_service()
        .ok_or("could not detect primary network service for DNS (networksetup)")?;
    let previous = read_dns_servers(&service);
    persist_dns_backup(&service, &previous)?;
    let status = Command::new("networksetup")
        .args(["-setdnsservers", &service, dns_ip])
        .status()
        .map_err(|e| format!("networksetup failed: {e}"))?;
    if !status.success() {
        clear_dns_backup();
        return Err(format!(
            "networksetup -setdnsservers {service} {dns_ip} failed"
        ));
    }
    eprintln!("pirate-vpn board sing-box: macOS DNS → {dns_ip} ({service})");
    Ok(SystemDnsGuard {
        service,
        previous,
        active: true,
    })
}
