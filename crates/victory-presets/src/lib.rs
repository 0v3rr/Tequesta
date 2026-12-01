//! The PC performance presets, in one place for the launcher
//! (`tequesta-launcher`) and the F1 settings menu (`victory-gpu::host::menu`).
//!
//! A preset is the list of settings it writes: the launcher's own choices (DLSS
//! mode and model, frame generation, resolution, frame rate) and the layer's
//! memory, texture and pipeline switches. Both programs apply the same list, so
//! a preset picked in one shows the same values in the other.
//!
//! `Custom` is not a list: it is the value `VICTORY_MENU_PRESET` takes as soon as
//! one of the settings a preset writes no longer matches it.

/// The setting naming the preset.
pub const PRESET_VAR: &str = "VICTORY_MENU_PRESET";
/// The preset shown when a linked setting differs from the one selected.
pub const CUSTOM: &str = "custom";

/// The preset buttons, in the order both interfaces show them.
pub const CHOICES: &[(&str, &str)] = &[
    ("low", "LOW"),
    ("medium", "MEDIUM"),
    ("high", "HIGH"),
    ("ultra", "ULTRA"),
    ("custom", "CUSTOM"),
];

/// What the F1 menu says under the preset row (three lines of 60 columns).
pub const ABOUT: [&str; 3] = [
    "LOW, MEDIUM, HIGH AND ULTRA SET LINKED OPTIONS FOR THE PC",
    "CUSTOM APPEARS WHEN A SETTING IS CHANGED. PRESETS SAVE WITH",
    "THE OTHER SETTINGS. AUTO-DETECT IN THE LAUNCHER PICKS ONE",
];

/// Settings written by the old console profiles: read from an old
/// `victory-settings.txt` without an error, but neither shown nor saved again.
pub const LEGACY_VARS: &[&str] = &["VICTORY_MENU_CONSOLE", "VICTORY_MENU_S_RES"];

/// A preset: what it is called, what it is for, and the settings it writes.
pub struct Preset {
    pub id: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub values: &'static [(&'static str, &'static str)],
}

const LOW_VALUES: &[(&str, &str)] = &[
    ("VICTORY_MENU_RES", "1080to1440"),
    ("VICTORY_MENU_DLSS", "balanced"),
    ("VICTORY_DLSS_PRESET", "k"),
    ("VICTORY_MENU_FRAMEGEN", "0"),
    ("VICTORY_MENU_FG_TYPE", "auto"),
    ("VICTORY_MENU_FPS", "60"),
    ("VICTORY_TEXTURE_BUDGET_MB", "1024"),
    ("VICTORY_VRAM_BUDGET_MB", "4096"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "78"),
    ("VICTORY_TEXTURE_STAGE_MB", "64"),
    ("VICTORY_TEXTURE_FIRST_UPLOAD_MB", "32"),
    ("VICTORY_UPLOAD_POOL_MB", "256"),
    ("VICTORY_PIPELINE_WORKERS", "4"),
    ("VICTORY_PIPELINE_SLOW", "1"),
    ("VICTORY_LEVELS_ON_DEMAND", "1"),
    ("VICTORY_UPLOAD_AHEAD", "0"),
    ("VICTORY_TEXTURE_STAGE_MS", "16"),
    ("VICTORY_TEXTURE_CATCHUP", "0"),
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_PRELUDE_UPLOADS", "0"),
    ("VICTORY_SLOT_EVICT", "1"),
    ("VICTORY_SLOT_EVICT_PERCENT", "75"),
    ("VICTORY_ALLOCATOR_TRIM", "1"),
    ("VICTORY_BUDGET_PACK", "1"),
    ("VICTORY_AMBIENT", "0.5"),
    ("VICTORY_AMBIENT_SPECULAR", ""),
    ("VICTORY_AMBIENT_AIR", "1"),
];

const MEDIUM_VALUES: &[(&str, &str)] = &[
    ("VICTORY_MENU_RES", "1080to1440"),
    ("VICTORY_MENU_DLSS", "quality"),
    ("VICTORY_DLSS_PRESET", "k"),
    ("VICTORY_MENU_FRAMEGEN", "0"),
    ("VICTORY_MENU_FG_TYPE", "auto"),
    ("VICTORY_MENU_FPS", "120"),
    ("VICTORY_TEXTURE_BUDGET_MB", "2048"),
    ("VICTORY_VRAM_BUDGET_MB", "6144"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "80"),
    ("VICTORY_TEXTURE_STAGE_MB", "128"),
    ("VICTORY_TEXTURE_FIRST_UPLOAD_MB", "64"),
    ("VICTORY_UPLOAD_POOL_MB", "512"),
    ("VICTORY_PIPELINE_WORKERS", "8"),
    ("VICTORY_PIPELINE_SLOW", "1"),
    ("VICTORY_LEVELS_ON_DEMAND", "1"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "24"),
    ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SLOT_EVICT", "1"),
    ("VICTORY_SLOT_EVICT_PERCENT", "80"),
    ("VICTORY_ALLOCATOR_TRIM", "1"),
    ("VICTORY_BUDGET_PACK", "1"),
    ("VICTORY_AMBIENT", "0.8"),
    ("VICTORY_AMBIENT_SPECULAR", "1"),
    ("VICTORY_AMBIENT_AIR", "1.5"),
];

const HIGH_VALUES: &[(&str, &str)] = &[
    ("VICTORY_MENU_RES", "1440"),
    ("VICTORY_MENU_DLSS", "quality"),
    ("VICTORY_DLSS_PRESET", "k"),
    ("VICTORY_MENU_FRAMEGEN", "2"),
    ("VICTORY_MENU_FG_TYPE", "auto"),
    ("VICTORY_MENU_FPS", "120"),
    ("VICTORY_TEXTURE_BUDGET_MB", "3072"),
    ("VICTORY_VRAM_BUDGET_MB", "9216"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "84"),
    ("VICTORY_TEXTURE_STAGE_MB", "256"),
    ("VICTORY_TEXTURE_FIRST_UPLOAD_MB", "128"),
    ("VICTORY_UPLOAD_POOL_MB", "1024"),
    ("VICTORY_PIPELINE_WORKERS", "12"),
    ("VICTORY_PIPELINE_SLOW", "0"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "32"),
    ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SLOT_EVICT", "1"),
    ("VICTORY_SLOT_EVICT_PERCENT", "85"),
    ("VICTORY_ALLOCATOR_TRIM", "1"),
    ("VICTORY_BUDGET_PACK", "1"),
    ("VICTORY_AMBIENT", "1"),
    ("VICTORY_AMBIENT_SPECULAR", "1"),
    ("VICTORY_AMBIENT_AIR", "1.5"),
];

const ULTRA_VALUES: &[(&str, &str)] = &[
    ("VICTORY_MENU_RES", "1440"),
    ("VICTORY_MENU_DLSS", "dlaa"),
    ("VICTORY_DLSS_PRESET", "m"),
    ("VICTORY_MENU_FRAMEGEN", "3"),
    ("VICTORY_MENU_FG_TYPE", "auto"),
    ("VICTORY_MENU_FPS", "1000"),
    ("VICTORY_TEXTURE_BUDGET_MB", "4096"),
    ("VICTORY_VRAM_BUDGET_MB", "14336"),
    ("VICTORY_TEXTURE_ROOM_PERCENT", "86"),
    ("VICTORY_TEXTURE_STAGE_MB", "512"),
    ("VICTORY_TEXTURE_FIRST_UPLOAD_MB", "256"),
    ("VICTORY_UPLOAD_POOL_MB", "2048"),
    ("VICTORY_PIPELINE_WORKERS", "16"),
    ("VICTORY_PIPELINE_SLOW", "0"),
    ("VICTORY_LEVELS_ON_DEMAND", "0"),
    ("VICTORY_UPLOAD_AHEAD", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "48"),
    ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_POOL", "1"),
    ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SLOT_EVICT", "1"),
    ("VICTORY_SLOT_EVICT_PERCENT", "90"),
    ("VICTORY_ALLOCATOR_TRIM", "1"),
    ("VICTORY_BUDGET_PACK", "1"),
    ("VICTORY_AMBIENT", "1"),
    ("VICTORY_AMBIENT_SPECULAR", "1"),
    ("VICTORY_AMBIENT_AIR", "2"),
];

/// The four PC profiles.
pub const PRESETS: &[Preset] = &[
    Preset {
        id: "low",
        label: "LOW",
        note: "Under 16 GB RAM or 6 GB VRAM: 720p-class internal rendering, trimmed memory and streaming on demand.",
        values: LOW_VALUES,
    },
    Preset {
        id: "medium",
        label: "MEDIUM",
        note: "Mid-range laptops and 8 GB cards: 1080p rendering with a controlled texture budget.",
        values: MEDIUM_VALUES,
    },
    Preset {
        id: "high",
        label: "HIGH",
        note: "24 GB RAM and 10 GB VRAM or more: native 1440p with generous uploads and staging.",
        values: HIGH_VALUES,
    },
    Preset {
        id: "ultra",
        label: "ULTRA",
        note: "32 GB RAM and 15 GB VRAM or more: maximum light, reflections and upload budgets.",
        values: ULTRA_VALUES,
    },
];

/// The preset `id`, if it is one of the four profiles (not `custom`).
pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

/// The label shown on a preset button.
pub fn label(id: &str) -> &str {
    CHOICES.iter().find(|(value, _)| *value == id).map_or("CUSTOM", |(_, label)| label)
}

/// The old console-profile preset names, mapped to their PC profile.
pub fn legacy(id: &str) -> Option<&'static str> {
    match id {
        "max-fps" => Some("low"),
        "balanced-rtx" => Some("medium"),
        "quality" => Some("high"),
        _ => None,
    }
}

/// Whether `var` is a setting one of the presets writes.
pub fn managed(var: &str) -> bool {
    var == PRESET_VAR || PRESETS.iter().any(|p| p.values.iter().any(|(k, _)| *k == var))
}

/// Whether `var` belonged to the old console profiles and must not be saved again.
pub fn is_legacy(var: &str) -> bool {
    LEGACY_VARS.contains(&var)
}

/// The workers of a preset for `cores` hardware threads: modest on Low,
/// moderate on Medium, high on High, and as many as the CPU can feed on Ultra.
pub fn workers_for(id: &str, cores: Option<usize>) -> Option<usize> {
    let cores = cores?;
    match id {
        "low" => Some((cores / 3).clamp(2, 4)),
        "medium" => Some((cores / 2).clamp(4, 8)),
        "high" => Some((cores * 2 / 3).clamp(6, 12)),
        "ultra" => Some((cores - cores / 4).clamp(8, 16)),
        _ => None,
    }
}

/// The value a preset gives `var`, with `VICTORY_PIPELINE_WORKERS` adapted to
/// the CPU when `cores` is known.
pub fn expected(id: &str, var: &str, cores: Option<usize>) -> Option<String> {
    if var == PRESET_VAR {
        return Some(id.to_owned());
    }
    if var == "VICTORY_PIPELINE_WORKERS"
        && let Some(workers) = workers_for(id, cores)
    {
        return Some(workers.to_string());
    }
    preset(id)?
        .values
        .iter()
        .find(|(k, _)| *k == var)
        .map(|(_, v)| (*v).to_owned())
}

/// Every setting a preset writes, the preset's own name first. `cores` adapts
/// `VICTORY_PIPELINE_WORKERS`; `None` keeps the table's base value. `custom`
/// writes nothing.
pub fn apply(id: &str, cores: Option<usize>) -> Vec<(&'static str, String)> {
    let Some(p) = preset(id) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(p.values.len() + 1);
    out.push((PRESET_VAR, id.to_owned()));
    for &(var, value) in p.values {
        let value = if var == "VICTORY_PIPELINE_WORKERS" {
            workers_for(id, cores).map_or_else(|| value.to_owned(), |n| n.to_string())
        } else {
            value.to_owned()
        };
        out.push((var, value));
    }
    out
}

/// Whether the settings read by `get` still match `id` exactly.
pub fn matches(id: &str, get: impl Fn(&str) -> Option<String>, cores: Option<usize>) -> bool {
    let Some(p) = preset(id) else {
        return false;
    };
    p.values.iter().all(|(var, _)| {
        expected(id, var, cores).is_some_and(|want| get(var).as_deref() == Some(want.as_str()))
    })
}

const MIB: u64 = 1 << 20;
const GIB: u64 = 1 << 30;

/// The preset recommended for the detected hardware.
///
/// 16 GB and 24 GB machines report slightly less than their nominal size, and a
/// 6 GB card reports a little under 6 GiB, so the RAM steps are taken at 15, 23
/// and 31 GiB and the VRAM steps at 5.5, 10 and 15 GB.
pub fn recommend(ram_bytes: u64, vram_bytes: Option<u64>, _cores: usize) -> &'static str {
    if ram_bytes == 0 {
        // RAM could not be read: do not fall to the most conservative profile.
        return "medium";
    }
    let vram = vram_bytes.unwrap_or(u64::MAX);
    if ram_bytes < 15 * GIB || vram < 5_500 * MIB {
        "low"
    } else if ram_bytes < 23 * GIB || vram < 10_000 * MIB {
        "medium"
    } else if ram_bytes < 31 * GIB || vram < 15_000 * MIB {
        "high"
    } else {
        "ultra"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_four_profiles_and_custom_are_offered_once() {
        let ids: Vec<&str> = PRESETS.iter().map(|p| p.id).collect();
        assert_eq!(ids, ["low", "medium", "high", "ultra"]);
        assert_eq!(CHOICES.len(), 5);
        assert_eq!(CHOICES[4].0, CUSTOM);
        for (value, _) in CHOICES {
            assert!(preset(value).is_some() || *value == CUSTOM);
        }
    }

    #[test]
    fn every_preset_writes_the_same_settings() {
        let first: Vec<&str> = PRESETS[0].values.iter().map(|(k, _)| *k).collect();
        for p in PRESETS {
            let keys: Vec<&str> = p.values.iter().map(|(k, _)| *k).collect();
            assert_eq!(keys, first, "{}", p.id);
            assert_eq!(expected(p.id, PRESET_VAR, None).as_deref(), Some(p.id));
        }
    }

    #[test]
    fn low_saves_memory_and_ultra_spends_it() {
        assert_eq!(expected("low", "VICTORY_ALLOCATOR_TRIM", None).as_deref(), Some("1"));
        assert_eq!(expected("low", "VICTORY_BUDGET_PACK", None).as_deref(), Some("1"));
        assert_eq!(expected("low", "VICTORY_SLOT_EVICT", None).as_deref(), Some("1"));
        assert_eq!(expected("low", "VICTORY_LEVELS_ON_DEMAND", None).as_deref(), Some("1"));
        assert_eq!(expected("ultra", "VICTORY_AMBIENT_SPECULAR", None).as_deref(), Some("1"));
        assert_eq!(expected("ultra", "VICTORY_MENU_DLSS", None).as_deref(), Some("dlaa"));
        assert_eq!(expected("ultra", "VICTORY_TEXTURE_STAGE_MB", None).as_deref(), Some("512"));
    }

    #[test]
    fn workers_follow_the_cpu_and_stay_within_each_profile() {
        assert_eq!(workers_for("low", Some(32)), Some(4));
        assert_eq!(workers_for("medium", Some(32)), Some(8));
        assert_eq!(workers_for("high", Some(32)), Some(12));
        assert_eq!(workers_for("ultra", Some(32)), Some(16));
        assert_eq!(workers_for("low", Some(4)), Some(2));
        assert_eq!(workers_for("ultra", None), None);
        assert_eq!(expected("medium", "VICTORY_PIPELINE_WORKERS", Some(12)).as_deref(), Some("6"));
    }

    #[test]
    fn the_recommendation_follows_the_thresholds() {
        let gb = 1024 * MIB;
        assert_eq!(recommend(8 * gb, Some(4 * gb), 8), "low");
        assert_eq!(recommend(16 * gb, Some(8 * gb), 12), "medium");
        assert_eq!(recommend(24 * gb, Some(10 * gb), 16), "high");
        assert_eq!(recommend(32 * gb, Some(16 * gb), 24), "ultra");
        // One side below its step holds the profile down.
        assert_eq!(recommend(32 * gb, Some(6 * gb), 24), "medium");
        assert_eq!(recommend(16 * gb, Some(16 * gb), 24), "medium");
    }

    #[test]
    fn legacy_names_map_to_pc_profiles_and_keys_are_known() {
        assert_eq!(legacy("max-fps"), Some("low"));
        assert_eq!(legacy("balanced-rtx"), Some("medium"));
        assert_eq!(legacy("quality"), Some("high"));
        assert_eq!(legacy("low"), None);
        assert!(is_legacy("VICTORY_MENU_CONSOLE"));
        assert!(is_legacy("VICTORY_MENU_S_RES"));
        assert!(!is_legacy("VICTORY_MENU_RES"));
        assert!(managed("VICTORY_TEXTURE_BUDGET_MB"));
        assert!(!managed("VICTORY_MOUSE_SENS"));
    }

    #[test]
    fn matching_notices_a_changed_linked_setting() {
        let mut values: std::collections::BTreeMap<String, String> = apply("medium", Some(8))
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v))
            .collect();
        assert!(matches("medium", |var| values.get(var).cloned(), Some(8)));
        values.insert("VICTORY_MENU_DLSS".to_owned(), "dlaa".to_owned());
        assert!(!matches("medium", |var| values.get(var).cloned(), Some(8)));
    }
}
