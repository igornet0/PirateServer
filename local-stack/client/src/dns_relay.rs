//! Local DNS-over-TCP relay (RFC 7766) → direct gRPC ProxyTunnel → upstream resolver.

use crate::config::normalize_endpoint;
use crate::connection_manager::ConnectionManager;
use crate::grpc_transport::{apply_stealth_metadata, deploy_service_client, deploy_service_endpoint};
use crate::settings::BoardConfig;
use deploy_auth::attach_auth_metadata;
use deploy_proto::deploy::{proxy_client_msg, proxy_server_msg, ProxyClientMsg, ProxyOpen};
use ed25519_dalek::SigningKey;
use futures_util::StreamExt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot};
use tokio_stream::wrappers::ReceiverStream;
use tonic::Request;

pub const DNS_RELAY_PORT: u16 = 5353;
pub const DNS_RELAY_LISTEN: &str = "127.0.0.1:5353";

const DEFAULT_DNS_UPSTREAM: &str = "1.1.1.1";
const MAX_DNS_FRAME: usize = 65535;
const DEFAULT_DNS_TUNNELS: usize = 4;
const DEFAULT_DNS_PREWARM_COUNT: usize = 2;
const DEFAULT_DNS_TUNNEL_TIMEOUT_SECS: u64 = 15;
const DEFAULT_DNS_TUNNEL_PRIORITY: i32 = 100;
const DEFAULT_DNS_CLIENT_TIMEOUT_SECS: u64 = 9;
const WORKER_QUEUE_CAP: usize = 32;
const QUERY_QUEUE_CAP: usize = 256;

pub fn dns_max_concurrent_tunnels() -> usize {
    std::env::var("PIRATE_DNS_MAX_TUNNELS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(16)
        .max(1)
}

fn dns_tunnel_count() -> usize {
    std::env::var("PIRATE_DNS_TUNNELS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_DNS_TUNNELS)
        .max(1)
}

fn dns_tunnel_priority() -> i32 {
    std::env::var("PIRATE_DNS_TUNNEL_PRIORITY")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_DNS_TUNNEL_PRIORITY)
}

fn dns_tunnel_timeout() -> Duration {
    let secs = std::env::var("PIRATE_DNS_TUNNEL_TIMEOUT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_DNS_TUNNEL_TIMEOUT_SECS)
        .max(1);
    Duration::from_secs(secs)
}

fn dns_client_timeout() -> Duration {
    let secs = std::env::var("PIRATE_DNS_CLIENT_TIMEOUT_SEC")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_DNS_CLIENT_TIMEOUT_SECS)
        .max(1);
    Duration::from_secs(secs)
}

fn dns_upstream_host(raw: &str) -> String {
    let dns = raw.trim();
    let dns = if dns.is_empty() {
        DEFAULT_DNS_UPSTREAM
    } else {
        dns
    };
    for prefix in ["tcp://", "tls://", "https://", "udp://"] {
        if let Some(host) = dns.strip_prefix(prefix) {
            return host.trim_end_matches('/').to_string();
        }
    }
    dns.to_string()
}

fn dns_upstream_hosts(raw: &str) -> Vec<String> {
    let primary = dns_upstream_host(raw);
    let mut out = vec![primary];
    for fb in ["1.1.1.1", "8.8.8.8", "1.0.0.1"] {
        if !out.iter().any(|h| h == fb) {
            out.push(fb.to_string());
        }
    }
    out
}

fn resolve_grpc_url(board: &BoardConfig, cli_endpoint: &str, connection_url: &str) -> String {
    if let Some(ref u) = board.url {
        let t = u.trim();
        if !t.is_empty() {
            return normalize_endpoint(t);
        }
    }
    let c = cli_endpoint.trim();
    if !c.is_empty() {
        return normalize_endpoint(c);
    }
    normalize_endpoint(connection_url)
}

fn session_token_for_board(board: &BoardConfig, override_tok: Option<&str>) -> Option<String> {
    if let Some(t) = override_tok {
        let s = t.trim();
        if !s.is_empty() {
            return Some(s.to_string());
        }
    }
    board
        .session_token
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

struct RelayContext {
    grpc_endpoint: String,
    connection_url: String,
    board_cfg: BoardConfig,
    board_id: String,
    sk: SigningKey,
    project_id: String,
    pool: Arc<ConnectionManager>,
    session_token_cli: Option<String>,
    upstreams: Vec<String>,
}

struct PendingQuery {
    frame: Vec<u8>,
    reply: oneshot::Sender<Result<Vec<u8>, String>>,
}

struct PersistentTunnel {
    tx_req: mpsc::Sender<ProxyClientMsg>,
    outbound: tonic::Streaming<deploy_proto::deploy::ProxyServerMsg>,
}

struct TunnelWorker {
    query_tx: mpsc::Sender<PendingQuery>,
}

fn make_relay_context(
    grpc_endpoint: &str,
    connection_url: &str,
    board_cfg: &BoardConfig,
    board_id: &str,
    sk: &SigningKey,
    project_id: &str,
    pool: Arc<ConnectionManager>,
    session_token_cli: Option<&str>,
    dns_upstream: &str,
) -> Arc<RelayContext> {
    Arc::new(RelayContext {
        grpc_endpoint: grpc_endpoint.to_string(),
        connection_url: connection_url.to_string(),
        board_cfg: board_cfg.clone(),
        board_id: board_id.to_string(),
        sk: sk.clone(),
        project_id: project_id.to_string(),
        pool,
        session_token_cli: session_token_cli.map(|s| s.to_string()),
        upstreams: dns_upstream_hosts(dns_upstream),
    })
}

async fn read_framed(stream: &mut TcpStream) -> Result<Vec<u8>, String> {
    let mut len_buf = [0u8; 2];
    stream
        .read_exact(&mut len_buf)
        .await
        .map_err(|e| e.to_string())?;
    let len = u16::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_DNS_FRAME {
        return Err("invalid DNS frame length".into());
    }
    let mut payload = vec![0u8; len];
    stream
        .read_exact(&mut payload)
        .await
        .map_err(|e| e.to_string())?;
    let mut frame = len_buf.to_vec();
    frame.extend_from_slice(&payload);
    Ok(frame)
}

async fn write_framed(stream: &mut TcpStream, frame: &[u8]) -> Result<(), String> {
    if frame.len() < 2 {
        return Err("DNS frame too short".into());
    }
    stream
        .write_all(frame)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

async fn read_grpc_dns_response(
    outbound: &mut tonic::Streaming<deploy_proto::deploy::ProxyServerMsg>,
) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    while buf.len() < 2 {
        match outbound.next().await {
            Some(Ok(msg)) => match msg.body {
                Some(proxy_server_msg::Body::Data(data)) => buf.extend_from_slice(&data),
                Some(proxy_server_msg::Body::Eof(_)) => {
                    return Err("upstream closed before DNS response".into());
                }
                Some(proxy_server_msg::Body::Error(s)) => {
                    return Err(format!("upstream DNS error: {s}"));
                }
                Some(proxy_server_msg::Body::OpenResult(_)) => {}
                None => {}
            },
            Some(Err(e)) => return Err(e.to_string()),
            None => return Err("upstream closed before DNS response".into()),
        }
    }
    let len = u16::from_be_bytes([buf[0], buf[1]]) as usize;
    if len == 0 || len > MAX_DNS_FRAME {
        return Err("invalid upstream DNS frame length".into());
    }
    let total = 2 + len;
    while buf.len() < total {
        match outbound.next().await {
            Some(Ok(msg)) => match msg.body {
                Some(proxy_server_msg::Body::Data(data)) => buf.extend_from_slice(&data),
                Some(proxy_server_msg::Body::Eof(_)) => {
                    return Err("upstream closed before DNS response complete".into());
                }
                Some(proxy_server_msg::Body::Error(s)) => {
                    return Err(format!("upstream DNS error: {s}"));
                }
                Some(proxy_server_msg::Body::OpenResult(_)) => {}
                None => {}
            },
            Some(Err(e)) => return Err(e.to_string()),
            None => return Err("upstream closed before DNS response complete".into()),
        }
    }
    Ok(buf[..total].to_vec())
}

async fn open_persistent_tunnel(ctx: &RelayContext, dns_host: &str) -> Result<PersistentTunnel, String> {
    let board_cfg = &ctx.board_cfg;
    if !board_cfg.enabled {
        return Err(format!("board {} is disabled in settings", ctx.board_id));
    }
    let ep = resolve_grpc_url(board_cfg, &ctx.grpc_endpoint, &ctx.connection_url);
    let session_tok = session_token_for_board(board_cfg, ctx.session_token_cli.as_deref());
    let max_tunnels = board_cfg
        .max_concurrent_tunnels
        .or(Some(dns_max_concurrent_tunnels()));

    let sem = ctx.pool.semaphore_for(&ep, max_tunnels);
    let _permit = sem
        .acquire_owned()
        .await
        .map_err(|e| e.to_string())?;

    let channel = ctx.pool.channel_for(&ep, &board_cfg)?;
    let mut client = deploy_service_client(channel, &deploy_service_endpoint(&ep, board_cfg))?;

    let (tx_req, rx_req) = mpsc::channel::<ProxyClientMsg>(16);
    let open = ProxyClientMsg {
        body: Some(proxy_client_msg::Body::Open(ProxyOpen {
            host: dns_host.to_string(),
            port: 53,
            session_token: session_tok.unwrap_or_default(),
            stream_correlation_id: String::new(),
            wire_mode: None,
            wire_config_json: None,
            tunnel_priority: Some(dns_tunnel_priority()),
            prefer_quic_data_plane: Some(false),
            transport: None,
        })),
    };
    tx_req.send(open).await.map_err(|e| e.to_string())?;

    let mut req = Request::new(ReceiverStream::new(rx_req));
    attach_auth_metadata(&mut req, &ctx.sk, "ProxyTunnel", &ctx.project_id, "")
        .map_err(|e| e.to_string())?;
    apply_stealth_metadata(&board_cfg, &mut req)?;

    let mut outbound = client
        .proxy_tunnel(req)
        .await
        .map_err(|e| e.to_string())?
        .into_inner();

    let first = outbound
        .message()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "empty ProxyTunnel response".to_string())?;
    match first.body {
        Some(proxy_server_msg::Body::OpenResult(r)) if r.ok => {}
        Some(proxy_server_msg::Body::OpenResult(r)) => {
            return Err(format!("upstream DNS connect failed ({dns_host}): {}", r.error));
        }
        _ => return Err("expected OpenResult from server".into()),
    }

    drop(_permit);

    Ok(PersistentTunnel { tx_req, outbound })
}

impl PersistentTunnel {
    async fn exchange(&mut self, frame: &[u8], timeout: Duration) -> Result<Vec<u8>, String> {
        self.tx_req
            .send(ProxyClientMsg {
                body: Some(proxy_client_msg::Body::Data(frame.to_vec())),
            })
            .await
            .map_err(|e| e.to_string())?;

        tokio::time::timeout(timeout, read_grpc_dns_response(&mut self.outbound))
            .await
            .map_err(|_| "DNS tunnel timeout".to_string())?
    }

    async fn close(&mut self) {
        let _ = self
            .tx_req
            .send(ProxyClientMsg {
                body: Some(proxy_client_msg::Body::Fin(true)),
            })
            .await;
    }
}

async fn connect_tunnel_with_fallback(ctx: &RelayContext, quiet: bool) -> Result<PersistentTunnel, String> {
    let mut last_err = String::from("no upstream configured");
    for host in &ctx.upstreams {
        match open_persistent_tunnel(ctx, host).await {
            Ok(t) => {
                if !quiet {
                    eprintln!("pirate board dns relay: persistent tunnel → {host}:53 via gRPC");
                }
                return Ok(t);
            }
            Err(e) => {
                eprintln!("pirate board dns relay: {host}:53 failed: {e}");
                last_err = e;
            }
        }
    }
    Err(last_err)
}

async fn exchange_on_tunnel(
    tunnel: &mut Option<PersistentTunnel>,
    ctx: &RelayContext,
    frame: &[u8],
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let mut attempt = 0u8;
    loop {
        if tunnel.is_none() {
            *tunnel = Some(connect_tunnel_with_fallback(ctx, attempt > 0).await?);
        }
        let Some(ref mut t) = tunnel else {
            return Err("no DNS tunnel".into());
        };
        match t.exchange(frame, timeout).await {
            Ok(resp) => return Ok(resp),
            Err(e) => {
                if let Some(mut dead) = tunnel.take() {
                    dead.close().await;
                }
                attempt = attempt.saturating_add(1);
                if attempt >= 3 {
                    return Err(e);
                }
            }
        }
    }
}

fn dns_prewarm_count(tunnel_count: usize) -> usize {
    std::env::var("PIRATE_DNS_PREWARM_COUNT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_DNS_PREWARM_COUNT.min(tunnel_count))
        .min(tunnel_count)
}

fn spawn_tunnel_workers(
    ctx: Arc<RelayContext>,
    tunnel_count: usize,
    timeout: Duration,
    prewarm_count: usize,
) -> Vec<TunnelWorker> {
    let mut workers = Vec::with_capacity(tunnel_count);
    for i in 0..tunnel_count {
        let (query_tx, mut query_rx) = mpsc::channel::<PendingQuery>(WORKER_QUEUE_CAP);
        let worker_ctx = ctx.clone();
        let worker_timeout = timeout;
        let do_prewarm = i < prewarm_count;
        tokio::spawn(async move {
            let mut tunnel: Option<PersistentTunnel> = None;
            if do_prewarm {
                match connect_tunnel_with_fallback(worker_ctx.as_ref(), false).await {
                    Ok(t) => tunnel = Some(t),
                    Err(e) => eprintln!("pirate board dns relay: prewarm failed: {e}"),
                }
            }
            while let Some(query) = query_rx.recv().await {
                let response =
                    exchange_on_tunnel(&mut tunnel, worker_ctx.as_ref(), &query.frame, worker_timeout)
                        .await;
                let _ = query.reply.send(response);
            }
        });
        workers.push(TunnelWorker { query_tx });
    }
    workers
}

fn try_dispatch_to_workers(
    workers: &[TunnelWorker],
    mut query: PendingQuery,
    rr: &AtomicUsize,
) -> Option<PendingQuery> {
    let n = workers.len();
    if n == 0 {
        return Some(query);
    }
    let start = rr.fetch_add(1, Ordering::Relaxed) % n;
    for i in 0..n {
        let idx = (start + i) % n;
        match workers[idx].query_tx.try_send(query) {
            Ok(()) => return None,
            Err(mpsc::error::TrySendError::Full(q))
            | Err(mpsc::error::TrySendError::Closed(q)) => query = q,
        }
    }
    Some(query)
}

async fn handle_dns_client(
    mut client: TcpStream,
    query_tx: mpsc::Sender<PendingQuery>,
    client_timeout: Duration,
) {
    loop {
        let frame = match read_framed(&mut client).await {
            Ok(f) => f,
            Err(_) => break,
        };

        let (reply_tx, reply_rx) = oneshot::channel();
        if query_tx
            .send(PendingQuery {
                frame,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            break;
        }

        let response = match tokio::time::timeout(client_timeout, reply_rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => break,
            Err(_) => {
                eprintln!("dns relay: client reply timeout");
                break;
            }
        };

        match response {
            Ok(resp) => {
                if write_framed(&mut client, &resp).await.is_err() {
                    break;
                }
            }
            Err(e) => {
                eprintln!("dns relay: {e}");
                break;
            }
        }
    }
}

/// Open one gRPC DNS tunnel before macOS DNS hijack to verify upstream :53 works.
pub async fn bootstrap_dns_tunnel_grpc(
    grpc_endpoint: &str,
    connection_url: &str,
    board_cfg: &BoardConfig,
    board_id: &str,
    sk: &SigningKey,
    project_id: &str,
    pool: Arc<ConnectionManager>,
    session_token_cli: Option<&str>,
    dns_upstream: &str,
) -> Result<(), String> {
    let ctx = make_relay_context(
        grpc_endpoint,
        connection_url,
        board_cfg,
        board_id,
        sk,
        project_id,
        pool,
        session_token_cli,
        dns_upstream,
    );
    let mut last_err = String::from("no upstream configured");
    for host in &ctx.upstreams.clone() {
        match open_persistent_tunnel(ctx.as_ref(), host).await {
            Ok(mut t) => {
                eprintln!("pirate board dns relay: bootstrap tunnel → {host}:53 via gRPC");
                t.close().await;
                return Ok(());
            }
            Err(e) => {
                eprintln!("pirate board dns relay: bootstrap {host}:53 failed: {e}");
                last_err = e;
            }
        }
    }
    Err(last_err)
}

/// Run local DNS-over-TCP relay for sing-box `board-dns`.
pub async fn run_dns_relay(
    grpc_endpoint: &str,
    connection_url: &str,
    board_cfg: &BoardConfig,
    board_id: &str,
    sk: &SigningKey,
    project_id: &str,
    pool: Arc<ConnectionManager>,
    session_token_cli: Option<&str>,
    dns_upstream: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let upstreams = dns_upstream_hosts(dns_upstream);
    let primary = upstreams
        .first()
        .cloned()
        .unwrap_or_else(|| DEFAULT_DNS_UPSTREAM.to_string());
    let tunnels = dns_tunnel_count();
    let listener = TcpListener::bind(DNS_RELAY_LISTEN).await?;
    eprintln!(
        "pirate board dns relay: {DNS_RELAY_LISTEN} → gRPC → {primary}:53 \
         ({tunnels} tunnel workers)"
    );

    let ctx = make_relay_context(
        grpc_endpoint,
        connection_url,
        board_cfg,
        board_id,
        sk,
        project_id,
        pool,
        session_token_cli,
        dns_upstream,
    );

    let skip_prewarm = std::env::var("PIRATE_DNS_PREWARM")
        .ok()
        .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
    let prewarm_count = if skip_prewarm {
        0
    } else {
        dns_prewarm_count(tunnels)
    };
    let workers = spawn_tunnel_workers(ctx, tunnels, dns_tunnel_timeout(), prewarm_count);
    if prewarm_count > 0 {
        eprintln!("pirate board dns relay: prewarmed {prewarm_count} gRPC DNS tunnels");
    }

    let (query_tx, mut query_rx) = mpsc::channel::<PendingQuery>(QUERY_QUEUE_CAP);
    let dispatch_rr = Arc::new(AtomicUsize::new(0));
    let dispatch_workers = workers;
    let dispatch_rr_spawn = dispatch_rr.clone();
    tokio::spawn(async move {
        while let Some(query) = query_rx.recv().await {
            if let Some(overloaded) =
                try_dispatch_to_workers(&dispatch_workers, query, &dispatch_rr_spawn)
            {
                let _ = overloaded
                    .reply
                    .send(Err("DNS relay overloaded".into()));
            }
        }
    });

    let client_timeout = dns_client_timeout();
    loop {
        let (client, _) = listener.accept().await?;
        let query_tx = query_tx.clone();

        tokio::spawn(async move {
            handle_dns_client(client, query_tx, client_timeout).await;
        });
    }
}
