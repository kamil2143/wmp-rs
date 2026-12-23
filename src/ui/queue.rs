use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::path::PathBuf;
use std::collections::HashSet;


#[derive(Default)]
pub struct QueueAction {
    pub play_index: Option<usize>,
    pub remove_index: Option<usize>,
    pub add_files: bool,
    pub clear_all: bool,
    pub close: bool,
}

/// Floating queue card used over the music background. Only visible rows request art.
pub fn show_music_queue(ui: &mut egui::Ui, rect: Rect, library: &mut crate::library::Library,
    queue: &[PathBuf], current: Option<usize>) -> QueueAction {
    let mut action=QueueAction::default();
    let ctx=ui.ctx().clone();
    library.poll(&ctx);
    let mut visible=HashSet::new();
    let painter=ui.painter().clone();
    painter.rect_filled(rect.translate(Vec2::new(0.0,4.0)),14.0,Color32::from_black_alpha(65));
    painter.rect_filled(rect,14.0,Color32::from_rgba_unmultiplied(55,56,62,185));
    painter.rect_stroke(rect,14.0,Stroke::new(1.0_f32,Color32::from_white_alpha(35)),egui::StrokeKind::Inside);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink(16.0)),|ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Kolejka odtwarzania ({})",queue.len())).size(15.0).strong().color(Color32::WHITE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui| {
                if ui.button("×").on_hover_text("Zamknij kolejkę").clicked(){action.close=true;}
            });
        });
        ui.horizontal(|ui| {
            if ui.button("+ Dodaj").clicked(){action.add_files=true;}
            if ui.add_enabled(!queue.is_empty(), egui::Button::new("Wyczyść")).clicked(){action.clear_all=true;}
        });
        ui.add_space(12.0);
        if let Some(idx)=current.filter(|i|*i<queue.len()) {
            ui.label(RichText::new("Teraz odtwarzane").size(12.0).color(Color32::from_gray(200)));
            let path=&queue[idx];
            visible.insert(path.clone());
            music_row(ui,library,path,idx,true,&mut action);
            ui.add_space(10.0);
        }
        ui.label(RichText::new("Następne").size(12.0).color(Color32::from_gray(200)));
        ui.add_space(4.0);
        let start=current.map(|i|i.saturating_add(1)).unwrap_or(0).min(queue.len());
        egui::ScrollArea::vertical().id_salt("music_queue_scroll").auto_shrink([false,false])
            .show_rows(ui,50.0,queue.len()-start,|ui,range| {
                for n in range {
                    let idx=start+n;
                    visible.insert(queue[idx].clone());
                    music_row(ui,library,&queue[idx],idx,false,&mut action);
                }
            });
    });
    library.retain_thumbnails(&visible,64);
    action
}

fn music_row(ui: &mut egui::Ui, library: &mut crate::library::Library, path: &PathBuf,
    index: usize, active: bool, action: &mut QueueAction) {
    let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),46.0),Sense::hover());
    let hit=ui.interact(r,ui.id().with(("music_row",index)),Sense::click());
    if active || hit.hovered() {
        ui.painter().rect_filled(r,6.0,if active {Color32::from_rgba_unmultiplied(100,155,190,45)}
            else {Color32::from_white_alpha(18)});
    }
    let thumb=Rect::from_min_size(r.min+Vec2::new(3.0,3.0),Vec2::splat(40.0));
    ui.painter().rect_filled(thumb,5.0,Color32::from_rgb(44,48,57));
    if let Some(tex)=library.thumbnail_at(path,64,ui.ctx()) {
        egui::Image::from_texture((tex.id(),thumb.size())).corner_radius(5).paint_at(ui,thumb);
    } else {
        ui.painter().text(thumb.center(),Align2::CENTER_CENTER,if crate::ui::audio_view::is_audio_file(path) {"♫"} else {"▶"},FontId::proportional(20.0),Color32::LIGHT_GRAY);
    }
    let details=library.details(path);
    let title=library.title(path).map(str::to_owned)
        .unwrap_or_else(||path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    let artist=details.map(|d|d.artist.as_str()).unwrap_or("");
    let duration=details.map(|d|d.duration).unwrap_or(0.0);
    let right=if active {r.right()-30.0} else {r.right()-55.0};
    let clip=Rect::from_min_max(Pos2::new(thumb.right()+8.0,r.top()),Pos2::new(right,r.bottom()));
    ui.painter().with_clip_rect(clip).text(Pos2::new(clip.left(),r.top()+7.0),Align2::LEFT_TOP,
        title,FontId::proportional(12.0),Color32::WHITE);
    ui.painter().with_clip_rect(clip).text(Pos2::new(clip.left(),r.top()+25.0),Align2::LEFT_TOP,
        artist,FontId::proportional(10.5),Color32::from_gray(180));
    let mut removed=false;
    if active {
        for n in 0..4 {
            let h=[7.0,13.0,10.0,6.0][n];
            ui.painter().rect_filled(Rect::from_center_size(Pos2::new(r.right()-20.0+n as f32*4.0,r.center().y),
                Vec2::new(2.0,h)),1.0,Color32::from_rgb(76,173,238));
        }
    } else {
        if duration>0.0 {
            ui.painter().text(Pos2::new(r.right()-24.0,r.center().y),Align2::RIGHT_CENTER,
                crate::ui::controls::format_time(duration),FontId::monospace(10.0),Color32::from_gray(180));
        }
        let rm=Rect::from_center_size(Pos2::new(r.right()-10.0,r.center().y),Vec2::splat(20.0));
        let response=ui.interact(rm,ui.id().with(("music_remove",index)),Sense::click());
        ui.painter().text(rm.center(),Align2::CENTER_CENTER,"×",FontId::proportional(15.0),Color32::LIGHT_GRAY);
        if response.clicked(){action.remove_index=Some(index); removed=true;}
    }
    if hit.clicked() && !removed && !active {action.play_index=Some(index);}
}

