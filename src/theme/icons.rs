//! Official Windows 11 **Segoe Fluent Icons** Unicode glyph constants.
//! Source font: `C:\Windows\Fonts\SegoeIcons.ttf`

// Window caption controls
pub const BACK: &str = "\u{E72B}";
pub const CHROME_MINIMIZE: &str = "\u{E921}";
pub const CHROME_MAXIMIZE: &str = "\u{E922}";
pub const CHROME_RESTORE: &str = "\u{E923}";
pub const CHROME_CLOSE: &str = "\u{E8BB}";

// Transport controls
pub const PLAY: &str = "\u{E768}";
pub const PAUSE: &str = "\u{E769}";
pub const PREVIOUS: &str = "\u{E892}";
pub const NEXT: &str = "\u{E893}";
pub const SKIP_BACK_10: &str = "\u{ED3C}";
pub const SKIP_FORWARD_30: &str = "\u{ED3D}";
pub const SHUFFLE: &str = "\u{E8B1}";
pub const REPEAT_ALL: &str = "\u{E8EE}";
pub const REPEAT_ONE: &str = "\u{E8ED}";

// Volume
pub const VOLUME_MUTE: &str = "\u{E74F}";
pub const VOLUME_1: &str = "\u{E993}";
pub const VOLUME_2: &str = "\u{E994}";
pub const VOLUME_3: &str = "\u{E995}";

// View modes & menus
pub const FULL_SCREEN: &str = "\u{E740}";
pub const EXIT_FULL_SCREEN: &str = "\u{E73F}";
pub const MINI_PLAYER: &str = "\u{E8A7}";
pub const SUBTITLES: &str = "\u{E7F0}";
pub const AUDIO_TRACK: &str = "\u{E8D6}";
pub const EQUALIZER: &str = "\u{E9E9}";
pub const SPEED: &str = "\u{EC4A}";
pub const SETTINGS: &str = "\u{E713}";
pub const MORE: &str = "\u{E712}";
pub const QUEUE: &str = "\u{E8FD}";
pub const OPEN_FILE: &str = "\u{E8E5}";
pub const VIDEO: &str = "\u{E714}";
pub const INFO: &str = "\u{E946}";
pub const CAST: &str = "\u{EC15}";

// New feature: Trim & Export
pub const SCISSORS: &str = "\u{E8C6}";

/// Returns the appropriate speaker glyph for the current volume level (0..=100).
pub fn volume_icon(volume: f64, muted: bool) -> &'static str {
    if muted || volume <= 0.01 {
        VOLUME_MUTE
    } else if volume < 33.0 {
        VOLUME_1
    } else if volume < 66.0 {
        VOLUME_2
    } else {
        VOLUME_3
    }
}
