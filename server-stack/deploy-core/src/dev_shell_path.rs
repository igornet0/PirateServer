//! PATH augmentation for GUI-launched subprocesses and minimal login environments.

use std::collections::BTreeMap;

/// Resolve `$HOME` when GUI apps inherit an empty or missing value (common on macOS).
pub fn effective_home_dir() -> Option<String> {
    if let Ok(h) = std::env::var("HOME") {
        let t = h.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    let user = std::env::var("USER")
        .ok()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())?;
    #[cfg(target_os = "macos")]
    {
        return Some(format!("/Users/{user}"));
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return Some(format!("/home/{user}"));
    }
    #[cfg(not(unix))]
    {
        let _ = user;
        None
    }
}

fn user_cargo_bin_dir() -> Option<String> {
    effective_home_dir().map(|h| {
        #[cfg(windows)]
        {
            format!("{h}\\.cargo\\bin")
        }
        #[cfg(not(windows))]
        {
            format!("{h}/.cargo/bin")
        }
    })
}

fn join_path_list(prefixes: &[String], base: &str) -> String {
    let sep = if cfg!(windows) { ";" } else { ":" };
    let mut out: Vec<&str> = prefixes.iter().map(String::as_str).collect();
    if !base.is_empty() {
        out.push(base);
    }
    out.join(sep)
}

/// Prepend common dev tool locations so `docker`, `npm`, `cargo`, etc. resolve when the parent
/// process inherited a stripped `PATH` (typical for Tauri / macOS GUI apps).
pub fn path_for_dev_shell() -> String {
    let base = std::env::var("PATH").unwrap_or_default();
    let mut prefixes: Vec<String> = Vec::new();
    if let Some(cargo_bin) = user_cargo_bin_dir() {
        prefixes.push(cargo_bin);
    }

    #[cfg(windows)]
    {
        prefixes.push(r"C:\Program Files\nodejs".into());
        prefixes.push(r"C:\Program Files (x86)\nodejs".into());
        return join_path_list(&prefixes, &base);
    }
    #[cfg(all(unix, target_os = "macos"))]
    {
        prefixes.push("/usr/local/bin".into());
        prefixes.push("/opt/homebrew/bin".into());
        prefixes.push("/opt/homebrew/sbin".into());
        prefixes.push("/Applications/Docker.app/Contents/Resources/bin".into());
        return join_path_list(&prefixes, &base);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        prefixes.push("/usr/local/bin".into());
        prefixes.push("/usr/bin".into());
        prefixes.push("/bin".into());
        return join_path_list(&prefixes, &base);
    }
}

/// `PATH` and `HOME` overrides for subprocesses spawned from Pirate Desktop / minimal shells.
pub fn dev_shell_env_overrides() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    out.insert("PATH".into(), path_for_dev_shell());
    if let Some(home) = effective_home_dir() {
        out.insert("HOME".into(), home);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_for_dev_shell_prepends_cargo_bin_when_home_set() {
        let prev_home = std::env::var("HOME").ok();
        let prev_path = std::env::var("PATH").ok();
        let home = "/tmp/pirate-dev-shell-test";
        std::env::set_var("HOME", home);
        std::env::set_var("PATH", "/usr/bin");
        let p = path_for_dev_shell();
        assert!(
            p.starts_with(&format!("{home}/.cargo/bin:")),
            "unexpected PATH: {p}"
        );
        if let Some(h) = prev_home {
            std::env::set_var("HOME", h);
        } else {
            std::env::remove_var("HOME");
        }
        if let Some(path) = prev_path {
            std::env::set_var("PATH", path);
        } else {
            std::env::remove_var("PATH");
        }
    }

    #[cfg(all(unix, target_os = "macos"))]
    #[test]
    fn effective_home_dir_falls_back_to_users_dir() {
        let prev_home = std::env::var("HOME").ok();
        let prev_user = std::env::var("USER").ok();
        std::env::set_var("HOME", "");
        std::env::set_var("USER", "pirate_test_user");
        assert_eq!(
            effective_home_dir().as_deref(),
            Some("/Users/pirate_test_user")
        );
        match prev_home {
            Some(h) => std::env::set_var("HOME", h),
            None => std::env::remove_var("HOME"),
        }
        match prev_user {
            Some(u) => std::env::set_var("USER", u),
            None => std::env::remove_var("USER"),
        }
    }
}
