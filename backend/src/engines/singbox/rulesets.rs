use crate::config::{AppPaths, GEOIP_IR_URLS, GEOSITE_IR_URLS};
use crate::error::AppResult;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;
use tracing::{info, warn};

const MIN_SRS_BYTES: usize = 64;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesetStatus {
    pub name: String,
    pub path: String,
    pub exists: bool,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
    pub mirrors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesetUpdateItem {
    pub name: String,
    pub updated: bool,
    pub source_url: Option<String>,
    pub cached_fallback: bool,
    pub size_bytes: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesetUpdateReport {
    pub items: Vec<RulesetUpdateItem>,
}

fn file_status(name: &str, path: &Path, mirrors: &[&str]) -> RulesetStatus {
    let meta = std::fs::metadata(path).ok();
    let exists = meta.as_ref().map(|m| m.is_file() && m.len() >= MIN_SRS_BYTES as u64).unwrap_or(false);
    let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified_at = meta
        .and_then(|m| m.modified().ok())
        .map(|t| chrono::DateTime::<Utc>::from(t).to_rfc3339());

    RulesetStatus {
        name: name.to_string(),
        path: path.to_string_lossy().to_string(),
        exists,
        size_bytes,
        modified_at,
        mirrors: mirrors.iter().map(|s| s.to_string()).collect(),
    }
}

pub fn get_rulesets_status(paths: &AppPaths) -> Vec<RulesetStatus> {
    vec![
        file_status("geoip-ir", &paths.geoip_ir_srs, GEOIP_IR_URLS),
        file_status("geosite-ir", &paths.geosite_ir_srs, GEOSITE_IR_URLS),
    ]
}

async fn download_one(
    client: &reqwest::Client,
    name: &str,
    dest: &Path,
    mirrors: &[&str],
) -> RulesetUpdateItem {
    let mut last_err = None;
    for url in mirrors {
        info!("Downloading rule-set '{}' from {}", name, url);
        match client.get(*url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.bytes().await {
                Ok(bytes) if bytes.len() >= MIN_SRS_BYTES => {
                    let tmp = dest.with_extension("srs.tmp");
                    if let Err(e) = std::fs::write(&tmp, &bytes) {
                        last_err = Some(format!("write tmp failed: {}", e));
                        continue;
                    }
                    if dest.exists() {
                        let _ = std::fs::remove_file(dest);
                    }
                    if let Err(e) = std::fs::rename(&tmp, dest) {
                        let _ = std::fs::remove_file(&tmp);
                        last_err = Some(format!("rename failed: {}", e));
                        continue;
                    }
                    info!("Updated '{}' ({} bytes)", name, bytes.len());
                    return RulesetUpdateItem {
                        name: name.to_string(),
                        updated: true,
                        source_url: Some((*url).to_string()),
                        cached_fallback: false,
                        size_bytes: bytes.len() as u64,
                        error: None,
                    };
                }
                Ok(bytes) => {
                    last_err = Some(format!("{} returned too-small payload ({} bytes)", url, bytes.len()));
                }
                Err(e) => last_err = Some(format!("{} body read failed: {}", url, e)),
            },
            Ok(resp) => {
                last_err = Some(format!("{} returned HTTP {}", url, resp.status()));
            }
            Err(e) => {
                last_err = Some(format!("{} failed: {}", url, e));
            }
        }
    }

    // Graceful offline fallback: keep existing cached .srs file if valid.
    let cached_size = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
    let cached_ok = dest.is_file() && cached_size >= MIN_SRS_BYTES as u64;
    if cached_ok {
        warn!(
            "All mirrors failed for '{}' ({:?}); falling back to cached file ({} bytes)",
            name, last_err, cached_size
        );
    } else {
        warn!(
            "All mirrors failed for '{}' ({:?}) and no local cache exists; routing will use .ir suffix fallback",
            name, last_err
        );
    }

    RulesetUpdateItem {
        name: name.to_string(),
        updated: false,
        source_url: None,
        cached_fallback: cached_ok,
        size_bytes: cached_size,
        error: last_err,
    }
}

/// Downloads `geoip-ir.srs` and `geosite-ir.srs` from dual mirrors (`raw.githubusercontent.com`
/// and `cdn.jsdelivr.net`) with optional proxy detour and graceful local-cache fallback.
pub async fn update_iran_rulesets(
    paths: &AppPaths,
    proxy_url: Option<&str>,
) -> AppResult<RulesetUpdateReport> {
    let mut b = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("CleanPulse/0.1");
    if let Some(p) = proxy_url {
        b = b.proxy(reqwest::Proxy::all(p)?);
    }
    let client = b.build()?;

    let geoip = download_one(&client, "geoip-ir", &paths.geoip_ir_srs, GEOIP_IR_URLS).await;
    let geosite = download_one(&client, "geosite-ir", &paths.geosite_ir_srs, GEOSITE_IR_URLS).await;

    Ok(RulesetUpdateReport {
        items: vec![geoip, geosite],
    })
}
