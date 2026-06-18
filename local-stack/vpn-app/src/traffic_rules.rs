//! Traffic rule bundles editor (default-rules JSON) for PirateVPN UI.

use vpn_client::default_rules::{
    read_rule_bundle_file, serialize_rule_bundle_json, validate_default_rules_json,
    DefaultRulesPaths, RuleBundleEdit,
};
use vpn_client::settings::{default_settings_path, load_settings_from_path, SettingsFile};

pub const USER_BLOCK_REL: &str = "default-rules/user-block.json";
pub const USER_PASS_REL: &str = "default-rules/user-pass.json";
pub const USER_OUR_REL: &str = "default-rules/user-our.json";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultRulesBundlesForm {
    pub block: RuleBundleEdit,
    pub pass: RuleBundleEdit,
    pub our: RuleBundleEdit,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DefaultRulesMeta {
    pub block_json: Option<String>,
    pub pass_json: Option<String>,
    pub our_json: Option<String>,
    pub traffic_rule_source: String,
}

fn settings_parent() -> Result<std::path::PathBuf, String> {
    let path = default_settings_path();
    path.parent()
        .map(std::path::Path::to_path_buf)
        .ok_or_else(|| "invalid settings path".to_string())
}

fn default_rules_target_dir() -> Result<std::path::PathBuf, String> {
    let base = vpn_client::config::config_dir().ok_or_else(|| "no config directory".to_string())?;
    Ok(base.join("default-rules"))
}

fn preset_paths(preset: &str) -> Result<DefaultRulesPaths, String> {
    match preset.trim() {
        "combined" | "full" => Ok(DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        }),
        "anti-adw-only" => Ok(DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: None,
            our_json: None,
            ..Default::default()
        }),
        "ru-full-only" => Ok(DefaultRulesPaths {
            block_json: None,
            pass_json: Some("@ru-full".into()),
            our_json: None,
            ..Default::default()
        }),
        "ru-block-domain-only" => Ok(DefaultRulesPaths {
            block_json: None,
            pass_json: None,
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        }),
        "custom" | "none" | "empty" => Ok(DefaultRulesPaths::default()),
        _ => Err(format!("unknown preset: {preset}")),
    }
}

fn form_from_paths(paths: &DefaultRulesPaths) -> Result<DefaultRulesBundlesForm, String> {
    let parent = settings_parent()?;
    Ok(DefaultRulesBundlesForm {
        block: read_rule_bundle_file(&parent, paths.block_json.as_deref(), "block")?,
        pass: read_rule_bundle_file(&parent, paths.pass_json.as_deref(), "pass")?,
        our: read_rule_bundle_file(&parent, paths.our_json.as_deref(), "our")?,
    })
}

pub fn load_default_rules_meta() -> Result<DefaultRulesMeta, String> {
    let sf = load_settings_from_path(&default_settings_path()).map_err(|e| e.to_string())?;
    let dr = &sf.global.default_rules;
    Ok(DefaultRulesMeta {
        block_json: dr.block_json.clone(),
        pass_json: dr.pass_json.clone(),
        our_json: dr.our_json.clone(),
        traffic_rule_source: sf.global.traffic_rule_source.clone(),
    })
}

pub fn load_default_rules_bundles_form() -> Result<DefaultRulesBundlesForm, String> {
    let sf = load_settings_from_path(&default_settings_path()).map_err(|e| e.to_string())?;
    form_from_paths(&sf.global.default_rules)
}

pub fn load_preset_rules_form(preset: &str) -> Result<DefaultRulesBundlesForm, String> {
    form_from_paths(&preset_paths(preset)?)
}

/// Write bundled copies to disk and update `settings.json` paths (keeps `pass_extra` / `our_extra`).
pub fn apply_default_rules_preset_to_disk(preset: &str) -> Result<(), String> {
    let paths = preset_paths_on_disk(preset)?;
    let settings_path = default_settings_path();
    let mut sf = load_settings_from_path(&settings_path).map_err(|e| e.to_string())?;
    let mut dr = paths;
    dr.pass_extra = sf.global.default_rules.pass_extra.clone();
    dr.our_extra = sf.global.default_rules.our_extra.clone();
    sf.global.default_rules = dr;
    sf.global.traffic_rule_source = "bundles".to_string();
    write_settings_file(&sf)
}

fn preset_paths_on_disk(preset: &str) -> Result<DefaultRulesPaths, String> {
    let dir = default_rules_target_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    const ANTI_ADW: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../server-stack/default-rules/anti-adw.json"
    ));
    const RU_BLOCK_DOMAIN: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../server-stack/default-rules/ru-block-domain.json"
    ));
    const RU_FULL: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../server-stack/default-rules/ru-full.json"
    ));

    std::fs::write(dir.join("anti-adw.json"), ANTI_ADW).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("ru-block-domain.json"), RU_BLOCK_DOMAIN).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("ru-full.json"), RU_FULL).map_err(|e| e.to_string())?;

    match preset.trim() {
        "combined" | "full" => Ok(DefaultRulesPaths {
            block_json: Some("default-rules/anti-adw.json".into()),
            pass_json: Some("default-rules/ru-full.json".into()),
            our_json: Some("default-rules/ru-block-domain.json".into()),
            ..Default::default()
        }),
        "anti-adw-only" => Ok(DefaultRulesPaths {
            block_json: Some("default-rules/anti-adw.json".into()),
            pass_json: None,
            our_json: None,
            ..Default::default()
        }),
        "ru-full-only" => Ok(DefaultRulesPaths {
            block_json: None,
            pass_json: Some("default-rules/ru-full.json".into()),
            our_json: None,
            ..Default::default()
        }),
        "ru-block-domain-only" => Ok(DefaultRulesPaths {
            block_json: None,
            pass_json: None,
            our_json: Some("default-rules/ru-block-domain.json".into()),
            ..Default::default()
        }),
        _ => Err(format!("unknown preset: {preset}")),
    }
}

pub fn save_default_rules_bundles_form(form: DefaultRulesBundlesForm) -> Result<(), String> {
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let block_json = serialize_rule_bundle_json(&form.block, "block", 1, &today)?;
    let pass_json = serialize_rule_bundle_json(&form.pass, "pass", 1, &today)?;
    let our_json = serialize_rule_bundle_json(&form.our, "our", 1, &today)?;
    validate_default_rules_json("block", &block_json)?;
    validate_default_rules_json("pass", &pass_json)?;
    validate_default_rules_json("our", &our_json)?;
    let dir = default_rules_target_dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("user-block.json"), block_json).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("user-pass.json"), pass_json).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("user-our.json"), our_json).map_err(|e| e.to_string())?;
    let settings_path = default_settings_path();
    let mut sf = load_settings_from_path(&settings_path).map_err(|e| e.to_string())?;
    let mut dr = sf.global.default_rules.clone();
    dr.block_json = Some(USER_BLOCK_REL.into());
    dr.pass_json = Some(USER_PASS_REL.into());
    dr.our_json = Some(USER_OUR_REL.into());
    sf.global.default_rules = dr;
    sf.global.traffic_rule_source = "bundles".to_string();
    write_settings_file(&sf)
}

fn write_settings_file(sf: &SettingsFile) -> Result<(), String> {
    let path = default_settings_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let out = serde_json::to_string_pretty(sf).map_err(|e| e.to_string())?;
    std::fs::write(&path, out).map_err(|e| e.to_string())
}
