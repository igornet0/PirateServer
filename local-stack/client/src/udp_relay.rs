//! Local SOCKS5 UDP ASSOCIATE → gRPC ProxyTunnel (transport=UDP) → upstream datagram relay.

use crate::config::normalize_endpoint;
use crate::connection_manager::ConnectionManager;
use crate::grpc_transport::apply_stealth_metadata;
use crate::p2p_guard::{is_bittorrent_port, is_torrent_tracker_host};
use crate::settings::BoardConfig;
use deploy_auth::attach_auth_metadata;
use deploy_proto::deploy::{proxy_client_msg, proxy_server_msg, ProxyClientMsg, ProxyOpen, ProxyTransport};
use deploy_proto::DeployServiceClient;
use ed25519_dalek::SigningKey;
use futures_util::StreamExt;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, Mutex};
use tokio_stream::wrappers::ReceiverStream;
use tonic::Request;
use wire_protocol::{
    build_socks5_udp_header, decode_datagram, encode_datagram, parse_socks5_udp_header,
    DEFAULT_MAX_DATAGRAM, UdpRelayError,
};

pub const DEFAULT_UDP_RELAY_PORT: u16 = 3130;

const DEFAULT_UDP_TUNNELS: usize = 32;
const DEFAULT_UDP_IDLE_SECS: u64 = 120;

pub fn udp_relay_port() -> u16 {
    std::env::var("PIRATE_UDP_RELAY_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_UDP_RELAY_PORT)
}

pub fn udp_socks_udp_port() -> u16 {
    udp_relay_port().saturating_add(1)
}

pub fn udp_max_concurrent_tunnels() -> usize {
    std::env::var("PIRATE_UDP_TUNNELS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_UDP_TUNNELS)
        .max(1)
}

fn udp_idle_timeout() -> Duration {
    let secs = std::env::var("PIRATE_UDP_IDLE_TIMEOUT_SEC")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_UDP_IDLE_SECS)
        .max(5);
    Duration::from_secs(secs)
}

fn resolve_grpc_url(board: &BoardConfig, cli_endpoint: &str, connection_url: &str) -> String {
    if let Some(u) = board.url.as_deref().filter(|s| !s.trim().is_empty()) {
        return normalize_endpoint(u);
    }
    if !connection_url.trim().is_empty() {
        return normalize_endpoint(connection_url);
    }
    normalize_endpoint(cli_endpoint)
}

fn deploy_endpoint_url(ep: &str, board: &BoardConfig) -> String {
    crate::grpc_transport::grpc_channel_cache_key(ep, board)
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
}

fn tunnel_key(host: &str, port: u16) -> String {
    format!("{}:{}", host.trim().to_ascii_lowercase(), port)
}

fn should_block_udp(host: &str, port: u16) -> bool {
    is_bittorrent_port(port) || is_torrent_tracker_host(host)
}

struct TunnelEntry {
    datagram_tx: mpsc::Sender<Vec<u8>>,
    /// sing-box client address for this UDP ASSOCIATE (updated when association is reused).
    reply_addr: Arc<Mutex<SocketAddr>>,
    last_used: Instant,
}

struct TunnelPool {
    tunnels: HashMap<String, TunnelEntry>,
}

impl TunnelPool {
    fn new() -> Self {
        Self {
            tunnels: HashMap::new(),
        }
    }

    fn evict_idle(&mut self, idle: Duration) {
        self.tunnels.retain(|_, e| e.last_used.elapsed() < idle);
    }
}

async fn open_udp_tunnel(
    ctx: &RelayContext,
    host: &str,
    port: u16,
) -> Result<(mpsc::Sender<ProxyClientMsg>, tonic::Streaming<deploy_proto::deploy::ProxyServerMsg>), String>
{
    if should_block_udp(host, port) {
        return Err("p2p blocked".into());
    }
    let board_cfg = &ctx.board_cfg;
    if !board_cfg.enabled {
        return Err(format!("board {} is disabled", ctx.board_id));
    }
    let ep = resolve_grpc_url(board_cfg, &ctx.grpc_endpoint, &ctx.connection_url);
    let session_tok = session_token_for_board(board_cfg, ctx.session_token_cli.as_deref());
    let max_tunnels = board_cfg
        .max_concurrent_tunnels
        .or(Some(udp_max_concurrent_tunnels()));

    let sem = ctx.pool.semaphore_for(&ep, max_tunnels);
    let _permit = sem.acquire_owned().await.map_err(|e| e.to_string())?;

    let channel = ctx.pool.channel_for(&ep, board_cfg)?;
    let mut client = DeployServiceClient::new(channel);

    let (tx_req, rx_req) = mpsc::channel::<ProxyClientMsg>(32);
    let open = ProxyClientMsg {
        body: Some(proxy_client_msg::Body::Open(ProxyOpen {
            host: host.to_string(),
            port: port as u32,
            session_token: session_tok.unwrap_or_default(),
            stream_correlation_id: String::new(),
            wire_mode: None,
            wire_config_json: None,
            tunnel_priority: board_cfg.tunnel_priority,
            prefer_quic_data_plane: Some(false),
            transport: Some(ProxyTransport::Udp as i32),
        })),
    };
    tx_req.send(open).await.map_err(|e| e.to_string())?;

    let mut req = Request::new(ReceiverStream::new(rx_req));
    attach_auth_metadata(&mut req, &ctx.sk, "ProxyTunnel", &ctx.project_id, "")
        .map_err(|e| e.to_string())?;
    apply_stealth_metadata(board_cfg, &mut req)?;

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
            let detail = r.error.trim();
            let hint = if detail.contains("Connection refused") || detail.contains("connect failed") {
                " (deploy-server likely lacks ProxyTransport::UDP — OTA server-stack ≥0.2.0 with UDP relay; DEPLOY_PROXY_UDP_ENABLED=1)"
            } else if detail.contains("UDP relay disabled") {
                " (set DEPLOY_PROXY_UDP_ENABLED=1 on deploy-server and restart)"
            } else {
                ""
            };
            return Err(format!(
                "upstream UDP open failed ({host}:{port}): {detail}{hint}"
            ));
        }
        _ => return Err("expected OpenResult from server".into()),
    }

    drop(_permit);
    Ok((tx_req, outbound))
}

async fn spawn_tunnel_pump(
    mut outbound: tonic::Streaming<deploy_proto::deploy::ProxyServerMsg>,
    udp_sock: Arc<UdpSocket>,
    reply_addr: Arc<Mutex<SocketAddr>>,
    remote_host: String,
    remote_port: u16,
) {
    let max_dg = DEFAULT_MAX_DATAGRAM;
    let mut grpc_buf = Vec::new();
    loop {
        match outbound.message().await {
            Ok(Some(msg)) => match msg.body {
                Some(proxy_server_msg::Body::Data(data)) => {
                    grpc_buf.extend_from_slice(&data);
                    loop {
                        match decode_datagram(&grpc_buf, max_dg) {
                            Ok((consumed, payload)) => {
                                let header = match build_socks5_udp_header(
                                    &remote_host,
                                    remote_port,
                                    payload,
                                ) {
                                    Ok(h) => h,
                                    Err(_) => {
                                        grpc_buf.drain(..consumed);
                                        continue;
                                    }
                                };
                                let peer = *reply_addr.lock().await;
                                let _ = udp_sock.send_to(&header, peer).await;
                                grpc_buf.drain(..consumed);
                            }
                            Err(UdpRelayError::Incomplete) | Err(UdpRelayError::TooShort) => break,
                            Err(UdpRelayError::PayloadTooLarge { .. }) => {
                                grpc_buf.clear();
                                break;
                            }
                        }
                    }
                }
                Some(proxy_server_msg::Body::Eof(_))
                | Some(proxy_server_msg::Body::Error(_)) => break,
                Some(proxy_server_msg::Body::OpenResult(_)) => {}
                None => break,
            },
            Ok(None) | Err(_) => break,
        }
    }
}

async fn ensure_tunnel(
    ctx: &Arc<RelayContext>,
    pool: &Arc<Mutex<TunnelPool>>,
    host: &str,
    port: u16,
    reply_addr: SocketAddr,
    udp_sock: Arc<UdpSocket>,
) -> Result<mpsc::Sender<Vec<u8>>, String> {
    let key = tunnel_key(host, port);
    {
        let mut p = pool.lock().await;
        p.evict_idle(udp_idle_timeout());
        if let Some(entry) = p.tunnels.get_mut(&key) {
            entry.last_used = Instant::now();
            *entry.reply_addr.lock().await = reply_addr;
            return Ok(entry.datagram_tx.clone());
        }
    }

    let (tx_req, outbound) = open_udp_tunnel(ctx, host, port).await?;
    let (dg_tx, mut dg_rx) = mpsc::channel::<Vec<u8>>(64);
    let tx_grpc = tx_req.clone();
    let max_dg = DEFAULT_MAX_DATAGRAM;
    let reply_shared = Arc::new(Mutex::new(reply_addr));
    let remote_host = host.to_string();

    tokio::spawn(spawn_tunnel_pump(
        outbound,
        udp_sock.clone(),
        reply_shared.clone(),
        remote_host.clone(),
        port,
    ));

    tokio::spawn(async move {
        while let Some(dg) = dg_rx.recv().await {
            let frame = match encode_datagram(&dg, max_dg) {
                Ok(f) => f,
                Err(_) => continue,
            };
            if tx_grpc
                .send(ProxyClientMsg {
                    body: Some(proxy_client_msg::Body::Data(frame)),
                })
                .await
                .is_err()
            {
                break;
            }
        }
        let _ = tx_grpc
            .send(ProxyClientMsg {
                body: Some(proxy_client_msg::Body::Fin(true)),
            })
            .await;
    });

    {
        let mut p = pool.lock().await;
        p.tunnels.insert(
            key,
            TunnelEntry {
                datagram_tx: dg_tx.clone(),
                reply_addr: reply_shared,
                last_used: Instant::now(),
            },
        );
    }
    Ok(dg_tx)
}

async fn handle_socks5_handshake(mut tcp: TcpStream) -> Result<(), String> {
    let mut buf = [0u8; 512];
    let n = tcp.read(&mut buf).await.map_err(|e| e.to_string())?;
    if n < 3 || buf[0] != 5 {
        return Err("socks5: bad greeting".into());
    }
    tcp.write_all(&[5, 0]).await.map_err(|e| e.to_string())?;

    let n2 = tcp.read(&mut buf).await.map_err(|e| e.to_string())?;
    if n2 < 4 || buf[0] != 5 || buf[1] != 3 {
        return Err("socks5: expected UDP ASSOCIATE".into());
    }

    let local_port = udp_socks_udp_port();
    let mut reply = vec![5, 0, 0, 1, 127, 0, 0, 1];
    reply.extend_from_slice(&local_port.to_be_bytes());
    tcp.write_all(&reply).await.map_err(|e| e.to_string())?;

    let mut discard = [0u8; 64];
    loop {
        match tcp.read(&mut discard).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
    }
    Ok(())
}

async fn udp_datagram_loop(
    ctx: Arc<RelayContext>,
    pool: Arc<Mutex<TunnelPool>>,
    udp_sock: Arc<UdpSocket>,
) {
    let mut recv_buf = vec![0u8; 65535];
    loop {
        match udp_sock.recv_from(&mut recv_buf).await {
            Ok((n, peer)) => {
                let (host, port, payload, _) = match parse_socks5_udp_header(&recv_buf[..n]) {
                    Ok(v) => v,
                    Err(_) => continue,
                };
                if should_block_udp(&host, port) {
                    continue;
                }
                let dg_tx = match ensure_tunnel(&ctx, &pool, &host, port, peer, udp_sock.clone()).await
                {
                    Ok(tx) => tx,
                    Err(e) => {
                        eprintln!(
                            "pirate-vpn board UDP relay: tunnel {host}:{port} failed: {e}"
                        );
                        continue;
                    }
                };
                let _ = dg_tx.send(payload.to_vec()).await;
            }
            Err(_) => break,
        }
    }
}

async fn handle_socks5_tcp(
    stream: TcpStream,
    ctx: Arc<RelayContext>,
    pool: Arc<Mutex<TunnelPool>>,
    udp_sock: Arc<UdpSocket>,
) {
    if handle_socks5_handshake(stream).await.is_err() {
        return;
    }
    let _ = (ctx, pool, udp_sock);
}

pub async fn run_udp_relay(
    listen_port: u16,
    grpc_endpoint: &str,
    connection_url: &str,
    board_cfg: &BoardConfig,
    board_id: &str,
    sk: &SigningKey,
    project_id: &str,
    pool: Arc<ConnectionManager>,
    session_token_cli: Option<&str>,
) -> Result<(), String> {
    let tcp_addr = format!("127.0.0.1:{listen_port}");
    let listener = TcpListener::bind(&tcp_addr)
        .await
        .map_err(|e| format!("bind UDP relay SOCKS {tcp_addr}: {e}"))?;

    let udp_sock = Arc::new(
        UdpSocket::bind(format!("127.0.0.1:{}", udp_socks_udp_port()))
            .await
            .map_err(|e| format!("bind UDP relay datagram socket: {e}"))?,
    );

    let ctx = Arc::new(RelayContext {
        grpc_endpoint: grpc_endpoint.to_string(),
        connection_url: connection_url.to_string(),
        board_cfg: board_cfg.clone(),
        board_id: board_id.to_string(),
        sk: sk.clone(),
        project_id: project_id.to_string(),
        pool,
        session_token_cli: session_token_cli.map(|s| s.to_string()),
    });
    let pool_tunnels = Arc::new(Mutex::new(TunnelPool::new()));

    eprintln!(
        "pirate-vpn board: UDP relay SOCKS {tcp_addr} (UDP :{}) → gRPC (full UDP)",
        udp_socks_udp_port()
    );

    {
        let ctx_loop = ctx.clone();
        let pool_loop = pool_tunnels.clone();
        let udp_loop = udp_sock.clone();
        tokio::spawn(async move {
            udp_datagram_loop(ctx_loop, pool_loop, udp_loop).await;
        });
    }

    loop {
        let (stream, _) = listener.accept().await.map_err(|e| e.to_string())?;
        let ctx = ctx.clone();
        let pool = pool_tunnels.clone();
        let udp = udp_sock.clone();
        tokio::spawn(async move {
            handle_socks5_tcp(stream, ctx, pool, udp).await;
        });
    }
}

/// Best-effort single datagram forward for `--mode system` (full bidirectional VoIP prefers sing-box).
pub async fn forward_local_socks_udp(host: &str, port: u16, payload: &[u8]) -> Result<(), String> {
    if should_block_udp(host, port) {
        return Err("p2p blocked".into());
    }
    let header = build_socks5_udp_header(host, port, payload).map_err(|e| e.to_string())?;
    let sock = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|e| e.to_string())?;
    sock.send_to(
        &header,
        format!("127.0.0.1:{}", udp_socks_udp_port()),
    )
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tunnel_key_normalized() {
        assert_eq!(tunnel_key("Example.COM", 443), "example.com:443");
    }
}
