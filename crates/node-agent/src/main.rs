mod control;
mod forward_mgr;
mod kernel_mgr;
mod probe;
mod sni_mux;
mod stats;

use anyhow::{bail, Result};
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Ensure rustls has a crypto provider installed before any TLS/WSS connection
    let _ = rustls::crypto::ring::default_provider().install_default();

    let mut server = std::env::var("PANEL_SERVER").unwrap_or_default();
    let mut token = std::env::var("PANEL_TOKEN").unwrap_or_default();
    let mut probe_token = std::env::var("PROBE_TOKEN").ok().filter(|s| !s.is_empty());
    let mut data_dir =
        PathBuf::from(std::env::var("AGENT_DATA_DIR").unwrap_or_else(|_| "./agent-data".into()));
    let mut interval = 1u64;
    let mut insecure = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--server" => server = args.next().unwrap_or_default(),
            "--token" => token = args.next().unwrap_or_default(),
            "--probe-token" => probe_token = args.next(),
            "--data-dir" => {
                if let Some(p) = args.next() {
                    data_dir = PathBuf::from(p);
                }
            }
            "--interval" => {
                if let Some(v) = args.next() {
                    interval = v.parse().unwrap_or(1);
                }
            }
            "--insecure" => insecure = true,
            _ => {}
        }
    }

    if server.is_empty() || token.is_empty() {
        bail!("usage: node-agent --server <url> --token <agent_token> [--probe-token <token>] [--data-dir <path>] [--insecure]");
    }
    std::fs::create_dir_all(&data_dir)?;

    tracing::info!("node-agent starting (data_dir={:?})", data_dir);

    let ctrl_fut = control::run_control_loop(server.clone(), token, data_dir, insecure);
    if let Some(ptok) = probe_token {
        let probe_fut = probe::run_probe_loop(server, ptok, interval, insecure);
        tokio::join!(ctrl_fut, probe_fut);
    } else {
        ctrl_fut.await;
    }
    Ok(())
}
