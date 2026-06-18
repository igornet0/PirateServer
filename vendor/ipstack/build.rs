use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| "unknown".to_string());

    if target_os == "windows" {
        let out_dir = PathBuf::from(std::env::var("OUT_DIR")?);
        let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());

        let Ok(cargo_target_dir) = extract_matching_parent_dir(&out_dir, &profile) else {
            println!("cargo:warning=Could not find target directory");
            return Ok(());
        };
        let crate_dir = get_wintun_crate_dir()?;

        let dll_path = get_wintun_bin_relative_path()?;
        let src_path = crate_dir.join(dll_path);

        let dst_path = cargo_target_dir.join("examples/wintun.dll");

        std::fs::copy(src_path, &dst_path)?;

        let file = std::fs::OpenOptions::new().write(true).open(&dst_path)?;
        file.set_modified(std::time::SystemTime::now())?;
    }
    Ok(())
}

fn extract_matching_parent_dir<P: AsRef<Path>>(path: P, match_name: &str) -> std::io::Result<PathBuf> {
    let target_dir = Path::new(path.as_ref())
        .ancestors()
        .find(|p| p.file_name().map(|n| *n == *match_name).unwrap_or(false))
        .ok_or(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("No parent directory matching '{match_name}'"),
        ))?;
    Ok(target_dir.to_path_buf())
}

fn get_wintun_bin_relative_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH")?;

    let dll_path = match target_arch.as_str() {
        "x86" => "wintun/bin/x86/wintun.dll",
        "x86_64" => "wintun/bin/amd64/wintun.dll",
        "arm" => "wintun/bin/arm/wintun.dll",
        "aarch64" => "wintun/bin/arm64/wintun.dll",
        _ => return Err("Unsupported architecture".into()),
    };

    Ok(dll_path.into())
}

fn get_wintun_crate_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    for crate_name in ["wintun-bindings", "wintun"] {
        if let Some(dir) = find_crate_in_registry(crate_name) {
            return Ok(dir);
        }
    }
    Err("wintun crate dir not found in CARGO_HOME registry (expected wintun-bindings or wintun)".into())
}

fn cargo_home() -> PathBuf {
    std::env::var("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|home| PathBuf::from(home).join(".cargo")))
        .unwrap_or_else(|_| PathBuf::from(".cargo"))
}

fn find_crate_in_registry(crate_name: &str) -> Option<PathBuf> {
    let registry = cargo_home().join("registry/src");
    let prefix = format!("{crate_name}-");
    let indexes = std::fs::read_dir(&registry).ok()?;
    for index in indexes.flatten() {
        if !index.file_type().ok()?.is_dir() {
            continue;
        }
        let crates = std::fs::read_dir(index.path()).ok()?;
        for entry in crates.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with(&prefix) {
                continue;
            }
            let manifest = entry.path().join("Cargo.toml");
            if manifest.is_file() {
                return Some(entry.path());
            }
        }
    }
    None
}
