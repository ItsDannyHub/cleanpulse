# CleanPulse

A cross-platform (**Windows 10/11** & **Arch Linux**), 100% free, self-healing proxy/VPN orchestrator and Clean-IP verification engine.

CleanPulse pairs a **Rust** (`tokio` + `axum` + bundled SQLite) backend with a **Vue 3 + Tailwind CSS** frontend (locally bundled `Vazirmatn` font, full **English LTR / Persian RTL** toggle) inside a sharp, Linear/Raycast-inspired **native Windows WebView2 desktop window** (`wry` + `tao` — no Chrome/Edge `--app=` browser spawning).

> **Screenshots:** Place redacted captures of *Expanded Window*, *Slim Widget Mode*, and *Pro Mode* inside [`docs/screenshots/`](docs/screenshots/README.md).

---

## Key Features

- **Native Dual-Mode Desktop Shell (Windows WebView2):**
  - **Expanded Window** (`920×560`): Summary panel (IP, country, score, ping, mixed port), live telemetry graph, 5-service health strip (`Gemini`, `Google`, `YouTube`, `Telegram`, `GitHub`), and 3-row engine status table.
  - **Slim Widget Mode** (`780×96`): Sleek floating horizontal bar with inline `72×20` live sparkline, quick test, **Always-on-Top** pin, and native OS window resize via `window.ipc.postMessage` + Win32 `SetWindowPos`.
  - **Pro Mode** (`1040×680`): Full hairline sidebar exposing Free Sources & WARP, Speedo Coexistence, Windscribe Scanner, Iran Split-Tunneling, LAN Gateway QR sharing, Settings, and collapsible real-time logs.
  - **Direct Win32 System Tray:** *Show Window*, *Toggle Slim Widget / Expanded*, *Always on Top*, *Restore System Proxy (Emergency)*, and *Safe Quit CleanPulse*.
- **Real Live Telemetry Graph (Zero Fake Numbers):**
  - 60-sample rolling `Latency` / `Speed` / `Connections` chart driven over `/api/v1/ws` (with history replay from `GET /api/v1/telemetry`).
  - Active `sing-box`: exact DL/UL rates and active connection count from the loopback Clash API (`127.0.0.1:19090`).
  - Speedo Yield: asymmetric physical uplink RX/TX byte rates via native Windows `GetIfTable2` + gentle 15s RTT checks (`active_conns` renders `—` cleanly when not exposed).
- **Zero-Downtime 4-Stage Parallel Clean-IP Pipeline:**
  1. Transport latency, steady-state jitter (cold first sample discarded), and resilient throughput probe.
  2. Egress IP/country geo check (rejects AI-blocked regions such as `IR`, `CN`, `RU`, `BY`, `KP`, `SY`, `CU`).
  3. Google anti-captcha check (detects `/sorry/` redirects).
  4. Target reachability for `Gemini`, `YouTube`, `Telegram`, `GitHub`, and custom user URLs.
  - Weighted `0–100` scoring with **AI & Dev** and **Gaming** presets, plus a warm pool of top verified routes and 30s auto-failover watchdog.
- **Core Routing Engines & Split-Tunneling:**
  - `sing-box` (`v1.14.4` schema) mixed SOCKS5/HTTP inbound + optional WARP Detour chaining.
  - `warp-plus` (`v1.2.6`) local SOCKS5 runner (`standard`, `gool`, `psiphon` modes).
  - Smart Iran split-tunneling (`Chocolate4U/Iran-sing-box-rules`: `geoip-ir.srs` & `geosite-ir.srs`) with dual mirrors (`raw.githubusercontent.com` + `cdn.jsdelivr.net`) and offline cache fallback.
  - **LAN Gateway Mode** (OFF by default) with physical/virtual IPv4 selector and auto-generated QR code.
- **Optional Integrations:**
  - **Windscribe CLI** (`windscribe-cli` sequential scanner with dynamic locations, ports, and `amneziawg` presets).
  - **Speedo TUN Coexistence** (strictly read-only adapter monitoring, startup/persisted health check, automatic pause of UDP-in-UDP `warp-plus` while Speedo is up).

---

## Safety Defaults

CleanPulse is safe to launch alongside an existing VPN:

- `system_proxy = false` — does **not** touch Windows/OS System Proxy unless explicitly enabled (`--enable-system-proxy`).
- `tun = false` — does **not** create TUN adapters or modify routing tables unless explicitly enabled (`--enable-tun`).
- `live_windscribe = false` — Windscribe connect/disconnect/scanning is disabled unless explicitly enabled (`--live-windscribe`).
- Isolated default ports: Dashboard `127.0.0.1:17777`, mixed proxy `127.0.0.1:10818`, `warp-plus` `127.0.0.1:10828`, Clash API `127.0.0.1:19090`, ephemeral probes `19000–19100`.
- Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) ensures spawned `cleanpulse.exe`, `sing-box`, and `warp-plus` exit cleanly when the desktop app closes.
- Automatic proxy recovery snapshot (`sysproxy-recovery.json`) restores prior settings on crash/startup, plus standalone emergency recovery via `scripts/windows/restore-proxy.cmd`.

---

## External Binaries & Assets Note

The following files are **not** bundled in source control (ignored in `.gitignore`):

- `sing-box` (`v1.14.4`) & `warp-plus` (`v1.2.6`) — run `cleanpulse bootstrap` to auto-download official GitHub Release assets with SHA-256 verification (or drop them manually into `<data_dir>/bin/`).
- `geoip-ir.srs` & `geosite-ir.srs` — auto-fetched into `<data_dir>/rulesets/` via dual mirrors with offline cache fallback.
- `WebView2Loader.dll` (Windows x64) — automatically copied from Cargo's `webview2-com-sys` build output by `scripts/windows/install-windows.ps1`.
- Release archives (`*.zip`), compiled binaries (`*.exe`, `*.dll`), databases (`*.db`), and logs (`*.log`).

---

## Build & Install

### Windows 10/11 (`x86_64-pc-windows-gnullvm` / LLVM-MinGW UCRT)

> On PowerShell, use `npm.cmd` if `npm.ps1` is blocked by execution policy.

```powershell
# 1. Build Vue 3 frontend
cd frontend
npm.cmd install
npm.cmd run build

# 2. Build Rust compiler wrapper (once) + backend & native desktop shell
cd ..\backend
rustc -O -C link-self-contained=yes tools\rustc-wrap.rs -o tools\rustc-wrap.exe
$env:RUSTC_WRAPPER = (Resolve-Path tools\rustc-wrap.exe).Path
cargo test --target x86_64-pc-windows-gnullvm
cargo build --release --target x86_64-pc-windows-gnullvm

# 3. Install into %LOCALAPPDATA%\CleanPulse\app\ and create Desktop / Start Menu shortcuts
cd ..
powershell -ExecutionPolicy Bypass -File scripts\windows\install-windows.ps1 -SkipBuild -DashboardPort 17777 -MixedPort 10818
```

### Arch Linux / Omarchy (`webkit2gtk-4.1` + `systemd --user`)

```bash
sudo pacman -S --needed webkit2gtk-4.1 gtk3 pkgconf
chmod +x scripts/arch/install-arch.sh
./scripts/arch/install-arch.sh
systemctl --user start cleanpulse.service
```

This builds both `cleanpulse` and the native WebKitGTK 4.1 `cleanpulse-desktop` launcher, installs `~/.local/share/applications/cleanpulse.desktop` (with `assets/cleanpulse.png`), and prints optional Hyprland window rules from [`docs/hyprland-rules.conf`](docs/hyprland-rules.conf) without modifying `~/.config/hypr/hyprland.conf`.

Dashboard URL: `http://127.0.0.1:7777`

---

## Packaging a GitHub Release Archive (Windows x64)

Run locally (outside git tracking; `*.zip` is ignored):

```powershell
$Stage = Join-Path $env:TEMP "cleanpulse-windows-x64"
$AppDir = "$env:LOCALAPPDATA\CleanPulse\app"
Remove-Item $Stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$Stage\frontend" | Out-Null

Copy-Item "$AppDir\cleanpulse-desktop.exe", "$AppDir\cleanpulse.exe", "$AppDir\WebView2Loader.dll", "$AppDir\cleanpulse.ico", "$AppDir\restore-proxy.cmd" $Stage -Force
Copy-Item "$AppDir\frontend\*" "$Stage\frontend" -Recurse -Force
Copy-Item "scripts\windows\install-windows.ps1" $Stage -Force

Compress-Archive -Path "$Stage\*" -DestinationPath "$env:USERPROFILE\Desktop\cleanpulse-windows-x64.zip" -Force
```

---

## فارسی (خلاصه)

**CleanPulse** یک ابزار کراس‌پلتفرم (ویندوز ۱۰/۱۱ و آرچ لینوکس)، رایگان و خودترمیم برای مدیریت پراکسی/VPN و اسکن IP تمیز است.

- **رابط کاربری دسکتاپ بومی (WebView2 با `wry`/`tao`):** بدون باز کردن مرورگر کروم یا اج، دارای دو حالت **Expanded** (`920×560`) و **Slim Widget** (`780×96`) با قابلیت **Always-on-Top** و **Pro Mode** و پشتیبانی کامل از زبان فارسی (**RTL**) با فونت محلی `Vazirmatn`.
- **نمودار زنده واقعی:** نمایش زنده تأخیر، سرعت دانلود/آپلود (داده‌های مستقل کارت شبکه فیزیکی در حالت Speedo و Clash API در حالت `sing-box`) و تعداد اتصال‌ها بدون اعداد ساختگی.
- **پایپلاین ۴مرحله‌ای IP تمیز:** بررسی تأخیر/جیتر واقعی، کشور خروجی، نبود کپچای گوگل (`/sorry/`) و دسترسی به `Gemini`، `YouTube`، `Telegram` و `GitHub` با امتیاز ۰ تا ۱۰۰ و Failover خودکار.
- **اسپلیت‌تانل هوشمند ایران:** پشتیبانی از `geoip-ir.srs` و `geosite-ir.srs` با دو آینه دانلود و حافظه کش آفلاین، به همراه **LAN Gateway** و QR Code.
- **تنظیمات پیش‌فرض امن:** تغییر System Proxy، ساخت TUN و اتصال خودکار Windscribe به‌صورت پیش‌فرض **خاموش** هستند و اسکریپت اضطراری `scripts/windows/restore-proxy.cmd` برای بازیابی تنظیمات پراکسی ویندوز در دسترس است.
- **پیشنهاد بیلد:** در ویندوز از `scripts/windows/install-windows.ps1` و در آرچ لینوکس از `scripts/arch/install-arch.sh` استفاده کنید. فایل‌های باینری `sing-box`، `warp-plus`، `.srs` و `WebView2Loader.dll` در سورس کنترل قرار داده نمی‌شوند.

---

## License

Licensed under the [MIT License](LICENSE) — Copyright (c) 2026 ItsDannyHub.
