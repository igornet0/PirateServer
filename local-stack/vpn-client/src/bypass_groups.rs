//! Typed bypass (direct / split-tunnel) rules and built-in rule groups.

use crate::default_rules::{merge_route_hints, HostRuleSet, RouteHints};
use serde::{Deserialize, Serialize};

/// Rule type for direct bypass (`pass` / split-tunnel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BypassRuleType {
    /// Exact host match only (`github.com`).
    Domain,
    /// Registrable domain + all subdomains (`github.com` → `*.github.com`).
    DomainSuffix,
    /// Glob pattern (`*.docker.io`).
    Wildcard,
    /// Single IPv4/IPv6 literal.
    Ip,
    /// IPv4/IPv6 CIDR (`140.82.112.0/20`).
    Cidr,
    /// Process name (sing-box TUN routing only: `docker`, `cargo`, …).
    Process,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BypassRule {
    #[serde(rename = "type")]
    pub rule_type: BypassRuleType,
    pub value: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BypassGroupsSettings {
    /// Enabled built-in groups: `developer`, `ai`, `linux`, `cloudflare`.
    #[serde(default)]
    pub enabled_groups: Vec<String>,
    /// User-defined rules merged after group rules.
    #[serde(default)]
    pub custom_rules: Vec<BypassRule>,
}

impl BypassGroupsSettings {
    pub fn has_enabled(&self) -> bool {
        !self.enabled_groups.is_empty() || !self.custom_rules.is_empty()
    }
}

/// Built-in group metadata for UI.
#[derive(Debug, Clone, Copy)]
pub struct BypassGroupInfo {
    pub id: &'static str,
    pub label_en: &'static str,
    pub label_ru: &'static str,
}

pub const BYPASS_GROUP_INFOS: &[BypassGroupInfo] = &[
    BypassGroupInfo {
        id: "developer",
        label_en: "Developer Mode",
        label_ru: "Режим разработчика",
    },
    BypassGroupInfo {
        id: "ai",
        label_en: "AI services",
        label_ru: "AI-сервисы",
    },
    BypassGroupInfo {
        id: "linux",
        label_en: "Linux mirrors",
        label_ru: "Linux-зеркала",
    },
    BypassGroupInfo {
        id: "cloudflare",
        label_en: "Cloudflare",
        label_ru: "Cloudflare",
    },
];

fn domain_suffix(v: &str) -> BypassRule {
    BypassRule {
        rule_type: BypassRuleType::DomainSuffix,
        value: v.into(),
    }
}

fn domain(v: &str) -> BypassRule {
    BypassRule {
        rule_type: BypassRuleType::Domain,
        value: v.into(),
    }
}

fn wildcard(v: &str) -> BypassRule {
    BypassRule {
        rule_type: BypassRuleType::Wildcard,
        value: v.into(),
    }
}

fn cidr(v: &str) -> BypassRule {
    BypassRule {
        rule_type: BypassRuleType::Cidr,
        value: v.into(),
    }
}

fn process(v: &str) -> BypassRule {
    BypassRule {
        rule_type: BypassRuleType::Process,
        value: v.into(),
    }
}

fn developer_rules() -> Vec<BypassRule> {
    vec![
        // GitHub
        domain("github.com"),
        domain_suffix("github.com"),
        domain_suffix("githubusercontent.com"),
        domain_suffix("githubassets.com"),
        domain_suffix("github.io"),
        cidr("140.82.112.0/20"),
        // Docker
        domain_suffix("docker.com"),
        wildcard("*.docker.io"),
        domain_suffix("dockerusercontent.com"),
        process("docker"),
        // Debian
        domain_suffix("debian.org"),
        // Ubuntu
        domain_suffix("ubuntu.com"),
        domain_suffix("launchpad.net"),
        // Rust
        domain_suffix("rust-lang.org"),
        domain("crates.io"),
        domain_suffix("crates.io"),
        domain("docs.rs"),
        process("cargo"),
        process("rustc"),
        // Python
        domain_suffix("python.org"),
        domain("pypi.org"),
        domain_suffix("pythonhosted.org"),
        // Node.js
        domain_suffix("npmjs.com"),
        domain("registry.npmjs.org"),
        domain_suffix("nodejs.org"),
        process("npm"),
        process("node"),
        // Go
        domain_suffix("golang.org"),
        domain("go.dev"),
        domain_suffix("proxy.golang.org"),
        domain_suffix("sum.golang.org"),
        // Cursor
        domain_suffix("cursor.com"),
        domain_suffix("cursor.sh"),
        // Misc dev tools
        process("git"),
    ]
}

fn ai_rules() -> Vec<BypassRule> {
    vec![
        domain_suffix("openai.com"),
        domain_suffix("anthropic.com"),
        domain("api.anthropic.com"),
        domain_suffix("deepseek.com"),
        domain("api.deepseek.com"),
        domain_suffix("huggingface.co"),
        domain("hf.co"),
    ]
}

fn linux_rules() -> Vec<BypassRule> {
    vec![
        domain_suffix("debian.org"),
        domain_suffix("ubuntu.com"),
        domain_suffix("kernel.org"),
    ]
}

fn cloudflare_rules() -> Vec<BypassRule> {
    vec![
        domain_suffix("cloudflare.com"),
        domain("cloudflare-dns.com"),
    ]
}

static DEVELOPER_RULES: std::sync::OnceLock<Vec<BypassRule>> = std::sync::OnceLock::new();
static AI_RULES: std::sync::OnceLock<Vec<BypassRule>> = std::sync::OnceLock::new();
static LINUX_RULES: std::sync::OnceLock<Vec<BypassRule>> = std::sync::OnceLock::new();
static CLOUDFLARE_RULES: std::sync::OnceLock<Vec<BypassRule>> = std::sync::OnceLock::new();

pub fn group_rules(group_id: &str) -> Option<&'static [BypassRule]> {
    match group_id.trim().to_ascii_lowercase().as_str() {
        "developer" => Some(DEVELOPER_RULES.get_or_init(developer_rules)),
        "ai" => Some(AI_RULES.get_or_init(ai_rules)),
        "linux" => Some(LINUX_RULES.get_or_init(linux_rules)),
        "cloudflare" => Some(CLOUDFLARE_RULES.get_or_init(cloudflare_rules)),
        _ => None,
    }
}

fn normalize_host_value(v: &str) -> String {
    v.trim()
        .trim_start_matches('.')
        .trim_end_matches('.')
        .to_ascii_lowercase()
}

/// Flat strings for [`HostRuleSet`] / `pass_extra` compatibility.
pub fn rule_to_pass_strings(rule: &BypassRule) -> Result<Vec<String>, String> {
    let v = rule.value.trim();
    if v.is_empty() {
        return Err("empty bypass rule value".into());
    }
    match rule.rule_type {
        BypassRuleType::Domain => Ok(vec![normalize_host_value(v)]),
        BypassRuleType::DomainSuffix => {
            let h = normalize_host_value(v);
            Ok(vec![format!("*.{h}"), h])
        }
        BypassRuleType::Wildcard => Ok(vec![v.to_string()]),
        BypassRuleType::Ip | BypassRuleType::Cidr => Ok(vec![v.to_string()]),
        BypassRuleType::Process => Ok(vec![]),
    }
}

/// sing-box route hints for one rule.
pub fn rule_to_route_hints(rule: &BypassRule) -> Result<RouteHints, String> {
    let v = rule.value.trim();
    if v.is_empty() {
        return Err("empty bypass rule value".into());
    }
    let mut hints = RouteHints::default();
    match rule.rule_type {
        BypassRuleType::Domain => {
            hints.domains.push(normalize_host_value(v));
        }
        BypassRuleType::DomainSuffix => {
            let h = normalize_host_value(v);
            hints.domain_suffixes.push(format!(".{h}"));
        }
        BypassRuleType::Wildcard => {
            if v.starts_with("*.") {
                hints.domain_suffixes.push(v[1..].to_string());
            } else if v.contains('*') {
                let kw = v.trim_start_matches('*').to_string();
                if !kw.is_empty() {
                    hints.domain_keywords.push(kw);
                }
            } else {
                hints.domains.push(normalize_host_value(v));
            }
        }
        BypassRuleType::Ip => match v.parse::<std::net::IpAddr>() {
            Ok(std::net::IpAddr::V4(v4)) => hints.ip_cidr.push(format!("{v4}/32")),
            Ok(std::net::IpAddr::V6(v6)) => hints.ip_cidr.push(format!("{v6}/128")),
            Err(_) => return Err(format!("invalid IP: {v}")),
        },
        BypassRuleType::Cidr => {
            v.parse::<ipnet::IpNet>()
                .map_err(|_| format!("invalid CIDR: {v}"))?;
            hints.ip_cidr.push(v.to_string());
        }
        BypassRuleType::Process => {
            hints.process_names.push(v.to_string());
        }
    }
    Ok(hints)
}

pub fn collect_enabled_rules(settings: &BypassGroupsSettings) -> Result<Vec<BypassRule>, String> {
    let mut out = Vec::new();
    for gid in &settings.enabled_groups {
        let id = gid.trim();
        if id.is_empty() {
            continue;
        }
        let rules = group_rules(id).ok_or_else(|| format!("unknown bypass group: {id}"))?;
        out.extend(rules.iter().cloned());
    }
    out.extend(settings.custom_rules.iter().cloned());
    Ok(out)
}

pub fn compile_bypass_groups(settings: &BypassGroupsSettings) -> Result<(HostRuleSet, RouteHints), String> {
    let rules = collect_enabled_rules(settings)?;
    let mut lines = Vec::new();
    let mut hints = RouteHints::default();
    for rule in &rules {
        lines.extend(rule_to_pass_strings(rule)?);
        merge_route_hints(&mut hints, &rule_to_route_hints(rule)?);
    }
    let set = HostRuleSet::compile_from_strings(&lines)?;
    Ok((set, hints))
}

pub fn apply_bypass_groups(
    compiled: &mut crate::default_rules::CompiledDefaultRules,
    settings: &BypassGroupsSettings,
) -> Result<(), String> {
    if !settings.has_enabled() {
        return Ok(());
    }
    let (set, hints) = compile_bypass_groups(settings)?;
    compiled.pass_extra.absorb(set);
    merge_route_hints(&mut compiled.pass_route, &hints);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_suffix_matches_subdomains() {
        let lines = rule_to_pass_strings(&domain_suffix("github.com")).unwrap();
        let set = HostRuleSet::compile_from_strings(&lines).unwrap();
        assert!(set.matches_host("github.com"));
        assert!(set.matches_host("api.github.com"));
        assert!(!set.matches_host("notgithub.com"));
    }

    #[test]
    fn domain_exact_only() {
        let lines = rule_to_pass_strings(&domain("github.com")).unwrap();
        let set = HostRuleSet::compile_from_strings(&lines).unwrap();
        assert!(set.matches_host("github.com"));
        assert!(!set.matches_host("api.github.com"));
    }

    #[test]
    fn developer_group_compiles() {
        let settings = BypassGroupsSettings {
            enabled_groups: vec!["developer".into()],
            ..Default::default()
        };
        let (set, hints) = compile_bypass_groups(&settings).unwrap();
        assert!(set.matches_host("registry-1.docker.io"));
        assert!(set.matches_host("crates.io"));
        assert!(hints.process_names.iter().any(|p| p == "docker"));
    }

    #[test]
    fn unknown_group_errors() {
        let settings = BypassGroupsSettings {
            enabled_groups: vec!["nope".into()],
            ..Default::default()
        };
        assert!(compile_bypass_groups(&settings).is_err());
    }
}
