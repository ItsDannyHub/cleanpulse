mod api;
mod config;
mod db;
mod engines;
mod error;
mod harvester;
mod platform;
mod prober;
mod state;
mod watchdog;

use clap::{Parser, Subcommand};
use config::{AppPaths, ScoringProfile, ScoringWeights};
use db::Database;
use engines::bootstrap::{discover_binary, install_binary, BinaryKind};
use engines::singbox::config_gen::{
    build_active_mixed_config, build_active_tun_config, build_probe_batch_config,
    build_warp_detour_config, ActiveConfigParams, WarpDetourSpec,
};
use engines::singbox::rulesets::update_iran_rulesets;
use engines::singbox::{check_config, ActiveSingBox};
use engines::warp_plus::{WarpCountry, WarpMode, WarpPlusConfig, WarpPlusRunner};
use harvester::fetcher::fetch_subscription;
use harvester::parser::parse_uri;
use platform::sysproxy::restore_system_proxy_if_needed;
use prober::parallel::probe_nodes_parallel;
use prober::pipeline::{run_four_stage_pipeline, PipelineConfig};
use serde_json::json;
use state::{AppState, SafetyFlags, WsEvent};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::watch;
use tracing::{info, warn};
use uuid::Uuid;

#[derive(Parser)]
#[command(name = "cleanpulse", version, about = "CleanPulse proxy/VPN orchestrator (Phase 2)")]
struct Cli {
    /// Immediately restore prior Windows/OS System Proxy settings from recovery snapshot if present.
    #[arg(long)]
    restore_proxy: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Discover and auto-download pinned sing-box v1.14.4 and warp-plus v1.2.6 binaries.
    Bootstrap {
        /// Optional proxy URL for GitHub downloads (e.g. socks5h://127.0.0.1:10818)
        #[arg(long)]
        proxy: Option<String>,
    },
    /// Generate all 4 sing-box v1.14.4 config templates and validate them via `sing-box check -c`.
    CheckTemplates,
    /// Download/update Iran rule-sets (geoip-ir.srs & geosite-ir.srs) via dual mirrors with offline fallback.
    UpdateRulesets {
        /// Optional proxy URL for download detour
        #[arg(long)]
        proxy: Option<String>,
    },
    /// Restore prior System Proxy settings from recovery file (idempotent).
    RestoreProxy,
    /// Safe isolated active-router verification (binds 127.0.0.1:10818 & Clash API 127.0.0.1:19090, never touches OS proxy/TUN).
    VerifyActive {
        #[arg(long, default_value_t = 10818)]
        mixed_port: u16,
        #[arg(long, default_value_t = 19090)]
        clash_port: u16,
    },
    /// Run the 4-stage Clean-IP verification pipeline from the CLI.
    ProbeCli {
        /// Probe a single proxy URI via ephemeral sing-box (ports 19000-19100)
        #[arg(long)]
        uri: Option<String>,
        /// Fetch & probe a public subscription URL in parallel
        #[arg(long)]
        source: Option<String>,
        /// Run built-in warp-plus v1.2.6 (local SOCKS5 only on port 10828) and probe it
        #[arg(long, value_enum)]
        warp_mode: Option<WarpMode>,
        /// Exit country for warp-plus psiphon mode
        #[arg(long, value_enum, default_value_t = WarpCountry::Us)]
        country: WarpCountry,
        /// Probe directly over current interface (note: routes through any active VPN like Speedo)
        #[arg(long)]
        direct: bool,
        /// Scoring preset
        #[arg(long, value_enum, default_value_t = ScoringProfile::AiDev)]
        profile: ScoringProfile,
        /// Limit nodes probed from a subscription source
        #[arg(long, default_value_t = 12)]
        limit: usize,
    },
    /// Start the CleanPulse REST/WS API server (safe defaults: no OS proxy, no TUN, no live Windscribe).
    Serve {
        /// Dashboard/API listen port (binds 127.0.0.1)
        #[arg(long)]
        port: Option<u16>,
        /// Override local mixed proxy port (default 10818)
        #[arg(long)]
        mixed_port: Option<u16>,
        /// Optional path to built Vue SPA directory (`frontend/dist`)
        #[arg(long)]
        frontend_dir: Option<PathBuf>,
        /// Explicitly allow System Proxy modifications (off by default)
        #[arg(long)]
        enable_system_proxy: bool,
        /// Explicitly allow TUN adapter creation (off by default)
        #[arg(long)]
        enable_tun: bool,
        /// Explicitly allow live windscribe-cli connect/disconnect/scan (off by default)
        #[arg(long)]
        live_windscribe: bool,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "cleanpulse=info".into()),
        )
        .init();

    let paths = AppPaths::resolve()?;
    let cli = Cli::parse();

    // Crash-safe recovery check whenever a prior run left a recovery snapshot behind.
    if cli.restore_proxy {
        let restored = restore_system_proxy_if_needed(&paths)?;
        println!(
            "restore-proxy: {}",
            if restored {
                "restored from recovery snapshot"
            } else {
                "no recovery snapshot present (nothing changed)"
            }
        );
        return Ok(());
    }
    if paths.sysproxy_recovery_path.is_file() {
        warn!("Detected leftover sysproxy recovery file from an unclean exit; restoring now...");
        let _ = restore_system_proxy_if_needed(&paths);
    }

    let db = Database::open(&paths.db_path)?;
    let mut settings = db.load_settings()?;

    // Keep isolated default ports even when upgrading an older Phase 1 DB record still pointing at 10808.
    if settings.mixed_port == 10808 {
        settings.mixed_port = config::DEFAULT_MIXED_PORT;
        settings.clash_api_port = config::DEFAULT_CLASH_API_PORT;
        settings.warp_plus_port = config::DEFAULT_WARP_PLUS_PORT;
        let _ = db.save_settings(&settings);
    }

    match cli.command.unwrap_or(Commands::Serve {
        port: None,
        mixed_port: None,
        frontend_dir: None,
        enable_system_proxy: false,
        enable_tun: false,
        live_windscribe: false,
    }) {
        Commands::Bootstrap { proxy } => {
            println!("Data dir: {}", paths.data_dir.display());
            for kind in [BinaryKind::SingBox, BinaryKind::WarpPlus] {
                let info = discover_binary(&paths, kind);
                if info.path.is_some() {
                    println!(
                        "[OK] {} already present at {} ({:?}, source={})",
                        kind.display_name(),
                        info.path.unwrap().display(),
                        info.version,
                        info.source
                    );
                } else {
                    match install_binary(&paths, kind, proxy.as_deref()).await {
                        Ok(inst) => println!(
                            "[INSTALLED] {} -> {} ({:?})",
                            kind.display_name(),
                            inst.path.unwrap().display(),
                            inst.version
                        ),
                        Err(e) => eprintln!("[FAILED] {}: {}", kind.display_name(), e),
                    }
                }
            }
            let ws = discover_binary(&paths, BinaryKind::WindscribeCli);
            println!(
                "[OPTIONAL] windscribe-cli: path={:?}, version={:?}, source={}",
                ws.path, ws.version, ws.source
            );
        }
        Commands::CheckTemplates => {
            let sb = discover_binary(&paths, BinaryKind::SingBox);
            let sb_path = sb.path.ok_or_else(|| {
                anyhow::anyhow!(
                    "sing-box binary missing. Run `cleanpulse bootstrap` first.\n{}",
                    sb.manual_drop_in_hint.unwrap_or_default()
                )
            })?;

            let vless = parse_uri("vless://11111111-2222-3333-4444-555555555555@example.com:443?encryption=none&security=reality&sni=www.microsoft.com&fp=chrome&pbk=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&sid=a1b2&type=tcp#Sample-VLESS")?;
            let trojan = parse_uri("trojan://samplepw@example.org:443?sni=example.org&type=ws&path=/ws#Sample-Trojan")?;
            let hy2 = parse_uri("hy2://samplepw@hy.example.com:443?sni=hy.example.com&obfs=salamander&obfs-password=obf#Sample-Hy2")?;
            let wg = parse_uri("wireguard://YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE=@162.159.192.1:500?publickey=bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=&address=172.16.0.2/32&reserved=0,0,0&mtu=1280#Sample-WG")?;

            let params = ActiveConfigParams {
                listen_addr: "127.0.0.1".into(),
                mixed_port: settings.mixed_port,
                mixed_auth: None,
                clash_api_port: settings.clash_api_port,
                clash_secret: "test-secret".into(),
                bypass_ir: true,
                custom_direct_domains: vec!["shaparak.ir".into()],
                custom_proxy_domains: vec!["gemini.google.com".into()],
                dns_local: settings.dns_local.clone(),
                dns_remote_host: settings.dns_remote_host.clone(),
                pool_nodes: vec![
                    ("pool-1".into(), vless.clone()),
                    ("pool-2".into(), trojan.clone()),
                    ("pool-3".into(), hy2.clone()),
                    ("pool-4".into(), wg.clone()),
                ],
                include_warp_plus_port: Some(settings.warp_plus_port),
                download_detour: Some("active-select".into()),
                use_local_srs_if_present: true,
                allow_remote_srs: true,
            };

            let templates = vec![
                ("template-a-mixed.json", build_active_mixed_config(&paths, &params)),
                ("template-b-tun-split-dns.json", build_active_tun_config(&paths, &params)),
                (
                    "template-c-probe-batch.json",
                    build_probe_batch_config(&[(19000, &vless), (19001, &trojan), (19002, &wg)]),
                ),
                (
                    "template-d-warp-detour.json",
                    build_warp_detour_config(
                        &vless,
                        &WarpDetourSpec {
                            private_key: "YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE=".into(),
                            ..WarpDetourSpec::default()
                        },
                        settings.mixed_port,
                        settings.warp_plus_port,
                    ),
                ),
            ];

            let mut failed = false;
            for (name, val) in templates {
                let path = paths.runtime_dir.join(name);
                std::fs::write(&path, serde_json::to_string_pretty(&val)?)?;
                match check_config(&sb_path, &path) {
                    Ok(out) => {
                        if out.is_empty() {
                            println!("[PASS] {} -> OK", name);
                        } else {
                            println!("[PASS] {} -> OK ({})", name, out);
                        }
                    }
                    Err(e) => {
                        eprintln!("[FAIL] {} -> {}", name, e);
                        failed = true;
                    }
                }
            }
            if failed {
                std::process::exit(1);
            }
        }
        Commands::UpdateRulesets { proxy } => {
            let report = update_iran_rulesets(&paths, proxy.as_deref()).await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Commands::RestoreProxy => {
            let restored = restore_system_proxy_if_needed(&paths)?;
            println!(
                "restore-proxy: {}",
                if restored {
                    "restored from recovery snapshot"
                } else {
                    "no recovery snapshot present (nothing changed)"
                }
            );
        }
        Commands::VerifyActive {
            mixed_port,
            clash_port,
        } => {
            let sb_exe = discover_binary(&paths, BinaryKind::SingBox)
                .path
                .ok_or_else(|| anyhow::anyhow!("sing-box binary missing"))?;
            let dummy = parse_uri("vless://11111111-2222-3333-4444-555555555555@example.com:443?security=tls&sni=example.com#Dummy-Test")?;
            let params = ActiveConfigParams {
                listen_addr: "127.0.0.1".into(),
                mixed_port,
                mixed_auth: None,
                clash_api_port: clash_port,
                clash_secret: Uuid::new_v4().to_string(),
                bypass_ir: true,
                custom_direct_domains: vec![],
                custom_proxy_domains: vec![],
                dns_local: settings.dns_local.clone(),
                dns_remote_host: settings.dns_remote_host.clone(),
                pool_nodes: vec![("pool-1".into(), dummy)],
                include_warp_plus_port: None,
                download_detour: None,
                use_local_srs_if_present: true,
                allow_remote_srs: false,
            };
            let mut active = ActiveSingBox::start(&paths, &sb_exe, &params, false, false).await?;
            let ver = active.clash_api.version().await?;
            let proxies = active.clash_api.proxies().await?;
            let count = proxies["proxies"].as_object().map(|m| m.len()).unwrap_or(0);
            active.switch_route("direct").await?;
            let active_after = active.active_tag.clone();
            active.stop().await;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "ok": true,
                    "mixed_port": mixed_port,
                    "clash_api": format!("127.0.0.1:{}", clash_port),
                    "clash_version": ver.version,
                    "proxy_entries": count,
                    "switched_to": active_after,
                    "stopped_cleanly": true
                }))?
            );
        }
        Commands::ProbeCli {
            uri,
            source,
            warp_mode,
            country,
            direct,
            profile,
            limit,
        } => {
            let pcfg = PipelineConfig {
                profile,
                weights: ScoringWeights::for_profile(profile),
                blocked_countries: settings.blocked_countries.clone(),
                custom_urls: settings.custom_probe_urls.clone(),
                min_throughput_kbps: settings.min_throughput_kbps,
                max_rtt_ms: settings.max_rtt_ms,
            };

            if direct {
                let r = run_four_stage_pipeline("direct", "Direct Interface (via active system tunnel)", "direct", true, None, &pcfg).await;
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else if let Some(mode) = warp_mode {
                let wp = discover_binary(&paths, BinaryKind::WarpPlus);
                let wp_exe = wp.path.ok_or_else(|| {
                    anyhow::anyhow!(
                        "warp-plus missing. Run `cleanpulse bootstrap` first.\n{}",
                        wp.manual_drop_in_hint.unwrap_or_default()
                    )
                })?;
                let mut runner = WarpPlusRunner::start(
                    &paths,
                    &wp_exe,
                    &WarpPlusConfig {
                        mode,
                        country,
                        bind_port: settings.warp_plus_port,
                        scan: true,
                        endpoint: None,
                        startup_timeout_secs: settings.warp_timeout_sec,
                    },
                )
                .await?;
                let socks = runner.socks_url();
                let r = run_four_stage_pipeline(
                    "warp-plus",
                    &format!("warp-plus ({})", mode),
                    "warp-plus",
                    false,
                    Some(&socks),
                    &pcfg,
                )
                .await;
                runner.stop().await;
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                let sb = discover_binary(&paths, BinaryKind::SingBox);
                let sb_exe = sb.path.ok_or_else(|| {
                    anyhow::anyhow!(
                        "sing-box missing. Run `cleanpulse bootstrap` first.\n{}",
                        sb.manual_drop_in_hint.unwrap_or_default()
                    )
                })?;
                let mut nodes = Vec::new();
                if let Some(u) = uri {
                    nodes.push(parse_uri(&u)?);
                }
                if let Some(src_url) = source {
                    let fetched = fetch_subscription(&src_url, None).await?;
                    let stats = db.upsert_nodes(None, &fetched)?;
                    info!("Fetched {} nodes (added={}, updated={})", fetched.len(), stats.added, stats.updated);
                    nodes.extend(fetched.into_iter().take(limit));
                }
                if nodes.is_empty() {
                    anyhow::bail!("Provide --uri, --source, --warp-mode, or --direct");
                }
                let reports = probe_nodes_parallel(&paths, &sb_exe, &nodes, settings.batch_size, &pcfg).await?;
                for r in &reports {
                    let _ = db.save_probe_result(r);
                }
                println!("{}", serde_json::to_string_pretty(&reports)?);
            }
        }
        Commands::Serve {
            port,
            mixed_port,
            frontend_dir,
            enable_system_proxy,
            enable_tun,
            live_windscribe,
        } => {
            if let Some(mp) = mixed_port {
                settings.mixed_port = mp;
            }
            let bind_port = port.unwrap_or(settings.dashboard_port);
            let safety = SafetyFlags {
                allow_system_proxy: enable_system_proxy,
                allow_tun: enable_tun,
                allow_live_windscribe: live_windscribe,
            };
            let state = AppState::new(paths.clone(), db, settings, safety);
            let (stop_tx, stop_rx) = watch::channel(false);
            let wd_handle = watchdog::spawn_watchdog(state.clone(), stop_rx.clone());

            // Gentle one-shot startup Speedo health check so Slim/Expanded views don't start blank.
            // Never modifies Speedo, System Proxy, or TUN; runs only if Speedo is already up.
            let sp_init_state = state.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                if sp_init_state.active_singbox.lock().await.is_some() {
                    return;
                }
                let s = sp_init_state.settings.read().await.clone();
                let sp = engines::speedo::inspect_speedo(&s.speedo_coexistence_mode);
                if !sp.connected {
                    return;
                }
                let pcfg = PipelineConfig {
                    profile: s.active_profile,
                    weights: s
                        .custom_weights
                        .clone()
                        .unwrap_or_else(|| ScoringWeights::for_profile(s.active_profile)),
                    blocked_countries: s.blocked_countries,
                    custom_urls: s.custom_probe_urls,
                    // For passive startup Speedo status check, don't abort at Stage 1 during brief spikes
                    min_throughput_kbps: 0.0,
                    max_rtt_ms: s.max_rtt_ms,
                };
                let label = sp.active_adapter.as_deref().unwrap_or("Speedo Active Tunnel");
                let report = run_four_stage_pipeline(
                    "speedo-active",
                    label,
                    "sing-tun",
                    true,
                    None,
                    &pcfg,
                )
                .await;
                let has_good_cached = sp_init_state
                    .speedo_last_probe
                    .read()
                    .await
                    .as_ref()
                    .map(|p| p.stage_reached >= 2 && p.egress_ip.is_some())
                    .unwrap_or(false);
                if report.stage_reached >= 2 || !has_good_cached {
                    sp_init_state.set_speedo_last_probe(report.clone()).await;
                }
                sp_init_state
                    .push_log(
                        "info",
                        "speedo",
                        format!(
                            "Startup Speedo check: ip={:?} country={:?} score={:.1}/100 rtt={:?}ms",
                            report.egress_ip, report.country, report.score, report.rtt_ms
                        ),
                    )
                    .await;
            });

            // 1s real live telemetry broadcaster (zero fake numbers):
            // - Active sing-box: loopback Clash API /connections for exact DL/UL/conns
            // - Speedo Yield: native GetIfTable2 adapter byte counters + gentle 15s RTT sample (conns=null)
            // - Idle: zero rates & null RTT/conns
            let tel_state = state.clone();
            let mut tel_stop = stop_rx.clone();
            let tel_handle = tokio::spawn(async move {
                let mut prev_clash: Option<(u64, u64)> = None;
                let mut prev_speedo: Option<(u64, u64)> = None;
                #[cfg(target_os = "linux")]
                let mut prev_linux: Option<(u64, u64)> = None;
                #[cfg(target_os = "linux")]
                let mut cached_linux_iface: Option<String> = None;
                let mut tick_count: u64 = 0;
                let mut cached_adapter: Option<String> = None;
                let mut last_rtt_ms: Option<f64> = None;
                let mut baseline_rtt_ms: Option<f64> = None;
                let ping_client = reqwest::Client::builder()
                    .timeout(Duration::from_secs(3))
                    .build()
                    .ok();

                loop {
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                        _ = tel_stop.changed() => {
                            if *tel_stop.borrow() { break; }
                        }
                    }
                    tick_count = tick_count.wrapping_add(1);

                    let clash = {
                        let g = tel_state.active_singbox.lock().await;
                        g.as_ref().map(|sb| sb.clash_api.clone())
                    };

                    let mut source = "idle";
                    let mut up_bps = 0u64;
                    let mut down_bps = 0u64;
                    let mut active_conns: Option<usize> = None;

                    if let Some(api) = clash {
                        source = "sing-box";
                        prev_speedo = None;
                        #[cfg(target_os = "linux")]
                        { prev_linux = None; }
                        if let Ok(val) = api.connections().await {
                            let up = val.get("uploadTotal").and_then(|v| v.as_u64()).unwrap_or(0);
                            let down = val.get("downloadTotal").and_then(|v| v.as_u64()).unwrap_or(0);
                            active_conns = val
                                .get("connections")
                                .and_then(|v| v.as_array())
                                .map(|a| a.len());
                            let (d_rate, u_rate) = engines::speedo::compute_byte_rate(prev_clash, (down, up));
                            down_bps = d_rate;
                            up_bps = u_rate;
                            prev_clash = Some((down, up));
                        }
                        if let Some(pool_rtt) = tel_state
                            .db
                            .get_warm_pool()
                            .ok()
                            .and_then(|p| p.first().and_then(|e| e.rtt_ms))
                        {
                            last_rtt_ms = Some(pool_rtt);
                            baseline_rtt_ms = Some(baseline_rtt_ms.map(|b| b * 0.85 + pool_rtt * 0.15).unwrap_or(pool_rtt));
                        }
                    } else {
                        prev_clash = None;
                        // Refresh Speedo adapter name every 5s (lightweight read-only)
                        if tick_count == 1 || tick_count % 5 == 0 {
                            let mode = tel_state.settings.read().await.speedo_coexistence_mode.clone();
                            let sp = engines::speedo::inspect_speedo(&mode);
                            cached_adapter = if sp.connected { sp.active_adapter } else { None };
                            if !sp.connected {
                                prev_speedo = None;
                            }
                        }

                        if let Some(adapter) = cached_adapter.as_deref() {
                            source = "speedo";
                            if let Some(curr) = engines::speedo::read_speedo_telemetry_bytes(adapter) {
                                let (d_rate, u_rate) = engines::speedo::compute_byte_rate(prev_speedo, curr);
                                down_bps = d_rate;
                                up_bps = u_rate;
                                prev_speedo = Some(curr);
                            }
                            // Seed from last Speedo health probe if available
                            if last_rtt_ms.is_none() {
                                if let Some(pr) = tel_state.speedo_last_probe.read().await.as_ref() {
                                    last_rtt_ms = pr.rtt_ms;
                                    baseline_rtt_ms = pr.rtt_ms;
                                }
                            }
                            // Gentle single RTT check every 15s (never spams Speedo!)
                            if tick_count == 1 || tick_count % 15 == 0 {
                                if let Some(ref c) = ping_client {
                                    let t0 = std::time::Instant::now();
                                    if let Ok(resp) = c.get("https://cp.cloudflare.com/generate_204").send().await {
                                        if resp.status().is_success() || resp.status().as_u16() == 204 {
                                            let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
                                            last_rtt_ms = Some(rtt);
                                            baseline_rtt_ms = Some(
                                                baseline_rtt_ms
                                                    .map(|b| ((b * 0.85 + rtt * 0.15) * 10.0).round() / 10.0)
                                                    .unwrap_or(rtt),
                                            );
                                        }
                                    }
                                }
                            }
                        } else {
                            #[cfg(target_os = "linux")]
                            {
                                if tick_count == 1 || tick_count % 5 == 0 {
                                    let detected = platform::linux_net::detect_active_linux_interface();
                                    if detected != cached_linux_iface {
                                        prev_linux = None;
                                        cached_linux_iface = detected;
                                    }
                                }
                                if let Some(iface) = cached_linux_iface.as_deref() {
                                    if let Some(curr) = platform::linux_net::read_linux_iface_bytes(iface) {
                                        source = "system";
                                        let (d_rate, u_rate) = engines::speedo::compute_byte_rate(prev_linux, curr);
                                        down_bps = d_rate;
                                        up_bps = u_rate;
                                        prev_linux = Some(curr);
                                    } else {
                                        // Interface disappeared (e.g. VPN/TUN dropped); re-detect immediately.
                                        prev_linux = None;
                                        cached_linux_iface = platform::linux_net::detect_active_linux_interface();
                                        if let Some(next_iface) = cached_linux_iface.as_deref() {
                                            if let Some(curr) = platform::linux_net::read_linux_iface_bytes(next_iface) {
                                                source = "system";
                                                prev_linux = Some(curr);
                                            }
                                        }
                                    }
                                    if tick_count == 1 || tick_count % 15 == 0 {
                                        if let Some(ref c) = ping_client {
                                            let t0 = std::time::Instant::now();
                                            if let Ok(resp) = c.get("https://cp.cloudflare.com/generate_204").send().await {
                                                if resp.status().is_success() || resp.status().as_u16() == 204 {
                                                    let rtt = (t0.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
                                                    last_rtt_ms = Some(rtt);
                                                    baseline_rtt_ms = Some(
                                                        baseline_rtt_ms
                                                            .map(|b| ((b * 0.85 + rtt * 0.15) * 10.0).round() / 10.0)
                                                            .unwrap_or(rtt),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                } else {
                                    last_rtt_ms = None;
                                    baseline_rtt_ms = None;
                                }
                            }
                            #[cfg(not(target_os = "linux"))]
                            {
                                last_rtt_ms = None;
                                baseline_rtt_ms = None;
                            }
                        }
                    }

                    tel_state
                        .push_telemetry(json!({
                            "ts": chrono::Utc::now().timestamp_millis(),
                            "source": source,
                            "up_bps": up_bps,
                            "down_bps": down_bps,
                            "active_conns": active_conns,
                            "rtt_ms": last_rtt_ms,
                            "baseline_rtt_ms": baseline_rtt_ms,
                        }))
                        .await;
                }
            });

            // 5s read-only Speedo adapter coexistence monitor
            let sp_state = state.clone();
            let mut sp_stop = stop_rx;
            let sp_handle = tokio::spawn(async move {
                let mut was_connected: Option<bool> = None;
                loop {
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                        _ = sp_stop.changed() => {
                            if *sp_stop.borrow() { break; }
                        }
                    }
                    let mode = sp_state.settings.read().await.speedo_coexistence_mode.clone();
                    let info = engines::speedo::inspect_speedo(&mode);
                    let changed = was_connected.map(|prev| prev != info.connected).unwrap_or(true);
                    if changed {
                        let prev = was_connected.unwrap_or(false);
                        was_connected = Some(info.connected);
                        sp_state.emit(WsEvent::new(
                            "speedo_status",
                            serde_json::to_value(&info).unwrap_or(serde_json::Value::Null),
                        ));
                        // Auto-takeover ONLY when Speedo transitions Up -> Disconnected in mixed mode (never System Proxy or TUN)
                        if prev && !info.connected && mode == "auto_takeover" {
                            let core_running = sp_state.active_singbox.lock().await.is_some();
                            let pool_nodes = sp_state.db.get_warm_pool_nodes().unwrap_or_default();
                            if !core_running && !pool_nodes.is_empty() {
                                if let Some(sb_exe) = discover_binary(&sp_state.paths, BinaryKind::SingBox).path {
                                    let s = sp_state.settings.read().await.clone();
                                    let rules = sp_state.db.list_routing_rules().unwrap_or_default();
                                    let params = ActiveConfigParams {
                                        listen_addr: "127.0.0.1".into(),
                                        mixed_port: s.mixed_port,
                                        mixed_auth: None,
                                        clash_api_port: s.clash_api_port,
                                        clash_secret: Uuid::new_v4().to_string(),
                                        bypass_ir: s.bypass_ir,
                                        custom_direct_domains: rules.iter().filter(|r| r.enabled && r.rule_type == "direct").map(|r| r.value.clone()).collect(),
                                        custom_proxy_domains: rules.iter().filter(|r| r.enabled && r.rule_type == "proxy").map(|r| r.value.clone()).collect(),
                                        dns_local: s.dns_local,
                                        dns_remote_host: s.dns_remote_host,
                                        pool_nodes,
                                        include_warp_plus_port: None,
                                        download_detour: None,
                                        use_local_srs_if_present: true,
                                        allow_remote_srs: false,
                                    };
                                    match ActiveSingBox::start(&sp_state.paths, &sb_exe, &params, false, false).await {
                                        Ok(sb) => {
                                            let tag = sb.active_tag.clone();
                                            *sp_state.active_singbox.lock().await = Some(sb);
                                            sp_state.push_log("info", "coexistence", format!("Speedo disconnected — auto-started CleanPulse mixed pool ({})", tag)).await;
                                            sp_state.emit(WsEvent::new("status_changed", json!({ "core_running": true, "active_route": tag })));
                                        }
                                        Err(e) => {
                                            sp_state.push_log("error", "coexistence", format!("Auto-takeover failed: {}", e)).await;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });

            let resolved_frontend = api::resolve_frontend_dir(frontend_dir.as_deref());
            info!("Frontend SPA dir: {:?}", resolved_frontend);
            let app = api::build_router(state.clone(), resolved_frontend);
            let addr: SocketAddr = format!("127.0.0.1:{}", bind_port).parse()?;
            info!(
                "CleanPulse API & Dashboard listening on http://{} (system_proxy={}, tun={}, live_windscribe={})",
                addr, safety.allow_system_proxy, safety.allow_tun, safety.allow_live_windscribe
            );

            let listener = tokio::net::TcpListener::bind(addr).await?;
            let state_shutdown = state.clone();
            let paths_shutdown = paths.clone();
            axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    info!("Shutdown signal received; stopping children and restoring proxy if needed...");
                    let _ = stop_tx.send(true);
                    state_shutdown.shutdown_children().await;
                    let _ = restore_system_proxy_if_needed(&paths_shutdown);
                })
                .await?;

            let _ = wd_handle.await;
            let _ = tel_handle.await;
            let _ = sp_handle.await;
            state.shutdown_children().await;
            let _ = restore_system_proxy_if_needed(&paths);
        }
    }

    Ok(())
}
