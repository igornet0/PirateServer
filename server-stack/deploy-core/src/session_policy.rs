//! Shared proxy-session calendar / active-time gate helpers (control-api, deploy-server, deploy-db).

use chrono::{DateTime, Duration, Utc};
use serde::Deserialize;

pub const POLICY_FAR_FUTURE_DAYS: i64 = 36500;

/// Minimal policy fields for calendar `expires_at` column semantics.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PolicyCalendarFlags {
    #[serde(default)]
    pub never_expires: bool,
    #[serde(default)]
    pub limit_duration_by_active_time: bool,
    #[serde(default)]
    pub max_session_duration_sec: Option<u64>,
}

impl PolicyCalendarFlags {
    pub fn from_policy_json(policy_json: &str) -> Self {
        serde_json::from_str(policy_json).unwrap_or_default()
    }
}

/// `expires_at` column blocks access only for wall-clock calendar sessions.
pub fn session_calendar_expired(
    policy: &PolicyCalendarFlags,
    expires_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    if policy.never_expires || policy.limit_duration_by_active_time {
        return false;
    }
    now > expires_at
}

/// Active-time budget exhausted (bootstrap / claim gate).
pub fn active_time_budget_exhausted(policy: &PolicyCalendarFlags, active_ms: i64) -> bool {
    if !policy.limit_duration_by_active_time {
        return false;
    }
    let Some(sec) = policy.max_session_duration_sec.filter(|s| *s > 0) else {
        return false;
    };
    active_ms.max(0) >= sec.saturating_mul(1000) as i64
}

/// Returns `Some(reason)` when public bootstrap / claim should be denied.
pub fn session_public_access_denied(
    policy_json: &str,
    expires_at: DateTime<Utc>,
    active_ms: i64,
    now: DateTime<Utc>,
) -> Option<&'static str> {
    let policy = PolicyCalendarFlags::from_policy_json(policy_json);
    if session_calendar_expired(&policy, expires_at, now) {
        return Some("subscription expired");
    }
    if active_time_budget_exhausted(&policy, active_ms) {
        return Some("subscription expired");
    }
    None
}

/// Traffic and duration quota fields from `policy_json` (ingress stats sync + enforcement).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SessionQuotaPolicy {
    #[serde(flatten)]
    pub calendar: PolicyCalendarFlags,
    pub traffic_total_bytes: Option<u64>,
    pub traffic_bytes_in_limit: Option<u64>,
    pub traffic_bytes_out_limit: Option<u64>,
    #[serde(default)]
    pub active_idle_timeout_sec: Option<u32>,
    /// Max concurrent tunnels per session; `None` = server env default; `Some(0)` = unlimited.
    #[serde(default)]
    pub max_concurrent_devices_per_session: Option<u32>,
}

impl SessionQuotaPolicy {
    pub fn from_policy_json(policy_json: &str) -> Self {
        serde_json::from_str(policy_json).unwrap_or_default()
    }

    #[must_use]
    pub fn idle_timeout_sec(&self) -> u64 {
        self.active_idle_timeout_sec.unwrap_or(60).max(1) as u64
    }

    /// Effective per-session device cap for ingress enforcement. `0` = unlimited (no check).
    #[must_use]
    pub fn effective_max_concurrent_devices_per_session(&self) -> u32 {
        let mut v = match self.max_concurrent_devices_per_session {
            None => default_max_devices_per_session_from_env(),
            Some(0) => 0,
            Some(n) => n,
        };
        if let Ok(cap_s) = std::env::var("DEPLOY_MAX_DEVICES_PER_SESSION_CAP") {
            if let Ok(cap) = cap_s.parse::<u32>() {
                if cap > 0 {
                    v = v.min(cap);
                }
            }
        }
        v
    }
}

/// Default when policy omits `max_concurrent_devices_per_session` (`DEPLOY_DEFAULT_MAX_DEVICES_PER_SESSION`, default 128).
#[must_use]
pub fn default_max_devices_per_session_from_env() -> u32 {
    std::env::var("DEPLOY_DEFAULT_MAX_DEVICES_PER_SESSION")
        .ok()
        .and_then(|s| s.parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(128)
}

/// Returns true when persisted byte counters exceed any configured cap (`-1` / `0` = unlimited).
pub fn traffic_limits_exceeded(
    policy: &SessionQuotaPolicy,
    bytes_in: u64,
    bytes_out: u64,
) -> bool {
    if let Some(lim) = policy.traffic_bytes_in_limit {
        if lim > 0 && bytes_in > lim {
            return true;
        }
    }
    if let Some(lim) = policy.traffic_bytes_out_limit {
        if lim > 0 && bytes_out > lim {
            return true;
        }
    }
    if let Some(lim) = policy.traffic_total_bytes {
        if lim > 0 && bytes_in.saturating_add(bytes_out) > lim {
            return true;
        }
    }
    false
}

/// Wall-clock per-tunnel cap (`max_session_duration_sec` vs `first_open_at`).
pub fn wall_clock_max_duration_exceeded(
    policy: &SessionQuotaPolicy,
    first_open_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
) -> bool {
    if policy.calendar.limit_duration_by_active_time {
        return false;
    }
    let Some(sec) = policy.calendar.max_session_duration_sec.filter(|s| *s > 0) else {
        return false;
    };
    let Some(t0) = first_open_at else {
        return false;
    };
    (now - t0).num_seconds() > sec as i64
}

/// DB `expires_at` value when creating or updating a session row.
pub fn expires_at_from_calendar_flags(
    never_expires: bool,
    limit_duration_by_active_time: bool,
    max_session_duration_sec: Option<u64>,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    if never_expires || limit_duration_by_active_time {
        return now + Duration::days(POLICY_FAR_FUTURE_DAYS);
    }
    match max_session_duration_sec {
        None | Some(0) => now + Duration::days(POLICY_FAR_FUTURE_DAYS),
        Some(sec) => now + Duration::seconds(sec as i64),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn policy_json(never: bool, active_time: bool, max_sec: Option<u64>) -> String {
        serde_json::json!({
            "never_expires": never,
            "limit_duration_by_active_time": active_time,
            "max_session_duration_sec": max_sec,
        })
        .to_string()
    }

    #[test]
    fn never_expires_ignores_stale_expires_at() {
        let p = PolicyCalendarFlags::from_policy_json(&policy_json(true, false, Some(3600)));
        let exp = Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 6, 14, 0, 0, 0).unwrap();
        assert!(!session_calendar_expired(&p, exp, now));
    }

    #[test]
    fn active_time_ignores_stale_expires_at() {
        let p = PolicyCalendarFlags::from_policy_json(&policy_json(false, true, Some(7200)));
        let exp = Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 6, 14, 0, 0, 0).unwrap();
        assert!(!session_calendar_expired(&p, exp, now));
    }

    #[test]
    fn calendar_session_expires_when_past() {
        let p = PolicyCalendarFlags::from_policy_json(&policy_json(false, false, Some(3600)));
        let exp = Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 6, 14, 0, 0, 0).unwrap();
        assert!(session_calendar_expired(&p, exp, now));
    }

    #[test]
    fn expires_at_from_policy_uses_far_future_for_active_time() {
        let now = Utc.with_ymd_and_hms(2026, 6, 14, 12, 0, 0).unwrap();
        let exp = expires_at_from_calendar_flags(false, true, Some(7200), now);
        assert!(exp > now + Duration::days(30000));
    }

    #[test]
    fn active_time_budget_blocks_public_access() {
        let json = policy_json(false, true, Some(3600));
        let exp = Utc.with_ymd_and_hms(2030, 1, 1, 0, 0, 0).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 6, 14, 0, 0, 0).unwrap();
        assert!(session_public_access_denied(&json, exp, 3_600_000, now).is_some());
        assert!(session_public_access_denied(&json, exp, 1_000_000, now).is_none());
    }

    #[test]
    fn traffic_limits_respect_caps() {
        let p = SessionQuotaPolicy {
            traffic_total_bytes: Some(100),
            ..Default::default()
        };
        assert!(!traffic_limits_exceeded(&p, 50, 40));
        assert!(traffic_limits_exceeded(&p, 60, 50));
    }
}
