CREATE TABLE IF NOT EXISTS sources (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    url             TEXT,
    enabled         INTEGER NOT NULL DEFAULT 1,
    refresh_min     INTEGER NOT NULL DEFAULT 60,
    fetch_via_proxy INTEGER NOT NULL DEFAULT 0,
    last_fetched    TEXT,
    last_error      TEXT,
    created_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS nodes (
    id              TEXT PRIMARY KEY,
    source_id       TEXT REFERENCES sources(id) ON DELETE SET NULL,
    fingerprint     TEXT NOT NULL UNIQUE,
    name            TEXT NOT NULL,
    protocol        TEXT NOT NULL,
    server          TEXT NOT NULL,
    port            INTEGER NOT NULL,
    raw_uri         TEXT NOT NULL,
    config_json     TEXT NOT NULL,
    udp_capable     INTEGER NOT NULL DEFAULT 0,
    is_detour       INTEGER NOT NULL DEFAULT 0,
    detour_entry_id TEXT,
    updated_at      TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_nodes_source ON nodes(source_id);
CREATE INDEX IF NOT EXISTS idx_nodes_protocol ON nodes(protocol);

CREATE TABLE IF NOT EXISTS probe_results (
    id              TEXT PRIMARY KEY,
    node_id         TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    profile         TEXT NOT NULL,
    score           REAL NOT NULL,
    eligible        INTEGER NOT NULL,
    status_reason   TEXT,
    rtt_ms          REAL,
    jitter_ms       REAL,
    speed_kbps      REAL,
    egress_ip       TEXT,
    country         TEXT,
    asn             TEXT,
    google_clean    INTEGER NOT NULL DEFAULT 0,
    gemini_ok       INTEGER NOT NULL DEFAULT 0,
    youtube_ok      INTEGER NOT NULL DEFAULT 0,
    telegram_ok     INTEGER NOT NULL DEFAULT 0,
    github_ok       INTEGER NOT NULL DEFAULT 0,
    custom_checks   TEXT NOT NULL DEFAULT '[]',
    probed_at       TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_probe_results_node ON probe_results(node_id, probed_at DESC);
CREATE INDEX IF NOT EXISTS idx_probe_results_score ON probe_results(profile, score DESC);

CREATE TABLE IF NOT EXISTS warm_pool (
    tag             TEXT PRIMARY KEY,
    node_id         TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    profile         TEXT NOT NULL,
    rank            INTEGER NOT NULL,
    score           REAL NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS routing_rules (
    id              TEXT PRIMARY KEY,
    rule_type       TEXT NOT NULL, -- 'direct' | 'proxy'
    match_kind      TEXT NOT NULL, -- 'domain_suffix' | 'domain_keyword' | 'ip_cidr'
    value           TEXT NOT NULL,
    enabled         INTEGER NOT NULL DEFAULT 1,
    created_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS windscribe_results (
    id              TEXT PRIMARY KEY,
    location        TEXT NOT NULL,
    protocol        TEXT NOT NULL,
    port            INTEGER NOT NULL,
    amneziawg       TEXT,
    profile         TEXT NOT NULL,
    score           REAL NOT NULL,
    rtt_ms          REAL,
    jitter_ms       REAL,
    speed_kbps      REAL,
    egress_ip       TEXT,
    country         TEXT,
    google_clean    INTEGER NOT NULL DEFAULT 0,
    gemini_ok       INTEGER NOT NULL DEFAULT 0,
    youtube_ok      INTEGER NOT NULL DEFAULT 0,
    telegram_ok     INTEGER NOT NULL DEFAULT 0,
    github_ok       INTEGER NOT NULL DEFAULT 0,
    scanned_at      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS settings (
    key             TEXT PRIMARY KEY,
    value_json      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
