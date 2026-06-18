//! Stealth catalog path + metadata for gRPC camouflage.

use crate::settings::BoardConfig;
use rand::Rng;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CatalogNamesFile {
    catalog_names: Vec<String>,
}

fn catalog_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let raw = include_str!("../assets/catalog-names.json");
        serde_json::from_str::<CatalogNamesFile>(raw)
            .map(|f| f.catalog_names)
            .unwrap_or_default()
    })
}

/// Random marketplace slug from embedded catalog-names.json.
pub fn random_catalog_slug() -> String {
    let names = catalog_names();
    if names.is_empty() {
        return "catalog".to_string();
    }
    let idx = rand::thread_rng().gen_range(0..names.len());
    names[idx].clone()
}

/// Random suffix appended to catalog item base (`base-random8`).
#[allow(dead_code)]
pub fn random_item_suffix() -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..8)
        .map(|_| CHARSET[rng.gen_range(0..CHARSET.len())] as char)
        .collect()
}

/// Stable catalog item id from bootstrap (`catalog_item_base`); matches auth pairing path.
pub fn catalog_item_id(board: &BoardConfig) -> Option<String> {
    let base = board.catalog_item_base.as_deref()?.trim();
    if base.is_empty() {
        return None;
    }
    Some(base.to_string())
}

fn catalog_slug(board: &BoardConfig) -> String {
    if let Some(name) = board
        .catalog_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return name.to_string();
    }
    if board.catalog_rotate.unwrap_or(true) {
        random_catalog_slug()
    } else {
        "catalog".to_string()
    }
}

/// HTTP path prefix `/catalog/{slug}/{item_id}` for gRPC endpoint camouflage.
pub fn catalog_path_prefix(board: &BoardConfig) -> Option<String> {
    let item = catalog_item_id(board)?;
    let slug = catalog_slug(board);
    Some(format!("/catalog/{slug}/{item}"))
}

/// gRPC endpoint with optional catalog path prefix on traffic host.
pub fn grpc_endpoint_with_catalog(base: &str, board: &BoardConfig) -> String {
    let base = base.trim().trim_end_matches('/');
    if let Some(prefix) = catalog_path_prefix(board) {
        format!("{base}{prefix}")
    } else {
        base.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::BoardConfig;

    #[test]
    fn stable_catalog_path_matches_auth_pairing() {
        let mut board = BoardConfig::default();
        board.catalog_name = Some("appointment-setting".into());
        board.catalog_item_base = Some("nujjuc7njv".into());
        board.catalog_rotate = Some(true);
        assert_eq!(
            catalog_path_prefix(&board).as_deref(),
            Some("/catalog/appointment-setting/nujjuc7njv")
        );
        assert_eq!(catalog_item_id(&board).as_deref(), Some("nujjuc7njv"));
    }

    #[test]
    fn catalog_slug_rotates_when_name_missing() {
        let mut board = BoardConfig::default();
        board.catalog_item_base = Some("abc".into());
        board.catalog_rotate = Some(true);
        let p = catalog_path_prefix(&board).expect("path");
        assert!(p.starts_with("/catalog/"));
        assert!(p.ends_with("/abc"));
        assert!(!p.contains("/abc-"));
    }
}
