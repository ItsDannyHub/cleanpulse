use crate::config::{ScoringProfile, ScoringWeights};
use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
pub struct CoreStartRequest {
    #[serde(default)]
    pub mode: Option<String>, // "mixed" | "tun"
}

#[derive(Debug, Default, Deserialize)]
pub struct FailoverRequest {
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateSourceRequest {
    pub name: String,
    pub url: Option<String>,
    pub raw_uris: Option<String>,
    #[serde(default = "default_refresh_min")]
    pub refresh_min: u32,
    #[serde(default)]
    pub fetch_via_proxy: bool,
}

fn default_refresh_min() -> u32 {
    60
}

#[derive(Debug, Deserialize)]
pub struct UpdateSourceRequest {
    pub name: Option<String>,
    pub enabled: Option<bool>,
    pub refresh_min: Option<u32>,
    pub fetch_via_proxy: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub struct NodesQuery {
    pub source_id: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ProbeRunRequest {
    pub profile: Option<ScoringProfile>,
    pub batch_size: Option<usize>,
    pub limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
pub struct PoolSelectRequest {
    pub tag: String,
}

#[derive(Debug, Deserialize)]
pub struct WarpConfigRequest {
    pub enabled: bool,
    pub mode: Option<String>,
    pub country: Option<String>,
    pub auto_detour: Option<bool>,
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct SpeedoCoexistenceRequest {
    pub mode: String, // "yield" | "auto_takeover" | "manual"
}

#[derive(Debug, Deserialize)]
pub struct WindscribeScanRequest {
    pub locations: Vec<String>,
    pub protocols: Vec<String>,
    pub max_ports_per_proto: Option<usize>,
    pub amneziawg_preset: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct WindscribeConnectRequest {
    pub location: String,
    pub protocol: String,
    pub port: Option<u16>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoutingRequest {
    pub bypass_ir: Option<bool>,
    pub direct_rules: Option<Vec<String>>,
    pub proxy_rules: Option<Vec<String>>,
    pub dns_local: Option<String>,
    pub dns_remote_host: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateLanRequest {
    pub enabled: bool,
    pub selected_ip: Option<String>,
    pub auth_enabled: Option<bool>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub dashboard_lan_enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct SysProxyRequest {
    pub enabled: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateSettingsRequest {
    pub active_profile: Option<ScoringProfile>,
    pub custom_weights: Option<ScoringWeights>,
    pub custom_probe_urls: Option<Vec<String>>,
    pub blocked_countries: Option<Vec<String>>,
    pub watchdog_interval_sec: Option<u64>,
    pub spike_threshold_ms: Option<u64>,
    pub min_throughput_kbps: Option<f64>,
    pub batch_size: Option<usize>,
    pub mixed_port: Option<u16>,
    pub warp_timeout_sec: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct LogsQuery {
    pub level: Option<String>,
    pub limit: Option<usize>,
}
