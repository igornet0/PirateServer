//! System-wide TUN tunnel: captures OS traffic and relays through the local board proxy.

use crate::allowlist_advisor::AllowlistAdvisor;
use crate::board;
use crate::connection_manager::ConnectionManager;
use crate::endpoint_resolve::resolve_board_endpoint;
use crate::proxy_trace::ProxyTraceBuffer;
use crate::settings::SettingsSnapshot;
use crate::system_routes::{apply_split_routes, tun_client_ipv4, tun_gateway_ipv4};
use crate::transport_security::{enforce_quic_tls_policy, strict_tls_enabled};
use ed25519_dalek::SigningKey;
use etherparse;
use ipstack::{IpNumber, IpStackStream};
use parking_lot::RwLock;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tun::AbstractDevice;

const INTERNAL_PROXY: &str = "127.0.0.1:3129";
const MTU: u16 = 1400;
const DNS_UPSTREAM: &str = "1.1.1.1";

/// Run full system tunnel (TUN + routing). Requires root/admin for TUN and routes.
pub async fn run_system_tunnel(
    grpc_endpoint: &str,
    connection_url: &str,
    sk: &SigningKey,
    project_id: &str,
    board_id: &str,
    settings: Arc<RwLock<SettingsSnapshot>>,
    pool: Arc<ConnectionManager>,
    session_token_cli: Option<&str>,
    trace: Option<Arc<ProxyTraceBuffer>>,
    dns_upstream: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let grpc_endpoint = resolve_board_endpoint(grpc_endpoint).await?;
    let strict_tls = {
        let snap = settings.read();
        strict_tls_enabled(&snap.data.global)
    };
    {
        let snap = settings.read();
        let (board_cfg, _) = board::board_config_for_id(&snap, board_id);
        enforce_quic_tls_policy(&board_cfg, strict_tls)?;
    }

    let ipv4: Ipv4Addr = tun_client_ipv4().parse()?;
    let gateway: Ipv4Addr = tun_gateway_ipv4().parse()?;
    let netmask = Ipv4Addr::new(255, 255, 255, 0);

    let mut tun_config = tun::Configuration::default();
    tun_config
        .address(ipv4)
        .netmask(netmask)
        .mtu(MTU)
        .up();
    #[cfg(not(target_os = "windows"))]
    tun_config.destination(gateway);

    #[cfg(target_os = "linux")]
    tun_config.platform_config(|p_cfg| {
        p_cfg.ensure_root_privileges(true);
    });

    let tun_dev = tun::create_as_async(&tun_config)?;
    let ifname = tun_dev.tun_name()?;
    eprintln!("pirate-vpn board system tunnel: TUN {ifname} ({ipv4}/{netmask})");

    let routes = apply_split_routes(&ifname)?;
    eprintln!(
        "pirate-vpn board system tunnel: routes applied via {} (restore on exit)",
        routes.ifname()
    );

    let fail_closed = {
        let snap = settings.read();
        snap.data.global.fail_closed
    };

    let allowlist: Option<Arc<AllowlistAdvisor>> = {
        let snap = settings.read();
        let cfg = &snap.data.global.auto_allowlist;
        if cfg.enabled && !snap.data.global.fail_closed {
            Some(AllowlistAdvisor::new(cfg.clone()))
        } else {
            None
        }
    };

    let settings_board = settings.clone();
    let pool_board = pool.clone();
    let grpc_ep = grpc_endpoint.to_string();
    let conn_url = connection_url.to_string();
    let sk_board = sk.clone();
    let project = project_id.to_string();
    let board_id_s = board_id.to_string();
    let tok = session_token_cli.map(|s| s.to_string());
    let trace_board = trace.clone();
    let allowlist_board = allowlist.clone();

    let _board_handle = tokio::spawn(async move {
        if let Err(e) = board::run_board(
            INTERNAL_PROXY,
            &grpc_ep,
            &conn_url,
            &sk_board,
            &project,
            &board_id_s,
            settings_board,
            pool_board,
            tok.as_deref(),
            trace_board,
            fail_closed,
            allowlist_board,
        )
        .await
        {
            eprintln!("internal board proxy stopped: {e}");
        }
    });

    // Brief wait so the internal CONNECT proxy is accepting before TUN traffic arrives.
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    let mut ipstack_config = ipstack::IpStackConfig::default();
    ipstack_config.mtu(MTU)?;
    let mut tcp_config = ipstack::TcpConfig::default();
    tcp_config.timeout = std::time::Duration::from_secs(300);
    ipstack_config.with_tcp_config(tcp_config);
    ipstack_config.udp_timeout(std::time::Duration::from_secs(30));

    let mut ip_stack = ipstack::IpStack::new(ipstack_config, tun_dev);
    let proxy = INTERNAL_PROXY.to_string();
    let settings_udp = settings.clone();
    let dns = if dns_upstream.trim().is_empty() {
        DNS_UPSTREAM.to_string()
    } else {
        dns_upstream.trim().to_string()
    };

    eprintln!(
        "pirate-vpn board system tunnel active (strict_tls={strict_tls}, dns={dns}, proxy={proxy})"
    );

    loop {
        match ip_stack.accept().await {
            Ok(IpStackStream::Tcp(tcp)) => {
                let proxy = proxy.clone();
                tokio::spawn(async move {
                    if let Err(e) = relay_tcp_via_connect_proxy(tcp, &proxy).await {
                        eprintln!("system tcp relay: {e}");
                    }
                });
            }
            Ok(IpStackStream::Udp(mut udp)) => {
                let dest = udp.peer_addr();
                if dest.port() == 53 {
                    let proxy = proxy.clone();
                    let dns = dns.clone();
                    tokio::spawn(async move {
                        if let Err(e) = relay_dns_udp_via_tunnel(udp, &proxy, &dns).await {
                            eprintln!("system dns relay: {e}");
                        }
                    });
                } else {
                    let udp_enabled = {
                        let snap = settings_udp.read();
                        snap.data.global.udp_relay_enabled
                    };
                    if udp_enabled {
                        let dest_host = socket_addr_to_connect_host(dest);
                        let dest_port = dest.port();
                        tokio::spawn(async move {
                            let mut buf = vec![0u8; 65535];
                            if let Ok(n) = udp.read(&mut buf).await {
                                if n > 0 {
                                    let _ = crate::udp_relay::forward_local_socks_udp(
                                        &dest_host,
                                        dest_port,
                                        &buf[..n],
                                    )
                                    .await;
                                }
                            }
                        });
                    } else {
                        drop(udp);
                    }
                }
            }
            Ok(IpStackStream::UnknownTransport(u)) => {
                if u.src_addr().is_ipv4() && u.ip_protocol() == IpNumber::ICMP {
                    // ICMP echo: respond locally so ping through tunnel does not leak.
                    if let Ok((icmp_header, req_payload)) =
                        etherparse::Icmpv4Header::from_slice(u.payload())
                    {
                        if let etherparse::Icmpv4Type::EchoRequest(echo) = icmp_header.icmp_type {
                            let mut resp =
                                etherparse::Icmpv4Header::new(etherparse::Icmpv4Type::EchoReply(
                                    echo,
                                ));
                            resp.update_checksum(req_payload);
                            let mut payload = resp.to_bytes().to_vec();
                            payload.extend_from_slice(req_payload);
                            let _ = u.send(payload);
                        }
                    }
                }
            }
            Ok(IpStackStream::UnknownNetwork(_)) => {}
            Err(e) => return Err(format!("ipstack accept: {e}").into()),
        }
    }
}

fn socket_addr_to_connect_host(addr: SocketAddr) -> String {
    match addr.ip() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

async fn relay_tcp_via_connect_proxy(
    mut local: ipstack::IpStackTcpStream,
    proxy_addr: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let dest = local.peer_addr();
    let host = socket_addr_to_connect_host(dest);
    let port = dest.port();
    let mut proxy = TcpStream::connect(proxy_addr).await?;
    let req = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n");
    proxy.write_all(req.as_bytes()).await?;
    crate::connect_proxy::read_connect_ok(&mut proxy).await?;
    tokio::io::copy_bidirectional(&mut local, &mut proxy).await?;
    Ok(())
}

/// DNS-over-TCP through the CONNECT proxy to avoid UDP DNS leaks.
async fn relay_dns_udp_via_tunnel(
    mut udp: ipstack::IpStackUdpStream,
    proxy_addr: &str,
    dns_host: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut query = vec![0u8; 4096];
    let n = udp.read(&mut query).await?;
    if n == 0 {
        return Ok(());
    }
    let query = &query[..n];

    let mut proxy = TcpStream::connect(proxy_addr).await?;
    let req = format!("CONNECT {dns_host}:53 HTTP/1.1\r\nHost: {dns_host}:53\r\n\r\n");
    proxy.write_all(req.as_bytes()).await?;
    crate::connect_proxy::read_connect_ok(&mut proxy).await?;

    let len = (query.len() as u16).to_be_bytes();
    proxy.write_all(&len).await?;
    proxy.write_all(query).await?;

    let mut len_buf = [0u8; 2];
    proxy.read_exact(&mut len_buf).await?;
    let resp_len = u16::from_be_bytes(len_buf) as usize;
    if resp_len == 0 || resp_len > 65535 {
        return Err("invalid DNS TCP response length".into());
    }
    let mut resp = vec![0u8; resp_len];
    proxy.read_exact(&mut resp).await?;
    udp.write_all(&resp).await?;
    Ok(())
}
