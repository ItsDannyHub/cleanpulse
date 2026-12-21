pub mod clash_api;
pub mod config_gen;
pub mod rulesets;

use crate::config::AppPaths;
use crate::engines::process::ManagedChild;
use crate::engines::singbox::clash_api::ClashApiClient;
use crate::engines::singbox::config_gen::{
    build_active_mixed_config, build_active_tun_config, ActiveConfigParams,
};
use crate::error::{AppError, AppResult};
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tracing::info;

/// Runs `sing-box check -c <config_path>` and returns stdout/stderr on error.
pub fn check_config(sing_box_path: &Path, config_path: &Path) -> AppResult<String> {
    let output = std::process::Command::new(sing_box_path)
        .arg("check")
        .arg("-c")
        .arg(config_path)
        .output()?;

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let combined = match (stdout.is_empty(), stderr.is_empty()) {
        (true, true) => String::new(),
        (false, true) => stdout,
        (true, false) => stderr,
        (false, false) => format!("{}\n{}", stdout, stderr),
    };

    if output.status.success() {
        Ok(combined)
    } else {
        Err(AppError::Config(format!(
            "sing-box check failed (exit {}):\n{}",
            output.status, combined
        )))
    }
}

pub struct ActiveSingBox {
    child: Option<ManagedChild>,
    pub clash_api: ClashApiClient,
    pub listen_addr: String,
    pub mixed_port: u16,
    pub tun_enabled: bool,
    pub active_tag: String,
}

impl ActiveSingBox {
    pub async fn start(
        paths: &AppPaths,
        sing_box_exe: &Path,
        params: &ActiveConfigParams,
        enable_tun: bool,
        allow_tun_flag: bool,
    ) -> AppResult<Self> {
        if enable_tun && !allow_tun_flag {
            return Err(AppError::Config(
                "TUN mode is disabled by safety guardrails. Restart CleanPulse with --enable-tun to allow TUN modifications.".into(),
            ));
        }

        let cfg = if enable_tun {
            build_active_tun_config(paths, params)
        } else {
            build_active_mixed_config(paths, params)
        };

        let active_path = paths.runtime_dir.join("active.json");
        std::fs::write(&active_path, serde_json::to_string_pretty(&cfg)?)?;

        // Always validate generated config before launching sing-box.
        check_config(sing_box_exe, &active_path)?;

        let default_tag = cfg["outbounds"][0]["default"]
            .as_str()
            .unwrap_or("direct")
            .to_string();

        info!(
            "Starting active sing-box on {}:{} (tun={}, clash_api=127.0.0.1:{})",
            params.listen_addr, params.mixed_port, enable_tun, params.clash_api_port
        );

        let args = vec![
            "run".to_string(),
            "-c".to_string(),
            active_path.to_string_lossy().to_string(),
        ];
        let mut child = ManagedChild::spawn("sing-box-active", sing_box_exe, &args)?;

        let probe_host = if params.listen_addr == "0.0.0.0" {
            "127.0.0.1"
        } else {
            &params.listen_addr
        };
        let mixed_addr: SocketAddr = format!("{}:{}", probe_host, params.mixed_port)
            .parse()
            .map_err(|e| AppError::Config(format!("Invalid listen address: {}", e)))?;
        let clash_addr: SocketAddr = format!("127.0.0.1:{}", params.clash_api_port)
            .parse()
            .map_err(|e| AppError::Config(format!("Invalid clash api port: {}", e)))?;

        child
            .wait_tcp_ready_or_exit(mixed_addr, Duration::from_secs(6))
            .await?;
        child
            .wait_tcp_ready_or_exit(clash_addr, Duration::from_secs(4))
            .await?;

        let clash_api = ClashApiClient::new(params.clash_api_port, params.clash_secret.clone())?;
        let _ver = clash_api.version().await?;

        Ok(Self {
            child: Some(child),
            clash_api,
            listen_addr: params.listen_addr.clone(),
            mixed_port: params.mixed_port,
            tun_enabled: enable_tun,
            active_tag: default_tag,
        })
    }

    pub async fn switch_route(&mut self, tag: &str) -> AppResult<()> {
        self.clash_api.select_proxy("active-select", tag).await?;
        self.active_tag = tag.to_string();
        Ok(())
    }

    pub async fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            c.stop().await;
        }
    }
}
