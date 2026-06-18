//! Tauri commands for auto-allowlist suggestions.

use vpn_client::allowlist_advisor::{
    apply_pattern_to_settings, list_pending_suggestions, set_suggestion_status,
    AllowlistSuggestion, SuggestionStatus,
};
use vpn_client::settings::{
    default_settings_path, load_settings_from_path, save_settings_to_path, AutoAllowlistSettings,
};

pub fn allowlist_list_suggestions_json() -> Result<String, String> {
    let items = list_pending_suggestions();
    serde_json::to_string(&items).map_err(|e| e.to_string())
}

pub fn allowlist_list_active_json() -> Result<String, String> {
    let sf = load_settings_from_path(&default_settings_path()).map_err(|e| e.to_string())?;
    serde_json::to_string(&sf.global.default_rules.pass_extra).map_err(|e| e.to_string())
}

pub fn allowlist_get_config() -> Result<AutoAllowlistSettings, String> {
    let sf = load_settings_from_path(&default_settings_path()).map_err(|e| e.to_string())?;
    Ok(sf.global.auto_allowlist)
}

pub fn allowlist_set_config(cfg: AutoAllowlistSettings) -> Result<(), String> {
    let path = default_settings_path();
    let mut sf = load_settings_from_path(&path).map_err(|e| e.to_string())?;
    sf.global.auto_allowlist = cfg;
    save_settings_to_path(&path, &sf).map_err(|e| e.to_string())
}

pub fn allowlist_accept(id: &str) -> Result<AllowlistSuggestion, String> {
    use vpn_client::allowlist_advisor::find_suggestion;

    let suggestion = find_suggestion(id).ok_or_else(|| format!("suggestion not found: {id}"))?;
    apply_pattern_to_settings(&suggestion.pattern)?;
    set_suggestion_status(id, SuggestionStatus::Accepted)?;
    Ok(suggestion)
}

pub fn allowlist_dismiss(id: &str) -> Result<(), String> {
    set_suggestion_status(id, SuggestionStatus::Dismissed)
}

pub fn allowlist_accept_and_restart(id: &str, board_id: Option<String>) -> Result<bool, String> {
    allowlist_accept(id)?;
    crate::internet_proxy::internet_proxy_restart_if_running(board_id)
}
