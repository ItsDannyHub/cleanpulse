use crate::error::{AppError, AppResult};
use crate::harvester::parser::{parse_subscription_payload, ProxyNode};
use std::time::Duration;

const MAX_SUB_BYTES: usize = 8 * 1024 * 1024; // 8 MB safety cap

pub async fn fetch_subscription(url: &str, proxy_url: Option<&str>) -> AppResult<Vec<ProxyNode>> {
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("CleanPulse/0.1");

    if let Some(proxy) = proxy_url {
        builder = builder.proxy(reqwest::Proxy::all(proxy)?);
    }

    let client = builder.build()?;
    let resp = client.get(url).send().await?;
    if !resp.status().is_success() {
        return Err(AppError::Http(resp.error_for_status().unwrap_err()));
    }

    let bytes = resp.bytes().await?;
    if bytes.len() > MAX_SUB_BYTES {
        return Err(AppError::Parse(format!(
            "Subscription exceeded {} byte limit",
            MAX_SUB_BYTES
        )));
    }

    let text = String::from_utf8_lossy(&bytes);
    Ok(parse_subscription_payload(&text))
}
