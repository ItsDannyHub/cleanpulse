#![cfg_attr(windows, windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::path::Path;

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn parse_arg_u16(args: &[String], flag: &str, default: u16) -> u16 {
    args.windows(2)
        .find(|w| w[0] == flag)
        .and_then(|w| w[1].parse::<u16>().ok())
        .unwrap_or(default)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct WindowState {
    pub(crate) mode: String, // "expanded" | "slim" | "pro"
    pub(crate) x: Option<i32>,
    pub(crate) y: Option<i32>,
    pub(crate) always_on_top: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            mode: "expanded".to_string(),
            x: None,
            y: None,
            always_on_top: false,
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn mode_logical_size(mode: &str) -> (f64, f64, bool) {
    match mode {
        "slim" => (780.0, 96.0, false),
        "pro" => (1040.0, 680.0, true),
        _ => (920.0, 560.0, true),
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn mode_min_logical_size(mode: &str) -> (f64, f64) {
    match mode {
        "slim" => (680.0, 88.0),
        "pro" => (840.0, 540.0),
        _ => (780.0, 480.0),
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn append_diag_log(path: &Path, line: &str) {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{}", line);
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn load_window_state(path: &Path) -> WindowState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn save_window_state(path: &Path, state: &WindowState) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = std::fs::write(path, json);
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(crate) fn make_emerald_rgba(size: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let border = x <= 1 || y <= 1 || x + 2 >= size || y + 2 >= size;
            if border {
                // #232327 hairline border
                rgba[idx..idx + 4].copy_from_slice(&[35, 35, 39, 255]);
            } else {
                // #0A0A0B background
                rgba[idx..idx + 4].copy_from_slice(&[10, 10, 11, 255]);
            }
            // Crisp green pulse line
            let nx = x as f32 / s;
            let ny = y as f32 / s;
            let target_y = if nx < 0.34 {
                0.54
            } else if nx < 0.44 {
                0.54 - (nx - 0.34) / 0.10 * 0.30
            } else if nx < 0.56 {
                0.24 + (nx - 0.44) / 0.12 * 0.52
            } else if nx < 0.67 {
                0.76 - (nx - 0.56) / 0.11 * 0.30
            } else if nx < 0.78 {
                0.46 + (nx - 0.67) / 0.11 * 0.08
            } else {
                0.54
            };
            if nx >= 0.16 && nx <= 0.84 && (ny - target_y).abs() <= 0.065 {
                rgba[idx..idx + 4].copy_from_slice(&[34, 197, 94, 255]);
            }
        }
    }
    rgba
}

#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
mod linux;

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn fallback_main() {
    eprintln!("cleanpulse-desktop native shell is supported on Windows and Linux.");
}

fn main() {
    #[cfg(target_os = "windows")]
    windows::run();

    #[cfg(target_os = "linux")]
    linux::run();

    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    fallback_main();
}
