//! Pre-deploy check orchestrator for `pirate check-deploy`.

use crate::host_cmd_vars::resolve_deploy_cmd_vars_async;
use crate::local_pipeline::{run_test, StepResult};
use crate::network_access::DeployValidationReport;
use crate::preflight::{run_projects_preflight, HostServicesCompatSummary, ProjectsPreflightReport};
use crate::project_root::require_project_root;
use crate::validate_remote::validate_deploy_remote;
use deploy_core::pirate_project::PirateManifest;
use ed25519_dalek::SigningKey;
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct CheckDeployOptions {
    pub version: String,
    pub endpoint: String,
    pub run_tests: bool,
    pub skip_remote: bool,
    pub signing_available: bool,
    pub signing_key: Option<SigningKey>,
    pub host_services: Option<HostServicesCompatSummary>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckDeployReport {
    pub ready: bool,
    pub preflight: ProjectsPreflightReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub test: Option<StepResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<DeployValidationReport>,
}

pub fn resolve_release_version(
    manifest: &PirateManifest,
    release: Option<&str>,
) -> Result<String, String> {
    if let Some(r) = release {
        let t = r.trim();
        if !t.is_empty() {
            return Ok(t.to_string());
        }
    }
    let v = manifest.project.version.trim();
    if !v.is_empty() {
        return Ok(v.to_string());
    }
    Ok(crate::ops::default_version())
}

pub async fn run_check_deploy(opts: CheckDeployOptions) -> Result<CheckDeployReport, String> {
    let root = require_project_root()?;
    let manifest_path = root.join("pirate.toml");
    let manifest = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;

    let preflight = run_projects_preflight(
        &root,
        &opts.version,
        Some(opts.endpoint.as_str()),
        opts.signing_available,
        opts.host_services,
    );

    let mut test_result: Option<StepResult> = None;
    let mut test_ok = true;
    if opts.run_tests && !manifest.test.cmd.trim().is_empty() {
        let cmd_vars = resolve_deploy_cmd_vars_async(
            &root,
            None,
            &opts.endpoint,
            opts.signing_key.as_ref(),
        )
        .await?;
        let vars = if cmd_vars.is_empty() {
            None
        } else {
            Some(&cmd_vars)
        };
        let t = run_test(&root, vars)?;
        test_ok = t.ok;
        test_result = Some(t);
    }

    let remote = if opts.skip_remote {
        None
    } else {
        Some(
            validate_deploy_remote(
                &root,
                &opts.endpoint,
                opts.signing_key.as_ref(),
            )
            .await?,
        )
    };

    let remote_ok = remote.as_ref().map(|r| r.allow).unwrap_or(true);
    let ready = preflight.ready && test_ok && remote_ok;

    Ok(CheckDeployReport {
        ready,
        preflight,
        test: test_result,
        remote,
    })
}

pub fn print_check_deploy_report(report: &CheckDeployReport) {
    for c in &report.preflight.checks {
        let mark = if c.ok { "ok" } else { "FAIL" };
        println!("[{mark}] {} — {}", c.title, c.detail);
        if let Some(h) = &c.hint {
            println!("      hint: {h}");
        }
    }
    if let Some(t) = &report.test {
        let mark = if t.ok { "ok" } else { "FAIL" };
        println!("[{mark}] tests — exit={:?}", t.exit_code);
        if !t.stderr_tail.is_empty() {
            println!("      {}", t.stderr_tail);
        }
    }
    if let Some(r) = &report.remote {
        if r.allow {
            println!("[ok] server ValidateDeploy — no blockers");
        } else {
            println!("[FAIL] server ValidateDeploy");
            for b in &r.blockers {
                println!("      blocker: {b}");
            }
        }
        for w in &r.warnings {
            println!("      warning: {w}");
        }
    }
    if report.ready {
        println!("ready: yes");
    } else {
        println!("ready: no");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preflight::run_projects_preflight;
    use deploy_core::pirate_project::PirateManifest;
    use std::fs;

    #[test]
    fn resolve_release_version_prefers_cli_flag() {
        let m = PirateManifest::default_for_project("x", "node");
        assert_eq!(
            resolve_release_version(&m, Some("2.0.0")).unwrap(),
            "2.0.0"
        );
    }

    #[test]
    fn resolve_release_version_falls_back_to_manifest() {
        let mut m = PirateManifest::default_for_project("x", "node");
        m.project.version = "1.0.0".into();
        assert_eq!(resolve_release_version(&m, None).unwrap(), "1.0.0");
    }

    #[test]
    fn preflight_invalid_version_is_not_ready() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("check-deploy-pf-{pid}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("pirate.toml"), "[project]\nname = \"x\"\n").unwrap();

        let report = run_projects_preflight(&dir, "bad version!", Some("http://127.0.0.1:50051"), true, None);
        assert!(!report.ready);
        assert!(report.checks.iter().any(|c| c.id == "version" && !c.ok));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preflight_missing_release_run_sh_blocks() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("check-deploy-pf-runsh-{pid}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(dir.join(".release")).unwrap();
        fs::write(dir.join("run.sh"), "#!/bin/sh\n").unwrap();
        fs::write(
            dir.join("pirate.toml"),
            r#"
[project]
name = "x"
[build]
output_path = ".release"
[start]
cmd = "cd .release && ./run.sh start"
[stop]
cmd = "cd .release && ./run.sh stop"
"#,
        )
        .unwrap();

        let report = run_projects_preflight(&dir, "0.1.1", Some("http://127.0.0.1:50051"), true, None);
        assert!(!report.ready);
        assert!(
            report
                .checks
                .iter()
                .any(|c| c.id == "service_commands" && !c.ok)
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn preflight_runtime_dirs_writable_ok_after_build_layout() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("check-deploy-runtime-{pid}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".release").join("bin")).unwrap();
        fs::write(dir.join(".release/bin/app"), b"").unwrap();
        fs::write(
            dir.join("pirate.toml"),
            r#"
[project]
name = "x"
[build]
output_path = ".release"
[start]
cmd = "cd .release && ./bin/app"
"#,
        )
        .unwrap();

        let report = run_projects_preflight(&dir, "0.1.1", Some("http://127.0.0.1:50051"), true, None);
        assert!(
            !report
                .checks
                .iter()
                .any(|c| c.id == "service_commands" && !c.ok && c.detail.contains("not writable"))
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
