//! Xray routing rules from `policy_json.client_settings` (mirrors vpn-client bundle semantics).

use serde_json::{json, Value};

const BUNDLED_ANTI_ADW: &str = include_str!("../../default-rules/anti-adw.json");
const BUNDLED_RU_FULL: &str = include_str!("../../default-rules/ru-full.json");
const BUNDLED_RU_BLOCK_DOMAIN: &str = include_str!("../../default-rules/ru-block-domain.json");

#[derive(Debug, Clone, Default)]
pub struct XrayRoutingPlan {
    pub rules: Vec<Value>,
    pub needs_blackhole: bool,
    /// Catch-all outbound tag when no earlier rule matches.
    pub default_outbound: &'static str,
}

#[derive(Debug, Default)]
struct DefaultRulesPaths {
    block_json: Option<String>,
    pass_json: Option<String>,
    our_json: Option<String>,
    our_extra: Vec<String>,
    pass_extra: Vec<String>,
}

fn parse_default_rules_paths(policy_json: &str) -> DefaultRulesPaths {
    let Ok(root) = serde_json::from_str::<Value>(policy_json) else {
        return DefaultRulesPaths::default();
    };
    let Some(cs) = root.get("client_settings") else {
        return DefaultRulesPaths::default();
    };
    let Some(dr) = cs.get("default_rules").and_then(|v| v.as_object()) else {
        return DefaultRulesPaths::default();
    };
    DefaultRulesPaths {
        block_json: dr.get("block_json").and_then(|v| v.as_str()).map(str::to_string),
        pass_json: dr.get("pass_json").and_then(|v| v.as_str()).map(str::to_string),
        our_json: dr.get("our_json").and_then(|v| v.as_str()).map(str::to_string),
        our_extra: dr
            .get("our_extra")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
        pass_extra: dr
            .get("pass_extra")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn bundled_raw(bundle_ref: &str) -> Option<&'static str> {
    match bundle_ref {
        "@anti-adw" => Some(BUNDLED_ANTI_ADW),
        "@ru-full" => Some(BUNDLED_RU_FULL),
        "@ru-block-domain" => Some(BUNDLED_RU_BLOCK_DOMAIN),
        _ => None,
    }
}

fn string_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn load_block_lists(bundle_ref: &str) -> (Vec<String>, Vec<String>) {
    let Some(raw) = bundled_raw(bundle_ref) else {
        return (vec![], vec![]);
    };
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return (vec![], vec![]);
    };
    (
        string_list(&v, "domains_block"),
        string_list(&v, "domain_patterns_block"),
    )
}

fn load_pass_lists(bundle_ref: &str) -> (Vec<String>, Vec<String>) {
    let Some(raw) = bundled_raw(bundle_ref) else {
        return (vec![], vec![]);
    };
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return (vec![], vec![]);
    };
    (
        string_list(&v, "domains_pass"),
        string_list(&v, "domain_patterns_pass"),
    )
}

fn load_our_lists(bundle_ref: &str) -> (Vec<String>, Vec<String>) {
    let Some(raw) = bundled_raw(bundle_ref) else {
        return (vec![], vec![]);
    };
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return (vec![], vec![]);
    };
    (
        string_list(&v, "domains_our"),
        string_list(&v, "domain_patterns_our"),
    )
}

/// Convert a host or glob pattern to Xray `domain` matcher strings.
pub fn host_pattern_to_xray_domains(entry: &str) -> Vec<String> {
    let s = entry.trim();
    if s.is_empty() {
        return vec![];
    }
    if s.contains('*') {
        if let Some(re) = glob_to_xray_regexp(s) {
            return vec![format!("regexp:{re}")];
        }
        return vec![];
    }
    vec![format!("domain:{s}")]
}

fn glob_to_xray_regexp(glob: &str) -> Option<String> {
    let g = glob.trim();
    if g.is_empty() {
        return None;
    }
    // TLD wildcards used in bundled rules.
    if g == "*.ru" {
        return Some(r"(?i).+\.ru$".to_string());
    }
    if g == "*.su" {
        return Some(r"(?i).+\.su$".to_string());
    }
    if g == "*.рф" || g == "*.xn--p1ai" {
        return Some(r"(?i).+\.(?:рф|xn--p1ai)$".to_string());
    }
    let mut out = String::from("(?i)");
    let mut chars = g.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '*' {
            out.push_str(".*");
            continue;
        }
        if c == '.' {
            out.push_str(r"\.");
            continue;
        }
        if "?[]{}()+^$|\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

fn collect_xray_domains(domains: &[String], patterns: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for d in domains {
        out.extend(host_pattern_to_xray_domains(d));
    }
    for p in patterns {
        out.extend(host_pattern_to_xray_domains(p));
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn field_rule(domains: Vec<String>, outbound_tag: &str) -> Option<Value> {
    if domains.is_empty() {
        return None;
    }
    Some(json!({
        "type": "field",
        "domain": domains,
        "outboundTag": outbound_tag
    }))
}

/// Build routing plan from stored session `policy_json`.
pub fn routing_from_policy_json(policy_json: &str) -> XrayRoutingPlan {
    let paths = parse_default_rules_paths(policy_json);
    if paths.block_json.is_none()
        && paths.pass_json.is_none()
        && paths.our_json.is_none()
        && paths.our_extra.is_empty()
        && paths.pass_extra.is_empty()
    {
        return XrayRoutingPlan {
            rules: vec![],
            needs_blackhole: false,
            default_outbound: "proxy-out",
        };
    }

    let mut block_domains = Vec::new();
    let mut our_domains = Vec::new();
    let mut pass_domains = Vec::new();

    if let Some(ref b) = paths.block_json {
        let (d, p) = load_block_lists(b);
        block_domains.extend(collect_xray_domains(&d, &p));
    }
    if let Some(ref o) = paths.our_json {
        let (d, p) = load_our_lists(o);
        our_domains.extend(collect_xray_domains(&d, &p));
    }
    our_domains.extend(collect_xray_domains(&paths.our_extra, &[]));
    if let Some(ref p) = paths.pass_json {
        let (d, pat) = load_pass_lists(p);
        pass_domains.extend(collect_xray_domains(&d, &pat));
    }
    pass_domains.extend(collect_xray_domains(&paths.pass_extra, &[]));

    our_domains.sort_unstable();
    our_domains.dedup();
    pass_domains.sort_unstable();
    pass_domains.dedup();

    let has_our = paths.our_json.is_some() || !paths.our_extra.is_empty();
    let default_outbound = if has_our { "direct" } else { "proxy-out" };

    let mut rules = Vec::new();
    if let Some(r) = field_rule(block_domains, "block") {
        rules.push(r);
    }
    if let Some(r) = field_rule(our_domains, "proxy-out") {
        rules.push(r);
    }
    if let Some(r) = field_rule(pass_domains, "direct") {
        rules.push(r);
    }

    XrayRoutingPlan {
        rules,
        needs_blackhole: paths.block_json.is_some(),
        default_outbound,
    }
}

pub fn build_routing_section(plan: &XrayRoutingPlan) -> Value {
    let mut rules = plan.rules.clone();
    rules.push(json!({
        "type": "field",
        "network": "tcp,udp",
        "outboundTag": plan.default_outbound
    }));
    json!({
        "domainStrategy": "AsIs",
        "rules": rules
    })
}

pub fn extra_outbounds(plan: &XrayRoutingPlan) -> Vec<Value> {
    if plan.needs_blackhole {
        vec![json!({ "protocol": "blackhole", "tag": "block" })]
    } else {
        vec![]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_ru_pattern() {
        let d = host_pattern_to_xray_domains("*.ru");
        assert_eq!(d, vec!["regexp:(?i).+\\.ru$"]);
    }

    #[test]
    fn plain_domain() {
        let d = host_pattern_to_xray_domains("yandex.ru");
        assert_eq!(d, vec!["domain:yandex.ru"]);
    }

    #[test]
    fn ru_full_only_default_proxy() {
        let policy = r#"{"client_settings":{"default_rules":{"pass_json":"@ru-full"}}}"#;
        let plan = routing_from_policy_json(policy);
        assert_eq!(plan.default_outbound, "proxy-out");
        assert!(!plan.needs_blackhole);
        assert!(plan.rules.iter().any(|r| r["outboundTag"] == "direct"));
        let routing = build_routing_section(&plan);
        let last = routing["rules"].as_array().unwrap().last().unwrap();
        assert_eq!(last["outboundTag"], "proxy-out");
    }

    #[test]
    fn combined_has_block_our_pass_and_direct_default() {
        let policy = r#"{"client_settings":{"default_rules":{"block_json":"@anti-adw","pass_json":"@ru-full","our_json":"@ru-block-domain"}}}"#;
        let plan = routing_from_policy_json(policy);
        assert_eq!(plan.default_outbound, "direct");
        assert!(plan.needs_blackhole);
        let tags: Vec<_> = plan
            .rules
            .iter()
            .filter_map(|r| r.get("outboundTag").and_then(|t| t.as_str()))
            .collect();
        assert!(tags.contains(&"block"));
        assert!(tags.contains(&"proxy-out"));
        assert!(tags.contains(&"direct"));
    }
}
