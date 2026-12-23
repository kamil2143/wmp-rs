use crate::export::{calc_target_video_kbps, reveal_in_explorer, target_resolution, ExportMode, ExportState, FpsOption, QualityPreset, ResolutionPreset};
use crate::theme::FluentTheme;
use egui::{Color32, FontId, Pos2, Stroke, Vec2};
use std::path::PathBuf;

pub struct ExportPanelState<'a> {
    pub in_sec: &'a mut f64,
    pub out_sec: &'a mut f64,
    pub duration: f64,
    pub source_file_size_bytes: u64,
    pub clip_lengths: Option<(f64, f64)>,
    pub mode: &'a mut ExportMode,
    pub target_mb: &'a mut f64,
    pub resolution: &'a mut ResolutionPreset,
    pub quality: &'a mut QualityPreset,
    pub fps: &'a mut FpsOption,
    pub output_path: &'a mut Option<PathBuf>,
    pub export_state: &'a ExportState,
    pub editor_mode: bool,
    pub can_lossless: bool,
}

#[derive(Default)]
pub struct ExportPanelAction {
    pub start_export: bool,
    pub cancel_export: bool,
    pub pick_output: bool,
    pub close: bool,
}

fn editor_text(p: &egui::Painter, at: Pos2, align: egui::Align2, text: impl ToString, size: f32, color: Color32) {
    p.text(at, align, text.to_string(), FontId::proportional(size), color);
}

fn editor_tile(ui: &egui::Ui, rect: egui::Rect, id: &str, title: &str, subtitle: Option<&str>, selected: bool, enabled: bool) -> bool {
    let response = ui.interact(rect, ui.id().with(id), if enabled {egui::Sense::click()} else {egui::Sense::hover()});
    let p = ui.painter();
    let fill = if response.hovered() && enabled {Color32::from_rgb(63,63,63)} else {Color32::from_rgb(51,51,51)};
    p.rect_filled(rect, 5.0, fill);
    if selected { p.rect_stroke(rect, 5.0, Stroke::new(1.5_f32, Color32::from_rgb(76,173,238)), egui::StrokeKind::Inside); }
    let ink = if enabled {Color32::WHITE} else {Color32::from_gray(135)};
    if let Some(sub) = subtitle {
        editor_text(p, Pos2::new(rect.center().x,rect.top()+14.0), egui::Align2::CENTER_CENTER, title, 12.0, ink);
        editor_text(p, Pos2::new(rect.center().x,rect.bottom()-11.0), egui::Align2::CENTER_CENTER, sub, 10.0, Color32::from_gray(185));
    } else {
        editor_text(p, rect.center(), egui::Align2::CENTER_CENTER, title, 10.5, ink);
    }
    enabled && response.clicked()
}

fn show_editor_export(ctx: &egui::Context, state: ExportPanelState<'_>) -> ExportPanelAction {
    let mut action = ExportPanelAction::default();
    let frame = egui::Frame::NONE.fill(Color32::from_rgb(40,40,40))
        .stroke(Stroke::new(1.0_f32,Color32::from_rgb(62,62,62)))
        .corner_radius(6).inner_margin(16);
    egui::Area::new(egui::Id::new("editor_export_reference")).order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_TOP,Vec2::new(-20.0,69.0))
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                let custom = *state.mode == ExportMode::TargetSize && (*state.target_mb-9.5).abs()>0.01 && (*state.target_mb-24.0).abs()>0.01;
                let running = matches!(state.export_state, ExportState::Running {..});
                let extra = if custom {30.0} else {0.0};
                let status_h = if matches!(state.export_state, ExportState::Idle) {0.0} else {35.0};
                let (r,_) = ui.allocate_exact_size(Vec2::new(324.0,359.0+extra+status_h),egui::Sense::hover());
                let at = |x:f32,y:f32| r.min+Vec2::new(x,y);
                let box_at = |x:f32,y:f32,w:f32,h:f32| egui::Rect::from_min_size(at(x,y),Vec2::new(w,h));
                let painter=ui.painter().clone();
                let p=&painter;
                editor_text(p,at(0.0,2.0),egui::Align2::LEFT_TOP,"Eksportuj wideo",15.0,Color32::WHITE);
                let desc = match state.clip_lengths {
                    Some((d,src)) if (d-src).abs()>0.1 => format!("Długość klipu: {d:.1} s (przycięto z {src:.1} s)"),
                    _ => format!("Długość projektu: {:.1} s",state.duration),
                };
                editor_text(p,at(0.0,24.0),egui::Align2::LEFT_TOP,desc,11.0,Color32::from_gray(183));
                p.line_segment([at(0.0,51.0),at(324.0,51.0)],Stroke::new(1.0_f32,Color32::from_gray(61)));
                let close=box_at(298.0,0.0,26.0,23.0);
                let cr=ui.interact(close,ui.id().with("close"),egui::Sense::click());
                let c=close.center();
                for (a,b) in [((-4.0,-4.0),(4.0,4.0)),((-4.0,4.0),(4.0,-4.0))] {
                    p.line_segment([c+Vec2::new(a.0,a.1),c+Vec2::new(b.0,b.1)],Stroke::new(1.0_f32,Color32::LIGHT_GRAY));
                }
                if cr.clicked(){action.close=true;}
                editor_text(p,at(0.0,63.0),egui::Align2::LEFT_TOP,"Wybierz jakość (szacowany rozmiar)",11.0,Color32::WHITE);
                let duration=state.duration.max(0.1);
                for i in 0..4 {
                    let (res,title,kbps)=match i {
                        0=>(ResolutionPreset::P480,"480p",1500.0),
                        1=>(ResolutionPreset::P720,"720p",3200.0),
                        2=>(ResolutionPreset::P1080,"1080p",6000.0),
                        _=>(ResolutionPreset::Original,"Oryginał (Lossless)",0.0),
                    };
                    let lossless=i==3;
                    let mb=if lossless {
                        let ratio=state.clip_lengths.map(|(d,s)|d/s.max(0.1)).unwrap_or(1.0);
                        state.source_file_size_bytes as f64 / 1048576.0 * ratio
                    } else {(kbps+160.0)*duration/8192.0};
                    let selected=if lossless {*state.mode==ExportMode::LosslessCopy}
                        else {*state.mode==ExportMode::Manual && *state.resolution==res};
                    let rect=box_at((i%2) as f32*166.0,82.0+(i/2) as f32*50.0,158.0,42.0);
                    if editor_tile(ui,rect,&format!("quality{i}"),title,Some(&format!("~{mb:.1} MB")),selected,!lossless || state.can_lossless) {
                        *state.mode=if lossless {ExportMode::LosslessCopy} else {ExportMode::Manual};
                        *state.resolution=res;
                        *state.quality=QualityPreset::Balanced;
                    }
                }
                editor_text(p,at(0.0,190.0),egui::Align2::LEFT_TOP,"Wyślij na platformę:",11.0,Color32::WHITE);
                for (i,(x,w,limit,label)) in [(0.0,90.0,9.5,"Discord (10 MB)"),(96.0,133.0,24.0,"Gmail / Facebook (25 MB)"),(235.0,89.0,50.0,"Własny limit...")].into_iter().enumerate() {
                    let selected=*state.mode==ExportMode::TargetSize && if i==2 {custom} else {(*state.target_mb-limit).abs()<0.01};
                    if editor_tile(ui,box_at(x,209.0,w,23.0),&format!("platform{i}"),label,None,selected,true) {
                        *state.mode=ExportMode::TargetSize;
                        *state.target_mb=limit;
                    }
                }
                if custom {
                    ui.put(box_at(0.0,236.0,125.0,23.0),egui::DragValue::new(state.target_mb).range(1.0..=10000.0).suffix(" MB"));
                    let res=target_resolution(calc_target_video_kbps(*state.target_mb,duration,128.0));
                    editor_text(p,at(138.0,248.0),egui::Align2::LEFT_CENTER,res.short_label(),11.0,Color32::LIGHT_GRAY);
                }
                let fps_y=249.0+extra;
                editor_text(p,at(0.0,fps_y+12.0),egui::Align2::LEFT_CENTER,"Klatki na sekundę:",11.0,Color32::WHITE);
                for (i, fps) in [FpsOption::Fps30,FpsOption::Fps60].into_iter().enumerate() {
                    if editor_tile(ui,box_at(125.0+i as f32*96.0,fps_y,90.0,24.0),
                        &format!("fps{i}"),fps.label(),None,*state.fps==fps,*state.mode!=ExportMode::LosslessCopy) {
                        *state.fps=fps;
                    }
                }
                let y=287.0+extra;
                editor_text(p,at(0.0,y+11.0),egui::Align2::LEFT_CENTER,"Zapisz jako:",11.0,Color32::WHITE);
                let path_rect=box_at(60.0,y,205.0,23.0);
                p.rect_filled(path_rect,3.0,Color32::from_gray(48));
                p.rect_stroke(path_rect,3.0,Stroke::new(1.0_f32,Color32::from_gray(64)),egui::StrokeKind::Inside);
                let path=state.output_path.as_ref().map(|p|p.display().to_string()).unwrap_or_else(||"export.mp4".into());
                editor_text(&p.with_clip_rect(path_rect.shrink(4.0)),path_rect.left_center()+Vec2::new(5.0,0.0),egui::Align2::LEFT_CENTER,path,11.0,Color32::LIGHT_GRAY);
                if editor_tile(ui,box_at(272.0,y,52.0,23.0),"browse","Zmień...",None,false,true){action.pick_output=true;}
                let by=336.0+extra;
                if !running {
                    let start=box_at(168.0,by,103.0,23.0);
                    let response=ui.interact(start,ui.id().with("start"),egui::Sense::click());
                    p.rect_filled(start,4.0,Color32::from_rgb(76,173,238));
                    editor_text(p,start.center(),egui::Align2::CENTER_CENTER,"Rozpocznij eksport",11.0,Color32::from_rgb(12,31,45));
                    if response.clicked(){action.start_export=true;}
                }
                if editor_tile(ui,box_at(277.0,by,47.0,23.0),"cancel","Anuluj",None,false,true) {
                    if running {action.cancel_export=true;} else {action.close=true;}
                }
                if let ExportState::Running {progress,..}=state.export_state {
                    ui.put(box_at(0.0,by+26.0,324.0,18.0),egui::ProgressBar::new(*progress).show_percentage());
                } else if let ExportState::Done {output}=state.export_state {
                    if ui.put(box_at(0.0,by+26.0,140.0,22.0),egui::Button::new("Otwórz w folderze")).clicked(){reveal_in_explorer(output);}
                } else if let ExportState::Failed(e)=state.export_state {
                    editor_text(p,at(0.0,by+28.0),egui::Align2::LEFT_TOP,e,11.0,Color32::LIGHT_RED);
                }
            });
        });
    action
}

fn tile(ui: &mut egui::Ui, size: Vec2, title: &str, subtitle: &str, selected: bool, enabled: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
    let fill = if selected { Color32::from_rgb(35, 83, 125) }
        else if response.hovered() && enabled { Color32::from_rgb(59, 64, 72) }
        else { Color32::from_rgb(44, 48, 54) };
    let border = if selected { Color32::from_rgb(85, 180, 255) } else { Color32::from_rgb(68, 73, 81) };
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
    let color = if enabled { Color32::WHITE } else { Color32::GRAY };
    if subtitle.is_empty() {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, title, FontId::proportional(13.0), color);
    } else {
        ui.painter().text(Pos2::new(rect.center().x, rect.top()+19.0), egui::Align2::CENTER_CENTER, title, FontId::proportional(16.0), color);
        ui.painter().text(Pos2::new(rect.center().x, rect.bottom()-15.0), egui::Align2::CENTER_CENTER, subtitle,
            FontId::proportional(12.0), Color32::from_rgb(187, 194, 203));
    }
    enabled && response.clicked()
}

pub fn show_export_panel(ctx: &egui::Context, _theme: &FluentTheme, state: ExportPanelState<'_>) -> ExportPanelAction {
    let mut action = ExportPanelAction::default();
    if state.editor_mode {
        *state.in_sec = 0.0;
        *state.out_sec = state.duration;
        if *state.mode == ExportMode::LosslessCopy && !state.can_lossless { *state.mode = ExportMode::Manual; }
        return show_editor_export(ctx, state);
    }
    let editor_mode = state.editor_mode;
    let contents = |ui: &mut egui::Ui| {
        ui.set_width((if editor_mode { 340.0_f32 } else { 460.0_f32 }).min((ctx.screen_rect().width()-48.0).max(260.0)));
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(if editor_mode { "Eksportuj wideo" } else { "Eksportuj" }).size(17.0).strong().color(Color32::WHITE));
            if editor_mode {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new("×").frame(false)).clicked() { action.close = true; }
                });
            }
        });
        if editor_mode {
            ui.label(egui::RichText::new(format!("Długość projektu: {:.1} s", state.duration)).size(12.0).color(Color32::LIGHT_GRAY));
        }
        ui.add_space(10.0);
        if !state.editor_mode {
            let end = state.duration.max(0.1);
            ui.add(egui::Slider::new(state.in_sec, 0.0..=end).text("Początek"));
            ui.add(egui::Slider::new(state.out_sec, 0.0..=end).text("Koniec"));
            *state.out_sec = state.out_sec.max(*state.in_sec + 0.1);
        }
        let duration = (*state.out_sec - *state.in_sec).max(0.1);
        ui.horizontal(|ui| {
            ui.label("Klatki na sekundę");
            for fps in [FpsOption::Fps30,FpsOption::Fps60] {
                if ui.add_enabled(*state.mode != ExportMode::LosslessCopy,
                    egui::SelectableLabel::new(*state.fps == fps,fps.label())).clicked() {
                    *state.fps=fps;
                }
            }
        });
        let width = ((ui.available_width()-8.0)/2.0).max(100.0);
        ui.label(egui::RichText::new("Wybierz jakość (szacowany rozmiar)").size(12.0).color(Color32::WHITE));
        ui.add_space(4.0);
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for col in 0..2 {
                    let i = row*2+col;
                    let (res, title, kbps) = match i {
                        0 => (ResolutionPreset::P480,"480p",1500.0),
                        1 => (ResolutionPreset::P720,"720p",3200.0),
                        2 => (ResolutionPreset::P1080,"1080p",6000.0),
                        _ => (ResolutionPreset::Original,"Oryginał (Lossless)",0.0),
                    };
                    let lossless = i == 3;
                    let mb = if lossless { state.source_file_size_bytes as f64 / 1048576.0 * duration / state.duration.max(0.1) }
                        else { (kbps+160.0)*duration/8192.0 };
                    let selected = if lossless { *state.mode == ExportMode::LosslessCopy }
                        else { *state.mode == ExportMode::Manual && *state.resolution == res };
                    if tile(ui, Vec2::new(width,42.0), title, &format!("~{mb:.1} MB"), selected, !lossless || state.can_lossless) {
                        *state.mode = if lossless { ExportMode::LosslessCopy } else { ExportMode::Manual };
                        *state.resolution = res;
                        *state.quality = QualityPreset::Balanced;
                    }
                }
            });
        }
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Wyślij na platformę").size(12.0).color(Color32::WHITE));
        ui.add_space(5.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let w = ((ui.available_width()-16.0)/3.0).max(75.0);
            for (limit, label) in [(9.5,"Discord (10 MB)"),(24.0,"Gmail / FB (25 MB)"),(50.0,"Własny limit")] {
                let custom = limit == 50.0;
                let is_custom = ![9.5,24.0].iter().any(|v| (*state.target_mb-v).abs()<0.01);
                let selected = *state.mode == ExportMode::TargetSize && if custom {is_custom} else {(*state.target_mb-limit).abs()<0.01};
                if tile(ui, Vec2::new(w,28.0), label, "", selected, true) {
                    *state.mode = ExportMode::TargetSize;
                    *state.target_mb = limit;
                }
            }
        });
        if *state.mode == ExportMode::TargetSize {
            ui.add(egui::DragValue::new(state.target_mb).range(1.0..=10000.0).suffix(" MB").prefix("Limit "));
            let ak = if *state.target_mb <= 10.0 {96.0} else {128.0};
            let res = target_resolution(calc_target_video_kbps(*state.target_mb, duration, ak));
            ui.label(format!("{} · ~{:.1} MB", res.short_label(), *state.target_mb));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let path = state.output_path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "export.mp4".into());
            ui.label("Zapisz jako:");
            let w = (ui.available_width()-62.0).max(60.0);
            ui.add_sized([w,24.0],egui::TextEdit::singleline(&mut path.clone()).interactive(false));
            if ui.button("Zmień…").clicked() { action.pick_output = true; }
        });
        ui.add_space(12.0);
        match state.export_state {
            ExportState::Running {progress, encoder} => {
                ui.add(egui::ProgressBar::new(*progress).show_percentage());
                ui.label(encoder);
                if ui.button("Anuluj eksport").clicked() { action.cancel_export = true; }
            }
            ExportState::Done {output} => {
                ui.label(format!("Zapisano: {}", output.display()));
                if ui.button("Otwórz w folderze").clicked() { reveal_in_explorer(output); }
            }
            ExportState::Failed(e) => { ui.colored_label(Color32::LIGHT_RED, e); }
            _ => {}
        }
        ui.horizontal(|ui| {
            if !matches!(state.export_state, ExportState::Running {..}) {
                let button = egui::Button::new(egui::RichText::new("Rozpocznij eksport").color(Color32::WHITE))
                    .fill(Color32::from_rgb(49, 137, 210)).min_size(Vec2::new(135.0,28.0));
                if ui.add(button).clicked() { action.start_export = true; }
            }
            if ui.add_sized([60.0,28.0], egui::Button::new("Anuluj")).clicked() {
                if matches!(state.export_state, ExportState::Running {..}) { action.cancel_export = true; }
                else { action.close = true; }
            }
        });
    };
    let frame = egui::Frame::NONE.fill(Color32::from_rgb(42,42,44))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(60,60,64)))
        .corner_radius(6).inner_margin(14);
    if editor_mode {
        egui::Area::new(egui::Id::new("export_editor_popup")).order(egui::Order::Foreground)
            .anchor(egui::Align2::RIGHT_TOP,Vec2::new(-24.0,78.0))
            .show(ctx, |ui| { frame.show(ui, contents); });
    } else {
        egui::Modal::new(egui::Id::new("export_modal")).frame(frame).show(ctx, contents);
    }
    action
}
