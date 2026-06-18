//! gRPC connection helpers (shared `~/.config/pirate-client/connection.json`).

use deploy_auth::pubkey_b64_url;
use ed25519_dalek::SigningKey;
use vpn_client::config::{load_connection, load_or_create_identity, use_signed_requests};

pub fn load_signing_key_for_endpoint(endpoint: &str) -> Result<Option<SigningKey>, String> {
    if !use_signed_requests(endpoint) {
        return Ok(None);
    }
    load_or_create_identity().map(Some).map_err(|e| e.to_string())
}

pub fn load_endpoint() -> Option<String> {
    load_connection().and_then(|c| {
        let u = c.url.trim();
        if u.is_empty() {
            None
        } else {
            Some(u.to_string())
        }
    })
}

pub fn load_project_id() -> String {
    load_connection()
        .map(|c| {
            let p = c.project_id.trim();
            if p.is_empty() {
                "default".to_string()
            } else {
                deploy_core::normalize_project_id(p)
            }
        })
        .unwrap_or_else(|| "default".to_string())
}

/// Load or create Ed25519 identity and return URL-safe public key.
pub fn show_identity_pubkey() -> Result<String, String> {
    let sk = load_or_create_identity().map_err(|e| e.to_string())?;
    Ok(pubkey_b64_url(&sk))
}
