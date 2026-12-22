use crate::config::AppPaths;
use crate::error::{AppError, AppResult};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tracing::info;
#[cfg(not(windows))]
use tracing::warn;

#[cfg(target_os = "windows")]
const WIN_INET_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SysProxySnapshot {
    pub proxy_enable: u32,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub saved_at: String,
}

pub fn save_recovery_snapshot(path: &Path, snap: &SysProxySnapshot) -> AppResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(snap)?)?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

pub fn load_recovery_snapshot(path: &Path) -> AppResult<Option<SysProxySnapshot>> {
    if !path.is_file() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(path)?;
    Ok(Some(serde_json::from_str(&raw)?))
}

pub fn clear_recovery_snapshot(path: &Path) {
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
}

/// Strictly gated: never alters Windows/Linux system proxy unless `allow_system_proxy` is true.
/// Writes a crash-recovery snapshot BEFORE modifying any OS setting.
pub fn enable_system_proxy(
    paths: &AppPaths,
    host: &str,
    port: u16,
    allow_system_proxy: bool,
) -> AppResult<()> {
    if !allow_system_proxy {
        return Err(AppError::Config(
            "System Proxy modification is disabled by safety guardrails. Restart CleanPulse with --enable-system-proxy to allow it.".into(),
        ));
    }

    // Preserve the very first snapshot if one already exists from before a crash.
    if !paths.sysproxy_recovery_path.is_file() {
        let snap = read_os_proxy_snapshot()?;
        save_recovery_snapshot(&paths.sysproxy_recovery_path, &snap)?;
        info!(
            "Saved system proxy recovery snapshot to {}",
            paths.sysproxy_recovery_path.display()
        );
    }

    apply_os_proxy(1, Some(&format!("{}:{}", host, port)), Some("localhost;127.*;10.*;172.16.*;192.168.*;*.ir;<local>"))
}

/// Idempotently restores prior system proxy settings from `sysproxy-recovery.json` if present.
/// Safe to call on startup (crash recovery), shutdown, Ctrl+C, or `cleanpulse restore-proxy`.
pub fn restore_system_proxy_if_needed(paths: &AppPaths) -> AppResult<bool> {
    let Some(snap) = load_recovery_snapshot(&paths.sysproxy_recovery_path)? else {
        return Ok(false);
    };

    info!(
        "Restoring system proxy from recovery snapshot (ProxyEnable={}, saved_at={})",
        snap.proxy_enable, snap.saved_at
    );
    apply_os_proxy(
        snap.proxy_enable,
        snap.proxy_server.as_deref(),
        snap.proxy_override.as_deref(),
    )?;
    clear_recovery_snapshot(&paths.sysproxy_recovery_path);
    Ok(true)
}

#[cfg(windows)]
fn query_reg_value(name: &str) -> Option<String> {
    let out = std::process::Command::new("reg")
        .args(["query", WIN_INET_KEY, "/v", name])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(name) {
            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            if parts.len() >= 3 {
                return Some(parts[2..].join(" "));
            }
        }
    }
    None
}

#[cfg(windows)]
fn read_os_proxy_snapshot() -> AppResult<SysProxySnapshot> {
    let enable = query_reg_value("ProxyEnable")
        .and_then(|v| {
            let s = v.trim_start_matches("0x");
            u32::from_str_radix(s, 16).ok().or_else(|| v.parse::<u32>().ok())
        })
        .unwrap_or(0);
    let server = query_reg_value("ProxyServer");
    let override_list = query_reg_value("ProxyOverride");
    Ok(SysProxySnapshot {
        proxy_enable: enable,
        proxy_server: server,
        proxy_override: override_list,
        saved_at: Utc::now().to_rfc3339(),
    })
}

#[cfg(windows)]
fn apply_os_proxy(
    enable: u32,
    server: Option<&str>,
    override_list: Option<&str>,
) -> AppResult<()> {
    let status = std::process::Command::new("reg")
        .args([
            "add",
            WIN_INET_KEY,
            "/v",
            "ProxyEnable",
            "/t",
            "REG_DWORD",
            "/d",
            &enable.to_string(),
            "/f",
        ])
        .status()?;
    if !status.success() {
        return Err(AppError::Engine("Failed to update ProxyEnable registry value".into()));
    }

    if let Some(s) = server {
        let _ = std::process::Command::new("reg")
            .args(["add", WIN_INET_KEY, "/v", "ProxyServer", "/t", "REG_SZ", "/d", s, "/f"])
            .status();
    } else {
        let _ = std::process::Command::new("reg")
            .args(["delete", WIN_INET_KEY, "/v", "ProxyServer", "/f"])
            .status();
    }

    if let Some(ov) = override_list {
        let _ = std::process::Command::new("reg")
            .args(["add", WIN_INET_KEY, "/v", "ProxyOverride", "/t", "REG_SZ", "/d", ov, "/f"])
            .status();
    } else {
        let _ = std::process::Command::new("reg")
            .args(["delete", WIN_INET_KEY, "/v", "ProxyOverride", "/f"])
            .status();
    }
    Ok(())
}

#[cfg(not(windows))]
fn read_os_proxy_snapshot() -> AppResult<SysProxySnapshot> {
    Ok(SysProxySnapshot {
        proxy_enable: 0,
        proxy_server: None,
        proxy_override: None,
        saved_at: Utc::now().to_rfc3339(),
    })
}

#[cfg(not(windows))]
fn apply_os_proxy(
    enable: u32,
    server: Option<&str>,
    _override_list: Option<&str>,
) -> AppResult<()> {
    if let Some(home) = dirs::home_dir() {
        let cfg_dir = home.join(".config/cleanpulse");
        let _ = std::fs::create_dir_all(&cfg_dir);
        let env_file = cfg_dir.join("proxy.env");
        if enable != 0 {
            if let Some(s) = server {
                let _ = std::fs::write(
                    env_file,
                    format!("export HTTP_PROXY=http://{s}\nexport HTTPS_PROXY=http://{s}\nexport ALL_PROXY=socks5h://{s}\nexport NO_PROXY=localhost,127.0.0.1,.ir\n"),
                );
            }
        } else {
            let _ = std::fs::remove_file(env_file);
        }
    }
    warn!("Linux desktop system proxy toggle writes ~/.config/cleanpulse/proxy.env; GNOME/KDE gsettings hooks apply when configured.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_snapshot_round_trip_without_touching_os() {
        let tmp = std::env::temp_dir().join("cleanpulse-sysproxy-test");
        let _ = std::fs::remove_dir_all(&tmp);
        let p = tmp.join("runtime/sysproxy-recovery.json");

        assert!(load_recovery_snapshot(&p).unwrap().is_none());

        let snap = SysProxySnapshot {
            proxy_enable: 1,
            proxy_server: Some("127.0.0.1:10808".into()),
            proxy_override: Some("localhost;<local>".into()),
            saved_at: Utc::now().to_rfc3339(),
        };
        save_recovery_snapshot(&p, &snap).unwrap();
        let loaded = load_recovery_snapshot(&p).unwrap().unwrap();
        assert_eq!(loaded, snap);

        clear_recovery_snapshot(&p);
        assert!(load_recovery_snapshot(&p).unwrap().is_none());

        // Refuses to touch OS when safety flag is false
        let paths = AppPaths::from_root(tmp.clone()).unwrap();
        assert!(enable_system_proxy(&paths, "127.0.0.1", 10818, false).is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
