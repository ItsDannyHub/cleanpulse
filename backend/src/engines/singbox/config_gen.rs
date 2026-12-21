use crate::config::{AppPaths, GEOIP_IR_URLS, GEOSITE_IR_URLS};
use crate::harvester::parser::{ProtocolConfig, ProxyNode};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone)]
pub enum SingBoxNodeItem {
    Outbound(Value),
    Endpoint(Value),
}

#[derive(Debug, Clone)]
pub struct ActiveConfigParams {
    pub listen_addr: String,
    pub mixed_port: u16,
    pub mixed_auth: Option<(String, String)>,
    pub clash_api_port: u16,
    pub clash_secret: String,
    pub bypass_ir: bool,
    pub custom_direct_domains: Vec<String>,
    pub custom_proxy_domains: Vec<String>,
    pub dns_local: String,
    pub dns_remote_host: String,
    pub pool_nodes: Vec<(String, ProxyNode)>,
    pub include_warp_plus_port: Option<u16>,
    pub download_detour: Option<String>,
    pub use_local_srs_if_present: bool,
    /// When false, missing local `.srs` files are omitted cleanly (`.ir` suffix fallback) so offline startup never fails.
    pub allow_remote_srs: bool,
}

#[derive(Debug, Clone)]
pub struct WarpDetourSpec {
    pub private_key: String,
    pub public_key: String,
    pub address: Vec<String>,
    pub reserved: Vec<u8>,
    pub endpoint_host: String,
    pub endpoint_port: u16,
    pub mtu: u16,
}

impl Default for WarpDetourSpec {
    fn default() -> Self {
        Self {
            private_key: "REPLACE_WITH_WARP_PRIVATE_KEY=".to_string(),
            public_key: "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=".to_string(),
            address: vec![
                "172.16.0.2/32".to_string(),
                "2606:4700:110::2/128".to_string(),
            ],
            reserved: vec![0, 0, 0],
            endpoint_host: "162.159.192.1".to_string(),
            endpoint_port: 500,
            mtu: 1280,
        }
    }
}

/// Converts a parsed ProxyNode into either a `sing-box v1.14.4` outbound or endpoint (WireGuard).
pub fn node_to_singbox_item(node: &ProxyNode, tag: &str, detour: Option<&str>) -> SingBoxNodeItem {
    match &node.config {
        ProtocolConfig::Vless {
            uuid,
            flow,
            security,
            sni,
            fp,
            pbk,
            sid,
            network,
            host,
            path,
            service_name,
            insecure,
            alpn,
        } => {
            let mut obj = Map::new();
            obj.insert("type".into(), json!("vless"));
            obj.insert("tag".into(), json!(tag));
            obj.insert("server".into(), json!(node.server));
            obj.insert("server_port".into(), json!(node.port));
            obj.insert("uuid".into(), json!(uuid));
            if let Some(f) = flow {
                obj.insert("flow".into(), json!(f));
            }
            if let Some(d) = detour {
                obj.insert("detour".into(), json!(d));
            }
            if let Some(tls) = build_tls(security, sni, fp, pbk, sid, *insecure, alpn) {
                obj.insert("tls".into(), tls);
            }
            if let Some(tr) = build_transport(network, host, path, service_name) {
                obj.insert("transport".into(), tr);
            }
            SingBoxNodeItem::Outbound(Value::Object(obj))
        }
        ProtocolConfig::Vmess {
            uuid,
            alter_id,
            cipher,
            security,
            sni,
            network,
            host,
            path,
            service_name,
            insecure,
            alpn,
        } => {
            let mut obj = Map::new();
            obj.insert("type".into(), json!("vmess"));
            obj.insert("tag".into(), json!(tag));
            obj.insert("server".into(), json!(node.server));
            obj.insert("server_port".into(), json!(node.port));
            obj.insert("uuid".into(), json!(uuid));
            obj.insert("alter_id".into(), json!(alter_id));
            obj.insert("security".into(), json!(cipher));
            if let Some(d) = detour {
                obj.insert("detour".into(), json!(d));
            }
            if let Some(tls) = build_tls(security, sni, &None, &None, &None, *insecure, alpn) {
                obj.insert("tls".into(), tls);
            }
            if let Some(tr) = build_transport(network, host, path, service_name) {
                obj.insert("transport".into(), tr);
            }
            SingBoxNodeItem::Outbound(Value::Object(obj))
        }
        ProtocolConfig::Trojan {
            password,
            security,
            sni,
            fp,
            pbk,
            sid,
            network,
            host,
            path,
            service_name,
            insecure,
            alpn,
        } => {
            let mut obj = Map::new();
            obj.insert("type".into(), json!("trojan"));
            obj.insert("tag".into(), json!(tag));
            obj.insert("server".into(), json!(node.server));
            obj.insert("server_port".into(), json!(node.port));
            obj.insert("password".into(), json!(password));
            if let Some(d) = detour {
                obj.insert("detour".into(), json!(d));
            }
            if let Some(tls) = build_tls(security, sni, fp, pbk, sid, *insecure, alpn) {
                obj.insert("tls".into(), tls);
            }
            if let Some(tr) = build_transport(network, host, path, service_name) {
                obj.insert("transport".into(), tr);
            }
            SingBoxNodeItem::Outbound(Value::Object(obj))
        }
        ProtocolConfig::Hysteria2 {
            password,
            sni,
            obfs,
            obfs_password,
            insecure,
            up_mbps,
            down_mbps,
            disable_chrome_parrot,
        } => {
            let mut obj = Map::new();
            obj.insert("type".into(), json!("hysteria2"));
            obj.insert("tag".into(), json!(tag));
            obj.insert("server".into(), json!(node.server));
            obj.insert("server_port".into(), json!(node.port));
            obj.insert("password".into(), json!(password));
            if let Some(u) = up_mbps {
                obj.insert("up_mbps".into(), json!(u));
            }
            if let Some(d) = down_mbps {
                obj.insert("down_mbps".into(), json!(d));
            }
            if let Some(o_type) = obfs {
                let mut ob = Map::new();
                ob.insert("type".into(), json!(o_type));
                if let Some(opw) = obfs_password {
                    ob.insert("password".into(), json!(opw));
                }
                obj.insert("obfs".into(), Value::Object(ob));
            }
            if let Some(d) = detour {
                obj.insert("detour".into(), json!(d));
            }
            let mut tls = Map::new();
            tls.insert("enabled".into(), json!(true));
            if let Some(s) = sni {
                tls.insert("server_name".into(), json!(s));
            }
            if *insecure {
                tls.insert("insecure".into(), json!(true));
            }
            if *disable_chrome_parrot {
                tls.insert("disable_chrome_parrot".into(), json!(true));
            }
            obj.insert("tls".into(), Value::Object(tls));
            SingBoxNodeItem::Outbound(Value::Object(obj))
        }
        ProtocolConfig::WireGuard {
            private_key,
            public_key,
            preshared_key,
            address,
            reserved,
            mtu,
        } => {
            // sing-box v1.14.4: WireGuard MUST be under top-level `endpoints`
            let mut peer = Map::new();
            peer.insert("address".into(), json!(node.server));
            peer.insert("port".into(), json!(node.port));
            peer.insert("public_key".into(), json!(public_key));
            peer.insert("allowed_ips".into(), json!(["0.0.0.0/0", "::/0"]));
            if let Some(psk) = preshared_key {
                peer.insert("pre_shared_key".into(), json!(psk));
            }
            if !reserved.is_empty() {
                peer.insert("reserved".into(), json!(reserved));
            }

            let mut ep = Map::new();
            ep.insert("type".into(), json!("wireguard"));
            ep.insert("tag".into(), json!(tag));
            ep.insert("address".into(), json!(address));
            ep.insert("private_key".into(), json!(private_key));
            ep.insert("mtu".into(), json!(mtu));
            if let Some(d) = detour {
                ep.insert("detour".into(), json!(d));
            }
            ep.insert("peers".into(), json!([Value::Object(peer)]));
            SingBoxNodeItem::Endpoint(Value::Object(ep))
        }
        ProtocolConfig::Shadowsocks { method, password } => {
            let mut obj = Map::new();
            obj.insert("type".into(), json!("shadowsocks"));
            obj.insert("tag".into(), json!(tag));
            obj.insert("server".into(), json!(node.server));
            obj.insert("server_port".into(), json!(node.port));
            obj.insert("method".into(), json!(method));
            obj.insert("password".into(), json!(password));
            if let Some(d) = detour {
                obj.insert("detour".into(), json!(d));
            }
            SingBoxNodeItem::Outbound(Value::Object(obj))
        }
    }
}

fn build_tls(
    security: &str,
    sni: &Option<String>,
    fp: &Option<String>,
    pbk: &Option<String>,
    sid: &Option<String>,
    insecure: bool,
    alpn: &[String],
) -> Option<Value> {
    if security != "tls" && security != "reality" {
        return None;
    }
    let mut tls = Map::new();
    tls.insert("enabled".into(), json!(true));
    if let Some(s) = sni {
        if !s.is_empty() {
            tls.insert("server_name".into(), json!(s));
        }
    }
    if insecure {
        tls.insert("insecure".into(), json!(true));
    }
    if !alpn.is_empty() {
        tls.insert("alpn".into(), json!(alpn));
    }
    if security == "reality" {
        let fingerprint = fp.as_deref().unwrap_or("chrome");
        tls.insert(
            "utls".into(),
            json!({ "enabled": true, "fingerprint": fingerprint }),
        );
        let mut reality = Map::new();
        reality.insert("enabled".into(), json!(true));
        if let Some(p) = pbk {
            reality.insert("public_key".into(), json!(p));
        }
        if let Some(s) = sid {
            reality.insert("short_id".into(), json!(s));
        }
        tls.insert("reality".into(), Value::Object(reality));
    } else if let Some(f) = fp {
        tls.insert(
            "utls".into(),
            json!({ "enabled": true, "fingerprint": f }),
        );
    }
    Some(Value::Object(tls))
}

fn build_transport(
    network: &str,
    host: &Option<String>,
    path: &Option<String>,
    service_name: &Option<String>,
) -> Option<Value> {
    match network {
        "ws" => {
            let mut tr = Map::new();
            tr.insert("type".into(), json!("ws"));
            if let Some(p) = path {
                tr.insert("path".into(), json!(p));
            }
            if let Some(h) = host {
                tr.insert("headers".into(), json!({ "Host": h }));
            }
            Some(Value::Object(tr))
        }
        "grpc" => {
            let mut tr = Map::new();
            tr.insert("type".into(), json!("grpc"));
            if let Some(sn) = service_name.as_ref().or(path.as_ref()) {
                tr.insert("service_name".into(), json!(sn));
            }
            Some(Value::Object(tr))
        }
        "httpupgrade" => {
            let mut tr = Map::new();
            tr.insert("type".into(), json!("httpupgrade"));
            if let Some(p) = path {
                tr.insert("path".into(), json!(p));
            }
            if let Some(h) = host {
                tr.insert("host".into(), json!(h));
            }
            Some(Value::Object(tr))
        }
        _ => None,
    }
}

fn build_iran_rulesets(paths: &AppPaths, params: &ActiveConfigParams) -> (Vec<Value>, bool, bool) {
    if !params.bypass_ir {
        return (Vec::new(), false, false);
    }

    let mut sets = Vec::new();
    let mut has_geoip = false;
    let mut has_geosite = false;

    if params.use_local_srs_if_present && paths.geoip_ir_srs.is_file() {
        sets.push(json!({
            "tag": "geoip-ir",
            "type": "local",
            "format": "binary",
            "path": paths.geoip_ir_srs.to_string_lossy().replace('\\', "/"),
        }));
        has_geoip = true;
    } else if params.allow_remote_srs {
        let mut s = Map::new();
        s.insert("tag".into(), json!("geoip-ir"));
        s.insert("type".into(), json!("remote"));
        s.insert("format".into(), json!("binary"));
        s.insert("url".into(), json!(GEOIP_IR_URLS[0]));
        if let Some(detour) = &params.download_detour {
            s.insert("download_detour".into(), json!(detour));
        }
        sets.push(Value::Object(s));
        has_geoip = true;
    }

    if params.use_local_srs_if_present && paths.geosite_ir_srs.is_file() {
        sets.push(json!({
            "tag": "geosite-ir",
            "type": "local",
            "format": "binary",
            "path": paths.geosite_ir_srs.to_string_lossy().replace('\\', "/"),
        }));
        has_geosite = true;
    } else if params.allow_remote_srs {
        let mut s = Map::new();
        s.insert("tag".into(), json!("geosite-ir"));
        s.insert("type".into(), json!("remote"));
        s.insert("format".into(), json!("binary"));
        s.insert("url".into(), json!(GEOSITE_IR_URLS[0]));
        if let Some(detour) = &params.download_detour {
            s.insert("download_detour".into(), json!(detour));
        }
        sets.push(Value::Object(s));
        has_geosite = true;
    }

    (sets, has_geoip, has_geosite)
}

fn build_active_core(paths: &AppPaths, params: &ActiveConfigParams, enable_tun: bool) -> Value {
    let mut selector_tags: Vec<String> = Vec::new();
    let mut outbounds: Vec<Value> = Vec::new();
    let mut endpoints: Vec<Value> = Vec::new();

    for (tag, node) in &params.pool_nodes {
        selector_tags.push(tag.clone());
        match node_to_singbox_item(node, tag, None) {
            SingBoxNodeItem::Outbound(v) => outbounds.push(v),
            SingBoxNodeItem::Endpoint(v) => endpoints.push(v),
        }
    }

    if let Some(wp_port) = params.include_warp_plus_port {
        selector_tags.push("warp-plus-local".to_string());
        outbounds.push(json!({
            "type": "socks",
            "tag": "warp-plus-local",
            "server": "127.0.0.1",
            "server_port": wp_port,
            "version": "5"
        }));
    }

    selector_tags.push("direct".to_string());
    let default_tag = selector_tags[0].clone();

    let mut all_outbounds = vec![json!({
        "type": "selector",
        "tag": "active-select",
        "outbounds": selector_tags,
        "default": default_tag,
        "interrupt_exist_connections": false
    })];
    all_outbounds.extend(outbounds);
    all_outbounds.push(json!({ "type": "direct", "tag": "direct" }));

    let mut mixed_in = Map::new();
    mixed_in.insert("type".into(), json!("mixed"));
    mixed_in.insert("tag".into(), json!("mixed-in"));
    mixed_in.insert("listen".into(), json!(params.listen_addr));
    mixed_in.insert("listen_port".into(), json!(params.mixed_port));
    mixed_in.insert("set_system_proxy".into(), json!(false));
    if let Some((user, pass)) = &params.mixed_auth {
        if !user.is_empty() && !pass.is_empty() {
            mixed_in.insert(
                "users".into(),
                json!([{ "username": user, "password": pass }]),
            );
        }
    }

    let mut inbounds = vec![Value::Object(mixed_in)];
    if enable_tun {
        inbounds.push(json!({
            "type": "tun",
            "tag": "tun-in",
            "interface_name": "cleanpulse0",
            "address": ["172.19.0.1/30"],
            "mtu": 1400,
            "auto_route": true,
            "strict_route": true,
            "stack": "mixed"
        }));
    }

    let (rule_sets, has_geoip, has_geosite) = build_iran_rulesets(paths, params);

    // Modern v1.14.4 DNS format: typed servers, no legacy `address`, no deprecated rule `strategy`
    let mut dns_rules: Vec<Value> = Vec::new();
    if !params.custom_direct_domains.is_empty() {
        dns_rules.push(json!({
            "domain_suffix": params.custom_direct_domains,
            "server": "dns-local"
        }));
    }
    if params.bypass_ir {
        if has_geosite {
            dns_rules.push(json!({
                "rule_set": ["geosite-ir"],
                "server": "dns-local"
            }));
        }
        dns_rules.push(json!({
            "domain_suffix": [".ir"],
            "server": "dns-local"
        }));
    }

    let mut route_rules: Vec<Value> = vec![json!({ "action": "sniff" })];
    if enable_tun {
        route_rules.push(json!({ "protocol": "dns", "action": "hijack-dns" }));
    }
    // Always keep localhost / 127.0.0.1 / private LAN direct.
    route_rules.push(json!({ "ip_is_private": true, "outbound": "direct" }));
    route_rules.push(json!({ "domain": ["localhost"], "outbound": "direct" }));
    if !params.custom_direct_domains.is_empty() {
        route_rules.push(json!({
            "domain_suffix": params.custom_direct_domains,
            "outbound": "direct"
        }));
    }
    if !params.custom_proxy_domains.is_empty() {
        route_rules.push(json!({
            "domain_suffix": params.custom_proxy_domains,
            "outbound": "active-select"
        }));
    }
    if params.bypass_ir {
        let mut active_sets = Vec::new();
        if has_geosite {
            active_sets.push("geosite-ir");
        }
        if has_geoip {
            active_sets.push("geoip-ir");
        }
        if !active_sets.is_empty() {
            route_rules.push(json!({
                "rule_set": active_sets,
                "outbound": "direct"
            }));
        }
        route_rules.push(json!({
            "domain_suffix": [".ir"],
            "outbound": "direct"
        }));
    }

    let mut root = Map::new();
    root.insert("log".into(), json!({ "level": "info", "timestamp": true }));
    root.insert(
        "dns".into(),
        json!({
            "servers": [
                { "tag": "dns-local", "type": "udp", "server": params.dns_local },
                { "tag": "dns-remote", "type": "https", "server": params.dns_remote_host, "detour": "active-select" }
            ],
            "rules": dns_rules,
            "final": "dns-remote",
            "strategy": if enable_tun { "ipv4_only" } else { "prefer_ipv4" }
        }),
    );
    root.insert("inbounds".into(), json!(inbounds));
    root.insert("outbounds".into(), json!(all_outbounds));
    if !endpoints.is_empty() {
        root.insert("endpoints".into(), json!(endpoints));
    }

    let mut route = Map::new();
    if !rule_sets.is_empty() {
        route.insert("rule_set".into(), json!(rule_sets));
    }
    route.insert("rules".into(), json!(route_rules));
    route.insert("final".into(), json!("active-select"));
    route.insert("auto_detect_interface".into(), json!(true));
    route.insert("default_domain_resolver".into(), json!("dns-local"));
    root.insert("route".into(), Value::Object(route));

    // Strictly bind Clash API to loopback 127.0.0.1 with bearer secret.
    root.insert(
        "experimental".into(),
        json!({
            "clash_api": {
                "external_controller": format!("127.0.0.1:{}", params.clash_api_port),
                "secret": params.clash_secret
            }
        }),
    );

    Value::Object(root)
}

/// Template A: Active mixed proxy (10818 default isolated port) + Iran split-tunneling + Clash API.
pub fn build_active_mixed_config(paths: &AppPaths, params: &ActiveConfigParams) -> Value {
    build_active_core(paths, params, false)
}

/// Template B: Optional TUN mode + Clean real-IP Split-DNS (zero Fake-IP conflict).
pub fn build_active_tun_config(paths: &AppPaths, params: &ActiveConfigParams) -> Value {
    build_active_core(paths, params, true)
}

/// Template C: Isolated ephemeral parallel probe batch config.
pub fn build_probe_batch_config(entries: &[(u16, &ProxyNode)]) -> Value {
    let mut inbounds = Vec::with_capacity(entries.len());
    let mut outbounds = Vec::new();
    let mut endpoints = Vec::new();
    let mut rules = Vec::with_capacity(entries.len());
    let mut first_tag = "direct".to_string();

    for (idx, (port, node)) in entries.iter().enumerate() {
        let in_tag = format!("probe-in-{}", idx);
        let cand_tag = format!("cand-{}", idx);
        if idx == 0 {
            first_tag = cand_tag.clone();
        }
        inbounds.push(json!({
            "type": "socks",
            "tag": in_tag,
            "listen": "127.0.0.1",
            "listen_port": port
        }));
        match node_to_singbox_item(node, &cand_tag, None) {
            SingBoxNodeItem::Outbound(v) => outbounds.push(v),
            SingBoxNodeItem::Endpoint(v) => endpoints.push(v),
        }
        rules.push(json!({
            "inbound": [in_tag],
            "outbound": cand_tag
        }));
    }

    if outbounds.is_empty() {
        outbounds.push(json!({ "type": "direct", "tag": "direct" }));
    }

    let mut root = Map::new();
    root.insert("log".into(), json!({ "level": "warn" }));
    root.insert(
        "dns".into(),
        json!({
            "servers": [
                { "tag": "dns-probe", "type": "udp", "server": "1.1.1.1" }
            ]
        }),
    );
    root.insert("inbounds".into(), json!(inbounds));
    root.insert("outbounds".into(), json!(outbounds));
    if !endpoints.is_empty() {
        root.insert("endpoints".into(), json!(endpoints));
    }
    root.insert(
        "route".into(),
        json!({
            "rules": rules,
            "final": first_tag,
            "default_domain_resolver": "dns-probe"
        }),
    );
    Value::Object(root)
}

/// Template D: WARP Detour Chain (free entry node -> native WireGuard endpoint + optional warp-plus local SOCKS5).
pub fn build_warp_detour_config(
    entry_node: &ProxyNode,
    warp: &WarpDetourSpec,
    mixed_port: u16,
    warp_plus_port: u16,
) -> Value {
    let mut outbounds = Vec::new();
    let mut endpoints = Vec::new();

    match node_to_singbox_item(entry_node, "entry-node-1", None) {
        SingBoxNodeItem::Outbound(v) => outbounds.push(v),
        SingBoxNodeItem::Endpoint(v) => endpoints.push(v),
    }

    outbounds.push(json!({
        "type": "socks",
        "tag": "warp-plus-local",
        "server": "127.0.0.1",
        "server_port": warp_plus_port,
        "version": "5"
    }));
    outbounds.push(json!({
        "type": "selector",
        "tag": "active-select",
        "outbounds": ["warp-detour-1", "warp-plus-local", "entry-node-1"],
        "default": "warp-detour-1"
    }));
    outbounds.push(json!({ "type": "direct", "tag": "direct" }));

    endpoints.push(json!({
        "type": "wireguard",
        "tag": "warp-detour-1",
        "address": warp.address,
        "private_key": warp.private_key,
        "mtu": warp.mtu,
        "detour": "entry-node-1",
        "peers": [{
            "address": warp.endpoint_host,
            "port": warp.endpoint_port,
            "public_key": warp.public_key,
            "reserved": warp.reserved,
            "allowed_ips": ["0.0.0.0/0", "::/0"]
        }]
    }));

    json!({
        "log": { "level": "info", "timestamp": true },
        "dns": {
            "servers": [
                { "tag": "dns-local", "type": "udp", "server": "178.22.122.100" },
                { "tag": "dns-remote", "type": "https", "server": "1.1.1.1", "detour": "active-select" }
            ],
            "final": "dns-remote"
        },
        "inbounds": [{
            "type": "mixed",
            "tag": "mixed-in",
            "listen": "127.0.0.1",
            "listen_port": mixed_port
        }],
        "outbounds": outbounds,
        "endpoints": endpoints,
        "route": {
            "rules": [
                { "action": "sniff" },
                { "ip_is_private": true, "outbound": "direct" },
                { "domain": ["localhost"], "outbound": "direct" }
            ],
            "final": "active-select",
            "default_domain_resolver": "dns-local"
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harvester::parser::parse_uri;

    #[test]
    fn wireguard_goes_into_endpoints_not_outbounds() {
        let wg = parse_uri("wireguard://uK9e6K4u8l4iV6mN3pQ2rS5tU7vW9xY1zA3bC5dE7fE=@162.159.192.1:500?publickey=bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=&address=172.16.0.2/32&reserved=0,0,0&mtu=1280#WG").unwrap();
        let cfg = build_probe_batch_config(&[(19000, &wg)]);
        assert!(cfg.get("endpoints").is_some(), "WireGuard must be placed in top-level endpoints");
        let eps = cfg["endpoints"].as_array().unwrap();
        assert_eq!(eps.len(), 1);
        assert_eq!(eps[0]["type"], "wireguard");
        assert_eq!(eps[0]["tag"], "cand-0");
    }

    #[test]
    fn active_config_has_loopback_clash_api_localhost_direct_and_offline_fallback() {
        let tmp = std::env::temp_dir().join("cleanpulse-cfg-test-p2");
        let _ = std::fs::remove_dir_all(&tmp);
        let paths = AppPaths::from_root(tmp.clone()).unwrap();
        let vless = parse_uri("vless://11111111-2222-3333-4444-555555555555@example.com:443?security=tls&sni=example.com#V1").unwrap();
        let params = ActiveConfigParams {
            listen_addr: "127.0.0.1".into(),
            mixed_port: 10818,
            mixed_auth: None,
            clash_api_port: 19090,
            clash_secret: "secret".into(),
            bypass_ir: true,
            custom_direct_domains: vec!["shaparak.ir".into()],
            custom_proxy_domains: vec!["gemini.google.com".into()],
            dns_local: "178.22.122.100".into(),
            dns_remote_host: "1.1.1.1".into(),
            pool_nodes: vec![("pool-1".into(), vless)],
            include_warp_plus_port: Some(10828),
            download_detour: None,
            use_local_srs_if_present: true,
            allow_remote_srs: false,
        };
        let cfg = build_active_mixed_config(&paths, &params);
        let ctrl = cfg["experimental"]["clash_api"]["external_controller"].as_str().unwrap();
        assert!(ctrl.starts_with("127.0.0.1:"), "Clash API must stay on loopback");
        assert!(cfg["route"].get("rule_set").is_none(), "Missing local .srs omitted cleanly when offline");
        let rules = cfg["route"]["rules"].as_array().unwrap();
        assert!(rules.iter().any(|r| r.get("domain").is_some() && r["outbound"] == "direct"));
        assert!(rules.iter().any(|r| r.get("domain_suffix") == Some(&json!([".ir"]))));
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
