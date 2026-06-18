//! VPN consumer provisioning: `pirate-vpn auth` compact admin bundle `{id, url, key, auth?}`.

use crate::bootstrap_apply::{
    apply_bootstrap_json, apply_client_settings_json, load_json_from_file_or_url,
};
use crate::config::{
    config_dir, load_connection, load_or_create_identity, settings_path, use_signed_requests,
};
use crate::connection_pair::pair_from_auth_value;
use deploy_auth::pubkey_b64_url;
use ed25519_dalek::SigningKey;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnProfile {
    pub id: String,
    pub url: String,
    pub board_label: String,
    pub configured_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VpnProfilesFile {
    #[serde(default)]
    pub profiles: Vec<VpnProfile>,
    #[serde(default)]
    pub active_id: Option<String>,
}

pub fn vpn_profiles_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("vpn-profiles.json"))
}

pub fn load_vpn_profiles() -> Result<VpnProfilesFile, String> {
    let Some(path) = vpn_profiles_path() else {
        return Ok(VpnProfilesFile {
            profiles: Vec::new(),
            active_id: None,
        });
    };
    if !path.exists() {
        return Ok(VpnProfilesFile {
            profiles: Vec::new(),
            active_id: None,
        });
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("read vpn-profiles: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("parse vpn-profiles: {e}"))
}

pub fn save_vpn_profiles(file: &VpnProfilesFile) -> Result<(), String> {
    let dir = config_dir().ok_or("no config directory")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = vpn_profiles_path().ok_or("no config directory")?;
    std::fs::write(
        &path,
        serde_json::to_string_pretty(file).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("write vpn-profiles: {e}"))?;
    Ok(())
}

/// Remove a saved VPN profile and its board entry from settings.
pub fn remove_vpn_profile(profile_id: &str, settings_path: &Path) -> Result<(), String> {
    let id = profile_id.trim();
    if id.is_empty() {
        return Err("empty profile id".into());
    }
    let mut store = load_vpn_profiles()?;
    let Some(pos) = store.profiles.iter().position(|p| p.id == id) else {
        return Err(format!("profile not found: {id}"));
    };
    let removed = store.profiles.remove(pos);
    let board_label = removed.board_label.clone();

    if store.active_id.as_deref() == Some(id) {
        store.active_id = store.profiles.first().map(|p| p.id.clone());
    }
    save_vpn_profiles(&store)?;

    if settings_path.exists() {
        let mut file = crate::settings::load_settings_from_path(settings_path)
            .map_err(|e| format!("load settings: {e}"))?;
        file.boards.remove(&board_label);
        if file.default_board == board_label {
            file.default_board = store
                .profiles
                .first()
                .map(|p| p.board_label.clone())
                .unwrap_or_default();
        }
        std::fs::write(
            settings_path,
            serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("write settings: {e}"))?;
    }

    Ok(())
}

pub fn run_init(sk: &SigningKey) -> Result<(), String> {
    let pk = pubkey_b64_url(sk);
    println!("{pk}");
    eprintln!(
        "Optional: send this public key to admin for pre-bound sessions (advanced)."
    );
    eprintln!("Admin-first flow: ask admin for a bundle, then run: pirate-vpn auth '{{\"id\",...}}'");
    Ok(())
}

fn parse_bundle(raw: &str) -> Result<serde_json::Value, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Err("empty bundle JSON".into());
    }
    if t.starts_with('@') {
        let path = Path::new(t.trim_start_matches('@'));
        let text = std::fs::read_to_string(path).map_err(|e| format!("read bundle file: {e}"))?;
        return serde_json::from_str(&text).map_err(|e| format!("parse bundle JSON: {e}"));
    }
    if Path::new(t).exists() {
        let text = std::fs::read_to_string(t).map_err(|e| format!("read bundle file: {e}"))?;
        return serde_json::from_str(&text).map_err(|e| format!("parse bundle JSON: {e}"));
    }
    serde_json::from_str(t).map_err(|e| format!("parse bundle JSON: {e}"))
}

fn bundle_fields(
    bundle: &serde_json::Value,
) -> Result<(String, String, String, Option<serde_json::Value>), String> {
    let typ = bundle.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if !typ.is_empty() && typ != "pirate-vpn-auth" {
        return Err(format!(
            "unsupported type {typ:?}: expected pirate-vpn-auth or omit type"
        ));
    }
    let id = bundle
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing id".to_string())?
        .to_string();
    let url = bundle
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing url".to_string())?
        .to_string();
    let key = bundle
        .get("key")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "missing key".to_string())?
        .to_string();
    let auth = bundle.get("auth").cloned();
    Ok((id, url, key, auth))
}

fn claim_api_url_from_bootstrap(bootstrap_url: &str) -> Result<String, String> {
    let parsed = url::Url::parse(bootstrap_url.trim()).map_err(|e| e.to_string())?;
    let scheme = parsed.scheme();
    let host = parsed
        .host_str()
        .ok_or_else(|| "bootstrap url has no host".to_string())?;
    let origin = if let Some(port) = parsed.port() {
        format!("{scheme}://{host}:{port}")
    } else {
        format!("{scheme}://{host}")
    };
    Ok(format!("{origin}/api/v1/public/proxy-sessions/claim"))
}

async fn claim_session_pubkey(
    bootstrap_url: &str,
    session_token: &str,
    client_pubkey_b64: &str,
) -> Result<(), String> {
    let claim_url = claim_api_url_from_bootstrap(bootstrap_url)?;
    let body = serde_json::json!({
        "session_token": session_token,
        "client_pubkey_b64": client_pubkey_b64,
    });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client
        .post(&claim_url)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("claim request failed: {e}"))?;
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if status.is_success() {
        eprintln!("session claimed for this device");
        return Ok(());
    }
    Err(format!("claim HTTP {}: {text}", status.as_u16()))
}

/// True when bundle auth.url is a site root (or other non-catalog path) on :443 stealth hosts.
fn auth_url_needs_catalog_fixup(auth: &serde_json::Value) -> bool {
    let url = auth
        .get("url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    !url.is_empty() && !url.contains("/catalog/")
}

/// Stealth pairing endpoint from public bootstrap JSON (`traffic_base` + catalog fields).
fn pairing_url_from_bootstrap(bootstrap: &serde_json::Value) -> Option<String> {
    let base = bootstrap
        .get("traffic_base")
        .or_else(|| bootstrap.get("grpc_url"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_end_matches('/'))
        .filter(|s| !s.is_empty())?;
    let slug = bootstrap
        .get("catalog_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    let item = bootstrap
        .get("catalog_item_base")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    Some(format!("{base}/catalog/{slug}/{item}"))
}

fn auth_with_pairing_url(auth: &serde_json::Value, pairing_url: &str) -> serde_json::Value {
    let mut out = auth.clone();
    if let Some(obj) = out.as_object_mut() {
        obj.insert(
            "url".into(),
            serde_json::Value::String(pairing_url.to_string()),
        );
    }
    out
}

async fn resolve_auth_for_pairing(
    bootstrap_url: &str,
    auth: &serde_json::Value,
) -> Result<(serde_json::Value, Option<serde_json::Value>), String> {
    if !auth_url_needs_catalog_fixup(auth) {
        return Ok((auth.clone(), None));
    }
    let bootstrap = load_json_from_file_or_url(None, Some(bootstrap_url)).await?;
    let pairing_url = pairing_url_from_bootstrap(&bootstrap).ok_or_else(|| {
        "bootstrap JSON missing traffic_base/catalog_name/catalog_item_base — recreate VPN session or set auth.url to /catalog/{slug}/{item}".to_string()
    })?;
    eprintln!("pirate-vpn auth: pairing via catalog URL {pairing_url}");
    Ok((auth_with_pairing_url(auth, &pairing_url), Some(bootstrap)))
}

pub async fn apply_bundle(
    bundle_raw: &str,
    settings_path: &Path,
) -> Result<VpnProfile, String> {
    let bundle = parse_bundle(bundle_raw)?;
    let (id, url, key, auth) = bundle_fields(&bundle)?;

    let update_base = crate::client_update::update_origin_from_url(&url)
        .or_else(crate::client_update::resolve_update_base);
    if let Some(base) = update_base {
        crate::client_update::check_update_for_auth(&base).await?;
    }

    let bootstrap_prefetch = if let Some(ref auth_val) = auth {
        let (auth_for_pair, prefetched) = resolve_auth_for_pairing(&url, auth_val).await?;
        pair_from_auth_value(&auth_for_pair).await?;
        prefetched
    } else {
        None
    };

    let sk = load_or_create_identity().map_err(|e| e.to_string())?;
    let client_pk = pubkey_b64_url(&sk);
    claim_session_pubkey(&url, &key, &client_pk).await?;

    let mut bootstrap = match bootstrap_prefetch {
        Some(b) => b,
        None => load_json_from_file_or_url(None, Some(&url)).await?,
    };
    let grpc_hint = bootstrap
        .get("grpc_url")
        .or_else(|| bootstrap.get("traffic_base"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(obj) = bootstrap.as_object_mut() {
        obj.insert("board_label".to_string(), serde_json::Value::String(id.clone()));
    }

    apply_bootstrap_json(&bootstrap, Some(&key), settings_path)?;

    if let Some(cs) = bundle
        .get("client_settings")
        .or_else(|| bootstrap.get("client_settings"))
    {
        apply_client_settings_json(settings_path, cs)?;
    }

    let mut store = load_vpn_profiles()?;
    store.profiles.retain(|p| p.id != id);
    let profile = VpnProfile {
        id: id.clone(),
        url: url.clone(),
        board_label: id.clone(),
        configured_at_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
    };
    store.profiles.push(profile.clone());
    let profile_id = id.clone();
    store.active_id = Some(id);
    save_vpn_profiles(&store)?;

    println!("vpn profile {profile_id} configured (board={profile_id}, url={url})");
    eprintln!("run: pirate-vpn board --url {url}");

    if let Some(conn) = load_connection() {
        let grpc = grpc_hint.as_deref().unwrap_or("");
        if conn.paired && !grpc.is_empty() && use_signed_requests(grpc) {
            eprintln!("ready for VPN (gRPC pairing OK).");
        } else if auth.is_none() && !conn.paired {
            eprintln!(
                "warning: bundle had no auth field and connection.json is not paired — add auth to bundle or run `pirate-vpn auth` once."
            );
        }
    } else if auth.is_none() {
        eprintln!(
            "warning: bundle had no auth field — run `pirate-vpn auth '<install-json>'` before `pirate-vpn board`."
        );
    }

    Ok(profile)
}

/// Resolve session token and board id when `pirate-vpn board --url` matches a saved VPN profile.
pub fn resolve_board_from_vpn_url(
    url: &str,
    session_token_cli: Option<&str>,
    board_cli: Option<&str>,
) -> (Option<String>, Option<String>) {
    if session_token_cli.is_some() && board_cli.is_some() {
        return (
            session_token_cli.map(|s| s.to_string()),
            board_cli.map(|s| s.to_string()),
        );
    }
    let Ok(store) = load_vpn_profiles() else {
        return (
            session_token_cli.map(|s| s.to_string()),
            board_cli.map(|s| s.to_string()),
        );
    };
    let u = url.trim().trim_end_matches('/');
    let profile = store
        .profiles
        .iter()
        .find(|p| p.url.trim().trim_end_matches('/') == u)
        .or_else(|| {
            store
                .active_id
                .as_ref()
                .and_then(|aid| store.profiles.iter().find(|p| &p.id == aid))
        });
    let Some(p) = profile else {
        return (
            session_token_cli.map(|s| s.to_string()),
            board_cli.map(|s| s.to_string()),
        );
    };
    let board = board_cli
        .map(|s| s.to_string())
        .or_else(|| Some(p.board_label.clone()));
    if session_token_cli.is_some() {
        return (session_token_cli.map(|s| s.to_string()), board);
    }
    let settings = settings_path()
        .and_then(|sp| crate::settings::load_settings_from_path(&sp).ok());
    let token = settings.and_then(|f| {
        f.boards
            .get(&p.board_label)
            .and_then(|b| b.session_token.clone())
    });
    (token, board)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_url_needs_catalog_fixup_detects_root_url() {
        let auth = serde_json::json!({ "url": "https://shop.example.com" });
        assert!(auth_url_needs_catalog_fixup(&auth));
    }

    #[test]
    fn auth_url_needs_catalog_fixup_skips_catalog_path() {
        let auth = serde_json::json!({
            "url": "https://shop.example.com/catalog/telegram/abc123"
        });
        assert!(!auth_url_needs_catalog_fixup(&auth));
    }

    #[test]
    fn pairing_url_from_bootstrap_builds_catalog_path() {
        let bootstrap = serde_json::json!({
            "traffic_base": "https://shop.example.com",
            "catalog_name": "discord",
            "catalog_item_base": "q900czrl7b"
        });
        assert_eq!(
            pairing_url_from_bootstrap(&bootstrap).as_deref(),
            Some("https://shop.example.com/catalog/discord/q900czrl7b")
        );
    }
}
