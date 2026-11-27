use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    actions::{default_bindings, Action},
    presets::{self, Preset},
};

pub const MIN_OPACITY: f64 = 0.2;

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

    #[test]
    fn unknown_preset_id_falls_back_to_first_preset() {
        let settings = Settings { preset: "gone".into(), ..Settings::default() };
        assert_eq!(settings.current_preset().id, "shorts");
    }
}
