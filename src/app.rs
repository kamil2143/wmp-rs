use crate::editor::EditorState;
use crate::library::{Library, LibraryTab};
use crate::export::{
    ExportJob, ExportMode, ExportRunner, FpsOption, QualityPreset, ResolutionPreset,
};
use crate::mpv::{MpvGlRenderer, MpvPlayer};
use crate::settings::{AppSettings, RepeatMode};
use crate::theme::{app_icon, fonts, FluentTheme};
use crate::ui::audio_view::{is_audio_file, show_audio_view};
use crate::ui::artwork::Artwork;
use crate::ui::controls::{show_controls, ControlsState};
use crate::ui::editor_view::show_editor_view;
use crate::ui::export_panel::{show_export_panel, ExportPanelState};

use crate::ui::titlebar::show_titlebar;
use crate::win11::dwm::apply_win11_effects;
use egui::{Align2, Color32, FontId, Key, Rect, Sense, Stroke, Vec2, ViewportCommand, WindowLevel};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

const IDLE_HIDE_SECS: f32 = 2.0;
const SPEED_PRESETS: &[f64] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

fn is_supported_media(path: &std::path::Path) -> bool {
    let ext=path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase();
    matches!(ext.as_str(),"mp4"|"mkv"|"avi"|"mov"|"webm"|"wmv"|"m4v"|"ts"|"flv"|
        "mp3"|"flac"|"wav"|"ogg"|"m4a"|"aac"|"opus"|"wma")
}

/// Independent queues. Dereferencing exposes only the currently selected media type.
#[derive(Default)]
struct PlaybackQueues {
    audio_queue: Vec<PathBuf>,
    video_queue: Vec<PathBuf>,
    audio_active: bool,
}

impl PlaybackQueues {
    fn start(&mut self, paths: Vec<PathBuf>) {
        let Some(first) = paths.first() else { return };
        self.audio_active = is_audio_file(first);
        let audio = self.audio_active;
        let entries = paths.into_iter().filter(|p| is_supported_media(p) && is_audio_file(p) == audio).collect();
        if audio { self.audio_queue = entries; } else { self.video_queue = entries; }
    }

    fn accepts(&self, path: &std::path::Path) -> bool {
        is_supported_media(path) && is_audio_file(path) == self.audio_active
    }
}

impl std::ops::Deref for PlaybackQueues {
    type Target = Vec<PathBuf>;
    fn deref(&self) -> &Self::Target {
        if self.audio_active { &self.audio_queue } else { &self.video_queue }
    }
}

impl std::ops::DerefMut for PlaybackQueues {
    fn deref_mut(&mut self) -> &mut Self::Target {
        if self.audio_active { &mut self.audio_queue } else { &mut self.video_queue }
    }
}

#[cfg(test)]
mod playback_queue_tests {
    use super::*;

    #[test]
    fn opening_replaces_only_the_selected_queue() {
        let mut queues = PlaybackQueues::default();
        queues.start(vec![PathBuf::from("a.mp3"), PathBuf::from("b.mp3")]);
        queues.start(vec![PathBuf::from("movie.mp4")]);
        assert_eq!(queues.len(), 1);
        assert!(!queues.accepts(std::path::Path::new("song.mp3")));
        queues.start(vec![PathBuf::from("new.flac")]);
        assert_eq!(&*queues, &[PathBuf::from("new.flac")]);
        assert_eq!(queues.video_queue, vec![PathBuf::from("movie.mp4")]);
    }

    #[test]
    fn mixed_selection_keeps_only_the_first_media_type() {
        let mut queues = PlaybackQueues::default();
        queues.start(vec![PathBuf::from("a.mp3"), PathBuf::from("movie.mkv"), PathBuf::from("b.wav")]);
        assert_eq!(&*queues, &[PathBuf::from("a.mp3"), PathBuf::from("b.wav")]);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppMode {
    Player,
    Editor,
    Library,
}

#[derive(Default)]
struct EditorAudioTrack {
    player: Option<MpvPlayer>,
    path: Option<PathBuf>,
    unavailable: bool,
    pending_seek: bool,
}

impl EditorAudioTrack {
    fn sync(&mut self, clip: Option<&crate::editor::TimelineClip>, time: f64, paused: bool, volume: f64, muted: bool) {
        let Some(c) = clip else {
            if let Some(p) = &self.player { if !p.is_paused() { p.set_paused(true); } }
            return;
        };
        if self.player.is_none() && !self.unavailable {
            match MpvPlayer::new() {
                Ok(p) => { let _ = p.command(&["set", "vid", "no"]); self.player=Some(p); }
                Err(_) => self.unavailable=true,
            }
        }
        let Some(p)=&self.player else { return };
        if self.path.as_ref()!=Some(&c.path) {
            if p.load_file(&c.path).is_ok() {
                p.set_paused(true);
                self.path=Some(c.path.clone());
                self.pending_seek=true;
            }
            return;
        }
        if p.get_string("path").as_deref()!=c.path.to_str() || p.duration()<=0.0 { return; }
        let elapsed=(time-c.timeline_start).clamp(0.0,c.duration());
        let source=c.start_in_file+elapsed;
        if self.pending_seek || (p.time_pos()-source).abs() > if paused {0.04} else {0.18} {
            p.seek_absolute(source);
            self.pending_seek=false;
        }
        let fi=if c.fade_in>0.0 {(elapsed/c.fade_in).clamp(0.0,1.0)} else {1.0};
        let fo=if c.fade_out>0.0 {((c.duration()-elapsed)/c.fade_out).clamp(0.0,1.0)} else {1.0};
        let gain=if c.muted {0.0} else {c.volume as f64 * fi.min(fo)};
        let v=(volume*gain).clamp(0.0,200.0);
        if (p.get_volume()-v).abs()>0.5 { p.set_double("volume",v); }
        if p.is_muted()!=muted { p.set_muted(muted); }
        if p.is_paused()!=paused { p.set_paused(paused); }
    }
}

pub struct WmpApp {
    theme: FluentTheme,
    icons_loaded: bool,
    // Drop order matters: `gl_renderer` MUST be dropped before `player`
    // so `mpv_render_context_free()` runs before `mpv_terminate_destroy()`.
    gl_renderer: Option<Arc<MpvGlRenderer>>,
    player: Option<Arc<MpvPlayer>>,
    egui_ctx: egui::Context,
    gl_available: bool,
    mpv_error: Option<String>,

    // Settings & persistent state
    settings: AppSettings,

    // Playback queue & view state
    app_mode: AppMode,
    editor: EditorState,
    library: Library,
    queue: PlaybackQueues,
    current_index: Option<usize>,
    current_file: Option<PathBuf>,
    eof_handled: bool,
    is_fullscreen: bool,
    is_mini_player: bool,
    trim_mode: bool,
    show_queue: bool,
    show_eq: bool,
    show_info: bool,
    artwork: Artwork,
    pinned: bool,

    // EQ & subtitles
    eq_bands: [f32; 5],
    sub_delay: f64,

    // Trim & Export state
    trim_in: f64,
    trim_out: f64,
    export_mode: ExportMode,
    export_target_mb: f64,
    export_resolution: ResolutionPreset,
    export_quality: QualityPreset,
    export_fps: FpsOption,
    export_output: Option<PathBuf>,
    export_runner: ExportRunner,

    // Resume position pending seek (applied once duration > 0)
    pending_resume_seek: Option<f64>,
    editor_preview_path: Option<PathBuf>,
    editor_pending_seek: Option<(f64, bool)>,
    editor_scrub_target: Option<(PathBuf, f64, f64)>,
    last_scrub_seek: Option<Instant>,
    editor_source_audio: EditorAudioTrack,
    editor_audio: EditorAudioTrack,
    editor_extra_audio: Vec<EditorAudioTrack>,
    editor_play_started: Option<(Instant, f64)>,
    editor_preview_clip: Option<usize>,
    editor_audio_restore: Option<(f64, bool)>,
    editor_speed_restore: Option<f64>,

    // UI overlay fade-out state
    last_activity: Instant,
    overlay_alpha: f32,
    is_drag_hovering: bool,
    loading_since: Option<Instant>,
    shown: bool,
}

impl WmpApp {
    fn close_now(&mut self) {
        if let Some(ref player) = self.player {
            player.set_muted(true);
            player.set_paused(true);
        }
        self.save_current_position();
        self.settings.saved_queue = self
            .queue
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect();
        self.settings.library_folders = Some(
            self.library
                .folders
                .iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect(),
        );
        self.settings.save();
        if !matches!(
            self.export_runner.current_state(),
            crate::export::ExportState::Running { .. }
        ) {
            std::process::exit(0);
        }
    }
    fn ensure_video_renderer(&mut self) {
        if self.gl_renderer.is_some() || !self.gl_available { return; }
        if let Some(player) = &self.player {
            match MpvGlRenderer::new(player, self.egui_ctx.clone()) {
                Ok(renderer) => self.gl_renderer = Some(Arc::new(renderer)),
                Err(error) => self.mpv_error = Some(error),
            }
        }
    }

    fn enter_player(&mut self) {
        if self.app_mode==AppMode::Library {self.library.clear_thumbnails();}
        self.app_mode=AppMode::Player;
        if let Some(p)=&self.player {
            let audio=self.current_file.as_ref().map(|p|is_audio_file(p)).unwrap_or(false);
            let _=p.command(&["set","vid",if audio {"no"} else {"auto"}]);
        }
    }

    fn enter_library(&mut self) {
        self.app_mode=AppMode::Library;
        self.show_queue=false;
        self.library.clear_thumbnails();
        if let Some(p)=&self.player {let _=p.command(&["set","vid","no"]);}
    }

    fn toggle_pin(&mut self, ctx: &egui::Context) {
        self.pinned=!self.pinned;
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.pinned {WindowLevel::AlwaysOnTop} else {WindowLevel::Normal}));
    }

    fn screenshot(&self) {
        let Some(p)=&self.player else {return};
        if self.current_file.as_ref().map(|p|is_audio_file(p)).unwrap_or(true) {return;}
        let Some(home)=std::env::var_os("USERPROFILE") else {return};
        let dir=PathBuf::from(home).join("Pictures");
        if std::fs::create_dir_all(&dir).is_err() {return;}
        let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
        let path=dir.join(format!("wmp-{stamp}.png"));
        let _=p.command(&["screenshot-to-file",&path.to_string_lossy(),"video"]);
    }

    fn sync_editor_audio(&mut self) {
        let (volume,muted)=self.editor_audio_restore.unwrap_or((100.0,false));
        let t=self.editor.playhead;
        let paused=self.editor_play_started.is_none();
        let source=self.editor.source_audio_clips.iter().find(|c| t>=c.timeline_start && t<c.timeline_end());
        let audio=self.editor.audio_clips.iter().find(|c| t>=c.timeline_start && t<c.timeline_end());
        self.editor_source_audio.sync(source,t,paused,volume,muted || self.editor.muted_tracks[1]);
        self.editor_audio.sync(audio,t,paused,volume,muted || self.editor.muted_tracks[2]);
        self.editor_extra_audio.resize_with(self.editor.extra_audio.len(),EditorAudioTrack::default);
        for (i,track) in self.editor_extra_audio.iter_mut().enumerate() {
            let clip=self.editor.extra_audio[i].iter().find(|c|!c.video_on_track && t>=c.timeline_start && t<c.timeline_end());
            track.sync(clip,t,paused,volume,muted || self.editor.extra_muted[i]);
        }
    }

    fn scrub_editor_source(&mut self, path: PathBuf, source: f64, time: f64, exact: bool) {
        let Some(player) = self.player.as_ref() else { return };
        self.editor_play_started=None;
        self.editor_preview_clip=None;
        player.set_paused(true);
        self.editor.playhead = time.clamp(0.0, self.editor.timeline_extent.max(self.editor.total_duration()));
        if self.editor_preview_path.as_ref() != Some(&path)
            && player.get_string("path").as_deref() == path.to_str() {
            self.editor_preview_path=Some(path.clone());
        }
        if self.editor_preview_path.as_ref() != Some(&path) {
            if player.load_file(&path).is_ok() {
                player.set_paused(true);
                self.editor_preview_path = Some(path);
                self.editor_pending_seek = Some((source, true));
            }
        } else if self.editor_pending_seek.is_some() {
            self.editor_pending_seek = Some((source, true));
        } else {
            if exact { player.seek_absolute(source); } else { player.seek_keyframe(source); }
        }
    }

    fn seek_editor(&mut self, time: f64, paused: bool) {
        let time=time.clamp(0.0,if paused {self.editor.timeline_extent.max(self.editor.total_duration())} else {self.editor.total_duration()});
        self.editor.playhead=time;
        self.editor_play_started=if paused {None} else {Some((Instant::now(),time))};
        let Some(player)=self.player.as_ref() else { return };
        let current=self.editor.video_at(time)
            .or_else(|| self.editor.video_at((time-0.00001).max(0.0)).filter(|(_,c)|(time-c.timeline_end()).abs()<0.001));
        let Some((index,clip))=current else {
            self.editor_preview_clip=None;
            self.editor_pending_seek=None;
            player.set_paused(true);
            return;
        };
        let source=(clip.start_in_file+time-clip.timeline_start).clamp(clip.start_in_file,clip.end_in_file);
        let changed=self.editor_preview_clip!=Some(index);
        self.editor_preview_clip=Some(index);
        if self.editor_preview_path.as_ref()!=Some(&clip.path)
            && player.get_string("path").as_deref() == clip.path.to_str() {
            self.editor_preview_path=Some(clip.path.clone());
        }
        if self.editor_preview_path.as_ref()!=Some(&clip.path) {
            if player.load_file(&clip.path).is_ok() {
                player.set_muted(true);
                player.set_paused(true);
                self.editor_preview_path=Some(clip.path.clone());
                self.editor_pending_seek=Some((source,paused));
                self.editor_play_started=None;
            }
        } else if self.editor_pending_seek.is_some() {
            self.editor_pending_seek=Some((source,paused));
            self.editor_play_started=None;
        } else {
            if changed || (player.time_pos()-source).abs()>0.02 || player.eof_reached() { player.seek_absolute(source); }
            player.set_muted(true);
            player.set_paused(paused);
        }
    }

    fn toggle_editor_play(&mut self) {
        if self.editor_play_started.is_some() {
            let t=self.editor.playhead;
            self.seek_editor(t,true);
        } else {
            let t=if self.editor.playhead>=self.editor.total_duration()-0.04 {0.0} else {self.editor.playhead};
            self.seek_editor(t,false);
        }
    }

    pub fn new(cc: &eframe::CreationContext<'_>, initial_file: Option<PathBuf>) -> Self {
        let icons_loaded = fonts::install_windows_fonts(&cc.egui_ctx);
        let theme = FluentTheme::default();
        theme.apply(&cc.egui_ctx);

        // Apply Windows 11 Mica/Acrylic, rounded corners, immersive dark mode
        apply_win11_effects(cc);

        let settings = AppSettings::load();

        // Audio does not need an mpv OpenGL render context.
        let mut mpv_error = None;
        let player = match MpvPlayer::new() {
            Ok(p) => {
                p.set_volume(settings.volume);
                p.set_speed(settings.speed);
                Some(Arc::new(p))
            }
            Err(e) => {
                mpv_error = Some(e);
                None
            }
        };

        let folders=settings.library_folders.as_ref().map(|v|v.iter().map(PathBuf::from).collect())
            .unwrap_or_else(crate::library::default_folders);
        let mut app = Self {
            theme,
            icons_loaded,
            player,
            gl_renderer: None,
            mpv_error,
            egui_ctx: cc.egui_ctx.clone(),
            gl_available: cc.gl.is_some(),
            settings,
            app_mode: AppMode::Library,
            editor: EditorState::default(),
            library: Library::new(folders),
            queue: PlaybackQueues::default(),
            current_index: None,
            current_file: None,
            eof_handled: false,
            is_fullscreen: false,
            is_mini_player: false,
            trim_mode: false,
            show_queue: false,
            show_eq: false,
            show_info: false,
            artwork: Artwork::default(),
            pinned: false,
            eq_bands: [0.0; 5],
            sub_delay: 0.0,
            trim_in: 0.0,
            trim_out: 0.0,
            export_mode: ExportMode::LosslessCopy,
            export_target_mb: 10.0,
            export_resolution: ResolutionPreset::Original,
            export_quality: QualityPreset::Balanced,
            export_fps: FpsOption::Fps60,
            export_output: None,
            export_runner: ExportRunner::default(),
            pending_resume_seek: None,
            editor_preview_path: None,
            editor_pending_seek: None,
            editor_scrub_target: None,
            last_scrub_seek: None,
            editor_source_audio: EditorAudioTrack::default(),
            editor_audio: EditorAudioTrack::default(),
            editor_extra_audio: Vec::new(),
            editor_play_started: None,
            editor_preview_clip: None,
            editor_audio_restore: None,
            editor_speed_restore: None,
            last_activity: Instant::now(),
            overlay_alpha: 1.0,
            is_drag_hovering: false,
            loading_since: None,
            shown: false,
        };


        if let Some(path) = initial_file {
            app.enqueue_and_play(vec![path]);
        }

        app
    }

    fn enqueue_and_play(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let paths: Vec<_> = paths.into_iter().filter(|p| is_supported_media(p)).collect();
        if paths.is_empty() { return; }
        self.queue.start(paths);
        self.enter_player();
        if !self.queue.is_empty() { self.play_index(0); }
    }

    fn play_index(&mut self, idx: usize) {
        if let Some(path) = self.queue.get(idx).cloned() {
            // Save position of previous file before switching
            self.save_current_position();

            // Always start playback from the beginning (0:00)
            self.pending_resume_seek = None;
            // Ignore the old EOF while the replacement file is loading.
            self.eof_handled = true;
            if !is_audio_file(&path) { self.ensure_video_renderer(); }
            if let Some(ref player) = self.player {
                let no_video=is_audio_file(&path);
                let _=player.command(&["set","vid",if no_video {"no"} else {"auto"}]);
                if no_video { self.gl_renderer = None; }
                if let Err(e) = player.load_file(&path) {
                    self.mpv_error = Some(e);
                } else {
                    self.mpv_error = None;
                }
            }
            self.current_index = Some(idx);
            self.settings.remember_position(&path,0.0,0.0);
            if is_audio_file(&path) {self.artwork.request(&path);}
            else {self.artwork=Artwork::default(); self.library.clear_thumbnails();}
            self.current_file = Some(path);
            self.loading_since = Some(Instant::now());
            self.last_activity = Instant::now();
        }
    }

    fn remove_queue_item(&mut self, index: usize) {
        if index >= self.queue.len() { return; }
        self.queue.remove(index);
        if let Some(current) = self.current_index {
            self.current_index = if index == current { None }
                else if index < current { Some(current - 1) } else { Some(current) };
        }
    }

    fn play_next(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let current = self.current_index.unwrap_or(0);
        let next = if self.settings.shuffle && self.queue.len()>1 && self.settings.repeat!=RepeatMode::One {
            let seed=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().subsec_nanos() as usize;
            (current+1+seed%(self.queue.len()-1))%self.queue.len()
        } else { match self.settings.repeat {
            RepeatMode::One => current,
            RepeatMode::All => {
                if self.settings.shuffle && self.queue.len() > 1 {
                    (current + 1 + (self.last_activity.elapsed().subsec_nanos() as usize)) % self.queue.len()
                } else {
                    (current + 1) % self.queue.len()
                }
            }
            RepeatMode::Off => {
                if current + 1 < self.queue.len() {
                    current + 1
                } else {
                    return;
                }
            }
        }};
        self.play_index(next);
    }

    fn play_prev(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let current = self.current_index.unwrap_or(0);
        let prev = if current == 0 {
            self.queue.len() - 1
        } else {
            current - 1
        };
        self.play_index(prev);
    }

    fn save_current_position(&mut self) {
        if let (Some(ref player), Some(ref file)) = (&self.player, &self.current_file) {
            let pos = player.time_pos();
            let dur = player.duration();
            self.settings.remember_position(file, pos, dur);
            self.settings.volume = player.get_volume();
        }
    }

    fn pick_and_open_files(&mut self, add_only: bool) {
        let dialog = rfd::FileDialog::new()
            .set_title("Otwórz pliki wideo lub audio")
            .add_filter(
                "Pliki multimedialne",
                &[
                    "mp4", "mkv", "avi", "mov", "webm", "wmv", "m4v", "ts", "flv", "mp3", "flac",
                    "wav", "m4a", "ogg", "opus",
                ],
            );
        let dialog = if add_only {
            if self.queue.audio_active {
                dialog.set_title("Dodaj utwory do kolejki")
                    .add_filter("Audio", &["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus", "wma"])
            } else {
                dialog.set_title("Dodaj filmy do kolejki")
                    .add_filter("Wideo", &["mp4", "mkv", "avi", "mov", "webm", "wmv", "m4v", "ts", "flv"])
            }
        } else { dialog };
        if let Some(paths) = dialog.pick_files() {
            if add_only {
                let was_empty = self.queue.is_empty();
                let paths: Vec<_> = paths.into_iter().filter(|p| self.queue.accepts(p)).collect();
                self.queue.extend(paths);
                if was_empty && !self.queue.is_empty() {
                    self.play_index(0);
                }
            } else {
                self.enqueue_and_play(paths);
            }
        }
    }

    fn pick_subtitle_file(&mut self) {
        let dialog = rfd::FileDialog::new()
            .set_title("Wybierz plik napisów")
            .add_filter("Napisy", &["srt", "ass", "ssa", "vtt", "sub"]);
        if let Some(path) = dialog.pick_file() {
            if let Some(ref player) = self.player {
                let _ = player.add_subtitle_file(&path);
            }
        }
    }

    fn cycle_speed(&mut self) {
        let cur = self.settings.speed;
        let next_idx = SPEED_PRESETS
            .iter()
            .position(|&s| (s - cur).abs() < 0.01)
            .map(|i| (i + 1) % SPEED_PRESETS.len())
            .unwrap_or(3);
        let new_speed = SPEED_PRESETS[next_idx];
        self.settings.speed = new_speed;
        if let Some(ref player) = self.player {
            player.set_speed(new_speed);
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.is_fullscreen = !self.is_fullscreen;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.is_fullscreen));
    }

    fn toggle_mini_player(&mut self, ctx: &egui::Context) {
        self.is_mini_player = !self.is_mini_player;
        let level = if self.is_mini_player {
            WindowLevel::AlwaysOnTop
        } else {
            WindowLevel::Normal
        };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        if self.is_mini_player {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(420.0, 236.0)));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(Vec2::new(1120.0, 680.0)));
        }
    }

    fn handle_drag_and_drop(&mut self, ctx: &egui::Context) {
        self.is_drag_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            if self.app_mode == AppMode::Editor {
                for path in dropped {
                    if path.is_file() { self.editor.add_media_to_bin(path); }
                }
            } else if dropped.len() > 1 && self.current_file.is_some() {
                let paths: Vec<_> = dropped.into_iter().filter(|p| self.queue.accepts(p)).collect();
                self.queue.extend(paths);
            } else {
                self.enqueue_and_play(dropped);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.is_fullscreen && self.app_mode != AppMode::Editor && !ctx.wants_keyboard_input()
            && ctx.input(|i|i.key_pressed(Key::Escape)) {
            self.toggle_fullscreen(ctx);
        }
        if self.app_mode == AppMode::Editor { return; }
        let mut open_requested = false;
        let mut fs_requested = false;
        let pin=ctx.input(|i|i.modifiers.ctrl && i.key_pressed(Key::T));
        if pin {self.toggle_pin(ctx);}
        if ctx.input(|i|i.key_pressed(Key::F12)) {self.screenshot();}

        ctx.input(|i| {
            if i.modifiers.ctrl && i.key_pressed(Key::O) {
                open_requested = true;
            }
            if i.key_pressed(Key::F) || i.key_pressed(Key::F11) {
                fs_requested = true;
            }
            if let Some(ref player) = self.player {
                if i.key_pressed(Key::Period) {let _=player.command(&["frame-step"]);}
                if i.key_pressed(Key::Comma) {let _=player.command(&["frame-back-step"]);}
                if i.key_pressed(Key::Space) {
                    player.toggle_pause();
                }
                if i.key_pressed(Key::ArrowLeft) {
                    player.seek_relative(-5.0);
                }
                if i.key_pressed(Key::ArrowRight) {
                    player.seek_relative(5.0);
                }
                if i.key_pressed(Key::ArrowUp) {
                    player.set_volume(player.get_volume() + 5.0);
                }
                if i.key_pressed(Key::ArrowDown) {
                    player.set_volume(player.get_volume() - 5.0);
                }
                if i.key_pressed(Key::M) {
                    player.set_muted(!player.is_muted());
                }
            }
        });

        if open_requested {
            self.pick_and_open_files(false);
        }
        if fs_requested {
            self.toggle_fullscreen(ctx);
        }
    }

    fn update_overlay_fade(&mut self, ctx: &egui::Context, is_paused: bool) {
        if self.current_file.as_ref().map(|p|is_audio_file(p)).unwrap_or(false) {
            self.overlay_alpha=1.0;
            return;
        }
        let pointer_moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO);
        if pointer_moved
            || self.current_file.is_none()
            || is_paused
            || self.trim_mode
            || self.show_queue
            || self.show_eq
            || self.show_info
        {
            self.last_activity = Instant::now();
        }

        let elapsed = self.last_activity.elapsed().as_secs_f32();
        let target = if elapsed < IDLE_HIDE_SECS || self.current_file.is_none() || is_paused {
            1.0
        } else {
            0.0
        };

        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let speed = if target > self.overlay_alpha { 10.0 } else { 4.5 };
        self.overlay_alpha += (target - self.overlay_alpha) * (speed * dt).clamp(0.0, 1.0);

        if (target - self.overlay_alpha).abs() > 0.01 {
            ctx.request_repaint();
        }
    }
}

impl eframe::App for WmpApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) {
            self.close_now();
        }
        // Keep egui's DPI scale unchanged across modes and window sizes.
        self.handle_drag_and_drop(ctx);
        self.handle_shortcuts(ctx);

        let duration = self.player.as_ref().map(|p| p.duration()).unwrap_or(0.0);
        let volume = self.player.as_ref().map(|p| p.get_volume()).unwrap_or(100.0);
        let muted = self.player.as_ref().map(|p| p.is_muted()).unwrap_or(false);

        if self.app_mode == AppMode::Editor {
            if let (Some((source, paused)), Some(player), Some(path)) =
                (self.editor_pending_seek, self.player.as_ref(), self.editor_preview_path.as_ref()) {
                if duration > 0.0 && player.get_string("path").as_deref() == path.to_str() {
                    if self.editor_scrub_target.is_some() { player.seek_keyframe(source); }
                    else { player.seek_absolute(source); }
                    player.set_paused(paused);
                    self.editor_pending_seek = None;
                    if !paused { self.editor_play_started=Some((Instant::now(),self.editor.playhead)); }
                }
            }
            if let Some((started, at))=self.editor_play_started {
                let time=(at+started.elapsed().as_secs_f64()).min(self.editor.total_duration());
                if time>=self.editor.total_duration() {
                    self.editor.playhead=time;
                    self.editor_play_started=None;
                    if let Some(p)=&self.player { p.set_paused(true); }
                } else {
                    let index=self.editor.video_at(time).map(|(i,_)|i);
                    if index!=self.editor_preview_clip { self.seek_editor(time,false); }
                    else { self.editor.playhead=time; }
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
        }
        let is_paused=if self.app_mode==AppMode::Editor {self.editor_play_started.is_none()}
            else if self.current_file.is_none() {true}
            else {self.player.as_ref().map(|p|p.is_paused() || p.eof_reached()).unwrap_or(true)};
        let position=self.player.as_ref().map(|p|p.time_pos()).unwrap_or(0.0);

        // Apply pending resume position once metadata duration is ready
        if duration > 0.0 && self.loading_since.is_some() {
            let loaded=self.player.as_ref().and_then(|p|p.get_string("path"))
                .zip(self.current_file.as_ref()).map(|(p,f)|std::path::Path::new(&p)==f).unwrap_or(false);
            if loaded {self.loading_since=None; ctx.request_repaint();}
        }
        if duration > 0.0 {
            if let Some(resume_pos) = self.pending_resume_seek.take() {
                if let Some(ref player) = self.player {
                    player.seek_absolute(resume_pos);
                }
            }
        }
        if let Some(since) = self.loading_since {
            if since.elapsed().as_secs_f32() > 4.0 {
                self.loading_since = None;
            }
        }

        // Auto-advance queue on EOF
        if let Some(ref player) = self.player {
            if self.app_mode != AppMode::Editor && self.current_file.is_some() {
                if player.eof_reached() {
                    if !self.eof_handled {
                        self.eof_handled=true;
                        self.play_next();
                    }
                } else { self.eof_handled=false; }
            }
        }

        self.update_overlay_fade(ctx, is_paused);

        let title = self
            .current_file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Odtwarzacz multimedialny".to_owned());

        // ─── Full Clipchamp-style Editor Mode ────────────────────────────────
        if self.app_mode == AppMode::Editor {
            self.ensure_video_renderer();
            let ea = show_editor_view(
                ctx,
                &self.theme,
                &mut self.editor,
                self.gl_renderer.as_ref(),
                is_paused,
                &title,
            );
            if ea.close {
                self.close_now();
                return;
            }
            if ea.back_to_player {
                self.editor_scrub_target=None;
                self.last_scrub_seek=None;
                if let Some(renderer)=&self.gl_renderer {renderer.set_scrubbing(false);}
                self.app_mode = AppMode::Player;
                if let Some(player) = &self.player {
                    let _ = player.command(&["set", "video-aspect-override", "no"]);
                }
                self.editor_source_audio=EditorAudioTrack::default();
                self.editor_audio=EditorAudioTrack::default();
                self.editor_extra_audio.clear();
                self.editor.waveforms=Default::default();
                self.editor.thumbnails=Default::default();
                self.editor_play_started=None;
                self.editor_preview_clip=None;
                if let (Some(p), Some((volume, muted))) = (&self.player, self.editor_audio_restore.take()) {
                    p.set_double("volume", volume);
                    p.set_muted(muted);
                }
                if let (Some(p),Some(speed))=(&self.player,self.editor_speed_restore.take()) {
                    p.set_speed(speed);
                }
                self.editor.show_export_modal = false;
                self.editor_pending_seek = None;
                if self.editor_preview_path.take().is_some() {
                    if let (Some(player), Some(path)) = (&self.player, &self.current_file) {
                        let _ = player.load_file(path);
                    }
                }
            }
            if ea.toggle_export_modal {
                self.editor.show_export_modal = !self.editor.show_export_modal;
                if self.trim_out <= 0.01 {
                    self.trim_out = self.editor.total_duration();
                }
            }
            if ea.pick_media_files {
                if let Some(paths) = rfd::FileDialog::new()
                    .set_title("Dodaj multimedia do projektu")
                    .add_filter(
                        "Pliki multimedialne",
                        &["mp4", "mkv", "avi", "mov", "webm", "mp3", "flac", "wav", "m4a"],
                    )
                    .pick_files()
                {
                    for p in paths {
                        if is_audio_file(&p) {
                            self.editor.add_audio_clip(p, 30.0);
                        } else {
                            self.editor.add_video_clip(p, duration.max(10.0));
                        }
                    }
                }
            }
            if let Some(p) = ea.add_bin_to_video {
                self.editor.add_video_clip(p, duration.max(10.0));
            }
            if let Some(p) = ea.add_bin_to_audio {
                self.editor.add_audio_clip(p, 30.0);
            }
            if self.player.is_some() {
                if ea.toggle_play {
                    self.toggle_editor_play();
                }
                if let Some(dt) = ea.seek_relative {
                    let t = (self.editor.playhead + dt).clamp(0.0, self.editor.total_duration());
                    self.seek_editor(t, is_paused);
                }
            }
            if let Some(renderer)=&self.gl_renderer { renderer.set_scrubbing(ea.scrubbing); }
            if ea.scrubbing {
                let target = ea.scrub_source.or_else(|| ea.seek_playhead.and_then(|time| {
                    self.editor.video_at(time)
                        .or_else(|| self.editor.video_at((time-0.00001).max(0.0))
                            .filter(|(_,c)|(time-c.timeline_end()).abs()<0.001))
                        .map(|(_,c)| (c.path.clone(), (c.start_in_file+time-c.timeline_start)
                            .clamp(c.start_in_file,c.end_in_file),time))
                }));
                self.editor_play_started=None;
                if let Some(t)=ea.seek_playhead { self.editor.playhead=t; }
                if let Some((_,_,time))=&target { self.editor.playhead=*time; }
                self.editor_scrub_target=target;
                if self.last_scrub_seek.map(|t|t.elapsed()>=std::time::Duration::from_millis(50)).unwrap_or(true) {
                    if let Some((path,source,time))=self.editor_scrub_target.clone() {
                        self.scrub_editor_source(path,source,time,false);
                        self.last_scrub_seek=Some(Instant::now());
                    } else if let Some(p)=&self.player {p.set_paused(true);}
                }
            } else if let Some((path,source,time))=self.editor_scrub_target.take() {
                self.scrub_editor_source(path,source,time,true);
                self.last_scrub_seek=None;
            } else if let Some(t)=ea.seek_playhead {
                self.seek_editor(t,is_paused || t>=self.editor.total_duration());
            }
            if self.editor.show_export_modal {
                let source_file_size_bytes = self
                    .editor.video_clips.first()
                    .map(|c| &c.path)
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len())
                    .unwrap_or(0);
                let exp_state = self.export_runner.current_state();
                let exp_act = show_export_panel(
                    ctx,
                    &self.theme,
                    ExportPanelState {
                        in_sec: &mut self.trim_in,
                        out_sec: &mut self.trim_out,
                        duration: self.editor.total_duration(),
                        source_file_size_bytes,
                        clip_lengths: self.editor.video_clips.first().map(|c| (c.duration(), c.source_duration)),
                        mode: &mut self.export_mode,
                        target_mb: &mut self.export_target_mb,
                        resolution: &mut self.export_resolution,
                        quality: &mut self.export_quality,
                        fps: &mut self.export_fps,
                        output_path: &mut self.export_output,
                        export_state: &exp_state,
                        editor_mode: true,
                        can_lossless: self.editor.can_lossless_copy(),
                    },
                );
                if exp_act.close {
                    self.editor.show_export_modal = false;
                }
                if exp_act.cancel_export {
                    self.export_runner.cancel();
                }
                if exp_act.pick_output {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Zapisz projekt jako MP4")
                        .set_file_name("export.mp4")
                        .add_filter("Wideo MP4", &["mp4"])
                        .save_file()
                    {
                        self.export_output = Some(path);
                    }
                }
                if exp_act.start_export {
                    if let Some(first) = self.editor.video_clips.first().or_else(||
                        self.editor.extra_audio.iter().flatten().find(|c|c.video_on_track)) {
                        let input = first.path.clone();
                        let (start_sec, end_sec) = if self.export_mode == ExportMode::LosslessCopy {
                            (first.start_in_file, first.end_in_file)
                        } else { (0.0, self.editor.total_duration()) };
                        let output = self
                            .export_output
                            .clone()
                            .unwrap_or_else(|| input.with_file_name("export.mp4"));
                        self.export_output = Some(output.clone());
                        self.export_runner.start(
                            ExportJob {
                                input,
                                output,
                                start_sec,
                                end_sec,
                                mode: self.export_mode,
                                target_mb: self.export_target_mb,
                                resolution: self.export_resolution,
                                quality: self.export_quality,
                                fps: self.export_fps,
                                timeline: Some({
                                    let mut video = self.editor.video_clips.clone();
                                    for c in &mut video { c.video_hidden = self.editor.muted_tracks[0]; }
                                    let mut audio = self.editor.source_audio_clips.clone();
                                    for c in &mut audio { c.muted |= self.editor.muted_tracks[1]; }
                                    let mut extra_audio = self.editor.audio_clips.clone();
                                    for c in &mut extra_audio { c.muted |= self.editor.muted_tracks[2]; }
                                    audio.extend(extra_audio);
                                    for (i,track) in self.editor.extra_audio.iter().enumerate() {
                                        video.extend(track.iter().filter(|c|c.video_on_track).cloned());
                                        audio.extend(track.iter().filter(|c|!c.video_on_track).cloned().map(|mut c| {c.muted |= self.editor.extra_muted[i]; c}));
                                    }
                                    for c in &mut video {
                                        c.muted |= self.editor.muted_tracks[1];
                                    }
                                    (video, audio)
                                }),
                            },
                            ctx.clone(),
                        );
                    }
                }
            }
            if self.app_mode == AppMode::Editor { self.sync_editor_audio(); }
            return;
        }

        if self.app_mode==AppMode::Library {
            let mut chrome=crate::ui::titlebar::TitlebarAction::default();
            egui::TopBottomPanel::top("library_chrome").exact_height(crate::ui::titlebar::TITLEBAR_HEIGHT)
                .show(ctx,|ui| {chrome=show_titlebar(ctx,ui,"Biblioteka",false,self.pinned,true);});
            if chrome.open {self.pick_and_open_files(false);}
            if chrome.back && self.current_file.is_some() {self.enter_player();}
            if chrome.close {self.close_now();}
            let action=crate::ui::library_view::show(ctx,&mut self.library,&self.settings.recent_files,&self.queue,
                crate::ui::library_view::MiniState {current:self.current_file.as_ref(),paused:is_paused,volume});
            if let Some(path)=action.play {
                self.enqueue_and_play(vec![path]);
            }
            if action.open_files {self.pick_and_open_files(false);}
            if action.open_folder {
                if let Some(path)=rfd::FileDialog::new().set_title("Otwórz folder multimediów").pick_folder() {
                    self.library.browsed_folder=Some(path);
                    self.library.tab=LibraryTab::Folder;
                    self.library.rescan();
                }
            }
            if action.add_folder {
                if let Some(path)=rfd::FileDialog::new().set_title("Dodaj folder biblioteki").pick_folder() {
                    if !self.library.folders.contains(&path) {self.library.folders.push(path); self.library.rescan();}
                }
            }
            if let Some(i)=action.remove_folder {
                if i<self.library.folders.len() {self.library.folders.remove(i); self.library.rescan();}
            }
            if action.previous {self.play_prev();}
            if action.next {self.play_next();}
            if action.toggle_play {if let Some(p)=&self.player {p.toggle_pause();}}
            if let Some(v)=action.volume {if let Some(p)=&self.player {p.set_volume(v);}}
            if action.player && self.current_file.is_some() {self.enter_player();}
            if !is_paused || self.loading_since.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
            if !self.shown {
                self.shown = true;
                ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            }
            return;
        }
        if !self.is_fullscreen {
            let mut chrome=crate::ui::titlebar::TitlebarAction::default();
            egui::TopBottomPanel::top("player_chrome").exact_height(crate::ui::titlebar::TITLEBAR_HEIGHT)
                .show(ctx,|ui| {chrome=show_titlebar(ctx,ui,&title,false,self.pinned,false);});
            if chrome.open {self.pick_and_open_files(false);}
            if chrome.back {
                self.enter_library();
            }
            if chrome.pin {self.toggle_pin(ctx);}
            if chrome.close {self.close_now();}
        }
        if self.current_file.as_ref().map(|p|is_audio_file(p)).unwrap_or(false) {
            self.artwork.poll(ctx);
        }
        // Equalizer & Subtitles floating window
        if self.show_eq {
            self.draw_eq_window(ctx);
        }

        // Media Properties floating window
        if self.show_info {
            self.draw_info_window(ctx);
        }

        // Trim & Export floating Fluent panel
        if self.trim_mode {
            if self.trim_out <= 0.01 && duration > 0.0 {
                self.trim_out = duration;
            }
            let source_file_size_bytes = self
                .current_file
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| m.len())
                .unwrap_or(0);
            let exp_state = self.export_runner.current_state();
            let ea = show_export_panel(
                ctx,
                &self.theme,
                ExportPanelState {
                    in_sec: &mut self.trim_in,
                    out_sec: &mut self.trim_out,
                    duration,
                    source_file_size_bytes,
                    clip_lengths: None,
                    mode: &mut self.export_mode,
                    target_mb: &mut self.export_target_mb,
                    resolution: &mut self.export_resolution,
                    quality: &mut self.export_quality,
                    fps: &mut self.export_fps,
                    output_path: &mut self.export_output,
                    export_state: &exp_state,
                    editor_mode: false,
                    can_lossless: true,
                },
            );
            if ea.close {
                self.trim_mode = false;
            }
            if ea.cancel_export {
                self.export_runner.cancel();
            }
            if ea.pick_output {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Zapisz przycięty plik jako")
                    .set_file_name("export.mp4")
                    .add_filter("Wideo MP4/MKV", &["mp4", "mkv"])
                    .save_file()
                {
                    self.export_output = Some(path);
                }
            }
            if ea.start_export {
                if let Some(input) = self.current_file.clone() {
                    let output = self.export_output.clone().unwrap_or_else(|| {
                        input.with_file_name(format!(
                            "{}_trim.mp4",
                            input
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "export".to_owned())
                        ))
                    });
                    self.export_output = Some(output.clone());
                    self.export_runner.start(
                        ExportJob {
                            input,
                            output,
                            start_sec: self.trim_in,
                            end_sec: self.trim_out.max(self.trim_in + 0.1),
                            mode: self.export_mode,
                            target_mb: self.export_target_mb,
                            resolution: self.export_resolution,
                            quality: self.export_quality,
                            fps: self.export_fps,
                                timeline: None,
                        },
                        ctx.clone(),
                    );
                }
            }
        }
        let screen_rect = ctx.available_rect();

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.theme.bg))
            .show(ctx, |ui| {
                // 1. Video viewport background OR Audio/Music view
                let is_audio = self
                    .current_file
                    .as_ref()
                    .map(|p| is_audio_file(p))
                    .unwrap_or(false);
                if is_audio {
                    let favorite=self.current_file.as_ref().map(|p|self.settings.favorites.contains(&p.to_string_lossy().into_owned())).unwrap_or(false);
                    let audio_action=show_audio_view(ui,screen_rect,&self.artwork,&title,self.show_queue,favorite);
                    if let Some(path)=self.current_file.clone() {
                        if audio_action.favorite {
                            let key=path.to_string_lossy().into_owned();
                            if let Some(i)=self.settings.favorites.iter().position(|p|p==&key) {self.settings.favorites.remove(i);}
                            else {self.settings.favorites.push(key);}
                        }
                        if audio_action.enqueue && self.queue.accepts(&path) {self.queue.push(path.clone());}
                        if audio_action.copy {ctx.copy_text(path.to_string_lossy().into_owned());}
                    }
                } else if let (Some(ref renderer), true) = (&self.gl_renderer, self.current_file.is_some()) {
                    let renderer_clone = renderer.clone();
                    let rect = screen_rect;
                    let callback = egui::PaintCallback {
                        rect,
                        callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
                            renderer_clone.render_in_callback(&info, painter);
                        })),
                    };
                    ui.painter().add(callback);

                    let bg_resp = ui.interact(rect, ui.id().with("video_surface"), Sense::click());
                    if bg_resp.double_clicked() {
                        self.toggle_fullscreen(ctx);
                    }
                } else {
                    self.draw_empty_state(ui, screen_rect);
                }

                if self.show_queue {
                    let qa = crate::ui::queue::show_music_queue(
                        ui, crate::ui::audio_view::music_queue_rect(screen_rect),
                        &mut self.library, &self.queue, self.current_index);
                    if qa.close { self.show_queue = false; self.library.clear_thumbnails(); }
                    if let Some(i) = qa.play_index { self.play_index(i); }
                    if let Some(i) = qa.remove_index { self.remove_queue_item(i); }
                    if qa.add_files { self.pick_and_open_files(true); }
                    if qa.clear_all {
                        let current = self.current_file.clone().filter(|p| self.queue.accepts(p));
                        self.queue.clear();
                        if let Some(path) = current {
                            self.queue.push(path);
                            self.current_index = Some(0);
                        } else { self.current_index = None; }
                    }
                }

                // 1.5 Loading splash overlay with spinning WMP icon while media initializes
                if let Some(since) = self.loading_since {
                    let angle = since.elapsed().as_secs_f32() * 5.0;
                    ui.painter().rect_filled(
                        screen_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(0x18, 0x18, 0x18, 210),
                    );
                    app_icon::draw_wmp_logo(
                        ui.painter(),
                        screen_rect.center() - Vec2::new(0.0, 14.0),
                        38.0,
                        Some(angle),
                    );
                    ui.painter().text(
                        screen_rect.center() + Vec2::new(0.0, 56.0),
                        Align2::CENTER_CENTER,
                        "Wczytywanie...",
                        FontId::proportional(14.0),
                        self.theme.text_secondary,
                    );
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }

                // 2. Drag & drop visual highlight overlay
                if self.is_drag_hovering {
                    let inset = screen_rect.shrink(12.0);
                    ui.painter().rect_filled(
                        screen_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(0x10, 0x10, 0x10, 140),
                    );
                    ui.painter().rect_stroke(
                        inset,
                        10.0,
                        Stroke::new(2.0_f32, self.theme.accent),
                        egui::StrokeKind::Inside,
                    );
                    ui.painter().text(
                        screen_rect.center(),
                        Align2::CENTER_CENTER,
                        "Upuść pliki wideo lub audio, aby dodać do kolejki",
                        FontId::proportional(18.0),
                        self.theme.text_primary,
                    );
                }

                // 4. Bottom Fluent control bar
                let ctrl_state = ControlsState {
                    is_paused,
                    is_audio,
                    audio_title:if self.artwork.title.is_empty(){title.clone()}else{self.artwork.title.clone()},
                    audio_artist:self.artwork.artist.clone(),
                    audio_cover:self.artwork.cover.as_ref().map(|t|t.id()),
                    position,
                    duration,
                    volume,
                    muted,
                    speed: self.settings.speed,
                    is_fullscreen: self.is_fullscreen,
                    is_mini_player: self.is_mini_player,
                    trim_mode: self.trim_mode,
                    trim_in: self.trim_in,
                    trim_out: self.trim_out,
                    show_queue: self.show_queue,
                    show_eq: self.show_eq,
                    show_info: self.show_info,
                    shuffle: self.settings.shuffle,
                    repeat: self.settings.repeat,
                };
                let act = show_controls(ui, &self.theme, &ctrl_state, self.overlay_alpha);
                if act.toggle_shuffle {self.settings.shuffle=!self.settings.shuffle;}
                if act.cycle_repeat {self.settings.repeat=match self.settings.repeat {
                    RepeatMode::Off=>RepeatMode::All,RepeatMode::All=>RepeatMode::One,RepeatMode::One=>RepeatMode::Off
                };}
                if let Some(t_in) = act.set_trim_in {
                    self.trim_in = t_in;
                }
                if let Some(t_out) = act.set_trim_out {
                    self.trim_out = t_out;
                }
                if act.open_file {
                    self.pick_and_open_files(false);
                }
                if act.prev_track {
                    self.play_prev();
                }
                if act.next_track {
                    self.play_next();
                }
                if act.cycle_speed {
                    self.cycle_speed();
                }
                if act.toggle_eq {
                    self.show_eq = !self.show_eq;
                }
                if act.toggle_info {
                    self.show_info = !self.show_info;
                }
                if act.toggle_queue {
                    self.show_queue = !self.show_queue;
                    if !self.show_queue {self.library.clear_thumbnails();}
                }
                if act.toggle_fullscreen {
                    self.toggle_fullscreen(ctx);
                }
                if act.toggle_mini_player {
                    self.toggle_mini_player(ctx);
                }
                if act.toggle_trim {
                    // Enter full Clipchamp-style Editor mode instead of small popup
                    self.app_mode = AppMode::Editor;
                    if let Some(player) = &self.player {
                        let _ = player.command(&["set", "video-aspect-override", "570:338"]);
                    }
                    self.editor_audio_restore = self.player.as_ref().map(|p| (p.get_volume(), p.is_muted()));
                    self.editor_speed_restore=self.player.as_ref().and_then(|p|p.get_double("speed"));
                    if let Some(player)=&self.player { player.set_muted(true); player.set_speed(1.0); }
                    self.editor_play_started=None;
                    if self.editor.video_clips.is_empty() {
                        if let Some(ref f) = self.current_file {
                            self.editor.add_video_clip(f.clone(), duration.max(10.0));
                        }
                    }
                    self.seek_editor(self.editor.playhead,true);
                }
                if let Some(ref player) = self.player {
                    if act.toggle_play {
                        self.app_mode=AppMode::Player;
                        player.toggle_pause();
                    }
                    if act.cycle_audio {
                        player.cycle_audio_track();
                    }
                    if act.cycle_sub {
                        player.cycle_sub_track();
                    }
                    if let Some(t) = act.seek_to {
                        player.seek_absolute(t);
                    }
                    if let Some(dt) = act.skip_relative {
                        player.seek_relative(dt);
                    }
                    if act.toggle_mute {
                        player.set_muted(!player.is_muted());
                    }
                    if let Some(v) = act.set_volume {
                        player.set_volume(v);
                        if v > 0.0 && player.is_muted() {
                            player.set_muted(false);
                        }
                    }
                }
            });

        if !is_paused && self.current_file.is_some() {
            // libmpv already wakes egui on every new video frame via mpv_update_cb,
            // so a 250ms tick keeps the clock accurate with near-zero CPU overhead.
            let audio=self.current_file.as_ref().map(|p|is_audio_file(p)).unwrap_or(false);
            ctx.request_repaint_after(std::time::Duration::from_millis(if audio {100} else {250}));
        }

        if !self.shown {
            self.shown = true;
            ctx.send_viewport_cmd(ViewportCommand::Maximized(true));
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0x18 as f32 / 255.0, 0x18 as f32 / 255.0, 0x18 as f32 / 255.0, 1.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_current_position();
        self.settings.saved_queue=self.queue.iter().map(|p|p.to_string_lossy().into_owned()).collect();
        self.settings.library_folders=Some(self.library.folders.iter().map(|p|p.to_string_lossy().into_owned()).collect());
        self.settings.save();
    }
}

impl WmpApp {
    fn draw_eq_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_eq;
        let mut changed = false;
        let mut pick_sub = false;
        let mut sub_delay_changed = false;

        egui::Window::new("Korektor i napisy")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(320.0)
            .show(ctx, |ui| {
                ui.label("Korektor graficzny (dB):");
                let labels = ["60 Hz", "230 Hz", "910 Hz", "3.6 kHz", "14 kHz"];
                for (i, label) in labels.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(*label).monospace().size(11.5));
                        if ui
                            .add(egui::Slider::new(&mut self.eq_bands[i], -12.0..=12.0).suffix(" dB"))
                            .changed()
                        {
                            changed = true;
                        }
                    });
                }
                if ui.button("Resetuj EQ").clicked() {
                    self.eq_bands = [0.0; 5];
                    changed = true;
                }

                ui.separator();
                ui.label("Napisy:");
                if ui.button("Wczytaj plik napisów (.srt / .ass)...").clicked() {
                    pick_sub = true;
                }
                ui.horizontal(|ui| {
                    ui.label("Opóźnienie:");
                    if ui
                        .add(egui::Slider::new(&mut self.sub_delay, -10.0..=10.0).suffix(" s"))
                        .changed()
                    {
                        sub_delay_changed = true;
                    }
                });
            });

        self.show_eq = open;
        if changed {
            if let Some(ref player) = self.player {
                player.apply_equalizer(self.eq_bands);
            }
        }
        if sub_delay_changed {
            if let Some(ref player) = self.player {
                player.set_sub_delay(self.sub_delay);
            }
        }
        if pick_sub {
            self.pick_subtitle_file();
        }
    }

    fn draw_info_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_info;
        egui::Window::new("Właściwości pliku")
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(300.0)
            .show(ctx, |ui| {
                if let Some(ref player) = self.player {
                    let info = player.media_info();
                    egui::Grid::new("media_info_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Tytuł:");
                            ui.label(info.title);
                            ui.end_row();
                            ui.label("Rozdzielczość:");
                            ui.label(format!("{} × {}", info.width, info.height));
                            ui.end_row();
                            ui.label("Kodek wideo:");
                            ui.label(info.video_codec);
                            ui.end_row();
                            ui.label("Kodek audio:");
                            ui.label(info.audio_codec);
                            ui.end_row();
                            ui.label("FPS:");
                            ui.label(format!("{:.2}", info.fps));
                            ui.end_row();
                            ui.label("Bitrate wideo:");
                            ui.label(format!("{:.0} kbps", info.bitrate_kbps));
                            ui.end_row();
                        });
                } else {
                    ui.label("Brak aktywnego silnika mpv.");
                }
            });
        self.show_info = open;
    }

    fn draw_empty_state(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let center = rect.center() - Vec2::new(0.0, 24.0);

        app_icon::draw_wmp_logo(
            ui.painter(),
            center - Vec2::new(0.0, 54.0),
            36.0,
            None,
        );

        ui.painter().text(
            center + Vec2::new(0.0, 10.0),
            Align2::CENTER_CENTER,
            "Windows 11 Media Player — Native Rust",
            FontId::proportional(20.0),
            self.theme.text_primary,
        );

        let subtitle = if let Some(ref err) = self.mpv_error {
            err.as_str()
        } else {
            "Przeciągnij i upuść pliki wideo/audio lub kliknij ikonę folderu (Ctrl+O)"
        };
        let sub_color = if self.mpv_error.is_some() {
            Color32::from_rgb(0xFF, 0x99, 0x80)
        } else {
            self.theme.text_secondary
        };

        ui.painter().text(
            center + Vec2::new(0.0, 44.0),
            Align2::CENTER_CENTER,
            subtitle,
            FontId::proportional(13.0),
            sub_color,
        );

        let btn_rect = Rect::from_center_size(center + Vec2::new(0.0, 92.0), Vec2::new(168.0, 36.0));
        let resp = ui.interact(btn_rect, ui.id().with("empty_open_btn"), Sense::click());
        let bg = if resp.hovered() {
            self.theme.accent_hover
        } else {
            self.theme.accent
        };
        ui.painter().rect_filled(btn_rect, 6.0, bg);
        ui.painter().text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            "Otwórz plik...",
            FontId::proportional(13.5),
            Color32::from_rgb(0x10, 0x10, 0x10),
        );
        if resp.clicked() {
            self.pick_and_open_files(false);
        }

        if !self.icons_loaded {
            ui.painter().text(
                center + Vec2::new(0.0, 130.0),
                Align2::CENTER_CENTER,
                "Uwaga: nie znaleziono C:\\Windows\\Fonts\\SegoeIcons.ttf",
                FontId::proportional(11.5),
                Color32::from_rgb(0xFF, 0xCC, 0x66),
            );
        }
    }
}

