use crate::error::{AppError, AppResult};
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use url::Url;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProtocolKind {
    Vless,
    Vmess,
    Trojan,
    Hysteria2,
    WireGuard,
    Shadowsocks,
}

impl ProtocolKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            ProtocolKind::Vless => "vless",
            ProtocolKind::Vmess => "vmess",
            ProtocolKind::Trojan => "trojan",
            ProtocolKind::Hysteria2 => "hysteria2",
            ProtocolKind::WireGuard => "wireguard",
            ProtocolKind::Shadowsocks => "shadowsocks",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProtocolConfig {
    Vless {
        uuid: String,
        flow: Option<String>,
        security: String, // none | tls | reality
        sni: Option<String>,
        fp: Option<String>,
        pbk: Option<String>,
        sid: Option<String>,
        network: String, // tcp | ws | grpc | httpupgrade | xhttp
        host: Option<String>,
        path: Option<String>,
        service_name: Option<String>,
        insecure: bool,
        alpn: Vec<String>,
    },
    Vmess {
        uuid: String,
        alter_id: u16,
        cipher: String,
        security: String, // none | tls
        sni: Option<String>,
        network: String, // tcp | ws | grpc | httpupgrade
        host: Option<String>,
        path: Option<String>,
        service_name: Option<String>,
        insecure: bool,
        alpn: Vec<String>,
    },
    Trojan {
        password: String,
        security: String, // tls | reality | none
        sni: Option<String>,
        fp: Option<String>,
        pbk: Option<String>,
        sid: Option<String>,
        network: String,
        host: Option<String>,
        path: Option<String>,
        service_name: Option<String>,
        insecure: bool,
        alpn: Vec<String>,
    },
    Hysteria2 {
        password: String,
        sni: Option<String>,
        obfs: Option<String>,
        obfs_password: Option<String>,
        insecure: bool,
        up_mbps: Option<u32>,
        down_mbps: Option<u32>,
        disable_chrome_parrot: bool,
    },
    WireGuard {
        private_key: String,
        public_key: String,
        preshared_key: Option<String>,
        address: Vec<String>,
        reserved: Vec<u8>,
        mtu: u16,
    },
    Shadowsocks {
        method: String,
        password: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyNode {
    pub id: String,
    pub fingerprint: String,
    pub name: String,
    pub protocol: ProtocolKind,
    pub server: String,
    pub port: u16,
    pub raw_uri: String,
    pub config: ProtocolConfig,
    pub udp_capable: bool,
    pub is_detour: bool,
    pub detour_entry_id: Option<String>,
}

pub fn decode_base64_flexible(input: &str) -> Option<Vec<u8>> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return None;
    }
    STANDARD
        .decode(&cleaned)
        .or_else(|_| STANDARD_NO_PAD.decode(&cleaned))
        .or_else(|_| URL_SAFE.decode(&cleaned))
        .or_else(|_| URL_SAFE_NO_PAD.decode(&cleaned))
        .ok()
}

pub fn parse_subscription_payload(payload: &str) -> Vec<ProxyNode> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let text = if has_proxy_uri_scheme(trimmed) {
        trimmed.to_string()
    } else if let Some(decoded) = decode_base64_flexible(trimmed) {
        String::from_utf8(decoded).unwrap_or_else(|_| trimmed.to_string())
    } else {
        trimmed.to_string()
    };

    let mut nodes = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Ok(node) = parse_uri(line) {
            nodes.push(node);
        }
    }
    deduplicate_nodes(nodes)
}

fn has_proxy_uri_scheme(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    l.contains("vless://")
        || l.contains("vmess://")
        || l.contains("trojan://")
        || l.contains("hysteria2://")
        || l.contains("hy2://")
        || l.contains("wireguard://")
        || l.contains("wg://")
        || l.contains("ss://")
}

pub fn parse_uri(raw: &str) -> AppResult<ProxyNode> {
    let s = raw.trim();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("vless://") {
        parse_vless(s)
    } else if lower.starts_with("vmess://") {
        parse_vmess(s)
    } else if lower.starts_with("trojan://") {
        parse_trojan(s)
    } else if lower.starts_with("hysteria2://") || lower.starts_with("hy2://") {
        parse_hysteria2(s)
    } else if lower.starts_with("wireguard://") || lower.starts_with("wg://") {
        parse_wireguard(s)
    } else if lower.starts_with("ss://") {
        parse_shadowsocks(s)
    } else {
        Err(AppError::Parse(format!("Unsupported URI scheme: {}", s)))
    }
}

/// Parses URL query parameters while preserving literal `+` characters (unlike `form_urlencoded`
/// which converts `+` to space and corrupts raw Base64 `pbk`/`publickey`/`psk` parameters).
fn query_map(url: &Url) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Some(q) = url.query() {
        for pair in q.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (k, v) = match pair.split_once('=') {
                Some((k, v)) => (k, v),
                None => (pair, ""),
            };
            let key = percent_decode_preserve_plus(k).to_ascii_lowercase();
            let val = percent_decode_preserve_plus(v);
            map.insert(key, val);
        }
    }
    map
}

fn percent_decode_preserve_plus(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_alpn(val: Option<&String>) -> Vec<String> {
    val.map(|s| {
        s.split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

fn fragment_name(url: &Url, fallback: &str) -> String {
    url.fragment()
        .map(|f| percent_decode_simple(f))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string())
}

fn percent_decode_simple(s: &str) -> String {
    url::form_urlencoded::parse(format!("x={}", s).as_bytes())
        .find(|(k, _)| k == "x")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_else(|| s.to_string())
}

fn finalize_node(
    raw_uri: &str,
    name: String,
    protocol: ProtocolKind,
    server: String,
    port: u16,
    config: ProtocolConfig,
    udp_capable: bool,
) -> ProxyNode {
    let mut node = ProxyNode {
        id: Uuid::new_v4().to_string(),
        fingerprint: String::new(),
        name,
        protocol,
        server,
        port,
        raw_uri: raw_uri.to_string(),
        config,
        udp_capable,
        is_detour: false,
        detour_entry_id: None,
    };
    node.fingerprint = canonical_fingerprint(&node);
    node
}

fn parse_vless(raw: &str) -> AppResult<ProxyNode> {
    let url = Url::parse(raw)?;
    let uuid = percent_decode_simple(url.username());
    let server = url
        .host_str()
        .ok_or_else(|| AppError::Parse("VLESS missing host".into()))?
        .trim_matches(|c| c == '[' || c == ']')
        .to_string();
    let port = url.port().unwrap_or(443);
    let q = query_map(&url);

    let security = q
        .get("security")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "none".to_string());
    let network = q
        .get("type")
        .or_else(|| q.get("net"))
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_string());
    let insecure = q
        .get("allowinsecure")
        .or_else(|| q.get("insecure"))
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);

    let name = fragment_name(&url, &format!("vless-{}:{}", server, port));

    let config = ProtocolConfig::Vless {
        uuid,
        flow: q.get("flow").filter(|s| !s.is_empty()).cloned(),
        security,
        sni: q.get("sni").or_else(|| q.get("servername")).cloned(),
        fp: q.get("fp").filter(|s| !s.is_empty()).cloned(),
        pbk: q.get("pbk").filter(|s| !s.is_empty()).cloned(),
        sid: q.get("sid").filter(|s| !s.is_empty()).cloned(),
        network,
        host: q.get("host").filter(|s| !s.is_empty()).cloned(),
        path: q.get("path").filter(|s| !s.is_empty()).cloned(),
        service_name: q
            .get("servicename")
            .or_else(|| q.get("service_name"))
            .filter(|s| !s.is_empty())
            .cloned(),
        insecure,
        alpn: parse_alpn(q.get("alpn")),
    };

    Ok(finalize_node(
        raw,
        name,
        ProtocolKind::Vless,
        server,
        port,
        config,
        true,
    ))
}

fn parse_vmess(raw: &str) -> AppResult<ProxyNode> {
    let encoded = raw
        .trim_start_matches("vmess://")
        .trim_start_matches("VMESS://");
    let decoded = decode_base64_flexible(encoded)
        .ok_or_else(|| AppError::Parse("Invalid VMess base64".into()))?;
    let v: Value = serde_json::from_slice(&decoded)?;

    let str_field = |k: &str| -> Option<String> {
        v.get(k).and_then(|val| match val {
            Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
    };

    let server = str_field("add").ok_or_else(|| AppError::Parse("VMess missing add".into()))?;
    let port: u16 = str_field("port")
        .and_then(|s| s.parse().ok())
        .unwrap_or(443);
    let uuid = str_field("id").ok_or_else(|| AppError::Parse("VMess missing id".into()))?;
    let alter_id: u16 = str_field("aid").and_then(|s| s.parse().ok()).unwrap_or(0);
    let cipher = str_field("scy").unwrap_or_else(|| "auto".to_string());
    let network = str_field("net")
        .unwrap_or_else(|| "tcp".to_string())
        .to_ascii_lowercase();
    let tls_val = str_field("tls")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let security = if tls_val == "tls" { "tls" } else { "none" }.to_string();
    let name = str_field("ps").unwrap_or_else(|| format!("vmess-{}:{}", server, port));
    let insecure = v
        .get("allowInsecure")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);

    let config = ProtocolConfig::Vmess {
        uuid,
        alter_id,
        cipher,
        security,
        sni: str_field("sni").or_else(|| str_field("host")),
        network,
        host: str_field("host"),
        path: str_field("path"),
        service_name: str_field("path"),
        insecure,
        alpn: str_field("alpn")
            .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
            .unwrap_or_default(),
    };

    Ok(finalize_node(
        raw,
        name,
        ProtocolKind::Vmess,
        server,
        port,
        config,
        true,
    ))
}

fn parse_trojan(raw: &str) -> AppResult<ProxyNode> {
    let url = Url::parse(raw)?;
    let password = percent_decode_simple(url.username());
    let server = url
        .host_str()
        .ok_or_else(|| AppError::Parse("Trojan missing host".into()))?
        .trim_matches(|c| c == '[' || c == ']')
        .to_string();
    let port = url.port().unwrap_or(443);
    let q = query_map(&url);
    let security = q
        .get("security")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "tls".to_string());
    let network = q
        .get("type")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_else(|| "tcp".to_string());
    let insecure = q
        .get("allowinsecure")
        .or_else(|| q.get("insecure"))
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let name = fragment_name(&url, &format!("trojan-{}:{}", server, port));

    let config = ProtocolConfig::Trojan {
        password,
        security,
        sni: q.get("sni").or_else(|| q.get("peer")).cloned(),
        fp: q.get("fp").filter(|s| !s.is_empty()).cloned(),
        pbk: q.get("pbk").filter(|s| !s.is_empty()).cloned(),
        sid: q.get("sid").filter(|s| !s.is_empty()).cloned(),
        network,
        host: q.get("host").filter(|s| !s.is_empty()).cloned(),
        path: q.get("path").filter(|s| !s.is_empty()).cloned(),
        service_name: q.get("servicename").filter(|s| !s.is_empty()).cloned(),
        insecure,
        alpn: parse_alpn(q.get("alpn")),
    };

    Ok(finalize_node(
        raw,
        name,
        ProtocolKind::Trojan,
        server,
        port,
        config,
        false,
    ))
}

fn parse_hysteria2(raw: &str) -> AppResult<ProxyNode> {
    let normalized = if raw.to_ascii_lowercase().starts_with("hy2://") {
        format!("hysteria2://{}", &raw[6..])
    } else {
        raw.to_string()
    };
    let url = Url::parse(&normalized)?;
    let password = if let Some(pw) = url.password() {
        format!("{}:{}", url.username(), pw)
    } else {
        percent_decode_simple(url.username())
    };
    let server = url
        .host_str()
        .ok_or_else(|| AppError::Parse("Hysteria2 missing host".into()))?
        .trim_matches(|c| c == '[' || c == ']')
        .to_string();
    let port = url.port().unwrap_or(443);
    let q = query_map(&url);
    let insecure = q
        .get("insecure")
        .or_else(|| q.get("allowinsecure"))
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let name = fragment_name(&url, &format!("hy2-{}:{}", server, port));

    let config = ProtocolConfig::Hysteria2 {
        password,
        sni: q.get("sni").filter(|s| !s.is_empty()).cloned(),
        obfs: q
            .get("obfs")
            .filter(|s| !s.is_empty() && s.as_str() != "none")
            .cloned(),
        obfs_password: q
            .get("obfs-password")
            .or_else(|| q.get("obfs_password"))
            .filter(|s| !s.is_empty())
            .cloned(),
        insecure,
        up_mbps: q.get("upmbps").and_then(|s| s.parse().ok()),
        down_mbps: q.get("downmbps").and_then(|s| s.parse().ok()),
        disable_chrome_parrot: false,
    };

    Ok(finalize_node(
        raw,
        name,
        ProtocolKind::Hysteria2,
        server,
        port,
        config,
        true,
    ))
}

fn parse_wireguard(raw: &str) -> AppResult<ProxyNode> {
    let normalized = if raw.to_ascii_lowercase().starts_with("wg://") {
        format!("wireguard://{}", &raw[5..])
    } else {
        raw.to_string()
    };
    let url = Url::parse(&normalized)?;
    let private_key = percent_decode_simple(url.username());
    let server = url
        .host_str()
        .ok_or_else(|| AppError::Parse("WireGuard missing host".into()))?
        .trim_matches(|c| c == '[' || c == ']')
        .to_string();
    let port = url.port().unwrap_or(2408);
    let q = query_map(&url);
    let public_key = q
        .get("publickey")
        .or_else(|| q.get("public_key"))
        .cloned()
        .ok_or_else(|| AppError::Parse("WireGuard missing publickey".into()))?;
    let address: Vec<String> = q
        .get("address")
        .map(|s| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
        .filter(|v: &Vec<String>| !v.is_empty())
        .unwrap_or_else(|| vec!["172.16.0.2/32".to_string()]);
    let reserved: Vec<u8> = q
        .get("reserved")
        .map(|s| s.split(',').filter_map(|x| x.trim().parse::<u8>().ok()).collect())
        .unwrap_or_default();
    let mtu = q.get("mtu").and_then(|s| s.parse().ok()).unwrap_or(1280);
    let name = fragment_name(&url, &format!("wg-{}:{}", server, port));

    let config = ProtocolConfig::WireGuard {
        private_key,
        public_key,
        preshared_key: q.get("presharedkey").or_else(|| q.get("psk")).cloned(),
        address,
        reserved,
        mtu,
    };

    Ok(finalize_node(
        raw,
        name,
        ProtocolKind::WireGuard,
        server,
        port,
        config,
        true,
    ))
}

fn parse_shadowsocks(raw: &str) -> AppResult<ProxyNode> {
    let without_scheme = &raw[5..];
    let (body, fragment) = match without_scheme.split_once('#') {
        Some((b, f)) => (b, Some(percent_decode_simple(f))),
        None => (without_scheme, None),
    };
    let body_no_query = body.split('?').next().unwrap_or(body);

    let (method, password, host_port) = if let Some((userinfo, hp)) = body_no_query.split_once('@') {
        let decoded = decode_base64_flexible(userinfo)
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_else(|| percent_decode_simple(userinfo));
        let (m, p) = decoded
            .split_once(':')
            .ok_or_else(|| AppError::Parse("Shadowsocks invalid credentials".into()))?;
        (m.to_string(), p.to_string(), hp.to_string())
    } else {
        let decoded = decode_base64_flexible(body_no_query)
            .and_then(|b| String::from_utf8(b).ok())
            .ok_or_else(|| AppError::Parse("Shadowsocks invalid base64".into()))?;
        let (creds, hp) = decoded
            .split_once('@')
            .ok_or_else(|| AppError::Parse("Shadowsocks missing @".into()))?;
        let (m, p) = creds
            .split_once(':')
            .ok_or_else(|| AppError::Parse("Shadowsocks invalid method:password".into()))?;
        (m.to_string(), p.to_string(), hp.to_string())
    };

    let parsed_hp = Url::parse(&format!("http://{}", host_port))?;
    let server = parsed_hp
        .host_str()
        .ok_or_else(|| AppError::Parse("Shadowsocks missing host".into()))?
        .trim_matches(|c| c == '[' || c == ']')
        .to_string();
    let port = parsed_hp.port().unwrap_or(8388);
    let name = fragment.unwrap_or_else(|| format!("ss-{}:{}", server, port));

    let config = ProtocolConfig::Shadowsocks { method, password };
    Ok(finalize_node(
        raw,
        name,
        ProtocolKind::Shadowsocks,
        server,
        port,
        config,
        true,
    ))
}

pub fn canonical_fingerprint(node: &ProxyNode) -> String {
    let detail = match &node.config {
        ProtocolConfig::Vless {
            uuid,
            security,
            sni,
            network,
            path,
            service_name,
            pbk,
            ..
        } => format!(
            "vless|{}|{}|{}|{}|{}|{}|{}",
            uuid,
            security,
            sni.as_deref().unwrap_or(""),
            network,
            path.as_deref().unwrap_or(""),
            service_name.as_deref().unwrap_or(""),
            pbk.as_deref().unwrap_or(""),
        ),
        ProtocolConfig::Vmess {
            uuid,
            security,
            sni,
            network,
            path,
            ..
        } => format!(
            "vmess|{}|{}|{}|{}|{}",
            uuid,
            security,
            sni.as_deref().unwrap_or(""),
            network,
            path.as_deref().unwrap_or(""),
        ),
        ProtocolConfig::Trojan {
            password,
            security,
            sni,
            network,
            path,
            service_name,
            ..
        } => format!(
            "trojan|{}|{}|{}|{}|{}|{}",
            password,
            security,
            sni.as_deref().unwrap_or(""),
            network,
            path.as_deref().unwrap_or(""),
            service_name.as_deref().unwrap_or(""),
        ),
        ProtocolConfig::Hysteria2 {
            password,
            sni,
            obfs,
            ..
        } => format!(
            "hy2|{}|{}|{}",
            password,
            sni.as_deref().unwrap_or(""),
            obfs.as_deref().unwrap_or(""),
        ),
        ProtocolConfig::WireGuard {
            private_key,
            public_key,
            ..
        } => format!("wg|{}|{}", private_key, public_key),
        ProtocolConfig::Shadowsocks { method, password } => format!("ss|{}|{}", method, password),
    };

    let raw = format!(
        "{}|{}|{}|{}",
        node.protocol.as_str(),
        node.server.to_ascii_lowercase(),
        node.port,
        detail
    );
    hex::encode(Sha256::digest(raw.as_bytes()))
}

pub fn deduplicate_nodes(nodes: Vec<ProxyNode>) -> Vec<ProxyNode> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(nodes.len());
    for node in nodes {
        if seen.insert(node.fingerprint.clone()) {
            out.push(node);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vless_reality() {
        let uri = "vless://11111111-2222-3333-4444-555555555555@example.com:443?encryption=none&security=reality&sni=www.microsoft.com&fp=chrome&pbk=PUBKEY123&sid=a1b2&type=tcp&flow=xtls-rprx-vision#Test-Reality";
        let node = parse_uri(uri).unwrap();
        assert_eq!(node.protocol, ProtocolKind::Vless);
        assert_eq!(node.server, "example.com");
        assert_eq!(node.port, 443);
        assert_eq!(node.name, "Test-Reality");
        match node.config {
            ProtocolConfig::Vless { security, pbk, sid, flow, .. } => {
                assert_eq!(security, "reality");
                assert_eq!(pbk.as_deref(), Some("PUBKEY123"));
                assert_eq!(sid.as_deref(), Some("a1b2"));
                assert_eq!(flow.as_deref(), Some("xtls-rprx-vision"));
            }
            _ => panic!("expected vless"),
        }
    }

    #[test]
    fn parses_vmess_base64() {
        let json = r#"{"v":"2","ps":"VMess-NL","add":"nl.example.org","port":"443","id":"aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee","aid":"0","net":"ws","host":"nl.example.org","path":"/ws","tls":"tls"}"#;
        let uri = format!("vmess://{}", STANDARD.encode(json));
        let node = parse_uri(&uri).unwrap();
        assert_eq!(node.protocol, ProtocolKind::Vmess);
        assert_eq!(node.name, "VMess-NL");
        assert_eq!(node.server, "nl.example.org");
        assert_eq!(node.port, 443);
    }

    #[test]
    fn parses_trojan_hy2_wg_ss() {
        let tr = parse_uri("trojan://secretpass@tr.example.com:8443?sni=tr.example.com&type=grpc&serviceName=grpc1#TR").unwrap();
        assert_eq!(tr.protocol, ProtocolKind::Trojan);

        let hy = parse_uri("hy2://mypw@hy.example.com:443?sni=hy.example.com&obfs=salamander&obfs-password=obfpw&insecure=1#HY2").unwrap();
        assert_eq!(hy.protocol, ProtocolKind::Hysteria2);

        let wg = parse_uri("wireguard://PRIVKEY=@162.159.192.1:2408?publickey=bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=&address=172.16.0.2/32&reserved=1,2,3&mtu=1280#WARP").unwrap();
        assert_eq!(wg.protocol, ProtocolKind::WireGuard);
        match wg.config {
            ProtocolConfig::WireGuard { public_key, .. } => {
                assert_eq!(public_key, "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=");
            }
            _ => panic!("expected wireguard"),
        }

        let creds = STANDARD_NO_PAD.encode("aes-256-gcm:pw123");
        let ss = parse_uri(&format!("ss://{}@ss.example.com:8388#SS", creds)).unwrap();
        assert_eq!(ss.protocol, ProtocolKind::Shadowsocks);
    }

    #[test]
    fn deduplicates_base64_subscription_payload() {
        let line = "vless://11111111-2222-3333-4444-555555555555@dup.example.com:443?security=tls&sni=dup.example.com&type=ws&path=/a#One";
        let line_dup = "vless://11111111-2222-3333-4444-555555555555@DUP.example.com:443?security=tls&sni=dup.example.com&type=ws&path=/a#Two";
        let payload = STANDARD.encode(format!("{}\n{}\n", line, line_dup));
        let nodes = parse_subscription_payload(&payload);
        assert_eq!(nodes.len(), 1);
    }
}
