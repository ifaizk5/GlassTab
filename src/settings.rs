use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    ops::RangeInclusive,
    path::{Path, PathBuf},
};

use global_hotkey::hotkey::HotKey;

use serde::{Deserialize, Serialize};

use crate::{
    actions::{default_bindings, Action},
    presets::{self, Preset},
};

pub const MIN_OPACITY: f64 = 0.2;
pub const INTERACT_IDLE_SECONDS: RangeInclusive<u64> = 3..=120;

/// Overlay position and size in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub preset: String,
    pub custom_presets: Vec<Preset>,
    pub opacity: f64,
    pub volume: f64,
    pub layout: Option<Layout>,
    pub interact_idle_seconds: u64,
    pub keep_audio_when_hidden: bool,
    pub start_with_windows: bool,
    pub check_for_updates: bool,
    pub hotkeys: BTreeMap<Action, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preset: "shorts".into(),
            custom_presets: Vec::new(),
            opacity: 0.85,
            volume: 0.5,
            layout: None,
            interact_idle_seconds: 10,
            keep_audio_when_hidden: false,
            start_with_windows: false,
            check_for_updates: true,
            hotkeys: default_bindings()
                .into_iter()
                .map(|(action, keys)| (action, keys.to_string()))
                .collect(),
        }
    }
}

impl Settings {
    pub fn presets(&self) -> Vec<Preset> {
        let mut all = presets::built_in();
        all.extend(self.custom_presets.iter().cloned());
        all
    }

    /// The selected preset, or the first one if the saved id no longer exists.
    pub fn current_preset(&self) -> Preset {
        let all = self.presets();
        let index = all.iter().position(|p| p.id == self.preset).unwrap_or(0);
        all[index].clone()
    }

    fn clamp_values(&mut self) {
        self.opacity = self.opacity.clamp(MIN_OPACITY, 1.0);
        self.volume = self.volume.clamp(0.0, 1.0);
    }

    pub fn editable(&self) -> Editable {
        Editable {
            opacity: self.opacity,
            volume: self.volume,
            interact_idle_seconds: self.interact_idle_seconds,
            keep_audio_when_hidden: self.keep_audio_when_hidden,
            start_with_windows: self.start_with_windows,
            check_for_updates: self.check_for_updates,
            hotkeys: self.hotkeys.clone(),
            custom_presets: self.custom_presets.clone(),
        }
    }

    /// Applies an edit from the settings window. If any field is invalid nothing
    /// changes and every problem is returned, so the user can fix them all at once.
    pub fn apply(&mut self, edit: Editable) -> Result<(), Vec<String>> {
        let problems = edit.problems();
        if !problems.is_empty() {
            return Err(problems);
        }
        self.opacity = edit.opacity;
        self.volume = edit.volume;
        self.interact_idle_seconds = edit.interact_idle_seconds;
        self.keep_audio_when_hidden = edit.keep_audio_when_hidden;
        self.start_with_windows = edit.start_with_windows;
        self.check_for_updates = edit.check_for_updates;
        self.hotkeys = edit.hotkeys;
        self.custom_presets = with_unique_ids(edit.custom_presets);
        Ok(())
    }
}

/// The part of the settings the settings window can change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Editable {
    pub opacity: f64,
    pub volume: f64,
    pub interact_idle_seconds: u64,
    pub keep_audio_when_hidden: bool,
    pub start_with_windows: bool,
    pub check_for_updates: bool,
    pub hotkeys: BTreeMap<Action, String>,
    pub custom_presets: Vec<Preset>,
}

impl Editable {
    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !(MIN_OPACITY..=1.0).contains(&self.opacity) {
            problems.push(format!("Opacity must be between {}% and 100%.", MIN_OPACITY * 100.0));
        }
        if !(0.0..=1.0).contains(&self.volume) {
            problems.push("Volume must be between 0% and 100%.".into());
        }
        if !INTERACT_IDLE_SECONDS.contains(&self.interact_idle_seconds) {
            problems.push(format!(
                "Interact mode must time out after {} to {} seconds.",
                INTERACT_IDLE_SECONDS.start(),
                INTERACT_IDLE_SECONDS.end()
            ));
        }
        problems.extend(hotkey_problems(&self.hotkeys));
        for preset in &self.custom_presets {
            let name = preset.name.trim();
            if name.is_empty() {
                problems.push("Every custom site needs a name.".into());
            }
            if !(preset.url.starts_with("https://") || preset.url.starts_with("http://")) {
                let site = if name.is_empty() { "A custom site" } else { name };
                problems.push(format!("{site}: the address must start with https:// or http://."));
            }
        }
        problems
    }
}

fn hotkey_problems(hotkeys: &BTreeMap<Action, String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut used_by: HashMap<u32, Action> = HashMap::new();
    for (&action, keys) in hotkeys {
        let hotkey: HotKey = match keys.parse() {
            Ok(hotkey) => hotkey,
            Err(_) => {
                problems.push(format!("{}: \"{keys}\" is not a key combination.", action.label()));
                continue;
            }
        };
        // A bare key would be swallowed system-wide, including inside the game.
        if hotkey.mods.is_empty() {
            problems.push(format!("{}: add Ctrl, Alt, Shift or Win to {keys}.", action.label()));
        }
        if let Some(other) = used_by.insert(hotkey.id(), action) {
            problems.push(format!("{} and {} both use {keys}.", other.label(), action.label()));
        }
    }
    problems
}

/// New custom sites arrive without an id; existing ones keep theirs so a site the
/// overlay is showing stays selected after an edit.
fn with_unique_ids(presets: Vec<Preset>) -> Vec<Preset> {
    let mut taken: Vec<String> = presets::built_in().into_iter().map(|p| p.id).collect();
    presets
        .into_iter()
        .map(|mut preset| {
            preset.name = preset.name.trim().to_string();
            if preset.id.is_empty() || taken.contains(&preset.id) {
                preset.id = (1..).map(|n| format!("custom-{n}")).find(|id| !taken.contains(id)).expect("ids are unbounded");
            }
            taken.push(preset.id.clone());
            preset
        })
        .collect()
}

pub struct SettingsFile {
    path: PathBuf,
}

impl SettingsFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn sibling(&self, name: &str) -> PathBuf {
        self.path.with_file_name(name)
    }

    /// Loads settings. The second value is a warning for the user when the
    /// file was unreadable and a backup or the defaults were used instead.
    pub fn load(&self) -> (Settings, Option<String>) {
        let main_error = match read_settings(&self.path) {
            Ok(Some(settings)) => return (settings, None),
            Ok(None) => return (Settings::default(), None),
            Err(error) => error,
        };

        if let Ok(Some(settings)) = read_settings(&self.sibling("settings.bak.json")) {
            let warning = format!("settings.json could not be read ({main_error}). Restored the backup.");
            return (settings, Some(warning));
        }

        let corrupt_copy = self.sibling("settings.corrupt.json");
        let kept = match fs::rename(&self.path, &corrupt_copy) {
            Ok(()) => format!("It was kept as {}.", corrupt_copy.display()),
            Err(rename_error) => format!("It could not be moved aside either ({rename_error})."),
        };
        let warning = format!("settings.json could not be read ({main_error}) and no backup exists. Using defaults. {kept}");
        (Settings::default(), Some(warning))
    }

    /// Writes atomically: the new file replaces the old one only once it is
    /// fully written, and the previous version is kept as a backup.
    pub fn save(&self, settings: &Settings) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let temporary = self.sibling("settings.json.tmp");
        let json = serde_json::to_string_pretty(settings).map_err(io::Error::other)?;
        fs::write(&temporary, json)?;
        if self.path.exists() {
            fs::copy(&self.path, self.sibling("settings.bak.json"))?;
        }
        fs::rename(&temporary, &self.path)
    }
}

/// `Ok(None)` means the file does not exist yet.
fn read_settings(path: &Path) -> io::Result<Option<Settings>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    // Notepad's "UTF-8 with BOM" prefixes a byte-order mark that JSON parsers reject.
    let json = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut settings: Settings = serde_json::from_str(json).map_err(io::Error::other)?;
    settings.clamp_values();
    Ok(Some(settings))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_settings_file(test_name: &str) -> SettingsFile {
        let dir = std::env::temp_dir().join(format!("glasstab-test-{test_name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        SettingsFile::new(dir.join("settings.json"))
    }

    #[test]
    fn file_saved_with_a_byte_order_mark_loads() {
        let file = temp_settings_file("bom");
        fs::write(file.path(), "\u{feff}{ \"preset\": \"twitch\" }").unwrap();
        let (settings, warning) = file.load();
        assert_eq!((settings.preset.as_str(), warning), ("twitch", None));
    }

    #[test]
    fn missing_file_gives_defaults_without_warning() {
        let file = temp_settings_file("missing");
        assert_eq!(file.load(), (Settings::default(), None));
    }

    #[test]
    fn saved_settings_load_back_unchanged() {
        let file = temp_settings_file("roundtrip");
        let settings = Settings { preset: "twitch".into(), opacity: 0.6, ..Settings::default() };
        file.save(&settings).unwrap();
        assert_eq!(file.load(), (settings, None));
    }

    #[test]
    fn missing_fields_use_defaults_and_values_are_clamped() {
        let file = temp_settings_file("partial");
        fs::write(file.path(), r#"{ "preset": "kick", "opacity": 5 }"#).unwrap();
        let (settings, warning) = file.load();
        assert_eq!(warning, None);
        assert_eq!(settings.preset, "kick");
        assert_eq!(settings.opacity, 1.0);
        assert_eq!(settings.hotkeys, Settings::default().hotkeys);
    }

    #[test]
    fn corrupt_file_falls_back_to_backup() {
        let file = temp_settings_file("backup");
        let first = Settings { preset: "reels".into(), ..Settings::default() };
        file.save(&first).unwrap();
        file.save(&Settings::default()).unwrap();
        fs::write(file.path(), "{ not json").unwrap();

        let (settings, warning) = file.load();
        assert_eq!(settings, first);
        assert!(warning.unwrap().contains("Restored the backup"));
    }

    #[test]
    fn corrupt_file_without_backup_is_moved_aside() {
        let file = temp_settings_file("corrupt");
        fs::write(file.path(), "{ not json").unwrap();

        let (settings, warning) = file.load();
        assert_eq!(settings, Settings::default());
        assert!(warning.unwrap().contains("Using defaults"));
        assert!(file.sibling("settings.corrupt.json").exists());
    }

    fn custom_site(id: &str, name: &str, url: &str) -> Preset {
        Preset { id: id.into(), name: name.into(), url: url.into(), portrait: false, navigation: crate::presets::Navigation::None, mobile: false }
    }

    #[test]
    fn valid_edit_is_applied_and_new_sites_get_ids() {
        let mut settings = Settings::default();
        let mut edit = settings.editable();
        edit.opacity = 0.5;
        edit.check_for_updates = false;
        edit.custom_presets = vec![custom_site("", " Wiki ", "https://example.com")];
        settings.apply(edit).unwrap();
        assert_eq!(settings.opacity, 0.5);
        assert!(!settings.check_for_updates);
        assert_eq!((settings.custom_presets[0].id.as_str(), settings.custom_presets[0].name.as_str()), ("custom-1", "Wiki"));
    }

    #[test]
    fn invalid_edit_changes_nothing_and_lists_every_problem() {
        let mut settings = Settings::default();
        let mut edit = settings.editable();
        edit.opacity = 0.05;
        edit.hotkeys.insert(Action::Next, "X".into());
        edit.hotkeys.insert(Action::Previous, "Alt+X".into());
        edit.custom_presets = vec![custom_site("", "", "example.com")];
        let problems = settings.apply(edit).unwrap_err();
        assert_eq!(settings, Settings::default());
        for expected in ["Opacity", "add Ctrl, Alt, Shift or Win to X", "both use Alt+X", "needs a name", "must start with https://"] {
            assert!(problems.iter().any(|p| p.contains(expected)), "missing: {expected} in {problems:?}");
        }
    }

    #[test]
    fn duplicate_or_built_in_ids_are_replaced() {
        let sites = with_unique_ids(vec![custom_site("shorts", "A", "https://a.com"), custom_site("custom-1", "B", "https://b.com"), custom_site("custom-1", "C", "https://c.com")]);
        let ids: Vec<&str> = sites.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["custom-1", "custom-2", "custom-3"]);
    }

    #[test]
    fn unknown_preset_id_falls_back_to_first_preset() {
        let settings = Settings { preset: "gone".into(), ..Settings::default() };
        assert_eq!(settings.current_preset().id, "shorts");
    }
}
