use crate::theme::{fonts::FLUENT_ICONS_FAMILY, icons, FluentTheme};
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};

pub fn percent_label(ui: &mut egui::Ui, value: f32) {
    ui.allocate_ui_with_layout(Vec2::new(48.0,20.0),egui::Layout::right_to_left(egui::Align::Center),|ui| {
        ui.add(egui::Label::new(egui::RichText::new(format!("{value:.0}%")).font(FontId::proportional(13.0)))
            .wrap_mode(egui::TextWrapMode::Extend));
    });
}

pub struct ControlsState {
    pub is_audio: bool,
    pub audio_title: String,
    pub audio_artist: String,
    pub audio_cover: Option<egui::TextureId>,
    pub is_paused: bool,
    pub position: f64,
    pub duration: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub is_fullscreen: bool,
    pub is_mini_player: bool,
    pub trim_mode: bool,
    pub trim_in: f64,
    pub trim_out: f64,
    pub show_queue: bool,
    pub show_eq: bool,
    pub show_info: bool,
    pub shuffle: bool,
    pub repeat: crate::settings::RepeatMode,
}

#[derive(Default)]
pub struct ControlsAction {
    pub toggle_play: bool,
    pub prev_track: bool,
    pub next_track: bool,
    pub seek_to: Option<f64>,
    pub skip_relative: Option<f64>,
    pub toggle_mute: bool,
    pub set_volume: Option<f64>,
    pub cycle_speed: bool,
    pub cycle_audio: bool,
    pub cycle_sub: bool,
    pub toggle_eq: bool,
    pub toggle_info: bool,
    pub toggle_queue: bool,
    pub toggle_fullscreen: bool,
    pub toggle_mini_player: bool,
    pub toggle_trim: bool,
    pub set_trim_in: Option<f64>,
    pub set_trim_out: Option<f64>,
    pub open_file: bool,
    pub toggle_shuffle: bool,
    pub cycle_repeat: bool,
}

pub fn format_time(seconds: f64) -> String {
    let total = seconds.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Renders the Windows 11 Media Player bottom control bar with:
/// - Hover-expanding timeline with timestamp tooltip
/// - Previous, -10s, Play/Pause, +30s, Next
/// - Left: Timestamp + Speed badge + Sub/Audio/EQ/Info
/// - Right: Volume slider, Mute, Queue, Scissors (Trim & Export), Mini-player, Fullscreen
pub fn show_controls(
    ui: &mut egui::Ui,
    theme: &FluentTheme,
    state: &ControlsState,
    alpha: f32,
) -> ControlsAction {
    let mut action = ControlsAction::default();
    if alpha <= 0.01 {
        return action;
    }

    let panel_height = 84.0;
    let max_rect = ui.max_rect();
    let panel_rect = Rect::from_min_max(
        Pos2::new(max_rect.left(), max_rect.bottom() - panel_height),
        max_rect.right_bottom(),
    );

    // Semi-transparent Fluent acrylic-like dark panel gradient
    let bg = Color32::from_rgba_unmultiplied(0x1C, 0x1C, 0x1C, (alpha * 228.0) as u8);
    let border = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, (alpha * 20.0) as u8);
    ui.painter().rect_filled(panel_rect, 0.0, bg);
    ui.painter().line_segment(
        [panel_rect.left_top(), panel_rect.right_top()],
        Stroke::new(1.0_f32, border),
    );

    // ─── Timeline (top of control bar) ───────────────────────────────────────
    let timeline_pad_x = 18.0;
    let timeline_y = panel_rect.top() + 18.0;
    let timeline_hit = if state.is_audio {
        Rect::from_min_max(Pos2::new(panel_rect.left()+44.0,timeline_y-10.0),
            Pos2::new(panel_rect.right()-44.0,timeline_y+10.0))
    } else {
        Rect::from_min_max(Pos2::new(panel_rect.left()+timeline_pad_x,timeline_y-10.0),
            Pos2::new(panel_rect.right()-timeline_pad_x,timeline_y+10.0))
    };
    if state.is_audio {
        ui.painter().text(timeline_hit.left_center()-Vec2::new(8.0,0.0),Align2::RIGHT_CENTER,
            format_time(state.position),FontId::proportional(13.0),Color32::from_gray(230));
        ui.painter().text(timeline_hit.right_center()+Vec2::new(8.0,0.0),Align2::LEFT_CENTER,
            format_time(state.duration),FontId::proportional(13.0),Color32::from_gray(230));
    }
    let tl_resp = ui.interact(timeline_hit, ui.id().with("wmp_timeline"), Sense::click_and_drag());
    let hovered = tl_resp.hovered() || tl_resp.dragged();

    let track_h = if hovered { 5.0 } else { 3.0 };
    let track_rect = Rect::from_center_size(
        Pos2::new(timeline_hit.center().x, timeline_y),
        Vec2::new(timeline_hit.width(), track_h),
    );

    let track_bg = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, (alpha * 65.0) as u8);
    ui.painter().rect_filled(track_rect, track_h * 0.5, track_bg);

    let frac = if state.duration > 0.0 {
        (state.position / state.duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let filled_w = track_rect.width() * frac;
    let filled_rect = Rect::from_min_size(track_rect.min, Vec2::new(filled_w, track_h));
    let accent = Color32::from_rgba_unmultiplied(
        theme.accent.r(),
        theme.accent.g(),
        theme.accent.b(),
        (alpha * 255.0) as u8,
    );
    ui.painter().rect_filled(filled_rect, track_h * 0.5, accent);

    // Thumb circle (normal mode) or classic WMP/Photos Trim bracket handles
    let thumb_pos = Pos2::new(track_rect.left() + filled_w, timeline_y);
    if state.trim_mode && state.duration > 0.0 {
        let trim_blue = Color32::from_rgb(0x00, 0x78, 0xD4);
        let trim_glow = Color32::from_rgb(0x28, 0x99, 0xF5);
        let in_frac = (state.trim_in / state.duration).clamp(0.0, 1.0) as f32;
        let out_frac = (state.trim_out / state.duration).clamp(in_frac as f64, 1.0) as f32;
        let in_x = track_rect.left() + track_rect.width() * in_frac;
        let out_x = track_rect.left() + track_rect.width() * out_frac;

        // Dim unselected regions outside [in, out]
        let dim = Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 130);
        ui.painter().rect_filled(
            Rect::from_min_max(track_rect.left_top(), Pos2::new(in_x, track_rect.bottom())),
            0.0,
            dim,
        );
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(out_x, track_rect.top()), track_rect.right_bottom()),
            0.0,
            dim,
        );

        // Highlighted blue selection range bar connecting In and Out
        let range_rect = Rect::from_min_max(
            Pos2::new(in_x, timeline_y - 3.0),
            Pos2::new(out_x, timeline_y + 3.0),
        );
        ui.painter().rect_filled(range_rect, 2.0, trim_blue);

        // Subtle center grip pill (like classic Photos/WMP Trim bar)
        if out_x - in_x > 46.0 {
            let grip = Rect::from_center_size(range_rect.center(), Vec2::new(34.0, 7.0));
            ui.painter().rect_filled(grip, 3.0, trim_glow);
            for dx in [-8.0, 0.0, 8.0] {
                ui.painter().circle_filled(grip.center() + Vec2::new(dx, 0.0), 1.3, Color32::WHITE);
            }
        }

        // Draggable In handle (left blue flag below track)
        let in_rect = Rect::from_min_size(Pos2::new(in_x - 10.0, timeline_y - 2.0), Vec2::new(14.0, 22.0));
        let in_resp = ui.interact(in_rect, ui.id().with("trim_in_handle"), Sense::drag());
        let in_col = if in_resp.hovered() || in_resp.dragged() { trim_glow } else { trim_blue };
        ui.painter().rect_filled(in_rect, 3.0, in_col);
        ui.painter().line_segment(
            [Pos2::new(in_x, timeline_y - 5.0), Pos2::new(in_x, timeline_y + 18.0)],
            Stroke::new(2.0_f32, trim_glow),
        );
        if in_resp.dragged() {
            if let Some(p) = in_resp.interact_pointer_pos() {
                let f = ((p.x - track_rect.left()) / track_rect.width()).clamp(0.0, out_frac as f32) as f64;
                action.set_trim_in = Some(f * state.duration);
                action.seek_to = Some(f * state.duration);
            }
        }

        // Draggable Out handle (right blue flag below track)
        let out_rect = Rect::from_min_size(Pos2::new(out_x - 4.0, timeline_y - 2.0), Vec2::new(14.0, 22.0));
        let out_resp = ui.interact(out_rect, ui.id().with("trim_out_handle"), Sense::drag());
        let out_col = if out_resp.hovered() || out_resp.dragged() { trim_glow } else { trim_blue };
        ui.painter().rect_filled(out_rect, 3.0, out_col);
        ui.painter().line_segment(
            [Pos2::new(out_x, timeline_y - 5.0), Pos2::new(out_x, timeline_y + 18.0)],
            Stroke::new(2.0_f32, trim_glow),
        );
        if out_resp.dragged() {
            if let Some(p) = out_resp.interact_pointer_pos() {
                let f = ((p.x - track_rect.left()) / track_rect.width()).clamp(in_frac as f32, 1.0) as f64;
                action.set_trim_out = Some(f * state.duration);
                action.seek_to = Some(f * state.duration);
            }
        }

        // Classic blue circular playhead pin above track
        let pin_center = Pos2::new(thumb_pos.x, timeline_y - 16.0);
        ui.painter().line_segment(
            [Pos2::new(thumb_pos.x, timeline_y - 8.0), Pos2::new(thumb_pos.x, timeline_y + 4.0)],
            Stroke::new(2.0_f32, trim_glow),
        );
        ui.painter().circle_filled(pin_center, 8.0, Color32::from_rgb(0x10, 0x10, 0x10));
        ui.painter().circle_stroke(pin_center, 8.0, Stroke::new(2.5_f32, trim_glow));
    } else {
        let thumb_r = if hovered { 7.5 } else { 5.5 };
        ui.painter().circle_filled(
            thumb_pos,
            thumb_r,
            Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, (alpha * 255.0) as u8),
        );
        ui.painter().circle_filled(thumb_pos, thumb_r - 2.5, accent);
    }

    // Hover timestamp tooltip & scrubbing
    if let Some(pointer) = tl_resp.hover_pos() {
        let hover_frac = ((pointer.x - track_rect.left()) / track_rect.width()).clamp(0.0, 1.0) as f64;
        let hover_time = hover_frac * state.duration;
        if tl_resp.clicked() || tl_resp.dragged() {
            action.seek_to = Some(hover_time);
        }
        let tip_text = format_time(hover_time);
        let tip_rect = Rect::from_center_size(
            Pos2::new(pointer.x.clamp(track_rect.left() + 26.0, track_rect.right() - 26.0), timeline_y - 24.0),
            Vec2::new(54.0, 22.0),
        );
        ui.painter().rect_filled(
            tip_rect,
            4.0,
            Color32::from_rgba_unmultiplied(0x28, 0x28, 0x28, (alpha * 240.0) as u8),
        );
        ui.painter().rect_stroke(
            tip_rect,
            4.0,
            Stroke::new(1.0_f32, border),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            tip_rect.center(),
            Align2::CENTER_CENTER,
            tip_text,
            FontId::proportional(11.5),
            Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, (alpha * 240.0) as u8),
        );
    }

    // ─── Bottom Buttons Row ──────────────────────────────────────────────────
    let row_y = panel_rect.bottom() - 32.0;
    let fg = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, (alpha * 240.0) as u8);
    let fg_dim = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, (alpha * 180.0) as u8);

    let draw_icon_btn = |ui: &mut egui::Ui, center: Pos2, size: f32, glyph: &str, glyph_size: f32, active: bool, id: &str, tip: &str| {
        let rect = Rect::from_center_size(center, Vec2::splat(size));
        let resp = ui.interact(rect, ui.id().with(id), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 6.0, theme.surface_hover);
        } else if active {
            ui.painter().rect_filled(
                rect,
                6.0,
                Color32::from_rgba_unmultiplied(theme.accent.r(), theme.accent.g(), theme.accent.b(), 40),
            );
        }
        let color = if active { accent } else { fg };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            glyph,
            FontId::new(glyph_size, FontFamily::Name(FLUENT_ICONS_FAMILY.into())),
            color,
        );
        resp.on_hover_text(tip)
    };

    if state.is_audio {
        let compact=panel_rect.width()<900.0;
        let thumb=Rect::from_center_size(Pos2::new(panel_rect.left()+22.0,row_y),Vec2::splat(34.0));
        ui.painter().rect_filled(thumb,5.0,Color32::from_rgb(44,48,57));
        if let Some(id)=state.audio_cover {
            egui::Image::from_texture((id,thumb.size())).corner_radius(5).paint_at(ui,thumb);
        } else {
            ui.painter().text(thumb.center(),Align2::CENTER_CENTER,"♫",FontId::proportional(17.0),fg);
        }
        let cx=panel_rect.center().x;
        let title_rect=Rect::from_min_max(Pos2::new(thumb.right()+7.0,row_y-18.0),
            Pos2::new((cx-if compact {70.0} else {145.0}).max(thumb.right()+7.0),row_y+21.0));
        if title_rect.width()>0.0 {
            let p=ui.painter().with_clip_rect(title_rect);
            p.text(title_rect.left_top()+Vec2::new(0.0,2.0),Align2::LEFT_TOP,&state.audio_title,FontId::proportional(14.0),fg);
            p.text(title_rect.left_bottom()-Vec2::new(0.0,1.0),Align2::LEFT_BOTTOM,&state.audio_artist,FontId::proportional(12.0),fg_dim);
        }
        for (offset,glyph,id,tip,active) in [
            (-132.0_f32,icons::SHUFFLE,"music_shuffle","Losowo",state.shuffle),
            (-94.0,icons::PREVIOUS,"music_prev","Poprzedni",false),
            (-56.0,icons::SKIP_BACK_10,"music_back","Cofnij 10 s",false),
            (56.0,icons::SKIP_FORWARD_30,"music_forward","Przewiń 30 s",false),
            (94.0,icons::NEXT,"music_next","Następny",false),
            (132.0,if state.repeat==crate::settings::RepeatMode::One {icons::REPEAT_ONE} else {icons::REPEAT_ALL},
             "music_repeat","Powtarzanie",state.repeat!=crate::settings::RepeatMode::Off)] {
            if compact && id!="music_prev" && id!="music_next" {continue;}
            let offset=if compact {offset.signum()*44.0} else {offset};
            if draw_icon_btn(ui,Pos2::new(cx+offset,row_y),32.0,glyph,14.0,active,id,tip).clicked() {
                match id {
                    "music_shuffle"=>action.toggle_shuffle=true,"music_prev"=>action.prev_track=true,
                    "music_back"=>action.skip_relative=Some(-10.0),"music_forward"=>action.skip_relative=Some(30.0),
                    "music_next"=>action.next_track=true,_=>action.cycle_repeat=true
                }
            }
        }
        let play=Rect::from_center_size(Pos2::new(cx,row_y),Vec2::splat(42.0));
        let resp=ui.interact(play,ui.id().with("music_play"),Sense::click());
        ui.painter().circle_filled(play.center(),20.0,accent);
        ui.painter().text(play.center(),Align2::CENTER_CENTER,if state.is_paused {icons::PLAY} else {icons::PAUSE},
            FontId::new(16.0,FontFamily::Name(FLUENT_ICONS_FAMILY.into())),Color32::from_gray(15));
        if resp.clicked(){action.toggle_play=true;}
        let right=panel_rect.right()-20.0;
        if !compact && draw_icon_btn(ui,Pos2::new(right,row_y),30.0,if state.is_fullscreen {icons::EXIT_FULL_SCREEN} else {icons::FULL_SCREEN},
            14.0,false,"music_full","Pełny ekran").clicked(){action.toggle_fullscreen=true;}
        if !compact && draw_icon_btn(ui,Pos2::new(right-43.0,row_y),30.0,icons::EQUALIZER,14.0,state.show_eq,"music_eq","Korektor").clicked(){action.toggle_eq=true;}
        if draw_icon_btn(ui,Pos2::new(right-if compact {0.0} else {86.0},row_y),30.0,icons::QUEUE,15.0,state.show_queue,"music_queue","Kolejka").clicked(){action.toggle_queue=true;}
        let vr=Rect::from_center_size(Pos2::new(right-if compact {87.0} else {202.0},row_y),Vec2::new(if compact {36.0} else {52.0},20.0));
        let resp=ui.interact(vr,ui.id().with("music_volume"),Sense::click_and_drag());
        let y=vr.center().y;
        ui.painter().line_segment([vr.left_center(),vr.right_center()],Stroke::new(3.0_f32,Color32::from_gray(85)));
        let x=vr.left()+vr.width()*(state.volume/200.0).clamp(0.0,1.0) as f32;
        ui.painter().line_segment([Pos2::new(vr.left(),y),Pos2::new(x,y)],Stroke::new(3.0_f32,accent));
        ui.painter().circle_filled(Pos2::new(x,y),4.0,accent);
        if resp.clicked() || resp.dragged() {
            if let Some(p)=resp.interact_pointer_pos(){action.set_volume=Some((((p.x-vr.left())/vr.width()).clamp(0.0,1.0)*200.0) as f64);}
        }
        {
            let percent=Rect::from_center_size(Pos2::new(right-if compact {47.0} else {145.0},row_y),Vec2::new(42.0,22.0));
            ui.painter().text(percent.right_center(),Align2::RIGHT_CENTER,format!("{:.0}%",state.volume),
                FontId::proportional(13.0),fg);
        }
        if draw_icon_btn(ui,Pos2::new(right-if compact {123.0} else {255.0},row_y),28.0,icons::volume_icon(state.volume,state.muted),14.0,
            state.muted,"music_mute","Wycisz").clicked(){action.toggle_mute=true;}
        return action;
    }

    // Left: timestamp + speed + track/EQ/info controls
    let time_str = format!("{} / {}", format_time(state.position), format_time(state.duration));
    let time_rect=ui.painter().text(
        Pos2::new(panel_rect.left() + 18.0, row_y),
        Align2::LEFT_CENTER,
        time_str,
        FontId::proportional(13.5),
        fg,
    );

    let lx = (panel_rect.left() + 132.0).max(time_rect.right()+27.0);
    let speed_rect = Rect::from_center_size(Pos2::new(lx, row_y), Vec2::new(42.0, 26.0));
    let speed_resp = ui.interact(speed_rect, ui.id().with("btn_speed"), Sense::click());
    if speed_resp.hovered() {
        ui.painter().rect_filled(speed_rect, 5.0, theme.surface_hover);
    }
    let speed_label = if (state.speed - state.speed.round()).abs() < 0.01 {
        format!("{}x", state.speed as i32)
    } else {
        format!("{}x", state.speed)
    };
    ui.painter().text(
        speed_rect.center(),
        Align2::CENTER_CENTER,
        speed_label,
        FontId::proportional(12.0),
        if (state.speed - 1.0).abs() > 0.01 { accent } else { fg },
    );
    if speed_resp.on_hover_text("Prędkość odtwarzania").clicked() {
        action.cycle_speed = true;
    }

    if draw_icon_btn(ui, Pos2::new(lx + 42.0, row_y), 32.0, icons::SUBTITLES, 14.0, false, "btn_sub", "Przełącz napisy").clicked() {
        action.cycle_sub = true;
    }
    if draw_icon_btn(ui, Pos2::new(lx + 76.0, row_y), 32.0, icons::AUDIO_TRACK, 14.0, false, "btn_audio", "Przełącz ścieżkę audio").clicked() {
        action.cycle_audio = true;
    }
    if draw_icon_btn(ui, Pos2::new(lx + 110.0, row_y), 32.0, icons::EQUALIZER, 14.0, state.show_eq, "btn_eq", "Korektor graficzny (EQ)").clicked() {
        action.toggle_eq = true;
    }
    if draw_icon_btn(ui, Pos2::new(lx + 144.0, row_y), 32.0, icons::INFO, 14.0, state.show_info, "btn_info", "Właściwości pliku").clicked() {
        action.toggle_info = true;
    }

    // Center: Prev, -10s, Play/Pause (accent circle), +30s, Next
    let cx = panel_rect.center().x;
    if panel_rect.width()>=1000.0 && draw_icon_btn(ui,Pos2::new(cx-132.0,row_y),32.0,icons::SHUFFLE,14.0,state.shuffle,"btn_shuffle","Losowo").clicked() {
        action.toggle_shuffle=true;
    }
    if panel_rect.width()>=1000.0 && draw_icon_btn(ui,Pos2::new(cx+132.0,row_y),32.0,
        if state.repeat==crate::settings::RepeatMode::One {icons::REPEAT_ONE} else {icons::REPEAT_ALL},
        14.0,state.repeat!=crate::settings::RepeatMode::Off,"btn_repeat","Powtarzanie").clicked() {
        action.cycle_repeat=true;
    }

    if draw_icon_btn(ui, Pos2::new(cx - 94.0, row_y), 34.0, icons::PREVIOUS, 14.0, false, "btn_prev", "Poprzedni plik").clicked() {
        action.prev_track = true;
    }
    if draw_icon_btn(ui, Pos2::new(cx - 56.0, row_y), 36.0, icons::SKIP_BACK_10, 17.0, false, "btn_back10", "Cofnij 10 s").clicked() {
        action.skip_relative = Some(-10.0);
    }

    // Main circular Play/Pause button
    let play_rect = Rect::from_center_size(Pos2::new(cx, row_y), Vec2::splat(44.0));
    let play_resp = ui.interact(play_rect, ui.id().with("btn_play"), Sense::click());
    let play_bg = if play_resp.hovered() {
        theme.accent_hover
    } else {
        accent
    };
    ui.painter().circle_filled(play_rect.center(), 21.0, play_bg);
    let play_glyph = if state.is_paused { icons::PLAY } else { icons::PAUSE };
    ui.painter().text(
        play_rect.center() + Vec2::new(if state.is_paused { 1.0 } else { 0.0 }, 0.0),
        Align2::CENTER_CENTER,
        play_glyph,
        FontId::new(16.0, FontFamily::Name(FLUENT_ICONS_FAMILY.into())),
        Color32::from_rgb(0x10, 0x10, 0x10),
    );
    if play_resp.on_hover_text("Odtwórz / Pauza (Spacja)").clicked() {
        action.toggle_play = true;
    }

    if draw_icon_btn(ui, Pos2::new(cx + 56.0, row_y), 36.0, icons::SKIP_FORWARD_30, 17.0, false, "btn_fwd30", "Przewiń 30 s").clicked() {
        action.skip_relative = Some(30.0);
    }
    if draw_icon_btn(ui, Pos2::new(cx + 94.0, row_y), 34.0, icons::NEXT, 14.0, false, "btn_next", "Następny plik").clicked() {
        action.next_track = true;
    }

    // Right side: Volume, Mute, Queue, Scissors (Trim & Export), Mini-player, Fullscreen
    let rx = panel_rect.right() - 28.0;
    let fs_glyph = if state.is_fullscreen { icons::EXIT_FULL_SCREEN } else { icons::FULL_SCREEN };
    if draw_icon_btn(ui, Pos2::new(rx, row_y), 34.0, fs_glyph, 15.0, state.is_fullscreen, "btn_fs", "Pełny ekran (F11)").clicked() {
        action.toggle_fullscreen = true;
    }
    if draw_icon_btn(ui, Pos2::new(rx - 38.0, row_y), 34.0, icons::MINI_PLAYER, 15.0, state.is_mini_player, "btn_mini", "Mini-odtwarzacz (Always on Top)").clicked() {
        action.toggle_mini_player = true;
    }
    if draw_icon_btn(ui, Pos2::new(rx - 76.0, row_y), 34.0, icons::SCISSORS, 15.0, state.trim_mode, "btn_trim", "Przytnij i eksportuj").clicked() {
        action.toggle_trim = true;
    }
    if draw_icon_btn(ui, Pos2::new(rx - 114.0, row_y), 34.0, icons::QUEUE, 15.0, state.show_queue, "btn_queue", "Kolejka odtwarzania").clicked() {
        action.toggle_queue = true;
    }

    // Volume slider
    let vol_slider_rect = Rect::from_center_size(Pos2::new(rx - 227.0, row_y), Vec2::new(66.0, 20.0));
    let vol_resp = ui.interact(vol_slider_rect, ui.id().with("vol_slider"), Sense::click_and_drag());
    let vol_track = Rect::from_center_size(vol_slider_rect.center(), Vec2::new(62.0, 3.5));
    ui.painter().rect_filled(vol_track, 2.0, track_bg);
    let vol_frac = if state.muted { 0.0 } else { (state.volume / 200.0).clamp(0.0, 1.0) as f32 };
    let vol_fill = Rect::from_min_size(vol_track.min, Vec2::new(vol_track.width() * vol_frac, 3.5));
    ui.painter().rect_filled(vol_fill, 2.0, accent);
    ui.painter().circle_filled(
        Pos2::new(vol_fill.right(), vol_track.center().y),
        if vol_resp.hovered() || vol_resp.dragged() { 6.0 } else { 4.5 },
        fg,
    );
    if vol_resp.clicked() || vol_resp.dragged() {
        if let Some(pos) = vol_resp.interact_pointer_pos() {
            let new_vol = ((pos.x - vol_track.left()) / vol_track.width()).clamp(0.0, 1.0) * 200.0;
            action.set_volume = Some(new_vol as f64);
        }
    }

    let vol_glyph = icons::volume_icon(state.volume, state.muted);
    let percent=Rect::from_center_size(Pos2::new(rx-164.0,row_y),Vec2::new(52.0,22.0));
    ui.painter().text(percent.right_center(),Align2::RIGHT_CENTER,format!("{:.0}%",state.volume),
        FontId::proportional(13.0),fg);
    if draw_icon_btn(ui, Pos2::new(rx - 280.0, row_y), 34.0, vol_glyph, 15.0, state.muted, "btn_mute", "Wycisz (M)").clicked() {
        action.toggle_mute = true;
    }

    action
}
