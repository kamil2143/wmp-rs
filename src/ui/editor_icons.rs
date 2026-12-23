use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

#[derive(Clone, Copy)]
pub enum Glyph { Back, Export, Down, Start, End, StepBack, StepForward, Play, Pause, PlayPause, Split, Trash, Audio, Eye, Music, Plus, Minus, Zoom, ZoomIn, ZoomOut }

pub fn draw(p: &Painter, rect: Rect, glyph: Glyph, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()).min(18.0) / 18.0;
    let pt = |x: f32, y: f32| c + Vec2::new(x*s,y*s);
    let line = |points: &[(f32,f32)]| {
        p.add(egui::Shape::line(points.iter().map(|&(x,y)|pt(x,y)).collect(), Stroke::new(1.35*s,color)));
    };
    match glyph {
        Glyph::Back => { line(&[(-6.,0.),(6.,0.)]); line(&[(-1.,-5.),(-6.,0.),(-1.,5.)]); }
        Glyph::Export => { line(&[(-6.,-1.),(-6.,6.),(6.,6.),(6.,-1.)]); line(&[(0.,3.),(0.,-7.)]); line(&[(-4.,-3.),(0.,-7.),(4.,-3.)]); }
        Glyph::Down => line(&[(-4.,-2.),(0.,2.),(4.,-2.)]),
        Glyph::Start => { line(&[(-6.,-6.),(-6.,6.)]); line(&[(5.,-6.),(-4.,0.),(5.,6.),(5.,-6.)]); }
        Glyph::End => { line(&[(6.,-6.),(6.,6.)]); line(&[(-5.,-6.),(4.,0.),(-5.,6.),(-5.,-6.)]); }
        Glyph::Play => { p.add(egui::Shape::convex_polygon(vec![pt(-4.,-6.),pt(6.,0.),pt(-4.,6.)],color,Stroke::NONE)); }
        Glyph::Pause => { line(&[(-3.,-6.),(-3.,6.)]); line(&[(3.,-6.),(3.,6.)]); }
        Glyph::StepBack => line(&[(5.,-6.),(-5.,0.),(5.,6.),(5.,-6.)]),
        Glyph::StepForward => line(&[(-5.,-6.),(5.,0.),(-5.,6.),(-5.,-6.)]),
        Glyph::PlayPause => {
            p.add(egui::Shape::convex_polygon(vec![pt(-8.,-5.),pt(-1.,0.),pt(-8.,5.)],color,Stroke::NONE));
            line(&[(2.,-5.),(2.,5.)]); line(&[(6.,-5.),(6.,5.)]);
        }
        Glyph::Split => { p.circle_stroke(pt(-4.,4.),2.5*s,Stroke::new(1.2*s,color)); p.circle_stroke(pt(4.,4.),2.5*s,Stroke::new(1.2*s,color)); line(&[(-3.,2.),(5.,-7.)]); line(&[(3.,2.),(-5.,-7.)]); }
        Glyph::Trash => { line(&[(-5.,-4.),(-4.,6.),(4.,6.),(5.,-4.)]); line(&[(-7.,-4.),(7.,-4.)]); line(&[(-2.,-6.),(2.,-6.)]); }
        Glyph::Audio => { line(&[(-7.,-2.),(-4.,-2.),(0.,-6.),(0.,6.),(-4.,2.),(-7.,2.),(-7.,-2.)]); line(&[(3.,-4.),(5.,-2.),(5.,2.),(3.,4.)]); }
        Glyph::Eye => { line(&[(-8.,0.),(-4.,-4.),(0.,-5.),(4.,-4.),(8.,0.),(4.,4.),(0.,5.),(-4.,4.),(-8.,0.)]); p.circle_stroke(c,2.4*s,Stroke::new(1.2*s,color)); }
        Glyph::Music => { line(&[(-3.,4.),(-3.,-5.),(5.,-7.),(5.,2.)]); p.circle_filled(pt(-5.,5.),2.5*s,color); p.circle_filled(pt(3.,3.),2.5*s,color); }
        Glyph::Plus | Glyph::Minus => { line(&[(-5.,0.),(5.,0.)]); if matches!(glyph,Glyph::Plus) {line(&[(0.,-5.),(0.,5.)]);} }
        Glyph::Zoom | Glyph::ZoomIn | Glyph::ZoomOut => {
            p.circle_stroke(pt(-2.,-2.),4.5*s,Stroke::new(1.3*s,color)); line(&[(1.,1.),(6.,6.)]);
            if !matches!(glyph,Glyph::Zoom) { line(&[(-4.,-2.),(0.,-2.)]); }
            if matches!(glyph,Glyph::ZoomIn) { line(&[(-2.,-4.),(-2.,0.)]); }
        }
    }
}

pub fn button(ui: &mut egui::Ui, rect: Rect, glyph: Glyph, fill: Option<Color32>, id: impl std::hash::Hash) -> bool {
    let response = ui.interact(rect,ui.id().with(id),egui::Sense::click());
    if let Some(color)=fill { ui.painter().rect_filled(rect.shrink(1.0),12.0,color); }
    else if response.hovered() { ui.painter().rect_filled(rect,4.0,Color32::from_rgb(50,50,58)); }
    draw(ui.painter(),rect,glyph,if fill.is_some() {Color32::from_rgb(14,32,49)} else {Color32::LIGHT_GRAY});
    response.clicked()
}

pub fn labeled_button(ui: &mut egui::Ui, rect: Rect, glyph: Glyph, label: &str, id: impl std::hash::Hash) -> bool {
    let response = ui.interact(rect,ui.id().with(id),egui::Sense::click());
    ui.painter().rect_filled(rect.shrink(1.0),5.0,
        if response.hovered() {Color32::from_rgb(59,59,68)} else {Color32::from_rgb(37,37,43)});
    let icon = Rect::from_center_size(Pos2::new(rect.left()+12.0,rect.center().y),Vec2::splat(16.0));
    draw(ui.painter(),icon,glyph,Color32::LIGHT_GRAY);
    ui.painter().text(Pos2::new(rect.left()+23.0,rect.center().y),egui::Align2::LEFT_CENTER,
        label,egui::FontId::proportional(11.5),Color32::from_rgb(226,226,232));
    response.clicked()
}
