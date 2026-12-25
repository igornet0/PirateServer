use deploy_core::pirate_project::PirateManifest;
use deploy_core::process_manager;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceCommandsView {
    pub build_cmd: String,
    pub build_output_path: String,
    pub test_cmd: String,
    pub start_cmd: String,
    pub stop_cmd: String,
    pub update_cmd: String,
    pub update_output_path: String,
    pub env_path: String,
    pub env_link: String,
    /// `merge` | `replace` | empty (auto).
    pub update_strategy: String,
    /// Relative paths/folders copied from previous release into the new one.
    pub carry_paths: Vec<String>,
    pub carry_overwrite: bool,
    /// Persistent dirs under `{project_root}/shared/`.
    pub shared_paths: Vec<String>,
    /// Symlinks: `"release_rel:shared_name"` (e.g. `keys:keys` or `.release/data:data`).
    pub shared_link_into_release: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveServiceCommandsInput {
    pub build_cmd: String,
    pub build_output_path: String,
    pub test_cmd: String,
    pub start_cmd: String,
    pub stop_cmd: String,
    pub update_cmd: String,
    pub update_output_path: String,
    pub env_path: String,
    pub env_link: String,
    #[serde(default)]
    pub update_strategy: String,
    #[serde(default)]
    pub carry_paths: Vec<String>,
    #[serde(default)]
    pub carry_overwrite: bool,
    #[serde(default)]
    pub shared_paths: Vec<String>,
    #[serde(default)]
    pub shared_link_into_release: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratedRunShPreview {
    pub content: String,
}

fn normalize_path_list(items: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in items {
        for line in raw.split(|c| c == '\n' || c == ',') {
            let t = line.trim().trim_matches(|c| c == '"' || c == '\'');
            if t.is_empty() {
                continue;
            }
            if !out.iter().any(|x| x == t) {
                out.push(t.to_string());
            }
        }
    }
    out
}

pub fn read_project_service_commands(directory: PathBuf) -> Result<ServiceCommandsView, String> {
    let manifest_path = directory.join("pirate.toml");
    let m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    Ok(ServiceCommandsView {
        build_cmd: m.build.cmd,
        build_output_path: m.build.output_path,
        test_cmd: m.test.cmd,
        start_cmd: m.start.cmd,
        stop_cmd: m.stop.cmd,
        update_cmd: m.update.cmd,
        update_output_path: m.update.output_path,
        env_path: m.project.effective_env_path_rel(),
        env_link: m.project.env_link.clone(),
        update_strategy: m.update.strategy.clone(),
        carry_paths: m.update.carry_paths.clone(),
        carry_overwrite: m.update.carry_overwrite,
        shared_paths: m.update.shared.paths.clone(),
        shared_link_into_release: m.update.shared.link_into_release.clone(),
    })
}

pub fn save_project_service_commands(
    directory: PathBuf,
    input: SaveServiceCommandsInput,
) -> Result<(), String> {
    let manifest_path = directory.join("pirate.toml");
    let mut m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;

    m.build.cmd = input.build_cmd;
    m.build.output_path = input.build_output_path;
    m.test.cmd = input.test_cmd;
    m.start.cmd = input.start_cmd;
    m.stop.cmd = input.stop_cmd;
    m.update.cmd = input.update_cmd;
    m.update.output_path = input.update_output_path;
    m.project.env_path = input.env_path;
    m.project.env_link = input.env_link;
    m.update.strategy = input.update_strategy.trim().to_string();
    m.update.carry_paths = normalize_path_list(&input.carry_paths);
    m.update.carry_overwrite = input.carry_overwrite;
    m.update.shared.paths = normalize_path_list(&input.shared_paths);
    m.update.shared.link_into_release = normalize_path_list(&input.shared_link_into_release);

    m.validate_update()
        .map_err(|e| format!("invalid [update] / [update.shared]: {e}"))?;

    let s = m
        .to_toml_string()
        .map_err(|e| format!("serialize pirate.toml: {e}"))?;
    std::fs::write(&manifest_path, s)
        .map_err(|e| format!("write {}: {e}", manifest_path.display()))
}

pub fn preview_generated_run_sh(directory: PathBuf) -> Result<GeneratedRunShPreview, String> {
    let manifest_path = directory.join("pirate.toml");
    let m = PirateManifest::read_file(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;

    let pid = std::process::id();
    let release_dir = std::env::temp_dir().join(format!("pirate-runsh-preview-{pid}"));
    let _ = std::fs::remove_dir_all(&release_dir);
    std::fs::create_dir_all(&release_dir).map_err(|e| format!("mkdir preview dir: {e}"))?;

    if let Ok(env_path) = deploy_core::pirate_project::resolve_project_env_join(&directory, &m) {
        if env_path.is_file() {
            let rel = m.project.effective_env_path_rel();
            let dest = release_dir.join(&rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("mkdir env parent: {e}"))?;
            }
            std::fs::copy(&env_path, &dest).map_err(|e| format!("copy env for preview: {e}"))?;
        }
    }

    process_manager::generate_run_sh(&release_dir, &m)
        .map_err(|e| format!("generate run.sh preview: {e}"))?;
    let content = std::fs::read_to_string(release_dir.join("run.sh"))
        .map_err(|e| format!("read preview run.sh: {e}"))?;
    let _ = std::fs::remove_dir_all(&release_dir);

    Ok(GeneratedRunShPreview { content })
}
