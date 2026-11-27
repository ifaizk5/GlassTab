use std::collections::BTreeMap;

use tray_icon::{
    menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu},
    Icon, TrayIcon, TrayIconBuilder,
};

use crate::{actions::Action, logfile, presets::Preset, updater, win32};

/// The app icon embedded by build.rs (glasstab.rc).
const APP_ICON_RESOURCE: u16 = 1;

/// What a tray menu click asks the app to do.
pub enum TrayCommand {
    ToggleVisible,
    ToggleInteract,
    SelectPreset(String),
    ClearSiteData,
    ToggleStartWithWindows,
    OpenSettings,
    InstallUpdate,
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    toggle_visible: MenuItem,
    toggle_interact: MenuItem,
    preset_menu: Submenu,
    presets: Vec<(CheckMenuItem, String)>,
    clear_site_data: MenuItem,
    start_with_windows: CheckMenuItem,
    settings: MenuItem,
    update: MenuItem,
    quit: MenuItem,
}

impl Tray {
    pub fn new(
        presets: &[Preset],
        selected_preset: &str,
        start_with_windows: bool,
        hotkeys: &BTreeMap<Action, String>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let toggle_visible = MenuItem::new(with_keys(Action::ToggleVisible, hotkeys), true, None);
        let toggle_interact = MenuItem::new(with_keys(Action::ToggleInteract, hotkeys), true, None);
        let preset_menu = Submenu::new("Preset", true);
        let clear_site_data = MenuItem::new("Clear site data and sign-ins", true, None);
        let start_with_windows = CheckMenuItem::new("Start with Windows", true, start_with_windows, None);
        let settings = MenuItem::new("Settings…", true, None);
        // Stays disabled until a newer release is found; then it installs it.
        let update = MenuItem::new(format!("GlassTab {}", updater::CURRENT_VERSION), false, None);
        let quit = MenuItem::new("Quit", true, None);

        let menu = Menu::new();
        menu.append_items(&[
            &toggle_visible,
            &toggle_interact,
            &preset_menu,
            &PredefinedMenuItem::separator(),
            &clear_site_data,
            &start_with_windows,
            &settings,
            &PredefinedMenuItem::separator(),
            &update,
            &quit,
        ])?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("GlassTab")
            .with_icon(tray_icon()?)
            .build()?;

        let mut tray = Self {
            icon,
            toggle_visible,
            toggle_interact,
            preset_menu,
            presets: Vec::new(),
            clear_site_data,
            start_with_windows,
            settings,
            update,
            quit,
        };
        tray.set_presets(presets, selected_preset)?;
        Ok(tray)
    }

    pub fn command_for(&self, id: &MenuId) -> Option<TrayCommand> {
        let command = if id == self.toggle_visible.id() {
            TrayCommand::ToggleVisible
        } else if id == self.toggle_interact.id() {
            TrayCommand::ToggleInteract
        } else if id == self.clear_site_data.id() {
            TrayCommand::ClearSiteData
        } else if id == self.start_with_windows.id() {
            TrayCommand::ToggleStartWithWindows
        } else if id == self.settings.id() {
            TrayCommand::OpenSettings
        } else if id == self.update.id() {
            TrayCommand::InstallUpdate
        } else if id == self.quit.id() {
            TrayCommand::Quit
        } else {
            let (_, preset_id) = self.presets.iter().find(|(item, _)| item.id() == id)?;
            TrayCommand::SelectPreset(preset_id.clone())
        };
        Some(command)
    }

    /// Rebuilds the preset submenu, e.g. after custom sites change in settings.
    pub fn set_presets(&mut self, presets: &[Preset], selected_preset: &str) -> Result<(), tray_icon::menu::Error> {
        for (item, _) in self.presets.drain(..) {
            self.preset_menu.remove(&item)?;
        }
        for preset in presets {
            let item = CheckMenuItem::new(&preset.name, true, preset.id == selected_preset, None);
            self.preset_menu.append(&item)?;
            self.presets.push((item, preset.id.clone()));
        }
        Ok(())
    }

    pub fn set_hotkey_labels(&self, hotkeys: &BTreeMap<Action, String>) {
        self.toggle_visible.set_text(with_keys(Action::ToggleVisible, hotkeys));
        self.toggle_interact.set_text(with_keys(Action::ToggleInteract, hotkeys));
    }

    /// Check marks toggle themselves on click, so they are always reset to the real state.
    pub fn show_selected_preset(&self, preset_id: &str) {
        for (item, id) in &self.presets {
            item.set_checked(id == preset_id);
        }
    }

    pub fn show_start_with_windows(&self, enabled: bool) {
        self.start_with_windows.set_checked(enabled);
    }

    /// `clickable` is true when choosing the item should install the update.
    pub fn show_update_status(&self, text: &str, clickable: bool) {
        self.update.set_text(text);
        self.update.set_enabled(clickable);
    }

    /// Shows the latest problem in the tray tooltip; the full history is in the log file.
    pub fn show_problem(&self, message: &str) {
        let tooltip = format!("GlassTab - problem: {message}");
        if let Err(error) = self.icon.set_tooltip(Some(tooltip)) {
            logfile::write(&format!("Could not update the tray tooltip: {error}"));
        }
    }
}

fn with_keys(action: Action, hotkeys: &BTreeMap<Action, String>) -> String {
    match hotkeys.get(&action) {
        Some(keys) => format!("{}  ({keys})", action.label()),
        None => action.label().to_string(),
    }
}

/// Loads the icon at the system's small-icon size, so Windows uses the hand-tuned
/// 16/20/24 px image from the .ico instead of shrinking a large one.
fn tray_icon() -> Result<Icon, tray_icon::BadIcon> {
    let (width, height) = win32::small_icon_size();
    Icon::from_resource(APP_ICON_RESOURCE, Some((width, height)))
}
