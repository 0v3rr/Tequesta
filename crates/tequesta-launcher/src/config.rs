use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

pub const PRESET_VAR: &str = "VICTORY_MENU_PRESET";
pub const DLSS_VAR: &str = "VICTORY_MENU_DLSS";
pub const DLSS_PRESET_VAR: &str = "VICTORY_DLSS_PRESET";
pub const FRAMEGEN_VAR: &str = "VICTORY_MENU_FRAMEGEN";
pub const FG_TYPE_VAR: &str = "VICTORY_MENU_FG_TYPE";
pub const MFG_VAR: &str = "VICTORY_MFG_UNLOCKER";
pub const CONSOLE_VAR: &str = "VICTORY_MENU_CONSOLE";
pub const X_RES_VAR: &str = "VICTORY_MENU_RES";
pub const S_RES_VAR: &str = "VICTORY_MENU_S_RES";
pub const FPS_VAR: &str = "VICTORY_MENU_FPS";

pub const PRESETS: &[(&str, &str)] = &[
    ("max-fps", "MAX FPS"),
    ("balanced-rtx", "BALANCED RTX"),
    ("quality", "QUALITY"),
];

pub const S_MODES: [(&str, &str); 5] = [
    ("1080", "dlaa"),
    ("720", "quality"),
    ("626", "balanced"),
    ("540", "performance"),
    ("360", "ultraperformance"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SettingTab {
    Upscaling,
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
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 OFF")];

pub const SETTINGS_DEFS: &[SettingDef] = &[
    // Upscaling & FG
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
    SettingDef {
        tab: SettingTab::Upscaling,
        var: CONSOLE_VAR,
        label: "Console Profile",
        values: &[
            ("series-x", "SERIES X"),
            ("series-s", "SERIES S (FASTER)"),
        ],
        note: "Series S uses lighter internal rendering.",
    },
    SettingDef {
        tab: SettingTab::Upscaling,
        var: X_RES_VAR,
        label: "Series X Resolution",
        values: &[
            ("1440", "1440P"),
            ("1080to1440", "1080P TO 1440P"),
            ("4k", "4K"),
        ],
        note: "Output & scene resolution for Series X profile.",
    },
    SettingDef {
        tab: SettingTab::Upscaling,
        var: S_RES_VAR,
        label: "Series S Picture",
        values: &[
            ("1080", "1920X1080 (DLAA)"),
            ("720", "1280X720 (THE GAME)"),
            ("626", "1113X626"),
            ("540", "960X540"),
            ("360", "640X360 (FASTEST)"),
        ],
        note: "Synced with DLSS Mode on Series S.",
    },
    SettingDef {
        tab: SettingTab::Upscaling,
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
    // Graphics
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
    // Controls & HUD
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
        var: "VICTORY_FULLSCREEN",
        label: "Display Mode",
        values: &[("", "WINDOWED"), ("1", "BORDERLESS FULLSCREEN")],
        note: "",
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
        values: &[("", "GAMEPAD FIRST (MICROSOFT GAMEINPUT)"), ("0", "SYSTEM XINPUT ONLY")],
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
}

impl Default for VictorySettings {
    fn default() -> Self {
        let mut values = BTreeMap::new();
        values.insert(PRESET_VAR.to_owned(), "balanced-rtx".to_owned());
        for def in SETTINGS_DEFS {
            let default_val = match def.var {
                "VICTORY_KBM_NATIVE" | "VICTORY_MOUSE_CAPTURE" | "VICTORY_MOUSE_SENS" => "1",
                _ => def.values[0].0,
            };
            values.insert(def.var.to_owned(), default_val.to_owned());
        }
        let mut s = Self { values };
        s.apply_preset("balanced-rtx");
        s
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

    pub fn load(path: &Path) -> Self {
        let mut out = Self::default();
        let Ok(text) = std::fs::read_to_string(path) else {
            return out;
        };
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                let key = k.trim();
                if key.starts_with("VICTORY_") {
                    out.values.insert(key.to_owned(), v.trim().to_owned());
                }
            }
        }
        out
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut out = String::from(
            "# Saved by Tequesta Launcher / F1 menu; applied over the play settings at every start (an empty value: unset).\r\n",
        );
        for (k, v) in &self.values {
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
        self.values.insert(var.to_owned(), value.to_owned());
        if var == PRESET_VAR {
            self.apply_preset(value);
        } else {
            self.match_series_s(var);
        }
    }

    pub fn apply_preset(&mut self, preset: &str) {
        self.values.insert(PRESET_VAR.to_owned(), preset.to_owned());
        let choices: &[(&str, &str)] = match preset {
            "max-fps" => &[
                (DLSS_VAR, "performance"),
                (FRAMEGEN_VAR, "0"),
                (FG_TYPE_VAR, "auto"),
                (CONSOLE_VAR, "series-s"),
                (S_RES_VAR, "540"),
                (FPS_VAR, "1000"),
                (DLSS_PRESET_VAR, ""),
            ],
            "quality" => &[
                (DLSS_VAR, "quality"),
                (FRAMEGEN_VAR, "0"),
                (FG_TYPE_VAR, "auto"),
                (CONSOLE_VAR, "series-x"),
                (X_RES_VAR, "4k"),
                (FPS_VAR, "60"),
                (DLSS_PRESET_VAR, "m"),
            ],
            // The config measured as the fastest in the played scene
            // (ultraperformance upscaling, 1080p rendered to 1440, frame
            // generation off): the default, and BALANCED RTX.
            _ => &[
                (DLSS_VAR, "ultraperformance"),
                (FRAMEGEN_VAR, "0"),
                (FG_TYPE_VAR, "auto"),
                (CONSOLE_VAR, "series-x"),
                (X_RES_VAR, "1080to1440"),
                (S_RES_VAR, "1080"),
                (FPS_VAR, "120"),
                (DLSS_PRESET_VAR, "k"),
            ],
        };
        for &(var, val) in choices {
            self.values.insert(var.to_owned(), val.to_owned());
        }
        self.match_series_s(CONSOLE_VAR);
    }

    fn match_series_s(&mut self, changed: &str) {
        if self.get(CONSOLE_VAR) != "series-s" {
            return;
        }
        let dlss = self.get(DLSS_VAR).to_owned();
        let s_res = self.get(S_RES_VAR).to_owned();
        let off = matches!(dlss.as_str(), "" | "off");
        if changed == DLSS_VAR {
            let size = S_MODES
                .iter()
                .find(|(_, m)| *m == dlss)
                .map_or("720", |(s, _)| *s);
            self.values.insert(S_RES_VAR.to_owned(), size.to_owned());
        } else if changed == S_RES_VAR
            && !(off && s_res == "720")
            && let Some((_, mode)) = S_MODES.iter().find(|(s, _)| *s == s_res)
        {
            self.values.insert(DLSS_VAR.to_owned(), (*mode).to_owned());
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
}

