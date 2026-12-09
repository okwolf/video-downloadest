use eframe::egui;
use std::{
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};
use videodownloadest_companion_core::{prepare_macos, resource_root, SetupPaths, Update};

const TEXT: egui::Color32 = egui::Color32::from_rgb(226, 226, 226);
const MUTED: egui::Color32 = egui::Color32::from_rgb(164, 164, 164);
const PANEL: egui::Color32 = egui::Color32::from_rgb(36, 36, 36);
const DIVIDER: egui::Color32 = egui::Color32::from_rgb(72, 72, 72);
const BUTTON: egui::Color32 = egui::Color32::from_rgb(86, 86, 86);

struct App {
    paths: SetupPaths,
    status: String,
    detail: String,
    download: Option<String>,
    progress: Option<f32>,
    busy: bool,
    failed: bool,
    rx: Option<Receiver<Result<videodownloadest_companion_core::SetupResult, String>>>,
    tx: Sender<Update>,
    updates: Receiver<Update>,
    system_fonts_loaded: bool,
}

impl App {
    fn new() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/Users"));
        let paths = SetupPaths::macos(&home);
        let (tx, updates) = mpsc::channel();
        let (result_tx, rx) = mpsc::channel();
        let mut app = Self {
            paths,
            status: "Preparing Native Messaging host…".into(),
            detail: "Preparing the local capture host for Chrome.".into(),
            download: None,
            progress: None,
            busy: true,
            failed: false,
            rx: Some(rx),
            tx,
            updates,
            system_fonts_loaded: false,
        };
        app.start(result_tx);
        app
    }
    fn start(
        &mut self,
        result_tx: Sender<Result<videodownloadest_companion_core::SetupResult, String>>,
    ) {
        let paths = self.paths.clone();
        let root = resource_root();
        let host_dir = if root.join("NativeHost").is_dir() {
            root.join("NativeHost")
        } else {
            root.join("native-host")
        };
        let updates = self.tx.clone();
        thread::spawn(move || {
            let launcher = host_dir.join("native-host-launcher.sh");
            let script = host_dir.join("native-host.js");
            let result = prepare_macos(&paths, &launcher, &script, &mut |u| {
                let _ = updates.send(u);
            });
            let _ = result_tx.send(result);
        });
    }
    fn retry(&mut self) {
        if self.busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.busy = true;
        self.failed = false;
        self.status = "Checking for the latest Node.js LTS…".into();
        self.detail = "Connecting to the official Node.js release service.".into();
        self.start(tx);
    }
    fn open(path: &std::path::Path) {
        let _ = Command::new("open").arg(path).spawn();
    }
    fn button(ui: &mut egui::Ui, text: &str, path: &std::path::Path) {
        if ui.button(text).clicked() {
            Self::open(path);
        }
    }
    fn copy_extension(&mut self) {
        let mut child = match Command::new("pbcopy")
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(_) => {
                self.detail = "Could not open the macOS clipboard.".into();
                return;
            }
        };
        use std::io::Write;
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = stdin.write_all(self.paths.extension.to_string_lossy().as_bytes());
        }
        if child.wait().is_ok_and(|s| s.success()) {
            self.status = "Extension path copied".into();
            self.detail = "Paste it into Chrome’s Load unpacked folder picker.".into();
        }
    }
    fn poll(&mut self, ctx: &egui::Context) {
        while let Ok(update) = self.updates.try_recv() {
            self.status = update.status;
            self.detail = update.detail;
            self.download = update.download;
            self.progress = update.progress;
        }
        if let Some(rx) = self.rx.as_ref() {
            if let Ok(result) = rx.try_recv() {
                self.rx = None;
                self.busy = false;
                self.download = None;
                self.progress = None;
                match result {
                    Ok(done) => {
                        self.failed = false;
                        self.status = "Native Messaging host is ready".into();
                        self.detail=format!("{}Chrome launches the host when the extension connects. Captures are saved to {}. Node.js {} and FFmpeg {} are managed by this app.",done.note.map(|n|format!("{n} ")).unwrap_or_default(),self.paths.captures.display(),done.node_version,done.ffmpeg_version);
                    }
                    Err(e) => {
                        self.failed = true;
                        self.status = "Could not prepare Node.js or FFmpeg".into();
                        self.detail=format!("{e}\n\nCheck your internet connection, then choose Prepare host to retry. Open the host logs for details.");
                    }
                }
            }
        }
        if self.busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    fn open_chrome_extensions() {
        let _ = Command::new("open")
            .args(["-a", "Google Chrome", "chrome://extensions"])
            .spawn();
    }

    fn load_system_fonts(&mut self, ctx: &egui::Context) {
        if self.system_fonts_loaded {
            return;
        }

        let font_data = [
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
        ]
        .into_iter()
        .find_map(|path| std::fs::read(path).ok())
        .expect("macOS system UI font is unavailable");
        let mut fonts = egui::FontDefinitions::empty();
        fonts.font_data.insert(
            "macOS-system".into(),
            std::sync::Arc::new(egui::FontData::from_owned(font_data)),
        );
        fonts.font_data.insert(
            "NotoEmoji-Regular".into(),
            std::sync::Arc::new(egui::FontData::from_static(
                epaint_default_fonts::NOTO_EMOJI_REGULAR,
            )),
        );
        fonts.families.insert(
            egui::FontFamily::Proportional,
            vec!["macOS-system".into(), "NotoEmoji-Regular".into()],
        );
        fonts
            .families
            .insert(egui::FontFamily::Monospace, vec!["macOS-system".into()]);
        ctx.set_fonts(fonts);
        self.system_fonts_loaded = true;
    }
}

fn apply_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = PANEL;
    style.visuals.window_fill = PANEL;
    style.visuals.window_stroke.color = DIVIDER;
    style.visuals.extreme_bg_color = egui::Color32::from_rgb(28, 28, 28);
    style.visuals.faint_bg_color = egui::Color32::from_rgb(48, 48, 48);
    style.visuals.widgets.noninteractive.fg_stroke.color = TEXT;
    style.visuals.widgets.inactive.fg_stroke.color = TEXT;
    style.visuals.widgets.inactive.bg_fill = BUTTON;
    style.visuals.widgets.inactive.bg_stroke.color = egui::Color32::from_rgb(100, 100, 100);
    style.visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
    style.visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(108, 108, 108);
    style.visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;
    style.visuals.widgets.active.bg_fill = egui::Color32::from_rgb(72, 72, 72);
    style.visuals.selection.bg_fill = egui::Color32::from_rgb(72, 105, 82);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(9.0, 4.0);
    style.text_styles.insert(
        egui::TextStyle::Body,
        egui::FontId::new(14.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Button,
        egui::FontId::new(13.5, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Heading,
        egui::FontId::new(18.0, egui::FontFamily::Proportional),
    );
    style.text_styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new(11.5, egui::FontFamily::Proportional),
    );
    ctx.set_style(style);
}

fn status_icon(ui: &mut egui::Ui, busy: bool, failed: bool) {
    let (emoji, color) = status_emoji(busy, failed);
    ui.label(egui::RichText::new(emoji).size(28.0).color(color));
}

fn status_emoji(busy: bool, failed: bool) -> (&'static str, egui::Color32) {
    if failed {
        ("⚠️", egui::Color32::from_rgb(255, 190, 64))
    } else if busy {
        ("🔄", egui::Color32::from_rgb(80, 160, 255))
    } else {
        ("✅", egui::Color32::from_rgb(80, 210, 105))
    }
}

fn setup_step(ui: &mut egui::Ui, number: &str, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(17.0, 17.0), egui::Sense::hover());
        ui.painter().circle_filled(rect.center(), 8.5, TEXT);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            number,
            egui::FontId::proportional(10.0),
            PANEL,
        );
        ui.label(text);
    });
}

fn muted_label(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(MUTED));
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.load_system_fonts(ctx);
        self.poll(ctx);
        apply_style(ctx);
        egui::CentralPanel::default()
            .frame(egui::Frame {
                fill: PANEL,
                inner_margin: egui::Margin::same(27),
                ..Default::default()
            })
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        status_icon(ui, self.busy, self.failed);
                        ui.add_space(5.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new("Video Downloadest")
                                    .size(18.0)
                                    .strong()
                                    .color(TEXT),
                            );
                            ui.label(
                                egui::RichText::new(&self.status)
                                    .size(14.0)
                                    .strong()
                                    .color(TEXT),
                            );
                        });
                    });

                    ui.add_space(17.0);
                    ui.label(
                        egui::RichText::new(&self.detail)
                            .size(13.5)
                            .color(MUTED),
                    );
                    if let Some(label) = &self.download {
                        ui.add_space(7.0);
                        ui.label(egui::RichText::new(format!("Downloading {label}" )).size(12.0).color(MUTED));
                        ui.add(
                            egui::ProgressBar::new(self.progress.unwrap_or(0.0))
                                .show_percentage(),
                        );
                    }

                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("Add the extension to Chrome")
                            .size(14.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.add_space(3.0);
                    setup_step(ui, "1", "Copy the extension path with the button below.");
                    setup_step(
                        ui,
                        "2",
                        "Open chrome://extensions in Chrome and turn on Developer mode.",
                    );
                    setup_step(
                        ui,
                        "3",
                        "Choose Load unpacked. In the picker, press / and paste the copied path.",
                    );
                    setup_step(ui, "4", "Press Return, then choose Select.");
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(self.paths.extension.display().to_string())
                            .size(11.5)
                            .strong()
                            .color(MUTED),
                    );
                    ui.add_space(1.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Open Chrome extensions").clicked() {
                            App::open_chrome_extensions();
                        }
                        App::button(ui, "Show extension folder", &self.paths.extension);
                        if ui.button("Copy folder path").clicked() {
                            self.copy_extension();
                        }
                    });
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new("Chrome asks you to approve this local extension. This app does not change browser settings for you.")
                            .size(11.5)
                            .color(MUTED),
                    );

                    ui.add_space(16.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new("Saved videos").size(14.0).strong().color(TEXT));
                            ui.label(
                                egui::RichText::new(self.paths.captures.display().to_string())
                                    .size(11.5)
                                    .strong()
                                    .color(MUTED),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            App::button(ui, "Open folder", &self.paths.captures);
                        });
                    });
                    ui.add_space(16.0);
                    muted_label(ui, "The Native Messaging host uses managed Node.js and FFmpeg runtimes.");
                    ui.add_space(11.0);
                    ui.horizontal(|ui| {
                        App::button(ui, "Open host logs", &self.paths.logs);
                        if (self.failed
                            || (!self.busy && self.status != "Native Messaging host is ready"))
                            && ui.button("Prepare host").clicked()
                        {
                            self.retry();
                        }
                    });
                    if self.busy {
                        ui.add_space(7.0);
                        ui.horizontal(|ui| {
                            ui.spinner();
                            muted_label(ui, "An internet connection is needed to download or update runtimes.");
                        });
                    }
                    ui.add_space(8.0);
                    });
            });
    }
}

fn main() -> eframe::Result {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(resources) = exe
            .parent()
            .and_then(|p| p.parent())
            .map(|p| p.join("Resources"))
        {
            if resources.is_dir() {
                std::env::set_var("VIDEO_DOWNLOADEST_RESOURCES", resources);
            }
        }
    }
    let icon = std::fs::read(resource_root().join("AppIcon.png"))
        .ok()
        .and_then(|bytes| eframe::icon_data::from_png_bytes(&bytes).ok());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 600.0])
            .with_min_inner_size([560.0, 520.0])
            .with_icon(std::sync::Arc::new(icon.unwrap_or_default())),
        ..Default::default()
    };
    eframe::run_native(
        "Video Downloadest",
        options,
        Box::new(|_| Ok(Box::new(App::new()))),
    )
}

#[cfg(test)]
mod tests {
    use super::{status_emoji, App};
    use eframe::egui::{Color32, Context};
    use std::{
        path::Path,
        sync::mpsc::{self, Sender},
    };
    use videodownloadest_companion_core::{SetupPaths, SetupResult, Update};

    fn test_app() -> (App, Sender<Result<SetupResult, String>>, Sender<Update>) {
        let (result_tx, rx) = mpsc::channel();
        let (tx, updates) = mpsc::channel();
        let app = App {
            paths: SetupPaths::macos(Path::new("/Users/example")),
            status: "Preparing Native Messaging host…".into(),
            detail: "Preparing the local capture host for Chrome.".into(),
            download: None,
            progress: None,
            busy: true,
            failed: false,
            rx: Some(rx),
            tx: tx.clone(),
            updates,
            system_fonts_loaded: true,
        };
        (app, result_tx, tx)
    }

    #[test]
    fn ready_busy_and_failed_states_have_distinct_icons_and_colors() {
        let (ready_icon, ready_color) = status_emoji(false, false);
        let (busy_icon, busy_color) = status_emoji(true, false);
        let (failed_icon, failed_color) = status_emoji(false, true);
        let (failed_busy_icon, failed_busy_color) = status_emoji(true, true);

        assert_eq!(ready_icon, "✅");
        assert_eq!(busy_icon, "🔄");
        assert_eq!(failed_icon, "⚠️");
        assert_eq!(ready_color, Color32::from_rgb(80, 210, 105));
        assert_eq!(busy_color, Color32::from_rgb(80, 160, 255));
        assert_eq!(failed_color, Color32::from_rgb(255, 190, 64));
        assert_eq!(failed_busy_icon, "⚠️");
        assert_eq!(failed_busy_color, failed_color);
        assert_ne!(ready_color, busy_color);
    }

    #[test]
    fn poll_applies_download_progress_to_the_visible_state() {
        let (mut app, _result_tx, update_tx) = test_app();
        update_tx
            .send(Update {
                status: "Downloading Node.js v24.11.1 LTS…".into(),
                detail: "Downloading and verifying the runtime.".into(),
                download: Some("Node.js v24.11.1 LTS".into()),
                progress: Some(0.375),
            })
            .unwrap();

        app.poll(&Context::default());

        assert_eq!(app.status, "Downloading Node.js v24.11.1 LTS…");
        assert_eq!(app.detail, "Downloading and verifying the runtime.");
        assert_eq!(app.download.as_deref(), Some("Node.js v24.11.1 LTS"));
        assert_eq!(app.progress, Some(0.375));
        assert!(app.busy);
        assert!(!app.failed);
    }

    #[test]
    fn poll_marks_success_ready_and_includes_runtime_versions_and_note() {
        let (mut app, result_tx, _update_tx) = test_app();
        result_tx
            .send(Ok(SetupResult {
                node_version: "v24.11.1".into(),
                ffmpeg_version: "2026.10.1".into(),
                note: Some("Using cached Node.js v24.11.1.".into()),
            }))
            .unwrap();

        app.poll(&Context::default());

        assert_eq!(app.status, "Native Messaging host is ready");
        assert!(app.detail.contains("Using cached Node.js v24.11.1."));
        assert!(app.detail.contains("Node.js v24.11.1"));
        assert!(app.detail.contains("FFmpeg 2026.10.1"));
        let detail_path = app.detail.replace('\\', "/");
        assert!(detail_path.contains("/Users/example/Videos/Video Downloadest/completed"));
        assert!(!app.busy);
        assert!(!app.failed);
        assert_eq!(app.download, None);
        assert_eq!(app.progress, None);
        assert!(app.rx.is_none());
    }

    #[test]
    fn poll_marks_setup_error_failed_and_clears_progress() {
        let (mut app, result_tx, _update_tx) = test_app();
        app.download = Some("FFmpeg".into());
        app.progress = Some(0.5);
        result_tx
            .send(Err("FFmpeg checksum verification failed.".into()))
            .unwrap();

        app.poll(&Context::default());

        assert_eq!(app.status, "Could not prepare Node.js or FFmpeg");
        assert!(app.detail.contains("FFmpeg checksum verification failed."));
        assert!(app.detail.contains("choose Prepare host to retry"));
        assert!(!app.busy);
        assert!(app.failed);
        assert_eq!(app.download, None);
        assert_eq!(app.progress, None);
        assert!(app.rx.is_none());
    }
}
