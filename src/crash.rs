//! Crash reports stay on this PC. After a crash, the next start offers to open a
//! pre-filled GitHub issue; nothing is sent unless the user submits it themselves.

use std::{
    backtrace::Backtrace,
    fs,
    panic::PanicHookInfo,
    path::{Path, PathBuf},
};

use crate::logfile;

const REPORT_FILE: &str = "crash-report.txt";
const NEW_ISSUE_URL: &str = "https://github.com/ifaizk5/GlassTab/issues/new";
/// Browsers and GitHub reject very long URLs, so the issue body is cut to this length.
const MAX_ISSUE_BODY: usize = 3000;

/// Records any panic to `dir` so it can be reported after the next start.
pub fn install(dir: PathBuf) {
    std::panic::set_hook(Box::new(move |info| {
        let report = describe(info);
        logfile::write(&report);
        // A panic hook has no way to report its own failure; the log line above is the fallback.
        let _ = fs::write(dir.join(REPORT_FILE), report);
    }));
}

fn describe(info: &PanicHookInfo) -> String {
    let message = info
        .payload()
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| info.payload().downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".into());
    let location = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
    format!(
        "GlassTab {} crashed on {} {}.\n\nMessage: {message}\nLocation: {location}\n\nBacktrace:\n{}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        Backtrace::force_capture()
    )
}

/// Returns the report left by the last crash, if any, and removes it so it is offered once.
pub fn take_previous(dir: &Path) -> Option<String> {
    let path = dir.join(REPORT_FILE);
    let report = fs::read_to_string(&path).ok()?;
    if let Err(error) = fs::remove_file(&path) {
        logfile::write(&format!("Could not remove the old crash report: {error}"));
    }
    Some(report)
}

/// A GitHub "new issue" link with the report filled in.
pub fn issue_url(report: &str) -> String {
    let body: String = report.chars().take(MAX_ISSUE_BODY).collect();
    let body = format!("**What were you doing when it closed?**\n\n\n**Crash report**\n```\n{body}\n```");
    format!("{NEW_ISSUE_URL}?title={}&body={}", percent_encode("Crash report"), percent_encode(&body))
}

fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_url_encodes_the_report() {
        let url = issue_url("Message: a&b=c");
        assert!(url.starts_with("https://github.com/ifaizk5/GlassTab/issues/new?title=Crash%20report&body="));
        assert!(url.contains("Message%3A%20a%26b%3Dc"));
    }

    #[test]
    fn long_reports_are_cut_to_fit_a_url() {
        let url = issue_url(&"x".repeat(10_000));
        assert!(url.len() < MAX_ISSUE_BODY + 400);
    }

    #[test]
    fn a_report_is_offered_once() {
        let dir = std::env::temp_dir().join(format!("glasstab-crash-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(REPORT_FILE), "boom").unwrap();
        assert_eq!(take_previous(&dir).as_deref(), Some("boom"));
        assert_eq!(take_previous(&dir), None);
    }
}
