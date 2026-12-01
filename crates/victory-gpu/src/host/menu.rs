//! The F1 settings menu. F1 shows and hides it while our window has the
//! focus; Up/Down pick a setting, Left/Right change it, Enter runs the line
//! picked (save, save and restart, preload shaders, reset, close), Esc
//! closes. Preloading saves, ends this run and has the launcher make every
//! shader before the title starts again (`VICTORY_PRELOAD=1`, `victory
//! preload`); it asks for a second Enter first. While it is
//! shown the title sees no keyboard (`crate::SETTINGS_MENU_OPEN`, read by the
//! input module); a pad still works.
//!
//! The settings are read once at start, so a change is saved at once (as well as by the save
//! lines) to the file
//! `VICTORY_MENU_FILE` names (`scripts\play-foxhound.ps1` sets it to
//! `victory-settings.txt` in the repository's folder and applies it at every
//! start) and takes effect at the next start; "SAVE AND RESTART" starts the
//! launcher again (`VICTORY_MENU_PLAY`, with `VICTORY_MENU_ARGS`) and ends
//! this run. The `VICTORY_MENU_...` settings are the launcher's own choices
//! (DLSS mode, frame generation, resolution, frame rate, display), which it
//! turns into the layer's switches; the others are the switches themselves.
//! The performance presets (Low, Medium, High, Ultra, Custom) come from
//! `victory-presets`, the same list the launcher applies.
//!
//! In every build, as the stats panel is. Drawn as
//! that panel is: white text on a black box, copied onto the swap chain's
//! buffer, in the middle of the picture.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_LBUTTON, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
};

use super::font::{colours, glyph};
use super::{Host, HostList, transition};

const GLYPH: (u32, u32) = (5, 7);
const CELL: (u32, u32) = (6, 9);
const COLUMNS: u32 = 60;
const MENU_W: u32 = 760;
const MENU_H: u32 = 672;
const PRESET_Y: u32 = 54;
const PRESET_H: u32 = 34;
const PRESET_W: u32 = 140;
const PRESET_XS: [u32; 5] = [24, 170, 316, 462, 608];
const BODY_TOP: u32 = 110;
const BODY_BOTTOM: u32 = 592;
const SECTION_H: u32 = 20;
const ROW_H: u32 = 28;
const VISIBLE_ROWS: usize = 18;
/// Rows of the text fallback used by the key-binding and save-picking pages.
const ROWS: usize = 20;
/// Lines of the box: a title, a help line, a blank, the settings shown, a
/// blank, what the line picked does (`ABOUT`, else blank), a note and the
/// repository's link.
#[cfg(test)]
const LINES: u32 = ROWS as u32 + 9;
/// The action that preloads shaders, and what is said of it while it is picked.
const PRELOAD: usize = 2;
const ABOUT_PRELOAD: [&str; 3] = [
    "MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN.",
    "TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE.",
    "A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD.",
];
const PRESET: &str = victory_presets::PRESET_VAR;
const ABOUT_PRESET: [&str; 3] = victory_presets::ABOUT;
/// The actions that export and import the game's save (`crate::save_share`), and what is said
/// of them while they are picked.
const EXPORT: usize = 4;
const IMPORT: usize = 5;
const ABOUT_EXPORT: [&str; 3] = [
    "MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF",
    "GAME_SCARLETT_MASTER.EXE. SEND THAT ZIP TO SHARE IT.",
    "YOUR SAVE STAYS AS IT IS. GAME SETTINGS ARE LEFT OUT.",
];
const ABOUT_IMPORT: [&str; 3] = [
    "PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF",
    "GAME_SCARLETT_MASTER.EXE, THEN PRESS ENTER HERE AND",
    "PICK IT FROM THE LIST. YOUR GAME SETTINGS ARE KEPT.",
];
/// The list IMPORT SAVE opens: the saves in `Saves`, then a line back to the settings.
const PICK_TITLE: &str = "IMPORT SAVE                       ESC GOES BACK";
const PICK_HELP: &str = "UP/DOWN PICK  ENTER TWICE IMPORTS IT";
const PICK_NONE: &str = "  NONE YET: PUT A SAVE ZIP INTO SAVES IN THE GAME FOLDER";
const PICK_BACK: &str = "BACK TO THE SETTINGS";
const ABOUT_PICK: [&str; 3] = [
    "THE SAVE ZIPS IN SAVES, IN THE GAME FOLDER, NEWEST FIRST.",
    "ENTER TWICE: THE GAME RESTARTS WITH THE SAVE PICKED.",
    "YOUR OLD SAVE IS ZIPPED INTO SAVES FIRST, SO IT IS KEPT.",
];
/// The note after the first Enter on a save in the list: the second one imports it.
const CONFIRM_IMPORT: &str = "ENTER AGAIN: IMPORT IT AND RESTART THE GAME";
/// The longest save name shown in the list.
const IMPORT_NAME: usize = 56;

/// A save's file name as the menu's letters can show it.
fn shown_name(name: &str) -> String {
    name.chars()
        .map(|c| c.to_ascii_uppercase())
        .map(|c| if c.is_ascii() && glyph(c as u8) != glyph(b'#') { c } else { '-' })
        .take(IMPORT_NAME)
        .collect()
}

fn compile_line() -> Option<String> {
    let shaders = super::shader_compilations_active();
    let pipelines = crate::pipeline::making();
    (shaders != 0 || pipelines != 0)
        .then(|| format!("SHADERS {shaders}  |  PIPELINES {pipelines}"))
}

enum DisplayRow {
    Section(&'static str),
    Item(usize),
}

enum MouseClick {
    Preset(usize),
    Row { row: usize, change: bool, activate: bool },
}

fn section(item: &Item) -> &'static str {
    match item.var {
        PRESET | DLSS | "VICTORY_DLSS_PRESET" | FRAMEGEN | "VICTORY_MENU_FG_TYPE" | MFG => "UPSCALING & FG",
        "VICTORY_MENU_RES" | "VICTORY_FULLSCREEN" | "VICTORY_TEARING" | "VICTORY_MENU_FPS"
        | "VICTORY_DISPLAY_REFRESH" => "DISPLAY & WINDOW",
        "VICTORY_KBM_NATIVE" | "VICTORY_MOUSE_SENS" | "VICTORY_MOUSE_CAPTURE"
        | "VICTORY_FPS_LINE" | "VICTORY_PANEL" | "VICTORY_MNK" | "VICTORY_KEYBOARD"
        | "VICTORY_GAMEPAD_SHIM" | BINDS | "VICTORY_IME_ENGLISH" => "CONTROLS & HUD",
        "VICTORY_TEXTURE_BUDGET_MB" | "VICTORY_VRAM_BUDGET_MB" | "VICTORY_TEXTURE_ROOM_PERCENT"
        | "VICTORY_TEXTURE_STAGE_MB" | "VICTORY_TEXTURE_FIRST_UPLOAD_MB"
        | "VICTORY_UPLOAD_POOL_MB" | "VICTORY_PIPELINE_WORKERS" | "VICTORY_PIPELINE_SLOW"
        | "VICTORY_LEVELS_ON_DEMAND" | "VICTORY_UPLOAD_AHEAD" | "VICTORY_TEXTURE_STAGE_MS"
        | "VICTORY_TEXTURE_CATCHUP" | "VICTORY_PRELUDE_UPLOADS" | "VICTORY_SLOT_EVICT"
        | "VICTORY_SLOT_EVICT_PERCENT" | "VICTORY_ALLOCATOR_TRIM" | "VICTORY_BUDGET_PACK" => {
            "MEMORY & TEXTURES"
        }
        _ => "GRAPHICS",
    }
}

/// The setting that turns MFG Unlocker on, and what is said of it while it is picked.
const MFG: &str = "VICTORY_MFG_UNLOCKER";
const ABOUT_MFG: [&str; 3] = [
    "A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS.",
    "ON: DOWNLOADED FROM ITS GITHUB AT THE NEXT START, THEN RUN.",
    "NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF.",
];
/// The DLSS setting, and what is said while it is picked on in a start without NVIDIA's files.
const DLSS: &str = "VICTORY_MENU_DLSS";
const ABOUT_NO_DLSS: [&str; 3] = [
    "THE NVIDIA DLSS FILES ARE NOT ON THIS PC YET: THEY ARE",
    "DOWNLOADED FROM NVIDIA ON GITHUB AT THE NEXT START",
    "(ABOUT 70 MB, ONCE). SAVE AND RESTART NOW DOES IT.",
];
/// Frame generation that this run did not start with: it is made ready only at a start with it
/// on (a start with it ready but off held some PCs at 14 fps, #515, #574), so turning it on takes
/// a restart; a run started with it on changes it, or turns it off, live.
const ABOUT_FRAMEGEN_RESTART: [&str; 3] = [
    "RESTART REQUIRED TO ENABLE FRAME GENERATION: THIS RUN",
    "STARTED WITHOUT IT. SAVE AND RESTART NOW TURNS IT ON.",
    "AFTER THAT IT CHANGES, OR TURNS OFF, LIVE.",
];
const FRAMEGEN: &str = "VICTORY_MENU_FRAMEGEN";
/// The note after the first Enter on it: the second one does it.
const CONFIRM_PRELOAD: &str = "ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD";
/// The last line of the box: where this build comes from.
const REPO: &str = "TEQUESTA | GTA VI";
const RIM: u32 = 4;
const UPLOADS: usize = 4;
const BG: [u8; 3] = [15, 14, 24];
const HEADER_BG: [u8; 3] = [24, 20, 36];
const BORDER: [u8; 3] = [82, 66, 108];
const ROW_HL: [u8; 3] = [44, 32, 62];
const WHITE: [u8; 3] = [246, 244, 250];
const MUTED: [u8; 3] = [172, 166, 194];
const CORAL: [u8; 3] = [255, 102, 140];
const AMBER: [u8; 3] = [255, 178, 84];
const TEAL: [u8; 3] = [72, 224, 212];
const RED: [u8; 3] = [245, 92, 96];

/// A setting: the variable, its name in the menu, the values it takes
/// (`""`: not set, the build's own default), and whether a change applies at once.
struct Item {
    var: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    live: bool,
}

const ON_UNSET: &[(&str, &str)] = &[("1", "ON"), ("", "OFF")];
const UNSET_ON: &[(&str, &str)] = &[("", "OFF"), ("1", "ON")];
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 OFF")];

/// The first value of each is what the launcher starts with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    Item { var: PRESET, label: "PERFORMANCE PRESET", values: victory_presets::CHOICES, live: false },
    // Upscaling and frame generation; these choices are consumed by the launcher at the next start.
    Item { var: "VICTORY_MENU_DLSS", label: "DLSS MODE", values: &[("quality", "QUALITY"), ("balanced", "BALANCED"), ("performance", "PERFORMANCE"), ("ultraperformance", "ULTRA PERFORMANCE"), ("dlaa", "DLAA (NATIVE)"), ("off", "OFF")], live: false },
    Item { var: "VICTORY_DLSS_PRESET", label: "DLSS MODEL", values: &[("", "DEFAULT"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")], live: false },
    Item { var: "VICTORY_MENU_FRAMEGEN", label: "FRAME GENERATION", values: &[("0", "OFF"), ("2", "2X"), ("3", "3X"), ("4", "4X"), ("5", "5X"), ("6", "6X (MOST)")], live: false },
    Item { var: "VICTORY_MENU_FG_TYPE", label: "FRAME GEN TYPE", values: &[("auto", "AUTO"), ("dlss", "DLSS"), ("fsr", "FSR 3 (OLDER CARDS)")], live: false },
    Item { var: MFG, label: "MFG UNLOCKER (MOD, RTX 20/30)", values: UNSET_ON, live: false },
    // Display: resolution, window mode, VSync and pacing (the launcher's own choices).
    Item { var: "VICTORY_MENU_RES", label: "RESOLUTION", values: &[("1440", "1440P NATIVE"), ("1080to1440", "1080P TO 1440P"), ("4k", "4K")], live: false },
    Item { var: "VICTORY_FULLSCREEN", label: "DISPLAY MODE", values: &[("", "WINDOWED"), ("1", "WINDOWED FULLSCREEN")], live: false },
    Item { var: "VICTORY_TEARING", label: "VSYNC", values: &[("0", "ON (NO TEARING)"), ("", "OFF (TEARING)")], live: false },
    Item { var: "VICTORY_MENU_FPS", label: "FRAME RATE CAP", values: &[("1000", "NONE"), ("120", "120"), ("60", "60"), ("30", "30 (THE GAME)")], live: false },
    Item { var: "VICTORY_DISPLAY_REFRESH", label: "REFRESH RATE", values: &[("", "DEFAULT"), ("120", "120 HZ"), ("144", "144 HZ"), ("165", "165 HZ"), ("240", "240 HZ")], live: false },
    // Graphics and rendering.
    Item { var: "VICTORY_WATER_LIGHT", label: "WATER LIGHT", values: &[("", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_AMBIENT", label: "LIGHT ESTIMATE", values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "OFF")], live: false },
    Item { var: "VICTORY_PROBE_NEUTRAL", label: "NEUTRAL PROBE LIGHT", values: &[("0.3", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_AMBIENT_SPECULAR", label: "REFLECTION ESTIMATE", values: ON_UNSET, live: false },
    Item { var: "VICTORY_AMBIENT_AIR", label: "FOG CAP", values: &[("1.5", "1.5"), ("1", "1"), ("2", "2"), ("", "NONE")], live: false },
    Item { var: "VICTORY_BVH_BUILDER", label: "RAY TRACING (SLOW, BROKEN)", values: UNSET_ON, live: false },
    // The decal heap's defragmentation runs by default (free since the wave64 lowering
    // stopped spinning: 18.7 against 18.0 fps at 1,000-1,500 draws, 2026-11-29). The heat
    // haze pass costs ~0.9 fps of the same scene and stays off unless asked for.
    Item { var: "VICTORY_LEAVE_OUT", label: "FACE RELOCATION AND HEAT HAZE", values: &[("731a39171b568298", "RELOCATION ON (DEFAULT)"), ("", "ALSO HEAT HAZE (-5%)"), ("02384a60fda6f2d0,731a39171b568298", "BOTH LEFT OUT")], live: false },
    Item { var: "VICTORY_EARLY_DEPTH", label: "EARLY DEPTH TEST", values: ON_UNSET, live: false },
    Item { var: "VICTORY_WC_NO_BACK", label: "SKIP BIG COPY-BACKS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_SOFT_VIEWS", label: "SOFT VIEWS (NO CUT FREEZES)", values: &[("copies", "ON"), ("", "OFF")], live: false },
    Item { var: "VICTORY_TEXTURE_NO_WAIT", label: "TEXTURE NO WAIT", values: ON_UNSET, live: false },
    Item { var: "VICTORY_RELAY", label: "RELAY (SPEED, TRIANGLES)", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_STEPS", label: "CARD STEPS", values: STAGES, live: false },
    Item { var: "VICTORY_PLACED_FILLS", label: "CONSTANTS AFTER PLACED COPIES", values: UNSET_ON, live: false },
    Item { var: "VICTORY_INDIRECT_BATCH", label: "INDIRECT BATCH", values: STAGES, live: false },
    Item { var: "VICTORY_CARD_BUFFERS_MIN_KB", label: "CARD COMPARES FROM (KB)", values: &[("64", "64"), ("1024", "1024")], live: false },
    Item { var: "VICTORY_PORT_CONSTANTS", label: "CONSTANTS HEAP IN PLACE", values: UNSET_ON, live: false },
    // THIN records the title's list calls on our threads: switches for it and for what goes with it.
    // Faces without skin come from the first start, before the pipelines are made, with THIN on or off
    // (PR 66: RTX 5070, 5070 Ti and 5080); on a Ryzen 5 9600X with an RTX 5080 THIN was the faster
    // (23.6 frames a second against 21.1, warm cache). Frame generation needs the line of submissions:
    // without THIN, ASYNC SUBMIT gives it.
    Item { var: "VICTORY_THIN", label: "THIN LISTS", values: ON_UNSET, live: false },
    Item { var: "VICTORY_JOIN_PARTS", label: "JOIN PARTS", values: &[("8", "8"), ("", "1 (OFF)")], live: false },
    Item { var: "VICTORY_ASYNC_SUBMIT", label: "ASYNC SUBMIT (FRAME GEN WITHOUT THIN)", values: UNSET_ON, live: false },
    // Memory, textures and pipelines: sized by the presets, adjustable here.
    Item { var: "VICTORY_TEXTURE_BUDGET_MB", label: "TEXTURE BUDGET (MB)", values: &[("1024", "1024"), ("1536", "1536"), ("2048", "2048"), ("3072", "3072"), ("4096", "4096"), ("6144", "6144")], live: false },
    Item { var: "VICTORY_VRAM_BUDGET_MB", label: "VRAM BUDGET (MB)", values: &[("4096", "4096"), ("6144", "6144"), ("8192", "8192"), ("9216", "9216"), ("10240", "10240"), ("12288", "12288"), ("14336", "14336")], live: false },
    Item { var: "VICTORY_TEXTURE_ROOM_PERCENT", label: "TEXTURE ROOM (%)", values: &[("72", "72"), ("78", "78"), ("80", "80"), ("82", "82"), ("84", "84"), ("86", "86"), ("90", "90")], live: false },
    Item { var: "VICTORY_TEXTURE_STAGE_MB", label: "TEXTURE STAGE (MB)", values: &[("64", "64"), ("128", "128"), ("256", "256"), ("512", "512")], live: false },
    Item { var: "VICTORY_TEXTURE_FIRST_UPLOAD_MB", label: "FIRST UPLOAD (MB)", values: &[("32", "32"), ("64", "64"), ("128", "128"), ("256", "256"), ("512", "512")], live: false },
    Item { var: "VICTORY_UPLOAD_POOL_MB", label: "UPLOAD POOL (MB)", values: &[("256", "256"), ("512", "512"), ("1024", "1024"), ("2048", "2048")], live: false },
    Item { var: "VICTORY_PIPELINE_WORKERS", label: "PIPELINE WORKERS", values: &[("2", "2"), ("3", "3"), ("4", "4"), ("5", "5"), ("6", "6"), ("8", "8"), ("10", "10"), ("12", "12"), ("14", "14"), ("16", "16")], live: false },
    Item { var: "VICTORY_PIPELINE_SLOW", label: "PIPELINE SLOW LIMIT", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_LEVELS_ON_DEMAND", label: "LEVELS ON DEMAND", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_UPLOAD_AHEAD", label: "UPLOAD AHEAD", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_TEXTURE_STAGE_MS", label: "TEXTURE STAGE (MS)", values: &[("16", "16"), ("24", "24"), ("32", "32"), ("48", "48"), ("64", "64")], live: false },
    Item { var: "VICTORY_TEXTURE_CATCHUP", label: "TEXTURE CATCH-UP", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_PRELUDE_UPLOADS", label: "PRELUDE UPLOADS", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_SLOT_EVICT", label: "SLOT EVICTION", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_SLOT_EVICT_PERCENT", label: "SLOT EVICT (%)", values: &[("70", "70"), ("75", "75"), ("80", "80"), ("85", "85"), ("90", "90")], live: false },
    Item { var: "VICTORY_ALLOCATOR_TRIM", label: "ALLOCATOR TRIM", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_BUDGET_PACK", label: "BUDGET PACK", values: &[("1", "ON"), ("0", "OFF")], live: false },
    // Controls and HUD.
    Item { var: "VICTORY_KBM_NATIVE", label: "NATIVE KEYBOARD & MOUSE", values: &[("1", "ON (AZERTY / SCANCODES)"), ("0", "OFF")], live: true },
    Item { var: "VICTORY_MOUSE_SENS", label: "MOUSE SENSITIVITY", values: &[("0.25", "0.25X"), ("0.5", "0.50X"), ("1", "1.00X"), ("2", "2.00X"), ("4", "4.00X"), ("8", "8.00X")], live: true },
    Item { var: "VICTORY_MOUSE_CAPTURE", label: "F2 MOUSE CAPTURE TOGGLE", values: &[("1", "ENABLED"), ("0", "DISABLED")], live: true },
    Item { var: "VICTORY_FPS_LINE", label: "FPS LINE", values: &[("1", "ON"), ("0", "OFF")], live: true },
    Item { var: "VICTORY_PANEL", label: "PERFORMANCE HUD (F3)", values: &[("0", "OFF"), ("1", "ON")], live: true },
    Item { var: "VICTORY_MNK", label: "CUSTOM KEY BINDINGS", values: UNSET_ON, live: false },
    Item { var: "VICTORY_KEYBOARD", label: "KEYBOARD DEVICE", values: &[("", "ON"), ("0", "OFF (GAMEPAD ONLY)")], live: false },
    Item { var: "VICTORY_GAMEPAD_SHIM", label: "GAMEPAD PROVIDER", values: &[("", "GAMEINPUT FIRST"), ("0", "SYSTEM XINPUT ONLY")], live: false },
    Item { var: BINDS, label: "EDIT KEY BINDINGS", values: &[("", "ENTER OPENS")], live: false },
    Item { var: "VICTORY_IME_ENGLISH", label: "ENGLISH KEYBOARD LAYOUT", values: UNSET_ON, live: false },
];
/// The lines after the settings.
const ACTIONS: [&str; 7] = [
    "SAVE AND RESTART NOW",
    "SAVE FOR NEXT START",
    "PRELOAD SHADERS (RESTARTS THE GAME)",
    "RESET ALL TO PLAY DEFAULTS",
    "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)",
    "IMPORT SAVE (PICK FROM SAVES)",
    "CLOSE",
];
/// The line under MOUSE AND KEYBOARD that opens the list of key bindings ([`binds`]):
/// a setting of one value, never saved.
const BINDS: &str = "VICTORY_MENU_KEY_BINDINGS";
const BINDS_TITLE: &str = "KEY BINDINGS                      ESC GOES BACK";
const BINDS_HELP: &str = "UP/DOWN PICK  ENTER, THEN A KEY OR MOUSE BUTTON";
const BINDS_BACK: &str = "BACK TO THE SETTINGS";
const BINDS_OFF: &str = "TURN ON MOUSE AND KEYBOARD AND RESTART FIRST";
const ABOUT_BINDS: [&str; 3] = [
    "THE KEY OR MOUSE BUTTON PRESSED REPLACES THE LINE KEYS.",
    "ESC CANCELS. LEFT/RIGHT CHANGES THE SENSITIVITY.",
    "SAVED TO BINDINGS.INI AND USED AT ONCE.",
];

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Hardware threads, for the preset's pipeline workers.
fn cores() -> Option<usize> {
    std::thread::available_parallelism().ok().map(|n| n.get())
}

/// Where the menu saves: the file `VICTORY_MENU_FILE` names (`victory play` sets it); else,
/// however the game was started (a script, another launcher), the one `victory play` reads at
/// every start, `victory-settings.txt` in `VICTORY_HOME` or `%LOCALAPPDATA%\victory`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VICTORY_MENU_FILE")
        .or_else(|| set("VICTORY_HOME").map(|home| home.join("victory-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory").join("victory-settings.txt")))
}

/// The first start of a new victory.exe: the seconds it plays before it starts
/// again by itself (`VICTORY_WARMUP_RESTART`, set by the launcher while the exe
/// has no mark under `%LOCALAPPDATA%\victory\warmed`). On the RTX 5070, every
/// new build's first run stayed at a flat 14 fps (Present ~40 ms) for as long as
/// it ran, and every later run was normal (27-29 fps), even after a first run of
/// 45 seconds; a copy of an exe already run was fast at once (2026-11-27). Likely
/// the driver's cache of the program; not ours to fix, so it is run through once.
/// Draws in a frame from which the warm-up's time counts: the game's scenes
/// (loading into the world: about 300, in the world: thousands), not its
/// title screen and menus (about 10).
const SCENE_DRAWS: u64 = 100;

pub(crate) fn warmup_seconds() -> Option<u64> {
    get("VICTORY_WARMUP_RESTART").parse().ok().filter(|s| *s > 0)
}

/// Marks this victory.exe as warmed up, whether it went down. Only a
/// written mark can end the warm-up: the launcher arms a new one whenever
/// none exists (`apps/victory/src/play.rs`, `warmup_mark`), so the write's
/// result is what decides whether the restart is safe to do.
fn mark_written(mark: &std::path::Path) -> bool {
    if let Some(dir) = mark.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(mark, "this victory.exe was warmed up (its first start, then a restart)\r\n").is_ok()
}

/// The start's notice lines for the warm-up start ([`warmup_seconds`]).
pub(crate) fn warmup_notice(seconds: u64) -> Vec<String> {
    vec![
        "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP".to_owned(),
        format!("THE GAME RESTARTS BY ITSELF {seconds} SECONDS AFTER IT"),
        "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)".to_owned(),
        "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:".to_owned(),
        "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS".to_owned(),
        String::new(),
    ]
}

/// Starts `command_line` in a console window of its own, with that console's input and output.
/// (`std::process::Command` always hands its child this process's standard handles: the restarted
/// launcher then wrote into the old launcher's pipe and log, not its own window, and kept the old
/// launcher waiting on that pipe.)
fn new_console(command_line: &str) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited; this
    // process's environment and folder.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Whether a change of `item` shows at once. Frame generation does when this run started with
/// it ready (the launcher asks for that whenever Streamline is there).
fn live(item: &Item) -> bool {
    item.live || (item.var == "VICTORY_MENU_FRAMEGEN" && crate::streamline::framegen_live())
}

/// Whether the frame-rate line is shown at the top while the menu is closed
/// (`VICTORY_FPS_LINE=0`: not; the menu changes it).
fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("VICTORY_FPS_LINE").is_none_or(|v| v != "0")))
}

/// That line: the frames rendered a second and, while frame generation shows more, those shown.
fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    Some(match crate::streamline::shown_per_frame() {
        1 => format!("FPS: {fps:.1}"),
        per => format!("FPS: {fps:.1}  FG: {:.1}", fps * f64::from(per)),
    })
}

/// The index of `value` among the item's values (an unknown value: shown as
/// itself, at the end).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    item.values.iter().position(|(v, _)| *v == value)
}

/// What the menu shows for `value`: its label, an unknown value as itself,
/// and a value the launcher did not set (a start without play.ps1) as
/// "NOT SET" rather than a blank.
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) => item.values[i].1.to_owned(),
        None if value.is_empty() => "NOT SET".to_owned(),
        None => value.to_ascii_uppercase(),
    }
}

/// Keys pressed, gathered on a thread of their own every 10 ms: a frame
/// lasts 50 ms and more, and a short press would fall between two frames.
fn keys() -> &'static Mutex<Vec<u16>> {
    static KEYS: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 7] = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE];
            let mut was = [false; WATCHED.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] {
                        keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
                    }
                    was[i] = down;
                }
            }
        });
        Mutex::new(Vec::new())
    })
}

/// The box's size in pixels.
const fn size(scale: u32) -> (u32, u32) {
    (MENU_W * scale, MENU_H * scale)
}

fn lit(lines: &[String], x: u32, y: u32) -> bool {
    let (Some(x), Some(y)) = (x.checked_sub(RIM), y.checked_sub(RIM)) else {
        return false;
    };
    if x % CELL.0 >= GLYPH.0 || y % CELL.1 >= GLYPH.1 || x / CELL.0 >= COLUMNS {
        return false;
    }
    let Some(&c) = lines.get((y / CELL.1) as usize).and_then(|l| l.as_bytes().get((x / CELL.0) as usize)) else {
        return false;
    };
    (glyph(c.to_ascii_uppercase())[(y % CELL.1) as usize] >> (GLYPH.0 - 1 - x % CELL.0)) & 1 != 0
}

fn painted(lines: &[String], scale: u32, colours: [&[u8]; 3], pitch: usize) -> Vec<u8> {
    let (width, height) = size(scale);
    let bytes = colours[0].len();
    let mut out = vec![0; pitch * height as usize];
    for y in 0..height / scale {
        let top = pitch * (y * scale) as usize;
        for x in 0..width / scale {
            let accent = lines.get((y / CELL.1) as usize).is_some_and(|line| {
                line.starts_with("TEQUESTA") || line.starts_with("---") || line.starts_with('>') || line.starts_with("SHADERS")
            });
            let colour = colours[if lit(lines, x, y) { if accent { 2 } else { 1 } } else { 0 }];
            for i in 0..scale {
                let at = top + (x * scale + i) as usize * bytes;
                out[at..at + bytes].copy_from_slice(colour);
            }
        }
        for i in 1..scale as usize {
            out.copy_within(top..top + pitch, top + i * pitch);
        }
    }
    out
}

struct Canvas {
    rgb: Vec<[u8; 3]>,
}

impl Canvas {
    fn new(fill: [u8; 3]) -> Self {
        Self { rgb: vec![fill; (MENU_W * MENU_H) as usize] }
    }

    fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, colour: [u8; 3]) {
        let x1 = (x + w).min(MENU_W) as usize;
        let y1 = (y + h).min(MENU_H) as usize;
        for yy in (y as usize).min(y1)..y1 {
            self.rgb[yy * MENU_W as usize + (x as usize).min(x1)..yy * MENU_W as usize + x1].fill(colour);
        }
    }

    fn border(&mut self, x: u32, y: u32, w: u32, h: u32, colour: [u8; 3]) {
        if w == 0 || h == 0 { return; }
        self.rect(x, y, w, 1, colour);
        self.rect(x, y + h - 1, w, 1, colour);
        self.rect(x, y, 1, h, colour);
        self.rect(x + w - 1, y, 1, h, colour);
    }

    fn text(&mut self, mut x: u32, y: u32, px: u32, colour: [u8; 3], text: &str) {
        for ch in text.bytes() {
            let rows = glyph(ch.to_ascii_uppercase());
            for (row, mask) in rows.into_iter().enumerate() {
                for col in 0..5 {
                    if mask & (1 << (4 - col)) != 0 {
                        self.rect(x + col * px, y + row as u32 * px, px, px, colour);
                    }
                }
            }
            x += 6 * px;
        }
    }

    fn pack(&self, format: DXGI_FORMAT, pitch: usize, scale: u32) -> Vec<u8> {
        let bytes = match format {
            DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_R10G10B10A2_UNORM => 4,
            DXGI_FORMAT_R16G16B16A16_FLOAT => 8,
            _ => return Vec::new(),
        };
        let height = (MENU_H * scale) as usize;
        let mut out = vec![0; pitch * height];
        let mut pixel = [0u8; 8];
        for y in 0..MENU_H as usize {
            for x in 0..MENU_W as usize {
                encode_pixel(format, self.rgb[y * MENU_W as usize + x], &mut pixel[..bytes]);
                for sy in 0..scale as usize {
                    let row = (y * scale as usize + sy) * pitch;
                    for sx in 0..scale as usize {
                        let at = row + (x * scale as usize + sx) * bytes;
                        out[at..at + bytes].copy_from_slice(&pixel[..bytes]);
                    }
                }
            }
        }
        out
    }
}

fn encode_pixel(format: DXGI_FORMAT, [r, g, b]: [u8; 3], dst: &mut [u8]) {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM => dst[..4].copy_from_slice(&[r, g, b, 0xFF]),
        DXGI_FORMAT_B8G8R8A8_UNORM => dst[..4].copy_from_slice(&[b, g, r, 0xFF]),
        DXGI_FORMAT_R10G10B10A2_UNORM => {
            let r = u32::from(r) * 1023 / 255;
            let g = u32::from(g) * 1023 / 255;
            let b = u32::from(b) * 1023 / 255;
            dst[..4].copy_from_slice(&(r | (g << 10) | (b << 20) | (3 << 30)).to_le_bytes());
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT => {
            let half = |v: u8| {
                let f = (f32::from(v) / 255.0).powi(2);
                let bits = f.to_bits();
                let exp = ((bits >> 23) & 0xFF) as i32 - 127;
                if exp < -14 { return [0, 0]; }
                ((((exp + 15).clamp(0, 31) as u16) << 10) | ((bits & 0x7F_FFFF) >> 13) as u16).to_le_bytes()
            };
            dst[0..2].copy_from_slice(&half(r));
            dst[2..4].copy_from_slice(&half(g));
            dst[4..6].copy_from_slice(&half(b));
            dst[6..8].copy_from_slice(&0x3C00u16.to_le_bytes());
        }
        _ => {}
    }
}

fn pill_size(text: &str) -> (u32, u32) {
    ((text.len() as u32 * 6 + 24).min(MENU_W), 21)
}

fn paint_pill(text: &str, is_compile: bool) -> Canvas {
    let (bw, bh) = pill_size(text);
    let mut c = Canvas::new(BG);
    c.rect(0, 0, bw, bh, HEADER_BG);
    c.border(0, 0, bw, bh, BORDER);
    c.rect(1, 1, bw.saturating_sub(2), 2, if is_compile { AMBER } else { CORAL });
    c.text(12, 8, 1, if is_compile { AMBER } else { TEAL }, text);
    c
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    /// The card's buffer was copied into before (it is in the copy-source state;
    /// at first it is in the common state, promoted by the first copy).
    used: bool,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        let (width, height) = size(scale);
        let pitch = (width * colours(format)?[0].len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, uploads, card: card?, turn: 0, fresh: false, used: false })
    }

    fn write(&mut self, lines: &[String]) {
        let Some(colours) = colours(self.format) else { return };
        let picture = painted(lines, self.scale, colours, self.pitch as usize);
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of the picture's size, which the card read frames ago.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }

    fn write_canvas(&mut self, canvas: &Canvas) {
        let picture = canvas.pack(self.format, self.pitch as usize, self.scale);
        if picture.is_empty() { return; }
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: the upload buffer holds the full D3D12 footprint and is reused only after its turn completes.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }
}

/// The menu of a presenter.
pub(super) struct Menu {
    /// The values chosen, by item (as at start until changed).
    values: Vec<String>,
    /// The values at start.
    started: Vec<String>,
    /// The line picked: an item, or an action after them.
    at: usize,
    note: String,
    changed: bool,
    /// What the buffer holds: the frame-rate line, or (none) the menu's lines.
    painted: Option<String>,
    buffers: Option<Buffers>,
    failed: bool,
    /// The saves in `Saves` that can be imported (read when the menu opens), and the line
    /// picked in their list (`imports.len()`: the line back), shown while `picking`.
    imports: Vec<String>,
    import_at: usize,
    picking: bool,
    /// The key bindings list, while it is shown.
    binds: Option<binds::Binds>,
    mouse_down: bool,
    mouse_click: Option<MouseClick>,
    mouse_hover: Option<usize>,
    mouse_preset_hover: Option<usize>,
}

impl Menu {
    pub(super) fn new() -> Menu {
        // Start the key thread now: F1 must be seen while the menu is closed.
        let _ = keys();
        // `VICTORY_MENU_OPEN=1`: shown from the start (to look at it in a run nobody presses keys in).
        if std::env::var_os("VICTORY_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let values: Vec<String> = ITEMS.iter().map(|item| {
            let value = get(item.var);
            if !value.is_empty() { return value; }
            match item.var {
                PRESET => "medium".to_owned(),
                "VICTORY_KBM_NATIVE" | "VICTORY_MOUSE_CAPTURE" | "VICTORY_MOUSE_SENS" => "1".to_owned(),
                _ => victory_presets::expected("medium", item.var, cores()).unwrap_or(value),
            }
        }).collect();
        let mut menu = Menu { started: values.clone(), values, at: 0, note: String::new(), changed: true, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        let recorded = std::env::var(PRESET).ok().filter(|v| !v.is_empty());
        let managed_seen = ITEMS.iter().any(|item| {
            item.var != PRESET && victory_presets::managed(item.var) && !get(item.var).is_empty()
        });
        match recorded.as_deref() {
            None => menu.apply_preset("medium"),
            Some(id) if victory_presets::preset(id).is_none() => {
                if let Some(mapped) = victory_presets::legacy(id) {
                    menu.apply_preset(mapped);
                } else {
                    menu.set_value(PRESET, victory_presets::CUSTOM);
                }
            }
            Some(id) if !managed_seen => menu.apply_preset(id),
            Some(_) => {}
        }
        menu.started = menu.values.clone();
        menu
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    /// The value of the setting `var` as the menu holds it now.
    fn value(&self, var: &str) -> &str {
        ITEMS.iter().position(|i| i.var == var).map_or("", |i| self.values[i].as_str())
    }

    /// Writes `value` into `var` without applying a preset or detecting Custom.
    fn set_value(&mut self, var: &str, value: &str) {
        if let Some(i) = ITEMS.iter().position(|i| i.var == var) {
            self.values[i] = value.to_owned();
        }
    }

    /// The rows shown: every setting, then the actions.
    fn rows(&self) -> Vec<usize> {
        (0..ITEMS.len() + ACTIONS.len()).collect()
    }

    fn display_rows(&self) -> Vec<DisplayRow> {
        let mut out = Vec::new();
        let mut previous = "";
        for row in self.rows() {
            if ITEMS.get(row).is_some_and(|item| item.var == PRESET) { continue; }
            let current = ITEMS.get(row).map_or("MENU ACTIONS", section);
            if current != previous {
                out.push(DisplayRow::Section(current));
                previous = current;
            }
            out.push(DisplayRow::Item(row));
        }
        out
    }

    fn visible_rows(&self) -> Vec<DisplayRow> {
        let rows = self.display_rows();
        let at = rows.iter().position(|row| matches!(row, DisplayRow::Item(i) if *i == self.at)).unwrap_or(0);
        let first = at.saturating_sub(VISIBLE_ROWS / 2).min(rows.len().saturating_sub(VISIBLE_ROWS));
        rows.into_iter().skip(first).take(VISIBLE_ROWS).collect()
    }

    /// The row shown `step` (+1 / -1) from the one picked, round the ends.
    fn step(&self, step: isize) -> usize {
        let rows = self.rows();
        let n = rows.len() as isize;
        match rows.iter().position(|r| *r == self.at) {
            Some(p) => rows[(p as isize + step).rem_euclid(n) as usize],
            None => rows.iter().copied().find(|r| *r > self.at).unwrap_or(rows[0]),
        }
    }

    fn lines(&self) -> Vec<String> {
        if self.picking {
            return self.pick_lines();
        }
        if let Some(b) = &self.binds {
            return self.bind_lines(b);
        }
        let rows = self.visible_rows();
        let at = rows.iter().position(|row| matches!(row, DisplayRow::Item(i) if *i == self.at)).unwrap_or(0);
        let first = at.saturating_sub(ROWS / 2).min(rows.len().saturating_sub(ROWS));
        let mut out = vec![
            "TEQUESTA | GTA VI             F1 OR ESC CLOSES".to_owned(),
            "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER SELECTS".to_owned(),
            String::new(),
        ];
        for row in &rows[first..(first + ROWS).min(rows.len())] {
            let line = match row {
                DisplayRow::Section(name) => format!("--- {name} ---"),
                DisplayRow::Item(row) => {
                let cursor = if *row == self.at { '>' } else { ' ' };
                if let Some(item) = ITEMS.get(*row) {
                let value = &self.values[*row];
                let shown = shown_value(item, value);
                let mark = if *value != self.started[*row] { if live(item) { " *LIVE" } else { " *" } } else if live(item) { " LIVE" } else { "" };
                format!("{cursor} {:<27} < {shown} >{mark}", item.label)
            } else {
                format!("{cursor} {}", ACTIONS[*row - ITEMS.len()])
            }
                }
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        let about = if ITEMS.get(self.at).is_some_and(|i| i.var == PRESET) {
            ABOUT_PRESET
        } else if self.at == ITEMS.len() + PRELOAD {
            ABOUT_PRELOAD
        } else if self.at == ITEMS.len() + EXPORT {
            ABOUT_EXPORT
        } else if self.at == ITEMS.len() + IMPORT {
            ABOUT_IMPORT
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == MFG) {
            ABOUT_MFG
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == DLSS)
            && !matches!(self.values[self.at].as_str(), "" | "off")
            && std::env::var_os("VICTORY_STREAMLINE_DIR").is_none()
        {
            ABOUT_NO_DLSS
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == FRAMEGEN && !live(i))
            && !matches!(self.values[self.at].as_str(), "" | "0")
        {
            ABOUT_FRAMEGEN_RESTART
        } else {
            [""; 3]
        };
        out.extend(about.iter().map(|l| (*l).to_owned()));
        out.push(if self.note.is_empty() { "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE".to_owned() } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    fn pending_restart(&self) -> bool {
        ITEMS.iter().enumerate().any(|(i, item)| self.values[i] != self.started[i] && !live(item))
    }

    fn paint_menu(&self) -> Canvas {
        let mut c = Canvas::new(BG);
        c.border(0, 0, MENU_W, MENU_H, BORDER);
        c.rect(1, 1, MENU_W - 2, 46, HEADER_BG);
        for x in 1..MENU_W - 1 {
            let mid = MENU_W / 2;
            let colour = if x < mid {
                let t = x as f32 / mid as f32;
                [255, (102.0 + 76.0 * t) as u8, (140.0 - 56.0 * t) as u8]
            } else {
                let t = (x - mid) as f32 / (MENU_W - mid) as f32;
                [(255.0 - 183.0 * t) as u8, (178.0 + 46.0 * t) as u8, (84.0 + 128.0 * t) as u8]
            };
            c.rect(x, 1, 1, 3, colour);
        }
        c.text(24, 17, 2, CORAL, "TEQUESTA | GTA VI");
        let status = if self.pending_restart() { "RESTART REQUIRED" } else { "READY" };
        c.text(MENU_W - 24 - status.len() as u32 * 12, 17, 2,
            if self.pending_restart() { AMBER } else { TEAL }, status);

        let preset_i = ITEMS.iter().position(|item| item.var == PRESET).unwrap_or(0);
        for (index, &(value, label)) in ITEMS[preset_i].values.iter().enumerate() {
            let x = PRESET_XS[index];
            let active = self.value(PRESET) == value;
            let hovered = self.mouse_preset_hover == Some(index);
            let selected = self.at == preset_i && active;
            c.rect(x, PRESET_Y, PRESET_W, PRESET_H,
                if selected || hovered { ROW_HL } else if active { HEADER_BG } else { BG });
            c.border(x, PRESET_Y, PRESET_W, PRESET_H,
                if selected || hovered { CORAL } else if active { TEAL } else { BORDER });
            c.text(x + (PRESET_W - label.len() as u32 * 12) / 2, PRESET_Y + 10, 2,
                if active { TEAL } else { WHITE }, label);
        }

        let rows = self.visible_rows();
        let mut y = BODY_TOP;
        for row in rows {
            match row {
                DisplayRow::Section(name) => {
                    if y + SECTION_H > BODY_BOTTOM { break; }
                    c.text(24, y + 5, 1, AMBER, name);
                    c.rect(24, y + SECTION_H - 2, MENU_W - 48, 1, BORDER);
                    y += SECTION_H;
                }
                DisplayRow::Item(index) => {
                    if y + ROW_H > BODY_BOTTOM { break; }
                    let selected = self.at == index || self.mouse_hover == Some(index);
                    if selected {
                        c.rect(14, y, MENU_W - 28, ROW_H - 1, ROW_HL);
                        c.rect(14, y, 3, ROW_H - 1, CORAL);
                        c.text(24, y + 7, 2, CORAL, ">>");
                    }
                    if let Some(item) = ITEMS.get(index) {
                        c.text(52, y + 7, 2, WHITE, item.label);
                        let shown = shown_value(item, &self.values[index]);
                        let value_colour = if matches!(shown.as_str(), "OFF" | "DISABLED" | "NOT SET") {
                            RED
                        } else if live(item) || !matches!(shown.as_str(), "WINDOWED" | "NONE") {
                            TEAL
                        } else { MUTED };
                        let value = format!("< {shown} >");
                        c.text(MENU_W - 24 - value.len() as u32 * 12, y + 7, 2, value_colour, &value);
                    } else {
                        c.text(52, y + 7, 2, WHITE, ACTIONS[index - ITEMS.len()]);
                    }
                    y += ROW_H;
                }
            }
        }

        c.rect(24, 608, MENU_W - 48, 1, BORDER);
        let note = if self.note.is_empty() {
            if ITEMS.get(self.at).is_some_and(|item| item.var == MFG) { "MFG UNLOCKER IS AN UNSUPPORTED THIRD-PARTY MOD." }
            else if ITEMS.get(self.at).is_some_and(|item| item.var == PRESET) { "PRESETS APPLY RELATED GRAPHICS SETTINGS AND SAVE THEM." }
            else if self.pending_restart() { "* CHANGES MARKED FOR RESTART ARE SAVED TO VICTORY-SETTINGS.TXT." }
            else { "SETTINGS ARE SHARED THROUGH VICTORY-SETTINGS.TXT." }
        } else { self.note.as_str() };
        c.text(24, 620, 1, AMBER, &note.chars().take(118).collect::<String>());
        c.text(24, 642, 1, MUTED, "UP/DOWN NAVIGATE  LEFT/RIGHT CHANGE  ENTER SELECT  F1/ESC CLOSE");
        c.text(24, 656, 1, MUTED, "MOUSE: HOVER TO SELECT  CLICK PRESET  CLICK VALUE TO CHANGE");
        c
    }

    fn poll_mouse(&mut self, width: u32, height: u32, scale: u32) {
        self.mouse_click = None;
        self.mouse_hover = None;
        self.mouse_preset_hover = None;
        if !Self::open() { self.mouse_down = false; return; }
        let hwnd = unsafe { GetForegroundWindow() };
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut process) };
        let mut point = POINT::default();
        let mut area = RECT::default();
        let mut origin = POINT::default();
        if process != std::process::id()
            || unsafe { GetCursorPos(&mut point) } == 0
            || unsafe { GetClientRect(hwnd, &mut area) } == 0
            || unsafe { ClientToScreen(hwnd, &mut origin) } == 0
        {
            self.mouse_down = false;
            return;
        }
        let down = unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) } < 0;
        let clicked = down && !self.mouse_down;
        self.mouse_down = down;
        let cw = (area.right - area.left).max(1) as i64;
        let ch = (area.bottom - area.top).max(1) as i64;
        let px = (i64::from(point.x - origin.x) * i64::from(width) / cw) as i32;
        let py = (i64::from(point.y - origin.y) * i64::from(height) / ch) as i32;
        let panel_w = (MENU_W * scale) as i32;
        let panel_h = (MENU_H * scale) as i32;
        let x = (px - (width as i32 - panel_w).max(0) / 2) / scale as i32;
        let y = (py - (height as i32 - panel_h).max(0) / 2) / scale as i32;
        if !(0..MENU_W as i32).contains(&x) || !(0..MENU_H as i32).contains(&y) { return; }
        if (PRESET_Y as i32..(PRESET_Y + PRESET_H) as i32).contains(&y) {
            for (index, &left) in PRESET_XS.iter().enumerate() {
                if (left as i32..(left + PRESET_W) as i32).contains(&x) {
                    self.mouse_preset_hover = Some(index);
                    if clicked { self.mouse_click = Some(MouseClick::Preset(index)); }
                    return;
                }
            }
        }
        let mut row_y = BODY_TOP;
        for row in self.visible_rows() {
            match row {
                DisplayRow::Section(_) => {
                    if row_y + SECTION_H > BODY_BOTTOM { break; }
                    row_y += SECTION_H;
                }
                DisplayRow::Item(index) => {
                    if row_y + ROW_H > BODY_BOTTOM { break; }
                    if (row_y as i32..(row_y + ROW_H) as i32).contains(&y) {
                        self.mouse_hover = Some(index);
                        if clicked {
                            self.mouse_click = Some(MouseClick::Row {
                                row: index,
                                change: x >= (MENU_W - 190) as i32,
                                activate: index >= ITEMS.len(),
                            });
                        }
                        return;
                    }
                    row_y += ROW_H;
                }
            }
        }
    }

    /// The list KEY BINDINGS opens, in the box's lines.
    fn bind_lines(&self, b: &binds::Binds) -> Vec<String> {
        let mut out = vec![BINDS_TITLE.to_owned(), BINDS_HELP.to_owned(), String::new()];
        let total = binds::ROWS.len() + 1;
        let first = b.at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        for row in first..(first + ROWS).min(total) {
            let cursor = if row == b.at { '>' } else { ' ' };
            let line = match binds::ROWS.get(row) {
                Some((name, label)) => {
                    let value = b.value(name);
                    format!("{cursor} {label:<27} {}", if value.is_empty() { "NONE" } else { &value })
                }
                None => format!("{cursor} {BINDS_BACK}"),
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(ABOUT_BINDS.iter().map(|l| (*l).to_owned()));
        out.push(if self.note.is_empty() { "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE".to_owned() } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// While a binding waits for its key: the key or button pressed is written.
    fn hear_binding(&mut self) {
        let Some(b) = self.binds.as_mut() else { return };
        let Some(vk) = b.heard() else { return };
        let (name, label) = binds::ROWS[b.at];
        let key = binds::name(vk);
        self.note = if b.set(name, &key) { format!("{label}: {}", key.to_ascii_uppercase()) } else { "COULD NOT SAVE BINDINGS.INI".to_owned() };
        self.note = self.note.chars().take(COLUMNS as usize).collect();
        self.changed = true;
    }

    /// The list IMPORT SAVE opens, in the box's lines.
    fn pick_lines(&self) -> Vec<String> {
        let mut out = vec![PICK_TITLE.to_owned(), PICK_HELP.to_owned(), String::new()];
        if self.imports.is_empty() {
            out.push(PICK_NONE.to_owned());
        }
        let rows = ROWS - (out.len() - 3);
        let total = self.imports.len() + 1;
        let first = self.import_at.saturating_sub(rows / 2).min(total.saturating_sub(rows));
        for row in first..(first + rows).min(total) {
            let cursor = if row == self.import_at { '>' } else { ' ' };
            let name = self.imports.get(row).map_or_else(|| PICK_BACK.to_owned(), |n| shown_name(n));
            out.push(format!("{cursor} {name}").chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(ABOUT_PICK.iter().map(|l| (*l).to_owned()));
        out.push(if self.note.is_empty() { format!("{} IN SAVES", self.imports.len()) } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// Changes item `i` by `step` (+1 / -1) through its values.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values.len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        self.values[i] = item.values[next as usize].0.to_owned();
        if item.var == PRESET {
            self.apply_preset(&self.values[i].clone());
        }
        if live(item) {
            self.apply_live(i);
        }
        self.note.clear();
        if item.var == FRAMEGEN && !live(item) && !matches!(self.values[i].as_str(), "" | "0") {
            "RESTART REQUIRED TO ENABLE FRAME GENERATION".clone_into(&mut self.note);
        }
        if item.var != PRESET {
            self.detect_custom();
        }
    }

    /// Applies one of the shared PC profiles. `custom` writes nothing.
    fn apply_preset(&mut self, preset: &str) {
        for (var, value) in victory_presets::apply(preset, cores()) {
            self.set_value(var, &value);
        }
    }

    /// Moves the menu to `custom` as soon as a preset-managed setting differs
    /// from the selected profile.
    fn detect_custom(&mut self) {
        let current = self.value(PRESET).to_owned();
        if current == victory_presets::CUSTOM || victory_presets::preset(&current).is_none() {
            return;
        }
        let matches = victory_presets::matches(
            &current,
            |var| ITEMS.iter().position(|i| i.var == var).map(|i| self.values[i].clone()),
            cores(),
        );
        if !matches {
            self.set_value(PRESET, victory_presets::CUSTOM);
        }
    }

    /// A setting the build reads at each use: changed in this run's environment at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        // SAFETY: the variables changed here are read by this build with
        // std::env::var at each use; Windows' environment block is locked by
        // the process heap's routines, and std holds its own lock.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            // Off (0) or the frames shown for each one rendered, from the next present on.
            "VICTORY_MENU_FRAMEGEN" => crate::streamline::set_framegen(value.parse().unwrap_or(0)),
            "VICTORY_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "VICTORY_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            _ => {}
        }
    }

    /// Writes the changed values over those in the settings file.
    fn save(&mut self) -> bool {
        let Some(path) = settings_file() else {
            self.note = "NO FOLDER FOR THE SETTINGS FILE".to_owned();
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("VICTORY_") && !victory_presets::is_legacy(k))
            .collect();
        for (i, item) in ITEMS.iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            kept.push((item.var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = if std::env::var_os("VICTORY_MENU_FILE").is_some() {
                    "SAVED. APPLIES AT THE NEXT START"
                } else {
                    // Started some other way (a script, another launcher): the file `victory play`
                    // reads at every start, which this start did not.
                    "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME"
                }
                .to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = "COULD NOT SAVE THE SETTINGS FILE".to_owned();
                false
            }
        }
    }

    /// Starts the launcher again in a new console, a few seconds on, and ends this run.
    /// `preload`: the launcher makes every shader first (`VICTORY_PRELOAD=1`, for that start alone).
    fn restart(&mut self, preload: bool) {
        let Some(play) = std::env::var_os("VICTORY_MENU_PLAY") else {
            self.note = "SAVED. START THE LAUNCHER AGAIN YOURSELF".to_owned();
            return;
        };
        let play = play.to_string_lossy().replace('\'', "''");
        let args = get("VICTORY_MENU_ARGS");
        // The preload is asked by VICTORY_PRELOAD=1, which both launchers read (victory.exe's is
        // `--preload`, the script's `-Preload`: the script's flag given to victory.exe was refused,
        // and the window closed before it could be read, 2026-11-27). A launcher that fails keeps
        // its window until Enter.
        let command = format!(
            "Start-Sleep 3; {}& '{play}' {args}; if ($LASTEXITCODE) {{ Read-Host 'The start failed (see above). Press Enter to close this window' }}",
            if preload { "$env:VICTORY_PRELOAD='1'; " } else { "" }
        );
        match new_console(&format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"", command.replace('"', "\\\""))) {
            Ok(()) => {
                tracing::info!(command, preload, "settings menu: restarting");
                // Ended at once: std::process::exit runs the DLLs' unloading, which with
                // Streamline loaded did not come back (a windowless leftover process).
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = "SAVED, BUT THE RESTART FAILED".to_owned();
            }
        }
    }

    /// The warm-up start ([`warmup_seconds`]): once the game has drawn whole
    /// scenes for that long, this exe is marked as warmed up
    /// (`VICTORY_WARMUP_MARK`) and the game starts again. The time counts
    /// from the first frame of [`SCENE_DRAWS`] draws or more, not from the
    /// start: a player who waited on the title screen ("press A", about ten
    /// draws a frame) was restarted after 20 seconds and still had the 14 fps
    /// first run after it (2026-11-27).
    fn warmup(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(seconds) = warmup_seconds() else { return };
        if DONE.load(Ordering::Relaxed) {
            return;
        }
        let ever = crate::list::draws_ever();
        let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
        if BEGAN.get().is_none() && this_frame < SCENE_DRAWS {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(seconds) {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        let mark = std::path::PathBuf::from(get("VICTORY_WARMUP_MARK"));
        let marked = mark.as_os_str().is_empty() || mark_written(&mark);
        if marked {
            tracing::info!(seconds, mark = %mark.display(), "first start of this victory.exe: warmed up; the game starts again");
            self.restart(false);
        } else {
            // The launcher arms a warm-up whenever no mark exists: one the
            // host could not write would have the game come back here for
            // ever, so this start goes on at its slow pace instead.
            tracing::warn!(mark = %mark.display(), "first start: the warmed mark could not be written; the game goes on, no restart");
            self.note = "WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON".to_owned();
        }
    }

    /// Reads which saves `Saves` holds, keeping the one picked if it is still there.
    fn read_imports(&mut self) {
        let picked = self.imports.get(self.import_at).cloned();
        self.imports = crate::save_share::share().map(|s| crate::save_share::exports(&s)).unwrap_or_default();
        self.import_at = picked.and_then(|p| self.imports.iter().position(|n| *n == p)).unwrap_or(0);
    }

    /// Writes the game's save into a new zip in `Saves`.
    fn export_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "SAVE FOLDERS NOT KNOWN IN THIS START".to_owned();
            return;
        };
        let name = format!("save {}", crate::save_share::stamp());
        match crate::save_share::export(&data, &share, &name) {
            Ok(to) => {
                tracing::info!(to = %to.display(), "settings menu: save exported");
                self.note = format!("EXPORTED TO SAVES: {}.ZIP", shown_name(&name));
                self.read_imports();
            }
            Err(e) => {
                tracing::warn!(error = %e, share = %share.display(), "settings menu: save not exported");
                self.note = if e.kind() == std::io::ErrorKind::NotFound {
                    "NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET"
                } else {
                    "EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN"
                }
                .to_owned();
            }
        }
    }

    /// Stages the save picked to be put in place at the next start, and starts the game again.
    fn import_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "SAVE FOLDERS NOT KNOWN IN THIS START".to_owned();
            return;
        };
        let Some(name) = self.imports.get(self.import_at).cloned() else {
            self.note = "NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST".to_owned();
            return;
        };
        if let Err(e) = crate::save_share::stage(&data, &share, &name) {
            tracing::warn!(error = %e, name, "settings menu: save import not staged");
            self.note = if e.kind() == std::io::ErrorKind::NotFound {
                "IMPORT FAILED: NO SAVE IN THAT ZIP"
            } else {
                "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE"
            }
            .to_owned();
            return;
        }
        tracing::info!(name, "settings menu: save import staged; put in place at the next start");
        if std::env::var_os("VICTORY_MENU_PLAY").is_some() {
            self.restart(false);
        } else {
            self.note = "IMPORTED: CLOSE THE GAME AND START IT AGAIN".to_owned();
        }
    }

    /// Removes the settings file: the launcher's own settings at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = "RESET. PLAY DEFAULTS AT THE NEXT START".to_owned();
    }

    /// Changes a setting and saves it at once: many players changed settings and closed the
    /// menu without the save lines, and lost them. The save lines stay (and restart, preload).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && live(&ITEMS[i]) {
            self.note = "SAVED. ON NOW".to_owned();
        }
    }

    fn select_preset(&mut self, index: usize) {
        let Some(i) = ITEMS.iter().position(|item| item.var == PRESET) else { return };
        let Some((value, _)) = ITEMS[i].values.get(index) else { return };
        self.at = i;
        self.values[i] = (*value).to_owned();
        self.apply_preset(value);
        self.note.clear();
        self.changed = true;
        self.save();
    }

    /// A frame was presented: the keys pressed since the last one.
    pub(super) fn frame(&mut self) {
        self.warmup();
        let mut pressed = std::mem::take(&mut *keys().lock().unwrap_or_else(|e| e.into_inner()));
        if Self::open() {
            if let Some(click) = self.mouse_click.take() {
                match click {
                    MouseClick::Preset(index) => self.select_preset(index),
                    MouseClick::Row { row, change, activate } => {
                        self.at = row;
                        self.changed = true;
                        if activate { pressed.push(VK_RETURN); }
                        else if change { pressed.push(VK_RIGHT); }
                    }
                }
            }
        }
        if pressed.is_empty() {
            self.hear_binding();
            return;
        }
        for vk in pressed {
            let open = Self::open();
            // Esc in the key bindings: a wait for a key ends, else back to the settings.
            if open && vk == VK_ESCAPE && let Some(b) = self.binds.as_mut() {
                if b.waiting.take().is_none() {
                    self.binds = None;
                }
                self.note.clear();
                self.changed = true;
                continue;
            }
            // Esc in the list of saves goes back to the settings.
            if open && self.picking && vk == VK_ESCAPE {
                self.picking = false;
                self.note.clear();
                self.changed = true;
                continue;
            }
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.picking = false;
                self.binds = None;
                if !open {
                    self.read_imports();
                }
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            // Only an Enter right after the first one starts a preload or an import.
            let confirmed = self.note == CONFIRM_PRELOAD || self.note == CONFIRM_IMPORT;
            if confirmed {
                self.note.clear();
            }
            if self.picking {
                let (n, back) = (self.imports.len() + 1, self.import_at >= self.imports.len());
                match vk {
                    VK_UP => self.import_at = (self.import_at + n - 1) % n,
                    VK_DOWN => self.import_at = (self.import_at + 1) % n,
                    VK_RETURN if back => self.picking = false,
                    VK_RETURN if !confirmed => self.note = CONFIRM_IMPORT.to_owned(),
                    VK_RETURN => self.import_save(),
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            if let Some(b) = self.binds.as_mut() {
                let n = binds::ROWS.len() + 1;
                let sensitivity = binds::ROWS.get(b.at).is_some_and(|(name, _)| *name == binds::SENSITIVITY);
                if b.waiting.is_none() {
                    match vk {
                        VK_UP => b.at = (b.at + n - 1) % n,
                        VK_DOWN => b.at = (b.at + 1) % n,
                        VK_RETURN if b.at == binds::ROWS.len() => self.binds = None,
                        VK_LEFT | VK_RIGHT if sensitivity => {
                            self.note = match b.sensitivity(if vk == VK_LEFT { -1 } else { 1 }) {
                                Some(v) => format!("MOUSE SENSITIVITY: {v}"),
                                None => "COULD NOT SAVE BINDINGS.INI".to_owned(),
                            };
                        }
                        VK_RETURN if !sensitivity => {
                            let label = binds::ROWS[b.at].1;
                            b.listen();
                            self.note = format!("PRESS A KEY OR MOUSE BUTTON: {label}").chars().take(COLUMNS as usize).collect();
                        }
                        _ => {}
                    }
                }
                self.changed = true;
                continue;
            }
            match vk {
                VK_UP => self.at = self.step(-1),
                VK_DOWN => self.at = self.step(1),
                VK_LEFT if self.at < ITEMS.len() => self.change_and_save(self.at, -1),
                VK_RIGHT if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN if ITEMS.get(self.at).is_some_and(|i| i.var == BINDS) => match binds::Binds::open() {
                    Some(b) => {
                        self.binds = Some(b);
                        self.note.clear();
                    }
                    None => BINDS_OFF.clone_into(&mut self.note),
                },
                VK_RETURN if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN => match self.at - ITEMS.len() {
                    0 => {
                        if self.save() {
                            self.restart(false);
                        }
                    }
                    1 => {
                        self.save();
                    }
                    PRELOAD if !confirmed => self.note = CONFIRM_PRELOAD.to_owned(),
                    PRELOAD => {
                        if self.save() {
                            self.restart(true);
                        }
                    }
                    3 => self.reset(),
                    EXPORT => self.export_save(),
                    IMPORT => {
                        self.read_imports();
                        self.import_at = 0;
                        self.picking = true;
                    }
                    _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
                },
                _ => {}
            }
            self.changed = true;
        }
        self.hear_binding();
    }

    /// Records the copy of the box onto `back` (in the copy-destination state).
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed {
            return;
        }
        // Closed: compilation status takes the top centre; the FPS line uses the top left.
        let open = Self::open();
        let main_menu = open && !self.picking && self.binds.is_none();
        let progress = if open { None } else { compile_line() };
        let centered = progress.is_some();
        let line = if open { None } else { progress.or_else(fps_line) };
        if !open && line.is_none() {
            return;
        }
        // Our own copies are not part of a recorded frame (the recorder is in diagnostics builds).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let scale = if open { (height / MENU_H).clamp(1, 2) } else { (height / 540).max(1) };
        if main_menu {
            let old_hover = (self.mouse_hover, self.mouse_preset_hover);
            self.poll_mouse(width, height, scale);
            if old_hover != (self.mouse_hover, self.mouse_preset_hover) { self.changed = true; }
        }
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        if self.painted != line {
            self.painted = line.clone();
            self.changed = true;
        }
        let canvas = if self.changed {
            if main_menu {
                Some(self.paint_menu())
            } else {
                line.as_deref().map(|l| paint_pill(l, centered))
            }
        } else {
            None
        };
        let lines = (self.changed && canvas.is_none()).then(|| self.lines());
        let Some(buffers) = &mut self.buffers else { return };
        if let Some(canvas) = canvas {
            self.changed = false;
            buffers.write_canvas(&canvas);
        } else if let Some(lines) = lines {
            self.changed = false;
            buffers.write(&lines);
        }
        let (w, h) = match &line {
            Some(l) => {
                let (bw, bh) = pill_size(l);
                (bw * scale, bh * scale)
            }
            None => size(scale),
        };
        let (w, h) = (w.min(width), h.min(height));
        let (x, y) = if line.is_some() {
            let y = (8 * scale).min(height.saturating_sub(h));
            let x = if centered {
                width.saturating_sub(w) / 2
            } else {
                (8 * scale).min(width.saturating_sub(w))
            };
            (x, y)
        } else {
            ((width - w) / 2, (height - h) / 2)
        };
        let list = &list.list;
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut buffers.fresh) {
                if std::mem::replace(&mut buffers.used, true) {
                    list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                list.CopyResource(&buffers.card, &buffers.uploads[buffers.turn].0);
                list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffers.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size(scale).0, Height: size(scale).1, Depth: 1, RowPitch: buffers.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}

/// The mouse and keyboard bindings (`bindings.ini`, F1's MOUSE AND KEYBOARD) as KEY BINDINGS
/// edits them: a line's keys replaced by the one pressed, written at once.
mod binds {
    use std::path::PathBuf;
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    pub(super) const SENSITIVITY: &str = "Sensitivity";
    /// The name in the file, and on the line.
    pub(super) const ROWS: [(&str, &str); 21] = [
        ("MoveUp", "MOVE FORWARD"),
        ("MoveDown", "MOVE BACK"),
        ("MoveLeft", "MOVE LEFT"),
        ("MoveRight", "MOVE RIGHT"),
        ("RT", "RT (SHOOT, ACCELERATE)"),
        ("LT", "LT (AIM, BRAKE)"),
        ("A", "A (CONFIRM)"),
        ("B", "B (BACK)"),
        ("X", "X"),
        ("Y", "Y (CAR IN OR OUT)"),
        ("LB", "LB"),
        ("RB", "RB"),
        ("LS", "LEFT STICK CLICK"),
        ("RS", "RIGHT STICK CLICK"),
        ("Menu", "MENU"),
        ("View", "VIEW"),
        ("DpadUp", "D-PAD UP"),
        ("DpadDown", "D-PAD DOWN"),
        ("DpadLeft", "D-PAD LEFT"),
        ("DpadRight", "D-PAD RIGHT"),
        (SENSITIVITY, "MOUSE SENSITIVITY"),
    ];

    pub(super) struct Binds {
        file: PathBuf,
        text: String,
        pub(super) at: usize,
        /// Waiting for a key: what was held when the wait began (it must be let go first).
        pub(super) waiting: Option<[bool; 256]>,
    }

    impl Binds {
        /// The file the game was started with (VICTORY_MNK_BINDINGS), if any.
        pub(super) fn open() -> Option<Binds> {
            let file = PathBuf::from(std::env::var_os("VICTORY_MNK_BINDINGS")?);
            let text = std::fs::read_to_string(&file).ok()?;
            Some(Binds { file, text, at: 0, waiting: None })
        }

        #[cfg(test)]
        pub(super) fn of(text: &str) -> Binds {
            Binds { file: PathBuf::new(), text: text.to_owned(), at: 0, waiting: None }
        }

        /// What the file sets `name` to, upper case ("" if nothing).
        pub(super) fn value(&self, name: &str) -> String {
            self.text.lines().find_map(|l| setting(l, name)).map(|v| v.trim().to_ascii_uppercase()).unwrap_or_default()
        }

        /// `name` set to `value` (its first line replaced, others of it dropped), written.
        pub(super) fn set(&mut self, name: &str, value: &str) -> bool {
            self.text = with(&self.text, name, value);
            let written = std::fs::write(&self.file, &self.text).is_ok();
            if written {
                crate::MNK_BINDINGS_CHANGED.fetch_add(1, Relaxed);
            }
            written
        }

        /// The sensitivity a step up or down (0.015 each), written; the new value.
        pub(super) fn sensitivity(&mut self, step: isize) -> Option<String> {
            let now = self.value(SENSITIVITY).parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.135);
            let next = format!("{:.3}", (now + 0.015 * step as f32).clamp(0.015, 1.5));
            self.set(SENSITIVITY, &next).then_some(next)
        }

        pub(super) fn listen(&mut self) {
            self.waiting = Some(held());
        }

        /// While waiting: a key or mouse button pressed since (not Esc, which cancels, nor F1).
        pub(super) fn heard(&mut self) -> Option<u8> {
            let was = self.waiting.as_mut()?;
            let now = held();
            let key = (1..255).find(|&vk| now[vk] && !was[vk] && !matches!(vk, 0x1B | 0x70)).map(|vk| vk as u8);
            *was = now;
            if key.is_some() {
                self.waiting = None;
            }
            key
        }
    }

    fn held() -> [bool; 256] {
        let mut down = [false; 256];
        for (vk, d) in down.iter_mut().enumerate().skip(1).take(254) {
            // SAFETY: a plain query.
            *d = unsafe { GetAsyncKeyState(vk as i32) } < 0;
        }
        down
    }

    /// The value of a `name = value` line (case aside), comments cut.
    fn setting<'a>(line: &'a str, name: &str) -> Option<&'a str> {
        let (k, v) = line.split('#').next()?.split_once('=')?;
        k.trim().eq_ignore_ascii_case(name).then_some(v)
    }

    fn with(text: &str, name: &str, value: &str) -> String {
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut out: Vec<String> = Vec::new();
        let mut done = false;
        for line in text.lines() {
            if setting(line, name).is_some() {
                if !done {
                    out.push(format!("{name} = {value}"));
                    done = true;
                }
                continue;
            }
            out.push(line.to_owned());
        }
        if !done {
            out.push(format!("{name} = {value}"));
        }
        out.join(end) + end
    }

    /// A key as the bindings file names it (what the input module reads).
    pub(super) fn name(vk: u8) -> String {
        match vk {
            b'A'..=b'Z' | b'0'..=b'9' => (vk as char).to_string(),
            1 => "Mouse1".into(),
            2 => "Mouse2".into(),
            4 => "Mouse3".into(),
            5 => "Mouse4".into(),
            6 => "Mouse5".into(),
            8 => "Backspace".into(),
            9 => "Tab".into(),
            13 => "Enter".into(),
            16 => "Shift".into(),
            17 => "Ctrl".into(),
            18 => "Alt".into(),
            32 => "Space".into(),
            37 => "Left".into(),
            38 => "Up".into(),
            39 => "Right".into(),
            40 => "Down".into(),
            _ => format!("0x{vk:02X}"),
        }
    }

    #[cfg(test)]
    pub(super) fn edited(text: &str, name: &str, value: &str) -> String {
        with(text, name, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mark that lands ends the warm-up; one that cannot (here, beside a
    /// file of the same name) does not: the launcher arms a new warm-up
    /// whenever no mark exists, and a restart without one would come back
    /// here for ever.
    #[test]
    fn a_mark_that_cannot_be_written_does_not_end_the_warm_up() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("a file");
        std::fs::write(&blocked, b"not a folder").unwrap();
        assert!(mark_written(&dir.path().join("warmed").join("mark")));
        assert!(!mark_written(&blocked.join("mark")));
    }

    #[test]
    fn a_change_is_saved_at_once_however_the_game_was_started() {
        let home = std::env::temp_dir().join(format!("victory-menu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // SAFETY: no other test in this crate reads these two.
        unsafe {
            std::env::remove_var("VICTORY_MENU_FILE");
            std::env::set_var("VICTORY_HOME", &home);
        }
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        menu.started = menu.values.clone();
        let dlss = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_DLSS").expect("in the menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).expect("saved without a save line");
        assert!(text.contains("VICTORY_MENU_DLSS=quality"), "{text}");
        assert_eq!(menu.note, "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME");
        // Every note fits the box and has its letters.
        for note in [menu.note.as_str(), "SAVED. ON NOW", "SAVED. APPLIES AT THE NEXT START", "NO FOLDER FOR THE SETTINGS FILE"] {
            assert!(note.len() <= COLUMNS as usize, "{note}");
            assert!(note.bytes().all(|c| glyph(c) != glyph(b'#')), "{note}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn every_line_fits_and_every_character_has_a_picture() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        menu.started = menu.values.clone();
        for at in 0..ITEMS.len() + ACTIONS.len() {
            menu.at = at;
            for line in menu.lines() {
                assert!(line.len() <= COLUMNS as usize, "{line}");
                for c in line.bytes() {
                    assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
                }
            }
        }
    }

    #[test]
    fn the_link_is_always_right_under_the_note() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        menu.started = menu.values.clone();
        for note in ["", "SAVED"] {
            menu.note = note.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let lines = menu.lines();
                assert_eq!(lines.len(), LINES as usize);
                let n = lines.len();
                assert!(lines[n - 2].starts_with("* = CHANGED") || lines[n - 2] == note, "{}", lines[n - 2]);
                assert_eq!(lines[n - 1], REPO);
                // What a preload costs, and what MFG Unlocker is, is said while it is picked, and only then.
                let about = &lines[n - 5..n - 2];
                if at < ITEMS.len() && ITEMS[at].var == PRESET {
                    assert_eq!(about, ABOUT_PRESET);
                } else if at == ITEMS.len() + PRELOAD {
                    assert_eq!(about, ABOUT_PRELOAD);
                } else if at == ITEMS.len() + EXPORT {
                    assert_eq!(about, ABOUT_EXPORT);
                } else if at == ITEMS.len() + IMPORT {
                    assert_eq!(about, ABOUT_IMPORT);
                } else if at < ITEMS.len() && ITEMS[at].var == MFG {
                    assert_eq!(about, ABOUT_MFG);
                } else {
                    assert!(about.iter().all(String::is_empty), "{about:?}");
                }
            }
        }
        assert_eq!(ACTIONS[PRELOAD], "PRELOAD SHADERS (RESTARTS THE GAME)");
        assert!(CONFIRM_PRELOAD.len() <= COLUMNS as usize);
        assert_eq!(ACTIONS[EXPORT], "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)");
        assert_eq!(ACTIONS[IMPORT], "IMPORT SAVE (PICK FROM SAVES)");
        let pick = [PICK_TITLE, PICK_HELP, PICK_NONE, PICK_BACK, CONFIRM_IMPORT, "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE"];
        for line in ABOUT_EXPORT.iter().chain(&ABOUT_IMPORT).chain(&ABOUT_PICK).chain(&pick) {
            assert!(line.len() <= COLUMNS as usize, "{line}");
            assert!(line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        assert!(ABOUT_MFG.iter().all(|l| l.len() <= COLUMNS as usize));
        for line in ABOUT_NO_DLSS {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        // DLSS picked on where NVIDIA's files are missing (no VICTORY_STREAMLINE_DIR in tests): said so.
        let dlss = ITEMS.iter().position(|i| i.var == DLSS).expect("in the menu");
        menu.at = dlss;
        menu.values[dlss] = "quality".to_owned();
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_NO_DLSS);
        menu.values[dlss] = "off".to_owned();
        let lines = menu.lines();
        assert!(lines[lines.len() - 5..lines.len() - 2].iter().all(String::is_empty));
        assert_eq!(ITEMS.iter().filter(|i| i.var == MFG).count(), 1);
        // Frame generation turned on in a run started without it (no Streamline in tests): a
        // restart is required, and the menu says so; OFF needs no word.
        for line in ABOUT_FRAMEGEN_RESTART {
            assert!(line.len() <= COLUMNS as usize && line.bytes().all(|c| glyph(c) != glyph(b'#')), "{line}");
        }
        let fg = ITEMS.iter().position(|i| i.var == FRAMEGEN).expect("in the menu");
        menu.at = fg;
        menu.values[fg] = "0".to_owned();
        menu.change(fg, 1);
        assert_eq!(menu.values[fg], "2");
        assert_eq!(menu.note, "RESTART REQUIRED TO ENABLE FRAME GENERATION");
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_FRAMEGEN_RESTART);
        menu.change(fg, -1);
        assert!(menu.note.is_empty());
        let lines = menu.lines();
        assert!(lines[lines.len() - 5..lines.len() - 2].iter().all(String::is_empty));
    }

    #[test]
    fn presets_apply_linked_settings_and_a_tweak_selects_custom() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        menu.started = menu.values.clone();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("in the menu");
        let (preset, dlss, res, workers) = (at(PRESET), at(DLSS), at("VICTORY_MENU_RES"), at("VICTORY_PIPELINE_WORKERS"));
        menu.apply_preset("low");
        assert_eq!((menu.values[preset].as_str(), menu.values[dlss].as_str()), ("low", "balanced"));
        assert_eq!(menu.values[res].as_str(), "1080to1440");
        assert_eq!(menu.value("VICTORY_ALLOCATOR_TRIM"), "1");
        assert_eq!(menu.value("VICTORY_LEVELS_ON_DEMAND"), "1");
        // A linked setting changed: the preset becomes Custom.
        menu.change(dlss, 1);
        assert_eq!(menu.values[preset], victory_presets::CUSTOM);
        // Picking High again fills the whole linked set.
        menu.apply_preset("high");
        assert_eq!(menu.values[preset].as_str(), "high");
        assert_eq!(menu.values[res].as_str(), "1440");
        assert_eq!(menu.value("VICTORY_MENU_FRAMEGEN"), "2");
        assert_eq!(menu.value("VICTORY_TEXTURE_STAGE_MB"), "256");
        assert_eq!(
            menu.values[workers].parse::<usize>().ok(),
            victory_presets::workers_for("high", cores())
        );
        // Display lives in its own section, not in Controls or Upscaling.
        for var in ["VICTORY_MENU_RES", "VICTORY_FULLSCREEN", "VICTORY_TEARING", "VICTORY_MENU_FPS", "VICTORY_DISPLAY_REFRESH"] {
            assert_eq!(section(&ITEMS[at(var)]), "DISPLAY & WINDOW", "{var}");
        }
        assert_eq!(section(&ITEMS[at("VICTORY_KEYBOARD")]), "CONTROLS & HUD");
        assert_eq!(section(&ITEMS[at("VICTORY_TEXTURE_BUDGET_MB")]), "MEMORY & TEXTURES");
    }

    #[test]
    fn key_bindings_are_shown_and_written() {
        let text = "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = F # car\r\nY = G\r\n";
        let edited = binds::edited(text, "Y", "E");
        assert_eq!(edited, "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = E\r\n");
        assert!(binds::edited("A = Shift\n", "LB", "Tab").ends_with("LB = Tab\n"));
        let b = binds::Binds::of(&edited);
        assert_eq!((b.value("rt").as_str(), b.value("Y").as_str(), b.value("LB").as_str()), ("MOUSE1", "E", ""));
        assert_eq!((binds::name(b'W'), binds::name(1), binds::name(0xA2)), ("W".to_owned(), "Mouse1".to_owned(), "0xA2".to_owned()));
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: Some(b), mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        menu.started = menu.values.clone();
        let mut fixed = [BINDS_TITLE, BINDS_HELP, BINDS_BACK, BINDS_OFF, "COULD NOT SAVE BINDINGS.INI", "MOUSE SENSITIVITY: 0.150"].map(str::to_owned).to_vec();
        fixed.extend(binds::ROWS.iter().map(|(_, l)| format!("PRESS A KEY OR MOUSE BUTTON: {l}")));
        for at in 0..=binds::ROWS.len() {
            menu.binds.as_mut().expect("shown").at = at;
            let lines = menu.lines();
            assert_eq!(lines.len(), 3 + ROWS + 1 + 3 + 2);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_BINDS);
            assert!(lines.iter().any(|l| l.starts_with('>')));
            fixed.extend(lines);
        }
        for line in fixed.iter().map(String::as_str).chain(ABOUT_BINDS) {
            assert!(line.len() <= COLUMNS as usize, "{line}");
            for c in line.bytes() {
                assert_ne!(glyph(c.to_ascii_uppercase()), glyph(b'#'), "{line}: {}", c as char);
            }
        }
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = Menu { values: ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None, mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        menu.started = menu.values.clone();
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }

    #[test]
    fn a_shared_save_name_is_shown_in_letters_the_menu_has() {
        let names = vec!["save 2026-11-27 23-45-10.zip".to_owned(), "Jason's boat ~ 100% [\u{e9}] and a very long name that goes on and on.zip".to_owned()];
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: ITEMS.len() + IMPORT, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: names, import_at: 0, picking: true, binds: None, mouse_down: false, mouse_click: None, mouse_hover: None, mouse_preset_hover: None };
        menu.started = menu.values.clone();
        let check = |menu: &Menu| {
            let lines = menu.lines();
            assert_eq!(lines.len(), LINES as usize);
            assert_eq!(lines[lines.len() - 1], REPO);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], ABOUT_PICK);
            for line in &lines {
                assert!(line.len() <= COLUMNS as usize, "{line}");
                assert!(line.bytes().all(|c| glyph(c.to_ascii_uppercase()) != glyph(b'#')), "{line}");
            }
            lines
        };
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == "> SAVE 2026-11-27 23-45-10.ZIP"), "{lines:?}");
        assert!(lines.iter().any(|l| l == &format!("  {PICK_BACK}")), "{lines:?}");
        menu.import_at = 1;
        check(&menu);
        menu.import_at = 2;
        assert!(check(&menu).iter().any(|l| l == &format!("> {PICK_BACK}")));
        // Many saves: the list scrolls and the box keeps its size.
        menu.imports = (0..50).map(|i| format!("save {i}.zip")).collect();
        for at in [0, 25, 49, 50] {
            menu.import_at = at;
            let lines = check(&menu);
            let picked = if at == 50 { format!("> {PICK_BACK}") } else { format!("> SAVE {at}.ZIP") };
            assert!(lines.contains(&picked), "{at}: {lines:?}");
        }
        menu.imports.clear();
        menu.import_at = 0;
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == PICK_NONE));
        assert!(lines.iter().any(|l| l == &format!("> {PICK_BACK}")));
    }
}
