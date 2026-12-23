use crate::error::Result;
use crate::extract::{default_output_dir, extract, extract_paths, ExtractOptions};
use crate::iso::{parse_offset, IsoEntry, IsoImage, IsoInfo};
use crate::progress::Progress;
use crate::ui::theme::{self, ACCENT, ACCENT_HOVER, DANGER, META, MUTED, TEXT};
use crate::ui::widgets::{
    full_card, metric_card, nav_pill_row, page_header, status_banner,
};
use eframe::egui::{self, Align, Layout, RichText, ScrollArea, Sense, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
const LOG_LIMIT: usize = 200;

enum WorkerMsg {
    Loaded {
        info: IsoInfo,
        entries: Vec<IsoEntry>,
    },
    LoadFailed(String),
    Progress(Progress),
    ExtractFinished(std::result::Result<(u64, u64), String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Explorer,
    Info,
    Activity,
}

impl Tab {
    fn index(self) -> usize {
        match self {
            Tab::Explorer => 0,
            Tab::Info => 1,
            Tab::Activity => 2,
        }
    }

    fn from_index(index: usize) -> Self {
        match index {
            1 => Tab::Info,
            2 => Tab::Activity,
            _ => Tab::Explorer,
        }
    }

    fn scroll_id(self) -> &'static str {
        match self {
            Tab::Explorer => "scroll-explorer",
            Tab::Info => "scroll-info",
            Tab::Activity => "scroll-activity",
        }
    }
}

#[derive(Clone)]
struct TreeNode {
    name: String,
    path: String,
    is_dir: bool,
    size: u64,
    children: Vec<TreeNode>,
}

pub fn run(initial_iso: Option<PathBuf>) -> Result<()> {
    let icon = eframe::icon_data::from_png_bytes(ICON_PNG)
        .map_err(|err| crate::error::Error::Message(format!("failed to load app icon: {err}")))?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 800.0])
            .with_min_inner_size([960.0, 640.0])
            .with_title("bga-JasperISO")
            .with_icon(icon),
        ..Default::default()
    };
    eframe::run_native(
        "bga-JasperISO",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(ExtractorApp::new(cc, initial_iso)))
        }),
    )
    .map_err(|err| crate::error::Error::Message(err.to_string()))
}

fn load_icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let icon = eframe::icon_data::from_png_bytes(ICON_PNG).expect("assets/icon.png");
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    ctx.load_texture("jasperiso-icon", image, egui::TextureOptions::LINEAR)
}

struct ExtractorApp {
    iso_path: Option<PathBuf>,
    offset_text: String,
    info: Option<IsoInfo>,
    entries: Vec<IsoEntry>,
    tree: Vec<TreeNode>,
    selected: HashSet<String>,
    expanded: HashSet<String>,
    search: String,
    output_dir: String,
    overwrite: bool,
    status: String,
    error: Option<String>,
    progress: Progress,
    busy: bool,
    extracting: bool,
    inspected: Option<String>,
    tab: Tab,
    log: Vec<String>,
    cancel: Arc<AtomicBool>,
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerMsg>,
    icon: egui::TextureHandle,
}

impl ExtractorApp {
    fn new(cc: &eframe::CreationContext<'_>, initial_iso: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            iso_path: None,
            offset_text: String::new(),
            info: None,
            entries: Vec::new(),
            tree: Vec::new(),
            selected: HashSet::new(),
            expanded: HashSet::new(),
            search: String::new(),
            output_dir: String::new(),
            overwrite: false,
            status: "Drop an Xbox 360 ISO here, or open a file to inspect and extract it.".into(),
            error: None,
            progress: Progress::default(),
            busy: false,
            extracting: false,
            inspected: None,
            tab: Tab::Explorer,
            log: Vec::new(),
            cancel: Arc::new(AtomicBool::new(false)),
            tx,
            rx,
            icon: load_icon_texture(&cc.egui_ctx),
        };
        app.push_log("Ready. Open an ISO or drop one onto the window.");
        if let Some(path) = initial_iso {
            app.load_iso(path);
        }
        app
    }

    fn push_log(&mut self, message: impl Into<String>) {
        self.log.push(message.into());
        if self.log.len() > LOG_LIMIT {
            let extra = self.log.len() - LOG_LIMIT;
            self.log.drain(0..extra);
        }
    }

    fn set_status(&mut self, status: impl Into<String>) {
        self.status = status.into();
        self.error = None;
        self.push_log(self.status.clone());
    }

    fn set_error(&mut self, status: impl Into<String>) {
        let status = status.into();
        self.status = status.clone();
        self.error = Some(status.clone());
        self.push_log(format!("Error: {status}"));
    }

    fn manual_offset(&self) -> std::result::Result<Option<u64>, String> {
        let text = self.offset_text.trim();
        if text.is_empty() {
            Ok(None)
        } else {
            parse_offset(text).map(Some).map_err(|err| err.to_string())
        }
    }

    fn load_iso(&mut self, path: PathBuf) {
        if self.busy {
            return;
        }
        let offset = match self.manual_offset() {
            Ok(value) => value,
            Err(err) => {
                self.set_error(err);
                return;
            }
        };
        self.iso_path = Some(path.clone());
        self.output_dir = default_output_dir(&path).display().to_string();
        self.info = None;
        self.entries.clear();
        self.tree.clear();
        self.selected.clear();
        self.inspected = None;
        self.error = None;
        self.busy = true;
        self.extracting = false;
        self.status = format!("Reading {}…", path.display());
        self.push_log(self.status.clone());
        self.cancel.store(false, Ordering::Relaxed);

        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = (|| -> crate::error::Result<(IsoInfo, Vec<IsoEntry>)> {
                let image = IsoImage::open(&path, offset)?;
                let entries = image.list_entries()?;
                let info = image.info()?;
                Ok((info, entries))
            })();
            let msg = match result {
                Ok((info, entries)) => WorkerMsg::Loaded { info, entries },
                Err(err) => WorkerMsg::LoadFailed(err.to_string()),
            };
            let _ = tx.send(msg);
        });
    }

    fn browse_iso(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Xbox ISO", &["iso", "ISO"])
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.load_iso(path);
        }
    }

    fn browse_output(&mut self) {
        if let Some(path) = rfd::FileDialog::new().pick_folder() {
            self.output_dir = path.display().to_string();
        }
    }

    fn start_extract(&mut self, selected_only: bool) {
        if self.busy {
            return;
        }
        let Some(iso_path) = self.iso_path.clone() else {
            self.set_error("Open an ISO first.");
            return;
        };
        if self.output_dir.trim().is_empty() {
            self.set_error("Choose an output directory.");
            return;
        }
        let offset = match self.manual_offset() {
            Ok(value) => value,
            Err(err) => {
                self.set_error(err);
                return;
            }
        };

        let paths: Vec<String> = if selected_only {
            self.selected.iter().cloned().collect()
        } else {
            Vec::new()
        };
        if selected_only && paths.is_empty() {
            self.set_error("Select at least one file to extract.");
            return;
        }

        let output_dir = PathBuf::from(self.output_dir.trim());
        let overwrite = self.overwrite;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = cancel.clone();
        self.busy = true;
        self.extracting = true;
        self.error = None;
        self.progress = Progress::default();
        self.status = if selected_only {
            format!("Extracting {} selected files…", paths.len())
        } else {
            "Extracting all files…".into()
        };
        self.push_log(self.status.clone());

        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = (|| -> crate::error::Result<(u64, u64)> {
                let image = IsoImage::open(&iso_path, offset)?;
                let entries = image.list_entries()?;
                let progress_tx = tx.clone();
                let stats = if selected_only {
                    extract_paths(
                        &image,
                        &entries,
                        &output_dir,
                        &paths,
                        overwrite,
                        &cancel,
                        |progress| {
                            let _ = progress_tx.send(WorkerMsg::Progress(progress.clone()));
                        },
                    )?
                } else {
                    let options = ExtractOptions {
                        output_dir: output_dir.clone(),
                        overwrite,
                        only: Vec::new(),
                        filter: None,
                    };
                    extract(&image, &entries, &options, &cancel, |progress| {
                        let _ = progress_tx.send(WorkerMsg::Progress(progress.clone()));
                    })?
                };
                Ok((stats.files_written, stats.bytes_written))
            })();
            let msg = match result {
                Ok(stats) => WorkerMsg::ExtractFinished(Ok(stats)),
                Err(err) => WorkerMsg::ExtractFinished(Err(err.to_string())),
            };
            let _ = tx.send(msg);
        });
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WorkerMsg::Loaded { info, entries } => {
                    self.busy = false;
                    self.status = format!(
                        "Loaded {} — {} files, {}",
                        info.volume.layout.label(),
                        info.file_count,
                        format_bytes(info.total_bytes)
                    );
                    self.push_log(self.status.clone());
                    self.selected = entries
                        .iter()
                        .filter(|e| !e.is_dir)
                        .map(|e| e.path.clone())
                        .collect();
                    self.expanded = entries
                        .iter()
                        .filter(|e| e.is_dir)
                        .map(|e| e.path.clone())
                        .collect();
                    self.tree = build_tree(&entries);
                    self.entries = entries;
                    self.info = Some(info);
                    self.tab = Tab::Explorer;
                }
                WorkerMsg::LoadFailed(err) => {
                    self.busy = false;
                    self.set_error(err);
                }
                WorkerMsg::Progress(progress) => {
                    self.progress = progress;
                    if !self.progress.current_file.is_empty() {
                        self.status = format!("Extracting {}", self.progress.current_file);
                    }
                }
                WorkerMsg::ExtractFinished(result) => {
                    self.busy = false;
                    self.extracting = false;
                    match result {
                        Ok((files, bytes)) => {
                            self.set_status(format!(
                                "Extracted {files} files ({}) to {}",
                                format_bytes(bytes),
                                self.output_dir
                            ));
                            self.progress.bytes_written = self.progress.bytes_total;
                            self.progress.files_completed = self.progress.files_total;
                        }
                        Err(err) => {
                            self.set_error(err);
                        }
                    }
                }
            }
        }
        if self.busy {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        if let Some(file) = dropped.into_iter().find_map(|f| f.path) {
            self.load_iso(file);
        }
    }

    fn select_all(&mut self, value: bool) {
        if value {
            self.selected = self
                .entries
                .iter()
                .filter(|e| !e.is_dir)
                .map(|e| e.path.clone())
                .collect();
        } else {
            self.selected.clear();
        }
    }

    fn select_default_xex(&mut self) {
        self.selected = self
            .entries
            .iter()
            .filter(|e| {
                !e.is_dir
                    && e.path
                        .rsplit('/')
                        .next()
                        .map(|name| name.eq_ignore_ascii_case("default.xex"))
                        .unwrap_or(false)
            })
            .map(|e| e.path.clone())
            .collect();
        self.search = "default.xex".into();
        if self.selected.is_empty() {
            self.set_status("No default.xex file was found in this image.");
        } else {
            self.set_status(format!(
                "Selected {} default.xex file{}.",
                self.selected.len(),
                if self.selected.len() == 1 { "" } else { "s" }
            ));
        }
    }
}

impl eframe::App for ExtractorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker(ctx);
        self.handle_drops(ctx);
        let hovering_drop = ctx.input(|input| !input.raw.hovered_files.is_empty());

        egui::TopBottomPanel::top("topbar")
            .frame(theme::topbar_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Image::new(&self.icon)
                            .fit_to_exact_size(Vec2::new(36.0, 36.0))
                            .corner_radius(8.0),
                    );
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("bga-JasperISO")
                                .size(20.0)
                                .color(ACCENT)
                                .strong(),
                        );
                        ui.label(
                            RichText::new("Xbox 360 ISO Extractor")
                                .color(MUTED)
                                .small(),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled_ui(!self.busy, |ui| theme::primary_button(ui, "Open ISO"))
                            .inner
                            .clicked()
                        {
                            self.browse_iso();
                        }
                        if self.busy {
                            ui.spinner();
                            ui.label(RichText::new("Working…").color(ACCENT_HOVER).small());
                        }
                        let (pill, fill, color) = if self.error.is_some() {
                            ("Error", DANGER, TEXT)
                        } else if self.busy {
                            ("Working", theme::ACCENT_TINT, ACCENT_HOVER)
                        } else if self.info.is_some() {
                            ("Ready", theme::ACCENT_TINT, ACCENT_HOVER)
                        } else {
                            ("Idle", theme::CARD_ELEVATED, MUTED)
                        };
                        theme::badge(ui, pill, fill, color);
                        if let Some(info) = &self.info {
                            theme::accent_badge(ui, info.volume.layout.label());
                            if info.default_xex.is_some() {
                                theme::accent_badge(ui, "XEX2 Detected");
                            }
                        }
                        if let Some(path) = &self.iso_path {
                            ui.label(
                                RichText::new(path.display().to_string())
                                    .color(MUTED)
                                    .small(),
                            );
                        }
                    });
                });
            });

        egui::TopBottomPanel::top("nav")
            .frame(theme::nav_frame())
            .show(ctx, |ui| {
                if let Some(index) = nav_pill_row(
                    ui,
                    self.tab.index(),
                    &["Explorer / Extract", "Disc & XEX Info", "Activity / Log"],
                ) {
                    self.tab = Tab::from_index(index);
                }
            });

        egui::TopBottomPanel::bottom("bottom")
            .frame(theme::topbar_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Output").color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.output_dir)
                            .desired_width(ui.available_width().min(520.0).max(220.0))
                            .hint_text("Extraction folder"),
                    );
                    if theme::secondary_button(ui, "Browse…").clicked() {
                        self.browse_output();
                    }
                    ui.checkbox(&mut self.overwrite, "Overwrite");
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let can_extract = !self.busy && self.info.is_some();
                    if ui
                        .add_enabled_ui(can_extract, |ui| theme::primary_button(ui, "Extract All"))
                        .inner
                        .clicked()
                    {
                        self.start_extract(false);
                    }
                    if ui
                        .add_enabled_ui(can_extract, |ui| {
                            theme::primary_button(ui, "Extract Selected")
                        })
                        .inner
                        .clicked()
                    {
                        self.start_extract(true);
                    }
                    if ui
                        .add_enabled_ui(self.extracting, |ui| {
                            ui.add(
                                egui::Button::new(RichText::new("Cancel").color(DANGER).strong())
                                    .fill(theme::CARD_ELEVATED)
                                    .stroke(egui::Stroke::new(1.0_f32, DANGER))
                                    .corner_radius(10.0)
                                    .min_size(Vec2::new(96.0, 36.0)),
                            )
                        })
                        .inner
                        .clicked()
                    {
                        self.cancel.store(true, Ordering::Relaxed);
                        self.status = "Cancelling…".into();
                        self.push_log("Cancelling extraction…");
                    }

                    ui.add_space(8.0);
                    let fraction = if self.extracting || self.progress.files_total > 0 {
                        self.progress.fraction()
                    } else {
                        0.0
                    };
                    ui.vertical(|ui| {
                        ui.set_min_width(ui.available_width().min(360.0).max(180.0));
                        theme::progress_bar(ui, fraction);
                        ui.label(
                            RichText::new(format!(
                                "{} / {} files   {}",
                                self.progress.files_completed,
                                self.progress.files_total,
                                format_bytes(self.progress.bytes_written)
                            ))
                            .color(MUTED)
                            .small(),
                        );
                    });
                });
                if !self.progress.current_file.is_empty() {
                    ui.label(
                        RichText::new(format!("Current file: {}", self.progress.current_file))
                            .color(ACCENT)
                            .small(),
                    );
                }
            });

        egui::CentralPanel::default()
            .frame(theme::canvas_frame())
            .show(ctx, |ui| {
                if hovering_drop {
                    status_banner(ui, "Drop the ISO to open it in bga-JasperISO.", false);
                } else {
                    status_banner(ui, &self.status, self.error.is_some());
                }
                ui.add_space(10.0);
                ScrollArea::vertical()
                    .id_salt(self.tab.scroll_id())
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.tab {
                        Tab::Explorer => self.draw_explorer(ui),
                        Tab::Info => self.draw_info(ui),
                        Tab::Activity => self.draw_activity(ui),
                    });
            });
    }
}

impl ExtractorApp {
    fn draw_metrics(&self, ui: &mut egui::Ui) {
        let (format, files, size, xex_value, xex_sub) = if let Some(info) = &self.info {
            let xex_value = if info.default_xex.is_some() {
                "Detected".to_string()
            } else {
                "Not found".to_string()
            };
            let xex_sub = match info.default_xex.as_ref().and_then(|xex| xex.title_id) {
                Some(title_id) => format!("Title ID 0x{title_id:08X}"),
                None if info.default_xex.is_some() => "XEX2 header parsed".to_string(),
                None => "No default.xex on this disc".to_string(),
            };
            (
                info.volume.layout.label().to_string(),
                info.file_count.to_string(),
                format_bytes(info.total_bytes),
                xex_value,
                xex_sub,
            )
        } else {
            (
                "—".into(),
                "—".into(),
                "—".into(),
                "—".into(),
                "Open an ISO to inspect XEX2".into(),
            )
        };

        ui.columns(4, |cols| {
            metric_card(
                &mut cols[0],
                "Disc Format",
                &format,
                "Auto-detected XDVDFS layout",
            );
            metric_card(&mut cols[1], "Total Files", &files, "Files in the game partition");
            metric_card(&mut cols[2], "Total Size", &size, "Uncompressed file bytes");
            metric_card(&mut cols[3], "XEX2 Status", &xex_value, &xex_sub);
        });
    }

    fn draw_explorer(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Explorer / Extract",
            "Open an ISO, filter the file tree, select files, and extract them.",
        );
        self.draw_metrics(ui);
        ui.add_space(10.0);
        self.draw_toolbar(ui);
        ui.add_space(10.0);
        self.draw_tree(ui);
    }

    fn draw_info(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Disc & XEX Info",
            "Inspect the detected layout, volume descriptor, and default.xex header.",
        );
        self.draw_metrics(ui);
        ui.add_space(10.0);

        full_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Manual partition offset").color(TEXT).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled_ui(self.iso_path.is_some() && !self.busy, |ui| {
                            theme::secondary_button(ui, "Reload")
                        })
                        .inner
                        .clicked()
                    {
                        if let Some(path) = self.iso_path.clone() {
                            self.load_iso(path);
                        }
                    }
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.offset_text)
                            .desired_width(160.0)
                            .hint_text("auto / 0x…"),
                    );
                    if response.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        && self.iso_path.is_some()
                    {
                        if let Some(path) = self.iso_path.clone() {
                            self.load_iso(path);
                        }
                    }
                });
            });
            ui.label(
                RichText::new("Leave blank to auto-detect Raw, XGD1, XGD2, or XGD3.")
                    .color(MUTED)
                    .small(),
            );
        });

        ui.add_space(10.0);
        if let Some(info) = self.info.clone() {
            full_card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Volume descriptor").color(TEXT).strong());
                    theme::accent_badge(ui, info.volume.layout.label());
                    if info.default_xex.is_some() {
                        theme::accent_badge(ui, "XEX2 Detected");
                    }
                });
                ui.add_space(8.0);
                info_row(ui, "Image", &info.path);
                info_row(ui, "Image size", &format_bytes(info.file_size));
                info_row(
                    ui,
                    "Partition offset",
                    &format!("0x{:08X}", info.volume.partition_offset),
                );
                info_row(ui, "Root sector", &info.volume.root_dir_sector.to_string());
                info_row(
                    ui,
                    "Root directory size",
                    &format!("{} bytes", info.volume.root_dir_size),
                );
                info_row(ui, "Created", &info.volume.creation_utc);
                info_row(
                    ui,
                    "Trailing magic",
                    if info.volume.trailing_magic_ok {
                        "ok"
                    } else {
                        "missing"
                    },
                );
                info_row(ui, "Directories", &info.directory_count.to_string());
                info_row(ui, "Files", &info.file_count.to_string());
                info_row(ui, "Total size", &format_bytes(info.total_bytes));
            });

            ui.add_space(10.0);
            full_card(ui, |ui| {
                ui.label(RichText::new("default.xex").color(TEXT).strong());
                ui.add_space(6.0);
                if let Some(xex) = &info.default_xex {
                    draw_xex_fields(ui, xex);
                } else {
                    ui.label(
                        RichText::new("This image does not contain a readable default.xex header.")
                            .color(MUTED),
                    );
                }
            });
        } else if self.busy {
            ui.label(RichText::new("Reading ISO on a background thread…").color(ACCENT));
        } else {
            ui.label(
                RichText::new("No image loaded. Drag and drop an .iso file onto this window.")
                    .color(MUTED),
            );
        }

        if let Some(path) = self.inspected.clone() {
            if let Some(entry) = self.entries.iter().find(|e| e.path == path) {
                if let Some(xex) = entry.xex.clone() {
                    ui.add_space(10.0);
                    full_card(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{}  XEX header", entry.path))
                                .color(TEXT)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        draw_xex_fields(ui, &xex);
                    });
                }
            }
        }
    }

    fn draw_activity(&mut self, ui: &mut egui::Ui) {
        page_header(
            ui,
            "Activity / Log",
            "Recent open, inspect, and extract events from this session.",
        );
        full_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Session log").color(TEXT).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::secondary_button(ui, "Clear log").clicked() {
                        self.log.clear();
                        self.push_log("Log cleared.");
                    }
                });
            });
            ui.add_space(8.0);
            if self.log.is_empty() {
                ui.label(RichText::new("No activity yet.").color(MUTED));
            } else {
                for line in self.log.iter().rev() {
                    ui.label(RichText::new(line).color(MUTED).small());
                }
            }
        });
    }

    fn draw_toolbar(&mut self, ui: &mut egui::Ui) {
        full_card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Filter").color(MUTED));
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(240.0)
                        .hint_text("Search paths…"),
                );
                if theme::secondary_button(ui, "default.xex").clicked() {
                    self.search = "default.xex".into();
                }
                if theme::secondary_button(ui, "Clear").clicked() {
                    self.search.clear();
                }
                ui.separator();
                if theme::secondary_button(ui, "Select all").clicked() {
                    self.select_all(true);
                }
                if theme::secondary_button(ui, "Select none").clicked() {
                    self.select_all(false);
                }
                if theme::secondary_button(ui, "Select default.xex").clicked() {
                    self.select_default_xex();
                }
                ui.label(
                    RichText::new(format!("{} selected", self.selected.len()))
                        .color(MUTED)
                        .small(),
                );
            });
        });
    }

    fn draw_tree(&mut self, ui: &mut egui::Ui) {
        let filter = self.search.to_ascii_lowercase();
        full_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Files").color(TEXT).strong());
                ui.label(
                    RichText::new("Check files to extract a subset. Click a .xex name to inspect it.")
                        .color(MUTED)
                        .small(),
                );
            });
            ui.add_space(6.0);
            if self.tree.is_empty() {
                ui.label(
                    RichText::new("The directory tree will appear here after an ISO is opened.")
                        .color(MUTED),
                );
            } else {
                let nodes = self.tree.clone();
                for node in &nodes {
                    self.draw_node(ui, node, 0, &filter);
                }
            }
        });

        if let Some(path) = self.inspected.clone() {
            if let Some(entry) = self.entries.iter().find(|e| e.path == path) {
                if let Some(xex) = entry.xex.clone() {
                    ui.add_space(10.0);
                    full_card(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{}  XEX header", entry.path))
                                .color(TEXT)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        draw_xex_fields(ui, &xex);
                    });
                }
            }
        }
    }

    fn draw_node(&mut self, ui: &mut egui::Ui, node: &TreeNode, depth: usize, filter: &str) {
        if !node_visible(node, filter) {
            return;
        }
        let indent = 14.0 * depth as f32;
        ui.horizontal(|ui| {
            ui.add_space(indent);
            if node.is_dir {
                let expanded = self.expanded.contains(&node.path) || !filter.is_empty();
                let arrow = if expanded { "▼" } else { "▶" };
                if ui
                    .add(egui::Button::new(arrow).frame(false).min_size(Vec2::new(16.0, 16.0)))
                    .clicked()
                {
                    if self.expanded.contains(&node.path) {
                        self.expanded.remove(&node.path);
                    } else {
                        self.expanded.insert(node.path.clone());
                    }
                }
                let mut checked = dir_check_state(node, &self.selected);
                if ui.checkbox(&mut checked, "").changed() {
                    set_dir_selected(node, checked, &mut self.selected);
                }
                ui.label(RichText::new(format!("📁 {}", node.name)).color(ACCENT));
            } else {
                ui.add_space(18.0);
                let mut checked = self.selected.contains(&node.path);
                if ui.checkbox(&mut checked, "").changed() {
                    if checked {
                        self.selected.insert(node.path.clone());
                    } else {
                        self.selected.remove(&node.path);
                    }
                }
                let is_default = node.name.eq_ignore_ascii_case("default.xex");
                let label = format!("{}    {}", node.name, format_bytes(node.size));
                let text = if is_default {
                    RichText::new(label).color(ACCENT_HOVER).strong()
                } else {
                    RichText::new(label)
                };
                let response = ui.add(egui::Label::new(text).sense(Sense::click()));
                if response.clicked() {
                    self.inspected = Some(node.path.clone());
                }
            }
        });

        if node.is_dir && (self.expanded.contains(&node.path) || !filter.is_empty()) {
            for child in &node.children {
                self.draw_node(ui, child, depth + 1, filter);
            }
        }
    }
}

fn info_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(META).small());
        ui.label(RichText::new(value).color(TEXT));
    });
}

fn draw_xex_fields(ui: &mut egui::Ui, xex: &crate::xex::XexSummary) {
    info_row(ui, "Magic", &xex.magic);
    info_row(
        ui,
        "Module flags",
        &format!(
            "0x{:08X} ({})",
            xex.module_flags,
            if xex.module_flag_names.is_empty() {
                "none".into()
            } else {
                xex.module_flag_names.join(", ")
            }
        ),
    );
    info_row(ui, "PE offset", &format!("0x{:X}", xex.pe_offset));
    info_row(ui, "Security offset", &format!("0x{:X}", xex.security_offset));
    info_row(
        ui,
        "Optional headers",
        &xex.optional_header_count.to_string(),
    );
    if let Some(title_id) = xex.title_id {
        info_row(ui, "Title ID", &format!("0x{title_id:08X}"));
    }
}

fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.2} GB", value / GB)
    } else if value >= MB {
        format!("{:.2} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

fn build_tree(entries: &[IsoEntry]) -> Vec<TreeNode> {
    let mut roots: Vec<TreeNode> = Vec::new();
    let mut index: HashMap<String, Vec<usize>> = HashMap::new();

    let mut dirs: Vec<&IsoEntry> = entries.iter().filter(|e| e.is_dir).collect();
    dirs.sort_by_key(|e| e.path.matches('/').count());

    for dir in dirs {
        insert_node(
            &mut roots,
            &mut index,
            TreeNode {
                name: dir
                    .path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&dir.path)
                    .to_string(),
                path: dir.path.clone(),
                is_dir: true,
                size: dir.size,
                children: Vec::new(),
            },
        );
    }
    for file in entries.iter().filter(|e| !e.is_dir) {
        insert_node(
            &mut roots,
            &mut index,
            TreeNode {
                name: file
                    .path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&file.path)
                    .to_string(),
                path: file.path.clone(),
                is_dir: false,
                size: file.size,
                children: Vec::new(),
            },
        );
    }
    sort_tree(&mut roots);
    roots
}

fn insert_node(roots: &mut Vec<TreeNode>, _index: &mut HashMap<String, Vec<usize>>, node: TreeNode) {
    if let Some((parent, _)) = node.path.rsplit_once('/') {
        if let Some(parent_node) = find_dir_mut(roots, parent) {
            parent_node.children.push(node);
            return;
        }
    }
    roots.push(node);
}

fn find_dir_mut<'a>(nodes: &'a mut [TreeNode], path: &str) -> Option<&'a mut TreeNode> {
    for node in nodes {
        if node.is_dir && node.path == path {
            return Some(node);
        }
        if node.is_dir {
            if let Some(found) = find_dir_mut(&mut node.children, path) {
                return Some(found);
            }
        }
    }
    None
}

fn sort_tree(nodes: &mut [TreeNode]) {
    nodes.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a
            .name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase()),
    });
    for node in nodes {
        sort_tree(&mut node.children);
    }
}

fn node_visible(node: &TreeNode, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    if node.path.to_ascii_lowercase().contains(filter) {
        return true;
    }
    node.children.iter().any(|child| node_visible(child, filter))
}

fn dir_check_state(node: &TreeNode, selected: &HashSet<String>) -> bool {
    let files = collect_files(node);
    !files.is_empty() && files.iter().all(|path| selected.contains(path))
}

fn collect_files(node: &TreeNode) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(node: &TreeNode, out: &mut Vec<String>) {
        if node.is_dir {
            for child in &node.children {
                walk(child, out);
            }
        } else {
            out.push(node.path.clone());
        }
    }
    walk(node, &mut out);
    out
}

fn set_dir_selected(node: &TreeNode, value: bool, selected: &mut HashSet<String>) {
    for path in collect_files(node) {
        if value {
            selected.insert(path);
        } else {
            selected.remove(&path);
        }
    }
}
