use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportMode {
    /// Lossless stream copy (`ffmpeg -c copy`) — instant cut with no re-encoding
    LosslessCopy,
    /// Target file size in MB (auto-calculated bitrate for Discord / email limits)
    TargetSize,
    /// Manual resolution, quality preset, and FPS
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionPreset {
    Original,
    P2160,
    P1440,
    P1080,
    P720,
    P480,
    P360,
}

impl ResolutionPreset {
    pub const ALL: &'static [ResolutionPreset] = &[
        ResolutionPreset::Original,
        ResolutionPreset::P2160,
        ResolutionPreset::P1440,
        ResolutionPreset::P1080,
        ResolutionPreset::P720,
        ResolutionPreset::P480,
        ResolutionPreset::P360,
    ];

    pub fn short_label(self) -> &'static str {
        match self {
            ResolutionPreset::Original => "Oryg.",
            ResolutionPreset::P2160 => "4K",
            ResolutionPreset::P1440 => "1440p",
            ResolutionPreset::P1080 => "1080p",
            ResolutionPreset::P720 => "720p",
            ResolutionPreset::P480 => "480p",
            ResolutionPreset::P360 => "360p",
        }
    }

    pub fn height(self) -> Option<u32> {
        match self {
            ResolutionPreset::Original => None,
            ResolutionPreset::P2160 => Some(2160),
            ResolutionPreset::P1440 => Some(1440),
            ResolutionPreset::P1080 => Some(1080),
            ResolutionPreset::P720 => Some(720),
            ResolutionPreset::P480 => Some(480),
            ResolutionPreset::P360 => Some(360),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityPreset {
    High,
    Balanced,
    Small,
}

impl QualityPreset {
    pub fn label(self) -> &'static str {
        match self {
            QualityPreset::High => "Wysoka",
            QualityPreset::Balanced => "Zbalansowana",
            QualityPreset::Small => "Mały plik",
        }
    }

    /// Approximate CRF/CQ value for libx264 / h264_nvenc
    pub fn crf(self) -> u32 {
        match self {
            QualityPreset::High => 19,
            QualityPreset::Balanced => 23,
            QualityPreset::Small => 28,
        }
    }

    /// Rough bitrate estimate multiplier (kbps per 1080p-equivalent baseline)
    pub fn est_kbps(self, res: ResolutionPreset) -> f64 {
        let base = match res {
            ResolutionPreset::Original | ResolutionPreset::P1080 => 6000.0,
            ResolutionPreset::P2160 => 18000.0,
            ResolutionPreset::P1440 => 10000.0,
            ResolutionPreset::P720 => 3200.0,
            ResolutionPreset::P480 => 1500.0,
            ResolutionPreset::P360 => 800.0,
        };
        match self {
            QualityPreset::High => base * 1.4,
            QualityPreset::Balanced => base,
            QualityPreset::Small => base * 0.55,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FpsOption {
    Original,
    Fps60,
    Fps30,
}

impl FpsOption {
    pub fn rate(self) -> u32 {
        match self { Self::Fps30 => 30, Self::Fps60 | Self::Original => 60 }
    }

    pub fn label(self) -> &'static str {
        match self {
            FpsOption::Original => "Oryg.",
            FpsOption::Fps60 => "60 FPS",
            FpsOption::Fps30 => "30 FPS",
        }
    }
}

/// Calculates target video bitrate (kbps) to fit comfortably under `target_mb`
/// using safety factor 0.94 for MP4 container overhead.
pub fn calc_target_video_kbps(target_mb: f64, trim_duration_secs: f64, audio_kbps: f64) -> f64 {
    let dur = trim_duration_secs.max(0.1);
    ((target_mb * 8192.0 / dur) - audio_kbps).max(1.0)
}

pub fn target_resolution(kbps: f64) -> ResolutionPreset {
    if kbps < 1800.0 { ResolutionPreset::P480 }
    else if kbps <= 4000.0 { ResolutionPreset::P720 }
    else { ResolutionPreset::P1080 }
}

#[derive(Debug, Clone)]
pub struct ExportJob {
    pub input: PathBuf,
    pub output: PathBuf,
    pub start_sec: f64,
    pub end_sec: f64,
    pub mode: ExportMode,
    pub target_mb: f64,
    pub resolution: ResolutionPreset,
    pub quality: QualityPreset,
    pub fps: FpsOption,
    pub timeline: Option<(Vec<crate::editor::TimelineClip>, Vec<crate::editor::TimelineClip>)>,
}

fn timeline_filters(cmd: &mut Command, job: &ExportJob, encoder: &str, duration: f64) -> Result<(), String> {
    let fps = job.fps.rate();
    let (video, audio) = job.timeline.as_ref().ok_or("Brak osi czasu")?;
    if video.is_empty() { return Err("Eksport wymaga klipu wideo".into()); }
    let height = if job.mode == ExportMode::TargetSize {
        target_resolution(calc_target_video_kbps(job.target_mb, duration, if job.target_mb <= 10.0 {96.0} else {128.0})).height()
    } else { job.resolution.height() }.unwrap_or(1080);
    let width = ((height as f64 * 16.0 / 9.0 / 2.0).round() as u32) * 2;
    let mut filters = Vec::new();
    let mut audio_labels = Vec::new();
    for (i, clip) in video.iter().chain(audio.iter()).enumerate() {
        cmd.arg("-i").arg(&clip.path);
        let is_video = i < video.len();
        // Audio has its own timeline entries, including the original video's
        // soundtrack. Never implicitly trim or duplicate it with the video.
        if is_video { continue; }
        let mut probe = crate::media_tools::command("ffprobe");
        probe.args(["-v", "error", "-select_streams", "a:0", "-show_entries", "stream=index", "-of", "csv=p=0"]).arg(&clip.path);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; probe.creation_flags(0x0800_0000); }
        let has_audio = probe.output().map_err(|e| format!("Nie można uruchomić ffprobe: {e}"))?;
        if !has_audio.status.success() { return Err(format!("Nie można odczytać: {}", clip.path.display())); }
        if !clip.muted && !has_audio.stdout.is_empty() {
            let d = clip.duration();
            let fi = clip.fade_in.clamp(0.0, d);
            let fo = clip.fade_out.clamp(0.0, d);
            let delay = (clip.timeline_start.max(0.0) * 1000.0).round() as u64;
            let mut f = format!("[{i}:a:0]atrim=start={:.6}:end={:.6},asetpts=PTS-STARTPTS,aresample=48000,aformat=channel_layouts=stereo,volume={:.4}", clip.start_in_file, clip.end_in_file, clip.volume);
            if fi > 0.0 { f.push_str(&format!(",afade=t=in:st=0:d={fi:.6}")); }
            if fo > 0.0 { f.push_str(&format!(",afade=t=out:st={:.6}:d={fo:.6}", d-fo)); }
            f.push_str(&format!(",adelay={delay}:all=1[a{i}]"));
            filters.push(f);
            audio_labels.push(format!("[a{i}]"));
        }
    }
    // Select the highest visible video track for each interval.
    let mut boundaries=vec![0.0_f64,duration];
    for clip in video.iter().filter(|c| !c.video_hidden) {
        boundaries.push(clip.timeline_start.clamp(0.0,duration));
        boundaries.push(clip.timeline_end().clamp(0.0,duration));
    }
    boundaries.sort_by(f64::total_cmp);
    boundaries.dedup_by(|a,b| (*a-*b).abs()<0.000001);
    let mut segments: Vec<String>=Vec::new();
    for pair in boundaries.windows(2) {
        let (start,end)=(pair[0],pair[1]);
        let length=end-start;
        if length<0.000001 { continue; }
        let label=format!("seg{}",segments.len());
        let mid=(start+end)*0.5;
        if let Some((i,clip))=video.iter().enumerate().filter(|(_,c)|
            !c.video_hidden && mid>=c.timeline_start && mid<c.timeline_end()).last() {
            let offset=(start-clip.timeline_start).max(0.0);
            let mut fade=String::new();
            let fi=clip.video_fade_in.clamp(0.0,clip.duration());
            let fo=clip.video_fade_out.clamp(0.0,clip.duration());
            if fi>0.0 { fade.push_str(&format!(",fade=t=in:st=0:d={fi:.6}")); }
            if fo>0.0 { fade.push_str(&format!(",fade=t=out:st={:.6}:d={fo:.6}",clip.duration()-fo)); }
            filters.push(format!("[{i}:v:0]trim=start={:.6}:end={:.6},setpts=PTS-STARTPTS,scale={width}:{height}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={fps},format=yuv420p{fade},trim=start={offset:.6}:duration={length:.6},setpts=PTS-STARTPTS[{label}]",clip.start_in_file,clip.end_in_file));
        } else {
            filters.push(format!("color=c=black:s={width}x{height}:r={fps}:d={length:.6},format=yuv420p,setsar=1[{label}]"));
        }
        segments.push(format!("[{label}]"));
    }
    if segments.is_empty() { return Err("Brak obrazu na osi czasu".into()); }
    filters.push(format!("{}concat=n={}:v=1:a=0[vout]",segments.concat(),segments.len()));
    filters.push(format!("anullsrc=r=48000:cl=stereo,atrim=duration={duration:.6}[sil]"));
    filters.push(format!("[sil]{}amix=inputs={}:duration=first:normalize=0,alimiter=limit=0.95[aout]", audio_labels.concat(), audio_labels.len()+1));
    cmd.arg("-filter_complex").arg(filters.join(";")).args(["-map", "[vout]", "-map", "[aout]", "-c:v", encoder]);
    if job.mode == ExportMode::TargetSize {
        let ak = if job.target_mb <= 10.0 {96.0} else {128.0};
        let vk = calc_target_video_kbps(job.target_mb, duration, ak).round() as u32;
        cmd.args(["-b:v", &format!("{vk}k"), "-maxrate", &format!("{vk}k"), "-bufsize", &format!("{}k", vk*2), "-c:a", "aac", "-b:a", &format!("{}k", ak as u32)]);
    } else {
        let vk = job.quality.est_kbps(job.resolution).round() as u32;
        let maxrate = (vk as f64 * 1.25).round() as u32;
        let bufsize = vk * 2;
        if encoder == "h264_nvenc" {
            cmd.args([
                "-rc", "vbr",
                "-preset", "p5",
                "-spatial-aq", "1",
                "-temporal-aq", "1",
                "-b:v", &format!("{vk}k"),
                "-maxrate", &format!("{maxrate}k"),
                "-bufsize", &format!("{bufsize}k"),
            ]);
        } else {
            cmd.args([
                "-preset", "medium",
                "-b:v", &format!("{vk}k"),
                "-maxrate", &format!("{maxrate}k"),
                "-bufsize", &format!("{bufsize}k"),
            ]);
        }
        cmd.args(["-c:a", "aac", "-b:a", "160k"]);
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub enum ExportState {
    Idle,
    Running { progress: f32, encoder: String },
    Done { output: PathBuf },
    Failed(String),
    Cancelled,
}

pub struct ExportRunner {
    pub state: Arc<Mutex<ExportState>>,
    cancel_flag: Arc<AtomicBool>,
    child_pid: Arc<Mutex<Option<Child>>>,
}

impl Default for ExportRunner {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(ExportState::Idle)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            child_pid: Arc::new(Mutex::new(None)),
        }
    }
}

impl ExportRunner {
    pub fn current_state(&self) -> ExportState {
        self.state.lock().map(|s| s.clone()).unwrap_or(ExportState::Idle)
    }

    pub fn cancel(&self) {
        self.cancel_flag.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.child_pid.lock() {
            if let Some(ref mut child) = *guard {
                let _ = child.kill();
            }
        }
        if let Ok(mut s) = self.state.lock() {
            *s = ExportState::Cancelled;
        }
    }

    pub fn start(&self, job: ExportJob, ctx: egui::Context) {
        self.cancel_flag.store(false, Ordering::SeqCst);
        let state = self.state.clone();
        let cancel_flag = self.cancel_flag.clone();
        let child_slot = self.child_pid.clone();

        thread::spawn(move || {
            let duration = (job.end_sec - job.start_sec).max(0.1);

            let attempts: Vec<&str> = match job.mode {
                ExportMode::LosslessCopy => vec!["copy"],
                ExportMode::TargetSize | ExportMode::Manual => vec!["h264_nvenc", "libx264"],
            };

            let mut last_err = String::new();
            for encoder in attempts {
                if cancel_flag.load(Ordering::SeqCst) {
                    return;
                }
                if let Ok(mut s) = state.lock() {
                    *s = ExportState::Running {
                        progress: 0.0,
                        encoder: encoder.to_owned(),
                    };
                }
                ctx.request_repaint();

                let mut cmd = crate::media_tools::command("ffmpeg");
                cmd.arg("-y");
                if job.timeline.is_some() && job.mode != ExportMode::LosslessCopy {
                    if let Err(e) = timeline_filters(&mut cmd, &job, encoder, duration) {
                        last_err = e;
                        break;
                    }
                } else {
                cmd
                    .arg("-ss")
                    .arg(format!("{:.3}", job.start_sec))
                    .arg("-to")
                    .arg(format!("{:.3}", job.end_sec))
                    .arg("-i")
                    .arg(&job.input);

                match job.mode {
                    ExportMode::LosslessCopy => {
                        cmd.arg("-c").arg("copy");
                    }
                    ExportMode::TargetSize => {
                        let audio_kbps = if job.target_mb <= 10.0 { 96.0 } else { 128.0 };
                        let video_kbps = calc_target_video_kbps(job.target_mb, duration, audio_kbps);
                        let mut vf_parts = Vec::new();
                        if video_kbps < 750.0 {
                            vf_parts.push("scale=-2:480".to_owned());
                        } else if video_kbps < 1500.0 {
                            vf_parts.push("scale=-2:720".to_owned());
                        }
                        if !vf_parts.is_empty() {
                            cmd.arg("-vf").arg(vf_parts.join(","));
                        }
                        cmd.arg("-c:v")
                            .arg(encoder)
                            .arg("-b:v")
                            .arg(format!("{}k", video_kbps.round() as u32))
                            .arg("-maxrate")
                            .arg(format!("{}k", (video_kbps * 1.15).round() as u32))
                            .arg("-bufsize")
                            .arg(format!("{}k", (video_kbps * 2.0).round() as u32))
                            .arg("-c:a")
                            .arg("aac")
                            .arg("-b:a")
                            .arg(format!("{}k", audio_kbps as u32));
                    }
                    ExportMode::Manual => {
                        if let Some(h) = job.resolution.height() {
                            cmd.arg("-vf").arg(format!("scale=-2:{h}"));
                        }
                        match job.fps {
                            FpsOption::Original => {}
                            FpsOption::Fps60 => {
                                cmd.arg("-r").arg("60");
                            }
                            FpsOption::Fps30 => {
                                cmd.arg("-r").arg("30");
                            }
                        }
                        let crf = job.quality.crf();
                        cmd.arg("-c:v").arg(encoder);
                        if encoder == "h264_nvenc" {
                            cmd.arg("-cq").arg(crf.to_string());
                        } else {
                            cmd.arg("-crf").arg(crf.to_string()).arg("-preset").arg("veryfast");
                        }
                        cmd.arg("-c:a").arg("aac").arg("-b:a").arg("160k");
                    }
                }
                }

                if job.mode != ExportMode::LosslessCopy && job.fps != FpsOption::Original {
                    cmd.arg("-r").arg(job.fps.rate().to_string());
                }
                // Fast-start MP4 for instant playback on Discord & browsers
                cmd.arg("-movflags")
                    .arg("+faststart")
                    .arg(&job.output)
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped());

                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    // CREATE_NO_WINDOW: prevent empty CMD window flashing in the background
                    cmd.creation_flags(0x0800_0000);
                }

                let mut child = match cmd.spawn() {
                    Ok(c) => c,
                    Err(e) => {
                        last_err = format!("Nie można uruchomić ffmpeg: {e}");
                        break;
                    }
                };

                let stderr = child.stderr.take();
                if let Ok(mut slot) = child_slot.lock() {
                    *slot = Some(child);
                }

                if let Some(err_stream) = stderr {
                    let reader = BufReader::new(err_stream);
                    for bytes in reader.split(b'\r').map_while(Result::ok) {
                        let line = String::from_utf8_lossy(&bytes);
                        if cancel_flag.load(Ordering::SeqCst) {
                            break;
                        }
                        if let Some(t) = parse_ffmpeg_time(&line) {
                            let pct = (t / duration).clamp(0.0, 1.0) as f32;
                            if let Ok(mut s) = state.lock() {
                                *s = ExportState::Running {
                                    progress: pct,
                                    encoder: encoder.to_owned(),
                                };
                            }
                            ctx.request_repaint();
                        }
                    }
                }

                let exit_ok = if let Ok(mut slot) = child_slot.lock() {
                    slot.take()
                        .and_then(|mut c| c.wait().ok())
                        .map(|st| st.success())
                        .unwrap_or(false)
                } else {
                    false
                };

                if cancel_flag.load(Ordering::SeqCst) {
                    if let Ok(mut s) = state.lock() {
                        *s = ExportState::Cancelled;
                    }
                    ctx.request_repaint();
                    return;
                }

                if exit_ok {
                    if let Ok(mut s) = state.lock() {
                        *s = ExportState::Done {
                            output: job.output.clone(),
                        };
                    }
                    ctx.request_repaint();
                    return;
                } else {
                    last_err = format!("ffmpeg zakończył się błędem (enkoder: {encoder}).");
                }
            }

            if let Ok(mut s) = state.lock() {
                *s = ExportState::Failed(last_err);
            }
            ctx.request_repaint();
        });
    }
}

/// Opens Windows Explorer with the exported file highlighted.
pub fn reveal_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Parses `time=HH:MM:SS.ms` from an ffmpeg stderr status line.
fn parse_ffmpeg_time(line: &str) -> Option<f64> {
    let idx = line.find("time=")?;
    let rest = &line[idx + 5..];
    let token = rest.split_whitespace().next()?;
    let mut parts = token.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

#[cfg(test)]
mod timeline_tests {
    use super::*;
    use crate::editor::TimelineClip;

    #[test]
    fn export_keeps_audio_outside_trimmed_video() {
        let dir=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target")
            .join(format!("timeline-test-{}",std::process::id()));
        std::fs::create_dir_all(&dir).expect("create test directory");
        let input=dir.join("input.mp4");
        let output=dir.join("output.mp4");
        let mut generate=crate::media_tools::command("ffmpeg");
        generate.args(["-v","error","-y","-f","lavfi","-i","testsrc2=size=160x90:rate=30:duration=2",
            "-f","lavfi","-i","sine=frequency=440:duration=2","-c:v","libx264","-pix_fmt","yuv420p","-c:a","aac"])
            .arg(&input);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; generate.creation_flags(0x0800_0000); }
        assert!(generate.status().expect("run ffmpeg").success());
        let audio=TimelineClip::new(input.clone(),2.0,0.0);
        let mut video=audio.clone();
        video.start_in_file=0.5;
        video.end_in_file=1.5;
        video.timeline_start=0.5;
        let job=ExportJob { input, output:output.clone(), start_sec:0.0, end_sec:2.0,
            mode:ExportMode::Manual, target_mb:10.0, resolution:ResolutionPreset::P360,
            quality:QualityPreset::Balanced, fps:FpsOption::Fps60,
            timeline:Some((vec![video],vec![audio])) };
        let mut render=crate::media_tools::command("ffmpeg");
        render.args(["-v","error","-y","-filter_complex_threads","1"]);
        timeline_filters(&mut render,&job,"libx264",2.0).expect("build filters");
        render.arg(&output);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; render.creation_flags(0x0800_0000); }
        assert!(render.status().expect("render").success());
        let mut probe=crate::media_tools::command("ffprobe");
        probe.args(["-v","error","-show_entries","format=duration","-of","default=nw=1:nk=1"]).arg(&output);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; probe.creation_flags(0x0800_0000); }
        let info=probe.output().expect("probe");
        let duration=String::from_utf8_lossy(&info.stdout).trim().parse::<f64>().expect("duration");
        assert!((duration-2.0).abs()<0.15,"duration: {duration}");
        let mut rate_probe=crate::media_tools::command("ffprobe");
        rate_probe.args(["-v","error","-select_streams","v:0","-show_entries","stream=avg_frame_rate",
            "-of","default=nw=1:nk=1"]).arg(&output);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; rate_probe.creation_flags(0x0800_0000); }
        let rate=rate_probe.output().expect("probe frame rate");
        assert!(rate.status.success());
        assert_eq!(String::from_utf8_lossy(&rate.stdout).trim(),"60/1");
        let mut tail=crate::media_tools::command("ffmpeg");
        tail.args(["-ss","1.65","-i"]).arg(&output)
            .args(["-map","0:a:0","-af","volumedetect","-f","null","-"]);
        #[cfg(windows)] { use std::os::windows::process::CommandExt; tail.creation_flags(0x0800_0000); }
        let measured=tail.output().expect("measure audio");
        let log=String::from_utf8_lossy(&measured.stderr);
        assert!(measured.status.success(),"{log}");
        let level=log.lines().find(|line|line.contains("mean_volume:"))
            .and_then(|line|line.split("mean_volume:").nth(1))
            .and_then(|s|s.split_whitespace().next())
            .and_then(|s|s.parse::<f64>().ok()).expect("audio level");
        assert!(level > -60.0,"audio after video is silent: {level} dB");
        let _=std::fs::remove_file(output);
        let _=std::fs::remove_file(&job.input);
        let _=std::fs::remove_dir(dir);
    }
}
