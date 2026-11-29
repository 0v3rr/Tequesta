#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod deps;
mod launch;
mod theme;
mod updater;

use std::path::PathBuf;
use std::sync::mpsc;

use eframe::egui;

use config::{
    CONSOLE_VAR, LauncherConfig, PRESETS, PRESET_VAR, S_RES_VAR, SETTINGS_DEFS, SettingTab,
    VictorySettings, X_RES_VAR,
};
use deps::{DepsStatus, DownloadEvent, detect_deps, spawn_download_fidelityfx, spawn_download_streamline};
use launch::{GameEvent, build_launch_env, resolve_runtime_exe, spawn_runtime};
use theme::{AMBER, BG, BORDER, CORAL, HEADER_BG, MUTED, RED, ROW_HL, TEAL, WHITE, draw_sunset_bar, section_card, vice_badge};
use updater::{
    DevBuildAction, ReleaseInfo, UpdateEvent, detect_repo_dir, resolve_github_repo,
    spawn_apply_binary_update, spawn_check_release, spawn_dev_action,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Play,
    Upscaling,
    Graphics,
    Controls,
    Updates,
}

struct TequestaApp {
    tab: Tab,
    exe_path: PathBuf,
    exe_dir: PathBuf,
    repo_dir: Option<PathBuf>,
    github_repo: String,
    cfg: LauncherConfig,
    settings_path: PathBuf,
    settings: VictorySettings,
    deps: DepsStatus,
    status_msg: String,

    game_running: bool,
    game_rx: Option<mpsc::Receiver<GameEvent>>,

    dl_busy: bool,
    dl_progress: Option<(String, u64, Option<u64>)>,
    dl_rx: Option<mpsc::Receiver<DownloadEvent>>,

    upd_busy: bool,
    upd_progress: Option<(String, u64, Option<u64>)>,
    upd_rx: Option<mpsc::Receiver<UpdateEvent>>,
    latest_release: Option<ReleaseInfo>,

    logs: Vec<String>,
}

impl TequestaApp {
    fn new(exe_path: PathBuf) -> Self {
        let exe_dir = exe_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let _ = std::fs::remove_file(exe_dir.join("Tequesta.exe.old"));

        let cfg = LauncherConfig::load();
        let repo_dir = detect_repo_dir(&cfg.repo_dir, &exe_dir);
        let github_repo = resolve_github_repo(repo_dir.as_deref());
        let settings_path = VictorySettings::settings_file_path(&exe_dir, repo_dir.as_deref());
        let settings = VictorySettings::load(&settings_path);
        let deps = detect_deps(&exe_dir, repo_dir.as_deref());

        let mut app = Self {
            tab: Tab::Play,
            exe_path,
            exe_dir,
            repo_dir,
            github_repo,
            cfg,
            settings_path,
            settings,
            deps,
            status_msg: "Ready.".to_owned(),
            game_running: false,
            game_rx: None,
            dl_busy: false,
            dl_progress: None,
            dl_rx: None,
            upd_busy: false,
            upd_progress: None,
            upd_rx: None,
            latest_release: None,
            logs: Vec::new(),
        };

        if app.cfg.check_updates_on_startup {
            app.check_updates();
        }
        app
    }

    fn push_log(&mut self, line: impl Into<String>) {
        self.logs.push(line.into());
        if self.logs.len() > 400 {
            let drop_n = self.logs.len() - 400;
            self.logs.drain(0..drop_n);
        }
    }

    fn refresh_paths(&mut self) {
        self.repo_dir = detect_repo_dir(&self.cfg.repo_dir, &self.exe_dir);
        self.github_repo = resolve_github_repo(self.repo_dir.as_deref());
        self.settings_path =
            VictorySettings::settings_file_path(&self.exe_dir, self.repo_dir.as_deref());
        self.deps = detect_deps(&self.exe_dir, self.repo_dir.as_deref());
    }

    fn save_all(&mut self) {
        if let Err(e) = self.cfg.save() {
            self.status_msg = format!("Config save error: {e}");
            return;
        }
        if let Err(e) = self.settings.save(&self.settings_path) {
            self.status_msg = format!("Settings save error: {e}");
        }
    }

    fn start_game(&mut self, preload: bool) {
        if self.game_running {
            return;
        }
        self.save_all();
        let game_exe = PathBuf::from(self.cfg.game_exe.trim());
        if !game_exe.is_file() {
            self.status_msg = "Select game_scarlett_master.exe first.".to_owned();
            return;
        }
        let Some(runtime_exe) =
            resolve_runtime_exe(&self.exe_dir, self.repo_dir.as_deref(), &self.cfg.build_profile)
        else {
            self.status_msg =
                "Runtime not found (tequesta-runtime.exe or target/release/victory.exe).".to_owned();
            return;
        };

        let work_dir = self
            .repo_dir
            .clone()
            .unwrap_or_else(|| self.exe_dir.clone());
        let (console, env_vars) =
            build_launch_env(&self.settings, &self.deps, &self.settings_path, &self.exe_path);
        let (tx, rx) = mpsc::channel();
        self.game_running = true;
        self.game_rx = Some(rx);
        self.status_msg = if preload {
            "Preloading shaders & launching...".to_owned()
        } else {
            "Launching GTA VI...".to_owned()
        };
        let _ = spawn_runtime(runtime_exe, game_exe, work_dir, console, env_vars, preload, Some(tx));
    }

    fn check_updates(&mut self) {
        if self.upd_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.upd_busy = true;
        self.upd_rx = Some(rx);
        spawn_check_release(self.github_repo.clone(), tx);
    }

    fn run_dev_action(&mut self, action: DevBuildAction) {
        if self.upd_busy {
            return;
        }
        let Some(repo) = self.repo_dir.clone() else {
            self.status_msg = "No Git/Cargo repository detected.".to_owned();
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.upd_busy = true;
        self.upd_rx = Some(rx);
        self.status_msg = "Running build task...".to_owned();
        spawn_dev_action(repo, action, tx);
    }

    fn poll_channels(&mut self) {
        let game_events: Vec<_> = self.game_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        if !game_events.is_empty() {
            let mut ended = false;
            for ev in game_events {
                match ev {
                    GameEvent::Started { log_path } => {
                        self.push_log(format!("Runtime started. Log: {}", log_path.display()));
                    }
                    GameEvent::LogLine(line) => self.push_log(line),
                    GameEvent::Exited(res) => {
                        ended = true;
                        match res {
                            Ok(code) => {
                                self.status_msg = format!("Game exited (code {code}).");
                                self.push_log(format!("Runtime exited with code {code}."));
                            }
                            Err(e) => {
                                self.status_msg = format!("Launch error: {e}");
                                self.push_log(format!("ERROR: {e}"));
                            }
                        }
                    }
                }
            }
            if ended {
                self.game_running = false;
                self.game_rx = None;
            }
        }

        let dl_events: Vec<_> = self.dl_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        if !dl_events.is_empty() {
            let mut done = false;
            for ev in dl_events {
                match ev {
                    DownloadEvent::Status(s) => {
                        self.status_msg = s.clone();
                        self.push_log(s);
                    }
                    DownloadEvent::Progress { label, downloaded, total } => {
                        self.dl_progress = Some((label, downloaded, total));
                    }
                    DownloadEvent::Finished(res) => {
                        done = true;
                        self.dl_progress = None;
                        match res {
                            Ok(msg) => {
                                self.status_msg = msg.clone();
                                self.push_log(msg);
                                self.deps = detect_deps(&self.exe_dir, self.repo_dir.as_deref());
                            }
                            Err(e) => {
                                self.status_msg = format!("Download error: {e}");
                                self.push_log(format!("ERROR: {e}"));
                            }
                        }
                    }
                }
            }
            if done {
                self.dl_busy = false;
                self.dl_rx = None;
            }
        }

        let upd_events: Vec<_> = self.upd_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        if !upd_events.is_empty() {
            let mut done = false;
            for ev in upd_events {
                match ev {
                    UpdateEvent::Checked(res) => {
                        done = true;
                        match res {
                            Ok(info) => {
                                if info.is_newer {
                                    self.status_msg = format!("Update available: {}", info.tag);
                                } else {
                                    self.status_msg = format!("Up to date ({}).", info.tag);
                                }
                                self.latest_release = Some(info);
                            }
                            Err(e) => {
                                self.push_log(format!("Update check: {e}"));
                            }
                        }
                    }
                    UpdateEvent::Progress { label, downloaded, total } => {
                        self.upd_progress = Some((label, downloaded, total));
                    }
                    UpdateEvent::Log(line) => self.push_log(line),
                    UpdateEvent::Finished(res) => {
                        done = true;
                        self.upd_progress = None;
                        match res {
                            Ok(msg) => {
                                self.status_msg = msg.clone();
                                self.push_log(msg);
                            }
                            Err(e) => {
                                self.status_msg = format!("Task failed: {e}");
                                self.push_log(format!("ERROR: {e}"));
                            }
                        }
                    }
                }
            }
            if done {
                self.upd_busy = false;
                self.upd_rx = None;
            }
        }
    }

    fn draw_settings_tab(&mut self, ui: &mut egui::Ui, target_tab: SettingTab) {
        let series_s = self.settings.get(CONSOLE_VAR) == "series-s";
        let mut changed = false;

        egui::ScrollArea::vertical().show(ui, |ui| {
            section_card(ui, "", |ui| {
                for def in SETTINGS_DEFS.iter().filter(|d| d.tab == target_tab) {
                    if (series_s && def.var == X_RES_VAR) || (!series_s && def.var == S_RES_VAR) {
                        continue;
                    }
                    let current = self.settings.get(def.var).to_owned();
                    let shown = VictorySettings::display_label(def, &current);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(egui::RichText::new(def.label).color(WHITE).strong());
                            if !def.note.is_empty() {
                                ui.label(egui::RichText::new(def.note).color(MUTED).size(11.0));
                            }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::ComboBox::from_id_salt(def.var)
                                .width(220.0)
                                .selected_text(egui::RichText::new(&shown).color(TEAL))
                                .show_ui(ui, |ui| {
                                    for &(val, lbl) in def.values {
                                        if ui.selectable_label(current == val, lbl).clicked() {
                                            self.settings.set(def.var, val);
                                            changed = true;
                                        }
                                    }
                                });
                        });
                    });
                    ui.separator();
                }
            });
        });

        if changed {
            self.save_all();
            self.status_msg = "Saved to victory-settings.txt".to_owned();
        }
    }
}

impl eframe::App for TequestaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_channels();
        if self.game_running || self.dl_busy || self.upd_busy {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        egui::TopBottomPanel::top("header")
            .frame(egui::Frame::new().fill(HEADER_BG).inner_margin(egui::Margin::ZERO))
            .show(ctx, |ui| {
                draw_sunset_bar(ui);
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("TEQUESTA | GTA VI")
                                    .color(CORAL)
                                    .strong()
                                    .size(20.0),
                            );
                            vice_badge(ui, concat!("v", env!("CARGO_PKG_VERSION")), TEAL);
                            if self.repo_dir.is_some() {
                                vice_badge(ui, "DEV REPO", AMBER);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if let Some(rel) = &self.latest_release {
                                    if rel.is_newer {
                                        vice_badge(ui, &format!("UPDATE {}", rel.tag), CORAL);
                                    }
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            for (t, label) in [
                                (Tab::Play, "Play"),
                                (Tab::Upscaling, "Upscaling & FG"),
                                (Tab::Graphics, "Graphics"),
                                (Tab::Controls, "Controls & HUD"),
                                (Tab::Updates, "Updates & Build"),
                            ] {
                                let selected = self.tab == t;
                                let btn = egui::Button::new(
                                    egui::RichText::new(label)
                                        .color(if selected { TEAL } else { WHITE })
                                        .strong(),
                                )
                                .fill(if selected { ROW_HL } else { BG })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if selected { CORAL } else { BORDER },
                                ));
                                if ui.add(btn).clicked() {
                                    self.tab = t;
                                }
                            }
                        });
                    });
            });

        egui::TopBottomPanel::bottom("footer")
            .frame(
                egui::Frame::new()
                    .fill(HEADER_BG)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(&self.status_msg).color(AMBER).size(12.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(self.settings_path.display().to_string())
                                .color(MUTED)
                                .size(11.0),
                        );
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::same(14)))
            .show(ctx, |ui| match self.tab {
                Tab::Play => {
                    section_card(ui, "GAME EXECUTABLE", |ui| {
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.cfg.game_exe)
                                    .desired_width(ui.available_width() - 95.0)
                                    .hint_text("Path to game_scarlett_master.exe"),
                            );
                            if resp.changed() {
                                let _ = self.cfg.save();
                            }
                            if ui.button("Browse...").clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Executable", &["exe"])
                                    .pick_file()
                                {
                                    self.cfg.game_exe = path.to_string_lossy().into_owned();
                                    let _ = self.cfg.save();
                                }
                            }
                        });
                    });

                    ui.add_space(8.0);
                    section_card(ui, "PERFORMANCE PRESET", |ui| {
                        let active = self.settings.get(PRESET_VAR).to_owned();
                        ui.horizontal(|ui| {
                            for &(val, lbl) in PRESETS {
                                let is_act = active == val;
                                let btn = egui::Button::new(
                                    egui::RichText::new(lbl)
                                        .color(if is_act { TEAL } else { WHITE })
                                        .strong(),
                                )
                                .min_size(egui::Vec2::new(160.0, 32.0))
                                .fill(if is_act { ROW_HL } else { BG })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if is_act { TEAL } else { BORDER },
                                ));
                                if ui.add(btn).clicked() {
                                    self.settings.set(PRESET_VAR, val);
                                    self.save_all();
                                    self.status_msg = format!("Preset applied: {lbl}");
                                }
                            }
                        });
                    });

                    ui.add_space(8.0);
                    section_card(ui, "RUNTIME & DEPENDENCIES", |ui| {
                        let rt = resolve_runtime_exe(
                            &self.exe_dir,
                            self.repo_dir.as_deref(),
                            &self.cfg.build_profile,
                        );
                        ui.horizontal(|ui| {
                            ui.label("Runtime:");
                            match rt {
                                Some(p) => vice_badge(ui, &p.file_name().unwrap().to_string_lossy(), TEAL),
                                None => vice_badge(ui, "MISSING", RED),
                            }
                            ui.add_space(12.0);
                            ui.label("DLSS / Streamline:");
                            if self.deps.streamline_dir.is_some() {
                                vice_badge(ui, "READY", TEAL);
                            } else {
                                vice_badge(ui, "NOT INSTALLED", AMBER);
                                if ui.add_enabled(!self.dl_busy, egui::Button::new("Download DLSS")).clicked() {
                                    let (tx, rx) = mpsc::channel();
                                    self.dl_busy = true;
                                    self.dl_rx = Some(rx);
                                    spawn_download_streamline(self.exe_dir.clone(), tx);
                                }
                            }
                            ui.add_space(12.0);
                            ui.label("AMD FSR 3:");
                            if self.deps.fidelityfx_dir.is_some() {
                                vice_badge(ui, "READY", TEAL);
                            } else {
                                vice_badge(ui, "OPTIONAL", MUTED);
                                if ui.add_enabled(!self.dl_busy, egui::Button::new("Download FSR 3")).clicked() {
                                    let (tx, rx) = mpsc::channel();
                                    self.dl_busy = true;
                                    self.dl_rx = Some(rx);
                                    spawn_download_fidelityfx(self.exe_dir.clone(), tx);
                                }
                            }
                        });

                        if let Some((label, done, total)) = &self.dl_progress {
                            ui.add_space(6.0);
                            let frac = total.map_or(0.5, |t| (*done as f32 / t.max(1) as f32).clamp(0.0, 1.0));
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .text(format!("{label} ({:.1} MB)", *done as f64 / 1_048_576.0)),
                            );
                        }
                    });

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        let play_btn = egui::Button::new(
                            egui::RichText::new(if self.game_running {
                                "RUNNING..."
                            } else {
                                "PLAY GTA VI"
                            })
                            .color(WHITE)
                            .strong()
                            .size(16.0),
                        )
                        .min_size(egui::Vec2::new(220.0, 42.0))
                        .fill(CORAL);
                        if ui.add_enabled(!self.game_running, play_btn).clicked() {
                            self.start_game(false);
                        }

                        let preload_btn = egui::Button::new(
                            egui::RichText::new("PRELOAD SHADERS").color(AMBER).strong(),
                        )
                        .min_size(egui::Vec2::new(180.0, 42.0));
                        if ui.add_enabled(!self.game_running, preload_btn).clicked() {
                            self.start_game(true);
                        }

                        if ui.button("Reset Settings").clicked() {
                            self.settings = VictorySettings::reset(&self.settings_path);
                            self.status_msg = "Settings reset to defaults.".to_owned();
                        }
                    });
                }
                Tab::Upscaling => self.draw_settings_tab(ui, SettingTab::Upscaling),
                Tab::Graphics => self.draw_settings_tab(ui, SettingTab::Graphics),
                Tab::Controls => self.draw_settings_tab(ui, SettingTab::Controls),
                Tab::Updates => {
                    section_card(ui, "BINARY RELEASE UPDATES (GITHUB)", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(format!("Repository: {}", self.github_repo));
                            if ui.add_enabled(!self.upd_busy, egui::Button::new("Check Updates")).clicked() {
                                self.check_updates();
                            }
                            if let Some(rel) = self.latest_release.clone() {
                                if rel.is_newer {
                                    if ui
                                        .add_enabled(
                                            !self.upd_busy,
                                            egui::Button::new(
                                                egui::RichText::new(format!("Install {}", rel.tag)).color(TEAL),
                                            ),
                                        )
                                        .clicked()
                                    {
                                        let (tx, rx) = mpsc::channel();
                                        self.upd_busy = true;
                                        self.upd_rx = Some(rx);
                                        spawn_apply_binary_update(rel, self.exe_path.clone(), tx);
                                    }
                                }
                            }
                        });
                        if let Some((label, done, total)) = &self.upd_progress {
                            ui.add_space(4.0);
                            let frac = total.map_or(0.5, |t| (*done as f32 / t.max(1) as f32).clamp(0.0, 1.0));
                            ui.add(egui::ProgressBar::new(frac).text(format!(
                                "{label} ({:.1} MB)",
                                *done as f64 / 1_048_576.0
                            )));
                        }
                    });

                    ui.add_space(8.0);
                    section_card(ui, "DEV MODE: GIT PULL & CARGO REBUILD", |ui| {
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.cfg.repo_dir)
                                    .desired_width(ui.available_width() - 95.0)
                                    .hint_text("Optional Git/Cargo repo folder"),
                            );
                            if resp.changed() {
                                let _ = self.cfg.save();
                                self.refresh_paths();
                            }
                            if ui.button("Folder...").clicked() {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.cfg.repo_dir = dir.to_string_lossy().into_owned();
                                    let _ = self.cfg.save();
                                    self.refresh_paths();
                                }
                            }
                        });
                        ui.add_space(6.0);
                        let has_repo = self.repo_dir.is_some();
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(has_repo && !self.upd_busy, egui::Button::new("Pull & Rebuild Runtime"))
                                .clicked()
                            {
                                self.run_dev_action(DevBuildAction::PullAndRebuildRuntime);
                            }
                            if ui
                                .add_enabled(has_repo && !self.upd_busy, egui::Button::new("Rebuild Runtime Only"))
                                .clicked()
                            {
                                self.run_dev_action(DevBuildAction::RebuildRuntimeOnly);
                            }
                            if ui
                                .add_enabled(has_repo && !self.upd_busy, egui::Button::new("Rebuild Launcher"))
                                .clicked()
                            {
                                self.run_dev_action(DevBuildAction::RebuildLauncher);
                            }
                        });
                    });

                    ui.add_space(8.0);
                    section_card(ui, "CONSOLE LOGS", |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                for line in &self.logs {
                                    ui.label(egui::RichText::new(line).monospace().size(11.0).color(MUTED));
                                }
                            });
                    });
                }
            });
    }
}

fn main() -> eframe::Result<()> {
    let exe_path = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("Tequesta.exe"));
    let auto_launch = std::env::args().any(|a| a == "--auto-launch");

    if auto_launch {
        let exe_dir = exe_path
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let cfg = LauncherConfig::load();
        let repo_dir = detect_repo_dir(&cfg.repo_dir, &exe_dir);
        let settings_path = VictorySettings::settings_file_path(&exe_dir, repo_dir.as_deref());
        let settings = VictorySettings::load(&settings_path);
        let deps = detect_deps(&exe_dir, repo_dir.as_deref());
        let game_exe = PathBuf::from(cfg.game_exe.trim());
        if let Some(runtime_exe) =
            resolve_runtime_exe(&exe_dir, repo_dir.as_deref(), &cfg.build_profile)
        {
            if game_exe.is_file() {
                let work_dir = repo_dir.unwrap_or(exe_dir);
                let (console, env_vars) =
                    build_launch_env(&settings, &deps, &settings_path, &exe_path);
                let preload = std::env::var_os("VICTORY_PRELOAD").is_some_and(|v| v == "1");
                let code = spawn_runtime(runtime_exe, game_exe, work_dir, console, env_vars, preload, None)
                    .join()
                    .unwrap_or(1);
                std::process::exit(code);
            }
        }
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([920.0, 640.0])
            .with_min_inner_size([780.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Tequesta | GTA VI Launcher",
        options,
        Box::new(move |cc| {
            theme::apply_vice_style(&cc.egui_ctx);
            Ok(Box::new(TequestaApp::new(exe_path)))
        }),
    )
}
