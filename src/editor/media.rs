use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct MediaDurations(Arc<Mutex<HashMap<PathBuf, Option<f64>>>>);

impl MediaDurations {
    pub fn get(&self, path: &Path, ctx: &egui::Context) -> Option<f64> {
        let mut map = self.0.lock().ok()?;
        if let Some(value) = map.get(path) { return *value; }
        map.insert(path.to_owned(), None);
        let path = path.to_owned();
        let cache = self.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut cmd = crate::media_tools::command("ffprobe");
            cmd.args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"]).arg(&path);
            #[cfg(windows)] {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x0800_0000);
            }
            let duration = cmd.output().ok().filter(|o| o.status.success())
                .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v >= 0.1);
            if let Ok(mut map) = cache.lock() { map.insert(path, duration); }
            ctx.request_repaint();
        });
        None
    }
}
