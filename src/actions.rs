use serde::{Deserialize, Serialize};

/// Everything a hotkey can trigger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    ToggleVisible,
    ToggleInteract,
    PlayPause,
    Next,
    Previous,
    SeekForward,
    SeekBack,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    OpacityUp,
    OpacityDown,
    CyclePreset,
}

pub fn default_bindings() -> Vec<(Action, &'static str)> {
    vec![
        (Action::ToggleVisible, "Alt+X"),
        (Action::ToggleInteract, "Alt+Z"),
        (Action::PlayPause, "Alt+Space"),
        (Action::Next, "Alt+Down"),
        (Action::Previous, "Alt+Up"),
        (Action::SeekForward, "Alt+Right"),
        (Action::SeekBack, "Alt+Left"),
        (Action::VolumeUp, "Alt+="),
        (Action::VolumeDown, "Alt+-"),
        (Action::ToggleMute, "Alt+M"),
        (Action::OpacityUp, "Alt+]"),
        (Action::OpacityDown, "Alt+["),
        (Action::CyclePreset, "Alt+Q"),
    ]
}
