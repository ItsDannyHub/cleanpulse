use super::{
    append_diag_log, load_window_state, make_emerald_rgba, mode_logical_size,
    mode_min_logical_size, parse_arg_u16, save_window_state, WindowState,
};
use std::fs::{File, OpenOptions};
use std::net::{SocketAddr, TcpStream};
use std::os::unix::io::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::unix::WindowExtUnix;
use tao::window::{Icon as TaoIcon, WindowBuilder};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtUnix};

#[derive(Debug, Clone)]
enum UserEvent {
    Ipc(String),
}

/// Acquires a non-blocking exclusive flock at `$XDG_RUNTIME_DIR/cleanpulse-desktop.lock`.
/// Returns `None` if another CleanPulse desktop window is already running.
fn acquire_single_instance_lock(diag_log: &Path) -> Option<File> {
    let lock_dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    let lock_name = if std::env::var_os("XDG_RUNTIME_DIR").is_some() {
        "cleanpulse-desktop.lock".to_string()
    } else {
        let uid = unsafe { libc::geteuid() };
        format!("cleanpulse-desktop-{}.lock", uid)
    };
    let lock_path = lock_dir.join(lock_name);
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .ok()?;
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc != 0 {
        append_diag_log(
            diag_log,
            &format!(
                "[lock] Another instance already holds {}; exiting cleanly.",
                lock_path.display()
            ),
        );
        return None;
    }
    Some(file)
}

fn kill_child_pg(child: &mut Option<Child>) {
    if let Some(mut c) = child.take() {
        let pgid = c.id() as i32;
        unsafe {
            libc::killpg(pgid, libc::SIGTERM);
        }
        std::thread::sleep(Duration::from_millis(120));
        if matches!(c.try_wait(), Ok(Some(_))) {
            return;
        }
        unsafe {
            libc::killpg(pgid, libc::SIGKILL);
        }
        let _ = c.kill();
        let _ = c.wait();
    }
}

struct BackendGuard(Option<Child>);

impl Drop for BackendGuard {
    fn drop(&mut self) {
        kill_child_pg(&mut self.0);
    }
}

pub fn run() {
    // Prevent WebKitGTK 4.1 blank frames / GPU spikes on Wayland / Hyprland compositors.
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let port = parse_arg_u16(&args, "--port", 7777);
    let mixed_port = parse_arg_u16(&args, "--mixed-port", 10818);

    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cleanpulse");
    let runtime_dir = data_dir.join("runtime");
    let _ = std::fs::create_dir_all(&runtime_dir);
    let diag_log = runtime_dir.join("desktop-linux.log");
    let state_path = runtime_dir.join("window-state.json");
    let webview_data_dir = runtime_dir.join("webview-data");
    let _ = std::fs::create_dir_all(&webview_data_dir);

    let panic_log = diag_log.clone();
    std::panic::set_hook(Box::new(move |info| {
        append_diag_log(&panic_log, &format!("[panic] {}", info));
    }));

    let _instance_lock = match acquire_single_instance_lock(&diag_log) {
        Some(f) => f,
        None => return,
    };

    let backend_exe = exe_dir.join("cleanpulse");
    let addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();

    // Reuse an already-running systemd --user service if present; otherwise spawn a managed child.
    let mut backend_guard = if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok()
    {
        append_diag_log(
            &diag_log,
            &format!("[backend] Reusing active cleanpulse service on {}", addr),
        );
        BackendGuard(None)
    } else {
        append_diag_log(
            &diag_log,
            &format!(
                "[backend] Spawning {} serve --port {} --mixed-port {}",
                backend_exe.display(),
                port,
                mixed_port
            ),
        );
        let mut cmd = Command::new(&backend_exe);
        cmd.args([
            "serve",
            "--port",
            &port.to_string(),
            "--mixed-port",
            &mixed_port.to_string(),
        ]);
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let child = match cmd.spawn() {
            Ok(c) => Some(c),
            Err(e) => {
                append_diag_log(
                    &diag_log,
                    &format!("[backend] Failed to spawn cleanpulse: {}", e),
                );
                None
            }
        };
        let deadline = Instant::now() + Duration::from_secs(6);
        while Instant::now() < deadline {
            if TcpStream::connect_timeout(&addr, Duration::from_millis(150)).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        BackendGuard(child)
    };

    let mut win_state: WindowState = load_window_state(&state_path);
    let (init_w, init_h, _) = mode_logical_size(&win_state.mode);
    let (init_min_w, init_min_h) = mode_min_logical_size(&win_state.mode);

    // Leave GTK app_id as None: tao 0.30.8 passes app_id directly to gtk::Application::new,
    // where GLib rejects non-dotted IDs like "cleanpulse-desktop" and panics.
    // GTK/Wayland automatically derives xdg_toplevel.app_id from the binary name (`cleanpulse-desktop`),
    // matching Hyprland `class:^(cleanpulse-desktop)$` and `StartupWMClass=cleanpulse-desktop`.
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let rgba = make_emerald_rgba(32);
    let tao_icon = TaoIcon::from_rgba(rgba, 32, 32).ok();

    let mut wb = WindowBuilder::new()
        .with_title("CleanPulse")
        .with_decorations(false)
        // Keep resizable=true on GTK3/Wayland so compositor/GTK can shrink to Slim Widget (780x96);
        // Slim height is constrained via min_inner_size + max_inner_size instead of resizable=false.
        .with_resizable(true)
        .with_always_on_top(win_state.always_on_top)
        .with_min_inner_size(LogicalSize::new(init_min_w, init_min_h))
        .with_inner_size(LogicalSize::new(init_w, init_h))
        .with_window_icon(tao_icon);

    if win_state.mode == "slim" {
        wb = wb.with_max_inner_size(LogicalSize::new(init_w, init_h));
    }

    let window = wb
        .build(&event_loop)
        .expect("failed to build native GTK window");
    let vbox = window
        .default_vbox()
        .expect("tao GTK window is missing default vbox");

    let init_script = format!(
        "window.__CLEANPULSE_NATIVE__ = true; window.__CLEANPULSE_WINDOW_STATE__ = {{ mode: {:?}, always_on_top: {} }};",
        win_state.mode, win_state.always_on_top
    );

    let ipc_proxy = proxy.clone();
    let mut web_context = WebContext::new(Some(webview_data_dir));
    let webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_url(&format!("http://127.0.0.1:{}", port))
        // wry 0.47.2 passes RGBA bytes directly into gdk::RGBA::new(f64, ...) without /255.0;
        // (0, 0, 0, 1) renders true opaque black before CSS #0A0A0B paints, avoiding a white flash.
        .with_background_color((0, 0, 0, 1))
        .with_initialization_script(&init_script)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().to_string()));
        })
        .build_gtk(vbox)
        .expect("failed to initialize WebKitGTK 4.1 webview");

    // Graceful no-op tray notice on Hyprland/Omarchy (avoids crashing when no SNI daemon runs).
    append_diag_log(
        &diag_log,
        "[tray] Linux StatusNotifierItem tray disabled; closing window quits GUI cleanly (systemd service keeps running if active).",
    );

    let apply_mode = move |mode: &str,
                           win: &tao::window::Window,
                           wv: &wry::WebView,
                           st: &mut WindowState,
                           sp: &Path,
                           dlog: &Path| {
        let (w, h, _) = mode_logical_size(mode);
        let (min_w, min_h) = mode_min_logical_size(mode);
        st.mode = mode.to_string();

        if win.is_maximized() {
            win.set_maximized(false);
        }
        // Keep resizable=true on GTK3/Wayland so resizing in either direction is never blocked.
        win.set_resizable(true);
        if mode == "slim" {
            // Lower min_inner_size FIRST when shrinking so GTK3 doesn't clamp height above 96px.
            win.set_min_inner_size(Some(LogicalSize::new(min_w, min_h)));
            win.set_max_inner_size(Some(LogicalSize::new(w, h)));
        } else {
            // Clear max_inner_size FIRST when expanding so Expanded (920x560) / Pro (1040x680) aren't capped.
            win.set_max_inner_size(Option::<LogicalSize<f64>>::None);
            win.set_min_inner_size(Some(LogicalSize::new(min_w, min_h)));
        }
        win.set_inner_size(LogicalSize::new(w, h));

        save_window_state(sp, st);
        let actual = win.inner_size();
        append_diag_log(
            dlog,
            &format!(
                "[resize] mode={} req_logical={}x{} min={}x{} actual_inner={}x{}",
                mode, w, h, min_w, min_h, actual.width, actual.height
            ),
        );
        let _ = wv.evaluate_script(&format!("window.__cleanpulseSetMode?.({:?});", mode));
    };

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                save_window_state(&state_path, &win_state);
                kill_child_pg(&mut backend_guard.0);
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Moved(pos),
                ..
            } => {
                if pos.x >= -200 && pos.y >= -200 {
                    win_state.x = Some(pos.x);
                    win_state.y = Some(pos.y);
                }
            }
            Event::UserEvent(UserEvent::Ipc(raw)) => {
                append_diag_log(&diag_log, &format!("[ipc] recv: {}", raw));
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
                    match cmd {
                        "set_mode" | "set_window_mode" => {
                            if let Some(m) = val.get("mode").and_then(|v| v.as_str()) {
                                apply_mode(m, &window, &webview, &mut win_state, &state_path, &diag_log);
                            }
                        }
                        "set_always_on_top" => {
                            let on = val.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                            win_state.always_on_top = on;
                            window.set_always_on_top(on);
                            save_window_state(&state_path, &win_state);
                        }
                        "drag_window" => {
                            let _ = window.drag_window();
                        }
                        "minimize" => {
                            window.set_minimized(true);
                        }
                        "toggle_maximize" | "maximize" => {
                            window.set_maximized(!window.is_maximized());
                        }
                        "hide_to_tray" | "close" | "quit" => {
                            save_window_state(&state_path, &win_state);
                            kill_child_pg(&mut backend_guard.0);
                            *control_flow = ControlFlow::Exit;
                        }
                        "restore_proxy" => {
                            if backend_exe.is_file() {
                                let _ = Command::new(&backend_exe).arg("restore-proxy").spawn();
                            }
                        }
                        _ => {}
                    }
                }
            }
            Event::LoopDestroyed => {
                save_window_state(&state_path, &win_state);
                kill_child_pg(&mut backend_guard.0);
            }
            _ => {}
        }
    });
}
