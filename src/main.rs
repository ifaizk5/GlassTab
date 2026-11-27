#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod logfile;
mod pages;
mod presets;
mod settings;
mod tray;
mod win32;

use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use global_hotkey::{hotkey::HotKey, GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::WindowBuilderExtWindows,
    window::{ResizeDirection, Window, WindowBuilder},
};
use tray_icon::{
    menu::{MenuEvent, MenuId},
    MouseButton, MouseButtonState, TrayIconEvent,
};
use windows::Win32::Foundation::HWND;
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder};

use actions::Action;
use presets::Preset;
use settings::{Layout, Settings, SettingsFile, MIN_OPACITY};
use tray::{Tray, TrayCommand};

const INJECTED_SCRIPT: &str = include_str!("inject.js");
/// Pressing show/hide twice within this window hides and mutes at once.
const PANIC_PRESS_WINDOW: Duration = Duration::from_millis(400);
const INTERACT_CHECK_INTERVAL: Duration = Duration::from_millis(250);
const VOLUME_STEP: f64 = 0.1;
const OPACITY_STEP: f64 = 0.05;
const MIN_SIZE: LogicalSize<f64> = LogicalSize::new(240.0, 160.0);
const SCREEN_MARGIN: f64 = 24.0;

#[derive(Debug)]
enum UserEvent {
    HotKey(GlobalHotKeyEvent),
    Menu(MenuId),
    TrayClicked,
    PageMessage(String),
    OpenInOverlay(String),
    /// A document finished loading (including GlassTab's own pages).
    PageLoaded,
    /// WebView2 confirmed a navigation succeeded; carries the URL.
    SiteLoaded(String),
    /// The site failed to load; carries a readable reason.
    LoadFailed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Hidden,
    /// Visible, click-through, never focused: the game keeps all input.
    Passive,
    /// Focused and clickable until the user leaves it or goes idle.
    Interact,
}

struct App {
    // Field order matters: the web view must be dropped before its window.
    webview: WebView,
    window: Window,
    hwnd: HWND,
    _web_context: WebContext,
    _hotkey_manager: GlobalHotKeyManager,
    _single_instance: win32::SingleInstance,
    hotkeys: HashMap<u32, Action>,
    tray: Tray,
    settings: Settings,
    settings_file: SettingsFile,
    mode: Mode,
    muted: bool,
    return_focus_to: Option<HWND>,
    last_activity: Instant,
    last_toggle_press: Option<Instant>,
    quitting: bool,
    started: Instant,
    first_page_loaded: bool,
    /// The last site load failed; showing the overlay again retries it.
    load_failed: bool,
}

fn main() {
    if let Err(error) = run() {
        win32::show_message(&format!("GlassTab could not start.\n\n{error}"), true);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    let Some(single_instance) = win32::claim_single_instance()? else {
        win32::show_message(
            "GlassTab is already running.\n\nLook for the blue dot in the system tray (click ^ next to the clock if it is hidden), or press Alt+X.",
            false,
        );
        return Ok(());
    };

    let local_dir = known_dir("LOCALAPPDATA")?.join("GlassTab");
    std::fs::create_dir_all(&local_dir)?;
    logfile::init(local_dir.join("glasstab.log"));

    let settings_file = SettingsFile::new(known_dir("APPDATA")?.join("GlassTab").join("settings.json"));
    let (settings, warning) = settings_file.load();
    if let Some(warning) = warning {
        logfile::write(&warning);
        win32::show_message(&warning, false);
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    forward_background_events(event_loop.create_proxy());

    let window = create_window(&event_loop, &settings)?;
    let hwnd = win32::hwnd_of(&window);
    win32::make_overlay(hwnd);
    win32::set_opacity(hwnd, settings.opacity)?;

    // Tray, hotkeys and the (still empty) overlay come first: none of them wait on WebView2.
    let hotkey_manager = GlobalHotKeyManager::new()?;
    let (hotkeys, problems) = register_hotkeys(&hotkey_manager, &settings.hotkeys);
    if !problems.is_empty() {
        let message = format!("These hotkeys could not be set up:\n\n{}", problems.join("\n"));
        logfile::write(&message);
        win32::show_message(&message, false);
    }

    let tray = Tray::new(&settings.presets(), &settings.preset, settings.start_with_windows, &settings.hotkeys)?;
    logfile::write(&format!("Startup: tray ready at {} ms", started.elapsed().as_millis()));
    win32::set_click_through(hwnd, true);
    win32::show_on_top_without_focus(hwnd)?;
    logfile::write(&format!("Startup: overlay visible at {} ms", started.elapsed().as_millis()));

    let mut web_context = WebContext::new(Some(local_dir.join("WebView2")));
    let webview = create_webview(&window, &mut web_context, &settings.current_preset(), event_loop.create_proxy())?;
    let navigation_proxy = event_loop.create_proxy();
    win32::on_navigation_completed(&webview, move |result| {
        let _ = navigation_proxy.send_event(match result {
            Ok(url) => UserEvent::SiteLoaded(url),
            Err(reason) => UserEvent::LoadFailed(reason),
        });
    })?;
    logfile::write(&format!("Startup: web view created at {} ms", started.elapsed().as_millis()));

    let mut app = App {
        webview,
        window,
        hwnd,
        _web_context: web_context,
        _hotkey_manager: hotkey_manager,
        _single_instance: single_instance,
        hotkeys,
        tray,
        settings,
        settings_file,
        mode: Mode::Hidden,
        muted: false,
        return_focus_to: None,
        last_activity: Instant::now(),
        last_toggle_press: None,
        quitting: false,
        started,
        first_page_loaded: false,
        load_failed: false,
    };
    app.show();

    event_loop.run(move |event, _, control_flow| app.handle(event, control_flow));
}

fn known_dir(variable: &str) -> Result<PathBuf, String> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .ok_or_else(|| format!("The {variable} environment variable is not set."))
}

/// Hotkeys, tray and menu events arrive on other callbacks; they are turned into loop events.
fn forward_background_events(proxy: EventLoopProxy<UserEvent>) {
    // Sending only fails once the event loop has exited, when nothing needs these events.
    let hotkey_proxy = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event| {
        let _ = hotkey_proxy.send_event(UserEvent::HotKey(event));
    }));
    let menu_proxy = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = menu_proxy.send_event(UserEvent::Menu(event.id));
    })));
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            let _ = proxy.send_event(UserEvent::TrayClicked);
        }
    }));
}

fn create_window(target: &EventLoopWindowTarget<UserEvent>, settings: &Settings) -> Result<Window, Box<dyn Error>> {
    let (width, height) = settings.current_preset().default_size();
    let window = WindowBuilder::new()
        .with_title("GlassTab")
        .with_decorations(false)
        .with_always_on_top(true)
        .with_skip_taskbar(true)
        .with_focused(false)
        .with_visible(false)
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(MIN_SIZE)
        .build(target)?;

    match settings.layout.filter(|layout| is_on_a_monitor(&window, layout)) {
        Some(layout) => {
            window.set_outer_position(PhysicalPosition::new(layout.x, layout.y));
            window.set_inner_size(PhysicalSize::new(layout.width, layout.height));
        }
        None => place_at_right_edge(&window),
    }
    Ok(window)
}

/// A saved layout is only reused if its centre is still on a connected monitor.
fn is_on_a_monitor(window: &Window, layout: &Layout) -> bool {
    let center_x = layout.x + layout.width as i32 / 2;
    let center_y = layout.y + layout.height as i32 / 2;
    window.available_monitors().any(|monitor| {
        let position = monitor.position();
        let size = monitor.size();
        (position.x..position.x + size.width as i32).contains(&center_x)
            && (position.y..position.y + size.height as i32).contains(&center_y)
    })
}

fn place_at_right_edge(window: &Window) {
    let Some(monitor) = window.primary_monitor().or_else(|| window.current_monitor()) else { return };
    let margin = (SCREEN_MARGIN * monitor.scale_factor()) as i32;
    let size = window.outer_size();
    let x = monitor.position().x + monitor.size().width as i32 - size.width as i32 - margin;
    let y = monitor.position().y + (monitor.size().height as i32 - size.height as i32) / 2;
    window.set_outer_position(PhysicalPosition::new(x, y));
}

fn create_webview(
    window: &Window,
    web_context: &mut WebContext,
    preset: &Preset,
    proxy: EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let ipc_proxy = proxy.clone();
    let popup_proxy = proxy.clone();
    WebViewBuilder::new_with_web_context(web_context)
        .with_html(pages::loading(&preset.name, &preset.url))
        .with_initialization_script_for_main_only(INJECTED_SCRIPT, true)
        .with_ipc_handler(move |request| {
            let _ = ipc_proxy.send_event(UserEvent::PageMessage(request.into_body()));
        })
        .with_new_window_req_handler(move |url, _| {
            let _ = popup_proxy.send_event(UserEvent::OpenInOverlay(url));
            NewWindowResponse::Deny
        })
        .with_on_page_load_handler(move |event, _| {
            if let PageLoadEvent::Finished = event {
                let _ = proxy.send_event(UserEvent::PageLoaded);
            }
        })
        .with_background_color((0, 0, 0, 255))
        .with_focused(false)
        .build(window)
}

fn register_hotkeys(
    manager: &GlobalHotKeyManager,
    bindings: &BTreeMap<Action, String>,
) -> (HashMap<u32, Action>, Vec<String>) {
    let mut registered = HashMap::new();
    let mut problems = Vec::new();
    for (&action, keys) in bindings {
        let hotkey: HotKey = match keys.parse() {
            Ok(hotkey) => hotkey,
            Err(error) => {
                problems.push(format!("{keys} ({action:?}): not a valid key combination: {error}"));
                continue;
            }
        };
        match manager.register(hotkey) {
            Ok(()) => {
                registered.insert(hotkey.id(), action);
            }
            Err(error) => problems.push(format!("{keys} ({action:?}): already used by another app ({error})")),
        }
    }
    (registered, problems)
}

impl App {
    fn handle(&mut self, event: Event<UserEvent>, control_flow: &mut ControlFlow) {
        match event {
            Event::UserEvent(UserEvent::HotKey(event)) if event.state == HotKeyState::Pressed => {
                if let Some(&action) = self.hotkeys.get(&event.id) {
                    self.perform(action);
                }
            }
            Event::UserEvent(UserEvent::Menu(id)) => {
                if let Some(command) = self.tray.command_for(&id) {
                    self.run_tray_command(command);
                }
            }
            Event::UserEvent(UserEvent::TrayClicked) => self.perform(Action::ToggleVisible),
            Event::UserEvent(UserEvent::PageMessage(message)) => self.on_page_message(&message),
            Event::UserEvent(UserEvent::OpenInOverlay(url)) => self.load_url(&url),
            Event::UserEvent(UserEvent::LoadFailed(reason)) => self.show_load_failure(&reason),
            // GlassTab's own loading and error pages are not http(s) pages.
            Event::UserEvent(UserEvent::SiteLoaded(url)) if url.starts_with("http") && !self.first_page_loaded => {
                self.first_page_loaded = true;
                logfile::write(&format!("Startup: first site page loaded at {} ms", self.started.elapsed().as_millis()));
            }
            Event::UserEvent(UserEvent::PageLoaded) => {
                self.run_script(&format!("window.__glasstab?.setVolume({})", self.settings.volume));
                if self.mode == Mode::Interact {
                    self.run_script("window.__glasstab?.setInteract(true)");
                }
            }
            // Alt+F4 in Interact mode hides the overlay instead of quitting.
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => self.hide(),
            _ => {}
        }

        if self.mode == Mode::Interact {
            self.end_interact_if_abandoned();
        }

        *control_flow = if self.quitting {
            ControlFlow::Exit
        } else if self.mode == Mode::Interact {
            ControlFlow::WaitUntil(Instant::now() + INTERACT_CHECK_INTERVAL)
        } else {
            ControlFlow::Wait
        };
    }

    fn perform(&mut self, action: Action) {
        match action {
            Action::ToggleVisible => self.toggle_visible(),
            Action::ToggleInteract => match self.mode {
                Mode::Interact => self.leave_interact(true),
                Mode::Hidden | Mode::Passive => self.enter_interact(),
            },
            Action::PlayPause => self.page_action("playPause"),
            Action::Next => self.page_action("next"),
            Action::Previous => self.page_action("previous"),
            Action::SeekForward => self.page_action("seekForward"),
            Action::SeekBack => self.page_action("seekBack"),
            Action::VolumeUp => self.change_volume(VOLUME_STEP),
            Action::VolumeDown => self.change_volume(-VOLUME_STEP),
            Action::ToggleMute => self.set_muted(!self.muted),
            Action::OpacityUp => self.change_opacity(OPACITY_STEP),
            Action::OpacityDown => self.change_opacity(-OPACITY_STEP),
            Action::CyclePreset => {
                let presets = self.settings.presets();
                let current = presets.iter().position(|p| p.id == self.settings.preset).unwrap_or(0);
                let next = presets[(current + 1) % presets.len()].id.clone();
                self.select_preset(&next);
            }
        }
    }

    fn run_tray_command(&mut self, command: TrayCommand) {
        match command {
            TrayCommand::ToggleVisible => self.perform(Action::ToggleVisible),
            TrayCommand::ToggleInteract => self.perform(Action::ToggleInteract),
            TrayCommand::SelectPreset(id) => self.select_preset(&id),
            TrayCommand::ClearSiteData => {
                if let Err(error) = self.webview.clear_all_browsing_data() {
                    self.report_error("Could not clear site data", &error);
                }
                self.load_preset();
            }
            TrayCommand::ToggleStartWithWindows => self.toggle_start_with_windows(),
            TrayCommand::EditSettings => self.edit_settings(),
            TrayCommand::Quit => {
                self.save_layout();
                self.quitting = true;
            }
        }
    }

    fn on_page_message(&mut self, message: &str) {
        let result = match message {
            "retry" => {
                self.load_preset();
                Ok(())
            }
            "exit-interact" => {
                self.leave_interact(true);
                Ok(())
            }
            "activity" => {
                self.last_activity = Instant::now();
                Ok(())
            }
            "drag" => self.window.drag_window(),
            "resize" => self.window.drag_resize_window(ResizeDirection::SouthEast),
            unknown => {
                logfile::write(&format!("Ignored unknown page message: {unknown}"));
                Ok(())
            }
        };
        if let Err(error) = result {
            logfile::write(&format!("Window drag failed: {error}"));
        }
    }

    fn toggle_visible(&mut self) {
        let now = Instant::now();
        let is_second_press = self.last_toggle_press.is_some_and(|last| now - last < PANIC_PRESS_WINDOW);
        self.last_toggle_press = if is_second_press { None } else { Some(now) };

        if is_second_press {
            self.hide();
            self.set_muted(true);
        } else if self.mode == Mode::Hidden {
            self.show();
        } else {
            self.hide();
        }
    }

    fn show(&mut self) {
        if self.mode != Mode::Hidden {
            return;
        }
        if let Err(error) = win32::set_webview_active(&self.webview, true) {
            self.report_error("Could not resume the web view", &error);
        }
        win32::set_click_through(self.hwnd, true);
        if let Err(error) = win32::show_on_top_without_focus(self.hwnd) {
            self.report_error("Could not show the overlay", &error);
            return;
        }
        self.mode = Mode::Passive;
        // Retry on demand: the user is looking again, so a failed site gets another go.
        if self.load_failed {
            self.load_preset();
        }
    }

    fn hide(&mut self) {
        match self.mode {
            Mode::Hidden => return,
            Mode::Interact => self.leave_interact(true),
            Mode::Passive => {}
        }
        win32::hide(self.hwnd);
        self.mode = Mode::Hidden;
        self.save_layout();
        if self.settings.keep_audio_when_hidden {
            return;
        }
        self.run_script("window.__glasstab?.act('pause')");
        if let Err(error) = win32::set_webview_active(&self.webview, false) {
            logfile::write(&format!("Could not suspend the web view: {error}"));
        }
    }

    fn enter_interact(&mut self) {
        self.show();
        let foreground = win32::foreground_window();
        self.return_focus_to = (foreground != self.hwnd).then_some(foreground);
        win32::set_click_through(self.hwnd, false);
        if !win32::bring_to_foreground(self.hwnd) {
            logfile::write("Windows refused to focus the overlay; staying in Passive mode.");
            win32::set_click_through(self.hwnd, true);
            return;
        }
        if let Err(error) = self.webview.focus() {
            logfile::write(&format!("Could not focus the page: {error}"));
        }
        self.run_script("window.__glasstab?.setInteract(true)");
        self.last_activity = Instant::now();
        self.mode = Mode::Interact;
    }

    /// `restore_focus` is false when the user already clicked into another window.
    fn leave_interact(&mut self, restore_focus: bool) {
        if self.mode != Mode::Interact {
            return;
        }
        win32::set_click_through(self.hwnd, true);
        self.run_script("window.__glasstab?.setInteract(false)");
        if let Some(previous) = self.return_focus_to.take() {
            if restore_focus && !win32::bring_to_foreground(previous) {
                logfile::write("Windows refused to give focus back to the previous window.");
            }
        }
        self.mode = Mode::Passive;
        self.save_layout();
    }

    fn end_interact_if_abandoned(&mut self) {
        if win32::foreground_window() != self.hwnd {
            self.leave_interact(false);
        } else if self.last_activity.elapsed() > Duration::from_secs(self.settings.interact_idle_seconds) {
            self.leave_interact(true);
        }
    }

    fn page_action(&mut self, name: &str) {
        self.show();
        let navigation = self.settings.current_preset().navigation;
        let navigation = serde_json::to_string(&navigation).expect("navigation always serializes");
        self.run_script(&format!("window.__glasstab?.act('{name}', {navigation})"));
    }

    fn change_volume(&mut self, delta: f64) {
        self.settings.volume = (self.settings.volume + delta).clamp(0.0, 1.0);
        self.run_script(&format!("window.__glasstab?.setVolume({})", self.settings.volume));
        self.save_settings();
    }

    fn set_muted(&mut self, muted: bool) {
        match win32::set_webview_muted(&self.webview, muted) {
            Ok(()) => self.muted = muted,
            Err(error) => self.report_error("Could not change mute", &error),
        }
    }

    fn change_opacity(&mut self, delta: f64) {
        self.settings.opacity = (self.settings.opacity + delta).clamp(MIN_OPACITY, 1.0);
        if let Err(error) = win32::set_opacity(self.hwnd, self.settings.opacity) {
            self.report_error("Could not change opacity", &error);
        }
        self.save_settings();
    }

    fn select_preset(&mut self, id: &str) {
        self.settings.preset = id.to_string();
        let preset = self.settings.current_preset();
        self.tray.show_selected_preset(&preset.id);
        self.load_preset();

        let size = self.window.inner_size();
        if (size.height > size.width) != preset.portrait {
            let (width, height) = preset.default_size();
            self.window.set_inner_size(LogicalSize::new(width, height));
        }
        self.save_settings();
    }

    /// Opens the current preset behind GlassTab's local loading page, which stays on
    /// screen until the site paints (or offers a retry if it stalls).
    fn load_preset(&mut self) {
        let preset = self.settings.current_preset();
        self.load_failed = false;
        if let Err(error) = self.webview.load_html(&pages::loading(&preset.name, &preset.url)) {
            self.report_error(&format!("Could not open {}", preset.url), &error);
        }
    }

    fn show_load_failure(&mut self, reason: &str) {
        let preset = self.settings.current_preset();
        logfile::write(&format!("Load failed for {}: {reason}", preset.url));
        self.load_failed = true;
        let keys = |action| self.settings.hotkeys.get(&action).cloned().unwrap_or_else(|| "its hotkey".into());
        let page = pages::failed(&preset.name, reason, &keys(Action::ToggleInteract), &keys(Action::ToggleVisible));
        if let Err(error) = self.webview.load_html(&page) {
            self.report_error("Could not show the error page", &error);
        }
    }

    fn load_url(&self, url: &str) {
        if let Err(error) = self.webview.load_url(url) {
            self.report_error(&format!("Could not open {url}"), &error);
        }
    }

    fn toggle_start_with_windows(&mut self) {
        let enabled = !self.settings.start_with_windows;
        let result = std::env::current_exe()
            .map_err(|error| error.to_string())
            .and_then(|exe| win32::set_start_with_windows(&exe, enabled).map_err(|error| error.to_string()));
        match result {
            Ok(()) => {
                self.settings.start_with_windows = enabled;
                self.save_settings();
            }
            Err(error) => self.report_error("Could not change the startup setting", &error),
        }
        self.tray.show_start_with_windows(self.settings.start_with_windows);
    }

    fn edit_settings(&self) {
        self.save_settings();
        if let Err(error) = std::process::Command::new("notepad.exe").arg(self.settings_file.path()).spawn() {
            self.report_error("Could not open the settings file", &error);
        }
    }

    fn save_layout(&mut self) {
        let Ok(position) = self.window.outer_position() else { return };
        let size = self.window.inner_size();
        self.settings.layout = Some(Layout { x: position.x, y: position.y, width: size.width, height: size.height });
        self.save_settings();
    }

    fn save_settings(&self) {
        if let Err(error) = self.settings_file.save(&self.settings) {
            self.report_error("Could not save settings", &error);
        }
    }

    fn run_script(&self, script: &str) {
        if let Err(error) = self.webview.evaluate_script(script) {
            logfile::write(&format!("Page script failed: {error}"));
        }
    }

    /// Never a modal dialog: it would block the overlay while the user is in a game.
    fn report_error(&self, what: &str, error: &dyn std::fmt::Display) {
        let message = format!("{what}: {error}");
        logfile::write(&message);
        self.tray.show_problem(&message);
    }
}
