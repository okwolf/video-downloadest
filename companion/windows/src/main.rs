#[cfg(windows)]
mod app {
    use eframe::egui;
    use std::{
        path::PathBuf,
        process::Command,
        sync::mpsc::{self, Receiver, Sender},
        thread,
    };
    use videodownloadest_companion_core::{prepare_windows, SetupPaths, Update};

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
            ui.horizontal(|ui| { if ui.button("Open Chrome extensions").clicked() { let _=Command::new("cmd").args(["/C","start","","chrome://extensions/"]).spawn(); } if ui.button("Show extension folder").clicked() { Self::open(&self.paths.extension); } if ui.button("Copy folder path").clicked() { self.clipboard(); } });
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
fn main() -> eframe::Result {
    app::run()
}

#[cfg(not(windows))]
fn main() {}
