use crate::config::AppSettings;
use serde::{Deserialize, Serialize};
use std::net::UdpSocket;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanInterface {
    pub name: String,
    pub ip: String,
    pub is_virtual: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanInfo {
    pub enabled: bool,
    pub bind_addr: String,
    pub port: u16,
    pub lan_ip: Option<String>,
    pub selected_ip: Option<String>,
    pub interfaces: Vec<LanInterface>,
    pub auth_enabled: bool,
    pub username: Option<String>,
    pub socks_uri: Option<String>,
    pub http_proxy: Option<String>,
    pub dashboard_lan_enabled: bool,
    pub dashboard_url: Option<String>,
    pub firewall_hint: String,
}

pub fn is_likely_virtual_adapter(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    const PATTERNS: &[&str] = &[
        "vethernet",
        "wsl",
        "hyper-v",
        "vmware",
        "virtualbox",
        "vbox",
        "docker",
        "br-",
        "virbr",
        "veth",
        "tailscale",
        "zerotier",
        "wintun",
        "utun",
        "tun",
        "tap",
        "wireguard",
        "nordlynx",
        "speedo",
        "windscribe",
        "loopback",
    ];
    PATTERNS.iter().any(|p| lower.contains(p))
}

fn is_usable_ipv4(ip: &str) -> bool {
    match ip.parse::<std::net::Ipv4Addr>() {
        Ok(v4) => {
            !v4.is_loopback()
                && !v4.is_unspecified()
                && !v4.is_link_local()
                && !v4.is_broadcast()
        }
        Err(_) => false,
    }
}

/// Parses Windows `ipconfig` output into `(adapter name, IPv4)` entries.
#[cfg(any(target_os = "windows", test))]
pub fn parse_windows_ipconfig(output: &str) -> Vec<LanInterface> {
    let mut interfaces = Vec::new();
    let mut current_adapter: Option<String> = None;

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Adapter headers start at column 0 and end with ':'
        if !raw_line.starts_with(' ') && !raw_line.starts_with('\t') && trimmed.ends_with(':') {
            let name = trimmed.trim_end_matches(':').trim().to_string();
            current_adapter = Some(name);
            continue;
        }
        if let Some(adapter) = &current_adapter {
            let lower = trimmed.to_ascii_lowercase();
            if lower.contains("ipv4") || lower.contains("ip address") {
                if let Some((_, rhs)) = trimmed.split_once(':') {
                    let ip_part = rhs
                        .split('(')
                        .next()
                        .unwrap_or("")
                        .trim();
                    if is_usable_ipv4(ip_part) {
                        interfaces.push(LanInterface {
                            name: adapter.clone(),
                            ip: ip_part.to_string(),
                            is_virtual: is_likely_virtual_adapter(adapter),
                        });
                    }
                }
            }
        }
    }
    sort_interfaces(interfaces)
}

/// Parses Linux `ip -o -4 addr show` output into `(interface name, IPv4)` entries.
#[cfg(any(not(windows), test))]
pub fn parse_linux_ip_addr(output: &str) -> Vec<LanInterface> {
    let mut interfaces = Vec::new();
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        // Format: `2: wlan0    inet 192.168.1.42/24 brd ...`
        if tokens.len() >= 4 && tokens[2] == "inet" {
            let iface = tokens[1].trim_end_matches(':');
            let ip = tokens[3].split('/').next().unwrap_or("");
            if is_usable_ipv4(ip) {
                interfaces.push(LanInterface {
                    name: iface.to_string(),
                    ip: ip.to_string(),
                    is_virtual: is_likely_virtual_adapter(iface),
                });
            }
        }
    }
    sort_interfaces(interfaces)
}

fn sort_interfaces(mut list: Vec<LanInterface>) -> Vec<LanInterface> {
    // Deduplicate by (name, ip)
    let mut deduped: Vec<LanInterface> = Vec::new();
    for item in list.drain(..) {
        if !deduped.iter().any(|x| x.ip == item.ip && x.name == item.name) {
            deduped.push(item);
        }
    }
    // Physical adapters first, then virtual adapters
    deduped.sort_by_key(|i| (i.is_virtual, i.name.to_ascii_lowercase()));
    deduped
}

/// Detects the primary non-loopback LAN IPv4 address via UDP socket route lookup (no packets sent).
pub fn detect_lan_ipv4() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("1.1.1.1:80").ok()?;
    let ip = sock.local_addr().ok()?.ip();
    match ip {
        std::net::IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4.to_string()),
        _ => None,
    }
}

pub fn list_ipv4_interfaces() -> Vec<LanInterface> {
    let parsed = {
        #[cfg(windows)]
        {
            std::process::Command::new("ipconfig")
                .output()
                .ok()
                .map(|o| parse_windows_ipconfig(&String::from_utf8_lossy(&o.stdout)))
                .unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            std::process::Command::new("ip")
                .args(["-o", "-4", "addr", "show"])
                .output()
                .ok()
                .map(|o| parse_linux_ip_addr(&String::from_utf8_lossy(&o.stdout)))
                .unwrap_or_default()
        }
    };

    if !parsed.is_empty() {
        return parsed;
    }

    // Fallback: single route-detected IPv4
    if let Some(ip) = detect_lan_ipv4() {
        return vec![LanInterface {
            name: "Default Route".to_string(),
            ip,
            is_virtual: false,
        }];
    }
    Vec::new()
}

pub fn build_lan_info(settings: &AppSettings) -> LanInfo {
    let interfaces = list_ipv4_interfaces();
    let active_ip = settings
        .lan_selected_ip
        .as_deref()
        .and_then(|sel| interfaces.iter().find(|i| i.ip == sel).map(|i| i.ip.clone()))
        .or_else(|| interfaces.first().map(|i| i.ip.clone()))
        .or_else(detect_lan_ipv4);

    let bind_addr = if settings.lan_enabled {
        "0.0.0.0".to_string()
    } else {
        "127.0.0.1".to_string()
    };

    let (socks_uri, http_proxy, dashboard_url) = if let Some(ip) = &active_ip {
        let auth_prefix = if settings.lan_auth_enabled
            && !settings.lan_username.is_empty()
            && !settings.lan_password.is_empty()
        {
            format!("{}:{}@", settings.lan_username, settings.lan_password)
        } else {
            String::new()
        };
        let socks = format!(
            "socks://{}{}:{}#CleanPulse-LAN",
            auth_prefix, ip, settings.mixed_port
        );
        let http = format!("http://{}:{}", ip, settings.mixed_port);
        let dash = settings
            .dashboard_lan_enabled
            .then(|| format!("http://{}:{}", ip, settings.dashboard_port));
        (Some(socks), Some(http), dash)
    } else {
        (None, None, None)
    };

    let firewall_hint = if cfg!(windows) {
        format!(
            "Allow TCP/UDP port {} on Private network only in Windows Defender Firewall when LAN Gateway is enabled.",
            settings.mixed_port
        )
    } else {
        format!(
            "Allow port {}/tcp on your local subnet only (e.g. `sudo ufw allow from 192.168.0.0/16 to any port {}`).",
            settings.mixed_port, settings.mixed_port
        )
    };

    LanInfo {
        enabled: settings.lan_enabled,
        bind_addr,
        port: settings.mixed_port,
        lan_ip: active_ip.clone(),
        selected_ip: active_ip,
        interfaces,
        auth_enabled: settings.lan_auth_enabled,
        username: (!settings.lan_username.is_empty()).then(|| settings.lan_username.clone()),
        socks_uri,
        http_proxy,
        dashboard_lan_enabled: settings.dashboard_lan_enabled,
        dashboard_url,
        firewall_hint,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_windows_ipconfig_and_prioritizes_physical() {
        let sample = "\
Ethernet adapter vEthernet (WSL (Hyper-V firewall)):
   IPv4 Address. . . . . . . . . . . : 198.51.100.45(Preferred)

Wireless LAN adapter Wi-Fi:
   IPv4 Address. . . . . . . . . . . : 192.0.2.42(Preferred)

Unknown adapter Speedo TUN:
   IPv4 Address. . . . . . . . . . . : 10.8.0.2
";
        let list = parse_windows_ipconfig(sample);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].ip, "192.0.2.42");
        assert!(!list[0].is_virtual);
        assert!(list[1].is_virtual);
        assert!(list[2].is_virtual);
    }

    #[test]
    fn parses_linux_ip_addr_and_flags_virtual() {
        let sample = "\
1: lo    inet 127.0.0.1/8 scope host lo
2: docker0    inet 172.17.0.1/16 brd 172.17.255.255 scope global docker0
3: wlan0    inet 192.0.2.55/24 brd 192.0.2.255 scope global dynamic wlan0
";
        let list = parse_linux_ip_addr(sample);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "wlan0");
        assert!(!list[0].is_virtual);
        assert_eq!(list[1].name, "docker0");
        assert!(list[1].is_virtual);
    }
}
