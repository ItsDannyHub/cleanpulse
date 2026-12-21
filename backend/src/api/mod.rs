pub mod dto;
pub mod routes;
pub mod ws;

use crate::state::AppState;
use axum::{
    response::Html,
    routing::{get, post, put},
    Router,
};
use std::path::{Path, PathBuf};
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::{ServeDir, ServeFile};

pub fn resolve_frontend_dir(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = explicit {
        if dir.join("index.html").is_file() {
            return Some(dir.to_path_buf());
        }
    }
    let mut candidates = vec![
        PathBuf::from("frontend/dist"),
        PathBuf::from("../frontend/dist"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("frontend"));
            candidates.push(parent.join("frontend/dist"));
            candidates.push(parent.join("../../../frontend/dist"));
            candidates.push(parent.join("../../../../frontend/dist"));
        }
    }
    candidates.into_iter().find(|p| p.join("index.html").is_file())
}

pub fn build_router(state: AppState, frontend_dir: Option<PathBuf>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let api = Router::new()
        .route("/api/v1/health", get(routes::health))
        .route("/api/v1/status", get(routes::status))
        .route("/api/v1/core/start", post(routes::core_start))
        .route("/api/v1/core/stop", post(routes::core_stop))
        .route("/api/v1/core/failover", post(routes::core_failover))
        .route(
            "/api/v1/sources",
            get(routes::list_sources).post(routes::create_source),
        )
        .route(
            "/api/v1/sources/{id}",
            put(routes::update_source).delete(routes::delete_source),
        )
        .route("/api/v1/sources/{id}/refresh", post(routes::refresh_source))
        .route("/api/v1/nodes", get(routes::list_nodes))
        .route("/api/v1/probe/run", post(routes::probe_run))
        .route("/api/v1/probe/stop", post(routes::probe_stop))
        .route("/api/v1/pool", get(routes::get_pool))
        .route("/api/v1/pool/select", post(routes::select_pool_route))
        .route("/api/v1/warp", get(routes::get_warp))
        .route("/api/v1/warp/config", post(routes::configure_warp))
        .route("/api/v1/windscribe/status", get(routes::windscribe_status))
        .route("/api/v1/windscribe/scan", post(routes::windscribe_scan))
        .route("/api/v1/windscribe/stop", post(routes::windscribe_stop))
        .route("/api/v1/windscribe/results", get(routes::windscribe_results))
        .route("/api/v1/windscribe/connect", post(routes::windscribe_connect))
        .route(
            "/api/v1/windscribe/disconnect",
            post(routes::windscribe_disconnect),
        )
        .route(
            "/api/v1/routing",
            get(routes::get_routing).put(routes::update_routing),
        )
        .route("/api/v1/routing/rulesets/update", post(routes::update_rulesets))
        .route("/api/v1/lan", get(routes::get_lan).put(routes::update_lan))
        .route("/api/v1/sysproxy", put(routes::update_sysproxy))
        .route(
            "/api/v1/settings",
            get(routes::get_settings).put(routes::update_settings),
        )
        .route("/api/v1/binaries", get(routes::binaries))
        .route(
            "/api/v1/binaries/{name}/install",
            post(routes::install_binary_route),
        )
        .route("/api/v1/logs", get(routes::get_logs))
        .route("/api/v1/telemetry", get(routes::get_telemetry))
        .route("/api/v1/speedo/status", get(routes::speedo_status))
        .route("/api/v1/speedo/probe", post(routes::speedo_probe))
        .route(
            "/api/v1/speedo/coexistence",
            put(routes::speedo_coexistence),
        )
        .route("/api/v1/ws", get(ws::ws_handler))
        .with_state(state);

    let router = if let Some(dir) = frontend_dir {
        let index_file = dir.join("index.html");
        let serve = ServeDir::new(&dir).not_found_service(ServeFile::new(index_file));
        api.fallback_service(serve)
    } else {
        api.fallback(|| async {
            Html(
                "<!doctype html><html><body style='background:#0b1120;color:#e2e8f0;font-family:system-ui;padding:2rem'><h1>CleanPulse Backend Running</h1><p>Frontend build not found. Build <code>frontend/dist</code> with <code>npm.cmd run build</code> (Windows) or <code>npm run build</code> (Linux).</p></body></html>",
            )
        })
    };

    router.layer(cors)
}
