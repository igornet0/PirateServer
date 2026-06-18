//! JSON persistence for suggestions and probe cache.

use super::{AllowlistSuggestion, ProbeCacheEntry, SuggestionStatus};
use crate::config::config_dir;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SuggestionsFile {
    #[serde(default)]
    pub suggestions: Vec<AllowlistSuggestion>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProbeCacheFile {
    #[serde(default)]
    pub entries: Vec<ProbeCacheEntry>,
}

fn suggestions_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("allowlist-suggestions.json"))
}

fn probe_cache_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join("allowlist-probe-cache.json"))
}

fn read_json<T: for<'de> Deserialize<'de> + Default>(path: &PathBuf) -> T {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_json<T: Serialize>(path: &PathBuf, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| e.to_string())
}

pub fn load_suggestions() -> SuggestionsFile {
    suggestions_path()
        .map(|p| read_json(&p))
        .unwrap_or_default()
}

pub fn save_suggestions(file: &SuggestionsFile) -> Result<(), String> {
    let path = suggestions_path().ok_or("no config directory")?;
    write_json(&path, file)
}

pub fn load_probe_cache() -> ProbeCacheFile {
    probe_cache_path()
        .map(|p| read_json(&p))
        .unwrap_or_default()
}

pub fn save_probe_cache(file: &ProbeCacheFile) -> Result<(), String> {
    let path = probe_cache_path().ok_or("no config directory")?;
    write_json(&path, file)
}

pub fn list_pending_suggestions() -> Vec<AllowlistSuggestion> {
    load_suggestions()
        .suggestions
        .into_iter()
        .filter(|s| s.status == SuggestionStatus::Pending)
        .collect()
}

pub fn find_suggestion(id: &str) -> Option<AllowlistSuggestion> {
    load_suggestions()
        .suggestions
        .into_iter()
        .find(|s| s.id == id)
}

pub fn upsert_suggestion(suggestion: AllowlistSuggestion) -> Result<(), String> {
    let mut file = load_suggestions();
    if let Some(idx) = file.suggestions.iter().position(|s| s.id == suggestion.id) {
        file.suggestions[idx] = suggestion;
    } else {
        file.suggestions.push(suggestion);
    }
    save_suggestions(&file)
}

pub fn set_suggestion_status(id: &str, status: SuggestionStatus) -> Result<(), String> {
    let mut file = load_suggestions();
    let Some(s) = file.suggestions.iter_mut().find(|s| s.id == id) else {
        return Err(format!("suggestion not found: {id}"));
    };
    s.status = status;
    save_suggestions(&file)
}

pub fn has_active_suggestion_for_pattern(pattern: &str) -> bool {
    load_suggestions().suggestions.iter().any(|s| {
        s.pattern == pattern
            && matches!(
                s.status,
                SuggestionStatus::Pending | SuggestionStatus::Accepted
            )
    })
}

pub fn get_cache_entry(host_key: &str, now_ms: i64) -> Option<ProbeCacheEntry> {
    load_probe_cache()
        .entries
        .into_iter()
        .find(|e| e.host_key == host_key && e.expires_at_ms > now_ms)
}

pub fn put_cache_entry(entry: ProbeCacheEntry) -> Result<(), String> {
    let mut file = load_probe_cache();
    file.entries.retain(|e| e.host_key != entry.host_key);
    file.entries.push(entry);
    // Keep file bounded.
    if file.entries.len() > 512 {
        file.entries.sort_by_key(|e| e.expires_at_ms);
        file.entries.drain(0..file.entries.len().saturating_sub(512));
    }
    save_probe_cache(&file)
}
