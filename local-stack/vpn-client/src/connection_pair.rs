//! gRPC pairing from install JSON (`pirate-vpn auth` bundle fields).

use crate::config::{
    load_connection, load_or_create_identity, normalize_endpoint, save_connection, StoredConnection,
};
use deploy_auth::{
    now_unix_ms, pair_request_canonical, pubkey_b64_url, verify_pair_response, ConnectionBundle,
};
use deploy_proto::deploy::PairRequest;
use ed25519_dalek::SigningKey;
use rand_core::{OsRng, RngCore};
use tonic::Request;

use crate::grpc_transport::{
    connect_deploy_service, direct_tls_grpc_url, is_catalog_grpc_ingress_error,
};

fn hint_pairing_http_ui_error(err: &str) {
    if is_catalog_grpc_ingress_error(err) {
        eprintln!(
            "hint: gRPC Pair did not reach deploy-server — catalog path on :443 may be broken \
             (nginx grpc_pass); retry uses :50051 if available, or fix nginx catalog→grpc and \
             ensure deploy-server listens on 127.0.0.1:50052"
        );
    }
}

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
    let save_url = normalize_endpoint(&b.url);
    match execute_pair(sk, b, pairing, &save_url).await {
        Ok(()) => {}
        Err(e) if save_url.contains("/catalog/") && is_catalog_grpc_ingress_error(&e) => {
            let Some(fallback) = direct_tls_grpc_url(&save_url) else {
                return Err(e);
            };
            eprintln!("pirate-vpn auth: catalog gRPC on :443 failed; retry via {fallback}");
            execute_pair(sk, b, pairing, &fallback).await?;
        }
        Err(e) => return Err(e),
    }

    save_connection(&StoredConnection {
        url: save_url,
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

async fn execute_pair(
    sk: &SigningKey,
    b: &ConnectionBundle,
    pairing: &str,
    connect_url: &str,
) -> Result<(), String> {
    let client_pub = pubkey_b64_url(sk);
    let ts_ms = now_unix_ms();
    let nonce = format!("{:016x}", OsRng.next_u64());
    let msg = pair_request_canonical(&client_pub, &b.server_pubkey_b64, ts_ms, &nonce, pairing);
    let client_sig = deploy_auth::sign_bytes(sk, &msg);

    let mut client = connect_deploy_service(connect_url)
        .await
        .map_err(|e| {
            hint_pairing_http_ui_error(&e);
            e
        })?;
    let resp = client
        .pair(Request::new(PairRequest {
            client_public_key_b64: client_pub.clone(),
            timestamp_ms: ts_ms,
            nonce: nonce.clone(),
            pairing_code: pairing.to_string(),
            client_signature_b64: client_sig,
        }))
        .await
        .map_err(|e| {
            let msg = e.to_string();
            hint_pairing_http_ui_error(&msg);
            msg
        })?
        .into_inner();

    verify_pair_response(
        &b.server_pubkey_b64,
        &client_pub,
        ts_ms,
        &nonce,
        &resp.server_signature_b64,
    )
    .map_err(|e| format!("server identity check failed: {e}"))?;

    Ok(())
}

fn read_bundle_text(bundle: Option<&str>) -> Result<String, String> {
    let Some(s) = bundle else {
        return Err("paste install JSON or pass as argument".into());
    };
    let t = s.trim();
    if t.starts_with('{') {
        return Ok(t.to_string());
    }
    let path = std::path::Path::new(t);
    if path.exists() {
        return std::fs::read_to_string(path).map_err(|e| e.to_string());
    }
    Ok(s.to_string())
}

/// CLI `pirate-vpn pair`: install JSON from arg, file path, or stdin.
pub async fn pair_from_bundle_arg(bundle: Option<&str>) -> Result<(), String> {
    let raw = if let Some(s) = bundle {
        read_bundle_text(Some(s))?
    } else {
        use std::io::Read;
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|e| e.to_string())?;
        if buf.trim().is_empty() {
            return Err("paste install JSON or pass as argument".into());
        }
        buf
    };
    pair_from_install_json(raw.trim()).await
}
