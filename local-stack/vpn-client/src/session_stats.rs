//! gRPC `GetStats` for server-side active time / traffic counters.

use crate::grpc_auth::attach_vpn_auth_metadata;
use crate::grpc_transport::connect_deploy_service;
use deploy_proto::deploy::GetStatsRequest;
use ed25519_dalek::SigningKey;
use tonic::Request;

/// Fetch persisted `active_ms` for a proxy session (or pubkey aggregate when `session_id` is empty).
pub async fn fetch_session_active_ms(
    endpoint: &str,
    sk: &SigningKey,
    project_id: &str,
    session_id: Option<&str>,
) -> Result<u64, String> {
    let mut client = connect_deploy_service(endpoint).await?;
    let sid = session_id.unwrap_or("").trim().to_string();
    let mut req = Request::new(GetStatsRequest {
        project_id: project_id.to_string(),
        session_id: sid,
    });
    attach_vpn_auth_metadata(&mut req, sk, "GetStats", project_id, "")
        .map_err(|e| e.to_string())?;
    let resp = client
        .get_stats(req)
        .await
        .map_err(|e| format!("GetStats failed: {e}"))?
        .into_inner();
    Ok(resp.active_ms)
}
