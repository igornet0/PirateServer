//! Structured preflight checks for the Projects / deploy flow (desktop UI).

use crate::connection::{load_endpoint, load_signing_key_for_endpoint};
use crate::host_services_compat::{summarize_host_services_for_manifest, HostServicesCompatSummary};
use deploy_core::pirate_project::PirateManifest;
use std::path::PathBuf;

pub use deploy_client::ProjectsPreflightReport;

/// Run checks before deploy / pipeline (no remote ValidateDeploy here).
pub fn run_projects_preflight(project_dir: PathBuf, version: &str) -> ProjectsPreflightReport {
    let ep = load_endpoint();
    let signing_available = ep
        .as_ref()
        .and_then(|e| load_signing_key_for_endpoint(e).ok().flatten())
        .is_some();

    let host_services: Option<HostServicesCompatSummary> = {
        let pirate = project_dir.join("pirate.toml");
        if pirate.is_file() {
            PirateManifest::read_file(&pirate)
                .ok()
                .map(|m| summarize_host_services_for_manifest(&m))
        } else {
            None
        }
    };

    deploy_client::run_projects_preflight(
        project_dir.as_path(),
        version,
        ep.as_deref(),
        signing_available,
        host_services,
    )
}
