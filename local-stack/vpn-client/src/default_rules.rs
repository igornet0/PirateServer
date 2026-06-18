//! Bundled traffic rules from JSON (`server-stack/default-rules` schema): `_block`, `_pass`, `_our`.

use crate::bypass::BypassMatcher;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const BUNDLED_ANTI_ADW: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../server-stack/default-rules/anti-adw.json"
));
const BUNDLED_RU_FULL: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../server-stack/default-rules/ru-full.json"
));
const BUNDLED_RU_BLOCK_DOMAIN: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../server-stack/default-rules/ru-block-domain.json"
));
const BUNDLED_ANTI_TORRENT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../server-stack/default-rules/anti-torrent.json"
));
const BUNDLED_VOIP_DISCORD: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../server-stack/default-rules/voip-discord.json"
));

/// Paths to optional JSON rule files (relative to `settings.json` directory or absolute).
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct DefaultRulesPaths {
    #[serde(default)]
    pub block_json: Option<String>,
    #[serde(default)]
    pub pass_json: Option<String>,
    #[serde(default)]
    pub our_json: Option<String>,
    /// Inline `_our` entries merged after `our_json` bundle (domains, `*.suffix`, CIDR).
    #[serde(default)]
    pub our_extra: Vec<String>,
    /// Inline `_pass` entries merged after `pass_json` bundle (direct + local-dns in split-tunnel).
    #[serde(default)]
    pub pass_extra: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct HostRuleSet {
    bypass: BypassMatcher,
    /// Patterns that cannot be expressed as `BypassMatcher` rules (e.g. multiple `*`).
    glob_regex: Vec<Regex>,
    /// True if at least one rule was compiled in.
    has_rules: bool,
    /// Additional matchers merged via [`HostRuleSet::absorb`].
    merged: Vec<HostRuleSet>,
}

impl HostRuleSet {
    pub fn matches_host(&self, host: &str) -> bool {
        if self.bypass.matches_host(host) {
            return true;
        }
        let h = host.trim();
        for re in &self.glob_regex {
            if re.is_match(h) {
                return true;
            }
        }
        for extra in &self.merged {
            if extra.matches_host(host) {
                return true;
            }
        }
        false
    }

    pub fn has_rules(&self) -> bool {
        self.has_rules
    }

    /// Merge another compiled set; matches if either set matches.
    pub fn absorb(&mut self, other: HostRuleSet) {
        if !other.has_rules {
            return;
        }
        self.has_rules = true;
        self.merged.push(other);
    }

    pub fn compile_from_strings(lines: &[String]) -> Result<Self, String> {
        let mut simple: Vec<String> = Vec::new();
        let mut glob_regex: Vec<Regex> = Vec::new();

        for raw in lines {
            let r = raw.trim();
            if r.is_empty() {
                continue;
            }
            if needs_glob_regex(r) {
                glob_regex.push(glob_pattern_to_regex(r)?);
            } else {
                simple.extend(expand_simple_rule(r));
            }
        }

        let has_rules = !simple.is_empty() || !glob_regex.is_empty();
        let bypass = BypassMatcher::from_rules(&simple)?;
        Ok(HostRuleSet {
            bypass,
            glob_regex,
            has_rules,
            merged: Vec::new(),
        })
    }
}

impl Default for HostRuleSet {
    fn default() -> Self {
        Self::compile_from_strings(&[]).expect("empty host rule set")
    }
}

fn needs_glob_regex(s: &str) -> bool {
    let c = s.chars().filter(|ch| *ch == '*').count();
    c > 1 || (c == 1 && !s.starts_with('*'))
}

fn expand_simple_rule(raw: &str) -> Vec<String> {
    let r = raw.trim();
    if r.is_empty() {
        return vec![];
    }
    if r.contains('/') && !r.contains('*') {
        return vec![r.to_string()];
    }
    if r.parse::<std::net::IpAddr>().is_ok() {
        return vec![r.to_string()];
    }
    if r.starts_with('*') && !r.starts_with("*.") {
        let rest = &r[1..];
        if !rest.is_empty() && rest.contains('.') && !rest.contains('*') {
            return vec![format!("*.{}", rest), rest.to_string()];
        }
    }
    vec![r.to_string()]
}

fn glob_pattern_to_regex(pattern: &str) -> Result<Regex, String> {
    let p = pattern.trim();
    let mut out = String::from("(?i)^");
    for ch in p.chars() {
        match ch {
            '*' => out.push_str(".*"),
            '.' => out.push_str("\\."),
            '?' => out.push('.'),
            _ => out.push(ch),
        }
    }
    out.push('$');
    Regex::new(&out).map_err(|e| format!("regex {p}: {e}"))
}

fn flatten_json_values(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(a) => {
            for x in a {
                out.extend(flatten_json_values(x));
            }
        }
        Value::Object(o) => {
            for (_, x) in o {
                out.extend(flatten_json_values(x));
            }
        }
        _ => {}
    }
    out
}

fn strings_from_key(obj: &serde_json::Map<String, Value>, key: &str) -> Vec<String> {
    obj.get(key).map(flatten_json_values).unwrap_or_default()
}

/// Flat domain/IP lists for sing-box route rules (split-tunnel).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RouteHints {
    pub domains: Vec<String>,
    pub domain_suffixes: Vec<String>,
    pub domain_keywords: Vec<String>,
    pub ip_cidr: Vec<String>,
    /// sing-box `process_name` (TUN mode only).
    pub process_names: Vec<String>,
}

impl RouteHints {
    pub fn is_empty(&self) -> bool {
        self.domains.is_empty()
            && self.domain_suffixes.is_empty()
            && self.domain_keywords.is_empty()
            && self.ip_cidr.is_empty()
            && self.process_names.is_empty()
    }
}

pub fn merge_route_hints(base: &mut RouteHints, extra: &RouteHints) {
    for d in &extra.domains {
        push_unique(&mut base.domains, d.clone());
    }
    for s in &extra.domain_suffixes {
        push_unique(&mut base.domain_suffixes, s.clone());
    }
    for k in &extra.domain_keywords {
        push_unique(&mut base.domain_keywords, k.clone());
    }
    for c in &extra.ip_cidr {
        push_unique(&mut base.ip_cidr, c.clone());
    }
    for p in &extra.process_names {
        push_unique(&mut base.process_names, p.clone());
    }
}

fn push_unique(vec: &mut Vec<String>, value: String) {
    if !vec.iter().any(|x| x == &value) {
        vec.push(value);
    }
}

/// Classify JSON rule lines into sing-box route fields.
pub fn route_hints_from_lines(lines: &[String]) -> RouteHints {
    let mut hints = RouteHints::default();
    for raw in lines {
        let r = raw.trim();
        if r.is_empty() {
            continue;
        }
        if r.contains('/') && !r.contains('*') {
            push_unique(&mut hints.ip_cidr, r.to_string());
            continue;
        }
        if let Ok(ip) = r.parse::<std::net::IpAddr>() {
            match ip {
                std::net::IpAddr::V4(v4) => push_unique(&mut hints.ip_cidr, format!("{v4}/32")),
                std::net::IpAddr::V6(v6) => push_unique(&mut hints.ip_cidr, format!("{v6}/128")),
            }
            continue;
        }
        if r.starts_with("*.") {
            push_unique(&mut hints.domain_suffixes, r[1..].to_string());
            continue;
        }
        if r.starts_with('*') || r.contains('*') {
            let kw = r.trim_start_matches('*').to_string();
            if !kw.is_empty() {
                push_unique(&mut hints.domain_keywords, kw);
            }
            continue;
        }
        push_unique(&mut hints.domains, r.to_string());
    }
    hints
}

/// Block routes in sing-box use domains only (no `ip_cidr`) to avoid breaking YouTube/Google CDN.
fn block_route_hints_for_singbox(hints: &RouteHints) -> RouteHints {
    RouteHints {
        domains: hints.domains.clone(),
        domain_suffixes: hints.domain_suffixes.clone(),
        domain_keywords: hints.domain_keywords.clone(),
        ip_cidr: vec![],
        process_names: vec![],
    }
}

fn route_hints_to_singbox_rule(hints: &RouteHints, outbound: &str) -> Option<Value> {
    if hints.is_empty() {
        return None;
    }
    let mut rule = serde_json::Map::new();
    if !hints.domains.is_empty() {
        rule.insert("domain".into(), json!(hints.domains));
    }
    if !hints.domain_suffixes.is_empty() {
        rule.insert("domain_suffix".into(), json!(hints.domain_suffixes));
    }
    if !hints.domain_keywords.is_empty() {
        rule.insert("domain_keyword".into(), json!(hints.domain_keywords));
    }
    if !hints.ip_cidr.is_empty() {
        rule.insert("ip_cidr".into(), json!(hints.ip_cidr));
    }
    if !hints.process_names.is_empty() {
        rule.insert("process_name".into(), json!(hints.process_names));
    }
    rule.insert("outbound".into(), Value::String(outbound.to_string()));
    Some(Value::Object(rule))
}

/// sing-box route rules: `_pass` → direct outbound (full VPN; sniffed domain matches even when dest is IP).
pub fn singbox_pass_routes(rules: &CompiledDefaultRules, direct_outbound: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(rule) = route_hints_to_singbox_rule(&rules.pass_route, direct_outbound) {
        out.push(rule);
    }
    out
}

/// sing-box route rules: `_our` first, then `_block` (domain-only) → board HTTP outbound.
pub fn singbox_split_routes(rules: &CompiledDefaultRules, board_http_outbound: &str) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(rule) = route_hints_to_singbox_rule(&rules.our_route, board_http_outbound) {
        out.push(rule);
    }
    let block_hints = block_route_hints_for_singbox(&rules.block_route);
    if let Some(rule) = route_hints_to_singbox_rule(&block_hints, board_http_outbound) {
        out.push(rule);
    }
    out
}

/// sing-box DNS rules: resolve `_pass` domains via system resolver (direct), not gRPC relay.
pub fn singbox_pass_dns_rules(rules: &CompiledDefaultRules, local_dns_tag: &str) -> Vec<Value> {
    let pass = &rules.pass_route;
    if pass.is_empty() {
        return vec![];
    }
    let mut out = Vec::new();
    if !pass.domain_suffixes.is_empty() {
        out.push(json!({
            "domain_suffix": pass.domain_suffixes,
            "server": local_dns_tag
        }));
    }
    if !pass.domains.is_empty() {
        out.push(json!({
            "domain": pass.domains,
            "server": local_dns_tag
        }));
    }
    if !pass.domain_keywords.is_empty() {
        out.push(json!({
            "domain_keyword": pass.domain_keywords,
            "server": local_dns_tag
        }));
    }
    out
}

/// Compiled matchers for default rule bundles.
#[derive(Debug, Clone, Default)]
pub struct CompiledDefaultRules {
    pub block: HostRuleSet,
    /// Bundled `@anti-torrent` matchers (always merged; checked before `_our` in split-tunnel).
    pub p2p_block: HostRuleSet,
    pub pass: HostRuleSet,
    pub our: HostRuleSet,
    pub pass_extra: HostRuleSet,
    pub our_extra: HostRuleSet,
    pub block_route: RouteHints,
    pub pass_route: RouteHints,
    pub our_route: RouteHints,
}

impl CompiledDefaultRules {
    pub fn our_has_rules(&self) -> bool {
        self.our.has_rules() || self.our_extra.has_rules()
    }

    pub fn our_matches_host(&self, host: &str) -> bool {
        self.our.matches_host(host) || self.our_extra.matches_host(host)
    }

    pub fn pass_matches_host(&self, host: &str) -> bool {
        self.pass.matches_host(host) || self.pass_extra.matches_host(host)
    }

    pub fn p2p_block_matches_host(&self, host: &str) -> bool {
        self.p2p_block.matches_host(host)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuleKind {
    Block,
    Pass,
    Our,
}

/// Load one JSON file and collect known domain / pattern / ip keys into flat string lists.
fn collect_rule_lines(raw: &str, kind: RuleKind) -> Result<Vec<String>, String> {
    let v: Value = serde_json::from_str(raw).map_err(|e| format!("JSON: {e}"))?;
    let obj = v
        .as_object()
        .ok_or("rule JSON must be an object")?;

    let (domains_key, patterns_key, ips_key) = match kind {
        RuleKind::Block => (
            "domains_block",
            "domain_patterns_block",
            "ips_block",
        ),
        RuleKind::Pass => (
            "domains_pass",
            "domain_patterns_pass",
            "ips_pass",
        ),
        RuleKind::Our => (
            "domains_our",
            "domain_patterns_our",
            "ips_our",
        ),
    };

    let mut lines = Vec::new();
    lines.extend(strings_from_key(obj, domains_key));
    lines.extend(strings_from_key(obj, patterns_key));
    lines.extend(strings_from_key(obj, ips_key));

    if kind == RuleKind::Our {
        if let Some(c) = obj.get("categories_our") {
            lines.extend(flatten_json_values(c));
        }
    }

    Ok(lines)
}

fn resolve_path(base_dir: &Path, p: &str) -> PathBuf {
    let p = p.trim();
    let path = Path::new(p);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        base_dir.join(path)
    }
}

fn bundled_rule_raw(alias: &str) -> Option<&'static str> {
    let key = alias.trim();
    if !key.starts_with('@') {
        return None;
    }
    match key[1..].to_ascii_lowercase().as_str() {
        "anti-adw" => Some(BUNDLED_ANTI_ADW),
        "anti-torrent" => Some(BUNDLED_ANTI_TORRENT),
        "ru-full" => Some(BUNDLED_RU_FULL),
        "ru-block-domain" => Some(BUNDLED_RU_BLOCK_DOMAIN),
        "voip-discord" => Some(BUNDLED_VOIP_DISCORD),
        _ => None,
    }
}

/// True if `s` is a known built-in `@` rule alias (`@anti-adw`, `@anti-torrent`, `@ru-full`, `@ru-block-domain`).
pub fn is_bundled_rule_alias(s: &str) -> bool {
    bundled_rule_raw(s).is_some()
}

/// Load rule JSON from a bundled `@alias` or from disk. Missing non-`@` files return `Ok(None)`.
fn load_rule_raw(path: &str, settings_parent: &Path) -> Result<Option<String>, String> {
    let p = path.trim();
    if p.starts_with('@') {
        return bundled_rule_raw(p)
            .map(|raw| Some(raw.to_string()))
            .ok_or_else(|| format!("unknown bundled rule alias: {p}"));
    }
    let resolved = resolve_path(settings_parent, p);
    if !resolved.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(&resolved)
        .map_err(|e| format!("read {}: {e}", resolved.display()))?;
    Ok(Some(raw))
}

fn compile_rule_kind(
    path: &str,
    settings_parent: &Path,
    kind: RuleKind,
) -> Result<Option<(HostRuleSet, RouteHints)>, String> {
    let Some(raw) = load_rule_raw(path, settings_parent)? else {
        return Ok(None);
    };
    let lines = collect_rule_lines(&raw, kind)?;
    let hints = route_hints_from_lines(&lines);
    Ok(Some((HostRuleSet::compile_from_strings(&lines)?, hints)))
}

fn compile_bundled_p2p_block() -> Result<(HostRuleSet, RouteHints), String> {
    let lines = collect_rule_lines(BUNDLED_ANTI_TORRENT, RuleKind::Block)?;
    let hints = route_hints_from_lines(&lines);
    Ok((HostRuleSet::compile_from_strings(&lines)?, hints))
}

/// Always merge bundled `@anti-torrent` into compiled block lists (default P2P protection).
fn merge_default_p2p_block(compiled: &mut CompiledDefaultRules) -> Result<(), String> {
    let (p2p, hints) = compile_bundled_p2p_block()?;
    compiled.p2p_block = p2p.clone();
    compiled.block.absorb(p2p);
    merge_route_hints(&mut compiled.block_route, &hints);
    Ok(())
}

/// Load and compile all configured rule files. Missing files are skipped (not an error).
pub fn compile_default_rules(
    paths: &DefaultRulesPaths,
    settings_parent: &Path,
) -> Result<Option<CompiledDefaultRules>, String> {
    if paths.block_json.is_none()
        && paths.pass_json.is_none()
        && paths.our_json.is_none()
        && paths.our_extra.is_empty()
        && paths.pass_extra.is_empty()
    {
        return Ok(None);
    }

    let mut compiled = CompiledDefaultRules::default();

    if let Some(ref p) = paths.block_json {
        if let Some((set, hints)) = compile_rule_kind(p, settings_parent, RuleKind::Block)? {
            compiled.block = set;
            compiled.block_route = hints;
        }
    }
    if let Some(ref p) = paths.pass_json {
        if let Some((set, hints)) = compile_rule_kind(p, settings_parent, RuleKind::Pass)? {
            compiled.pass = set;
            compiled.pass_route = hints;
        }
    }
    if !paths.pass_extra.is_empty() {
        compiled.pass_extra = HostRuleSet::compile_from_strings(&paths.pass_extra)?;
        merge_route_hints(
            &mut compiled.pass_route,
            &route_hints_from_lines(&paths.pass_extra),
        );
    }
    if let Some(ref p) = paths.our_json {
        if let Some((set, hints)) = compile_rule_kind(p, settings_parent, RuleKind::Our)? {
            compiled.our = set;
            compiled.our_route = hints;
        }
    }
    if !paths.our_extra.is_empty() {
        compiled.our_extra = HostRuleSet::compile_from_strings(&paths.our_extra)?;
        merge_route_hints(
            &mut compiled.our_route,
            &route_hints_from_lines(&paths.our_extra),
        );
    }

    merge_default_p2p_block(&mut compiled)?;

    Ok(Some(compiled))
}

/// Compile JSON bundles plus [`crate::bypass_groups`] from global settings.
pub fn compile_settings_rules(
    paths: &DefaultRulesPaths,
    bypass_groups: &crate::bypass_groups::BypassGroupsSettings,
    parent: &Path,
) -> Result<Option<CompiledDefaultRules>, String> {
    let mut compiled = match compile_default_rules(paths, parent)? {
        Some(c) => c,
        None if bypass_groups.has_enabled() => {
            let mut c = CompiledDefaultRules::default();
            merge_default_p2p_block(&mut c)?;
            c
        }
        None => return Ok(None),
    };
    crate::bypass_groups::apply_bypass_groups(&mut compiled, bypass_groups)?;
    Ok(Some(compiled))
}

/// Editable slice of a rule JSON file (desktop form).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleBundleEdit {
    pub domains: Vec<String>,
    pub domain_patterns: Vec<String>,
    pub ips: Vec<String>,
    #[serde(default)]
    pub categories_our: Option<Value>,
}

/// Parse a rule JSON file into editable fields (`kind`: `block` | `pass` | `our`).
pub fn parse_rule_bundle_json(raw: &str, kind: &str) -> Result<RuleBundleEdit, String> {
    let k = match kind.trim() {
        "block" => RuleKind::Block,
        "pass" => RuleKind::Pass,
        "our" => RuleKind::Our,
        _ => return Err(format!("kind must be block, pass, or our, got {kind:?}")),
    };
    let v: Value = if raw.trim().is_empty() {
        Value::Object(serde_json::Map::new())
    } else {
        serde_json::from_str(raw).map_err(|e| format!("JSON: {e}"))?
    };
    let obj = v.as_object().ok_or("rule JSON must be an object")?;
    let (dk, pk, ik) = match k {
        RuleKind::Block => (
            "domains_block",
            "domain_patterns_block",
            "ips_block",
        ),
        RuleKind::Pass => (
            "domains_pass",
            "domain_patterns_pass",
            "ips_pass",
        ),
        RuleKind::Our => (
            "domains_our",
            "domain_patterns_our",
            "ips_our",
        ),
    };
    let domains = strings_from_key(obj, dk);
    let domain_patterns = strings_from_key(obj, pk);
    let ips = strings_from_key(obj, ik);
    let categories_our = if k == RuleKind::Our {
        obj.get("categories_our").cloned()
    } else {
        None
    };
    Ok(RuleBundleEdit {
        domains,
        domain_patterns,
        ips,
        categories_our,
    })
}

/// Serialize [`RuleBundleEdit`] to the JSON shape expected by [`compile_default_rules`].
pub fn serialize_rule_bundle_json(
    edit: &RuleBundleEdit,
    kind: &str,
    version: u32,
    last_updated: &str,
) -> Result<String, String> {
    let k = match kind.trim() {
        "block" => RuleKind::Block,
        "pass" => RuleKind::Pass,
        "our" => RuleKind::Our,
        _ => return Err(format!("kind must be block, pass, or our, got {kind:?}")),
    };
    let mut map = serde_json::Map::new();
    map.insert(
        "version".into(),
        Value::Number(serde_json::Number::from(version)),
    );
    map.insert(
        "last_updated".into(),
        Value::String(last_updated.to_string()),
    );
    match k {
        RuleKind::Block => {
            map.insert("domains_block".into(), Value::Array(
                edit.domains.iter().cloned().map(Value::String).collect(),
            ));
            map.insert(
                "domain_patterns_block".into(),
                Value::Array(
                    edit.domain_patterns
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                ),
            );
            map.insert(
                "ips_block".into(),
                Value::Array(edit.ips.iter().cloned().map(Value::String).collect()),
            );
        }
        RuleKind::Pass => {
            map.insert("domains_pass".into(), Value::Array(
                edit.domains.iter().cloned().map(Value::String).collect(),
            ));
            map.insert(
                "domain_patterns_pass".into(),
                Value::Array(
                    edit.domain_patterns
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                ),
            );
            map.insert(
                "ips_pass".into(),
                Value::Array(edit.ips.iter().cloned().map(Value::String).collect()),
            );
        }
        RuleKind::Our => {
            map.insert("domains_our".into(), Value::Array(
                edit.domains.iter().cloned().map(Value::String).collect(),
            ));
            map.insert(
                "domain_patterns_our".into(),
                Value::Array(
                    edit.domain_patterns
                        .iter()
                        .cloned()
                        .map(Value::String)
                        .collect(),
                ),
            );
            map.insert(
                "ips_our".into(),
                Value::Array(edit.ips.iter().cloned().map(Value::String).collect()),
            );
            if let Some(ref c) = edit.categories_our {
                map.insert("categories_our".into(), c.clone());
            }
        }
    }
    serde_json::to_string_pretty(&Value::Object(map)).map_err(|e| e.to_string())
}

/// Ensure JSON compiles to matchers (same checks as [`compile_default_rules`]).
pub fn validate_default_rules_json(kind: &str, raw: &str) -> Result<(), String> {
    let k = match kind.trim() {
        "block" => RuleKind::Block,
        "pass" => RuleKind::Pass,
        "our" => RuleKind::Our,
        _ => return Err(format!("kind must be block, pass, or our, got {kind:?}")),
    };
    let lines = collect_rule_lines(raw, k)?;
    HostRuleSet::compile_from_strings(&lines).map(|_| ())
}

/// Read a rule file relative to `settings_parent`, or empty edit if path missing / file missing.
pub fn read_rule_bundle_file(
    settings_parent: &std::path::Path,
    rel: Option<&str>,
    kind: &str,
) -> Result<RuleBundleEdit, String> {
    let rel = rel.map(str::trim).filter(|s| !s.is_empty());
    let Some(rel) = rel else {
        return Ok(RuleBundleEdit::default());
    };
    match load_rule_raw(rel, settings_parent)? {
        Some(raw) => parse_rule_bundle_json(&raw, kind),
        None => Ok(RuleBundleEdit::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_matches_domain() {
        let raw = r#"{"domains_block":["ads.example.com"],"domain_patterns_block":[],"ips_block":[]}"#;
        let lines = collect_rule_lines(raw, RuleKind::Block).unwrap();
        let set = HostRuleSet::compile_from_strings(&lines).unwrap();
        assert!(set.matches_host("ads.example.com"));
        assert!(!set.matches_host("ok.com"));
    }

    #[test]
    fn our_glob_regex() {
        let lines = vec!["*.bbc.*".to_string()];
        let set = HostRuleSet::compile_from_strings(&lines).unwrap();
        assert!(set.matches_host("news.bbc.co.uk"));
    }

    #[test]
    fn is_bundled_rule_alias_known() {
        assert!(is_bundled_rule_alias("@anti-adw"));
        assert!(is_bundled_rule_alias("@anti-torrent"));
        assert!(is_bundled_rule_alias("@RU-FULL"));
        assert!(!is_bundled_rule_alias("anti-adw"));
        assert!(!is_bundled_rule_alias("@unknown"));
    }

    #[test]
    fn unknown_bundled_alias_errors() {
        let paths = DefaultRulesPaths {
            block_json: Some("@unknown".into()),
            pass_json: None,
            our_json: None,
            ..Default::default()
        };
        assert!(compile_default_rules(&paths, Path::new("/tmp")).is_err());
    }

    #[test]
    fn bundled_aliases_compile_rf_preset() {
        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        };
        let compiled = compile_default_rules(&paths, Path::new("/tmp"))
            .unwrap()
            .unwrap();
        assert!(compiled.our.matches_host("telegram.org"));
        assert!(compiled.our.matches_host("194.221.250.50"));
        assert!(compiled.our.matches_host("91.105.192.100"));
        assert!(compiled.our.matches_host("95.161.76.100"));
        assert!(compiled.our.matches_host("grok.com"));
        assert!(compiled.our.matches_host("chatgpt.com"));
        assert!(compiled.our.matches_host("openai.com"));
        assert!(compiled.our.matches_host("142.251.1.1"));
        assert!(compiled.pass.matches_host("yandex.ru"));
        assert!(compiled.block.matches_host("doubleclick.net"));
        assert!(
            compiled
                .our_route
                .domains
                .iter()
                .any(|d| d == "telegram.org")
        );
        assert!(
            compiled
                .our_route
                .ip_cidr
                .iter()
                .any(|c| c == "194.221.0.0/16")
        );
        assert!(
            compiled
                .our_route
                .ip_cidr
                .iter()
                .any(|c| c == "142.250.0.0/15")
        );
        assert!(compiled.pass_route.domain_suffixes.contains(&".ru".to_string()));
        assert!(compiled.pass.matches_host("yandex.ru"));

        let routes = singbox_split_routes(&compiled, "board-http");
        assert_eq!(routes.len(), 2);
        assert_eq!(routes[0].get("outbound"), Some(&json!("board-http")));
        assert!(routes[0].get("domain").is_some() || routes[0].get("ip_cidr").is_some());
        let block_rule = &routes[1];
        assert!(block_rule.get("ip_cidr").is_none());
        assert!(!compiled.block.matches_host("142.251.1.1"));
    }

    #[test]
    fn merge_default_p2p_block_adds_anti_torrent() {
        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: None,
            our_json: None,
            ..Default::default()
        };
        let compiled = compile_default_rules(&paths, Path::new("/tmp"))
            .unwrap()
            .unwrap();
        assert!(is_bundled_rule_alias("@anti-torrent"));
        assert!(compiled.p2p_block_matches_host("rutracker.org"));
        assert!(compiled.block.matches_host("rutracker.org"));
        assert!(compiled.block.matches_host("doubleclick.net"));
    }

    #[test]
    fn our_extra_merges_with_bundled_alias() {
        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            our_extra: vec![
                "accounts.google.com".into(),
                "*.auth0.com".into(),
            ],
            pass_extra: vec![
                "cursor.sh".into(),
                "*.cursor.sh".into(),
            ],
        };
        let compiled = compile_default_rules(&paths, Path::new("/tmp"))
            .unwrap()
            .unwrap();
        assert!(compiled.our_matches_host("chatgpt.com"));
        assert!(compiled.our_matches_host("accounts.google.com"));
        assert!(compiled.pass_matches_host("yandex.ru"));
        assert!(compiled.pass_matches_host("cursor.sh"));
        assert!(compiled.pass_matches_host("api2.cursor.sh"));
        assert!(
            compiled
                .our_route
                .domains
                .iter()
                .any(|d| d == "accounts.google.com")
        );
        assert!(
            compiled
                .pass_route
                .domains
                .iter()
                .any(|d| d == "cursor.sh")
        );
    }

    #[test]
    fn singbox_pass_dns_rules_from_ru_full() {
        let paths = DefaultRulesPaths {
            block_json: None,
            pass_json: Some("@ru-full".into()),
            our_json: None,
            ..Default::default()
        };
        let compiled = compile_default_rules(&paths, Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let dns_rules = singbox_pass_dns_rules(&compiled, "local-dns");
        assert!(!dns_rules.is_empty());
        assert!(dns_rules.iter().any(|r| {
            r.get("server") == Some(&json!("local-dns"))
                && r.get("domain_suffix")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().any(|s| s == ".ru"))
                    .unwrap_or(false)
        }));
    }

    #[test]
    fn route_hints_classifies_patterns() {
        let hints = route_hints_from_lines(&[
            "example.com".into(),
            "*.telegram.org".into(),
            "*yandex.ru".into(),
            "149.154.160.0/20".into(),
        ]);
        assert!(hints.domains.contains(&"example.com".to_string()));
        assert!(hints.domain_suffixes.contains(&".telegram.org".to_string()));
        assert!(hints.domain_keywords.contains(&"yandex.ru".to_string()));
        assert!(hints.ip_cidr.contains(&"149.154.160.0/20".to_string()));
    }

    #[test]
    fn rule_bundle_serialize_parse_roundtrip() {
        let e = RuleBundleEdit {
            domains: vec!["ads.example.com".into()],
            domain_patterns: vec!["*.ad.*".into()],
            ips: vec![],
            categories_our: None,
        };
        let s = serialize_rule_bundle_json(&e, "block", 1, "2026-01-01").unwrap();
        validate_default_rules_json("block", &s).unwrap();
        let p = parse_rule_bundle_json(&s, "block").unwrap();
        assert_eq!(p.domains, e.domains);
        assert_eq!(p.domain_patterns, e.domain_patterns);
    }

    #[test]
    fn compile_settings_rules_developer_group_only() {
        use crate::bypass_groups::BypassGroupsSettings;

        let paths = DefaultRulesPaths::default();
        let groups = BypassGroupsSettings {
            enabled_groups: vec!["developer".into()],
            ..Default::default()
        };
        let compiled = compile_settings_rules(&paths, &groups, Path::new("/tmp"))
            .unwrap()
            .unwrap();
        assert!(compiled.pass_matches_host("crates.io"));
        assert!(compiled.pass_matches_host("registry-1.docker.io"));
        assert!(compiled.pass_route.process_names.iter().any(|p| p == "docker"));
    }
}
