use crate::api::dto::*;
use crate::config::ScoringWeights;
use crate::engines::bootstrap::{discover_binary, install_binary, BinaryKind};
use crate::engines::singbox::config_gen::ActiveConfigParams;
use crate::engines::singbox::rulesets::{get_rulesets_status, update_iran_rulesets};
use crate::engines::singbox::ActiveSingBox;
use crate::engines::speedo::inspect_speedo;
use crate::engines::warp_plus::{WarpCountry, WarpMode, WarpPlusConfig, WarpPlusRunner};
use crate::engines::windscribe::{
    connect_windscribe, disconnect_windscribe, inspect_windscribe, run_sequential_scan,
    WindscribeScanPlan,
};
use crate::error::{AppError, AppResult};
use crate::harvester::fetcher::fetch_subscription;
use crate::harvester::parser::parse_subscription_payload;
use crate::platform::lan::build_lan_info;
use crate::platform::sysproxy::{enable_system_proxy, restore_system_proxy_if_needed};
use crate::prober::parallel::probe_nodes_parallel_cancellable;
use crate::prober::pipeline::{run_four_stage_pipeline, PipelineConfig};
use crate::prober::scoring::select_warm_pool;
use crate::state::{AppState, WsEvent};
use crate::watchdog::pick_next_failover_route;
use axum::{
    extract::{Path, Query, State},
    Json,
};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::time::Instant;
use uuid::Uuid;

fn ok(data: Value) -> Json<Value> {
    Json(json!({ "ok": true, "data": data }))
}

fn parse_warp_mode(s: &str) -> WarpMode {
    match s.to_ascii_lowercase().as_str() {
        "gool" => WarpMode::Gool,
        "psiphon" => WarpMode::Psiphon,
        "normal" | "standard" => WarpMode::Standard,
        _ => WarpMode::Standard,
    }
}

fn parse_warp_country(s: &str) -> WarpCountry {
    match s.to_ascii_uppercase().as_str() {
        "DE" => WarpCountry::De,
        "NL" => WarpCountry::Nl,
        "UK" | "GB" => WarpCountry::Uk,
        _ => WarpCountry::Us,
    }
}

pub async fn health(State(state): State<AppState>) -> Json<Value> {
    let settings = state.settings.read().await;
    ok(json!({
        "service": "cleanpulse",
        "version": env!("CARGO_PKG_VERSION"),
        "phase": 2,
        "data_dir": state.paths.data_dir,
        "active_profile": settings.active_profile,
        "mixed_port": settings.mixed_port,
        "node_count": state.db.count_nodes().unwrap_or(0),
        "safety_flags": {
            "allow_system_proxy": state.safety.allow_system_proxy,
            "allow_tun": state.safety.allow_tun,
            "allow_live_windscribe": state.safety.allow_live_windscribe,
        }
    }))
}

pub async fn status(State(state): State<AppState>) -> Json<Value> {
    let settings = state.settings.read().await.clone();
    let (core_running, active_route, listen_addr, tun_enabled) = {
        let g = state.active_singbox.lock().await;
        match g.as_ref() {
            Some(sb) => (
                true,
                Some(sb.active_tag.clone()),
                format!("{}:{}", sb.listen_addr, sb.mixed_port),
                sb.tun_enabled,
            ),
            None => (
                false,
                None,
                format!(
                    "{}:{}",
                    if settings.lan_enabled {
                        "0.0.0.0"
                    } else {
                        "127.0.0.1"
                    },
                    settings.mixed_port
                ),
                false,
            ),
        }
    };
    let warp_running = state.warp_runner.lock().await.is_some();
    let pool = state.db.get_warm_pool().unwrap_or_default();
    let active_entry = active_route
        .as_deref()
        .and_then(|tag| pool.iter().find(|p| p.tag == tag));

    let speedo_info = inspect_speedo(&settings.speedo_coexistence_mode);
    ok(json!({
        "core_running": core_running,
        "warp_running": warp_running,
        "mode": if tun_enabled { "tun" } else { "mixed" },
        "listen_addr": listen_addr,
        "system_proxy": settings.sysproxy_enabled,
        "tun_enabled": tun_enabled,
        "lan_enabled": settings.lan_enabled,
        "active_route": active_route,
        "egress_ip": active_entry.and_then(|e| e.egress_ip.clone()),
        "country": active_entry.and_then(|e| e.country.clone()),
        "profile": settings.active_profile,
        "warm_pool_count": pool.len(),
        "node_count": state.db.count_nodes().unwrap_or(0),
        "speedo": {
            "detected": speedo_info.detected,
            "connected": speedo_info.connected,
            "active_adapter": speedo_info.active_adapter,
            "adapter_ip": speedo_info.adapter_ip,
            "coexistence_mode": speedo_info.coexistence_mode,
        },
        "binaries": {
            "sing_box": discover_binary(&state.paths, BinaryKind::SingBox),
            "warp_plus": discover_binary(&state.paths, BinaryKind::WarpPlus),
            "windscribe_cli": discover_binary(&state.paths, BinaryKind::WindscribeCli),
        },
        "safety_flags": {
            "allow_system_proxy": state.safety.allow_system_proxy,
            "allow_tun": state.safety.allow_tun,
            "allow_live_windscribe": state.safety.allow_live_windscribe,
        }
    }))
}

pub async fn core_start(
    State(state): State<AppState>,
    Json(req): Json<CoreStartRequest>,
) -> AppResult<Json<Value>> {
    let settings = state.settings.read().await.clone();
    let enable_tun = req.mode.as_deref() == Some("tun") || settings.tun_enabled;
    if enable_tun && !state.safety.allow_tun {
        return Err(AppError::Config(
            "TUN mode is disabled by safety guardrails. Restart CleanPulse with --enable-tun to allow TUN adapters.".into(),
        ));
    }

    let sb_info = discover_binary(&state.paths, BinaryKind::SingBox);
    let sb_exe = sb_info
        .path
        .ok_or_else(|| AppError::Engine("sing-box binary not found".into()))?;

    // Optional warp-plus start if enabled in settings
    if settings.warp_enabled {
        let mut wp_guard = state.warp_runner.lock().await;
        if wp_guard.is_none() {
            let wp_info = discover_binary(&state.paths, BinaryKind::WarpPlus);
            if let Some(wp_exe) = wp_info.path {
                let runner = WarpPlusRunner::start(
                    &state.paths,
                    &wp_exe,
                    &WarpPlusConfig {
                        mode: parse_warp_mode(&settings.warp_mode),
                        country: parse_warp_country(&settings.warp_country),
                        bind_port: settings.warp_plus_port,
                        scan: true,
                        endpoint: None,
                        startup_timeout_secs: settings.warp_timeout_sec,
                    },
                )
                .await?;
                *wp_guard = Some(runner);
            }
        }
    }

    let rules = state.db.list_routing_rules()?;
    let direct_domains: Vec<String> = rules
        .iter()
        .filter(|r| r.enabled && r.rule_type == "direct")
        .map(|r| r.value.clone())
        .collect();
    let proxy_domains: Vec<String> = rules
        .iter()
        .filter(|r| r.enabled && r.rule_type == "proxy")
        .map(|r| r.value.clone())
        .collect();
    let pool_nodes = state.db.get_warm_pool_nodes().unwrap_or_default();

    let listen_addr = if settings.lan_enabled {
        "0.0.0.0".to_string()
    } else {
        "127.0.0.1".to_string()
    };
    let mixed_auth = if settings.lan_enabled && settings.lan_auth_enabled {
        Some((settings.lan_username.clone(), settings.lan_password.clone()))
    } else {
        None
    };

    let params = ActiveConfigParams {
        listen_addr,
        mixed_port: settings.mixed_port,
        mixed_auth,
        clash_api_port: settings.clash_api_port,
        clash_secret: Uuid::new_v4().to_string(),
        bypass_ir: settings.bypass_ir,
        custom_direct_domains: direct_domains,
        custom_proxy_domains: proxy_domains,
        dns_local: settings.dns_local.clone(),
        dns_remote_host: settings.dns_remote_host.clone(),
        pool_nodes,
        include_warp_plus_port: settings.warp_enabled.then_some(settings.warp_plus_port),
        download_detour: None,
        use_local_srs_if_present: true,
        allow_remote_srs: false, // Offline-safe: never fail startup if GitHub is unreachable
    };

    let sb = ActiveSingBox::start(&state.paths, &sb_exe, &params, enable_tun, state.safety.allow_tun).await?;
    let active_tag = sb.active_tag.clone();
    {
        let mut g = state.active_singbox.lock().await;
        if let Some(mut old) = g.take() {
            old.stop().await;
        }
        *g = Some(sb);
    }

    state.push_log("info", "core", format!("Active sing-box started on port {} (route={})", settings.mixed_port, active_tag)).await;
    state.emit(WsEvent::new("status_changed", json!({ "core_running": true, "active_route": active_tag })));
    Ok(ok(json!({ "running": true, "active_route": active_tag, "mixed_port": settings.mixed_port })))
}

pub async fn core_stop(State(state): State<AppState>) -> AppResult<Json<Value>> {
    state.shutdown_children().await;
    let _ = restore_system_proxy_if_needed(&state.paths);
    state.push_log("info", "core", "Stopped active CleanPulse engines").await;
    state.emit(WsEvent::new("status_changed", json!({ "core_running": false })));
    Ok(ok(json!({ "running": false })))
}

pub async fn core_failover(
    State(state): State<AppState>,
    Json(req): Json<FailoverRequest>,
) -> AppResult<Json<Value>> {
    let reason = req.reason.unwrap_or_else(|| "manual".to_string());
    let pool = state.db.get_warm_pool()?;
    let pool_tags: Vec<String> = pool.iter().map(|p| p.tag.clone()).collect();

    let mut guard = state.active_singbox.lock().await;
    let sb = guard
        .as_mut()
        .ok_or_else(|| AppError::Engine("Active sing-box is not running".into()))?;
    let prev = sb.active_tag.clone();
    let mut failed = HashSet::new();
    failed.insert(prev.clone());

    let next_tag = pick_next_failover_route(&pool_tags, &prev, &failed)
        .ok_or_else(|| AppError::NotFound("No alternate Warm Pool route available".into()))?;
    let t0 = Instant::now();
    sb.switch_route(&next_tag).await?;
    let switch_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let new_score = pool.iter().find(|p| p.tag == next_tag).map(|p| p.score);

    state.emit(WsEvent::failover(&prev, &next_tag, &reason, switch_ms));
    Ok(ok(json!({
        "previous_tag": prev,
        "new_tag": next_tag,
        "score": new_score,
        "latency_ms": (switch_ms * 10.0).round() / 10.0
    })))
}

pub async fn list_sources(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(ok(serde_json::to_value(state.db.list_sources()?)?))
}

pub async fn create_source(
    State(state): State<AppState>,
    Json(req): Json<CreateSourceRequest>,
) -> AppResult<Json<Value>> {
    let rec = state
        .db
        .insert_source(&req.name, req.url.as_deref(), req.refresh_min, req.fetch_via_proxy)?;
    let mut added = 0usize;
    if let Some(raw) = req.raw_uris {
        let parsed = parse_subscription_payload(&raw);
        let stats = state.db.upsert_nodes(Some(&rec.id), &parsed)?;
        added = stats.added;
    }
    Ok(ok(json!({ "source": rec, "added_nodes": added })))
}

pub async fn update_source(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateSourceRequest>,
) -> AppResult<Json<Value>> {
    let updated = state.db.update_source(
        &id,
        req.name.as_deref(),
        req.enabled,
        req.refresh_min,
        req.fetch_via_proxy,
    )?;
    if !updated {
        return Err(AppError::NotFound(format!("Source '{}' not found", id)));
    }
    Ok(ok(json!({ "updated": true })))
}

pub async fn delete_source(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let deleted_nodes = state.db.delete_source(&id)?;
    Ok(ok(json!({ "deleted_nodes": deleted_nodes })))
}

pub async fn refresh_source(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Value>> {
    let src = state
        .db
        .get_source(&id)?
        .ok_or_else(|| AppError::NotFound(format!("Source '{}' not found", id)))?;
    let url = src
        .url
        .as_deref()
        .ok_or_else(|| AppError::Config("Source has no subscription URL".into()))?;

    let proxy_url = if src.fetch_via_proxy {
        let port = state.settings.read().await.mixed_port;
        Some(format!("socks5h://127.0.0.1:{}", port))
    } else {
        None
    };

    match fetch_subscription(url, proxy_url.as_deref()).await {
        Ok(nodes) => {
            let stats = state.db.upsert_nodes(Some(&id), &nodes)?;
            let _ = state.db.mark_source_fetch(&id, None);
            Ok(ok(json!({
                "fetched": nodes.len(),
                "added": stats.added,
                "updated": stats.updated,
            })))
        }
        Err(e) => {
            let _ = state.db.mark_source_fetch(&id, Some(&e.to_string()));
            Err(e)
        }
    }
}

pub async fn list_nodes(
    State(state): State<AppState>,
    Query(q): Query<NodesQuery>,
) -> AppResult<Json<Value>> {
    let nodes = state.db.list_nodes(q.source_id.as_deref(), q.limit.unwrap_or(200))?;
    Ok(ok(serde_json::to_value(nodes)?))
}

pub async fn probe_run(
    State(state): State<AppState>,
    Json(req): Json<ProbeRunRequest>,
) -> AppResult<Json<Value>> {
    let sb_info = discover_binary(&state.paths, BinaryKind::SingBox);
    let sb_exe = sb_info
        .path
        .ok_or_else(|| AppError::Engine("sing-box binary not found".into()))?;

    let settings = state.settings.read().await.clone();
    let profile = req.profile.unwrap_or(settings.active_profile);
    let weights = settings
        .custom_weights
        .clone()
        .unwrap_or_else(|| ScoringWeights::for_profile(profile));
    let mut batch_size = req.batch_size.unwrap_or(settings.batch_size);
    let speedo_st = inspect_speedo(&settings.speedo_coexistence_mode);
    if speedo_st.connected && batch_size > 4 {
        batch_size = 4;
        state
            .push_log(
                "warn",
                "coexistence",
                "Speedo Scorpion tunnel is active: capping parallel probe batch size to 4 to avoid disconnects.",
            )
            .await;
    }
    let limit = req.limit.unwrap_or(64);
    let nodes = state.db.list_nodes(None, limit)?;
    if nodes.is_empty() {
        return Err(AppError::Config("No nodes in database to probe. Add a subscription or raw URIs first.".into()));
    }

    let job_id = Uuid::new_v4().to_string();
    let job_id_bg = job_id.clone();
    state.probe_cancel.store(false, Ordering::Relaxed);
    let cancel = state.probe_cancel.clone();
    let state_bg = state.clone();

    let pcfg = PipelineConfig {
        profile,
        weights,
        blocked_countries: settings.blocked_countries,
        custom_urls: settings.custom_probe_urls,
        min_throughput_kbps: settings.min_throughput_kbps,
        max_rtt_ms: settings.max_rtt_ms,
    };

    let node_count = nodes.len();
    tokio::spawn(async move {
        let jid = job_id_bg.clone();
        let st_prog = state_bg.clone();
        let res = probe_nodes_parallel_cancellable(
            &state_bg.paths,
            &sb_exe,
            &nodes,
            batch_size,
            &pcfg,
            Some(cancel),
            move |done, total, report| {
                st_prog.emit(WsEvent::new(
                    "probe_progress",
                    json!({
                        "job_id": jid,
                        "done": done,
                        "total": total,
                        "current_node": report.node_name,
                        "stage": report.stage_reached,
                        "partial_score": report.score,
                    }),
                ));
            },
        )
        .await;

        match res {
            Ok(reports) => {
                for r in &reports {
                    let _ = state_bg.db.save_probe_result(r);
                }
                let pool_input: Vec<(f64, bool, _)> = reports
                    .iter()
                    .map(|r| (r.score, r.eligible, r.clone()))
                    .collect();
                let top = select_warm_pool(pool_input, settings.warm_pool_size);
                let _ = state_bg.db.replace_warm_pool(&profile.to_string(), &top);
                state_bg.emit(WsEvent::new(
                    "pool_updated",
                    json!({ "profile": profile, "routes": state_bg.db.get_warm_pool().unwrap_or_default() }),
                ));
                state_bg.push_log("info", "prober", format!("Probe job {} completed ({} nodes, warm pool={})", job_id_bg, reports.len(), top.len())).await;
            }
            Err(e) => {
                state_bg.push_log("error", "prober", format!("Probe job {} failed: {}", job_id_bg, e)).await;
            }
        }
    });

    Ok(ok(json!({ "job_id": job_id, "node_count": node_count })))
}

pub async fn probe_stop(State(state): State<AppState>) -> Json<Value> {
    state.probe_cancel.store(true, Ordering::Relaxed);
    ok(json!({ "cancelling": true }))
}

pub async fn get_pool(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(ok(serde_json::to_value(state.db.get_warm_pool()?)?))
}

pub async fn select_pool_route(
    State(state): State<AppState>,
    Json(req): Json<PoolSelectRequest>,
) -> AppResult<Json<Value>> {
    let mut g = state.active_singbox.lock().await;
    let sb = g
        .as_mut()
        .ok_or_else(|| AppError::Engine("Active sing-box is not running".into()))?;
    sb.switch_route(&req.tag).await?;
    Ok(ok(json!({ "active_route": req.tag })))
}

pub async fn get_warp(State(state): State<AppState>) -> Json<Value> {
    let s = state.settings.read().await;
    let running = state.warp_runner.lock().await.is_some();
    ok(json!({
        "running": running,
        "enabled": s.warp_enabled,
        "mode": s.warp_mode,
        "country": s.warp_country,
        "local_port": s.warp_plus_port,
        "auto_detour": s.warp_auto_detour,
    }))
}

pub async fn configure_warp(
    State(state): State<AppState>,
    Json(req): Json<WarpConfigRequest>,
) -> AppResult<Json<Value>> {
    // Smart Coexistence: block UDP-in-UDP warp-plus while Speedo Scorpion is active unless explicitly forced.
    if req.enabled && req.force != Some(true) {
        let mode_str = state.settings.read().await.speedo_coexistence_mode.clone();
        let speedo = inspect_speedo(&mode_str);
        if speedo.connected {
            let msg = format!(
                "Speedo adapter '{}' ({}) is currently active. Starting warp-plus inside an active TUN tunnel causes UDP-in-UDP conflicts and disconnects. Disconnect Speedo first, or explicitly override with force=true.",
                speedo.active_adapter.as_deref().unwrap_or("Speedo"),
                speedo.adapter_ip.as_deref().unwrap_or("connected")
            );
            state.push_log("warn", "coexistence", msg.clone()).await;
            return Err(AppError::Config(msg));
        }
    }

    let mut s = state.settings.write().await;
    s.warp_enabled = req.enabled;
    if let Some(m) = req.mode {
        s.warp_mode = m;
    }
    if let Some(c) = req.country {
        s.warp_country = c;
    }
    if let Some(d) = req.auto_detour {
        s.warp_auto_detour = d;
    }
    let snapshot = s.clone();
    drop(s);
    state.db.save_settings(&snapshot)?;

    let mut guard = state.warp_runner.lock().await;
    if let Some(mut old) = guard.take() {
        old.stop().await;
    }
    if snapshot.warp_enabled {
        let wp_exe = discover_binary(&state.paths, BinaryKind::WarpPlus)
            .path
            .ok_or_else(|| AppError::Engine("warp-plus binary not found".into()))?;
        state
            .push_log(
                "info",
                "warp-plus",
                format!(
                    "Starting warp-plus (mode={}, country={}, port={}, timeout={}s)...",
                    snapshot.warp_mode,
                    snapshot.warp_country,
                    snapshot.warp_plus_port,
                    snapshot.warp_timeout_sec
                ),
            )
            .await;
        match WarpPlusRunner::start(
            &state.paths,
            &wp_exe,
            &WarpPlusConfig {
                mode: parse_warp_mode(&snapshot.warp_mode),
                country: parse_warp_country(&snapshot.warp_country),
                bind_port: snapshot.warp_plus_port,
                scan: true,
                endpoint: None,
                startup_timeout_secs: snapshot.warp_timeout_sec,
            },
        )
        .await
        {
            Ok(runner) => {
                state
                    .push_log(
                        "info",
                        "warp-plus",
                        format!("warp-plus SOCKS5 ready on 127.0.0.1:{}", snapshot.warp_plus_port),
                    )
                    .await;
                *guard = Some(runner);
            }
            Err(e) => {
                state
                    .push_log("error", "warp-plus", format!("warp-plus failed to start: {}", e))
                    .await;
                return Err(e);
            }
        }
    }

    Ok(ok(json!({
        "running": guard.is_some(),
        "mode": snapshot.warp_mode,
        "country": snapshot.warp_country,
        "local_port": snapshot.warp_plus_port,
    })))
}

pub async fn windscribe_status(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let info = discover_binary(&state.paths, BinaryKind::WindscribeCli);
    let overview = inspect_windscribe(info.path.as_deref(), info.version).await;
    Ok(ok(serde_json::to_value(overview)?))
}

pub async fn windscribe_scan(
    State(state): State<AppState>,
    Json(req): Json<WindscribeScanRequest>,
) -> AppResult<Json<Value>> {
    if !state.safety.allow_live_windscribe {
        return Err(AppError::Config(
            "Live Windscribe scanning is disabled by safety guardrails. Restart CleanPulse with --live-windscribe to enable it.".into(),
        ));
    }
    let ws_exe = discover_binary(&state.paths, BinaryKind::WindscribeCli)
        .path
        .ok_or_else(|| AppError::Engine("windscribe-cli not found".into()))?;

    let settings = state.settings.read().await.clone();
    let pcfg = PipelineConfig {
        profile: settings.active_profile,
        weights: settings
            .custom_weights
            .clone()
            .unwrap_or_else(|| ScoringWeights::for_profile(settings.active_profile)),
        blocked_countries: settings.blocked_countries,
        custom_urls: settings.custom_probe_urls,
        min_throughput_kbps: settings.min_throughput_kbps,
        max_rtt_ms: settings.max_rtt_ms,
    };

    let scan_id = Uuid::new_v4().to_string();
    let sid_bg = scan_id.clone();
    let plan = WindscribeScanPlan {
        locations: req.locations,
        protocols: req.protocols,
        max_ports_per_proto: req.max_ports_per_proto.unwrap_or(2),
        amneziawg_preset: req.amneziawg_preset,
    };
    let st_bg = state.clone();

    tokio::spawn(async move {
        let st_prog = st_bg.clone();
        let sid_prog = sid_bg.clone();
        let res = run_sequential_scan(
            &ws_exe,
            &plan,
            &pcfg,
            st_bg.windscribe_lock.clone(),
            st_bg.windscribe_cancel.clone(),
            st_bg.safety.allow_live_windscribe,
            move |done, total, loc, proto, port, status, item| {
                st_prog.emit(WsEvent::new(
                    "windscribe_progress",
                    json!({
                        "scan_id": sid_prog,
                        "done": done,
                        "total": total,
                        "location": loc,
                        "protocol": proto,
                        "port": port,
                        "state": status,
                        "result": item,
                    }),
                ));
            },
        )
        .await;
        match res {
            Ok(results) => {
                let _ = st_bg.db.save_windscribe_results(&results);
                st_bg.push_log("info", "windscribe", format!("Sequential scan {} finished ({} results)", sid_bg, results.len())).await;
            }
            Err(e) => {
                st_bg.push_log("error", "windscribe", format!("Sequential scan {} failed: {}", sid_bg, e)).await;
            }
        }
    });

    Ok(ok(json!({ "scan_id": scan_id })))
}

pub async fn windscribe_stop(State(state): State<AppState>) -> Json<Value> {
    state.windscribe_cancel.store(true, Ordering::Relaxed);
    ok(json!({ "cancelling": true }))
}

pub async fn windscribe_results(State(state): State<AppState>) -> AppResult<Json<Value>> {
    Ok(ok(serde_json::to_value(state.db.list_windscribe_results()?)?))
}

pub async fn windscribe_connect(
    State(state): State<AppState>,
    Json(req): Json<WindscribeConnectRequest>,
) -> AppResult<Json<Value>> {
    let ws_exe = discover_binary(&state.paths, BinaryKind::WindscribeCli)
        .path
        .ok_or_else(|| AppError::Engine("windscribe-cli not found".into()))?;
    let out = connect_windscribe(
        &ws_exe,
        &req.location,
        &req.protocol,
        req.port,
        state.safety.allow_live_windscribe,
    )
    .await?;
    Ok(ok(json!({ "output": out })))
}

pub async fn windscribe_disconnect(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let ws_exe = discover_binary(&state.paths, BinaryKind::WindscribeCli)
        .path
        .ok_or_else(|| AppError::Engine("windscribe-cli not found".into()))?;
    let out = disconnect_windscribe(&ws_exe, state.safety.allow_live_windscribe).await?;
    Ok(ok(json!({ "output": out })))
}

pub async fn get_routing(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let s = state.settings.read().await;
    let rules = state.db.list_routing_rules()?;
    let direct_rules: Vec<String> = rules
        .iter()
        .filter(|r| r.rule_type == "direct")
        .map(|r| r.value.clone())
        .collect();
    let proxy_rules: Vec<String> = rules
        .iter()
        .filter(|r| r.rule_type == "proxy")
        .map(|r| r.value.clone())
        .collect();
    Ok(ok(json!({
        "rulesets": get_rulesets_status(&state.paths),
        "bypass_ir": s.bypass_ir,
        "direct_rules": direct_rules,
        "proxy_rules": proxy_rules,
        "dns_local": s.dns_local,
        "dns_remote_host": s.dns_remote_host,
    })))
}

pub async fn update_routing(
    State(state): State<AppState>,
    Json(req): Json<UpdateRoutingRequest>,
) -> AppResult<Json<Value>> {
    if req.direct_rules.is_some() || req.proxy_rules.is_some() {
        let existing = state.db.list_routing_rules()?;
        let direct = req.direct_rules.unwrap_or_else(|| {
            existing.iter().filter(|r| r.rule_type == "direct").map(|r| r.value.clone()).collect()
        });
        let proxy = req.proxy_rules.unwrap_or_else(|| {
            existing.iter().filter(|r| r.rule_type == "proxy").map(|r| r.value.clone()).collect()
        });
        state.db.replace_routing_rules(&direct, &proxy)?;
    }
    let mut s = state.settings.write().await;
    if let Some(b) = req.bypass_ir {
        s.bypass_ir = b;
    }
    if let Some(dl) = req.dns_local {
        s.dns_local = dl;
    }
    if let Some(dr) = req.dns_remote_host {
        s.dns_remote_host = dr;
    }
    let snap = s.clone();
    drop(s);
    state.db.save_settings(&snap)?;
    Ok(ok(json!({ "updated": true })))
}

pub async fn update_rulesets(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let proxy_url = {
        let g = state.active_singbox.lock().await;
        g.as_ref().map(|sb| format!("socks5h://127.0.0.1:{}", sb.mixed_port))
    };
    let report = update_iran_rulesets(&state.paths, proxy_url.as_deref()).await?;
    Ok(ok(serde_json::to_value(report)?))
}

pub async fn get_lan(State(state): State<AppState>) -> Json<Value> {
    let s = state.settings.read().await;
    ok(serde_json::to_value(build_lan_info(&s)).unwrap_or(Value::Null))
}

pub async fn update_lan(
    State(state): State<AppState>,
    Json(req): Json<UpdateLanRequest>,
) -> AppResult<Json<Value>> {
    let mut s = state.settings.write().await;
    s.lan_enabled = req.enabled;
    if let Some(ip) = req.selected_ip {
        s.lan_selected_ip = if ip.trim().is_empty() { None } else { Some(ip.trim().to_string()) };
    }
    if let Some(a) = req.auth_enabled {
        s.lan_auth_enabled = a;
    }
    if let Some(u) = req.username {
        s.lan_username = u;
    }
    if let Some(p) = req.password {
        s.lan_password = p;
    }
    if let Some(d) = req.dashboard_lan_enabled {
        s.dashboard_lan_enabled = d;
    }
    let info = build_lan_info(&s);
    let snap = s.clone();
    drop(s);
    state.db.save_settings(&snap)?;
    Ok(ok(serde_json::to_value(info)?))
}

pub async fn update_sysproxy(
    State(state): State<AppState>,
    Json(req): Json<SysProxyRequest>,
) -> AppResult<Json<Value>> {
    let port = state.settings.read().await.mixed_port;
    if req.enabled {
        enable_system_proxy(&state.paths, "127.0.0.1", port, state.safety.allow_system_proxy)?;
    } else {
        let _ = restore_system_proxy_if_needed(&state.paths)?;
    }
    let mut s = state.settings.write().await;
    s.sysproxy_enabled = req.enabled;
    let snap = s.clone();
    drop(s);
    state.db.save_settings(&snap)?;
    Ok(ok(json!({ "system_proxy": req.enabled })))
}

pub async fn get_settings(State(state): State<AppState>) -> Json<Value> {
    let s = state.settings.read().await;
    ok(serde_json::to_value(&*s).unwrap_or(Value::Null))
}

pub async fn update_settings(
    State(state): State<AppState>,
    Json(req): Json<UpdateSettingsRequest>,
) -> AppResult<Json<Value>> {
    let mut s = state.settings.write().await;
    if let Some(p) = req.active_profile {
        s.active_profile = p;
    }
    if let Some(w) = req.custom_weights {
        s.custom_weights = Some(w);
    }
    if let Some(u) = req.custom_probe_urls {
        s.custom_probe_urls = u;
    }
    if let Some(b) = req.blocked_countries {
        s.blocked_countries = b;
    }
    if let Some(i) = req.watchdog_interval_sec {
        s.watchdog_interval_sec = i.max(10);
    }
    if let Some(t) = req.spike_threshold_ms {
        s.spike_threshold_ms = t;
    }
    if let Some(m) = req.min_throughput_kbps {
        s.min_throughput_kbps = m;
    }
    if let Some(bs) = req.batch_size {
        s.batch_size = bs.clamp(1, 32);
    }
    if let Some(mp) = req.mixed_port {
        if mp < 1024 {
            return Err(AppError::Config("mixed_port must be >= 1024".into()));
        }
        if mp == s.clash_api_port || mp == s.warp_plus_port || mp == s.dashboard_port {
            return Err(AppError::Config(format!(
                "mixed_port {} collides with an internal CleanPulse port ({}, {}, or {})",
                mp, s.clash_api_port, s.warp_plus_port, s.dashboard_port
            )));
        }
        s.mixed_port = mp;
    }
    if let Some(wt) = req.warp_timeout_sec {
        s.warp_timeout_sec = wt.clamp(10, 120);
    }
    let snap = s.clone();
    drop(s);
    state.db.save_settings(&snap)?;
    Ok(ok(serde_json::to_value(snap)?))
}

pub async fn binaries(State(state): State<AppState>) -> Json<Value> {
    ok(json!({
        "sing_box": discover_binary(&state.paths, BinaryKind::SingBox),
        "warp_plus": discover_binary(&state.paths, BinaryKind::WarpPlus),
        "windscribe_cli": discover_binary(&state.paths, BinaryKind::WindscribeCli),
    }))
}

pub async fn install_binary_route(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> AppResult<Json<Value>> {
    let kind = match name.as_str() {
        "sing-box" | "sing_box" => BinaryKind::SingBox,
        "warp-plus" | "warp_plus" => BinaryKind::WarpPlus,
        _ => return Err(AppError::NotFound(format!("Unknown installable binary '{}'", name))),
    };
    let info = install_binary(&state.paths, kind, None).await?;
    Ok(ok(serde_json::to_value(info)?))
}

pub async fn get_logs(
    State(state): State<AppState>,
    Query(q): Query<LogsQuery>,
) -> Json<Value> {
    let limit = q.limit.unwrap_or(100);
    let ring = state.log_ring.lock().await;
    let items: Vec<_> = ring
        .iter()
        .rev()
        .filter(|e| {
            q.level
                .as_deref()
                .map(|l| e.level.eq_ignore_ascii_case(l))
                .unwrap_or(true)
        })
        .take(limit)
        .cloned()
        .collect();
    ok(serde_json::to_value(items).unwrap_or(Value::Null))
}

pub async fn get_telemetry(State(state): State<AppState>) -> Json<Value> {
    let ring = state.telemetry_ring.lock().await;
    let items: Vec<Value> = ring.iter().cloned().collect();
    ok(serde_json::to_value(items).unwrap_or(Value::Null))
}

pub async fn speedo_status(State(state): State<AppState>) -> Json<Value> {
    let mode = state.settings.read().await.speedo_coexistence_mode.clone();
    let info = inspect_speedo(&mode);
    let last_probe = state.speedo_last_probe.read().await.clone();
    ok(json!({
        "status": info,
        "last_probe": last_probe,
    }))
}

pub async fn speedo_probe(State(state): State<AppState>) -> AppResult<Json<Value>> {
    let settings = state.settings.read().await.clone();
    let speedo = inspect_speedo(&settings.speedo_coexistence_mode);
    if !speedo.connected {
        return Err(AppError::Config(
            "Speedo tunnel is not currently connected. Connect Speedo first or use CleanPulse's sing-box pool.".into(),
        ));
    }

    let pcfg = PipelineConfig {
        profile: settings.active_profile,
        weights: settings
            .custom_weights
            .clone()
            .unwrap_or_else(|| ScoringWeights::for_profile(settings.active_profile)),
        blocked_countries: settings.blocked_countries,
        custom_urls: settings.custom_probe_urls,
        min_throughput_kbps: settings.min_throughput_kbps,
        max_rtt_ms: settings.max_rtt_ms,
    };

    state
        .push_log("info", "speedo", "Running gentle single-connection Clean-IP check on active Speedo tunnel...")
        .await;
    let label = speedo
        .active_adapter
        .as_deref()
        .unwrap_or("Speedo Active Tunnel");
    let report =
        run_four_stage_pipeline("speedo-active", label, "sing-tun", true, None, &pcfg).await;

    state.set_speedo_last_probe(report.clone()).await;
    state
        .push_log(
            "info",
            "speedo",
            format!(
                "Speedo health check complete: score={:.1}/100, rtt={:?}ms, country={:?}",
                report.score, report.rtt_ms, report.country
            ),
        )
        .await;

    Ok(ok(serde_json::to_value(report)?))
}

pub async fn speedo_coexistence(
    State(state): State<AppState>,
    Json(req): Json<SpeedoCoexistenceRequest>,
) -> AppResult<Json<Value>> {
    let valid = match req.mode.as_str() {
        "yield" | "auto_takeover" | "manual" => req.mode,
        other => {
            return Err(AppError::Config(format!(
                "Invalid coexistence mode '{}' (expected 'yield', 'auto_takeover', or 'manual')",
                other
            )));
        }
    };
    let mut s = state.settings.write().await;
    s.speedo_coexistence_mode = valid.clone();
    let snap = s.clone();
    drop(s);
    state.db.save_settings(&snap)?;
    let info = inspect_speedo(&valid);
    state.emit(WsEvent::new(
        "speedo_status",
        serde_json::to_value(&info).unwrap_or(Value::Null),
    ));
    Ok(ok(serde_json::to_value(info)?))
}
