#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bindings;
mod config;
mod crash;
mod deps;
mod hardware;
mod launch;
mod theme;
mod updater;

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::SystemTime;

use eframe::egui;

use config::{
    CUSTOM_PRESET, LauncherConfig, PRESETS, PRESET_VAR, ReleaseChannel, VictorySettings,
    SETTINGS_DEFS, SettingTab, preset_note,
};
use deps::{
    DepsStatus, DownloadEvent, d3d12_dir_for_runtime, d3d12_ready, detect_deps, needs_agility_sdk,
    spawn_download_d3d12, spawn_download_fidelityfx, spawn_download_streamline,
};
use launch::{GameEvent, LaunchControl, PreloadPhase, build_launch_env, resolve_runtime_exe, spawn_runtime};
use theme::{AMBER, BG, BORDER, CORAL, HEADER_BG, MUTED, RED, ROW_HL, TEAL, WHITE, draw_sunset_bar, section_card, vice_badge};
use updater::{
    DevBuildAction, ReleaseInfo, ReleaseRelation, UpdateEvent, detect_repo_dir,
    resolve_github_repo, spawn_apply_binary_update, spawn_check_release, spawn_dev_action,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Play,
    Upscaling,
    Display,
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
    /// What the machine reports at start; None when detection failed.
    hardware: hardware::Hardware,
    /// Windows' build number: below 22000 is Windows 10, whose own Direct3D 12
    /// needs the Agility SDK for the translated shaders.
    windows_build: Option<u32>,
    /// The profile `victory_presets::recommend` gives this machine.
    recommended: &'static str,
    bindings_path: PathBuf,
    bindings: bindings::KeyBindings,
    deps: DepsStatus,
    status_msg: String,

    game_running: bool,
    preload_ui: Option<PreloadTracker>,
    launch_ctrl: LaunchControl,
    game_rx: Option<mpsc::Receiver<GameEvent>>,

    dl_busy: bool,
    dl_progress: Option<(String, u64, Option<u64>)>,
    dl_rx: Option<mpsc::Receiver<DownloadEvent>>,
    /// The last deps download failure, kept visible near the badge.
    dl_error: Option<String>,

    upd_busy: bool,
    upd_progress: Option<(String, u64, Option<u64>)>,
    upd_rx: Option<mpsc::Receiver<UpdateEvent>>,
    latest_release: Option<ReleaseInfo>,

    /// The run's log, for a crash report.
    log_path: Option<PathBuf>,
    /// When the current run started: older crash reports are ignored.
    run_started: Option<SystemTime>,
    /// A crash dialog waiting to be answered.
    crash: Option<crash::CrashDialog>,

    logs: Vec<String>,
}

#[derive(Default, Clone)]
struct BarState {
    cur: usize,
    total: usize,
    done: bool,
    skipped: bool,
}

impl BarState {
    fn pct(&self) -> f32 {
        if self.done || self.skipped {
            1.0
        } else if self.total == 0 {
            0.0
        } else {
            (self.cur as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }
}

#[derive(Default, Clone)]
struct PreloadTracker {
    shaders: BarState,
    pipelines: BarState,
    pipelines_started: bool,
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
        let hardware = hardware::detect();
        let recommended =
            victory_presets::recommend(hardware.ram_bytes, hardware.vram_bytes, hardware.cores);
        let loaded = VictorySettings::load_with_status(&settings_path, Some(hardware.cores));
        let mut settings = loaded.settings;
        let mut status_msg = "Ready.".to_owned();
        // First launch: no file, or no preset in it. Following launches keep the
        // user's settings and only show what was detected.
        if !loaded.preset_recorded {
            settings.apply_preset(recommended);
            if let Err(e) = settings.save(&settings_path) {
                status_msg = format!("Settings save error: {e}");
            } else {
                status_msg = format!(
                    "Detected {}: applied the {} preset.",
                    hardware.summary(),
                    victory_presets::label(recommended)
                );
            }
        } else if loaded.dropped_legacy {
            // Old console keys and preset names are not written again.
            let _ = settings.save(&settings_path);
            status_msg = format!(
                "Detected {}. Old Series settings migrated to PC presets.",
                hardware.summary()
            );
        }
        let bindings_path = bindings::KeyBindings::file_path(&exe_dir, repo_dir.as_deref());
        let bindings = bindings::KeyBindings::load(&bindings_path);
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
            hardware,
            windows_build: deps::windows_build(),
            recommended,
            bindings_path,
            bindings,
            deps,
            status_msg,
            game_running: false,
            preload_ui: None,
            launch_ctrl: LaunchControl::new(),
            game_rx: None,
            dl_busy: false,
            dl_progress: None,
            dl_rx: None,
            dl_error: None,
            upd_busy: false,
            upd_progress: None,
            upd_rx: None,
            latest_release: None,
            log_path: None,
            run_started: None,
            crash: None,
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
        self.bindings_path =
            bindings::KeyBindings::file_path(&self.exe_dir, self.repo_dir.as_deref());
        self.bindings = bindings::KeyBindings::load(&self.bindings_path);
        self.deps = detect_deps(&self.exe_dir, self.repo_dir.as_deref());
    }

    /// The folders `D3D12Core.dll` has to reach: beside the runtime this
    /// launcher would start, then beside the launcher itself.
    fn d3d12_download_dirs(&self) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(runtime) =
            resolve_runtime_exe(&self.exe_dir, self.repo_dir.as_deref(), &self.cfg.build_profile)
        {
            dirs.push(d3d12_dir_for_runtime(&runtime));
        }
        let beside_launcher = self.exe_dir.join("D3D12");
        if !dirs.contains(&beside_launcher) {
            dirs.push(beside_launcher);
        }
        dirs
    }

    fn start_d3d12_download(&mut self) {
        let dirs = self.d3d12_download_dirs();
        let (tx, rx) = mpsc::channel();
        self.dl_error = None;
        self.dl_busy = true;
        self.dl_rx = Some(rx);
        self.status_msg =
            "Downloading Microsoft's Direct3D 12 runtime (Agility SDK)...".to_owned();
        self.push_log(format!(
            "Fetching the DirectX 12 Agility SDK into {}.",
            dirs.first().map_or_else(|| "the runtime folder".to_owned(), |d| d.display().to_string())
        ));
        spawn_download_d3d12(dirs, tx);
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
        // Re-read the folder: files may have been added since the launcher started.
        self.deps = detect_deps(&self.exe_dir, self.repo_dir.as_deref());
        if let Some(dir) = &self.deps.streamline_dir
            && !self.deps.dlss_missing.is_empty()
        {
            self.push_log(format!(
                "DLSS stays off for this run: {} missing from {} (it would start, find no DLSS context and show a black screen). Use Download DLSS, or copy NVIDIA's files there.",
                self.deps.dlss_missing.join(", "),
                dir.display()
            ));
        }
        // Windows 10's own Direct3D 12 stops at shader model 6.5 and refuses
        // the translated shaders: fetch Microsoft's runtime before a run, so
        // the game does not close seconds after its first frame (issue #17).
        // The folder that matters is the one beside the runtime just resolved.
        let runtime_has_d3d12 = d3d12_ready(&d3d12_dir_for_runtime(&runtime_exe));
        if needs_agility_sdk(self.windows_build, runtime_has_d3d12) {
            if self.dl_busy {
                self.status_msg =
                    "Wait for the DirectX 12 Agility SDK download to finish, then click Play again."
                        .to_owned();
                return;
            }
            self.start_d3d12_download();
            self.status_msg =
                "Windows 10 needs Microsoft's Direct3D 12 runtime (Agility SDK): downloading it. \
                 Click Play again when the download finishes."
                    .to_owned();
            return;
        }
        let (console, env_vars) =
            build_launch_env(&self.settings, &self.deps, &self.settings_path, &self.bindings_path, &self.exe_path);
        let (tx, rx) = mpsc::channel();
        self.launch_ctrl = LaunchControl::new();
        self.game_running = true;
        self.preload_ui = if preload { Some(PreloadTracker::default()) } else { None };
        self.game_rx = Some(rx);
        self.status_msg = if preload {
            "Preloading shaders & launching...".to_owned()
        } else {
            "Launching GTA VI...".to_owned()
        };
        let _ = spawn_runtime(runtime_exe, game_exe, work_dir, console, env_vars, preload, self.launch_ctrl.clone(), Some(tx));
    }

    fn check_updates(&mut self) {
        if self.upd_busy {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.upd_busy = true;
        self.upd_rx = Some(rx);
        spawn_check_release(self.github_repo.clone(), self.cfg.release_channel, tx);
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

}

impl TequestaApp {
    fn poll_channels(&mut self, ctx: &egui::Context) {
        let mut need_repaint = false;
        let game_events: Vec<_> = self.game_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        if !game_events.is_empty() {
            need_repaint = true;
            let mut ended = false;
            for ev in game_events {
                match ev {
                    GameEvent::Started { log_path, started } => {
                        self.log_path = Some(log_path.clone());
                        self.run_started = Some(started);
                        self.push_log(format!("Runtime started. Log: {}", log_path.display()));
                    }
                    GameEvent::PreloadProgress { phase, cur, total } => {
                        if let Some(ref mut tr) = self.preload_ui {
                            match phase {
                                PreloadPhase::Shaders => {
                                    tr.shaders.cur = cur;
                                    tr.shaders.total = total;
                                    if total > 0 && cur >= total {
                                        tr.shaders.done = true;
                                        tr.pipelines_started = true;
                                    }
                                }
                                PreloadPhase::Pipelines => {
                                    tr.shaders.done = true;
                                    tr.pipelines_started = true;
                                    tr.pipelines.cur = cur;
                                    tr.pipelines.total = total;
                                    if total == 0 || cur >= total {
                                        tr.pipelines.cur = total.max(cur);
                                        tr.pipelines.done = true;
                                    }
                                }
                            }
                        }
                    }
                    GameEvent::PreloadPipelinesSkipped => {
                        if let Some(ref mut tr) = self.preload_ui {
                            tr.pipelines.skipped = true;
                            tr.pipelines.done = true;
                        }
                    }
                    GameEvent::LogLine(line) => self.push_log(line),
                    GameEvent::Exited(res) => {
                        ended = true;
                        match res {
                            Ok(code) => {
                                self.status_msg = format!("Game exited (code {code}).");
                                self.push_log(format!("Runtime exited with code {code}."));
                                // A run that failed leaves a report beside its log; the
                                // dialog offers to send it. Nothing is sent by itself.
                                if code != 0 {
                                    let dialog = crash::CrashDialog::find(
                                        self.log_path.as_deref(),
                                        code,
                                        self.run_started,
                                        Some(&self.settings_path),
                                        Some(&self.hardware),
                                    );
                                    self.push_log(format!(
                                        "Crash report: {}",
                                        dialog.report_path.as_ref().map_or_else(
                                            || "none written by the run".to_owned(),
                                            |path| path.display().to_string()
                                        )
                                    ));
                                    self.crash = Some(dialog);
                                }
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
                self.preload_ui = None;
                self.game_rx = None;
            }
        }

        let dl_events: Vec<_> = self.dl_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        if !dl_events.is_empty() {
            need_repaint = true;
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
                                self.dl_error = None;
                                self.status_msg = msg.clone();
                                self.push_log(msg);
                                self.deps = detect_deps(&self.exe_dir, self.repo_dir.as_deref());
                            }
                            Err(e) => {
                                self.dl_error = Some(e.clone());
                                self.status_msg = format!("Download error: {e}");
                                self.push_log(format!("ERROR: {e}"));
                            }
                        }
                    }
                }
            }
            if done {
                std::thread::sleep(std::time::Duration::from_millis(80));
                self.dl_busy = false;
                self.dl_rx = None;
                self.deps = detect_deps(&self.exe_dir, self.repo_dir.as_deref());
            }
        }

        let upd_events: Vec<_> = self.upd_rx.as_ref().map(|rx| rx.try_iter().collect()).unwrap_or_default();
        if !upd_events.is_empty() {
            need_repaint = true;
            let mut done = false;
            for ev in upd_events {
                match ev {
                    UpdateEvent::Checked(res) => {
                        done = true;
                        match res {
                            Ok(info) => {
                                self.status_msg = if info.is_downgrade() {
                                    format!(
                                        "Downgrade available: {} -> {}",
                                        info.installed_tag, info.tag
                                    )
                                } else if info.actionable() {
                                    if info.channel.is_pre_release() {
                                        format!("Pre-release available: {}", info.tag)
                                    } else {
                                        format!("Update available: {}", info.tag)
                                    }
                                } else {
                                    format!(
                                        "Up to date on {} ({}).",
                                        info.channel.label(),
                                        info.tag
                                    )
                                };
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
        if need_repaint {
            ctx.request_repaint();
        }
    }

    fn draw_settings_tab_inline(&mut self, ui: &mut egui::Ui, target_tab: SettingTab) {
        let mut changed = false;
        section_card(ui, "", |ui| {
            for def in SETTINGS_DEFS.iter().filter(|d| d.tab == target_tab) {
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
        if changed {
            self.save_all();
            self.status_msg = "Saved to victory-settings.txt".to_owned();
        }
    }

    fn draw_settings_tab(&mut self, ui: &mut egui::Ui, target_tab: SettingTab) {
        let mut changed = false;

        egui::ScrollArea::vertical().show(ui, |ui| {
            section_card(ui, "", |ui| {
                for def in SETTINGS_DEFS.iter().filter(|d| d.tab == target_tab) {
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
        self.poll_channels(ctx);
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
                            vice_badge(ui, concat!("v", env!("TEQUESTA_VERSION")), TEAL);
                            if self.cfg.release_channel.is_pre_release() {
                                vice_badge(ui, "PRE-RELEASE", AMBER);
                            }
                            if self.repo_dir.is_some() {
                                vice_badge(ui, "DEV REPO", AMBER);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if let Some(rel) = &self.latest_release
                                    && rel.actionable()
                                {
                                    let (label, color) = if rel.is_downgrade() {
                                        (format!("DOWNGRADE {}", rel.tag), AMBER)
                                    } else {
                                        (format!("UPDATE {}", rel.tag), CORAL)
                                    };
                                    vice_badge(ui, &label, color);
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            for (t, label) in [
                                (Tab::Play, "Play"),
                                (Tab::Upscaling, "Upscaling & FG"),
                                (Tab::Display, "Display & Window"),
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
                        ui.horizontal_wrapped(|ui| {
                            for &(val, lbl) in PRESETS {
                                let is_act = active == val;
                                let shown = if val == self.recommended {
                                    format!("{lbl} (RECOMMENDED)")
                                } else {
                                    lbl.to_owned()
                                };
                                let btn = egui::Button::new(
                                    egui::RichText::new(shown)
                                        .color(if is_act { TEAL } else { WHITE })
                                        .strong(),
                                )
                                .min_size(egui::Vec2::new(150.0, 32.0))
                                .fill(if is_act { ROW_HL } else { BG })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if is_act { TEAL } else { BORDER },
                                ));
                                let response = ui.add(btn).on_hover_text(if val == CUSTOM_PRESET {
                                    "Shown when a linked setting differs from the selected profile."
                                } else {
                                    preset_note(val)
                                });
                                if response.clicked() {
                                    self.settings.set(PRESET_VAR, val);
                                    self.save_all();
                                    self.status_msg = format!("Preset applied: {lbl}");
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!("Detected: {}", self.hardware.summary()))
                                .color(MUTED)
                                .size(11.0),
                        );
                        ui.horizontal(|ui| {
                            let auto = egui::Button::new(
                                egui::RichText::new("AUTO-DETECT").color(AMBER).strong(),
                            )
                            .fill(BG)
                            .stroke(egui::Stroke::new(1.0_f32, AMBER));
                            if ui.add(auto).clicked() {
                                self.settings.apply_preset(self.recommended);
                                self.save_all();
                                self.status_msg = format!(
                                    "Auto-Detect applied the {} preset for {}.",
                                    victory_presets::label(self.recommended),
                                    self.hardware.summary()
                                );
                            }
                            let note = if active == CUSTOM_PRESET {
                                "Custom: a linked setting differs from the selected preset."
                            } else {
                                preset_note(&active)
                            };
                            ui.label(egui::RichText::new(note).color(MUTED).size(11.0));
                        });
                        if active == CUSTOM_PRESET {
                            ui.label(
                                egui::RichText::new(
                                    "Pick Low, Medium, High or Ultra to return to a profile.",
                                )
                                .color(AMBER)
                                .size(11.0),
                            );
                        }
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
                            if self.deps.fg_ready() {
                                vice_badge(ui, "READY", TEAL);
                            } else if self.deps.dlss_ready() {
                                // DLSS upscaling runs; frame generation lacks its files.
                                vice_badge(ui, "FG INCOMPLETE", AMBER);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "DLSS ready; missing {}",
                                        self.deps.fg_missing.join(", ")
                                    ))
                                    .color(AMBER)
                                    .size(11.0),
                                )
                                .on_hover_text(
                                    "DLSS upscaling runs, but DLSS Frame Generation stays off until these files are added. Download DLSS fetches them.",
                                );
                            } else if self.deps.streamline_dir.is_some() {
                                // Streamline is there but DLSS cannot start: say which file.
                                vice_badge(ui, "INCOMPLETE", AMBER);
                                ui.label(
                                    egui::RichText::new(format!("missing {}", self.deps.dlss_missing.join(", ")))
                                        .color(AMBER)
                                        .size(11.0),
                                )
                                .on_hover_text(
                                    "DLSS stays off until these files are added: without them Streamline loads but DLSS has no context, and the game showed a black screen.",
                                );
                            } else {
                                vice_badge(ui, "NOT INSTALLED", AMBER);
                            }
                            if !self.deps.fg_ready()
                                && ui.add_enabled(!self.dl_busy, egui::Button::new("Download DLSS")).clicked()
                            {
                                self.dl_error = None;
                                let (tx, rx) = mpsc::channel();
                                self.dl_busy = true;
                                self.dl_rx = Some(rx);
                                spawn_download_streamline(self.exe_dir.clone(), tx);
                            }
                            // A failed download must stay in sight: the badge alone
                            // would go back to NOT INSTALLED and hide the reason.
                            if let Some(err) = &self.dl_error {
                                ui.label(
                                    egui::RichText::new(format!("Download failed: {err}"))
                                        .color(RED)
                                        .size(11.0),
                                );
                            }
                            ui.add_space(12.0);
                            ui.label("AMD FSR 3:");
                            if self.deps.fidelityfx_dir.is_some() {
                                vice_badge(ui, "READY", TEAL);
                            } else {
                                vice_badge(ui, "OPTIONAL", MUTED);
                                if ui.add_enabled(!self.dl_busy, egui::Button::new("Download FSR 3")).clicked() {
                                    self.dl_error = None;
                                    let (tx, rx) = mpsc::channel();
                                    self.dl_busy = true;
                                    self.dl_rx = Some(rx);
                                    spawn_download_fidelityfx(self.exe_dir.clone(), tx);
                                }
                            }
                        });

                        // Microsoft's Direct3D 12 Agility SDK: the runtime reads
                        // D3D12\D3D12Core.dll beside itself. Windows 10 needs it
                        // (its own stops at shader model 6.5); Windows 11's own is
                        // enough, so the download stays optional there.
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("DirectX 12 Agility SDK:");
                            if self.deps.d3d12_dir.is_some() {
                                vice_badge(ui, "READY", TEAL);
                            } else if needs_agility_sdk(self.windows_build, false) {
                                vice_badge(ui, "NEEDED", AMBER);
                                ui.label(
                                    egui::RichText::new("Windows 10 requires it")
                                        .color(AMBER)
                                        .size(11.0),
                                )
                                .on_hover_text(
                                    "Windows 10's own Direct3D 12 stops at shader model 6.5. The game's translated shaders need 6.6, so Microsoft's newer runtime is fetched into D3D12 beside the runtime.",
                                );
                                if ui
                                    .add_enabled(!self.dl_busy, egui::Button::new("Download Agility SDK"))
                                    .clicked()
                                {
                                    self.start_d3d12_download();
                                }
                            } else {
                                vice_badge(ui, "OPTIONAL", MUTED);
                                ui.label(
                                    egui::RichText::new("Windows 11's own runtime is enough")
                                        .color(MUTED)
                                        .size(11.0),
                                )
                                .on_hover_text(
                                    "Windows 11's own Direct3D 12 runs the translated shaders. Microsoft's newer runtime can still be installed here.",
                                );
                                if ui
                                    .add_enabled(!self.dl_busy, egui::Button::new("Download Agility SDK"))
                                    .clicked()
                                {
                                    self.start_d3d12_download();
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
                            self.settings = VictorySettings::reset(&self.settings_path)
                                .with_cores(Some(self.hardware.cores));
                            self.settings.apply_preset(self.recommended);
                            self.save_all();
                            self.status_msg = format!(
                                "Settings reset to the {} preset.",
                                victory_presets::label(self.recommended)
                            );
                        }
                    });
                    if let Some(tr) = self.preload_ui.clone() {
                        ui.add_space(10.0);
                        section_card(ui, "SHADER & PIPELINE PRECOMPILATION", |ui| {
                            let s_frac = tr.shaders.pct();
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("1. SHADERS").color(TEAL).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let info = if tr.shaders.total > 0 {
                                        format!("{:.1}%  ({} / {})", s_frac * 100.0, tr.shaders.cur, tr.shaders.total)
                                    } else if tr.shaders.done {
                                        format!("100.0%  ({} cached)", tr.shaders.cur.max(1))
                                    } else if tr.shaders.cur > 0 {
                                        format!("{} cached  (compiling...)", tr.shaders.cur)
                                    } else {
                                        "0.0%".to_owned()
                                    };
                                    ui.label(egui::RichText::new(info).color(WHITE).monospace());
                                });
                            });
                            let dyn_frac = if tr.shaders.total > 0 {
                                s_frac
                            } else if tr.shaders.done {
                                1.0
                            } else if tr.shaders.cur > 0 {
                                // Progression animée croissante qui approche 0.95 sans stagner à 0%
                                let approx = (tr.shaders.cur as f32 / 12000.0).clamp(0.05, 0.92);
                                approx
                            } else {
                                0.0
                            };
                            let s_bar = egui::ProgressBar::new(dyn_frac)
                                .animate(!tr.shaders.done)
                                .text(if tr.shaders.done { "Shaders ready" } else { "Compiling shaders..." });
                            ui.add(s_bar);

                            ui.add_space(10.0);
                            let p_frac = if tr.pipelines_started { tr.pipelines.pct() } else { 0.0 };
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("2. PIPELINES").color(AMBER).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let p_info = if tr.pipelines.skipped {
                                        "SKIPPED".to_owned()
                                    } else if !tr.pipelines_started {
                                        "0.0%  (waiting for shaders)".to_owned()
                                    } else if tr.pipelines.done {
                                        if tr.pipelines.total > 0 {
                                            format!("100.0%  ({} / {})", tr.pipelines.total, tr.pipelines.total)
                                        } else {
                                            "100.0%  (cached)".to_owned()
                                        }
                                    } else if tr.pipelines.total > 0 {
                                        format!("{:.1}%  ({} / {})", p_frac * 100.0, tr.pipelines.cur, tr.pipelines.total)
                                    } else {
                                        format!("{:.1}%", p_frac * 100.0)
                                    };
                                    ui.label(egui::RichText::new(p_info).color(WHITE).monospace());
                                });
                            });
                            let p_text = if tr.pipelines.skipped {
                                "Pipelines skipped — launching game"
                            } else if !tr.pipelines_started {
                                "Waiting for shader pass to finish"
                            } else if tr.pipelines.done {
                                "Pipelines ready"
                            } else {
                                "Compiling pipelines..."
                            };
                            ui.add(egui::ProgressBar::new(p_frac).animate(tr.pipelines_started && !tr.pipelines.done).text(p_text));

                            if tr.pipelines_started && !tr.pipelines.done && !tr.pipelines.skipped {
                                ui.add_space(8.0);
                                let skip_btn = egui::Button::new(
                                    egui::RichText::new("SKIP PIPELINES & LAUNCH").color(WHITE).strong(),
                                ).fill(CORAL);
                                if ui.add(skip_btn).clicked() {
                                    self.launch_ctrl.request_skip_pipelines();
                                    self.status_msg = "Skipping pipelines and launching...".to_owned();
                                }
                            }
                        });
                    }
                }
                Tab::Upscaling => self.draw_settings_tab(ui, SettingTab::Upscaling),
                Tab::Display => self.draw_settings_tab(ui, SettingTab::Display),
                Tab::Graphics => self.draw_settings_tab(ui, SettingTab::Graphics),
                Tab::Controls => {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        self.draw_settings_tab_inline(ui, SettingTab::Controls);
                        ui.add_space(10.0);
                        section_card(ui, "KEY BINDINGS (bindings.ini)", |ui| {
                            ui.horizontal(|ui| {
                                if ui.button("Preset: GTA VI PC (AZERTY)").clicked() {
                                    self.bindings = bindings::KeyBindings::preset_gtavi_azerty();
                                    self.settings.set("VICTORY_MNK", "1");
                                    let _ = self.bindings.save(&self.bindings_path);
                                    self.save_all();
                                    self.status_msg = "Applied GTA VI PC (AZERTY) preset.".to_owned();
                                }
                                if ui.button("Preset: GTA VI PC (QWERTY)").clicked() {
                                    self.bindings = bindings::KeyBindings::preset_gtavi_qwerty();
                                    self.settings.set("VICTORY_MNK", "1");
                                    let _ = self.bindings.save(&self.bindings_path);
                                    self.save_all();
                                    self.status_msg = "Applied GTA VI PC (QWERTY) preset.".to_owned();
                                }
                                if ui.button(egui::RichText::new("Save Bindings").color(TEAL).strong()).clicked() {
                                    self.settings.set("VICTORY_MNK", "1");
                                    match self.bindings.save(&self.bindings_path) {
                                        Ok(()) => {
                                            self.save_all();
                                            self.status_msg = format!("Saved {}", self.bindings_path.display());
                                        }
                                        Err(e) => self.status_msg = format!("Bindings save error: {e}"),
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Vehicle Mode (toggle on F4): MoveUp = RT, MoveDown = LT, Space = RB (Handbrake), Mouse1 = LB (Drive-by).")
                                    .small()
                                    .color(MUTED),
                            );
                            ui.add_space(6.0);
                            egui::Grid::new("bindings_grid")
                                .num_columns(2)
                                .spacing([16.0, 6.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    for (key, val) in &mut self.bindings.entries {
                                        ui.label(
                                            egui::RichText::new(bindings::KeyBindings::label_for(key))
                                                .color(WHITE),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(val)
                                                .desired_width(220.0),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                    });
                },
                Tab::Updates => {
                    section_card(ui, "BINARY RELEASE UPDATES (GITHUB)", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Channel:");
                            for (channel, label) in [
                                (ReleaseChannel::Stable, "STABLE"),
                                (ReleaseChannel::PreRelease, "PRE-RELEASE"),
                            ] {
                                let active = self.cfg.release_channel == channel;
                                let btn = egui::Button::new(
                                    egui::RichText::new(label)
                                        .color(if active { TEAL } else { WHITE })
                                        .strong(),
                                )
                                .min_size(egui::Vec2::new(120.0, 24.0))
                                .fill(if active { ROW_HL } else { BG })
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if active { TEAL } else { BORDER },
                                ));
                                if ui.add_enabled(!self.upd_busy, btn).clicked() && !active {
                                    self.cfg.release_channel = channel;
                                    let _ = self.cfg.save();
                                    self.latest_release = None;
                                    self.push_log(format!(
                                        "Update channel set to {}.",
                                        channel.label()
                                    ));
                                    self.status_msg = format!("Update channel: {}", channel.label());
                                    self.check_updates();
                                }
                            }
                        });
                        if self.cfg.release_channel.is_pre_release() {
                            ui.label(
                                egui::RichText::new(
                                    "Pre-releases ship sensitive runtime changes first and can \
                                     break. Stable installs full releases only.",
                                )
                                .color(AMBER)
                                .size(11.0),
                            );
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(format!("Repository: {}", self.github_repo));
                            if ui
                                .add_enabled(!self.upd_busy, egui::Button::new("Check Updates"))
                                .clicked()
                            {
                                self.check_updates();
                            }
                            if let Some(rel) = self.latest_release.clone()
                                && rel.actionable()
                            {
                                let (verb, color) = if rel.is_downgrade() {
                                    ("Downgrade to", AMBER)
                                } else if rel.relation == ReleaseRelation::Different {
                                    ("Switch to", AMBER)
                                } else {
                                    ("Install", TEAL)
                                };
                                let response = ui
                                    .add_enabled(
                                        !self.upd_busy,
                                        egui::Button::new(
                                            egui::RichText::new(format!("{verb} {}", rel.tag))
                                                .color(color),
                                        ),
                                    )
                                    .on_hover_text(if rel.is_downgrade() {
                                        "Replaces the installed pre-release with the older stable build."
                                    } else {
                                        "Downloads the release and restarts the launcher."
                                    });
                                if response.clicked() {
                                    let (tx, rx) = mpsc::channel();
                                    self.upd_busy = true;
                                    self.upd_rx = Some(rx);
                                    spawn_apply_binary_update(rel, self.exe_path.clone(), tx);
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

        self.draw_crash_dialog(ctx);
    }

}

impl TequestaApp {
    /// The window a crash opens: what the run left behind, and the ways to send it.
    /// Nothing is sent by the launcher; the issue page opens in the browser, filled in.
    fn draw_crash_dialog(&mut self, ctx: &egui::Context) {
        let Some(crash) = &mut self.crash else {
            return;
        };
        let mut close = false;
        egui::Window::new("TEQUESTA STOPPED")
            .collapsible(false)
            .resizable(true)
            .default_size(egui::Vec2::new(760.0, 520.0))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "The game ended unexpectedly (exit code {}).",
                        crash.code
                    ))
                    .color(CORAL)
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Send a report? It holds the failure, the backtrace, the GPU and settings \
                         lines, the end of the session log, and the title's crash log when there is \
                         one. Nothing is sent unless you send it: the issue opens in your browser \
                         for you to submit, or Copy issue puts a Markdown summary on the clipboard.",
                    )
                    .color(MUTED)
                    .size(12.0),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(crash.headline())
                        .monospace()
                        .size(12.0)
                        .color(WHITE),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "report: {}",
                        crash
                            .report_path
                            .as_ref()
                            .map_or_else(|| "(none written)".to_owned(), |path| path.display().to_string())
                    ))
                    .monospace()
                    .size(10.0)
                    .color(MUTED),
                );
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        let shown: String = crash
                            .report
                            .lines()
                            .filter(|line| !line.starts_with("setting=") || line.contains("LEAVE_OUT") || line.contains("DLSS"))
                            .take(80)
                            .collect::<Vec<_>>()
                            .join("\n");
                        ui.label(egui::RichText::new(shown).monospace().size(10.5).color(MUTED));
                    });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let slug = self.github_repo.clone();
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("OPEN A GITHUB ISSUE").strong().color(TEAL))
                                .min_size(egui::Vec2::new(205.0, 30.0)),
                        )
                        .clicked()
                    {
                        crash.open_issue(&slug);
                    }
                    if ui.button("Copy issue").clicked() {
                        ctx.copy_text(crash.summary_markdown());
                        crash.status = "Issue summary copied to the clipboard.".to_owned();
                    }
                    if ui.button("Save report...").clicked() {
                        let suggested = crash
                            .log_path
                            .as_ref()
                            .and_then(|log| log.file_stem().map(|stem| format!("{}-report.zip", stem.to_string_lossy())))
                            .unwrap_or_else(|| "tequesta-report.zip".to_owned());
                        if let Some(path) = rfd::FileDialog::new()
                            .set_file_name(suggested)
                            .add_filter("Zip", &["zip"])
                            .save_file()
                        {
                            crash.save(&path);
                        }
                    }
                    if ui.button("Copy raw report").clicked() {
                        ctx.copy_text(crash.redacted_report());
                        crash.status = "Report copied to the clipboard (paths redacted).".to_owned();
                    }
                    if ui.button("Dismiss").clicked() {
                        close = true;
                    }
                });
                if !crash.status.is_empty() {
                    ui.label(egui::RichText::new(&crash.status).color(AMBER).size(11.0));
                }
            });
        if close {
            self.crash = None;
        }
    }
}

/// The icon staged by `build.rs` from `assets/tequesta.ico` (empty when the
/// branding assets are absent, in which case the window keeps the default).
const APP_ICON: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tequesta.ico"));

/// Returns the largest PNG-compressed image of an `.ico` container. The
/// launcher's icon is PNG-based; the BMP variant is left to the fallback.
fn png_from_ico(ico: &[u8]) -> Option<&[u8]> {
    if ico.len() < 6 || ico[0..4] != [0, 0, 1, 0] {
        return None;
    }
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut best: Option<(u32, &[u8])> = None;
    for i in 0..count {
        let entry = 6 + i * 16;
        if entry + 16 > ico.len() {
            break;
        }
        let width = if ico[entry] == 0 {
            256
        } else {
            u32::from(ico[entry])
        };
        let size = u32::from_le_bytes(ico[entry + 8..entry + 12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(ico[entry + 12..entry + 16].try_into().ok()?) as usize;
        let Some(data) = ico.get(offset..offset.checked_add(size)?) else {
            continue;
        };
        if data.starts_with(b"\x89PNG\r\n\x1a\n") && best.is_none_or(|(w, _)| width > w) {
            best = Some((width, data));
        }
    }
    best.map(|(_, png)| png)
}

fn load_viewport_icon() -> Option<egui::IconData> {
    // Same artwork as the executable's Win32 resource, embedded at build time
    // so the taskbar and alt-tab entry match even when the assets folder is
    // not next to the installed launcher.
    if let Some(png) = png_from_ico(APP_ICON) {
        if let Ok(icon) = eframe::icon_data::from_png_bytes(png) {
            return Some(icon);
        }
    }

    // Older packages shipped a raw RGBA sidecar; keep reading it if present.
    let candidates = [
        PathBuf::from("assets/tequesta_256.rgba"),
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("assets/tequesta_256.rgba")))
            .unwrap_or_default(),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/tequesta_256.rgba"),
    ];

    for path in candidates {
        if !path.is_file() {
            continue;
        }
        if let Ok(bytes) = std::fs::read(&path) {
            if bytes.len() >= 8 {
                let w = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                let h = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                let rgba = bytes[8..].to_vec();
                if w > 0 && h > 0 && rgba.len() == (w as usize) * (h as usize) * 4 {
                    return Some(egui::IconData {
                        rgba,
                        width: w,
                        height: h,
                    });
                }
            }
        }
    }
    None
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
        let hardware = hardware::detect();
        let recommended =
            victory_presets::recommend(hardware.ram_bytes, hardware.vram_bytes, hardware.cores);
        let loaded = VictorySettings::load_with_status(&settings_path, Some(hardware.cores));
        let mut settings = loaded.settings;
        if !loaded.preset_recorded {
            settings.apply_preset(recommended);
            let _ = settings.save(&settings_path);
        } else if loaded.dropped_legacy {
            let _ = settings.save(&settings_path);
        }
        let bindings_path = bindings::KeyBindings::file_path(&exe_dir, repo_dir.as_deref());
        let deps = detect_deps(&exe_dir, repo_dir.as_deref());
        let game_exe = PathBuf::from(cfg.game_exe.trim());
        if let Some(runtime_exe) =
            resolve_runtime_exe(&exe_dir, repo_dir.as_deref(), &cfg.build_profile)
        {
            if game_exe.is_file() {
                let work_dir = repo_dir.unwrap_or(exe_dir);
                let (console, env_vars) =
                    build_launch_env(&settings, &deps, &settings_path, &bindings_path, &exe_path);
                let preload = std::env::var_os("VICTORY_PRELOAD").is_some_and(|v| v == "1");
                let code = spawn_runtime(runtime_exe, game_exe, work_dir, console, env_vars, preload, LaunchControl::new(), None)
                    .join()
                    .unwrap_or(1);
                std::process::exit(code);
            }
        }
    }

    let options = eframe::NativeOptions {
        viewport: if let Some(icon) = load_viewport_icon() { egui::ViewportBuilder::default().with_icon(icon) } else { egui::ViewportBuilder::default() }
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
