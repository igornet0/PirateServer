//! Stage sing-box into `bundled/cli/sing-box` for Tauri bundle.resources.

use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let cli_dir = manifest_dir.join("bundled/cli");
    let _ = std::fs::create_dir_all(&cli_dir);

    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".to_string());
    stage_singbox_binary(&cli_dir.join("sing-box"), profile == "release");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", cli_dir.join("sing-box").display());
    tauri_build::build();
}

fn stage_singbox_binary(dest: &Path, release: bool) {
    if dest.is_file() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(m) = std::fs::metadata(dest) {
                let mut p = m.permissions();
                p.set_mode(0o755);
                let _ = std::fs::set_permissions(dest, p);
            }
        }
        return;
    }
    let msg = "sing-box not in bundled/cli/sing-box; run: ./scripts/fetch-sing-box.sh";
    if release {
        eprintln!("error: {msg}");
        std::process::exit(1);
    }
    println!("cargo:warning={msg}");
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !dest.exists() {
        let _ = std::fs::write(dest, []);
    }
}
