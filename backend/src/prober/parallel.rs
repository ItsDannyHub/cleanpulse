use crate::config::{AppPaths, DEFAULT_PROBE_PORT_BASE, DEFAULT_PROBE_PORT_MAX};
use crate::engines::process::ManagedChild;
use crate::engines::singbox::config_gen::build_probe_batch_config;
use crate::error::AppResult;
use crate::harvester::parser::ProxyNode;
use crate::prober::pipeline::{run_four_stage_pipeline, PipelineConfig, ProbeReport};
use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use tracing::{info, warn};
use uuid::Uuid;

fn pick_free_ports(base: u16, max: u16, count: usize) -> Vec<u16> {
    let mut ports = Vec::with_capacity(count);
    let mut port = base;
    while ports.len() < count && port <= max {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            ports.push(port);
        }
        port += 1;
    }
    ports
}

struct TempConfigGuard(std::path::PathBuf);
impl Drop for TempConfigGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Probes candidate nodes in parallel using isolated ephemeral `sing-box` batch processes
/// strictly within `19000..=19100`. Never touches port 10808 or the active proxy port.
pub async fn probe_nodes_parallel(
    paths: &AppPaths,
    sing_box_exe: &Path,
    nodes: &[ProxyNode],
    batch_size: usize,
    cfg: &PipelineConfig,
) -> AppResult<Vec<ProbeReport>> {
    probe_nodes_parallel_cancellable(paths, sing_box_exe, nodes, batch_size, cfg, None, |_, _, _| {}).await
}

pub async fn probe_nodes_parallel_cancellable<F>(
    paths: &AppPaths,
    sing_box_exe: &Path,
    nodes: &[ProxyNode],
    batch_size: usize,
    cfg: &PipelineConfig,
    cancel: Option<Arc<AtomicBool>>,
    on_progress: F,
) -> AppResult<Vec<ProbeReport>>
where
    F: Fn(usize, usize, &ProbeReport) + Send + Sync + 'static,
{
    if nodes.is_empty() {
        return Ok(Vec::new());
    }
    let total = nodes.len();
    let on_progress = Arc::new(on_progress);
    let chunk_size = batch_size.clamp(1, 32);
    let mut all_reports = Vec::with_capacity(total);
    let mut done_count = 0usize;

    for (batch_idx, chunk) in nodes.chunks(chunk_size).enumerate() {
        if let Some(c) = &cancel {
            if c.load(Ordering::Relaxed) {
                break;
            }
        }
        let ports = pick_free_ports(DEFAULT_PROBE_PORT_BASE, DEFAULT_PROBE_PORT_MAX, chunk.len());
        if ports.len() < chunk.len() {
            warn!(
                "Only {} free probe ports available in {}..={} (needed {})",
                ports.len(),
                DEFAULT_PROBE_PORT_BASE,
                DEFAULT_PROBE_PORT_MAX,
                chunk.len()
            );
        }
        let entries: Vec<(u16, &ProxyNode)> = ports.iter().copied().zip(chunk.iter()).collect();
        if entries.is_empty() {
            break;
        }
        let cfg_json = build_probe_batch_config(&entries);

        let batch_path = paths
            .runtime_dir
            .join(format!("probe-{}-{}.json", batch_idx, Uuid::new_v4()));
        std::fs::write(&batch_path, serde_json::to_string_pretty(&cfg_json)?)?;
        let _guard = TempConfigGuard(batch_path.clone());

        info!(
            "Spawning ephemeral sing-box probe batch #{} ({} nodes, ports {:?})",
            batch_idx + 1,
            entries.len(),
            ports.first().zip(ports.last())
        );

        let args = vec![
            "run".to_string(),
            "-c".to_string(),
            batch_path.to_string_lossy().to_string(),
        ];
        let mut child = ManagedChild::spawn("sing-box-probe", sing_box_exe, &args)?;
        let first_addr: SocketAddr = format!("127.0.0.1:{}", ports[0]).parse().unwrap();

        if let Err(e) = child
            .wait_tcp_ready_or_exit(first_addr, Duration::from_secs(5))
            .await
        {
            child.stop().await;
            warn!("Probe batch #{} failed to start: {}", batch_idx + 1, e);
            return Err(e);
        }

        let sem = Arc::new(Semaphore::new(entries.len().min(16)));
        let mut handles = Vec::with_capacity(entries.len());

        for (port, node) in entries {
            let sem_c = sem.clone();
            let cfg_c = cfg.clone();
            let node_c = node.clone();
            let proxy_url = format!("socks5h://127.0.0.1:{}", port);

            handles.push(tokio::spawn(async move {
                let _permit = sem_c.acquire_owned().await.ok();
                run_four_stage_pipeline(
                    &node_c.id,
                    &node_c.name,
                    node_c.protocol.as_str(),
                    node_c.udp_capable,
                    Some(&proxy_url),
                    &cfg_c,
                )
                .await
            }));
        }

        for h in handles {
            if let Ok(r) = h.await {
                done_count += 1;
                on_progress(done_count, total, &r);
                all_reports.push(r);
            }
        }

        child.stop().await;
    }

    all_reports.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(all_reports)
}
