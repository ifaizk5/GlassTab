//! Local pages GlassTab shows while a site loads or after it fails. They render
//! instantly (no network), so the overlay is never blank.

/// While the site loads, WebView2 keeps this page on screen until the site's
/// first paint, so the loading state lasts exactly as long as the user waits.
/// After `SLOW_AFTER_MS` it offers a retry instead of spinning forever.
pub fn loading(site: &str, url: &str) -> String {
    const SLOW_AFTER_MS: u32 = 10_000;
    page(&format!(
        r#"<div class="bar"></div>
<div class="center">
  <div class="dot pulse"></div>
  <p class="title">Loading {site}</p>
  <div id="slow" hidden>
    <p class="hint">This is taking longer than usual.</p>
    <button onclick="window.ipc.postMessage('retry')">Retry</button>
  </div>
</div>
<script>
  // Two frames first, so this page paints before the site navigation replaces it.
  requestAnimationFrame(() => requestAnimationFrame(() => location.replace({url})));
  setTimeout(() => document.getElementById('slow').hidden = false, {SLOW_AFTER_MS});
</script>"#,
        site = html_escape(site),
        url = js_string(url),
    ))
}

/// Shown when the site cannot be reached. The overlay ignores clicks until Interact
/// mode, so the page names the keys that reach the Retry button or retry directly.
pub fn failed(site: &str, reason: &str, interact_keys: &str, toggle_keys: &str) -> String {
    page(&format!(
        r#"<div class="center">
  <div class="dot error"></div>
  <p class="title">Couldn't load {site}</p>
  <p class="hint">{reason}</p>
  <button onclick="window.ipc.postMessage('retry')">Retry</button>
  <p class="keys">Press {interact} to click Retry. Hiding and reopening the overlay ({toggle}) also retries.</p>
</div>"#,
        site = html_escape(site),
        reason = html_escape(reason),
        interact = html_escape(interact_keys),
        toggle = html_escape(toggle_keys),
    ))
}

fn page(body: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><style>
html, body {{ margin: 0; height: 100%; background: #0f0f0f; color: #f1f1f1; font: 14px "Segoe UI", system-ui, sans-serif; overflow: hidden; }}
.center {{ height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; padding: 0 24px; text-align: center; }}
.dot {{ width: 14px; height: 14px; border-radius: 50%; background: #4a9eff; }}
.dot.error {{ background: #ff5f57; }}
.pulse {{ animation: pulse 1.2s ease-in-out infinite; }}
@keyframes pulse {{ 50% {{ transform: scale(1.5); opacity: .5; }} }}
.title {{ margin: 6px 0 0; font-size: 16px; font-weight: 600; }}
.hint {{ margin: 0; color: #aaa; }}
.keys {{ margin: 8px 0 0; color: #777; font-size: 12px; }}
button {{ margin-top: 6px; padding: 6px 18px; border: 0; border-radius: 16px; background: #4a9eff; color: #fff; font: inherit; font-weight: 600; cursor: pointer; }}
.bar {{ position: fixed; top: 0; left: 0; height: 3px; width: 30%; background: #4a9eff; animation: slide 1.1s ease-in-out infinite; }}
@keyframes slide {{ from {{ transform: translateX(-100%); }} to {{ transform: translateX(340%); }} }}
</style></head><body>{body}</body></html>"#
    )
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A JavaScript string literal that is also safe inside a `<script>` element.
fn js_string(text: &str) -> String {
    serde_json::to_string(text).expect("strings always serialize").replace('<', "\\u003c")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loading_page_navigates_to_the_site() {
        let page = loading("Twitch", "https://www.twitch.tv");
        assert!(page.contains(r#"location.replace("https://www.twitch.tv")"#));
        assert!(page.contains("Loading Twitch"));
    }

    #[test]
    fn user_text_cannot_break_out_of_the_page() {
        let page = loading("<b>x</b>", "https://e.com/\"</script><script>alert(1)//");
        assert!(page.contains("&lt;b&gt;x&lt;/b&gt;"));
        assert!(!page.contains("</script><script>alert"));
    }

    #[test]
    fn failed_page_names_the_site_reason_and_keys() {
        let page = failed("TikTok", "The site took too long to respond.", "Alt+Z", "Alt+X");
        assert!(page.contains("Couldn't load TikTok"));
        assert!(page.contains("took too long"));
        assert!(page.contains("Press Alt+Z"));
    }
}
