//! Read-only Linux network throughput reader (`/proc/net/route` + `/sys/class/net/`).
//! Always reports real independent `(rx_bytes, tx_bytes)` counters — never fake values.

/// Parses `/proc/net/route` and returns the interface carrying the active default route
/// (`Destination == 00000000`, `RTF_UP` flag `0x1` set), preferring the lowest metric.
#[cfg(any(target_os = "linux", test))]
pub fn parse_proc_net_route_default_iface(content: &str) -> Option<String> {
    let mut best: Option<(u32, String)> = None;
    for line in content.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 7 {
            continue;
        }
        let iface = cols[0];
        let dest = cols[1];
        let flags = u32::from_str_radix(cols[3], 16).unwrap_or(0);
        let metric = cols[6].parse::<u32>().unwrap_or(u32::MAX);
        // Destination 00000000 = default route; RTF_UP = 0x1
        if dest == "00000000" && (flags & 0x1) != 0 && iface != "lo" {
            let replace = best.as_ref().map(|(bm, _)| metric < *bm).unwrap_or(true);
            if replace {
                best = Some((metric, iface.to_string()));
            }
        }
    }
    best.map(|(_, iface)| iface)
}

#[cfg(target_os = "linux")]
fn is_container_bridge(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "lo"
        || lower.starts_with("docker")
        || lower.starts_with("podman")
        || lower.starts_with("cni")
        || lower.starts_with("br-")
        || lower.starts_with("virbr")
        || lower.starts_with("veth")
}

#[cfg(target_os = "linux")]
fn is_tunnel_iface(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with("tun")
        || lower.starts_with("wg")
        || lower.starts_with("sing")
        || lower.starts_with("utun")
        || lower.starts_with("ppp")
        || lower.starts_with("tailscale")
        || lower.starts_with("mullvad")
        || lower.starts_with("proton")
        || lower.starts_with("nordlynx")
}

/// Reads real `(rx_bytes, tx_bytes)` independently from `/sys/class/net/<iface>/statistics/`.
#[cfg(target_os = "linux")]
pub fn read_linux_iface_bytes(iface: &str) -> Option<(u64, u64)> {
    if iface.is_empty() || iface.contains('/') || iface.contains("..") {
        return None;
    }
    let base = std::path::Path::new("/sys/class/net")
        .join(iface)
        .join("statistics");
    let rx = std::fs::read_to_string(base.join("rx_bytes"))
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    let tx = std::fs::read_to_string(base.join("tx_bytes"))
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()?;
    Some((rx, tx))
}

/// Detects the active default-route or TUN/WG interface on Linux.
#[cfg(target_os = "linux")]
pub fn detect_active_linux_interface() -> Option<String> {
    if let Ok(route_table) = std::fs::read_to_string("/proc/net/route") {
        if let Some(iface) = parse_proc_net_route_default_iface(&route_table) {
            if read_linux_iface_bytes(&iface).is_some() {
                return Some(iface);
            }
        }
    }

    let entries = std::fs::read_dir("/sys/class/net").ok()?;
    let mut best: Option<(bool, u64, String)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_container_bridge(&name) {
            continue;
        }
        let state = std::fs::read_to_string(entry.path().join("operstate"))
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let Some((rx, tx)) = read_linux_iface_bytes(&name) else {
            continue;
        };
        let total = rx.saturating_add(tx);
        let is_tun = is_tunnel_iface(&name);
        let active = state == "up" || (is_tun && state == "unknown" && total > 0);
        if !active {
            continue;
        }
        let replace = best
            .as_ref()
            .map(|(bt, btot, _)| (is_tun, total) > (*bt, *btot))
            .unwrap_or(true);
        if replace {
            best = Some((is_tun, total, name));
        }
    }
    best.map(|(_, _, name)| name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_proc_net_route_prefers_lowest_metric_default_route() {
        let sample = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
wlan0\t00000000\t0101A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
tun0\t00000000\t010012AC\t0003\t0\t0\t50\t00000000\t0\t0\t0
wlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0
";
        assert_eq!(
            parse_proc_net_route_default_iface(sample).as_deref(),
            Some("tun0")
        );
    }

    #[test]
    fn ignores_non_default_and_down_routes() {
        let sample = "\
Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT
eth0\t00000000\t0101A8C0\t0000\t0\t0\t10\t00000000\t0\t0\t0
lo\t00000000\t00000000\t0003\t0\t0\t0\t00000000\t0\t0\t0
docker0\t000011AC\t00000000\t0001\t0\t0\t0\t0000FFFF\t0\t0\t0
";
        assert_eq!(parse_proc_net_route_default_iface(sample), None);
    }
}
