//! Direct TCP/TLS/HTTP probes for allowlist advisor.

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

pub struct DirectProbeResult {
    pub ok: bool,
    pub rtt_ms: f64,
    pub detail: String,
}

fn tls_connector() -> Result<TlsConnector, String> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let cfg = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(TlsConnector::from(Arc::new(cfg)))
}

/// Probe direct connectivity to `ip:port` with SNI=`host`.
pub async fn probe_direct(
    host: &str,
    ip: &str,
    port: u16,
    probe_timeout: Duration,
) -> DirectProbeResult {
    let addr = format!("{ip}:{port}");
    let t0 = Instant::now();
    let stream = match timeout(probe_timeout, TcpStream::connect(&addr)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
                detail: format!("tcp connect: {e}"),
            };
        }
        Err(_) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: probe_timeout.as_secs_f64() * 1000.0,
                detail: "tcp connect timeout".into(),
            };
        }
    };

    match port {
        443 => probe_tls_http(stream, host, probe_timeout, t0).await,
        80 => probe_http_head(stream, host, probe_timeout, t0).await,
        _ => DirectProbeResult {
            ok: false,
            rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
            detail: format!("unsupported port {port}"),
        },
    }
}

async fn probe_tls_http(
    stream: TcpStream,
    host: &str,
    probe_timeout: Duration,
    t0: Instant,
) -> DirectProbeResult {
    let connector = match tls_connector() {
        Ok(c) => c,
        Err(e) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
                detail: e,
            };
        }
    };
    let sni = match ServerName::try_from(host.to_string()) {
        Ok(s) => s,
        Err(e) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
                detail: format!("invalid SNI: {e}"),
            };
        }
    };
    let tls = match timeout(probe_timeout, connector.connect(sni, stream)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
                detail: format!("tls handshake: {e}"),
            };
        }
        Err(_) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: probe_timeout.as_secs_f64() * 1000.0,
                detail: "tls handshake timeout".into(),
            };
        }
    };
    let tls_handshake_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let req = format!(
        "GET / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nUser-Agent: pirate-allowlist-probe\r\n\r\n"
    );
    let mut tls = tls;
    if tls.write_all(req.as_bytes()).await.is_err() {
        return DirectProbeResult {
            ok: true,
            rtt_ms: tls_handshake_ms,
            detail: "tls ok (http write failed)".into(),
        };
    }
    let mut buf = [0u8; 512];
    let n = match timeout(
        Duration::from_millis(500),
        tls.read(&mut buf),
    )
    .await
    {
        Ok(Ok(n)) => n,
        _ => 0,
    };
    if n >= 12 {
        let head = std::str::from_utf8(&buf[..n.min(64)]).unwrap_or("");
        if head.starts_with("HTTP/1.") {
            let code = head.split_whitespace().nth(1).unwrap_or("");
            if code.starts_with('2') || code.starts_with('3') {
                return DirectProbeResult {
                    ok: true,
                    rtt_ms: tls_handshake_ms,
                    detail: format!("tls+http {code}"),
                };
            }
        }
    }
    DirectProbeResult {
        ok: true,
        rtt_ms: tls_handshake_ms,
        detail: "tls ok".into(),
    }
}

async fn probe_http_head(
    mut stream: TcpStream,
    host: &str,
    probe_timeout: Duration,
    t0: Instant,
) -> DirectProbeResult {
    let req = format!(
        "HEAD / HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nUser-Agent: pirate-allowlist-probe\r\n\r\n"
    );
    if timeout(probe_timeout, stream.write_all(req.as_bytes()))
        .await
        .is_err()
    {
        return DirectProbeResult {
            ok: false,
            rtt_ms: probe_timeout.as_secs_f64() * 1000.0,
            detail: "http write timeout".into(),
        };
    }
    let mut buf = [0u8; 256];
    let n = match timeout(probe_timeout, stream.read(&mut buf)).await {
        Ok(Ok(n)) => n,
        Ok(Err(e)) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
                detail: format!("http read: {e}"),
            };
        }
        Err(_) => {
            return DirectProbeResult {
                ok: false,
                rtt_ms: probe_timeout.as_secs_f64() * 1000.0,
                detail: "http read timeout".into(),
            };
        }
    };
    if n >= 12 {
        let head = std::str::from_utf8(&buf[..n.min(64)]).unwrap_or("");
        if head.starts_with("HTTP/1.") {
            let code = head.split_whitespace().nth(1).unwrap_or("");
            if code.starts_with('2') || code.starts_with('3') {
                return DirectProbeResult {
                    ok: true,
                    rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
                    detail: format!("http {code}"),
                };
            }
        }
    }
    DirectProbeResult {
        ok: false,
        rtt_ms: t0.elapsed().as_secs_f64() * 1000.0,
        detail: "http bad response".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdict_math() {
        assert!(crate::allowlist_advisor::verdict_direct_ok(100.0, 120.0, 1.3));
        assert!(!crate::allowlist_advisor::verdict_direct_ok(100.0, 50.0, 1.3));
        assert!(!crate::allowlist_advisor::verdict_direct_ok(100.0, 0.0, 1.3));
    }
}
