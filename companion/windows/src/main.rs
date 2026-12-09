#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app {
    use eframe::egui;
    use std::{
        os::windows::process::CommandExt,
        path::PathBuf,
        process::Command,
        sync::mpsc::{self, Receiver, Sender},
        thread,
    };
    use videodownloadest_companion_core::{prepare_windows, SetupPaths, Update};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn open_chrome_extensions() -> Result<(), String> {
        super::browser::open_extensions()
    }

    struct App {
        paths: SetupPaths,
        status: String,
        detail: String,
        download: Option<String>,
        progress: Option<f32>,
        busy: bool,
        failed: bool,
        result: Option<Receiver<Result<videodownloadest_companion_core::SetupResult, String>>>,
        updates: Receiver<Update>,
        tx: Sender<Update>,
        version: String,
        about: bool,
    }

    impl App {
        fn new(version: String) -> Self {
            let local = std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let profile = std::env::var_os("USERPROFILE")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."));
            let (tx, updates) = mpsc::channel();
            let mut app = Self {
                paths: SetupPaths::windows(&local, &profile),
                status: "Preparing capture host…".into(),
                detail: "Preparing the local capture host for Chrome.".into(),
                download: None,
                progress: None,
                busy: true,
                failed: false,
                result: None,
                updates,
                tx,
                version,
                about: false,
            };
            app.start();
            app
        }
        fn start(&mut self) {
            let paths = self.paths.clone();
            let (tx, rx) = mpsc::channel();
            self.result = Some(rx);
            let updates = self.tx.clone();
            thread::spawn(move || {
                let result = prepare_windows(&paths, &mut |u| {
                    let _ = updates.send(u);
                });
                let _ = tx.send(result);
            });
        }
        fn open(path: &std::path::Path) {
            let _ = Command::new("explorer.exe").arg(path).spawn();
        }
        fn clipboard(&mut self) {
            let result = Command::new("powershell.exe")
                .args(["-NoProfile", "-Command", "Set-Clipboard -Value $input"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(std::process::Stdio::piped())
                .spawn();
            match result {
                Ok(mut child) => {
                    use std::io::Write;
                    if let Some(stdin) = child.stdin.as_mut() {
                        let _ = stdin.write_all(self.paths.extension.to_string_lossy().as_bytes());
                    }
                    if child.wait().is_ok_and(|s| s.success()) {
                        self.status = "Extension path copied".into();
                        self.detail = "Paste it into Chrome’s Load unpacked folder picker.".into();
                    } else {
                        self.detail = "Could not copy the extension path to the clipboard.".into();
                    }
                }
                Err(_) => self.detail = "Could not open the Windows clipboard helper.".into(),
            }
        }
        fn poll(&mut self, ctx: &egui::Context) {
            while let Ok(u) = self.updates.try_recv() {
                self.status = u.status;
                self.detail = u.detail;
                self.download = u.download;
                self.progress = u.progress;
            }
            if let Some(rx) = &self.result {
                if let Ok(done) = rx.try_recv() {
                    self.result = None;
                    self.busy = false;
                    self.download = None;
                    self.progress = None;
                    match done {
                        Ok(x) => {
                            self.failed = false;
                            self.status = "Ready to capture".into();
                            self.detail=format!("{}Load or reload the extension, then reload the player page. You can close this app; Chrome starts the capture host when needed.\n\nNode.js {} · FFmpeg {}",x.note.map(|n|format!("{n} ")).unwrap_or_default(),x.node_version,x.ffmpeg_version);
                        }
                        Err(e) => {
                            self.failed = true;
                            self.status = "Could not prepare the capture host".into();
                            self.detail=format!("{e}\n\nCheck your internet connection, then retry setup. Open the capture logs for details.");
                        }
                    }
                }
            }
            if self.busy {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
            }
        }
    }

    impl eframe::App for App {
        fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
            self.poll(ctx);
            egui::TopBottomPanel::top("menu").show(ctx, |ui| {
                ui.menu_button("Help", |ui| {
                    if ui.button("About Video Downloadest…").clicked() {
                        self.about = true;
                        ui.close_menu();
                    }
                });
            });
            if self.about {
                egui::Window::new("About Video Downloadest")
                    .collapsible(false)
                    .resizable(false)
                    .show(ctx, |ui| {
                        ui.heading("Video Downloadest");
                        ui.label(format!("Version {}", self.version));
                        if ui.button("Close").clicked() {
                            self.about = false;
                        }
                    });
            }
            egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(14.0); ui.heading("Video Downloadest");
            ui.horizontal(|ui| { let (icon,color)=if self.failed { ("⚠️",egui::Color32::YELLOW) } else if self.busy { ("🔄",egui::Color32::LIGHT_BLUE) } else { ("✅",egui::Color32::LIGHT_GREEN) }; ui.label(egui::RichText::new(icon).size(22.0).color(color)); ui.label(egui::RichText::new(&self.status).strong().size(16.0)); });
            ui.label(&self.detail); if let Some(label)=&self.download { ui.add_space(4.0); ui.label(label); } if let Some(p)=self.progress { ui.add(egui::ProgressBar::new(p).show_percentage()); }
            ui.separator(); ui.heading("Add the extension to Chrome"); ui.label("1. Copy the extension folder path below.\n2. Open chrome://extensions in Chrome and turn on Developer mode.\n3. Choose Load unpacked, paste the path, then select the folder."); ui.monospace(self.paths.extension.display().to_string());
            ui.horizontal(|ui| { if ui.button("Open Chrome extensions").clicked() { if let Err(error) = open_chrome_extensions() { self.status = "Could not open Chrome extensions".into(); self.detail = error; } } if ui.button("Show extension folder").clicked() { Self::open(&self.paths.extension); } if ui.button("Copy folder path").clicked() { self.clipboard(); } });
            ui.label("Chrome asks you to approve this local extension. This app does not change browser settings for you."); ui.separator(); ui.heading("Saved videos"); ui.monospace(self.paths.captures.display().to_string()); if ui.button("Open saved videos").clicked() { Self::open(&self.paths.captures); }
            ui.label("Node.js and FFmpeg are downloaded and updated by this app."); ui.horizontal(|ui| { if ui.button("Open capture logs").clicked() { Self::open(self.paths.logs.parent().unwrap_or(&self.paths.logs)); } if self.failed && !self.busy && ui.button("Retry setup").clicked() { self.busy=true; self.failed=false; self.start(); } });
        });
        }
    }

    pub fn run() -> eframe::Result {
        let version = option_env!("APP_VERSION").unwrap_or("0.1.0").to_string();
        eframe::run_native(
            "Video Downloadest",
            eframe::NativeOptions {
                renderer: eframe::Renderer::Wgpu,
                viewport: egui::ViewportBuilder::default()
                    .with_inner_size([570.0, 650.0])
                    .with_min_inner_size([520.0, 600.0]),
                ..Default::default()
            },
            Box::new(move |_| Ok(Box::new(App::new(version)))),
        )
    }
}

#[cfg(windows)]
mod fallback {
    use std::{
        ffi::OsStr,
        os::windows::ffi::OsStrExt,
        os::windows::process::CommandExt,
        path::PathBuf,
        process::Command,
        ptr,
        sync::mpsc::{self, Receiver, Sender},
        thread,
    };
    use videodownloadest_companion_core::{prepare_windows, SetupPaths, Update};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    use windows_sys::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        Graphics::Gdi::{
            GetStockObject, SetBkMode, SetTextColor, UpdateWindow, DEFAULT_GUI_FONT, HDC,
            NULL_BRUSH, TRANSPARENT,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::Input::KeyboardAndMouse::EnableWindow,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, GetWindowLongPtrW,
            KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW, SendMessageW, SetTimer,
            SetWindowLongPtrW, SetWindowTextW, ShowWindow, TranslateMessage, CS_HREDRAW,
            CS_VREDRAW, CW_USEDEFAULT, GWLP_USERDATA, HMENU, IDC_ARROW, MSG, SW_SHOW, WM_COMMAND,
            WM_CREATE, WM_CTLCOLORSTATIC, WM_DESTROY, WM_NCCREATE, WM_SETFONT, WM_TIMER, WNDCLASSW,
            WS_CAPTION, WS_CHILD, WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
        },
    };

    const STATUS: isize = 1001;
    const DETAIL: isize = 1002;
    const EXT_PATH: isize = 1003;
    const CAPTURE_PATH: isize = 1004;
    const OPEN_EXT: usize = 2001;
    const OPEN_CAPTURES: usize = 2002;
    const COPY_PATH: usize = 2003;
    const RETRY: usize = 2004;
    const TIMER: usize = 1;

    struct State {
        paths: SetupPaths,
        status: String,
        detail: String,
        updates: Receiver<Update>,
        tx: Sender<Update>,
        result: Option<Receiver<Result<videodownloadest_companion_core::SetupResult, String>>>,
        busy: bool,
        failed: bool,
        status_hwnd: HWND,
        detail_hwnd: HWND,
        retry_hwnd: HWND,
    }

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }
    fn text(s: &str) -> Vec<u16> {
        wide(OsStr::new(s))
    }

    fn start(state: &mut State) {
        let paths = state.paths.clone();
        let (tx, rx) = mpsc::channel();
        state.result = Some(rx);
        let updates = state.tx.clone();
        state.busy = true;
        state.failed = false;
        state.status = "Preparing capture host…".into();
        state.detail = "Preparing the local capture host for Chrome.".into();
        thread::spawn(move || {
            let result = prepare_windows(&paths, &mut |update| {
                let _ = updates.send(update);
            });
            let _ = tx.send(result);
        });
    }

    unsafe fn child(
        parent: HWND,
        class: &str,
        label: &str,
        id: isize,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    ) -> HWND {
        let class = text(class);
        let label = text(label);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            x,
            y,
            w,
            h,
            parent,
            id as HMENU,
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        );
        SendMessageW(
            hwnd,
            WM_SETFONT,
            GetStockObject(DEFAULT_GUI_FONT) as usize,
            1,
        );
        hwnd
    }

    unsafe extern "system" fn window_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCCREATE {
            let create =
                &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let data = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
        match msg {
            WM_CTLCOLORSTATIC => {
                SetBkMode(wparam as HDC, TRANSPARENT as i32);
                SetTextColor(wparam as HDC, 0x002D2824);
                GetStockObject(NULL_BRUSH) as LRESULT
            }
            WM_CREATE => {
                child(hwnd, "STATIC", "Video Downloadest", 0, 18, 14, 500, 28);
                let status = child(
                    hwnd,
                    "STATIC",
                    "Preparing capture host…",
                    STATUS as isize,
                    18,
                    50,
                    530,
                    24,
                );
                let detail = child(
                    hwnd,
                    "STATIC",
                    "Preparing the local capture host for Chrome.",
                    DETAIL as isize,
                    18,
                    78,
                    530,
                    70,
                );
                child(hwnd, "STATIC", "Extension folder", 0, 18, 158, 530, 20);
                let ext_path = child(hwnd, "STATIC", "", EXT_PATH, 18, 180, 530, 40);
                child(
                    hwnd,
                    "BUTTON",
                    "Open Chrome extensions",
                    OPEN_EXT as isize,
                    18,
                    226,
                    180,
                    28,
                );
                child(
                    hwnd,
                    "BUTTON",
                    "Show extension folder",
                    OPEN_EXT as isize + 10,
                    204,
                    226,
                    180,
                    28,
                );
                child(
                    hwnd,
                    "BUTTON",
                    "Copy folder path",
                    COPY_PATH as isize,
                    390,
                    226,
                    150,
                    28,
                );
                child(hwnd, "STATIC", "Saved videos", 0, 18, 270, 530, 20);
                let capture_path = child(hwnd, "STATIC", "", CAPTURE_PATH, 18, 292, 530, 40);
                child(
                    hwnd,
                    "BUTTON",
                    "Open saved videos",
                    OPEN_CAPTURES as isize,
                    18,
                    338,
                    180,
                    28,
                );
                child(hwnd, "BUTTON", "Open capture logs", 2010, 204, 338, 180, 28);
                let retry = child(
                    hwnd,
                    "BUTTON",
                    "Retry setup",
                    RETRY as isize,
                    390,
                    338,
                    150,
                    28,
                );
                let _ = (status, detail);
                if !data.is_null() {
                    (*data).status_hwnd = status;
                    (*data).detail_hwnd = detail;
                    (*data).retry_hwnd = retry;
                    let ext = text(&(*data).paths.extension.display().to_string());
                    let captures = text(&(*data).paths.captures.display().to_string());
                    SetWindowTextW(ext_path, ext.as_ptr());
                    SetWindowTextW(capture_path, captures.as_ptr());
                    start(&mut *data);
                }
                SetTimer(hwnd, TIMER, 150, None);
                0
            }
            WM_TIMER if !data.is_null() => {
                let state = &mut *data;
                while let Ok(update) = state.updates.try_recv() {
                    state.status = update.status;
                    state.detail = update.detail;
                }
                if let Some(rx) = &state.result {
                    if let Ok(result) = rx.try_recv() {
                        state.result = None;
                        state.busy = false;
                        match result {
                            Ok(info) => {
                                state.failed = false;
                                state.status = "Ready to capture".into();
                                state.detail = format!("{}Load or reload the extension, then reload the player page. Chrome starts the capture host when needed.\nNode.js {} · FFmpeg {}", info.note.map(|n| format!("{n} ")).unwrap_or_default(), info.node_version, info.ffmpeg_version);
                            }
                            Err(error) => {
                                state.failed = true;
                                state.status = "Could not prepare the capture host".into();
                                state.detail = format!("{error}\nCheck your connection, then retry setup. Open capture logs for details.");
                            }
                        }
                    }
                }
                let status = text(&state.status);
                let detail = text(&state.detail);
                SetWindowTextW(state.status_hwnd, status.as_ptr());
                SetWindowTextW(state.detail_hwnd, detail.as_ptr());
                EnableWindow(state.retry_hwnd, (!state.busy && state.failed) as i32);
                0
            }
            WM_COMMAND if !data.is_null() => {
                let id = (wparam & 0xffff) as usize;
                let state = &mut *data;
                match id {
                    OPEN_EXT => {
                        if let Err(error) = super::browser::open_extensions() {
                            state.status = "Could not open Chrome extensions".into();
                            state.detail = error;
                        }
                    }
                    x if x == OPEN_EXT + 10 => {
                        let _ = Command::new("explorer.exe")
                            .arg(&state.paths.extension)
                            .spawn();
                    }
                    OPEN_CAPTURES => {
                        let _ = Command::new("explorer.exe")
                            .arg(&state.paths.captures)
                            .spawn();
                    }
                    COPY_PATH => {
                        let result = Command::new("powershell.exe")
                            .args(["-NoProfile", "-Command", "Set-Clipboard -Value $input"])
                            .creation_flags(CREATE_NO_WINDOW)
                            .stdin(std::process::Stdio::piped())
                            .spawn();
                        if let Ok(mut child) = result {
                            use std::io::Write;
                            if let Some(stdin) = child.stdin.as_mut() {
                                let _ = stdin
                                    .write_all(state.paths.extension.to_string_lossy().as_bytes());
                            }
                            if child.wait().is_ok_and(|status| status.success()) {
                                state.status = "Extension path copied".into();
                                state.detail =
                                    "Paste it into Chrome’s Load unpacked folder picker.".into();
                            } else {
                                state.detail = "Could not copy the extension folder path.".into();
                            }
                        } else {
                            state.detail = "Could not start the Windows clipboard helper.".into();
                        }
                    }
                    2010 => {
                        let _ = Command::new("explorer.exe")
                            .arg(state.paths.logs.parent().unwrap_or(&state.paths.logs))
                            .spawn();
                    }
                    x if x == RETRY && !state.busy => start(state),
                    _ => {}
                }
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    pub fn run() -> Result<(), String> {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let profile = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let (tx, updates) = mpsc::channel();
        let mut state = Box::new(State {
            paths: SetupPaths::windows(&local, &profile),
            status: String::new(),
            detail: String::new(),
            updates,
            tx,
            result: None,
            busy: false,
            failed: false,
            status_hwnd: ptr::null_mut(),
            detail_hwnd: ptr::null_mut(),
            retry_hwnd: ptr::null_mut(),
        });
        unsafe {
            let instance = GetModuleHandleW(ptr::null());
            let class = text("VideoDownloadestFallback");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: class.as_ptr(),
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(windows_sys::Win32::Graphics::Gdi::WHITE_BRUSH) as _,
                ..std::mem::zeroed()
            };
            if RegisterClassW(&wc) == 0 {
                return Err("Could not register the native window class".into());
            }
            let title = text("Video Downloadest");
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                title.as_ptr(),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                590,
                430,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                &mut *state as *mut State as *mut _,
            );
            if hwnd.is_null() {
                return Err("Could not open the native companion window".into());
            }
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = app::run() {
        if let Err(fallback_error) = fallback::run() {
            let message =
                format!("The companion could not open its window.\n\n{error}\n{fallback_error}");
            let wide: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
            let title: Vec<u16> = "Video Downloadest".encode_utf16().chain(Some(0)).collect();
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
                    std::ptr::null_mut(),
                    wide.as_ptr(),
                    title.as_ptr(),
                    windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR
                        | windows_sys::Win32::UI::WindowsAndMessaging::MB_OK,
                );
            }
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
mod browser {
    use std::{env, path::PathBuf, process::Command};

    pub fn open_extensions() -> Result<(), String> {
        let mut candidates = Vec::new();
        for key in [
            "LOCALAPPDATA",
            "PROGRAMFILES",
            "PROGRAMFILES(X86)",
            "ProgramW6432",
        ] {
            if let Some(root) = env::var_os(key) {
                candidates.push(PathBuf::from(root).join("Google/Chrome/Application/chrome.exe"));
            }
        }
        candidates.push(PathBuf::from(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        ));
        candidates.push(PathBuf::from(
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ));
        if let Some(chrome) = candidates.into_iter().find(|path| path.is_file()) {
            Command::new(chrome)
                .arg("chrome://extensions/")
                .spawn()
                .map(|_| ())
                .map_err(|error| format!("Chrome could not be started: {error}"))
        } else {
            Err("Google Chrome was not found. Open Chrome, then enter chrome://extensions in its address bar.".into())
        }
    }
}

#[cfg(not(windows))]
fn main() {}
