use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClashVersion {
    pub version: String,
    #[serde(default)]
    pub meta: bool,
}

#[derive(Clone)]
pub struct ClashApiClient {
    base_url: String,
    secret: String,
    http: reqwest::Client,
}

impl ClashApiClient {
    /// Strictly binds requests to `127.0.0.1:<port>` with per-session bearer secret.
    pub fn new(port: u16, secret: String) -> AppResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .no_proxy()
            .build()?;
        Ok(Self {
            base_url: format!("http://127.0.0.1:{}", port),
            secret,
            http,
        })
    }

    fn auth(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if self.secret.is_empty() {
            req
        } else {
            req.bearer_auth(&self.secret)
        }
    }

    pub async fn version(&self) -> AppResult<ClashVersion> {
        let url = format!("{}/version", self.base_url);
        let resp = self.auth(self.http.get(&url)).send().await?;
        if !resp.status().is_success() {
            return Err(AppError::Engine(format!(
                "Clash API /version returned HTTP {}",
                resp.status()
            )));
        }
        Ok(resp.json::<ClashVersion>().await?)
    }

    pub async fn proxies(&self) -> AppResult<Value> {
        let url = format!("{}/proxies", self.base_url);
        let resp = self.auth(self.http.get(&url)).send().await?;
        if !resp.status().is_success() {
            return Err(AppError::Engine(format!(
                "Clash API /proxies returned HTTP {}",
                resp.status()
            )));
        }
        Ok(resp.json::<Value>().await?)
    }

    /// Zero-restart route switch (`PUT /proxies/{group}` with `{"name": "<tag>"}`).
    pub async fn select_proxy(&self, group: &str, tag: &str) -> AppResult<()> {
        let url = format!("{}/proxies/{}", self.base_url, group);
        let resp = self
            .auth(self.http.put(&url))
            .json(&json!({ "name": tag }))
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Engine(format!(
                "Clash API select_proxy({} -> {}) failed (HTTP {}): {}",
                group, tag, status, text
            )));
        }
        Ok(())
    }

    pub async fn connections(&self) -> AppResult<Value> {
        let url = format!("{}/connections", self.base_url);
        let resp = self.auth(self.http.get(&url)).send().await?;
        if !resp.status().is_success() {
            return Err(AppError::Engine(format!(
                "Clash API /connections returned HTTP {}",
                resp.status()
            )));
        }
        Ok(resp.json::<Value>().await?)
    }
}
