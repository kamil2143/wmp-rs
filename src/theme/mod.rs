pub mod app_icon;
pub mod fonts;
pub mod icons;

use egui::{Color32, CornerRadius, Stroke, Visuals};

/// Windows 11 Fluent Dark Design palette (matching WMP 1:1)
pub struct FluentTheme {
    pub bg: Color32,
    pub surface_panel: Color32,
    pub surface_hover: Color32,
    pub surface_pressed: Color32,
    pub border: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
}

impl Default for FluentTheme {
    fn default() -> Self {
        let accent = read_windows_accent_color().unwrap_or(Color32::from_rgb(0x60, 0xCD, 0xFF));
        let accent_hover = Color32::from_rgb(
            accent.r().saturating_add(20),
            accent.g().saturating_add(20),
            accent.b().saturating_add(20),
        );
        Self {
            bg: Color32::from_rgb(0x20, 0x20, 0x20),
            surface_panel: Color32::from_rgba_unmultiplied(0x2C, 0x2C, 0x2C, 0xCC),
            surface_hover: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x16),
            surface_pressed: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x0E),
            border: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x14), // ~rgba(255,255,255,0.08)
            text_primary: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            text_secondary: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xA8),
            accent,
            accent_hover,
        }
    }
}

impl FluentTheme {
    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = Visuals::dark();
        visuals.panel_fill = Color32::TRANSPARENT;
        visuals.window_fill = self.bg;
        visuals.extreme_bg_color = Color32::from_rgb(0x14, 0x14, 0x14);
        visuals.faint_bg_color = Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0x0A);
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.window_corner_radius = CornerRadius::same(8);
        visuals.selection.bg_fill = self.accent;
        visuals.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);

        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.hovered.bg_fill = self.surface_hover;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.active.bg_fill = self.surface_pressed;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, self.accent);

        ctx.set_visuals(visuals);
    }
}

#[cfg(windows)]
fn read_windows_accent_color() -> Option<Color32> {
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };

    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            0,
            KEY_READ,
            &mut key,
        )
        .is_err()
        {
            return None;
        }

        let mut val: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let mut reg_type = REG_DWORD;
        let status = RegQueryValueExW(
            key,
            w!("AccentColor"),
            None,
            Some(&mut reg_type),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        );
        let _ = RegCloseKey(key);

        if status.is_ok() {
            // DWM AccentColor is stored as 0xAABBGGRR
            let r = (val & 0xFF) as u8;
            let g = ((val >> 8) & 0xFF) as u8;
            let b = ((val >> 16) & 0xFF) as u8;
            Some(Color32::from_rgb(r, g, b))
        } else {
            None
        }
    }
}

#[cfg(not(windows))]
fn read_windows_accent_color() -> Option<Color32> {
    None
}
