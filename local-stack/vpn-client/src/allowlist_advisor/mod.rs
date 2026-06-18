//! Auto-allowlist advisor: observe tunneled traffic, probe direct path, suggest bypass rules.

mod doh;
mod probe;
mod stats;
mod store;

pub use store::{find_suggestion, list_pending_suggestions, load_suggestions, set_suggestion_status};

use crate::settings::AutoAllowlistSettings;
use rand_core::RngCore;
use serde::{Deserialize, Serialize};
use stats::StatsRegistry;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc;

const MIN_PROBE_INTERVAL_SEC: u64 = 300;
const MAX_CONCURRENT_PROBES: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionStatus {
    Pending,
    Accepted,
    Dismissed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowlistSuggestion {
    pub id: String,
    pub domain: String,
    pub pattern: String,
    pub resolved_ips: Vec<String>,
    pub port: u16,
    pub tunnel_rtt_ms: f64,
    pub direct_rtt_ms: f64,
    pub tunnel_bytes: u64,
    pub created_at_ms: i64,
    pub status: SuggestionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeCacheEntry {
    pub host_key: String,
    pub needs_vpn: bool,
    pub direct_rtt_ms: f64,
    pub tunnel_rtt_ms: f64,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone)]
pub struct Observation {
    pub host: String,
    pub port: u16,
    pub tunnel_rtt_ms: f64,
    pub bytes: u64,
}

struct ProbeJob {
    host: String,
    host_key: String,
    port: u16,
    tunnel_rtt_ms: f64,
    tunnel_bytes: u64,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn verdict_direct_ok(direct_rtt_ms: f64, tunnel_rtt_ms: f64, margin: f64) -> bool {
    tunnel_rtt_ms > 0.0 && direct_rtt_ms <= tunnel_rtt_ms * margin
}

pub fn host_key(host: &str, port: u16) -> String {
    format!("{}:{}", host.trim().to_ascii_lowercase(), port)
}

pub fn suggest_pattern(host: &str) -> String {
    let h = host.trim().to_ascii_lowercase();
    if h.parse::<std::net::IpAddr>().is_ok() {
        return h;
    }
    let parts: Vec<&str> = h.split('.').collect();
    if parts.len() >= 2 {
        format!("*.{}", parts[parts.len().saturating_sub(2)..].join("."))
    } else {
        format!("*.{h}")
    }
}

fn new_suggestion_id() -> String {
    let mut raw = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut raw);
    hex::encode(raw)
}

fn log_line(msg: &str) {
    eprintln!("pirate-vpn allowlist: {msg}");
}

pub struct AllowlistAdvisor {
    settings: AutoAllowlistSettings,
    stats: StatsRegistry,
    probe_tx: mpsc::Sender<ProbeJob>,
    active_probes: Arc<AtomicUsize>,
}

impl AllowlistAdvisor {
    pub fn new(settings: AutoAllowlistSettings) -> Arc<Self> {
        let (probe_tx, mut probe_rx) = mpsc::channel::<ProbeJob>(64);
        let active_probes = Arc::new(AtomicUsize::new(0));
        let advisor = Arc::new(Self {
            settings: settings.clone(),
            stats: StatsRegistry::default(),
            probe_tx,
            active_probes: active_probes.clone(),
        });
        let worker_self = advisor.clone();
        tokio::spawn(async move {
            while let Some(job) = probe_rx.recv().await {
                while active_probes.load(Ordering::Relaxed) >= MAX_CONCURRENT_PROBES {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                active_probes.fetch_add(1, Ordering::Relaxed);
                let inner = worker_self.clone();
                tokio::spawn(async move {
                    inner.run_probe(job).await;
                    inner.active_probes.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        advisor
    }

    pub fn settings(&self) -> &AutoAllowlistSettings {
        &self.settings
    }

    /// Cheap hot-path hook from board CONNECT handler.
    pub fn observe(&self, obs: Observation) {
        if !self.settings.enabled {
            return;
        }
        let host = obs.host.trim();
        if host.is_empty() || host.parse::<std::net::IpAddr>().is_ok() {
            return;
        }
        if !self.settings.allowed_ports.contains(&obs.port) {
            return;
        }

        let key = host_key(host, obs.port);
        let now = now_ms();
        let stats = self.stats.observe(&key, obs.tunnel_rtt_ms, obs.bytes, now);
        log_line(&format!(
            "observe host={host} port={} obs={} rtt={:.1}ms",
            obs.port, stats.observations, stats.tunnel_rtt_ms
        ));

        if stats.observations < self.settings.min_observations {
            return;
        }

        let probe_interval_ms = (self.settings.probe_interval_sec.max(MIN_PROBE_INTERVAL_SEC) * 1000) as i64;
        if stats.last_probe_ms > 0 && now.saturating_sub(stats.last_probe_ms) < probe_interval_ms {
            return;
        }

        if let Some(cache) = store::get_cache_entry(&key, now) {
            if cache.needs_vpn {
                return;
            }
        }

        if store::has_active_suggestion_for_pattern(&suggest_pattern(host)) {
            return;
        }

        let suggest_cooldown_ms = (self.settings.suggest_cooldown_sec * 1000) as i64;
        if stats.last_suggest_ms > 0 && now.saturating_sub(stats.last_suggest_ms) < suggest_cooldown_ms {
            return;
        }

        self.stats.mark_probe(&key, now);
        let job = ProbeJob {
            host: host.to_string(),
            host_key: key,
            port: obs.port,
            tunnel_rtt_ms: stats.tunnel_rtt_ms,
            tunnel_bytes: stats.total_bytes,
        };
        let _ = self.probe_tx.try_send(job);
    }

    async fn run_probe(&self, job: ProbeJob) {
        let timeout_d = Duration::from_millis(self.settings.probe_timeout_ms.max(500));
        log_line(&format!(
            "probe start host={} port={}",
            job.host, job.port
        ));

        let ips = match doh::resolve_host_doh(&job.host, timeout_d).await {
            Ok(v) => v,
            Err(e) => {
                log_line(&format!("probe doh failed host={}: {e}", job.host));
                let _ = store::put_cache_entry(ProbeCacheEntry {
                    host_key: job.host_key.clone(),
                    needs_vpn: true,
                    direct_rtt_ms: 0.0,
                    tunnel_rtt_ms: job.tunnel_rtt_ms,
                    expires_at_ms: now_ms()
                        + (self.settings.cache_ttl_sec * 1000) as i64,
                });
                return;
            }
        };

        log_line(&format!("probe doh host={} ips={ips:?}", job.host));

        let mut best_direct = None::<probe::DirectProbeResult>;
        for ip in ips.iter().take(4) {
            let r = probe::probe_direct(&job.host, ip, job.port, timeout_d).await;
            if r.ok {
                best_direct = Some(r);
                break;
            }
            if best_direct.is_none() {
                best_direct = Some(r);
            }
        }

        let Some(direct) = best_direct else {
            return;
        };

        let candidate = direct.ok
            && verdict_direct_ok(
                direct.rtt_ms,
                job.tunnel_rtt_ms,
                self.settings.rtt_margin_ratio,
            );

        log_line(&format!(
            "probe result host={} direct={:.1}ms tunnel={:.1}ms verdict={} ({})",
            job.host,
            direct.rtt_ms,
            job.tunnel_rtt_ms,
            if candidate { "suggest" } else { "needs_vpn" },
            direct.detail
        ));

        let now = now_ms();
        let _ = store::put_cache_entry(ProbeCacheEntry {
            host_key: job.host_key.clone(),
            needs_vpn: !candidate,
            direct_rtt_ms: direct.rtt_ms,
            tunnel_rtt_ms: job.tunnel_rtt_ms,
            expires_at_ms: now + (self.settings.cache_ttl_sec * 1000) as i64,
        });

        if !candidate {
            return;
        }

        let pattern = suggest_pattern(&job.host);
        if store::has_active_suggestion_for_pattern(&pattern) {
            return;
        }

        let suggestion = AllowlistSuggestion {
            id: new_suggestion_id(),
            domain: job.host.clone(),
            pattern: pattern.clone(),
            resolved_ips: ips,
            port: job.port,
            tunnel_rtt_ms: job.tunnel_rtt_ms,
            direct_rtt_ms: direct.rtt_ms,
            tunnel_bytes: job.tunnel_bytes,
            created_at_ms: now,
            status: SuggestionStatus::Pending,
        };

        if let Err(e) = store::upsert_suggestion(suggestion.clone()) {
            log_line(&format!("suggest store failed: {e}"));
            return;
        }
        self.stats.mark_suggest(&job.host_key, now);
        log_line(&format!(
            "suggest id={} pattern={pattern}",
            suggestion.id
        ));
    }
}

/// Apply accepted pattern to settings `pass_extra` on disk.
pub fn apply_pattern_to_settings(pattern: &str) -> Result<(), String> {
    use crate::settings::{default_settings_path, load_settings_from_path, save_settings_to_path};

    let path = default_settings_path();
    let mut file = load_settings_from_path(&path).map_err(|e| e.to_string())?;
    let pat = pattern.trim();
    if pat.is_empty() {
        return Err("empty pattern".into());
    }
    if !file
        .global
        .default_rules
        .pass_extra
        .iter()
        .any(|p| p == pat)
    {
        file.global.default_rules.pass_extra.push(pat.to_string());
    }
    save_settings_to_path(&path, &file).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggest_pattern_wildcard() {
        assert_eq!(suggest_pattern("www.example.com"), "*.example.com");
        assert_eq!(suggest_pattern("example.com"), "*.example.com");
    }

    #[test]
    fn verdict_cases() {
        assert!(verdict_direct_ok(100.0, 130.0, 1.3));
        assert!(!verdict_direct_ok(200.0, 130.0, 1.3));
    }
}
