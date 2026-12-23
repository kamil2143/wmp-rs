//! Placeholder for Windows 11 System Media Transport Controls (SMTC).
//! Will be implemented in Step 3 using `windows::Media::SystemMediaTransportControls`
//! for hardware media keys, lock-screen controls, and the Win11 volume flyout.

#[derive(Default)]
pub struct SmtcController;

impl SmtcController {
    pub fn new() -> Self {
        Self
    }

    pub fn update_playback(&self, _is_playing: bool, _title: &str) {}
}
