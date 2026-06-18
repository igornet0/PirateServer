//! Signed gRPC metadata for VPN client RPCs (includes PirateVPN version).

use deploy_auth::{attach_auth_metadata, insert_vpn_client_version_metadata};
use ed25519_dalek::SigningKey;

use crate::client_update::local_client_version;

pub fn attach_vpn_auth_metadata<T>(
    request: &mut tonic::Request<T>,
    sk: &SigningKey,
    method: &str,
    project_id: &str,
    secondary: &str,
) -> Result<(), deploy_auth::AuthError> {
    attach_auth_metadata(request, sk, method, project_id, secondary)?;
    insert_vpn_client_version_metadata(request, local_client_version())?;
    Ok(())
}
