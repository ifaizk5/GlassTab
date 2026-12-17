#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod crash;
mod logfile;
mod pages;
mod presets;
mod settings;
mod settings_window;
mod tray;
mod updater;
mod win32;

use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    error::Error,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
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
use serde::Serialize;
use settings::{Editable, Layout, Settings, SettingsFile, MIN_OPACITY};
use settings_window::SettingsWindow;
use tray::{Tray, TrayCommand};
use updater::Release;

const INJECTED_SCRIPT: &str = include_str!("inject.js");
/// Pressing show/hide twice within this window hides and mutes at once.
const PANIC_PRESS_WINDOW: Duration = Duration::from_millis(400);
const INTERACT_CHECK_INTERVAL: Duration = Duration::from_millis(250);
const VOLUME_STEP: f64 = 0.1;
const OPACITY_STEP: f64 = 0.05;
const MIN_SIZE: LogicalSize<f64> = LogicalSize::new(240.0, 160.0);
const SCREEN_MARGIN: f64 = 24.0;
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(24 * 60 * 60);
/// The id of the load the overlay starts with, before any site is switched.
const FIRST_LOAD: u64 = 1;

#[derive(Debug)]
pub(crate) enum UserEvent {
    HotKey(GlobalHotKeyEvent),
    Menu(MenuId),
    TrayClicked,
    PageMessage(String),
    OpenInOverlay(String),
    /// A document finished loading (including GlassTab's own pages).
    PageLoaded,
    /// WebView2 confirmed a navigation succeeded; carries the URL.
    SiteLoaded(String),
    /// A navigation failed: the load it belonged to, and a readable reason.
    LoadFailed(u64, String),
    /// A message from the settings page.
    SettingsMessage(String),
    UpdateAvailable(Release),
    UpdateDownloaded(Result<PathBuf, String>),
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
    web_context: WebContext,
    hotkey_manager: GlobalHotKeyManager,
    /// Released early when an update installs, because setup will not run while it is held.
    single_instance: Option<win32::SingleInstance>,
    hotkeys: HashMap<u32, (HotKey, Action)>,
    tray: Tray,
    settings_window: Option<SettingsWindow>,
    /// Show the welcome panel the first time the settings page loads.
    show_welcome: bool,
    proxy: EventLoopProxy<UserEvent>,
    default_user_agent: String,
    available_update: Option<Release>,
    /// Shared with the update thread, so switching checks off takes effect at once.
    check_for_updates: Arc<AtomicBool>,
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
    /// Numbers each site load, so results from replaced loads can be ignored.
    current_load: Rc<Cell<u64>>,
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
    crash::install(local_dir.clone());
    offer_to_report_previous_crash(&local_dir);

    let settings_file = SettingsFile::new(known_dir("APPDATA")?.join("GlassTab").join("settings.json"));
    let first_run = !settings_file.path().exists();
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
    if let Err(error) = win32::keep_on_top(hwnd) {
        logfile::write(&error);
    }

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
    let current_load = Rc::new(Cell::new(FIRST_LOAD));
    let navigation_proxy = event_loop.create_proxy();
    win32::on_navigation_completed(&webview, Rc::clone(&current_load), move |load, result| {
        let _ = navigation_proxy.send_event(match result {
            Ok(url) => UserEvent::SiteLoaded(url),
            Err(reason) => UserEvent::LoadFailed(load, reason),
        });
    })?;
    let default_user_agent = win32::user_agent(&webview)?;
    logfile::write(&format!("Startup: web view created at {} ms", started.elapsed().as_millis()));

    let mut app = App {
        webview,
        window,
        hwnd,
        web_context,
        hotkey_manager,
        single_instance: Some(single_instance),
        hotkeys,
        tray,
        settings_window: None,
        show_welcome: first_run,
        proxy: event_loop.create_proxy(),
        default_user_agent,
        available_update: None,
        check_for_updates: Arc::new(AtomicBool::new(settings.check_for_updates)),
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
        current_load,
    };
    // The page is still on GlassTab's loading screen, so this applies to the site load.
    app.apply_user_agent(&app.settings.current_preset());
    app.show();
    if first_run {
        app.save_settings();
        app.open_settings(&event_loop);
    }
    watch_for_updates(event_loop.create_proxy(), Arc::clone(&app.check_for_updates));

    event_loop.run(move |event, target, control_flow| app.handle(event, target, control_flow));
}

/// After a crash, offers to open a pre-filled GitHub issue. Nothing is sent automatically.
fn offer_to_report_previous_crash(local_dir: &Path) {
    let Some(report) = crash::take_previous(local_dir) else { return };
    let question = "GlassTab closed unexpectedly last time.\n\nOpen a GitHub issue with the crash details? Nothing is sent until you submit it.";
    if win32::ask_yes_no(question) {
        if let Err(error) = win32::open_in_browser(&crash::issue_url(&report)) {
            logfile::write(&error);
        }
    }
}

/// Checks GitHub once a day while `enabled`; stops after finding a newer release.
fn watch_for_updates(proxy: EventLoopProxy<UserEvent>, enabled: Arc<AtomicBool>) {
    thread::spawn(move || loop {
        if enabled.load(Ordering::Relaxed) {
            match updater::check() {
                Ok(Some(release)) => {
                    let _ = proxy.send_event(UserEvent::UpdateAvailable(release));
                    return;
                }
                Ok(None) => {}
                Err(error) => logfile::write(&format!("Update check failed: {error}")),
            }
        }
        thread::sleep(UPDATE_CHECK_INTERVAL);
    });
}

fn register_start_with_windows(enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    win32::set_start_with_windows(&exe, enabled).map_err(|error| error.to_string())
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
        .with_html(pages::loading(&preset.name, FIRST_LOAD))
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
) -> (HashMap<u32, (HotKey, Action)>, Vec<String>) {
    let mut registered = HashMap::new();
    let mut problems = Vec::new();
    for (&action, keys) in bindings {
        let hotkey: HotKey = match keys.parse() {
            Ok(hotkey) => hotkey,
            Err(error) => {
                problems.push(format!("{}: {keys} is not a valid key combination ({error}).", action.label()));
                continue;
            }
        };
        match manager.register(hotkey) {
            Ok(()) => {
                registered.insert(hotkey.id(), (hotkey, action));
            }
            Err(error) => problems.push(format!("{}: {keys} is already used by another app ({error}).", action.label())),
        }
    }
    (registered, problems)
}

/// What the settings page needs to draw itself.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsPageData<'a> {
    settings: Editable,
    actions: Vec<ActionInfo>,
    welcome: bool,
    version: &'a str,
    update: Option<&'a str>,
}

#[derive(Serialize)]
struct ActionInfo {
    id: Action,
    label: &'static str,
}

impl App {
    fn handle(&mut self, event: Event<UserEvent>, target: &EventLoopWindowTarget<UserEvent>, control_flow: &mut ControlFlow) {
        match event {
            Event::UserEvent(UserEvent::HotKey(event)) if event.state == HotKeyState::Pressed => {
                if let Some(&(_, action)) = self.hotkeys.get(&event.id) {
                    self.perform(action);
                }
            }
            Event::UserEvent(UserEvent::Menu(id)) => {
                if let Some(command) = self.tray.command_for(&id) {
                    self.run_tray_command(command, target);
                }
            }
            Event::UserEvent(UserEvent::SettingsMessage(message)) => self.on_settings_message(&message),
            Event::UserEvent(UserEvent::UpdateAvailable(release)) => {
                self.tray.show_update_status(&format!("Install update {}", release.version), true);
                self.available_update = Some(release);
            }
            Event::UserEvent(UserEvent::UpdateDownloaded(Ok(installer))) => self.install_update(&installer),
            Event::UserEvent(UserEvent::UpdateDownloaded(Err(error))) => {
                self.report_error("Update failed", &error);
                if let Some(release) = &self.available_update {
                    self.tray.show_update_status(&format!("Install update {}", release.version), true);
                }
            }
            Event::UserEvent(UserEvent::TrayClicked) => self.perform(Action::ToggleVisible),
            Event::UserEvent(UserEvent::PageMessage(message)) => self.on_page_message(&message),
            Event::UserEvent(UserEvent::OpenInOverlay(url)) => self.load_url(&url),
            Event::UserEvent(UserEvent::LoadFailed(load, reason)) if load == self.current_load.get() => {
                self.show_load_failure(&reason)
            }
            Event::UserEvent(UserEvent::LoadFailed(..)) => {}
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
            Event::WindowEvent { event: WindowEvent::CloseRequested, window_id, .. }
                if self.settings_window.as_ref().is_some_and(|w| w.id() == window_id) =>
            {
                self.settings_window = None;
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

    fn run_tray_command(&mut self, command: TrayCommand, target: &EventLoopWindowTarget<UserEvent>) {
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
            TrayCommand::OpenSettings => self.open_settings(target),
            TrayCommand::InstallUpdate => self.download_update(),
            TrayCommand::Quit => {
                self.save_layout();
                self.quitting = true;
            }
        }
    }

    fn on_page_message(&mut self, message: &str) {
        if let Some(load) = message.strip_prefix("show-site:") {
            self.open_site_for_load(load);
            return;
        }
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
        self.current_load.set(self.current_load.get() + 1);
        self.apply_user_agent(&preset);
        if let Err(error) = self.webview.load_html(&pages::loading(&preset.name, self.current_load.get())) {
            self.report_error(&format!("Could not open {}", preset.url), &error);
        }
    }

    /// Called by a loading page once it has painted. Pages a newer load replaced are ignored,
    /// so switching sites quickly never lands on an older site.
    fn open_site_for_load(&self, load: &str) {
        if load.parse() != Ok(self.current_load.get()) {
            return;
        }
        self.load_url(&self.settings.current_preset().url);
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
        match register_start_with_windows(enabled) {
            Ok(()) => {
                self.settings.start_with_windows = enabled;
                self.save_settings();
            }
            Err(error) => self.report_error("Could not change the startup setting", &error),
        }
        self.tray.show_start_with_windows(self.settings.start_with_windows);
    }

    fn open_settings(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        if let Some(window) = &self.settings_window {
            window.bring_to_front();
            return;
        }
        match SettingsWindow::open(target, &mut self.web_context, self.proxy.clone()) {
            Ok(window) => self.settings_window = Some(window),
            Err(error) => self.report_error("Could not open settings", &error),
        }
    }

    fn on_settings_message(&mut self, message: &str) {
        if message == "ready" {
            self.send_settings_page_data();
        } else if message == "close" {
            self.settings_window = None;
        } else if let Some(json) = message.strip_prefix("save:") {
            let problems = match serde_json::from_str::<Editable>(json) {
                Ok(edit) => self.apply_settings(edit),
                Err(error) => vec![format!("The settings page sent something unexpected: {error}")],
            };
            if let Some(window) = &self.settings_window {
                window.send("saved", &problems);
            }
        } else {
            logfile::write(&format!("Ignored unknown settings message: {message}"));
        }
    }

    fn send_settings_page_data(&mut self) {
        let Some(window) = &self.settings_window else { return };
        let data = SettingsPageData {
            settings: self.settings.editable(),
            actions: actions::default_bindings().into_iter().map(|(id, _)| ActionInfo { id, label: id.label() }).collect(),
            welcome: self.show_welcome,
            version: updater::CURRENT_VERSION,
            update: self.available_update.as_ref().map(|release| release.version.as_str()),
        };
        window.send("load", &data);
        self.show_welcome = false;
    }

    /// Applies a validated edit from the settings page and returns anything that
    /// could not take effect, such as a hotkey another app already owns.
    fn apply_settings(&mut self, edit: Editable) -> Vec<String> {
        let before = self.settings.clone();
        if let Err(problems) = self.settings.apply(edit) {
            return problems;
        }
        let mut problems = Vec::new();
        if self.settings.hotkeys != before.hotkeys {
            problems.extend(self.reregister_hotkeys());
            self.tray.set_hotkey_labels(&self.settings.hotkeys);
        }
        if self.settings.start_with_windows != before.start_with_windows {
            if let Err(error) = register_start_with_windows(self.settings.start_with_windows) {
                problems.push(format!("Start with Windows: {error}"));
                self.settings.start_with_windows = before.start_with_windows;
            }
            self.tray.show_start_with_windows(self.settings.start_with_windows);
        }
        self.check_for_updates.store(self.settings.check_for_updates, Ordering::Relaxed);
        if self.settings.opacity != before.opacity {
            if let Err(error) = win32::set_opacity(self.hwnd, self.settings.opacity) {
                problems.push(format!("Opacity: {error}"));
            }
        }
        if self.settings.volume != before.volume {
            self.run_script(&format!("window.__glasstab?.setVolume({})", self.settings.volume));
        }
        if self.settings.custom_presets != before.custom_presets {
            if let Err(error) = self.tray.set_presets(&self.settings.presets(), &self.settings.preset) {
                problems.push(format!("Tray menu: {error}"));
            }
        }
        if self.settings.current_preset() != before.current_preset() {
            self.load_preset();
        }
        self.save_settings();
        problems
    }

    fn reregister_hotkeys(&mut self) -> Vec<String> {
        let old: Vec<HotKey> = self.hotkeys.values().map(|&(hotkey, _)| hotkey).collect();
        if let Err(error) = self.hotkey_manager.unregister_all(&old) {
            logfile::write(&format!("Could not release the old hotkeys: {error}"));
        }
        let (registered, problems) = register_hotkeys(&self.hotkey_manager, &self.settings.hotkeys);
        self.hotkeys = registered;
        problems
    }

    fn download_update(&self) {
        let Some(release) = self.available_update.clone() else { return };
        self.tray.show_update_status(&format!("Downloading update {}…", release.version), false);
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = updater::download(&release, &std::env::temp_dir());
            let _ = proxy.send_event(UserEvent::UpdateDownloaded(result));
        });
    }

    /// Runs the downloaded setup silently and quits; setup restarts GlassTab when done.
    fn install_update(&mut self, installer: &Path) {
        self.save_layout();
        // Setup refuses to run while a GlassTab holds the single-instance lock.
        self.single_instance = None;
        match Command::new(installer).args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).spawn() {
            Ok(_) => self.quitting = true,
            Err(error) => {
                self.single_instance = win32::claim_single_instance().ok().flatten();
                self.report_error("Could not start the update", &error);
            }
        }
    }

    /// Sites marked "phone layout" get a mobile user agent; the rest get the browser's own.
    fn apply_user_agent(&self, preset: &Preset) {
        let user_agent = if preset.mobile {
            presets::mobile_user_agent(&self.default_user_agent)
        } else {
            self.default_user_agent.clone()
        };
        if let Err(error) = win32::set_user_agent(&self.webview, &user_agent) {
            logfile::write(&format!("Could not set the user agent: {error}"));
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
