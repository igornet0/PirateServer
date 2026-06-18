//! VPN client OTA releases: admin upload/publish + public update manifest.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::header;
use axum::http::HeaderMap;
use axum::response::IntoResponse;
use axum::Json;
use deploy_control::{commit_uploaded_temp_file, normalize_rel_path, resolve_existing_path};
use deploy_db::{update_required, VpnClientReleaseRow};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use uuid::Uuid;

use crate::error::ApiError;
use crate::storage_api::storage_cfg;
use crate::{check_api_bearer, ApiState};

const RESERVED_TMP: &str = ".pirate-tmp";

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.as_bytes().iter().all(|b| b.is_ascii_hexdigit())
}

fn session_is_expired_ms(updated_at_ms: i64, ttl_secs: u64, now_ms: i64) -> bool {
    let ttl_ms = (ttl_secs as i64).saturating_mul(1000);
    now_ms.saturating_sub(updated_at_ms) > ttl_ms
}

fn require_db(s: &ApiState) -> Result<&deploy_db::DbStore, ApiError> {
    s.plane
        .db
        .as_deref()
        .ok_or_else(|| ApiError::service_unavailable("metadata database is not configured"))
}

fn public_download_base(s: &ApiState) -> Result<String, ApiError> {
    let base = s
        .subscription_public_base
        .as_deref()
        .or(s.control_api_public_url.as_deref())
        .or(s.traffic_public_host.as_deref())
        .or(s.bootstrap_public_host.as_deref())
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .ok_or_else(|| {
            ApiError::service_unavailable(
                "set DEPLOY_SUBSCRIPTION_PUBLIC_HOST or DEPLOY_CONTROL_API_PUBLIC_URL for VPN client download URLs",
            )
        })?;
    Ok(base.trim_end_matches('/').to_string())
}

fn storage_rel_path(version: &str, platform: &str, arch: &str, artifact_kind: &str) -> String {
    format!(
        "releases/vpn-client/{version}/{platform}-{arch}/pirate-vpn-ui-{platform}-{arch}-{version}.{artifact_kind}"
    )
}

fn validate_platform_arch(platform: &str, arch: &str) -> Result<(), ApiError> {
    match platform {
        "macos" | "linux" | "windows" => {}
        _ => return Err(ApiError::bad_request("platform must be macos, linux, or windows")),
    }
    match arch {
        "amd64" | "arm64" => {}
        _ => return Err(ApiError::bad_request("arch must be amd64 or arm64")),
    }
    Ok(())
}

fn validate_artifact_kind(kind: &str) -> Result<(), ApiError> {
    match kind {
        "tgz" | "dmg" | "zip" => Ok(()),
        _ => Err(ApiError::bad_request("artifact_kind must be tgz, dmg, or zip")),
    }
}

#[derive(Debug, Clone)]
pub(crate) struct VpnClientUploadSessionState {
    pub tmp_path: PathBuf,
    pub file_bytes: u64,
    pub file_sha256: String,
    pub version: String,
    pub platform: String,
    pub arch: String,
    pub artifact_kind: String,
    pub notes: Option<String>,
    pub received_bytes: u64,
    pub updated_at_ms: i64,
}

pub(crate) async fn cleanup_expired_vpn_client_upload_sessions(s: &ApiState) {
    let now = now_ms();
    let mut expired_paths = Vec::<PathBuf>::new();
    {
        let mut sessions = s.vpn_client_upload_sessions.lock().await;
        sessions.retain(|_, sess| {
            if session_is_expired_ms(
                sess.updated_at_ms,
                s.vpn_client_upload_session_ttl_secs,
                now,
            ) {
                expired_paths.push(sess.tmp_path.clone());
                false
            } else {
                true
            }
        });
    }
    for p in expired_paths {
        let _ = tokio::fs::remove_file(&p).await;
    }
}

#[derive(Serialize)]
pub struct VpnClientReleaseOut {
    pub id: i64,
    pub version: String,
    pub platform: String,
    pub arch: String,
    pub artifact_kind: String,
    pub storage_path: String,
    pub sha256: String,
    pub size_bytes: i64,
    pub notes: Option<String>,
    pub published: bool,
    pub published_at_unix_ms: Option<i64>,
    pub created_at_unix_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

impl VpnClientReleaseOut {
    fn from_row(row: VpnClientReleaseRow, download_url: Option<String>) -> Self {
        Self {
            id: row.id,
            version: row.version,
            platform: row.platform,
            arch: row.arch,
            artifact_kind: row.artifact_kind,
            storage_path: row.storage_path,
            sha256: row.sha256,
            size_bytes: row.size_bytes,
            notes: row.notes,
            published: row.published,
            published_at_unix_ms: row.published_at.map(|t| t.timestamp_millis()),
            created_at_unix_ms: row.created_at.timestamp_millis(),
            download_url,
        }
    }
}

#[derive(Serialize)]
pub struct VpnClientReleasesListOut {
    pub min_version: String,
    pub min_version_updated_at_unix_ms: i64,
    pub releases: Vec<VpnClientReleaseOut>,
}

/// `GET /api/v1/vpn-client/releases`
pub async fn api_vpn_client_releases_list(
    State(s): State<ApiState>,
    headers: HeaderMap,
) -> Result<Json<VpnClientReleasesListOut>, ApiError> {
    check_api_bearer(&s, &headers)?;
    let db = require_db(&s)?;
    let policy = db.vpn_client_get_policy().await.map_err(|e| ApiError::internal(e.to_string()))?;
    let rows = db.vpn_client_list_releases().await.map_err(|e| ApiError::internal(e.to_string()))?;
    let base = public_download_base(&s).ok();
    let releases = rows
        .into_iter()
        .map(|r| {
            let url = if r.published {
                base.as_ref().map(|b| format!("{b}/api/v1/public/vpn-client/download/{}", r.id))
            } else {
                None
            };
            VpnClientReleaseOut::from_row(r, url)
        })
        .collect();
    Ok(Json(VpnClientReleasesListOut {
        min_version: policy.min_version,
        min_version_updated_at_unix_ms: policy.updated_at.timestamp_millis(),
        releases,
    }))
}

#[derive(Deserialize)]
pub struct VpnClientUploadSessionCreateBody {
    pub version: String,
    pub platform: String,
    pub arch: String,
    pub artifact_kind: String,
    pub file_bytes: u64,
    pub file_sha256: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Serialize)]
pub struct VpnClientUploadSessionCreateOut {
    pub upload_id: String,
    pub chunk_bytes: usize,
}

/// `POST /api/v1/vpn-client/releases/upload-sessions`
pub async fn api_vpn_client_upload_session_create(
    State(s): State<ApiState>,
    headers: HeaderMap,
    Json(body): Json<VpnClientUploadSessionCreateBody>,
) -> Result<Json<VpnClientUploadSessionCreateOut>, ApiError> {
    check_api_bearer(&s, &headers)?;
    cleanup_expired_vpn_client_upload_sessions(&s).await;
    let cfg = storage_cfg(&s)?;
    validate_platform_arch(&body.platform, &body.arch)?;
    validate_artifact_kind(&body.artifact_kind)?;
    let version = body.version.trim();
    if version.is_empty() {
        return Err(ApiError::bad_request("version is required"));
    }
    if body.file_bytes == 0 {
        return Err(ApiError::bad_request("file_bytes must be > 0"));
    }
    if body.file_bytes > cfg.max_upload_bytes {
        return Err(ApiError::bad_request(format!(
            "file_bytes exceeds PIRATE_STORAGE_MAX_UPLOAD_BYTES ({})",
            cfg.max_upload_bytes
        )));
    }
    if !is_sha256_hex(body.file_sha256.trim()) {
        return Err(ApiError::bad_request("file_sha256 must be 64-char hex"));
    }
    let upload_id = Uuid::new_v4().to_string();
    let tmp_dir = cfg.root.join(RESERVED_TMP);
    tokio::fs::create_dir_all(&tmp_dir)
        .await
        .map_err(|e| ApiError::internal(format!("vpn upload tmp mkdir: {e}")))?;
    let tmp_path = tmp_dir.join(format!("vpn_client_upload_{upload_id}"));
    tokio::fs::File::create(&tmp_path)
        .await
        .map_err(|e| ApiError::internal(format!("vpn upload tmp create: {e}")))?;
    let now = now_ms();
    {
        let mut sessions = s.vpn_client_upload_sessions.lock().await;
        sessions.insert(
            upload_id.clone(),
            VpnClientUploadSessionState {
                tmp_path,
                file_bytes: body.file_bytes,
                file_sha256: body.file_sha256.trim().to_lowercase(),
                version: version.to_string(),
                platform: body.platform.trim().to_string(),
                arch: body.arch.trim().to_string(),
                artifact_kind: body.artifact_kind.trim().to_string(),
                notes: body.notes.map(|n| n.trim().to_string()).filter(|n| !n.is_empty()),
                received_bytes: 0,
                updated_at_ms: now,
            },
        );
    }
    Ok(Json(VpnClientUploadSessionCreateOut {
        upload_id,
        chunk_bytes: s.vpn_client_upload_session_chunk_bytes,
    }))
}

#[derive(Serialize)]
pub struct VpnClientUploadSessionChunkOut {
    pub received_bytes: u64,
}

/// `PUT /api/v1/vpn-client/releases/upload-sessions/:upload_id/chunk?offset=`
pub async fn api_vpn_client_upload_session_chunk(
    State(s): State<ApiState>,
    AxumPath(upload_id): AxumPath<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<VpnClientUploadSessionChunkOut>, ApiError> {
    check_api_bearer(&s, &headers)?;
    cleanup_expired_vpn_client_upload_sessions(&s).await;
    let offset: u64 = query
        .get("offset")
        .ok_or_else(|| ApiError::bad_request("missing query parameter `offset`"))?
        .parse()
        .map_err(|_| ApiError::bad_request("invalid query parameter `offset`"))?;
    let snapshot = {
        let sessions = s.vpn_client_upload_sessions.lock().await;
        let Some(sess) = sessions.get(&upload_id).cloned() else {
            return Err(ApiError::bad_request("unknown vpn client upload session"));
        };
        if session_is_expired_ms(
            sess.updated_at_ms,
            s.vpn_client_upload_session_ttl_secs,
            now_ms(),
        ) {
            return Err(ApiError::bad_request("vpn client upload session expired"));
        }
        sess
    };
    if offset != snapshot.received_bytes {
        return Err(ApiError::bad_request(format!(
            "invalid offset: expected current={} got offset={}",
            snapshot.received_bytes, offset
        )));
    }
    if body.is_empty() {
        return Err(ApiError::bad_request("chunk body must not be empty"));
    }
    let next = offset.saturating_add(body.len() as u64);
    if next > snapshot.file_bytes {
        return Err(ApiError::bad_request("chunk exceeds declared file_bytes"));
    }
    let mut f = tokio::fs::OpenOptions::new()
        .append(true)
        .open(&snapshot.tmp_path)
        .await
        .map_err(|e| ApiError::internal(format!("vpn upload append open: {e}")))?;
    f.write_all(&body)
        .await
        .map_err(|e| ApiError::internal(format!("vpn upload append write: {e}")))?;
    f.sync_all()
        .await
        .map_err(|e| ApiError::internal(format!("vpn upload append fsync: {e}")))?;
    let updated = {
        let mut sessions = s.vpn_client_upload_sessions.lock().await;
        let Some(sess) = sessions.get_mut(&upload_id) else {
            return Err(ApiError::bad_request("unknown vpn client upload session"));
        };
        sess.received_bytes = next;
        sess.updated_at_ms = now_ms();
        sess.received_bytes
    };
    Ok(Json(VpnClientUploadSessionChunkOut {
        received_bytes: updated,
    }))
}

/// `POST /api/v1/vpn-client/releases/upload-sessions/:upload_id/complete`
pub async fn api_vpn_client_upload_session_complete(
    State(s): State<ApiState>,
    AxumPath(upload_id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<VpnClientReleaseOut>, ApiError> {
    check_api_bearer(&s, &headers)?;
    cleanup_expired_vpn_client_upload_sessions(&s).await;
    let cfg = storage_cfg(&s)?;
    let db = require_db(&s)?;
    let sess = {
        let mut sessions = s.vpn_client_upload_sessions.lock().await;
        sessions
            .remove(&upload_id)
            .ok_or_else(|| ApiError::bad_request("unknown vpn client upload session"))?
    };
    if session_is_expired_ms(
        sess.updated_at_ms,
        s.vpn_client_upload_session_ttl_secs,
        now_ms(),
    ) {
        let _ = tokio::fs::remove_file(&sess.tmp_path).await;
        return Err(ApiError::bad_request("vpn client upload session expired"));
    }
    if sess.received_bytes != sess.file_bytes {
        let _ = tokio::fs::remove_file(&sess.tmp_path).await;
        return Err(ApiError::bad_request(format!(
            "upload incomplete: received={} expected={}",
            sess.received_bytes, sess.file_bytes
        )));
    }
    let mut f = tokio::fs::File::open(&sess.tmp_path)
        .await
        .map_err(|e| ApiError::internal(format!("vpn upload open for sha256: {e}")))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f
            .read(&mut buf)
            .await
            .map_err(|e| ApiError::internal(format!("vpn upload read for sha256: {e}")))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual_sha256 = format!("{:x}", hasher.finalize());
    if actual_sha256 != sess.file_sha256 {
        let _ = tokio::fs::remove_file(&sess.tmp_path).await;
        return Err(ApiError::bad_request("file_sha256 mismatch after upload"));
    }
    let rel = storage_rel_path(
        &sess.version,
        &sess.platform,
        &sess.arch,
        &sess.artifact_kind,
    );
    normalize_rel_path(&rel).map_err(|e| ApiError::bad_request(e.to_string()))?;
    commit_uploaded_temp_file(&cfg, Some(db), &rel, &sess.tmp_path)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let row = db
        .vpn_client_insert_release(
            &sess.version,
            &sess.platform,
            &sess.arch,
            &sess.artifact_kind,
            &rel,
            &actual_sha256,
            sess.file_bytes as i64,
            sess.notes.as_deref(),
        )
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(VpnClientReleaseOut::from_row(row, None)))
}

/// `DELETE /api/v1/vpn-client/releases/upload-sessions/:upload_id`
pub async fn api_vpn_client_upload_session_delete(
    State(s): State<ApiState>,
    AxumPath(upload_id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    check_api_bearer(&s, &headers)?;
    let removed = {
        let mut sessions = s.vpn_client_upload_sessions.lock().await;
        sessions.remove(&upload_id)
    };
    if let Some(sess) = removed {
        let _ = tokio::fs::remove_file(&sess.tmp_path).await;
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct VpnClientPublishBody {
    #[serde(default)]
    pub bump_min_version: bool,
}

/// `POST /api/v1/vpn-client/releases/:id/publish`
pub async fn api_vpn_client_release_publish(
    State(s): State<ApiState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
    Json(body): Json<VpnClientPublishBody>,
) -> Result<Json<VpnClientReleaseOut>, ApiError> {
    check_api_bearer(&s, &headers)?;
    let db = require_db(&s)?;
    let row = db
        .vpn_client_set_published(id, true)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("release"))?;
    if body.bump_min_version {
        let _ = db
            .vpn_client_set_min_version(&row.version)
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?;
    }
    let base = public_download_base(&s).ok();
    let url = base.map(|b| format!("{b}/api/v1/public/vpn-client/download/{}", row.id));
    Ok(Json(VpnClientReleaseOut::from_row(row, url)))
}

/// `POST /api/v1/vpn-client/releases/:id/unpublish`
pub async fn api_vpn_client_release_unpublish(
    State(s): State<ApiState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> Result<Json<VpnClientReleaseOut>, ApiError> {
    check_api_bearer(&s, &headers)?;
    let db = require_db(&s)?;
    let row = db
        .vpn_client_set_published(id, false)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("release"))?;
    Ok(Json(VpnClientReleaseOut::from_row(row, None)))
}

/// `DELETE /api/v1/vpn-client/releases/:id`
pub async fn api_vpn_client_release_delete(
    State(s): State<ApiState>,
    AxumPath(id): AxumPath<i64>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    check_api_bearer(&s, &headers)?;
    let db = require_db(&s)?;
    let ok = db
        .vpn_client_delete_release(id)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    if !ok {
        return Err(ApiError::not_found("release"));
    }
    Ok(Json(serde_json::json!({ "ok": true })))
}

#[derive(Deserialize)]
pub struct VpnClientReleasePolicyPatch {
    pub min_version: String,
}

/// `PATCH /api/v1/vpn-client/release-policy`
pub async fn api_vpn_client_release_policy_patch(
    State(s): State<ApiState>,
    headers: HeaderMap,
    Json(body): Json<VpnClientReleasePolicyPatch>,
) -> Result<Json<serde_json::Value>, ApiError> {
    check_api_bearer(&s, &headers)?;
    let db = require_db(&s)?;
    let min = body.min_version.trim();
    if min.is_empty() {
        return Err(ApiError::bad_request("min_version is required"));
    }
    if semver::Version::parse(min).is_err() {
        return Err(ApiError::bad_request("min_version must be valid semver"));
    }
    let policy = db
        .vpn_client_set_min_version(min)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    Ok(Json(serde_json::json!({
        "min_version": policy.min_version,
        "min_version_updated_at_unix_ms": policy.updated_at.timestamp_millis(),
    })))
}

#[derive(Deserialize)]
pub struct VpnClientPublicUpdateQuery {
    pub platform: String,
    pub arch: String,
    pub version: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VpnClientPublicReleaseOut {
    pub id: i64,
    pub version: String,
    pub download_url: String,
    pub sha256: String,
    pub size_bytes: i64,
    pub artifact_kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VpnClientPublicUpdateOut {
    pub update_required: bool,
    pub min_version: String,
    pub current_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<VpnClientPublicReleaseOut>,
    pub vpn_client_update_url: String,
}

/// `GET /api/v1/public/vpn-client/update`
pub async fn api_public_vpn_client_update(
    State(s): State<ApiState>,
    Query(q): Query<VpnClientPublicUpdateQuery>,
) -> Result<Json<VpnClientPublicUpdateOut>, ApiError> {
    validate_platform_arch(q.platform.trim(), q.arch.trim())?;
    let db = require_db(&s)?;
    let policy = db.vpn_client_get_policy().await.map_err(|e| ApiError::internal(e.to_string()))?;
    let current = q.version.trim();
    let required = update_required(current, &policy.min_version);
    let base = public_download_base(&s)?;
    let update_url = format!("{base}/api/v1/public/vpn-client/update");
    let release = if required {
        db.vpn_client_best_published_release(q.platform.trim(), q.arch.trim(), &policy.min_version)
            .await
            .map_err(|e| ApiError::internal(e.to_string()))?
            .map(|r| VpnClientPublicReleaseOut {
                id: r.id,
                version: r.version.clone(),
                download_url: format!("{base}/api/v1/public/vpn-client/download/{}", r.id),
                sha256: r.sha256,
                size_bytes: r.size_bytes,
                artifact_kind: r.artifact_kind,
                notes: r.notes,
            })
    } else {
        None
    };
    Ok(Json(VpnClientPublicUpdateOut {
        update_required: required,
        min_version: policy.min_version,
        current_version: current.to_string(),
        release,
        vpn_client_update_url: update_url,
    }))
}

/// `GET /api/v1/public/vpn-client/download/:id`
pub async fn api_public_vpn_client_download(
    State(s): State<ApiState>,
    AxumPath(id): AxumPath<i64>,
) -> Result<impl IntoResponse, ApiError> {
    let db = require_db(&s)?;
    let row = db
        .vpn_client_get_release(id)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?
        .ok_or_else(|| ApiError::not_found("release"))?;
    if !row.published {
        return Err(ApiError::not_found("release not published"));
    }
    let cfg = storage_cfg(&s)?;
    let p = resolve_existing_path(&cfg.root, &row.storage_path)?;
    if !p.is_file() {
        return Err(ApiError::not_found("artifact file missing on storage"));
    }
    let name = Path::new(&row.storage_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "pirate-vpn-ui".to_string());
    let data = tokio::fs::read(&p)
        .await
        .map_err(|e| ApiError::internal(e.to_string()))?;
    let dispo = format!("attachment; filename=\"{}\"", name.replace('\"', "'"));
    Ok((
        [
            (header::CONTENT_TYPE, "application/octet-stream".to_string()),
            (header::CONTENT_DISPOSITION, dispo),
        ],
        axum::body::Body::from(data),
    ))
}
