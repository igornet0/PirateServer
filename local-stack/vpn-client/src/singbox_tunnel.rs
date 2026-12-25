//! sing-box TUN mode: system-wide proxy via internal board CONNECT → gRPC ProxyTunnel.

use crate::allowlist_advisor::AllowlistAdvisor;
use crate::board;
use crate::config::config_dir;
use crate::connection_manager::ConnectionManager;
use crate::default_rules::CompiledDefaultRules;
use crate::dns_relay::{self, DNS_RELAY_PORT};
use crate::endpoint_resolve::{
    default_warm_timeout, pin_grpc_endpoint, resolve_board_endpoint, warm_grpc_channel,
    warm_grpc_channel_with_fallback,
};
use crate::proxy_trace::ProxyTraceBuffer;
use crate::settings::{GlobalSettings, SettingsSnapshot};
use crate::transport_security::{enforce_quic_tls_policy, strict_tls_enabled};
use ed25519_dalek::SigningKey;
use parking_lot::RwLock;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::process::Child;
use tokio::signal;
use tokio::time::{sleep, Duration};

const INTERNAL_PROXY: &str = "127.0.0.1:3129";
const BOARD_HTTP_OUTBOUND: &str = "board-http";
const BOARD_SOCKS_OUTBOUND: &str = "board-socks";
const DIRECT_OUTBOUND: &str = "direct";
const DEFAULT_MTU: u16 = 1400;
/// TUN IPv4 in `build_singbox_config`.
const TUN_IPV4_PREFIX: &str = "172.19.0.1/30";
/// Local DNS inbound + macOS `networksetup` target (direct inbound listens here).
const LOCAL_DNS_LISTEN: &str = "127.0.0.1";
const DNS_INBOUND_TAG: &str = "dns-in";
/// DNS for `_pass` / `.ru` — UDP via `direct`, not `type: local` (macOS DNS is 127.0.0.1 → loop).
pub const PASS_DNS_TAG: &str = "pass-dns";
const DNS_LISTEN_PORT: u16 = 53;
const DEFAULT_SINGBOX_MAX_TUNNELS: usize = 64;

fn singbox_max_tunnels() -> usize {
    std::env::var("PIRATE_SINGBOX_MAX_TUNNELS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(DEFAULT_SINGBOX_MAX_TUNNELS)
        .max(1)
}

#[cfg(unix)]
fn raise_nofile_limit() {
    use libc::{getrlimit, rlimit, setrlimit, RLIMIT_NOFILE};
    const TARGET: u64 = 65536;
    unsafe {
        let mut lim = rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        if getrlimit(RLIMIT_NOFILE, &mut lim) != 0 {
            return;
        }
        let new_soft = TARGET.min(lim.rlim_max);
        if lim.rlim_cur >= new_soft {
            eprintln!("pirate-vpn board: RLIMIT_NOFILE already {}", lim.rlim_cur);
            return;
        }
        lim.rlim_cur = new_soft;
        if setrlimit(RLIMIT_NOFILE, &lim) == 0 {
            eprintln!("pirate-vpn board: raised RLIMIT_NOFILE to {new_soft}");
        }
    }
}

#[cfg(not(unix))]
fn raise_nofile_limit() {}

fn running_as_root() -> bool {
    #[cfg(unix)]
    {
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(not(unix))]
    {
        false
    }
}

fn require_tun_privileges() -> Result<(), String> {
    if running_as_root() {
        return Ok(());
    }
    Err(
        "sing-box TUN mode requires root/admin privileges. Run: sudo pirate-vpn board ... \
         (or use --mode connect for manual HTTP proxy on 127.0.0.1:3128)"
            .into(),
    )
}

/// Candidate paths for the sing-box binary (bundled desktop app, env, PATH).
pub fn resolve_singbox_binary(global: &GlobalSettings) -> Result<PathBuf, String> {
    if let Some(ref custom) = global.singbox_binary {
        let p = PathBuf::from(custom.trim());
        if p.is_file() {
            return Ok(p);
        }
        return Err(format!("singbox_binary not found: {}", p.display()));
    }

    if let Ok(env) = std::env::var("PIRATE_SINGBOX_PATH") {
        let p = PathBuf::from(env.trim());
        if p.is_file() {
            return Ok(p);
        }
    }

    for p in crate::config::singbox_install_candidates() {
        if p.is_file() {
            return Ok(p);
        }
    }

    let bundled_candidates: &[&str] = &[
        "bundled/cli/sing-box",
        "../desktop-ui/src-tauri/bundled/cli/sing-box",
        "../../local-stack/desktop-ui/src-tauri/bundled/cli/sing-box",
    ];

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            for rel in bundled_candidates {
                let p = parent.join(rel);
                if p.is_file() {
                    return Ok(p);
                }
            }
            // Tauri .app: .../Contents/MacOS/pirate → Resources/bundled/cli/sing-box
            if let Some(contents) = parent.parent() {
                let p = contents.join("Resources/bundled/cli/sing-box");
                if p.is_file() {
                    return Ok(p);
                }
            }
        }
    }

    for rel in bundled_candidates {
        let p = PathBuf::from(rel);
        if p.is_file() {
            return Ok(p);
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            let p = PathBuf::from(dir).join("sing-box");
            if p.is_file() {
                return Ok(p);
            }
        }
    }

    Err(
        "sing-box binary not found. Set PIRATE_SINGBOX_PATH, install via scripts/fetch-sing-box.sh, \
         or place sing-box in bundled/cli/sing-box next to the pirate binary"
            .into(),
    )
}

fn singbox_config_path() -> Result<PathBuf, String> {
    let dir = config_dir().ok_or("no config directory")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.join("singbox-run.json"))
}

fn board_http_port() -> u16 {
    INTERNAL_PROXY
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse().ok())
        .unwrap_or(3129)
}

/// Loopback + gRPC host IP — direct outbound so board/DNS/gRPC do not hairpin via TUN.
fn singbox_direct_bypass_cidrs(
    grpc_endpoint: Option<&str>,
    bypass_ip: Option<&str>,
    connect_ips: &[String],
) -> Vec<String> {
    let mut cidrs = vec!["127.0.0.0/8".to_string()];
    let mut push_ip = |ip: &str| {
        let t = ip.trim();
        if t.is_empty() {
            return;
        }
        if let Ok(parsed) = t.parse::<std::net::IpAddr>() {
            match parsed {
                std::net::IpAddr::V4(v4) => cidrs.push(format!("{v4}/32")),
                std::net::IpAddr::V6(v6) => cidrs.push(format!("{v6}/128")),
            }
        }
    };
    if let Some(ip) = bypass_ip {
        push_ip(ip);
    }
    for ip in connect_ips {
        push_ip(ip);
    }
    if let Some(ep) = grpc_endpoint {
        if let Ok((_, host, _)) = crate::transport_security::scheme_host_port(ep) {
            let h = host.trim().trim_matches(|c| c == '[' || c == ']');
            push_ip(h);
        }
    }
    let mut seen = std::collections::HashSet::new();
    cidrs.retain(|c| seen.insert(c.clone()));
    cidrs
}

fn pass_dns_upstream() -> String {
    std::env::var("PIRATE_PASS_DNS_SERVERS")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "77.88.8.8".to_string())
}

fn build_dns_config(
    split_tunnel: Option<&CompiledDefaultRules>,
    split_active: bool,
) -> serde_json::Value {
    let mut servers = vec![json!({
        "type": "tcp",
        "tag": "board-dns",
        "server": LOCAL_DNS_LISTEN,
        "server_port": DNS_RELAY_PORT
    })];
    let mut dns_rules = vec![
        json!({ "query_type": ["PTR", "SOA", "SRV", "NS"], "action": "reject" }),
        json!({ "domain": ["wpad"], "action": "reject" }),
        json!({
            "domain_suffix": [".push.apple.com", ".local", ".in-addr.arpa", ".ip6.arpa"],
            "action": "reject"
        }),
        json!({
            "domain_keyword": ["_dns-sd", "_dns.resolver.arpa"],
            "action": "reject"
        }),
        json!({ "query_type": ["HTTPS", "SVCB"], "action": "reject" }),
    ];
    if split_active {
        if let Some(rules) = split_tunnel {
            // sing-box 1.12+: UDP DNS servers dial direct by default; explicit
            // `"detour": "direct"` is invalid and fails check with FATAL.
            servers.push(json!({
                "type": "udp",
                "tag": PASS_DNS_TAG,
                "server": pass_dns_upstream()
            }));
            dns_rules.extend(crate::default_rules::singbox_pass_dns_rules(
                rules,
                PASS_DNS_TAG,
            ));
        }
    }
    json!({
        "servers": servers,
        "rules": dns_rules,
        "strategy": "ipv4_only",
        "cache_capacity": 4096,
        "final": "board-dns"
    })
}

/// Mobile variant: OS VPN layer owns routes/DNS; disable sing-box auto_route.
pub fn build_singbox_config_for_mobile(
    dns_upstream: &str,
    mtu: u16,
    grpc_endpoint: Option<&str>,
    split_tunnel: Option<&CompiledDefaultRules>,
    udp_relay_enabled: bool,
    udp_relay_mode: &str,
    udp_relay_port: u16,
) -> serde_json::Value {
    let mut cfg = build_singbox_config(
        dns_upstream,
        mtu,
        grpc_endpoint,
        split_tunnel,
        udp_relay_enabled,
        udp_relay_mode,
        udp_relay_port,
    );
    if let Some(inbounds) = cfg.get_mut("inbounds").and_then(|v| v.as_array_mut()) {
        for inbound in inbounds.iter_mut() {
            if inbound.get("type").and_then(|t| t.as_str()) == Some("tun") {
                inbound.as_object_mut().map(|o| {
                    o.insert("auto_route".into(), json!(false));
                    o.insert("strict_route".into(), json!(false));
                });
            }
        }
    }
    if let Some(route) = cfg.get_mut("route").and_then(|v| v.as_object_mut()) {
        route.remove("auto_detect_interface");
    }
    cfg
}

pub fn build_singbox_config(
    _dns_upstream: &str,
    mtu: u16,
    grpc_endpoint: Option<&str>,
    split_tunnel: Option<&CompiledDefaultRules>,
    udp_relay_enabled: bool,
    udp_relay_mode: &str,
    udp_relay_port: u16,
) -> serde_json::Value {
    let direct_bypass = singbox_direct_bypass_cidrs(grpc_endpoint, None, &[]);
    let split_active = split_tunnel.map(CompiledDefaultRules::our_has_rules).unwrap_or(false);

    let mut route_rules = vec![
        json!({ "inbound": DNS_INBOUND_TAG, "action": "hijack-dns" }),
        json!({ "port": [53], "action": "hijack-dns" }),
        json!({ "action": "sniff" }),
    ];
    route_rules.extend(p2p_reject_route_rules(!split_active));
    route_rules.extend([
        json!({ "protocol": "dns", "action": "hijack-dns" }),
        json!({ "ip_is_private": true, "outbound": DIRECT_OUTBOUND }),
        json!({ "ip_cidr": direct_bypass, "outbound": DIRECT_OUTBOUND }),
    ]);
    if split_active {
        if let Some(rules) = split_tunnel {
            route_rules.extend(crate::default_rules::singbox_split_routes(
                rules,
                BOARD_HTTP_OUTBOUND,
            ));
        }
    } else if let Some(rules) = split_tunnel {
        if !rules.pass_route.is_empty() {
            route_rules.extend(crate::default_rules::singbox_pass_routes(
                rules,
                DIRECT_OUTBOUND,
            ));
        }
    }
    if udp_relay_enabled {
        route_rules.push(json!({ "network": "udp", "port": [53], "action": "hijack-dns" }));
        if udp_relay_mode.eq_ignore_ascii_case("allowlist") {
            route_rules.extend(singbox_udp_allowlist_routes(BOARD_SOCKS_OUTBOUND));
        } else {
            route_rules.push(json!({
                "network": "udp",
                "outbound": BOARD_SOCKS_OUTBOUND
            }));
        }
        route_rules.push(json!({
            "network": "udp",
            "action": "reject",
            "method": "drop"
        }));
    } else {
        route_rules.push(json!({
            "network": "udp",
            "port_range": ["0:52", "54:65535"],
            "action": "reject",
            "method": "drop"
        }));
    }
    route_rules.push(json!({
        "network": "icmp",
        "action": "reject",
        "method": "drop"
    }));
    let final_outbound = if split_active {
        DIRECT_OUTBOUND
    } else {
        BOARD_HTTP_OUTBOUND
    };

    let mut outbounds = vec![
        json!({
            "type": "http",
            "tag": BOARD_HTTP_OUTBOUND,
            "server": "127.0.0.1",
            "server_port": board_http_port()
        }),
        json!({ "type": "direct", "tag": DIRECT_OUTBOUND }),
    ];
    if udp_relay_enabled {
        outbounds.insert(
            1,
            json!({
                "type": "socks",
                "tag": BOARD_SOCKS_OUTBOUND,
                "server": "127.0.0.1",
                "server_port": udp_relay_port,
                "version": "5",
                "udp_over_tcp": false
            }),
        );
    }

    json!({
        "log": { "level": "warn" },
        "dns": build_dns_config(split_tunnel, split_active),
        "inbounds": [
            {
                "type": "tun",
                "tag": "tun-in",
                "address": [TUN_IPV4_PREFIX],
                "mtu": mtu,
                "auto_route": true,
                "strict_route": true,
                "stack": "system"
            },
            {
                "type": "direct",
                "tag": DNS_INBOUND_TAG,
                "listen": LOCAL_DNS_LISTEN,
                "listen_port": DNS_LISTEN_PORT,
                "network": "udp"
            }
        ],
        "outbounds": outbounds,
        "route": {
            "auto_detect_interface": true,
            "default_domain_resolver": "board-dns",
            "rules": route_rules,
            "final": final_outbound
        }
    })
}

fn singbox_udp_allowlist_routes(outbound: &str) -> Vec<serde_json::Value> {
    vec![
        json!({
            "domain_suffix": [
                "discord.com",
                "discord.gg",
                "discord.media",
                "discordapp.com",
                "discordapp.net",
                "discord.co",
                "discord.status",
                "discordcdn.com",
                "discord.dev"
            ],
            "network": "udp",
            "outbound": outbound
        }),
        json!({
            "network": "udp",
            "port_range": ["3478:3478", "5349:5349", "50000:65535"],
            "outbound": outbound
        }),
    ]
}

/// Reject BitTorrent protocol sniffing in full VPN mode (not split-tunnel direct).
pub fn p2p_reject_route_rules(full_vpn: bool) -> Vec<serde_json::Value> {
    if full_vpn {
        vec![json!({
            "protocol": "bittorrent",
            "action": "reject",
            "method": "default"
        })]
    } else {
        vec![]
    }
}

/// Validate sing-box config before starting TUN (fail-fast).
pub fn check_singbox_config(singbox_bin: &Path, config: &serde_json::Value) -> Result<(), String> {
    let tmp = std::env::temp_dir().join("pirate-singbox-check.json");
    std::fs::write(&tmp, serde_json::to_string(config).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let out = std::process::Command::new(singbox_bin)
        .arg("check")
        .arg("-c")
        .arg(&tmp)
        .output()
        .map_err(|e| format!("sing-box check failed to run ({}): {e}", singbox_bin.display()))?;
    let _ = std::fs::remove_file(&tmp);
    if out.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    Err(format!(
        "sing-box config check failed: {}",
        if !stderr.trim().is_empty() {
            stderr.trim().to_string()
        } else {
            stdout.trim().to_string()
        }
    ))
}

async fn wait_tcp_listener(port: u16, label: &str, timeout: Duration) -> Result<(), String> {
    let addr = format!("127.0.0.1:{port}");
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline {
        if tokio::net::TcpStream::connect(&addr).await.is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(50)).await;
    }
    Err(format!("{label} did not start on {addr}"))
}

#[cfg(target_os = "macos")]
use crate::system_dns;

async fn spawn_singbox(singbox_bin: &Path, config_path: &Path) -> Result<Child, String> {
    let child = tokio::process::Command::new(singbox_bin)
        .arg("run")
        .arg("-c")
        .arg(config_path)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("failed to start sing-box ({}): {e}", singbox_bin.display()))?;
    Ok(child)
}

/// Run sing-box TUN + internal board CONNECT proxy (default `pirate-vpn board` mode).
pub async fn run_singbox_tunnel(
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
    require_tun_privileges()?;
    raise_nofile_limit();

    let grpc_endpoint = resolve_board_endpoint(grpc_endpoint).await?;
    let strict_tls = {
        let snap = settings.read();
        strict_tls_enabled(&snap.data.global)
    };
    let (board_cfg, board_id_resolved, singbox_bin, mtu) = {
        let snap = settings.read();
        let bin = resolve_singbox_binary(&snap.data.global)?;
        let mtu = snap.data.global.singbox_tun_mtu.unwrap_or(DEFAULT_MTU);
        let (board_cfg, id) = board::board_config_for_id(&snap, board_id);
        enforce_quic_tls_policy(&board_cfg, strict_tls)?;
        (board_cfg, id, bin, mtu)
    };

    let (pinned_ep, pinned_board_cfg) = pin_grpc_endpoint(&grpc_endpoint, &board_cfg).await?;

    let (grpc_transport_ep, grpc_transport_board) = warm_grpc_channel_with_fallback(
        &pool,
        &pinned_ep,
        &pinned_board_cfg,
        sk,
        project_id,
        default_warm_timeout(),
    )
    .await?;

    {
        let mut snap = settings.write();
        let cfg = snap
            .data
            .boards
            .entry(board_id_resolved.clone())
            .or_insert_with(|| grpc_transport_board.clone());
        cfg.url = grpc_transport_board.url.clone();
        cfg.grpc_tls_sni = grpc_transport_board.grpc_tls_sni.clone();
        cfg.grpc_direct_tls_port = grpc_transport_board.grpc_direct_tls_port;
        cfg.grpc_bypass_ip = grpc_transport_board.grpc_bypass_ip.clone();
        if cfg.max_concurrent_tunnels.is_none() {
            cfg.max_concurrent_tunnels = Some(singbox_max_tunnels());
        }
    }

    let route_rules = {
        let snap = settings.read();
        if snap.data.global.fail_closed {
            None
        } else {
            snap.compiled_default_rules.clone()
        }
    };
    let (udp_relay_enabled, udp_relay_mode, udp_relay_port) = {
        let snap = settings.read();
        (
            snap.data.global.udp_relay_enabled,
            snap.data.global.udp_relay_mode.clone(),
            snap.data
                .global
                .udp_relay_port
                .unwrap_or(crate::udp_relay::DEFAULT_UDP_RELAY_PORT),
        )
    };
    let config_doc = build_singbox_config(
        dns_upstream,
        mtu,
        Some(&grpc_transport_ep),
        route_rules.as_ref(),
        udp_relay_enabled,
        &udp_relay_mode,
        udp_relay_port,
    );
    for cidr in singbox_direct_bypass_cidrs(
        Some(&grpc_transport_ep),
        grpc_transport_board.grpc_bypass_ip.as_deref(),
        grpc_transport_board.grpc_connect_ips.as_deref().unwrap_or(&[]),
    ) {
        if cidr != "127.0.0.0/8" {
            eprintln!("pirate-vpn board sing-box: direct route {cidr} (gRPC hairpin bypass)");
        }
    }
    if route_rules
        .as_ref()
        .map(CompiledDefaultRules::our_has_rules)
        .unwrap_or(false)
    {
        eprintln!(
            "pirate-vpn board sing-box: split-tunnel active (final=direct, board-http for _our/_block only)"
        );
    } else if route_rules
        .as_ref()
        .is_some_and(|r| !r.pass_route.is_empty())
    {
        eprintln!(
            "pirate-vpn board sing-box: full VPN (final=board-http, _pass → direct in sing-box)"
        );
    }
    eprintln!(
        "pirate-vpn board sing-box: {}",
        board::board_transport_log_line(&grpc_transport_board)
    );
    check_singbox_config(&singbox_bin, &config_doc)?;
    let config_path = singbox_config_path()?;
    let config_json = serde_json::to_string_pretty(&config_doc)?;
    std::fs::write(&config_path, config_json).map_err(|e| {
        format!(
            "write sing-box config {}: {e}",
            config_path.display()
        )
    })?;

    eprintln!(
        "pirate-vpn board sing-box: {} (config {})",
        singbox_bin.display(),
        config_path.display()
    );
    eprintln!("pirate-vpn board sing-box: internal CONNECT proxy {INTERNAL_PROXY} → gRPC");
    eprintln!(
        "pirate-vpn board sing-box: DNS relay 127.0.0.1:{DNS_RELAY_PORT} → gRPC → {dns_upstream}"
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
    let grpc_ep = grpc_transport_ep.clone();
    let conn_url = connection_url.to_string();
    let sk_board = sk.clone();
    let project = project_id.to_string();
    let board_id_s = board_id_resolved.clone();
    let tok = session_token_cli.map(|s| s.to_string());
    let trace_board = trace.clone();
    let allowlist_board = allowlist.clone();
    let dns_upstream_s = dns_upstream.to_string();

    let board_handle = tokio::spawn(async move {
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

    let pool_dns = Arc::new(ConnectionManager::new_with_channels(
        dns_relay::dns_max_concurrent_tunnels(),
        1,
    ));

    wait_tcp_listener(board_http_port(), "internal board proxy", Duration::from_secs(15)).await?;

    warm_grpc_channel(
        &pool_dns,
        &grpc_transport_ep,
        &grpc_transport_board,
        sk,
        project_id,
        default_warm_timeout(),
    )
    .await?;
    dns_relay::bootstrap_dns_tunnel_grpc(
        &grpc_transport_ep,
        connection_url,
        &grpc_transport_board,
        &board_id_resolved,
        sk,
        project_id,
        pool_dns.clone(),
        session_token_cli,
        dns_upstream,
    )
    .await?;

    let pinned_board_dns = grpc_transport_board.clone();
    let pool_dns_spawn = pool_dns.clone();
    let grpc_ep_dns = grpc_transport_ep.clone();
    let conn_url_dns = connection_url.to_string();
    let sk_dns = sk.clone();
    let project_dns = project_id.to_string();
    let board_id_dns = board_id_resolved.clone();
    let tok_dns = session_token_cli.map(|s| s.to_string());

    let dns_relay_handle = tokio::spawn(async move {
        if let Err(e) = dns_relay::run_dns_relay(
            &grpc_ep_dns,
            &conn_url_dns,
            &pinned_board_dns,
            &board_id_dns,
            &sk_dns,
            &project_dns,
            pool_dns_spawn,
            tok_dns.as_deref(),
            &dns_upstream_s,
        )
        .await
        {
            eprintln!("internal dns relay stopped: {e}");
        }
    });

    let udp_relay_handle = if udp_relay_enabled {
        let pool_udp = Arc::new(ConnectionManager::new_with_channels(
            crate::udp_relay::udp_max_concurrent_tunnels(),
            1,
        ));
        warm_grpc_channel(
            &pool_udp,
            &grpc_transport_ep,
            &grpc_transport_board,
            sk,
            project_id,
            default_warm_timeout(),
        )
        .await?;
        let grpc_ep_udp = grpc_transport_ep.clone();
        let conn_url_udp = connection_url.to_string();
        let board_id_udp = board_id_resolved.clone();
        let sk_udp = sk.clone();
        let project_udp = project_id.to_string();
        let tok_udp = session_token_cli.map(|s| s.to_string());
        let settings_udp = settings.clone();
        let handle = tokio::spawn(async move {
            let board_cfg = {
                let snap = settings_udp.read();
                board::board_config_for_id(&snap, &board_id_udp).0
            };
            if let Err(e) = crate::udp_relay::run_udp_relay(
                udp_relay_port,
                &grpc_ep_udp,
                &conn_url_udp,
                &board_cfg,
                &board_id_udp,
                &sk_udp,
                &project_udp,
                pool_udp,
                tok_udp.as_deref(),
            )
            .await
            {
                eprintln!("internal UDP relay stopped: {e}");
            }
        });
        wait_tcp_listener(udp_relay_port, "UDP relay SOCKS", Duration::from_secs(15)).await?;
        Some(handle)
    } else {
        None
    };

    wait_tcp_listener(DNS_RELAY_PORT, "internal dns relay", Duration::from_secs(15)).await?;

    #[cfg(target_os = "macos")]
    let _macos_dns = system_dns::apply_tun_dns(LOCAL_DNS_LISTEN)?;

    let mut singbox_child = spawn_singbox(&singbox_bin, &config_path).await?;
    eprintln!("pirate-vpn board sing-box active (TUN auto-route; Ctrl+C to stop)");

    tokio::select! {
        status = singbox_child.wait() => {
            board_handle.abort();
            dns_relay_handle.abort();
            if let Some(h) = udp_relay_handle {
                h.abort();
            }
            match status {
                Ok(s) if s.success() => {}
                Ok(s) => {
                    return Err(format!("sing-box exited with {s}").into());
                }
                Err(e) => return Err(format!("sing-box wait: {e}").into()),
            }
        }
        _ = signal::ctrl_c() => {
            eprintln!("pirate-vpn board sing-box: stopping…");
            let _ = singbox_child.kill().await;
            board_handle.abort();
            dns_relay_handle.abort();
            if let Some(h) = udp_relay_handle {
                h.abort();
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const UDP_FULL: (bool, &str, u16) = (true, "full", crate::udp_relay::DEFAULT_UDP_RELAY_PORT);
    const UDP_OFF: (bool, &str, u16) = (false, "full", crate::udp_relay::DEFAULT_UDP_RELAY_PORT);

    fn cfg(
        dns: &str,
        mtu: u16,
        ep: Option<&str>,
        split: Option<&CompiledDefaultRules>,
        udp: (bool, &str, u16),
    ) -> serde_json::Value {
        build_singbox_config(dns, mtu, ep, split, udp.0, udp.1, udp.2)
    }

    #[test]
    fn build_singbox_config_uses_local_dns_relay() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        let dns_servers = cfg["dns"]["servers"].as_array().unwrap();
        let board_dns = &dns_servers[0];
        assert_eq!(board_dns["type"], "tcp");
        assert_eq!(board_dns["server"], LOCAL_DNS_LISTEN);
        assert_eq!(board_dns["server_port"], DNS_RELAY_PORT);
        assert!(board_dns.get("detour").is_none());
    }

    #[test]
    fn build_singbox_config_dns_cache() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        assert_eq!(cfg["dns"]["cache_capacity"], 4096);
    }

    #[test]
    fn build_singbox_config_rejects_noisy_dns() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        let rules = cfg["dns"]["rules"].as_array().unwrap();
        let has_wpad_reject = rules.iter().any(|r| {
            r.get("domain").and_then(|d| d.as_array())
                .map(|a| a.iter().any(|v| v == "wpad"))
                .unwrap_or(false)
                && r.get("action").and_then(|v| v.as_str()) == Some("reject")
        });
        assert!(has_wpad_reject);
        let has_svcb_reject = rules.iter().any(|r| {
            r.get("query_type").is_some()
                && r.get("action").and_then(|v| v.as_str()) == Some("reject")
        });
        assert!(has_svcb_reject);
    }

    #[test]
    fn build_singbox_config_dns_servers_use_type_not_legacy_address() {
        let cfg = cfg("", DEFAULT_MTU, None, None, UDP_FULL);
        for server in cfg["dns"]["servers"].as_array().unwrap() {
            assert!(server.get("type").is_some());
            assert!(server.get("address").is_none());
        }
    }

    #[test]
    fn build_singbox_config_has_dns_inbound() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        let inbounds = cfg["inbounds"].as_array().unwrap();
        let dns_in = inbounds.iter().find(|i| i["tag"] == DNS_INBOUND_TAG).unwrap();
        assert_eq!(dns_in["type"], "direct");
        assert_eq!(dns_in["listen"], LOCAL_DNS_LISTEN);
        assert_eq!(dns_in["listen_port"], DNS_LISTEN_PORT);
        assert_eq!(dns_in["network"], "udp");
    }

    #[test]
    fn build_singbox_config_hijacks_dns_before_private_direct() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        let rules = cfg["route"]["rules"].as_array().unwrap();
        let first = &rules[0];
        assert_eq!(first["inbound"], DNS_INBOUND_TAG);
        assert_eq!(first["action"], "hijack-dns");
        let second = &rules[1];
        assert_eq!(second["port"][0], 53);
        assert_eq!(second["action"], "hijack-dns");
        let private_idx = rules
            .iter()
            .position(|r| r.get("ip_is_private").and_then(|v| v.as_bool()) == Some(true))
            .unwrap();
        assert!(private_idx > 1);
    }

    #[test]
    fn build_singbox_config_rejects_non_dns_udp_when_disabled() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_OFF);
        let rules = cfg["route"]["rules"].as_array().unwrap();
        let has_udp_reject = rules.iter().any(|r| {
            r.get("network").and_then(|v| v.as_str()) == Some("udp")
                && r.get("action").and_then(|v| v.as_str()) == Some("reject")
                && r.get("port_range").is_some()
        });
        assert!(has_udp_reject);
    }

    #[test]
    fn build_singbox_config_routes_full_udp_to_socks() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        let rules = cfg["route"]["rules"].as_array().unwrap();
        let has_udp_socks = rules.iter().any(|r| {
            r.get("network").and_then(|v| v.as_str()) == Some("udp")
                && r.get("outbound").and_then(|v| v.as_str()) == Some(BOARD_SOCKS_OUTBOUND)
        });
        assert!(has_udp_socks);
        let outbounds = cfg["outbounds"].as_array().unwrap();
        assert!(outbounds.iter().any(|o| o["tag"] == BOARD_SOCKS_OUTBOUND));
    }

    #[test]
    fn build_singbox_config_dns_ipv4_only() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        assert_eq!(cfg["dns"]["strategy"], "ipv4_only");
    }

    #[test]
    fn build_singbox_config_rejects_ptr_and_mdns() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        let rules = cfg["dns"]["rules"].as_array().unwrap();
        let has_ptr_reject = rules.iter().any(|r| {
            r.get("query_type")
                .and_then(|q| q.as_array())
                .map(|a| a.iter().any(|v| v == "PTR"))
                .unwrap_or(false)
                && r.get("action").and_then(|v| v.as_str()) == Some("reject")
        });
        assert!(has_ptr_reject);
        let has_dns_sd_reject = rules.iter().any(|r| {
            r.get("domain_keyword")
                .and_then(|q| q.as_array())
                .map(|a| a.iter().any(|v| v == "_dns-sd"))
                .unwrap_or(false)
                && r.get("action").and_then(|v| v.as_str()) == Some("reject")
        });
        assert!(has_dns_sd_reject);
        assert!(cfg["dns"]["servers"].as_array().unwrap().len() == 1);
    }

    #[test]
    fn build_singbox_config_uses_board_dns_resolver() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        assert_eq!(cfg["route"]["default_domain_resolver"], "board-dns");
    }

    #[test]
    fn build_singbox_config_direct_bypass_grpc_and_loopback() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, Some("https://94.241.172.100:50051"), None, UDP_FULL);
        let rules = cfg["route"]["rules"].as_array().unwrap();
        let bypass = rules
            .iter()
            .find(|r| {
                r.get("ip_cidr").is_some() && r.get("outbound") == Some(&json!(DIRECT_OUTBOUND))
            })
            .expect("direct bypass rule");
        let cidrs: Vec<&str> = bypass["ip_cidr"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(cidrs.contains(&"127.0.0.0/8"));
        assert!(cidrs.contains(&"94.241.172.100/32"));
    }

    #[test]
    fn build_singbox_config_split_pass_dns_local() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, Some(&rules), UDP_FULL);
        let servers = cfg["dns"]["servers"].as_array().unwrap();
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[1]["type"], "udp");
        assert_eq!(servers[1]["tag"], PASS_DNS_TAG);
        assert!(servers[1].get("detour").is_none());
        let dns_rules = cfg["dns"]["rules"].as_array().unwrap();
        assert!(dns_rules.iter().any(|r| {
            r.get("server") == Some(&json!(PASS_DNS_TAG))
                && r.get("domain_suffix")
                    .and_then(|v| v.as_array())
                    .map(|a| a.iter().any(|s| s == ".ru"))
                    .unwrap_or(false)
        }));
        assert_eq!(cfg["dns"]["final"], "board-dns");
    }

    #[test]
    fn build_singbox_config_full_vpn_pass_direct() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, Some(&rules), UDP_FULL);
        assert_eq!(cfg["route"]["final"], BOARD_HTTP_OUTBOUND);
        let route_rules = cfg["route"]["rules"].as_array().unwrap();
        let pass_rule = route_rules
            .iter()
            .find(|r| {
                r.get("outbound") == Some(&json!(DIRECT_OUTBOUND))
                    && r.get("domain_suffix").is_some()
            })
            .expect("pass route to direct");
        let suffixes: Vec<String> = pass_rule
            .get("domain_suffix")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        assert!(suffixes.iter().any(|s| s == ".ru"));
    }

    #[test]
    fn build_singbox_config_split_tunnel_final_direct() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, Some(&rules), UDP_FULL);
        assert_eq!(cfg["route"]["final"], DIRECT_OUTBOUND);
        let route_rules = cfg["route"]["rules"].as_array().unwrap();
        let board_rules: Vec<_> = route_rules
            .iter()
            .filter(|r| r.get("outbound") == Some(&json!(BOARD_HTTP_OUTBOUND)))
            .collect();
        assert!(!board_rules.is_empty());
        let our_rule = &board_rules[0];
        let ip_cidrs: Vec<String> = our_rule
            .get("ip_cidr")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        assert!(ip_cidrs.iter().any(|c| c == "142.250.0.0/15"));
    }

    #[test]
    fn full_vpn_rejects_bittorrent_after_sniff() {
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, None, UDP_FULL);
        let route_rules = cfg["route"]["rules"].as_array().unwrap();
        let sniff_idx = route_rules
            .iter()
            .position(|r| r.get("action") == Some(&json!("sniff")))
            .expect("sniff rule");
        let bt = &route_rules[sniff_idx + 1];
        assert_eq!(bt["protocol"], "bittorrent");
        assert_eq!(bt["action"], "reject");
    }

    #[test]
    fn split_tunnel_skips_bittorrent_reject() {
        use crate::default_rules::{compile_default_rules, DefaultRulesPaths};

        let paths = DefaultRulesPaths {
            block_json: Some("@anti-adw".into()),
            pass_json: Some("@ru-full".into()),
            our_json: Some("@ru-block-domain".into()),
            ..Default::default()
        };
        let rules = compile_default_rules(&paths, std::path::Path::new("/tmp"))
            .unwrap()
            .unwrap();
        let cfg = cfg("1.1.1.1", DEFAULT_MTU, None, Some(&rules), UDP_FULL);
        let route_rules = cfg["route"]["rules"].as_array().unwrap();
        assert!(
            !route_rules
                .iter()
                .any(|r| r.get("protocol") == Some(&json!("bittorrent")))
        );
    }

    #[test]
    fn p2p_reject_route_rules_full_vpn_only() {
        assert_eq!(p2p_reject_route_rules(true).len(), 1);
        assert!(p2p_reject_route_rules(false).is_empty());
    }
}
