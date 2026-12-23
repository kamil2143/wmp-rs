use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

const W: usize = 96;
const H: usize = 54;
const COUNT: usize = 20;

#[derive(Default)]
pub struct Thumbnails {
    entries: Arc<Mutex<HashMap<PathBuf, Option<Vec<egui::ColorImage>>>>>,
    textures: HashMap<PathBuf, Vec<egui::TextureHandle>>,
}

impl Thumbnails {
    pub fn get(&mut self, path: &Path, duration: f64, ctx: &egui::Context) -> Option<&[egui::TextureHandle]> {
        if !self.textures.contains_key(path) {
            let mut entries = self.entries.lock().ok()?;
            if let Some(Some(images)) = entries.get_mut(path) {
                if images.is_empty() { return None; }
                let images = std::mem::take(images);
                let textures = images.into_iter().map(|image| ctx.load_texture(
                    "timeline thumbnail", image, egui::TextureOptions::LINEAR)).collect();
                self.textures.insert(path.to_owned(), textures);
            } else if !entries.contains_key(path) {
                entries.insert(path.to_owned(), None);
                let path = path.to_owned();
                let entries = self.entries.clone();
                let ctx = ctx.clone();
                std::thread::spawn(move || {
                    let images = extract(&path, duration).unwrap_or_default();
                    if let Ok(mut map) = entries.lock() { map.insert(path, Some(images)); }
                    ctx.request_repaint();
                });
            }
        }
        self.textures.get(path).map(Vec::as_slice)
    }
}

fn extract(path: &Path, duration: f64) -> Option<Vec<egui::ColorImage>> {
    if !duration.is_finite() || duration <= 0.0 { return None; }
    let mut cmd = crate::media_tools::command("ffmpeg");
    let filter = format!("fps={:.8},scale={W}:{H}", COUNT as f64 / duration);
    cmd.args(["-v","error","-nostdin","-i"]).arg(path)
        .args(["-an","-vf",&filter,"-frames:v",&COUNT.to_string(),"-f","rawvideo","-pix_fmt","rgb24","-"])
        .stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd.output().ok()?;
    if !output.status.success() { return None; }
    Some(output.stdout.chunks_exact(W*H*3).map(|rgb| egui::ColorImage::from_rgb([W,H],rgb)).collect())
}
