use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeedoAdapterInfo {
    pub name: String,
    pub ip: Option<String>,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpeedoStatus {
    pub detected: bool,
    pub connected: bool,
    pub active_adapter: Option<String>,
    pub adapter_ip: Option<String>,
    pub adapters: Vec<SpeedoAdapterInfo>,
    pub processes_running: Vec<String>,
    pub tunnel_type: String,
    pub local_proxy_port: Option<u16>,
    pub coexistence_mode: String,
    pub coexistence_warning: Option<String>,
}

fn is_usable_tunnel_ipv4(ip: &str) -> bool {
    match ip.parse::<std::net::Ipv4Addr>() {
        Ok(v4) => !v4.is_loopback() && !v4.is_unspecified() && !v4.is_link_local(),
        Err(_) => false,
    }
}

/// Strictly read-only parser for Windows `ipconfig` output.
/// Never reads Speedo configs, credentials, or touches any adapter.
#[cfg(any(target_os = "windows", test))]
pub fn parse_speedo_from_ipconfig(output: &str) -> Vec<SpeedoAdapterInfo> {
    let mut adapters: Vec<SpeedoAdapterInfo> = Vec::new();
    let mut current: Option<(String, Option<String>)> = None;

    let flush = |cur: Option<(String, Option<String>)>, out: &mut Vec<SpeedoAdapterInfo>| {
        if let Some((name, ip)) = cur {
            let connected = ip.as_deref().map(is_usable_tunnel_ipv4).unwrap_or(false);
            out.push(SpeedoAdapterInfo {
                name,
                ip,
                connected,
            });
        }
    };

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !raw_line.starts_with(' ') && !raw_line.starts_with('\t') && trimmed.ends_with(':') {
            flush(current.take(), &mut adapters);
            let name = trimmed
                .trim_end_matches(':')
                .replace("Unknown adapter ", "")
                .replace("Ethernet adapter ", "")
                .trim()
                .to_string();
            let lower = name.to_ascii_lowercase();
            if lower.contains("speedo") || lower.contains("scorpion") {
                current = Some((name, None));
            }
            continue;
        }
        if let Some((_, ref mut ip_slot)) = current {
            let lower = trimmed.to_ascii_lowercase();
            if lower.contains("ipv4") || lower.contains("ip address") {
                if let Some((_, rhs)) = trimmed.split_once(':') {
                    let ip_str = rhs.split('(').next().unwrap_or("").trim();
                    // Prefer a real usable IPv4 over an APIPA (169.254.x.x) address.
                    if is_usable_tunnel_ipv4(ip_str) || ip_slot.is_none() {
                        *ip_slot = Some(ip_str.to_string());
                    }
                }
            }
        }
    }
    flush(current, &mut adapters);

    // Connected adapters first; prefer Speedo Scorpion (`sing-tun`) when multiple exist.
    adapters.sort_by_key(|a| {
        let is_scorpion = a.name.to_ascii_lowercase().contains("scorpion");
        (!a.connected, !is_scorpion, a.name.to_ascii_lowercase())
    });
    adapters
}

/// Strictly read-only parser for Linux `ip -o -4 addr show`.
#[cfg(any(not(windows), test))]
pub fn parse_speedo_from_ip_addr(output: &str) -> Vec<SpeedoAdapterInfo> {
    let mut out = Vec::new();
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        if tokens.len() >= 4 && tokens[2] == "inet" {
            let iface = tokens[1].trim_end_matches(':');
            let lower = iface.to_ascii_lowercase();
            if lower.contains("speedo") || lower.contains("scorpion") {
                let ip = tokens[3].split('/').next().unwrap_or("").to_string();
                let connected = is_usable_tunnel_ipv4(&ip);
                out.push(SpeedoAdapterInfo {
                    name: iface.to_string(),
                    ip: Some(ip),
                    connected,
                });
            }
        }
    }
    out
}

fn list_speedo_processes() -> Vec<String> {
    #[cfg(windows)]
    {
        let Ok(out) = std::process::Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .output()
        else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let first = line.split(',').next().unwrap_or("").trim_matches('"');
            let lower = first.to_ascii_lowercase();
            if (lower.contains("speedo") || lower.contains("scorpion"))
                && !names.contains(&first.to_string())
            {
                names.push(first.to_string());
            }
        }
        names.sort();
        names
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Read-only inspection of Speedo virtual adapters & running process names.
/// Does not touch Speedo, read credential files, or alter any network setting.
pub fn inspect_speedo(coexistence_mode: &str) -> SpeedoStatus {
    let adapters = {
        #[cfg(windows)]
        {
            std::process::Command::new("ipconfig")
                .output()
                .ok()
                .map(|o| parse_speedo_from_ipconfig(&String::from_utf8_lossy(&o.stdout)))
                .unwrap_or_default()
        }
        #[cfg(not(windows))]
        {
            std::process::Command::new("ip")
                .args(["-o", "-4", "addr", "show"])
                .output()
                .ok()
                .map(|o| parse_speedo_from_ip_addr(&String::from_utf8_lossy(&o.stdout)))
                .unwrap_or_default()
        }
    };

    let processes_running = list_speedo_processes();
    let active = adapters.iter().find(|a| a.connected);
    let connected = active.is_some();
    let detected = !adapters.is_empty() || !processes_running.is_empty();

    let tunnel_type = if let Some(a) = active {
        if a.name.to_ascii_lowercase().contains("scorpion") {
            "sing-tun (TUN — no local SOCKS5/HTTP proxy exposed)".to_string()
        } else if a.name.to_ascii_lowercase().contains("openvpn") {
            "OpenVPN DCO (TUN)".to_string()
        } else {
            "TUN Virtual Adapter".to_string()
        }
    } else if detected {
        "Disconnected (read-only monitoring)".to_string()
    } else {
        "Not detected".to_string()
    };

    let coexistence_warning = if connected {
        Some(
            "Speedo Scorpion tunnel is active. warp-plus (UDP-in-UDP) is paused by default and parallel probing is capped at 4 concurrent slots to prevent disconnects."
                .to_string(),
        )
    } else {
        None
    };

    SpeedoStatus {
        detected,
        connected,
        active_adapter: active.map(|a| a.name.clone()),
        adapter_ip: active.and_then(|a| a.ip.clone()),
        adapters,
        processes_running,
        tunnel_type,
        local_proxy_port: None, // Read-only check confirmed Speedo Scorpion uses sing-tun, not a local SOCKS5/HTTP proxy.
        coexistence_mode: coexistence_mode.to_string(),
        coexistence_warning,
    }
}

/// Read-only byte-counter reader for a network adapter (`(rx_bytes, tx_bytes)`).
/// Uses native Windows `GetIfTable2` (zero subprocess overhead) or `/sys/class/net` on Linux.
pub fn read_adapter_bytes(adapter_name: &str) -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
        };
        unsafe {
            let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
            let rc = GetIfTable2(&mut table);
            if rc != 0 || table.is_null() {
                return None;
            }
            let num = (*table).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), num);
            let target = adapter_name.to_ascii_lowercase();
            let mut best: Option<(u8, (u64, u64))> = None;
            for row in rows {
                let end = row
                    .Alias
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(row.Alias.len());
                let alias_lower = String::from_utf16_lossy(&row.Alias[..end]).to_ascii_lowercase();
                let exact = alias_lower == target;
                let partial = !exact && alias_lower.contains(&target);
                if !exact && !partial {
                    continue;
                }
                let is_up = row.OperStatus == 1;
                // MIB_IF_ROW2 bitfield: bit0 = HardwareInterface (0x01), bit1 = FilterInterface (0x02), bit2 = ConnectorPresent (0x04)
                let is_filter = (row.InterfaceAndOperStatusFlags._bitfield & 0x02) != 0;
                // Prefer exact match, operational up, non-filter row
                let score = (if exact { 4 } else { 0 })
                    + (if is_up { 2 } else { 0 })
                    + (if !is_filter { 1 } else { 0 });
                let replace = best.map(|(bs, _)| score > bs).unwrap_or(true);
                if replace {
                    best = Some((score, (row.InOctets, row.OutOctets)));
                }
            }
            FreeMibTable(table as *const _);
            best.map(|(_, pair)| pair)
        }
    }
    #[cfg(not(windows))]
    {
        let base = std::path::Path::new("/sys/class/net").join(adapter_name).join("statistics");
        let rx = std::fs::read_to_string(base.join("rx_bytes")).ok()?.trim().parse::<u64>().ok()?;
        let tx = std::fs::read_to_string(base.join("tx_bytes")).ok()?.trim().parse::<u64>().ok()?;
        Some((rx, tx))
    }
}

/// Read-only `(rx_bytes, tx_bytes)` for Speedo telemetry.
/// On Windows, Wintun/sing-tun (`Speedo Scorpion`) mirrors RX and TX in its NDIS driver,
/// so we read the active physical uplink NIC (Ethernet / Wi-Fi) when available for true
/// asymmetric `down_bps` vs `up_bps`, falling back to `read_adapter_bytes(adapter_name)`.
pub fn read_speedo_telemetry_bytes(adapter_name: &str) -> Option<(u64, u64)> {
    #[cfg(windows)]
    {
        let lower_target = adapter_name.to_ascii_lowercase();
        if lower_target.contains("scorpion") || lower_target.contains("speedo") {
            use windows_sys::Win32::NetworkManagement::IpHelper::{
                FreeMibTable, GetIfTable2, MIB_IF_TABLE2,
            };
            unsafe {
                let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
                let rc = GetIfTable2(&mut table);
                if rc == 0 && !table.is_null() {
                    let num = (*table).NumEntries as usize;
                    let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), num);
                    let mut best: Option<(u64, (u64, u64))> = None;
                    for row in rows {
                        let is_eth_or_wifi = row.Type == 6 || row.Type == 71;
                        let is_up = row.OperStatus == 1;
                        let flags = row.InterfaceAndOperStatusFlags._bitfield;
                        let is_hw = (flags & 0x01) != 0;
                        let is_filter = (flags & 0x02) != 0;
                        if !is_eth_or_wifi || !is_up || !is_hw || is_filter {
                            continue;
                        }
                        let a_end = row.Alias.iter().position(|&c| c == 0).unwrap_or(row.Alias.len());
                        let d_end = row.Description.iter().position(|&c| c == 0).unwrap_or(row.Description.len());
                        let name_l = format!(
                            "{} {}",
                            String::from_utf16_lossy(&row.Alias[..a_end]),
                            String::from_utf16_lossy(&row.Description[..d_end])
                        )
                        .to_ascii_lowercase();
                        let excluded = [
                            "vethernet",
                            "wsl",
                            "hyper-v",
                            "vmware",
                            "virtualbox",
                            "tailscale",
                            "zerotier",
                            "speedo",
                            "scorpion",
                            "loopback",
                            "wintun",
                            "tap-",
                            "npcap",
                        ]
                        .iter()
                        .any(|pat| name_l.contains(pat));
                        if excluded {
                            continue;
                        }
                        let total = row.InOctets.saturating_add(row.OutOctets);
                        if total == 0 {
                            continue;
                        }
                        if best.map(|(bt, _)| total > bt).unwrap_or(true) {
                            best = Some((total, (row.InOctets, row.OutOctets)));
                        }
                    }
                    FreeMibTable(table as *const _);
                    if let Some((_, pair)) = best {
                        return Some(pair);
                    }
                }
            }
        }
    }
    read_adapter_bytes(adapter_name)
}

/// Computes delta `(down_bps, up_bps)` safely (returns `(0, 0)` on first sample or counter reset).
pub fn compute_byte_rate(prev: Option<(u64, u64)>, curr: (u64, u64)) -> (u64, u64) {
    let Some((prx, ptx)) = prev else {
        return (0, 0);
    };
    (curr.0.saturating_sub(prx), curr.1.saturating_sub(ptx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_byte_rates_safely() {
        assert_eq!(compute_byte_rate(None, (1000, 500)), (0, 0));
        assert_eq!(compute_byte_rate(Some((1000, 500)), (1600, 800)), (600, 300));
        // Asymmetric RX/TX stay independent
        let (rx_bps, tx_bps) = compute_byte_rate(Some((10_000, 2_000)), (18_500, 2_350));
        assert_eq!(rx_bps, 8_500);
        assert_eq!(tx_bps, 350);
        assert_ne!(rx_bps, tx_bps);
        // Counter reset does not underflow
        assert_eq!(compute_byte_rate(Some((2000, 900)), (100, 50)), (0, 0));
    }

    #[test]
    fn parses_speedo_scorpion_connected_and_openvpn_apipa_disconnected() {
        let sample = "\
Ethernet adapter Ethernet:
   IPv4 Address. . . . . . . . . . . : 192.0.2.10(Preferred)

Unknown adapter Speedo OpenVPN:
   Autoconfiguration IPv4 Address. . : 169.254.204.16(Preferred)

Unknown adapter Speedo Scorpion:
   IPv4 Address. . . . . . . . . . . : 198.51.100.81(Preferred)
";
        let list = parse_speedo_from_ipconfig(sample);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Speedo Scorpion");
        assert!(list[0].connected);
        assert_eq!(list[0].ip.as_deref(), Some("198.51.100.81"));

        assert_eq!(list[1].name, "Speedo OpenVPN");
        assert!(!list[1].connected);
    }

    #[test]
    fn parses_linux_speedo_interface() {
        let sample = "5: speedo0 inet 10.9.0.2/24 scope global speedo0\n";
        let list = parse_speedo_from_ip_addr(sample);
        assert_eq!(list.len(), 1);
        assert!(list[0].connected);
    }
}
