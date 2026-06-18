//! Local PaaS helpers: init/scan/build/test/docker (reuse `deploy-client`).

use deploy_client::{
    apply_generated_files, default_version, init_project, resolve_deploy_cmd_vars_async, run_build,
    run_test, scan_project, test_local_docker, validate_version_label, DeployProgressEvent, ScanReport,
    StepResult,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::connection::{load_endpoint, load_signing_key_for_endpoint};
use crate::deploy::{runtime, run_deploy_with_progress_events};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineOutcome {
    pub init_path: Option<String>,
    pub scan: Option<ScanReport>,
    pub build: Option<StepResult>,
    pub test: Option<StepResult>,
    pub test_local: Option<StepResult>,
    pub deploy: Option<DeploySummaryOutcome>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploySummaryOutcome {
    pub status: String,
    pub deployed_version: String,
    pub artifact_bytes: u64,
    pub chunk_count: usize,
}

/// Pipeline / build step progress for desktop UI (`paas-progress` event).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaasProgressEvent {
    /// One of: `init`, `scan`, `build`, `test`, `test_local`, `deploy`, `prepare`, `running`, `done`.
    pub phase: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

pub fn run_init_project(path: PathBuf, name: Option<String>) -> Result<String, String> {
    init_project(&path, name.as_deref()).map(|p| p.display().to_string())
}

pub fn run_scan_project(path: PathBuf, dry_run: bool) -> Result<ScanReport, String> {
    scan_project(&path, dry_run)
}

pub fn run_project_build(
    path: PathBuf,
    cmd_vars: Option<BTreeMap<String, String>>,
) -> Result<StepResult, String> {
    run_project_build_with_progress(path, cmd_vars, |_| {})
}

pub fn run_project_build_with_progress<F>(
    path: PathBuf,
    cmd_vars: Option<BTreeMap<String, String>>,
    mut on_progress: F,
) -> Result<StepResult, String>
where
    F: FnMut(PaasProgressEvent),
{
    on_progress(PaasProgressEvent {
        phase: "prepare",
        label: None,
    });
    on_progress(PaasProgressEvent {
        phase: "running",
        label: Some("build".to_string()),
    });
    let r = crate::cmd_vars::run_project_build(path, cmd_vars)?;
    on_progress(PaasProgressEvent {
        phase: if r.ok { "done" } else { "running" },
        label: Some("build".to_string()),
    });
    Ok(r)
}

pub fn run_project_test(
    path: PathBuf,
    cmd_vars: Option<BTreeMap<String, String>>,
) -> Result<StepResult, String> {
    crate::cmd_vars::run_project_test(path, cmd_vars)
}

pub fn run_test_local(path: PathBuf, image: String) -> Result<StepResult, String> {
    test_local_docker(&path, &image)
}

pub fn run_apply_gen(path: PathBuf) -> Result<(), String> {
    apply_generated_files(&path)
}

/// Full pipeline: optional init, scan, build, test, optional test-local, deploy.
pub fn run_pipeline(
    path: PathBuf,
    do_init: bool,
    name: Option<String>,
    skip_test_local: bool,
    version: Option<String>,
    chunk_size: usize,
    cmd_vars: Option<BTreeMap<String, String>>,
) -> Result<PipelineOutcome, String> {
    run_pipeline_with_progress(
        path,
        do_init,
        name,
        skip_test_local,
        version,
        chunk_size,
        cmd_vars,
        |_| {},
        |_| {},
    )
}

/// Full pipeline with stage progress (`paas-progress`) and deploy byte progress (`deploy-progress`).
pub fn run_pipeline_with_progress<F, G>(
    path: PathBuf,
    do_init: bool,
    name: Option<String>,
    skip_test_local: bool,
    version: Option<String>,
    chunk_size: usize,
    cmd_vars: Option<BTreeMap<String, String>>,
    mut on_paas: F,
    mut on_deploy: G,
) -> Result<PipelineOutcome, String>
where
    F: FnMut(PaasProgressEvent),
    G: FnMut(DeployProgressEvent) + Send + 'static,
{
    let mut out = PipelineOutcome {
        init_path: None,
        scan: None,
        build: None,
        test: None,
        test_local: None,
        deploy: None,
    };
    if do_init {
        on_paas(PaasProgressEvent {
            phase: "init",
            label: None,
        });
        let p = init_project(&path, name.as_deref())?;
        out.init_path = Some(p.display().to_string());
    }
    on_paas(PaasProgressEvent {
        phase: "scan",
        label: None,
    });
    out.scan = Some(scan_project(&path, false)?);
    let endpoint =
        load_endpoint().ok_or_else(|| "no saved connection; connect first".to_string())?;
    let sk = load_signing_key_for_endpoint(&endpoint)?;
    let rt = runtime()?;
    let merged = rt.block_on(resolve_deploy_cmd_vars_async(
        &path,
        cmd_vars.as_ref(),
        &endpoint,
        sk.as_ref(),
    ))?;
    let build_vars = if merged.is_empty() {
        None
    } else {
        Some(&merged)
    };
    on_paas(PaasProgressEvent {
        phase: "build",
        label: None,
    });
    on_paas(PaasProgressEvent {
        phase: "running",
        label: Some("build".to_string()),
    });
    let b = run_build(&path, build_vars)?;
    if !b.ok {
        out.build = Some(b);
        return Ok(out);
    }
    out.build = Some(b);
    on_paas(PaasProgressEvent {
        phase: "test",
        label: None,
    });
    on_paas(PaasProgressEvent {
        phase: "running",
        label: Some("test".to_string()),
    });
    let t = run_test(&path, build_vars)?;
    if !t.ok {
        out.test = Some(t);
        return Ok(out);
    }
    out.test = Some(t);
    if !skip_test_local {
        on_paas(PaasProgressEvent {
            phase: "test_local",
            label: None,
        });
        out.test_local = Some(test_local_docker(&path, "pirate-pipeline-local")?);
    }
    let ver = version.unwrap_or_else(default_version);
    validate_version_label(&ver).map_err(|e| e.to_string())?;
    on_paas(PaasProgressEvent {
        phase: "deploy",
        label: None,
    });
    let deploy_outcome = rt.block_on(run_deploy_with_progress_events(
        path.clone(),
        ver,
        chunk_size,
        move |ev| on_deploy(ev),
    ))?;
    out.deploy = Some(DeploySummaryOutcome {
        status: deploy_outcome.status,
        deployed_version: deploy_outcome.deployed_version,
        artifact_bytes: deploy_outcome.artifact_bytes,
        chunk_count: deploy_outcome.chunk_count,
    });
    on_paas(PaasProgressEvent {
        phase: "done",
        label: None,
    });
    Ok(out)
}
