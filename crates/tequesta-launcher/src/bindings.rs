use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

pub const BINDING_LABELS: &[(&str, &str)] = &[
    ("Sensitivity", "Mouse Sensitivity (stick/px)"),
    ("MoveUp", "Move Forward"),
    ("MoveDown", "Move Backward"),
    ("MoveLeft", "Move Left"),
    ("MoveRight", "Move Right"),
    ("RT", "RT — Fire / Accelerate"),
    ("LT", "LT — Aim / Brake"),
    ("A", "A — Sprint / Confirm"),
    ("B", "B — Reload / Back"),
    ("X", "X — Jump / Climb"),
    ("Y", "Y — Enter / Exit Vehicle"),
    ("LB", "LB — Weapon Wheel"),
    ("RB", "RB — Cover"),
    ("LS", "LS — Stealth / Horn"),
    ("RS", "RS — Look Behind"),
    ("Menu", "Menu — Pause"),
    ("View", "View — Change Camera"),
    ("DpadUp", "D-Pad Up — Phone"),
    ("DpadDown", "D-Pad Down — Character Wheel"),
    ("DpadLeft", "D-Pad Left"),
    ("DpadRight", "D-Pad Right — Context / Lights"),
];

#[derive(Debug, Clone)]
pub struct KeyBindings {
    pub entries: Vec<(String, String)>,
}

impl KeyBindings {
    pub fn preset_gtav_azerty() -> Self {
        Self::from_pairs(&[
            ("Sensitivity", "0.135"),
            ("MoveUp", "Z"),
            ("MoveDown", "S"),
            ("MoveLeft", "Q"),
            ("MoveRight", "D"),
            ("RT", "Mouse1"),
            ("LT", "Mouse2"),
            ("A", "Shift, Enter"),
            ("B", "R, Backspace"),
            ("X", "Space"),
            ("Y", "F"),
            ("LB", "Tab"),
            ("RB", "A"),
            ("LS", "Ctrl, E"),
            ("RS", "C, Mouse3"),
            ("Menu", "Esc, P"),
            ("View", "V"),
            ("DpadUp", "Up"),
            ("DpadDown", "Down, Alt"),
            ("DpadLeft", "Left"),
            ("DpadRight", "Right, E"),
        ])
    }

    pub fn preset_gtav_qwerty() -> Self {
        Self::from_pairs(&[
            ("Sensitivity", "0.135"),
            ("MoveUp", "W"),
            ("MoveDown", "S"),
            ("MoveLeft", "A"),
            ("MoveRight", "D"),
            ("RT", "Mouse1"),
            ("LT", "Mouse2"),
            ("A", "Shift, Enter"),
            ("B", "R, Backspace"),
            ("X", "Space"),
            ("Y", "F"),
            ("LB", "Tab"),
            ("RB", "Q"),
            ("LS", "Ctrl, E"),
            ("RS", "C, Mouse3"),
            ("Menu", "Esc, P"),
            ("View", "V"),
            ("DpadUp", "Up"),
            ("DpadDown", "Down, Alt"),
            ("DpadLeft", "Left"),
            ("DpadRight", "Right, E"),
        ])
    }

    fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        Self {
            entries: pairs
                .iter()
                .map(|&(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
        }
    }

    pub fn file_path(exe_dir: &Path, repo_dir: Option<&Path>) -> PathBuf {
        if let Some(repo) = repo_dir {
            return repo.join("bindings.ini");
        }
        exe_dir.join("bindings.ini")
    }

    pub fn load(path: &Path) -> Self {
        let mut out = Self::preset_gtav_azerty();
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
                let val = v.trim();
                if let Some(slot) = out.entries.iter_mut().find(|(ek, _)| ek == key) {
                    slot.1 = val.to_owned();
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
            "# Edit while the game is closed, or save for your next launch.\r\n\
             # Multiple keys for one button are separated by commas. Mouse1 = left, Mouse2 = right.\r\n\
             # A-Z, 0-9, named keys, or Windows virtual key codes such as 0xA2.\r\n\
             # Sensitivity is stick deflection per cursor pixel over an 8 ms polling interval.\r\n",
        );
        for (k, v) in &self.entries {
            out.push_str(&format!("{k} = {v}\r\n"));
        }
        std::fs::write(path, out)
            .with_context(|| format!("failed to write {}", path.display()))?;
        Ok(())
    }

    pub fn label_for(key: &str) -> &str {
        BINDING_LABELS
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(key, |(_, l)| *l)
    }
}
