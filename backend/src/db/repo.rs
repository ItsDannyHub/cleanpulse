use crate::config::AppSettings;
use crate::db::Database;
use crate::engines::windscribe::WindscribeScanResult;
use crate::error::AppResult;
use crate::harvester::parser::{ProtocolConfig, ProtocolKind, ProxyNode};
use crate::prober::pipeline::ProbeReport;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRecord {
    pub id: String,
    pub name: String,
    pub url: Option<String>,
    pub enabled: bool,
    pub refresh_min: u32,
    pub fetch_via_proxy: bool,
    pub last_fetched: Option<String>,
    pub last_error: Option<String>,
    pub created_at: String,
    #[serde(default)]
    pub node_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeUpsertStats {
    pub added: usize,
    pub updated: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarmPoolEntry {
    pub tag: String,
    pub node_id: String,
    pub name: String,
    pub protocol: String,
    pub profile: String,
    pub rank: usize,
    pub score: f64,
    pub rtt_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub speed_kbps: Option<f64>,
    pub egress_ip: Option<String>,
    pub country: Option<String>,
    pub google_clean: bool,
    pub gemini_ok: bool,
    pub youtube_ok: bool,
    pub telegram_ok: bool,
    pub github_ok: bool,
    pub is_detour: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutingRuleRecord {
    pub id: String,
    pub rule_type: String,  // "direct" | "proxy"
    pub match_kind: String, // "domain_suffix" | "domain_keyword" | "ip_cidr"
    pub value: String,
    pub enabled: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindscribeResultRecord {
    pub id: String,
    pub location: String,
    pub protocol: String,
    pub port: u16,
    pub amneziawg: Option<String>,
    pub profile: String,
    pub score: f64,
    pub rtt_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub speed_kbps: Option<f64>,
    pub egress_ip: Option<String>,
    pub country: Option<String>,
    pub google_clean: bool,
    pub gemini_ok: bool,
    pub youtube_ok: bool,
    pub telegram_ok: bool,
    pub github_ok: bool,
    pub scanned_at: String,
}

fn parse_protocol_kind(s: &str) -> ProtocolKind {
    match s.to_ascii_lowercase().as_str() {
        "vless" => ProtocolKind::Vless,
        "vmess" => ProtocolKind::Vmess,
        "trojan" => ProtocolKind::Trojan,
        "hysteria2" => ProtocolKind::Hysteria2,
        "wireguard" => ProtocolKind::WireGuard,
        _ => ProtocolKind::Shadowsocks,
    }
}

impl Database {
    pub fn insert_source(
        &self,
        name: &str,
        url: Option<&str>,
        refresh_min: u32,
        fetch_via_proxy: bool,
    ) -> AppResult<SourceRecord> {
        let rec = SourceRecord {
            id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            url: url.map(|s| s.to_string()),
            enabled: true,
            refresh_min,
            fetch_via_proxy,
            last_fetched: None,
            last_error: None,
            created_at: Utc::now().to_rfc3339(),
            node_count: 0,
        };
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO sources (id, name, url, enabled, refresh_min, fetch_via_proxy, last_fetched, last_error, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    rec.id,
                    rec.name,
                    rec.url,
                    rec.enabled as i32,
                    rec.refresh_min,
                    rec.fetch_via_proxy as i32,
                    rec.last_fetched,
                    rec.last_error,
                    rec.created_at,
                ],
            )?;
            Ok(())
        })?;
        Ok(rec)
    }

    pub fn list_sources(&self) -> AppResult<Vec<SourceRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT s.id, s.name, s.url, s.enabled, s.refresh_min, s.fetch_via_proxy,
                        s.last_fetched, s.last_error, s.created_at,
                        (SELECT COUNT(*) FROM nodes n WHERE n.source_id = s.id)
                 FROM sources s ORDER BY s.created_at DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(SourceRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    url: row.get(2)?,
                    enabled: row.get::<_, i32>(3)? != 0,
                    refresh_min: row.get(4)?,
                    fetch_via_proxy: row.get::<_, i32>(5)? != 0,
                    last_fetched: row.get(6)?,
                    last_error: row.get(7)?,
                    created_at: row.get(8)?,
                    node_count: row.get::<_, i64>(9)? as usize,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn get_source(&self, id: &str) -> AppResult<Option<SourceRecord>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT s.id, s.name, s.url, s.enabled, s.refresh_min, s.fetch_via_proxy,
                        s.last_fetched, s.last_error, s.created_at,
                        (SELECT COUNT(*) FROM nodes n WHERE n.source_id = s.id)
                 FROM sources s WHERE s.id = ?1",
                params![id],
                |row| {
                    Ok(SourceRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        url: row.get(2)?,
                        enabled: row.get::<_, i32>(3)? != 0,
                        refresh_min: row.get(4)?,
                        fetch_via_proxy: row.get::<_, i32>(5)? != 0,
                        last_fetched: row.get(6)?,
                        last_error: row.get(7)?,
                        created_at: row.get(8)?,
                        node_count: row.get::<_, i64>(9)? as usize,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
        })
    }

    pub fn update_source(
        &self,
        id: &str,
        name: Option<&str>,
        enabled: Option<bool>,
        refresh_min: Option<u32>,
        fetch_via_proxy: Option<bool>,
    ) -> AppResult<bool> {
        let Some(mut src) = self.get_source(id)? else {
            return Ok(false);
        };
        if let Some(n) = name {
            src.name = n.to_string();
        }
        if let Some(e) = enabled {
            src.enabled = e;
        }
        if let Some(r) = refresh_min {
            src.refresh_min = r;
        }
        if let Some(p) = fetch_via_proxy {
            src.fetch_via_proxy = p;
        }
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE sources SET name = ?1, enabled = ?2, refresh_min = ?3, fetch_via_proxy = ?4 WHERE id = ?5",
                params![src.name, src.enabled as i32, src.refresh_min, src.fetch_via_proxy as i32, id],
            )?;
            Ok(true)
        })
    }

    pub fn mark_source_fetch(&self, id: &str, error: Option<&str>) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE sources SET last_fetched = ?1, last_error = ?2 WHERE id = ?3",
                params![now, error, id],
            )?;
            Ok(())
        })
    }

    pub fn delete_source(&self, id: &str) -> AppResult<usize> {
        self.with_conn(|conn| {
            let deleted_nodes = conn.execute("DELETE FROM nodes WHERE source_id = ?1", params![id])?;
            conn.execute("DELETE FROM sources WHERE id = ?1", params![id])?;
            Ok(deleted_nodes)
        })
    }

    pub fn upsert_nodes(
        &self,
        source_id: Option<&str>,
        nodes: &[ProxyNode],
    ) -> AppResult<NodeUpsertStats> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            let mut added = 0usize;
            let mut updated = 0usize;

            for node in nodes {
                let existing_id: Option<String> = tx
                    .query_row(
                        "SELECT id FROM nodes WHERE fingerprint = ?1",
                        params![node.fingerprint],
                        |r| r.get(0),
                    )
                    .optional()?;

                let cfg_json = serde_json::to_string(&node.config)?;

                if let Some(id) = existing_id {
                    tx.execute(
                        "UPDATE nodes SET name = ?1, raw_uri = ?2, config_json = ?3, udp_capable = ?4, updated_at = ?5
                         WHERE id = ?6",
                        params![
                            node.name,
                            node.raw_uri,
                            cfg_json,
                            node.udp_capable as i32,
                            now,
                            id,
                        ],
                    )?;
                    updated += 1;
                } else {
                    tx.execute(
                        "INSERT INTO nodes (id, source_id, fingerprint, name, protocol, server, port, raw_uri, config_json, udp_capable, is_detour, detour_entry_id, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
                        params![
                            node.id,
                            source_id,
                            node.fingerprint,
                            node.name,
                            node.protocol.as_str(),
                            node.server,
                            node.port,
                            node.raw_uri,
                            cfg_json,
                            node.udp_capable as i32,
                            node.is_detour as i32,
                            node.detour_entry_id,
                            now,
                        ],
                    )?;
                    added += 1;
                }
            }

            tx.commit()?;
            Ok(NodeUpsertStats { added, updated })
        })
    }

    pub fn list_nodes(&self, source_id: Option<&str>, limit: usize) -> AppResult<Vec<ProxyNode>> {
        self.with_conn(|conn| {
            let mut out = Vec::new();
            let lim = limit.clamp(1, 500) as i64;
            let sql = if source_id.is_some() {
                "SELECT id, fingerprint, name, protocol, server, port, raw_uri, config_json, udp_capable, is_detour, detour_entry_id
                 FROM nodes WHERE source_id = ?1 ORDER BY updated_at DESC LIMIT ?2"
            } else {
                "SELECT id, fingerprint, name, protocol, server, port, raw_uri, config_json, udp_capable, is_detour, detour_entry_id
                 FROM nodes ORDER BY updated_at DESC LIMIT ?1"
            };
            let mut stmt = conn.prepare(sql)?;
            let mapper = |row: &rusqlite::Row<'_>| {
                let cfg_str: String = row.get(7)?;
                let config: ProtocolConfig = serde_json::from_str(&cfg_str).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(7, rusqlite::types::Type::Text, Box::new(e))
                })?;
                Ok(ProxyNode {
                    id: row.get(0)?,
                    fingerprint: row.get(1)?,
                    name: row.get(2)?,
                    protocol: parse_protocol_kind(&row.get::<_, String>(3)?),
                    server: row.get(4)?,
                    port: row.get(5)?,
                    raw_uri: row.get(6)?,
                    config,
                    udp_capable: row.get::<_, i32>(8)? != 0,
                    is_detour: row.get::<_, i32>(9)? != 0,
                    detour_entry_id: row.get(10)?,
                })
            };
            if let Some(sid) = source_id {
                let rows = stmt.query_map(params![sid, lim], mapper)?;
                for r in rows {
                    out.push(r?);
                }
            } else {
                let rows = stmt.query_map(params![lim], mapper)?;
                for r in rows {
                    out.push(r?);
                }
            }
            Ok(out)
        })
    }

    pub fn count_nodes(&self) -> AppResult<usize> {
        self.with_conn(|conn| {
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM nodes", [], |r| r.get(0))?;
            Ok(count as usize)
        })
    }

    pub fn save_probe_result(&self, report: &ProbeReport) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        let custom_json = serde_json::to_string(&report.custom_checks)?;
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO probe_results (
                    id, node_id, profile, score, eligible, status_reason,
                    rtt_ms, jitter_ms, speed_kbps, egress_ip, country, asn,
                    google_clean, gemini_ok, youtube_ok, telegram_ok, github_ok,
                    custom_checks, probed_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
                params![
                    Uuid::new_v4().to_string(),
                    report.node_id,
                    report.profile.to_string(),
                    report.score,
                    report.eligible as i32,
                    report.status_reason,
                    report.rtt_ms,
                    report.jitter_ms,
                    report.speed_kbps,
                    report.egress_ip,
                    report.country,
                    report.asn,
                    report.google_clean as i32,
                    report.gemini_ok as i32,
                    report.youtube_ok as i32,
                    report.telegram_ok as i32,
                    report.github_ok as i32,
                    custom_json,
                    now,
                ],
            )?;
            Ok(())
        })
    }

    pub fn replace_warm_pool(&self, profile: &str, top: &[ProbeReport]) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute("DELETE FROM warm_pool", [])?;
            for (idx, r) in top.iter().enumerate() {
                let tag = format!("pool-{}", idx + 1);
                tx.execute(
                    "INSERT INTO warm_pool (tag, node_id, profile, rank, score, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![tag, r.node_id, profile, (idx + 1) as i32, r.score, now],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn get_warm_pool(&self) -> AppResult<Vec<WarmPoolEntry>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT wp.tag, wp.node_id, n.name, n.protocol, wp.profile, wp.rank, wp.score,
                        pr.rtt_ms, pr.jitter_ms, pr.speed_kbps, pr.egress_ip, pr.country,
                        COALESCE(pr.google_clean, 0), COALESCE(pr.gemini_ok, 0),
                        COALESCE(pr.youtube_ok, 0), COALESCE(pr.telegram_ok, 0), COALESCE(pr.github_ok, 0),
                        n.is_detour
                 FROM warm_pool wp
                 JOIN nodes n ON n.id = wp.node_id
                 LEFT JOIN probe_results pr ON pr.id = (
                     SELECT id FROM probe_results WHERE node_id = wp.node_id ORDER BY probed_at DESC LIMIT 1
                 )
                 ORDER BY wp.rank ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(WarmPoolEntry {
                    tag: row.get(0)?,
                    node_id: row.get(1)?,
                    name: row.get(2)?,
                    protocol: row.get(3)?,
                    profile: row.get(4)?,
                    rank: row.get::<_, i32>(5)? as usize,
                    score: row.get(6)?,
                    rtt_ms: row.get(7)?,
                    jitter_ms: row.get(8)?,
                    speed_kbps: row.get(9)?,
                    egress_ip: row.get(10)?,
                    country: row.get(11)?,
                    google_clean: row.get::<_, i32>(12)? != 0,
                    gemini_ok: row.get::<_, i32>(13)? != 0,
                    youtube_ok: row.get::<_, i32>(14)? != 0,
                    telegram_ok: row.get::<_, i32>(15)? != 0,
                    github_ok: row.get::<_, i32>(16)? != 0,
                    is_detour: row.get::<_, i32>(17)? != 0,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn get_warm_pool_nodes(&self) -> AppResult<Vec<(String, ProxyNode)>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT wp.tag, n.id, n.fingerprint, n.name, n.protocol, n.server, n.port, n.raw_uri, n.config_json, n.udp_capable, n.is_detour, n.detour_entry_id
                 FROM warm_pool wp
                 JOIN nodes n ON n.id = wp.node_id
                 ORDER BY wp.rank ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                let cfg_str: String = row.get(8)?;
                let config: ProtocolConfig = serde_json::from_str(&cfg_str).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, Box::new(e))
                })?;
                Ok((
                    row.get::<_, String>(0)?,
                    ProxyNode {
                        id: row.get(1)?,
                        fingerprint: row.get(2)?,
                        name: row.get(3)?,
                        protocol: parse_protocol_kind(&row.get::<_, String>(4)?),
                        server: row.get(5)?,
                        port: row.get(6)?,
                        raw_uri: row.get(7)?,
                        config,
                        udp_capable: row.get::<_, i32>(9)? != 0,
                        is_detour: row.get::<_, i32>(10)? != 0,
                        detour_entry_id: row.get(11)?,
                    },
                ))
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn replace_routing_rules(&self, direct: &[String], proxy: &[String]) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute("DELETE FROM routing_rules", [])?;
            for d in direct {
                let v = d.trim();
                if v.is_empty() {
                    continue;
                }
                tx.execute(
                    "INSERT INTO routing_rules (id, rule_type, match_kind, value, enabled, created_at)
                     VALUES (?1, 'direct', 'domain_suffix', ?2, 1, ?3)",
                    params![Uuid::new_v4().to_string(), v, now],
                )?;
            }
            for p in proxy {
                let v = p.trim();
                if v.is_empty() {
                    continue;
                }
                tx.execute(
                    "INSERT INTO routing_rules (id, rule_type, match_kind, value, enabled, created_at)
                     VALUES (?1, 'proxy', 'domain_suffix', ?2, 1, ?3)",
                    params![Uuid::new_v4().to_string(), v, now],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_routing_rules(&self) -> AppResult<Vec<RoutingRuleRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, rule_type, match_kind, value, enabled, created_at FROM routing_rules ORDER BY created_at ASC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(RoutingRuleRecord {
                    id: row.get(0)?,
                    rule_type: row.get(1)?,
                    match_kind: row.get(2)?,
                    value: row.get(3)?,
                    enabled: row.get::<_, i32>(4)? != 0,
                    created_at: row.get(5)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn save_windscribe_results(&self, results: &[WindscribeScanResult]) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute("DELETE FROM windscribe_results", [])?;
            for item in results {
                let r = &item.report;
                tx.execute(
                    "INSERT INTO windscribe_results (
                        id, location, protocol, port, amneziawg, profile, score,
                        rtt_ms, jitter_ms, speed_kbps, egress_ip, country,
                        google_clean, gemini_ok, youtube_ok, telegram_ok, github_ok, scanned_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
                    params![
                        Uuid::new_v4().to_string(),
                        item.location,
                        item.protocol,
                        item.port,
                        item.amneziawg,
                        r.profile.to_string(),
                        r.score,
                        r.rtt_ms,
                        r.jitter_ms,
                        r.speed_kbps,
                        r.egress_ip,
                        r.country,
                        r.google_clean as i32,
                        r.gemini_ok as i32,
                        r.youtube_ok as i32,
                        r.telegram_ok as i32,
                        r.github_ok as i32,
                        now,
                    ],
                )?;
            }
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_windscribe_results(&self) -> AppResult<Vec<WindscribeResultRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, location, protocol, port, amneziawg, profile, score,
                        rtt_ms, jitter_ms, speed_kbps, egress_ip, country,
                        google_clean, gemini_ok, youtube_ok, telegram_ok, github_ok, scanned_at
                 FROM windscribe_results ORDER BY score DESC",
            )?;
            let rows = stmt.query_map([], |row| {
                Ok(WindscribeResultRecord {
                    id: row.get(0)?,
                    location: row.get(1)?,
                    protocol: row.get(2)?,
                    port: row.get(3)?,
                    amneziawg: row.get(4)?,
                    profile: row.get(5)?,
                    score: row.get(6)?,
                    rtt_ms: row.get(7)?,
                    jitter_ms: row.get(8)?,
                    speed_kbps: row.get(9)?,
                    egress_ip: row.get(10)?,
                    country: row.get(11)?,
                    google_clean: row.get::<_, i32>(12)? != 0,
                    gemini_ok: row.get::<_, i32>(13)? != 0,
                    youtube_ok: row.get::<_, i32>(14)? != 0,
                    telegram_ok: row.get::<_, i32>(15)? != 0,
                    github_ok: row.get::<_, i32>(16)? != 0,
                    scanned_at: row.get(17)?,
                })
            })?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let val = serde_json::to_string(settings)?;
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value_json, updated_at) VALUES ('app', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
                params![val, now],
            )?;
            Ok(())
        })
    }

    pub fn load_settings(&self) -> AppResult<AppSettings> {
        self.with_conn(|conn| {
            let val: Option<String> = conn
                .query_row(
                    "SELECT value_json FROM settings WHERE key = 'app'",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            match val {
                Some(s) => Ok(serde_json::from_str(&s)?),
                None => Ok(AppSettings::default()),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harvester::parser::parse_uri;

    #[test]
    fn sqlite_bundled_crud_and_dedup() {
        let db = Database::open_in_memory().unwrap();
        let src = db.insert_source("FreeList", Some("https://example.com/sub"), 60, false).unwrap();
        assert_eq!(db.list_sources().unwrap().len(), 1);

        let n1 = parse_uri("vless://11111111-2222-3333-4444-555555555555@db.example.com:443?security=tls&sni=db.example.com#A").unwrap();
        let n2 = parse_uri("vless://11111111-2222-3333-4444-555555555555@DB.example.com:443?security=tls&sni=db.example.com#B").unwrap();

        let s1 = db.upsert_nodes(Some(&src.id), &[n1]).unwrap();
        assert_eq!(s1.added, 1);
        let s2 = db.upsert_nodes(Some(&src.id), &[n2]).unwrap();
        assert_eq!(s2.added, 0);
        assert_eq!(s2.updated, 1);
        assert_eq!(db.count_nodes().unwrap(), 1);

        db.replace_routing_rules(&["shaparak.ir".into()], &["gemini.google.com".into()]).unwrap();
        assert_eq!(db.list_routing_rules().unwrap().len(), 2);

        let mut cfg = AppSettings::default();
        assert!(cfg.blocked_countries.contains(&"IR".to_string()));
        cfg.batch_size = 16;
        db.save_settings(&cfg).unwrap();
        assert_eq!(db.load_settings().unwrap().batch_size, 16);

        let deleted = db.delete_source(&src.id).unwrap();
        assert_eq!(deleted, 1);
        assert_eq!(db.count_nodes().unwrap(), 0);
    }
}
