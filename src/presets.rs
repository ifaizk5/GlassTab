use serde::{Deserialize, Serialize};

/// How "next" and "previous" are performed on a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Navigation {
    /// Feeds that move with the arrow keys (Shorts, TikTok, Reels).
    ArrowKeys,
    /// The YouTube player's next button; previous goes back in history.
    YoutubePlayer,
    /// Live streams and other pages with no next item.
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub url: String,
    pub portrait: bool,
    pub navigation: Navigation,
    /// Ask the site for its phone layout (sends a mobile user agent).
    #[serde(default)]
    pub mobile: bool,
}

impl Preset {
    /// Default window size in logical pixels for this preset's orientation.
    pub fn default_size(&self) -> (f64, f64) {
        if self.portrait {
            (405.0, 720.0)
        } else {
            (640.0, 360.0)
        }
    }
}

pub fn built_in() -> Vec<Preset> {
    let preset = |id: &str, name: &str, url: &str, portrait, navigation| Preset {
        id: id.into(),
        name: name.into(),
        url: url.into(),
        portrait,
        navigation,
        mobile: false,
    };
    vec![
        preset("shorts", "YouTube Shorts", "https://www.youtube.com/shorts", true, Navigation::ArrowKeys),
        preset("tiktok", "TikTok", "https://www.tiktok.com/foryou", true, Navigation::ArrowKeys),
        preset("reels", "Instagram Reels", "https://www.instagram.com/reels/", true, Navigation::ArrowKeys),
        preset("youtube", "YouTube", "https://www.youtube.com", false, Navigation::YoutubePlayer),
        preset("twitch", "Twitch", "https://www.twitch.tv", false, Navigation::None),
        preset("kick", "Kick", "https://kick.com", false, Navigation::None),
    ]
}

/// The browser's own user agent, rewritten to describe a phone, so sites serve their
/// mobile layout while the engine version stays current.
pub fn mobile_user_agent(desktop: &str) -> String {
    let phone = desktop.replacen("Windows NT 10.0; Win64; x64", "Linux; Android 14; Pixel 8", 1);
    let without_edge = phone.split(" Edg/").next().unwrap_or(&phone);
    without_edge.replacen(" Safari/", " Mobile Safari/", 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobile_user_agent_keeps_the_engine_version() {
        let desktop = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
        assert_eq!(
            mobile_user_agent(desktop),
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
        );
    }
}
