//! Internal process manager: native spawn, health checks, persisted state, `run.sh` generation.

use crate::nginx_vhost_state::sha256_str;
use crate::pirate_project::{relative_path_from_to, resolve_project_env_join, resolve_project_env_link_join, resolve_nginx_conf_join, PirateManifest};
use crate::release_dir_for_version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Persisted state under `{project_root}/.pirate/runtime_state.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeState {
    pub project_id: String,
    pub release_version: String,
    pub pid: Option<u32>,
    pub port: u16,
    pub status: String,
    pub restart_count: u32,
    pub last_start_unix_ms: i64,
    pub last_error: Option<String>,
}

impl Default for RuntimeState {
    fn default() -> Self {
        Self {
            project_id: String::new(),
            release_version: String::new(),
            pid: None,
            port: 0,
            status: "stopped".to_string(),
            restart_count: 0,
            last_start_unix_ms: 0,
            last_error: None,
        }
    }
}

pub fn pirate_state_path(project_root: &Path) -> PathBuf {
    project_root.join(".pirate").join("runtime_state.json")
}

pub fn write_runtime_state(project_root: &Path, state: &RuntimeState) -> std::io::Result<()> {
    let dir = project_root.join(".pirate");
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join("runtime_state.json.tmp");
    let json = serde_json::to_string_pretty(state).unwrap_or_else(|_| "{}".to_string());
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, pirate_state_path(project_root))?;
    Ok(())
}

pub fn read_runtime_state(project_root: &Path) -> Option<RuntimeState> {
    let p = pirate_state_path(project_root);
    let raw = std::fs::read_to_string(&p).ok()?;
    serde_json::from_str(&raw).ok()
}

fn is_static_nginx_proxy(manifest: &PirateManifest) -> bool {
    let t = manifest.proxy.r#type.trim().to_ascii_lowercase();
    t == "nginx-front" || t == "nginx-static"
}

/// Build `export KEY='value'` lines from dotenv file + `[env]` overrides (safe for POSIX sh).
fn dotenv_export_block(release_dir: &Path, manifest: &PirateManifest) -> String {
    let mut vars = load_dotenv(release_dir, manifest);
    rewrite_deploy_log_env_vars(release_dir, &mut vars);
    for (k, v) in &manifest.env {
        vars.insert(k.clone(), v.clone());
    }
    let mut exports = String::new();
    for (k, v) in vars {
        let esc = shell_escape_single(&v);
        exports.push_str(&format!("export {}={}\n", k, esc));
    }
    exports
}

/// Generate `run.sh` in release dir from manifest (POSIX sh).
pub fn generate_run_sh(release_dir: &Path, manifest: &PirateManifest) -> std::io::Result<()> {
    // Dotenv from packed `[project].env_path` via safe export lines (not shell `source`).
    let mut exports = dotenv_export_block(release_dir, manifest);
    let log_dir = default_release_log_dir(release_dir);
    if let Ok(abs) = log_dir.canonicalize() {
        let esc = shell_escape_single(&abs.display().to_string());
        exports.push_str(&format!("export LOG_DIR={esc}\n"));
        exports.push_str(&format!("export APP_LOG_DIR={esc}\n"));
        exports.push_str(&format!("export SERVER__LOG__DIR={esc}\n"));
        exports.push_str(&format!("export SERVER__LOGGING__DIRECTORY={esc}\n"));
    }
    let start = if manifest.start.cmd.is_empty() {
        if is_static_nginx_proxy(manifest) {
            "while true; do sleep 3600; done".to_string()
        } else {
            "echo \"pirate: no [start].cmd\"; exit 1".to_string()
        }
    } else {
        manifest.start.cmd.clone()
    };
    let body = format!(
        r#"#!/bin/sh
set -e
cd "$(dirname "$0")"
{exports}exec sh -c {start_esc}
"#,
        exports = exports,
        start_esc = shell_escape_single(&start),
    );
    let run = release_dir.join("run.sh");
    std::fs::write(&run, body)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&run)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&run, perms)?;
    }
    Ok(())
}

fn shell_escape_single(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

#[cfg(unix)]
fn chmod_dir_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    if path.is_dir() {
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(mode);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

#[cfg(not(unix))]
fn chmod_dir_mode(_path: &Path, _mode: u32) {}

fn ensure_dir_writable(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    chmod_dir_mode(path, 0o755);
    Ok(())
}

/// Paths apps commonly use for rolling log files (relative to `.release/` cwd).
fn standard_runtime_dir_candidates(
    project_root: &Path,
    release_dir: &Path,
    manifest: &PirateManifest,
) -> Vec<std::path::PathBuf> {
    let stage = release_dir.join(".release");
    let shared = crate::shared_dir(project_root);
    let mut out = vec![
        release_dir.join("logs"),
        project_root.join("logs"),
        stage.join(".run"),
        stage.join("logs"),
        stage.join("logs").join("access"),
        stage.join("log"),
        stage.join("var").join("log"),
        stage.join("data").join("logs"),
        shared.join("data"),
        shared.join("logs"),
        shared.join("data").join("logs"),
    ];
    for name in &manifest.update.shared.paths {
        let t = name.trim();
        if t.is_empty() {
            continue;
        }
        out.push(shared.join(t));
        out.push(shared.join(t).join("logs"));
        out.push(stage.join(t));
        out.push(stage.join(t).join("logs"));
    }
    for spec in &manifest.update.shared.link_into_release {
        if let Ok((release_rel, shared_name)) = crate::pirate_project::parse_shared_link_spec(spec) {
            out.push(shared.join(&shared_name));
            out.push(shared.join(&shared_name).join("logs"));
            if let Some(parent) = release_dir.join(&release_rel).parent() {
                out.push(parent.to_path_buf());
            }
            out.push(release_dir.join(&release_rel).join("logs"));
        }
    }
    out.sort();
    out.dedup();
    out
}

pub fn is_log_related_env_key(key: &str) -> bool {
    is_log_directory_env_key(key)
}

/// Env keys whose value is a filesystem directory for log files (not URLs like OIDC__LOGOUT_URL).
pub fn is_log_directory_env_key(key: &str) -> bool {
    let k = key.trim().to_ascii_uppercase();
    if k == "LOG_DIR" || k == "APP_LOG_DIR" {
        return true;
    }
    if k.ends_with("__DIR") && k.contains("LOG") {
        return true;
    }
    false
}

fn project_root_from_release(release_dir: &Path) -> &Path {
    release_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(release_dir)
}

/// Rewrite `/var/log/...` log dirs in packed env to a writable path under `.release/logs/access`.
pub fn rewrite_absolute_log_dirs_in_env_file(
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<()> {
    let Ok(path) = crate::pirate_project::resolve_project_env_join(release_dir, manifest) else {
        return Ok(());
    };
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let project_root = project_root_from_release(release_dir);
    // Relative to `.release/` (auth_service cwd on Pirate deploy).
    let fallback_s = "logs/access".to_string();
    let mut changed = false;
    let mut out = String::new();
    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if is_log_directory_env_key(k) {
                let vtrim = v.trim().trim_matches('"');
                let p = Path::new(vtrim);
                if p.is_absolute() && !p.starts_with(project_root) {
                    changed = true;
                    out.push_str(&format!("{k}={fallback_s}\n"));
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    if changed {
        std::fs::write(&path, out)?;
    }
    Ok(())
}

/// Resolve a dotenv log path relative to app cwd (`.release/`), release root, or project root.
fn resolve_env_log_dir(
    value: &str,
    stage: &Path,
    release_dir: &Path,
    _project_root: &Path,
) -> Option<PathBuf> {
    let v = value.trim().trim_matches('"').trim();
    if v.is_empty() {
        return None;
    }
    let path = Path::new(v);
    let dir = if v.ends_with(".log")
        || v.ends_with(".json")
        || v.ends_with(".txt")
    {
        path.parent().filter(|p| !p.as_os_str().is_empty())?.to_path_buf()
    } else {
        path.to_path_buf()
    };
    if dir.is_absolute() {
        return Some(dir);
    }
    if v.starts_with("../") {
        let rest = v.strip_prefix("../").unwrap_or(v);
        let rest_path = Path::new(rest);
        let rest_dir = if rest.ends_with(".log") {
            rest_path.parent().filter(|p| !p.as_os_str().is_empty())?.to_path_buf()
        } else {
            rest_path.to_path_buf()
        };
        return Some(release_dir.join(rest_dir));
    }
    if v.starts_with("./") {
        return Some(stage.join(
            dir.strip_prefix("./").unwrap_or(dir.as_path()),
        ));
    }
    // Bare relative name: prefer `.release/` (auth_service cwd), then release root.
    Some(stage.join(&dir))
}

/// Extra log directories referenced in packed `[project].env_path`.
pub fn log_dir_candidates_from_env(
    release_dir: &Path,
    manifest: &PirateManifest,
) -> Vec<PathBuf> {
    let project_root = release_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(release_dir);
    let stage = release_dir.join(".release");
    let mut out = Vec::new();
    for (k, v) in load_dotenv(release_dir, manifest) {
        if !is_log_related_env_key(&k) {
            continue;
        }
        if let Some(dir) = resolve_env_log_dir(&v, &stage, release_dir, project_root) {
            out.push(dir);
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Create runtime directories apps typically write logs/state into (`.release/.run`, `shared/data`, etc.).
pub fn ensure_runtime_writable_dirs(
    project_root: &Path,
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<()> {
    let stage = release_dir.join(".release");
    if stage.is_dir() {
        chmod_dir_mode(&stage, 0o755);
    }
    let mut paths = standard_runtime_dir_candidates(project_root, release_dir, manifest);
    paths.extend(log_dir_candidates_from_env(release_dir, manifest));
    paths.sort();
    paths.dedup();
    for path in paths {
        // Only auto-create dirs inside the deploy project tree (skip /var/log etc.).
        if path.is_absolute() && !path.starts_with(project_root) {
            continue;
        }
        ensure_dir_writable(&path)?;
    }
    Ok(())
}

/// Absolute `.release/logs/access` for access / rolling log files on Pirate deploy hosts.
pub fn default_access_log_dir(release_dir: &Path) -> PathBuf {
    release_dir.join(".release").join("logs").join("access")
}

fn rewrite_deploy_log_env_vars(release_dir: &Path, vars: &mut BTreeMap<String, String>) {
    let project_root = project_root_from_release(release_dir);
    let fallback = default_access_log_dir(release_dir);
    let fallback = fallback.canonicalize().unwrap_or(fallback);
    let fallback_s = fallback.display().to_string();
    let keys: Vec<String> = vars.keys().cloned().collect();
    for k in keys {
        if !is_log_directory_env_key(&k) {
            continue;
        }
        let v = vars.get(&k).cloned().unwrap_or_default();
        let vtrim = v.trim();
        let p = Path::new(vtrim);
        if p.is_absolute() && !p.starts_with(project_root) {
            vars.insert(k, fallback_s.clone());
        }
    }
}

/// Absolute `.release/logs` for generated wrapper exports (inherits into `[start].cmd`).
pub fn default_release_log_dir(release_dir: &Path) -> PathBuf {
    release_dir.join(".release").join("logs")
}

/// Default timeout for `[stop].cmd` and similar one-shot manifest commands.
pub const DEFAULT_MANIFEST_CMD_TIMEOUT: Duration = Duration::from_secs(60);

/// Default timeout for `[update].cmd` on the server after unpack.
pub const DEFAULT_UPDATE_CMD_TIMEOUT: Duration = Duration::from_secs(300);

/// Run a manifest command in `work_dir` with dotenv + `[env]` (blocking, with timeout).
pub fn run_manifest_cmd(
    work_dir: &Path,
    manifest: &PirateManifest,
    cmd: &str,
    timeout: Duration,
) -> Result<(), String> {
    let cmd = cmd.trim();
    if cmd.is_empty() {
        return Ok(());
    }
    if !work_dir.is_dir() {
        return Err(format!("work_dir not found: {}", work_dir.display()));
    }

    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg(cmd)
        .current_dir(work_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (k, v) in load_dotenv(work_dir, manifest) {
        command.env(k, v);
    }
    for (k, v) in &manifest.env {
        command.env(k, v);
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("spawn manifest cmd: {e}"))?;

    let stderr_handle = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = String::new();
            let _ = stderr.read_to_string(&mut buf);
            buf
        })
    });

    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr = stderr_handle
                    .map(|h| h.join().unwrap_or_default())
                    .unwrap_or_default();
                if status.success() {
                    return Ok(());
                }
                let code = status.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into());
                let tail = stderr.trim();
                if tail.is_empty() {
                    return Err(format!("manifest cmd exited with code {code}"));
                }
                return Err(format!("manifest cmd exited with code {code}: {tail}"));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "manifest cmd timed out after {}s",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("wait manifest cmd: {e}")),
        }
    }
}

/// Run `[update].cmd` in `release_dir` with deploy context env vars.
pub fn run_update_cmd(
    release_dir: &Path,
    project_root: &Path,
    manifest: &PirateManifest,
    previous_version: Option<&str>,
    prev_release_dir: Option<&Path>,
    timeout: Duration,
) -> Result<(), String> {
    let cmd = manifest.update.cmd.trim();
    if cmd.is_empty() {
        return Ok(());
    }
    run_manifest_cmd_with_extra_env(
        release_dir,
        manifest,
        cmd,
        timeout,
        update_cmd_env(project_root, release_dir, previous_version, prev_release_dir),
    )
}

fn update_cmd_env(
    project_root: &Path,
    release_dir: &Path,
    previous_version: Option<&str>,
    prev_release_dir: Option<&Path>,
) -> BTreeMap<String, String> {
    let mut env = BTreeMap::new();
    env.insert(
        "PIRATE_PROJECT_ROOT".to_string(),
        project_root.display().to_string(),
    );
    env.insert(
        "PIRATE_RELEASE_DIR".to_string(),
        release_dir.display().to_string(),
    );
    if let Some(v) = previous_version.filter(|s| !s.trim().is_empty()) {
        env.insert("PIRATE_PREV_VERSION".to_string(), v.to_string());
    }
    if let Some(p) = prev_release_dir {
        env.insert(
            "PIRATE_PREV_RELEASE_DIR".to_string(),
            p.display().to_string(),
        );
    }
    env
}

fn run_manifest_cmd_with_extra_env(
    work_dir: &Path,
    manifest: &PirateManifest,
    cmd: &str,
    timeout: Duration,
    extra_env: BTreeMap<String, String>,
) -> Result<(), String> {
    if cmd.trim().is_empty() {
        return Ok(());
    }
    if !work_dir.is_dir() {
        return Err(format!("work_dir not found: {}", work_dir.display()));
    }

    let mut command = std::process::Command::new("sh");
    command
        .arg("-c")
        .arg(cmd)
        .current_dir(work_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    for (k, v) in load_dotenv(work_dir, manifest) {
        command.env(k, v);
    }
    for (k, v) in &manifest.env {
        command.env(k, v);
    }
    for (k, v) in extra_env {
        command.env(k, v);
    }

    let mut child = command
        .spawn()
        .map_err(|e| format!("spawn update cmd: {e}"))?;

    let stderr_handle = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            use std::io::Read;
            let mut buf = String::new();
            let _ = stderr.read_to_string(&mut buf);
            buf
        })
    });

    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr = stderr_handle
                    .map(|h| h.join().unwrap_or_default())
                    .unwrap_or_default();
                if status.success() {
                    return Ok(());
                }
                let code = status.code().map(|c| c.to_string()).unwrap_or_else(|| "?".into());
                let tail = stderr.trim();
                if tail.is_empty() {
                    return Err(format!("update.cmd exited with code {code}"));
                }
                return Err(format!("update.cmd exited with code {code}: {tail}"));
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!("update.cmd timed out after {}s", timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("wait update cmd: {e}")),
        }
    }
}

/// Write `docker-compose.pirate.yml` next to project root for optional local services.
pub fn write_service_compose(
    project_root: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<()> {
    let s = &manifest.services;
    if !s.postgres && !s.redis && !s.mysql && !s.mongodb {
        return Ok(());
    }
    let mut lines: Vec<String> = vec!["services:".to_string()];
    if s.postgres {
        lines.push("  postgres:".to_string());
        lines.push("    image: postgres:16-alpine".to_string());
        lines.push("    environment:".to_string());
        lines.push("      POSTGRES_PASSWORD: pirate".to_string());
        lines.push("      POSTGRES_USER: pirate".to_string());
        lines.push("      POSTGRES_DB: pirate".to_string());
        lines.push("    ports:".to_string());
        lines.push("      - \"5432:5432\"".to_string());
    }
    if s.redis {
        lines.push("  redis:".to_string());
        lines.push("    image: redis:7-alpine".to_string());
        lines.push("    ports:".to_string());
        lines.push("      - \"6379:6379\"".to_string());
    }
    if s.mysql {
        lines.push("  mysql:".to_string());
        lines.push("    image: mysql:8".to_string());
        lines.push("    environment:".to_string());
        lines.push("      MYSQL_ROOT_PASSWORD: pirate".to_string());
        lines.push("      MYSQL_DATABASE: pirate".to_string());
        lines.push("    ports:".to_string());
        lines.push("      - \"3306:3306\"".to_string());
    }
    if s.mongodb {
        lines.push("  mongo:".to_string());
        lines.push("    image: mongo:7".to_string());
        lines.push("    ports:".to_string());
        lines.push("      - \"27017:27017\"".to_string());
    }
    let p = project_root.join("docker-compose.pirate.yml");
    std::fs::write(&p, lines.join("\n") + "\n")?;
    Ok(())
}

/// Result of writing a custom or generated nginx release snippet.
#[derive(Debug, Clone)]
pub struct NginxSnippetWriteResult {
    pub template_sha256: String,
    pub content_sha256: String,
    pub content: String,
}

/// Proxy snippet (nginx) — written to release for operator merge when
/// [`crate::nginx_snippet::should_write_nginx_release_snippet`] holds, or from a custom template
/// when `[proxy].nginx_conf_path` is set.
pub fn write_nginx_snippet(
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<Option<NginxSnippetWriteResult>> {
    if manifest.proxy.has_custom_nginx_template() {
        return write_custom_nginx_snippet(release_dir, manifest).map(Some);
    }
    if !crate::nginx_snippet::should_write_nginx_release_snippet(manifest) {
        return Ok(None);
    }
    let content = crate::nginx_snippet::nginx_release_snippet_content(manifest).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("nginx release snippet: {e}"),
        )
    })?;
    let content_sha256 = sha256_str(&content);
    std::fs::write(release_dir.join("pirate-nginx-snippet.conf"), &content)?;
    Ok(Some(NginxSnippetWriteResult {
        template_sha256: String::new(),
        content_sha256,
        content,
    }))
}

fn read_nginx_template_raw(
    project_root: &Path,
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<(String, PathBuf)> {
    let rel_fallback = release_dir.join(
        manifest
            .proxy
            .nginx_conf_path
            .trim()
            .trim_start_matches("./"),
    );
    if let Ok(joined) = resolve_nginx_conf_join(project_root, manifest) {
        if joined.is_file() {
            let raw = std::fs::read_to_string(&joined)?;
            return Ok((raw, joined));
        }
    }
    let raw = std::fs::read_to_string(&rel_fallback).map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("nginx template {}: {e}", rel_fallback.display()),
        )
    })?;
    Ok((raw, rel_fallback))
}

fn write_custom_nginx_snippet(
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<NginxSnippetWriteResult> {
    let project_root = release_dir
        .parent()
        .and_then(|p| p.parent())
        .ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid release_dir layout")
        })?;
    let version = release_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "release_dir has no version segment",
            )
        })?;
    let (raw, _template_path) = read_nginx_template_raw(project_root, release_dir, manifest)?;
    let template_sha256 = sha256_str(&raw);
    let domain = crate::pirate_project::manifest_nginx_primary_domain(manifest);
    let content = crate::nginx_template::substitute_nginx_template(
        &raw,
        project_root,
        version,
        domain.as_deref(),
    );
    let content_sha256 = sha256_str(&content);
    std::fs::write(release_dir.join("pirate-nginx-snippet.conf"), &content)?;
    Ok(NginxSnippetWriteResult {
        template_sha256,
        content_sha256,
        content,
    })
}

/// Merge dotenv file at [`crate::pirate_project::resolve_project_env_join`] into env map.
pub fn load_dotenv(project_root: &Path, manifest: &PirateManifest) -> BTreeMap<String, String> {
    let Ok(p) = crate::pirate_project::resolve_project_env_join(project_root, manifest) else {
        return BTreeMap::new();
    };
    let Ok(raw) = std::fs::read_to_string(&p) else {
        return BTreeMap::new();
    };
    parse_dotenv_lines(&raw)
}

fn parse_dotenv_lines(raw: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.insert(k.trim().to_string(), v.trim().trim_matches('"').to_string());
        }
    }
    out
}

/// Perform HTTP GET health check (blocking).
pub fn http_health_check(url: &str, timeout: Duration) -> bool {
    // Minimal TCP+HTTP without extra deps in deploy-core: use std::net for TCP only,
    // or return true if URL empty. For full HTTP we need reqwest or ureq — deploy-core stays light.
    // Parse host:port from http://127.0.0.1:3000/health
    let url = url.trim();
    if url.is_empty() {
        return false;
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let hostport = rest.split('/').next().unwrap_or("");
        if let Ok(stream) =
            std::net::TcpStream::connect_timeout(&parse_socket_addr(hostport), timeout)
        {
            drop(stream);
            return true;
        }
        return false;
    }
    false
}

fn parse_socket_addr(hostport: &str) -> std::net::SocketAddr {
    use std::net::ToSocketAddrs;
    hostport
        .to_socket_addrs()
        .ok()
        .and_then(|mut i| i.next())
        .unwrap_or_else(|| "127.0.0.1:3000".parse().unwrap())
}

pub fn health_url_from_manifest(manifest: &PirateManifest) -> String {
    let port = manifest.health.port;
    let path = if manifest.health.path.is_empty() {
        "/"
    } else {
        &manifest.health.path
    };
    format!("http://127.0.0.1:{}{}", port, path)
}

/// Whether PID is alive (Unix: `kill -0`).
pub fn is_process_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

fn read_pid_from_file(path: &Path) -> Option<u32> {
    let raw = std::fs::read_to_string(path).ok()?;
    let pid_str = raw.trim();
    if pid_str.is_empty() {
        return None;
    }
    pid_str.parse().ok().filter(|&p| p > 0)
}

fn daemon_pid_file_dirs(release_dir: &Path) -> Vec<PathBuf> {
    vec![
        release_dir.join(".release").join(".run"),
        release_dir.join(".run"),
    ]
}

/// First alive PID from `*.pid` files under `.release/.run` or `.run`.
pub fn detect_alive_daemon_pid(release_dir: &Path) -> Option<u32> {
    for dir in daemon_pid_file_dirs(release_dir) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("pid") {
                continue;
            }
            if let Some(pid) = read_pid_from_file(&path) {
                if is_process_alive(pid) {
                    return Some(pid);
                }
            }
        }
    }
    None
}

fn app_health_check_ok(release_dir: &Path) -> bool {
    let manifest_path = release_dir.join("pirate.toml");
    let Ok(manifest) = PirateManifest::read_file(&manifest_path) else {
        return false;
    };
    if manifest.health.port == 0 {
        return false;
    }
    let url = health_url_from_manifest(&manifest);
    let timeout_ms = manifest.health.timeout_ms.max(500);
    http_health_check(&url, Duration::from_millis(timeout_ms))
}

/// Kill processes recorded in `.release/.run/*.pid` (daemon-style `[start].cmd`).
pub fn kill_deploy_daemon_pids(release_dir: &Path) -> Vec<u32> {
    let mut targeted = Vec::new();
    for dir in daemon_pid_file_dirs(release_dir) {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("pid") {
                continue;
            }
            if let Some(pid) = read_pid_from_file(&path) {
                targeted.push(pid);
            }
            let _ = std::fs::remove_file(&path);
        }
    }
    targeted.sort_unstable();
    targeted.dedup();
    for pid in &targeted {
        if is_process_alive(*pid) {
            signal_pid(*pid, "-TERM");
        }
    }
    std::thread::sleep(Duration::from_millis(500));
    for pid in &targeted {
        if is_process_alive(*pid) {
            signal_pid(*pid, "-KILL");
        }
    }
    targeted
}

#[cfg(unix)]
fn signal_pid(pid: u32, sig: &str) {
    let _ = std::process::Command::new("kill")
        .args([sig, &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(not(unix))]
fn signal_pid(_pid: u32, _sig: &str) {}

/// Outcome when the managed wrapper exited but the app may daemonize (e.g. `run.sh start`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppRuntimeProbe {
    Stopped,
    Running { pid: Option<u32> },
}

/// Detect daemonized app after one-shot `[start].cmd` (pid files, then manifest health TCP).
pub fn probe_deployed_app_runtime(release_dir: &Path) -> AppRuntimeProbe {
    if let Some(pid) = detect_alive_daemon_pid(release_dir) {
        return AppRuntimeProbe::Running { pid: Some(pid) };
    }
    if app_health_check_ok(release_dir) {
        return AppRuntimeProbe::Running { pid: None };
    }
    AppRuntimeProbe::Stopped
}

fn release_layout(release_dir: &Path) -> std::io::Result<(&Path, &str)> {
    let project_root = release_dir.parent().and_then(|p| p.parent()).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid release_dir layout")
    })?;
    let version = release_dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "release_dir has no version segment",
            )
        })?;
    Ok((project_root, version))
}

fn env_files_for_substitution(release_dir: &Path, manifest: &PirateManifest) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(p) = resolve_project_env_join(release_dir, manifest) {
        paths.push(p);
    }
    let rel = manifest.project.effective_env_path_rel();
    let base = Path::new(&rel)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(".env");
    let secondary = release_dir.join(".release").join(base);
    if secondary.is_file() && !paths.iter().any(|p| p == &secondary) {
        paths.push(secondary);
    }
    paths
}

fn substitute_env_file_in_place(
    path: &Path,
    project_root: &Path,
    version: &str,
    domain: Option<&str>,
) -> std::io::Result<()> {
    let raw = std::fs::read_to_string(path)?;
    let out = crate::nginx_template::substitute_release_placeholders(
        &raw,
        project_root,
        version,
        domain,
    );
    if out != raw {
        std::fs::write(path, out)?;
    }
    Ok(())
}

/// Substitute `${PATH_PROJECT}`, `${VERSION}`, `${RELEASE_ROOT}`, and angle-bracket forms in
/// `[project].env_path` (and `.release/<basename>` when present) after unpack.
pub fn apply_release_env_substitution(
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<()> {
    let (project_root, version) = release_layout(release_dir)?;
    let domain = crate::pirate_project::manifest_nginx_primary_domain(manifest);
    for path in env_files_for_substitution(release_dir, manifest) {
        substitute_env_file_in_place(&path, project_root, version, domain.as_deref())?;
    }
    Ok(())
}

/// Ensure `pirate.toml` exists in release dir (copy from packed artifact).
pub fn ensure_manifest_in_release(
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<()> {
    let p = release_dir.join("pirate.toml");
    let s = manifest
        .to_toml_string()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
    std::fs::write(&p, s)
}

/// Create symlink at `[project].env_link` pointing to `[project].env_path` inside `release_dir`.
pub fn apply_release_env_link(release_dir: &Path, manifest: &PirateManifest) -> std::io::Result<()> {
    let Some(_) = manifest.project.effective_env_link_rel() else {
        return Ok(());
    };
    #[cfg(not(unix))]
    {
        let _ = release_dir;
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let env_path = match resolve_project_env_join(release_dir, manifest) {
            Ok(p) => p,
            Err(_) => return Ok(()),
        };
        if !env_path.is_file() {
            return Ok(());
        }
        let link_path = match resolve_project_env_link_join(release_dir, manifest) {
            Ok(p) => p,
            Err(_) => return Ok(()),
        };
        if let Some(parent) = link_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if link_path.exists() || link_path.symlink_metadata().is_ok() {
            let meta = link_path.symlink_metadata()?;
            if meta.is_dir() {
                std::fs::remove_dir_all(&link_path)?;
            } else {
                std::fs::remove_file(&link_path)?;
            }
        }
        let link_parent = link_path.parent().unwrap_or(release_dir);
        let rel_target = relative_path_from_to(link_parent, &env_path);
        symlink(&rel_target, &link_path)
    }
}

/// After unpack: apply sidecar manifest from upload metadata if `pirate.toml` missing.
pub fn apply_sidecar_manifest(
    release_dir: &Path,
    manifest: &PirateManifest,
) -> std::io::Result<Option<NginxSnippetWriteResult>> {
    apply_release_env_substitution(release_dir, manifest)?;
    rewrite_absolute_log_dirs_in_env_file(release_dir, manifest)?;
    apply_release_env_link(release_dir, manifest)?;
    let project_root = release_dir
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or(release_dir);
    ensure_runtime_writable_dirs(project_root, release_dir, manifest)?;
    generate_run_sh(release_dir, manifest)?;
    ensure_manifest_in_release(release_dir, manifest)?;
    let _ = write_service_compose(project_root, manifest);
    write_nginx_snippet(release_dir, manifest)
}

pub fn release_dir_for(project_root: &Path, version: &str) -> PathBuf {
    release_dir_for_version(project_root, version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pirate_project::PirateManifest;

    fn manifest_with_nginx_template() -> PirateManifest {
        PirateManifest::parse(
            r#"
[project]
name = "x"
version = "1"

[proxy]
type = "nginx-front"
nginx_conf_path = "./pirate-nginx-snippet.conf"
"#,
        )
        .expect("parse")
    }

    #[test]
    fn write_custom_nginx_snippet_substitutes_placeholders() {
        let pid = std::process::id();
        let project_root =
            std::env::temp_dir().join(format!("deploy-core-nginx-snippet-{pid}"));
        let _ = std::fs::remove_dir_all(&project_root);
        let release_dir = project_root.join("releases").join("0.2.0");
        std::fs::create_dir_all(&release_dir).unwrap();
        std::fs::write(
            release_dir.join("pirate-nginx-snippet.conf"),
            "root <PATH_PROJECT>/releases/<VERSION>/dist;",
        )
        .unwrap();
        let m = manifest_with_nginx_template();
        write_nginx_snippet(&release_dir, &m).unwrap();
        let out = std::fs::read_to_string(release_dir.join("pirate-nginx-snippet.conf")).unwrap();
        assert!(out.contains(&format!(
            "root {}/releases/0.2.0/dist;",
            project_root.display()
        )));
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn write_custom_nginx_snippet_substitutes_domain() {
        let pid = std::process::id();
        let project_root =
            std::env::temp_dir().join(format!("deploy-core-nginx-domain-{pid}"));
        let _ = std::fs::remove_dir_all(&project_root);
        let release_dir = project_root.join("releases").join("0.2.0");
        std::fs::create_dir_all(&release_dir).unwrap();
        std::fs::write(
            release_dir.join("pirate-nginx-snippet.conf"),
            "server_name <DOMAIN>;\nserver_name a<DOMAIN>;",
        )
        .unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
version = "1"
[network.access]
domain = "auth.example.com"
[proxy]
type = "nginx"
nginx_conf_path = "./pirate-nginx-snippet.conf"
"#,
        )
        .expect("parse");
        write_nginx_snippet(&release_dir, &m).unwrap();
        let out = std::fs::read_to_string(release_dir.join("pirate-nginx-snippet.conf")).unwrap();
        assert!(out.contains("server_name auth.example.com;"));
        assert!(out.contains("server_name aauth.example.com;"));
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn generate_run_sh_noop_for_nginx_front_without_start() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-runsh-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(&release_dir).unwrap();
        let m = manifest_with_nginx_template();
        generate_run_sh(&release_dir, &m).unwrap();
        let run = std::fs::read_to_string(release_dir.join("run.sh")).unwrap();
        assert!(run.contains("sleep 3600"));
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    #[test]
    fn generate_run_sh_exports_dotenv_without_shell_source() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-runsh-dotenv-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(&release_dir).unwrap();
        std::fs::write(
            release_dir.join(".env.prod"),
            "JWT_PRIVATE_KEY=-----BEGIN PRIVATE KEY-----\nDATABASE__URL=postgres://x\n",
        )
        .unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "AuthService"
env_path = "./.env.prod"
[start]
cmd = "cd .release && ./run.sh start"
"#,
        )
        .expect("parse");
        generate_run_sh(&release_dir, &m).unwrap();
        let run = std::fs::read_to_string(release_dir.join("run.sh")).unwrap();
        assert!(!run.contains(". ./.env.prod"));
        assert!(!run.contains("set -a"));
        assert!(run.contains("export JWT_PRIVATE_KEY='-----BEGIN PRIVATE KEY-----'"));
        assert!(run.contains("export DATABASE__URL='postgres://x'"));
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    #[test]
    fn generate_run_sh_exports_log_dir_for_start_cmd() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-runsh-logdir-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(release_dir.join(".release").join("logs")).unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
[start]
cmd = "cd .release && ./run.sh start"
"#,
        )
        .expect("parse");
        generate_run_sh(&release_dir, &m).unwrap();
        let run = std::fs::read_to_string(release_dir.join("run.sh")).unwrap();
        assert!(run.contains("export LOG_DIR='"));
        assert!(run.contains("/.release/logs'"));
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    #[test]
    fn generate_run_sh_env_section_overrides_dotenv() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-runsh-env-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(&release_dir).unwrap();
        std::fs::write(release_dir.join(".env"), "NODE_ENV=development\n").unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
[start]
cmd = "echo ok"
[env]
NODE_ENV = "production"
"#,
        )
        .expect("parse");
        generate_run_sh(&release_dir, &m).unwrap();
        let run = std::fs::read_to_string(release_dir.join("run.sh")).unwrap();
        assert!(run.contains("export NODE_ENV='production'"));
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    #[test]
    fn generate_run_sh_executes_with_pem_dotenv() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-runsh-exec-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(&release_dir).unwrap();
        std::fs::write(
            release_dir.join(".env.prod"),
            "JWT_PRIVATE_KEY=-----BEGIN PRIVATE KEY-----\nFLAG=1\n",
        )
        .unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "AuthService"
env_path = "./.env.prod"
[start]
cmd = "echo started"
"#,
        )
        .expect("parse");
        generate_run_sh(&release_dir, &m).unwrap();
        let out = std::process::Command::new("sh")
            .arg(release_dir.join("run.sh"))
            .output()
            .expect("run generated run.sh");
        assert!(
            out.status.success(),
            "run.sh failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("started"));
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    fn manifest_with_env_link() -> PirateManifest {
        PirateManifest::parse(
            r#"
[project]
name = "AuthService"
env_path = "./.env.prod"
env_link = ".release/.env"
"#,
        )
        .expect("parse")
    }

    #[test]
    fn apply_release_env_link_creates_symlink() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-env-link-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        std::fs::write(release_dir.join(".env.prod"), "DATABASE__URL=postgres://x\n").unwrap();
        let m = manifest_with_env_link();
        apply_release_env_link(&release_dir, &m).unwrap();
        let link = release_dir.join(".release/.env");
        #[cfg(unix)]
        {
            assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
            assert_eq!(
                std::fs::read_link(&link).unwrap(),
                std::path::PathBuf::from("../.env.prod")
            );
            assert_eq!(
                std::fs::read_to_string(&link).unwrap(),
                "DATABASE__URL=postgres://x\n"
            );
        }
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    #[test]
    fn apply_release_env_link_noop_when_env_link_empty() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-env-link-empty-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(&release_dir).unwrap();
        std::fs::write(release_dir.join(".env.prod"), "KEY=1\n").unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
env_path = "./.env.prod"
"#,
        )
        .expect("parse");
        apply_release_env_link(&release_dir, &m).unwrap();
        assert!(!release_dir.join(".release/.env").exists());
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    #[test]
    fn apply_release_env_link_skips_when_env_missing() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-env-link-missing-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        let m = manifest_with_env_link();
        apply_release_env_link(&release_dir, &m).unwrap();
        assert!(!release_dir.join(".release/.env").exists());
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    #[test]
    fn run_manifest_cmd_empty_is_noop() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("deploy-core-run-cmd-empty-{pid}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
"#,
        )
        .unwrap();
        run_manifest_cmd(&dir, &m, "", DEFAULT_MANIFEST_CMD_TIMEOUT).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn run_manifest_cmd_success_and_failure() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("deploy-core-run-cmd-{pid}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
"#,
        )
        .unwrap();
        run_manifest_cmd(&dir, &m, "echo ok", DEFAULT_MANIFEST_CMD_TIMEOUT).unwrap();
        let err = run_manifest_cmd(&dir, &m, "exit 7", DEFAULT_MANIFEST_CMD_TIMEOUT)
            .unwrap_err();
        assert!(err.contains("7"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_sidecar_manifest_applies_env_link() {
        let pid = std::process::id();
        let release_dir = std::env::temp_dir().join(format!("deploy-core-sidecar-env-link-{pid}"));
        let _ = std::fs::remove_dir_all(&release_dir);
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        std::fs::write(release_dir.join(".env.prod"), "REDIS__URL=redis://x\n").unwrap();
        let m = manifest_with_env_link();
        apply_sidecar_manifest(&release_dir, &m).unwrap();
        #[cfg(unix)]
        {
            let link = release_dir.join(".release/.env");
            assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
            assert_eq!(
                std::fs::read_to_string(&link).unwrap(),
                "REDIS__URL=redis://x\n"
            );
        }
        let _ = std::fs::remove_dir_all(&release_dir);
    }

    fn test_project_release_dir(tag: &str, version: &str) -> (PathBuf, PathBuf) {
        let project_root = std::env::temp_dir().join(format!(
            "deploy-core-env-sub-{tag}-{}-{}",
            std::process::id(),
            version
        ));
        let release_dir = project_root.join("releases").join(version);
        (project_root, release_dir)
    }

    #[test]
    fn apply_release_env_substitution_replaces_shell_placeholders() {
        let (project_root, release_dir) = test_project_release_dir("shell", "0.2.1");
        let _ = std::fs::remove_dir_all(&project_root);
        std::fs::create_dir_all(&release_dir).unwrap();
        std::fs::write(
            release_dir.join(".env.prod"),
            "MAIL_SERVICE_STAGE_DIR=${PATH_PROJECT}/releases/${VERSION}/.release/\n",
        )
        .unwrap();
        let m = manifest_with_env_link();
        apply_release_env_substitution(&release_dir, &m).unwrap();
        let out = std::fs::read_to_string(release_dir.join(".env.prod")).unwrap();
        assert!(out.contains(&format!(
            "MAIL_SERVICE_STAGE_DIR={}/releases/0.2.1/.release/\n",
            project_root.display()
        )));
        assert!(!out.contains("${PATH_PROJECT}"));
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn apply_release_env_substitution_updates_primary_and_release_copy() {
        let (project_root, release_dir) = test_project_release_dir("both", "0.2.1");
        let _ = std::fs::remove_dir_all(&project_root);
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        std::fs::write(
            release_dir.join(".env.prod"),
            "ROOT=${PATH_PROJECT}/releases/${VERSION}/.release/\n",
        )
        .unwrap();
        std::fs::write(
            release_dir.join(".release/.env.prod"),
            "STAGE=${PATH_PROJECT}/releases/${VERSION}/.release/\n",
        )
        .unwrap();
        let m = manifest_with_env_link();
        apply_release_env_substitution(&release_dir, &m).unwrap();
        let root_env = std::fs::read_to_string(release_dir.join(".env.prod")).unwrap();
        let stage_env = std::fs::read_to_string(release_dir.join(".release/.env.prod")).unwrap();
        let expected = format!(
            "{}/releases/0.2.1/.release/",
            project_root.display()
        );
        assert!(root_env.contains(&expected));
        assert!(stage_env.contains(&expected));
        assert!(!root_env.contains("${PATH_PROJECT}"));
        assert!(!stage_env.contains("${PATH_PROJECT}"));
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn apply_release_env_substitution_noop_without_placeholders() {
        let (project_root, release_dir) = test_project_release_dir("noop", "0.2.1");
        let _ = std::fs::remove_dir_all(&project_root);
        std::fs::create_dir_all(&release_dir).unwrap();
        let raw = "DATABASE__URL=postgres://x\nAPI_PORT=8000\n";
        std::fs::write(release_dir.join(".env.prod"), raw).unwrap();
        let m = manifest_with_env_link();
        apply_release_env_substitution(&release_dir, &m).unwrap();
        assert_eq!(
            std::fs::read_to_string(release_dir.join(".env.prod")).unwrap(),
            raw
        );
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn apply_sidecar_manifest_substitutes_env_before_env_link() {
        let (project_root, release_dir) = test_project_release_dir("sidecar", "0.2.1");
        let _ = std::fs::remove_dir_all(&project_root);
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        std::fs::write(
            release_dir.join(".env.prod"),
            "STAGE=${PATH_PROJECT}/releases/${VERSION}/.release/\n",
        )
        .unwrap();
        let m = manifest_with_env_link();
        apply_sidecar_manifest(&release_dir, &m).unwrap();
        let expected = format!(
            "STAGE={}/releases/0.2.1/.release/\n",
            project_root.display()
        );
        assert_eq!(
            std::fs::read_to_string(release_dir.join(".env.prod")).unwrap(),
            expected
        );
        #[cfg(unix)]
        {
            let link = release_dir.join(".release/.env");
            assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read_to_string(&link).unwrap(), expected);
        }
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn ensure_runtime_writable_dirs_creates_release_logs() {
        let pid = std::process::id();
        let project_root =
            std::env::temp_dir().join(format!("deploy-core-runtime-dirs-{pid}"));
        let _ = std::fs::remove_dir_all(&project_root);
        let release_dir = project_root.join("releases").join("0.1.1");
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "AuthService"
[build]
output_path = ".release"
[update.shared]
paths = ["data"]
link_into_release = [".release/data:data"]
"#,
        )
        .expect("parse");
        ensure_runtime_writable_dirs(&project_root, &release_dir, &m).unwrap();
        let logs = release_dir.join(".release").join("logs");
        assert!(logs.is_dir());
        let probe = logs.join("probe");
        std::fs::write(&probe, b"x").unwrap();
        let _ = std::fs::remove_file(probe);
        let shared_data = project_root.join("shared").join("data");
        assert!(shared_data.is_dir());
        let probe2 = shared_data.join("probe");
        std::fs::write(&probe2, b"x").unwrap();
        let _ = std::fs::remove_file(probe2);
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn detect_alive_daemon_pid_reads_backend_pid_file() {
        let pid = std::process::id();
        let project_root = std::env::temp_dir().join(format!("deploy-core-daemon-pid-{pid}"));
        let _ = std::fs::remove_dir_all(&project_root);
        let release_dir = project_root.join("releases").join("0.1.1");
        let run_dir = release_dir.join(".release").join(".run");
        std::fs::create_dir_all(&run_dir).unwrap();
        std::fs::write(run_dir.join("backend.pid"), format!("{pid}\n")).unwrap();
        assert_eq!(detect_alive_daemon_pid(&release_dir), Some(pid));
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn rewrite_absolute_log_dirs_in_env_file_rewrites_access_log_dir() {
        let pid = std::process::id();
        let project_root = std::env::temp_dir().join(format!("deploy-core-rewrite-env-{pid}"));
        let _ = std::fs::remove_dir_all(&project_root);
        let release_dir = project_root.join("releases").join("0.1.1");
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        std::fs::write(
            release_dir.join(".env.prod"),
            "ACCESS_LOG__ENABLED=true\nACCESS_LOG__DIR=/var/log/authservice\n",
        )
        .unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
env_path = "./.env.prod"
"#,
        )
        .expect("parse");
        rewrite_absolute_log_dirs_in_env_file(&release_dir, &m).unwrap();
        let out = std::fs::read_to_string(release_dir.join(".env.prod")).unwrap();
        assert!(out.contains("ACCESS_LOG__DIR=logs/access"));
        assert!(!out.contains("/var/log/authservice"));
        let _ = std::fs::remove_dir_all(&project_root);
    }

    #[test]
    fn log_dir_candidates_from_env_parses_server_log_dir() {
        let pid = std::process::id();
        let project_root = std::env::temp_dir().join(format!("deploy-core-log-env-{pid}"));
        let _ = std::fs::remove_dir_all(&project_root);
        let release_dir = project_root.join("releases").join("0.1.1");
        std::fs::create_dir_all(release_dir.join(".release")).unwrap();
        std::fs::write(
            release_dir.join(".env.prod"),
            "SERVER__LOG__DIR=logs\nSERVER__LOG__FILE=logs/app.log\n",
        )
        .unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
env_path = "./.env.prod"
"#,
        )
        .expect("parse");
        let dirs = log_dir_candidates_from_env(&release_dir, &m);
        assert!(
            dirs.iter().any(|p| p.ends_with(".release/logs")),
            "dirs: {:?}",
            dirs
        );
        let _ = std::fs::remove_dir_all(&project_root);
    }
}
