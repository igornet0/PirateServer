//! `pirate.toml` command placeholders for desktop UI.

use deploy_client::{
    fetch_server_host_cmd_vars, resolve_deploy_cmd_vars_async, run_build, run_test, StepResult,
};
use deploy_core::cmd_template::{merge_cmd_placeholders, CmdPlaceholder};
use deploy_core::pirate_project::PirateManifest;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::connection::{load_endpoint, load_signing_key_for_endpoint};
use crate::deploy::runtime;

pub fn project_cmd_placeholders(
    path: &Path,
    phases: &[&str],
) -> Result<Vec<CmdPlaceholder>, String> {
    let manifest_path = path.join("pirate.toml");
    let m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let mut cmds = Vec::<&str>::new();
    for phase in phases {
        let cmd = match *phase {
            "build" => m.build.cmd.as_str(),
            "test" => m.test.cmd.as_str(),
            "start" => m.start.cmd.as_str(),
            "stop" => m.stop.cmd.as_str(),
            "update" => m.update.cmd.as_str(),
            other => {
                return Err(format!(
                    "unknown cmd phase `{other}` (expected build|test|start|stop|update)"
                ));
            }
        };
        if !cmd.trim().is_empty() {
            cmds.push(cmd);
        }
    }
    Ok(merge_cmd_placeholders(&cmds))
}

pub fn cmd_vars_map_from_json(
    vars: Option<std::collections::HashMap<String, String>>,
) -> Option<BTreeMap<String, String>> {
    vars.map(|m| m.into_iter().collect())
}

/// `${ARCH}` / `${OS}` from connected deploy-server (for UI pre-fill).
pub fn server_host_cmd_defaults_json() -> Result<String, String> {
    let endpoint =
        load_endpoint().ok_or_else(|| "no saved connection; connect to deploy-server first".to_string())?;
    let sk = load_signing_key_for_endpoint(&endpoint)?;
    let rt = runtime()?;
    let vars = rt.block_on(fetch_server_host_cmd_vars(&endpoint, sk.as_ref()))?;
    serde_json::to_string(&vars).map_err(|e| e.to_string())
}

/// Merge user cmd vars with deploy-server `${ARCH}` / `${OS}` when manifest requires them.
pub fn resolve_deploy_cmd_vars_blocking(
    path: &Path,
    user: Option<BTreeMap<String, String>>,
) -> Result<BTreeMap<String, String>, String> {
    let manifest_path = path.join("pirate.toml");
    let m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    if !deploy_core::manifest_needs_server_host_vars(&m) {
        return Ok(user.unwrap_or_default());
    }
    let endpoint = load_endpoint().ok_or_else(|| {
        "project uses ${ARCH}, ${OS}, or ${LINUX_ARCH}; connect to deploy-server first".to_string()
    })?;
    let sk = load_signing_key_for_endpoint(&endpoint)?;
    let rt = runtime()?;
    rt.block_on(resolve_deploy_cmd_vars_async(
        path,
        user.as_ref(),
        &endpoint,
        sk.as_ref(),
    ))
}

pub fn run_project_build(
    path: PathBuf,
    cmd_vars: Option<BTreeMap<String, String>>,
) -> Result<StepResult, String> {
    let merged = resolve_deploy_cmd_vars_blocking(path.as_path(), cmd_vars)?;
    let vars = if merged.is_empty() {
        None
    } else {
        Some(merged)
    };
    run_build(&path, vars.as_ref())
}

pub fn run_project_test(
    path: PathBuf,
    cmd_vars: Option<BTreeMap<String, String>>,
) -> Result<StepResult, String> {
    let merged = resolve_deploy_cmd_vars_blocking(path.as_path(), cmd_vars)?;
    let vars = if merged.is_empty() {
        None
    } else {
        Some(merged)
    };
    run_test(&path, vars.as_ref())
}
