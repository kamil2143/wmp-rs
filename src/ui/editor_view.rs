use crate::editor::{ClipDrag, ClipEdge, ClipTrack, EditorState, TimelineClip, moved_clip_start, nearest_snap};
use crate::editor::waveform::Waveform;
use crate::mpv::MpvGlRenderer;
use crate::theme::FluentTheme;
use crate::ui::audio_view::is_audio_file;
use crate::ui::editor_icons::{self as icons, Glyph};
use egui::{
    Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2,
};
use std::path::PathBuf;
use std::sync::Arc;

fn semibold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("SegoeUISemibold".into()))
}

fn square_checkbox(ui: &mut egui::Ui, checked: &mut bool, label: &str) {
    ui.horizontal(|ui| {
        let (r, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
        let p = ui.painter();
        p.rect_filled(r, 3.0, if *checked { Color32::from_rgb(45, 145, 225) } else { Color32::from_rgb(38, 40, 47) });
        p.rect_stroke(r, 3.0, Stroke::new(1.0_f32, Color32::from_gray(155)), egui::StrokeKind::Inside);
        if *checked {
            p.line_segment([r.left_center()+Vec2::new(4.0,0.0), r.center()+Vec2::new(-1.0,4.0)], Stroke::new(2.0_f32,Color32::WHITE));
            p.line_segment([r.center()+Vec2::new(-1.0,4.0), r.right_top()+Vec2::new(-4.0,5.0)], Stroke::new(2.0_f32,Color32::WHITE));
        }
        let text = ui.add(egui::Label::new(label).sense(Sense::click()));
        if response.clicked() || text.clicked() { *checked = !*checked; }
    });
}

#[derive(Default)]
pub struct EditorAction {
    pub close: bool,
    pub back_to_player: bool,
    pub toggle_export_modal: bool,
    pub pick_media_files: bool,
    pub add_bin_to_video: Option<PathBuf>,
    pub add_bin_to_audio: Option<PathBuf>,
    pub toggle_play: bool,
    pub seek_relative: Option<f64>,
    pub seek_playhead: Option<f64>,
    pub scrub_source: Option<(PathBuf, f64, f64)>,
    pub scrubbing: bool,
}

// Draw a source-time interval. Gain and fades are evaluated in clip time.
fn paint_wave(ui: &egui::Ui, rect: Rect, wave: &Waveform, clip: &TimelineClip,
              from: f64, to: f64, color: Color32) {
    if rect.width() < 2.0 || to <= from || wave.duration <= 0.0 { return; }
    if wave.peaks.is_empty() { return; }
    let columns = (rect.width() as usize * 2).clamp(2, 1000);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let max_peak = wave.peaks.iter().copied().fold(0.0_f32, f32::max);
    let display_gain = if max_peak > 0.0001 {(0.88/max_peak).clamp(1.0,8.0)} else {1.0};
    let mut mesh = egui::Mesh::default();
    for i in 0..=columns {
        let fraction = i as f64 / columns as f64;
        let t = from + (to-from)*fraction;
        let pos = (t / wave.duration * wave.peaks.len() as f64).clamp(0.0,(wave.peaks.len()-1) as f64);
        let lo=pos.floor() as usize;
        let hi=(lo+1).min(wave.peaks.len()-1);
        let mix=(pos-lo as f64) as f32;
        let peak=wave.peaks[lo]*(1.0-mix)+wave.peaks[hi]*mix;
        let fade_in=if clip.fade_in>0.0 {((t-clip.start_in_file)/clip.fade_in).clamp(0.0,1.0)} else {1.0};
        let fade_out=if clip.fade_out>0.0 {((clip.end_in_file-t)/clip.fade_out).clamp(0.0,1.0)} else {1.0};
        let gain=if clip.muted {0.0} else {clip.volume as f64 * fade_in.min(fade_out)};
        let half=((peak as f64 * display_gain as f64 * gain).clamp(0.0,1.0) as f32 * rect.height()*0.46).max(0.35);
        let x=rect.left()+fraction as f32*rect.width();
        mesh.colored_vertex(Pos2::new(x,rect.center().y-half),color);
        mesh.colored_vertex(Pos2::new(x,rect.center().y+half),color);
        if i>0 {
            let n=(i*2) as u32;
            mesh.add_triangle(n-2,n-1,n);
            mesh.add_triangle(n-1,n+1,n);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn fmt_time_cs(seconds: f64) -> String {
    let s = seconds.max(0.0);
    let m = (s / 60.0).floor() as u64;
    let rem = s - (m as f64) * 60.0;
    format!("{m:02}:{rem:05.2}")
}

fn volume_scale(ui: &mut egui::Ui, value: &mut f32, vertical: bool) -> bool {
    let size = if vertical { Vec2::new(28.0, 112.0) } else { Vec2::new(140.0, 22.0) };
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let old = *value;
    if response.clicked() || response.dragged() {
        if let Some(p) = response.interact_pointer_pos() {
            let f = if vertical { (rect.bottom()-7.0-p.y)/(rect.height()-14.0) }
                else { (p.x-rect.left()-7.0)/(rect.width()-14.0) };
            *value = f.clamp(0.0, 1.0)*2.0;
        }
    }
    let (a,b) = if vertical {
        (Pos2::new(rect.center().x,rect.bottom()-7.0),Pos2::new(rect.center().x,rect.top()+7.0))
    } else {
        (Pos2::new(rect.left()+7.0,rect.center().y),Pos2::new(rect.right()-7.0,rect.center().y))
    };
    let thumb = a + (b-a)*(*value/2.0).clamp(0.0,1.0);
    let blue = Color32::from_rgb(76,173,238);
    let p=ui.painter();
    p.line_segment([a,b],Stroke::new(4.0_f32,Color32::from_rgb(76,78,88)));
    p.line_segment([a,thumb],Stroke::new(4.0_f32,blue));
    p.circle_filled(thumb,6.0,blue);
    p.circle_stroke(thumb,6.0,Stroke::new(1.0_f32,Color32::from_rgb(155,215,255)));
    *value != old
}


fn row(ui: &mut egui::Ui, clips: &mut [TimelineClip], track: ClipTrack, row_id: usize,
       area: Rect, x0: f32, width: f32, duration: f64, muted: bool,
       selected: &mut Option<(ClipTrack, usize)>, waves: &crate::editor::waveform::WaveformCache,
       thumbs: &mut crate::editor::thumbnails::Thumbnails,
       drag: &mut Option<ClipDrag>, edges: &[ClipEdge], playhead: f64,
       trim_guide: &mut Option<f64>,
       action: &mut EditorAction) -> bool {
    let mut changed = false;
    for (idx, clip) in clips.iter_mut().enumerate() {
        let audio = track != ClipTrack::Video && !clip.video_on_track;
        let left = x0 + (clip.timeline_start/duration) as f32 * width;
        let right = x0 + (clip.timeline_end()/duration) as f32 * width;
        let rect = Rect::from_min_max(Pos2::new(left, area.top()+2.0), Pos2::new(right.max(left+2.0), area.bottom()-2.0));
        let is_dragged=drag.as_ref().map(|d|d.track==track && d.index==idx).unwrap_or(false);
        if !rect.intersects(ui.clip_rect()) && !is_dragged { continue; }
        let fill = if row_id >= 2 { Color32::from_rgb(80,52,140) }
            else if audio { Color32::from_rgb(32,103,91) } else { Color32::from_rgb(39,93,149) };
        let p = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        p.rect_filled(rect, 5.0, fill);
        if !audio {
            let image_rect = Rect::from_min_max(Pos2::new(rect.left()+7.0, rect.top()+17.0), Pos2::new(rect.right()-7.0,rect.bottom()-2.0));
            if clip.audio_duration_resolved && image_rect.width() > 2.0 && image_rect.height() > 2.0 {
                if let Some(images) = thumbs.get(&clip.path, clip.source_duration, ui.ctx()) {
                    if !images.is_empty() {
                        let tiles = (image_rect.width()/55.0).ceil().clamp(1.0,200.0) as usize;
                        for n in 0..tiles {
                            let a = n as f64 / tiles as f64;
                            let b = (n+1) as f64 / tiles as f64;
                            let t = clip.start_in_file + (a+b)*0.5*clip.duration();
                            let index = ((t/clip.source_duration.max(0.1)*images.len() as f64) as usize).min(images.len()-1);
                            let dst = Rect::from_min_max(Pos2::new(image_rect.left()+a as f32*image_rect.width(),image_rect.top()),
                                Pos2::new(image_rect.left()+b as f32*image_rect.width(),image_rect.bottom()));
                            p.image(images[index].id(), dst, Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0)),Color32::WHITE);
                        }
                    }
                }
            }
            p.rect_filled(Rect::from_min_max(rect.min, Pos2::new(rect.right(),rect.top()+17.0)), 2.0, Color32::from_rgb(39,102,170));
        } else if let Some(w) = waves.get(&clip.path, ui.ctx()) {
            let wave_rect = Rect::from_min_max(Pos2::new(rect.left()+8.0,rect.top()+16.0),Pos2::new(rect.right()-8.0,rect.bottom()-3.0));
            paint_wave(ui, wave_rect, &w, clip, clip.start_in_file, clip.end_in_file,
                if row_id >= 2 { Color32::from_rgb(188,151,255) } else { Color32::from_rgb(47,189,169) });
        }
        if !audio {
            let name = if row_id == 1 { format!("Audio – {}",clip.display_name()) } else { clip.display_name() };
            p.with_clip_rect(rect.intersect(ui.clip_rect())).text(Pos2::new(rect.left()+10.0,rect.top()+2.0),
                Align2::LEFT_TOP, name, FontId::proportional(11.0), Color32::WHITE);
        } else {
            let name=if row_id==1 {
                let stem=clip.path.file_stem().map(|n|n.to_string_lossy().into_owned()).unwrap_or_else(||clip.display_name());
                format!("Audio – {stem}")
            } else {clip.display_name()};
            p.with_clip_rect(rect.intersect(ui.clip_rect())).text(Pos2::new(rect.left()+10.0,rect.top()+2.0),
                Align2::LEFT_TOP, name, FontId::proportional(10.0), Color32::WHITE);
        }
        if *selected == Some((track,idx)) {
            p.rect_stroke(rect, 5.0, Stroke::new(2.0_f32,Color32::from_rgb(47,128,237)), egui::StrokeKind::Inside);
        }
        if muted { p.rect_filled(rect, 5.0, Color32::from_black_alpha(140)); }
        let hit = 16.0_f32.min(rect.width()*0.35);
        let visual = 7.0_f32.min(hit);
        let l = Rect::from_min_max(rect.min,Pos2::new(rect.left()+hit,rect.bottom()));
        let r = Rect::from_min_max(Pos2::new(rect.right()-hit,rect.top()),rect.max);
        let lr = ui.interact(l, ui.id().with(("trim_l",row_id,idx)), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        let rr = ui.interact(r, ui.id().with(("trim_r",row_id,idx)), Sense::drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        for (x, active) in [(rect.left(),lr.hovered() || lr.dragged()),(rect.right(),rr.hovered() || rr.dragged())] {
            let tab=Rect::from_center_size(Pos2::new(x,rect.center().y),Vec2::new(visual+2.0,18.0));
            p.rect_filled(tab, 3.0, if active {Color32::WHITE} else if row_id==2 {Color32::from_rgb(156,119,221)} else if audio {Color32::from_rgb(47,189,169)} else {Color32::from_rgb(76,173,238)});
            p.line_segment([Pos2::new(tab.center().x,tab.top()+5.0),Pos2::new(tab.center().x,tab.bottom()-5.0)],
                Stroke::new(1.0_f32,Color32::from_rgb(34,75,120)));
        }
        let middle = Rect::from_min_max(Pos2::new(l.right(),rect.top()),Pos2::new(r.left(),rect.bottom()));
        let body=ui.interact(middle,ui.id().with(("clip",row_id,idx)),Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Grab);
        if body.clicked() { *selected = Some((track,idx)); }
        if body.drag_started() {
            let x=ui.input(|i|i.pointer.press_origin().map(|p|p.x).unwrap_or(rect.center().x))-x0;
            *drag=Some(ClipDrag {track,index:idx,pointer_x:x,start:clip.timeline_start,guide:None,target:track});
            *selected=Some((track,idx));
        }
        if let Some(d)=drag.as_mut().filter(|d|d.track==track && d.index==idx) {
            if body.dragged() {
                if let Some(pointer)=ui.input(|i|i.pointer.interact_pos()) {
                    let seconds_per_point=duration/width.max(1.0) as f64;
                    let proposed=d.start+(pointer.x-x0-d.pointer_x) as f64*seconds_per_point;
                    let target_index=if d.target==track {idx} else {usize::MAX};
                    let filtered:Vec<_>=edges.iter().copied().filter(|e|e.track!=track || e.index!=idx).collect();
                    let (start,guide)=moved_clip_start(proposed,clip.duration(),d.target,target_index,&filtered,playhead,9.0*seconds_per_point);
                    clip.timeline_start=start;
                    d.guide=guide;
                    *selected=Some((track,idx));
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    changed=true;
                }
            }
        }
        if lr.dragged() || rr.dragged() {
            action.scrubbing = true;
            let left_edge = lr.dragged();
            let raw_id=ui.id().with(("trim_raw",row_id,idx,left_edge));
            let current=if left_edge {clip.timeline_start} else {clip.timeline_end()};
            let cursor=ui.input(|i|i.pointer.interact_pos().map(|p|p.x-x0).unwrap_or(0.0));
            let (raw,anchor)=ui.data_mut(|d| {
                let cursor_id=raw_id.with("canvas_cursor");
                let previous=if lr.drag_started() || rr.drag_started() {cursor}
                    else {d.get_temp::<f32>(cursor_id).unwrap_or(cursor)};
                d.insert_temp(cursor_id,cursor);
                let delta=(cursor-previous) as f64*duration/width.max(1.0) as f64;
                let anchor_id=raw_id.with("playhead");
                let started=(left_edge && lr.drag_started()) || (!left_edge && rr.drag_started());
                let anchor=if started {playhead} else {d.get_temp::<f64>(anchor_id).unwrap_or(playhead)};
                d.insert_temp(anchor_id,anchor);
                let prev=if (left_edge && lr.drag_started()) || (!left_edge && rr.drag_started()) {current}
                    else {d.get_temp::<f64>(raw_id).unwrap_or(current)};
                let next=prev+delta;
                d.insert_temp(raw_id,next);
                (next,anchor)
            });
            let snap=nearest_snap(raw,edges,Some((track,idx)),Some(anchor),9.0*duration/width.max(1.0) as f64);
            let target=snap.unwrap_or(raw);
            let actual=if left_edge {
                let old=clip.start_in_file;
                let min_start=(old-clip.timeline_start).max(0.0);
                clip.start_in_file = (old+target-current).clamp(min_start,(clip.end_in_file-0.1).max(min_start));
                clip.timeline_start=(clip.timeline_start+clip.start_in_file-old).max(0.0);
                clip.timeline_start
            }
            else {
                clip.end_in_file = (clip.end_in_file+target-current).clamp(clip.start_in_file+0.1,clip.source_duration.max(clip.start_in_file+0.1));
                clip.timeline_end()
            };
            *trim_guide=snap.filter(|s|(actual-s).abs()<0.0001);
            *selected = Some((track,idx));
            let t = clip.timeline_start + if left_edge {0.0} else {clip.duration()};
            if track == ClipTrack::Video || clip.video_on_track {
                action.scrub_source = Some((clip.path.clone(),if left_edge {clip.start_in_file} else {clip.end_in_file},t));
            } else { action.seek_playhead = Some(t); }
            changed = true;
        }
    }
    changed
}

pub fn show_editor_view(ctx: &egui::Context, _theme: &FluentTheme, editor: &mut EditorState,
    gl_renderer: Option<&Arc<MpvGlRenderer>>, is_paused: bool, project_title: &str) -> EditorAction {
    let mut action = EditorAction::default();
    let undo = !ctx.wants_keyboard_input() && ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Z));
    if undo { editor.undo(); }
    let (pressed, down) = ctx.input(|i| (i.pointer.any_pressed(),i.pointer.any_down()));
    for clip in editor.video_clips.iter_mut().chain(editor.source_audio_clips.iter_mut()).chain(editor.audio_clips.iter_mut()).chain(editor.extra_audio.iter_mut().flatten()) {
        if !clip.audio_duration_resolved {
            if let Some(d) = editor.media_durations.get(&clip.path,ctx) {
                let full = (clip.end_in_file-clip.source_duration).abs()<0.01;
                clip.source_duration = d;
                clip.start_in_file = clip.start_in_file.min((d-0.1).max(0.0));
                clip.end_in_file = if full {d} else {clip.end_in_file.min(d).max(clip.start_in_file+0.1)};
                clip.audio_duration_resolved = true;
            }
        }
    }
    let before = editor.snapshot();
    editor.trim_guide=None;
    if !ctx.wants_keyboard_input() && !undo {
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Space) { action.toggle_play = true; }
            if i.key_pressed(egui::Key::S) && !i.modifiers.ctrl { editor.split_at_playhead(); }
            if i.key_pressed(egui::Key::Delete) { editor.delete_selected(); }
            if i.key_pressed(egui::Key::ArrowLeft) { action.seek_relative = Some(-0.1); }
            if i.key_pressed(egui::Key::ArrowRight) { action.seek_relative = Some(0.1); }
        });
    }

    egui::TopBottomPanel::top("editor_chrome").exact_height(crate::ui::titlebar::TITLEBAR_HEIGHT)
        .show(ctx, |ui| {
            let chrome=crate::ui::titlebar::show_titlebar(ctx,ui,project_title,true,false,false);
            if chrome.back { action.back_to_player=true; }
            if chrome.export { action.toggle_export_modal=true; }
            if chrome.close { action.close=true; }
        });
    if editor.zoom <= 0.0 { editor.zoom = 1.0; }
    let total = editor.total_duration();
    if !down { if let Some(drag)=editor.clip_drag.take() {editor.transfer_dragged_clip(drag);} }
    let mut edges: Vec<ClipEdge> = [
        (ClipTrack::Video,&editor.video_clips),
        (ClipTrack::SourceAudio,&editor.source_audio_clips),
        (ClipTrack::Audio,&editor.audio_clips),
    ].into_iter().flat_map(|(track,clips)| clips.iter().enumerate().map(move |(index,c)|
        ClipEdge {track,index,start:c.timeline_start,end:c.timeline_end()})).collect();
    for (i,clips) in editor.extra_audio.iter().enumerate() {
        edges.extend(clips.iter().enumerate().map(|(index,c)|ClipEdge {track:ClipTrack::ExtraAudio(i),index,start:c.timeline_start,end:c.timeline_end()}));
    }
    let panel_h = (ctx.screen_rect().height()*0.298).clamp(160.0,420.0);
    egui::TopBottomPanel::bottom("pro_timeline").exact_height(panel_h)
        .frame(egui::Frame::NONE.fill(Color32::from_rgb(13,12,15)).inner_margin(egui::Margin{left:10,right:10,top:2,bottom:10})).show(ctx, |ui| {
        let viewport=ui.available_rect_before_wrap();
        if ui.rect_contains_pointer(viewport) {
            let (dy, dx, shift, pointer)=ctx.input(|i|(i.smooth_scroll_delta.y,i.smooth_scroll_delta.x,i.modifiers.shift,i.pointer.hover_pos()));
            if dx.abs()>0.0 || (shift && dy.abs()>0.0) {
                editor.timeline_scroll=(editor.timeline_scroll-dx-if shift {dy} else {0.0}).max(0.0);
                ctx.input_mut(|i|i.smooth_scroll_delta=Vec2::ZERO);
            } else if dy.abs()>0.0 {
                let old=editor.zoom.clamp(0.25,8.0);
                let new=(old*(dy*0.005).exp()).clamp(0.25,8.0);
                let x=pointer.map(|p|p.x-viewport.left()-92.0).unwrap_or(0.0).max(0.0);
                editor.timeline_scroll=((x+editor.timeline_scroll)*(new/old)-x).max(0.0);
                editor.zoom=new;
                ctx.input_mut(|i|i.smooth_scroll_delta.y=0.0);
            }
        }
        let zoom = editor.zoom.clamp(0.25,8.0);
        let base = ui.available_width();
        let pixels_per_second = 24.0 * zoom;
        // Keep the time scale constant as the project grows. Extend the virtual
        // canvas ahead of the visible window, including during a drag.
        if down && (editor.clip_drag.is_some() || editor.timeline_dragging) {
            if let Some(p) = ctx.input(|i|i.pointer.hover_pos()).filter(|p| viewport.contains(*p)) {
                let speed = if p.x > viewport.right()-28.0 { 14.0 }
                    else if p.x < viewport.left()+110.0 { -14.0 } else { 0.0 };
                if speed != 0.0 {
                    editor.timeline_scroll=(editor.timeline_scroll+speed).max(0.0);
                    ctx.request_repaint_after(std::time::Duration::from_millis(16));
                }
            }
        }
        editor.timeline_extent=editor.timeline_extent.max(total+30.0)
            .max(((editor.timeline_scroll+(base-98.0).max(1.0))/pixels_per_second) as f64+30.0);
        let extent=editor.timeline_extent;
        let scroll=egui::ScrollArea::both().horizontal_scroll_offset(editor.timeline_scroll).auto_shrink([false,false]).show(ui, |ui| {
            let canvas_w = (extent as f32 * pixels_per_second + 98.0).max(base);
            let row_h = ((panel_h-47.0)/3.0).clamp(34.0,100.0);
            let (canvas,_) = ui.allocate_exact_size(Vec2::new(canvas_w,35.0+row_h*(3+editor.extra_audio.len()) as f32),Sense::hover());
            ui.painter().rect_filled(canvas,6.0,Color32::from_rgb(22,22,24));
            ui.painter().rect_stroke(canvas,6.0,Stroke::new(1.0_f32,Color32::from_rgb(50,50,58)),egui::StrokeKind::Inside);
            let x0 = canvas.left()+92.0;
            let width = (canvas.right()-x0-6.0).max(1.0);
            let ruler = Rect::from_min_size(Pos2::new(x0,canvas.top()),Vec2::new(width,35.0));
            let rr = ui.interact(ruler,ui.id().with("ruler"),Sense::click_and_drag());
            if rr.clicked() || rr.dragged() {
                if let Some(p) = rr.interact_pointer_pos() {
                    if rr.dragged() { action.scrubbing=true; }
                    let mut t = ((p.x-x0)/width).clamp(0.0,1.0) as f64 * extent;
                    editor.playhead_snap=nearest_snap(t,&edges,None,None,9.0*extent/width as f64);
                    if let Some(s)=editor.playhead_snap {t=s;}
                    editor.playhead=t; action.seek_playhead=Some(t);
                }
            } else if !down {editor.playhead_snap=None;}
            ui.painter().rect_filled(ruler,3.0,Color32::from_rgb(25,24,29));
            let desired = 95.0 / pixels_per_second;
            let decade = 10.0_f32.powf(desired.log10().floor());
            let step = [1.0_f32,2.0,5.0,10.0].into_iter().map(|n|n*decade)
                .find(|n| *n >= desired).unwrap_or(10.0*decade);
            let first = ((ui.clip_rect().left()-x0)/pixels_per_second/step).floor().max(0.0) as u64;
            let last = ((ui.clip_rect().right()-x0)/pixels_per_second/step).ceil().max(0.0) as u64;
            for n in first..=last {
                let time=n as f64 * step as f64;
                let x=x0+time as f32*pixels_per_second;
                ui.painter().line_segment([Pos2::new(x,ruler.bottom()-8.0),Pos2::new(x,ruler.bottom()-2.0)],Stroke::new(1.0_f32,Color32::from_gray(90)));
                {
                    let label=fmt_time_cs(time);
                    let galley=ui.painter().layout_no_wrap(label,FontId::monospace(11.0),Color32::from_gray(210));
                    let pos=Pos2::new(x+7.0,ruler.top()+11.0);
                    ui.painter().rect_filled(Rect::from_min_size(pos,galley.size()).expand(2.0),2.0,Color32::from_rgb(25,24,29));
                    ui.painter().galley(pos,galley,Color32::from_gray(190));
                }
            }
            let add=Rect::from_center_size(Pos2::new(canvas.left()+45.0,ruler.center().y),Vec2::new(72.0,23.0));
            if ui.put(add,egui::Button::new("+ Ścieżka")).clicked(){editor.add_audio_track();}
            let tracks:Vec<ClipTrack>= [ClipTrack::Video,ClipTrack::SourceAudio,ClipTrack::Audio].into_iter()
                .chain((0..editor.extra_audio.len()).map(ClipTrack::ExtraAudio)).collect();
            let pointer=ui.input(|i|i.pointer.interact_pos());
            let can_video=editor.clip_drag.as_ref().and_then(|d|editor.clips(d.track).and_then(|v|v.get(d.index)))
                .map(|c|!is_audio_file(&c.path)).unwrap_or(false);
            if let Some(d)=editor.clip_drag.as_mut() {
                if let Some(p)=pointer {
                    let n=((p.y-canvas.top()-35.0)/row_h).floor() as isize;
                    if n>=0 && (n as usize)<tracks.len() {
                        let target=tracks[n as usize];
                        if target!=ClipTrack::Video || can_video {d.target=target;}
                    }
                }
            }
            for (id,track) in tracks.into_iter().enumerate() {
                let label=if id==0 {"V1".to_owned()} else if id<3 {format!("A{id}")} else {format!("Ś{}",id-2)};
                let area=Rect::from_min_size(Pos2::new(x0,canvas.top()+35.0+id as f32*row_h),Vec2::new(width,row_h-3.0));
                let muted=if id<3 {editor.muted_tracks[id]} else {editor.extra_muted[id-3]};
                ui.painter().rect_filled(area,4.0,Color32::from_rgb(30,30,34));
                ui.painter().text(Pos2::new(canvas.left()+2.0,area.center().y),Align2::LEFT_CENTER,label,FontId::proportional(11.0),Color32::WHITE);
                let icon=Rect::from_center_size(Pos2::new(canvas.left()+44.0,area.center().y),Vec2::new(19.0,21.0));
                let response=ui.interact(icon,ui.id().with(("track_volume",id)),Sense::click());
                icons::draw(ui.painter(),icon,if id==0 {Glyph::Eye} else {Glyph::Audio},Color32::LIGHT_GRAY);
                if response.clicked() {
                    if id==0 {editor.muted_tracks[0]=!muted;}
                    else {ui.memory_mut(|m|m.toggle_popup(ui.id().with(("volume_popup",id))));}
                }
                if id>0 {
                    egui::popup::popup_below_widget(ui,ui.id().with(("volume_popup",id)),&response,
                        egui::popup::PopupCloseBehavior::CloseOnClickOutside,|ui|{
                        let mut volume=editor.clips_mut(track).and_then(|v|v.first()).map(|c|c.volume).unwrap_or(1.0);
                        ui.vertical_centered(|ui|{
                            crate::ui::controls::percent_label(ui,volume*100.0);
                            if volume_scale(ui,&mut volume,true) {
                                if let Some(v)=editor.clips_mut(track) {for c in v {c.volume=volume;}}
                            }
                        });
                    });
                }
                let m=Rect::from_center_size(Pos2::new(canvas.left()+65.0,area.center().y),Vec2::new(21.0,23.0));
                if ui.put(m,egui::Button::new("M").fill(if muted {Color32::from_rgb(0,120,212)} else {Color32::from_rgb(37,37,43)})).clicked() {
                    if id<3 {editor.muted_tracks[id]=!muted;} else {editor.extra_muted[id-3]=!muted;}
                }
                let clips=match track {
                    ClipTrack::Video=>&mut editor.video_clips,
                    ClipTrack::SourceAudio=>&mut editor.source_audio_clips,
                    ClipTrack::Audio=>&mut editor.audio_clips,
                    ClipTrack::ExtraAudio(i)=>&mut editor.extra_audio[i],
                };
                row(ui,clips,track,id,area,x0,width,extent,muted,&mut editor.selected,&editor.waveforms,&mut editor.thumbnails,&mut editor.clip_drag,&edges,editor.playhead,&mut editor.trim_guide,&mut action);
            }
            let x=x0+(editor.playhead/extent).clamp(0.0,1.0) as f32*width;
            ui.painter().line_segment([Pos2::new(x,ruler.bottom()-2.0),Pos2::new(x,canvas.bottom())],Stroke::new(2.0_f32,Color32::from_rgb(47,128,237)));
            ui.painter().circle_filled(Pos2::new(x,ruler.top()+3.0),4.0,Color32::from_rgb(47,128,237));
            if let Some(time)=editor.trim_guide.or_else(||editor.clip_drag.as_ref().and_then(|d|d.guide)).or(editor.playhead_snap) {
                let gx=x0+(time/extent) as f32*width;
                let ink=Color32::from_rgb(72,217,235);
                ui.painter().line_segment([Pos2::new(gx,ruler.bottom()),Pos2::new(gx,canvas.bottom())],Stroke::new(1.0_f32,ink));
                ui.painter().add(egui::Shape::convex_polygon(vec![Pos2::new(gx-5.0,ruler.top()+10.0),
                    Pos2::new(gx,ruler.top()+4.0),Pos2::new(gx+5.0,ruler.top()+10.0)],ink,Stroke::NONE));
            }
            if editor.playhead_snap.is_some() {
                ui.painter().circle_stroke(Pos2::new(x,ruler.top()+4.0),6.0,Stroke::new(1.5_f32,Color32::from_rgb(72,217,235)));
            }
        });
        editor.timeline_scroll=scroll.state.offset.x;
    });

    egui::SidePanel::left("pro_media").exact_width(278.0)
        .frame(egui::Frame::NONE.fill(Color32::from_rgb(13,12,15)).inner_margin(egui::Margin{left:10,right:10,top:8,bottom:10})).show(ctx, |ui| {
        let h=ui.available_height();
        egui::Frame::NONE.fill(Color32::from_rgb(27,26,31)).stroke(egui::Stroke::new(1.0_f32,Color32::from_rgb(52,51,58)))
            .corner_radius(6).inner_margin(10).show(ui, |ui| {
            ui.set_min_height((h-24.0).max(80.0));
            ui.label(egui::RichText::new("Media & Biblioteka").font(semibold(12.0)).color(Color32::WHITE));
            ui.add_space(8.0);
            let (import_rect,import_response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),23.0),Sense::click());
            ui.painter().rect_filled(import_rect,4.0,Color32::from_rgb(76,173,238));
            let ink=Color32::from_rgb(14,32,49);
            icons::draw(ui.painter(),Rect::from_center_size(import_rect.center()-Vec2::new(49.0,0.0),Vec2::splat(15.0)),Glyph::Plus,ink);
            ui.painter().text(import_rect.center()+Vec2::new(14.0,0.0),Align2::CENTER_CENTER,"Importuj multimedia",FontId::proportional(12.0),ink);
            if import_response.clicked(){action.pick_media_files=true;}
            ui.add_space(13.0);
            let (drop,_) = ui.allocate_exact_size(Vec2::new(ui.available_width(),78.0),Sense::hover());
            let border=Stroke::new(1.0_f32,Color32::from_rgb(78,78,87));
            for n in 0..((drop.width()/8.0) as usize) {
                let x=drop.left()+4.0+n as f32*8.0;
                for y in [drop.top(),drop.bottom()] {
                    ui.painter().line_segment([Pos2::new(x,y),Pos2::new((x+4.0).min(drop.right()),y)],border);
                }
            }
            for n in 0..((drop.height()/8.0) as usize) {
                let y=drop.top()+4.0+n as f32*8.0;
                for x in [drop.left(),drop.right()] {
                    ui.painter().line_segment([Pos2::new(x,y),Pos2::new(x,(y+4.0).min(drop.bottom()))],border);
                }
            }
            ui.painter().text(drop.center(),Align2::CENTER_CENTER,"Przeciągnij pliki multimedialne\nbezpośrednio do okna",FontId::proportional(11.0),Color32::from_rgb(170,170,180));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().show(ui, |ui| {
                for path in &editor.media_bin {
                    let audio=is_audio_file(path);
                    let duration=editor.media_durations.get(path,ctx);
                    let name=path.file_name().map(|n|n.to_string_lossy()).unwrap_or_default();
                    let (r,_) = ui.allocate_exact_size(Vec2::new(ui.available_width(),48.0),Sense::hover());
                    let thumb=Rect::from_min_size(r.min+Vec2::new(1.0,3.0),Vec2::new(44.0,44.0));
                    ui.painter().rect_filled(thumb,4.0,Color32::from_rgb(43,43,49));
                    let mut shown=false;
                    if !audio && duration.is_some() {
                        if let Some(images)=editor.thumbnails.get(path,duration.unwrap_or(30.0),ctx) {
                            if let Some(image)=images.first() {
                                ui.painter().image(image.id(),thumb,Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0)),Color32::WHITE);
                                shown=true;
                            }
                        }
                    }
                    if !shown {ui.painter().text(thumb.center(),Align2::CENTER_CENTER,if audio {"♫"} else {"▶"},FontId::proportional(20.0),Color32::LIGHT_GRAY);}
                    let label=Rect::from_min_max(Pos2::new(thumb.right()+6.0,r.top()),Pos2::new(r.right()-23.0,r.top()+29.0));
                    let text=ui.painter().layout(name.into_owned(),semibold(11.0),Color32::WHITE,label.width());
                    ui.painter().with_clip_rect(label).galley(label.min+Vec2::new(0.0,2.0),text,Color32::WHITE);
                    ui.interact(label,ui.id().with(("media_label",path)),Sense::hover()).on_hover_text(path.display().to_string());
                    ui.painter().text(Pos2::new(label.left(),r.top()+34.0),Align2::LEFT_CENTER,duration.map(fmt_time_cs).unwrap_or_else(||"…".into()),FontId::proportional(10.0),Color32::LIGHT_GRAY);
                    let plus=Rect::from_center_size(Pos2::new(r.right()-11.0,r.center().y),Vec2::new(21.0,23.0));
                    if ui.put(plus,egui::Button::new("+")).clicked(){
                        if audio {action.add_bin_to_audio=Some(path.clone());} else {action.add_bin_to_video=Some(path.clone());}
                    }
                    ui.add_space(5.0);
                }
            });
        });
    });


    egui::TopBottomPanel::bottom("pro_transport").exact_height(62.0)
        .frame(egui::Frame::NONE.fill(Color32::from_rgb(13,12,15)).inner_margin(egui::Margin{left:0,right:10,top:2,bottom:10})).show(ctx, |ui| {
        egui::Frame::NONE.fill(Color32::from_rgb(27,26,31)).stroke(egui::Stroke::new(1.0_f32,Color32::from_rgb(52,51,58)))
            .corner_radius(6).inner_margin(egui::Margin::symmetric(12,5)).show(ui, |ui| {
            let (r,_) = ui.allocate_exact_size(Vec2::new(ui.available_width(),34.0),Sense::hover());
            let put = |x:f32,w:f32| Rect::from_min_size(Pos2::new(x,r.top()),Vec2::new(w,34.0));
            let right=r.right();
            let compact=r.width()<700.0;
            let zoom_w=if compact {65.0} else {137.0};
            let audio_w=if compact {62.0} else {132.0};
            let tool_w=if compact {54.0} else {82.0};
            let zx=right-zoom_w;
            let ax=zx-audio_w-5.0;
            let dx=ax-tool_w-5.0;
            let sx=dx-tool_w-5.0;
            let time=put(r.left(),(sx-r.left()-130.0).clamp(0.0,160.0));
            if time.width()>55.0 {
                let current=fmt_time_cs(editor.playhead);
                let galley=ui.painter().layout_no_wrap(current,semibold(13.0),Color32::WHITE);
                let end=galley.size().x;
                ui.painter().galley(Pos2::new(time.left(),time.center().y-galley.size().y*0.5),galley,Color32::WHITE);
                ui.painter().text(Pos2::new(time.left()+end+2.0,time.center().y),Align2::LEFT_CENTER,
                    format!(" / {}",fmt_time_cs(total)),FontId::monospace(13.0),Color32::from_gray(200));
            }

            let cx=r.left()+r.width()*0.34-100.0;
            let controls = [(Glyph::Start,22.0),(Glyph::StepBack,22.0),(Glyph::Back,25.0),(if is_paused {Glyph::Play} else {Glyph::PlayPause},53.0),(Glyph::End,25.0),(Glyph::StepForward,22.0),(Glyph::End,22.0)];
            let mut x=cx;
            for (i,(glyph,w)) in controls.into_iter().enumerate() {
                let fill=if i==3 {Some(Color32::from_rgb(76,173,238))} else {None};
                let clicked = if i==2 || i==4 {
                    ui.put(put(x,w),egui::Button::new(if i==2 {"-5s"} else {"+5s"}).frame(false)).clicked()
                } else { icons::button(ui,put(x,w),glyph,fill,("transport",i)) };
                if clicked {
                    match i {0=>action.seek_playhead=Some(0.0),1=>action.seek_relative=Some(-0.04),2=>action.seek_relative=Some(-5.0),3=>action.toggle_play=true,4=>action.seek_relative=Some(5.0),5=>action.seek_relative=Some(0.04),_=>action.seek_playhead=Some(total)}
                }
                x+=w+2.0;
            }
            if icons::labeled_button(ui,put(sx,tool_w),Glyph::Split,if compact {"Podziel"} else {"Podziel (S)"},"split") { editor.split_at_playhead(); }
            if icons::labeled_button(ui,put(dx,tool_w),Glyph::Trash,if compact {"Usuń"} else {"Usuń (Del)"},"delete") { editor.delete_selected(); }
            let audio_rect=put(ax,audio_w);
            let enabled=editor.selected_audio_track().is_some();
            let response=ui.interact(audio_rect,ui.id().with("audio_button"),if enabled {Sense::click()} else {Sense::hover()});
            let popup_id=ui.id().with("audio_popup");
            if response.clicked(){ui.memory_mut(|m|m.toggle_popup(popup_id));}
            let fill=if response.hovered() && enabled {Color32::from_rgb(59,59,68)} else {Color32::from_rgb(37,37,43)};
            ui.painter().rect_filled(audio_rect.shrink(1.0),5.0,fill);
            let ink=if enabled {Color32::LIGHT_GRAY} else {Color32::GRAY};
            icons::draw(ui.painter(),Rect::from_center_size(Pos2::new(audio_rect.left()+12.0,audio_rect.center().y),Vec2::splat(15.0)),Glyph::Audio,ink);
            ui.painter().text(Pos2::new(audio_rect.left()+23.0,audio_rect.center().y),Align2::LEFT_CENTER,
                if compact {"Audio"} else {"Audio & Głośność"},FontId::proportional(11.0),ink);
            if !compact {icons::draw(ui.painter(),Rect::from_center_size(Pos2::new(audio_rect.right()-8.0,audio_rect.center().y),Vec2::splat(12.0)),Glyph::Down,ink);}
            let mut dir=0;
            egui::popup::popup_below_widget(ui,popup_id,&response,egui::popup::PopupCloseBehavior::CloseOnClickOutside,|ui|{
                ui.set_min_width(260.0);
                let visual = editor.selected_video_mut().map(|c| (c.video_fade_in_enabled, c.video_fade_out_enabled));
                let mut video_fades = visual;
                let mut fades = None;
                if let Some(c)=editor.selected_audio_settings_mut(){
                    let d=c.duration();
                    ui.horizontal(|ui| {
                        ui.label("Głośność");
                        crate::ui::controls::percent_label(ui,c.volume*100.0);
                    });
                    volume_scale(ui,&mut c.volume,false);
                    ui.checkbox(&mut c.muted,"Wycisz");
                    ui.add(egui::Slider::new(&mut c.fade_in,0.0..=d).text("Fade In (s)"));
                    if let Some((ref mut fi,_)) = video_fades.as_mut() {
                        square_checkbox(ui,fi,"Efekt dotyczy również wideo");
                    }
                    ui.add(egui::Slider::new(&mut c.fade_out,0.0..=d).text("Fade Out (s)"));
                    if let Some((_,ref mut fo)) = video_fades.as_mut() {
                        square_checkbox(ui,fo,"Efekt dotyczy również wideo");
                    }
                    fades=Some((c.fade_in,c.fade_out));
                    ui.horizontal(|ui|{if ui.button("←").clicked(){dir=-1;} if ui.button("→").clicked(){dir=1;}});
                }
                if let (Some((fi,fo)),Some((a,b)),Some(video)) = (video_fades,fades,editor.selected_video_mut()) {
                    video.video_fade_in_enabled=fi;
                    video.video_fade_out_enabled=fo;
                    video.video_fade_in=if fi {a} else {0.0};
                    video.video_fade_out=if fo {b} else {0.0};
                }
            });
            if dir!=0{editor.move_selected(dir);}
            let mut z=editor.zoom.clamp(0.25,8.0);
            let zoom_rect = |x:f32,w:f32| Rect::from_min_size(Pos2::new(x,r.top()),Vec2::new(w,22.0));
            let slider=zoom_rect(zx+26.0,(zoom_w-52.0).max(8.0));
            if icons::button(ui,zoom_rect(zx,18.0),Glyph::ZoomOut,None,"zoom_out"){z=(z/1.5).max(0.25);}
            let zr=ui.interact(slider,ui.id().with("colored_zoom"),Sense::click_and_drag());
            if zr.clicked() || zr.dragged() {
                if let Some(p)=zr.interact_pointer_pos() {
                    let f=((p.x-slider.left())/slider.width()).clamp(0.0,1.0);
                    z=0.25 * 32.0_f32.powf(f);
                }
            }
            let y=slider.center().y;
            let thumb_x=slider.left()+slider.width()*((z/0.25).ln()/32.0_f32.ln()).clamp(0.0,1.0);
            let p=ui.painter();
            p.line_segment([Pos2::new(slider.left(),y),Pos2::new(slider.right(),y)],Stroke::new(3.0_f32,Color32::from_rgb(76,78,88)));
            p.line_segment([Pos2::new(slider.left(),y),Pos2::new(thumb_x,y)],Stroke::new(3.0_f32,Color32::from_rgb(76,173,238)));
            p.circle_filled(Pos2::new(thumb_x,y),5.0,Color32::from_rgb(76,173,238));
            p.circle_stroke(Pos2::new(thumb_x,y),5.0,Stroke::new(1.0_f32,Color32::from_rgb(155,215,255)));
            if icons::button(ui,zoom_rect(right-18.0,18.0),Glyph::ZoomIn,None,"zoom_in"){z=(z*1.5).min(8.0);}
            ui.painter().text(Pos2::new(zx+zoom_w/2.0,r.bottom()-2.0),Align2::CENTER_CENTER,
                "Zoom osi czasu",FontId::proportional(9.0),Color32::LIGHT_GRAY);
            editor.zoom=z;
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(13,12,15))).show(ctx, |ui| {
        let available = ui.max_rect().shrink(12.0);
        let aspect = 16.0_f32 / 9.0;
        let (draw_w, draw_h) = if available.width() / available.height().max(1.0) > aspect {
            (available.height() * aspect, available.height())
        } else {
            (available.width(), available.width() / aspect)
        };
        let size = Vec2::new(draw_w.max(1.0), draw_h.max(1.0));
        let rect = Rect::from_center_size(available.center(), size);
        let current_video=editor.video_at(editor.playhead).or_else(||
            editor.video_at((editor.playhead-0.00001).max(0.0))
                .filter(|(_,c)|(editor.playhead-c.timeline_end()).abs()<0.001));
        if current_video.is_some() {
            if let Some(renderer)=gl_renderer {
                let r=renderer.clone();
                ui.painter().add(egui::PaintCallback {rect,callback:Arc::new(egui_glow::CallbackFn::new(move |info,painter| r.render_in_callback(&info,painter)))});
                if let Some((_,clip))=current_video {
                    let alpha=EditorState::video_fade_opacity(clip,editor.playhead);
                    if alpha>0.0 {ui.painter().rect_filled(rect,0.0,Color32::from_black_alpha((alpha*255.0) as u8));}
                }
                let time=Rect::from_min_size(rect.left_bottom()+Vec2::new(8.0,-29.0),Vec2::new(80.0,22.0));
                ui.painter().rect_filled(time,4.0,Color32::from_black_alpha(170));
                ui.painter().text(time.center(),Align2::CENTER_CENTER,fmt_time_cs(editor.playhead),
                    FontId::monospace(12.5),Color32::WHITE);
            }
        }
    });
    editor.timeline_dragging=action.scrubbing || editor.clip_drag.is_some();
    if !undo { editor.finish_edit_frame(before,pressed,down); }
    action
}