//! The application icon.
//!
//! The artwork lives in `assets/edit-gui.png` (256×256, transparent rounded
//! corners) and is embedded into the binary, so the window/taskbar icon and the
//! desktop entry always show the same image without shipping a separate file at
//! runtime.

use std::path::Path;

use eframe::egui::IconData;

const ICON_PNG: &[u8] = include_bytes!("../assets/edit-gui.png");

/// Icon for the window and the taskbar, decoded from the embedded PNG.
pub fn app_icon() -> IconData {
    let image = decode().expect("assets/edit-gui.png is a valid PNG");
    let (width, height) = image.dimensions();
    IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

/// Write the icon as a PNG of the requested size (`--export-icon`).
pub fn export_png(path: &Path, size: u32) -> Result<(), String> {
    let image = decode()?;
    let image = if image.width() == size && image.height() == size {
        image
    } else {
        image::imageops::resize(&image, size, size, image::imageops::FilterType::Lanczos3)
    };
    image::save_buffer(
        path,
        image.as_raw(),
        image.width(),
        image.height(),
        image::ColorType::Rgba8,
    )
    .map_err(|err| format!("无法写入 {}：{err}", path.display()))
}

fn decode() -> Result<image::RgbaImage, String> {
    image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .map(|image| image.to_rgba8())
        .map_err(|err| format!("无法解析内置图标：{err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_embedded_and_has_transparent_corners() {
        let icon = app_icon();
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        assert_eq!(icon.rgba[3], 0, "corner pixel must stay transparent");
        let center = ((128 * 256 + 128) * 4) as usize;
        assert_eq!(icon.rgba[center + 3], 255, "centre must be opaque");
    }

    #[test]
    fn exported_icon_roundtrips_and_resizes() {
        let dir = std::env::temp_dir().join(format!("edit-gui-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();

        let full = dir.join("icon.png");
        export_png(&full, 256).unwrap();
        assert!(std::fs::read(&full).unwrap().starts_with(&[0x89, b'P', b'N', b'G']));

        let small = dir.join("small.png");
        export_png(&small, 48).unwrap();
        assert_eq!(image::image_dimensions(&small).unwrap(), (48, 48));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
