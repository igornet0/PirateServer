//! DNS-over-HTTPS resolve (Cloudflare JSON API) — avoids system DNS leak.

use reqwest::Client;
use serde::Deserialize;
use std::time::Duration;

const DOH_URL: &str = "https://cloudflare-dns.com/dns-query";

#[derive(Debug, Deserialize)]
struct DohAnswer {
    #[serde(rename = "type")]
    rtype: u16,
    data: String,
}

#[derive(Debug, Deserialize)]
struct DohResponse {
    #[serde(default, rename = "Answer")]
    Answer: Vec<DohAnswer>,
}

/// Resolve A (1) and AAAA (28) records for `host` via DoH.
pub async fn resolve_host_doh(host: &str, timeout: Duration) -> Result<Vec<String>, String> {
    let h = host.trim();
    if h.is_empty() {
        return Err("empty host".into());
    }
    if h.parse::<std::net::IpAddr>().is_ok() {
        return Ok(vec![h.to_string()]);
    }

    let client = Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(DOH_URL)
        .query(&[("name", h), ("type", "A")])
        .header("Accept", "application/dns-json")
        .send()
        .await
        .map_err(|e| format!("DoH request: {e}"))?;
    let mut ips = parse_doh_response(resp).await?;

    let resp6 = client
        .get(DOH_URL)
        .query(&[("name", h), ("type", "AAAA")])
        .header("Accept", "application/dns-json")
        .send()
        .await
        .map_err(|e| format!("DoH AAAA: {e}"))?;
    if let Ok(v6) = parse_doh_response(resp6).await {
        ips.extend(v6);
    }

    ips.sort_unstable();
    ips.dedup();
    if ips.is_empty() {
        return Err(format!("DoH: no A/AAAA for {h}"));
    }
    Ok(ips)
}

async fn parse_doh_response(resp: reqwest::Response) -> Result<Vec<String>, String> {
    if !resp.status().is_success() {
        return Err(format!("DoH HTTP {}", resp.status()));
    }
    let body: DohResponse = resp.json().await.map_err(|e| format!("DoH parse: {e}"))?;
    Ok(body
        .Answer
        .into_iter()
        .filter(|a| a.rtype == 1 || a.rtype == 28)
        .map(|a| a.data.trim().trim_end_matches('.').to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_doh_fixture() {
        let raw = r#"{"Answer":[{"type":1,"data":"93.184.216.34"},{"type":1,"data":"93.184.216.35"}]}"#;
        let v: DohResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(v.Answer.len(), 2);
        assert_eq!(v.Answer[0].data, "93.184.216.34");
    }
}
