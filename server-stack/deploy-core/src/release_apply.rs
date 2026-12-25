//! Apply a deploy artifact to `releases/<version>/` (merge/replace unpack, carry, update.cmd).

use crate::pirate_project::{PirateManifest, UpdateUnpackStrategy};
use crate::process_manager::{
    apply_sidecar_manifest, ensure_runtime_writable_dirs, run_update_cmd, NginxSnippetWriteResult,
    DEFAULT_UPDATE_CMD_TIMEOUT,
};
use crate::shared_layout::{apply_shared_links_into_release, ensure_shared_dirs};
use crate::{release_dir_for_version, releases_dir};
use std::path::{Component, Path};

/// Outcome of unpacking and applying a release (before stop/symlink/start).
pub struct ApplyReleaseOutcome {
    pub manifest: PirateManifest,
    pub nginx_snippet: Option<NginxSnippetWriteResult>,
}

/// Options for [`apply_release_artifact`].
pub struct ApplyReleaseOptions<'a> {
    pub project_root: &'a Path,
    pub version: &'a str,
    pub tar_path: &'a Path,
    pub manifest: &'a PirateManifest,
    pub previous_version: Option<&'a str>,
}

/// Unpack tarball into `releases/<version>/`, carry paths, sidecar, shared links, `[update].cmd`.
pub fn apply_release_artifact(opts: ApplyReleaseOptions<'_>) -> Result<ApplyReleaseOutcome, String> {
    opts.manifest.validate_update()?;
    ensure_shared_dirs(opts.project_root, opts.manifest)
        .map_err(|e| format!("shared dirs: {e}"))?;

    let release_dir = release_dir_for_version(opts.project_root, opts.version);
    std::fs::create_dir_all(releases_dir(opts.project_root))
        .map_err(|e| format!("releases dir: {e}"))?;

    let has_prev = opts
        .previous_version
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let strategy = opts.manifest.effective_unpack_strategy(has_prev);

    match strategy {
        UpdateUnpackStrategy::Replace => {
            if release_dir.exists() {
                std::fs::remove_dir_all(&release_dir).map_err(|e| e.to_string())?;
            }
            std::fs::create_dir_all(&release_dir).map_err(|e| e.to_string())?;
            unpack_tar_gz(opts.tar_path, &release_dir)?;
        }
        UpdateUnpackStrategy::Merge => {
            std::fs::create_dir_all(&release_dir).map_err(|e| e.to_string())?;
            unpack_tar_gz(opts.tar_path, &release_dir)?;
        }
    }

    // After unpack so `carry_overwrite` matches its docs: when false, keep files from the
    // new artifact; when true (or path absent in the new release), copy from previous.
    if let Some(prev_ver) = opts.previous_version.filter(|v| !v.trim().is_empty()) {
        let prev_dir = release_dir_for_version(opts.project_root, prev_ver);
        if prev_dir.is_dir() && !opts.manifest.update.carry_paths.is_empty() {
            copy_tree_selective(
                &prev_dir,
                &release_dir,
                &opts.manifest.update.carry_paths,
                opts.manifest.update.carry_overwrite,
            )?;
        }
    }

    ensure_run_sh_executable(&release_dir);

    let nginx_snippet = apply_sidecar_manifest(&release_dir, opts.manifest)
        .map_err(|e| e.to_string())?;

    apply_shared_links_into_release(opts.project_root, &release_dir, opts.manifest)?;

    ensure_runtime_writable_dirs(opts.project_root, &release_dir, opts.manifest)
        .map_err(|e| format!("runtime dirs: {e}"))?;

    let prev_dir = opts.previous_version.and_then(|v| {
        let t = v.trim();
        if t.is_empty() {
            None
        } else {
            Some(release_dir_for_version(opts.project_root, t))
        }
    });
    run_update_cmd(
        &release_dir,
        opts.project_root,
        opts.manifest,
        opts.previous_version,
        prev_dir.as_deref(),
        DEFAULT_UPDATE_CMD_TIMEOUT,
    )?;

    Ok(ApplyReleaseOutcome {
        manifest: opts.manifest.clone(),
        nginx_snippet,
    })
}

fn ensure_run_sh_executable(release_dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let run = release_dir.join("run.sh");
        if run.exists() {
            if let Ok(meta) = std::fs::metadata(&run) {
                let mut p = meta.permissions();
                p.set_mode(0o755);
                let _ = std::fs::set_permissions(&run, p);
            }
        }
    }
}

/// Copy relative paths from `src_root` into `dst_root`.
pub fn copy_tree_selective(
    src_root: &Path,
    dst_root: &Path,
    rel_paths: &[String],
    overwrite: bool,
) -> Result<(), String> {
    for rel in rel_paths {
        let t = rel.trim();
        if t.is_empty() {
            continue;
        }
        crate::pirate_project::validate_relative_project_path("update.carry_paths", t)?;
        let src = src_root.join(t);
        if !src.exists() {
            continue;
        }
        let dst = dst_root.join(t);
        copy_path_recursive(&src, &dst, overwrite)?;
    }
    Ok(())
}

fn copy_path_recursive(src: &Path, dst: &Path, overwrite: bool) -> Result<(), String> {
    if src.is_dir() {
        if !dst.exists() {
            std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        }
        for ent in std::fs::read_dir(src).map_err(|e| e.to_string())? {
            let ent = ent.map_err(|e| e.to_string())?;
            copy_path_recursive(&ent.path(), &dst.join(ent.file_name()), overwrite)?;
        }
        Ok(())
    } else if src.is_file() {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        if dst.exists() && !overwrite {
            return Ok(());
        }
        std::fs::copy(src, dst).map_err(|e| e.to_string())?;
        Ok(())
    } else {
        Ok(())
    }
}

pub fn unpack_tar_gz(src: &Path, dst: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::process::Command;
        std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
        match Command::new("tar")
            .arg("-xzf")
            .arg(src)
            .arg("-C")
            .arg(dst)
            .status()
        {
            Ok(st) if st.success() => return Ok(()),
            _ => {}
        }
    }
    unpack_tar_gz_rust(src, dst)
}

fn unpack_tar_gz_rust(src: &Path, dst: &Path) -> Result<(), String> {
    use flate2::read::GzDecoder;
    use std::fs::File;
    use tar::Archive;

    let file = File::open(src).map_err(|e| e.to_string())?;
    let dec = GzDecoder::new(file);
    let mut archive = Archive::new(dec);
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?;
        if path.components().any(|c| c == Component::ParentDir) {
            return Err("path traversal in tar entry".to_string());
        }
        entry.unpack_in(dst).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_unpack_keeps_extra_files() {
        let root = std::env::temp_dir().join(format!("pirate-merge-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let prev = root.join("releases").join("1.0.0");
        std::fs::create_dir_all(&prev).unwrap();
        std::fs::write(prev.join("keep.txt"), b"stay").unwrap();
        let new = root.join("releases").join("2.0.0");
        std::fs::create_dir_all(&new).unwrap();
        copy_tree_selective(&prev, &new, &["keep.txt".to_string()], false).unwrap();
        assert_eq!(
            std::fs::read_to_string(new.join("keep.txt")).unwrap(),
            "stay"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn carry_respects_overwrite_flag() {
        let root = std::env::temp_dir().join(format!("pirate-carry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let prev = root.join("prev");
        let new = root.join("new");
        std::fs::create_dir_all(&prev).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(prev.join("f.txt"), b"old").unwrap();
        std::fs::write(new.join("f.txt"), b"new").unwrap();
        copy_tree_selective(&prev, &new, &["f.txt".to_string()], false).unwrap();
        assert_eq!(std::fs::read_to_string(new.join("f.txt")).unwrap(), "new");
        copy_tree_selective(&prev, &new, &["f.txt".to_string()], true).unwrap();
        assert_eq!(std::fs::read_to_string(new.join("f.txt")).unwrap(), "old");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn carry_fills_missing_paths_after_unpack_semantics() {
        let root = std::env::temp_dir().join(format!("pirate-carry-miss-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let prev = root.join("prev");
        let new = root.join("new");
        std::fs::create_dir_all(prev.join("keys")).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(prev.join("keys/secret.pem"), b"k").unwrap();
        // New release has no keys/ — carry should add it even with overwrite=false.
        copy_tree_selective(&prev, &new, &["keys".to_string()], false).unwrap();
        assert_eq!(
            std::fs::read_to_string(new.join("keys/secret.pem")).unwrap(),
            "k"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
