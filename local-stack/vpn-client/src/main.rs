//! VPN-only CLI: `pirate-vpn auth` + `pirate-vpn board`.

use clap::{Args, CommandFactory, Parser, Subcommand};
use deploy_auth::{load_identity, pubkey_b64_url};
use std::path::PathBuf;
use vpn_client::{
    auth_vpn,
    board,
    bootstrap_apply,
    config::{
        explain_pairing_mismatch, identity_path, load_connection, load_or_create_identity,
        normalize_endpoint, settings_path, use_signed_requests,
    },
    connection_manager::ConnectionManager,
    settings,
};

const DEFAULT_PROJECT: &str = "default";

#[derive(Args, Debug, Clone)]
struct TestProxyRunArgs {
    #[arg(long)]
    speed: bool,
    #[arg(long = "max-connect")]
    max_connect: bool,
    #[arg(long, default_value = "http://127.0.0.1:3128")]
    proxy: String,
    #[arg(long)]
    upstream_url: Option<String>,
    #[arg(long, default_value_t = 262144)]
    bytes: u64,
    #[arg(long, default_value_t = 60)]
    timeout: u64,
    #[arg(long, default_value_t = 128)]
    cap: u32,
    #[arg(long, default_value_t = 0.95)]
    min_success_rate: f64,
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand, Debug, Clone)]
enum TestProxySub {
    Ping {
        #[arg(long = "http-url")]
        http_url: String,
        #[arg(long, default_value = "http://127.0.0.1:3128")]
        proxy: String,
        #[arg(long, default_value_t = 262144)]
        bytes: u64,
        #[arg(long, default_value_t = 60)]
        timeout: u64,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Parser, Debug)]
#[command(
    name = "pirate-vpn",
    about = "VPN client: pair with admin bundle (`auth`), connect via sing-box TUN (`board`). Terminal-only.",
    version,
    subcommand_required = false
)]
struct Cli {
    #[arg(long = "endpoint", visible_alias = "url", global = true)]
    endpoint: Option<String>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    ShowPubkey {
        #[arg(long)]
        identity: Option<PathBuf>,
    },
    /// Restore macOS system DNS from dns-backup.json after a stuck TUN session.
    #[command(name = "restore-dns")]
    RestoreDns,
    /// Apply admin bundle `{id,url,key,auth?}` or print pubkey with `--init`.
    Auth {
        #[arg(long)]
        init: bool,
        /// `pirate-vpn-auth` JSON, file path, or `@file`.
        bundle: Option<String>,
        #[arg(long)]
        settings: Option<PathBuf>,
    },
    /// sing-box TUN (default), HTTP CONNECT proxy, or ipstack system tunnel.
    Board {
        #[arg(long, default_value = "singbox")]
        mode: String,
        #[arg(long, default_value = "127.0.0.1:3128")]
        listen: String,
        #[arg(long, default_value = "1.1.1.1")]
        dns: String,
        #[arg(long)]
        test_connect: bool,
        #[arg(long)]
        probe_json: bool,
        #[arg(long, default_value_t = 1024 * 1024)]
        probe_upload_bytes: u64,
        #[arg(long, default_value_t = 256 * 1024)]
        probe_download_bytes: u32,
        #[arg(long)]
        board: Option<String>,
        #[arg(long)]
        session_token: Option<String>,
        #[arg(long)]
        settings: Option<PathBuf>,
        /// Domain for TLS SNI / HTTP Host when `--url` uses an IP bootstrap link.
        #[arg(long = "bootstrap-host")]
        bootstrap_host: Option<String>,
    },
    #[command(name = "test-proxy", args_conflicts_with_subcommands = true)]
    TestProxy {
        #[command(subcommand)]
        sub: Option<TestProxySub>,
        #[command(flatten)]
        run: TestProxyRunArgs,
    },
    Ping {
        #[arg(long = "http-url")]
        http_url: String,
        #[arg(long, default_value_t = 262144)]
        bytes: u64,
        #[arg(long, default_value_t = 60)]
        timeout: u64,
        #[arg(long)]
        json: bool,
    },
    #[command(name = "bootstrap-apply")]
    BootstrapApply {
        #[arg(long)]
        file: Option<PathBuf>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        session_token: Option<String>,
        #[arg(long)]
        settings: Option<PathBuf>,
    },
    /// gRPC install JSON pairing only (no VPN bundle).
    Pair {
        bundle: Option<String>,
    },
}

fn resolve_endpoint_normalized(cli: &Cli) -> String {
    let raw = cli
        .endpoint
        .clone()
        .or_else(|| load_connection().map(|c| c.url))
        .unwrap_or_else(|| "http://[::1]:50051".to_string());
    normalize_endpoint(&raw)
}

fn emit_http_ping_result(
    out: &vpn_client::http_ping::HttpPingJson,
    json: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if json {
        println!("{}", serde_json::to_string(out)?);
    } else {
        vpn_client::http_ping::print_http_ping_human(out);
    }
    if !out.ok {
        std::process::exit(1);
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    let Some(command) = cli.command.as_ref() else {
        Cli::command().print_help()?;
        return Ok(());
    };

    match command {
        Commands::ShowPubkey { identity } => {
            let path = match identity {
                Some(p) => p.clone(),
                None => identity_path()
                    .ok_or("no config directory; set XDG_CONFIG_HOME or use --identity")?,
            };
            let sk = load_identity(&path)?;
            println!("{}", pubkey_b64_url(&sk));
        }
        Commands::RestoreDns => {
            let restored = vpn_client::system_dns::restore_system_dns()?;
            if restored {
                eprintln!("system DNS restored from backup");
            } else {
                eprintln!("no dns-backup.json found (nothing to restore)");
            }
        }
        Commands::Auth {
            init,
            bundle,
            settings,
        } => {
            let sk = load_or_create_identity()?;
            if *init {
                auth_vpn::run_init(&sk)?;
                return Ok(());
            }
            let Some(b) = bundle.as_deref() else {
                eprintln!("provide --init or a pirate-vpn-auth JSON bundle");
                std::process::exit(2);
            };
            let settings_path = settings
                .clone()
                .or_else(settings_path)
                .unwrap_or_else(|| PathBuf::from("settings.json"));
            auth_vpn::apply_bundle(b, &settings_path).await?;
        }
        Commands::Pair { bundle } => {
            vpn_client::connection_pair::pair_from_bundle_arg(bundle.as_deref()).await?;
        }
        Commands::Board {
            mode,
            listen,
            dns,
            test_connect,
            probe_json,
            probe_upload_bytes,
            probe_download_bytes,
            board,
            session_token,
            settings,
            bootstrap_host,
        } => {
            run_board(
                &cli,
                mode,
                listen,
                dns,
                *test_connect,
                *probe_json,
                *probe_upload_bytes,
                *probe_download_bytes,
                board,
                session_token,
                settings,
                bootstrap_host,
            )
            .await?;
        }
        Commands::Ping {
            http_url,
            bytes,
            timeout,
            json,
        } => {
            use vpn_client::http_ping::{run_http_ping, HttpPingOptions};
            let opts = HttpPingOptions {
                http_base: http_url.clone(),
                proxy_url: None,
                download_bytes: *bytes,
                timeout_secs: *timeout,
            };
            emit_http_ping_result(&run_http_ping(opts).await, *json)?;
        }
        Commands::TestProxy { sub, run } => {
            if let Some(TestProxySub::Ping {
                http_url,
                proxy,
                bytes,
                timeout,
                json,
            }) = sub
            {
                use vpn_client::http_ping::{run_http_ping, HttpPingOptions};
                let opts = HttpPingOptions {
                    http_base: http_url.clone(),
                    proxy_url: Some(proxy.clone()),
                    download_bytes: *bytes,
                    timeout_secs: *timeout,
                };
                emit_http_ping_result(&run_http_ping(opts).await, *json)?;
                return Ok(());
            }
            use vpn_client::proxy_test::{self, TestProxyOptions};
            let upstream = run
                .upstream_url
                .clone()
                .unwrap_or_else(proxy_test::default_upstream_url);
            let opts = TestProxyOptions {
                proxy_url: run.proxy.clone(),
                upstream_url: upstream,
                bytes: run.bytes,
                timeout_secs: run.timeout,
                max_connect_cap: run.cap,
                min_success_rate: run.min_success_rate,
                run_speed: run.speed,
                run_max_connect: run.max_connect,
                json: run.json,
            };
            proxy_test::run_proxy_tests(opts).await?;
        }
        Commands::BootstrapApply {
            file,
            url,
            session_token,
            settings,
        } => {
            if file.is_none() && url.is_none() {
                eprintln!("provide --file PATH or --url URL");
                std::process::exit(2);
            }
            let json =
                bootstrap_apply::load_json_from_file_or_url(file.as_deref(), url.as_deref()).await?;
            let settings_path = settings
                .clone()
                .or_else(settings_path)
                .unwrap_or_else(|| PathBuf::from("settings.json"));
            bootstrap_apply::apply_bootstrap_json(
                &json,
                session_token.as_deref(),
                &settings_path,
            )?;
            println!("Updated {}", settings_path.display());
        }
    }

    Ok(())
}

async fn run_board(
    cli: &Cli,
    mode: &str,
    listen: &str,
    dns: &str,
    test_connect: bool,
    probe_json: bool,
    probe_upload_bytes: u64,
    probe_download_bytes: u32,
    board: &Option<String>,
    session_token: &Option<String>,
    settings: &Option<PathBuf>,
    bootstrap_host: &Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    vpn_client::config::prepare_sudo_board_env();
    let settings_path = settings
        .clone()
        .or_else(settings_path)
        .unwrap_or_else(|| PathBuf::from("settings.json"));
    let raw = resolve_endpoint_normalized(cli);
    if !raw.starts_with("http://") && !raw.starts_with("https://") {
        eprintln!("URL must start with http:// or https://");
        std::process::exit(2);
    }
    let (resolved_token, resolved_board) =
        auth_vpn::resolve_board_from_vpn_url(&raw, session_token.as_deref(), board.as_deref());
    let mut session_token_eff = resolved_token.or_else(|| session_token.clone());
    let mut board_eff = resolved_board.or_else(|| board.clone());

    let grpc_raw = if bootstrap_apply::is_bootstrap_launch_url_with_host(
        &raw,
        bootstrap_host.as_deref(),
    ) {
        let fetch_opts = bootstrap_apply::BootstrapFetchOpts {
            tls_host: bootstrap_host.clone(),
        };
        let json = bootstrap_apply::load_json_with_opts(None, Some(&raw), &fetch_opts)
            .await
            .unwrap_or_else(|e| {
                eprintln!("bootstrap: {e}");
                std::process::exit(2);
            });
        if let Err(e) = bootstrap_apply::apply_bootstrap_json(
            &json,
            session_token_eff.as_deref(),
            &settings_path,
        ) {
            eprintln!("bootstrap: {e}");
            std::process::exit(2);
        }
        eprintln!("pirate-vpn board: applied bootstrap from {raw}");
        if let Some(label) = json.get("board_label").and_then(|v| v.as_str()) {
            let label = label.trim().to_string();
            if !label.is_empty() {
                board_eff = Some(label);
            }
        }
        if let Ok(file) = settings::load_settings_from_path(&settings_path) {
            if let Some(ref bid) = board_eff {
                if let Some(b) = file.boards.get(bid) {
                    session_token_eff = b.session_token.clone();
                }
            }
        }
        json.get("traffic_base")
            .or_else(|| json.get("grpc_url"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or(raw.clone())
    } else {
        raw.clone()
    };

    let url = match vpn_client::endpoint_resolve::resolve_board_endpoint(&grpc_raw).await {
        Ok(u) => u,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if !use_signed_requests(&url) {
        explain_pairing_mismatch(&url);
        eprintln!("no paired connection for this URL. Run: pirate-vpn auth '<bundle>' or pirate-vpn pair '<install-json>' first");
        std::process::exit(2);
    }
    let board_id_check = board_eff.as_deref().unwrap_or("");
    if let Err(e) =
        vpn_client::session_expiry::check_board_session_not_expired(board_id_check, &settings_path)
    {
        eprintln!("{e}");
        std::process::exit(2);
    }
    if probe_json && !test_connect {
        eprintln!("--probe-json requires --test-connect");
        std::process::exit(2);
    }
    let sk = load_or_create_identity()?;
    if test_connect {
        vpn_client::board_probe::run_board_test_connect(
            url.as_str(),
            DEFAULT_PROJECT,
            &sk,
            probe_upload_bytes,
            probe_download_bytes,
            probe_json,
        )
        .await?;
        return Ok(());
    }

    let snap = settings::init_global_settings(settings_path)?;
    let pool = std::sync::Arc::new(ConnectionManager::new(512));
    let conn_url = load_connection()
        .map(|c| c.url)
        .unwrap_or_else(|| url.clone());
    let board_id = board_eff.as_deref().unwrap_or("");
    let mode_lc = mode.trim().to_ascii_lowercase();
    match mode_lc.as_str() {
        "singbox" | "tun" | "" => {
            vpn_client::singbox_tunnel::run_singbox_tunnel(
                url.as_str(),
                conn_url.as_str(),
                &sk,
                DEFAULT_PROJECT,
                board_id,
                snap,
                pool,
                session_token_eff.as_deref(),
                None,
                dns,
            )
            .await?;
        }
        "connect" | "proxy" => {
            let allowlist = {
                let snap = snap.read();
                let cfg = &snap.data.global.auto_allowlist;
                if cfg.enabled && !snap.data.global.fail_closed {
                    Some(vpn_client::allowlist_advisor::AllowlistAdvisor::new(cfg.clone()))
                } else {
                    None
                }
            };
            board::run_board(
                listen,
                url.as_str(),
                conn_url.as_str(),
                &sk,
                DEFAULT_PROJECT,
                board_id,
                snap,
                pool,
                session_token_eff.as_deref(),
                None,
                false,
                allowlist,
            )
            .await?;
        }
        "system" | "vpn" | "ipstack" => {
            vpn_client::system_tunnel::run_system_tunnel(
                url.as_str(),
                conn_url.as_str(),
                &sk,
                DEFAULT_PROJECT,
                board_id,
                snap,
                pool,
                session_token_eff.as_deref(),
                None,
                dns,
            )
            .await?;
        }
        other => {
            eprintln!("unknown board mode {other:?}; use singbox, connect, or system");
            std::process::exit(2);
        }
    }
    Ok(())
}
