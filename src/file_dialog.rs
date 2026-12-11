//! A self-contained file picker.
//!
//! Opening a native GTK/portal dialog would drag in system dependencies (and a
//! second event loop), so the editor ships its own: a directory list, a path
//! field and a filename field. It always works, including in minimal sessions.

use std::path::{Path, PathBuf};

use eframe::egui::{
    Align, Context, CursorIcon, Key, Layout, Modifiers, RichText, ScrollArea, Sense, Ui, Vec2,
    Window,
};

use crate::fonts;
use crate::settings::home_dir;
use crate::theme::Palette;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Open,
    Save,
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub size: u64,
}

pub enum Outcome {
    Cancelled,
    Chosen(PathBuf),
}

pub struct FileDialog {
    pub mode: Mode,
    pub dir: PathBuf,
    entries: Vec<Entry>,
    pub selected: Option<usize>,
    pub file_name: String,
    /// Show entries whose name starts with a dot (Ctrl+H).
    pub show_hidden: bool,
    pub error: Option<String>,
    path_input: String,
    confirm_overwrite: Option<PathBuf>,
    focus_name_requested: bool,
}

impl FileDialog {
    pub fn new(mode: Mode, dir: PathBuf, file_name: String) -> Self {
        let mut dialog = Self {
            mode,
            dir: dir.clone(),
            entries: Vec::new(),
            selected: None,
            file_name,
            show_hidden: false,
            error: None,
            path_input: dir.display().to_string(),
            confirm_overwrite: None,
            focus_name_requested: true,
        };
        dialog.refresh();
        dialog
    }

    /// Start with hidden entries shown (or not), remembering the caller's
    /// preference from the settings file.
    pub fn with_show_hidden(mut self, show: bool) -> Self {
        if show != self.show_hidden {
            self.show_hidden = show;
            self.refresh();
        }
        self
    }

    fn toggle_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        let keep = self
            .selected
            .and_then(|index| self.entries.get(index))
            .map(|entry| entry.name.clone());
        self.refresh();
        if let Some(name) = keep {
            self.selected = self.entries.iter().position(|entry| entry.name == name);
        }
    }

    fn refresh(&mut self) {
        self.path_input = self.dir.display().to_string();
        match read_dir_entries(&self.dir, self.show_hidden) {
            Ok(entries) => {
                self.entries = entries;
                self.error = None;
                self.selected = None;
            }
            Err(err) => {
                self.entries.clear();
                self.error = Some(format!("无法读取目录：{err}"));
            }
        }
    }

    fn navigate(&mut self, dir: PathBuf) {
        if dir.is_dir() {
            self.dir = dir;
            self.refresh();
        } else {
            self.error = Some(format!("不是目录：{}", dir.display()));
        }
    }

    fn parent_of(&self) -> Option<PathBuf> {
        self.dir.parent().map(|p| p.to_path_buf())
    }

    fn chosen_path(&self) -> Option<PathBuf> {
        let name = self.file_name.trim();
        let name = if name.is_empty() {
            self.selected
                .and_then(|i| self.entries.get(i))
                .map(|e| e.name.clone())?
        } else {
            name.to_owned()
        };
        let expanded = expand_tilde(&name);
        let candidate = if expanded.is_absolute() {
            expanded
        } else {
            self.dir.join(expanded)
        };
        Some(candidate)
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        pal: &Palette,
        open: &mut bool,
    ) -> Option<Outcome> {
        let title = match self.mode {
            Mode::Open => "打开文件",
            Mode::Save => "另存为",
        };
        let mut outcome = None;
        let mut close_requested = false;

        // Ctrl+H toggles dotfiles, like most file managers.
        if ctx.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::H)) {
            self.toggle_hidden();
        }

        Window::new(title)
            .open(open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 500.0])
            .min_size([520.0, 340.0])
            .fixed_pos(centered(ctx, Vec2::new(760.0, 500.0)))
            .show(ctx, |ui| {
                // ---- toolbar ------------------------------------------------
                ui.horizontal(|ui| {
                    if ui.button("⬆ 上级").clicked()
                        && let Some(parent) = self.parent_of()
                    {
                        self.navigate(parent);
                    }
                    if ui.button("🏠 主目录").clicked() {
                        self.navigate(home_dir());
                    }
                    if ui.button("⟳ 刷新").clicked() {
                        self.refresh();
                    }
                    let hidden_color = if self.show_hidden {
                        pal.accent
                    } else {
                        pal.panel_fg
                    };
                    let toggle = ui.add(eframe::egui::Button::new(
                        RichText::new("显示隐藏").size(12.6).color(hidden_color),
                    ));
                    if toggle
                        .on_hover_text("显示以 . 开头的文件与目录 (Ctrl+H)")
                        .clicked()
                    {
                        self.toggle_hidden();
                    }
                    ui.add_space(4.0);
                    ui.scope(|ui| {
                        ui.set_max_width((ui.available_width() - 8.0).max(120.0));
                        let response = ui.add(
                            eframe::egui::TextEdit::singleline(&mut self.path_input)
                                .desired_width(f32::INFINITY)
                                .hint_text("路径"),
                        );
                        if response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            self.navigate(expand_tilde(&self.path_input));
                        }
                    });
                });

                if let Some(error) = &self.error {
                    ui.colored_label(
                        if pal.is_dark {
                            eframe::egui::Color32::from_rgb(0xff, 0x8a, 0x80)
                        } else {
                            eframe::egui::Color32::from_rgb(0xb0, 0x24, 0x1c)
                        },
                        error,
                    );
                }

                ui.separator();

                // ---- file list ----------------------------------------------
                let list_height = (ui.available_height() - 78.0).max(120.0);
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(list_height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let entries: Vec<(usize, String, PathBuf, bool, u64)> = self
                            .entries
                            .iter()
                            .enumerate()
                            .map(|(i, e)| (i, e.name.clone(), e.path.clone(), e.is_dir, e.size))
                            .collect();
                        for (index, name, path, is_dir, size) in entries {
                            let response = entry_row(ui, &name, is_dir, size, self.selected == Some(index), pal);
                            if response.hovered() {
                                ctx.set_cursor_icon(CursorIcon::PointingHand);
                            }
                            if response.clicked() {
                                self.selected = Some(index);
                                if !is_dir
                                    && matches!(self.mode, Mode::Save)
                                {
                                    self.file_name = name.clone();
                                }
                                if !is_dir && matches!(self.mode, Mode::Open) {
                                    self.file_name = name.clone();
                                }
                            }
                            if response.double_clicked() {
                                if is_dir {
                                    self.navigate(path.clone());
                                } else {
                                    outcome = Some(Outcome::Chosen(path.clone()));
                                }
                            }
                        }
                        if self.entries.is_empty() {
                            ui.add_space(8.0);
                            ui.weak("这个目录是空的");
                        }
                    });

                ui.separator();

                // ---- footer -------------------------------------------------
                ui.horizontal(|ui| {
                    ui.label(if matches!(self.mode, Mode::Save) {
                        "文件名"
                    } else {
                        "打开"
                    });
                    let response = ui.add(
                        eframe::egui::TextEdit::singleline(&mut self.file_name)
                            .desired_width((ui.available_width() - 230.0).max(140.0))
                            .hint_text("输入文件名"),
                    );
                    if self.focus_name_requested {
                        response.request_focus();
                        self.focus_name_requested = false;
                    }
                    let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));

                    let confirm_label = match self.mode {
                        Mode::Open => "打开",
                        Mode::Save => "保存",
                    };
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_requested = true;
                        }
                        if ui.button(confirm_label).clicked() || enter {
                            self.try_confirm(&mut outcome);
                        }
                    });
                });

                if let Some(path) = self.confirm_overwrite.clone() {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            if pal.is_dark {
                                eframe::egui::Color32::from_rgb(0xff, 0xc1, 0x66)
                            } else {
                                eframe::egui::Color32::from_rgb(0x9a, 0x5b, 0x00)
                            },
                            format!("{} 已存在，是否覆盖？", path.display()),
                        );
                        if ui.button("覆盖").clicked() {
                            outcome = Some(Outcome::Chosen(path.clone()));
                            self.confirm_overwrite = None;
                        }
                        if ui.button("返回").clicked() {
                            self.confirm_overwrite = None;
                        }
                    });
                }
            });

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            close_requested = true;
        }
        if close_requested || !*open {
            *open = false;
            return Some(Outcome::Cancelled);
        }
        outcome
    }

    fn try_confirm(&mut self, outcome: &mut Option<Outcome>) {
        let Some(path) = self.chosen_path() else {
            self.error = Some("请输入文件名".to_owned());
            return;
        };
        if matches!(self.mode, Mode::Save) && path.exists() {
            self.confirm_overwrite = Some(path);
            return;
        }
        if matches!(self.mode, Mode::Open) && !path.exists() {
            self.error = Some(format!("文件不存在：{}", path.display()));
            return;
        }
        *outcome = Some(Outcome::Chosen(path));
    }
}

fn entry_row(ui: &mut Ui, name: &str, is_dir: bool, size: u64, selected: bool, pal: &Palette) -> eframe::egui::Response {
    let height = 22.0;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());

    if selected {
        ui.painter().rect_filled(rect, 3.0, pal.selection_bg);
    } else if response.hovered() {
        ui.painter().rect_filled(
            rect,
            3.0,
            if pal.is_dark {
                eframe::egui::Color32::from_white_alpha(12)
            } else {
                eframe::egui::Color32::from_black_alpha(8)
            },
        );
    }

    let clip = ui.painter().clip_rect().intersect(rect);
    let painter = ui.painter().with_clip_rect(clip);
    let color = if is_dir { pal.accent } else { pal.panel_fg };
    let label = if is_dir {
        format!("{name}/")
    } else {
        name.to_owned()
    };
    let font = fonts::ui_font(13.5);
    let galley = painter.layout_no_wrap(label, font.clone(), color);
    painter.galley(
        eframe::egui::Pos2::new(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );

    if !is_dir && size > 0 {
        let text = human_size(size);
        let galley = painter.layout_no_wrap(text, fonts::ui_font(11.5), pal.chrome_dim);
        painter.galley(
            eframe::egui::Pos2::new(
                rect.right() - galley.size().x - 8.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            pal.chrome_dim,
        );
    }

    response
}

/// Top-left position that centres a dialog of `size` in the window.
fn centered(ctx: &Context, size: Vec2) -> eframe::egui::Pos2 {
    let rect = ctx.content_rect();
    eframe::egui::Pos2::new(
        rect.center().x - size.x / 2.0,
        rect.center().y - size.y / 2.0,
    )
}

/// Expand a leading `~` so paths typed into the path field work.
pub fn expand_tilde(input: &str) -> PathBuf {
    let trimmed = input.trim();
    if trimmed == "~" {
        return home_dir();
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return home_dir().join(rest);
    }
    PathBuf::from(trimmed)
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Read a directory, directories first, then files, both case-insensitively sorted.
pub fn read_dir_entries(dir: &Path, show_hidden: bool) -> std::io::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        let metadata = entry.metadata().ok();
        let is_dir = metadata.as_ref().is_some_and(|m| m.is_dir());
        entries.push(Entry {
            name,
            path: entry.path(),
            is_dir,
            size: metadata.as_ref().map(|m| m.len()).unwrap_or(0),
        });
    }
    sort_entries(&mut entries);
    Ok(entries)
}

pub fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_human_readable() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn dirs_sort_before_files() {
        let mk = |name: &str, is_dir: bool| Entry {
            name: name.to_owned(),
            path: PathBuf::from(name),
            is_dir,
            size: 0,
        };
        let mut entries = vec![mk("b.txt", false), mk("zdir", true), mk("A.txt", false), mk("adir", true)];
        sort_entries(&mut entries);
        let order: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(order, ["adir", "zdir", "A.txt", "b.txt"]);
    }

    #[test]
    fn hidden_files_are_hidden_by_default() {
        let dir = std::env::temp_dir().join(format!("edit-gui-fd-{}", std::process::id()));
        std::fs::create_dir_all(dir.join(".config")).unwrap();
        std::fs::write(dir.join(".hidden"), b"x").unwrap();
        std::fs::write(dir.join("shown.txt"), b"x").unwrap();

        let entries = read_dir_entries(&dir, false).unwrap();
        assert!(entries.iter().all(|e| !e.name.starts_with('.')));
        assert!(entries.iter().any(|e| e.name == "shown.txt"));

        let entries = read_dir_entries(&dir, true).unwrap();
        assert!(entries.iter().any(|e| e.name == ".hidden"));
        assert!(entries.iter().any(|e| e.name == ".config" && e.is_dir));
        // Hidden directories sort with the other directories.
        assert!(entries[0].is_dir);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn toggling_hidden_refreshes_the_listing() {
        let dir = std::env::temp_dir().join(format!("edit-gui-fd-toggle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".hidden"), b"x").unwrap();
        std::fs::write(dir.join("shown.txt"), b"x").unwrap();

        let mut dialog = FileDialog::new(Mode::Open, dir.clone(), String::new());
        assert!(!dialog.show_hidden);
        assert!(dialog.entries.iter().all(|e| !e.name.starts_with('.')));

        dialog.toggle_hidden();
        assert!(dialog.show_hidden);
        assert!(dialog.entries.iter().any(|e| e.name == ".hidden"));

        dialog.toggle_hidden();
        assert!(!dialog.show_hidden);
        assert!(dialog.entries.iter().all(|e| !e.name.starts_with('.')));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tilde_is_expanded() {
        assert_eq!(expand_tilde("~"), home_dir());
        assert_eq!(expand_tilde("~/x/y"), home_dir().join("x/y"));
        assert_eq!(expand_tilde(" /tmp/z "), PathBuf::from("/tmp/z"));
        assert_eq!(expand_tilde("rel/path"), PathBuf::from("rel/path"));
    }

    #[test]
    fn chosen_path_uses_dir_and_name() {
        let dialog = FileDialog::new(Mode::Save, home_dir(), "notes.md".to_owned());
        let path = dialog.chosen_path().unwrap();
        assert_eq!(path, home_dir().join("notes.md"));
    }
}
