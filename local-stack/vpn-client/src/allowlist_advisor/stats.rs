//! Per-domain observation counters (in-memory).

use parking_lot::Mutex;
use std::collections::HashMap;

#[derive(Debug, Clone, Default)]
pub struct DomainStats {
    pub observations: u32,
    pub total_bytes: u64,
    pub tunnel_rtt_ms: f64,
    pub last_observation_ms: i64,
    pub last_probe_ms: i64,
    pub last_suggest_ms: i64,
}

#[derive(Default)]
pub struct StatsRegistry {
    inner: Mutex<HashMap<String, DomainStats>>,
}

impl StatsRegistry {
    pub fn observe(&self, host_key: &str, tunnel_rtt_ms: f64, bytes: u64, now_ms: i64) -> DomainStats {
        let mut g = self.inner.lock();
        let e = g.entry(host_key.to_string()).or_default();
        e.observations = e.observations.saturating_add(1);
        e.total_bytes = e.total_bytes.saturating_add(bytes);
        if tunnel_rtt_ms > 0.0 {
            if e.tunnel_rtt_ms <= 0.0 {
                e.tunnel_rtt_ms = tunnel_rtt_ms;
            } else {
                e.tunnel_rtt_ms = e.tunnel_rtt_ms * 0.7 + tunnel_rtt_ms * 0.3;
            }
        }
        e.last_observation_ms = now_ms;
        e.clone()
    }

    pub fn mark_probe(&self, host_key: &str, now_ms: i64) {
        let mut g = self.inner.lock();
        if let Some(e) = g.get_mut(host_key) {
            e.last_probe_ms = now_ms;
        }
    }

    pub fn mark_suggest(&self, host_key: &str, now_ms: i64) {
        let mut g = self.inner.lock();
        if let Some(e) = g.get_mut(host_key) {
            e.last_suggest_ms = now_ms;
        }
    }

    pub fn get(&self, host_key: &str) -> Option<DomainStats> {
        self.inner.lock().get(host_key).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observe_increments() {
        let reg = StatsRegistry::default();
        let key = "www.example.com:443";
        let s1 = reg.observe(key, 120.0, 1000, 1000);
        let s2 = reg.observe(key, 140.0, 500, 2000);
        assert_eq!(s1.observations, 1);
        assert_eq!(s2.observations, 2);
        assert_eq!(s2.total_bytes, 1500);
    }

    #[test]
    fn mark_probe_updates_timestamp() {
        let reg = StatsRegistry::default();
        let key = "probe.example.com:443";
        reg.observe(key, 100.0, 0, 0);
        reg.mark_probe(key, 5000);
        let stats = reg.get(key).unwrap();
        assert_eq!(stats.last_probe_ms, 5000);
    }
}
