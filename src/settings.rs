use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    Off,
    All,
    One,
}

impl Default for RepeatMode {
    fn default() -> Self {
        Self::Off
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub volume: f64,
    pub speed: f64,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// Maps normalized file path string -> last playback position in seconds
    pub resume_positions: HashMap<String, f64>,
    /// Recently opened files (most recent first, max 20)
    pub recent_files: Vec<String>,
    pub saved_queue: Vec<String>,
    pub library_folders: Option<Vec<String>>,
    pub favorites: Vec<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            volume: 100.0,
            speed: 1.0,
            shuffle: false,
            repeat: RepeatMode::Off,
            resume_positions: HashMap::new(),
            recent_files: Vec::new(),
            saved_queue: Vec::new(),
            library_folders: None,
            favorites: Vec::new(),
        }
    }
}

impl AppSettings {
    fn config_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("wmp-rs");
            let _ = fs::create_dir_all(&dir);
            return dir.join("state.json");
        }
        PathBuf::from("wmp_rs_state.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn remember_position(&mut self, file: &Path, pos: f64, duration: f64) {
        let key = file.to_string_lossy().to_string();
        if duration > 10.0 && pos > 5.0 && pos < duration - 5.0 {
            self.resume_positions.insert(key.clone(), pos);
        } else if duration > 0.0 && pos >= duration - 5.0 {
            self.resume_positions.remove(&key);
        }
        self.recent_files.retain(|p| p != &key);
        self.recent_files.insert(0, key);
        self.recent_files.truncate(20);
    }

    pub fn get_resume_position(&self, file: &Path) -> Option<f64> {
        let key = file.to_string_lossy().to_string();
        self.resume_positions.get(&key).copied()
    }
}
