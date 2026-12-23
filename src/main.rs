#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod editor;
mod library;
mod media_tools;
mod export;
mod mpv;
mod settings;
mod theme;
mod ui;
mod win11;

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    // Support opening a media file directly from CLI (e.g., Windows "Open with" / default app)
    let initial_file = std::env::args_os().nth(1).map(PathBuf::from);

    let icon = theme::app_icon::generate_wmp_icon(64);
    let viewport = egui::ViewportBuilder::default()
        .with_title("Odtwarzacz multimedialny")
        .with_icon(icon)
        .with_inner_size([1120.0, 680.0])
        .with_maximized(true)
        .with_visible(false)
        .with_min_inner_size([420.0, 236.0])
        .with_decorations(false) // Frameless custom Windows 11 titlebar
        .with_transparent(false)
        .with_drag_and_drop(true);

    let native_options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow, // Native OpenGL for zero-copy libmpv rendering
        vsync: true,
        ..Default::default()
    };

    eframe::run_native(
        "Odtwarzacz multimedialny",
        native_options,
        Box::new(move |cc| Ok(Box::new(app::WmpApp::new(cc, initial_file)))),
    )
}
