//! gRPC ProxyTunnel UDP relay: length-prefixed datagrams ↔ upstream UDP (send_to/recv_from).

use crate::metrics_http::ProxyTunnelMetrics;
use crate::proxy_session;
use crate::tunnel_flush::{flush_managed_tunnel_end, spawn_managed_checkpoint, ManagedTunnelCheckpoint};
use crate::upstream_connect::{accept_udp_reply, udp_idle_timeout_from_env, udp_max_datagram_from_env};
use deploy_db::GrpcProxySessionRow;
use deploy_proto::deploy::{proxy_client_msg, proxy_server_msg, ProxyClientMsg, ProxyServerMsg};
use futures_util::StreamExt;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tonic::Status;
use wire_protocol::{decode_datagram, encode_datagram, UdpRelayError};

pub async fn run_raw_udp_relay(
    mut inbound: tonic::Streaming<ProxyClientMsg>,
    tx: mpsc::Sender<Result<ProxyServerMsg, Status>>,
    udp: UdpSocket,
    peer: SocketAddr,
    managed: Option<(GrpcProxySessionRow, proxy_session::StoredPolicy)>,
    bytes_in: Arc<AtomicU64>,
    bytes_out: Arc<AtomicU64>,
    db_opt: Option<Arc<deploy_db::DbStore>>,
    client_pubkey_for_traffic: Option<String>,
    metrics: Arc<ProxyTunnelMetrics>,
    managed_checkpoint: Option<ManagedTunnelCheckpoint>,
) {
    let max_dg = udp_max_datagram_from_env();
    let idle_timeout = udp_idle_timeout_from_env();
    let managed_clone = managed.clone();
    let session_id_for_task = managed_clone
        .as_ref()
        .map(|(r, _)| r.session_id.clone());
    let pk_for_task = managed_clone
        .as_ref()
        .map(|(r, _)| r.client_pubkey_b64.clone());
    let policy_for_task = managed_clone.as_ref().map(|(_, p)| p.clone());
    let base_in = managed_clone
        .as_ref()
        .map(|(r, _)| r.bytes_in.max(0) as u64)
        .unwrap_or(0);
    let base_out = managed_clone
        .as_ref()
        .map(|(r, _)| r.bytes_out.max(0) as u64)
        .unwrap_or(0);
    let session_active = managed_checkpoint
        .as_ref()
        .and_then(|cp| cp.session_active.clone());

    let mut checkpoint_jh: Option<tokio::task::JoinHandle<()>> = None;
    let mut checkpoint_shut: Option<tokio::sync::watch::Sender<bool>> = None;
    if let Some(ref cp) = managed_checkpoint {
        let (jh, shut) = spawn_managed_checkpoint(
            cp.clone(),
            bytes_in.clone(),
            bytes_out.clone(),
        );
        checkpoint_jh = Some(jh);
        checkpoint_shut = Some(shut);
    }

    let udp = Arc::new(udp);
    let mut recv_buf = vec![0u8; max_dg + 2];
    let mut grpc_buf: Vec<u8> = Vec::new();

    loop {
        let udp_recv = {
            let sock = udp.clone();
            let mut buf = recv_buf.clone();
            let peer = peer;
            async move {
                loop {
                    match tokio::time::timeout(idle_timeout, sock.recv_from(&mut buf)).await {
                        Ok(Ok((n, from))) if n > 0 && accept_udp_reply(peer, from) => {
                            return Ok((buf, n));
                        }
                        Ok(Ok(_)) => continue,
                        Ok(Err(e)) => return Err(e),
                        Err(_) => {
                            return Err(std::io::Error::new(
                                std::io::ErrorKind::TimedOut,
                                "udp idle timeout",
                            ));
                        }
                    }
                }
            }
        };

        tokio::select! {
            item = inbound.next() => {
                let msg = match item {
                    Some(Ok(m)) => m,
                    Some(Err(e)) => {
                        let _ = flush_udp_end(
                            &managed_checkpoint,
                            &checkpoint_shut,
                            &checkpoint_jh,
                            &managed,
                            &bytes_in,
                            &bytes_out,
                            &db_opt,
                            &client_pubkey_for_traffic,
                            &session_id_for_task,
                            &pk_for_task,
                            &policy_for_task,
                            &session_active,
                        ).await;
                        let _ = e;
                        return;
                    }
                    None => break,
                };
                match msg.body {
                    Some(proxy_client_msg::Body::Open(_)) => break,
                    Some(proxy_client_msg::Body::Fin(_)) => break,
                    Some(proxy_client_msg::Body::Data(data)) => {
                        grpc_buf.extend_from_slice(&data);
                        loop {
                            match decode_datagram(&grpc_buf, max_dg) {
                                Ok((consumed, payload)) => {
                                    if let Some(ref sa) = session_active {
                                        sa.bump();
                                        if traffic_or_budget_exceeded(
                                            &policy_for_task,
                                            base_in + bytes_in.load(Ordering::Relaxed),
                                            base_out + bytes_out.load(Ordering::Relaxed),
                                            sa.total_ms(),
                                        ) {
                                            break;
                                        }
                                    }
                                    bytes_in.fetch_add(payload.len() as u64, Ordering::Relaxed);
                                    if udp.send_to(payload, peer).await.is_err() {
                                        break;
                                    }
                                    grpc_buf.drain(..consumed);
                                }
                                Err(UdpRelayError::Incomplete) => break,
                                Err(UdpRelayError::TooShort) => break,
                                Err(UdpRelayError::PayloadTooLarge { .. }) => {
                                    metrics.tunnel_errors.fetch_add(1, Ordering::Relaxed);
                                    break;
                                }
                            }
                        }
                    }
                    None => break,
                }
            }
            recv_result = udp_recv => {
                match recv_result {
                    Ok((buf, n)) => {
                        if n == 0 {
                            continue;
                        }
                        if let Some(ref sa) = session_active {
                            sa.bump();
                            if traffic_or_budget_exceeded(
                                &policy_for_task,
                                base_in + bytes_in.load(Ordering::Relaxed),
                                base_out + bytes_out.load(Ordering::Relaxed),
                                sa.total_ms(),
                            ) {
                                break;
                            }
                        }
                        bytes_out.fetch_add(n as u64, Ordering::Relaxed);
                        let frame = match encode_datagram(&buf[..n], max_dg) {
                            Ok(f) => f,
                            Err(_) => continue,
                        };
                        if tx.send(Ok(ProxyServerMsg {
                            body: Some(proxy_server_msg::Body::Data(frame)),
                        })).await.is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        }
    }

    let _ = flush_udp_end(
        &managed_checkpoint,
        &checkpoint_shut,
        &checkpoint_jh,
        &managed,
        &bytes_in,
        &bytes_out,
        &db_opt,
        &client_pubkey_for_traffic,
        &session_id_for_task,
        &pk_for_task,
        &policy_for_task,
        &session_active,
    )
    .await;
}

fn traffic_or_budget_exceeded(
    policy: &Option<proxy_session::StoredPolicy>,
    bytes_in: u64,
    bytes_out: u64,
    active_ms: u64,
) -> bool {
    if let Some(pol) = policy {
        if proxy_session::check_traffic_limits(pol, bytes_in, bytes_out).is_err() {
            return true;
        }
        if proxy_session::active_time_budget_exceeded(pol, active_ms, 0) {
            return true;
        }
    }
    false
}

async fn flush_udp_end(
    managed_checkpoint: &Option<ManagedTunnelCheckpoint>,
    checkpoint_shut: &Option<tokio::sync::watch::Sender<bool>>,
    checkpoint_jh: &Option<tokio::task::JoinHandle<()>>,
    managed: &Option<(GrpcProxySessionRow, proxy_session::StoredPolicy)>,
    bytes_in: &Arc<AtomicU64>,
    bytes_out: &Arc<AtomicU64>,
    db_opt: &Option<Arc<deploy_db::DbStore>>,
    client_pubkey_for_traffic: &Option<String>,
    session_id_for_task: &Option<String>,
    pk_for_task: &Option<String>,
    policy_for_task: &Option<proxy_session::StoredPolicy>,
    session_active: &Option<Arc<crate::session_active::SessionActiveHandle>>,
) {
    if let Some(tx) = checkpoint_shut {
        let _ = tx.send(true);
    }
    if let Some(jh) = checkpoint_jh {
        jh.abort();
    }
    let bi = bytes_in.load(Ordering::Relaxed);
    let bo = bytes_out.load(Ordering::Relaxed);
    let active_ms_u64 = session_active
        .as_ref()
        .map(|sa| sa.total_ms())
        .unwrap_or(0);
    if let Some(ref cp) = managed_checkpoint {
        let _ = flush_managed_tunnel_end(cp, bi, bo, active_ms_u64).await;
    } else if let (Some(db), Some(sid), Some(pk), Some(_pol)) = (
        db_opt,
        session_id_for_task,
        pk_for_task,
        policy_for_task,
    ) {
        let now = chrono::Utc::now();
        let _ = db
            .increment_grpc_proxy_session_traffic(
                sid,
                pk,
                bi,
                bo,
                active_ms_u64 as i64,
                now,
                Some(now),
            )
            .await;
    }
    let _ = managed;
    let _ = client_pubkey_for_traffic;
}
