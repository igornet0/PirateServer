//! Resolve project root from current working directory.

use std::path::{Path, PathBuf};

/// Current directory must contain `pirate.toml`.
pub fn require_project_root() -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|e| format!("current directory: {e}"))?;
    require_project_root_at(&cwd)
}

/// `dir` must contain `pirate.toml`.
pub fn require_project_root_at(dir: &Path) -> Result<PathBuf, String> {
    let pirate = dir.join("pirate.toml");
    if !pirate.is_file() {
        return Err(format!(
            "pirate.toml not found in {}; cd into project root",
            dir.display()
        ));
    }
    dir.canonicalize()
        .map_err(|e| format!("cannot resolve {}: {e}", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn require_project_root_at_ok() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("deploy-client-project-root-{pid}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("pirate.toml"), "[project]\nname = \"x\"\n").unwrap();
        let root = require_project_root_at(&dir).unwrap();
        assert!(root.join("pirate.toml").is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn require_project_root_at_missing_toml() {
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("deploy-client-no-toml-{pid}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(require_project_root_at(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
