//! Host OS/ARCH tokens for `${OS}` / `${ARCH}` in `pirate.toml` command templates.

use crate::cmd_template::parse_cmd_placeholders;
use crate::pirate_project::PirateManifest;
use std::collections::BTreeMap;

/// Normalize deploy-server CPU arch to Pirate `${ARCH}` token.
///
/// - `x86_64`, `amd64` → `AMD64`
/// - `aarch64`, `arm64` → `ARM64`
/// - `i686`, `i386`, `x86` → `x86`
/// - `arm`, `armv7`, `armv7l` → `ARM`
pub fn normalize_deploy_arch(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "x86_64" | "amd64" | "x64" => "AMD64".to_string(),
        "aarch64" | "arm64" => "ARM64".to_string(),
        "i686" | "i386" | "x86" => "x86".to_string(),
        "arm" | "armv7" | "armv7l" | "armv6" => "ARM".to_string(),
        other if !other.is_empty() => other.to_ascii_uppercase(),
        _ => String::new(),
    }
}

/// Normalize deploy-server OS to Pirate `${OS}` token.
pub fn normalize_deploy_os(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "linux" => "LINUX".to_string(),
        "macos" | "darwin" => "MACOS".to_string(),
        "windows" => "WINDOWS".to_string(),
        other if !other.is_empty() => other.to_ascii_uppercase(),
        _ => String::new(),
    }
}

/// Lowercase make/docker arch token for `${LINUX_ARCH}` (e.g. Makefile `LINUX_ARCH=amd64`).
pub fn linux_arch_make_token(raw: &str) -> Option<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "x86_64" | "amd64" | "x64" => Some("amd64".to_string()),
        "aarch64" | "arm64" => Some("arm64".to_string()),
        _ => match normalize_deploy_arch(raw).as_str() {
            "AMD64" => Some("amd64".to_string()),
            "ARM64" => Some("arm64".to_string()),
            _ => None,
        },
    }
}

/// Build `${ARCH}` / `${OS}` defaults from raw platform strings (e.g. deploy-server host).
pub fn host_cmd_vars_from_platform(os: &str, arch: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let os = normalize_deploy_os(os);
    let arch_token = normalize_deploy_arch(arch);
    if !os.is_empty() {
        out.insert("OS".into(), os);
    }
    if !arch_token.is_empty() {
        out.insert("ARCH".into(), arch_token);
    }
    if let Some(linux_arch) = linux_arch_make_token(arch) {
        out.insert("LINUX_ARCH".into(), linux_arch);
    }
    out
}

/// Parse `GetServerStackInfo.manifest_json` (`os`, `arch` injected by deploy-server).
pub fn host_cmd_vars_from_stack_manifest_json(raw: Option<&str>) -> Option<BTreeMap<String, String>> {
    let raw = raw.filter(|s| !s.trim().is_empty())?;
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let os = val.get("os")?.as_str()?;
    let arch = val.get("arch")?.as_str()?;
    let vars = host_cmd_vars_from_platform(os, arch);
    if vars.is_empty() {
        None
    } else {
        Some(vars)
    }
}

/// Strings from manifest that may contain `${…}` placeholders.
pub fn manifest_strings_for_cmd_substitution(m: &PirateManifest) -> Vec<String> {
    let mut out = vec![
        m.build.cmd.clone(),
        m.test.cmd.clone(),
        m.start.cmd.clone(),
        m.stop.cmd.clone(),
        m.update.cmd.clone(),
    ];
    let op = m.build.output_path.trim();
    if !op.is_empty() {
        out.push(op.to_string());
    }
    out.extend(m.build.output_paths.iter().cloned());
    let uop = m.update.output_path.trim();
    if !uop.is_empty() {
        out.push(uop.to_string());
    }
    out.extend(m.update.output_paths.iter().cloned());
    out
}

/// True when any manifest string references `${ARCH}`, `${OS}`, or server-derived `${LINUX_ARCH}`.
pub fn strings_need_server_host_vars(parts: &[String]) -> bool {
    parts.iter().any(|s| {
        parse_cmd_placeholders(s)
            .iter()
            .any(|p| p.name == "ARCH" || p.name == "OS" || p.name == "LINUX_ARCH")
    })
}

pub fn manifest_needs_server_host_vars(m: &PirateManifest) -> bool {
    strings_need_server_host_vars(&manifest_strings_for_cmd_substitution(m))
}

/// Merge server defaults with explicit user values (user wins on conflict).
pub fn merge_cmd_vars(
    defaults: Option<&BTreeMap<String, String>>,
    user: Option<&BTreeMap<String, String>>,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(d) = defaults {
        out.extend(d.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    if let Some(u) = user {
        for (k, v) in u {
            out.insert(k.clone(), v.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_arch_maps_common_values() {
        assert_eq!(normalize_deploy_arch("x86_64"), "AMD64");
        assert_eq!(normalize_deploy_arch("amd64"), "AMD64");
        assert_eq!(normalize_deploy_arch("aarch64"), "ARM64");
        assert_eq!(normalize_deploy_arch("arm64"), "ARM64");
        assert_eq!(normalize_deploy_arch("i686"), "x86");
        assert_eq!(normalize_deploy_arch("armv7l"), "ARM");
    }

    #[test]
    fn normalize_os_maps_common_values() {
        assert_eq!(normalize_deploy_os("linux"), "LINUX");
        assert_eq!(normalize_deploy_os("macos"), "MACOS");
        assert_eq!(normalize_deploy_os("windows"), "WINDOWS");
    }

    #[test]
    fn stack_manifest_json_parses_os_arch() {
        let raw = r#"{"os":"linux","arch":"x86_64"}"#;
        let vars = host_cmd_vars_from_stack_manifest_json(Some(raw)).unwrap();
        assert_eq!(vars.get("OS").map(String::as_str), Some("LINUX"));
        assert_eq!(vars.get("ARCH").map(String::as_str), Some("AMD64"));
        assert_eq!(vars.get("LINUX_ARCH").map(String::as_str), Some("amd64"));
    }

    #[test]
    fn linux_arch_make_token_from_deploy_arch() {
        assert_eq!(linux_arch_make_token("x86_64").as_deref(), Some("amd64"));
        assert_eq!(linux_arch_make_token("AMD64").as_deref(), Some("amd64"));
        assert_eq!(linux_arch_make_token("aarch64").as_deref(), Some("arm64"));
        assert_eq!(linux_arch_make_token("ARM64").as_deref(), Some("arm64"));
    }
}
