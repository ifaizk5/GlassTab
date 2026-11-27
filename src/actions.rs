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

impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::ToggleVisible => "Show / hide",
            Action::ToggleInteract => "Interact mode",
            Action::PlayPause => "Play / pause",
            Action::Next => "Next",
            Action::Previous => "Previous",
            Action::SeekForward => "Forward 10 s",
            Action::SeekBack => "Back 10 s",
            Action::VolumeUp => "Volume up",
            Action::VolumeDown => "Volume down",
            Action::ToggleMute => "Mute",
            Action::OpacityUp => "More opaque",
            Action::OpacityDown => "More see-through",
            Action::CyclePreset => "Next site",
        }
    }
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
