use crate::config::{AppPaths, SING_BOX_VERSION, WARP_PLUS_VERSION};
use crate::error::{AppError, AppResult};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use tar::Archive;
use tracing::{info, warn};
use zip::ZipArchive;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BinaryKind {
    SingBox,
    WarpPlus,
    WindscribeCli,
}

impl BinaryKind {
    pub fn exe_name(&self) -> &'static str {
        match (self, cfg!(windows)) {
            (BinaryKind::SingBox, true) => "sing-box.exe",
            (BinaryKind::SingBox, false) => "sing-box",
            (BinaryKind::WarpPlus, true) => "warp-plus.exe",
            (BinaryKind::WarpPlus, false) => "warp-plus",
            (BinaryKind::WindscribeCli, true) => "windscribe-cli.exe",
            (BinaryKind::WindscribeCli, false) => "windscribe-cli",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            BinaryKind::SingBox => "sing-box",
            BinaryKind::WarpPlus => "warp-plus",
            BinaryKind::WindscribeCli => "windscribe-cli",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinaryInfo {
    pub kind: BinaryKind,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
    pub source: String,
    pub manual_drop_in_hint: Option<String>,
}

pub fn platform_archive_spec(kind: BinaryKind) -> Option<(&'static str, &'static str, bool)> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;

    match (kind, os, arch) {
        (BinaryKind::SingBox, "windows", "x86_64") => Some((
            "sing-box-1.14.4-windows-amd64.zip",
            "https://github.com/SagerNet/sing-box/releases/download/v1.14.4/sing-box-1.14.4-windows-amd64.zip",
            true,
        )),
        (BinaryKind::SingBox, "linux", "x86_64") => Some((
            "sing-box-1.14.4-linux-amd64.tar.gz",
            "https://github.com/SagerNet/sing-box/releases/download/v1.14.4/sing-box-1.14.4-linux-amd64.tar.gz",
            false,
        )),
        (BinaryKind::SingBox, "linux", "aarch64") => Some((
            "sing-box-1.14.4-linux-arm64.tar.gz",
            "https://github.com/SagerNet/sing-box/releases/download/v1.14.4/sing-box-1.14.4-linux-arm64.tar.gz",
            false,
        )),
        (BinaryKind::WarpPlus, "windows", "x86_64") => Some((
            "warp-plus_windows-amd64.zip",
            "https://github.com/bepass-org/warp-plus/releases/download/v1.2.6/warp-plus_windows-amd64.zip",
            true,
        )),
        (BinaryKind::WarpPlus, "linux", "x86_64") => Some((
            "warp-plus_linux-amd64.zip",
            "https://github.com/bepass-org/warp-plus/releases/download/v1.2.6/warp-plus_linux-amd64.zip",
            true,
        )),
        (BinaryKind::WarpPlus, "linux", "aarch64") => Some((
            "warp-plus_linux-arm64.zip",
            "https://github.com/bepass-org/warp-plus/releases/download/v1.2.6/warp-plus_linux-arm64.zip",
            true,
        )),
        _ => None,
    }
}

pub fn manual_drop_in_message(paths: &AppPaths, kind: BinaryKind) -> String {
    let target = paths.bin_dir.join(kind.exe_name());
    let release_url = match kind {
        BinaryKind::SingBox => format!(
            "https://github.com/SagerNet/sing-box/releases/tag/v{}",
            SING_BOX_VERSION
        ),
        BinaryKind::WarpPlus => format!(
            "https://github.com/bepass-org/warp-plus/releases/tag/v{}",
            WARP_PLUS_VERSION
        ),
        BinaryKind::WindscribeCli => "https://windscribe.com/download".to_string(),
    };
    format!(
        "If auto-download from GitHub is throttled or blocked, download {} manually from {} and drop '{}' into: {}",
        kind.display_name(),
        release_url,
        kind.exe_name(),
        target.display()
    )
}

fn extra_search_paths(kind: BinaryKind) -> Vec<PathBuf> {
    let mut out = Vec::new();
    match (kind, cfg!(windows)) {
        (BinaryKind::WindscribeCli, true) => {
            out.push(PathBuf::from(r"C:\Program Files\Windscribe\windscribe-cli.exe"));
            out.push(PathBuf::from(r"C:\Program Files (x86)\Windscribe\windscribe-cli.exe"));
        }
        (BinaryKind::WindscribeCli, false) => {
            out.push(PathBuf::from("/usr/bin/windscribe-cli"));
            out.push(PathBuf::from("/opt/windscribe/windscribe-cli"));
        }
        (BinaryKind::SingBox, false) | (BinaryKind::WarpPlus, false) => {
            if let Some(home) = dirs::home_dir() {
                out.push(home.join(".local/bin").join(kind.exe_name()));
                out.push(home.join("go/bin").join(kind.exe_name()));
            }
            out.push(PathBuf::from("/usr/local/bin").join(kind.exe_name()));
            out.push(PathBuf::from("/usr/bin").join(kind.exe_name()));
        }
        (BinaryKind::SingBox, true) | (BinaryKind::WarpPlus, true) => {
            if let Some(home) = dirs::home_dir() {
                out.push(home.join("scoop/shims").join(kind.exe_name()));
                out.push(home.join("go/bin").join(kind.exe_name()));
            }
            out.push(PathBuf::from(r"C:\ProgramData\chocolatey\bin").join(kind.exe_name()));
        }
    }
    out
}

fn find_in_path(exe_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(exe_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

pub fn discover_binary(paths: &AppPaths, kind: BinaryKind) -> BinaryInfo {
    let local_bin = paths.bin_dir.join(kind.exe_name());
    if local_bin.is_file() {
        let ver = probe_version(&local_bin, kind);
        return BinaryInfo {
            kind,
            path: Some(local_bin),
            version: ver,
            source: "data_dir".to_string(),
            manual_drop_in_hint: None,
        };
    }

    if let Some(found) = find_in_path(kind.exe_name()) {
        let ver = probe_version(&found, kind);
        return BinaryInfo {
            kind,
            path: Some(found),
            version: ver,
            source: "PATH".to_string(),
            manual_drop_in_hint: None,
        };
    }

    for candidate in extra_search_paths(kind) {
        if candidate.is_file() {
            let ver = probe_version(&candidate, kind);
            return BinaryInfo {
                kind,
                path: Some(candidate),
                version: ver,
                source: "system_install_dir".to_string(),
                manual_drop_in_hint: None,
            };
        }
    }

    BinaryInfo {
        kind,
        path: None,
        version: None,
        source: "missing".to_string(),
        manual_drop_in_hint: Some(manual_drop_in_message(paths, kind)),
    }
}

pub fn probe_version(path: &Path, kind: BinaryKind) -> Option<String> {
    let args: &[&str] = match kind {
        BinaryKind::SingBox => &["version"],
        BinaryKind::WarpPlus => &["version"],
        BinaryKind::WindscribeCli => &["version"],
    };
    run_binary_output(path, args)
        .ok()
        .and_then(|s| s.lines().next().map(|l| l.trim().to_string()))
        .filter(|s| !s.is_empty())
}

pub fn run_binary_output(path: &Path, args: &[&str]) -> AppResult<String> {
    let output = std::process::Command::new(path).args(args).output()?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !stdout.is_empty() {
        Ok(stdout)
    } else if !stderr.is_empty() {
        Ok(stderr)
    } else {
        Ok(String::new())
    }
}

pub async fn install_binary(
    paths: &AppPaths,
    kind: BinaryKind,
    proxy_url: Option<&str>,
) -> AppResult<BinaryInfo> {
    if kind == BinaryKind::WindscribeCli {
        return Err(AppError::Config(
            "windscribe-cli is optional and must be installed with Windscribe Desktop.".into(),
        ));
    }

    let (asset_name, download_url, is_zip) = platform_archive_spec(kind).ok_or_else(|| {
        AppError::Config(format!(
            "Unsupported platform {}/{} for auto-download. {}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            manual_drop_in_message(paths, kind)
        ))
    })?;

    info!("Downloading {} ({}) from {}", kind.display_name(), asset_name, download_url);

    let mut builder = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .user_agent("CleanPulse/0.1");
    if let Some(p) = proxy_url {
        builder = builder.proxy(reqwest::Proxy::all(p)?);
    }
    let client = builder.build()?;

    let resp = client.get(download_url).send().await.map_err(|e| {
        AppError::Engine(format!(
            "Download failed for {}: {}. {}",
            kind.display_name(),
            e,
            manual_drop_in_message(paths, kind)
        ))
    })?;

    if !resp.status().is_success() {
        return Err(AppError::Engine(format!(
            "HTTP {} downloading {}. {}",
            resp.status(),
            download_url,
            manual_drop_in_message(paths, kind)
        )));
    }

    let bytes = resp.bytes().await.map_err(|e| {
        AppError::Engine(format!(
            "Failed reading archive for {}: {}. {}",
            kind.display_name(),
            e,
            manual_drop_in_message(paths, kind)
        ))
    })?;

    // Optional SHA-256 verification for warp-plus (.dgst file)
    if kind == BinaryKind::WarpPlus {
        let dgst_url = format!("{}.dgst", download_url);
        if let Ok(dgst_resp) = client.get(&dgst_url).send().await {
            if dgst_resp.status().is_success() {
                if let Ok(dgst_text) = dgst_resp.text().await {
                    if let Some(expected_sha256) = parse_dgst_sha256(&dgst_text) {
                        let actual = hex::encode(Sha256::digest(&bytes));
                        if actual.eq_ignore_ascii_case(&expected_sha256) {
                            info!("SHA-256 verified for {}", asset_name);
                        } else {
                            return Err(AppError::Engine(format!(
                                "SHA-256 mismatch for {}: expected {}, got {}",
                                asset_name, expected_sha256, actual
                            )));
                        }
                    }
                }
            } else {
                warn!("Could not fetch .dgst checksum ({}), proceeding without digest check", dgst_resp.status());
            }
        }
    }

    let target_exe = paths.bin_dir.join(kind.exe_name());
    let tmp_exe = paths.bin_dir.join(format!("{}.tmp", kind.exe_name()));

    if is_zip {
        extract_from_zip(&bytes, kind.exe_name(), &tmp_exe)?;
    } else {
        extract_from_tar_gz(&bytes, kind.exe_name(), &tmp_exe)?;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&tmp_exe)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&tmp_exe, perms)?;
    }

    if target_exe.exists() {
        let _ = std::fs::remove_file(&target_exe);
    }
    std::fs::rename(&tmp_exe, &target_exe)?;

    let ver = probe_version(&target_exe, kind);
    info!("Installed {} at {} ({:?})", kind.display_name(), target_exe.display(), ver);

    Ok(BinaryInfo {
        kind,
        path: Some(target_exe),
        version: ver,
        source: "data_dir".to_string(),
        manual_drop_in_hint: None,
    })
}

pub fn parse_dgst_sha256(content: &str) -> Option<String> {
    for line in content.lines() {
        let lower = line.to_ascii_lowercase();
        if lower.contains("sha2-256") || lower.contains("sha256") {
            let parts: Vec<&str> = line.split('=').collect();
            if parts.len() == 2 {
                let candidate = parts[1].trim();
                if candidate.len() == 64 && candidate.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Some(candidate.to_string());
                }
            }
            for tok in line.split_whitespace() {
                if tok.len() == 64 && tok.chars().all(|c| c.is_ascii_hexdigit()) {
                    return Some(tok.to_string());
                }
            }
        }
    }
    None
}

fn extract_from_zip(data: &[u8], exe_name: &str, dest: &Path) -> AppResult<()> {
    let reader = std::io::Cursor::new(data);
    let mut archive = ZipArchive::new(reader)
        .map_err(|e| AppError::Engine(format!("Failed to open zip archive: {}", e)))?;

    for i in 0..archive.len() {
        let mut file = archive
            .by_index(i)
            .map_err(|e| AppError::Engine(format!("Failed reading zip entry: {}", e)))?;
        let name = file.name().replace('\\', "/");
        let base = name.rsplit('/').next().unwrap_or(&name);
        if base.eq_ignore_ascii_case(exe_name) {
            let mut out = std::fs::File::create(dest)?;
            std::io::copy(&mut file, &mut out)?;
            out.flush()?;
            return Ok(());
        }
    }

    Err(AppError::Engine(format!(
        "Executable '{}' not found inside zip archive",
        exe_name
    )))
}

fn extract_from_tar_gz(data: &[u8], exe_name: &str, dest: &Path) -> AppResult<()> {
    let gz = GzDecoder::new(std::io::Cursor::new(data));
    let mut archive = Archive::new(gz);
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?;
        let base = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if base == exe_name {
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            std::fs::write(dest, buf)?;
            return Ok(());
        }
    }
    Err(AppError::Engine(format!(
        "Executable '{}' not found inside tar.gz archive",
        exe_name
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dgst_sha256_formats() {
        let dgst = "MD5= abcdef\nSHA2-256= 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\n";
        assert_eq!(
            parse_dgst_sha256(dgst).as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
    }

    #[test]
    fn manual_hint_contains_bin_dir() {
        let tmp = std::env::temp_dir().join("cleanpulse-test-hint");
        let paths = AppPaths::from_root(tmp).unwrap();
        let msg = manual_drop_in_message(&paths, BinaryKind::SingBox);
        assert!(msg.contains("v1.14.4"));
        assert!(msg.contains("sing-box"));
    }
}
