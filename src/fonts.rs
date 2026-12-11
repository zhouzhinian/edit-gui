//! Font discovery and registration.
//!
//! A code editor lives and dies by its monospace font, so we look for a good one
//! on the system (JetBrains Mono, Iosevka, Maple Mono, …) and fall back to the
//! fonts bundled with egui. A CJK face is added as a fallback so Chinese text in
//! the buffer, in paths and in the UI renders instead of showing tofu boxes.

use std::sync::Arc;

use eframe::egui::{
    Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle,
};

/// Monospace face used for the editing surface.
pub const MONO: &str = "edit-mono";
/// CJK fallback for the editing surface.
pub const MONO_CJK: &str = "edit-mono-cjk";
/// Proportional face used for chrome.
pub const UI_SANS: &str = "edit-sans";
/// CJK fallback for chrome.
pub const UI_CJK: &str = "edit-sans-cjk";
/// The 12px pixel font used by the retro About dialog.
pub const PIXEL: &str = "edit-pixel";

const PIXEL_BYTES: &[u8] = include_bytes!("../assets/fusion-pixel-subset.ttf");

const MONO_PREFERENCE: &[&str] = &[
    "jetbrainsmono",
    "maplemono",
    "iosevka",
    "cascadiacode",
    "firacode",
    "sourcecodepro",
    "hack",
    "dejavusansmono",
    "liberationmono",
    "adwaitamono",
    "monospace",
];

const MONO_CJK_PREFERENCE: &[&str] = &[
    "maplemononfcn",
    "notosansmonocjksc",
    "notosansmonocjk",
    "notosanscjk",
    "notosanssc",
];

const SANS_PREFERENCE: &[&str] = &[
    "inter",
    "notosansregular",
    "cantarell",
    "opensans",
    "adwaitasans",
    "dejavusansregular",
    "dejavusans",
    "liberationsans",
    "notosans",
];

const SANS_CJK_PREFERENCE: &[&str] = &[
    "notosanscjksc",
    "notosanssc",
    "notosanscjk",
    "sourcesans",
    "simhei",
    "notoserifsc",
];

const BAD_WEIGHTS: &[&str] = &[
    "bold",
    "italic",
    "oblique",
    "thin",
    "light",
    "black",
    "medium",
    "semibold",
    "extrabold",
    "extralight",
    "condensed",
    "expanded",
];

pub fn install(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let files = font_files();

    let mono = pick(&files, MONO_PREFERENCE);
    let mono_cjk = pick(&files, MONO_CJK_PREFERENCE).filter(|p| Some(p) != mono.as_ref());
    let sans = pick(&files, SANS_PREFERENCE);
    let sans_cjk = pick(&files, SANS_CJK_PREFERENCE)
        .filter(|p| Some(p) != sans.as_ref() && Some(p) != mono.as_ref());

    let mut mono_fallback = Vec::new();
    if let Some(path) = &mono
        && let Some(data) = load(path)
    {
        fonts.font_data.insert(MONO.to_owned(), Arc::new(data));
        mono_fallback.push(MONO.to_owned());
    }
    if let Some(path) = &mono_cjk
        && let Some(data) = load(path)
    {
        fonts.font_data.insert(MONO_CJK.to_owned(), Arc::new(data));
        mono_fallback.push(MONO_CJK.to_owned());
    }
    // The chosen mono face usually covers latin only: reuse a CJK face for it too.
    if mono_cjk.is_none()
        && sans_cjk.is_some()
        && let Some(path) = &sans_cjk
        && let Some(data) = load(path)
    {
        fonts.font_data.insert(MONO_CJK.to_owned(), Arc::new(data));
        mono_fallback.push(MONO_CJK.to_owned());
    }

    if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
        let mut list = mono_fallback.clone();
        list.extend(family.iter().cloned());
        *family = list;
    }

    let mut sans_fallback = Vec::new();
    if let Some(path) = &sans
        && let Some(data) = load(path)
    {
        fonts.font_data.insert(UI_SANS.to_owned(), Arc::new(data));
        sans_fallback.push(UI_SANS.to_owned());
    }
    if let Some(path) = &sans_cjk
        && let Some(data) = load(path)
    {
        fonts.font_data.insert(UI_CJK.to_owned(), Arc::new(data));
        sans_fallback.push(UI_CJK.to_owned());
    }
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        let mut list = sans_fallback.clone();
        list.extend(family.iter().cloned());
        *family = list;
    }

    fonts.font_data.insert(
        PIXEL.to_owned(),
        Arc::new(FontData::from_static(PIXEL_BYTES)),
    );
    fonts
        .families
        .insert(FontFamily::Name(PIXEL.into()), vec![PIXEL.to_owned()]);

    ctx.set_fonts(fonts);
}

/// Register the text sizes used by the chrome and the editor.
pub fn apply_text_styles(ctx: &Context, editor_size: f32) {
    let text_styles: std::collections::BTreeMap<TextStyle, FontId> = [
        (
            TextStyle::Heading,
            FontId::new(editor_size + 3.0, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(13.8, FontFamily::Proportional)),
        (
            TextStyle::Monospace,
            FontId::new(editor_size, FontFamily::Monospace),
        ),
        (TextStyle::Button, FontId::new(13.4, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.6, FontFamily::Proportional)),
    ]
    .into();
    ctx.all_styles_mut(|style| style.text_styles = text_styles.clone());
}

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn ui_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn pixel_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(PIXEL.into()))
}

fn load(path: &std::path::Path) -> Option<FontData> {
    let bytes = std::fs::read(path).ok()?;
    Some(FontData::from_owned(bytes))
}

fn font_files() -> Vec<std::path::PathBuf> {
    let mut roots: Vec<std::path::PathBuf> = vec![
        "/usr/share/fonts".into(),
        "/usr/local/share/fonts".into(),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        let home = std::path::PathBuf::from(home);
        roots.push(home.join(".local/share/fonts"));
        roots.push(home.join(".fonts"));
    }

    let mut out = Vec::new();
    for root in roots {
        collect(&root, 0, &mut out);
    }
    out
}

fn collect(dir: &std::path::Path, depth: usize, out: &mut Vec<std::path::PathBuf>) {
    if depth > 4 || out.len() > 4000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, depth + 1, out);
        } else if let Some(ext) = path.extension() {
            let ext = ext.to_string_lossy().to_ascii_lowercase();
            if ext == "ttf" || ext == "otf" {
                out.push(path);
            }
        }
    }
}

fn pick(files: &[std::path::PathBuf], preference: &[&str]) -> Option<std::path::PathBuf> {
    let mut best: Option<(i32, &std::path::PathBuf)> = None;
    for path in files {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()) else {
            continue;
        };
        let normalized: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        let Some(rank) = preference
            .iter()
            .position(|needle| normalized.contains(needle))
        else {
            continue;
        };
        let mut score = rank as i32 * 10;
        if BAD_WEIGHTS.iter().any(|bad| normalized.contains(bad)) {
            score += 100;
        }
        if best.is_none_or(|(best_score, _)| score < best_score) {
            best = Some((score, path));
        }
    }
    best.map(|(_, path)| path.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn font_discovery_finds_something_on_linux() {
        // Not a hard requirement (containers may have no fonts), but useful signal.
        let files = font_files();
        if files.is_empty() {
            return;
        }
        let mono = pick(&files, MONO_PREFERENCE);
        assert!(mono.is_some(), "expected a monospace face among {files:?}");
        let name = mono.unwrap().file_name().unwrap().to_string_lossy().to_ascii_lowercase();
        assert!(
            !name.contains("bold") && !name.contains("italic"),
            "picked a styled face: {name}"
        );
    }

    #[test]
    fn pixel_font_is_registered_data() {
        assert!(PIXEL_BYTES.len() > 1000);
    }
}
