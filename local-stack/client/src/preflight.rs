//! Structured preflight checks before project deploy.

use crate::ops::validate_version as validate_version_label;
use deploy_core::host_service_requirements::required_host_service_ids;
use deploy_core::manifest_diagnose::{
    diagnose_manifest, diagnose_service_commands, network_access_summary,
};
use deploy_core::pirate_project::PirateManifest;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreflightItem {
    pub id: &'static str,
    pub ok: bool,
    pub title: String,
    pub detail: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix_label: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostServicesCompatSummary {
    /// `none` | `skipped` | `checked` | `error`
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<String>,
    pub required_host_service_ids: Vec<String>,
    pub missing_host_service_ids: Vec<String>,
    pub satisfied_host_service_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dispatch_script_present: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectsPreflightReport {
    pub ready: bool,
    pub checks: Vec<PreflightItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested_control_api: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host_services_compat: Option<HostServicesCompatSummary>,
}

/// Offline host-services summary when control-api is unavailable (CLI).
pub fn host_services_offline_summary(manifest: &PirateManifest) -> HostServicesCompatSummary {
    let required = required_host_service_ids(manifest);
    if required.is_empty() {
        return HostServicesCompatSummary {
            status: "none".into(),
            skip_reason: None,
            required_host_service_ids: required,
            missing_host_service_ids: vec![],
            satisfied_host_service_ids: vec![],
            dispatch_script_present: None,
        };
    }
    HostServicesCompatSummary {
        status: "skipped".into(),
        skip_reason: Some(
            "Host package list not verified (control-api login required for full check)."
                .into(),
        ),
        required_host_service_ids: required,
        missing_host_service_ids: vec![],
        satisfied_host_service_ids: vec![],
        dispatch_script_present: None,
    }
}

pub fn suggest_control_api_from_grpc(endpoint: &str) -> Option<String> {
    let s = endpoint.trim();
    if s.is_empty() {
        return None;
    }
    let host_part = s
        .strip_prefix("http://")
        .or_else(|| s.strip_prefix("https://"))
        .unwrap_or(s)
        .split('/')
        .next()?
        .trim();
    if host_part.is_empty() {
        return None;
    }
    let out = if host_part.contains(":50051") {
        format!("http://{}", host_part.replace(":50051", ":8080"))
    } else if !host_part.contains(':') {
        format!("http://{host_part}:8080")
    } else if let Some((h, _p)) = host_part.rsplit_once(':') {
        format!("http://{h}:8080")
    } else {
        format!("http://{host_part}:8080")
    };
    Some(out)
}

fn push_service_command_checks(
    checks: &mut Vec<PreflightItem>,
    project_dir: &Path,
    manifest: &PirateManifest,
) {
    let issues = diagnose_service_commands(project_dir, manifest);
    if issues.is_empty() {
        let start = manifest.start.cmd.trim();
        let detail = if start.is_empty() {
            "Static nginx-front: empty [start].cmd is OK.".to_string()
        } else {
            format!("Start: `{start}`")
        };
        checks.push(PreflightItem {
            id: "service_commands",
            ok: true,
            title: "Service commands".to_string(),
            detail,
            hint: None,
            field: None,
            fix_id: None,
            fix_label: None,
        });
        return;
    }

    let blocking: Vec<_> = issues.iter().filter(|i| i.blocking).collect();
    if blocking.is_empty() {
        let warnings: Vec<String> = issues.iter().map(|i| i.message.clone()).collect();
        checks.push(PreflightItem {
            id: "service_commands",
            ok: true,
            title: "Service commands".to_string(),
            detail: format!("Warnings: {}", warnings.join("; ")),
            hint: issues.first().map(|i| i.hint.clone()),
            field: issues.first().map(|i| i.field.clone()),
            fix_id: None,
            fix_label: None,
        });
        return;
    }

    for issue in blocking {
        checks.push(PreflightItem {
            id: "service_commands",
            ok: false,
            title: "Service commands".to_string(),
            detail: issue.message.clone(),
            hint: Some(issue.hint.clone()),
            field: Some(issue.field.clone()),
            fix_id: None,
            fix_label: None,
        });
    }
}

fn push_network_checks(checks: &mut Vec<PreflightItem>, manifest: &PirateManifest) {
    let issues = diagnose_manifest(manifest);
    let blocking: Vec<_> = issues.iter().filter(|i| i.blocking).collect();
    let fixable: Vec<_> = issues
        .iter()
        .filter(|i| i.auto_fixable && !i.blocking)
        .collect();

    if blocking.is_empty() && fixable.is_empty() {
        checks.push(PreflightItem {
            id: "network_access",
            ok: true,
            title: "Network & Access".to_string(),
            detail: network_access_summary(manifest),
            hint: None,
            field: None,
            fix_id: None,
            fix_label: None,
        });
        return;
    }

    for issue in blocking {
        checks.push(PreflightItem {
            id: "network_access",
            ok: false,
            title: "Network & Access".to_string(),
            detail: issue.message.clone(),
            hint: Some(issue.hint.clone()),
            field: Some(issue.field.clone()),
            fix_id: None,
            fix_label: None,
        });
    }

    for issue in fixable {
        checks.push(PreflightItem {
            id: "network_access",
            ok: false,
            title: "Network & Access".to_string(),
            detail: issue.message.clone(),
            hint: Some(issue.hint.clone()),
            field: Some(issue.field.clone()),
            fix_id: Some(issue.id.to_string()),
            fix_label: Some(issue.fix_label.clone()),
        });
    }
}

fn push_host_services_check(
    checks: &mut Vec<PreflightItem>,
    hs: &HostServicesCompatSummary,
) {
    let (hs_ok, hs_detail, hs_hint): (bool, String, Option<String>) = match hs.status.as_str() {
        "none" => (
            true,
            "No host packages required by manifest.".to_string(),
            None,
        ),
        "skipped" => (
            true,
            format!(
                "Required on host: {}. {}",
                hs.required_host_service_ids.join(", "),
                hs.skip_reason.as_deref().unwrap_or("")
            ),
            Some("Sign in to control-api to verify installed packages.".to_string()),
        ),
        "checked" => {
            if hs.missing_host_service_ids.is_empty() {
                (
                    true,
                    format!(
                        "All required host services installed: {}.",
                        hs.satisfied_host_service_ids.join(", ")
                    ),
                    None,
                )
            } else {
                (
                    false,
                    format!(
                        "Missing on server: {} (required: {}).",
                        hs.missing_host_service_ids.join(", "),
                        hs.required_host_service_ids.join(", ")
                    ),
                    Some("Install via server Services tab.".to_string()),
                )
            }
        }
        "error" => (
            false,
            format!(
                "Could not fetch host services: {}",
                hs.skip_reason.as_deref().unwrap_or("error")
            ),
            None,
        ),
        _ => (true, "host services".to_string(), None),
    };
    checks.push(PreflightItem {
        id: "host_services",
        ok: hs_ok,
        title: "Host services".to_string(),
        detail: hs_detail,
        hint: hs_hint,
        field: None,
        fix_id: None,
        fix_label: None,
    });
}

/// Static preflight before deploy (manifest, connection, build output, host services).
pub fn run_projects_preflight(
    project_dir: &Path,
    version: &str,
    endpoint: Option<&str>,
    signing_available: bool,
    host_services: Option<HostServicesCompatSummary>,
) -> ProjectsPreflightReport {
    let mut checks: Vec<PreflightItem> = Vec::new();
    let mut host_services_compat: Option<HostServicesCompatSummary> = None;

    let ep_str = endpoint.unwrap_or("").trim();
    if ep_str.is_empty() {
        checks.push(PreflightItem {
            id: "connection",
            ok: false,
            title: "Deploy-server connection".to_string(),
            detail: "No gRPC endpoint. Use --url or run `pirate auth`.".to_string(),
            hint: Some("Example: pirate check-deploy --url http://host:50051".to_string()),
            field: None,
            fix_id: None,
            fix_label: None,
        });
    } else {
        checks.push(PreflightItem {
            id: "connection",
            ok: true,
            title: "Deploy-server connection".to_string(),
            detail: format!("Endpoint: {ep_str}"),
            hint: None,
            field: None,
            fix_id: None,
            fix_label: None,
        });
    }

    let suggested_control_api = endpoint.and_then(suggest_control_api_from_grpc);

    if !ep_str.is_empty() {
        if signing_available {
            checks.push(PreflightItem {
                id: "signing",
                ok: true,
                title: "Signing key (pairing)".to_string(),
                detail: "Ed25519 key available for this server.".to_string(),
                hint: None,
                field: None,
                fix_id: None,
                fix_label: None,
            });
        } else {
            checks.push(PreflightItem {
                id: "signing",
                ok: false,
                title: "Signing key (pairing)".to_string(),
                detail: "No paired signing key for this endpoint.".to_string(),
                hint: Some("Run `pirate auth` with install JSON for this server.".to_string()),
                field: None,
                fix_id: None,
                fix_label: None,
            });
        }
    }

    match validate_version_label(version) {
        Ok(()) => {
            checks.push(PreflightItem {
                id: "version",
                ok: true,
                title: "Release version".to_string(),
                detail: format!("`{version}` is valid."),
                hint: None,
                field: None,
                fix_id: None,
                fix_label: None,
            });
        }
        Err(e) => {
            checks.push(PreflightItem {
                id: "version",
                ok: false,
                title: "Release version".to_string(),
                detail: e.to_string(),
                hint: Some("Use only [a-zA-Z0-9._-].".to_string()),
                field: None,
                fix_id: None,
                fix_label: None,
            });
        }
    }

    match project_dir.canonicalize() {
        Ok(p) if p.is_dir() => {
            let pirate = p.join("pirate.toml");
            let has_toml = pirate.is_file();
            checks.push(PreflightItem {
                id: "project_path",
                ok: has_toml,
                title: "Project directory".to_string(),
                detail: p.display().to_string(),
                hint: if has_toml {
                    None
                } else {
                    Some("pirate.toml missing.".to_string())
                },
                field: None,
                fix_id: None,
                fix_label: None,
            });
            if has_toml {
                match PirateManifest::read_file(&pirate) {
                    Ok(manifest) => {
                        push_network_checks(&mut checks, &manifest);
                        push_service_command_checks(&mut checks, &p, &manifest);

                        let outputs = manifest.release_output_paths();
                        if outputs.is_empty() {
                            checks.push(PreflightItem {
                                id: "build_output",
                                ok: true,
                                title: "Build output paths".to_string(),
                                detail: "Not set: will pack project root + .pirateignore.".to_string(),
                                hint: Some("Set [build].output_path to pack build artifacts only.".to_string()),
                                field: None,
                                fix_id: None,
                                fix_label: None,
                            });
                        } else {
                            let mut missing = Vec::<String>::new();
                            for rel in &outputs {
                                let candidate = p.join(rel);
                                match candidate.canonicalize() {
                                    Ok(can) if can.starts_with(&p) => {}
                                    Ok(_) => {
                                        missing.push(format!("{rel} (outside project root)"))
                                    }
                                    Err(_) => {
                                        missing.push(format!("{rel} (not found; run build first)"))
                                    }
                                }
                            }
                            if missing.is_empty() {
                                checks.push(PreflightItem {
                                    id: "build_output",
                                    ok: true,
                                    title: "Build output paths".to_string(),
                                    detail: format!("Will pack: {}", outputs.join(", ")),
                                    hint: None,
                                    field: None,
                                    fix_id: None,
                                    fix_label: None,
                                });
                            } else {
                                checks.push(PreflightItem {
                                    id: "build_output",
                                    ok: false,
                                    title: "Build output paths".to_string(),
                                    detail: format!("Invalid output path(s): {}", missing.join("; ")),
                                    hint: Some("Fix [build].output_path(s) and run build.".to_string()),
                                    field: None,
                                    fix_id: None,
                                    fix_label: None,
                                });
                            }
                        }

                        if let Err(e) = manifest.validate_update() {
                            checks.push(PreflightItem {
                                id: "update_config",
                                ok: false,
                                title: "Update section".to_string(),
                                detail: e,
                                hint: Some("Fix [update] / [update.shared] in pirate.toml.".to_string()),
                                field: None,
                                fix_id: None,
                                fix_label: None,
                            });
                        } else if manifest.update.is_configured() {
                            let u = manifest.release_update_output_paths();
                            let detail = if u.is_empty() {
                                "Configured; incremental pack falls back to [build] paths.".to_string()
                            } else {
                                format!("Incremental pack paths: {}", u.join(", "))
                            };
                            checks.push(PreflightItem {
                                id: "update_config",
                                ok: true,
                                title: "Update section".to_string(),
                                detail,
                                hint: None,
                                field: None,
                                fix_id: None,
                                fix_label: None,
                            });
                        }

                        let hs = host_services
                            .unwrap_or_else(|| host_services_offline_summary(&manifest));
                        push_host_services_check(&mut checks, &hs);
                        host_services_compat = Some(hs);
                    }
                    Err(e) => checks.push(PreflightItem {
                        id: "build_output",
                        ok: false,
                        title: "Build output paths".to_string(),
                        detail: format!("Cannot read pirate.toml: {e}"),
                        hint: None,
                        field: None,
                        fix_id: None,
                        fix_label: None,
                    }),
                }
            }
        }
        Ok(_) => checks.push(PreflightItem {
            id: "project_path",
            ok: false,
            title: "Project directory".to_string(),
            detail: "Path is not a directory.".to_string(),
            hint: None,
            field: None,
            fix_id: None,
            fix_label: None,
        }),
        Err(e) => checks.push(PreflightItem {
            id: "project_path",
            ok: false,
            title: "Project directory".to_string(),
            detail: format!("Cannot open directory: {e}"),
            hint: None,
            field: None,
            fix_id: None,
            fix_label: None,
        }),
    }

    let ready = checks.iter().filter(|c| c.id != "host_services").all(|c| {
        if !c.ok && c.id == "network_access" && c.fix_id.is_some() {
            return true;
        }
        c.ok
    });

    ProjectsPreflightReport {
        ready,
        checks,
        suggested_control_api,
        host_services_compat,
    }
}
