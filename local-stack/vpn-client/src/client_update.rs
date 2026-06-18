//! Remote OTA check against server-stack public manifest.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use url::Url;

use crate::auth_vpn::load_vpn_profiles;
use crate::config::load_connection;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateReleaseInfo {
    pub id: i64,
    pub version: String,
    #[serde(alias = "download_url")]
    pub download_url: String,
    pub sha256: String,
    #[serde(alias = "size_bytes")]
    pub size_bytes: i64,
    #[serde(alias = "artifact_kind")]
    pub artifact_kind: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    #[serde(alias = "update_required")]
    pub update_required: bool,
    #[serde(alias = "min_version")]
    pub min_version: String,
    #[serde(alias = "current_version")]
    pub current_version: String,
    #[serde(default)]
    pub release: Option<UpdateReleaseInfo>,
    #[serde(alias = "vpn_client_update_url")]
    pub vpn_client_update_url: String,
}

pub fn local_client_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn detect_platform_arch() -> (String, String) {
    let platform = match std::env::consts::OS {
        "macos" => "macos",
        "linux" => "linux",
        "windows" => "windows",
        "ios" => "ios",
        "android" => "android",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    (platform.to_string(), arch.to_string())
}

fn origin_from_url(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    let parsed = Url::parse(t).ok()?;
    let host = parsed.host_str()?;
    let mut out = format!("{}://{}", parsed.scheme(), host);
    if let Some(port) = parsed.port() {
        out.push(':');
        out.push_str(&port.to_string());
    }
    Some(out)
}

fn is_grpc_deploy_port(port: u16) -> bool {
    matches!(port, 50051 | 50052)
}

/// True when `origin` can host control-api OTA (`/api/v1/public/vpn-client/update`).
pub fn is_update_api_origin(origin: &str) -> bool {
    let parsed = match Url::parse(origin.trim()) {
        Ok(u) => u,
        Err(_) => return false,
    };
    let host = match parsed.host_str() {
        Some(h) => h,
        None => return false,
    };
    if host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1"
    {
        return false;
    }
    if let Some(port) = parsed.port() {
        if is_grpc_deploy_port(port) {
            return false;
        }
    }
    parsed.scheme() == "http" || parsed.scheme() == "https"
}

/// Origin suitable for OTA manifest fetch; skips gRPC deploy-server ports and loopback.
pub fn update_origin_from_url(raw: &str) -> Option<String> {
    let origin = origin_from_url(raw)?;
    is_update_api_origin(&origin).then_some(origin)
}

/// Public API origin from saved bootstrap URL or paired gRPC endpoint.
pub fn resolve_update_base() -> Option<String> {
    if let Ok(store) = load_vpn_profiles() {
        let id = store.active_id.as_deref().or_else(|| {
            store.profiles.first().map(|p| p.id.as_str())
        });
        if let Some(active) = id {
            if let Some(p) = store.profiles.iter().find(|p| p.id == active) {
                if let Some(o) = update_origin_from_url(&p.url) {
                    return Some(o);
                }
            }
        }
        for p in &store.profiles {
            if let Some(o) = update_origin_from_url(&p.url) {
                return Some(o);
            }
        }
    }
    if let Some(conn) = load_connection() {
        if let Some(o) = update_origin_from_url(&conn.url) {
            return Some(o);
        }
    }
    None
}

pub async fn check_update(update_base: &str) -> Result<UpdateCheck, String> {
    let base = update_base.trim().trim_end_matches('/');
    if base.is_empty() {
        return Err("empty update base URL".into());
    }
    let (platform, arch) = detect_platform_arch();
    let version = local_client_version();
    let url = format!(
        "{base}/api/v1/public/vpn-client/update?platform={platform}&arch={arch}&version={version}"
    );
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("update check request failed: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() {
        return Err(format!("update check HTTP {}: {text}", status.as_u16()));
    }
    if text.trim().is_empty() {
        return Err(format!(
            "update manifest empty from {url} — OTA lives on HTTPS :443 (control-api), not gRPC :50051; check connection.json / vpn-profiles.json"
        ));
    }
    serde_json::from_str(&text).map_err(|e| format!("parse update manifest: {e}"))
}

pub fn skip_vpn_update_check() -> bool {
    std::env::var("PIRATE_SKIP_VPN_UPDATE_CHECK")
        .ok()
        .is_some_and(|v| {
            let t = v.trim();
            !t.is_empty() && t != "0" && !t.eq_ignore_ascii_case("false")
        })
}

/// OTA gate for `auth`: hard-fail only when manifest says update required; network errors warn and continue.
pub async fn check_update_for_auth(update_base: &str) -> Result<(), String> {
    if skip_vpn_update_check() {
        eprintln!("pirate-vpn auth: update check skipped (PIRATE_SKIP_VPN_UPDATE_CHECK)");
        return Ok(());
    }
    match check_update(update_base).await {
        Ok(check) if check.update_required => Err(update_required_message(&check)),
        Ok(_) => Ok(()),
        Err(e) => {
            eprintln!("pirate-vpn auth: update check unavailable ({e}); continuing");
            Ok(())
        }
    }
}

pub async fn check_update_resolved() -> Result<UpdateCheck, String> {
    let base = resolve_update_base().ok_or_else(|| {
        "no server URL configured — import a VPN bundle first".to_string()
    })?;
    check_update(&base).await
}

pub fn update_required_message(check: &UpdateCheck) -> String {
    if let Some(ref rel) = check.release {
        format!(
            "PirateVPN update required: installed {} < minimum {} — install {}",
            check.current_version, check.min_version, rel.version
        )
    } else {
        format!(
            "PirateVPN update required: installed {} < minimum {}",
            check.current_version, check.min_version
        )
    }
}

pub async fn download_release(
    release: &UpdateReleaseInfo,
    dest: &Path,
    mut on_progress: impl FnMut(u64, u64),
) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3600))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .get(&release.download_url)
        .send()
        .await
        .map_err(|e| format!("download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("download HTTP {}", resp.status().as_u16()));
    }
    let total = release.size_bytes.max(0) as u64;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut received: u64 = 0;
    let mut stream = resp.bytes_stream();
    use futures_util::StreamExt;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("download stream: {e}"))?;
        hasher.update(&chunk);
        received = received.saturating_add(chunk.len() as u64);
        std::io::Write::write_all(&mut file, &chunk).map_err(|e| e.to_string())?;
        on_progress(received, total);
    }
    let actual = format!("{:x}", hasher.finalize());
    if actual != release.sha256.trim().to_lowercase() {
        let _ = std::fs::remove_file(dest);
        return Err("downloaded artifact sha256 mismatch".into());
    }
    Ok(())
}

pub fn update_download_path(release: &UpdateReleaseInfo) -> Result<PathBuf, String> {
    let dir = crate::config::config_dir().ok_or("no config directory")?;
    let sub = dir.join("updates");
    std::fs::create_dir_all(&sub).map_err(|e| e.to_string())?;
    let ext = match release.artifact_kind.as_str() {
        "dmg" => "dmg",
        "zip" => "zip",
        _ => "tgz",
    };
    Ok(sub.join(format!(
        "pirate-vpn-ui-{}-{}.{}",
        release.version, detect_platform_arch().0, ext
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_from_bootstrap_url() {
        let o = origin_from_url("https://shop.example.com/abc123").unwrap();
        assert_eq!(o, "https://shop.example.com");
    }

    #[test]
    fn update_origin_skips_grpc_ports() {
        assert!(update_origin_from_url("https://shop.example.com/abc").is_some());
        assert_eq!(
            update_origin_from_url("https://shop.example.com/abc").as_deref(),
            Some("https://shop.example.com")
        );
        assert!(update_origin_from_url("https://shop.example.com:50051").is_none());
        assert!(update_origin_from_url("https://shop.example.com:50052").is_none());
        assert!(update_origin_from_url("http://127.0.0.1:8080").is_none());
    }

    #[test]
    fn is_update_api_origin_rejects_grpc_and_loopback() {
        assert!(is_update_api_origin("https://shop.example.com"));
        assert!(is_update_api_origin("https://shop.example.com:443"));
        assert!(!is_update_api_origin("https://shop.example.com:50051"));
        assert!(!is_update_api_origin("https://127.0.0.1:50051"));
        assert!(!is_update_api_origin("http://localhost"));
    }

    #[test]
    fn detect_platform_arch_values() {
        let (p, a) = detect_platform_arch();
        assert!(!p.is_empty());
        assert!(!a.is_empty());
    }

    #[test]
    fn parse_update_manifest_snake_case() {
        let raw = r#"{
            "update_required": false,
            "min_version": "0.2.0",
            "current_version": "0.2.0",
            "release": null,
            "vpn_client_update_url": "https://shop.example.com/api/v1/public/vpn-client/update"
        }"#;
        let check: UpdateCheck = serde_json::from_str(raw).unwrap();
        assert!(!check.update_required);
        assert_eq!(check.min_version, "0.2.0");
    }

    #[test]
    fn parse_update_manifest_camel_case() {
        let raw = r#"{
            "updateRequired": true,
            "minVersion": "0.3.0",
            "currentVersion": "0.2.0",
            "release": {
                "id": 1,
                "version": "0.3.0",
                "downloadUrl": "https://shop.example.com/dl",
                "sha256": "abc",
                "sizeBytes": 100,
                "artifactKind": "dmg"
            },
            "vpnClientUpdateUrl": "https://shop.example.com/api/v1/public/vpn-client/update"
        }"#;
        let check: UpdateCheck = serde_json::from_str(raw).unwrap();
        assert!(check.update_required);
        assert_eq!(check.release.as_ref().unwrap().download_url, "https://shop.example.com/dl");
    }
}
