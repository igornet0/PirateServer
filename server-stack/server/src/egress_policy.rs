//! Optional egress routing: RAW vs wire upstream based on `DEPLOY_EGRESS_POLICY_JSON`.

use serde::Deserialize;
use std::net::IpAddr;
use std::sync::OnceLock;
use wire_protocol::WireParams;

#[derive(Debug, Clone, Deserialize)]
struct EgressPolicyRule {
    #[serde(default)]
    match_cidr: Vec<String>,
    #[serde(default)]
    match_host: Vec<String>,
    #[serde(default)]
    match_host_suffix: Vec<String>,
    egress_mode: i32,
    wire_config_json: String,
}

#[derive(Debug, Clone)]
pub struct EgressOverride {
    pub wire_mode: i32,
    pub wire_params: WireParams,
}

fn policies() -> &'static Vec<EgressPolicyRule> {
    static CACHE: OnceLock<Vec<EgressPolicyRule>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let Ok(raw) = std::env::var("DEPLOY_EGRESS_POLICY_JSON") else {
            return Vec::new();
        };
        let t = raw.trim();
        if t.is_empty() {
            return Vec::new();
        }
        serde_json::from_str(t).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "DEPLOY_EGRESS_POLICY_JSON parse failed");
            Vec::new()
        })
    })
}

fn host_matches(rule: &EgressPolicyRule, host: &str) -> bool {
    let h = host.trim().to_ascii_lowercase();
    if h.is_empty() {
        return false;
    }
    for exact in &rule.match_host {
        if h == exact.trim().to_ascii_lowercase() {
            return true;
        }
    }
    for suf in &rule.match_host_suffix {
        let s = suf.trim().trim_start_matches('.').to_ascii_lowercase();
        if s.is_empty() {
            continue;
        }
        if h == s || h.ends_with(&format!(".{s}")) {
            return true;
        }
    }
    false
}

fn cidr_matches(rule: &EgressPolicyRule, host: &str) -> bool {
    let Ok(ip) = host.trim().parse::<IpAddr>() else {
        return false;
    };
    for cidr in &rule.match_cidr {
        let Ok(net) = cidr.trim().parse::<ipnet::IpNet>() else {
            continue;
        };
        if net.contains(&ip) {
            return true;
        }
    }
    false
}

/// First matching policy wins. Returns `None` for default RAW egress.
pub fn resolve_egress(host: &str, _port: u32) -> Option<EgressOverride> {
    for rule in policies() {
        if !host_matches(rule, host) && !cidr_matches(rule, host) {
            continue;
        }
        if rule.egress_mode == 0 {
            return None;
        }
        let wire_params = match WireParams::from_json(rule.wire_config_json.trim()) {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!(host = %host, error = %e, "egress policy wire_config_json invalid");
                continue;
            }
        };
        return Some(EgressOverride {
            wire_mode: rule.egress_mode,
            wire_params,
        });
    }
    None
}
