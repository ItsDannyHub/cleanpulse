use crate::config::ScoringProfile;
use crate::prober::pipeline::detect_google_sorry;
use crate::state::{AppState, WsEvent};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tracing::{info, warn};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HealthSample {
    pub alive: bool,
    pub rtt_ms: Option<f64>,
    pub google_clean: bool,
    pub gemini_ok: bool,
}

#[derive(Debug, Default)]
pub struct WatchdogState {
    pub baseline_rtt_ms: Option<f64>,
    pub consecutive_spikes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchdogDecision {
    Healthy,
    Failover { reason: String },
}

pub fn evaluate_tick(
    state: &mut WatchdogState,
    sample: &HealthSample,
    profile: ScoringProfile,
    spike_threshold_ms: u64,
) -> WatchdogDecision {
    if !sample.alive {
        state.consecutive_spikes = 0;
        return WatchdogDecision::Failover {
            reason: "tunnel_dropped".into(),
        };
    }

    if profile == ScoringProfile::AiDev {
        if !sample.google_clean {
            return WatchdogDecision::Failover {
                reason: "google_captcha_sorry".into(),
            };
        }
        if !sample.gemini_ok {
            return WatchdogDecision::Failover {
                reason: "gemini_blocked".into(),
            };
        }
    }

    if let Some(rtt) = sample.rtt_ms {
        let base = state.baseline_rtt_ms.unwrap_or(rtt);
        let spiked = rtt > spike_threshold_ms as f64 || (base > 10.0 && rtt > base * 2.5 && rtt > 350.0);
        if spiked {
            state.consecutive_spikes += 1;
            if state.consecutive_spikes >= 2 {
                state.consecutive_spikes = 0;
                return WatchdogDecision::Failover {
                    reason: format!("latency_spike ({:.0}ms vs {:.0}ms baseline)", rtt, base),
                };
            }
        } else {
            state.consecutive_spikes = 0;
            // Smooth baseline toward healthy RTT
            state.baseline_rtt_ms = Some(base * 0.7 + rtt * 0.3);
        }
    }

    WatchdogDecision::Healthy
}

pub fn pick_next_failover_route(
    pool_tags: &[String],
    current_tag: &str,
    failed_tags: &HashSet<String>,
) -> Option<String> {
    pool_tags
        .iter()
        .find(|t| t.as_str() != current_tag && !failed_tags.contains(t.as_str()) && t.as_str() != "direct")
        .cloned()
}

pub fn spawn_watchdog(state: AppState, mut stop_rx: watch::Receiver<bool>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut wd = WatchdogState::default();
        let mut failed_recent: HashSet<String> = HashSet::new();

        loop {
            let interval_sec = state.settings.read().await.watchdog_interval_sec.max(10);
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(interval_sec)) => {}
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
            }

            let active_port_and_tag = {
                let guard = state.active_singbox.lock().await;
                guard.as_ref().map(|sb| (sb.mixed_port, sb.active_tag.clone()))
            };
            let Some((mixed_port, current_tag)) = active_port_and_tag else {
                wd = WatchdogState::default();
                failed_recent.clear();
                continue;
            };
            if current_tag == "direct" {
                continue;
            }

            let (profile, spike_ms) = {
                let s = state.settings.read().await;
                (s.active_profile, s.spike_threshold_ms)
            };

            let proxy_url = format!("socks5h://127.0.0.1:{}", mixed_port);
            let sample = probe_active_health(&proxy_url, profile).await;

            match evaluate_tick(&mut wd, &sample, profile, spike_ms) {
                WatchdogDecision::Healthy => {
                    failed_recent.clear();
                }
                WatchdogDecision::Failover { reason } => {
                    warn!("Watchdog detected issue on '{}': {}", current_tag, reason);
                    let pool_tags: Vec<String> = state
                        .db
                        .get_warm_pool()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|p| p.tag)
                        .collect();
                    failed_recent.insert(current_tag.clone());

                    if let Some(next_tag) = pick_next_failover_route(&pool_tags, &current_tag, &failed_recent) {
                        let t0 = Instant::now();
                        let res = {
                            let mut guard = state.active_singbox.lock().await;
                            if let Some(sb) = guard.as_mut() {
                                sb.switch_route(&next_tag).await
                            } else {
                                Ok(())
                            }
                        };
                        if res.is_ok() {
                            let switch_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            info!("Auto-failover: {} -> {} ({:.1}ms, reason={})", current_tag, next_tag, switch_ms, reason);
                            state.emit(WsEvent::failover(&current_tag, &next_tag, &reason, switch_ms));
                            wd.baseline_rtt_ms = None;
                        }
                    } else {
                        warn!("Watchdog could not find an alternate Warm Pool route for failover");
                    }
                }
            }
        }
    })
}

async fn probe_active_health(proxy_url: &str, profile: ScoringProfile) -> HealthSample {
    let client = match reqwest::Client::builder()
        .proxy(match reqwest::Proxy::all(proxy_url) {
            Ok(p) => p,
            Err(_) => {
                return HealthSample {
                    alive: false,
                    rtt_ms: None,
                    google_clean: false,
                    gemini_ok: false,
                }
            }
        })
        .timeout(Duration::from_secs(6))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(c) => c,
        Err(_) => {
            return HealthSample {
                alive: false,
                rtt_ms: None,
                google_clean: false,
                gemini_ok: false,
            }
        }
    };

    let t0 = Instant::now();
    let alive = client
        .get("https://cp.cloudflare.com/generate_204")
        .send()
        .await
        .map(|r| r.status().is_success() || r.status().as_u16() == 204)
        .unwrap_or(false);
    let rtt_ms = alive.then(|| t0.elapsed().as_secs_f64() * 1000.0);

    if !alive || profile != ScoringProfile::AiDev {
        return HealthSample {
            alive,
            rtt_ms,
            google_clean: alive,
            gemini_ok: alive,
        };
    }

    let google_clean = match client
        .get("https://www.google.com/search?q=weather&hl=en")
        .send()
        .await
    {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            let body = resp.text().await.unwrap_or_default().to_ascii_lowercase();
            detect_google_sorry(status, loc.as_deref(), &body).0
        }
        Err(_) => false,
    };

    let gemini_ok = client
        .get("https://gemini.google.com/app")
        .send()
        .await
        .map(|r| r.status().as_u16() < 400)
        .unwrap_or(false);

    HealthSample {
        alive,
        rtt_ms,
        google_clean,
        gemini_ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watchdog_triggers_on_drop_and_captcha() {
        let mut st = WatchdogState::default();
        assert_eq!(
            evaluate_tick(
                &mut st,
                &HealthSample { alive: false, rtt_ms: None, google_clean: false, gemini_ok: false },
                ScoringProfile::AiDev,
                1500
            ),
            WatchdogDecision::Failover { reason: "tunnel_dropped".into() }
        );
        assert_eq!(
            evaluate_tick(
                &mut st,
                &HealthSample { alive: true, rtt_ms: Some(120.0), google_clean: false, gemini_ok: true },
                ScoringProfile::AiDev,
                1500
            ),
            WatchdogDecision::Failover { reason: "google_captcha_sorry".into() }
        );
    }

    #[test]
    fn watchdog_requires_two_consecutive_spikes() {
        let mut st = WatchdogState { baseline_rtt_ms: Some(120.0), consecutive_spikes: 0 };
        let spike = HealthSample { alive: true, rtt_ms: Some(1800.0), google_clean: true, gemini_ok: true };
        assert_eq!(evaluate_tick(&mut st, &spike, ScoringProfile::Gaming, 1500), WatchdogDecision::Healthy);
        match evaluate_tick(&mut st, &spike, ScoringProfile::Gaming, 1500) {
            WatchdogDecision::Failover { reason } => assert!(reason.starts_with("latency_spike")),
            _ => panic!("expected failover on second spike"),
        }
    }

    #[test]
    fn picks_next_healthy_pool_route() {
        let pool = vec!["pool-1".into(), "pool-2".into(), "pool-3".into(), "direct".into()];
        let mut failed = HashSet::new();
        failed.insert("pool-1".into());
        assert_eq!(pick_next_failover_route(&pool, "pool-1", &failed).as_deref(), Some("pool-2"));
        failed.insert("pool-2".into());
        assert_eq!(pick_next_failover_route(&pool, "pool-1", &failed).as_deref(), Some("pool-3"));
        failed.insert("pool-3".into());
        assert_eq!(pick_next_failover_route(&pool, "pool-1", &failed), None);
    }
}
