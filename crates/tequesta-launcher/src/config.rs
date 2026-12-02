use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// The preset setting, its values and its notes come from `victory-presets`, the
/// same list the F1 menu applies.
pub const PRESET_VAR: &str = victory_presets::PRESET_VAR;
pub const CUSTOM_PRESET: &str = victory_presets::CUSTOM;
pub const PRESETS: &[(&str, &str)] = victory_presets::CHOICES;
pub const RES_VAR: &str = "VICTORY_MENU_RES";
pub const DLSS_VAR: &str = "VICTORY_MENU_DLSS";
pub const DLSS_PRESET_VAR: &str = "VICTORY_DLSS_PRESET";
pub const FRAMEGEN_VAR: &str = "VICTORY_MENU_FRAMEGEN";
pub const FG_TYPE_VAR: &str = "VICTORY_MENU_FG_TYPE";
pub const MFG_VAR: &str = "VICTORY_MFG_UNLOCKER";
pub const FPS_VAR: &str = "VICTORY_MENU_FPS";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingTab {
    Upscaling,
    Display,
    Graphics,
    Controls,
}

pub struct SettingDef {
    pub tab: SettingTab,
    pub var: &'static str,
    pub label: &'static str,
    pub values: &'static [(&'static str, &'static str)],
    pub note: &'static str,
}

const ON_UNSET: &[(&str, &str)] = &[("1", "ON"), ("", "OFF")];
const UNSET_ON: &[(&str, &str)] = &[("", "OFF"), ("1", "ON")];
const ON_OFF: &[(&str, &str)] = &[("1", "ON"), ("0", "OFF")];
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 OFF")];

pub const SETTINGS_DEFS: &[SettingDef] = &[
    // Upscaling & frame generation.
    SettingDef {
        tab: SettingTab::Upscaling,
        var: DLSS_VAR,
        label: "DLSS Mode",
        values: &[
            ("quality", "QUALITY"),
            ("balanced", "BALANCED"),
            ("performance", "PERFORMANCE"),
            ("ultraperformance", "ULTRA PERFORMANCE"),
            ("dlaa", "DLAA (NATIVE)"),
            ("off", "OFF"),
        ],
        note: "NVIDIA Streamline DLSS Super Resolution.",
    },
    SettingDef {
        tab: SettingTab::Upscaling,
        var: DLSS_PRESET_VAR,
        label: "DLSS Model",
        values: &[("", "DEFAULT"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")],
        note: "Streamline DLSS preset model.",
    },
    SettingDef {
        tab: SettingTab::Upscaling,
        var: FRAMEGEN_VAR,
        label: "Frame Generation",
        values: &[
            ("0", "OFF"),
            ("2", "2X"),
            ("3", "3X"),
            ("4", "4X"),
            ("5", "5X"),
            ("6", "6X (MOST)"),
        ],
        note: "3X-6X requires RTX 50 or compatible driver.",
    },
    SettingDef {
        tab: SettingTab::Upscaling,
        var: FG_TYPE_VAR,
        label: "Frame Gen Type",
        values: &[
            ("auto", "AUTO"),
            ("dlss", "DLSS"),
            ("fsr", "FSR 3 (OLDER CARDS)"),
        ],
        note: "AUTO uses DLSS FG where available, else AMD FSR 3.",
    },
    SettingDef {
        tab: SettingTab::Upscaling,
        var: MFG_VAR,
        label: "MFG Unlocker (Mod, RTX 20/30)",
        values: UNSET_ON,
        note: "Third-party mod for DLSS FG on RTX 20/30 cards.",
    },
    // Display & window.
    SettingDef {
        tab: SettingTab::Display,
        var: RES_VAR,
        label: "Resolution",
        values: &[
            ("1440", "1440P NATIVE"),
            ("1080to1440", "1080P TO 1440P"),
            ("4k", "4K"),
        ],
        note: "Output resolution. 1080P renders at 1080p and lets the title scale to 1440p.",
    },
    SettingDef {
        tab: SettingTab::Display,
        var: "VICTORY_FULLSCREEN",
        label: "Display Mode",
        values: &[("", "WINDOWED"), ("1", "WINDOWED FULLSCREEN (BORDERLESS)")],
        note: "Windowed keeps the desktop; borderless covers the screen.",
    },
    SettingDef {
        tab: SettingTab::Display,
        var: "VICTORY_TEARING",
        label: "VSync",
        values: &[("0", "ON (NO TEARING)"), ("", "OFF (TEARING ALLOWED)")],
        note: "ON waits for the screen's refresh; OFF lets frames show at once.",
    },
    SettingDef {
        tab: SettingTab::Display,
        var: FPS_VAR,
        label: "Frame Rate Cap",
        values: &[
            ("1000", "NONE"),
            ("120", "120"),
            ("60", "60"),
            ("30", "30 (THE GAME)"),
        ],
        note: "Target pacing interval.",
    },
    SettingDef {
        tab: SettingTab::Display,
        var: "VICTORY_DISPLAY_REFRESH",
        label: "Refresh Rate",
        values: &[
            ("", "DEFAULT"),
            ("120", "120 HZ"),
            ("144", "144 HZ"),
            ("165", "165 HZ"),
            ("240", "240 HZ"),
        ],
        note: "Refresh rate reported to the title, when the screen offers it.",
    },
    // Graphics.
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_WATER_LIGHT",
        label: "Water Light",
        values: &[("", "ON"), ("0", "OFF")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_AMBIENT",
        label: "Light Estimate",
        values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "OFF")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_PROBE_NEUTRAL",
        label: "Neutral Probe Light",
        values: &[("0.3", "ON"), ("0", "OFF")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_AMBIENT_SPECULAR",
        label: "Reflection Estimate",
        values: ON_UNSET,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_AMBIENT_AIR",
        label: "Fog Cap",
        values: &[("1.5", "1.5"), ("1", "1"), ("2", "2"), ("", "NONE")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_BVH_BUILDER",
        label: "Ray Tracing (Slow, Broken)",
        values: UNSET_ON,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_LEAVE_OUT",
        label: "Face Relocation & Heat Haze",
        values: &[
            ("731a39171b568298", "RELOCATION ON"),
            ("", "ALSO HEAT HAZE (-5%)"),
            ("02384a60fda6f2d0,731a39171b568298", "BOTH LEFT OUT"),
        ],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_EARLY_DEPTH",
        label: "Early Depth Test",
        values: ON_UNSET,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_WC_NO_BACK",
        label: "Skip Big Copy-Backs",
        values: ON_UNSET,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_SOFT_VIEWS",
        label: "Soft Views (No Cut Freezes)",
        values: &[("copies", "ON"), ("", "OFF")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_TEXTURE_NO_WAIT",
        label: "Texture No Wait",
        values: ON_UNSET,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_RELAY",
        label: "Relay (Speed, Triangles)",
        values: STAGES,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_CARD_STEPS",
        label: "Card Steps",
        values: STAGES,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_PLACED_FILLS",
        label: "Constants After Placed Copies",
        values: UNSET_ON,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_INDIRECT_BATCH",
        label: "Indirect Batch",
        values: STAGES,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_CARD_BUFFERS_MIN_KB",
        label: "Card Compares From (KB)",
        values: &[("64", "64"), ("1024", "1024")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_PORT_CONSTANTS",
        label: "Constants Heap In Place",
        values: UNSET_ON,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_THIN",
        label: "Thin Lists",
        values: ON_UNSET,
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_JOIN_PARTS",
        label: "Join Parts",
        values: &[("8", "8"), ("", "1 (OFF)")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_ASYNC_SUBMIT",
        label: "Async Submit (FG Without Thin)",
        values: UNSET_ON,
        note: "",
    },
    // Memory, textures and pipelines: the presets size these.
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_TEXTURE_BUDGET_MB",
        label: "Texture Budget (MB)",
        values: &[
            ("1024", "1024"),
            ("1536", "1536"),
            ("2048", "2048"),
            ("3072", "3072"),
            ("4096", "4096"),
            ("6144", "6144"),
        ],
        note: "Cap on host copies of title textures; RAM in use for textures.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_VRAM_BUDGET_MB",
        label: "VRAM Budget (MB)",
        values: &[
            ("4096", "4096"),
            ("6144", "6144"),
            ("8192", "8192"),
            ("9216", "9216"),
            ("10240", "10240"),
            ("12288", "12288"),
            ("14336", "14336"),
        ],
        note: "Most of the card's memory the runtime takes as its budget.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_TEXTURE_ROOM_PERCENT",
        label: "Texture Room (%)",
        values: &[
            ("72", "72"),
            ("78", "78"),
            ("80", "80"),
            ("82", "82"),
            ("84", "84"),
            ("86", "86"),
            ("90", "90"),
        ],
        note: "Share of the VRAM budget host textures may fill.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_TEXTURE_STAGE_MB",
        label: "Texture Stage (MB)",
        values: &[("64", "64"), ("128", "128"), ("256", "256"), ("512", "512")],
        note: "Bytes of staged texture uploads a pass may queue.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_TEXTURE_FIRST_UPLOAD_MB",
        label: "First Upload (MB)",
        values: &[
            ("32", "32"),
            ("64", "64"),
            ("128", "128"),
            ("256", "256"),
            ("512", "512"),
        ],
        note: "Allowance for a slot that has never had a host texture.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_UPLOAD_POOL_MB",
        label: "Upload Pool (MB)",
        values: &[
            ("256", "256"),
            ("512", "512"),
            ("1024", "1024"),
            ("2048", "2048"),
        ],
        note: "Upload buffer pool kept for texture copies.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_PIPELINE_PREWARM_STARTUP_COMPUTE",
        label: "Startup Compute Prewarm (A/B)",
        values: UNSET_ON,
        note: "Experimental: prioritize the reported startup compute pipeline; compare ON vs OFF.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_PIPELINE_WORKERS",
        label: "Pipeline Workers",
        values: &[
            ("2", "2"),
            ("3", "3"),
            ("4", "4"),
            ("5", "5"),
            ("6", "6"),
            ("8", "8"),
            ("10", "10"),
            ("12", "12"),
            ("14", "14"),
            ("16", "16"),
        ],
        note: "Threads that make pipelines; Auto-Detect adapts it to the CPU.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_PIPELINE_SLOW",
        label: "Pipeline Slow Limit",
        values: ON_OFF,
        note: "ON limits long pipelines to a quarter of the workers while loading.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_LEVELS_ON_DEMAND",
        label: "Levels On Demand",
        values: ON_OFF,
        note: "ON streams texture levels as they are first used.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_UPLOAD_AHEAD",
        label: "Upload Ahead",
        values: ON_OFF,
        note: "ON uploads the next textures before the draws ask for them.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_TEXTURE_STAGE_MS",
        label: "Texture Stage (MS)",
        values: &[
            ("16", "16"),
            ("24", "24"),
            ("32", "32"),
            ("48", "48"),
            ("64", "64"),
        ],
        note: "Milliseconds a frame's texture staging pass may take.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_TEXTURE_CATCHUP",
        label: "Texture Catch-Up",
        values: ON_OFF,
        note: "ON lets the staging pass catch up three times faster when room allows.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_PRELUDE_UPLOADS",
        label: "Prelude Uploads",
        values: ON_OFF,
        note: "ON uploads the first-use textures before the frame needs them.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_SLOT_EVICT",
        label: "Slot Eviction",
        values: ON_OFF,
        note: "ON gives back texture slots the title stops using.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_SLOT_EVICT_PERCENT",
        label: "Slot Evict (%)",
        values: &[
            ("70", "70"),
            ("75", "75"),
            ("80", "80"),
            ("85", "85"),
            ("90", "90"),
        ],
        note: "How full the card may get before unused slots go.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_ALLOCATOR_TRIM",
        label: "Allocator Trim",
        values: ON_OFF,
        note: "ON returns freed allocator memory to the system.",
    },
    SettingDef {
        tab: SettingTab::Graphics,
        var: "VICTORY_BUDGET_PACK",
        label: "Budget Pack",
        values: ON_OFF,
        note: "ON packs small buffers into shared card memory.",
    },
    // Controls & HUD.
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_KBM_NATIVE",
        label: "Native Keyboard & Mouse",
        values: &[("1", "ON (AZERTY / SCANCODES)"), ("0", "OFF")],
        note: "125 Hz raw mouse pump & scancode translation.",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_MOUSE_SENS",
        label: "Mouse Sensitivity",
        values: &[
            ("0.25", "0.25X"),
            ("0.5", "0.50X"),
            ("1", "1.00X"),
            ("2", "2.00X"),
            ("4", "4.00X"),
            ("8", "8.00X"),
        ],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_MOUSE_CAPTURE",
        label: "F2 Mouse Capture Toggle",
        values: &[("1", "ENABLED"), ("0", "DISABLED")],
        note: "",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_FPS_LINE",
        label: "FPS Line",
        values: &[("1", "ON"), ("0", "OFF")],
        note: "Top-left FPS & Frame Gen counter.",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_PANEL",
        label: "Performance HUD (F3)",
        values: &[("0", "OFF"), ("1", "ON")],
        note: "Full F3 stats overlay.",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_MNK",
        label: "Custom Key Bindings",
        values: UNSET_ON,
        note: "Uses bindings.ini when enabled.",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_KEYBOARD",
        label: "Keyboard Device",
        values: &[("", "ON (KEYBOARD + PAD)"), ("0", "OFF (GAMEPAD ONLY)")],
        note: "OFF: the keyboard is no device, no stand-in pad, and reads no binds.",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_GAMEPAD_SHIM",
        label: "Gamepad Provider",
        values: &[("", "GAMEINPUT FIRST (MICROSOFT GAMEINPUT)"), ("0", "SYSTEM XINPUT ONLY")],
        note: "GameInput's XInput first, then the system one: catches pads the system API misses.",
    },
    SettingDef {
        tab: SettingTab::Controls,
        var: "VICTORY_IME_ENGLISH",
        label: "English Keyboard Layout",
        values: UNSET_ON,
        note: "",
    },
];

/// The note shown under a preset's button.
pub fn preset_note(id: &str) -> &'static str {
    victory_presets::preset(id).map_or("", |p| p.note)
}

/// Which GitHub release series the updater follows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ReleaseChannel {
    #[default]
    Stable,
    PreRelease,
}

impl ReleaseChannel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::PreRelease => "Pre-release",
        }
    }

    pub fn is_pre_release(self) -> bool {
        matches!(self, Self::PreRelease)
    }

    fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "pre-release" | "prerelease" | "pre" => Self::PreRelease,
            _ => Self::Stable,
        }
    }
}

/// Reads a channel without rejecting the whole config over an unknown value: `load` falls back
/// to `default()` on a parse error, which would drop `game_exe` and `repo_dir` too.
fn deserialize_release_channel<'de, D>(deserializer: D) -> Result<ReleaseChannel, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = String::deserialize(deserializer)?;
    Ok(ReleaseChannel::parse(&value))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherConfig {
    pub game_exe: String,
    pub repo_dir: String,
    pub build_profile: String,
    pub check_updates_on_startup: bool,
    /// Stable by default; testers opt into the pre-release channel from the Updates tab.
    #[serde(default, deserialize_with = "deserialize_release_channel")]
    pub release_channel: ReleaseChannel,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self {
            game_exe: String::new(),
            repo_dir: String::new(),
            build_profile: "release".to_owned(),
            check_updates_on_startup: true,
            release_channel: ReleaseChannel::Stable,
        }
    }
}

impl LauncherConfig {
    pub fn config_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("Tequesta").join("launcher.toml")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        toml::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create {}", parent.display()))?;
        }
        let body = toml::to_string_pretty(self)?;
        std::fs::write(&path, body)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct VictorySettings {
    pub values: BTreeMap<String, String>,
    /// Hardware threads, when the launcher detected them: presets adapt
    /// `VICTORY_PIPELINE_WORKERS` to it.
    cores: Option<usize>,
}

/// What a settings file said, for the first-launch auto-detection.
pub struct LoadOutcome {
    pub settings: VictorySettings,
    pub file_existed: bool,
    /// A non-empty preset was recorded, so the user's choice is kept.
    pub preset_recorded: bool,
    /// The file carried settings of the old console profiles, dropped here.
    pub dropped_legacy: bool,
}

impl Default for VictorySettings {
    fn default() -> Self {
        let mut values = BTreeMap::new();
        for def in SETTINGS_DEFS {
            let default_val = match def.var {
                "VICTORY_KBM_NATIVE" | "VICTORY_MOUSE_CAPTURE" | "VICTORY_MOUSE_SENS" => "1",
                _ => def.values[0].0,
            };
            values.insert(def.var.to_owned(), default_val.to_owned());
        }
        let mut out = Self { values, cores: None };
        out.apply_preset("medium");
        out
    }
}

impl VictorySettings {
    pub fn settings_file_path(exe_dir: &Path, repo_dir: Option<&Path>) -> PathBuf {
        if let Some(repo) = repo_dir {
            return repo.join("victory-settings.txt");
        }
        let beside_exe = exe_dir.join("victory-settings.txt");
        if beside_exe.exists() || dir_is_writable(exe_dir) {
            return beside_exe;
        }
        std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| exe_dir.to_path_buf())
            .join("victory")
            .join("victory-settings.txt")
    }

    /// The detected CPU threads, for the presets' pipeline workers.
    pub fn with_cores(mut self, cores: Option<usize>) -> Self {
        self.cores = cores;
        let preset = self.get(PRESET_VAR).to_owned();
        if victory_presets::preset(&preset).is_some() {
            self.apply_preset(&preset);
        }
        self
    }

    pub fn cores(&self) -> Option<usize> {
        self.cores
    }

    pub fn load(path: &Path) -> Self {
        Self::load_with_status(path, None).settings
    }

    /// Reads `path`, dropping the old console-profile keys. A legacy preset name
    /// (`max-fps`, `balanced-rtx`, `quality`) is moved to its PC profile; an
    /// unknown one becomes `custom`.
    pub fn load_with_status(path: &Path, cores: Option<usize>) -> LoadOutcome {
        let file_existed = path.is_file();
        let mut out = Self::default();
        out.cores = cores;
        let Ok(text) = std::fs::read_to_string(path) else {
            return LoadOutcome { settings: out, file_existed, preset_recorded: false, dropped_legacy: false };
        };
        let mut preset_recorded = false;
        let mut managed_seen = false;
        let mut dropped_legacy = false;
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                let value = v.trim();
                if !key.starts_with("VICTORY_") {
                    continue;
                }
                if victory_presets::is_legacy(key) {
                    dropped_legacy = true;
                    continue;
                }
                if key == PRESET_VAR && !value.is_empty() {
                    preset_recorded = true;
                } else if victory_presets::managed(key) {
                    managed_seen = true;
                }
                out.values.insert(key.to_owned(), value.to_owned());
            }
        }
        if let Some(recorded) = out.values.get(PRESET_VAR).cloned() {
            if let Some(mapped) = victory_presets::legacy(&recorded) {
                out.apply_preset(mapped);
                dropped_legacy = true;
            } else if victory_presets::preset(&recorded).is_none() {
                out.values.insert(PRESET_VAR.to_owned(), CUSTOM_PRESET.to_owned());
            } else if !managed_seen {
                // Only the name was saved: fill the settings it stands for.
                out.apply_preset(&recorded);
            }
        }
        // A saved preset whose linked settings were edited by hand shows Custom.
        if managed_seen {
            out.detect_custom();
        }
        LoadOutcome { settings: out, preset_recorded, file_existed, dropped_legacy }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = String::from(
            "# Saved by Tequesta Launcher / F1 menu; applied over the play settings at every start (an empty value: unset).\r\n",
        );
        for (k, v) in &self.values {
            if victory_presets::is_legacy(k) {
                continue;
            }
            out.push_str(&format!("{k}={v}\r\n"));
        }
        std::fs::write(path, out)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(())
    }

    pub fn reset(path: &Path) -> Self {
        let _ = std::fs::remove_file(path);
        Self::default()
    }

    pub fn get(&self, var: &str) -> &str {
        self.values.get(var).map(String::as_str).unwrap_or("")
    }

    pub fn set(&mut self, var: &str, value: &str) {
        if var == PRESET_VAR {
            self.values.insert(var.to_owned(), value.to_owned());
            if value != CUSTOM_PRESET {
                self.apply_preset(value);
            }
            return;
        }
        self.values.insert(var.to_owned(), value.to_owned());
        if victory_presets::managed(var) {
            self.detect_custom();
        }
    }

    /// Applies one of the four profiles and all the settings it writes.
    pub fn apply_preset(&mut self, preset: &str) {
        self.values.insert(PRESET_VAR.to_owned(), preset.to_owned());
        for (var, value) in victory_presets::apply(preset, self.cores) {
            self.values.insert(var.to_owned(), value);
        }
    }

    /// The preset matching the current hardware, given what the launcher detected.
    pub fn recommended(&self, ram_bytes: u64, vram_bytes: Option<u64>, cores: usize) -> &'static str {
        victory_presets::recommend(ram_bytes, vram_bytes, cores)
    }

    /// Moves to `custom` as soon as a preset-managed setting differs from the
    /// selected profile.
    fn detect_custom(&mut self) {
        let current = self.get(PRESET_VAR).to_owned();
        if current == CUSTOM_PRESET || victory_presets::preset(&current).is_none() {
            return;
        }
        let matches = victory_presets::matches(
            &current,
            |var| self.values.get(var).cloned(),
            self.cores,
        );
        if !matches {
            self.values.insert(PRESET_VAR.to_owned(), CUSTOM_PRESET.to_owned());
        }
    }

    pub fn display_label(def: &SettingDef, val: &str) -> String {
        def.values
            .iter()
            .find(|(v, _)| *v == val)
            .map(|(_, l)| (*l).to_owned())
            .unwrap_or_else(|| {
                if val.is_empty() {
                    "NOT SET".to_owned()
                } else {
                    val.to_ascii_uppercase()
                }
            })
    }
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(".tequesta-write-probe");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Configs written before the channel existed, and both spellings the UI/TOML may carry.
    #[test]
    fn release_channel_defaults_to_stable_and_reads_pre_release() {
        let cfg: LauncherConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.release_channel, ReleaseChannel::Stable);

        let cfg: LauncherConfig = toml::from_str(r#"release_channel = "pre-release""#).unwrap();
        assert_eq!(cfg.release_channel, ReleaseChannel::PreRelease);

        let cfg: LauncherConfig = toml::from_str(r#"release_channel = "Prerelease""#).unwrap();
        assert_eq!(cfg.release_channel, ReleaseChannel::PreRelease);
    }

    /// An unknown value must not reset `game_exe`/`repo_dir` through `unwrap_or_default`.
    #[test]
    fn an_unknown_release_channel_keeps_the_other_settings() {
        let cfg: LauncherConfig =
            toml::from_str("game_exe = 'C:/game.exe'\nrelease_channel = 'beta'\n").unwrap();
        assert_eq!(cfg.release_channel, ReleaseChannel::Stable);
        assert_eq!(cfg.game_exe, "C:/game.exe");
    }

    #[test]
    fn a_preset_change_sets_the_profile_and_custom_follows_a_tweak() {
        let mut s = VictorySettings::default();
        s.apply_preset("low");
        assert_eq!(s.get(PRESET_VAR), "low");
        assert_eq!(s.get("VICTORY_ALLOCATOR_TRIM"), "1");
        assert_eq!(s.get("VICTORY_LEVELS_ON_DEMAND"), "1");

        s.set("VICTORY_MENU_DLSS", "dlaa");
        assert_eq!(s.get(PRESET_VAR), CUSTOM_PRESET);

        s.set(PRESET_VAR, "medium");
        assert_eq!(s.get(PRESET_VAR), "medium");
        assert_eq!(s.get("VICTORY_MENU_DLSS"), "quality");
    }

    #[test]
    fn startup_compute_prewarm_is_opt_in_and_persisted_as_a_setting() {
        let mut settings = VictorySettings::default();
        let var = "VICTORY_PIPELINE_PREWARM_STARTUP_COMPUTE";
        assert_eq!(settings.get(var), "");

        settings.set(var, "1");
        assert_eq!(settings.get(var), "1");
    }

    #[test]
    fn workers_are_adapted_to_the_detected_cpu() {
        let s = VictorySettings::default().with_cores(Some(12));
        assert_eq!(s.get("VICTORY_PIPELINE_WORKERS"), "6");
        // Changing a worker is a tweak: the preset becomes Custom.
        let mut s = s;
        s.set("VICTORY_PIPELINE_WORKERS", "2");
        assert_eq!(s.get(PRESET_VAR), CUSTOM_PRESET);
    }

    #[test]
    fn an_old_file_is_read_but_its_console_keys_and_preset_name_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("victory-settings.txt");
        std::fs::write(
            &path,
            "# old\r\nVICTORY_MENU_CONSOLE=series-s\r\nVICTORY_MENU_S_RES=540\r\n\
             VICTORY_MENU_PRESET=balanced-rtx\r\nVICTORY_AMBIENT=0.5\r\n",
        )
        .unwrap();
        let outcome = VictorySettings::load_with_status(&path, Some(8));
        assert!(outcome.file_existed && outcome.preset_recorded && outcome.dropped_legacy);
        let s = outcome.settings;
        assert_eq!(s.get(PRESET_VAR), "medium");
        assert_eq!(s.get("VICTORY_AMBIENT"), "0.8");
        // The dropped keys are not written again.
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("VICTORY_MENU_CONSOLE") && !text.contains("VICTORY_MENU_S_RES"), "{text}");
        assert!(text.contains("VICTORY_MENU_PRESET=medium"), "{text}");
    }

    #[test]
    fn a_file_without_a_preset_is_reported_for_auto_detection() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("victory-settings.txt");
        std::fs::write(&path, "VICTORY_AMBIENT=0.5\r\n").unwrap();
        let outcome = VictorySettings::load_with_status(&path, Some(8));
        assert!(outcome.file_existed && !outcome.preset_recorded);
    }
}
