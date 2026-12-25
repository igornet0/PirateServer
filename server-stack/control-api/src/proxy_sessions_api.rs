//! REST for managed gRPC proxy sessions (inbounds): policy with `-1` = unlimited in JSON.

use crate::error::ApiError;
use crate::proxy_tunnel_redis;
use crate::{check_api_bearer, project_or_default, ApiState};
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};
use axum::Json;
use deploy_control::IngressReloadOutcome;
use deploy_db::GrpcProxySessionRow;
use deploy_proto::deploy::{
    ProxyAccessSchedule, ProxyAccessWindow, ProxyConnectionPolicy,
};
use serde::{Deserialize, Serialize};
use xray_export::{
    build_share_uri, build_subscription_body, build_xray_client_config, detect_subscription_format,
    SubscriptionFormat, XrayExportOptions,
};

fn is_false_bool(v: &bool) -> bool {
    !*v
}

fn ingress_reload_to_out(o: IngressReloadOutcome) -> IngressReloadStatusOut {
    IngressReloadStatusOut {
        ok: o.ok,
        skipped: o.skipped,
        message: o.message,
        ports: o.ports,
    }
}

fn log_ingress_reload(out: &IngressReloadOutcome) {
    if out.ok {
        if !out.ports.is_empty() {
            tracing::info!(ports = ?out.ports, "sing-box ingress reloaded");
        }
        return;
    }
    if out.skipped {
        tracing::info!(
            message = out.message.as_deref().unwrap_or(""),
            "sing-box ingress reload skipped"
        );
        return;
    }
    tracing::warn!(
        message = out.message.as_deref().unwrap_or(""),
        "sing-box ingress reload failed"
    );
}

#[derive(Serialize)]
pub struct IngressReloadStatusOut {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "is_false_bool")]
    pub skipped: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<u16>,
}

fn trim_host_base(raw: Option<&str>) -> Option<String> {
    raw.map(|s| s.trim().trim_end_matches('/').to_string())
        .filter(|s| !s.is_empty())
}

fn traffic_grpc_url(state: &ApiState) -> Result<String, ApiError> {
    let url = state
        .traffic_public_host
        .as_deref()
        .or(state.grpc_public_url.as_deref())
        .ok_or_else(|| {
            ApiError::service_unavailable(
                "set DEPLOY_TRAFFIC_PUBLIC_HOST or DEPLOY_GRPC_PUBLIC_URL for client gRPC endpoint",
            )
        })?;
    if url.trim().is_empty() {
        return Err(ApiError::service_unavailable(
            "DEPLOY_TRAFFIC_PUBLIC_HOST / DEPLOY_GRPC_PUBLIC_URL is empty",
        ));
    }
    Ok(url.trim().trim_end_matches('/').to_string())
}

fn traffic_tls_sni(state: &ApiState, traffic_base: &str) -> String {
    if let Some(sni) = state
        .subscription_tls_sni
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if sni.contains("://") {
            if let Ok(u) = url::Url::parse(sni) {
                if let Some(h) = u.host_str() {
                    return h.to_string();
                }
            }
        }
        return sni
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap_or(sni)
            .split(':')
            .next()
            .unwrap_or(sni)
            .to_string();
    }
    if traffic_base.contains("://") {
        if let Ok(u) = url::Url::parse(traffic_base) {
            if let Some(h) = u.host_str() {
                return h.to_string();
            }
        }
    }
    traffic_base
        .split('/')
        .next()
        .unwrap_or(traffic_base)
        .split(':')
        .next()
        .unwrap_or(traffic_base)
        .to_string()
}

fn bootstrap_url_for_row(state: &ApiState, row: &GrpcProxySessionRow) -> Option<String> {
    let base = trim_host_base(state.bootstrap_public_host.as_deref())?;
    let id = row.public_id.as_deref()?.trim();
    if id.is_empty() {
        return None;
    }
    Some(format!("{base}/{id}"))
}

fn catalog_url_for_row(state: &ApiState, row: &GrpcProxySessionRow) -> Option<String> {
    let base = trim_host_base(
        state
            .traffic_public_host
            .as_deref()
            .or(state.subscription_public_base.as_deref()),
    )?;
    let slug = row.catalog_slug.as_deref()?.trim();
    let item = row
        .catalog_item_base
        .as_deref()
        .or(row.public_id.as_deref())?
        .trim();
    if slug.is_empty() || item.is_empty() {
        return None;
    }
    Some(format!("{base}/catalog/{slug}/{item}"))
}

fn pirate_board_cmd(bootstrap_url: &str) -> String {
    format!(
        "pirate-vpn board --settings ~/pirate-vpn.conf --url {bootstrap_url}"
    )
}

/// Pairing gRPC connect URL for VPN auth bundle: catalog path on :443 when available.
fn pairing_connect_auth(
    local_auth: Option<&deploy_control::LocalClientConnect>,
    catalog_url: Option<&str>,
) -> Option<deploy_control::LocalClientConnect> {
    let lc = local_auth?;
    if let Some(cu) = catalog_url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(deploy_control::LocalClientConnect {
            token: lc.token.clone(),
            url: cu.to_string(),
            pairing: lc.pairing.clone(),
        })
    } else {
        Some(lc.clone())
    }
}

fn auth_vpn_bundle(
    id: &str,
    url: &str,
    session_token: &str,
    auth: Option<&deploy_control::LocalClientConnect>,
) -> serde_json::Value {
    let mut obj = serde_json::Map::new();
    obj.insert("id".into(), serde_json::Value::String(id.to_string()));
    obj.insert("url".into(), serde_json::Value::String(url.to_string()));
    obj.insert("key".into(), serde_json::Value::String(session_token.to_string()));
    if let Some(lc) = auth {
        let mut auth_obj = serde_json::Map::new();
        if !lc.token.trim().is_empty() {
            auth_obj.insert("token".into(), serde_json::Value::String(lc.token.clone()));
        }
        if !lc.url.trim().is_empty() {
            auth_obj.insert("url".into(), serde_json::Value::String(lc.url.clone()));
        }
        if !lc.pairing.trim().is_empty() {
            auth_obj.insert("pairing".into(), serde_json::Value::String(lc.pairing.clone()));
        }
        if !auth_obj.is_empty() {
            obj.insert("auth".into(), serde_json::Value::Object(auth_obj));
        }
    }
    serde_json::Value::Object(obj)
}

fn auth_vpn_cmd(bundle: &serde_json::Value) -> String {
    let compact = serde_json::to_string(bundle).unwrap_or_default();
    format!("pirate-vpn auth '{compact}'")
}

#[derive(Deserialize)]
pub struct ProxySessionsQuery {
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
    #[serde(default)]
    pub revoked: Option<bool>,
}

#[derive(Deserialize)]
pub struct ProxyPolicyIn {
    pub max_session_duration_sec: Option<i64>,
    pub traffic_total_bytes: Option<i64>,
    pub traffic_bytes_in_limit: Option<i64>,
    pub traffic_bytes_out_limit: Option<i64>,
    pub active_idle_timeout_sec: Option<u32>,
    pub access_schedule: Option<serde_json::Value>,
    #[serde(default)]
    pub never_expires: Option<bool>,
    #[serde(default)]
    pub limit_duration_by_active_time: Option<bool>,
    /// Omitted = server default (`DEPLOY_DEFAULT_MAX_DEVICES_PER_SESSION`); `-1` = unlimited; `>= 0` = explicit cap.
    #[serde(default)]
    pub max_concurrent_devices_per_session: Option<i64>,
}

#[derive(Deserialize)]
pub struct IngressIn {
    pub protocol: i32,
    pub listen_port: u32,
    #[serde(default)]
    pub listen_udp_port: Option<u32>,
    pub config: serde_json::Value,
    #[serde(default)]
    pub tls: Option<serde_json::Value>,
    #[serde(default)]
    pub template_version: Option<u32>,
}

#[derive(Deserialize)]
pub struct CreateProxySessionBody {
    pub board_label: String,
    pub policy: ProxyPolicyIn,
    #[serde(default)]
    pub recipient_client_pubkey_b64: Option<String>,
    pub wire_mode: Option<i32>,
    /// Object or string; stringified for deploy-server `wire_config_json`.
    #[serde(default)]
    pub wire_config: Option<serde_json::Value>,
    #[serde(default)]
    pub ingress: Option<IngressIn>,
    /// vpn-client / Xray traffic rules; persisted in policy_json.client_settings on server.
    #[serde(default)]
    pub client_settings: Option<serde_json::Value>,
}

#[derive(Deserialize)]
pub struct PatchProxySessionBody {
    pub policy: ProxyPolicyIn,
    #[serde(default)]
    pub wire_mode: Option<i32>,
    #[serde(default)]
    pub wire_config: Option<serde_json::Value>,
    #[serde(default)]
    pub ingress: Option<IngressIn>,
    /// When true, clears public ingress for this session (`ingress_protocol` = 0 on server).
    #[serde(default)]
    pub ingress_clear: Option<bool>,
}

#[derive(Serialize)]
pub struct ProxyPolicyOut {
    pub max_session_duration_sec: i64,
    pub traffic_total_bytes: i64,
    pub traffic_bytes_in_limit: i64,
    pub traffic_bytes_out_limit: i64,
    pub active_idle_timeout_sec: Option<u32>,
    pub access_schedule: Option<serde_json::Value>,
    pub never_expires: bool,
    pub limit_duration_by_active_time: bool,
    /// `None` = server default; `Some(-1)` = unlimited; `Some(n)` = explicit cap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_concurrent_devices_per_session: Option<i64>,
}

#[derive(Serialize)]
pub struct ProxySessionRowOut {
    pub session_id: String,
    pub board_label: String,
    pub client_pubkey_b64: String,
    pub created_at_unix_ms: i64,
    pub expires_at_unix_ms: i64,
    pub policy: ProxyPolicyOut,
    pub bytes_in: i64,
    pub bytes_out: i64,
    pub active_ms: i64,
    pub last_activity_unix_ms: i64,
    pub revoked: bool,
    pub wire_mode: Option<i32>,
    pub wire_config: Option<serde_json::Value>,
    pub ingress_protocol: Option<i32>,
    pub ingress_listen_port: Option<i32>,
    pub ingress_listen_udp_port: Option<i32>,
    pub ingress_config: Option<serde_json::Value>,
    pub ingress_tls: Option<serde_json::Value>,
    pub ingress_template_version: i32,
    /// Open proxy tunnels for this session (Redis `DEPLOY_REDIS_URL`); `None` if Redis not configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_tunnels_online: Option<u64>,
    /// Cumulative tunnel opens tracked in Redis since keys exist; `None` if Redis not configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proxy_tunnels_total: Option<u64>,
    /// Client traffic rules from policy_json (vpn-client bundles / Xray routing).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_settings: Option<serde_json::Value>,
}

#[derive(Serialize)]
pub struct ProxySessionsPage {
    pub items: Vec<ProxySessionRowOut>,
}

#[derive(Serialize)]
pub struct CreateProxySessionResponse {
    pub session_id: String,
    pub session_token: String,
    pub expires_at_unix_ms: i64,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription_url: Option<String>,
    /// Public URL for `GET` JSON (gRPC endpoint + session metadata); needs `DEPLOY_SUBSCRIPTION_PUBLIC_HOST` and `DEPLOY_GRPC_PUBLIC_URL`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pirate_bootstrap_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bootstrap_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub public_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_item_base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pirate_board_cmd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_vpn_bundle: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_vpn_cmd: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ingress_reload: Option<IngressReloadStatusOut>,
}

#[derive(Serialize)]
pub struct PatchProxySessionResponse {
    pub status: String,
    pub expires_at_unix_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ingress_reload: Option<IngressReloadStatusOut>,
}

#[derive(Serialize)]
pub struct RevokeProxySessionResponse {
    pub revoked: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ingress_reload: Option<IngressReloadStatusOut>,
}

#[derive(Deserialize)]
struct AccessScheduleJson {
    timezone: String,
    windows: Vec<AccessWindowJson>,
}

#[derive(Deserialize)]
struct AccessWindowJson {
    days: Vec<u32>,
    start: String,
    end: String,
}

#[derive(Deserialize)]
struct StoredPolicy {
    max_session_duration_sec: Option<u64>,
    traffic_total_bytes: Option<u64>,
    traffic_bytes_in_limit: Option<u64>,
    traffic_bytes_out_limit: Option<u64>,
    active_idle_timeout_sec: Option<u32>,
    access_schedule: Option<serde_json::Value>,
    #[serde(default)]
    never_expires: bool,
    #[serde(default)]
    limit_duration_by_active_time: bool,
    #[serde(default)]
    max_concurrent_devices_per_session: Option<u32>,
    #[serde(default)]
    client_settings: Option<serde_json::Value>,
}

fn traffic_to_json(lim: Option<u64>) -> i64 {
    match lim {
        None | Some(0) => -1,
        Some(n) => n as i64,
    }
}

fn duration_to_json(sec: Option<u64>) -> i64 {
    match sec {
        None | Some(0) => -1,
        Some(n) => n as i64,
    }
}

fn row_to_out(row: deploy_db::GrpcProxySessionRow) -> Result<ProxySessionRowOut, ApiError> {
    let expires_at_ms = row.expires_at.timestamp_millis();
    let p: StoredPolicy = serde_json::from_str(&row.policy_json).unwrap_or(StoredPolicy {
        max_session_duration_sec: None,
        traffic_total_bytes: None,
        traffic_bytes_in_limit: None,
        traffic_bytes_out_limit: None,
        active_idle_timeout_sec: None,
        access_schedule: None,
        never_expires: false,
        limit_duration_by_active_time: false,
        max_concurrent_devices_per_session: None,
        client_settings: None,
    });
    let expires_display = if p.never_expires || p.max_session_duration_sec.is_none() {
        -1_i64
    } else {
        expires_at_ms
    };
    let policy = ProxyPolicyOut {
        max_session_duration_sec: duration_to_json(p.max_session_duration_sec),
        traffic_total_bytes: traffic_to_json(p.traffic_total_bytes),
        traffic_bytes_in_limit: traffic_to_json(p.traffic_bytes_in_limit),
        traffic_bytes_out_limit: traffic_to_json(p.traffic_bytes_out_limit),
        active_idle_timeout_sec: p.active_idle_timeout_sec,
        access_schedule: p.access_schedule,
        never_expires: p.never_expires,
        limit_duration_by_active_time: p.limit_duration_by_active_time,
        max_concurrent_devices_per_session: match p.max_concurrent_devices_per_session {
            None => None,
            Some(0) => Some(-1),
            Some(n) => Some(n as i64),
        },
    };
    let wire_config = match row.wire_config_json.as_deref() {
        None => None,
        Some(s) => mask_wire_config_json(s)?,
    };
    let ingress_config = match row.ingress_config_json.as_deref() {
        None => None,
        Some(s) => mask_wire_config_json(s)?,
    };
    let ingress_tls = match row.ingress_tls_json.as_deref() {
        None => None,
        Some(s) => mask_tls_json(s)?,
    };
    Ok(ProxySessionRowOut {
        session_id: row.session_id,
        board_label: row.board_label,
        client_pubkey_b64: row.client_pubkey_b64,
        created_at_unix_ms: row.created_at.timestamp_millis(),
        expires_at_unix_ms: expires_display,
        policy,
        bytes_in: row.bytes_in,
        bytes_out: row.bytes_out,
        active_ms: row.active_ms,
        last_activity_unix_ms: row
            .last_activity_at
            .map(|t| t.timestamp_millis())
            .unwrap_or(0),
        revoked: row.revoked,
        wire_mode: row.wire_mode.map(|x| x as i32),
        wire_config,
        ingress_protocol: row.ingress_protocol.map(|x| x as i32),
        ingress_listen_port: row.ingress_listen_port,
        ingress_listen_udp_port: row.ingress_listen_udp_port,
        ingress_config,
        ingress_tls,
        ingress_template_version: row.ingress_template_version,
        proxy_tunnels_online: None,
        proxy_tunnels_total: None,
        client_settings: p.client_settings,
    })
}

fn mask_secrets_in_json(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(o) = v.as_object_mut() {
        for k in ["password", "secret", "psk"] {
            if o.contains_key(k) {
                o.insert(k.to_string(), serde_json::json!("***"));
            }
        }
    }
    v
}

fn mask_wire_config_json(raw: &str) -> Result<Option<serde_json::Value>, ApiError> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| ApiError::bad_request(format!("wire_config: {e}")))?;
    Ok(Some(mask_secrets_in_json(v)))
}

fn mask_tls_json(raw: &str) -> Result<Option<serde_json::Value>, ApiError> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let v: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| ApiError::bad_request(format!("ingress_tls: {e}")))?;
    Ok(Some(mask_secrets_in_json(v)))
}

fn optional_u64_traffic(v: Option<i64>) -> Result<Option<u64>, ApiError> {
    match v {
        None | Some(-1) => Ok(None),
        Some(n) if n >= 0 => Ok(Some(n as u64)),
        _ => Err(ApiError::bad_request(
            "traffic and duration limits must be >= 0 or -1 (unlimited)",
        )),
    }
}

fn optional_u64_duration(v: Option<i64>) -> Result<Option<u64>, ApiError> {
    match v {
        None | Some(-1) => Ok(None),
        Some(n) if n >= 0 => Ok(Some(n as u64)),
        _ => Err(ApiError::bad_request(
            "max_session_duration_sec must be >= 0 or -1",
        )),
    }
}

fn policy_in_to_proto(p: ProxyPolicyIn) -> Result<ProxyConnectionPolicy, ApiError> {
    let mut out = ProxyConnectionPolicy::default();
    out.max_session_duration_sec = optional_u64_duration(p.max_session_duration_sec)?;
    out.traffic_total_bytes = optional_u64_traffic(p.traffic_total_bytes)?;
    out.traffic_bytes_in_limit = optional_u64_traffic(p.traffic_bytes_in_limit)?;
    out.traffic_bytes_out_limit = optional_u64_traffic(p.traffic_bytes_out_limit)?;
    out.active_idle_timeout_sec = p.active_idle_timeout_sec;
    if let Some(s) = p.access_schedule {
        let sj: AccessScheduleJson =
            serde_json::from_value(s).map_err(|e| ApiError::bad_request(format!("access_schedule: {e}")))?;
        out.access_schedule = Some(ProxyAccessSchedule {
            timezone: sj.timezone,
            windows: sj
                .windows
                .into_iter()
                .map(|w| ProxyAccessWindow {
                    days: w.days,
                    start: w.start,
                    end: w.end,
                })
                .collect(),
        });
    }
    if let Some(b) = p.never_expires {
        out.never_expires = Some(b);
    }
    if let Some(b) = p.limit_duration_by_active_time {
        out.limit_duration_by_active_time = Some(b);
    }
    if let Some(n) = p.max_concurrent_devices_per_session {
        if n == -1 {
            out.max_concurrent_devices_per_session = Some(0);
        } else if n >= 0 {
            out.max_concurrent_devices_per_session = Some(n as u32);
        } else {
            return Err(ApiError::bad_request(
                "max_concurrent_devices_per_session must be >= 0 or -1 (unlimited)",
            ));
        }
    }
    Ok(out)
}

fn wire_config_to_string(v: Option<serde_json::Value>) -> Result<Option<String>, ApiError> {
    match v {
        None => Ok(None),
        Some(serde_json::Value::String(s)) => {
            if s.trim().is_empty() {
                Ok(None)
            } else {
                Ok(Some(s))
            }
        }
        Some(o) => serde_json::to_string(&o)
            .map(Some)
            .map_err(|e| ApiError::bad_request(e.to_string())),
    }
}

pub async fn api_proxy_sessions_list(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Query(q): Query<ProxySessionsQuery>,
) -> Result<Json<ProxySessionsPage>, ApiError> {
    check_api_bearer(&state, &headers)?;
    let _pid = project_or_default(&q.project);
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let rows = state
        .plane
        .list_proxy_invitations(limit, offset, q.revoked)
        .await?;
    let session_ids: Vec<String> = rows.iter().map(|r| r.session_id.clone()).collect();
    let redis_stats = match &state.tunnel_redis {
        Some(client) => proxy_tunnel_redis::fetch_session_tunnel_stats(client, &session_ids)
            .await
            .ok(),
        None => None,
    };
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let mut out = row_to_out(row)?;
        if let Some(ref m) = redis_stats {
            if let Some(&(online, total)) = m.get(&out.session_id) {
                out.proxy_tunnels_online = Some(online);
                out.proxy_tunnels_total = Some(total);
            }
        }
        items.push(out);
    }
    Ok(Json(ProxySessionsPage { items }))
}

pub async fn api_proxy_sessions_create(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Query(q): Query<ProxySessionsQuery>,
    Json(body): Json<CreateProxySessionBody>,
) -> Result<Json<CreateProxySessionResponse>, ApiError> {
    check_api_bearer(&state, &headers)?;
    let project_id = project_or_default(&q.project);
    if body.ingress.is_some() {
        if let Some(db) = state.plane.db.as_deref() {
            let max = ingress_config::ingress_max_sessions_from_env();
            let count = db
                .count_grpc_proxy_sessions(Some(false))
                .await
                .map_err(|e| ApiError::internal(e.to_string()))?;
            if count as usize >= max {
                return Err(ApiError::bad_request(format!(
                    "ingress session cap reached ({max} active sessions); revoke unused sessions or raise INGRESS_MAX_SESSIONS"
                )));
            }
        }
    }
    let project_id_for_status = project_id.clone();
    let board_label = body.board_label.clone();
    let policy = policy_in_to_proto(body.policy)?;
    let wire_json = wire_config_to_string(body.wire_config)?;
    let (
        ing_proto,
        ing_lp,
        ing_lup,
        ing_cfg,
        ing_tls,
        ing_ver,
    ) = match body.ingress {
        None => (None, None, None, None, None, None),
        Some(ref i) => {
            let cfg = serde_json::to_string(&i.config)
                .map_err(|e| ApiError::bad_request(e.to_string()))?;
            let tls = ingress_tls_json_for_create(&state, &i.tls)?;
            (
                Some(i.protocol),
                Some(i.listen_port),
                i.listen_udp_port,
                Some(cfg),
                tls,
                i.template_version,
            )
        }
    };
    let client_settings_json = match &body.client_settings {
        None => None,
        Some(v) => Some(
            serde_json::to_string(v).map_err(|e| ApiError::bad_request(e.to_string()))?,
        ),
    };
    let created = state
        .plane
        .create_proxy_invitation(
            project_id,
            body.board_label,
            policy,
            body.recipient_client_pubkey_b64,
            body.wire_mode,
            wire_json,
            ing_proto,
            ing_lp,
            ing_lup,
            ing_cfg,
            ing_tls,
            ing_ver,
            client_settings_json,
        )
        .await?;
    let r = created.response;
    let ingress_reload = created.ingress_reload.as_ref().map(|o| {
        log_ingress_reload(o);
        ingress_reload_to_out(o.clone())
    });
    let subscription_url = r.subscription_url.clone().or_else(|| {
        let tok = r.subscription_token.as_ref()?;
        let base = state.subscription_public_base.as_deref()?.trim().trim_end_matches('/');
        if base.is_empty() {
            return None;
        }
        Some(format!("{base}/api/v1/public/proxy-subscription/{tok}"))
    });
    let pirate_bootstrap_url = r.subscription_token.as_ref().and_then(|tok| {
        let base = state.subscription_public_base.as_deref()?.trim().trim_end_matches('/');
        if base.is_empty() {
            return None;
        }
        if state.grpc_public_url.as_deref().map(str::trim).filter(|s| !s.is_empty()).is_none() {
            return None;
        }
        Some(format!("{base}/api/v1/public/pirate-bootstrap/{tok}"))
    });
    let stub_row = GrpcProxySessionRow {
        session_id: r.session_id.clone(),
        client_pubkey_b64: String::new(),
        board_label: board_label.clone(),
        token_sha256_hex: String::new(),
        subscription_token: r.subscription_token.clone(),
        created_at: chrono::Utc::now(),
        expires_at: chrono::Utc::now(),
        policy_json: String::new(),
        bytes_in: 0,
        bytes_out: 0,
        active_ms: 0,
        last_activity_at: None,
        first_open_at: None,
        revoked: false,
        wire_mode: None,
        wire_config_json: None,
        ingress_protocol: None,
        ingress_listen_port: None,
        ingress_listen_udp_port: None,
        ingress_config_json: None,
        ingress_tls_json: None,
        ingress_template_version: 1,
        public_id: r.public_id.clone(),
        catalog_slug: r.catalog_slug.clone(),
        catalog_item_base: r.catalog_item_base.clone(),
    };
    let bootstrap_url = bootstrap_url_for_row(&state, &stub_row);
    let catalog_url = catalog_url_for_row(&state, &stub_row);
    let pirate_board_cmd = bootstrap_url.as_deref().map(pirate_board_cmd);
    let bundle_id = {
        let bl = board_label.trim();
        if bl.is_empty() {
            r.public_id.as_deref().unwrap_or("").trim()
        } else {
            bl
        }
    };
    let local_auth = state
        .plane
        .get_status(&project_id_for_status)
        .await
        .ok()
        .and_then(|s| s.local_client);
    let pairing_auth = pairing_connect_auth(local_auth.as_ref(), catalog_url.as_deref());
    let auth_vpn_bundle = bootstrap_url
        .as_ref()
        .filter(|_| !bundle_id.is_empty())
        .map(|u| auth_vpn_bundle(bundle_id, u, r.session_token.as_str(), pairing_auth.as_ref()));
    let auth_vpn_cmd = auth_vpn_bundle.as_ref().map(auth_vpn_cmd);
    Ok(Json(CreateProxySessionResponse {
        session_id: r.session_id,
        session_token: r.session_token,
        expires_at_unix_ms: r.expires_at_unix_ms,
        status: r.status,
        subscription_token: r.subscription_token,
        subscription_url,
        pirate_bootstrap_url,
        bootstrap_url,
        catalog_url,
        public_id: r.public_id,
        catalog_slug: r.catalog_slug,
        catalog_item_base: r.catalog_item_base,
        pirate_board_cmd,
        auth_vpn_bundle,
        auth_vpn_cmd,
        ingress_reload,
    }))
}

pub async fn api_proxy_sessions_patch(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Path(session_id): Path<String>,
    Query(q): Query<ProxySessionsQuery>,
    Json(body): Json<PatchProxySessionBody>,
) -> Result<Json<PatchProxySessionResponse>, ApiError> {
    check_api_bearer(&state, &headers)?;
    let project_id = project_or_default(&q.project);
    let policy = policy_in_to_proto(body.policy)?;
    let wire_json = wire_config_to_string(body.wire_config)?;
    let (
        ing_proto,
        ing_lp,
        ing_lup,
        ing_cfg,
        ing_tls,
        ing_ver,
    ) = if body.ingress_clear == Some(true) {
        (Some(0), None, None, None, None, None)
    } else {
        match body.ingress {
            None => (None, None, None, None, None, None),
            Some(ref i) => {
                let cfg = serde_json::to_string(&i.config)
                    .map_err(|e| ApiError::bad_request(e.to_string()))?;
                let tls = ingress_tls_json_for_create(&state, &i.tls)?;
                (
                    Some(i.protocol),
                    Some(i.listen_port),
                    i.listen_udp_port,
                    Some(cfg),
                    tls,
                    i.template_version,
                )
            }
        }
    };
    let updated = state
        .plane
        .update_proxy_invitation(
            project_id,
            session_id,
            policy,
            body.wire_mode,
            wire_json,
            ing_proto,
            ing_lp,
            ing_lup,
            ing_cfg,
            ing_tls,
            ing_ver,
        )
        .await?;
    let r = updated.response;
    let ingress_reload = updated.ingress_reload.as_ref().map(|o| {
        log_ingress_reload(o);
        ingress_reload_to_out(o.clone())
    });
    Ok(Json(PatchProxySessionResponse {
        status: r.status,
        expires_at_unix_ms: r.expires_at_unix_ms,
        ingress_reload,
    }))
}

pub async fn api_proxy_sessions_revoke(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Path(session_id): Path<String>,
) -> Result<Json<RevokeProxySessionResponse>, ApiError> {
    check_api_bearer(&state, &headers)?;
    let result = state
        .plane
        .revoke_proxy_invitation(&session_id)
        .await?;
    if result.revoked == 0 {
        return Err(ApiError::not_found("session not found"));
    }
    let ingress_reload = result.ingress_reload.as_ref().map(|o| {
        log_ingress_reload(o);
        ingress_reload_to_out(o.clone())
    });
    Ok(Json(RevokeProxySessionResponse {
        revoked: result.revoked,
        ingress_reload,
    }))
}

fn xray_export_opts(state: &ApiState) -> Result<XrayExportOptions, ApiError> {
    let host = state.subscription_server_hostname.as_deref().ok_or_else(|| {
        ApiError::service_unavailable(
            "set DEPLOY_SUBSCRIPTION_PUBLIC_HOST (or CONTROL_API_SUBSCRIPTION_PUBLIC_HOST) to the public hostname used for ingress",
        )
    })?;
    if host.trim().is_empty() {
        return Err(ApiError::service_unavailable(
            "DEPLOY_SUBSCRIPTION_PUBLIC_HOST is empty",
        ));
    }
    Ok(XrayExportOptions {
        server_address: host.trim().to_string(),
        tls_server_name: state.subscription_tls_sni.clone(),
    })
}

fn subscription_url_for_row(state: &ApiState, row: &GrpcProxySessionRow) -> Option<String> {
    let tok = row.subscription_token.as_ref()?;
    let base = state.subscription_public_base.as_deref()?.trim().trim_end_matches('/');
    if base.is_empty() {
        return None;
    }
    Some(format!("{base}/api/v1/public/proxy-subscription/{tok}"))
}

fn default_ingress_tls_json(state: &ApiState) -> Option<String> {
    let host = state
        .subscription_server_hostname
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    serde_json::to_string(&serde_json::json!({
        "enabled": true,
        "server_name": host,
    }))
    .ok()
}

fn ingress_tls_json_for_create(state: &ApiState, tls: &Option<serde_json::Value>) -> Result<Option<String>, ApiError> {
    match tls {
        None => Ok(default_ingress_tls_json(state)),
        Some(t) => {
            if let Some(params) = ingress_config::reality::reality_tls_from_hint(t)
                .map_err(|e| ApiError::bad_request(e))?
            {
                let doc = ingress_config::reality::build_reality_tls_json(&params);
                return Ok(Some(
                    serde_json::to_string(&doc).map_err(|e| ApiError::bad_request(e.to_string()))?,
                ));
            }
            Ok(Some(
                serde_json::to_string(t).map_err(|e| ApiError::bad_request(e.to_string()))?,
            ))
        }
    }
}

fn xray_doc_for_row(
    state: &ApiState,
    row: &deploy_db::GrpcProxySessionRow,
) -> Result<serde_json::Value, ApiError> {
    let opts = xray_export_opts(state)?;
    build_xray_client_config(row, &opts).map_err(ApiError::bad_request)
}

#[derive(Serialize)]
pub struct ProxySessionIngressExport {
    pub xray_config: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub share_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscription_url: Option<String>,
}

#[derive(Deserialize)]
pub struct SubscriptionQuery {
    pub format: Option<String>,
}

pub async fn api_public_proxy_subscription(
    State(state): State<ApiState>,
    Path(token): Path<String>,
    headers: HeaderMap,
    Query(query): Query<SubscriptionQuery>,
) -> Result<Response, ApiError> {
    let row = state
        .plane
        .fetch_proxy_invitation_by_subscription_token(token.trim())
        .await?
        .ok_or_else(|| ApiError::not_found("unknown subscription"))?;
    if row.revoked {
        return Err(ApiError::not_found("subscription revoked"));
    }
    if let Some(msg) = deploy_core::session_policy::session_public_access_denied(
        &row.policy_json,
        row.expires_at,
        row.active_ms,
        chrono::Utc::now(),
    ) {
        return Err(ApiError::not_found(msg));
    }
    if row.ingress_protocol.is_none() {
        return Err(ApiError::not_found(
            "public ingress is not enabled for this session",
        ));
    }
    let opts = xray_export_opts(&state)?;
    let format = detect_subscription_format(
        headers
            .get(header::USER_AGENT)
            .and_then(|v| v.to_str().ok()),
        headers.get(header::ACCEPT).and_then(|v| v.to_str().ok()),
        query.format.as_deref(),
    );
    match format {
        SubscriptionFormat::XrayJson => {
            let doc = build_xray_client_config(&row, &opts).map_err(ApiError::bad_request)?;
            Ok((
                [(header::CONTENT_TYPE, "application/json")],
                Json(doc),
            )
                .into_response())
        }
        SubscriptionFormat::PlainUri | SubscriptionFormat::Base64Uri => {
            let body =
                build_subscription_body(&row, &opts, format).map_err(ApiError::bad_request)?;
            Ok((
                [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                body,
            )
                .into_response())
        }
    }
}

/// Public JSON for pirate-client: gRPC URL (from env) plus session metadata. Session auth token is not stored server-side; use `session_token` from create response or a full Inbounds export.
#[derive(Serialize)]
pub struct PirateBootstrapOut {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub version: u32,
    pub grpc_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traffic_base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub catalog_item_base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stealth_mode: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transport_mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grpc_tls_sni: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grpc_connect_ips: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grpc_keep_alive_interval_secs: Option<u64>,
    pub session_id: String,
    pub board_label: String,
    pub subscription_token: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_token: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_token_note: Option<&'static str>,
    pub expires_at_unix_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wire_mode: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wire_config: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub policy: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vpn_client_min_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vpn_client_update_url: Option<String>,
    /// Client traffic rules (vpn-client bundles / Xray routing); from policy_json.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_settings: Option<serde_json::Value>,
    /// Accumulated active time with traffic (ms), for client countdown sync.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_ms: Option<i64>,
}

const SESSION_TOKEN_NOTE: &str = "Session auth secret was shown only once at creation; paste it from that dialog or from a full Inbounds export (Copy JSON).";

fn vpn_client_update_url(state: &ApiState) -> Option<String> {
    let base = state
        .subscription_public_base
        .as_deref()
        .or(state.control_api_public_url.as_deref())
        .or(state.traffic_public_host.as_deref())
        .or(state.bootstrap_public_host.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())?;
    Some(format!("{base}/api/v1/public/vpn-client/update"))
}

async fn enrich_bootstrap_vpn_fields(
    state: &ApiState,
    mut out: PirateBootstrapOut,
) -> Result<PirateBootstrapOut, ApiError> {
    out.vpn_client_update_url = vpn_client_update_url(state);
    if let Some(ref db) = state.plane.db {
        let policy = db
            .vpn_client_get_policy()
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?;
        if policy.min_version != "0.0.0" {
            out.vpn_client_min_version = Some(policy.min_version);
        }
    }
    Ok(out)
}

fn bootstrap_out_from_row(state: &ApiState, row: &GrpcProxySessionRow, subscription_token: String) -> Result<PirateBootstrapOut, ApiError> {
    if row.revoked {
        return Err(ApiError::not_found("subscription revoked"));
    }
    if let Some(msg) = deploy_core::session_policy::session_public_access_denied(
        &row.policy_json,
        row.expires_at,
        row.active_ms,
        chrono::Utc::now(),
    ) {
        return Err(ApiError::not_found(msg));
    }
    let traffic_base = traffic_grpc_url(state)?;
    let wire_config = row
        .wire_config_json
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|s| serde_json::from_str(s).ok());
    let policy = serde_json::from_str::<StoredPolicy>(&row.policy_json).ok();
    let client_settings = policy
        .as_ref()
        .and_then(|p| p.client_settings.clone())
        .map(|mut cs| {
            if cs.get("udp_relay_enabled").is_none() {
                cs["udp_relay_enabled"] = serde_json::json!(true);
            }
            if cs.get("udp_relay_mode").is_none() {
                cs["udp_relay_mode"] = serde_json::json!("full");
            }
            cs
        })
        .or_else(|| {
            Some(serde_json::json!({
                "udp_relay_enabled": true,
                "udp_relay_mode": "full",
            }))
        });
    let policy = policy.map(|p| {
        serde_json::json!({
            "max_session_duration_sec": duration_to_json(p.max_session_duration_sec),
            "traffic_total_bytes": traffic_to_json(p.traffic_total_bytes),
            "traffic_bytes_in_limit": traffic_to_json(p.traffic_bytes_in_limit),
            "traffic_bytes_out_limit": traffic_to_json(p.traffic_bytes_out_limit),
            "active_idle_timeout_sec": p.active_idle_timeout_sec,
            "access_schedule": p.access_schedule,
            "never_expires": p.never_expires,
            "limit_duration_by_active_time": p.limit_duration_by_active_time,
            "max_concurrent_devices_per_session": match p.max_concurrent_devices_per_session {
                None => serde_json::Value::Null,
                Some(0) => serde_json::json!(-1),
                Some(n) => serde_json::json!(n),
            },
        })
    });
    let catalog_item_base = row
        .catalog_item_base
        .clone()
        .or_else(|| row.public_id.clone());
    Ok(PirateBootstrapOut {
        kind: "pirate-bootstrap",
        version: 1,
        grpc_url: traffic_base.clone(),
        traffic_base: Some(traffic_base.clone()),
        catalog_name: row.catalog_slug.clone(),
        catalog_item_base: catalog_item_base.clone(),
        stealth_mode: Some(true),
        transport_mode: Some("tcp".to_string()),
        grpc_tls_sni: Some(traffic_tls_sni(state, &traffic_base)),
        grpc_connect_ips: state.grpc_connect_ips.clone(),
        grpc_keep_alive_interval_secs: Some(30),
        session_id: row.session_id.clone(),
        board_label: row.board_label.clone(),
        subscription_token,
        session_token: None,
        session_token_note: Some(SESSION_TOKEN_NOTE),
        expires_at_unix_ms: row.expires_at.timestamp_millis(),
        wire_mode: row.wire_mode.map(|x| x as i32),
        wire_config,
        policy,
        vpn_client_min_version: None,
        vpn_client_update_url: vpn_client_update_url(state),
        client_settings,
        active_ms: Some(row.active_ms.max(0)),
    })
}

pub async fn api_public_pirate_bootstrap(
    State(state): State<ApiState>,
    Path(token): Path<String>,
) -> Result<Json<PirateBootstrapOut>, ApiError> {
    let row = state
        .plane
        .fetch_proxy_invitation_by_subscription_token(token.trim())
        .await?
        .ok_or_else(|| ApiError::not_found("unknown subscription"))?;
    let subscription_token = row
        .subscription_token
        .clone()
        .unwrap_or_else(|| token.trim().to_string());
    let out = bootstrap_out_from_row(&state, &row, subscription_token)?;
    Ok(Json(enrich_bootstrap_vpn_fields(&state, out).await?))
}

pub async fn api_public_bootstrap_by_id(
    State(state): State<ApiState>,
    Path(public_id): Path<String>,
) -> Result<Json<PirateBootstrapOut>, ApiError> {
    let row = state
        .plane
        .fetch_proxy_invitation_by_public_id(public_id.trim())
        .await?
        .ok_or_else(|| ApiError::not_found("unknown bootstrap id"))?;
    let subscription_token = row
        .subscription_token
        .clone()
        .unwrap_or_default();
    let out = bootstrap_out_from_row(&state, &row, subscription_token)?;
    Ok(Json(enrich_bootstrap_vpn_fields(&state, out).await?))
}

pub async fn api_public_catalog_bootstrap(
    State(state): State<ApiState>,
    Path((catalog_name, item_id)): Path<(String, String)>,
) -> Result<Json<PirateBootstrapOut>, ApiError> {
    let base = deploy_core::catalog_names::catalog_item_id_base(&item_id);
    let row = state
        .plane
        .fetch_proxy_invitation_by_catalog_item_base(base)
        .await?
        .ok_or_else(|| ApiError::not_found("unknown catalog item"))?;
    if let Some(ref slug) = row.catalog_slug {
        if slug != catalog_name.trim() {
            // Client may rotate catalog_name; only item_id base is authoritative.
            let _ = catalog_name;
        }
    }
    let subscription_token = row.subscription_token.clone().unwrap_or_default();
    let out = bootstrap_out_from_row(&state, &row, subscription_token)?;
    Ok(Json(enrich_bootstrap_vpn_fields(&state, out).await?))
}

#[derive(Deserialize)]
pub struct ClaimProxySessionBody {
    pub session_token: String,
    pub client_pubkey_b64: String,
}

#[derive(Serialize)]
pub struct ClaimProxySessionResponse {
    pub ok: bool,
    pub session_id: String,
    pub status: String,
}

pub async fn api_public_proxy_sessions_claim(
    State(state): State<ApiState>,
    Json(body): Json<ClaimProxySessionBody>,
) -> Result<Json<ClaimProxySessionResponse>, ApiError> {
    let result = state
        .plane
        .claim_proxy_session_pubkey(&body.session_token, &body.client_pubkey_b64)
        .await?;
    use deploy_db::ClaimGrpcProxySessionResult as R;
    match result {
        R::Claimed { session_id } | R::AlreadyClaimed { session_id } => Ok(Json(
            ClaimProxySessionResponse {
                ok: true,
                session_id,
                status: "claimed".into(),
            },
        )),
        R::AlreadyClaimedByOther => Err(ApiError::forbidden(
            "session already claimed by another client key",
        )),
        R::NotFound => Err(ApiError::not_found("invalid session token")),
        R::Revoked => Err(ApiError::not_found("session revoked")),
        R::Expired => Err(ApiError::not_found("session expired")),
        R::InvalidPubkey => Err(ApiError::bad_request("client_pubkey_b64 is empty")),
    }
}

pub async fn api_proxy_session_xray_config(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Path(session_id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    check_api_bearer(&state, &headers)?;
    let row = state
        .plane
        .fetch_proxy_invitation(&session_id)
        .await?
        .ok_or_else(|| ApiError::not_found("session not found"))?;
    if row.revoked {
        return Err(ApiError::not_found("session revoked"));
    }
    if row.ingress_protocol.is_none() {
        return Err(ApiError::not_found(
            "public ingress is not enabled for this session",
        ));
    }
    let doc = xray_doc_for_row(&state, &row)?;
    Ok(Json(doc))
}

pub async fn api_proxy_session_ingress_export(
    State(state): State<ApiState>,
    headers: HeaderMap,
    Path(session_id): Path<String>,
) -> Result<Json<ProxySessionIngressExport>, ApiError> {
    check_api_bearer(&state, &headers)?;
    let row = state
        .plane
        .fetch_proxy_invitation(&session_id)
        .await?
        .ok_or_else(|| ApiError::not_found("session not found"))?;
    if row.revoked {
        return Err(ApiError::not_found("session revoked"));
    }
    if row.ingress_protocol.is_none() {
        return Err(ApiError::not_found(
            "public ingress is not enabled for this session",
        ));
    }
    let opts = xray_export_opts(&state)?;
    let xray_config = build_xray_client_config(&row, &opts).map_err(ApiError::bad_request)?;
    let share_uri = build_share_uri(&row, &opts).ok();
    let subscription_url = subscription_url_for_row(&state, &row);
    Ok(Json(ProxySessionIngressExport {
        xray_config,
        share_uri,
        subscription_url,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use deploy_control::LocalClientConnect;

    fn sample_local_auth() -> LocalClientConnect {
        LocalClientConnect {
            token: "tok".into(),
            url: "https://shop.example.com".into(),
            pairing: "pair-code".into(),
        }
    }

    #[test]
    fn pairing_connect_auth_uses_catalog_url() {
        let lc = sample_local_auth();
        let out = pairing_connect_auth(
            Some(&lc),
            Some("https://shop.example.com/catalog/telegram/abc123"),
        )
        .unwrap();
        assert_eq!(out.url, "https://shop.example.com/catalog/telegram/abc123");
        assert_eq!(out.token, "tok");
        assert_eq!(out.pairing, "pair-code");
    }

    #[test]
    fn pairing_connect_auth_fallback_without_catalog() {
        let lc = sample_local_auth();
        let out = pairing_connect_auth(Some(&lc), None).unwrap();
        assert_eq!(out.url, "https://shop.example.com");
    }

    #[test]
    fn pairing_connect_auth_none_when_no_local_auth() {
        assert!(pairing_connect_auth(None, Some("https://shop.example.com/catalog/x/y")).is_none());
    }

    #[test]
    fn auth_vpn_bundle_auth_url_is_catalog_when_stealth() {
        let lc = sample_local_auth();
        let catalog = "https://shop.example.com/catalog/discord/pub1";
        let auth = pairing_connect_auth(Some(&lc), Some(catalog));
        let bundle = auth_vpn_bundle(
            "vpn-1",
            "https://shop.example.com/pub1",
            "session-key",
            auth.as_ref(),
        );
        let auth_obj = bundle.get("auth").unwrap().as_object().unwrap();
        assert_eq!(
            auth_obj.get("url").unwrap().as_str().unwrap(),
            catalog
        );
        assert_eq!(
            bundle.get("url").unwrap().as_str().unwrap(),
            "https://shop.example.com/pub1"
        );
    }

    /// Mirrors bootstrap_out_from_row calendar gate: never_expires must not 404 on stale expires_at.
    #[test]
    fn bootstrap_gate_never_expires_allows_stale_expires_at() {
        use chrono::TimeZone;
        let policy_json = r#"{"never_expires":true,"max_session_duration_sec":7200}"#;
        let expires_at = chrono::Utc.with_ymd_and_hms(2020, 1, 1, 0, 0, 0).unwrap();
        let now = chrono::Utc.with_ymd_and_hms(2026, 6, 14, 0, 0, 0).unwrap();
        assert!(
            deploy_core::session_policy::session_public_access_denied(
                policy_json,
                expires_at,
                0,
                now,
            )
            .is_none()
        );
    }
}
