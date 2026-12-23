use crate::library::{Library, LibraryTab};
use crate::ui::audio_view::is_audio_file;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::path::PathBuf;

#[derive(Default)]
pub struct LibraryAction {
    pub play: Option<PathBuf>,
    pub open_files: bool,
    pub open_folder: bool,
    pub add_folder: bool,
    pub remove_folder: Option<usize>,
    pub toggle_play: bool,
    pub previous: bool,
    pub next: bool,
    pub volume: Option<f64>,
    pub player: bool,
}

pub struct MiniState<'a> {
    pub current: Option<&'a PathBuf>,
    pub paused: bool,
    pub volume: f64,
}

pub fn show(ctx: &egui::Context, lib: &mut Library, recent: &[String], queue: &[PathBuf],
    mini: MiniState<'_>) -> LibraryAction {
    let mut action=LibraryAction::default();
    lib.ensure_scanned();
    lib.poll(ctx);
    if let Some(path)=mini.current {
        egui::TopBottomPanel::bottom("library_mini").exact_height(64.0)
            .frame(egui::Frame::NONE.fill(Color32::from_rgb(35,35,40)).inner_margin(10))
            .show(ctx,|ui| {
                let (bar,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),44.0),Sense::hover());
                let thumb=Rect::from_center_size(Pos2::new(bar.left()+21.0,bar.center().y),Vec2::splat(42.0));
                ui.painter().rect_filled(thumb,6.0,Color32::from_gray(53));
                if let Some(tex)=lib.thumbnail(path,ctx) {
                    egui::Image::from_texture((tex.id(),thumb.size())).corner_radius(6).paint_at(ui,thumb);
                } else {
                    ui.painter().text(thumb.center(),Align2::CENTER_CENTER,if is_audio_file(path) {"♫"} else {"▶"},
                        FontId::proportional(20.0),Color32::LIGHT_GRAY);
                }
                let title=path.file_stem().unwrap_or_default().to_string_lossy();
                let compact=bar.width()<700.0;
                let center=bar.center().x-if compact {25.0} else {0.0};
                let spacing=if compact {32.0} else {64.0};
                let title_rect=Rect::from_min_max(Pos2::new(thumb.right()+8.0,bar.top()),
                    Pos2::new((center-spacing-20.0).max(thumb.right()+8.0),bar.bottom()));
                if title_rect.width()>0.0 {
                    ui.put(title_rect,egui::Label::new(title.as_ref()).truncate());
                }
                let side_width=if compact {28.0} else {62.0};
                if ui.put(Rect::from_center_size(Pos2::new(center-spacing,bar.center().y),Vec2::new(side_width,30.0)),egui::Button::new("◀|")).clicked(){action.previous=true;}
                if ui.put(Rect::from_center_size(Pos2::new(center,bar.center().y),Vec2::new(38.0,32.0)),egui::Button::new(if mini.paused {"▶"} else {"Ⅱ"})).clicked(){action.toggle_play=true;}
                if ui.put(Rect::from_center_size(Pos2::new(center+spacing,bar.center().y),Vec2::new(side_width,30.0)),egui::Button::new("|▶")).clicked(){action.next=true;}
                let player_width=if compact {64.0} else {102.0};
                let player=Rect::from_center_size(Pos2::new(bar.right()-player_width*0.5,bar.center().y),Vec2::new(player_width,30.0));
                if ui.put(player,egui::Button::new(if compact {"Pełny"} else {"Odtwarzacz"})).clicked(){action.player=true;}
                let mut volume=mini.volume as f32;
                let volume_width=if compact {48.0} else {90.0};
                if ui.put(Rect::from_center_size(Pos2::new(player.left()-volume_width*0.5-8.0,bar.center().y),Vec2::new(volume_width,22.0)),
                    egui::Slider::new(&mut volume,0.0..=200.0).show_value(false)).changed() {action.volume=Some(volume as f64);}
            });
    }
    egui::SidePanel::left("library_navigation").exact_width(220.0)
        .frame(egui::Frame::NONE.fill(Color32::from_rgb(28,28,31)).inner_margin(12))
        .show(ctx,|ui| {
            ui.add_space(8.0);
            ui.add(egui::TextEdit::singleline(&mut lib.search).hint_text("Wyszukaj").desired_width(f32::INFINITY));
            ui.add_space(20.0);
            for (tab,label) in [(LibraryTab::Home,"Narzędzia główne"),(LibraryTab::Music,"Biblioteka muzyki"),
                (LibraryTab::Video,"Biblioteka wideo"),(LibraryTab::Queue,"Kolejka odtwarzania")] {
                let selected=lib.tab==tab;
                let (r,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),36.0),Sense::click());
                if selected || response.hovered() {
                    ui.painter().rect_filled(r,6.0,if selected {Color32::from_rgb(48,48,55)} else {Color32::from_gray(40)});
                }
                if selected {
                    ui.painter().rect_filled(Rect::from_min_size(r.min+Vec2::new(0.0,8.0),Vec2::new(3.0,20.0)),
                        2.0,Color32::from_rgb(76,173,238));
                }
                ui.painter().text(r.left_center()+Vec2::new(12.0,0.0),Align2::LEFT_CENTER,label,
                    FontId::proportional(13.0),Color32::WHITE);
                if response.clicked(){lib.tab=tab;}
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT),|ui| {
                if ui.selectable_label(lib.tab==LibraryTab::Settings,"⚙  Ustawienia").clicked() {lib.tab=LibraryTab::Settings;}
            });
        });
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(24,24,28)).inner_margin(20))
        .show(ctx,|ui| {
            let heading=match lib.tab {
                LibraryTab::Home=>"Narzędzia główne",LibraryTab::Music=>"Biblioteka muzyki",
                LibraryTab::Video=>"Biblioteka wideo",LibraryTab::Queue=>"Kolejka odtwarzania",
                LibraryTab::Folder=>"Folder multimediów",
                LibraryTab::Settings=>"Ustawienia biblioteki",
            };
            ui.horizontal(|ui| {
                ui.heading(heading);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui| {
                    if ui.button("Otwórz folder").clicked(){action.open_folder=true;}
                    if ui.button("Otwórz pliki").clicked(){action.open_files=true;}
                });
            });
            ui.add_space(18.0);
            if lib.tab==LibraryTab::Settings {
                ui.label("Foldery skanowane w poszukiwaniu multimediów");
                ui.add_space(8.0);
                for (i,p) in lib.folders.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(p.display().to_string());
                        if ui.small_button("Usuń z listy").clicked(){action.remove_folder=Some(i);}
                    });
                }
                if ui.button("+ Dodaj folder").clicked(){action.add_folder=true;}
                return;
            }
            ui.label(egui::RichText::new(match lib.tab {
                LibraryTab::Home=>"Ostatnie multimedia",LibraryTab::Music=>"Utwory",
                LibraryTab::Video=>"Filmy",LibraryTab::Queue=>"Elementy kolejki",LibraryTab::Folder=>"Pliki",LibraryTab::Settings=>"",
            }).size(17.0).strong());
            ui.add_space(12.0);
            let paths:Vec<PathBuf>=match lib.tab {
                LibraryTab::Home=>recent.iter().map(PathBuf::from).filter(|p|p.is_file()).collect(),
                LibraryTab::Music=>lib.files.iter().filter(|p|is_audio_file(p)).cloned().collect(),
                LibraryTab::Video=>lib.files.iter().filter(|p|!is_audio_file(p)).cloned().collect(),
                LibraryTab::Queue=>queue.to_vec(),
                LibraryTab::Folder=>lib.files.iter().filter(|p|lib.browsed_folder.as_ref().map(|d|p.starts_with(d)).unwrap_or(false)).cloned().collect(),
                LibraryTab::Settings=>Vec::new(),
            };
            let query=lib.search.trim().to_lowercase();
            if !query.is_empty() {
                for path in &paths {let _=lib.thumbnail(path,ctx);}
            }
            let paths:Vec<_>=paths.into_iter().filter(|p|query.is_empty() ||
                p.file_name().unwrap_or_default().to_string_lossy().to_lowercase().contains(&query) ||
                lib.title(p).map(|s|s.to_lowercase().contains(&query)).unwrap_or(false)).collect();
            if paths.is_empty() {ui.label("Brak multimediów do wyświetlenia."); return;}
            let tile=150.0_f32.min(ui.available_width().max(64.0));
            let stride=tile+16.0;
            let cols=((ui.available_width()+16.0)/stride).floor().max(1.0) as usize;
            let rows=paths.len().div_ceil(cols);
            egui::ScrollArea::vertical().show_rows(ui,tile+42.0,rows,|ui,range| {
                for row in range {
                    let (area,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),tile+38.0),Sense::hover());
                    for col in 0..cols {
                        let Some(path)=paths.get(row*cols+col) else {break};
                        let image=Rect::from_min_size(area.min+Vec2::new(col as f32*stride,0.0),Vec2::splat(tile));
                        let hit=Rect::from_min_max(image.min,Pos2::new(image.right(),image.bottom()+32.0));
                        let response=ui.interact(hit,ui.id().with(("library_tile",row,col)),Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let hovered=response.hovered();
                        ui.painter().rect_filled(image,9.0,if hovered {Color32::from_gray(60)} else {Color32::from_rgb(40,40,47)});
                        if let Some(tex)=lib.thumbnail(path,ctx) {
                            egui::Image::from_texture((tex.id(),image.size())).corner_radius(9).paint_at(ui,image);
                        } else {
                            ui.painter().text(image.center(),Align2::CENTER_CENTER,if is_audio_file(path) {"♫"} else {"▶"},
                                FontId::proportional(38.0),Color32::from_rgb(115,156,188));
                        }
                        if hovered {
                            ui.painter().rect_filled(image,9.0,Color32::from_white_alpha(28));
                        }
                        let (stroke_width,stroke_color)=if hovered {
                            (1.5_f32,Color32::from_rgb(76,173,238))
                        } else {
                            (1.0_f32,Color32::from_white_alpha(20))
                        };
                        let _=ui.painter().rect_stroke(image,9.0,Stroke::new(stroke_width,stroke_color),egui::StrokeKind::Inside);
                        let name=lib.title(path).map(str::to_owned).unwrap_or_else(||path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
                        let mut job=egui::text::LayoutJob::simple(name,FontId::proportional(12.0),Color32::WHITE,tile);
                        job.wrap.max_rows=2;
                        let gal=ui.painter().layout_job(job);
                        ui.painter().with_clip_rect(Rect::from_min_max(image.left_bottom(),hit.max))
                            .galley(image.left_bottom()+Vec2::new(0.0,4.0),gal,Color32::WHITE);
                        if response.clicked(){action.play=Some(path.clone());}
                    }
                }
            });
        });
    action
}