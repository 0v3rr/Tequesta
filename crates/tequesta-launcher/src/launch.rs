use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::config::{
    DLSS_VAR, FG_TYPE_VAR, FPS_VAR, FRAMEGEN_VAR, PRESET_VAR, RES_VAR, VictorySettings,
};
use crate::deps::DepsStatus;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PreloadPhase {
    Shaders,
    Pipelines,
}

#[derive(Clone)]
pub struct LaunchControl {
    pub skip_pipelines: Arc<AtomicBool>,
    pub active_child_pid: Arc<Mutex<Option<u32>>>,
}

impl LaunchControl {
    pub fn new() -> Self {
        Self {
            skip_pipelines: Arc::new(AtomicBool::new(false)),
            active_child_pid: Arc::new(Mutex::new(None)),
        }
    }

    pub fn request_skip_pipelines(&self) {
        self.skip_pipelines.store(true, Ordering::SeqCst);
        if let Ok(guard) = self.active_child_pid.lock() {
            if let Some(pid) = *guard {
                kill_pid(pid);
            }
        }
    }
}

fn kill_pid(pid: u32) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                if entry.th32ProcessID == pid || entry.th32ParentProcessID == pid {
                    let h = OpenProcess(PROCESS_TERMINATE, 0, entry.th32ProcessID);
                    if !h.is_null() {
                        let _ = TerminateProcess(h, 0);
                        CloseHandle(h);
                    }
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
}

pub enum GameEvent {
    Started {
        log_path: PathBuf,
        started: SystemTime,
    },
    PreloadProgress { phase: PreloadPhase, cur: usize, total: usize },
    PreloadPipelinesSkipped,
    LogLine(String),
    Exited(Result<i32, String>),
}

/// Terminates any lingering `victory.exe` or `tequesta-runtime.exe` processes.
pub fn kill_ghost_runtimes() -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

    let mut killed = 0usize;
    let my_pid = std::process::id();

    // SAFETY: Win32 Toolhelp snapshot with valid struct size.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return 0;
    }

    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

    // SAFETY: `entry` is initialized with `dwSize`.
    let mut has_next = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while has_next {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        let lower = name.to_ascii_lowercase();
        if entry.th32ProcessID != my_pid
            && (lower == "victory.exe" || lower == "tequesta-runtime.exe")
        {
            // SAFETY: terminating target process handle and closing it immediately.
            let proc_handle = unsafe { OpenProcess(PROCESS_TERMINATE, 0, entry.th32ProcessID) };
            if !proc_handle.is_null() {
                let ok = unsafe { TerminateProcess(proc_handle, 1) };
                if ok != 0 {
                    killed += 1;
                }
                unsafe { CloseHandle(proc_handle) };
            }
        }
        // SAFETY: `entry` remains valid for iteration.
        has_next = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    // SAFETY: snapshot is a valid handle.
    unsafe { CloseHandle(snapshot) };
    killed
}

/// Resolves the runtime executable (`tequesta-runtime.exe` beside launcher, or dev `target/<profile>/victory.exe`).
pub fn resolve_runtime_exe(
    exe_dir: &Path,
    repo_dir: Option<&Path>,
    build_profile: &str,
) -> Option<PathBuf> {
    let release_runtime = exe_dir.join("tequesta-runtime.exe");
    if release_runtime.is_file() {
        return Some(release_runtime);
    }
    if let Some(repo) = repo_dir {
        let profile = if build_profile == "diag" {
            "diag"
        } else {
            "release"
        };
        let dev_victory = repo.join("target").join(profile).join("victory.exe");
        if dev_victory.is_file() {
            return Some(dev_victory);
        }
    }
    let fallback_victory = exe_dir.join("victory.exe");
    fallback_victory.is_file().then_some(fallback_victory)
}

/// Builds the full `VICTORY_*` environment matching `scripts/play-foxhound.ps1`.
pub fn build_launch_env(
    settings: &VictorySettings,
    deps: &DepsStatus,
    settings_file: &Path,
    bindings_file: &Path,
    launcher_exe: &Path,
) -> (String, BTreeMap<String, String>) {
    let mut env: BTreeMap<String, String> = BTreeMap::new();
    let baseline = [
        ("VICTORY_THIN", "1"),
        ("VICTORY_JOIN_PARTS", "8"),
        ("VICTORY_RELAY", "2"),
        ("VICTORY_RELAY_COPY", "1"),
        ("VICTORY_WIDE_BACK", "1"),
        ("VICTORY_CARD_REHASH_RUNS", "1"),
        ("VICTORY_JOIN_COPIES", "1"),
        ("VICTORY_CARD_STEPS", "2"),
        ("VICTORY_CARD_AWAKE", "1"),
        ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
        ("VICTORY_INDIRECT_WINDOW", "1"),
        ("VICTORY_INDIRECT_BATCH", "2"),
        ("VICTORY_UPLOAD_AHEAD", "1"),
        ("VICTORY_SHOW_AFTER", "1"),
        ("VICTORY_MAP_THREADS", "1"),
        ("VICTORY_WC_NO_BACK", "1"),
        ("VICTORY_WC_NO_BACK_MIN_KB", "1024"),
        ("VICTORY_SOFT_VIEWS", "copies"),
        ("VICTORY_TEXTURE_POOL", "1"),
        ("VICTORY_RIPE_BLOCKS", "0"),
        ("VICTORY_TEXTURE_NO_WAIT", "1"),
        ("VICTORY_TEXTURE_CATCHUP", "0"),
        ("VICTORY_TEXTURE_STAGE_MS", "32"),
        ("VICTORY_LEVELS_ON_DEMAND", "0"),
        ("VICTORY_PRELUDE_UPLOADS", "1"),
        ("VICTORY_SHOW_NEW_LATER", "1"),
        ("VICTORY_POOL_SMALL", "0"),
        ("VICTORY_TABLED_REREAD", "1"),
        ("VICTORY_QUEUE_HOST_TEXTURES", "0"),
        ("VICTORY_HEAP_SYNC_FIRST", "1"),
        ("VICTORY_SYNC_IN_PLACE", "1"),
        ("VICTORY_SPANS_QUICK", "1"),
        ("VICTORY_SYNC_FINE", "1"),
        ("VICTORY_HEAP_SYNC_AT_SUBMIT", "1"),
        ("VICTORY_AMBIENT", "0.8"),
        ("VICTORY_AMBIENT_AIR", "1.5"),
        ("VICTORY_AMBIENT_SPECULAR", "1"),
        ("VICTORY_EARLY_DEPTH", "1"),
        ("VICTORY_LEAVE_OUT", "731a39171b568298"),
        ("VICTORY_PIPELINE_BOOK", "1"),
        ("VICTORY_PIPELINE_LOWEST", "0"),
        ("VICTORY_PIPELINE_WORKERS", "12"),
        ("VICTORY_PIPELINE_SLOW", "0"),
        ("VICTORY_SLOT_EVICT", "1"),
        ("VICTORY_ALLOCATOR_TRIM", "1"),
        ("VICTORY_BUDGET_PACK", "1"),
    ];
    for (k, v) in baseline {
        env.insert(k.to_owned(), v.to_owned());
    }

    let console = "series-x".to_owned();
    let res = match settings.get(RES_VAR) {
        "1080to1440" => "1080to1440",
        "4k" => "4k",
        _ => "1440",
    };
    let dlss = match settings.get(DLSS_VAR) {
        "off" | "dlaa" | "quality" | "balanced" | "performance" | "ultraperformance" => {
            settings.get(DLSS_VAR)
        }
        _ => "quality",
    };
    let fg_x: u32 = settings
        .get(FRAMEGEN_VAR)
        .parse::<u32>()
        .ok()
        .filter(|&n| (2..=6).contains(&n))
        .unwrap_or(0);
    let fg_enabled = fg_x >= 2;
    let fg_type = match settings.get(FG_TYPE_VAR) {
        "dlss" | "fsr" => settings.get(FG_TYPE_VAR),
        _ => "auto",
    };
    let fps_wanted: u32 = settings
        .get(FPS_VAR)
        .parse::<u32>()
        .ok()
        .filter(|&n| (1..=1000).contains(&n))
        .unwrap_or(1000);

    if res == "1440" {
        env.insert("VICTORY_NATIVE_1440P".to_owned(), "1".to_owned());
    } else if res == "1080to1440" {
        env.insert("VICTORY_RENDER_1080P".to_owned(), "1".to_owned());
    }

    // DLSS only with every file it needs: a Streamline folder without
    // nvngx_dlss.dll loads, says DLSS is supported, and then has no DLSS
    // context, so the title's upscaler (made for DLSS) draws nothing: a black
    // screen. Without DLSS the title keeps its own upscaling and shows a picture
    // (the launcher's badge and log say which file is missing).
    if dlss != "off"
        && deps.dlss_ready()
        && let Some(sl_dir) = &deps.streamline_dir
    {
        env.insert("VICTORY_DLSS".to_owned(), "1".to_owned());
        env.insert("VICTORY_DLSS_MODE".to_owned(), dlss.to_owned());
        env.insert(
            "VICTORY_STREAMLINE_DIR".to_owned(),
            sl_dir.to_string_lossy().into_owned(),
        );
        // Frame Generation on top of DLSS only when its own files are there too:
        // `VICTORY_FRAMEGEN` without them makes the runtime ask Streamline for a
        // feature that cannot start.
        if fg_enabled && deps.fg_ready() {
            env.insert("VICTORY_FRAMEGEN".to_owned(), "1".to_owned());
            env.insert("VICTORY_FRAMEGEN_X".to_owned(), fg_x.to_string());
            env.insert(
                "VICTORY_TEXTURE_ROOM_PERCENT".to_owned(),
                if fg_x > 2 { "74" } else { "80" }.to_owned(),
            );
        }
    }

    if fg_type != "dlss"
        && fg_enabled
        && let Some(fx_dir) = &deps.fidelityfx_dir
    {
        env.insert("VICTORY_FSR_FRAMEGEN".to_owned(), "1".to_owned());
        env.insert(
            "VICTORY_FIDELITYFX_DIR".to_owned(),
            fx_dir.to_string_lossy().into_owned(),
        );
        if fg_type == "fsr" {
            env.remove("VICTORY_FRAMEGEN");
        }
        env.entry("VICTORY_FRAMEGEN_X".to_owned())
            .or_insert_with(|| fg_x.to_string());
        env.entry("VICTORY_TEXTURE_ROOM_PERCENT".to_owned())
            .or_insert_with(|| "80".to_owned());
    }

    if fps_wanted >= 1000 {
        env.insert("VICTORY_FRAME_INTERVAL_MS".to_owned(), "0".to_owned());
        env.insert("VICTORY_TITLE_FPS".to_owned(), "59".to_owned());
    } else {
        let interval = format!("{:.3}", 1000.0 / f64::from(fps_wanted));
        env.insert("VICTORY_FRAME_INTERVAL_MS".to_owned(), interval);
    }

    for (k, v) in &settings.values {
        if k.starts_with("VICTORY_MENU_") {
            continue;
        }
        if v.is_empty() {
            env.remove(k);
        } else {
            env.insert(k.clone(), v.clone());
        }
    }

    env.insert(PRESET_VAR.to_owned(), settings.get(PRESET_VAR).to_owned());
    env.insert(RES_VAR.to_owned(), res.to_owned());
    env.insert(
        DLSS_VAR.to_owned(),
        if env.get("VICTORY_DLSS").is_some_and(|v| v == "1") {
            dlss.to_owned()
        } else {
            "off".to_owned()
        },
    );
    let fg_active = env.get("VICTORY_FRAMEGEN").is_some_and(|v| v == "1")
        || env.get("VICTORY_FSR_FRAMEGEN").is_some_and(|v| v == "1");
    env.insert(
        FRAMEGEN_VAR.to_owned(),
        if fg_active {
            env.get("VICTORY_FRAMEGEN_X")
                .cloned()
                .unwrap_or_else(|| fg_x.to_string())
        } else {
            "0".to_owned()
        },
    );
    env.insert(FG_TYPE_VAR.to_owned(), fg_type.to_owned());
    env.insert(FPS_VAR.to_owned(), fps_wanted.to_string());
    // Only when CUSTOM KEY BINDINGS is ON (`VICTORY_MNK=1`) and the keyboard
    // is a device (`VICTORY_KEYBOARD=0`: gamepad only, no binds): passing the
    // file otherwise made the runtime read keyboard binds and (before the
    // XInput fix) drop the pads.
    let keyboard_on = settings.get("VICTORY_KEYBOARD") != "0";
    if settings.get("VICTORY_MNK") == "1" && keyboard_on && bindings_file.is_file() {
        env.insert(
            "VICTORY_MNK_BINDINGS".to_owned(),
            bindings_file.to_string_lossy().into_owned(),
        );
    }
    env.insert(
        "VICTORY_MENU_FILE".to_owned(),
        settings_file.to_string_lossy().into_owned(),
    );
    // The build the launcher is: a crash report names it, and the runtime has no other way
    // to know (its own crate version stays 0.1.4).
    env.insert("TEQUESTA_APP_VERSION".to_owned(), env!("TEQUESTA_VERSION").to_owned());
    env.insert(
        "VICTORY_MENU_PLAY".to_owned(),
        launcher_exe.to_string_lossy().into_owned(),
    );
    env.insert("VICTORY_MENU_ARGS".to_owned(), "--auto-launch".to_owned());

    (console, env)
}

pub fn spawn_runtime(
    runtime_exe: PathBuf,
    game_exe: PathBuf,
    work_dir: PathBuf,
    console: String,
    mut env_vars: BTreeMap<String, String>,
    preload: bool,
    control: LaunchControl,
    tx: Option<mpsc::Sender<GameEvent>>,
) -> std::thread::JoinHandle<i32> {
    std::thread::spawn(move || {
        let started = SystemTime::now();
        kill_ghost_runtimes();

        let log_path = make_log_path();
        let runtime_log_path = runtime_log_path(&log_path);
        // The runtime writes its own tracing file here. It is separate from the
        // launcher's capture so each line is in exactly one file, and the crash
        // report (`victory_core::crash`) can read it through VICTORY_LOG_FILE.
        env_vars.insert(
            "VICTORY_LOG_FILE".to_owned(),
            runtime_log_path.to_string_lossy().into_owned(),
        );
        if let Some(tx) = &tx {
            let _ = tx.send(GameEvent::Started {
                log_path: log_path.clone(),
                started,
            });
        }

        let mut log_file = std::fs::File::create(&log_path).ok();
        if let Some(f) = log_file.as_mut() {
            let _ = writeln!(
                f,
                "# console={console} preload={preload} runtime={} runtime_log={}",
                runtime_exe.display(),
                runtime_log_path.display()
            );
        }

        if preload {
            let game_dir = game_exe
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from("."));
            if let Some(tx) = &tx {
                let _ = tx.send(GameEvent::LogLine(
                    "Preloading shaders before starting game...".to_owned(),
                ));
            }
            let _ = run_step(
                &runtime_exe,
                &[
                    "preload",
                    &game_dir.to_string_lossy(),
                ],
                &work_dir,
                &env_vars,
                Some(&control),
                log_file.as_mut(),
                tx.as_ref(),
            );
        }

        let code = run_step(
            &runtime_exe,
            &[
                "run",
                &game_exe.to_string_lossy(),
                "--console",
                &console,
                "--execute",
            ],
            &work_dir,
            &env_vars,
            None,
            log_file.as_mut(),
            tx.as_ref(),
        );

        match code {
            Ok(c) => {
                if let Some(tx) = &tx {
                    let _ = tx.send(GameEvent::Exited(Ok(c)));
                }
                c
            }
            Err(e) => {
                if let Some(tx) = &tx {
                    let _ = tx.send(GameEvent::Exited(Err(e)));
                }
                1
            }
        }
    })
}

fn parse_shaders_in_cache_count(line: &str) -> Option<usize> {
    let clean = strip_ansi_escapes(line);
    let idx = clean.find(" shaders in the cache")?;
    let before = clean[..idx].trim();
    let num_str = before.split_whitespace().last()?;
    num_str.parse::<usize>().ok()
}

fn parse_pipelines_start(line: &str) -> Option<(usize, usize)> {
    let clean = strip_ansi_escapes(line);
    if !clean.contains(" pipelines known") {
        return None;
    }
    if let Some(idx) = clean.find(" to make") {
        let num_str = clean[..idx].trim().split_whitespace().last()?;
        if let Ok(total) = num_str.parse::<usize>() {
            return Some((0, total));
        }
    }
    let idx = clean.find(" pipelines known")?;
    let total = clean[..idx].trim().split_whitespace().last()?.parse::<usize>().ok()?;
    Some((0, total))
}

fn parse_pipelines_progress(line: &str) -> Option<(usize, usize)> {
    let clean = strip_ansi_escapes(line);
    let idx = clean.find(" of ")?;
    let cur = clean[..idx].trim().split_whitespace().last()?.parse::<usize>().ok()?;
    let after = clean[idx + 4..].trim();
    let tot_token = after.split(|c: char| c.is_whitespace() || c == ',').next()?;
    let total = tot_token.parse::<usize>().ok()?;
    if total > 0 && cur <= total {
        Some((cur, total))
    } else {
        None
    }
}

/// Reads a pipe line by line without ever rejecting a whole stream because
/// one line is not UTF-8. `BufRead::lines` stops at the first invalid byte;
/// `read_until` plus a lossy conversion keeps every later line.
fn read_pipe<R: BufRead>(mut reader: R, tx: mpsc::Sender<String>) {
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) => break,
            Ok(_) => {
                while buf.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
                    buf.pop();
                }
                if tx.send(String::from_utf8_lossy(&buf).into_owned()).is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn strip_ansi_escapes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if chars.peek() == Some(&'[') {
                let _ = chars.next();
                while let Some(&nc) = chars.peek() {
                    let _ = chars.next();
                    if nc.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn run_step(
    runtime_exe: &Path,
    args: &[&str],
    work_dir: &Path,
    env_vars: &BTreeMap<String, String>,
    control: Option<&LaunchControl>,
    mut log_file: Option<&mut std::fs::File>,
    tx: Option<&mpsc::Sender<GameEvent>>,
) -> Result<i32, String> {
    let mut cmd = Command::new(runtime_exe);
    cmd.args(args)
        .current_dir(work_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);

    let keep = [
        "VICTORY_CONFIG",
        "VICTORY_GAME_DIR",
        "VICTORY_CACHE_DIR",
        "VICTORY_DATA_DIR",
        "VICTORY_STREAMLINE_DIR",
        "VICTORY_FIDELITYFX_DIR",
    ];
    for (k, _) in std::env::vars() {
        if k.starts_with("VICTORY_") && !keep.contains(&k.as_str()) {
            cmd.env_remove(&k);
        }
    }
    for (k, v) in env_vars {
        cmd.env(k, v);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to start {}: {e}", runtime_exe.display()))?;
    if let Some(ctrl) = control {
        if let Ok(mut g) = ctrl.active_child_pid.lock() {
            *g = Some(child.id());
        }
    }

    let (line_tx, line_rx) = mpsc::channel::<String>();
    if let Some(stdout) = child.stdout.take() {
        let tx_out = line_tx.clone();
        std::thread::spawn(move || read_pipe(BufReader::new(stdout), tx_out));
    }
    if let Some(stderr) = child.stderr.take() {
        let tx_err = line_tx.clone();
        std::thread::spawn(move || read_pipe(BufReader::new(stderr), tx_err));
    }
    drop(line_tx);

    let mut in_pipelines = false;
    let mut skipped = false;
    loop {
        if in_pipelines && control.is_some_and(|c| c.skip_pipelines.load(Ordering::SeqCst)) {
            let _ = Command::new("taskkill")
                .args(["/F", "/T", "/PID", &child.id().to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            let _ = child.kill();
            skipped = true;
            break;
        }
        let line = match line_rx.recv_timeout(std::time::Duration::from_millis(150)) {
            Ok(l) => l,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        if let Some(f) = log_file.as_deref_mut() {
            let _ = writeln!(f, "{line}");
        }
        if let Some(rest) = line.strip_prefix("TEQUESTA_PROGRESS ") {
            let mut parts = rest.split_whitespace();
            if let (Some(phase_str), Some(cur_s), Some(tot_s)) = (parts.next(), parts.next(), parts.next()) {
                if let (Ok(cur), Ok(total)) = (cur_s.parse::<usize>(), tot_s.parse::<usize>()) {
                    let phase = if phase_str == "pipelines" {
                        in_pipelines = true;
                        PreloadPhase::Pipelines
                    } else {
                        PreloadPhase::Shaders
                    };
                    if let Some(tx) = tx {
                        let _ = tx.send(GameEvent::PreloadProgress { phase, cur, total });
                    }
                    continue;
                }
            }
        }
        if let Some((cur, total)) = parse_pipelines_start(&line) {
            in_pipelines = true;
            if let Some(tx) = tx {
                let _ = tx.send(GameEvent::PreloadProgress {
                    phase: PreloadPhase::Pipelines,
                    cur,
                    total,
                });
            }
        } else if in_pipelines {
            if let Some((cur, total)) = parse_pipelines_progress(&line) {
                if let Some(tx) = tx {
                    let _ = tx.send(GameEvent::PreloadProgress {
                        phase: PreloadPhase::Pipelines,
                        cur,
                        total,
                    });
                }
            }
        } else if let Some(n) = parse_shaders_in_cache_count(&line) {
            if let Some(tx) = tx {
                let _ = tx.send(GameEvent::PreloadProgress {
                    phase: PreloadPhase::Shaders,
                    cur: n,
                    total: 0,
                });
            }
        }
        if let Some(tx) = tx {
            let _ = tx.send(GameEvent::LogLine(line));
        }
    }
    if let Some(ctrl) = control {
        if let Ok(mut g) = ctrl.active_child_pid.lock() {
            *g = None;
        }
    }
    if skipped {
        if let Some(tx) = tx {
            let _ = tx.send(GameEvent::PreloadPipelinesSkipped);
        }
        return Ok(0);
    }

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for runtime: {e}"))?;
    Ok(status.code().unwrap_or(1))
}

fn make_log_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let logs = base.join("victory").join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    logs.join(format!("tequesta-{secs}.log"))
}

/// The runtime's own tracing file, beside the launcher's capture: the crash
/// report reads this one, while the launcher keeps showing the other.
fn runtime_log_path(launcher_log: &Path) -> PathBuf {
    let stem = launcher_log
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "tequesta".to_owned());
    launcher_log.with_file_name(format!("{stem}-runtime.log"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn pipe_reader_keeps_lines_after_invalid_utf8() {
        let input = b"first\nbad \xff byte\r\nlast".to_vec();
        let (tx, rx) = mpsc::channel();
        read_pipe(Cursor::new(input), tx);
        let lines: Vec<String> = rx.try_iter().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "first");
        assert!(lines[1].contains('\u{fffd}'), "{:?}", lines[1]);
        assert_eq!(lines[2], "last");
    }

    #[test]
    fn startup_compute_prewarm_setting_reaches_runtime_environment_only_when_enabled() {
        let settings_path = Path::new("victory-settings.txt");
        let bindings_path = Path::new("bindings.ini");
        let launcher_path = Path::new("Tequesta.exe");
        let var = "VICTORY_PIPELINE_PREWARM_STARTUP_COMPUTE";
        let settings = VictorySettings::default();
        let (_, env) = build_launch_env(
            &settings,
            &DepsStatus::default(),
            settings_path,
            bindings_path,
            launcher_path,
        );
        assert!(!env.contains_key(var));

        let mut settings = settings;
        settings.set(var, "1");
        let (_, env) = build_launch_env(
            &settings,
            &DepsStatus::default(),
            settings_path,
            bindings_path,
            launcher_path,
        );
        assert_eq!(env.get(var).map(String::as_str), Some("1"));
    }

    #[test]
    fn the_runtime_log_sits_beside_the_launcher_log() {
        let launcher = Path::new(r"C:\logs\tequesta-123.log");
        assert_eq!(
            runtime_log_path(launcher),
            Path::new(r"C:\logs\tequesta-123-runtime.log")
        );
    }
}

