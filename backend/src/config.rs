use crate::error::AppResult;
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Pinned engine versions matching ARCHITECTURE.md.
pub const SING_BOX_VERSION: &str = "1.14.4";
pub const WARP_PLUS_VERSION: &str = "1.2.6";

/// Default isolated ports (avoids colliding with 10808 used by other local VPN/proxy apps).
pub const DEFAULT_DASHBOARD_PORT: u16 = 7777;
pub const DEFAULT_MIXED_PORT: u16 = 10818;
pub const DEFAULT_CLASH_API_PORT: u16 = 19090;
pub const DEFAULT_WARP_PLUS_PORT: u16 = 10828;
pub const DEFAULT_PROBE_PORT_BASE: u16 = 19000;
pub const DEFAULT_PROBE_PORT_MAX: u16 = 19100;

/// Default rejected egress countries for AI / Clean-IP checks.
pub const DEFAULT_BLOCKED_COUNTRIES: &[&str] = &[
    "IR", "CN", "RU", "BY", "KP", "SY", "CU", "HK", "VE",
];

/// Verified official Cloudflare WARP endpoint candidates (prioritized).
pub const OFFICIAL_CF_ENDPOINTS: &[&str] = &[
    "162.159.192.1:500",
    "162.159.192.1:2408",
    "162.159.192.7:500",
    "162.159.193.1:500",
    "162.159.193.1:2408",
    "162.159.195.1:2408",
    "188.114.96.1:500",
    "188.114.97.1:2408",
    "188.114.98.1:500",
    "188.114.99.1:2408",
];

/// Verified Iran-sing-box-rules mirrors (`rule-set` branch).
pub const GEOIP_IR_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/Chocolate4U/Iran-sing-box-rules/rule-set/geoip-ir.srs",
    "https://cdn.jsdelivr.net/gh/Chocolate4U/Iran-sing-box-rules@rule-set/geoip-ir.srs",
];

pub const GEOSITE_IR_URLS: &[&str] = &[
    "https://raw.githubusercontent.com/Chocolate4U/Iran-sing-box-rules/rule-set/geosite-category-ir.srs",
    "https://cdn.jsdelivr.net/gh/Chocolate4U/Iran-sing-box-rules@rule-set/geosite-category-ir.srs",
];

/// Default DNS servers for Iran split-tunneling.
pub const DEFAULT_DNS_LOCAL: &str = "178.22.122.100";
pub const DEFAULT_DNS_REMOTE_HOST: &str = "1.1.1.1";

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub bin_dir: PathBuf,
    pub rulesets_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub geoip_ir_srs: PathBuf,
    pub geosite_ir_srs: PathBuf,
    pub sysproxy_recovery_path: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> AppResult<Self> {
        let dir_name = if cfg!(windows) {
            "CleanPulse"
        } else {
            "cleanpulse"
        };
        let base = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join(dir_name);
        Self::from_root(base)
    }

    pub fn from_root(data_dir: PathBuf) -> AppResult<Self> {
        let bin_dir = data_dir.join("bin");
        let rulesets_dir = data_dir.join("rulesets");
        let runtime_dir = data_dir.join("runtime");
        let logs_dir = data_dir.join("logs");

        std::fs::create_dir_all(&data_dir)?;
        std::fs::create_dir_all(&bin_dir)?;
        std::fs::create_dir_all(&rulesets_dir)?;
        std::fs::create_dir_all(&runtime_dir)?;
        std::fs::create_dir_all(&logs_dir)?;

        Ok(Self {
            db_path: data_dir.join("cleanpulse.db"),
            geoip_ir_srs: rulesets_dir.join("geoip-ir.srs"),
            geosite_ir_srs: rulesets_dir.join("geosite-ir.srs"),
            sysproxy_recovery_path: runtime_dir.join("sysproxy-recovery.json"),
            data_dir,
            bin_dir,
            rulesets_dir,
            runtime_dir,
            logs_dir,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum ScoringProfile {
    AiDev,
    Gaming,
}

impl Default for ScoringProfile {
    fn default() -> Self {
        Self::AiDev
    }
}

impl std::fmt::Display for ScoringProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ScoringProfile::AiDev => write!(f, "ai-dev"),
            ScoringProfile::Gaming => write!(f, "gaming"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScoringWeights {
    pub gemini: f64,
    pub google_clean: f64,
    pub targets: f64,
    pub speed: f64,
    pub latency: f64,
    pub jitter: f64,
    pub udp: f64,
}

impl ScoringWeights {
    pub fn ai_dev() -> Self {
        Self {
            gemini: 0.30,
            google_clean: 0.25,
            targets: 0.15,
            speed: 0.12,
            latency: 0.10,
            jitter: 0.08,
            udp: 0.00,
        }
    }

    pub fn gaming() -> Self {
        Self {
            gemini: 0.05,
            google_clean: 0.05,
            targets: 0.10,
            speed: 0.15,
            latency: 0.35,
            jitter: 0.20,
            udp: 0.10,
        }
    }

    pub fn for_profile(profile: ScoringProfile) -> Self {
        match profile {
            ScoringProfile::AiDev => Self::ai_dev(),
            ScoringProfile::Gaming => Self::gaming(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub active_profile: ScoringProfile,
    pub blocked_countries: Vec<String>,
    pub custom_probe_urls: Vec<String>,
    pub min_throughput_kbps: f64,
    pub max_rtt_ms: u64,
    pub batch_size: usize,
    pub warm_pool_size: usize,
    pub watchdog_interval_sec: u64,
    pub spike_threshold_ms: u64,
    pub bypass_ir: bool,
    pub dns_local: String,
    pub dns_remote_host: String,
    pub mixed_port: u16,
    pub clash_api_port: u16,
    pub warp_plus_port: u16,
    pub dashboard_port: u16,
    // Phase 2 settings (LAN/System Proxy/TUN default safely to OFF)
    pub lan_enabled: bool,
    pub lan_auth_enabled: bool,
    pub lan_username: String,
    pub lan_password: String,
    pub lan_selected_ip: Option<String>,
    pub dashboard_lan_enabled: bool,
    pub tun_enabled: bool,
    pub sysproxy_enabled: bool,
    pub warp_enabled: bool,
    pub warp_mode: String,
    pub warp_country: String,
    pub warp_auto_detour: bool,
    pub warp_timeout_sec: u64,
    pub speedo_coexistence_mode: String, // "yield" | "auto_takeover" | "manual"
    pub custom_weights: Option<ScoringWeights>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_profile: ScoringProfile::AiDev,
            blocked_countries: DEFAULT_BLOCKED_COUNTRIES
                .iter()
                .map(|s| s.to_string())
                .collect(),
            custom_probe_urls: Vec::new(),
            min_throughput_kbps: 40.0,
            max_rtt_ms: 3500,
            batch_size: 24,
            warm_pool_size: 5,
            watchdog_interval_sec: 30,
            spike_threshold_ms: 1500,
            bypass_ir: true,
            dns_local: DEFAULT_DNS_LOCAL.to_string(),
            dns_remote_host: DEFAULT_DNS_REMOTE_HOST.to_string(),
            mixed_port: DEFAULT_MIXED_PORT,
            clash_api_port: DEFAULT_CLASH_API_PORT,
            warp_plus_port: DEFAULT_WARP_PLUS_PORT,
            dashboard_port: DEFAULT_DASHBOARD_PORT,
            lan_enabled: false,
            lan_auth_enabled: false,
            lan_username: String::new(),
            lan_password: String::new(),
            lan_selected_ip: None,
            dashboard_lan_enabled: false,
            tun_enabled: false,
            sysproxy_enabled: false,
            warp_enabled: false,
            warp_mode: "standard".to_string(),
            warp_country: "US".to_string(),
            warp_auto_detour: false,
            warp_timeout_sec: 35,
            speedo_coexistence_mode: "yield".to_string(),
            custom_weights: None,
        }
    }
}
