use crate::theme::{fonts::FLUENT_ICONS_FAMILY, icons};
use egui::{Align2, Color32, FontFamily, FontId, Rect, Sense, Vec2, ViewportCommand};

pub const TITLEBAR_HEIGHT: f32 = 40.0;

#[derive(Default)]
pub struct TitlebarAction {
    pub back: bool,
    pub open: bool,
    pub export: bool,
    pub pin: bool,
    pub close: bool,
}

pub fn show_titlebar(ctx: &egui::Context, ui: &mut egui::Ui, title: &str, editor: bool, pinned: bool, library: bool) -> TitlebarAction {
    let mut action=TitlebarAction::default();
    let (bar,_) = ui.allocate_exact_size(Vec2::new(ui.available_width(),TITLEBAR_HEIGHT),Sense::hover());
    ui.painter().rect_filled(bar,0.0,Color32::from_rgb(30,30,34));
    let left=Rect::from_min_size(bar.min+Vec2::new(8.0,5.0),Vec2::new(if editor {105.0} else {92.0},30.0));
    let back=ui.interact(left,ui.id().with("chrome_back"),Sense::click());
    if back.hovered(){ui.painter().rect_filled(left,5.0,Color32::from_gray(53));}
    ui.painter().text(left.center(),Align2::CENTER_CENTER,if library {"← Odtwarzacz"} else if editor {"← Odtwarzacz"} else {"← Biblioteka"},
        FontId::proportional(12.0),Color32::WHITE);
    action.back=back.clicked();
    // Windows keeps an invisible resize frame around undecorated windows.
    // The pointer hit area reaches farther right than egui's painted client area,
    // so overdraw the close button into that strip. Keep the other buttons at 46 pt.
    const RIGHT_EDGE_OVERDRAW: f32 = 8.0;
    let close=Rect::from_min_size(
        bar.right_top()-Vec2::new(46.0,0.0),
        Vec2::new(46.0+RIGHT_EDGE_OVERDRAW,TITLEBAR_HEIGHT),
    );
    let max=Rect::from_min_size(bar.right_top()-Vec2::new(92.0,0.0),Vec2::new(46.0,TITLEBAR_HEIGHT));
    let min=Rect::from_min_size(bar.right_top()-Vec2::new(138.0,0.0),Vec2::new(46.0,TITLEBAR_HEIGHT));
    let tool=min.translate(Vec2::new(-94.0,5.0));
    let tool=Rect::from_min_size(tool.min,Vec2::new(86.0,30.0));
    let resp=ui.interact(tool,ui.id().with("chrome_tool"),Sense::click());
    ui.painter().rect_filled(tool,5.0,if editor {Color32::from_rgb(76,173,238)} else {Color32::from_gray(48)});
    ui.painter().text(tool.center(),Align2::CENTER_CENTER,if editor {"Eksportuj"} else {"Otwórz"},
        FontId::proportional(12.0),if editor {Color32::from_gray(20)} else {Color32::WHITE});
    if editor {action.export=resp.clicked();} else {action.open=resp.clicked();}
    let mut end=tool.left();
    if !editor && !library {
        for (i,(text,active)) in [("\u{e718}",pinned)].into_iter().enumerate() {
            let r=Rect::from_min_size(egui::pos2(end-42.0,bar.top()+5.0),Vec2::new(38.0,30.0));
            let response=ui.interact(r,ui.id().with(("player_tool",i)),Sense::click());
            ui.painter().rect_filled(r,5.0,if active {Color32::from_rgb(35,91,137)} else {Color32::from_gray(48)});
            let font=if i==0 {FontId::new(13.0,FontFamily::Name(FLUENT_ICONS_FAMILY.into()))} else {FontId::proportional(11.0)};
            ui.painter().text(r.center(),Align2::CENTER_CENTER,text,font,Color32::WHITE);
            if response.clicked(){action.pin=true;}
            end=r.left()-4.0;
        }
    }
    let maximized=ctx.input(|i|i.viewport().maximized.unwrap_or(false));
    for (i,(r,glyph)) in [(min,icons::CHROME_MINIMIZE),(max,if maximized {icons::CHROME_RESTORE} else {icons::CHROME_MAXIMIZE}),(close,icons::CHROME_CLOSE)].into_iter().enumerate() {
        let response=ui.interact(r,ui.id().with(("caption",i)),Sense::click());
        if response.hovered(){ui.painter().rect_filled(r,0.0,if i==2 {Color32::from_rgb(232,17,35)} else {Color32::from_gray(55)});}
        ui.painter().text(r.center(),Align2::CENTER_CENTER,glyph,FontId::new(10.0,FontFamily::Name(FLUENT_ICONS_FAMILY.into())),Color32::WHITE);
        if response.clicked() {
            match i {
                0 => ctx.send_viewport_cmd(ViewportCommand::Minimized(true)),
                1 => ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                _ => action.close = true,
            }
        }
    }
    let label=Rect::from_min_max(left.right_top()+Vec2::new(9.0,0.0),egui::pos2(end-8.0,bar.bottom()));
    let font=FontId::proportional(13.0);
    let max_width=(label.width()*0.55).max(0.0);
    let mut shown=title.to_owned();
    let mut gal=ui.painter().layout_no_wrap(shown.clone(),font.clone(),Color32::WHITE);
    if gal.size().x>max_width {
        while !shown.is_empty() {
            shown.pop();
            gal=ui.painter().layout_no_wrap(format!("{shown}…"),font.clone(),Color32::WHITE);
            if gal.size().x<=max_width {break;}
        }
    }
    let label_width=gal.size().x.min(max_width);
    let text_rect=Rect::from_min_size(label.min,Vec2::new(label_width,label.height()));
    ui.painter().with_clip_rect(text_rect.translate(Vec2::new(0.0,(TITLEBAR_HEIGHT-gal.size().y)*0.5)))
        .galley(egui::pos2(label.left(),bar.center().y-gal.size().y*0.5),gal,Color32::WHITE);
    let drag=Rect::from_min_max(egui::pos2(label.left()+label_width+4.0,bar.top()),egui::pos2(end-4.0,bar.bottom()));
    if drag.is_positive() {
        let r=ui.interact(drag,ui.id().with("chrome_drag"),Sense::click_and_drag());
        if r.drag_started(){ctx.send_viewport_cmd(ViewportCommand::StartDrag);}
        if r.double_clicked(){ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));}
    }
    action
}