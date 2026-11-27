use std::collections::BTreeMap;

use tray_icon::{
    menu::{CheckMenuItem, Menu, MenuId, MenuItem, PredefinedMenuItem, Submenu},
    Icon, TrayIcon, TrayIconBuilder,
};

use crate::{actions::Action, logfile, presets::Preset};

const ICON_SIZE: u32 = 32;
const ICON_COLOR: [u8; 3] = [0x4a, 0x9e, 0xff];

/// What a tray menu click asks the app to do.
pub enum TrayCommand {
    ToggleVisible,
    ToggleInteract,
    SelectPreset(String),
    ClearSiteData,
    ToggleStartWithWindows,
    EditSettings,
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    toggle_visible: MenuItem,
    toggle_interact: MenuItem,
    clear_site_data: MenuItem,
    start_with_windows: CheckMenuItem,
    edit_settings: MenuItem,
    quit: MenuItem,
    presets: Vec<(CheckMenuItem, String)>,
}

impl Tray {
    pub fn new(
        presets: &[Preset],
        selected_preset: &str,
        start_with_windows: bool,
        hotkeys: &BTreeMap<Action, String>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let with_keys = |label: &str, action| match hotkeys.get(&action) {
            Some(keys) => format!("{label}  ({keys})"),
            None => label.to_string(),
        };
        let toggle_visible = MenuItem::new(with_keys("Show / hide", Action::ToggleVisible), true, None);
        let toggle_interact = MenuItem::new(with_keys("Interact mode", Action::ToggleInteract), true, None);
        let clear_site_data = MenuItem::new("Clear site data and sign-ins", true, None);
        let start_with_windows = CheckMenuItem::new("Start with Windows", true, start_with_windows, None);
        let edit_settings = MenuItem::new("Edit settings (restart to apply)", true, None);
        let quit = MenuItem::new("Quit", true, None);

        let preset_menu = Submenu::new("Preset", true);
        let presets: Vec<(CheckMenuItem, String)> = presets
            .iter()
            .map(|p| (CheckMenuItem::new(&p.name, true, p.id == selected_preset, None), p.id.clone()))
            .collect();
        for (item, _) in &presets {
            preset_menu.append(item)?;
        }

        let menu = Menu::new();
        menu.append_items(&[
            &toggle_visible,
            &toggle_interact,
            &preset_menu,
            &PredefinedMenuItem::separator(),
            &clear_site_data,
            &start_with_windows,
            &edit_settings,
            &PredefinedMenuItem::separator(),
            &quit,
        ])?;

        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .with_tooltip("GlassTab")
            .with_icon(circle_icon()?)
            .build()?;

        Ok(Self {
            icon,
            toggle_visible,
            toggle_interact,
            clear_site_data,
            start_with_windows,
            edit_settings,
            quit,
            presets,
        })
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
        } else if id == self.edit_settings.id() {
            TrayCommand::EditSettings
        } else if id == self.quit.id() {
            TrayCommand::Quit
        } else {
            let (_, preset_id) = self.presets.iter().find(|(item, _)| item.id() == id)?;
            TrayCommand::SelectPreset(preset_id.clone())
        };
        Some(command)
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

    /// Shows the latest problem in the tray tooltip; the full history is in the log file.
    pub fn show_problem(&self, message: &str) {
        let tooltip = format!("GlassTab - problem: {message}");
        if let Err(error) = self.icon.set_tooltip(Some(tooltip)) {
            logfile::write(&format!("Could not update the tray tooltip: {error}"));
        }
    }
}

fn circle_icon() -> Result<Icon, tray_icon::BadIcon> {
    let center = (ICON_SIZE as f64 - 1.0) / 2.0;
    let radius = ICON_SIZE as f64 / 2.0 - 1.0;
    let mut rgba = Vec::with_capacity((ICON_SIZE * ICON_SIZE * 4) as usize);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let distance = ((x as f64 - center).powi(2) + (y as f64 - center).powi(2)).sqrt();
            let alpha = if distance <= radius { 255 } else { 0 };
            rgba.extend_from_slice(&[ICON_COLOR[0], ICON_COLOR[1], ICON_COLOR[2], alpha]);
        }
    }
    Icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE)
}
