//! REALITY key generation and sing-box `tls` JSON for VLESS ingress.

use rand_core::{OsRng, RngCore};
use serde_json::{json, Value};
use x25519_dalek::{PublicKey, StaticSecret};

/// URL-safe base64 (no padding), matching `sing-box generate reality-keypair`.
pub fn encode_reality_key(bytes: &[u8; 32]) -> String {
    base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, bytes)
}

fn decode_reality_private_key_b64(b64: &str) -> Result<[u8; 32], String> {
    let bytes = base64::Engine::decode(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD,
        b64.trim(),
    )
    .or_else(|_| {
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, b64.trim())
    })
    .map_err(|e| format!("invalid reality private_key: {e}"))?;
    if bytes.len() != 32 {
        return Err(format!("reality private_key must be 32 bytes, got {}", bytes.len()));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

/// Generate X25519 keypair for sing-box REALITY (private + public, base64url).
pub fn generate_reality_keypair() -> (String, String) {
    let secret = StaticSecret::random_from_rng(OsRng);
    let public = PublicKey::from(&secret);
    let priv_bytes = secret.to_bytes();
    let pub_bytes = public.to_bytes();
    (
        encode_reality_key(&priv_bytes),
        encode_reality_key(&pub_bytes),
    )
}

/// Derive REALITY public key from stored private key (base64url).
pub fn public_key_from_private_b64(private_b64: &str) -> Result<String, String> {
    let seed = decode_reality_private_key_b64(private_b64)?;
    let secret = StaticSecret::from(seed);
    let public = PublicKey::from(&secret);
    Ok(encode_reality_key(&public.to_bytes()))
}

/// Random hex short id (8 chars, like x-ui).
pub fn generate_short_id() -> String {
    let mut b = [0u8; 4];
    OsRng.fill_bytes(&mut b);
    hex::encode(b)
}

#[derive(Debug, Clone)]
pub struct RealityTlsParams {
    pub dest_sni: String,
    pub fingerprint: String,
    pub spider_x: String,
    pub private_key: String,
    pub public_key: String,
    pub short_id: String,
}

impl RealityTlsParams {
    pub fn generate(dest_sni: &str, fingerprint: &str, spider_x: &str) -> Self {
        let (private_key, public_key) = generate_reality_keypair();
        Self {
            dest_sni: dest_sni.trim().to_string(),
            fingerprint: fingerprint.trim().to_string(),
            public_key,
            private_key,
            spider_x: spider_x.trim().to_string(),
            short_id: generate_short_id(),
        }
    }
}

/// Build `ingress_tls_json` blob (sing-box inbound `tls` + export metadata).
pub fn build_reality_tls_json(p: &RealityTlsParams) -> Value {
    json!({
        "enabled": true,
        "server_name": p.dest_sni,
        "public_key": p.public_key,
        "fingerprint": p.fingerprint,
        "spider_x": p.spider_x,
        "reality": {
            "enabled": true,
            "handshake": {
                "server": p.dest_sni,
                "server_port": 443
            },
            "private_key": p.private_key,
            "short_id": [p.short_id]
        }
    })
}

/// Parse UI/API hint `{ "mode": "reality", "dest", "fingerprint", "spider_x" }`.
pub fn reality_tls_from_hint(tls: &Value) -> Result<Option<RealityTlsParams>, String> {
    let mode = tls.get("mode").and_then(|v| v.as_str()).unwrap_or("");
    if mode != "reality" {
        return Ok(None);
    }
    let dest = tls
        .get("dest")
        .or_else(|| tls.get("server_name"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "reality mode requires dest (handshake SNI)".to_string())?;
    let fingerprint = tls
        .get("fingerprint")
        .or_else(|| tls.get("fp"))
        .and_then(|v| v.as_str())
        .unwrap_or("random");
    let spider_x = tls
        .get("spider_x")
        .or_else(|| tls.get("spx"))
        .and_then(|v| v.as_str())
        .unwrap_or("/");
    Ok(Some(RealityTlsParams::generate(dest, fingerprint, spider_x)))
}

/// Remove fields sing-box does not accept on the inbound `tls` object.
pub fn sanitize_tls_for_singbox(tls: &mut Value) {
    let Some(obj) = tls.as_object_mut() else {
        return;
    };
    for key in ["public_key", "fingerprint", "spider_x", "mode", "dest", "fp", "spx"] {
        obj.remove(key);
    }
}

pub fn is_reality_tls(tls: &Value) -> bool {
    tls.get("reality")
        .and_then(|r| r.get("enabled"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keypair_roundtrip_public_derivation() {
        let (priv_b64, pub_b64) = generate_reality_keypair();
        assert!(!priv_b64.is_empty());
        assert!(!pub_b64.is_empty());
        assert_eq!(
            public_key_from_private_b64(&priv_b64).unwrap(),
            pub_b64
        );
    }

    #[test]
    fn build_reality_json_has_required_fields() {
        let p = RealityTlsParams::generate("www.oracle.com", "random", "/");
        let v = build_reality_tls_json(&p);
        assert_eq!(v["server_name"], "www.oracle.com");
        assert_eq!(v["reality"]["handshake"]["server"], "www.oracle.com");
        assert_eq!(v["public_key"], p.public_key);
        assert!(v["reality"]["private_key"].as_str().unwrap().len() > 10);
        assert_eq!(v["reality"]["short_id"][0], p.short_id);
    }

    #[test]
    fn hint_parses_mode_reality() {
        let hint = json!({
            "mode": "reality",
            "dest": "www.cloudflare.com",
            "fingerprint": "chrome",
            "spider_x": "/path"
        });
        let p = reality_tls_from_hint(&hint).unwrap().unwrap();
        assert_eq!(p.dest_sni, "www.cloudflare.com");
        assert_eq!(p.fingerprint, "chrome");
        assert_eq!(p.spider_x, "/path");
    }
}
