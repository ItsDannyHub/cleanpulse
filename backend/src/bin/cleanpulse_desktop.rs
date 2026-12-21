#![cfg_attr(windows, windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn parse_arg_u16(args: &[String], flag: &str, default: u16) -> u16 {
    args.windows(2)
        .find(|w| w[0] == flag)
        .and_then(|w| w[1].parse::<u16>().ok())
        .unwrap_or(default)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WindowState {
    mode: String, // "expanded" | "slim" | "pro"
    x: Option<i32>,
    y: Option<i32>,
    always_on_top: bool,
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

fn mode_logical_size(mode: &str) -> (f64, f64, bool) {
    match mode {
        "slim" => (780.0, 96.0, false),
        "pro" => (1040.0, 680.0, true),
        _ => (920.0, 560.0, true),
    }
}

fn mode_min_logical_size(mode: &str) -> (f64, f64) {
    match mode {
        "slim" => (680.0, 88.0),
        "pro" => (840.0, 540.0),
        _ => (780.0, 480.0),
    }
}

fn append_diag_log(path: &Path, line: &str) {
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

fn load_window_state(path: &Path) -> WindowState {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_window_state(path: &Path, state: &WindowState) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(state) {
        let _ = std::fs::write(path, json);
    }
}

#[cfg(windows)]
fn app_main() {
    use std::net::{SocketAddr, TcpStream};
    use std::os::windows::process::CommandExt;
    use std::process::{Child, Command};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use tao::dpi::{LogicalSize, PhysicalPosition};
    use tao::event::{Event, StartCause, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
    use tao::platform::windows::WindowExtWindows;
    use tao::window::{Icon as TaoIcon, WindowBuilder};
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::{CreateMutexW, OpenProcess, PROCESS_ALL_ACCESS};
    use windows_sys::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
        GetClientRect, GetCursorPos, GetWindowLongPtrW, GetWindowRect, LoadIconW, LoadImageW,
        PostMessageW, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow,
        SetWindowLongPtrW, SetWindowPos, TrackPopupMenu, CREATESTRUCTW, GWLP_USERDATA,
        IDI_APPLICATION, IMAGE_ICON, LR_LOADFROMFILE, MF_CHECKED, MF_SEPARATOR, MF_STRING,
        MF_UNCHECKED, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, TPM_NONOTIFY,
        TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NCCREATE,
        WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
    };
    use wry::{WebContext, WebViewBuilder};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const WM_TRAYICON: u32 = WM_APP + 1;
    const CMD_SHOW: usize = 1001;
    const CMD_TOGGLE_SLIM: usize = 1002;
    const CMD_ALWAYS_ON_TOP: usize = 1003;
    const CMD_RESTORE_PROXY: usize = 1004;
    const CMD_QUIT: usize = 1005;

    #[derive(Debug, Clone)]
    enum UserEvent {
        Ipc(String),
        TrayMenu(&'static str),
        TrayClick,
    }

    struct TrayCtx {
        proxy: EventLoopProxy<UserEvent>,
        always_on_top: Arc<AtomicBool>,
        taskbar_created_msg: u32,
        nid: NOTIFYICONDATAW,
    }

    struct NativeTray {
        hwnd: HWND,
        nid: NOTIFYICONDATAW,
        ctx_ptr: *mut TrayCtx,
        added: bool,
    }

    impl NativeTray {
        fn remove(&mut self) {
            if self.added {
                unsafe {
                    Shell_NotifyIconW(NIM_DELETE, &self.nid);
                }
                self.added = false;
            }
            if !self.hwnd.is_null() {
                unsafe {
                    SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                    DestroyWindow(self.hwnd);
                }
                self.hwnd = null_mut();
            }
            if !self.ctx_ptr.is_null() {
                unsafe {
                    drop(Box::from_raw(self.ctx_ptr));
                }
                self.ctx_ptr = null_mut();
            }
        }
    }

    impl Drop for NativeTray {
        fn drop(&mut self) {
            self.remove();
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCCREATE {
            let cs = lparam as *const CREATESTRUCTW;
            if !cs.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
            }
            return 1;
        }

        let ctx_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayCtx;
        if !ctx_ptr.is_null() {
            let ctx = &*ctx_ptr;
            if msg == WM_TRAYICON {
                let mouse_msg = lparam as u32;
                if mouse_msg == WM_LBUTTONUP || mouse_msg == WM_LBUTTONDBLCLK {
                    let _ = ctx.proxy.send_event(UserEvent::TrayClick);
                    return 0;
                } else if mouse_msg == WM_RBUTTONUP {
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    let hmenu = CreatePopupMenu();
                    if !hmenu.is_null() {
                        let show_txt = to_wide("Show Window");
                        let slim_txt = to_wide("Toggle Slim Widget / Expanded");
                        let top_txt = to_wide("Always on Top");
                        let restore_txt = to_wide("Restore System Proxy (Emergency)");
                        let quit_txt = to_wide("Safe Quit CleanPulse");
                        let top_flags = MF_STRING
                            | if ctx.always_on_top.load(Ordering::Relaxed) {
                                MF_CHECKED
                            } else {
                                MF_UNCHECKED
                            };

                        AppendMenuW(hmenu, MF_STRING, CMD_SHOW, show_txt.as_ptr());
                        AppendMenuW(hmenu, MF_STRING, CMD_TOGGLE_SLIM, slim_txt.as_ptr());
                        AppendMenuW(hmenu, top_flags, CMD_ALWAYS_ON_TOP, top_txt.as_ptr());
                        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
                        AppendMenuW(hmenu, MF_STRING, CMD_RESTORE_PROXY, restore_txt.as_ptr());
                        AppendMenuW(hmenu, MF_STRING, CMD_QUIT, quit_txt.as_ptr());

                        let cmd = TrackPopupMenu(
                            hmenu,
                            TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            null(),
                        ) as usize;
                        DestroyMenu(hmenu);
                        PostMessageW(hwnd, WM_NULL, 0, 0);

                        let action = match cmd {
                            CMD_SHOW => Some("show"),
                            CMD_TOGGLE_SLIM => Some("toggle_slim"),
                            CMD_ALWAYS_ON_TOP => Some("always_on_top"),
                            CMD_RESTORE_PROXY => Some("restore_proxy"),
                            CMD_QUIT => Some("quit"),
                            _ => None,
                        };
                        if let Some(a) = action {
                            let _ = ctx.proxy.send_event(UserEvent::TrayMenu(a));
                        }
                    }
                    return 0;
                }
            } else if ctx.taskbar_created_msg != 0 && msg == ctx.taskbar_created_msg {
                Shell_NotifyIconW(NIM_ADD, &ctx.nid);
                return 0;
            }
        }

        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    fn create_native_tray(
        port: u16,
        exe_dir: &Path,
        runtime_dir: &Path,
        proxy: EventLoopProxy<UserEvent>,
        always_on_top: Arc<AtomicBool>,
    ) -> Option<NativeTray> {
        unsafe {
            let hinstance = GetModuleHandleW(null());
            let class_name = to_wide(&format!("CleanPulseTrayClass_{}", port));
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinstance,
                lpszClassName: class_name.as_ptr(),
                ..std::mem::zeroed()
            };
            let _ = RegisterClassW(&wc);

            let taskbar_msg_name = to_wide("TaskbarCreated");
            let taskbar_created_msg = RegisterWindowMessageW(taskbar_msg_name.as_ptr());

            let icon_candidates = [
                exe_dir.join("cleanpulse.ico"),
                exe_dir.join("..\\..\\..\\..\\assets\\cleanpulse.ico"),
            ];
            let mut hicon: windows_sys::Win32::UI::WindowsAndMessaging::HICON = null_mut();
            for cand in &icon_candidates {
                if cand.is_file() {
                    let wide_path = to_wide(&cand.to_string_lossy());
                    let loaded = LoadImageW(
                        null_mut(),
                        wide_path.as_ptr(),
                        IMAGE_ICON,
                        16,
                        16,
                        LR_LOADFROMFILE,
                    );
                    if !loaded.is_null() {
                        hicon = loaded as _;
                        break;
                    }
                }
            }
            if hicon.is_null() {
                hicon = LoadIconW(null_mut(), IDI_APPLICATION);
            }

            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.uID = port as u32;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAYICON;
            nid.hIcon = hicon;

            let tip = to_wide(&format!("CleanPulse — 127.0.0.1:{} (Safe Mode)", port));
            for (dst, src) in nid.szTip.iter_mut().take(127).zip(tip.iter()) {
                *dst = *src;
            }

            let ctx_ptr = Box::into_raw(Box::new(TrayCtx {
                proxy,
                always_on_top,
                taskbar_created_msg,
                nid,
            }));

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                ctx_ptr as _,
            );
            if hwnd.is_null() {
                let err = std::io::Error::last_os_error();
                drop(Box::from_raw(ctx_ptr));
                append_diag_log(
                    &runtime_dir.join("desktop-tray.log"),
                    &format!("Tray window creation failed: {}", err),
                );
                return None;
            }

            nid.hWnd = hwnd;
            (*ctx_ptr).nid = nid;

            let added = Shell_NotifyIconW(NIM_ADD, &nid) != 0;
            if !added {
                let err = std::io::Error::last_os_error();
                append_diag_log(
                    &runtime_dir.join("desktop-tray.log"),
                    &format!("Shell_NotifyIconW(NIM_ADD) failed: {}", err),
                );
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DestroyWindow(hwnd);
                drop(Box::from_raw(ctx_ptr));
                return None;
            }

            Some(NativeTray {
                hwnd,
                nid,
                ctx_ptr,
                added: true,
            })
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn make_emerald_rgba(size: u32) -> Vec<u8> {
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
                // Simple crisp green pulse line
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

    fn kill_child(child: &mut Option<Child>) {
        if let Some(mut c) = child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let port = parse_arg_u16(&args, "--port", 17777);
    let mixed_port = parse_arg_u16(&args, "--mixed-port", 10818);
    let smoke_resize = args.iter().any(|a| a == "--smoke-resize");

    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let exe_dir = exe_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("CleanPulse");
    let runtime_dir = data_dir.join("runtime");
    let _ = std::fs::create_dir_all(&runtime_dir);
    let panic_log_path = runtime_dir.join("desktop-error.log");
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::write(&panic_log_path, format!("{}\n", info));
    }));
    let state_path = runtime_dir.join("window-state.json");
    let webview_data_dir = runtime_dir.join("webview2-data");
    let _ = std::fs::create_dir_all(&webview_data_dir);

    // Per-port single-instance guard (keeps isolated port tests independent from user's 17777 app)
    let mutex = unsafe {
        let name = to_wide(&format!("Local\\CleanPulseDesktopSingleton_{}", port));
        let h = CreateMutexW(null(), 1, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !h.is_null() {
                CloseHandle(h);
            }
            return;
        }
        h
    };

    // Windows Job Object guarantees backend & all child processes exit when desktop app closes
    let job = unsafe {
        let j = CreateJobObjectW(null(), null());
        if !j.is_null() {
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                j,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
        }
        j
    };

    // Start sibling cleanpulse.exe silently in Safe Mode (no system proxy, no TUN, no live Windscribe)
    let backend_exe = exe_dir.join("cleanpulse.exe");
    let mut backend_child = Command::new(&backend_exe)
        .args([
            "serve",
            "--port",
            &port.to_string(),
            "--mixed-port",
            &mixed_port.to_string(),
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok();

    if let Some(ref c) = backend_child {
        unsafe {
            if !job.is_null() {
                let proc_h = OpenProcess(PROCESS_ALL_ACCESS, 0, c.id());
                if !proc_h.is_null() {
                    AssignProcessToJobObject(job, proc_h);
                    CloseHandle(proc_h);
                }
            }
        }
    }

    // Wait up to 6s for backend TCP listener
    let addr: SocketAddr = format!("127.0.0.1:{}", port).parse().unwrap();
    let deadline = Instant::now() + Duration::from_secs(6);
    while Instant::now() < deadline {
        if TcpStream::connect_timeout(&addr, Duration::from_millis(180)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    let mut win_state = if smoke_resize {
        WindowState::default()
    } else {
        load_window_state(&state_path)
    };
    let (init_w, init_h, init_resizable) = mode_logical_size(&win_state.mode);
    let (init_min_w, init_min_h) = mode_min_logical_size(&win_state.mode);
    let diag_log = runtime_dir.join("desktop-tray.log");

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let rgba = make_emerald_rgba(32);
    let tao_icon = TaoIcon::from_rgba(rgba, 32, 32).ok();

    let mut wb = WindowBuilder::new()
        .with_title("CleanPulse")
        .with_decorations(false)
        .with_resizable(init_resizable)
        .with_always_on_top(win_state.always_on_top)
        .with_min_inner_size(LogicalSize::new(init_min_w, init_min_h))
        .with_inner_size(LogicalSize::new(init_w, init_h))
        .with_window_icon(tao_icon);

    if let (Some(x), Some(y)) = (win_state.x, win_state.y) {
        if x >= -200 && y >= -200 && x < 7680 && y < 4320 {
            wb = wb.with_position(PhysicalPosition::new(x, y));
        }
    }

    let window = wb.build(&event_loop).expect("failed to build native window");

    let smoke_js = if smoke_resize {
        "if (window === window.top) { setTimeout(() => window.ipc?.postMessage(JSON.stringify({cmd:'set_mode',mode:'slim'})), 2500); setTimeout(() => window.ipc?.postMessage(JSON.stringify({cmd:'set_mode',mode:'expanded'})), 6000); }"
    } else {
        ""
    };
    let init_script = format!(
        "window.__CLEANPULSE_NATIVE__ = true; window.__CLEANPULSE_WINDOW_STATE__ = {{ mode: {:?}, always_on_top: {} }}; {}",
        win_state.mode, win_state.always_on_top, smoke_js
    );

    let ipc_proxy = proxy.clone();
    let mut web_context = WebContext::new(Some(webview_data_dir));
    let webview = WebViewBuilder::with_web_context(&mut web_context)
        .with_url(&format!("http://127.0.0.1:{}", port))
        .with_background_color((10, 10, 11, 255))
        .with_initialization_script(&init_script)
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.body().to_string()));
        })
        .build(&window)
        .expect("failed to initialize WebView2");

    // Direct Win32 System Tray (sets NOTIFYICONDATAW.cbSize properly)
    let always_on_top_flag = Arc::new(AtomicBool::new(win_state.always_on_top));
    let mut native_tray = create_native_tray(
        port,
        &exe_dir,
        &runtime_dir,
        proxy.clone(),
        always_on_top_flag.clone(),
    );
    let has_tray = native_tray.is_some();

    let sync_webview_bounds = |win: &tao::window::Window, wv: &wry::WebView| {
        let mut cr: RECT = unsafe { std::mem::zeroed() };
        let ok = unsafe { GetClientRect(win.hwnd() as HWND, &mut cr) };
        if ok != 0 {
            let cw = (cr.right - cr.left).max(1) as u32;
            let ch = (cr.bottom - cr.top).max(1) as u32;
            let _ = wv.set_bounds(wry::Rect {
                position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(0, 0)),
                size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(cw, ch)),
            });
        }
    };

    let resize_native_window =
        move |win: &tao::window::Window, wv: &wry::WebView, mode: &str, dlog: &Path| {
            let (w, h, resizable) = mode_logical_size(mode);
            let (min_w, min_h) = mode_min_logical_size(mode);
            if win.is_maximized() {
                win.set_maximized(false);
            }
            win.set_min_inner_size(Some(LogicalSize::new(min_w, min_h)));
            win.set_resizable(resizable);

            let scale = win.scale_factor();
            let phys_w = (w * scale).round() as i32;
            let phys_h = (h * scale).round() as i32;

            // Note: tao 0.30.8 has an algebraic bug in `set_inner_size` for undecorated windows
            // with shadow (`width = width + (left_b - right_b)` cancels out), so we always follow
            // with direct Win32 `SetWindowPos` and sync WebView2 bounds to the actual client rect.
            win.set_inner_size(LogicalSize::new(w, h));
            unsafe {
                SetWindowPos(
                    win.hwnd() as HWND,
                    null_mut(),
                    0,
                    0,
                    phys_w,
                    phys_h,
                    SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            sync_webview_bounds(win, wv);

            let actual_inner = win.inner_size();
            let mut wr: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetWindowRect(win.hwnd() as HWND, &mut wr) };
            let rw = wr.right - wr.left;
            let rh = wr.bottom - wr.top;
            append_diag_log(
                dlog,
                &format!(
                    "[resize] mode={} scale={:.2} req_logical={}x{} req_phys={}x{} actual_inner={}x{} actual_rect={}x{}",
                    mode, scale, w, h, phys_w, phys_h, actual_inner.width, actual_inner.height, rw, rh
                ),
            );
        };

    let apply_mode = move |mode: &str,
                           win: &tao::window::Window,
                           wv: &wry::WebView,
                           st: &mut WindowState,
                           sp: &Path,
                           dlog: &Path| {
        st.mode = mode.to_string();
        resize_native_window(win, wv, mode, dlog);
        if let Ok(pos) = win.outer_position() {
            st.x = Some(pos.x);
            st.y = Some(pos.y);
        }
        if !smoke_resize {
            save_window_state(sp, st);
        }
        let _ = wv.evaluate_script(&format!("window.__cleanpulseSetMode?.({:?});", mode));
    };

    // Enforce exact initial OS window & WebView2 size on startup (especially when restoring Slim mode)
    resize_native_window(&window, &webview, &win_state.mode, &diag_log);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if let Ok(pos) = window.outer_position() {
                    win_state.x = Some(pos.x);
                    win_state.y = Some(pos.y);
                    save_window_state(&state_path, &win_state);
                }
                if has_tray {
                    // Hide to tray instead of quitting so background proxy stays alive
                    window.set_visible(false);
                } else {
                    kill_child(&mut backend_child);
                    *control_flow = ControlFlow::Exit;
                }
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(new_size),
                ..
            } => {
                if new_size.width > 0 && new_size.height > 0 {
                    let _ = webview.set_bounds(wry::Rect {
                        position: wry::dpi::Position::Physical(wry::dpi::PhysicalPosition::new(0, 0)),
                        size: wry::dpi::Size::Physical(wry::dpi::PhysicalSize::new(
                            new_size.width,
                            new_size.height,
                        )),
                    });
                }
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
            Event::UserEvent(UserEvent::TrayClick) => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            Event::UserEvent(UserEvent::TrayMenu(id)) => match id {
                "show" => {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                }
                "toggle_slim" => {
                    let next = if win_state.mode == "slim" { "expanded" } else { "slim" };
                    apply_mode(next, &window, &webview, &mut win_state, &state_path, &diag_log);
                    window.set_visible(true);
                    window.set_focus();
                }
                "always_on_top" => {
                    win_state.always_on_top = !win_state.always_on_top;
                    always_on_top_flag.store(win_state.always_on_top, Ordering::Relaxed);
                    window.set_always_on_top(win_state.always_on_top);
                    save_window_state(&state_path, &win_state);
                    let _ = webview.evaluate_script(&format!(
                        "window.__cleanpulseSetTop?.({});",
                        win_state.always_on_top
                    ));
                }
                "restore_proxy" => {
                    if backend_exe.is_file() {
                        let _ = Command::new(&backend_exe)
                            .arg("restore-proxy")
                            .creation_flags(CREATE_NO_WINDOW)
                            .spawn();
                    }
                }
                "quit" => {
                    save_window_state(&state_path, &win_state);
                    kill_child(&mut backend_child);
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            },
            Event::UserEvent(UserEvent::Ipc(raw)) => {
                append_diag_log(&diag_log, &format!("[ipc] recv: {}", raw));
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
                    match cmd {
                        "set_mode" => {
                            if let Some(m) = val.get("mode").and_then(|v| v.as_str()) {
                                apply_mode(m, &window, &webview, &mut win_state, &state_path, &diag_log);
                            }
                        }
                        "set_always_on_top" => {
                            let on = val.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
                            win_state.always_on_top = on;
                            always_on_top_flag.store(on, Ordering::Relaxed);
                            window.set_always_on_top(on);
                            save_window_state(&state_path, &win_state);
                        }
                        "drag_window" => {
                            let _ = window.drag_window();
                        }
                        "minimize" => {
                            window.set_minimized(true);
                        }
                        "toggle_maximize" => {
                            window.set_maximized(!window.is_maximized());
                        }
                        "hide_to_tray" => {
                            save_window_state(&state_path, &win_state);
                            if has_tray {
                                window.set_visible(false);
                            } else {
                                window.set_minimized(true);
                            }
                        }
                        "restore_proxy" => {
                            if backend_exe.is_file() {
                                let _ = Command::new(&backend_exe)
                                    .arg("restore-proxy")
                                    .creation_flags(CREATE_NO_WINDOW)
                                    .spawn();
                            }
                        }
                        "quit" => {
                            save_window_state(&state_path, &win_state);
                            kill_child(&mut backend_child);
                            *control_flow = ControlFlow::Exit;
                        }
                        _ => {}
                    }
                }
            }
            Event::LoopDestroyed => {
                save_window_state(&state_path, &win_state);
                if let Some(ref mut tray) = native_tray {
                    tray.remove();
                }
                kill_child(&mut backend_child);
                unsafe {
                    if !job.is_null() {
                        CloseHandle(job);
                    }
                    if !mutex.is_null() {
                        CloseHandle(mutex);
                    }
                }
            }
            _ => {}
        }
    });
}

#[cfg(not(windows))]
fn app_main() {
    use std::process::Command;
    let args: Vec<String> = std::env::args().skip(1).collect();
    let port = parse_arg_u16(&args, "--port", 7777);
    let mixed_port = parse_arg_u16(&args, "--mixed-port", 10818);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let mut child = Command::new(exe_dir.join("cleanpulse"))
        .args([
            "serve",
            "--port",
            &port.to_string(),
            "--mixed-port",
            &mixed_port.to_string(),
        ])
        .spawn()
        .expect("failed to start cleanpulse");
    let _ = Command::new("xdg-open")
        .arg(format!("http://127.0.0.1:{}", port))
        .spawn();
    let _ = child.wait();
}

fn main() {
    app_main();
}
