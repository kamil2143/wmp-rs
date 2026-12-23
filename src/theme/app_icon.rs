use egui::{Color32, IconData, Painter, Pos2, Stroke, Vec2};
use std::f32::consts::TAU;

/// Generates a crisp, anti-aliased Windows 11 Media Player-style RGBA icon
/// for the window titlebar, Alt+Tab, and taskbar.
pub fn generate_wmp_icon(size: u32) -> IconData {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let c = (size as f32 - 1.0) * 0.5;
    let r_outer = size as f32 * 0.46;
    let r_inner = size as f32 * 0.34;

    // Play triangle vertices (pointing right, centered slightly right for optical balance)
    let tri_cx = c + size as f32 * 0.025;
    let tri_r = size as f32 * 0.165;
    let p0 = (tri_cx - tri_r * 0.65, c - tri_r * 0.90);
    let p1 = (tri_cx - tri_r * 0.65, c + tri_r * 0.90);
    let p2 = (tri_cx + tri_r * 0.95, c);

    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 - c;
            let dy = y as f32 - c;
            let dist = (dx * dx + dy * dy).sqrt();

            // Outer circle alpha with 1px smooth anti-aliasing
            let outer_a = (r_outer + 0.5 - dist).clamp(0.0, 1.0);
            if outer_a <= 0.0 {
                continue;
            }

            // Diagonal Fluent gradient (deep blue -> bright cyan #60CDFF)
            let t = ((dx + dy) / (2.0 * r_outer) + 0.5).clamp(0.0, 1.0);
            let mut r = lerp(0x00, 0x60, t);
            let mut g = lerp(0x5F, 0xCD, t);
            let mut b = lerp(0xB8, 0xFF, t);

            // Inner dark disc ring (matching Windows 11 Media Player concentric look)
            let inner_mask = (r_inner + 0.5 - dist).clamp(0.0, 1.0);
            if inner_mask > 0.0 {
                let dark_r = 0x18 as f32;
                let dark_g = 0x22 as f32;
                let dark_b = 0x30 as f32;
                r = r * (1.0 - inner_mask * 0.68) + dark_r * (inner_mask * 0.68);
                g = g * (1.0 - inner_mask * 0.68) + dark_g * (inner_mask * 0.68);
                b = b * (1.0 - inner_mask * 0.68) + dark_b * (inner_mask * 0.68);
            }

            // Crisp white Play triangle in the center
            if point_in_triangle((x as f32, y as f32), p0, p1, p2) {
                r = 255.0;
                g = 255.0;
                b = 255.0;
            }

            let idx = ((y * size + x) * 4) as usize;
            rgba[idx] = r.round() as u8;
            rgba[idx + 1] = g.round() as u8;
            rgba[idx + 2] = b.round() as u8;
            rgba[idx + 3] = (outer_a * 255.0).round() as u8;
        }
    }

    IconData {
        rgba,
        width: size,
        height: size,
    }
}

/// Draws the vector WMP-style icon with an optional spinning loading arc around it.
pub fn draw_wmp_logo(painter: &Painter, center: Pos2, radius: f32, spinner_angle: Option<f32>) {
    // Outer Fluent blue/cyan disc
    painter.circle_filled(center, radius, Color32::from_rgb(0x1E, 0x90, 0xE8));
    painter.circle_stroke(
        center,
        radius,
        Stroke::new((radius * 0.10).max(1.5), Color32::from_rgb(0x60, 0xCD, 0xFF)),
    );

    // Inner dark concentric ring
    painter.circle_filled(center, radius * 0.72, Color32::from_rgb(0x1B, 0x26, 0x36));

    // White Play triangle
    let tr = radius * 0.36;
    let ox = radius * 0.06;
    let pts = vec![
        Pos2::new(center.x - tr * 0.65 + ox, center.y - tr * 0.88),
        Pos2::new(center.x - tr * 0.65 + ox, center.y + tr * 0.88),
        Pos2::new(center.x + tr * 0.95 + ox, center.y),
    ];
    painter.add(egui::Shape::convex_polygon(pts, Color32::WHITE, Stroke::NONE));

    // Optional spinning progress ring when loading
    if let Some(angle) = spinner_angle {
        let ring_r = radius + (radius * 0.22).max(6.0);
        let segs = 28;
        let arc_len = TAU * 0.28;
        let pts: Vec<Pos2> = (0..=segs)
            .map(|i| {
                let a = angle + (i as f32 / segs as f32) * arc_len;
                center + Vec2::new(a.cos() * ring_r, a.sin() * ring_r)
            })
            .collect();
        painter.add(egui::Shape::line(
            pts,
            Stroke::new((radius * 0.09).max(2.5), Color32::from_rgb(0x60, 0xCD, 0xFF)),
        ));
    }
}

#[inline]
fn lerp(a: u8, b: u8, t: f32) -> f32 {
    a as f32 + (b as f32 - a as f32) * t
}

fn point_in_triangle(p: (f32, f32), a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let sign = |p1: (f32, f32), p2: (f32, f32), p3: (f32, f32)| {
        (p1.0 - p3.0) * (p2.1 - p3.1) - (p2.0 - p3.0) * (p1.1 - p3.1)
    };
    let d1 = sign(p, a, b);
    let d2 = sign(p, b, c);
    let d3 = sign(p, c, a);
    let has_neg = (d1 < 0.0) || (d2 < 0.0) || (d3 < 0.0);
    let has_pos = (d1 > 0.0) || (d2 > 0.0) || (d3 > 0.0);
    !(has_neg && has_pos)
}
