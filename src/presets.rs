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
