//! Server-side deploy validation via gRPC ValidateDeploy.

use crate::network_access::{DeployValidationReport, NginxDeployStateView};
use deploy_auth::attach_auth_metadata;
use deploy_core::pirate_project::PirateManifest;
use deploy_proto::deploy::ValidateDeployRequest;
use deploy_proto::DeployServiceClient;
use ed25519_dalek::SigningKey;
use std::path::Path;
use tonic::Request;

pub async fn validate_deploy_remote(
    project_root: &Path,
    endpoint: &str,
    signing_key: Option<&SigningKey>,
) -> Result<DeployValidationReport, String> {
    let manifest_path = project_root.join("pirate.toml");
    let m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let manifest_toml = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let project_id = m.project.deploy_target_project_id();
    let client_nginx_template_sha256 = if m.proxy.has_custom_nginx_template() {
        deploy_core::pirate_project::resolve_nginx_conf_join(project_root, &m)
            .ok()
            .and_then(|p| deploy_core::nginx_vhost_state::sha256_file(&p))
            .unwrap_or_default()
    } else {
        String::new()
    };

    let mut client = DeployServiceClient::connect(endpoint.to_string())
        .await
        .map_err(|e| format!("connect failed: {e}"))?;
    let mut req = Request::new(ValidateDeployRequest {
        project_id: project_id.clone(),
        manifest_toml,
        client_nginx_template_sha256,
    });
    if let Some(key) = signing_key {
        attach_auth_metadata(&mut req, key, "ValidateDeploy", &project_id, "")
            .map_err(|e| e.to_string())?;
    }
    let report = client
        .validate_deploy(req)
        .await
        .map_err(|e| format!("ValidateDeploy failed: {e}"))?
        .into_inner();

    Ok(DeployValidationReport {
        allow: report.allow,
        blockers: report.blockers,
        warnings: report.warnings,
        nginx_state: report.nginx_state.map(|s| NginxDeployStateView {
            server_template_sha256: s.server_template_sha256,
            applied_content_sha256: s.applied_content_sha256,
            applied_site_path: s.applied_site_path,
            last_applied_at_ms: s.last_applied_at_ms,
            needs_update: s.needs_update,
        }),
    })
}
