use crate::error::{AppError, AppResult};
use crate::prober::pipeline::{run_four_stage_pipeline, PipelineConfig, ProbeReport};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Mutex;
use tracing::{info, warn};

pub const WINDSCRIBE_PROTOCOLS: &[&str] = &[
    "wireguard",
    "stealth",
    "wstunnel",
    "udp",
    "tcp",
    "ikev2",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindscribeStatus {
    pub login: String,
    pub logged_in: bool,
    pub connection: String,
    pub connected_location: Option<String>,
    pub protocol: Option<String>,
    pub ip: Option<String>,
    pub firewall: String,
    pub data_usage: Option<String>,
    pub internet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindscribeLocation {
    pub raw: String,
    pub region: String,
    pub city: String,
    pub nickname: String,
    pub connect_target: String,
    pub is_pro: bool,
    pub is_disabled: bool,
    pub is_10gbps: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindscribeOverview {
    pub available: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub status: Option<WindscribeStatus>,
    pub free_locations: Vec<WindscribeLocation>,
    pub ports: HashMap<String, Vec<u16>>,
    pub amneziawg_presets: Vec<String>,
    pub notice: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindscribeScanResult {
    pub location: String,
    pub protocol: String,
    pub port: u16,
    pub amneziawg: Option<String>,
    pub report: ProbeReport,
}

pub fn parse_status(output: &str) -> WindscribeStatus {
    let mut st = WindscribeStatus::default();
    for line in output.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        let val = v.trim().to_string();
        match key.as_str() {
            "login" => {
                st.logged_in = val.eq_ignore_ascii_case("logged in");
                st.login = val;
            }
            "connection" => {
                if let Some(rest) = val.strip_prefix("Connected to ") {
                    let clean = rest.split(" (").next().unwrap_or(rest).trim();
                    st.connected_location = Some(clean.to_string());
                }
                st.connection = val;
            }
            "protocol" => st.protocol = Some(val),
            "ip" => st.ip = Some(val),
            "firewall" => st.firewall = val,
            "data usage" => st.data_usage = Some(val),
            "internet" => st.internet = val,
            _ => {}
        }
    }
    st
}

pub fn parse_locations(output: &str, include_pro: bool) -> Vec<WindscribeLocation> {
    let mut out = Vec::new();
    for line in output.lines() {
        let raw = line.trim();
        if raw.is_empty() || raw.to_ascii_lowercase().starts_with("region") {
            continue;
        }
        let is_pro = raw.contains("(Pro)");
        let is_disabled = raw.contains("(Disabled)");
        let is_10gbps = raw.contains("(10 Gbps)");

        if is_disabled || (is_pro && !include_pro) {
            continue;
        }

        let cleaned = raw
            .replace("(Pro)", "")
            .replace("(Disabled)", "")
            .replace("(10 Gbps)", "")
            .trim()
            .to_string();

        let parts: Vec<&str> = cleaned.split(" - ").map(|s| s.trim()).collect();
        let (region, city, nickname) = match parts.as_slice() {
            [r, c, n] => (r.to_string(), c.to_string(), n.to_string()),
            [r, c] => (r.to_string(), c.to_string(), c.to_string()),
            _ => (cleaned.clone(), cleaned.clone(), cleaned.clone()),
        };

        let connect_target = nickname.clone();
        out.push(WindscribeLocation {
            raw: raw.to_string(),
            region,
            city,
            nickname,
            connect_target,
            is_pro,
            is_disabled,
            is_10gbps,
        });
    }
    out
}

pub fn parse_ports(output: &str) -> Vec<u16> {
    let mut ports = Vec::new();
    for tok in output.split(|c: char| !c.is_ascii_digit()) {
        if let Ok(p) = tok.parse::<u16>() {
            if p > 0 && !ports.contains(&p) {
                ports.push(p);
            }
        }
    }
    ports
}

pub fn parse_amneziawg(output: &str) -> Vec<String> {
    output
        .lines()
        .map(|l| l.trim())
        .filter(|l| {
            !l.is_empty()
                && !l.to_ascii_lowercase().starts_with("error")
                && !l.to_ascii_lowercase().starts_with("no ")
                && !l.to_ascii_lowercase().contains("not available")
        })
        .map(|l| l.to_string())
        .collect()
}

async fn run_ws_cmd(ws_exe: &Path, args: &[&str], timeout_secs: u64) -> AppResult<String> {
    let fut = Command::new(ws_exe).args(args).output();
    let out = tokio::time::timeout(Duration::from_secs(timeout_secs), fut)
        .await
        .map_err(|_| AppError::Engine(format!("windscribe-cli {:?} timed out after {}s", args, timeout_secs)))?
        .map_err(|e| AppError::Engine(format!("Failed to execute windscribe-cli {:?}: {}", args, e)))?;

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    if !stdout.trim().is_empty() {
        Ok(stdout)
    } else {
        Ok(stderr)
    }
}

/// Strictly read-only inspection (never calls connect/disconnect).
pub async fn inspect_windscribe(ws_exe: Option<&Path>, version: Option<String>) -> WindscribeOverview {
    let notice = "Sequential Scan — temporarily switches your system VPN tunnel (unlike parallel sing-box/warp-plus probing).".to_string();
    let Some(exe) = ws_exe else {
        return WindscribeOverview {
            available: false,
            path: None,
            version: None,
            status: None,
            free_locations: Vec::new(),
            ports: HashMap::new(),
            amneziawg_presets: Vec::new(),
            notice,
        };
    };

    let status = run_ws_cmd(exe, &["status"], 6)
        .await
        .ok()
        .map(|s| parse_status(&s));

    let free_locations = run_ws_cmd(exe, &["locations"], 8)
        .await
        .ok()
        .map(|s| parse_locations(&s, false))
        .unwrap_or_default();

    let mut ports = HashMap::new();
    for proto in WINDSCRIBE_PROTOCOLS {
        if let Ok(raw) = run_ws_cmd(exe, &["ports", proto], 5).await {
            let parsed = parse_ports(&raw);
            if !parsed.is_empty() {
                ports.insert((*proto).to_string(), parsed);
            }
        }
    }

    let amneziawg_presets = run_ws_cmd(exe, &["amneziawg"], 5)
        .await
        .ok()
        .map(|s| parse_amneziawg(&s))
        .unwrap_or_default();

    WindscribeOverview {
        available: true,
        path: Some(exe.to_string_lossy().to_string()),
        version,
        status,
        free_locations,
        ports,
        amneziawg_presets,
        notice,
    }
}

/// Connects Windscribe to a location/protocol/port. Strictly gated behind `allow_live_windscribe`.
pub async fn connect_windscribe(
    ws_exe: &Path,
    location: &str,
    protocol: &str,
    port: Option<u16>,
    allow_live_windscribe: bool,
) -> AppResult<String> {
    if !allow_live_windscribe {
        return Err(AppError::Config(
            "Live Windscribe connect/disconnect is disabled by safety guardrails. Restart CleanPulse with --live-windscribe to enable it.".into(),
        ));
    }
    let proto_arg = match port {
        Some(p) => format!("{}:{}", protocol, p),
        None => protocol.to_string(),
    };
    run_ws_cmd(ws_exe, &["connect", location, &proto_arg], 25).await
}

/// Disconnects Windscribe. Strictly gated behind `allow_live_windscribe`.
pub async fn disconnect_windscribe(ws_exe: &Path, allow_live_windscribe: bool) -> AppResult<String> {
    if !allow_live_windscribe {
        return Err(AppError::Config(
            "Live Windscribe connect/disconnect is disabled by safety guardrails. Restart CleanPulse with --live-windscribe to enable it.".into(),
        ));
    }
    run_ws_cmd(ws_exe, &["disconnect"], 12).await
}

#[derive(Debug, Clone)]
pub struct WindscribeScanPlan {
    pub locations: Vec<String>,
    pub protocols: Vec<String>,
    pub max_ports_per_proto: usize,
    pub amneziawg_preset: Option<String>,
}

/// Sequentially tests selected Windscribe (location, protocol, port) combos under an exclusive tunnel mutex,
/// records prior state, supports clean mid-scan cancellation, waits for routing/DNS settlement,
/// and restores prior connection (or disconnects safely) on finish/cancel.
pub async fn run_sequential_scan<F>(
    ws_exe: &Path,
    plan: &WindscribeScanPlan,
    pcfg: &PipelineConfig,
    tunnel_lock: Arc<Mutex<()>>,
    cancel: Arc<AtomicBool>,
    allow_live_windscribe: bool,
    on_progress: F,
) -> AppResult<Vec<WindscribeScanResult>>
where
    F: Fn(usize, usize, &str, &str, u16, &str, Option<&WindscribeScanResult>) + Send + Sync,
{
    if !allow_live_windscribe {
        return Err(AppError::Config(
            "Live Windscribe scanning is disabled by safety guardrails. Restart CleanPulse with --live-windscribe to enable it.".into(),
        ));
    }

    let _guard = tunnel_lock.lock().await;
    cancel.store(false, Ordering::Relaxed);

    // Record prior state so we can restore it after scan/cancel.
    let prior_status = run_ws_cmd(ws_exe, &["status"], 6)
        .await
        .ok()
        .map(|s| parse_status(&s));

    // Dynamically enumerate ports for each requested protocol.
    let mut combos: Vec<(String, String, u16)> = Vec::new();
    for proto in &plan.protocols {
        let ports = match run_ws_cmd(ws_exe, &["ports", proto], 6).await {
            Ok(raw) => parse_ports(&raw),
            Err(_) => Vec::new(),
        };
        let cap = plan.max_ports_per_proto.max(1);
        for loc in &plan.locations {
            for port in ports.iter().take(cap) {
                combos.push((loc.clone(), proto.clone(), *port));
            }
        }
    }

    let total = combos.len();
    let mut results = Vec::new();

    for (idx, (loc, proto, port)) in combos.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            info!("Windscribe sequential scan cancelled at {}/{}", idx, total);
            break;
        }

        on_progress(idx + 1, total, loc, proto, *port, "connecting", None);
        if let Err(e) = connect_windscribe(ws_exe, loc, proto, Some(*port), true).await {
            warn!("Windscribe connect {} {}:{} failed: {}", loc, proto, port, e);
            on_progress(idx + 1, total, loc, proto, *port, "connect_failed", None);
            continue;
        }

        // Wait briefly for routing table and DNS settlement after tunnel switch.
        tokio::time::sleep(Duration::from_secs(2)).await;

        let report = run_four_stage_pipeline(
            &format!("ws::{}::{}:{}", loc, proto, port),
            &format!("Windscribe {} ({}:{})", loc, proto, port),
            proto,
            proto == "wireguard" || proto == "udp" || proto == "ikev2",
            None,
            pcfg,
        )
        .await;

        let item = WindscribeScanResult {
            location: loc.clone(),
            protocol: proto.clone(),
            port: *port,
            amneziawg: plan.amneziawg_preset.clone(),
            report,
        };
        on_progress(idx + 1, total, loc, proto, *port, "scored", Some(&item));
        results.push(item);
    }

    // Restore prior connection or safely disconnect.
    if let Some(prior) = prior_status {
        if let Some(prior_loc) = prior.connected_location {
            let prior_proto = prior
                .protocol
                .as_deref()
                .unwrap_or("wireguard")
                .split(':')
                .next()
                .unwrap_or("wireguard");
            info!("Restoring previous Windscribe connection: {} ({})", prior_loc, prior_proto);
            let _ = connect_windscribe(ws_exe, &prior_loc, prior_proto, None, true).await;
        } else {
            let _ = disconnect_windscribe(ws_exe, true).await;
        }
    }

    results.sort_by(|a, b| {
        b.report
            .score
            .partial_cmp(&a.report.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windscribe_status_output() {
        let raw = "\
Login:       Logged in
Connection:  Connected to Frankfurt - Castle (checking the connection)
Protocol:    wireguard:443
IP:          198.51.100.2 (VPN)
Firewall:    On
Data usage:  5.14 GB / 10.00 GB
Internet:    Available
";
        let st = parse_status(raw);
        assert!(st.logged_in);
        assert_eq!(st.connected_location.as_deref(), Some("Frankfurt - Castle"));
        assert_eq!(st.protocol.as_deref(), Some("wireguard:443"));
        assert_eq!(st.firewall, "On");
        assert_eq!(st.internet, "Available");
    }

    #[test]
    fn parses_locations_filters_pro_and_disabled() {
        let raw = "\
US Central - Atlanta - Mountain (10 Gbps)
US East - New York - Empire (Pro)
Germany - Frankfurt - Castle
Norway - Oslo - Fjord (Disabled)
Switzerland - Zurich - Alphorn
";
        let free = parse_locations(raw, false);
        assert_eq!(free.len(), 3);
        assert!(free[0].is_10gbps);
        assert_eq!(free[0].nickname, "Mountain");
        assert_eq!(free[1].nickname, "Castle");
        assert_eq!(free[2].nickname, "Alphorn");
    }

    #[test]
    fn parses_ports_and_amneziawg_presets() {
        let ports = parse_ports("443 80 1194, 54783\n");
        assert_eq!(ports, vec![443, 80, 1194, 54783]);

        let awg = parse_amneziawg("Standard\nRussian-DPI-1\nNo presets available\n");
        assert_eq!(awg, vec!["Standard", "Russian-DPI-1"]);
    }

    #[tokio::test]
    async fn gates_live_windscribe_actions_by_default() {
        let exe = Path::new("windscribe-cli");
        assert!(connect_windscribe(exe, "Frankfurt", "wireguard", Some(443), false).await.is_err());
        assert!(disconnect_windscribe(exe, false).await.is_err());
    }
}
