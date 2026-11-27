//! Thin wrappers over the Win32 and WebView2 calls the overlay needs.
//! Everything here acts only on GlassTab's own windows; no other process is touched.

use std::{ffi::c_void, path::Path};

use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, ICoreWebView2_3, ICoreWebView2_8, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, COREWEBVIEW2_WEB_ERROR_STATUS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT, COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET, COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED, COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE, COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
        COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN,
    },
    NavigationCompletedEventHandler, TrySuspendCompletedHandler,
};
use windows::{
    core::{Interface, HSTRING},
    Win32::{
        Foundation::{CloseHandle, GetLastError, COLORREF, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, HANDLE, HWND},
        System::{
            Registry::{RegDeleteKeyValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ},
            Threading::CreateMutexW,
        },
        UI::WindowsAndMessaging::{
            GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, MessageBoxW, SM_CXSMICON, SM_CYSMICON, SetForegroundWindow,
            SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
            HWND_TOPMOST, LWA_ALPHA, MB_ICONERROR, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WINDOW_EX_STYLE, WS_EX_LAYERED,
            WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
        },
    },
};
use wry::{WebView, WebViewExtWindows};

use crate::logfile;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "GlassTab";

/// Styles that let clicks fall through to the game and keep the overlay from taking focus.
const PASSIVE_STYLES: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0);

pub fn hwnd_of(window: &tao::window::Window) -> HWND {
    use tao::platform::windows::WindowExtWindows;
    HWND(window.hwnd() as *mut c_void)
}

/// Layered (for opacity) and a tool window (hidden from Alt+Tab and the taskbar).
/// tao sets WS_EX_APPWINDOW, which would put the overlay back in Alt+Tab, so it is removed.
pub fn make_overlay(hwnd: HWND) {
    update_ex_style(hwnd, |style| (style | WS_EX_LAYERED | WS_EX_TOOLWINDOW | PASSIVE_STYLES) & !WS_EX_APPWINDOW);
}

pub fn set_click_through(hwnd: HWND, enabled: bool) {
    update_ex_style(hwnd, |style| if enabled { style | PASSIVE_STYLES } else { style & !PASSIVE_STYLES });
}

fn update_ex_style(hwnd: HWND, change: impl FnOnce(WINDOW_EX_STYLE) -> WINDOW_EX_STYLE) {
    unsafe {
        let current = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, change(current).0 as isize);
    }
}

pub fn set_opacity(hwnd: HWND, opacity: f64) -> windows::core::Result<()> {
    let alpha = (opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA) }
}

/// Shows the overlay above everything, including the game, without activating it.
pub fn show_on_top_without_focus(hwnd: HWND) -> windows::core::Result<()> {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
    unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) }
}

pub fn hide(hwnd: HWND) {
    unsafe {
        let _was_visible = ShowWindow(hwnd, SW_HIDE);
    }
}

/// The size Windows uses for small icons (the tray) at the current display scale.
pub fn small_icon_size() -> (u32, u32) {
    unsafe { (GetSystemMetrics(SM_CXSMICON) as u32, GetSystemMetrics(SM_CYSMICON) as u32) }
}

pub fn foreground_window() -> HWND {
    unsafe { GetForegroundWindow() }
}

/// Returns false when Windows refuses the focus change.
pub fn bring_to_foreground(hwnd: HWND) -> bool {
    unsafe { SetForegroundWindow(hwnd).as_bool() }
}

/// Startup messages only. Topmost and foreground, because an ownerless dialog can
/// otherwise open behind other windows and leave the app looking frozen.
pub fn show_message(text: &str, is_error: bool) {
    let icon = if is_error { MB_ICONERROR } else { MB_ICONWARNING };
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from("GlassTab"), MB_OK | icon | MB_TOPMOST | MB_SETFOREGROUND);
    }
}

/// Held for the life of the process; a second launch sees it and exits.
pub struct SingleInstance(HANDLE);

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Returns `None` when another GlassTab is already running.
pub fn claim_single_instance() -> windows::core::Result<Option<SingleInstance>> {
    let handle = unsafe { CreateMutexW(None, false, &HSTRING::from(r"Local\GlassTab.SingleInstance"))? };
    // Must be read straight after CreateMutexW, before any other API call.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        drop(SingleInstance(handle));
        return Ok(None);
    }
    Ok(Some(SingleInstance(handle)))
}

pub fn set_start_with_windows(exe: &Path, enabled: bool) -> windows::core::Result<()> {
    let result = if enabled {
        let command: Vec<u16> = format!("\"{}\"", exe.display()).encode_utf16().chain([0]).collect();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(RUN_KEY),
                &HSTRING::from(RUN_VALUE),
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                (command.len() * 2) as u32,
            )
        }
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN_KEY), &HSTRING::from(RUN_VALUE)) } {
            ERROR_FILE_NOT_FOUND => return Ok(()),
            other => other,
        }
    };
    result.ok()
}

/// Hidden web views are suspended and asked to give back memory, so they cost no
/// CPU or GPU and little RAM while the game runs. Showing restores both.
pub fn set_webview_active(webview: &WebView, active: bool) -> windows::core::Result<()> {
    let controller = webview.controller();
    unsafe {
        controller.SetIsVisible(active)?;
        let memory: ICoreWebView2_19 = controller.CoreWebView2()?.cast()?;
        memory.SetMemoryUsageTargetLevel(if active {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        })?;
        if active {
            return Ok(());
        }
        let core: ICoreWebView2_3 = controller.CoreWebView2()?.cast()?;
        let on_done = TrySuspendCompletedHandler::create(Box::new(|result, suspended: bool| {
            if let Err(error) = &result {
                logfile::write(&format!("Suspending the web view failed: {error}"));
            } else if !suspended {
                // WebView2 declines while audio is still playing; it stays awake, which is harmless.
                logfile::write("Web view was not suspended (still busy).");
            }
            result
        }));
        core.TrySuspend(&on_done)
    }
}

/// Reports how each top-level navigation ended: `Ok(url)` once a page has loaded,
/// `Err(reason)` with a readable reason when it failed. Navigations that GlassTab
/// itself cancels (switching sites mid-load) are not reported.
pub fn on_navigation_completed(webview: &WebView, report: impl Fn(Result<String, String>) + 'static) -> windows::core::Result<()> {
    let controller = webview.controller();
    let core = unsafe { controller.CoreWebView2()? };
    let handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
        let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
        let mut succeeded = windows::core::BOOL::default();
        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
        unsafe {
            args.IsSuccess(&mut succeeded)?;
            args.WebErrorStatus(&mut status)?;
        }
        if succeeded.as_bool() {
            let mut source = windows::core::PWSTR::null();
            unsafe { sender.Source(&mut source)? };
            report(Ok(webview2_com::take_pwstr(source)));
        } else if status != COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED {
            report(Err(failure_reason(status)));
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe { core.add_NavigationCompleted(&handler, &mut token) }
}

fn failure_reason(status: COREWEBVIEW2_WEB_ERROR_STATUS) -> String {
    match status {
        COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN => "The site could not be reached.".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "The site took too long to respond.".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "The site's address could not be found. Check your connection.".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "You appear to be offline.".into(),
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "The connection to the site failed.".into(),
        other => format!("The page failed to load (WebView2 error {}).", other.0),
    }
}

/// Mutes natively, so it works even if the page has stopped responding.
pub fn set_webview_muted(webview: &WebView, muted: bool) -> windows::core::Result<()> {
    let controller = webview.controller();
    unsafe {
        let core: ICoreWebView2_8 = controller.CoreWebView2()?.cast()?;
        core.SetIsMuted(muted)
    }
}
