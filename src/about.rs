//! The "About" dialog, drawn in the retro double-line style of the original
//! MS-DOS Editor that Microsoft Edit pays homage to.

use eframe::egui::{
    Align2, Color32, Context, CursorIcon, Id, Pos2, Rect, Sense, StrokeKind, Vec2, Window,
};

use crate::fonts;
use crate::theme::Palette;

const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 208.0;

pub fn show(ctx: &Context, open: &mut bool, pal: &Palette) {
    if !*open {
        return;
    }

    let bg = if pal.is_dark {
        Color32::from_rgb(0x3f, 0x3d, 0x36)
    } else {
        Color32::from_rgb(0xda, 0xd6, 0xc8)
    };
    let fg = if pal.is_dark {
        Color32::from_rgb(0xfb, 0xf1, 0xc7)
    } else {
        Color32::from_rgb(0x2b, 0x29, 0x22)
    };
    let shadow = Color32::from_black_alpha(if pal.is_dark { 120 } else { 50 });

    let size = Vec2::new(WIDTH, HEIGHT);
    Window::new("关于 Edit GUI")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .fixed_size(size)
        .fixed_pos(Pos2::new(
            ctx.content_rect().center().x - WIDTH / 2.0,
            ctx.content_rect().center().y - HEIGHT / 2.0,
        ))
        .show(ctx, |ui| {
            let rect = Rect::from_min_size(ui.min_rect().min, size);
            let painter = ui.painter().clone();
            let font = fonts::pixel_font(15.0);
            let title_font = fonts::pixel_font(16.5);

            painter.rect_filled(rect, 0.0, bg);

            let outer = rect.shrink(12.0);
            // Double frame with a gap for the title, exactly like the classic dialog.
            let gap_start = outer.min.x + 10.0;
            let gap_end = outer.min.x + 78.0;
            let line = |a: Pos2, b: Pos2, w: f32, c: Color32| painter.line_segment([a, b], (w, c));

            line(outer.left_top(), Pos2::new(gap_start, outer.top()), 2.0, fg);
            line(Pos2::new(gap_end, outer.top()), outer.right_top(), 2.0, fg);
            line(outer.right_top(), outer.right_bottom(), 2.0, fg);
            line(outer.right_bottom(), outer.left_bottom(), 2.0, fg);
            line(outer.left_bottom(), outer.left_top(), 2.0, fg);

            let inner = outer.shrink(4.0);
            let inner_gap_start = inner.min.x + 5.0;
            let inner_gap_end = inner.min.x + 83.0;
            let faint = fg.gamma_multiply(0.55);
            line(inner.left_top(), Pos2::new(inner_gap_start, inner.top()), 1.0, faint);
            line(Pos2::new(inner_gap_end, inner.top()), inner.right_top(), 1.0, faint);
            line(inner.right_top(), inner.right_bottom(), 1.0, faint);
            line(inner.right_bottom(), inner.left_bottom(), 1.0, faint);
            line(inner.left_bottom(), inner.left_top(), 1.0, faint);

            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(outer.min.x + 6.0, outer.min.y - 9.0),
                    Vec2::new(70.0, 18.0),
                ),
                0.0,
                bg,
            );
            painter.text(
                Pos2::new(outer.min.x + 12.0, outer.min.y - 9.0),
                Align2::LEFT_TOP,
                "About",
                title_font,
                fg,
            );

            let center_x = rect.center().x;
            painter.text(
                Pos2::new(center_x, rect.top() + 44.0),
                Align2::CENTER_TOP,
                "Edit GUI",
                font.clone(),
                fg,
            );
            painter.text(
                Pos2::new(center_x, rect.top() + 66.0),
                Align2::CENTER_TOP,
                concat!("Version ", env!("CARGO_PKG_VERSION")),
                font.clone(),
                fg,
            );
            painter.text(
                Pos2::new(center_x, rect.top() + 88.0),
                Align2::CENTER_TOP,
                "A native GUI for Microsoft Edit",
                font.clone(),
                fg,
            );
            painter.text(
                Pos2::new(center_x, rect.top() + 108.0),
                Align2::CENTER_TOP,
                "Rust + egui",
                font.clone(),
                fg,
            );

            // Classic [Ok] button.
            let button = Rect::from_center_size(
                Pos2::new(center_x, rect.top() + 156.0),
                Vec2::new(78.0, 30.0),
            );
            let response = ui.interact(button, Id::unique("about-ok"), Sense::click());
            if response.hovered() {
                ctx.set_cursor_icon(CursorIcon::PointingHand);
            }
            let pressed = response.is_pointer_button_down_on();
            let button = if pressed {
                button.translate(Vec2::new(1.0, 1.0))
            } else {
                button
            };
            if !pressed {
                painter.rect_filled(button.translate(Vec2::new(2.0, 2.0)), 0.0, shadow);
            }
            let (fill, text_color) = if response.hovered() && !pressed {
                (fg, bg)
            } else {
                (bg, fg)
            };
            painter.rect_filled(button, 0.0, fill);
            painter.rect_stroke(button, 0.0, (1.0, fg), StrokeKind::Inside);
            painter.text(button.center(), Align2::CENTER_CENTER, "[Ok]", font, text_color);

            if response.clicked() || ctx.input(|i| i.key_pressed(eframe::egui::Key::Escape)) {
                *open = false;
            }
        });
}
