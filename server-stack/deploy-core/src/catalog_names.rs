//! Marketplace catalog slugs for stealth URL camouflage.

use rand::Rng;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CatalogNamesFile {
    catalog_names: Vec<String>,
}

fn catalog_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let raw = include_str!("../../../catalog-names.json");
        serde_json::from_str::<CatalogNamesFile>(raw)
            .map(|f| f.catalog_names)
            .unwrap_or_default()
    })
}

/// Pick a random catalog slug for session provisioning.
pub fn random_catalog_slug() -> String {
    let names = catalog_names();
    if names.is_empty() {
        return "catalog".to_string();
    }
    let idx = rand::thread_rng().gen_range(0..names.len());
    names[idx].clone()
}

/// Generate a short URL-safe public id (10 chars, lowercase alphanumeric).
pub fn generate_public_id() -> String {
    const CHARSET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    (0..10)
        .map(|_| {
            let i = rng.gen_range(0..CHARSET.len());
            CHARSET[i] as char
        })
        .collect()
}

/// Strip a client-added random suffix from `item_id` (`base-random8` → `base`).
pub fn catalog_item_id_base(item_id: &str) -> &str {
    let s = item_id.trim();
    if let Some((base, suffix)) = s.rsplit_once('-') {
        if !base.is_empty() && suffix.len() >= 4 && suffix.len() <= 16 && suffix.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return base;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_suffix() {
        assert_eq!(catalog_item_id_base("a8f3k2m1-x7k9m2pq"), "a8f3k2m1");
        assert_eq!(catalog_item_id_base("a8f3k2m1"), "a8f3k2m1");
    }
}
