use crate::config::{AppPaths, AppSettings};
use crate::db::Database;
use crate::engines::singbox::ActiveSingBox;
use crate::engines::warp_plus::WarpPlusRunner;
use crate::prober::pipeline::ProbeReport;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex, RwLock};

const MAX_LOG_ENTRIES: usize = 300;
const MAX_TELEMETRY_POINTS: usize = 60;

/// Explicit safety gates so automated runs never modify OS proxy, TUN, or Windscribe tunnels.
#[derive(Debug, Clone, Copy, Default)]
pub struct SafetyFlags {
    pub allow_system_proxy: bool,
    pub allow_tun: bool,
    pub allow_live_windscribe: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub ts: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub ts: String,
    pub payload: Value,
}

impl WsEvent {
    pub fn new(kind: &str, payload: Value) -> Self {
        Self {
            kind: kind.to_string(),
            ts: Utc::now().to_rfc3339(),
            payload,
        }
    }

    pub fn log(entry: &LogEntry) -> Self {
        Self::new("log", serde_json::to_value(entry).unwrap_or(Value::Null))
    }

    pub fn failover(from_tag: &str, to_tag: &str, reason: &str, latency_ms: f64) -> Self {
        Self::new(
            "failover",
            json!({
                "from_tag": from_tag,
                "to_tag": to_tag,
                "reason": reason,
                "latency_ms": (latency_ms * 10.0).round() / 10.0,
            }),
        )
    }
}

#[derive(Clone)]
pub struct AppState {
    pub paths: AppPaths,
    pub db: Database,
    pub settings: Arc<RwLock<AppSettings>>,
    pub safety: SafetyFlags,
    pub active_singbox: Arc<Mutex<Option<ActiveSingBox>>>,
    pub warp_runner: Arc<Mutex<Option<WarpPlusRunner>>>,
    pub ws_tx: broadcast::Sender<WsEvent>,
    pub log_ring: Arc<Mutex<VecDeque<LogEntry>>>,
    pub telemetry_ring: Arc<Mutex<VecDeque<Value>>>,
    pub probe_cancel: Arc<AtomicBool>,
    pub windscribe_lock: Arc<Mutex<()>>,
    pub windscribe_cancel: Arc<AtomicBool>,
    pub speedo_last_probe: Arc<RwLock<Option<ProbeReport>>>,
}

impl AppState {
    pub fn new(paths: AppPaths, db: Database, settings: AppSettings, safety: SafetyFlags) -> Self {
        let (ws_tx, _) = broadcast::channel(256);
        let speedo_last_probe = std::fs::read_to_string(paths.runtime_dir.join("speedo-last-probe.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<ProbeReport>(&s).ok());
        Self {
            paths,
            db,
            settings: Arc::new(RwLock::new(settings)),
            safety,
            active_singbox: Arc::new(Mutex::new(None)),
            warp_runner: Arc::new(Mutex::new(None)),
            ws_tx,
            log_ring: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_ENTRIES))),
            telemetry_ring: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_TELEMETRY_POINTS))),
            probe_cancel: Arc::new(AtomicBool::new(false)),
            windscribe_lock: Arc::new(Mutex::new(())),
            windscribe_cancel: Arc::new(AtomicBool::new(false)),
            speedo_last_probe: Arc::new(RwLock::new(speedo_last_probe)),
        }
    }

    pub async fn set_speedo_last_probe(&self, report: ProbeReport) {
        *self.speedo_last_probe.write().await = Some(report.clone());
        let p = self.paths.runtime_dir.join("speedo-last-probe.json");
        if let Ok(json_str) = serde_json::to_string_pretty(&report) {
            let _ = std::fs::write(&p, json_str);
        }
        self.emit(WsEvent::new(
            "speedo_health",
            serde_json::to_value(&report).unwrap_or(Value::Null),
        ));
    }

    pub async fn push_telemetry(&self, payload: Value) {
        {
            let mut ring = self.telemetry_ring.lock().await;
            if ring.len() >= MAX_TELEMETRY_POINTS {
                ring.pop_front();
            }
            ring.push_back(payload.clone());
        }
        self.emit(WsEvent::new("telemetry", payload));
    }

    pub fn emit(&self, event: WsEvent) {
        let _ = self.ws_tx.send(event);
    }

    pub async fn push_log(&self, level: &str, source: &str, message: impl Into<String>) {
        let entry = LogEntry {
            ts: Utc::now().to_rfc3339(),
            level: level.to_string(),
            source: source.to_string(),
            message: message.into(),
        };
        let ev = WsEvent::log(&entry);
        {
            let mut ring = self.log_ring.lock().await;
            if ring.len() >= MAX_LOG_ENTRIES {
                ring.pop_front();
            }
            ring.push_back(entry);
        }
        self.emit(ev);
    }

    pub async fn shutdown_children(&self) {
        if let Some(mut sb) = self.active_singbox.lock().await.take() {
            sb.stop().await;
        }
        if let Some(mut wp) = self.warp_runner.lock().await.take() {
            wp.stop().await;
        }
    }
}
