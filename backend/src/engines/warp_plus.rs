use crate::config::{AppPaths, OFFICIAL_CF_ENDPOINTS};
use crate::engines::process::ManagedChild;
use crate::error::{AppError, AppResult};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tracing::info;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum WarpMode {
    Standard,
    Gool,
    Psiphon,
}

impl std::fmt::Display for WarpMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WarpMode::Standard => write!(f, "standard"),
            WarpMode::Gool => write!(f, "gool"),
            WarpMode::Psiphon => write!(f, "psiphon"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "UPPERCASE")]
pub enum WarpCountry {
    Us,
    De,
    Nl,
    Uk,
}

impl WarpCountry {
    pub fn code(&self) -> &'static str {
        match self {
            WarpCountry::Us => "US",
            WarpCountry::De => "DE",
            WarpCountry::Nl => "NL",
            WarpCountry::Uk => "GB", // Psiphon country code for UK is GB in warp-plus; verified via --help
        }
    }
}

#[derive(Debug, Clone)]
pub struct WarpPlusConfig {
    pub mode: WarpMode,
    pub country: WarpCountry,
    pub bind_port: u16,
    pub scan: bool,
    pub endpoint: Option<String>,
    pub startup_timeout_secs: u64,
}

/// Builds CLI arguments strictly in local SOCKS5 mode (no TUN) for `warp-plus v1.2.6`.
/// Flags are verified against `warp-plus --help` after bootstrap.
pub fn build_warp_plus_args(paths: &AppPaths, cfg: &WarpPlusConfig, help_text: &str) -> Vec<String> {
    let mut args = Vec::new();
    let bind_addr = format!("127.0.0.1:{}", cfg.bind_port);

    // Local SOCKS5 bind (no TUN!)
    if help_text.contains("--bind") {
        args.push("--bind".into());
        args.push(bind_addr);
    } else {
        args.push("-b".into());
        args.push(bind_addr);
    }

    // Cache directory inside runtime dir
    if help_text.contains("--cache-dir") {
        args.push("--cache-dir".into());
        args.push(paths.runtime_dir.join("warp-plus-cache").to_string_lossy().to_string());
    }

    // Endpoint prioritization: explicit endpoint, or first official Cloudflare endpoint if not scanning
    if cfg.scan && help_text.contains("--scan") {
        args.push("--scan".into());
    } else {
        let ep = cfg
            .endpoint
            .as_deref()
            .unwrap_or(OFFICIAL_CF_ENDPOINTS[0]);
        if help_text.contains("--endpoint") {
            args.push("--endpoint".into());
            args.push(ep.into());
        } else {
            args.push("-e".into());
            args.push(ep.into());
        }
    }

    match cfg.mode {
        WarpMode::Standard => {}
        WarpMode::Gool => {
            if help_text.contains("--gool") {
                args.push("--gool".into());
            }
        }
        WarpMode::Psiphon => {
            if help_text.contains("--cfon") {
                args.push("--cfon".into());
            }
            if help_text.contains("--country") {
                args.push("--country".into());
                args.push(cfg.country.code().into());
            }
        }
    }

    args
}

pub struct WarpPlusRunner {
    child: Option<ManagedChild>,
    pub bind_port: u16,
}

impl WarpPlusRunner {
    pub async fn start(
        paths: &AppPaths,
        warp_plus_exe: &Path,
        cfg: &WarpPlusConfig,
    ) -> AppResult<Self> {
        let help_output = std::process::Command::new(warp_plus_exe)
            .arg("--help")
            .output()
            .map_err(|e| AppError::Engine(format!("Failed to inspect warp-plus --help: {}", e)))?;
        let help_text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&help_output.stdout),
            String::from_utf8_lossy(&help_output.stderr)
        );

        let args = build_warp_plus_args(paths, cfg, &help_text);
        info!("Starting warp-plus (SOCKS5 only): {} {:?}", warp_plus_exe.display(), args);

        let mut child = ManagedChild::spawn("warp-plus", warp_plus_exe, &args)?;
        let addr: SocketAddr = format!("127.0.0.1:{}", cfg.bind_port).parse().unwrap();
        let timeout = Duration::from_secs(cfg.startup_timeout_secs.max(10));
        child.wait_tcp_ready_or_exit(addr, timeout).await?;

        Ok(Self {
            child: Some(child),
            bind_port: cfg.bind_port,
        })
    }

    pub fn socks_url(&self) -> String {
        format!("socks5h://127.0.0.1:{}", self.bind_port)
    }

    pub async fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            c.stop().await;
        }
    }
}
