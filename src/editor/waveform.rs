use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

const RATE: u64 = 8_000;
const PEAKS: usize = 320;

pub struct Waveform {
    pub peaks: Vec<f32>,
    pub duration: f64,
}

#[derive(Default)]
pub struct WaveformCache {
    // None marks a pending or failed extraction.
    entries: Arc<Mutex<HashMap<PathBuf, Option<Arc<Waveform>>>>>,
}

impl WaveformCache {
    pub fn get(&self, path: &Path, ctx: &egui::Context) -> Option<Arc<Waveform>> {
        let mut entries = self.entries.lock().ok()?;
        if let Some(value) = entries.get(path) {
            return value.clone();
        }
        entries.insert(path.to_owned(), None);
        let path = path.to_owned();
        let entries = self.entries.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let waveform = extract(&path).map(Arc::new);
            if let Ok(mut map) = entries.lock() {
                map.insert(path, waveform);
            }
            ctx.request_repaint();
        });
        None
    }
}

// Keep at most twice the final number of bins while decoding. Merge adjacent
// bins as the stream grows, so memory stays bounded even for long recordings.
fn extract(path: &Path) -> Option<Waveform> {
    let mut cmd = crate::media_tools::command("ffmpeg");
    cmd.args(["-v", "error", "-nostdin", "-i"]).arg(path)
        .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().ok()?;
    let Some(mut stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    };
    let mut bins: Vec<f32> = Vec::with_capacity(PEAKS * 2);
    let mut block = 256_u64;
    let mut count = 0_u64;
    let mut total = 0_u64;
    let mut peak = 0.0_f32;
    let mut low = None;
    let mut buf = [0_u8; 16384];
    let mut ok = true;
    loop {
        let n = match stdout.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(_) => { ok = false; break; }
        };
        for &byte in &buf[..n] {
            if let Some(lo) = low.take() {
                let sample = i16::from_le_bytes([lo, byte]);
                peak = peak.max((sample as f32 / 32768.0).abs());
                count += 1;
                total += 1;
                if count == block {
                    bins.push(peak);
                    count = 0;
                    peak = 0.0;
                    if bins.len() == PEAKS * 2 {
                        for i in 0..PEAKS {
                            bins[i] = bins[2*i].max(bins[2*i+1]);
                        }
                        bins.truncate(PEAKS);
                        block *= 2;
                    }
                }
            } else {
                low = Some(byte);
            }
        }
    }
    drop(stdout);
    if !ok { let _ = child.kill(); }
    if !child.wait().ok()?.success() || !ok || total == 0 { return None; }
    if count > 0 { bins.push(peak); }
    let n = PEAKS.min(bins.len());
    let mut peaks = vec![0.0_f32; n];
    for (i, p) in bins.into_iter().enumerate() {
        let sample_pos = (i as u64 * block).min(total - 1);
        let idx = ((sample_pos as u128 * n as u128) / total as u128) as usize;
        peaks[idx] = peaks[idx].max(p);
    }
    Some(Waveform { peaks, duration: total as f64 / RATE as f64 })
}
