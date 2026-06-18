//! Bypass rule groups settings (developer / AI / …) for PirateVPN UI.

use vpn_client::bypass_groups::{BypassGroupInfo, BypassGroupsSettings, BYPASS_GROUP_INFOS};
use vpn_client::settings::{default_settings_path, load_settings_from_path, save_settings_to_path};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BypassGroupOption {
    pub id: String,
    pub label_en: String,
    pub label_ru: String,
}

pub fn bypass_groups_list_options() -> Vec<BypassGroupOption> {
    BYPASS_GROUP_INFOS
        .iter()
        .map(|g: &BypassGroupInfo| BypassGroupOption {
            id: g.id.to_string(),
            label_en: g.label_en.to_string(),
            label_ru: g.label_ru.to_string(),
        })
        .collect()
}

pub fn bypass_groups_get_config() -> Result<BypassGroupsSettings, String> {
    let sf = load_settings_from_path(&default_settings_path()).map_err(|e| e.to_string())?;
    Ok(sf.global.bypass_groups)
}

pub fn bypass_groups_set_config(cfg: BypassGroupsSettings) -> Result<(), String> {
    for gid in &cfg.enabled_groups {
        if vpn_client::bypass_groups::group_rules(gid).is_none() {
            return Err(format!("unknown bypass group: {gid}"));
        }
    }
    let path = default_settings_path();
    let mut sf = load_settings_from_path(&path).map_err(|e| e.to_string())?;
    sf.global.bypass_groups = cfg;
    save_settings_to_path(&path, &sf).map_err(|e| e.to_string())
}

pub fn bypass_groups_set_and_restart(
    cfg: BypassGroupsSettings,
    board_id: Option<String>,
) -> Result<bool, String> {
    bypass_groups_set_config(cfg)?;
    crate::internet_proxy::internet_proxy_restart_if_running(board_id)
}
