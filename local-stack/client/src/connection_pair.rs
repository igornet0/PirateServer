//! gRPC pairing from install JSON (`pirate auth` bundle fields).

use crate::config::{
    load_connection, load_or_create_identity, normalize_endpoint, save_connection, StoredConnection,
};
use deploy_auth::{
    now_unix_ms, pair_request_canonical, pubkey_b64_url, verify_pair_response, ConnectionBundle,
};
use deploy_proto::deploy::PairRequest;
use deploy_proto::DeployServiceClient;
use ed25519_dalek::SigningKey;
use rand_core::{OsRng, RngCore};
use tonic::Request;

fn auth_value_to_install_json(auth: &serde_json::Value) -> Result<String, String> {
    if auth.is_string() {
        let s = auth.as_str().unwrap_or("").trim();
        if s.is_empty() {
            return Err("auth bundle string is empty".into());
        }
        return Ok(s.to_string());
    }
    if auth.is_object() {
        return serde_json::to_string(auth).map_err(|e| e.to_string());
    }
    Err("auth must be a JSON object or string".into())
}

/// Pair with deploy-server using install JSON (`token`, `url`, `pairing`).
pub async fn pair_from_install_json(raw: &str) -> Result<(), String> {
    let b = ConnectionBundle::parse(raw).map_err(|e| e.to_string())?;
    if !b.url.starts_with("http://") && !b.url.starts_with("https://") {
        return Err("auth.url must start with http:// or https://".into());
    }
    let pairing = b
        .pairing_code
        .clone()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "auth bundle must include pairing code from server".to_string())?;

    let sk = load_or_create_identity().map_err(|e| e.to_string())?;
    pair_with_bundle(&sk, &b, &pairing).await
}

pub async fn pair_from_auth_value(auth: &serde_json::Value) -> Result<(), String> {
    let raw = auth_value_to_install_json(auth)?;
    pair_from_install_json(&raw).await
}

async fn pair_with_bundle(
    sk: &SigningKey,
    b: &ConnectionBundle,
    pairing: &str,
) -> Result<(), String> {
    let client_pub = pubkey_b64_url(sk);
    let ts_ms = now_unix_ms();
    let nonce = format!("{:016x}", OsRng.next_u64());
    let msg = pair_request_canonical(&client_pub, &b.server_pubkey_b64, ts_ms, &nonce, pairing);
    let client_sig = deploy_auth::sign_bytes(sk, &msg);

    let url = normalize_endpoint(&b.url);
    let mut client = DeployServiceClient::connect(url.clone())
        .await
        .map_err(|e| e.to_string())?;
    let resp = client
        .pair(Request::new(PairRequest {
            client_public_key_b64: client_pub.clone(),
            timestamp_ms: ts_ms,
            nonce: nonce.clone(),
            pairing_code: pairing.to_string(),
            client_signature_b64: client_sig,
        }))
        .await
        .map_err(|e| e.to_string())?
        .into_inner();

    verify_pair_response(
        &b.server_pubkey_b64,
        &client_pub,
        ts_ms,
        &nonce,
        &resp.server_signature_b64,
    )
    .map_err(|e| format!("server identity check failed: {e}"))?;

    save_connection(&StoredConnection {
        url: url.clone(),
        server_pubkey_b64: b.server_pubkey_b64.clone(),
        paired: true,
        connection_kind: 0,
        project_id: load_connection()
            .map(|c| c.project_id)
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| "default".to_string()),
    })
    .map_err(|e| e.to_string())?;
    eprintln!("gRPC pairing OK (saved connection.json)");
    Ok(())
}
