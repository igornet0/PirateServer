use std::path::PathBuf;
use std::sync::OnceLock;

static MOBILE_CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn set_mobile_config_dir(path: PathBuf) {
    let _ = MOBILE_CONFIG_DIR.set(path.clone());
    std::env::set_var("PIRATE_CLIENT_CONFIG_DIR", &path);
}

pub fn mobile_config_dir() -> Option<PathBuf> {
    if let Some(p) = MOBILE_CONFIG_DIR.get() {
        return Some(p.clone());
    }
    if let Ok(v) = std::env::var("PIRATE_CLIENT_CONFIG_DIR") {
        let t = v.trim();
        if !t.is_empty() {
            return Some(PathBuf::from(t));
        }
    }
    #[cfg(target_os = "ios")]
    {
        // App Group container — set by host app before tunnel start.
        return std::env::var("PIRATE_IOS_APP_GROUP_CONTAINER")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|s| PathBuf::from(s).join("pirate-client"));
    }
    #[cfg(target_os = "android")]
    {
        return std::env::var("PIRATE_ANDROID_DATA_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|s| PathBuf::from(s).join("pirate-client"));
    }
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        vpn_client::config::config_dir()
    }
}
