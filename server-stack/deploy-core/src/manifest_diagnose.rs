//! Structured manifest issues for preflight and auto-fix.

use crate::pirate_project::{
    is_static_nginx_edge, manifest_public_domain_names, normalize_network_mode,
    resolve_project_env_join, PirateManifest,
};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ManifestIssue {
    pub id: &'static str,
    pub field: String,
    pub message: String,
    pub hint: String,
    pub fix_label: String,
    pub auto_fixable: bool,
    pub blocking: bool,
}

/// Extract `./path` token after `cd .release &&` in a manifest command.
pub fn extract_release_relative_path(cmd: &str) -> Option<String> {
    let cmd = cmd.trim();
    let lower = cmd.to_ascii_lowercase();
    let idx = lower.find("cd .release")?;
    let after = cmd[idx..].strip_prefix("cd .release")?.trim();
    let after = after.strip_prefix("&&").map(|s| s.trim()).unwrap_or(after);
    for part in after.split("&&").map(|s| s.trim()) {
        if let Some(rest) = part.strip_prefix("./") {
            let path = rest.split_whitespace().next().unwrap_or(rest);
            if !path.is_empty() {
                return Some(path.to_string());
            }
        }
    }
    None
}

fn is_static_nginx_no_start(m: &PirateManifest) -> bool {
    let t = m.proxy.r#type.trim().to_ascii_lowercase();
    (t == "nginx-front" || t == "nginx-static") && m.start.cmd.trim().is_empty()
}

/// Service command checks that need the project directory (artifact paths, env file).
pub fn diagnose_service_commands(project_dir: &Path, m: &PirateManifest) -> Vec<ManifestIssue> {
    let mut out = diagnose_service_commands_manifest(m);
    out.extend(diagnose_runtime_dirs_writable(project_dir, m));

    if m.start.cmd.trim().is_empty() && !is_static_nginx_no_start(m) {
        // already pushed in manifest-only pass
    }

    if let Ok(env_path) = resolve_project_env_join(project_dir, m) {
        if !env_path.is_file() {
            let rel = m.project.effective_env_path_rel();
            out.push(ManifestIssue {
                id: "env_path_missing",
                field: "[project].env_path".to_string(),
                message: format!("Env file `{rel}` not found in project directory."),
                hint: "Create the file or fix [project].env_path in pirate.toml.".to_string(),
                fix_label: String::new(),
                auto_fixable: false,
                blocking: false,
            });
        } else if let Ok(raw) = std::fs::read_to_string(&env_path) {
            for line in raw.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((k, v)) = line.split_once('=') else {
                    continue;
                };
                if !crate::process_manager::is_log_directory_env_key(k) {
                    continue;
                }
                let v = v.trim().trim_matches('"');
                if v == "true" || v == "false" {
                    continue;
                }
                let path = std::path::Path::new(v);
                if path.is_absolute()
                    && !path.starts_with(project_dir)
                    && (v.contains("/var/log") || v.contains("/tmp"))
                {
                    out.push(ManifestIssue {
                        id: "env_log_path_absolute",
                        field: "[project].env_path".to_string(),
                        message: format!(
                            "Env `{k}={v}` is outside the project — user `pirate` cannot write there (AuthService rolling log appender will fail)."
                        ),
                        hint: "Set `ACCESS_LOG__DIR=logs/access` in .env.prod, or run: sudo mkdir -p /var/log/authservice && sudo chown pirate:pirate /var/log/authservice. Redeploy rewrites /var/log paths automatically."
                            .to_string(),
                        fix_label: String::new(),
                        auto_fixable: false,
                        blocking: true,
                    });
                }
            }
        }
    }

    let release_dir = project_dir.join(".release");
    for (field, cmd, id) in [
        ("[start].cmd", m.start.cmd.as_str(), "start_cmd_missing_artifact"),
        ("[stop].cmd", m.stop.cmd.as_str(), "stop_cmd_missing_artifact"),
    ] {
        let cmd = cmd.trim();
        if cmd.is_empty() {
            continue;
        }
        if let Some(rel) = extract_release_relative_path(cmd) {
            let candidate = release_dir.join(&rel);
            if !candidate.exists() {
                out.push(ManifestIssue {
                    id,
                    field: field.to_string(),
                    message: format!(
                        "`{rel}` not found under `.release/` (required by `{cmd}`)."
                    ),
                    hint: format!(
                        "Run build first or add `cp {rel} .release/` to [build].cmd."
                    ),
                    fix_label: String::new(),
                    auto_fixable: false,
                    blocking: true,
                });
            }
        }
    }

    let build_out = m.build.output_path.trim();
    if build_out == ".release" {
        let root_run = project_dir.join("run.sh");
        let stage_run = release_dir.join("run.sh");
        if root_run.is_file() && !stage_run.is_file() {
            let start_refs = m.start.cmd.contains("./run.sh") || m.stop.cmd.contains("./run.sh");
            if start_refs {
                out.push(ManifestIssue {
                    id: "run_sh_not_in_release",
                    field: "[build].cmd".to_string(),
                    message: "Project has `run.sh` at root but `.release/run.sh` is missing.".to_string(),
                    hint: "Add `cp run.sh .release/ && chmod +x .release/run.sh` to [build].cmd.".to_string(),
                    fix_label: String::new(),
                    auto_fixable: false,
                    blocking: true,
                });
            }
        }
    }

    out
}

fn uses_release_staging(m: &PirateManifest) -> bool {
    m.build.output_path.trim() == ".release"
        || !m.update.shared.paths.is_empty()
        || !m.update.shared.link_into_release.is_empty()
}

/// Probe that a directory can be created and written to (runtime logs/state).
pub fn probe_dir_writable(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = dir.join(format!(".pirate-write-test-{}", std::process::id()));
    std::fs::write(&tmp, b"x").map_err(|e| format!("{}: {e}", dir.display()))?;
    let _ = std::fs::remove_file(&tmp);
    Ok(())
}

/// Check runtime directories used for logs and app state are writable locally.
pub fn diagnose_runtime_dirs_writable(project_dir: &Path, m: &PirateManifest) -> Vec<ManifestIssue> {
    if !uses_release_staging(m) {
        return Vec::new();
    }

    let mut dirs = vec![
        project_dir.join(".release").join(".run"),
        project_dir.join(".release").join("logs"),
        project_dir.join(".release").join("log"),
        project_dir.join(".release").join("data").join("logs"),
        project_dir.join("logs"),
    ];
    if !m.update.shared.paths.is_empty() || m.build.output_path.trim() == ".release" {
        dirs.push(project_dir.join("shared").join("data"));
    }

    let mut out = Vec::new();
    for dir in dirs {
        if let Err(e) = probe_dir_writable(&dir) {
            out.push(ManifestIssue {
                id: "runtime_dirs_writable",
                field: "runtime".to_string(),
                message: format!("Runtime directory not writable: {e}"),
                hint: "Run build as the deploy user or fix ownership: chown -R pirate:pirate on the project dir."
                    .to_string(),
                fix_label: String::new(),
                auto_fixable: false,
                blocking: true,
            });
        }
    }
    out
}

/// Service command checks from manifest only (no filesystem).
pub fn diagnose_service_commands_manifest(m: &PirateManifest) -> Vec<ManifestIssue> {
    let mut out = Vec::new();

    if m.start.cmd.trim().is_empty() && !is_static_nginx_no_start(m) {
        out.push(ManifestIssue {
            id: "start_cmd_empty",
            field: "[start].cmd".to_string(),
            message: "[start].cmd is empty — deploy-server cannot start the process.".to_string(),
            hint: "Set a start command, e.g. `cd .release && ./run.sh start` or `cd .release && npm start`."
                .to_string(),
            fix_label: String::new(),
            auto_fixable: false,
            blocking: true,
        });
    }

    let start = m.start.cmd.trim();
    if !start.is_empty()
        && start.contains("./run.sh")
        && !start.to_ascii_lowercase().contains("cd .release")
    {
        out.push(ManifestIssue {
            id: "start_cmd_run_sh_confusion",
            field: "[start].cmd".to_string(),
            message: "[start].cmd references `./run.sh` without `cd .release` — may recurse into Pirate's generated wrapper.".to_string(),
            hint: "Use `cd .release && ./run.sh start` for your app script, or call the binary directly.".to_string(),
            fix_label: String::new(),
            auto_fixable: false,
            blocking: false,
        });
    }

    out
}

pub fn diagnose_manifest(m: &PirateManifest) -> Vec<ManifestIssue> {
    let mut out = Vec::new();

    if let Err(e) = m.validate_network_proxy() {
        out.push(ManifestIssue {
            id: "network_validation",
            field: "[network]".to_string(),
            message: e,
            hint: "Review [network], [network.access], [proxy], and [services].".to_string(),
            fix_label: String::new(),
            auto_fixable: false,
            blocking: true,
        });
    }

    let raw_mode = m.network.mode.trim().to_ascii_lowercase();
    if raw_mode == "public" {
        out.push(ManifestIssue {
            id: "network_mode_public",
            field: "[network].mode".to_string(),
            message: "[network].mode = \"public\" is accepted as wan; canonical value is \"wan\"."
                .to_string(),
            hint: "Replace public with wan in pirate.toml for clarity.".to_string(),
            fix_label: "Set mode = wan".to_string(),
            auto_fixable: true,
            blocking: false,
        });
    }

    let normalized = normalize_network_mode(&m.network.mode);
    if normalized == "wan" && is_static_nginx_edge(m) && !m.network.access.public {
        out.push(ManifestIssue {
            id: "network_access_public",
            field: "[network.access].public".to_string(),
            message: "Static public site: [network.access].public is false.".to_string(),
            hint: "Enable public access flag for WAN/static nginx-front deploy.".to_string(),
            fix_label: "Set access.public = true".to_string(),
            auto_fixable: true,
            blocking: false,
        });
    }

    if normalized == "wan" && is_static_nginx_edge(m) {
        let proxy_domain = m.proxy.domain.trim();
        let access_domain = m.network.access.domain.trim();
        if !proxy_domain.is_empty() && access_domain.is_empty() {
            out.push(ManifestIssue {
                id: "sync_domain_to_network_access",
                field: "[network.access].domain".to_string(),
                message: format!(
                    "Domain \"{proxy_domain}\" is in [proxy].domain but [network.access].domain is empty."
                ),
                hint: "Copy primary domain into [network.access].domain for network wizard and telemetry."
                    .to_string(),
                fix_label: "Sync domain to network.access".to_string(),
                auto_fixable: true,
                blocking: false,
            });
        }
    }

    if normalized == "wan"
        && is_static_nginx_edge(m)
        && (raw_mode == "public" || !m.network.access.public || {
            let proxy_domain = m.proxy.domain.trim();
            !proxy_domain.is_empty() && m.network.access.domain.trim().is_empty()
        })
    {
        out.push(ManifestIssue {
            id: "static_front_profile",
            field: "pirate.toml".to_string(),
            message: "Static nginx-front public profile can be normalized in one step.".to_string(),
            hint: "Sets mode=wan, access.public=true, syncs domain from [proxy].domain.".to_string(),
            fix_label: "Fix static front profile".to_string(),
            auto_fixable: true,
            blocking: false,
        });
    }

    out
}

/// Human-readable network summary when no issues remain.
pub fn network_access_summary(m: &PirateManifest) -> String {
    let normalized = normalize_network_mode(&m.network.mode);
    let mode_label = if m.network.mode.trim().eq_ignore_ascii_case("public") {
        format!("{} (wan)", m.network.mode.trim())
    } else {
        normalized.to_string()
    };
    let domains = manifest_public_domain_names(m);
    let domain_part = if domains.is_empty() {
        "no domain".to_string()
    } else {
        domains.join(", ")
    };
    let profile = if is_static_nginx_edge(m) {
        "static nginx-front"
    } else if m.proxy.enabled {
        "reverse-proxy"
    } else {
        "local/private"
    };
    format!("Mode: {mode_label}; domain: {domain_part}; profile: {profile}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pirate_project::PirateManifest;

    fn static_front_toml(mode: &str, access_public: bool, access_domain: &str) -> String {
        format!(
            r#"
[project]
name = "x"

[network]
mode = "{mode}"

[network.access]
public = {access_public}
domain = "{access_domain}"

[proxy]
type = "nginx-front"
domain = "app.example.com"
nginx_conf_path = "./pirate-nginx-snippet.conf"
"#
        )
    }

    #[test]
    fn diagnose_static_front_public_mode_suggests_fixes() {
        let m = PirateManifest::parse(&static_front_toml("public", false, "")).expect("parse");
        assert!(m.validate_network_proxy().is_ok());
        let issues = diagnose_manifest(&m);
        assert!(issues.iter().any(|i| i.id == "network_mode_public"));
        assert!(issues.iter().any(|i| i.id == "network_access_public"));
        assert!(issues.iter().any(|i| i.id == "static_front_profile"));
    }

    #[test]
    fn diagnose_clean_static_front_wan() {
        let m = PirateManifest::parse(&static_front_toml("wan", true, "app.example.com")).expect("parse");
        let issues = diagnose_manifest(&m);
        assert!(issues.iter().all(|i| !i.blocking));
        assert!(issues.is_empty());
    }

    #[test]
    fn extract_release_relative_path_parses_run_sh() {
        assert_eq!(
            extract_release_relative_path("cd .release && ./run.sh start").as_deref(),
            Some("run.sh")
        );
        assert_eq!(
            extract_release_relative_path("cd .release && ./bin/auth_service").as_deref(),
            Some("bin/auth_service")
        );
        assert!(extract_release_relative_path("npm start").is_none());
    }

    #[test]
    fn diagnose_service_commands_empty_start_blocks() {
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
[start]
cmd = ""
"#,
        )
        .expect("parse");
        let issues = diagnose_service_commands_manifest(&m);
        assert!(issues.iter().any(|i| i.id == "start_cmd_empty" && i.blocking));
    }

    #[test]
    fn diagnose_service_commands_run_sh_confusion_warns() {
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
[start]
cmd = "./run.sh start"
"#,
        )
        .expect("parse");
        let issues = diagnose_service_commands_manifest(&m);
        assert!(issues.iter().any(|i| i.id == "start_cmd_run_sh_confusion" && !i.blocking));
    }

    #[test]
    fn diagnose_runtime_dirs_writable_blocks_on_readonly_release() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("manifest-diagnose-ro-{pid}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".release")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(dir.join(".release")).unwrap().permissions();
            perms.set_mode(0o555);
            std::fs::set_permissions(dir.join(".release"), perms).unwrap();
        }
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
[build]
output_path = ".release"
[start]
cmd = "cd .release && ./bin/app"
"#,
        )
        .expect("parse");
        let issues = diagnose_runtime_dirs_writable(&dir, &m);
        assert!(issues.iter().any(|i| i.id == "runtime_dirs_writable" && i.blocking));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
