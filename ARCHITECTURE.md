# CleanPulse — System & Network Architecture

> **Status:** Approved — Executing Phase 1 (Architecture updated with pinned versions, `v1.14.4` schema, `amneziawg`, `warp-plus v1.2.6`, dual `.srs` mirrors, and Windows polish)  
> **Target Platforms:** Arch Linux & Windows 10/11 (64-bit)  
> **Core Principle:** 100% free, zero-downtime, self-healing proxy/VPN orchestrator and Clean-IP verification engine

---

## 1. Environment Inspection Summary (Step 0)

Inspected host: **Microsoft Windows 11 Pro (`NT 10.0.28000.0`, 64-bit)** on workspace `<repo_root>`.

| Tool / Component | Status | Version | Detected Path / Resolution |
| :--- | :--- | :--- | :--- |
| `rustc` | **Installed** | `1.100.1` (`20ddd0171 2026-11-25`) | `%USERPROFILE%\.cargo\bin\rustc.exe` |
| `cargo` | **Installed** | `1.100.1` (`3acc79c0c 2026-11-05`) | `%USERPROFILE%\.cargo\bin\cargo.exe` |
| `node` | **Installed** | `v24.22.0` | `C:\Program Files\nodejs\node.exe` |
| `npm` | **Installed** | `12.2.1` | `C:\Program Files\nodejs\npm.ps1` *(use `npm.cmd` in PowerShell; see note below)* |
| `git` | **Installed** | System PATH | `C:\Program Files\Git\cmd\git.exe` |
| `windscribe-cli` | **Installed (off PATH)** | `2.25.8` | `C:\Program Files\Windscribe\windscribe-cli.exe` |
| `pnpm` / `bun` | Missing | — | Not required (`npm` is used for the Vue 3 workspace) |
| `sing-box` | **Missing** | **Pinned: `v1.14.4`** | Auto-bootstrapped from `SagerNet/sing-box` `v1.14.4` into `<data_dir>/bin/` or resolved from `PATH` |
| `warp-plus` | **Missing** | **Pinned: `v1.2.6`** | Auto-bootstrapped from `bepass-org/warp-plus` `v1.2.6` into `<data_dir>/bin/` or resolved from `PATH` |

### Environment Notes & Cross-Platform Discovery Rules

- **PowerShell `npm.ps1` Restriction:** Windows execution policy blocks `npm.ps1`. All Windows PowerShell build/dev scripts and commands will invoke `npm.cmd` explicitly.
- **`windscribe-cli` Auto-Discovery:** Because `windscribe-cli` is not on `PATH` on Windows, the backend binary locator checks `PATH` first, then platform-standard installation paths:
  - **Windows:** `C:\Program Files\Windscribe\windscribe-cli.exe`, `C:\Program Files (x86)\Windscribe\windscribe-cli.exe`
  - **Arch Linux:** `/usr/bin/windscribe-cli`, `/opt/windscribe/windscribe-cli`
- **Confirmed `windscribe-cli` 2.25.8 Interface:**
  - `windscribe-cli status` — prints `Label: value` lines (`Login`, `Connection`, `Protocol`, `IP`, `Firewall`, `Data usage`, `Internet`, `Update`).
  - `windscribe-cli locations` — prints `Region - City - Nickname` and tags `(Pro)`, `(Disabled)`, and `(10 Gbps)`.
  - `windscribe-cli ports <protocol>` — returns valid ports for `wireguard`, `ikev2`, `udp`, `tcp`, `stealth`, `wstunnel`.
  - `windscribe-cli connect [-n] <location> [protocol[:port]]` and `windscribe-cli disconnect`.
  - `windscribe-cli amneziawg` — lists available AmneziaWG anti-censorship presets (when Protocol Tweaks are enabled in the desktop app).
  - `windscribe-cli ip` — rotate / favourite / unfavourite VPN IP.
- **Missing Binary Bootstrapper (`sing-box v1.14.4` & `warp-plus v1.2.6`):**
  - CleanPulse checks `<data_dir>/bin/` first, then `PATH`, then common package paths (`~/.local/bin`, `/usr/bin`, scoop/chocolatey dirs).
  - If missing, the built-in bootstrapper downloads pinned official GitHub Release assets:
    - **`SagerNet/sing-box` `v1.14.4`:** `sing-box-1.14.4-windows-amd64.zip`, `sing-box-1.14.4-linux-amd64.tar.gz`, `sing-box-1.14.4-linux-arm64.tar.gz`
    - **`bepass-org/warp-plus` `v1.2.6`:** `warp-plus_windows-amd64.zip`, `warp-plus_linux-amd64.zip`, `warp-plus_linux-arm64.zip` (plus matching `.dgst` SHA-256 verification)
  - Extracts into `<data_dir>/bin/`, sets `+x` on Linux, and persists version metadata in SQLite.
  - **Manual Drop-In Fallback:** If GitHub is throttled or blocked, CleanPulse prints the exact `<data_dir>/bin/` target path and release URLs so users can drop `sing-box(.exe)` and `warp-plus(.exe)` manually without blocking startup.
- **Windows Polish:**
  - `rusqlite` is compiled with the `bundled` feature so no external `sqlite3.dll` is required.
  - Child process `stderr` and exit codes are captured immediately on dedicated async reader tasks so fast config exits are never masked by `AssignProcessToJobObject` errors.

---

## 2. System Architecture Overview

```mermaid
flowchart TD
    UI["Vue 3 + Tailwind Dashboard (RTL/LTR)\nhttp://127.0.0.1:7777"]
    LAN["Phone / LAN Clients\n0.0.0.0:10808 (optional)"]
    SYS["Desktop Apps / System Proxy / TUN"]

    subgraph BACKEND["CleanPulse Rust Backend (tokio + axum)"]
        API["REST API (/api/v1/*)\n& WebSocket (/api/v1/ws)"]
        HARV["Free Source Harvester\n(Sub Refresh, URI Parser, Dedup)"]
        PROBE["4-Stage Parallel Clean-IP Prober\n& Scoring Engine (AI/Dev & Gaming)"]
        POOL["Warm Pool Manager\n(Top 5 Verified Clean Routes)"]
        WD["Auto-Failover Watchdog\n(30s Active Health Loop)"]
        WSMOD["Windscribe CLI Scanner\n(Sequential Tunnel Module)"]
        RULES["Rule-Set Updater\n(geoip-ir.srs & geosite-ir.srs)"]
        DB["SQLite Store (rusqlite)\nSources, Nodes, Scores, Rules, Settings"]
        PROC["Process Supervisor\n(Job Objects / Unix PGID)"]
    end

    subgraph ENGINES["Managed Routing Engines"]
        SB_ACT["Active sing-box Process\nMixed 10808 + Clash API 9090\n(+ Optional TUN Split-DNS)"]
        SB_PRB["Ephemeral sing-box Probe Batch\nLocal Ports 18000-18031 (Isolated)"]
        WARP["warp-plus Process\n(gool / psiphon / clean scan)\nLocal SOCKS5 10818"]
        WSCLI["windscribe-cli (Optional)\nSystem Tunnel"]
    end

    UI <-->|"HTTP + WebSocket"| API
    API --> HARV
    API --> PROBE
    API --> WSMOD
    API --> RULES
    HARV --> DB
    PROBE --> DB
    PROBE -->|"Spawns per batch"| SB_PRB
    PROBE --> POOL
    POOL -->|"Zero-restart selector switch"| SB_ACT
    WD -->|"Health check every 30s"| SB_ACT
    WD -->|"PUT /proxies/active-select"| SB_ACT
    WD -->|"Trigger background refresh"| PROBE
    SB_ACT <-->|"Optional detour / local socks"| WARP
    SB_PRB -.->|"Optional WARP-chain test"| WARP
    WSMOD -->|"Sequential connect/disconnect"| WSCLI
    WSMOD -->|"Shared 4-stage check"| PROBE
    PROC --> SB_ACT
    PROC --> SB_PRB
    PROC --> WARP
    SYS --> SB_ACT
    LAN --> SB_ACT
```

### Component Responsibilities

| Component | Technology | Responsibility |
| :--- | :--- | :--- |
| **HTTP / WS Server** | `axum` + `tower-http` | Serves compiled Vue 3 SPA from disk on `127.0.0.1:7777` (configurable to `0.0.0.0:7777` for optional phone UI control), exposes `/api/v1/*` REST API and `/api/v1/ws` real-time event stream. |
| **Persistence Layer** | `rusqlite` (`bundled`) | Zero-dependency SQLite database storing subscriptions, parsed node inventory, probe run history, warm pool rankings, Windscribe scan results, custom routing rules, and app settings. |
| **Active Router (`sing-box`)** | Managed child process | Primary proxy engine exposing mixed SOCKS5/HTTP inbound (`10808`), optional TUN interface with clean split-DNS, local Iran `.srs` rule-sets, and `experimental.clash_api` on `127.0.0.1:9090` for instant zero-restart route switching and live byte/connection telemetry. |
| **Ephemeral Prober (`sing-box`)** | Short-lived child batch | Isolated `sing-box` instance per probe batch mapping 1:1 ephemeral local ports (`18000+`) to candidate outbounds so active user traffic on `10808` is never interrupted. |
| **WARP Engine (`warp-plus`)** | Managed child process | Runs free Cloudflare WARP with automatic clean endpoint scanning, `gool` (WARP-in-WARP), and `psiphon` modes with selectable exit countries (`US`, `DE`, `NL`, `UK`) exposed on an internal loopback SOCKS5 port (`10818`). |
| **Windscribe Module** | Optional CLI wrapper | Auto-detects `windscribe-cli`, filters free/enabled locations, sequentially cycles protocol/port pairs under a dedicated tunnel mutex, executes the same 4-stage pipeline, and ranks results `0–100`. |
| **Process Supervisor** | Native OS lifecycle guards | Prevents orphaned child processes using `kill_on_drop(true)` + **Windows Job Objects (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`)** on Windows and dedicated **process groups (`setsid` / `killpg`)** on Arch Linux. |

---

## 3. Exact Folder Structure

```text
c:\vpn\
├── ARCHITECTURE.md
├── backend/
│   ├── Cargo.toml
│   ├── Cargo.lock
│   └── src/
│       ├── main.rs                    # Entry point, CLI flags (--probe-cli, --headless), graceful shutdown
│       ├── config.rs                  # Paths, ports, OS-specific data dir, runtime config structs
│       ├── state.rs                   # Shared AppState (Arc<RwLock<...>>, broadcast tx, mutexes)
│       ├── error.rs                   # Unified AppError -> HTTP status / JSON error envelope
│       ├── db/
│       │   ├── mod.rs                 # SQLite pool init & embedded schema migrations
│       │   ├── schema.sql             # Tables: sources, nodes, probe_results, warm_pool, ws_results, rules, settings
│       │   └── repo.rs                # Typed CRUD queries for all entities
│       ├── api/
│       │   ├── mod.rs                 # Axum router assembly & static SPA fallback
│       │   ├── dto.rs                 # Request / response payloads (serde)
│       │   ├── routes.rs              # /api/v1/* handlers (status, sources, probe, routes, warp, windscribe, routing, lan, logs)
│       │   └── ws.rs                  # /api/v1/ws WebSocket multiplexer (telemetry, logs, progress, failover)
│       ├── engines/
│       │   ├── mod.rs
│       │   ├── bootstrap.rs           # Binary discovery (PATH + OS paths) & GitHub release auto-downloader
│       │   ├── process.rs             # ManagedChild with Windows Job Objects / Unix process groups + log capture
│       │   ├── singbox/
│       │   │   ├── mod.rs             # Active sing-box lifecycle & config reload/restart orchestration
│       │   │   ├── config_gen.rs      # Template builders (mixed, TUN split-DNS, probe batch, WARP detour)
│       │   │   ├── clash_api.rs       # Typed client for 127.0.0.1:9090 (PUT /proxies, traffic WS, delay)
│       │   │   └── rulesets.rs        # Auto-downloader & updater for geoip-ir.srs & geosite-ir.srs
│       │   ├── warp_plus.rs           # warp-plus manager (gool, psiphon, country selection, clean scan)
│       │   └── windscribe.rs          # windscribe-cli 2.25.8 detector, parser & sequential scanner
│       ├── harvester/
│       │   ├── mod.rs                 # Subscription auto-refresh loop & deduplication fingerprinting
│       │   ├── fetcher.rs             # HTTP(S) subscription fetcher (direct or via active proxy, base64 detect)
│       │   └── parser.rs              # URI parsers: vless, vmess, trojan, hy2/hysteria2, wireguard, ss
│       ├── prober/
│       │   ├── mod.rs
│       │   ├── parallel.rs            # Ephemeral sing-box batch orchestrator (zero downtime)
│       │   ├── pipeline.rs            # 4-stage Clean-IP verifier (Transport, Geo, Google Sorry, Targets)
│       │   └── scoring.rs             # Weighted 0-100 calculator (AI & Dev / Gaming presets) & Warm Pool picker
│       ├── watchdog/
│       │   └── mod.rs                 # 30s active route monitor, spike/block detector, failover trigger
│       └── platform/
│           ├── mod.rs
│           ├── lan.rs                 # Local LAN IPv4 detection & SOCKS/HTTP share URI builder
│           └── sysproxy.rs            # Windows Registry (Internet Settings) & Linux DE system proxy toggle
├── frontend/
│   ├── package.json
│   ├── vite.config.ts
│   ├── tailwind.config.ts
│   ├── tsconfig.json
│   ├── index.html
│   └── src/
│       ├── main.ts
│       ├── App.vue
│       ├── style.css                  # Dark theme tokens, RTL/LTR font rules (Vazirmatn / Inter)
│       ├── i18n/
│       │   ├── index.ts               # vue-i18n setup + document.dir ('rtl' / 'ltr') switcher
│       │   ├── en.json                # English (LTR)
│       │   └── fa.json                # Persian (RTL)
│       ├── stores/
│       │   └── app.ts                 # Pinia store synced with REST + /api/v1/ws
│       ├── api/
│       │   └── client.ts              # Typed REST client & auto-reconnecting WS client
│       ├── components/
│       │   ├── TopBar.vue             # Profile switcher, RTL/LTR toggle, engine status pills, Start/Stop
│       │   ├── ActiveRouteCard.vue    # Egress IP/country, protocol, score ring, failover button
│       │   ├── RouteBenchmarkBars.vue # Horizontal 0-100 visual comparison bars for warm pool routes
│       │   ├── ServiceBadges.vue      # Gemini, Google Clean, YouTube, Telegram, GitHub status badges
│       │   ├── TelemetryChart.vue     # Live latency & throughput sparkline/area chart
│       │   ├── LanGatewayModal.vue    # 0.0.0.0:10808 toggle, LAN IP, auto-generated QR code
│       │   └── LogDrawer.vue          # Collapsible real-time streaming log viewer with level filters
│       └── views/
│           ├── DashboardView.vue      # Main overview: active card, chart, warm pool bars, quick actions
│           ├── SourcesView.vue        # Free subscription URLs, manual URIs, warp-plus & WARP detour controls
│           ├── WindscribeView.vue     # Sequential Windscribe scanner, notice banner, protocol matrix, ranking
│           ├── RoutingView.vue        # Iran .srs rule-set status, TUN toggle, custom Direct/Proxy domain editor
│           └── SettingsView.vue       # Scoring weights, custom probe URLs, LAN/System proxy, binary status
└── scripts/
    ├── arch/
    │   ├── cleanpulse.service         # systemd user unit file
    │   └── install-arch.sh            # Installs binary/UI, enables user service, prints optional TUN caps
    └── windows/
        ├── install-windows.ps1        # Builds or registers background startup task (Task Scheduler)
        └── uninstall-windows.ps1      # Removes startup task and restores system proxy if enabled
```

### Runtime Data Directory Layout

- **Windows:** `%LOCALAPPDATA%\CleanPulse\`
- **Arch Linux:** `~/.local/share/cleanpulse/` (respecting `$XDG_DATA_HOME`)

```text
<data_dir>/
├── cleanpulse.db                      # SQLite database
├── bin/
│   ├── sing-box(.exe)                 # Discovered or auto-bootstrapped binary
│   └── warp-plus(.exe)                # Discovered or auto-bootstrapped binary
├── rulesets/
│   ├── geoip-ir.srs                   # Auto-updated Iran IP binary rule-set
│   └── geosite-ir.srs                 # Auto-updated Iran domain binary rule-set
├── runtime/
│   ├── active.json                    # Generated active sing-box config
│   ├── probe-<batch-id>.json          # Ephemeral probe config (deleted after batch completes)
│   └── warp-plus.json                 # Optional warp-plus cache/state dir
└── logs/
    └── cleanpulse.log                 # Rotating file log (in addition to live WS ring buffer)
```

---

## 4. Core Module Designs

### 4.1 Free Source Harvester & WARP Detour Chaining

1. **Subscription Manager & Auto-Refresh:**
   - Users add any number of public free subscription URLs (or paste raw node links directly) with configurable refresh intervals (default: every `60` minutes).
   - Fetcher supports fetching **direct** or **through the active proxy** (critical when GitHub/subscription hosts are blocked), auto-detects raw plaintext, Base64-encoded URI lists, or Clash/YAML node lists (fallback parser), and caps response sizes safely.
2. **Protocol URI Parsers (`harvester/parser.rs`):**
   - `vless://` — including Reality (`pbk`, `sid`, `fp`, `sni`, `flow`), TLS, WS, gRPC, HTTPUpgrade, and XHTTP transport hints.
   - `vmess://` — standard Base64 JSON (v2rayN format).
   - `trojan://` — TLS/Reality with WS/gRPC.
   - `hysteria2://` / `hy2://` — QUIC/UDP with `obfs`, `sni`, `insecure`, optional `mport` port hopping.
   - `wireguard://` — converted to modern `sing-box` `endpoints` (`type: "wireguard"`) entries.
   - `ss://` — Shadowsocks (SIP002 & legacy Base64) bonus support since free lists frequently mix them in.
3. **Deduplication & Normalization:**
   - Computes a canonical SHA-256 fingerprint from `(protocol, server, port, credential/id, sni, transport, path/service_name)` so duplicate mirrors across free subscriptions collapse cleanly without losing source attribution.
4. **Built-in `warp-plus` Engine (`engines/warp_plus.rs`, pinned `v1.2.6`):**
   - Runs **strictly in local SOCKS5 mode** (never TUN) exposing `127.0.0.1:10818`.
   - CLI flags are verified against the downloaded `warp-plus v1.2.6 --help` output before finalizing runner arguments so flag drift cannot cause silent failures.
   - Prioritizes official Cloudflare endpoint ranges (e.g., `162.159.192.1:500`, `162.159.192.0/24`, `162.159.193.0/24`, `162.159.195.0/24`, `188.114.96.0/24`) in endpoint selection / scanning.
   - Modes:
     - `warp`: standard WARP with Cloudflare clean endpoint scanning (`--scan`).
     - `gool`: WARP-in-WARP chaining (`--gool`) for clean exit IP rotation and DPI circumvention.
     - `psiphon`: WARP + Psiphon (`--cfon --country <US|DE|NL|UK>`).
   - If GitHub auto-download is throttled/blocked, emits a clear manual drop-in instruction targeting `<data_dir>/bin/`.
5. **`sing-box` Chain/Detour Mode:**
   - Any top-performing free entry node whose egress IP is flagged by Google/Gemini (dirty IP, `/sorry/` captcha, or blocked country) can be automatically or manually chained via **WARP Detour**:
     - **Option A (Native):** `sing-box` `endpoints` WireGuard WARP config with `"detour": "<entry-node-tag>"`.
     - **Option B (`warp-plus`):** `socks` outbound pointing to `127.0.0.1:10818` when the user wants `gool` or `psiphon` country exit semantics.
   - Chained candidates are assigned deterministic tags (`detour::<entry-id>::warp`) and scored through the exact same 4-stage pipeline.

### 4.2 Zero-Downtime 4-Stage Parallel Clean-IP Verification Pipeline

**Guarantee:** Probing never restarts, stops, or modifies the active `sing-box` instance listening on `10808`.

1. **Ephemeral Batch Orchestration (`prober/parallel.rs`):**
   - Splits candidate nodes into batches of `24` (configurable `8–32`).
   - Generates `runtime/probe-<batch-id>.json` with 1:1 inbound SOCKS5 listeners on ephemeral ports (`18000..18000+N-1`, auto-checked for port availability) mapped strictly to `cand-0..cand-(N-1)`.
   - Spawns an isolated ephemeral `sing-box` process, waits for readiness (TCP listen probe, max `2s`), runs all `N` pipelines concurrently with `tokio::spawn` + `Semaphore`, then terminates and cleans up the ephemeral process and JSON file in a drop guard.
2. **Strict 4-Stage Pipeline (`prober/pipeline.rs`):**
   - **Stage 1 — Transport & Quality Gate:**
     - Performs `4` HTTPS/TLS HEAD/GET latency probes (e.g., `https://cp.cloudflare.com/generate_204`) over the candidate's SOCKS5 port.
     - Computes **median RTT (ms)** and **jitter** (mean absolute deviation of consecutive RTT deltas, in ms).
     - Runs a bounded **mini real-throughput download test** (512 KB range request with strict `5s` timeout; calculates `Mbps` / `KB/s`).
     - *Fail-fast:* Reject dead connections, timeout > `3500 ms`, or severely throttled throughput (< `150 KB/s`, configurable).
   - **Stage 2 — Geo & Egress Reputation Check:**
     - Queries egress IP, country code, and ASN via Cloudflare trace (`https://cloudflare.com/cdn-cgi/trace`) with fallback (`https://ipwho.is/`).
     - Rejects AI-blocked countries (default configurable blocklist: `IR`, `CN`, `RU`, `HK`, `BY`, `KP`, `SY`, `CU`, `VE`).
   - **Stage 3 — Google Anti-Captcha Check:**
     - Sends a browser-like HTTP GET (realistic `User-Agent`, `Accept-Language`, no redirect following) to `https://www.google.com/search?q=weather&hl=en`.
     - Flags the IP as **dirty** if HTTP `302` redirects to `/sorry/` or `/sorry/index`, HTTP `429`, or body contains Google captcha markers (`"unusual traffic"`, `"recaptcha"`, `"g-recaptcha"`).
   - **Stage 4 — Target Health Checks (Concurrent):**
     - `gemini.google.com` — expects HTTP `200`/`302` to normal app shell; flags `"not currently supported"`, country-block redirect, or `/sorry/` redirect.
     - `youtube.com` (`generate_204` or lightweight fetch)
     - `telegram.org` / `api.telegram.org`
     - `github.com`
     - Plus any user-configured **custom target URLs**.
3. **Weighted 0–100 Cleanliness & Speed Score (`prober/scoring.rs`):**

   Raw component sub-scores are normalized to `0.0..=1.0`:
   - `S_latency`: `1.0` at ≤ `80 ms`, linearly tapering to `0.0` at ≥ `1200 ms`
   - `S_jitter`: `1.0` at ≤ `10 ms`, linearly tapering to `0.0` at ≥ `250 ms`
   - `S_speed`: `1.0` at ≥ `15 Mbps` (from mini download), scaling down to `0.0` at `0 Mbps`
   - `S_google`: `1.0` if clean (no `/sorry/`), `0.0` if captcha-flagged or `429`
   - `S_gemini`: `1.0` if reachable & supported, `0.0` if blocked/geo-rejected
   - `S_targets`: fraction of `(YouTube, Telegram, GitHub, custom URLs)` passing
   - `S_udp`: `1.0` if UDP-capable protocol (`hysteria2`, `wireguard`, `vless` w/ UDP) and low jitter, `0.6` otherwise

   | Component | **AI & Dev Mode** Weight | **Gaming / Low-Latency Mode** Weight |
   | :--- | :---: | :---: |
   | `S_gemini` (Gemini Reachability) | **30%** | 5% |
   | `S_google` (No `/sorry/` Captcha) | **25%** | 5% |
   | `S_targets` (YT / TG / GH / Custom) | **15%** | 10% |
   | `S_speed` (Mini Throughput) | 12% | 15% |
   | `S_latency` (Median RTT) | 10% | **35%** |
   | `S_jitter` (Stability / Jitter) | 8% | **20%** |
   | `S_udp` (UDP Suitability) | 0% | **10%** |
   | **Total** | **100%** | **100%** |

   - **Hard Eligibility Caps:**
     - In **AI & Dev Mode**: failed Geo check → score capped at `0` (excluded from Warm Pool); Google `/sorry/` or Gemini blocked → score capped at `39` (clearly marked yellow/red as "Dirty IP — candidate for WARP Detour").
     - In **Gaming / Low-Latency Mode**: dead/blocked target geo → excluded; high jitter (> `200 ms`) applies a `0.6x` multiplier.
   - **Warm Pool:** Maintains the top **5** highest-scoring eligible routes in memory and SQLite, synchronized directly into the active `sing-box` `selector` outbound group.

### 4.3 Dedicated Windscribe CLI Scanner Module (Free Account Mode)

- **Availability Detection:** Checks `PATH` + `C:\Program Files\Windscribe\windscribe-cli.exe` (Windows) / `/usr/bin/windscribe-cli` & `/opt/windscribe/windscribe-cli` (Arch Linux).
- **Free Location Discovery:** Runs `windscribe-cli locations`, parses `Region - City - Nickname`, strips/excludes lines ending in `(Pro)` and `(Disabled)` (with an optional toggle if a user later upgrades).
- **Dynamic Port & `amneziawg` Preset Enumeration:** Queries `windscribe-cli ports <protocol>` for each enabled protocol (`wireguard`, `stealth`, `wstunnel`, `udp`, `tcp`, `ikev2`) and `windscribe-cli amneziawg` for available AmneziaWG DPI-circumvention presets (surfaced in Phase 2 UI so users can test/select obfuscation presets alongside protocol/port pairs).
- **Sequential Tunnel Lock & UI Notice:**
  - Protected by an exclusive `tokio::sync::Mutex` so only one Windscribe scan runs at a time.
  - Because `windscribe-cli connect` temporarily replaces the **host OS tunnel**, the UI explicitly displays an amber banner: *"Sequential Scan — temporarily switches your system VPN tunnel (unlike parallel sing-box/warp-plus probing)."*
  - Before starting a scan, records the current Windscribe state so the user can auto-restore their prior connection or immediately connect to the winning combo.
- **Shared Verification Pipeline:** After `windscribe-cli status` confirms `Connection: Connected to ...` and `Internet: Available`, runs the **exact same 4-stage pipeline** (`pipeline.rs`) directly over the system interface (bypassing local proxy port), scores each `(location, protocol, port)` `0–100` under the active scoring preset, streams progress via WebSocket, and offers **one-click connect** to the highest-scoring combination.

### 4.4 Smart Iran Split-Tunneling, Clean Split-DNS & Self-Healing Watchdog

1. **Auto-Updated `.srs` Rule-Sets (`engines/singbox/rulesets.rs`):**
   - Uses `Chocolate4U/Iran-sing-box-rules` (`rule-set` branch) with dual mirrors + optional `download_detour`:
     - **`geoip-ir.srs`:**
       - `https://raw.githubusercontent.com/Chocolate4U/Iran-sing-box-rules/rule-set/geoip-ir.srs`
       - `https://cdn.jsdelivr.net/gh/Chocolate4U/Iran-sing-box-rules@rule-set/geoip-ir.srs`
     - **`geosite-ir.srs`** (`geosite-category-ir.srs` upstream, saved locally as `geosite-ir.srs`):
       - `https://raw.githubusercontent.com/Chocolate4U/Iran-sing-box-rules/rule-set/geosite-category-ir.srs`
       - `https://cdn.jsdelivr.net/gh/Chocolate4U/Iran-sing-box-rules@rule-set/geosite-category-ir.srs`
   - Supports `download_detour` (e.g., routing rule-set fetches through `active-select` when GitHub is blocked).
   - Stores locally under `<data_dir>/rulesets/` and gracefully falls back to locally cached `.srs` files (or `.ir`-only suffix rules if no cache exists yet) so startup never fails offline.
   - Refreshes automatically every `7` days (or manually from the UI) and hot-validates size/header before atomically replacing the old file.
2. **Routing Rule Precedence:**
   1. Protocol sniff (`action: "sniff"`) & DNS hijack (`action: "hijack-dns"` in TUN mode).
   2. Private / LAN CIDRs (`ip_is_private: true`) → `direct`.
   3. User **Custom Direct** domains / CIDRs → `direct`.
   4. User **Custom Proxy** domains / CIDRs → `active-select`.
   5. `geosite-ir`, `geoip-ir`, and `.ir` domain suffix → `direct` (ensures Iranian banks, government portals, Shaparak, and domestic apps bypass the tunnel directly).
   6. Final fallback → `active-select`.
3. **Clean Split-DNS (Zero Fake-IP Conflicts):**
   - In TUN mode, CleanPulse intentionally avoids Fake-IP for domestic domains (and defaults to pure real-IP Split-DNS):
     - Queries matching `geosite-ir`, `.ir`, or custom Direct rules are routed to a **local/domestic DNS resolver** (`1.1.1.1` direct or system/user Iranian DNS like `178.22.122.100`) directly over the physical interface.
     - All other queries resolve via **DoH (`https://1.1.1.1/dns-query`) routed through `active-select`**, preventing DNS poisoning while avoiding Fake-IP IP-mismatch errors on Iranian bank apps and LAN devices.
4. **30-Second Self-Healing Auto-Failover Watchdog (`watchdog/mod.rs`):**
   - Runs every `30s` against the active route via `127.0.0.1:10808`.
   - Checks: (a) tunnel alive + latency, (b) Google `/sorry/` anti-captcha health (in AI & Dev mode), (c) Gemini reachability (in AI & Dev mode), (d) severe latency spike threshold (default: `> 2.5x` baseline RTT or `> 1500 ms` across 2 consecutive ticks).
   - **On Failure:**
     1. Immediately picks the next highest-scoring healthy route from the **Warm Pool**.
     2. Calls `sing-box` Clash API: `PUT http://127.0.0.1:9090/proxies/active-select` with `{"name": "<next-tag>"}` → **sub-50 ms zero-restart failover**.
     3. Emits a `failover` WebSocket event with reason, old route, new route, and latency delta.
     4. Spawns a background **Warm Pool refresh** so the pool stays topped up at 5 verified clean routes.

### 4.5 LAN Gateway Mode, System Proxy & Optional TUN Mode

- **LAN Gateway Mode (`platform/lan.rs`):**
  - One-click toggle changes the active `sing-box` mixed inbound listen address between `127.0.0.1:10808` and `0.0.0.0:10808` (with optional username/password SOCKS5/HTTP auth).
  - Detects primary non-loopback LAN IPv4 address (e.g., `192.168.1.42`).
  - Generates a **QR Code** in the dashboard containing:
    - Proxy setup URI (`socks://[user:pass@]192.168.1.42:10808#CleanPulse-LAN`)
    - Plain copyable HTTP/SOCKS5 host & port instructions for Android Wi-Fi manual proxy settings
    - Optional dashboard LAN URL (`http://192.168.1.42:7777`) when remote UI access is toggled on.
  - Notes local firewall port (`10808/tcp` + `udp`) reminder for Windows Defender Firewall / Arch `ufw`/`firewalld`.
- **System Proxy Toggle (`platform/sysproxy.rs`):**
  - **Windows:** Updates `HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings` (`ProxyEnable`, `ProxyServer`, `ProxyOverride`) and broadcasts `INTERNET_OPTION_SETTINGS_CHANGED` / `INTERNET_OPTION_REFRESH`. Always snapshots & restores original settings on shutdown.
  - **Arch Linux:** Supports GNOME (`gsettings`), KDE (`kwriteconfig6`/`kwriteconfig5`), and writes an optional export snippet (`~/.config/cleanpulse/proxy.env`) for shells.
- **Optional TUN Mode:**
  - Disabled by default (mixed inbound requires zero elevation).
  - On **Arch Linux**, checks `CAP_NET_ADMIN` / `pkexec` or instructs running `setcap cap_net_admin,cap_net_bind_service=+eip` on `sing-box`.
  - On **Windows**, warns that enabling TUN requires administrator privileges (wintun driver).

---

## 5. REST & WebSocket API Contract

Base URL: `http://127.0.0.1:7777/api/v1` (JSON responses with consistent `{ "ok": true, "data": ... }` / `{ "ok": false, "error": ... }` envelopes).

### REST Endpoints

| Method | Path | Purpose | Key Request / Response Fields |
| :--- | :--- | :--- | :--- |
| `GET` | `/status` | Overall daemon, engine & active route snapshot | `{ core_running, mode, listen_addr, system_proxy, tun_enabled, active_route, egress_ip, country, profile, binaries, warm_pool_count }` |
| `POST` | `/core/start` | Start active `sing-box` (and `warp-plus` if enabled) | `{ mode: "mixed" \| "tun" }` |
| `POST` | `/core/stop` | Stop active routing engines & restore system proxy | `{}` |
| `POST` | `/core/failover` | Manually trigger immediate failover to next Warm Pool route | `{ reason? }` -> `{ previous_tag, new_tag, score }` |
| `GET` | `/sources` | List free subscription URLs & manual nodes | `[ { id, name, url, enabled, refresh_min, last_fetched, node_count, fetch_via_proxy } ]` |
| `POST` | `/sources` | Add subscription URL or raw node URIs | `{ name, url?, raw_uris?, refresh_min?, fetch_via_proxy? }` |
| `PUT` | `/sources/:id` | Update subscription settings | `{ name?, enabled?, refresh_min?, fetch_via_proxy? }` |
| `DELETE` | `/sources/:id` | Delete subscription and its orphan nodes | `{ deleted_nodes }` |
| `POST` | `/sources/:id/refresh` | Fetch, parse & deduplicate a subscription now | `{ added, updated, removed, errors }` |
| `GET` | `/nodes` | List harvested nodes with latest probe scores | Query: `?source_id=&status=&limit=` |
| `POST` | `/probe/run` | Start zero-downtime parallel 4-stage probe | `{ node_ids?, profile?, batch_size?, include_warp_detour? }` -> `{ job_id }` |
| `POST` | `/probe/stop` | Cancel running probe job | `{ job_id }` |
| `GET` | `/pool` | Get current Warm Pool (top 5) & ranked history | `[ { tag, name, protocol, score, profile, rtt_ms, jitter_ms, speed_kbps, egress_ip, country, google_clean, gemini_ok, youtube_ok, telegram_ok, github_ok, custom_checks, is_detour } ]` |
| `POST` | `/pool/select` | Switch active route via Clash API (no restart) | `{ tag }` |
| `GET` | `/warp` | Get `warp-plus` status & settings | `{ running, mode, country, local_port, scan_enabled }` |
| `POST` | `/warp/config` | Configure & restart `warp-plus` | `{ enabled, mode: "warp" \| "gool" \| "psiphon", country: "US" \| "DE" \| "NL" \| "UK", auto_detour }` |
| `GET` | `/windscribe/status` | Detect `windscribe-cli`, login state, free locations & `amneziawg` presets | `{ available, path, version, logged_in, connection, protocol, ip, locations: [...], ports: {...}, amneziawg_presets: [...] }` |
| `POST` | `/windscribe/scan` | Start sequential Windscribe scan (locks tunnel) | `{ locations: [...], protocols: [...], amneziawg_presets?: [...], max_ports_per_proto? }` -> `{ scan_id }` |
| `POST` | `/windscribe/stop` | Abort sequential scan cleanly | `{}` |
| `GET` | `/windscribe/results` | Ranked Windscribe scan results (`0–100`) | `[ { location, protocol, port, score, rtt_ms, jitter_ms, egress_ip, country, google_clean, gemini_ok, ... } ]` |
| `POST` | `/windscribe/connect` | One-click connect to a winning combo | `{ location, protocol, port }` |
| `POST` | `/windscribe/disconnect` | Disconnect Windscribe tunnel | `{}` |
| `GET` | `/routing` | Get Iran `.srs` rule-set metadata & custom rules | `{ rulesets: [...], bypass_ir, direct_rules: [...], proxy_rules: [...], dns_local, dns_remote }` |
| `PUT` | `/routing` | Update custom Direct/Proxy rules & DNS settings | `{ bypass_ir, direct_rules, proxy_rules, dns_local, dns_remote }` |
| `POST` | `/routing/rulesets/update` | Force refresh `geoip-ir.srs` & `geosite-ir.srs` | `{ updated: [...] }` |
| `GET` | `/lan` | Get LAN Gateway state, detected IPv4 & share URI | `{ enabled, bind_addr, port, lan_ip, auth_enabled, socks_uri, dashboard_lan_enabled, dashboard_url }` |
| `PUT` | `/lan` | Toggle LAN Gateway exposure & optional auth | `{ enabled, auth_enabled?, username?, password?, dashboard_lan_enabled? }` |
| `PUT` | `/sysproxy` | Enable/disable OS system proxy | `{ enabled }` |
| `GET` | `/settings` | Get scoring preset, weights, probe URLs, watchdog config | `{ active_profile, weights, custom_probe_urls, blocked_countries, watchdog_interval_sec, spike_threshold_ms }` |
| `PUT` | `/settings` | Persist settings & apply live | Partial settings update |
| `GET` | `/binaries` | Report discovered versions & download status | `{ sing_box, warp_plus, windscribe_cli }` |
| `POST` | `/binaries/:name/install` | Auto-download official release into `<data_dir>/bin/` | `{ status, version, path }` |
| `GET` | `/logs` | Fetch recent ring-buffer log entries | Query: `?level=&limit=` |

### WebSocket Event Stream (`GET /api/v1/ws`)

All frames are JSON objects: `{ "type": "<event>", "ts": "<rfc3339>", "payload": { ... } }`.

| Event `type` | Trigger | Payload Summary |
| :--- | :--- | :--- |
| `telemetry` | Every `1s` (from Clash API) | `{ up_bps, down_bps, active_conns, rtt_ms, memory_bytes }` |
| `log` | Real-time backend / child stdout | `{ level, source, message }` |
| `probe_progress` | Per candidate / stage completion | `{ job_id, done, total, batch, current_node, stage, partial_score }` |
| `pool_updated` | Warm Pool changes | `{ profile, routes: [...] }` |
| `failover` | Watchdog or manual switch | `{ from_tag, to_tag, reason, new_score, latency_ms }` |
| `windscribe_progress` | Sequential scan step | `{ scan_id, done, total, location, protocol, port, state, result? }` |
| `status_changed` | Engine start/stop, LAN, proxy, TUN | Full lightweight status snapshot |

---

## 6. `sing-box` Config Templates (Pinned `v1.14.4` Schema)

> **Schema Note:** Templates strictly target `sing-box v1.14.4`:
> - WireGuard lives in top-level `endpoints` (never `outbounds`).
> - No legacy `block` or `dns` special outbounds; use route actions (`sniff`, `hijack-dns`, `reject`, `route`, `evaluate` + `match_response` where needed).
> - Modern typed DNS servers (`type` + `server`), no legacy `address` field, and no deprecated rule-level `strategy`.
> - Hysteria2 supports optional `disable_chrome_parrot` fallback if TLS fingerprinting issues arise.
> - **Mandatory Validation:** Every generated template **must** pass `sing-box check -c <path>` before launch or release.

### Template A — Default Active Mixed Proxy (`10808`) + Iran Split-Tunneling + Clash API

```json
{
  "log": {
    "level": "info",
    "timestamp": true
  },
  "dns": {
    "servers": [
      { "tag": "dns-local", "type": "udp", "server": "178.22.122.100" },
      { "tag": "dns-remote", "type": "https", "server": "1.1.1.1", "detour": "active-select" }
    ],
    "rules": [
      { "rule_set": ["geosite-ir"], "server": "dns-local" },
      { "domain_suffix": [".ir"], "server": "dns-local" }
    ],
    "final": "dns-remote",
    "strategy": "prefer_ipv4"
  },
  "inbounds": [
    {
      "type": "mixed",
      "tag": "mixed-in",
      "listen": "127.0.0.1",
      "listen_port": 10808,
      "set_system_proxy": false
    }
  ],
  "outbounds": [
    {
      "type": "selector",
      "tag": "active-select",
      "outbounds": ["pool-1", "pool-2", "pool-3", "pool-4", "pool-5", "direct"],
      "default": "pool-1",
      "interrupt_exist_connections": false
    },
    { "type": "direct", "tag": "direct" }
  ],
  "route": {
    "rule_set": [
      { "tag": "geoip-ir", "type": "local", "format": "binary", "path": "<DATA_DIR>/rulesets/geoip-ir.srs" },
      { "tag": "geosite-ir", "type": "local", "format": "binary", "path": "<DATA_DIR>/rulesets/geosite-ir.srs" }
    ],
    "rules": [
      { "action": "sniff" },
      { "ip_is_private": true, "outbound": "direct" },
      { "domain_suffix": ["<CUSTOM_DIRECT_DOMAINS>"], "outbound": "direct" },
      { "domain_suffix": ["<CUSTOM_PROXY_DOMAINS>"], "outbound": "active-select" },
      { "rule_set": ["geosite-ir", "geoip-ir"], "outbound": "direct" },
      { "domain_suffix": [".ir"], "outbound": "direct" }
    ],
    "final": "active-select",
    "auto_detect_interface": true,
    "default_domain_resolver": "dns-local"
  },
  "experimental": {
    "clash_api": {
      "external_controller": "127.0.0.1:9090",
      "secret": "<RANDOM_SESSION_SECRET>"
    }
  }
}
```

### Template B — Optional TUN Mode + Clean Split-DNS (No Fake-IP Conflicts)

```json
{
  "log": {
    "level": "info",
    "timestamp": true
  },
  "dns": {
    "servers": [
      { "tag": "dns-local", "type": "udp", "server": "178.22.122.100" },
      { "tag": "dns-remote", "type": "https", "server": "1.1.1.1", "detour": "active-select" }
    ],
    "rules": [
      { "domain_suffix": ["<CUSTOM_DIRECT_DOMAINS>"], "server": "dns-local" },
      { "rule_set": ["geosite-ir"], "server": "dns-local" },
      { "domain_suffix": [".ir"], "server": "dns-local" }
    ],
    "final": "dns-remote",
    "strategy": "ipv4_only"
  },
  "inbounds": [
    {
      "type": "mixed",
      "tag": "mixed-in",
      "listen": "127.0.0.1",
      "listen_port": 10808
    },
    {
      "type": "tun",
      "tag": "tun-in",
      "interface_name": "cleanpulse0",
      "address": ["172.19.0.1/30"],
      "mtu": 1400,
      "auto_route": true,
      "strict_route": true,
      "stack": "mixed"
    }
  ],
  "outbounds": [
    {
      "type": "selector",
      "tag": "active-select",
      "outbounds": ["pool-1", "pool-2", "pool-3", "pool-4", "pool-5", "direct"],
      "default": "pool-1",
      "interrupt_exist_connections": false
    },
    { "type": "direct", "tag": "direct" }
  ],
  "route": {
    "rule_set": [
      { "tag": "geoip-ir", "type": "local", "format": "binary", "path": "<DATA_DIR>/rulesets/geoip-ir.srs" },
      { "tag": "geosite-ir", "type": "local", "format": "binary", "path": "<DATA_DIR>/rulesets/geosite-ir.srs" }
    ],
    "rules": [
      { "action": "sniff" },
      { "protocol": "dns", "action": "hijack-dns" },
      { "ip_is_private": true, "outbound": "direct" },
      { "domain_suffix": ["<CUSTOM_DIRECT_DOMAINS>"], "outbound": "direct" },
      { "domain_suffix": ["<CUSTOM_PROXY_DOMAINS>"], "outbound": "active-select" },
      { "rule_set": ["geosite-ir", "geoip-ir"], "outbound": "direct" },
      { "domain_suffix": [".ir"], "outbound": "direct" }
    ],
    "final": "active-select",
    "auto_detect_interface": true,
    "default_domain_resolver": "dns-local"
  },
  "experimental": {
    "clash_api": {
      "external_controller": "127.0.0.1:9090",
      "secret": "<RANDOM_SESSION_SECRET>"
    }
  }
}
```

### Template C — Ephemeral Parallel Probe Batch Config (Isolated from `10808`)

```json
{
  "log": { "level": "warn" },
  "inbounds": [
    { "type": "socks", "tag": "probe-in-0", "listen": "127.0.0.1", "listen_port": 18000 },
    { "type": "socks", "tag": "probe-in-1", "listen": "127.0.0.1", "listen_port": 18001 }
  ],
  "outbounds": [
    { "type": "vless", "tag": "cand-0", "server": "<HOST_0>", "server_port": 443, "uuid": "<UUID_0>" },
    { "type": "trojan", "tag": "cand-1", "server": "<HOST_1>", "server_port": 443, "password": "<PW_1>" }
  ],
  "route": {
    "rules": [
      { "inbound": ["probe-in-0"], "outbound": "cand-0" },
      { "inbound": ["probe-in-1"], "outbound": "cand-1" }
    ],
    "final": "cand-0",
    "default_domain_resolver": "dns-probe"
  },
  "dns": {
    "servers": [
      { "tag": "dns-probe", "type": "udp", "server": "1.1.1.1" }
    ]
  }
}
```

### Template D — WARP Detour Chain (Native WireGuard Endpoint + `warp-plus` Option)

```json
{
  "outbounds": [
    {
      "type": "vless",
      "tag": "entry-node-1",
      "server": "<FREE_ENTRY_HOST>",
      "server_port": 443,
      "uuid": "<UUID>",
      "tls": { "enabled": true, "server_name": "<SNI>", "utls": { "enabled": true, "fingerprint": "chrome" } }
    },
    {
      "type": "socks",
      "tag": "warp-plus-local",
      "server": "127.0.0.1",
      "server_port": 10818,
      "version": "5"
    }
  ],
  "endpoints": [
    {
      "type": "wireguard",
      "tag": "warp-detour-1",
      "address": ["172.16.0.2/32", "2606:4700:110::2/128"],
      "private_key": "<WARP_PRIVATE_KEY>",
      "mtu": 1280,
      "detour": "entry-node-1",
      "peers": [
        {
          "address": "engage.cloudflareclient.com",
          "port": 2408,
          "public_key": "bmXOC+F1FxEMF9dyiK2H5/1SUtzH0JuVo51h2wPfgyo=",
          "reserved": [0, 0, 0],
          "allowed_ips": ["0.0.0.0/0", "::/0"]
        }
      ]
    }
  ]
}
```

*(When `warp-plus` `gool` or `psiphon` exit country mode is selected, `active-select` routes directly to `warp-plus-local`, or chains `entry-node-1` when the user pairs a free entry with native `warp-detour-1`.)*

---

## 7. 3-Phase Build Plan & Verification Gates

### Phase 1 — Backend Core, Harvester & 4-Stage Parallel Prober
- **Deliverables:**
  1. `backend/` Cargo workspace (`tokio`, `axum`, `rusqlite` bundled, `reqwest` w/ `socks`, `serde`, `tracing`, `sha2`, `base64`, `url`).
  2. SQLite schema & migrations (`db/schema.sql`, `db/repo.rs`).
  3. Cross-platform binary discovery & GitHub Release bootstrapper (`engines/bootstrap.rs`) for `sing-box` and `warp-plus` (plus `windscribe-cli` path discovery).
  4. Supervised child process manager (`engines/process.rs`) with Windows Job Objects / Unix PGID cleanup and immediate `stderr` + exit code capture so fast config exits are never masked by `AssignProcessToJobObject` errors.
  5. `warp-plus v1.2.6` runner (`engines/warp_plus.rs`) strictly in local SOCKS5 mode (no TUN), verified via `--help`, prioritizing official Cloudflare endpoint ranges (`162.159.192.1:500`, etc.), supporting `warp`, `gool`, and `psiphon` (`US`, `DE`, `NL`, `UK`).
  6. Free Source Harvester (`harvester/fetcher.rs`, `harvester/parser.rs`) for `vless` (incl. Reality), `vmess`, `trojan`, `hy2`/`hysteria2`, `wireguard`, and `ss`, plus deduplication.
  7. Ephemeral `sing-box` batch runner (`prober/parallel.rs`), 4-stage Clean-IP pipeline (`prober/pipeline.rs`) rejecting `IR`/`CN`/`RU`/`BY`/`KP`/`SY`/`CU`/`HK`/`VE` by default, and dual-preset weighted `0–100` scoring engine (`prober/scoring.rs`).
  8. CLI probe & validation commands (`cleanpulse bootstrap`, `cleanpulse check-templates`, `cleanpulse probe-cli`) so Phase 1 is verified end-to-end without the UI.
- **Verification Gate:**
  - `cargo test` passes unit tests for URI parsers, deduplication, `sing-box v1.14.4` config generation, scoring formulas (AI & Dev vs Gaming, `/sorry/` & geo-block caps), DB repo, and fast-exit `stderr` capture.
  - All 4 generated `sing-box v1.14.4` templates pass `sing-box check -c`.
  - Live smoke test: inspect `warp-plus v1.2.6 --help`, execute `probe-cli` verifying 4-stage output, and confirm zero orphaned processes.

### Phase 2 — Active Router, Iran Split-Tunneling, Failover, LAN & Windscribe Scanner
- **Deliverables:**
  1. Active `sing-box` router (`engines/singbox/mod.rs`) with Clash API client (`clash_api.rs`) for zero-restart switching (`PUT /proxies/active-select`) and live telemetry streaming.
  2. Smart Iran Split-Tunneling: `Chocolate4U/Iran-sing-box-rules` dual-mirror (`raw.githubusercontent.com` + `cdn.jsdelivr.net`) + `download_detour` `.srs` auto-downloader/updater (`rulesets.rs`) with offline cache fallback, custom Direct/Proxy domain rule merging, and optional TUN mode with clean real-IP Split-DNS (Template B).
  3. WARP Detour chaining builder (`entry -> WARP` native WireGuard endpoint + `warp-plus` option).
  4. 30-second Self-Healing Auto-Failover Watchdog (`watchdog/mod.rs`).
  5. LAN Gateway mode (`platform/lan.rs`, `0.0.0.0:10808`, IPv4 detection, QR payload) & System Proxy toggle (`platform/sysproxy.rs`).
  6. Dedicated `windscribe-cli` 2.25.8 sequential scanner (`engines/windscribe.rs`) including `amneziawg` DPI-circumvention preset discovery/selection and reusing the exact same 4-stage pipeline.
  7. Full REST API (`/api/v1/*`) + WebSocket event broadcaster (`/api/v1/ws`).
- **Verification Gate:**
  - `cargo test` passes for Windscribe CLI output parsing (`locations`, `(Pro)`/`(Disabled)` filtering, `status`, `ports`), routing rule precedence, and failover selection logic.
  - Active `sing-box` config passes `sing-box check -c active.json` (when binary is installed).
  - REST endpoints & WebSocket telemetry verified live on `http://127.0.0.1:7777`.

### Phase 3 — Vue 3 + Tailwind Dark-Mode RTL/LTR Dashboard & Service Scripts
- **Deliverables:**
  1. `frontend/` built with Vue 3, TypeScript, Tailwind CSS, Pinia, Vue I18n (`en.json` LTR + `fa.json` RTL with full `dir="rtl"` layout mirroring and Vazirmatn/Inter fonts), `qrcode`, and lightweight live charts.
  2. All views & components:
     - TopBar (profile switcher: AI & Dev / Gaming, RTL/LTR toggle, engine status pills, Start/Stop)
     - DashboardView (ActiveRouteCard with egress IP/country, horizontal 0–100 RouteBenchmarkBars, ServiceBadges for `Gemini`, `Google Clean`, `YouTube`, `Telegram`, `GitHub`, live TelemetryChart)
     - SourcesView (subscription CRUD, manual URI import, `warp-plus` mode/country controls, WARP Detour toggle)
     - WindscribeView (sequential-scan notice banner, free location/protocol matrix, progress bar, ranked 0–100 results, one-click connect)
     - RoutingView (`.srs` update button, TUN mode toggle, custom Direct/Proxy domain editor, DNS config)
     - SettingsView (custom scoring weights, custom probe URLs, LAN Gateway toggle + QR code modal, System Proxy toggle, binary bootstrapper UI)
     - Collapsible real-time LogDrawer
  3. Rust backend serves built `frontend/dist` SPA on `http://127.0.0.1:7777`.
  4. Background service scripts:
     - `scripts/arch/cleanpulse.service` & `scripts/arch/install-arch.sh` (`systemd --user` service)
     - `scripts/windows/install-windows.ps1` & `scripts/windows/uninstall-windows.ps1` (Task Scheduler background startup task)
- **Verification Gate:**
  - `npm.cmd run build` succeeds with zero TypeScript/Vite errors.
  - `cargo build --release` builds cleanly and serves the SPA on `http://127.0.0.1:7777`.
  - End-to-end visual verification of Dashboard (both English LTR and Persian RTL), Windscribe tab, Routing editor, QR Code modal, and real-time logs.

---

> **Next Step:** Review this architecture and confirm if you would like any adjustments (e.g., default DNS servers, blocked country list, or scoring weights). Once approved, I will begin **Phase 1**.
