//! Fetch deploy-server `${ARCH}` / `${OS}` defaults for project build & pack.

use deploy_core::host_platform::{
    host_cmd_vars_from_stack_manifest_json, manifest_needs_server_host_vars, merge_cmd_vars,
};
use deploy_core::pirate_project::PirateManifest;
use deploy_core::resolve_cmd_template_with_defaults;
use deploy_auth::attach_auth_metadata;
use deploy_proto::deploy::{ServerStackInfo, StatusRequest};
use deploy_proto::DeployServiceClient;
use ed25519_dalek::SigningKey;
use tonic::Request;
use std::collections::BTreeMap;
use std::path::Path;

/// gRPC `GetServerStackInfo` → `{ ARCH, OS }` map for command templates.
pub async fn fetch_server_host_cmd_vars(
    endpoint: &str,
    signing_key: Option<&SigningKey>,
) -> Result<BTreeMap<String, String>, String> {
    let info = crate::fetch_server_stack_info(endpoint, signing_key)
        .await
        .map_err(|e| format!("GetServerStackInfo: {e}"))?;
    host_cmd_vars_from_server_stack_info(&info)
        .ok_or_else(|| {
            "deploy-server manifest_json missing os/arch (update server-stack)".to_string()
        })
}

pub fn host_cmd_vars_from_server_stack_info(info: &ServerStackInfo) -> Option<BTreeMap<String, String>> {
    host_cmd_vars_from_stack_manifest_json(info.manifest_json.as_deref())
}

/// Resolve output path list with `${…}` substitution.
pub fn resolve_output_path_list(
    single: &str,
    list: &[String],
    cmd_vars: Option<&BTreeMap<String, String>>,
    defaults: Option<&BTreeMap<String, String>>,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let op = single.trim();
    if !op.is_empty() {
        let resolved = resolve_cmd_template_with_defaults(op, cmd_vars, defaults)?;
        if !resolved.is_empty() {
            out.push(resolved);
        }
    }
    for rel in list {
        let t = rel.trim();
        if t.is_empty() {
            continue;
        }
        let resolved = resolve_cmd_template_with_defaults(t, cmd_vars, defaults)?;
        if !resolved.is_empty() && !out.iter().any(|x| x == &resolved) {
            out.push(resolved);
        }
    }
    Ok(out)
}

/// Resolve `[build].output_path(s)` with the same `${…}` rules as commands.
pub fn resolve_release_output_paths(
    m: &PirateManifest,
    cmd_vars: Option<&BTreeMap<String, String>>,
    defaults: Option<&BTreeMap<String, String>>,
) -> Result<Vec<String>, String> {
    resolve_output_path_list(
        &m.build.output_path,
        &m.build.output_paths,
        cmd_vars,
        defaults,
    )
}

/// Resolve pack paths for deploy (`[update]` when incremental, else `[build]`).
pub fn resolve_release_output_paths_for_deploy(
    m: &PirateManifest,
    incremental: bool,
    cmd_vars: Option<&BTreeMap<String, String>>,
    defaults: Option<&BTreeMap<String, String>>,
) -> Result<Vec<String>, String> {
    if incremental {
        let u = resolve_output_path_list(
            &m.update.output_path,
            &m.update.output_paths,
            cmd_vars,
            defaults,
        )?;
        if !u.is_empty() {
            return Ok(u);
        }
    }
    resolve_release_output_paths(m, cmd_vars, defaults)
}

/// True when the server already has an active app release (not `stack@…` idle label).
pub fn server_has_app_release(current_version: &str) -> bool {
    let cv = current_version.trim();
    !cv.is_empty() && !cv.starts_with("stack@")
}

/// When manifest uses `${ARCH}` / `${OS}`, fetch server defaults and merge with user vars.
pub async fn resolve_deploy_cmd_vars_async(
    project_root: &Path,
    user_vars: Option<&BTreeMap<String, String>>,
    endpoint: &str,
    signing_key: Option<&SigningKey>,
) -> Result<BTreeMap<String, String>, String> {
    let manifest_path = project_root.join("pirate.toml");
    let m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    if !manifest_needs_server_host_vars(&m) {
        return Ok(user_vars.cloned().unwrap_or_default());
    }
    let server = fetch_server_host_cmd_vars(endpoint, signing_key).await?;
    Ok(merge_cmd_vars(Some(&server), user_vars))
}

/// Blocking helper for desktop pipeline (Tokio runtime already available).
pub async fn resolve_deploy_cmd_vars_for_pack(
    project_root: &Path,
    user_vars: Option<&BTreeMap<String, String>>,
    endpoint: Option<&str>,
    signing_key: Option<&SigningKey>,
    pack_full: bool,
    server_has_release: bool,
) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    let manifest_path = project_root.join("pirate.toml");
    let m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    m.validate_update()
        .map_err(|e| format!("pirate.toml [update]: {e}"))?;
    let merged = if manifest_needs_server_host_vars(&m) {
        let endpoint = endpoint.ok_or_else(|| {
            "project uses ${ARCH}, ${OS}, or ${LINUX_ARCH}; connect to a deploy-server first".to_string()
        })?;
        let server = fetch_server_host_cmd_vars(endpoint, signing_key).await?;
        merge_cmd_vars(Some(&server), user_vars)
    } else {
        user_vars.cloned().unwrap_or_default()
    };
    let incremental = !pack_full && server_has_release;
    let outputs =
        resolve_release_output_paths_for_deploy(&m, incremental, Some(&merged), None)?;
    Ok((merged, outputs))
}

/// Query deploy-server `GetStatus` to detect an existing app release (for incremental pack).
pub async fn fetch_server_has_app_release(
    endpoint: &str,
    project_id: &str,
    signing_key: Option<&SigningKey>,
) -> Result<bool, String> {
    let mut client = DeployServiceClient::connect(endpoint.to_string())
        .await
        .map_err(|e| format!("connect: {e}"))?;
    let mut req = Request::new(StatusRequest {
        project_id: project_id.to_string(),
    });
    if let Some(sk) = signing_key {
        attach_auth_metadata(&mut req, sk, "GetStatus", project_id, "")
            .map_err(|e| format!("auth metadata: {e}"))?;
    }
    let r = client
        .get_status(req)
        .await
        .map_err(|e| format!("GetStatus: {e}"))?
        .into_inner();
    Ok(server_has_app_release(&r.current_version))
}
