use crate::ui::artwork::Artwork;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::path::Path;

pub fn is_audio_file(path: &Path) -> bool {
    let ext=path.extension().and_then(|e|e.to_str()).map(str::to_ascii_lowercase);
    matches!(ext.as_deref(),Some("mp3"|"flac"|"wav"|"m4a"|"ogg"|"opus"|"aac"|"wma"))
}

fn fitted_text(p: &egui::Painter, rect: Rect, text: &str, font: FontId, color: Color32) {
    let mut shown=text.to_owned();
    let mut gal=p.layout_no_wrap(shown.clone(),font.clone(),color);
    while gal.size().x>rect.width() && !shown.is_empty() {
        shown.pop();
        gal=p.layout_no_wrap(format!("{shown}…"),font.clone(),color);
    }
    p.with_clip_rect(rect).galley(rect.center()-gal.size()*0.5,gal,color);
}

#[derive(Default)]
pub struct AudioAction {
    pub favorite: bool,
    pub enqueue: bool,
    pub copy: bool,
}

pub fn music_queue_rect(rect: Rect) -> Rect {
    let usable=Rect::from_min_max(rect.min,Pos2::new(rect.right(),(rect.bottom()-88.0).max(rect.top())));
    let width=(rect.width()*0.34).clamp(245.0,420.0).min(rect.width()*0.48);
    let height=(usable.height()-42.0).clamp(100.0,550.0).min(usable.height());
    Rect::from_center_size(Pos2::new(rect.left()+rect.width()*0.75,usable.center().y),Vec2::new(width,height))
}

pub fn show_audio_view(ui: &mut egui::Ui, rect: Rect, art: &Artwork, fallback: &str,
    queue_open: bool, favorite: bool) -> AudioAction {
    let mut action=AudioAction::default();
    let p=ui.painter().clone();
    p.rect_filled(rect,0.0,Color32::from_rgb(20,20,23));
    if let Some(bg)=&art.ambient {
        p.image(bg.id(),rect,Rect::from_min_max(Pos2::ZERO,Pos2::new(1.0,1.0)),Color32::WHITE);
        p.rect_filled(rect,0.0,Color32::from_black_alpha(155));
    } else {
        let mut mesh=egui::Mesh::default();
        mesh.colored_vertex(rect.left_top(),Color32::from_rgb(20,20,23));
        mesh.colored_vertex(rect.right_top(),Color32::from_rgb(30,30,36));
        mesh.colored_vertex(rect.right_bottom(),Color32::from_rgb(24,24,29));
        mesh.colored_vertex(rect.left_bottom(),Color32::from_rgb(20,20,23));
        mesh.add_triangle(0,1,2); mesh.add_triangle(0,2,3);
        p.add(egui::Shape::mesh(mesh));
    }
    let usable_h=(rect.height()-88.0).max(1.0);
    let center_x=rect.left()+rect.width()*if queue_open {0.285} else {0.5};
    let side=(usable_h-125.0).clamp(32.0,425.0)
        .min(rect.width()*if queue_open {0.39} else {0.72});
    let top=rect.top()+((usable_h-side-110.0)*0.5).max(4.0);
    let cover=Rect::from_center_size(Pos2::new(center_x,top+side*0.5),Vec2::splat(side));
    p.rect_filled(cover.translate(Vec2::new(0.0,4.0)),12.0,Color32::from_black_alpha(55));
    if let Some(tex)=&art.cover {
        egui::Image::from_texture((tex.id(),cover.size())).corner_radius(12).paint_at(ui,cover);
    } else {
        p.rect_filled(cover,12.0,Color32::from_rgb(34,37,48));
        let inner=cover.shrink(12.0);
        if inner.is_positive() {
            let mut mesh=egui::Mesh::default();
            mesh.colored_vertex(inner.left_top(),Color32::from_rgb(47,54,72));
            mesh.colored_vertex(inner.right_top(),Color32::from_rgb(39,46,62));
            mesh.colored_vertex(inner.right_bottom(),Color32::from_rgb(30,34,47));
            mesh.colored_vertex(inner.left_bottom(),Color32::from_rgb(36,41,57));
            mesh.add_triangle(0,1,2); mesh.add_triangle(0,2,3);
            p.add(egui::Shape::mesh(mesh));
        }
        p.text(cover.center(),Align2::CENTER_CENTER,"♫",FontId::proportional(side*0.3),Color32::from_rgb(120,174,218));
    }
    p.rect_stroke(cover,12.0,Stroke::new(1.0_f32,Color32::from_white_alpha(30)),egui::StrokeKind::Inside);
    if !art.quality.is_empty() && side>=160.0 {
        let gal=p.layout_no_wrap(art.quality.clone(),FontId::proportional(10.0),Color32::LIGHT_GRAY);
        let badge=Rect::from_min_size(cover.right_bottom()-Vec2::new(gal.size().x+20.0,24.0),Vec2::new(gal.size().x+14.0,18.0));
        p.rect_filled(badge,9.0,Color32::from_black_alpha(165));
        p.galley(badge.min+Vec2::new(7.0,3.0),gal,Color32::LIGHT_GRAY);
    }
    let text_width=side.max(100.0);
    let line=|y:f32,h:f32|Rect::from_center_size(Pos2::new(center_x,y),Vec2::new(text_width,h));
    let title=if art.title.is_empty(){fallback}else{&art.title};
    fitted_text(&p,line(cover.bottom()+27.0,34.0),title,FontId::new(26.0,FontFamily::Name("SegoeUISemibold".into())),Color32::WHITE);
    let subtitle=[art.artist.as_str(),art.album.as_str(),art.date.as_str()].into_iter()
        .filter(|s|!s.is_empty()).collect::<Vec<_>>().join(" • ");
    fitted_text(&p,line(cover.bottom()+53.0,22.0),&subtitle,FontId::proportional(13.0),Color32::from_gray(185));
    let y=cover.bottom()+82.0;
    for (i,(glyph,tip)) in [(if favorite {"\u{E00C}"} else {"\u{E00B}"},"Ulubione"),
        ("\u{E710}","Dodaj do kolejki"),("\u{E72D}","Kopiuj ścieżkę utworu")].into_iter().enumerate() {
        let r=Rect::from_center_size(Pos2::new(center_x+(i as f32-1.0)*42.0,y),Vec2::splat(30.0));
        let resp=ui.interact(r,ui.id().with(("music_action",i)),Sense::click()).on_hover_text(tip);
        if resp.hovered(){p.rect_filled(r,6.0,Color32::from_white_alpha(25));}
        p.text(r.center(),Align2::CENTER_CENTER,glyph,FontId::new(16.0,FontFamily::Name(crate::theme::fonts::FLUENT_ICONS_FAMILY.into())),
            if i==0 && favorite {Color32::from_rgb(76,173,238)} else {Color32::WHITE});
        if resp.clicked() {match i {0=>action.favorite=true,1=>action.enqueue=true,_=>action.copy=true}}
    }
    action
}
