use std::path::PathBuf;
pub mod waveform;
pub mod media;
pub mod thumbnails;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipTrack {
    Video,
    SourceAudio,
    Audio,
    ExtraAudio(usize),
}

#[derive(Clone, Copy)]
pub struct ClipEdge {
    pub track: ClipTrack,
    pub index: usize,
    pub start: f64,
    pub end: f64,
}

pub fn nearest_snap(time: f64, edges: &[ClipEdge], exclude: Option<(ClipTrack,usize)>,
    playhead: Option<f64>, tolerance: f64) -> Option<f64> {
    std::iter::once(0.0).chain(playhead)
        .chain(edges.iter().filter(|e|Some((e.track,e.index))!=exclude).flat_map(|e|[e.start,e.end]))
        .filter(|t|(*t-time).abs()<=tolerance)
        .min_by(|a,b|(a-time).abs().total_cmp(&(b-time).abs()))
}

pub struct ClipDrag {
    pub track: ClipTrack,
    pub index: usize,
    pub pointer_x: f32,
    pub start: f64,
    pub guide: Option<f64>,
    pub target: ClipTrack,
}

/// Snap either edge to another clip or the playhead, without overlapping
/// another clip on the same track.
pub fn moved_clip_start(proposed: f64, duration: f64, track: ClipTrack, index: usize,
    edges: &[ClipEdge], playhead: f64, tolerance: f64) -> (f64, Option<f64>) {
    let proposed=proposed.max(0.0);
    let valid=|start: f64| start>=0.0 && edges.iter().all(|e| {
        e.track!=track || e.index==index || start+duration<=e.start+0.0001 || start>=e.end-0.0001
    });
    let mut snap: Option<(f64,f64,f64)>=None;
    for edge in std::iter::once(0.0).chain(std::iter::once(playhead))
        .chain(edges.iter().filter(|e|e.track!=track || e.index!=index).flat_map(|e|[e.start,e.end])) {
        for start in [edge,edge-duration] {
            let distance=(start-proposed).abs();
            if distance<=tolerance && valid(start) && snap.map(|s|distance<s.2).unwrap_or(true) {
                snap=Some((start,edge,distance));
            }
        }
    }
    if let Some((start,edge,_))=snap { return (start,Some(edge)); }
    if valid(proposed) { return (proposed,None); }
    let mut best=0.0;
    let mut distance=f64::INFINITY;
    for start in std::iter::once(0.0).chain(edges.iter().filter(|e|e.track==track && e.index!=index)
        .flat_map(|e|[e.end,e.start-duration])) {
        if valid(start) && (start-proposed).abs()<distance {
            best=start;
            distance=(start-proposed).abs();
        }
    }
    (best,None)
}

/// Lightweight metadata-only timeline clip (no decoded frames or thumbnails in RAM).
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineClip {
    pub path: PathBuf,
    pub start_in_file: f64,
    pub end_in_file: f64,
    pub timeline_start: f64,
    pub volume: f32,   // 0.0..=2.0 (0%..=200%)
    pub fade_in: f64,  // seconds
    pub fade_out: f64, // seconds
    pub muted: bool,
    pub source_duration: f64,
    pub audio_duration_resolved: bool,
    pub video_hidden: bool,
    pub video_on_track: bool,
    pub video_fade_in: f64,
    pub video_fade_out: f64,
    pub video_fade_in_enabled: bool,
    pub video_fade_out_enabled: bool,
}

impl TimelineClip {
    pub fn new(path: PathBuf, duration: f64, timeline_start: f64) -> Self {
        Self {
            path,
            start_in_file: 0.0,
            end_in_file: duration.max(0.5),
            timeline_start,
            volume: 1.0,
            fade_in: 0.0,
            fade_out: 0.0,
            muted: false,
            source_duration: duration.max(0.5),
            audio_duration_resolved: false,
            video_hidden: false,
            video_on_track: false,
            video_fade_in: 0.0,
            video_fade_out: 0.0,
            video_fade_in_enabled: false,
            video_fade_out_enabled: false,
        }
    }

    pub fn duration(&self) -> f64 {
        (self.end_in_file - self.start_in_file).max(0.1)
    }

    pub fn timeline_end(&self) -> f64 {
        self.timeline_start + self.duration()
    }

    pub fn display_name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "klip".to_owned())
    }
}

#[derive(Default)]
pub struct EditorState {
    pub waveforms: waveform::WaveformCache,
    pub media_durations: media::MediaDurations,
    pub thumbnails: thumbnails::Thumbnails,
    pub media_bin: Vec<PathBuf>,
    pub video_clips: Vec<TimelineClip>,
    pub source_audio_clips: Vec<TimelineClip>,
    pub audio_clips: Vec<TimelineClip>,
    pub extra_audio: Vec<Vec<TimelineClip>>,
    pub extra_muted: Vec<bool>,
    pub playhead_snap: Option<f64>,
    pub trim_guide: Option<f64>,
    pub selected: Option<(ClipTrack, usize)>,
    pub playhead: f64,
    pub show_export_modal: bool,
    pub zoom: f32,
    pub timeline_extent: f64,
    pub timeline_scroll: f32,
    pub timeline_dragging: bool,
    pub clip_drag: Option<ClipDrag>,
    pub muted_tracks: [bool; 3],
    history: Vec<EditSnapshot>,
    pending_edit: Option<EditSnapshot>,
}

#[derive(Clone, PartialEq)]
pub struct EditSnapshot {
    video: Vec<TimelineClip>,
    source_audio: Vec<TimelineClip>,
    audio: Vec<TimelineClip>,
    extra_audio: Vec<Vec<TimelineClip>>,
    extra_muted: Vec<bool>,
    muted_tracks: [bool; 3],
}

impl EditorState {
    pub fn video_at(&self, time: f64) -> Option<(usize, &TimelineClip)> {
        self.video_clips.iter().chain(self.extra_audio.iter().flatten())
            .enumerate()
            .filter(|(i, c)| ((*i < self.video_clips.len() && !self.muted_tracks[0]) || (*i >= self.video_clips.len() && c.video_on_track))
                && !c.video_hidden && time >= c.timeline_start && time < c.timeline_end())
            .last()
    }

    pub fn selected_video_mut(&mut self) -> Option<&mut TimelineClip> {
        let (track, index) = self.selected?;
        match track {
            ClipTrack::Video => self.video_clips.get_mut(index),
            ClipTrack::ExtraAudio(i) => self.extra_audio.get_mut(i)?.get_mut(index).filter(|c| c.video_on_track),
            _ => None,
        }
    }

    pub fn video_fade_opacity(clip: &TimelineClip, time: f64) -> f32 {
        let elapsed = (time - clip.timeline_start).clamp(0.0, clip.duration());
        let fi = if clip.video_fade_in > 0.0 { (elapsed / clip.video_fade_in).clamp(0.0, 1.0) } else { 1.0 };
        let fo = if clip.video_fade_out > 0.0 { ((clip.duration() - elapsed) / clip.video_fade_out).clamp(0.0, 1.0) } else { 1.0 };
        (1.0 - fi.min(fo)) as f32
    }

    pub fn clips(&self, track: ClipTrack) -> Option<&Vec<TimelineClip>> {
        match track {
            ClipTrack::Video=>Some(&self.video_clips),
            ClipTrack::SourceAudio=>Some(&self.source_audio_clips),
            ClipTrack::Audio=>Some(&self.audio_clips),
            ClipTrack::ExtraAudio(i)=>self.extra_audio.get(i),
        }
    }
    pub fn clips_mut(&mut self, track: ClipTrack) -> Option<&mut Vec<TimelineClip>> {
        match track {
            ClipTrack::Video=>Some(&mut self.video_clips),
            ClipTrack::SourceAudio=>Some(&mut self.source_audio_clips),
            ClipTrack::Audio=>Some(&mut self.audio_clips),
            ClipTrack::ExtraAudio(i)=>self.extra_audio.get_mut(i),
        }
    }

    pub fn transfer_dragged_clip(&mut self, drag: ClipDrag) {
        if drag.track==drag.target { return; }
        let Some(list)=self.clips_mut(drag.track) else {return};
        if drag.index>=list.len() {return;}
        let mut clip=list.remove(drag.index);
        match drag.target {
            ClipTrack::Video => clip.video_on_track=true,
            ClipTrack::SourceAudio | ClipTrack::Audio => clip.video_on_track=false,
            ClipTrack::ExtraAudio(_) => {},
        }
        if let Some(target)=self.clips_mut(drag.target) {
            target.push(clip);
            self.selected=Some((drag.target,target.len()-1));
        }
    }

    pub fn add_audio_track(&mut self) {
        self.extra_audio.push(Vec::new());
        self.extra_muted.push(false);
    }
    pub fn snapshot(&self) -> EditSnapshot {
        EditSnapshot { video: self.video_clips.clone(), source_audio: self.source_audio_clips.clone(), audio: self.audio_clips.clone(), extra_audio:self.extra_audio.clone(), extra_muted:self.extra_muted.clone(), muted_tracks: self.muted_tracks }
    }

    pub fn finish_edit_frame(&mut self, before: EditSnapshot, pressed: bool, down: bool) {
        if pressed && self.pending_edit.is_none() { self.pending_edit = Some(before.clone()); }
        if down { return; }
        let previous = self.pending_edit.take().unwrap_or(before);
        if previous != self.snapshot() {
            self.history.push(previous);
            if self.history.len() > 50 { self.history.remove(0); }
        }
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.history.pop() {
            self.video_clips = s.video;
            self.source_audio_clips = s.source_audio;
            self.audio_clips = s.audio;
            self.extra_audio=s.extra_audio;
            self.extra_muted=s.extra_muted;
            self.muted_tracks = s.muted_tracks;
            self.selected = None;
        }
        self.pending_edit = None;
    }

    pub fn total_duration(&self) -> f64 {
        let v_end = self
            .video_clips
            .iter()
            .map(|c| c.timeline_end())
            .fold(0.0_f64, f64::max);
        let a_end = self
            .audio_clips
            .iter()
            .map(|c| c.timeline_end())
            .fold(0.0_f64, f64::max);
        let source_end = self.source_audio_clips.iter().map(|c| c.timeline_end()).fold(0.0_f64, f64::max);
        let extra_end=self.extra_audio.iter().flatten().map(|c|c.timeline_end()).fold(0.0_f64,f64::max);
        v_end.max(a_end).max(source_end).max(extra_end).max(1.0)
    }

    pub fn recompute_video_starts(&mut self) {
        let mut cursor = 0.0;
        for clip in &mut self.video_clips {
            clip.timeline_start = cursor;
            cursor += clip.duration();
        }
    }

    pub fn add_media_to_bin(&mut self, path: PathBuf) {
        if !self.media_bin.contains(&path) {
            self.media_bin.push(path);
        }
    }

    pub fn add_video_clip(&mut self, path: PathBuf, duration: f64) {
        self.add_media_to_bin(path.clone());
        let start = self
            .video_clips
            .iter()
            .map(|c| c.timeline_end())
            .fold(0.0_f64, f64::max);
        let mut clip = TimelineClip::new(path, duration, start);
        self.source_audio_clips.push(clip.clone());
        clip.video_on_track=true;
        self.video_clips.push(clip);
        self.selected = Some((ClipTrack::Video, self.video_clips.len() - 1));
    }

    pub fn add_audio_clip(&mut self, path: PathBuf, duration: f64) {
        self.add_media_to_bin(path.clone());
        let start = self
            .audio_clips
            .iter()
            .map(|c| c.timeline_end())
            .fold(0.0_f64, f64::max);
        self.audio_clips
            .push(TimelineClip::new(path, duration, start));
        self.selected = Some((ClipTrack::Audio, self.audio_clips.len() - 1));
    }

    /// Splits the selected clip (or the video clip under the playhead) at `self.playhead`.
    pub fn split_at_playhead(&mut self) {
        let ph = self.playhead;
        let target = self.selected.or_else(|| {
            self.video_clips
                .iter()
                .position(|c| ph > c.timeline_start + 0.1 && ph < c.timeline_end() - 0.1)
                .map(|i| (ClipTrack::Video, i))
        });

        let Some((track, idx)) = target else {
            return;
        };

        let list = match track {
            ClipTrack::Video => &mut self.video_clips,
            ClipTrack::SourceAudio => &mut self.source_audio_clips,
            ClipTrack::Audio => &mut self.audio_clips,
            ClipTrack::ExtraAudio(i) => match self.extra_audio.get_mut(i) {Some(v)=>v,None=>return},
        };

        let Some(clip) = list.get(idx).cloned() else {
            return;
        };

        if ph <= clip.timeline_start + 0.1 || ph >= clip.timeline_end() - 0.1 {
            return;
        }

        let offset = ph - clip.timeline_start;
        let split_file_pos = clip.start_in_file + offset;

        let mut left = clip.clone();
        left.end_in_file = split_file_pos;

        let mut right = clip;
        right.start_in_file = split_file_pos;
        right.timeline_start = ph;

        list[idx] = left;
        list.insert(idx + 1, right);
        self.selected = Some((track, idx + 1));
    }

    pub fn delete_selected(&mut self) {
        let Some((track, idx)) = self.selected.take() else {
            return;
        };
        match track {
            ClipTrack::Video => {
                if idx < self.video_clips.len() {
                    self.video_clips.remove(idx);
                    self.recompute_video_starts();
                }
            }
            ClipTrack::Audio => {
                if idx < self.audio_clips.len() {
                    self.audio_clips.remove(idx);
                }
            }
            ClipTrack::SourceAudio => {
                if idx < self.source_audio_clips.len() { self.source_audio_clips.remove(idx); }
            }
            ClipTrack::ExtraAudio(i) => {if let Some(v)=self.extra_audio.get_mut(i) {if idx<v.len(){v.remove(idx);}}}
        }
    }

    pub fn move_selected(&mut self, dir: isize) {
        let Some((track, idx)) = self.selected else {
            return;
        };
        let list = match track {
            ClipTrack::Video => &mut self.video_clips,
            ClipTrack::SourceAudio => &mut self.source_audio_clips,
            ClipTrack::Audio => &mut self.audio_clips,
            ClipTrack::ExtraAudio(i) => match self.extra_audio.get_mut(i) {Some(v)=>v,None=>return},
        };
        let target = idx as isize + dir;
        if target >= 0 && (target as usize) < list.len() && idx < list.len() {
            let t = target as usize;
            list.swap(idx, t);
            let mut cursor = 0.0;
            for clip in list {
                clip.timeline_start = cursor;
                cursor += clip.duration();
            }
            self.selected = Some((track, t));
        }
    }

    pub fn selected_audio_track(&self) -> Option<(ClipTrack,usize)> {
        let (track,index)=self.selected?;
        match track {
            ClipTrack::SourceAudio if index<self.source_audio_clips.len() => Some((track,index)),
            ClipTrack::Audio if index<self.audio_clips.len() => Some((track,index)),
            ClipTrack::ExtraAudio(i) if self.extra_audio.get(i).map(|v|index<v.len()).unwrap_or(false) => Some((track,index)),
            ClipTrack::Video => {
                let video=self.video_clips.get(index)?;
                self.source_audio_clips.iter().position(|a| a.path==video.path
                    && a.timeline_start<video.timeline_end() && a.timeline_end()>video.timeline_start)
                    .map(|i|(ClipTrack::SourceAudio,i))
                    .or(Some((ClipTrack::Video,index)))
            }
            _ => None,
        }
    }

    pub fn selected_audio_settings_mut(&mut self) -> Option<&mut TimelineClip> {
        let (track,index)=self.selected_audio_track()?;
        match track {
            ClipTrack::SourceAudio => self.source_audio_clips.get_mut(index),
            ClipTrack::Audio => self.audio_clips.get_mut(index),
            ClipTrack::ExtraAudio(i) => self.extra_audio.get_mut(i)?.get_mut(index),
            ClipTrack::Video => self.video_clips.get_mut(index),
        }
    }

    /// Returns true if the timeline can be exported instantly via `ffmpeg -c copy`.
    pub fn can_lossless_copy(&self) -> bool {
        if self.muted_tracks[0] || self.muted_tracks[1] { return false; }
        if self.video_clips.len() != 1 || self.source_audio_clips.len() != 1 || !self.audio_clips.is_empty() || self.extra_audio.iter().any(|v|!v.is_empty()) {
            return false;
        }
        let c = &self.video_clips[0];
        let a = &self.source_audio_clips[0];
        if c.timeline_start.abs()>0.001 { return false; }
        if a.path != c.path || (a.start_in_file-c.start_in_file).abs()>0.001
            || (a.end_in_file-c.end_in_file).abs()>0.001 || (a.timeline_start-c.timeline_start).abs()>0.001
            || a.muted || (a.volume-1.0).abs()>0.01 || a.fade_in>0.0 || a.fade_out>0.0 { return false; }
        !c.muted
            && (c.volume - 1.0).abs() < 0.01
            && c.fade_in < 0.05
            && c.fade_out < 0.05
            && c.video_fade_in <= 0.0
            && c.video_fade_out <= 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_tracks_accept_video_and_audio() {
        let mut editor=EditorState::default();
        editor.add_video_clip(PathBuf::from("video.mp4"),10.0);
        editor.add_audio_track();
        editor.transfer_dragged_clip(ClipDrag {track:ClipTrack::Video,index:0,
            pointer_x:0.0,start:0.0,guide:None,target:ClipTrack::ExtraAudio(0)});
        assert!(editor.video_at(2.0).is_some());
        editor.extra_audio[0].push(TimelineClip::new(PathBuf::from("audio.wav"),3.0,12.0));
        assert!(editor.video_at(13.0).is_none());
    }

    #[test]
    fn video_fades_follow_clip_time() {
        let mut clip=TimelineClip::new(PathBuf::from("video.mp4"),10.0,5.0);
        clip.video_fade_in=2.0;
        clip.video_fade_out=4.0;
        assert_eq!(EditorState::video_fade_opacity(&clip,5.0),1.0);
        assert_eq!(EditorState::video_fade_opacity(&clip,6.0),0.5);
        assert_eq!(EditorState::video_fade_opacity(&clip,15.0),1.0);
    }

    #[test]
    fn snap_uses_other_tracks_and_excludes_the_current_clip() {
        let edges=[
            ClipEdge{track:ClipTrack::Video,index:0,start:2.0,end:10.0},
            ClipEdge{track:ClipTrack::Audio,index:0,start:4.0,end:15.0},
        ];
        assert_eq!(nearest_snap(10.03,&edges,Some((ClipTrack::Audio,0)),Some(20.0),0.05),Some(10.0));
        assert_eq!(nearest_snap(15.01,&edges,Some((ClipTrack::Audio,0)),None,0.05),None);
        assert_eq!(nearest_snap(0.02,&edges,None,None,0.05),Some(0.0));
    }

    #[test]
    fn dragging_snaps_to_another_track_and_respects_neighbors() {
        let edges=[
            ClipEdge{track:ClipTrack::Video,index:0,start:0.0,end:10.0},
            ClipEdge{track:ClipTrack::Video,index:1,start:14.0,end:19.0},
            ClipEdge{track:ClipTrack::SourceAudio,index:0,start:0.0,end:12.0},
        ];
        let (start,guide)=moved_clip_start(10.03,5.0,ClipTrack::Video,1,&edges,30.0,0.1);
        assert_eq!((start,guide),(10.0,Some(10.0)));
        let (start,guide)=moved_clip_start(12.04,5.0,ClipTrack::Video,1,&edges,30.0,0.1);
        assert_eq!((start,guide),(12.0,Some(12.0)));
        let (start,_)=moved_clip_start(7.0,5.0,ClipTrack::Video,1,&edges,30.0,0.1);
        assert!(start>=10.0);
    }

    #[test]
    fn trimming_video_keeps_original_audio_and_project_duration() {
        let mut editor=EditorState::default();
        editor.add_video_clip(PathBuf::from("clip.mp4"),45.0);
        assert!(editor.can_lossless_copy());
        editor.video_clips[0].start_in_file=5.0;
        editor.video_clips[0].timeline_start=5.0;
        editor.video_clips[0].end_in_file=25.0;
        assert_eq!(editor.source_audio_clips[0].timeline_start,0.0);
        assert_eq!(editor.source_audio_clips[0].start_in_file,0.0);
        assert_eq!(editor.source_audio_clips[0].end_in_file,45.0);
        assert_eq!(editor.total_duration(),45.0);
        assert!(!editor.can_lossless_copy());
    }

    #[test]
    fn splitting_and_deleting_video_do_not_change_audio() {
        let mut editor=EditorState::default();
        editor.add_video_clip(PathBuf::from("clip.mp4"),30.0);
        editor.playhead=10.0;
        editor.split_at_playhead();
        editor.delete_selected();
        assert_eq!(editor.video_clips.len(),1);
        assert_eq!(editor.source_audio_clips.len(),1);
        assert_eq!(editor.source_audio_clips[0].duration(),30.0);
    }
}
