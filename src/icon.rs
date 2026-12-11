//! A tiny procedurally drawn app icon, so the editor has an identity in the
//! taskbar, window list and application menu without shipping a binary asset.
//!
//! Everything is drawn in a 64×64 "design space" and scaled to whatever size is
//! requested (64 px for the live window, 256 px when exported for the desktop
//! entry).

use std::path::Path;

use eframe::egui::IconData;

const DESIGN: f32 = 64.0;

const BG: [u8; 3] = [0x1d, 0x1d, 0x24];
const ACCENT: [u8; 3] = [0x6b, 0x8c, 0xff];
const DIM: [u8; 3] = [0x5d, 0x5d, 0x6b];

pub fn app_icon() -> IconData {
    draw(64)
}

pub fn draw(size: u32) -> IconData {
    let k = size as f32 / DESIGN;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);

    for y in 0..size {
        for x in 0..size {
            // Pixel centre in design space.
            let fx = (x as f32 + 0.5) / k;
            let fy = (y as f32 + 0.5) / k;

            let alpha = rounded_rect_coverage(fx, fy, 1.0, 1.0, DESIGN - 1.0, DESIGN - 1.0, 12.0, k);
            let mut color = BG;

            if alpha > 0.0 {
                let border = rounded_rect_ring(
                    fx,
                    fy,
                    2.5,
                    3.0,
                    DESIGN - 2.5,
                    DESIGN - 4.0,
                    11.0,
                    k,
                );
                color = blend(color, ACCENT, border);

                // ">_" prompt.
                let chevron = segment(fx, fy, 17.0, 24.0, 28.0, 33.0, 3.2, k)
                    .max(segment(fx, fy, 28.0, 33.0, 17.0, 42.0, 3.2, k));
                let caret = segment(fx, fy, 32.0, 42.0, 45.0, 42.0, 3.2, k);
                color = blend(color, ACCENT, chevron.max(caret));

                // Three "text" lines to the right, like a buffer of code.
                for (ly, lw) in [(20.0, 18.0), (29.0, 15.0), (38.0, 10.0)] {
                    let line = segment(fx, fy, 34.0, ly, 34.0 + lw, ly, 1.6, k);
                    color = blend(color, DIM, line * 0.55);
                }
            }

            rgba.extend_from_slice(&[
                color[0],
                color[1],
                color[2],
                (alpha.clamp(0.0, 1.0) * 255.0) as u8,
            ]);
        }
    }

    IconData {
        rgba,
        width: size,
        height: size,
    }
}

/// Write a square PNG icon to `path` (used by `--export-icon`).
pub fn export_png(path: &Path, size: u32) -> Result<(), String> {
    let icon = draw(size);
    image::save_buffer(
        path,
        &icon.rgba,
        icon.width,
        icon.height,
        image::ColorType::Rgba8,
    )
    .map_err(|err| format!("无法写入 {}：{err}", path.display()))
}

fn blend(base: [u8; 3], top: [u8; 3], amount: f32) -> [u8; 3] {
    let a = amount.clamp(0.0, 1.0);
    [
        (base[0] as f32 * (1.0 - a) + top[0] as f32 * a) as u8,
        (base[1] as f32 * (1.0 - a) + top[1] as f32 * a) as u8,
        (base[2] as f32 * (1.0 - a) + top[2] as f32 * a) as u8,
    ]
}

/// Anti-aliased coverage of a rounded rectangle, in design space.
fn rounded_rect_coverage(
    x: f32,
    y: f32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
    k: f32,
) -> f32 {
    let cx = x.clamp(left + radius, right - radius);
    let cy = y.clamp(top + radius, bottom - radius);
    let dx = x - cx;
    let dy = y - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    ((radius - dist) * k + 0.5).clamp(0.0, 1.0)
}

/// Coverage of a ~1.5 design-unit ring just inside the rounded rectangle.
fn rounded_rect_ring(
    x: f32,
    y: f32,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    radius: f32,
    k: f32,
) -> f32 {
    let outer = rounded_rect_coverage(x, y, left, top, right, bottom, radius, k);
    let inner = rounded_rect_coverage(
        x,
        y,
        left + 1.5,
        top + 1.5,
        right - 1.5,
        bottom - 1.5,
        (radius - 1.5).max(0.5),
        k,
    );
    (outer - inner).clamp(0.0, 1.0)
}

/// Anti-aliased coverage of a thick line segment, in design space.
fn segment(
    px: f32,
    py: f32,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    thickness: f32,
    k: f32,
) -> f32 {
    let (dx, dy) = (x2 - x1, y2 - y1);
    let len_sq = dx * dx + dy * dy;
    let t = if len_sq <= f32::EPSILON {
        0.0
    } else {
        (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0)
    };
    let cx = x1 + t * dx;
    let cy = y1 + t * dy;
    let dist = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt();
    ((thickness * 0.5 - dist) * k + 0.5).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_expected_size_and_transparent_corners() {
        let icon = app_icon();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        assert_eq!(icon.rgba[3], 0, "corner pixel must be transparent");
        let center = ((32 * 64 + 32) * 4) as usize;
        assert_eq!(icon.rgba[center + 3], 255, "centre must be opaque");
    }

    #[test]
    fn exported_icon_roundtrips() {
        let dir = std::env::temp_dir().join(format!("edit-gui-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("icon.png");
        export_png(&path, 256).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
