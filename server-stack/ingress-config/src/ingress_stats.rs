//! Poll sing-box Clash API and persist ingress traffic / active time into `grpc_proxy_session`.

use chrono::{DateTime, Utc};
use deploy_core::session_policy::{
    active_time_budget_exhausted, session_calendar_expired, traffic_limits_exceeded,
    wall_clock_max_duration_exceeded, SessionQuotaPolicy,
};
use deploy_db::{DbStore, GrpcProxySessionRow, GrpcProxyTrafficDelta};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tracing::{info, warn};

use crate::{
    build_singbox_config, ingress_inbound_tag, list_sessions_for_ingress, ClashApiOptions,
    SingboxBuildOptions,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct ConnectionState {
    upload: u64,
    download: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct SessionActivityState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_traffic_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IngressStatsState {
    #[serde(default)]
    connections: HashMap<String, ConnectionState>,
    #[serde(default)]
    sessions: HashMap<String, SessionActivityState>,
    #[serde(default)]
    pending_singbox_reload: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_singbox_reload_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Deserialize)]
struct ClashConnectionsResponse {
    #[serde(default)]
    connections: Vec<ClashConnection>,
}

#[derive(Debug, Deserialize)]
struct ClashConnection {
    id: String,
    #[serde(default)]
    upload: u64,
    #[serde(default)]
    download: u64,
    #[serde(default)]
    metadata: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct IngressStatsSyncOptions {
    pub database_url: String,
    pub state_path: PathBuf,
    pub singbox_output: PathBuf,
    pub clash_api: ClashApiOptions,
    pub reload_cmd: Option<String>,
    pub singbox_opts: SingboxBuildOptions,
    pub clash_http_timeout: Duration,
    pub max_connections_tracked: usize,
    pub reload_debounce: Duration,
}

impl IngressStatsSyncOptions {
    pub fn from_env() -> Self {
        let state_path = std::env::var("INGRESS_STATS_STATE_PATH")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/var/lib/pirate/ingress-stats-state.json"));
        let singbox_output = std::env::var("INGRESS_OUTPUT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from("/etc/sing-box/config.json"));
        let reload_cmd = std::env::var("INGRESS_RELOAD_CMD")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let database_url = std::env::var("DATABASE_URL").unwrap_or_default();
        let clash_api = ClashApiOptions::from_env();
        let singbox_opts = SingboxBuildOptions::default();
        Self {
            database_url,
            state_path,
            singbox_output,
            clash_api,
            reload_cmd,
            singbox_opts,
            clash_http_timeout: clash_http_timeout_from_env(),
            max_connections_tracked: max_connections_tracked_from_env(),
            reload_debounce: reload_debounce_from_env(),
        }
    }
}

#[derive(Debug, Default)]
struct SessionDeltas {
    bytes_in: u64,
    bytes_out: u64,
    active_ms: i64,
}

pub async fn run_sync_once(opts: &IngressStatsSyncOptions) -> Result<(), String> {
    if opts.database_url.trim().is_empty() {
        return Err("DATABASE_URL is empty".into());
    }
    let db = DbStore::connect(&opts.database_url)
        .await
        .map_err(|e| e.to_string())?;
    let rows = list_sessions_for_ingress(&db)
        .await
        .map_err(|e| e.to_string())?;

    let tag_to_session: HashMap<String, (String, String)> = rows
        .iter()
        .filter(|r| !r.revoked && r.ingress_protocol.is_some())
        .map(|r| {
            (
                ingress_inbound_tag(&r.session_id),
                (r.session_id.clone(), r.client_pubkey_b64.clone()),
            )
        })
        .collect();

    if tag_to_session.is_empty() {
        return Ok(());
    }

    let session_to_pk: HashMap<String, String> = tag_to_session
        .values()
        .map(|(sid, pk)| (sid.clone(), pk.clone()))
        .collect();

    let snapshot = fetch_clash_connections(&opts.clash_api, opts.clash_http_timeout).await?;
    let mut state = load_state(&opts.state_path)?;
    let now = Utc::now();
    let mut per_session: HashMap<String, SessionDeltas> = HashMap::new();
    let mut seen_ids = HashSet::new();
    let mut conn_per_session: HashMap<String, usize> = HashMap::new();
    let max_tracked = opts.max_connections_tracked;

    for conn in &snapshot.connections {
        seen_ids.insert(conn.id.clone());
        let Some(tag) = inbound_tag_from_connection(conn) else {
            continue;
        };
        let Some((session_id, _pk)) = tag_to_session.get(&tag) else {
            continue;
        };
        *conn_per_session.entry(session_id.clone()).or_default() += 1;

        if state.connections.len() >= max_tracked && !state.connections.contains_key(&conn.id) {
            continue;
        }

        let prev = state
            .connections
            .get(&conn.id)
            .cloned()
            .unwrap_or_default();
        let du = conn.upload.saturating_sub(prev.upload);
        let dd = conn.download.saturating_sub(prev.download);
        if du > 0 || dd > 0 {
            let entry = per_session.entry(session_id.clone()).or_default();
            entry.bytes_in = entry.bytes_in.saturating_add(du);
            entry.bytes_out = entry.bytes_out.saturating_add(dd);
            let sess = state.sessions.entry(session_id.clone()).or_default();
            if let Some(last) = sess.last_traffic_at {
                let policy = rows
                    .iter()
                    .find(|r| r.session_id == *session_id)
                    .map(|r| SessionQuotaPolicy::from_policy_json(&r.policy_json))
                    .unwrap_or_default();
                let gap_ms = (now - last).num_milliseconds().max(0) as u64;
                let idle_ms = policy.idle_timeout_sec().saturating_mul(1000);
                if gap_ms <= idle_ms {
                    let entry = per_session.get_mut(session_id).unwrap();
                    entry.active_ms = entry
                        .active_ms
                        .saturating_add(i64::try_from(gap_ms).unwrap_or(i64::MAX));
                }
            }
            sess.last_traffic_at = Some(now);
        }
        state.connections.insert(
            conn.id.clone(),
            ConnectionState {
                upload: conn.upload,
                download: conn.download,
            },
        );
    }

    if state.connections.len() > max_tracked {
        warn!(
            tracked = state.connections.len(),
            max = max_tracked,
            "ingress stats: connection state map over cap; pruning stale entries"
        );
    }
    state.connections.retain(|id, _| seen_ids.contains(id));

    let mut traffic_batch: Vec<GrpcProxyTrafficDelta> = Vec::new();
    for (session_id, deltas) in &per_session {
        if deltas.bytes_in == 0 && deltas.bytes_out == 0 && deltas.active_ms == 0 {
            continue;
        }
        let Some(pk) = session_to_pk.get(session_id) else {
            continue;
        };
        traffic_batch.push(GrpcProxyTrafficDelta {
            session_id: session_id.clone(),
            client_pubkey_b64: pk.clone(),
            delta_in: deltas.bytes_in,
            delta_out: deltas.bytes_out,
            active_ms_delta: deltas.active_ms,
        });
    }

    if !traffic_batch.is_empty() {
        db.batch_increment_grpc_proxy_session_traffic(
            &traffic_batch,
            now,
            Some(now),
        )
        .await
        .map_err(|e| e.to_string())?;
        for d in &traffic_batch {
            info!(
                session_id = %d.session_id,
                bytes_in = d.delta_in,
                bytes_out = d.delta_out,
                active_ms = d.active_ms_delta,
                "ingress stats flushed"
            );
        }
    }

    let mut revoked_any = false;
    for (session_id, pk) in &session_to_pk {
        if enforce_session_quota(&db, session_id, pk).await? {
            revoked_any = true;
        }
    }

    for row in &rows {
        if row.revoked || row.ingress_protocol.is_none() {
            continue;
        }
        let policy = SessionQuotaPolicy::from_policy_json(&row.policy_json);
        let max_dev = policy.effective_max_concurrent_devices_per_session();
        if max_dev == 0 {
            continue;
        }
        let active = conn_per_session.get(&row.session_id).copied().unwrap_or(0);
        if active > max_dev as usize {
            let n = db
                .revoke_grpc_proxy_session(&row.session_id, &row.client_pubkey_b64)
                .await
                .map_err(|e| e.to_string())?;
            if n > 0 {
                warn!(
                    session_id = %row.session_id,
                    active_connections = active,
                    max_devices = max_dev,
                    "ingress session auto-revoked (max concurrent devices exceeded)"
                );
                revoked_any = true;
            }
        }
    }

    if revoked_any {
        regenerate_singbox_config(&db, opts).await?;
        state.pending_singbox_reload = true;
    }

    maybe_run_singbox_reload(opts, &mut state).await?;

    save_state(&opts.state_path, &state)?;

    if revoked_any {
        info!("ingress session revoked; sing-box config regenerated");
    }
    Ok(())
}

async fn enforce_session_quota(
    db: &DbStore,
    session_id: &str,
    client_pubkey: &str,
) -> Result<bool, String> {
    let row = db
        .fetch_grpc_proxy_session_by_id(session_id, client_pubkey)
        .await
        .map_err(|e| e.to_string())?;
    let Some(row) = row else {
        return Ok(false);
    };
    if row.revoked {
        return Ok(false);
    }
    if !session_quota_exceeded(&row) {
        return Ok(false);
    }
    let n = db
        .revoke_grpc_proxy_session(session_id, client_pubkey)
        .await
        .map_err(|e| e.to_string())?;
    if n > 0 {
        warn!(session_id = %session_id, "ingress session auto-revoked (quota exceeded)");
        return Ok(true);
    }
    Ok(false)
}

fn session_quota_exceeded(row: &GrpcProxySessionRow) -> bool {
    let now = Utc::now();
    let policy = SessionQuotaPolicy::from_policy_json(&row.policy_json);
    let bi = row.bytes_in.max(0) as u64;
    let bo = row.bytes_out.max(0) as u64;
    session_calendar_expired(&policy.calendar, row.expires_at, now)
        || active_time_budget_exhausted(&policy.calendar, row.active_ms)
        || wall_clock_max_duration_exceeded(&policy, row.first_open_at, now)
        || traffic_limits_exceeded(&policy, bi, bo)
}

async fn regenerate_singbox_config(db: &DbStore, opts: &IngressStatsSyncOptions) -> Result<(), String> {
    let rows = list_sessions_for_ingress(db)
        .await
        .map_err(|e| e.to_string())?;
    let doc = build_singbox_config(&rows, &opts.singbox_opts)?;
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    if let Some(parent) = opts.singbox_output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&opts.singbox_output, &text).map_err(|e| e.to_string())?;
    Ok(())
}

async fn maybe_run_singbox_reload(
    opts: &IngressStatsSyncOptions,
    state: &mut IngressStatsState,
) -> Result<(), String> {
    if !state.pending_singbox_reload {
        return Ok(());
    }
    let Some(cmd) = opts.reload_cmd.as_deref() else {
        state.pending_singbox_reload = false;
        return Ok(());
    };
    let now = Utc::now();
    if let Some(last) = state.last_singbox_reload_at {
        let elapsed = now.signed_duration_since(last);
        if elapsed < chrono::Duration::from_std(opts.reload_debounce).unwrap_or_default() {
            return Ok(());
        }
    }
    let status = tokio::process::Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .await
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("INGRESS_RELOAD_CMD failed: {status}"));
    }
    state.pending_singbox_reload = false;
    state.last_singbox_reload_at = Some(now);
    info!("ingress stats: sing-box reload completed");
    Ok(())
}

fn inbound_tag_from_connection(conn: &ClashConnection) -> Option<String> {
    if let Some(typ) = conn.metadata.get("type").and_then(|v| v.as_str()) {
        if let Some((_proto, tag)) = typ.split_once('/') {
            if tag.starts_with("in-") {
                return Some(tag.to_string());
            }
        }
    }
    None
}

async fn fetch_clash_connections(
    api: &ClashApiOptions,
    timeout: Duration,
) -> Result<ClashConnectionsResponse, String> {
    let url = format!("{}/connections", api.base_url());
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| e.to_string())?;
    let mut req = client.get(&url);
    if let Some(ref secret) = api.secret {
        req = req.header("Authorization", format!("Bearer {secret}"));
    }
    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("clash api {}: {}", url, resp.status()));
    }
    resp.json::<ClashConnectionsResponse>()
        .await
        .map_err(|e| format!("clash api decode: {e}"))
}

fn clash_http_timeout_from_env() -> Duration {
    let sec = std::env::var("INGRESS_STATS_CLASH_TIMEOUT_SEC")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(10);
    Duration::from_secs(sec.max(1))
}

fn max_connections_tracked_from_env() -> usize {
    std::env::var("INGRESS_STATS_MAX_CONNECTIONS_TRACKED")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .filter(|&n| n > 0)
        .unwrap_or(50_000)
}

fn reload_debounce_from_env() -> Duration {
    let sec = std::env::var("INGRESS_RELOAD_DEBOUNCE_SEC")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(60);
    Duration::from_secs(sec)
}

fn load_state(path: &Path) -> Result<IngressStatsState, String> {
    if !path.exists() {
        return Ok(IngressStatsState::default());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    if raw.trim().is_empty() {
        return Ok(IngressStatsState::default());
    }
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

fn save_state(path: &Path, state: &IngressStatsState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbound_tag_from_metadata_type() {
        let conn = ClashConnection {
            id: "x".into(),
            upload: 0,
            download: 0,
            metadata: serde_json::json!({ "type": "vless/in-abc123" }),
        };
        assert_eq!(
            inbound_tag_from_connection(&conn).as_deref(),
            Some("in-abc123")
        );
    }

    #[test]
    fn connection_deltas_ignore_counter_reset() {
        let prev = ConnectionState {
            upload: 100,
            download: 50,
        };
        let upload = 80u64;
        let download = 40u64;
        assert_eq!(upload.saturating_sub(prev.upload), 0);
        assert_eq!(download.saturating_sub(prev.download), 0);
    }

    #[test]
    fn max_connections_tracked_default() {
        assert_eq!(max_connections_tracked_from_env(), 50_000);
    }
}
