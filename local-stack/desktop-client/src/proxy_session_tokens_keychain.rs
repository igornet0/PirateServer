//! Per-session proxy tokens in the OS credential store (shown once at create).

use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const KEYRING_SERVICE: &str = "PirateClient.proxySessionTokens";

#[derive(Serialize, Deserialize)]
struct TokenStore {
    #[serde(default)]
    tokens: HashMap<String, String>,
}

fn is_no_such_keyring(e: &keyring::Error) -> bool {
    match e {
        keyring::Error::NoEntry => true,
        _ => {
            e.to_string().to_lowercase().contains("not found")
                || e.to_string().to_lowercase().contains("no such")
        }
    }
}

fn entry() -> Result<Entry, String> {
    Entry::new(KEYRING_SERVICE, "v1").map_err(|e| e.to_string())
}

fn load_store() -> Result<TokenStore, String> {
    let e = entry()?;
    match e.get_password() {
        Ok(s) if s.trim().is_empty() => Ok(TokenStore {
            tokens: HashMap::new(),
        }),
        Ok(s) => serde_json::from_str(&s).map_err(|err| {
            format!(
                "invalid proxy session token keychain payload: {err}: {}",
                s.chars().take(120).collect::<String>()
            )
        }),
        Err(err) if is_no_such_keyring(&err) => Ok(TokenStore {
            tokens: HashMap::new(),
        }),
        Err(err) => Err(err.to_string()),
    }
}

fn save_store(store: &TokenStore) -> Result<(), String> {
    let json = serde_json::to_string(store).map_err(|e| e.to_string())?;
    entry()?.set_password(&json).map_err(|e| e.to_string())
}

pub fn proxy_session_token_save(session_id: &str, token: &str) -> Result<(), String> {
    let sid = session_id.trim();
    let tok = token.trim();
    if sid.is_empty() || tok.is_empty() {
        return Err("session_id and token required".into());
    }
    let mut store = load_store()?;
    store.tokens.insert(sid.to_string(), tok.to_string());
    save_store(&store)
}

pub fn proxy_session_token_load(session_id: &str) -> Result<Option<String>, String> {
    let sid = session_id.trim();
    if sid.is_empty() {
        return Ok(None);
    }
    let store = load_store()?;
    Ok(store.tokens.get(sid).cloned())
}

pub fn proxy_session_token_delete(session_id: &str) -> Result<(), String> {
    let sid = session_id.trim();
    if sid.is_empty() {
        return Ok(());
    }
    let mut store = load_store()?;
    store.tokens.remove(sid);
    save_store(&store)
}

pub fn proxy_session_tokens_list_json() -> Result<String, String> {
    let store = load_store()?;
    serde_json::to_string(&store.tokens).map_err(|e| e.to_string())
}
