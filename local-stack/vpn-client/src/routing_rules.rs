//! Built-in traffic rules, optional JSON bundles (`default_rules`), and legacy bypass.
//! See `tunnel_decision` for evaluation order.

use crate::bypass::BypassMatcher;
use crate::default_rules::CompiledDefaultRules;
use crate::settings::{BoardConfig, GlobalSettings, TrafficRuleSource};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelDecision {
    Tunnel,
    Direct,
    Block,
}

/// Host is treated as RU-web when it is not an IP literal and ends with `.ru`.
pub fn is_ru_web_host(host: &str) -> bool {
    let h = host.trim();
    if h.parse::<std::net::IpAddr>().is_ok() {
        return false;
    }
    let lc = h.to_ascii_lowercase();
    lc.ends_with(".ru")
}

/// Unified routing: block lists → split-tunnel allowlists → NOT_RU_WEB → pass ∪ bypass → tunnel.
/// [`GlobalSettings::traffic_rule_source`](crate::settings::GlobalSettings::traffic_rule_source) selects
/// whether board inline lists, JSON bundles, or both apply.
pub fn tunnel_decision(
    host: &str,
    board: &BoardConfig,
    global: &GlobalSettings,
    rules: Option<&CompiledDefaultRules>,
) -> Result<TunnelDecision, String> {
    let decision = match global.traffic_rule_source() {
        TrafficRuleSource::Merged => tunnel_decision_merged(host, board, global, rules),
        TrafficRuleSource::Bundles => tunnel_decision_bundles(host, board, global, rules),
        TrafficRuleSource::Board => tunnel_decision_board(host, board, global, rules),
    }?;
    Ok(apply_fail_closed(decision, global.fail_closed))
}

/// In fail-closed mode, force all non-blocked traffic through the tunnel (no local direct egress).
pub fn apply_fail_closed(decision: TunnelDecision, fail_closed: bool) -> TunnelDecision {
    if fail_closed && decision == TunnelDecision::Direct {
        TunnelDecision::Tunnel
    } else {
        decision
    }
}

/// JSON bundles ∪ board lists (original behavior).
fn tunnel_decision_merged(
    host: &str,
    board: &BoardConfig,
    global: &GlobalSettings,
    rules: Option<&CompiledDefaultRules>,
) -> Result<TunnelDecision, String> {
    let json_our = rules.map(CompiledDefaultRules::our_has_rules).unwrap_or(false);

    // Split-tunnel: P2P/tracker block before `_our`; then `_our` before other `_block`.
    if json_our {
        if let Some(r) = rules {
            if r.p2p_block_matches_host(host) {
                return Ok(TunnelDecision::Block);
            }
            if r.our_matches_host(host) {
                return Ok(TunnelDecision::Tunnel);
            }
            if r.block.matches_host(host) {
                return Ok(TunnelDecision::Block);
            }
        }
        return Ok(TunnelDecision::Direct);
    }

    if let Some(r) = rules {
        if r.block.matches_host(host) {
            return Ok(TunnelDecision::Block);
        }
    }

    // JSON `_pass` ∪ global ∪ board bypass
    let g_m = BypassMatcher::from_rules(&global.bypass)?;
    let b_m = BypassMatcher::from_rules(&board.bypass)?;
    if g_m.matches_host(host) || b_m.matches_host(host) {
        return Ok(TunnelDecision::Direct);
    }
    if let Some(r) = rules {
        if r.pass_matches_host(host) {
            return Ok(TunnelDecision::Direct);
        }
    }

    Ok(TunnelDecision::Tunnel)
}

/// Only `global.default_rules` JSON; board list fields ignored (not_ru_web still applies).
fn tunnel_decision_bundles(
    host: &str,
    _board: &BoardConfig,
    global: &GlobalSettings,
    rules: Option<&CompiledDefaultRules>,
) -> Result<TunnelDecision, String> {
    let json_our = rules.map(CompiledDefaultRules::our_has_rules).unwrap_or(false);
    if json_our {
        if let Some(r) = rules {
            if r.p2p_block_matches_host(host) {
                return Ok(TunnelDecision::Block);
            }
            if r.our_matches_host(host) {
                return Ok(TunnelDecision::Tunnel);
            }
            if r.block.matches_host(host) {
                return Ok(TunnelDecision::Block);
            }
        }
        return Ok(TunnelDecision::Direct);
    }

    if let Some(r) = rules {
        if r.block.matches_host(host) {
            return Ok(TunnelDecision::Block);
        }
    }

    let g_m = BypassMatcher::from_rules(&global.bypass)?;
    if g_m.matches_host(host) {
        return Ok(TunnelDecision::Direct);
    }
    if let Some(r) = rules {
        if r.pass_matches_host(host) {
            return Ok(TunnelDecision::Direct);
        }
    }

    Ok(TunnelDecision::Tunnel)
}

/// Only board inline lists + `global.bypass`; JSON bundles ignored.
fn tunnel_decision_board(
    host: &str,
    board: &BoardConfig,
    global: &GlobalSettings,
    _rules: Option<&CompiledDefaultRules>,
) -> Result<TunnelDecision, String> {
    let g_m = BypassMatcher::from_rules(&global.bypass)?;
    let b_m = BypassMatcher::from_rules(&board.bypass)?;
    if g_m.matches_host(host) || b_m.matches_host(host) {
        return Ok(TunnelDecision::Direct);
    }

    Ok(TunnelDecision::Tunnel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_rules::{CompiledDefaultRules, HostRuleSet};

    fn board() -> BoardConfig {
        BoardConfig::default()
    }

    fn global() -> GlobalSettings {
        GlobalSettings::default()
    }

    fn global_source(source: &str) -> GlobalSettings {
        let mut g = GlobalSettings::default();
        g.traffic_rule_source = source.to_string();
        g
    }

    // fn sample_compiled_rules() -> CompiledDefaultRules {
    //     let mut rules = CompiledDefaultRules::default();
    //     rules.block = HostRuleSet::compile_from_strings(&["json.blocked".into()]).unwrap();
    //     rules.pass = HostRuleSet::compile_from_strings(&["json.pass".into()]).unwrap();
    //     rules.our = HostRuleSet::compile_from_strings(&["json.tunnel".into()]).unwrap();
    //     rules
    // }

    #[test]
    fn all_disabled_tunnels() {
        let b = board();
        assert_eq!(
            tunnel_decision("example.com", &b, &global(), None).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("x.ru", &b, &global(), None).unwrap(),
            TunnelDecision::Tunnel
        );
    }

    #[test]
    fn legacy_bypass_direct() {
        let mut g = global();
        g.bypass = vec!["local.test".into()];
        let b = board();
        assert_eq!(
            tunnel_decision("local.test", &b, &g, None).unwrap(),
            TunnelDecision::Direct
        );
    }

    #[test]
    fn bundles_ignores_board_bypass_but_keeps_global_bypass() {
        let mut rules = CompiledDefaultRules::default();
        rules.block = HostRuleSet::compile_from_strings(&["json.blocked".into()]).unwrap();
        rules.pass = HostRuleSet::compile_from_strings(&["json.pass".into()]).unwrap();
        rules.our = HostRuleSet::compile_from_strings(&[]).unwrap();
        assert!(!rules.our_has_rules());

        let g = global_source("bundles");
        let mut b = board();
        b.bypass = vec!["board.bypass.host".into()];
        assert_eq!(
            tunnel_decision("board.bypass.host", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel,
            "bundles: board bypass ignored; no split; not in pass → tunnel"
        );

        let mut g2 = global_source("bundles");
        g2.bypass = vec!["global.bypass.host".into()];
        assert_eq!(
            tunnel_decision("global.bypass.host", &b, &g2, Some(&rules)).unwrap(),
            TunnelDecision::Direct,
            "global bypass still applies in bundles mode"
        );
    }

    #[test]
    fn fail_closed_overrides_direct() {
        let mut g = global();
        g.fail_closed = true;
        g.bypass = vec!["local.test".into()];
        let b = board();
        assert_eq!(
            tunnel_decision("local.test", &b, &g, None).unwrap(),
            TunnelDecision::Tunnel
        );
    }

    #[test]
    fn split_our_before_block_on_conflict() {
        let g = global();
        let b = board();

        let mut rules = CompiledDefaultRules::default();
        rules.our = HostRuleSet::compile_from_strings(&["youtube.com".into()]).unwrap();
        rules.block = HostRuleSet::compile_from_strings(&[
            "youtube.com".into(),
            "142.250.0.0/15".into(),
        ])
        .unwrap();

        assert_eq!(
            tunnel_decision("youtube.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel,
            "_our must win over _block for the same host"
        );
        assert_eq!(
            tunnel_decision("doubleclick.net", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct,
            "non-our, non-block host goes direct in split mode"
        );
    }

    #[test]
    fn rf_preset_youtube_tunnels_ads_block() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let g = global();
        let b = board();

        assert_eq!(
            tunnel_decision("youtube.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("grok.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("chatgpt.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("openai.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("194.221.250.50", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("142.251.1.1", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert!(!rules.block.matches_host("142.251.1.1"));
        assert_eq!(
            tunnel_decision("doubleclick.net", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Block
        );
        assert_eq!(
            tunnel_decision("yandex.ru", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct
        );
    }

    #[test]
    fn full_vpn_preset_ru_direct_rest_tunnels() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let g = global();
        let b = board();

        assert!(!rules.our_has_rules());
        assert!(rules.pass_matches_host("2ip.ru"));
        assert_eq!(
            tunnel_decision("yandex.ru", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct
        );
        assert_eq!(
            tunnel_decision("2ip.ru", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct
        );
        assert_eq!(
            tunnel_decision("google.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("doubleclick.net", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Block
        );
    }

    #[test]
    fn our_extra_auth_domains_tunnel() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            our_extra: vec![
                "accounts.google.com".into(),
                "auth0.com".into(),
                "challenges.cloudflare.com".into(),
            ],
            pass_extra: vec!["cursor.sh".into(), "*.cursor.sh".into()],
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let g = global();
        let b = board();

        assert_eq!(
            tunnel_decision("accounts.google.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("api2.cursor.sh", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct
        );
    }

    #[test]
    fn json_block_and_pass_with_compiled_rules() {
        let g = global();
        let b = board();

        let mut rules = CompiledDefaultRules::default();
        rules.block = HostRuleSet::compile_from_strings(&["blocked.bad".into()]).unwrap();
        rules.pass = HostRuleSet::compile_from_strings(&["pass.example".into()]).unwrap();
        rules.our = HostRuleSet::compile_from_strings(&["tunnel.only".into()]).unwrap();

        assert_eq!(
            tunnel_decision("blocked.bad", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Block
        );
        assert_eq!(
            tunnel_decision("pass.example", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct
        );
        assert_eq!(
            tunnel_decision("tunnel.only", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Tunnel
        );
        assert_eq!(
            tunnel_decision("other.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct
        );
    }

    #[test]
    fn split_torrent_tracker_blocks_before_our() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let g = global();
        let b = board();

        assert_eq!(
            tunnel_decision("rutracker.org", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Block
        );
        assert_eq!(
            tunnel_decision("example.com", &b, &g, Some(&rules)).unwrap(),
            TunnelDecision::Direct,
            "non-our peer traffic stays direct in split-tunnel"
        );
    }
}
