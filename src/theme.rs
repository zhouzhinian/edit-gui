//! Colour palettes and the egui style that goes with them.
//!
//! The dark palette borrows the two-tone look of Microsoft Edit: a near-black
//! editing surface with a deep navy strip for the menu bar and the status bar.

use eframe::egui::{Color32, Context, Visuals};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
}

impl ThemeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::Light => "light",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" => Some(ThemeKind::Dark),
            "light" => Some(ThemeKind::Light),
            _ => None,
        }
    }
}

/// Every colour the UI needs, in one flat struct so it can be copied around.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub is_dark: bool,

    pub window_bg: Color32,
    pub chrome_bg: Color32,
    pub chrome_fg: Color32,
    pub chrome_dim: Color32,

    pub tab_active_bg: Color32,
    pub tab_active_fg: Color32,
    pub tab_inactive_bg: Color32,
    pub tab_inactive_fg: Color32,
    pub tab_border: Color32,

    pub menu_bg: Color32,
    pub menu_fg: Color32,
    pub menu_hover_bg: Color32,

    pub editor_bg: Color32,
    pub text: Color32,
    pub gutter_fg: Color32,
    pub gutter_active_fg: Color32,
    pub gutter_border: Color32,
    pub current_line: Color32,

    pub selection_bg: Color32,
    pub search_bg: Color32,
    pub search_active_bg: Color32,

    pub status_bg: Color32,
    pub status_fg: Color32,
    pub status_dim: Color32,

    pub accent: Color32,
    pub border: Color32,
    pub panel_bg: Color32,
    pub panel_fg: Color32,
    pub input_bg: Color32,
    pub button_bg: Color32,
    pub button_hover: Color32,

    pub syn_keyword: Color32,
    pub syn_type: Color32,
    pub syn_string: Color32,
    pub syn_number: Color32,
    pub syn_comment: Color32,
    pub syn_function: Color32,
    pub syn_macro: Color32,
    pub syn_attribute: Color32,
    pub syn_operator: Color32,
    pub syn_heading: Color32,
    pub syn_link: Color32,
}

pub fn palette(kind: ThemeKind) -> Palette {
    match kind {
        ThemeKind::Dark => dark(),
        ThemeKind::Light => light(),
    }
}

fn dark() -> Palette {
    let c = |r: u8, g: u8, b: u8| Color32::from_rgb(r, g, b);
    Palette {
        is_dark: true,

        window_bg: c(0x16, 0x16, 0x1b),
        chrome_bg: c(0x1a, 0x1a, 0x20),
        chrome_fg: c(0xdf, 0xdf, 0xe8),
        chrome_dim: c(0x8d, 0x8d, 0x9a),

        tab_active_bg: c(0x2b, 0x2b, 0x34),
        tab_active_fg: c(0xf2, 0xf2, 0xf6),
        tab_inactive_bg: c(0x1a, 0x1a, 0x20),
        tab_inactive_fg: c(0x8d, 0x8d, 0x9a),
        tab_border: c(0x33, 0x33, 0x3d),

        menu_bg: c(0x10, 0x16, 0x3a),
        menu_fg: c(0xef, 0xf1, 0xff),
        menu_hover_bg: c(0x2b, 0x35, 0x70),

        editor_bg: c(0x1d, 0x1d, 0x24),
        text: c(0xd8, 0xd8, 0xdf),
        gutter_fg: c(0x5d, 0x5d, 0x6b),
        gutter_active_fg: c(0xe8, 0xe8, 0xf2),
        gutter_border: c(0x2a, 0x2a, 0x33),
        current_line: Color32::from_rgba_unmultiplied(0xff, 0xff, 0xff, 0x0c),

        selection_bg: c(0x2c, 0x4a, 0x86),
        search_bg: c(0x6d, 0x5a, 0x16),
        search_active_bg: c(0xbb, 0x8f, 0x28),

        status_bg: c(0x10, 0x16, 0x3a),
        status_fg: c(0xd5, 0xda, 0xf5),
        status_dim: c(0x8a, 0x90, 0xb8),

        accent: c(0x6b, 0x8c, 0xff),
        border: c(0x2c, 0x2c, 0x36),
        panel_bg: c(0x20, 0x20, 0x28),
        panel_fg: c(0xe2, 0xe2, 0xea),
        input_bg: c(0x15, 0x15, 0x1b),
        button_bg: c(0x2a, 0x2a, 0x34),
        button_hover: c(0x37, 0x37, 0x44),

        syn_keyword: c(0x82, 0xaa, 0xff),
        syn_type: c(0x6f, 0xd3, 0xc0),
        syn_string: c(0xc3, 0xe8, 0x8d),
        syn_number: c(0xf7, 0x8c, 0x6c),
        syn_comment: c(0x5f, 0x6d, 0x80),
        syn_function: c(0xff, 0xcb, 0x6b),
        syn_macro: c(0xff, 0x9e, 0x64),
        syn_attribute: c(0xc7, 0x92, 0xea),
        syn_operator: c(0x89, 0xdd, 0xff),
        syn_heading: c(0xff, 0xd4, 0x79),
        syn_link: c(0x82, 0xaa, 0xff),
    }
}

fn light() -> Palette {
    let c = |r: u8, g: u8, b: u8| Color32::from_rgb(r, g, b);
    Palette {
        is_dark: false,

        window_bg: c(0xea, 0xec, 0xf1),
        chrome_bg: c(0xe1, 0xe4, 0xea),
        chrome_fg: c(0x22, 0x25, 0x2d),
        chrome_dim: c(0x6c, 0x72, 0x80),

        tab_active_bg: c(0xfb, 0xfb, 0xfd),
        tab_active_fg: c(0x1a, 0x1d, 0x25),
        tab_inactive_bg: c(0xda, 0xdd, 0xe5),
        tab_inactive_fg: c(0x66, 0x6c, 0x7a),
        tab_border: c(0xc9, 0xcd, 0xd8),

        menu_bg: c(0xd6, 0xdd, 0xf3),
        menu_fg: c(0x1e, 0x24, 0x3d),
        menu_hover_bg: c(0xb9, 0xc6, 0xee),

        editor_bg: c(0xfb, 0xfb, 0xfd),
        text: c(0x23, 0x26, 0x2e),
        gutter_fg: c(0x9c, 0xa1, 0xad),
        gutter_active_fg: c(0x23, 0x26, 0x2e),
        gutter_border: c(0xdf, 0xe2, 0xe9),
        current_line: Color32::from_rgba_unmultiplied(0x00, 0x00, 0x00, 0x08),

        selection_bg: c(0xb9, 0xd3, 0xff),
        search_bg: c(0xff, 0xe9, 0xa8),
        search_active_bg: c(0xff, 0xb8, 0x4d),

        status_bg: c(0xd6, 0xdd, 0xf3),
        status_fg: c(0x24, 0x2a, 0x40),
        status_dim: c(0x6f, 0x75, 0x90),

        accent: c(0x2f, 0x62, 0xd8),
        border: c(0xd4, 0xd8, 0xe2),
        panel_bg: c(0xff, 0xff, 0xff),
        panel_fg: c(0x23, 0x26, 0x2e),
        input_bg: c(0xf1, 0xf2, 0xf7),
        button_bg: c(0xe6, 0xe9, 0xf0),
        button_hover: c(0xd9, 0xde, 0xe9),

        syn_keyword: c(0x0b, 0x57, 0xd0),
        syn_type: c(0x0a, 0x6f, 0x63),
        syn_string: c(0x1a, 0x7f, 0x37),
        syn_number: c(0xa8, 0x4a, 0x00),
        syn_comment: c(0x6a, 0x73, 0x7d),
        syn_function: c(0x7b, 0x3f, 0xc1),
        syn_macro: c(0xb3, 0x59, 0x00),
        syn_attribute: c(0x7a, 0x3b, 0xb5),
        syn_operator: c(0x0a, 0x6a, 0x8a),
        syn_heading: c(0x8a, 0x5a, 0x00),
        syn_link: c(0x0b, 0x57, 0xd0),
    }
}

/// Push a palette into the egui style (widget colours, selection, spacing).
pub fn apply_style(ctx: &Context, pal: Palette) {
    let mut visuals = if pal.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.window_fill = pal.panel_bg;
    visuals.panel_fill = pal.panel_bg;
    visuals.window_stroke = eframe::egui::Stroke::new(1.0, pal.border);
    visuals.extreme_bg_color = pal.input_bg;
    visuals.faint_bg_color = if pal.is_dark {
        Color32::from_rgb(0x24, 0x24, 0x2c)
    } else {
        Color32::from_rgb(0xf0, 0xf1, 0xf6)
    };
    visuals.override_text_color = Some(pal.panel_fg);
    visuals.selection.bg_fill = pal.selection_bg;
    visuals.selection.stroke = eframe::egui::Stroke::new(1.0, pal.text);
    visuals.text_cursor.stroke = eframe::egui::Stroke::new(2.0, pal.accent);

    visuals.widgets.noninteractive.fg_stroke = eframe::egui::Stroke::new(1.0, pal.panel_fg);
    visuals.widgets.noninteractive.weak_bg_fill = pal.panel_bg;
    visuals.widgets.inactive.fg_stroke = eframe::egui::Stroke::new(1.0, pal.panel_fg);
    visuals.widgets.inactive.weak_bg_fill = pal.button_bg;
    visuals.widgets.inactive.bg_stroke = eframe::egui::Stroke::new(1.0, pal.border);
    visuals.widgets.hovered.weak_bg_fill = pal.button_hover;
    visuals.widgets.hovered.bg_stroke = eframe::egui::Stroke::new(1.0, pal.accent);
    visuals.widgets.active.weak_bg_fill = pal.button_hover;
    visuals.widgets.active.bg_stroke = eframe::egui::Stroke::new(1.0, pal.accent);

    ctx.all_styles_mut(|style| {
        style.visuals = visuals.clone();
        style.spacing.item_spacing = eframe::egui::vec2(6.0, 5.0);
        style.spacing.button_padding = eframe::egui::vec2(9.0, 4.0);
        style.spacing.scroll.bar_width = 10.0;
    });
    ctx.set_theme(if pal.is_dark {
        eframe::egui::ThemePreference::Dark
    } else {
        eframe::egui::ThemePreference::Light
    });
}
