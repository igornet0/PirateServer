//! Session-scoped active time clock — one idle-aware accumulator per proxy session.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug)]
struct SessionActiveClock {
    last_bump: Option<Instant>,
    idle: Duration,
    /// Cumulative active time in microseconds (finer than ms for fast LAN/docker streams).
    accum_us: u64,
    last_flushed_us: u64,
}

impl SessionActiveClock {
    fn new(idle_secs: u64) -> Self {
        Self {
            last_bump: None,
            idle: Duration::from_secs(idle_secs.max(1)),
            accum_us: 0,
            last_flushed_us: 0,
        }
    }

    fn init_from_persisted(&mut self, persisted_ms: u64) {
        let us = persisted_ms.saturating_mul(1000);
        self.accum_us = us;
        self.last_flushed_us = us;
        self.last_bump = None;
    }

    fn bump_at(&mut self, now: Instant) {
        if let Some(prev) = self.last_bump {
            let gap = now.saturating_duration_since(prev);
            if gap <= self.idle {
                let micros = u64::try_from(gap.as_micros()).unwrap_or(u64::MAX);
                self.accum_us = self.accum_us.saturating_add(micros);
            }
        }
        self.last_bump = Some(now);
    }

    fn bump(&mut self) {
        self.bump_at(Instant::now());
    }

    fn total_ms(&self) -> u64 {
        self.accum_us / 1000
    }

    fn take_flush_delta(&mut self) -> i64 {
        let total_ms = self.total_ms();
        let flushed_ms = self.last_flushed_us / 1000;
        let delta = (total_ms as i128)
            .saturating_sub(flushed_ms as i128)
            .clamp(i64::MIN as i128, i64::MAX as i128) as i64;
        self.last_flushed_us = self.accum_us;
        delta
    }
}

struct SessionActiveEntry {
    clock: SessionActiveClock,
    open_tunnels: u32,
}

pub struct SessionActiveRegistry {
    inner: Mutex<HashMap<String, Arc<Mutex<SessionActiveEntry>>>>,
}

impl SessionActiveRegistry {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
        }
    }

    pub fn acquire(
        self: &Arc<Self>,
        session_id: &str,
        client_pubkey: &str,
        persisted_ms: u64,
        idle_secs: u64,
    ) -> Arc<SessionActiveHandle> {
        let key = format!("{session_id}:{client_pubkey}");
        let entry = {
            let mut map = self.inner.lock();
            map.entry(key.clone())
                .or_insert_with(|| {
                    let mut clock = SessionActiveClock::new(idle_secs);
                    clock.init_from_persisted(persisted_ms);
                    Arc::new(Mutex::new(SessionActiveEntry {
                        clock,
                        open_tunnels: 0,
                    }))
                })
                .clone()
        };
        {
            let mut e = entry.lock();
            if e.open_tunnels == 0 {
                e.clock.init_from_persisted(persisted_ms);
            }
            e.open_tunnels = e.open_tunnels.saturating_add(1);
        }
        Arc::new(SessionActiveHandle {
            key,
            entry,
            registry: Arc::downgrade(self),
        })
    }
}

pub struct SessionActiveHandle {
    key: String,
    entry: Arc<Mutex<SessionActiveEntry>>,
    registry: std::sync::Weak<SessionActiveRegistry>,
}

impl SessionActiveHandle {
    pub fn bump(&self) {
        self.entry.lock().clock.bump();
    }

    pub fn total_ms(&self) -> u64 {
        self.entry.lock().clock.total_ms()
    }

    pub fn take_flush_delta(&self) -> i64 {
        self.entry.lock().clock.take_flush_delta()
    }

    #[cfg(test)]
    fn bump_at_for_test(&self, now: Instant) {
        self.entry.lock().clock.bump_at(now);
    }
}

impl Drop for SessionActiveHandle {
    fn drop(&mut self) {
        let remove = {
            let mut e = self.entry.lock();
            e.open_tunnels = e.open_tunnels.saturating_sub(1);
            e.open_tunnels == 0
        };
        if remove {
            if let Some(reg) = self.registry.upgrade() {
                reg.inner.lock().remove(&self.key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_handles_share_one_active_clock() {
        let reg = Arc::new(SessionActiveRegistry::new());
        let t0 = Instant::now();
        let h1 = reg.acquire("sess", "pk", 0, 60);
        let h2 = reg.acquire("sess", "pk", 0, 60);
        let h3 = reg.acquire("sess", "pk", 0, 60);

        h1.bump_at_for_test(t0);
        h2.bump_at_for_test(t0 + Duration::from_secs(30));

        assert_eq!(h1.total_ms(), 30_000);
        assert_eq!(h2.total_ms(), 30_000);
        assert_eq!(h3.total_ms(), 30_000);

        let d1 = h1.take_flush_delta();
        assert_eq!(d1, 30_000);
        assert_eq!(h2.take_flush_delta(), 0);
        assert_eq!(h3.take_flush_delta(), 0);
    }

    #[test]
    fn idle_gap_longer_than_timeout_adds_nothing() {
        let reg = Arc::new(SessionActiveRegistry::new());
        let t0 = Instant::now();
        let h = reg.acquire("s", "p", 0, 60);
        h.bump_at_for_test(t0);
        h.bump_at_for_test(t0 + Duration::from_secs(120));
        assert_eq!(h.total_ms(), 0);
    }

    #[test]
    fn reacquire_after_all_tunnels_closed_reinits_from_persisted() {
        let reg = Arc::new(SessionActiveRegistry::new());
        let h1 = reg.acquire("s", "p", 1000, 60);
        h1.bump_at_for_test(Instant::now());
        let flushed = h1.take_flush_delta();
        assert!(flushed >= 0);
        drop(h1);

        let h2 = reg.acquire("s", "p", 1000 + flushed as u64, 60);
        assert_eq!(h2.total_ms(), 1000 + flushed as u64);
    }

    #[test]
    fn sub_millisecond_gaps_accumulate_in_microseconds() {
        let reg = Arc::new(SessionActiveRegistry::new());
        let t0 = Instant::now();
        let h = reg.acquire("s", "p", 0, 60);
        h.bump_at_for_test(t0);
        for i in 1..=1000u64 {
            h.bump_at_for_test(t0 + Duration::from_micros(i * 500));
        }
        assert!(
            h.total_ms() >= 400,
            "500µs gaps should sum to ~500ms, got {}ms",
            h.total_ms()
        );
    }
}
