use super::ffi::*;
use std::ffi::{c_int, c_void, CStr, CString};
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct MediaInfo {
    pub video_codec: String,
    pub audio_codec: String,
    pub width: i64,
    pub height: i64,
    pub fps: f64,
    pub bitrate_kbps: f64,
    pub title: String,
}

/// Safe, high-level wrapper around `libmpv` (`mpv-2.dll`).
/// Configured for ultra-low latency hardware decoding (`hwdec=auto-safe`)
/// and OpenGL texture/framebuffer rendering (`vo=libmpv`).
pub struct MpvPlayer {
    pub api: Arc<MpvApi>,
    pub handle: *mut MpvHandle,
}

unsafe impl Send for MpvPlayer {}
unsafe impl Sync for MpvPlayer {}

impl MpvPlayer {
    pub fn new() -> Result<Self, String> {
        let api = Arc::new(MpvApi::load()?);

        let handle = unsafe { (api.create)() };
        if handle.is_null() {
            return Err("mpv_create() zwróciło null".to_owned());
        }

        let player = Self { api, handle };

        // Configure mpv for minimal CPU/GPU/RAM overhead
        player.set_option("vo", "libmpv")?;
        // Retain the final frame and a seekable file at EOF for replay.
        player.set_option("keep-open", "yes")?;
        player.set_option("hwdec", "auto-safe")?;
        player.set_option("hwdec-codecs", "all")?;
        player.set_option("framedrop", "vo")?;
        player.set_option("profile", "fast")?;
        player.set_option("gpu-context", "auto")?;
        player.set_option("opengl-pbo", "no")?;
        player.set_option("scale", "bilinear")?;
        player.set_option("dscale", "bilinear")?;
        player.set_option("cscale", "bilinear")?;
        player.set_option("dither-depth", "no")?;
        player.set_option("deband", "no")?;
        player.set_option("interpolation", "no")?;
        player.set_option("video-sync", "audio")?;
        // Disable built-in Lua scripts, config files & unnecessary subsystems BEFORE mpv_initialize()
        player.set_option("config", "no")?;
        player.set_option("load-scripts", "no")?;
        player.set_option("osc", "no")?;
        player.set_option("osd-level", "0")?;
        player.set_option("ytdl", "no")?;
        player.set_option("sub-auto", "no")?;
        player.set_option("load-stats-overlay", "no")?;

        // Demuxer cache & audio buffer sized smoothly for high-bitrate 4K playback
        player.set_option("cache", "no")?;
        player.set_option("demuxer-max-bytes", "64MiB")?;
        player.set_option("demuxer-max-back-bytes", "16MiB")?;
        player.set_option("vd-lavc-dr", "yes")?;
        player.set_option("vd-lavc-threads", "0")?;
        player.set_option("audio-buffer", "0.1")?;
        player.set_option("hr-seek", "no")?;
        player.set_option("hr-seek-framedrop", "yes")?;
        player.set_option("input-default-bindings", "no")?;
        player.set_option("input-vo-keyboard", "no")?;
        player.set_option("audio-display", "no")?;
        player.set_option("volume-max", "200")?;

        let rc = unsafe { (player.api.initialize)(player.handle) };
        if rc < 0 {
            return Err(format!("mpv_initialize failed: {}", player.api.err_str(rc)));
        }

        Ok(player)
    }

    pub fn set_option(&self, name: &str, value: &str) -> Result<(), String> {
        let c_name = CString::new(name).map_err(|e| e.to_string())?;
        let c_val = CString::new(value).map_err(|e| e.to_string())?;
        let rc = unsafe { (self.api.set_option_string)(self.handle, c_name.as_ptr(), c_val.as_ptr()) };
        if rc < 0 {
            Err(format!("set_option({name}={value}) failed: {}", self.api.err_str(rc)))
        } else {
            Ok(())
        }
    }

    pub fn load_file(&self, path: &Path) -> Result<(), String> {
        let path_str = path.to_string_lossy();
        self.command(&["loadfile", &path_str, "replace"])?;
        self.set_paused(false);
        Ok(())
    }

    pub fn add_subtitle_file(&self, path: &Path) -> Result<(), String> {
        let path_str = path.to_string_lossy();
        self.command(&["sub-add", &path_str, "select"])
    }

    pub fn set_sub_delay(&self, seconds: f64) {
        self.set_double("sub-delay", seconds);
    }

    pub fn cycle_audio_track(&self) {
        let _ = self.command(&["cycle", "audio"]);
    }

    pub fn cycle_sub_track(&self) {
        let _ = self.command(&["cycle", "sub"]);
    }

    /// Applies a 5-band graphic equalizer via mpv's `af` lavfi filter.
    /// `gains` are in dB (-12.0..=12.0) for [60Hz, 230Hz, 910Hz, 3.6kHz, 14kHz].
    pub fn apply_equalizer(&self, gains: [f32; 5]) {
        let freqs = [60, 230, 910, 3600, 14000];
        let all_zero = gains.iter().all(|g| g.abs() < 0.05);
        if all_zero {
            let _ = self.command(&["af", "clr", ""]);
            return;
        }
        let filters: Vec<String> = freqs
            .iter()
            .zip(gains.iter())
            .map(|(f, g)| format!("equalizer=f={f}:t=q:w=1.2:g={g:.1}"))
            .collect();
        let af_str = format!("lavfi=[{}]", filters.join(","));
        let _ = self.command(&["af", "set", &af_str]);
    }

    pub fn media_info(&self) -> MediaInfo {
        MediaInfo {
            video_codec: self.get_string("video-codec").unwrap_or_else(|| "Brak".to_owned()),
            audio_codec: self.get_string("audio-codec-name").unwrap_or_else(|| "Brak".to_owned()),
            width: self.get_int64("width").unwrap_or(0),
            height: self.get_int64("height").unwrap_or(0),
            fps: self.get_double("container-fps").unwrap_or(0.0),
            bitrate_kbps: self.get_double("video-bitrate").unwrap_or(0.0) / 1000.0,
            title: self.media_title().unwrap_or_default(),
        }
    }

    pub fn command(&self, args: &[&str]) -> Result<(), String> {
        let c_args: Vec<CString> = args
            .iter()
            .map(|s| CString::new(*s).map_err(|e| e.to_string()))
            .collect::<Result<_, _>>()?;
        let mut ptrs: Vec<*const std::ffi::c_char> = c_args.iter().map(|s| s.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        let rc = unsafe { (self.api.command)(self.handle, ptrs.as_ptr()) };
        if rc < 0 {
            Err(format!("mpv command {:?} failed: {}", args, self.api.err_str(rc)))
        } else {
            Ok(())
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.set_flag("pause", paused);
    }

    pub fn toggle_pause(&self) {
        if self.eof_reached() {
            self.seek_absolute(0.0);
            self.set_paused(false);
            return;
        }
        let paused = self.get_flag("pause").unwrap_or(true);
        self.set_flag("pause", !paused);
    }

    pub fn is_paused(&self) -> bool {
        self.get_flag("pause").unwrap_or(true)
    }

    pub fn seek_absolute(&self, seconds: f64) {
        let s = format!("{:.3}", seconds.max(0.0));
        let _ = self.command(&["seek", &s, "absolute+exact"]);
    }

    pub fn seek_keyframe(&self, seconds: f64) {
        let s = format!("{:.3}", seconds.max(0.0));
        let _ = self.command(&["seek", &s, "absolute+keyframes"]);
    }

    pub fn seek_relative(&self, seconds: f64) {
        let s = format!("{seconds:.3}");
        let _ = self.command(&["seek", &s, "relative"]);
    }

    pub fn set_volume(&self, vol: f64) {
        self.set_double("volume", vol.clamp(0.0, 200.0));
    }

    pub fn get_volume(&self) -> f64 {
        self.get_double("volume").unwrap_or(100.0)
    }

    pub fn set_muted(&self, muted: bool) {
        self.set_flag("mute", muted);
    }

    pub fn is_muted(&self) -> bool {
        self.get_flag("mute").unwrap_or(false)
    }

    pub fn set_speed(&self, speed: f64) {
        self.set_double("speed", speed.clamp(0.25, 2.0));
    }

    pub fn time_pos(&self) -> f64 {
        self.get_double("time-pos").filter(|v|v.is_finite() && *v>=0.0)
            .or_else(||self.get_double("playback-time").filter(|v|v.is_finite() && *v>=0.0)).unwrap_or(0.0)
    }

    pub fn duration(&self) -> f64 {
        self.get_double("duration").filter(|v|v.is_finite() && *v>0.0).unwrap_or(0.0)
    }

    pub fn media_title(&self) -> Option<String> {
        self.get_string("media-title")
    }

    pub fn eof_reached(&self) -> bool {
        self.get_flag("eof-reached").unwrap_or(false)
    }

    pub fn get_flag(&self, name: &str) -> Option<bool> {
        let c_name = CString::new(name).ok()?;
        let mut val: c_int = 0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_FLAG,
                &mut val as *mut c_int as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(val != 0)
        } else {
            None
        }
    }

    pub fn set_flag(&self, name: &str, value: bool) {
        if let Ok(c_name) = CString::new(name) {
            let mut val: c_int = if value { 1 } else { 0 };
            unsafe {
                (self.api.set_property)(
                    self.handle,
                    c_name.as_ptr(),
                    MPV_FORMAT_FLAG,
                    &mut val as *mut c_int as *mut c_void,
                );
            }
        }
    }

    pub fn get_int64(&self, name: &str) -> Option<i64> {
        let c_name = CString::new(name).ok()?;
        let mut val: i64 = 0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_INT64,
                &mut val as *mut i64 as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(val)
        } else {
            None
        }
    }

    pub fn get_double(&self, name: &str) -> Option<f64> {
        let c_name = CString::new(name).ok()?;
        let mut val: f64 = 0.0;
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_DOUBLE,
                &mut val as *mut f64 as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(val)
        } else {
            None
        }
    }

    pub fn set_double(&self, name: &str, value: f64) {
        if let Ok(c_name) = CString::new(name) {
            let mut val = value;
            unsafe {
                (self.api.set_property)(
                    self.handle,
                    c_name.as_ptr(),
                    MPV_FORMAT_DOUBLE,
                    &mut val as *mut f64 as *mut c_void,
                );
            }
        }
    }

    pub fn get_string(&self, name: &str) -> Option<String> {
        let c_name = CString::new(name).ok()?;
        let mut ptr: *mut std::ffi::c_char = std::ptr::null_mut();
        let rc = unsafe {
            (self.api.get_property)(
                self.handle,
                c_name.as_ptr(),
                MPV_FORMAT_STRING,
                &mut ptr as *mut *mut std::ffi::c_char as *mut c_void,
            )
        };
        if rc >= 0 && !ptr.is_null() {
            let s = unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() };
            unsafe { (self.api.free)(ptr as *mut c_void) };
            Some(s)
        } else {
            None
        }
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                (self.api.terminate_destroy)(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Requires mpv-2.dll and WMP_TEST_AUDIO pointing to a local audio file"]
    fn audio_clock_advances_without_video() {
        let path=std::env::var_os("WMP_TEST_AUDIO").expect("WMP_TEST_AUDIO");
        let player=MpvPlayer::new().expect("initialize mpv");
        player.command(&["set","vid","no"]).expect("disable video");
        player.command(&["set","ao","null"]).expect("select null audio output");
        player.load_file(Path::new(&path)).expect("load audio");
        let deadline=std::time::Instant::now()+std::time::Duration::from_secs(8);
        while std::time::Instant::now()<deadline {
            if player.duration()>0.0 && player.time_pos()>0.2 {return;}
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("Audio clock did not advance: duration={}, position={}",player.duration(),player.time_pos());
    }
}