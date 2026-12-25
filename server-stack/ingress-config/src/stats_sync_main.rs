//! One-shot ingress traffic sync: sing-box Clash API → `grpc_proxy_session`.

use clap::Parser;
use ingress_config::ingress_stats::{run_sync_once, IngressStatsSyncOptions};
use tracing::info;

#[derive(Parser, Debug)]
#[command(name = "ingress-stats-sync")]
struct Args {
    #[arg(long, env = "DATABASE_URL")]
    database_url: Option<String>,
    #[arg(long, env = "INGRESS_STATS_STATE_PATH")]
    state_path: Option<std::path::PathBuf>,
    #[arg(long, env = "INGRESS_OUTPUT")]
    singbox_output: Option<std::path::PathBuf>,
    #[arg(long, env = "INGRESS_RELOAD_CMD")]
    reload_cmd: Option<String>,
    /// Run continuously with this interval (seconds). Default: single run (`--once` via systemd).
    #[arg(long, env = "INGRESS_STATS_INTERVAL_SEC")]
    interval_sec: Option<u64>,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let mut opts = IngressStatsSyncOptions::from_env();
    if let Some(url) = args.database_url.filter(|s| !s.trim().is_empty()) {
        opts.database_url = url;
    }
    if let Some(p) = args.state_path {
        opts.state_path = p;
    }
    if let Some(p) = args.singbox_output {
        opts.singbox_output = p;
    }
    if let Some(cmd) = args.reload_cmd {
        opts.reload_cmd = if cmd.trim().is_empty() {
            None
        } else {
            Some(cmd)
        };
    }

    let interval = args.interval_sec.filter(|&s| s > 0);
    if let Some(secs) = interval {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(secs));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        tick.tick().await;
        loop {
            if let Err(e) = run_sync_once(&opts).await {
                tracing::warn!(%e, "ingress stats sync failed");
            }
            tick.tick().await;
        }
    } else {
        run_sync_once(&opts).await?;
        info!("ingress stats sync completed");
    }
    Ok(())
}
