use crate::config::{ScoringProfile, ScoringWeights};
use crate::prober::scoring::{compute_score, ScoreInput};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const BROWSER_UA: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const SPEED_PROBE_PRIMARY_URL: &str = "https://speed.cloudflare.com/__down?bytes=131072";
const SPEED_PROBE_FALLBACK_URL: &str =
    "https://cdn.jsdelivr.net/gh/Chocolate4U/Iran-sing-box-rules@rule-set/geoip-ir.srs";
const SPEED_PROBE_TIMEOUT_SECS: u64 = 8;

const TELEGRAM_PROBE_URLS: &[&str] = &["https://api.telegram.org/", "https://telegram.org/"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomCheckResult {
    pub url: String,
    pub ok: bool,
    pub status_code: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProbeReport {
    pub node_id: String,
    pub node_name: String,
    pub protocol: String,
    pub profile: ScoringProfile,
    pub score: f64,
    pub eligible: bool,
    pub status_reason: Option<String>,
    pub stage_reached: u8,
    pub rtt_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub speed_kbps: Option<f64>,
    pub egress_ip: Option<String>,
    pub country: Option<String>,
    pub asn: Option<String>,
    pub google_clean: bool,
    pub google_detail: String,
    pub gemini_ok: bool,
    pub gemini_detail: String,
    pub youtube_ok: bool,
    pub telegram_ok: bool,
    pub github_ok: bool,
    pub custom_checks: Vec<CustomCheckResult>,
}

#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub profile: ScoringProfile,
    pub weights: ScoringWeights,
    pub blocked_countries: Vec<String>,
    pub custom_urls: Vec<String>,
    pub min_throughput_kbps: f64,
    pub max_rtt_ms: u64,
}

fn build_client(
    proxy_url: Option<&str>,
    timeout: Duration,
    follow_redirects: bool,
) -> Result<reqwest::Client, reqwest::Error> {
    let policy = if follow_redirects {
        reqwest::redirect::Policy::limited(5)
    } else {
        reqwest::redirect::Policy::none()
    };
    let mut b = reqwest::Client::builder()
        .timeout(timeout)
        .redirect(policy)
        .user_agent(BROWSER_UA);
    if let Some(p) = proxy_url {
        b = b.proxy(reqwest::Proxy::all(p)?);
    }
    b.build()
}

pub fn median(mut vals: Vec<f64>) -> Option<f64> {
    if vals.is_empty() {
        return None;
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = vals.len() / 2;
    if vals.len() % 2 == 0 {
        Some((vals[mid - 1] + vals[mid]) / 2.0)
    } else {
        Some(vals[mid])
    }
}

pub fn jitter_mad(vals: &[f64]) -> Option<f64> {
    if vals.len() < 2 {
        return Some(0.0);
    }
    let diffs: Vec<f64> = vals.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
    Some(diffs.iter().sum::<f64>() / diffs.len() as f64)
}

/// Drops a cold first RTT sample when at least 3 samples exist so DNS/TLS setup
/// does not distort steady-state jitter.
pub fn steady_state_samples(samples: &[f64], warmup_succeeded: bool) -> &[f64] {
    if !warmup_succeeded && samples.len() >= 3 {
        &samples[1..]
    } else {
        samples
    }
}

pub fn parse_cf_trace(body: &str) -> (Option<String>, Option<String>) {
    let mut ip = None;
    let mut loc = None;
    for line in body.lines() {
        if let Some(v) = line.strip_prefix("ip=") {
            ip = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("loc=") {
            loc = Some(v.trim().to_ascii_uppercase());
        }
    }
    (ip, loc)
}

pub fn detect_google_sorry(status: u16, location: Option<&str>, body_lower: &str) -> (bool, String) {
    if status == 429 {
        return (false, "HTTP 429 Too Many Requests".into());
    }
    if let Some(loc) = location {
        let loc_l = loc.to_ascii_lowercase();
        if loc_l.contains("/sorry")
            || loc_l.contains("ipv4.google.com")
            || loc_l.contains("ipv6.google.com")
        {
            return (false, format!("Redirected to captcha ({})", loc));
        }
    }
    if body_lower.contains("unusual traffic")
        || body_lower.contains("g-recaptcha")
        || body_lower.contains("our systems have detected")
        || body_lower.contains("/sorry/index")
    {
        return (false, "Captcha challenge in response body".into());
    }
    if (200..400).contains(&status) {
        (true, format!("Clean (HTTP {})", status))
    } else {
        (false, format!("Unexpected HTTP {}", status))
    }
}

pub fn detect_gemini_health(
    status: u16,
    location: Option<&str>,
    body_lower: &str,
) -> (bool, String) {
    if status == 429 {
        return (false, "HTTP 429".into());
    }
    if let Some(loc) = location {
        let l = loc.to_ascii_lowercase();
        if l.contains("/sorry") {
            return (false, "Redirected to Google /sorry/".into());
        }
        if l.contains("faq") || l.contains("available") || l.contains("unsupported") {
            return (false, format!("Geo-restricted redirect ({})", loc));
        }
    }
    if body_lower.contains("not currently supported")
        || body_lower.contains("isn't currently supported")
        || body_lower.contains("is not available in your country")
        || body_lower.contains("unusual traffic")
    {
        return (false, "Gemini unsupported/blocked in egress region".into());
    }
    if (200..400).contains(&status) {
        (true, format!("Reachable (HTTP {})", status))
    } else {
        (false, format!("HTTP {}", status))
    }
}

async fn measure_mini_download_kbps(client: &reqwest::Client) -> Option<f64> {
    for url in [SPEED_PROBE_PRIMARY_URL, SPEED_PROBE_FALLBACK_URL] {
        let t_dl = Instant::now();
        if let Ok(resp) = client.get(url).send().await {
            if resp.status().is_success() {
                if let Ok(bytes) = resp.bytes().await {
                    if bytes.len() >= 1024 {
                        let elapsed_s = t_dl.elapsed().as_secs_f64().max(0.001);
                        let kbps = (bytes.len() as f64 / 1024.0) / elapsed_s;
                        return Some((kbps * 10.0).round() / 10.0);
                    }
                }
            }
        }
    }
    None
}

async fn check_telegram_reachable(client: &reqwest::Client) -> bool {
    for url in TELEGRAM_PROBE_URLS {
        if let Ok(resp) = client.get(*url).send().await {
            if resp.status().as_u16() < 500 {
                return true;
            }
        }
    }
    false
}

/// Executes the strict 4-stage Clean-IP verification pipeline.
/// When `proxy_url` is `Some("socks5h://127.0.0.1:PORT")`, probes through that proxy;
/// when `None`, probes directly over the host's active interface (note: routes through
/// any active system VPN such as Speedo).
pub async fn run_four_stage_pipeline(
    node_id: &str,
    node_name: &str,
    protocol: &str,
    udp_capable: bool,
    proxy_url: Option<&str>,
    cfg: &PipelineConfig,
) -> ProbeReport {
    let mut report = ProbeReport {
        node_id: node_id.to_string(),
        node_name: node_name.to_string(),
        protocol: protocol.to_string(),
        profile: cfg.profile,
        score: 0.0,
        eligible: false,
        status_reason: None,
        stage_reached: 0,
        rtt_ms: None,
        jitter_ms: None,
        speed_kbps: None,
        egress_ip: None,
        country: None,
        asn: None,
        google_clean: false,
        google_detail: "not_tested".into(),
        gemini_ok: false,
        gemini_detail: "not_tested".into(),
        youtube_ok: false,
        telegram_ok: false,
        github_ok: false,
        custom_checks: Vec::new(),
    };

    let stage1_client = match build_client(proxy_url, Duration::from_millis(cfg.max_rtt_ms), true) {
        Ok(c) => c,
        Err(e) => {
            report.status_reason = Some(format!("client_init_error: {}", e));
            return report;
        }
    };

    // === Stage 1: Transport & Quality (1 warm-up + 4 steady-state RTT samples + resilient mini download) ===
    report.stage_reached = 1;
    let warmup_ok = stage1_client
        .get("https://cp.cloudflare.com/generate_204")
        .send()
        .await
        .map(|r| r.status().is_success() || r.status().as_u16() == 204)
        .unwrap_or(false);

    let mut samples = Vec::with_capacity(4);
    for _ in 0..4 {
        let t0 = Instant::now();
        if let Ok(resp) = stage1_client
            .get("https://cp.cloudflare.com/generate_204")
            .send()
            .await
        {
            if resp.status().is_success() || resp.status().as_u16() == 204 {
                samples.push(t0.elapsed().as_secs_f64() * 1000.0);
            }
        }
    }

    if samples.is_empty() {
        report.status_reason = Some("stage1_dead_transport".into());
        return report;
    }

    let steady = steady_state_samples(&samples, warmup_ok);
    report.rtt_ms = median(steady.to_vec()).map(|v| (v * 10.0).round() / 10.0);
    report.jitter_ms = jitter_mad(steady).map(|v| (v * 10.0).round() / 10.0);

    // Resilient mini download (128 KB Cloudflare primary + jsDelivr fallback, 8s timeout).
    // Do NOT zero out otherwise healthy nodes if both speed test endpoints are unreachable.
    let dl_client = build_client(
        proxy_url,
        Duration::from_secs(SPEED_PROBE_TIMEOUT_SECS),
        true,
    )
    .unwrap_or_else(|_| stage1_client.clone());
    report.speed_kbps = measure_mini_download_kbps(&dl_client).await;

    if let Some(kbps) = report.speed_kbps {
        if kbps < cfg.min_throughput_kbps {
            report.status_reason = Some(format!(
                "stage1_throttled ({:.1} KB/s < {:.1} KB/s)",
                kbps, cfg.min_throughput_kbps
            ));
            return report;
        }
    }

    // === Stage 2: Geo & Egress IP Check ===
    report.stage_reached = 2;
    let geo_client = build_client(proxy_url, Duration::from_secs(6), true)
        .unwrap_or_else(|_| stage1_client.clone());
    let mut country_blocked = false;
    if let Ok(resp) = geo_client
        .get("https://cloudflare.com/cdn-cgi/trace")
        .send()
        .await
    {
        if let Ok(body) = resp.text().await {
            let (ip, loc) = parse_cf_trace(&body);
            report.egress_ip = ip;
            report.country = loc;
        }
    }
    if report.country.is_none() || report.egress_ip.is_none() {
        if let Ok(resp) = geo_client.get("https://ipwho.is/").send().await {
            if let Ok(val) = resp.json::<serde_json::Value>().await {
                if report.egress_ip.is_none() {
                    report.egress_ip = val
                        .get("ip")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                }
                if report.country.is_none() {
                    report.country = val
                        .get("country_code")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_ascii_uppercase());
                }
                report.asn = val
                    .get("connection")
                    .and_then(|c| c.get("isp"))
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
            }
        }
    }

    if let Some(cc) = &report.country {
        if cfg
            .blocked_countries
            .iter()
            .any(|b| b.eq_ignore_ascii_case(cc))
        {
            country_blocked = true;
            report.status_reason = Some(format!("stage2_blocked_country ({})", cc));
        }
    }

    let no_redir_client = build_client(proxy_url, Duration::from_secs(7), false)
        .unwrap_or_else(|_| geo_client.clone());

    // === Stage 3: Google Anti-Captcha Check ===
    report.stage_reached = 3;
    match no_redir_client
        .get("https://www.google.com/search?q=weather&hl=en")
        .header("Accept-Language", "en-US,en;q=0.9")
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
            let (clean, detail) = detect_google_sorry(status, loc.as_deref(), &body);
            report.google_clean = clean;
            report.google_detail = detail;
        }
        Err(e) => {
            report.google_clean = false;
            report.google_detail = format!("Request failed: {}", e);
        }
    }

    // === Stage 4: Target Health Checks (concurrent) ===
    report.stage_reached = 4;
    let gem_client = no_redir_client.clone();
    let yt_client = geo_client.clone();
    let tg_client = geo_client.clone();
    let gh_client = geo_client.clone();

    let (gem_res, yt_res, tg_res, gh_res) = tokio::join!(
        async {
            match gem_client
                .get("https://gemini.google.com/app")
                .header("Accept-Language", "en-US,en;q=0.9")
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
                    detect_gemini_health(status, loc.as_deref(), &body)
                }
                Err(e) => (false, format!("Error: {}", e)),
            }
        },
        async {
            yt_client
                .get("https://www.youtube.com/generate_204")
                .send()
                .await
                .map(|r| r.status().is_success() || r.status().as_u16() == 204)
                .unwrap_or(false)
        },
        check_telegram_reachable(&tg_client),
        async {
            gh_client
                .get("https://github.com/robots.txt")
                .send()
                .await
                .map(|r| r.status().is_success())
                .unwrap_or(false)
        }
    );

    report.gemini_ok = gem_res.0;
    report.gemini_detail = gem_res.1;
    report.youtube_ok = yt_res;
    report.telegram_ok = tg_res;
    report.github_ok = gh_res;

    let mut targets_passed = (report.youtube_ok as usize)
        + (report.telegram_ok as usize)
        + (report.github_ok as usize);
    let mut targets_total = 3usize;

    for url in &cfg.custom_urls {
        let res = geo_client.get(url).send().await;
        let (ok, code) = match res {
            Ok(r) => (r.status().as_u16() < 400, Some(r.status().as_u16())),
            Err(_) => (false, None),
        };
        if ok {
            targets_passed += 1;
        }
        targets_total += 1;
        report.custom_checks.push(CustomCheckResult {
            url: url.clone(),
            ok,
            status_code: code,
        });
    }

    let scored = compute_score(
        &ScoreInput {
            rtt_ms: report.rtt_ms,
            jitter_ms: report.jitter_ms,
            speed_kbps: report.speed_kbps,
            country_blocked,
            google_clean: report.google_clean,
            gemini_ok: report.gemini_ok,
            targets_passed,
            targets_total,
            udp_capable,
        },
        cfg.profile,
        &cfg.weights,
    );
    report.score = scored.score;
    report.eligible = scored.eligible;
    if report.status_reason.is_none() {
        report.status_reason = scored.cap_reason;
    }

    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_google_sorry_redirect_and_body() {
        let (ok1, _) =
            detect_google_sorry(302, Some("https://www.google.com/sorry/index?continue=x"), "");
        assert!(!ok1);

        let (ok2, _) = detect_google_sorry(200, None, "our systems have detected unusual traffic");
        assert!(!ok2);

        let (ok3, _) = detect_google_sorry(429, None, "");
        assert!(!ok3);

        let (ok4, _) =
            detect_google_sorry(200, None, "<html><title>weather - google search</title></html>");
        assert!(ok4);
    }

    #[test]
    fn parses_cf_trace() {
        let trace = "fl=12f\nip=203.0.113.10\nloc=de\ntls=TLSv1.3\n";
        let (ip, loc) = parse_cf_trace(trace);
        assert_eq!(ip.as_deref(), Some("203.0.113.10"));
        assert_eq!(loc.as_deref(), Some("DE"));
    }

    #[test]
    fn detects_gemini_geo_block() {
        let (ok1, _) = detect_gemini_health(
            200,
            None,
            "gemini is not currently supported in your country",
        );
        assert!(!ok1);

        let (ok2, _) =
            detect_gemini_health(302, Some("https://www.google.com/sorry/index"), "");
        assert!(!ok2);

        let (ok3, _) = detect_gemini_health(200, None, "<html>gemini app</html>");
        assert!(ok3);
    }

    #[test]
    fn steady_state_jitter_drops_cold_first_sample() {
        let cold_samples = vec![1500.0, 120.0, 130.0, 125.0];
        let trimmed = steady_state_samples(&cold_samples, false);
        assert_eq!(trimmed, &[120.0, 130.0, 125.0]);
        assert!(jitter_mad(trimmed).unwrap() < 15.0);

        let warm_samples = vec![120.0, 130.0, 125.0, 128.0];
        assert_eq!(steady_state_samples(&warm_samples, true).len(), 4);
    }
}
