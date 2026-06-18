//! Cached VPN session metadata (bundle, bootstrap URLs) for desktop export.

use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const KEYRING_SERVICE: &str = "PirateClient.proxySessionSubscriptions";

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct ProxySessionSubscription {
    #[serde(default)]
    pub auth_vpn_bundle: Option<serde_json::Value>,
    #[serde(default)]
    pub bootstrap_url: Option<String>,
    #[serde(default)]
    pub catalog_url: Option<String>,
    #[serde(default)]
    pub auth_vpn_cmd: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct SubscriptionStore {
    #[serde(default)]
    subs: HashMap<String, ProxySessionSubscription>,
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

fn load_store() -> Result<SubscriptionStore, String> {
    let e = entry()?;
    match e.get_password() {
        Ok(s) if s.trim().is_empty() => Ok(SubscriptionStore::default()),
        Ok(s) => serde_json::from_str(&s).map_err(|err| {
            format!(
                "invalid proxy session subscription keychain payload: {err}: {}",
                s.chars().take(120).collect::<String>()
            )
        }),
        Err(err) if is_no_such_keyring(&err) => Ok(SubscriptionStore::default()),
        Err(err) => Err(err.to_string()),
    }
}

fn save_store(store: &SubscriptionStore) -> Result<(), String> {
    let json = serde_json::to_string(store).map_err(|e| e.to_string())?;
    entry()?.set_password(&json).map_err(|e| e.to_string())
}

pub fn proxy_session_subscription_save(
    session_id: &str,
    sub: &ProxySessionSubscription,
) -> Result<(), String> {
    let sid = session_id.trim();
    if sid.is_empty() {
        return Err("session_id required".into());
    }
    let mut store = load_store()?;
    store.subs.insert(sid.to_string(), sub.clone());
    save_store(&store)
}

pub fn proxy_session_subscription_load(session_id: &str) -> Result<Option<ProxySessionSubscription>, String> {
    let sid = session_id.trim();
    if sid.is_empty() {
        return Ok(None);
    }
    let store = load_store()?;
    Ok(store.subs.get(sid).cloned())
}

pub fn proxy_session_subscription_delete(session_id: &str) -> Result<(), String> {
    let sid = session_id.trim();
    if sid.is_empty() {
        return Ok(());
    }
    let mut store = load_store()?;
    store.subs.remove(sid);
    save_store(&store)
}
