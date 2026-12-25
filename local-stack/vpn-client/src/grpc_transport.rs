//! gRPC `Channel` construction: TLS, SNI, HTTP/2 keep-alive, optional stealth metadata on requests.

use crate::catalog_transport;
use crate::settings::BoardConfig;
use crate::tls_profile::client_tls_config;
use crate::transport_security::normalize_tls_sni;
use deploy_proto::DeployServiceClient;
use std::time::Duration;
use tonic::codegen::http::Uri;
use tonic::metadata::{Ascii, MetadataValue};
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};
use tonic::Request;

/// Authority-only URI for TCP/TLS connect; full URI kept for `with_origin` path prefix.
fn grpc_connect_parts(endpoint: &str) -> Result<(String, Uri), String> {
    let uri: Uri = endpoint
        .trim()
        .parse()
        .map_err(|e: tonic::codegen::http::uri::InvalidUri| e.to_string())?;
    let scheme = uri
        .scheme_str()
        .ok_or_else(|| "gRPC endpoint missing scheme (http:// or https://)".to_string())?;
    let authority = uri
        .authority()
        .ok_or_else(|| "gRPC endpoint missing host".to_string())?;
    Ok((format!("{scheme}://{authority}"), uri))
}

fn pairing_tls_config(host: &str) -> ClientTlsConfig {
    ClientTlsConfig::new()
        .with_native_roots()
        .domain_name(host)
}

/// Build endpoint for connect: authority only + TLS when https (unlike bare `from_shared`).
fn endpoint_for_connect(connect_base: &str, full_uri: &Uri) -> Result<Endpoint, String> {
    let mut ep = Endpoint::from_shared(connect_base.to_string()).map_err(|e| e.to_string())?;
    if connect_base.starts_with("https://") {
        let host = full_uri
            .host()
            .ok_or_else(|| "https endpoint has no host for TLS SNI".to_string())?;
        ep = ep
            .tls_config(pairing_tls_config(host))
            .map_err(|e| e.to_string())?;
    }
    Ok(ep)
}

fn scheme_host_port(endpoint: &str) -> Result<(bool, String, Option<u16>), String> {
    let e = endpoint.trim();
    let (https, rest) = if let Some(r) = e.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = e.strip_prefix("http://") {
        (false, r)
    } else {
        (false, e)
    };
    let rest = rest.trim_end_matches('/');
    if rest.starts_with('[') {
        let end = rest.find(']').ok_or("invalid IPv6 in endpoint")?;
        let host = rest[1..end].to_string();
        let after = rest[end + 1..].trim_start_matches(':');
        let port = if after.is_empty() {
            None
        } else {
            Some(after.parse().map_err(|_| "invalid port")?)
        };
        return Ok((https, host, port));
    }
    if let Some((h, p)) = rest.rsplit_once(':') {
        if !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) {
            return Ok((https, h.to_string(), Some(p.parse().map_err(|_| "invalid port")?)));
        }
    }
    Ok((https, rest.to_string(), None))
}

/// Effective gRPC base URL for board/DNS tunnels (honors `board.url`, direct TLS port).
pub fn resolve_board_grpc_base(
    board: &BoardConfig,
    cli_endpoint: &str,
    connection_url: &str,
) -> String {
    use crate::config::normalize_endpoint;
    let base = board
        .url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_endpoint)
        .or_else(|| {
            let c = cli_endpoint.trim();
            if !c.is_empty() {
                Some(normalize_endpoint(c))
            } else {
                None
            }
        })
        .unwrap_or_else(|| normalize_endpoint(connection_url));
    if let Some(port) = board.grpc_direct_tls_port {
        endpoint_with_port(&base, port)
    } else {
        base
    }
}

fn endpoint_with_port(base: &str, port: u16) -> String {
    let Ok((https, host, existing)) = scheme_host_port(base) else {
        return base.trim().trim_end_matches('/').to_string();
    };
    if existing == Some(port) {
        return base.trim().trim_end_matches('/').to_string();
    }
    let scheme = if https { "https" } else { "http" };
    format!("{scheme}://{host}:{port}")
}

/// True when gRPC should use stealth `/catalog/{slug}/{item}` path on traffic host :443.
pub fn uses_catalog_grpc_path(board: &BoardConfig) -> bool {
    board.grpc_direct_tls_port.is_none()
        && board.stealth_mode
        && board
            .catalog_name
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty())
}

/// gRPC URI for channel connect / `with_origin` (catalog path or direct :50051).
pub fn grpc_endpoint_for_board(endpoint: &str, board: &BoardConfig) -> String {
    if uses_catalog_grpc_path(board) {
        catalog_transport::grpc_endpoint_with_catalog(endpoint, board)
    } else {
        endpoint.trim().trim_end_matches('/').to_string()
    }
}

/// Cache key for pooled channels: endpoint + TLS parameters that affect the handshake.
pub fn grpc_channel_cache_key(endpoint: &str, board: &BoardConfig) -> String {
    let catalog_ep = grpc_endpoint_for_board(endpoint, board);
    format!(
        "{}|p={}|sni={}|ka={:?}|gp={:?}|bypass={:?}",
        catalog_ep.trim(),
        board.tls_profile.as_deref().unwrap_or(""),
        board
            .grpc_tls_sni
            .as_deref()
            .or(board.grpc_tls_host.as_deref())
            .map(normalize_tls_sni)
            .filter(|s| !s.is_empty())
            .as_deref()
            .unwrap_or(""),
        board.grpc_keep_alive_interval_secs,
        board.grpc_direct_tls_port,
        board.grpc_bypass_ip,
    )
}

fn tls_domain_for_endpoint(endpoint: &str, board: &BoardConfig) -> Result<String, String> {
    crate::transport_security::effective_tls_domain(board, endpoint)
}

/// Build a lazy `Channel` for the given gRPC endpoint and board TLS options.
pub fn endpoint_channel(endpoint: &str, board: &BoardConfig) -> Result<Channel, String> {
    if board.experimental_http3 {
        #[cfg(not(feature = "experimental-quic"))]
        {
            return Err(
                "experimental_http3 is set but this binary was built without `experimental-quic`"
                    .into(),
            );
        }
        #[cfg(feature = "experimental-quic")]
        {
            return Err("HTTP/3 to DeployService is not implemented yet".into());
        }
    }

    let full_ep = grpc_endpoint_for_board(endpoint, board);
    if full_ep.is_empty() {
        return Err("empty gRPC endpoint".into());
    }

    let (mut connect_base, _full_uri) = grpc_connect_parts(&full_ep)?;
    let (https, _, port) = scheme_host_port(&full_ep)?;
    if let Some(ip) = board
        .grpc_bypass_ip
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let connect_port = port.unwrap_or(if https { 443 } else { 80 });
        let scheme = if https { "https" } else { "http" };
        connect_base = format!("{scheme}://{ip}:{connect_port}");
    }

    if board.stealth_mode && !https && uses_catalog_grpc_path(board) {
        return Err("stealth_mode requires https:// gRPC endpoint".into());
    }

    let mut ep = Endpoint::from_shared(connect_base).map_err(|x| x.to_string())?;

    if let Some(secs) = board.grpc_keep_alive_interval_secs {
        let d = Duration::from_secs(secs.max(1));
        ep = ep
            .http2_keep_alive_interval(d)
            .keep_alive_timeout(d.saturating_mul(2))
            .keep_alive_while_idle(true);
    }

    if https {
        let domain = tls_domain_for_endpoint(&full_ep, board)?;
        let tls = client_tls_config(board).domain_name(domain);
        ep = ep.tls_config(tls).map_err(|x| x.to_string())?;
    }

    Ok(ep.connect_lazy())
}

/// Full gRPC URI including catalog path prefix (for `with_origin`).
pub fn deploy_service_endpoint(endpoint: &str, board: &BoardConfig) -> String {
    grpc_endpoint_for_board(endpoint, board).trim().to_string()
}

/// `DeployServiceClient::connect` / `new` drop URI path; nginx stealth on :443 needs it.
pub fn deploy_service_client(
    inner: Channel,
    endpoint: &str,
) -> Result<DeployServiceClient<Channel>, String> {
    let uri: Uri = endpoint
        .trim()
        .parse()
        .map_err(|e: tonic::codegen::http::uri::InvalidUri| e.to_string())?;
    if uri.path() != "/" && !uri.path().is_empty() {
        Ok(DeployServiceClient::with_origin(inner, uri))
    } else {
        Ok(DeployServiceClient::new(inner))
    }
}

pub async fn connect_deploy_service(endpoint: &str) -> Result<DeployServiceClient<Channel>, String> {
    let url = endpoint.trim();
    let (connect_base, full_uri) = grpc_connect_parts(url)?;
    let ep = endpoint_for_connect(&connect_base, &full_uri)?;
    let channel = ep
        .connect()
        .await
        .map_err(|e| format!("gRPC connect to {connect_base}: {e:?}"))?;
    deploy_service_client(channel, url)
}

/// TLS gRPC on :50051 (ngix-grpc-http) when catalog stealth on :443 is unavailable.
pub fn direct_tls_grpc_url(endpoint: &str) -> Option<String> {
    let (_, uri) = grpc_connect_parts(endpoint).ok()?;
    let host = uri.host()?;
    let scheme = uri.scheme_str().unwrap_or("https");
    Some(format!("{scheme}://{host}:50051"))
}

pub fn is_catalog_grpc_ingress_error(err: &str) -> bool {
    let lower = err.to_lowercase();
    lower.contains("405")
        || lower.contains("500")
        || lower.contains("invalid compression flag")
        || lower.contains("content-type: text/html")
        || lower.contains("unexpected content-type")
}

/// When `stealth_mode`, attach browser-like metadata (does not change `:authority`).
pub fn apply_stealth_metadata<T>(board: &BoardConfig, req: &mut Request<T>) -> Result<(), String> {
    if !board.stealth_mode {
        return Ok(());
    }
    let map = req.metadata_mut();
    let ua: MetadataValue<Ascii> = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36"
        .parse()
        .map_err(|_| "metadata User-Agent")?;
    map.insert("user-agent", ua);
    let accept: MetadataValue<Ascii> =
        "application/grpc".parse().map_err(|_| "metadata accept")?;
    map.insert("accept", accept);
    let catalog_slug = board
        .catalog_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(catalog_transport::random_catalog_slug);
    if let Ok(v) = catalog_slug.parse::<MetadataValue<Ascii>>() {
        map.insert("x-catalog-name", v);
    }
    if let Some(item) = catalog_transport::catalog_item_id(board) {
        if let Ok(v) = item.parse::<MetadataValue<Ascii>>() {
            map.insert("x-catalog-item", v);
        }
    }
    Ok(())
}

/// Random delay before starting the tunnel RPC when stealth jitter is configured.
pub async fn stealth_jitter_before_rpc(board: &BoardConfig) {
    let Some(ref st) = board.stealth else {
        return;
    };
    if !board.stealth_mode {
        return;
    }
    let lo = st.jitter_ms_min.min(st.jitter_ms_max);
    let hi = st.jitter_ms_max.max(st.jitter_ms_min);
    if hi == 0 {
        return;
    }
    let span = hi.saturating_sub(lo).saturating_add(1);
    let ms = lo + (rand::random::<u64>() % span);
    tokio::time::sleep(Duration::from_millis(ms)).await;
}
