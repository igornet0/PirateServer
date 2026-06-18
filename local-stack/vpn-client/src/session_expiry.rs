//! Local session expiry checks (from bootstrap `expires_at_unix_ms`).

use crate::board::board_config_for_id;
use crate::settings::{load_settings_from_path, save_settings_to_path, BoardConfig, SettingsSnapshot};
use ed25519_dalek::SigningKey;
use std::path::Path;
use std::time::Instant;

pub const SESSION_EXPIRED_MSG: &str =
    "session expired: re-import a fresh VPN bundle from your administrator";

pub const ACTIVE_TIME_EXHAUSTED_MSG: &str =
    "active time budget exhausted: re-import bundle to sync usage or ask admin for more time";

const EXPIRING_SOON_MS: i64 = 24 * 60 * 60 * 1000;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionExpiryInfo {
    pub expires_at_ms: Option<i64>,
    pub expired: bool,
    pub expiring_soon: bool,
    pub unlimited: bool,
    pub remaining_ms: Option<i64>,
    pub active_time_limit_enabled: bool,
    pub active_time_budget_sec: Option<i64>,
    pub traffic_total_limit_bytes: Option<i64>,
    pub traffic_in_limit_bytes: Option<i64>,
    pub traffic_out_limit_bytes: Option<i64>,
    pub active_time_used_ms: Option<i64>,
    pub active_time_remaining_ms: Option<i64>,
}

fn session_limits_from_board(board: &BoardConfig) -> (
    bool,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
) {
    (
        board.session_limit_by_active_time,
        board.session_active_time_budget_sec,
        board.session_traffic_total_bytes_limit,
        board.session_traffic_in_bytes_limit,
        board.session_traffic_out_bytes_limit,
    )
}

fn board_has_unlimited_calendar_expiry(board: &BoardConfig) -> bool {
    if board.session_never_expires || board.session_limit_by_active_time {
        return true;
    }
    match board.session_expires_at_ms {
        None => true,
        Some(exp) if exp <= 0 => true,
        Some(_) => false,
    }
}

pub fn session_expiry_for_board(board: &BoardConfig) -> SessionExpiryInfo {
    let (active_time_limit_enabled, active_time_budget_sec, traffic_total, traffic_in, traffic_out) =
        session_limits_from_board(board);

    if board_has_unlimited_calendar_expiry(board) {
        let mut info = SessionExpiryInfo {
            expires_at_ms: None,
            expired: false,
            expiring_soon: false,
            unlimited: true,
            remaining_ms: None,
            active_time_limit_enabled,
            active_time_budget_sec,
            traffic_total_limit_bytes: traffic_total,
            traffic_in_limit_bytes: traffic_in,
            traffic_out_limit_bytes: traffic_out,
            active_time_used_ms: None,
            active_time_remaining_ms: None,
        };
        apply_active_time_remaining(board, &mut info, false, None);
        return info;
    }

    let now = now_ms();
    let exp = board.session_expires_at_ms.unwrap_or(0);
    let remaining_ms = (exp - now).max(0);

    let mut info = SessionExpiryInfo {
        expires_at_ms: Some(exp),
        expired: exp < now,
        expiring_soon: exp >= now && remaining_ms < EXPIRING_SOON_MS,
        unlimited: false,
        remaining_ms: if exp >= now { Some(remaining_ms) } else { Some(0) },
        active_time_limit_enabled,
        active_time_budget_sec,
        traffic_total_limit_bytes: traffic_total,
        traffic_in_limit_bytes: traffic_in,
        traffic_out_limit_bytes: traffic_out,
        active_time_used_ms: None,
        active_time_remaining_ms: None,
    };
    apply_active_time_remaining(board, &mut info, false, None);
    info
}

fn apply_active_time_remaining(
    board: &BoardConfig,
    info: &mut SessionExpiryInfo,
    vpn_running: bool,
    connected_at: Option<Instant>,
) {
    if !info.active_time_limit_enabled {
        return;
    }
    let Some(budget_sec) = info.active_time_budget_sec.filter(|s| *s > 0) else {
        return;
    };
    let budget_ms = budget_sec.saturating_mul(1000);
    let used = board.session_active_time_used_ms.unwrap_or(0).max(0);
    let inflight = if vpn_running {
        connected_at
            .map(|t| t.elapsed().as_millis() as i64)
            .unwrap_or(0)
    } else {
        0
    };
    info.active_time_used_ms = Some(used);
    let remaining = (budget_ms - used - inflight).max(0);
    info.active_time_remaining_ms = Some(remaining);
    if remaining <= 0 && used + inflight >= budget_ms {
        info.expired = true;
    }
}

pub fn session_expiry_for_board_with_inflight(
    board: &BoardConfig,
    vpn_running: bool,
    connected_at: Option<Instant>,
) -> SessionExpiryInfo {
    let mut info = session_expiry_for_board(board);
    apply_active_time_remaining(board, &mut info, vpn_running, connected_at);
    info
}

pub fn persist_session_active_time_used(
    board_id: &str,
    settings_path: &Path,
    additional_ms: u64,
) -> Result<(), String> {
    let mut file = load_settings_from_path(settings_path).map_err(|e| e.to_string())?;
    let board = file
        .boards
        .get_mut(board_id)
        .ok_or_else(|| format!("board not found: {board_id}"))?;
    let prev = board.session_active_time_used_ms.unwrap_or(0).max(0);
    board.session_active_time_used_ms = Some(prev + additional_ms as i64);
    save_settings_to_path(settings_path, &file).map_err(|e| e.to_string())?;
    Ok(())
}

/// Merge server `active_ms` into settings (never lower local persisted used time).
pub fn merge_session_active_time_used_ms(
    board_id: &str,
    settings_path: &Path,
    server_ms: u64,
) -> Result<(), String> {
    let mut file = load_settings_from_path(settings_path).map_err(|e| e.to_string())?;
    let board = file
        .boards
        .get_mut(board_id)
        .ok_or_else(|| format!("board not found: {board_id}"))?;
    let prev = board.session_active_time_used_ms.unwrap_or(0).max(0);
    board.session_active_time_used_ms = Some(prev.max(server_ms as i64));
    save_settings_to_path(settings_path, &file).map_err(|e| e.to_string())?;
    Ok(())
}

fn bootstrap_sync_url(board: &crate::settings::BoardConfig) -> Option<String> {
    board
        .url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && (s.starts_with("http://") || s.starts_with("https://")))
        .map(|s| s.to_string())
        .or_else(|| {
            board
                .traffic_base
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && (s.starts_with("http://") || s.starts_with("https://")))
                .map(|s| s.to_string())
        })
}

/// Pull `GetStats.active_ms` and live bootstrap policy (budget after admin extensions) into settings.
pub async fn sync_session_limits_from_server(
    board_id: &str,
    settings_path: &Path,
    endpoint: &str,
    sk: &SigningKey,
    project_id: &str,
) -> Result<(), String> {
    let (session_id, bootstrap_url) = {
        let file = load_settings_from_path(settings_path).map_err(|e| e.to_string())?;
        let board = file
            .boards
            .get(board_id)
            .ok_or_else(|| format!("board not found: {board_id}"))?;
        (board.session_id.clone(), bootstrap_sync_url(board))
    };

    let grpc_active_ms = crate::session_stats::fetch_session_active_ms(
        endpoint,
        sk,
        project_id,
        session_id.as_deref(),
    )
    .await?;

    if let Some(url) = bootstrap_url {
        match crate::bootstrap_apply::load_json_from_file_or_url(None, Some(&url)).await {
            Ok(json) => {
                let mut file =
                    load_settings_from_path(settings_path).map_err(|e| e.to_string())?;
                let board = file
                    .boards
                    .get_mut(board_id)
                    .ok_or_else(|| format!("board not found: {board_id}"))?;
                crate::bootstrap_apply::merge_session_policy_from_bootstrap(board, &json);
                let used = board.session_active_time_used_ms.unwrap_or(0).max(0);
                board.session_active_time_used_ms =
                    Some(used.max(grpc_active_ms as i64));
                save_settings_to_path(settings_path, &file).map_err(|e| e.to_string())?;
                return Ok(());
            }
            Err(e) => {
                eprintln!("pirate-vpn: bootstrap policy sync failed ({url}): {e}");
            }
        }
    }

    merge_session_active_time_used_ms(board_id, settings_path, grpc_active_ms)
}

/// Pull server `GetStats.active_ms` into `settings.json` for a board.
pub async fn sync_session_active_time_from_server(
    board_id: &str,
    settings_path: &Path,
    endpoint: &str,
    sk: &SigningKey,
    project_id: &str,
) -> Result<(), String> {
    sync_session_limits_from_server(board_id, settings_path, endpoint, sk, project_id).await
}

pub fn check_board_session_not_expired_from_snap(
    snap: &SettingsSnapshot,
    board_id: &str,
) -> Result<(), String> {
    let (board, _) = board_config_for_id(snap, board_id);
    let info = session_expiry_for_board(&board);
    if info.expired {
        if info.active_time_limit_enabled
            && info.active_time_remaining_ms == Some(0)
        {
            return Err(ACTIVE_TIME_EXHAUSTED_MSG.into());
        }
        return Err(SESSION_EXPIRED_MSG.into());
    }
    Ok(())
}

fn load_settings_snap(path: &Path) -> Result<SettingsSnapshot, String> {
    let data = load_settings_from_path(path).map_err(|e| e.to_string())?;
    Ok(SettingsSnapshot {
        path: path.to_path_buf(),
        data,
        compiled_default_rules: None,
        loaded_at: Instant::now(),
    })
}

pub fn check_board_session_not_expired(board_id: &str, settings_path: &Path) -> Result<(), String> {
    let snap = load_settings_snap(settings_path)?;
    check_board_session_not_expired_from_snap(&snap, board_id)
}

pub fn session_expiry_info(board_id: &str, settings_path: &Path) -> Result<SessionExpiryInfo, String> {
    session_expiry_info_with_inflight(board_id, settings_path, false, None)
}

pub fn session_expiry_info_with_inflight(
    board_id: &str,
    settings_path: &Path,
    vpn_running: bool,
    connected_at: Option<Instant>,
) -> Result<SessionExpiryInfo, String> {
    let snap = load_settings_snap(settings_path)?;
    let (board, _) = board_config_for_id(&snap, board_id);
    Ok(session_expiry_for_board_with_inflight(
        &board,
        vpn_running,
        connected_at,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::BoardConfig;
    use std::time::Duration;

    #[test]
    fn unlimited_when_expiry_missing() {
        let board = BoardConfig::default();
        let info = session_expiry_for_board(&board);
        assert!(info.unlimited);
        assert!(!info.expiring_soon);
        assert!(!info.expired);
    }

    #[test]
    fn unlimited_when_expiry_minus_one() {
        let mut board = BoardConfig::default();
        board.session_expires_at_ms = Some(-1);
        let info = session_expiry_for_board(&board);
        assert!(info.unlimited);
        assert!(!info.expiring_soon);
    }

    #[test]
    fn unlimited_when_active_time_policy() {
        let mut board = BoardConfig::default();
        board.session_limit_by_active_time = true;
        board.session_expires_at_ms = Some(now_ms() + 3_600_000);
        let info = session_expiry_for_board(&board);
        assert!(info.unlimited);
        assert!(!info.expiring_soon);
    }

    #[test]
    fn expiring_soon_within_24h() {
        let mut board = BoardConfig::default();
        board.session_expires_at_ms = Some(now_ms() + 2 * 3_600_000);
        let info = session_expiry_for_board(&board);
        assert!(!info.unlimited);
        assert!(info.expiring_soon);
        assert_eq!(info.remaining_ms, Some(2 * 3_600_000));
    }

    #[test]
    fn active_time_remaining_with_inflight() {
        let mut board = BoardConfig::default();
        board.session_limit_by_active_time = true;
        board.session_active_time_budget_sec = Some(3_600);
        board.session_active_time_used_ms = Some(1_000_000);
        let info = session_expiry_for_board_with_inflight(
            &board,
            true,
            Some(Instant::now() - Duration::from_secs(120)),
        );
        let remaining = info.active_time_remaining_ms.unwrap();
        assert!(remaining <= 2_600_000 - 120_000 + 1000);
        assert!(remaining >= 2_600_000 - 120_000 - 1000);
    }

    #[test]
    fn active_time_frozen_when_not_running() {
        let mut board = BoardConfig::default();
        board.session_limit_by_active_time = true;
        board.session_active_time_budget_sec = Some(3_600);
        board.session_active_time_used_ms = Some(1_000_000);
        let info = session_expiry_for_board_with_inflight(
            &board,
            false,
            Some(Instant::now() - Duration::from_secs(300)),
        );
        assert_eq!(info.active_time_remaining_ms, Some(2_600_000));
    }

    #[test]
    fn active_time_exhausted_marks_expired() {
        let mut board = BoardConfig::default();
        board.session_limit_by_active_time = true;
        board.session_active_time_budget_sec = Some(3_600);
        board.session_active_time_used_ms = Some(3_600_000);
        let info = session_expiry_for_board(&board);
        assert!(info.expired);
        assert_eq!(info.active_time_remaining_ms, Some(0));
    }

    #[test]
    fn check_session_fails_when_active_time_exhausted() {
        let mut board = BoardConfig::default();
        board.session_limit_by_active_time = true;
        board.session_active_time_budget_sec = Some(3_600);
        board.session_active_time_used_ms = Some(4_000_000);
        let mut boards = std::collections::HashMap::new();
        boards.insert("b1".to_string(), board);
        let snap = SettingsSnapshot {
            path: std::path::PathBuf::from("/tmp/settings.json"),
            data: crate::settings::SettingsFile {
                boards,
                ..Default::default()
            },
            compiled_default_rules: None,
            loaded_at: Instant::now(),
        };
        let err = check_board_session_not_expired_from_snap(&snap, "b1").unwrap_err();
        assert!(err.contains("active time"));
    }
}
