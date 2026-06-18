//! control-api proxy-session endpoints + local VPN bundle apply.

use super::auth;
use super::rest::{format_control_api_http_error, normalize_base, project_param};
use crate::connection::{clear_control_api_jwt, load_control_api_base};
use deploy_client::internet_proxy::default_settings_path;

fn client() -> Result<(String, String), String> {
    let base =
        load_control_api_base().ok_or_else(|| "control-api base URL is not set".to_string())?;
    let base = normalize_base(&base);
    let token = auth::bearer()?;
    Ok((base, token))
}

fn get_json(path: &str, query: &[(&str, &str)], action: &str) -> Result<String, String> {
    let (base, token) = client()?;
    let url = format!("{base}{path}");
    let resp = crate::http_client::blocking_client()?
        .get(&url)
        .query(query)
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let body = resp.text().map_err(|e| e.to_string())?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        let _ = clear_control_api_jwt();
        return Err("control-api returned 401; sign in again".into());
    }
    if !status.is_success() {
        return Err(format_control_api_http_error(status, &body, action));
    }
    Ok(body)
}

fn post_json(path: &str, query: &[(&str, &str)], body: &str, action: &str) -> Result<String, String> {
    let (base, token) = client()?;
    let url = format!("{base}{path}");
    let resp = crate::http_client::blocking_client()?
        .post(&url)
        .query(query)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().map_err(|e| e.to_string())?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        let _ = clear_control_api_jwt();
        return Err("control-api returned 401; sign in again".into());
    }
    if !status.is_success() {
        return Err(format_control_api_http_error(status, &text, action));
    }
    Ok(text)
}

fn patch_json(path: &str, query: &[(&str, &str)], body: &str, action: &str) -> Result<String, String> {
    let (base, token) = client()?;
    let url = format!("{base}{path}");
    let resp = crate::http_client::blocking_client()?
        .patch(&url)
        .query(query)
        .header("Authorization", format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .map_err(|e| e.to_string())?;
    let status = resp.status();
    let text = resp.text().map_err(|e| e.to_string())?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        let _ = clear_control_api_jwt();
        return Err("control-api returned 401; sign in again".into());
    }
    if !status.is_success() {
        return Err(format_control_api_http_error(status, &text, action));
    }
    Ok(text)
}

/// `GET /api/v1/proxy-sessions?project=…`
pub fn control_api_fetch_proxy_sessions_json(
    project_id: &str,
    limit: Option<u32>,
    offset: Option<u32>,
    revoked: Option<bool>,
) -> Result<String, String> {
    let pid = project_param(project_id)?;
    let mut q: Vec<(&str, &str)> = vec![("project", pid.as_str())];
    let limit_s;
    let offset_s;
    let revoked_s;
    if let Some(l) = limit {
        limit_s = l.to_string();
        q.push(("limit", limit_s.as_str()));
    }
    if let Some(o) = offset {
        offset_s = o.to_string();
        q.push(("offset", offset_s.as_str()));
    }
    if let Some(r) = revoked {
        revoked_s = r.to_string();
        q.push(("revoked", revoked_s.as_str()));
    }
    get_json("/api/v1/proxy-sessions", &q, "list proxy sessions")
}

/// `POST /api/v1/proxy-sessions?project=…`
pub fn control_api_create_proxy_session_json(project_id: &str, body_json: &str) -> Result<String, String> {
    let pid = project_param(project_id)?;
    post_json(
        "/api/v1/proxy-sessions",
        &[("project", pid.as_str())],
        body_json,
        "create proxy session",
    )
}

/// `POST /api/v1/proxy-sessions/:id/revoke?project=…`
pub fn control_api_revoke_proxy_session_json(project_id: &str, session_id: &str) -> Result<String, String> {
    let pid = project_param(project_id)?;
    let sid = session_id.trim();
    if sid.is_empty() {
        return Err("session_id required".into());
    }
    let path = format!("/api/v1/proxy-sessions/{sid}/revoke");
    post_json(&path, &[("project", pid.as_str())], "{}", "revoke proxy session")
}

/// `PATCH /api/v1/proxy-sessions/:id?project=…`
pub fn control_api_patch_proxy_session_json(
    project_id: &str,
    session_id: &str,
    body_json: &str,
) -> Result<String, String> {
    let pid = project_param(project_id)?;
    let sid = session_id.trim();
    if sid.is_empty() {
        return Err("session_id required".into());
    }
    let path = format!("/api/v1/proxy-sessions/{sid}");
    patch_json(
        &path,
        &[("project", pid.as_str())],
        body_json,
        "update proxy session",
    )
}

/// `GET /api/v1/bootstrap-hints`
pub fn control_api_fetch_bootstrap_hints_json() -> Result<String, String> {
    get_json("/api/v1/bootstrap-hints", &[], "bootstrap hints")
}

/// `GET /api/v1/proxy-sessions/:id/ingress-export?project=…`
pub fn control_api_fetch_proxy_session_ingress_export_json(
    project_id: &str,
    session_id: &str,
) -> Result<String, String> {
    let pid = project_param(project_id)?;
    let sid = session_id.trim();
    if sid.is_empty() {
        return Err("session_id required".into());
    }
    let path = format!("/api/v1/proxy-sessions/{sid}/ingress-export");
    get_json(&path, &[("project", pid.as_str())], "fetch proxy session ingress export")
}

/// Apply `pirate-vpn-auth` bundle locally (same as `pirate auth-vpn`).
pub fn control_api_apply_auth_vpn_bundle(bundle_json: &str) -> Result<String, String> {
    let settings = default_settings_path();
    let profile = crate::tokio_runtime::block_on(async {
        deploy_client::auth_vpn::apply_bundle(bundle_json, &settings).await
    })?;
    serde_json::to_string(&profile).map_err(|e| e.to_string())
}

/// List saved VPN profiles from `vpn-profiles.json`.
pub fn control_api_list_vpn_profiles_json() -> Result<String, String> {
    let store = deploy_client::auth_vpn::load_vpn_profiles()?;
    serde_json::to_string(&store).map_err(|e| e.to_string())
}
