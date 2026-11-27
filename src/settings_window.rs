//! The settings window: an ordinary desktop window showing a local page. It talks to
//! the app with short messages: "ready", "save:<json>" and "close".

use std::error::Error;

use serde::Serialize;
use tao::{
    dpi::LogicalSize,
    event_loop::{EventLoopProxy, EventLoopWindowTarget},
    platform::windows::IconExtWindows,
    window::{Icon, Window, WindowBuilder, WindowId},
};
use wry::{WebContext, WebView, WebViewBuilder};

use crate::{logfile, UserEvent};

const PAGE: &str = include_str!("settings.html");
const APP_ICON_RESOURCE: u16 = 1;

pub struct SettingsWindow {
    // Field order matters: the web view must be dropped before its window.
    webview: WebView,
    window: Window,
}

impl SettingsWindow {
    pub fn open(
        target: &EventLoopWindowTarget<UserEvent>,
        web_context: &mut WebContext,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Result<Self, Box<dyn Error>> {
        let window = WindowBuilder::new()
            .with_title("GlassTab settings")
            .with_window_icon(Some(Icon::from_resource(APP_ICON_RESOURCE, None)?))
            .with_inner_size(LogicalSize::new(760.0, 860.0))
            .with_min_inner_size(LogicalSize::new(560.0, 560.0))
            .build(target)?;
        let webview = WebViewBuilder::new_with_web_context(web_context)
            .with_html(PAGE)
            .with_background_color((0x14, 0x16, 0x1E, 255))
            .with_ipc_handler(move |request| {
                let _ = proxy.send_event(UserEvent::SettingsMessage(request.into_body()));
            })
            .build(&window)?;
        Ok(Self { webview, window })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    pub fn bring_to_front(&self) {
        self.window.set_minimized(false);
        self.window.set_focus();
    }

    /// Calls `window.glasstab.<function>(payload)` in the page.
    pub fn send(&self, function: &str, payload: &impl Serialize) {
        let json = serde_json::to_string(payload).expect("settings payloads always serialize");
        if let Err(error) = self.webview.evaluate_script(&format!("window.glasstab.{function}({json})")) {
            logfile::write(&format!("Settings page script failed: {error}"));
        }
    }
}
