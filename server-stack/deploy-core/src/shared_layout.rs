//! Persistent `shared/` layout and symlinks into release trees.

use crate::pirate_project::{parse_shared_link_spec, PirateManifest};
use std::path::Path;

#[cfg(unix)]
use std::os::unix::fs::symlink;

/// Create `shared/<name>` directories from `[update.shared].paths`.
pub fn ensure_shared_dirs(project_root: &Path, manifest: &PirateManifest) -> std::io::Result<()> {
    let base = crate::shared_dir(project_root);
    for name in &manifest.update.shared.paths {
        let t = name.trim();
        if t.is_empty() {
            continue;
        }
        let dir = base.join(t);
        std::fs::create_dir_all(&dir)?;
        chmod_shared_dir(&dir);
        let logs = dir.join("logs");
        std::fs::create_dir_all(&logs)?;
        chmod_shared_dir(&logs);
    }
    Ok(())
}

#[cfg(unix)]
fn chmod_shared_dir(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if path.is_dir() {
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
}

#[cfg(not(unix))]
fn chmod_shared_dir(_path: &Path) {}

/// Symlink `releases/<ver>/<release_rel>` → `../../shared/<shared_name>` per `[update.shared].link_into_release`.
pub fn apply_shared_links_into_release(
    project_root: &Path,
    release_dir: &Path,
    manifest: &PirateManifest,
) -> Result<(), String> {
    let shared_base = crate::shared_dir(project_root);
    for spec in &manifest.update.shared.link_into_release {
        let (release_rel, shared_name) = parse_shared_link_spec(spec)?;
        let shared_path = shared_base.join(&shared_name);
        std::fs::create_dir_all(&shared_path).map_err(|e| e.to_string())?;
        let link_path = release_dir.join(&release_rel);
        if let Some(parent) = link_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        remove_path_for_link(&link_path).map_err(|e| e.to_string())?;
        let rel_target = crate::pirate_project::relative_path_from_to(
            link_path.parent().unwrap_or(release_dir),
            &shared_path,
        );
        symlink_at(&rel_target, &link_path)?;
    }
    Ok(())
}

fn remove_path_for_link(path: &Path) -> std::io::Result<()> {
    if path.exists() || path.symlink_metadata().is_ok() {
        let meta = path.symlink_metadata()?;
        if meta.is_dir() && !meta.file_type().is_symlink() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn symlink_at(target: &Path, link: &Path) -> Result<(), String> {
    symlink(target, link).map_err(|e| format!("symlink {} -> {}: {e}", link.display(), target.display()))
}

#[cfg(not(unix))]
fn symlink_at(target: &Path, link: &Path) -> Result<(), String> {
    if link.exists() {
        let _ = std::fs::remove_file(link);
    }
    std::fs::copy(target, link)
        .map(|_| ())
        .map_err(|e| format!("copy shared into release (no symlink on this OS): {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pirate_project::PirateManifest;

    #[test]
    fn shared_links_created_under_release() {
        let root = std::env::temp_dir().join(format!("pirate-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let release_dir = root.join("releases").join("1.0.0");
        std::fs::create_dir_all(&release_dir).unwrap();
        let m = PirateManifest::parse(
            r#"
[project]
name = "x"
[update.shared]
paths = ["data"]
link_into_release = [".release/data:data"]
"#,
        )
        .unwrap();
        ensure_shared_dirs(&root, &m).unwrap();
        apply_shared_links_into_release(&root, &release_dir, &m).unwrap();
        let link = release_dir.join(".release/data");
        assert!(link.exists() || link.symlink_metadata().is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }
}
