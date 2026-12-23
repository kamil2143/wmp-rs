use egui::{FontData, FontDefinitions, FontFamily};
use std::fs;
use std::sync::Arc;

/// Font family name for Windows 11 Segoe Fluent Icons
pub const FLUENT_ICONS_FAMILY: &str = "SegoeFluentIcons";

/// Loads system Windows 11 fonts:
/// - **Segoe UI Variable** (`C:\Windows\Fonts\SegUIVar.ttf`) with fallback to `segoeui.ttf`
/// - **Segoe Fluent Icons** (`C:\Windows\Fonts\SegoeIcons.ttf`)
pub fn install_windows_fonts(ctx: &egui::Context) -> bool {
    let mut fonts = FontDefinitions::default();
    let mut icons_loaded = false;

    // 1. Segoe UI Variable (Windows 11 primary UI font)
    let ui_font_candidates = [
        r"C:\Windows\Fonts\SegUIVar.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    for path in ui_font_candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("SegoeUIVariable".to_owned(), Arc::new(FontData::from_owned(bytes)));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "SegoeUIVariable".to_owned());
            break;
        }
    }

    // Użyj Segoe UI Variable także dla Monospace (timestampy, głośność)
    if let Some(ui_family) = fonts.families.get(&FontFamily::Proportional).cloned() {
        fonts.families.insert(FontFamily::Monospace, ui_family);
    }

    if let Ok(bytes) = fs::read(r"C:\Windows\Fonts\seguisb.ttf") {
        fonts.font_data.insert("SegoeUISemibold".to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(FontFamily::Name("SegoeUISemibold".into()), vec!["SegoeUISemibold".to_owned()]);
    } else if let Some(fallback) = fonts.families.get(&FontFamily::Proportional).cloned() {
        fonts.families.insert(FontFamily::Name("SegoeUISemibold".into()), fallback);
    }

    // 2. Segoe Fluent Icons (Windows 11 exact icon glyphs)
    let icon_font_path = r"C:\Windows\Fonts\SegoeIcons.ttf";
    if let Ok(bytes) = fs::read(icon_font_path) {
        fonts
            .font_data
            .insert(FLUENT_ICONS_FAMILY.to_owned(), Arc::new(FontData::from_owned(bytes)));
        fonts
            .families
            .entry(FontFamily::Name(FLUENT_ICONS_FAMILY.into()))
            .or_default()
            .push(FLUENT_ICONS_FAMILY.to_owned());
        icons_loaded = true;
    }

    ctx.set_fonts(fonts);
    icons_loaded
}

/// Helper to create a RichText using the Segoe Fluent Icons font family.
pub fn icon(glyph: &str, size: f32) -> egui::RichText {
    egui::RichText::new(glyph)
        .font(egui::FontId::new(size, FontFamily::Name(FLUENT_ICONS_FAMILY.into())))
}