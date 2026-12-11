//! Application state and the entire user interface.
//!
//! The window is laid out by hand: a tab strip, a menu bar, the editing surface
//! (custom gutter + `egui::TextEdit`) and a status bar. Doing the layout
//! ourselves keeps the proportions of the original terminal editor and lets the
//! gutter line up with the rows egui actually laid out — even with word wrap on.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, Context, CursorIcon, Galley, Id, Key, Layout, Modifiers,
    Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, UiBuilder, Vec2,
    ViewportCommand, WidgetText, Window,
    text::{CCursor, CCursorRange},
};

use crate::about;
use crate::completion;
use crate::file_dialog::{FileDialog, Mode as DialogMode, Outcome as DialogOutcome};
use crate::find::{self, FindOptions};
use crate::fonts;
use crate::settings::{FONT_SIZE_MAX, FONT_SIZE_MIN, Settings};
use crate::syntax;
use crate::tab::{self, Tab};
use crate::theme::{self, Palette, ThemeKind};

const TAB_BAR_HEIGHT: f32 = 36.0;
const MENU_BAR_HEIGHT: f32 = 28.0;
const STATUS_BAR_HEIGHT: f32 = 24.0;
const FIND_BAR_HEIGHT: f32 = 42.0;
const FIND_BAR_HEIGHT_REPLACE: f32 = 74.0;

/// What the UI asked for this frame; applied once all widgets are drawn.
#[derive(Clone, Debug)]
enum Action {
    NewTab,
    OpenDialog,
    OpenPath(PathBuf),
    Save,
    SaveAs,
    Reload,
    CloseTab,
    CloseTabAt(usize),
    Quit,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Complete,
    AcceptCompletion(String),
    AddCursor,
    SelectAllOccurrences,
    ToggleAutocomplete,
    Find { replace: bool },
    FindNext,
    FindPrev,
    ReplaceOne,
    ReplaceAll,
    Goto,
    NextTab,
    PrevTab,
    ActivateTab(usize),
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleWrap,
    ToggleNumbers,
    SetTheme(ThemeKind),
    SetFont(String),
    About,
    Shortcuts,
}

#[derive(Clone, Debug)]
enum Pending {
    CloseTab(usize),
    Quit,
    Reload(usize),
}

enum Dialog {
    None,
    File(Box<FileDialog>),
    Confirm { pending: Pending, message: String },
}

pub struct LaunchOptions {
    pub files: Vec<PathBuf>,
    pub screenshot: Option<PathBuf>,
    pub demo: bool,
    pub open_find: bool,
    pub find_replace: bool,
    pub open_file_dialog: bool,
    pub welcome: bool,
    pub about: bool,
    pub shortcuts: bool,
    pub wrap: bool,
    pub light: bool,
    pub show_completion: bool,
    pub show_multi: bool,
    pub show_hidden: bool,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            screenshot: None,
            demo: false,
            open_find: false,
            find_replace: false,
            open_file_dialog: false,
            welcome: false,
            about: false,
            shortcuts: false,
            wrap: false,
            light: false,
            show_completion: false,
            show_multi: false,
            show_hidden: false,
        }
    }
}

pub struct EditApp {
    settings: Settings,
    /// Monospace families the View → 字体 submenu can offer.
    mono_fonts: Vec<String>,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    next_untitled: u32,

    status: Option<(String, f64)>,
    dialog: Dialog,
    about_open: bool,
    shortcuts_open: bool,

    find_open: bool,
    find_replace: bool,
    find_query: String,
    find_replacement: String,
    find_case: bool,
    find_word: bool,
    find_matches: Vec<std::ops::Range<usize>>,
    find_active: Option<usize>,
    find_focus: bool,
    find_dirty: bool,

    goto_open: bool,
    goto_input: String,
    /// Tab that a pending Save-As dialog belongs to.
    save_target: Option<u64>,
    completion: CompletionState,
    last_typed: Option<String>,
    pending_completion: bool,

    focus_editor: bool,
    scroll_to_char: Option<usize>,

    started: Instant,
    frames: u64,
    screenshot: Option<PathBuf>,
    screenshot_requested: bool,
    screenshot_saved: Arc<AtomicBool>,
    last_title: String,
    quitting: bool,
}

impl EditApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: LaunchOptions) -> Self {
        let mut settings = Settings::load();
        if opts.light {
            settings.theme = ThemeKind::Light;
        }
        if opts.wrap {
            settings.word_wrap = true;
        }
        let preferred = (!settings.font_family.is_empty()).then(|| settings.font_family.clone());
        fonts::install(&cc.egui_ctx, preferred.as_deref());
        theme::apply_style(&cc.egui_ctx, theme::palette(settings.theme));
        fonts::apply_text_styles(&cc.egui_ctx, settings.font_size);
        let mono_fonts = fonts::mono_choices()
            .into_iter()
            .map(|choice| choice.name)
            .collect::<Vec<_>>();

        let mut app = Self {
            settings,
            mono_fonts,
            tabs: Vec::new(),
            active: 0,
            next_id: 1,
            next_untitled: 1,
            status: None,
            dialog: Dialog::None,
            about_open: false,
            shortcuts_open: false,
            find_open: false,
            find_replace: false,
            find_query: String::new(),
            find_replacement: String::new(),
            find_case: false,
            find_word: false,
            find_matches: Vec::new(),
            find_active: None,
            find_focus: false,
            find_dirty: false,
            goto_open: false,
            goto_input: String::new(),
            save_target: None,
            completion: CompletionState::default(),
            last_typed: None,
            pending_completion: false,
            focus_editor: true,
            scroll_to_char: None,
            started: Instant::now(),
            frames: 0,
            screenshot: opts.screenshot,
            screenshot_requested: false,
            screenshot_saved: Arc::new(AtomicBool::new(false)),
            last_title: String::new(),
            quitting: false,
        };

        for path in &opts.files {
            app.open_path(path.clone(), false);
        }
        if opts.demo {
            app.load_demo();
        }
        if opts.open_find {
            app.find_open = true;
            app.find_focus = true;
            app.find_replace = opts.find_replace;
            app.find_query = "fn".to_owned();
            app.refresh_find_matches();
            if let Some(index) = app.find_active {
                let ctx = cc.egui_ctx.clone();
                app.jump_to_match(index, &ctx);
            }
        }
        if opts.show_completion || opts.show_multi {
            app.prepare_demo_state(&cc.egui_ctx, opts.show_completion, opts.show_multi);
        }
        app.about_open = opts.about;
        app.shortcuts_open = opts.shortcuts;
        if app.screenshot.is_some() {
            // A blinking caret would make screenshots non-deterministic.
            cc.egui_ctx
                .all_styles_mut(|style| style.visuals.text_cursor.blink = false);
        }
        if opts.open_file_dialog {
            let dir = app.settings.last_dir.clone();
            app.dialog = Dialog::File(Box::new(
                FileDialog::new(DialogMode::Open, dir, String::new())
                    .with_show_hidden(app.settings.show_hidden || opts.show_hidden),
            ));
        }
        app
    }

    // ------------------------------------------------------------ documents

    fn new_tab(&mut self) {
        let id = self.next_id;
        self.next_id += 1;
        let no = self.next_untitled;
        self.next_untitled += 1;
        self.tabs.push(Tab::untitled(id, no));
        self.active = self.tabs.len() - 1;
        self.focus_editor = true;
        self.clear_find_results();
    }

    fn open_path(&mut self, path: PathBuf, report: bool) {
        let path = normalize_path(&path);
        if let Some(index) = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref() == Some(path.as_path()))
        {
            self.active = index;
            self.focus_editor = true;
            return;
        }
        let id = self.next_id;
        if !path.exists() {
            // Like most editors: `edit-gui notes.md` opens an empty buffer that
            // is saved to that path on the first Ctrl+S.
            let mut tab = Tab::untitled(id, 0);
            tab.label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned());
            tab.path = Some(path.clone());
            tab.language = crate::syntax::Language::from_path(&path);
            self.next_id += 1;
            self.tabs.push(tab);
            self.active = self.tabs.len() - 1;
            self.focus_editor = true;
            self.settings.add_recent(&path);
            self.settings.save();
            if report {
                self.info(format!("新建 {}", path.display()));
            }
            return;
        }
        match Tab::open(id, &path) {
            Ok(tab) => {
                self.next_id += 1;
                self.tabs.push(tab);
                self.active = self.tabs.len() - 1;
                self.focus_editor = true;
                self.settings.add_recent(&path);
                self.settings.save();
                self.clear_find_results();
                if report {
                    self.info(format!("已打开 {}", path.display()));
                }
            }
            Err(err) => self.error(format!("无法打开 {}：{err}", path.display())),
        }
    }

    fn load_demo(&mut self) {
        let id = self.next_id;
        self.next_id += 1;
        let mut tab = Tab::from_bytes(id, Some(PathBuf::from("demo.rs")), DEMO_TEXT.as_bytes())
            .unwrap_or_else(|_| Tab::untitled(id, 1));
        tab.path = None;
        tab.label = Some("demo.rs".to_owned());
        tab.untitled_no = 0;
        tab.saved_text = tab.text.clone();
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    fn active_tab_mut(&mut self) -> Option<&mut Tab> {
        self.tabs.get_mut(self.active)
    }

    fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        self.tabs.remove(index);
        if self.tabs.is_empty() {
            self.active = 0;
        } else if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if index < self.active {
            self.active -= 1;
        }
        self.clear_find_results();
        self.focus_editor = true;
    }

    fn request_close_tab(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else {
            return;
        };
        if tab.dirty() {
            self.dialog = Dialog::Confirm {
                pending: Pending::CloseTab(index),
                message: format!("{} 有未保存的修改，要保存吗？", tab.title()),
            };
        } else {
            self.close_tab(index);
        }
    }

    fn save_active(&mut self, ask_path: bool) {
        let Some(tab) = self.active_tab() else {
            return;
        };
        if ask_path || tab.path.is_none() {
            let dir = tab
                .path
                .as_ref()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .unwrap_or_else(|| self.settings.last_dir.clone());
            let name = tab
                .path
                .as_ref()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| format!("{}.txt", tab.title()));
            self.save_target = Some(tab.id);
            self.dialog = Dialog::File(Box::new(
                FileDialog::new(DialogMode::Save, dir, name)
                    .with_show_hidden(self.settings.show_hidden),
            ));
            return;
        }
        self.write_active();
    }

    fn write_active(&mut self) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let path = tab.path.clone();
        let result = tab.save(None);
        match result {
            Ok(()) => {
                if let Some(path) = path {
                    self.settings.add_recent(&path);
                    self.settings.save();
                }
                self.info(format!(
                    "已保存 {}",
                    self.active_tab()
                        .map(|t| t.display_path())
                        .unwrap_or_default()
                ));
            }
            Err(err) => self.error(format!("保存失败：{err}")),
        }
    }

    fn save_as(&mut self, path: PathBuf) {
        let target = self.save_target.take();
        let index = target
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(self.active);
        let Some(tab) = self.tabs.get_mut(index) else {
            return;
        };
        match tab.save(Some(&path)) {
            Ok(()) => {
                self.settings.add_recent(&path);
                self.settings.last_dir = path
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| self.settings.last_dir.clone());
                self.settings.save();
                self.info(format!("已保存 {}", path.display()));
            }
            Err(err) => self.error(format!("保存失败：{err}")),
        }
    }

    fn save_then_close(&mut self, index: usize, ctx: &Context) {
        if index >= self.tabs.len() {
            return;
        }
        self.active = index;
        if self.tabs[index].path.is_some() {
            self.write_active();
            if !self.tabs[index].dirty() {
                self.close_tab(index);
            }
        } else {
            self.save_active(true);
        }
        let _ = ctx;
    }

    // -------------------------------------------------------------- status

    fn info(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), self.started.elapsed().as_secs_f64()));
    }

    fn error(&mut self, text: impl Into<String>) {
        self.info(text);
    }

    fn current_status(&self) -> Option<&str> {
        let (text, at) = self.status.as_ref()?;
        let now = self.started.elapsed().as_secs_f64();
        if now - at > 4.0 { None } else { Some(text) }
    }

    // ---------------------------------------------------------------- find

    fn find_options(&self) -> FindOptions {
        FindOptions {
            case_sensitive: self.find_case,
            whole_word: self.find_word,
        }
    }

    fn clear_find_results(&mut self) {
        self.find_matches.clear();
        self.find_active = None;
    }

    fn refresh_find_matches(&mut self) {
        self.find_matches.clear();
        self.find_active = None;
        if self.find_query.is_empty() {
            return;
        }
        let opts = self.find_options();
        let Some(tab) = self.active_tab() else {
            return;
        };
        let matches = find::find_all(&tab.text, &self.find_query, opts);
        if matches.is_empty() {
            self.find_matches = matches;
            return;
        }
        let cursor_byte = tab::byte_of_char(&tab.text, tab.cursor);
        self.find_active = find::step(&matches, cursor_byte, true);
        self.find_matches = matches;
    }

    fn jump_to_match(&mut self, index: usize, ctx: &Context) {
        let Some(range) = self.find_matches.get(index).cloned() else {
            return;
        };
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let start_char = tab::char_of_byte(&tab.text, range.start);
        let end_char = tab::char_of_byte(&tab.text, range.end);
        tab.cursor = end_char;
        tab.selection = Some((start_char, end_char));
        let id = editor_id(tab.id);
        let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(start_char),
            CCursor::new(end_char),
        )));
        TextEdit::store_state(ctx, id, state);
        self.scroll_to_char = Some(start_char);
        self.find_active = Some(index);
        self.focus_editor = true;
    }

    fn step_match(&mut self, forward: bool, ctx: &Context) {
        if self.find_matches.is_empty() {
            self.refresh_find_matches();
        }
        if self.find_matches.is_empty() {
            self.info("没有找到匹配项");
            return;
        }
        let len = self.find_matches.len();
        let next = match self.find_active {
            None => 0,
            Some(index) => {
                if forward {
                    (index + 1) % len
                } else {
                    (index + len - 1) % len
                }
            }
        };
        self.jump_to_match(next, ctx);
    }

    fn replace_one(&mut self, ctx: &Context) {
        let Some(index) = self.find_active else {
            return;
        };
        let Some(range) = self.find_matches.get(index).cloned() else {
            return;
        };
        let replacement = self.find_replacement.clone();
        let now = self.started.elapsed().as_secs_f64();
        let cursor = {
            let Some(tab) = self.active_tab_mut() else {
                return;
            };
            let mut new_text = String::with_capacity(tab.text.len() + replacement.len());
            new_text.push_str(&tab.text[..range.start]);
            new_text.push_str(&replacement);
            new_text.push_str(&tab.text[range.end..]);
            let cursor = tab::char_of_byte(&new_text, range.start + replacement.len());
            tab.record_undo(tab.text.clone(), tab.cursor, now);
            tab.set_text(new_text);
            tab.cursor = cursor;
            cursor
        };
        self.refresh_find_matches();
        if !self.find_matches.is_empty() {
            let byte = self
                .active_tab()
                .map(|tab| tab::byte_of_char(&tab.text, cursor))
                .unwrap_or(0);
            let next = find::step(&self.find_matches, byte, true).unwrap_or(0);
            self.jump_to_match(next, ctx);
        }
    }

    fn replace_all(&mut self) {
        if self.find_query.is_empty() {
            return;
        }
        let query = self.find_query.clone();
        let replacement = self.find_replacement.clone();
        let opts = self.find_options();
        let now = self.started.elapsed().as_secs_f64();
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let (new_text, count) = find::replace_all(&tab.text, &query, &replacement, opts);
        if count == 0 {
            self.info("没有找到匹配项");
            return;
        }
        tab.record_undo(tab.text.clone(), tab.cursor, now);
        tab.set_text(new_text);
        self.clear_find_results();
        self.info(format!("已替换 {count} 处"));
    }

    // -------------------------------------------------------------- editing

    fn insert_text(&mut self, ctx: &Context, insert: &str) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = editor_id(tab.id);
        let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
        let (start, end) = selection_chars(&state).unwrap_or((tab.cursor, tab.cursor));
        let char_total = tab.char_count();
        let start = start.min(char_total);
        let end = end.min(char_total).max(start);
        let start_byte = tab::byte_of_char(&tab.text, start);
        let end_byte = tab::byte_of_char(&tab.text, end);
        let mut new_text = String::with_capacity(tab.text.len() + insert.len());
        new_text.push_str(&tab.text[..start_byte]);
        new_text.push_str(insert);
        new_text.push_str(&tab.text[end_byte..]);
        tab.record_undo(tab.text.clone(), start, now);
        tab.set_text(new_text);
        let cursor = start + insert.chars().count();
        tab.cursor = cursor;
        tab.selection = None;
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
        TextEdit::store_state(ctx, id, state);
        ctx.memory_mut(|m| m.request_focus(id));
        self.find_dirty = true;
    }

    /// Remove up to `width` leading spaces from the cursor's line (Shift+Tab).
    fn outdent(&mut self, ctx: &Context, width: usize) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let cursor = tab.cursor;
        let starts = tab.line_starts().clone();
        let line = match starts.binary_search(&cursor) {
            Ok(index) => index,
            Err(next) => next.saturating_sub(1),
        };
        let line_start = starts.get(line).copied().unwrap_or(0);
        let line_start_byte = tab::byte_of_char(&tab.text, line_start);
        let indent: usize = tab.text[line_start_byte..]
            .chars()
            .take(width)
            .take_while(|ch| *ch == ' ')
            .count();
        if indent == 0 {
            return;
        }
        let remove_from = line_start_byte;
        let remove_to = tab::byte_of_char(&tab.text, line_start + indent);
        let mut new_text = String::with_capacity(tab.text.len());
        new_text.push_str(&tab.text[..remove_from]);
        new_text.push_str(&tab.text[remove_to..]);
        tab.record_undo(tab.text.clone(), cursor, now);
        tab.set_text(new_text);
        let new_cursor = cursor.saturating_sub(indent.min(cursor.saturating_sub(line_start)));
        tab.cursor = new_cursor;
        let id = editor_id(tab.id);
        apply_cursor(ctx, id, new_cursor);
    }

    fn copy_selection(&mut self, ctx: &Context, cut: bool) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = editor_id(tab.id);
        let state = TextEdit::load_state(ctx, id).unwrap_or_default();
        let Some((start, end)) = selection_chars(&state) else {
            return;
        };
        if start == end {
            return;
        }
        let start = start.min(tab.char_count());
        let end = end.min(tab.char_count());
        let start_byte = tab::byte_of_char(&tab.text, start);
        let end_byte = tab::byte_of_char(&tab.text, end);
        let selection = tab.text[start_byte..end_byte].to_owned();
        ctx.copy_text(selection);
        if cut {
            let mut new_text = String::with_capacity(tab.text.len());
            new_text.push_str(&tab.text[..start_byte]);
            new_text.push_str(&tab.text[end_byte..]);
            tab.record_undo(tab.text.clone(), start, now);
            tab.set_text(new_text);
            tab.cursor = start;
            tab.selection = None;
            let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(CCursorRange::one(CCursor::new(start))));
            TextEdit::store_state(ctx, id, state);
            self.find_dirty = true;
        }
    }

    fn paste(&mut self, ctx: &Context) {
        match crate::clipboard::read_text() {
            Some(text) if !text.is_empty() => self.insert_text(ctx, &text),
            Some(_) => self.info("剪贴板是空的"),
            None => self.info("无法读取剪贴板，请按 Ctrl+V"),
        }
    }

    fn select_all(&mut self, ctx: &Context) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = editor_id(tab.id);
        let end = tab.char_count();
        tab.selection = Some((0, end));
        tab.cursor = end;
        let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(end))));
        TextEdit::store_state(ctx, id, state);
        ctx.memory_mut(|m| m.request_focus(id));
    }

    fn undo(&mut self, ctx: &Context) {
        if let Some(tab) = self.active_tab_mut()
            && tab.undo()
        {
            let cursor = tab.cursor;
            let id = editor_id(tab.id);
            apply_cursor(ctx, id, cursor);
            self.find_dirty = true;
        }
    }

    fn redo(&mut self, ctx: &Context) {
        if let Some(tab) = self.active_tab_mut()
            && tab.redo()
        {
            let cursor = tab.cursor;
            let id = editor_id(tab.id);
            apply_cursor(ctx, id, cursor);
            self.find_dirty = true;
        }
    }

    fn set_font_size(&mut self, ctx: &Context, size: f32) {
        self.settings.font_size = size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
        fonts::apply_text_styles(ctx, self.settings.font_size);
        self.settings.save();
    }

    fn reload_active(&mut self) {
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        match tab.reload() {
            Ok(()) => {
                self.find_dirty = true;
                self.info("已重新加载");
            }
            Err(err) => self.error(format!("重新加载失败：{err}")),
        }
    }

    fn request_quit(&mut self, ctx: &Context) {
        if self.tabs.iter().any(|t| t.dirty()) {
            self.dialog = Dialog::Confirm {
                pending: Pending::Quit,
                message: "还有未保存的修改，要保存吗？".to_owned(),
            };
        } else {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }


    // ------------------------------------------------- completion & cursors

    /// Seed a demo buffer with multiple selections / a completion prefix, so
    /// screenshots can show those states without interactive input.
    fn prepare_demo_state(&mut self, ctx: &Context, completion: bool, multi: bool) {
        let Some(tab) = self.tabs.get_mut(0) else {
            return;
        };
        let id = editor_id(tab.id);
        let needle = "counts";
        let occurrences = find::find_all(
            &tab.text,
            needle,
            FindOptions {
                case_sensitive: true,
                whole_word: true,
            },
        );
        if multi && occurrences.len() > 1 {
            tab.multi = occurrences.clone();
            if let Some(first) = occurrences.first() {
                tab.cursor = tab::char_of_byte(&tab.text, first.end);
                let start = tab::char_of_byte(&tab.text, first.start);
                let end = tab::char_of_byte(&tab.text, first.end);
                tab.selection = Some((start, end));
                select_range(ctx, id, &tab.text, first.start, first.end);
            }
        }
        if completion
            && let Some(offset) = tab.text.find("let mut counts")
        {
            let base = offset + "let mut co".len();
            tab.cursor = tab.text[..base].chars().count();
            tab.selection = None;
            apply_cursor(ctx, id, tab.cursor);
            self.pending_completion = true;
        }
    }

    fn trigger_completion(&mut self) {
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let (start, prefix) = completion::word_prefix_at(&tab.text, tab.cursor);
        self.open_completion(start, prefix);
    }

    fn open_completion(&mut self, prefix_start: usize, prefix: String) {
        if self.started.elapsed().as_secs_f64() < self.completion.suppress_until {
            return;
        }
        let Some(tab) = self.tabs.get(self.active) else {
            return;
        };
        let words = completion::collect_words(&tab.text);
        let items = completion::candidates(&words, &prefix, 40);
        if items.is_empty() {
            self.completion.close();
            return;
        }
        let selected = self.completion.selected.min(items.len() - 1);
        self.completion.open = true;
        self.completion.prefix = prefix;
        self.completion.prefix_start = prefix_start;
        self.completion.items = items;
        self.completion.selected = selected;
    }

    fn accept_completion(&mut self, ctx: &Context, item: String) {
        let start = self.completion.prefix_start;
        let end = self
            .tabs
            .get(self.active)
            .map(|tab| tab.cursor)
            .unwrap_or(start);
        if end < start {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = editor_id(tab.id);
        let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(start), CCursor::new(end))));
        TextEdit::store_state(ctx, id, state);
        self.insert_text(ctx, &item);
        self.completion.close();
        self.completion.suppress_until = self.started.elapsed().as_secs_f64() + 0.4;
    }

    fn add_cursor(&mut self, ctx: &Context) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = editor_id(tab.id);
        if tab.multi.is_empty() {
            let state = TextEdit::load_state(ctx, id).unwrap_or_default();
            let from_selection = selection_chars(&state)
                .filter(|(start, end)| start != end)
                .map(|(start, end)| {
                    tab::byte_of_char(&tab.text, start)..tab::byte_of_char(&tab.text, end)
                });
            let range =
                from_selection.or_else(|| completion::word_range_at(&tab.text, tab.cursor));
            let Some(range) = range else {
                return;
            };
            tab.multi = vec![range.clone()];
            select_range(ctx, id, &tab.text, range.start, range.end);
            return;
        }
        let needle = tab.text[tab.multi[0].clone()].to_owned();
        let from = tab.multi.last().map(|range| range.end).unwrap_or(0);
        if let Some(range) = completion::next_occurrence(&tab.text, &needle, from)
            && !tab.multi.iter().any(|existing| existing.start == range.start)
        {
            tab.multi.push(range.clone());
            tab.multi.sort_by_key(|range| range.start);
            select_range(ctx, id, &tab.text, range.start, range.end);
        }
    }

    fn select_all_occurrences(&mut self, ctx: &Context) {
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = editor_id(tab.id);
        let state = TextEdit::load_state(ctx, id).unwrap_or_default();
        let from_selection = selection_chars(&state)
            .filter(|(start, end)| start != end)
            .map(|(start, end)| {
                tab::byte_of_char(&tab.text, start)..tab::byte_of_char(&tab.text, end)
            });
        let Some(range) =
            from_selection.or_else(|| completion::word_range_at(&tab.text, tab.cursor))
        else {
            return;
        };
        let needle = tab.text[range].to_owned();
        if needle.is_empty() {
            return;
        }
        let all = find::find_all(
            &tab.text,
            &needle,
            FindOptions {
                case_sensitive: true,
                whole_word: false,
            },
        );
        if all.is_empty() {
            return;
        }
        tab.multi = all.clone();
        if let Some(last) = all.last() {
            select_range(ctx, id, &tab.text, last.start, last.end);
        }
    }

    /// Apply one keystroke to every selection.
    fn multi_edit_step(&mut self, ctx: &Context) {
        let mut insert = String::new();
        let mut backspaces = 0usize;
        let mut deletes = 0usize;
        let mut escape = false;
        let mut other_key = false;

        ctx.input(|input| {
            for event in &input.events {
                match event {
                    egui::Event::Text(text) => insert.push_str(text),
                    egui::Event::Paste(text) => insert.push_str(text),
                    egui::Event::Key {
                        key, pressed: true, ..
                    } => match key {
                        Key::Backspace => backspaces += 1,
                        Key::Delete => deletes += 1,
                        Key::Enter => insert.push('\n'),
                        Key::Escape => escape = true,
                        _ => other_key = true,
                    },
                    _ => {}
                }
            }
        });

        if escape {
            ctx.input_mut(|input| {
                input
                    .events
                    .retain(|event| !matches!(event, egui::Event::Key { key: Key::Escape, pressed: true, .. }));
            });
            if let Some(tab) = self.tabs.get_mut(self.active) {
                tab.multi.clear();
            }
            return;
        }

        if !insert.is_empty() || backspaces > 0 || deletes > 0 {
            ctx.input_mut(|input| {
                input.events.retain(|event| {
                    !matches!(
                        event,
                        egui::Event::Text(_)
                            | egui::Event::Paste(_)
                            | egui::Event::Key {
                                key: Key::Backspace | Key::Delete | Key::Enter,
                                pressed: true,
                                ..
                            }
                    )
                });
            });
            for _ in 0..backspaces {
                self.apply_multi_edit(ctx, MultiEdit::Backspace);
            }
            for _ in 0..deletes {
                self.apply_multi_edit(ctx, MultiEdit::Delete);
            }
            if !insert.is_empty() {
                self.apply_multi_edit(ctx, MultiEdit::Insert(insert));
            }
            return;
        }

        if other_key {
            if let Some(tab) = self.tabs.get_mut(self.active) {
                tab.multi.clear();
            }
        }
    }

    fn apply_multi_edit(&mut self, ctx: &Context, edit: MultiEdit) {
        let now = self.started.elapsed().as_secs_f64();
        let Some(tab) = self.tabs.get_mut(self.active) else {
            return;
        };
        let id = editor_id(tab.id);
        let original = tab.text.clone();
        let mut ranges = tab.multi.clone();
        if ranges.is_empty() {
            return;
        }
        ranges.sort_by_key(|range| range.start);

        let insertion = match &edit {
            MultiEdit::Insert(text) => text.clone(),
            MultiEdit::Backspace | MultiEdit::Delete => String::new(),
        };

        let spans = multi_edit_spans(&original, &ranges, &edit);

        let mut new_text = original.clone();
        let mut new_ranges = Vec::with_capacity(spans.len());
        for span in spans.iter().rev() {
            new_text.replace_range(span.clone(), &insertion);
            new_ranges.push(span.start..span.start + insertion.len());
        }
        new_ranges.reverse();

        tab.record_undo(original, tab.cursor, now);
        tab.set_text(new_text.clone());
        tab.multi = new_ranges.clone();
        let last = new_ranges.last().cloned().unwrap_or(0..0);
        let start_char = tab::char_of_byte(&new_text, last.start);
        let end_char = tab::char_of_byte(&new_text, last.end);
        tab.cursor = end_char;
        tab.selection = Some((start_char, end_char));
        select_range(ctx, id, &new_text, last.start, last.end);
    }

    fn draw_completion(&mut self, ctx: &Context, pal: &Palette) {
        if !self.completion.open || self.completion.items.is_empty() {
            return;
        }
        let Some(caret) = self.completion.caret else {
            return;
        };
        let screen = ctx.content_rect();
        let width = 280.0_f32.min(screen.width() - 16.0);
        let row_height = 21.0;
        let visible = self.completion.items.len().min(9);
        let height = visible as f32 * row_height + 8.0;
        let pos = Pos2::new(
            (caret.left() + 2.0)
                .min(screen.right() - width - 4.0)
                .max(screen.left() + 4.0),
            (caret.bottom() + 4.0)
                .min(screen.bottom() - height - 4.0)
                .max(screen.top() + 4.0),
        );

        let mut accept: Option<String> = None;
        egui::Area::new(Id::unique("completion-popup"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(pal.panel_bg)
                    .stroke(Stroke::new(1.0, pal.border))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(4))
                    .show(ui, |ui| {
                        ui.set_width(width - 8.0);
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        for (index, item) in self.completion.items.iter().take(9).enumerate() {
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), row_height),
                                Sense::click(),
                            );
                            if index == self.completion.selected {
                                ui.painter().rect_filled(rect, 3.0, pal.selection_bg);
                            } else if response.hovered() {
                                ui.painter().rect_filled(rect, 3.0, pal.button_bg);
                            }
                            ui.painter().text(
                                Pos2::new(rect.left() + 8.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                item,
                                fonts::mono_font((self.settings.font_size - 1.0).max(9.0)),
                                pal.text,
                            );
                            if response.clicked() {
                                accept = Some(item.clone());
                            }
                        }
                    });
            });
        if let Some(item) = accept {
            self.accept_completion(ctx, item);
        }
    }

    fn dialogs_open(&self) -> bool {
        matches!(self.dialog, Dialog::File(_) | Dialog::Confirm { .. })
            || self.goto_open
            || self.about_open
            || self.shortcuts_open
    }

    // ------------------------------------------------------------- actions

    fn apply(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::NewTab => self.new_tab(),
            Action::OpenDialog => {
                let dir = self.settings.last_dir.clone();
                self.dialog = Dialog::File(Box::new(
                    FileDialog::new(DialogMode::Open, dir, String::new())
                        .with_show_hidden(self.settings.show_hidden),
                ));
            }
            Action::OpenPath(path) => self.open_path(path, true),
            Action::Save => self.save_active(false),
            Action::SaveAs => self.save_active(true),
            Action::Reload => {
                let Some(tab) = self.active_tab() else {
                    return;
                };
                let dirty = tab.dirty();
                let title = tab.title();
                if dirty {
                    self.dialog = Dialog::Confirm {
                        pending: Pending::Reload(self.active),
                        message: format!("丢弃 {title} 的修改并重新加载？"),
                    };
                } else {
                    self.reload_active();
                }
            }
            Action::CloseTab => self.request_close_tab(self.active),
            Action::CloseTabAt(index) => self.request_close_tab(index),
            Action::Quit => self.request_quit(ctx),
            Action::Undo => self.undo(ctx),
            Action::Redo => self.redo(ctx),
            Action::Cut => self.copy_selection(ctx, true),
            Action::Copy => self.copy_selection(ctx, false),
            Action::Paste => self.paste(ctx),
            Action::SelectAll => self.select_all(ctx),
            Action::Complete => self.trigger_completion(),
            Action::AcceptCompletion(item) => self.accept_completion(ctx, item),
            Action::AddCursor => self.add_cursor(ctx),
            Action::SelectAllOccurrences => self.select_all_occurrences(ctx),
            Action::ToggleAutocomplete => {
                self.settings.autocomplete = !self.settings.autocomplete;
                self.settings.save();
            }
            Action::Find { replace } => {
                self.find_open = true;
                self.find_replace = replace;
                self.find_focus = true;
                self.refresh_find_matches();
            }
            Action::FindNext => self.step_match(true, ctx),
            Action::FindPrev => self.step_match(false, ctx),
            Action::ReplaceOne => self.replace_one(ctx),
            Action::ReplaceAll => self.replace_all(),
            Action::Goto => {
                self.goto_open = true;
                self.goto_input.clear();
            }
            Action::NextTab => {
                if self.tabs.len() > 1 {
                    self.active = (self.active + 1) % self.tabs.len();
                    self.focus_editor = true;
                }
            }
            Action::PrevTab => {
                if self.tabs.len() > 1 {
                    self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
                    self.focus_editor = true;
                }
            }
            Action::ActivateTab(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                    self.focus_editor = true;
                }
            }
            Action::ZoomIn => {
                let size = self.settings.font_size + 1.0;
                self.set_font_size(ctx, size);
            }
            Action::ZoomOut => {
                let size = self.settings.font_size - 1.0;
                self.set_font_size(ctx, size);
            }
            Action::ZoomReset => self.set_font_size(ctx, 15.0),
            Action::ToggleWrap => {
                self.settings.word_wrap = !self.settings.word_wrap;
                self.settings.save();
            }
            Action::ToggleNumbers => {
                self.settings.line_numbers = !self.settings.line_numbers;
                self.settings.save();
            }
            Action::SetFont(name) => {
                self.settings.font_family = name.clone();
                self.settings.save();
                let preferred = (!name.is_empty()).then_some(name.as_str());
                fonts::install(ctx, preferred);
                fonts::apply_text_styles(ctx, self.settings.font_size);
            }
            Action::SetTheme(kind) => {
                self.settings.theme = kind;
                theme::apply_style(ctx, theme::palette(kind));
                fonts::apply_text_styles(ctx, self.settings.font_size);
                self.settings.save();
            }
            Action::About => self.about_open = true,
            Action::Shortcuts => self.shortcuts_open = true,
        }
    }

    // ----------------------------------------------------------- shortcuts

    fn handle_shortcuts(&mut self, ctx: &Context) -> Vec<Action> {
        let mut actions = Vec::new();
        // With several selections, typing edits all of them at once.
        if self.tabs.get(self.active).is_some_and(|tab| tab.multi.len() >= 2) {
            self.multi_edit_step(ctx);
        }
        // Text-editing shortcuts belong to whichever field has the keyboard
        // focus (the editor, the find box, a path field, …).
        let editor_focused = self
            .active_tab()
            .map(|tab| ctx.memory(|m| m.has_focus(editor_id(tab.id))))
            .unwrap_or(false);
        ctx.input_mut(|input| {
            let mut hit = |modifiers: Modifiers, key: Key| input.consume_key(modifiers, key);

            if self.completion.open {
                let count = self.completion.items.len().max(1);
                if hit(Modifiers::NONE, Key::ArrowDown) {
                    self.completion.selected = (self.completion.selected + 1) % count;
                }
                if hit(Modifiers::NONE, Key::ArrowUp) {
                    self.completion.selected = (self.completion.selected + count - 1) % count;
                }
                if hit(Modifiers::NONE, Key::Escape) {
                    self.completion.close();
                }
                if hit(Modifiers::NONE, Key::Enter) || hit(Modifiers::NONE, Key::Tab) {
                    if let Some(item) = self.completion.items.get(self.completion.selected).cloned() {
                        actions.push(Action::AcceptCompletion(item));
                    }
                }
            }

            if hit(Modifiers::CTRL, Key::Q) {
                actions.push(Action::Quit);
            }
            if hit(Modifiers::CTRL | Modifiers::SHIFT, Key::S) {
                actions.push(Action::SaveAs);
            } else if hit(Modifiers::CTRL, Key::S) {
                actions.push(Action::Save);
            }
            if hit(Modifiers::CTRL, Key::O) {
                actions.push(Action::OpenDialog);
            }
            if hit(Modifiers::CTRL, Key::N) {
                actions.push(Action::NewTab);
            }
            if hit(Modifiers::CTRL, Key::W) {
                actions.push(Action::CloseTab);
            }
            if hit(Modifiers::CTRL, Key::F) {
                actions.push(Action::Find { replace: false });
            }
            if hit(Modifiers::CTRL, Key::H) {
                actions.push(Action::Find { replace: true });
            }
            if hit(Modifiers::CTRL, Key::G) {
                actions.push(Action::Goto);
            }
            if editor_focused {
                if hit(Modifiers::CTRL | Modifiers::SHIFT, Key::Z) {
                    actions.push(Action::Redo);
                } else if hit(Modifiers::CTRL, Key::Z) {
                    actions.push(Action::Undo);
                }
            }
            if hit(Modifiers::CTRL, Key::Space) {
                actions.push(Action::Complete);
            }
            if editor_focused && hit(Modifiers::CTRL, Key::D) {
                actions.push(Action::AddCursor);
            }
            if editor_focused && hit(Modifiers::CTRL | Modifiers::SHIFT, Key::L) {
                actions.push(Action::SelectAllOccurrences);
            }
            if editor_focused && hit(Modifiers::CTRL, Key::Y) {
                actions.push(Action::Redo);
            }
            if hit(Modifiers::CTRL, Key::Tab) {
                actions.push(Action::NextTab);
            }
            if hit(Modifiers::CTRL | Modifiers::SHIFT, Key::Tab) {
                actions.push(Action::PrevTab);
            }
            if hit(Modifiers::NONE, Key::F3) {
                actions.push(Action::FindNext);
            }
            if hit(Modifiers::SHIFT, Key::F3) {
                actions.push(Action::FindPrev);
            }
            if hit(Modifiers::CTRL, Key::Plus) || hit(Modifiers::CTRL, Key::Equals) {
                actions.push(Action::ZoomIn);
            }
            if hit(Modifiers::CTRL, Key::Minus) {
                actions.push(Action::ZoomOut);
            }
            if hit(Modifiers::CTRL, Key::Num0) {
                actions.push(Action::ZoomReset);
            }
            if hit(Modifiers::NONE, Key::Escape) {
                if self.find_open {
                    self.find_open = false;
                }
                if let Some(tab) = self.tabs.get_mut(self.active) {
                    tab.multi.clear();
                }
                self.completion.close();
            }
        });
        actions
    }

    // ------------------------------------------------------------ drawing

    fn draw_tab_bar(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette, actions: &mut Vec<Action>) {
        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, 0.0, pal.chrome_bg);
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 1.0), rect.max),
            0.0,
            pal.tab_border,
        );

        let tab_count = self.tabs.len();
        let active = self.active;
        let available = rect.width() - 16.0 - 44.0 - (tab_count.saturating_sub(1) as f32) * 2.0;
        let per_tab = if tab_count == 0 {
            170.0
        } else {
            (available / tab_count as f32).clamp(76.0, 230.0)
        };
        let tab_height = rect.height() - 6.0;
        let font = fonts::ui_font(13.2);

        let mut x = rect.left() + 8.0;
        for index in 0..tab_count {
            let tab_rect =
                Rect::from_min_size(Pos2::new(x, rect.top() + 6.0), Vec2::new(per_tab, tab_height));
            let is_active = index == active;
            let title = self.tabs[index].title();
            let dirty = self.tabs[index].dirty();
            let tab_key = self.tabs[index].id;

            let response = ui.interact(tab_rect, Id::unique(("tab", tab_key)), Sense::click());
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if response.clicked() {
                actions.push(Action::ActivateTab(index));
            }
            if response.middle_clicked() {
                actions.push(Action::CloseTabAt(index));
            }

            let fill = if is_active {
                pal.tab_active_bg
            } else if response.hovered() {
                pal.tab_border
            } else {
                pal.tab_inactive_bg
            };
            painter.rect_filled(
                tab_rect,
                egui::CornerRadius {
                    nw: 7,
                    ne: 7,
                    sw: 0,
                    se: 0,
                },
                fill,
            );
            if is_active {
                painter.rect_filled(
                    Rect::from_min_max(
                        tab_rect.min,
                        Pos2::new(tab_rect.right(), tab_rect.top() + 2.0),
                    ),
                    egui::CornerRadius {
                        nw: 2,
                        ne: 2,
                        sw: 0,
                        se: 0,
                    },
                    pal.accent,
                );
            }

            let fg = if is_active {
                pal.tab_active_fg
            } else {
                pal.tab_inactive_fg
            };
            let close_rect = Rect::from_center_size(
                Pos2::new(tab_rect.right() - 16.0, tab_rect.center().y),
                Vec2::new(22.0, 22.0),
            );
            let label_left = tab_rect.left() + if dirty { 18.0 } else { 12.0 };
            let label_right = close_rect.left() - 2.0;

            if dirty {
                painter.circle_filled(
                    Pos2::new(tab_rect.left() + 10.0, tab_rect.center().y),
                    2.6,
                    pal.accent,
                );
            }

            let galley = painter.layout(
                elide(&title, &font, (label_right - label_left).max(10.0), &painter, fg),
                font.clone(),
                fg,
                (label_right - label_left).max(10.0),
            );
            painter.galley(
                Pos2::new(label_left, tab_rect.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );

            // Hand-drawn close cross: no font glyph required.
            let close_response = ui.interact(
                close_rect,
                Id::unique(("tab-close", tab_key)),
                Sense::click(),
            );
            if close_response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                painter.circle_filled(close_rect.center(), 9.0, pal.tab_active_bg);
            }
            let c = close_rect.center();
            let cross = if close_response.hovered() {
                pal.tab_active_fg
            } else {
                pal.chrome_dim
            };
            painter.line_segment(
                [
                    Pos2::new(c.x - 3.4, c.y - 3.4),
                    Pos2::new(c.x + 3.4, c.y + 3.4),
                ],
                Stroke::new(1.4, cross),
            );
            painter.line_segment(
                [
                    Pos2::new(c.x + 3.4, c.y - 3.4),
                    Pos2::new(c.x - 3.4, c.y + 3.4),
                ],
                Stroke::new(1.4, cross),
            );
            if close_response.clicked() {
                actions.push(Action::CloseTabAt(index));
            }

            x += per_tab + 2.0;
        }

        // "+" button.
        let plus_center = Pos2::new(x + 16.0, rect.top() + 6.0 + tab_height / 2.0);
        let plus_rect = Rect::from_center_size(plus_center, Vec2::new(24.0, 24.0));
        let plus_response = ui.interact(plus_rect, Id::unique("tab-plus"), Sense::click());
        if plus_response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            painter.circle_filled(plus_center, 11.0, pal.tab_border);
        }
        painter.line_segment(
            [
                Pos2::new(plus_center.x - 5.0, plus_center.y),
                Pos2::new(plus_center.x + 5.0, plus_center.y),
            ],
            Stroke::new(1.5, pal.chrome_fg),
        );
        painter.line_segment(
            [
                Pos2::new(plus_center.x, plus_center.y - 5.0),
                Pos2::new(plus_center.x, plus_center.y + 5.0),
            ],
            Stroke::new(1.5, pal.chrome_fg),
        );
        if plus_response.clicked() {
            actions.push(Action::NewTab);
        }

        let filler = Rect::from_min_max(
            Pos2::new(plus_rect.right() + 8.0, rect.top()),
            Pos2::new(rect.right() - 4.0, rect.bottom()),
        );
        if filler.width() > 8.0 {
            let filler_response =
                ui.interact(filler, Id::unique("tab-filler"), Sense::click());
            if filler_response.double_clicked() {
                actions.push(Action::NewTab);
            }
        }
    }

    fn draw_menu_bar(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette, actions: &mut Vec<Action>) {
        ui.painter().rect_filled(rect, 0.0, pal.menu_bg);
        let inner = Rect::from_min_max(
            Pos2::new(rect.left() + 4.0, rect.top() + 1.0),
            Pos2::new(rect.right(), rect.bottom() - 1.0),
        );
        let state = MenuState {
            has_tab: self.active_tab().is_some(),
            can_undo: self.active_tab().is_some_and(|t| t.can_undo()),
            can_redo: self.active_tab().is_some_and(|t| t.can_redo()),
            wrap: self.settings.word_wrap,
            numbers: self.settings.line_numbers,
            autocomplete: self.settings.autocomplete,
            theme: self.settings.theme,
            font_family: self.settings.font_family.clone(),
            fonts: self.mono_fonts.clone(),
            recent: self.settings.recent.clone(),
        };
        draw_menus(ui, inner, pal, actions, &state);
    }

    fn draw_find_bar(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette, actions: &mut Vec<Action>) {
        ui.painter().rect_filled(rect, 0.0, pal.panel_bg);
        ui.painter().rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 1.0), rect.max),
            0.0,
            pal.border,
        );
        let inner = Rect::from_min_max(
            Pos2::new(rect.left() + 12.0, rect.top() + 8.0),
            Pos2::new(rect.right() - 12.0, rect.bottom() - 6.0),
        );
        ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

            ui.horizontal(|ui| {
                ui.label(RichText::new("查找").color(pal.chrome_dim).size(12.6));
                let response = ui.add(
                    TextEdit::singleline(&mut self.find_query)
                        .desired_width(260.0)
                        .hint_text("要查找的内容"),
                );
                if self.find_focus {
                    response.request_focus();
                    self.find_focus = false;
                }
                if response.changed() {
                    self.find_dirty = true;
                }
                if response.has_focus() {
                    if ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.shift) {
                        actions.push(Action::FindPrev);
                    } else if ui.input(|i| i.key_pressed(Key::Enter)) {
                        actions.push(Action::FindNext);
                    }
                }
                if self.find_dirty {
                    self.find_dirty = false;
                    self.refresh_find_matches();
                }

                let case = ui.add(egui::Button::new(
                    RichText::new("Aa")
                        .size(12.6)
                        .color(if self.find_case { pal.accent } else { pal.chrome_dim }),
                ));
                if case.on_hover_text("区分大小写").clicked() {
                    self.find_case = !self.find_case;
                    self.refresh_find_matches();
                }
                let word = ui.add(egui::Button::new(
                    RichText::new("全词")
                        .size(12.6)
                        .color(if self.find_word { pal.accent } else { pal.chrome_dim }),
                ));
                if word.on_hover_text("只匹配完整单词").clicked() {
                    self.find_word = !self.find_word;
                    self.refresh_find_matches();
                }

                let count_text = if self.find_query.is_empty() {
                    String::new()
                } else if self.find_matches.is_empty() {
                    "0 个结果".to_owned()
                } else {
                    format!(
                        "{}/{}",
                        self.find_active.map(|i| i + 1).unwrap_or(0),
                        self.find_matches.len()
                    )
                };
                ui.label(RichText::new(count_text).color(pal.chrome_dim).size(12.0));

                if ui.button("↑").on_hover_text("上一个").clicked() {
                    actions.push(Action::FindPrev);
                }
                if ui.button("↓").on_hover_text("下一个").clicked() {
                    actions.push(Action::FindNext);
                }
                if close_cross_button(ui, pal).on_hover_text("关闭 (Esc)").clicked() {
                    self.find_open = false;
                }
            });

            if self.find_replace {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("替换").color(pal.chrome_dim).size(12.6));
                    ui.add(
                        TextEdit::singleline(&mut self.find_replacement)
                            .desired_width(260.0)
                            .hint_text("替换为"),
                    );
                    if ui.button("替换").clicked() {
                        actions.push(Action::ReplaceOne);
                    }
                    if ui.button("全部替换").clicked() {
                        actions.push(Action::ReplaceAll);
                    }
                });
            }
        });
    }

    fn draw_editor(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette, actions: &mut Vec<Action>) {
        if self.tabs.is_empty() {
            self.draw_welcome(ui, rect, pal, actions);
            return;
        }
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        }
        let active = self.active;
        ui.painter().rect_filled(rect, 0.0, pal.editor_bg);

        if self.find_dirty {
            self.find_dirty = false;
            self.refresh_find_matches();
        }

        let font = fonts::mono_font(self.settings.font_size);
        let char_w = ui.fonts_mut(|f| f.glyph_width(&font, 'M')).max(1.0);
        let line_height = ui.fonts_mut(|f| f.row_height(&font));
        let wrap = self.settings.word_wrap;
        let show_numbers = self.settings.line_numbers;
        let tab_width = self.settings.tab_width;

        let (tab_id, language, max_columns, line_total) = {
            let tab = &self.tabs[active];
            (
                tab.id,
                tab.language,
                tab.max_columns(tab_width),
                tab.line_count(),
            )
        };
        let editor_id = editor_id(tab_id);
        let digits = line_total.to_string().len().max(2) as f32;
        let gutter_w = if show_numbers {
            digits * char_w + 26.0
        } else {
            0.0
        };
        // Breathing room between the gutter rule and the first character.
        const TEXT_PADDING_LEFT: f32 = 12.0;
        let text_left = rect.left() + gutter_w + TEXT_PADDING_LEFT;

        let text_area = Rect::from_min_max(Pos2::new(text_left, rect.top()), rect.max);
        let desired_width = if wrap {
            text_area.width()
        } else {
            (max_columns as f32 * char_w + 48.0).max(text_area.width())
        };

        let matches = self.find_matches.clone();
        let active_match = self.find_active;
        let multi = self.tabs[active].multi.clone();
        // Text can only change in response to input events; snapshot only then.
        let may_edit = ui.ctx().input(|i| {
            i.events.iter().any(|event| match event {
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Cut => true,
                egui::Event::Key { key, pressed: true, .. } => matches!(
                    key,
                    Key::Backspace | Key::Delete | Key::Enter | Key::Tab
                ),
                _ => false,
            })
        });
        let now = self.started.elapsed().as_secs_f64();

        // Tab indents instead of moving focus while the editor is focused.
        if ui.memory(|m| m.has_focus(editor_id)) && !self.dialogs_open() {
            let ctx = ui.ctx().clone();
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
                let indent = " ".repeat(tab_width);
                self.insert_text(&ctx, &indent);
            } else if ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
                self.outdent(&ctx, tab_width);
            }
        }

        let mut galley_out: Option<Arc<Galley>> = None;
        let mut galley_pos = Pos2::ZERO;
        let mut caret = self.tabs[active].cursor;

        ui.scope_builder(UiBuilder::new().max_rect(text_area), |ui| {
            let scroll = if wrap {
                ScrollArea::vertical()
            } else {
                ScrollArea::both()
            };
            scroll
                .id_salt(("editor-scroll", tab_id))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let content_pos = ui.max_rect().min;
                    let content_size = Vec2::new(
                        desired_width.max(ui.available_width()),
                        ui.available_height().max(line_height * 2.0),
                    );
                    let content_rect = Rect::from_min_size(content_pos, content_size);
                    ui.scope_builder(
                        UiBuilder::new()
                            .max_rect(content_rect)
                            .layout(Layout::top_down(Align::Min)),
                        |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;
                            let pal_c = *pal;
                            let font_c = font.clone();
                            let matches_c = matches.clone();
                            let multi_c = multi.clone();
                            let wrap_c = wrap;

                            let mut layouter =
                                |ui: &Ui, buf: &dyn eframe::egui::TextBuffer, wrap_width: f32| {
                                    let text = buf.as_str();
                                    let spans = syntax::tokenize(text, language);
                                    let marks = if matches_c.is_empty() {
                                        None
                                    } else {
                                        Some(syntax::SearchMarks {
                                            matches: &matches_c,
                                            active: active_match,
                                        })
                                    };
                                    let job = syntax::layout_job(
                                        text,
                                        &spans,
                                        &pal_c,
                                        &font_c,
                                        if wrap_c { wrap_width } else { f32::INFINITY },
                                        Some(line_height),
                                        marks,
                                        &multi_c,
                                    );
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };

                            let tab = &mut self.tabs[active];
                            let pre_edit = may_edit.then(|| (tab.text.clone(), tab.cursor));
                            let output = TextEdit::multiline(&mut tab.text)
                                .id(editor_id)
                                .font(font.clone())
                                .text_color(pal.text)
                                .background_color(pal.editor_bg)
                                .frame(egui::Frame::NONE)
                                .margin(egui::Margin::symmetric(0, 3))
                                .desired_width(desired_width)
                                .desired_rows(1)
                                .cursor_at_end(false)
                                .lock_focus(true)
                                .layouter(&mut layouter)
                                .show(ui);

                            if output.response.response.changed() {
                                if let Some((previous_text, previous_cursor)) = pre_edit {
                                    tab.record_undo(previous_text, previous_cursor, now);
                                }
                                tab.touch_text();
                            }
                            if output.response.response.clicked()
                                || output.response.response.double_clicked()
                            {
                                tab.multi.clear();
                            }
                            if let Some(range) = output.cursor_range {
                                let primary = range.primary.index.0;
                                let secondary = range.secondary.index.0;
                                tab.cursor = primary;
                                let start = primary.min(secondary);
                                let end = primary.max(secondary);
                                tab.selection = if start == end { None } else { Some((start, end)) };
                                caret = primary;
                            }

                            // Clicking below the last line focuses the editor too.
                            let below = Rect::from_min_max(
                                Pos2::new(content_rect.left(), output.response.rect.bottom()),
                                content_rect.max,
                            );
                            if below.height() > 1.0 {
                                let response = ui.interact(
                                    below,
                                    Id::unique(("editor-below", tab_id)),
                                    Sense::click(),
                                );
                                if response.clicked() {
                                    ui.memory_mut(|m| m.request_focus(editor_id));
                                }
                            }

                            galley_out = Some(output.galley.clone());
                            galley_pos = output.galley_pos;

                            if let Some(char_index) = self.scroll_to_char.take()
                                && let Some(galley) = &galley_out
                                && let Some((top, bottom)) = row_for_char(galley, char_index)
                            {
                                let row_rect = Rect::from_min_size(
                                    Pos2::new(galley_pos.x, galley_pos.y + top),
                                    Vec2::new(galley.size().x.max(10.0), bottom - top),
                                );
                                ui.scroll_to_rect(row_rect, Some(Align::Center));
                            }
                        },
                    );
                });
        });

        // ---- caret position + autocomplete ----------------------------------
        if let Some(galley) = &galley_out {
            self.completion.caret = Some(caret_rect(galley, galley_pos, caret));
        }
        if let Some(typed) = self.last_typed.take()
            && !typed.is_empty()
            && typed.chars().all(completion::is_word_char)
            && self.settings.autocomplete
        {
            let prefix = self
                .tabs
                .get(active)
                .map(|tab| completion::word_prefix_at(&tab.text, tab.cursor));
            if let Some((start, prefix)) = prefix {
                if prefix.chars().count() >= 2 {
                    self.open_completion(start, prefix);
                } else {
                    self.completion.close();
                }
            }
        }

        // ---- current line band (subtle, painted over the text) --------------
        if let Some(galley) = &galley_out
            && let Some((top, bottom)) = row_for_char(galley, caret)
        {
            let band = Rect::from_min_max(
                Pos2::new(rect.left() + gutter_w, galley_pos.y + top),
                Pos2::new(rect.right(), galley_pos.y + bottom),
            );
            let band = band.intersect(text_area);
            if band.height() > 1.0 {
                ui.painter().rect_filled(band, 0.0, pal.current_line);
            }
        }

        // ---- gutter ---------------------------------------------------------
        if show_numbers {
            let gutter_rect = Rect::from_min_max(rect.min, Pos2::new(rect.left() + gutter_w, rect.bottom()));
            let painter = ui.painter().with_clip_rect(gutter_rect);
            painter.rect_filled(gutter_rect, 0.0, pal.editor_bg);
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(gutter_rect.right() - 1.0, gutter_rect.top()),
                    gutter_rect.max,
                ),
                0.0,
                pal.gutter_border,
            );

            let number_font = fonts::mono_font((self.settings.font_size - 1.0).max(9.0));
            let current_line = self.tabs[active].line_of_char(caret);
            let starts = self.tabs[active].line_starts();
            if let Some(galley) = &galley_out {
                let mut start_char = 0usize;
                for row in &galley.rows {
                    let row_top = galley_pos.y + row.pos.y;
                    let row_bottom = row_top + row.size.y;
                    if row_bottom >= gutter_rect.top() - 2.0 && row_top <= gutter_rect.bottom() + 2.0 {
                        let line = line_for_char(&starts, start_char);
                        let first_row = starts.get(line).copied() == Some(start_char);
                        if first_row {
                            let color = if line == current_line {
                                pal.gutter_active_fg
                            } else {
                                pal.gutter_fg
                            };
                            painter.text(
                                Pos2::new(gutter_rect.right() - 10.0, row_top + row.size.y / 2.0),
                                Align2::RIGHT_CENTER,
                                (line + 1).to_string(),
                                number_font.clone(),
                                color,
                            );
                        }
                    }
                    start_char += row.glyphs.len() + usize::from(row.ends_with_newline);
                }
            }
        }

        if self.focus_editor {
            self.focus_editor = false;
            ui.memory_mut(|m| m.request_focus(editor_id));
        }
    }

    fn draw_welcome(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette, actions: &mut Vec<Action>) {
        ui.painter().rect_filled(rect, 0.0, pal.editor_bg);
        let inner = Rect::from_center_size(
            rect.center(),
            Vec2::new(rect.width().min(560.0), rect.height().min(420.0)),
        );
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::Center)),
            |ui| {
                ui.add_space((inner.height() * 0.10).min(70.0));
                ui.label(RichText::new("Edit GUI").size(30.0).color(pal.text).strong());
                ui.add_space(2.0);
                ui.label(
                    RichText::new("简洁的桌面文本编辑器 · Rust + egui")
                        .size(13.5)
                        .color(pal.chrome_dim),
                );
                ui.add_space(20.0);
                ui.horizontal(|ui| {
                    if ui.button("新建文件  Ctrl+N").clicked() {
                        actions.push(Action::NewTab);
                    }
                    if ui.button("打开文件  Ctrl+O").clicked() {
                        actions.push(Action::OpenDialog);
                    }
                });
                ui.add_space(24.0);
                for (key, what) in [
                    ("Ctrl+S", "保存"),
                    ("Ctrl+F", "查找"),
                    ("Ctrl+H", "替换"),
                    ("Ctrl+G", "转到行"),
                    ("Ctrl+Tab", "切换标签页"),
                    ("Ctrl+滚轮", "调整字号"),
                ] {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            [110.0, 18.0],
                            egui::Label::new(
                                RichText::new(key).monospace().size(12.4).color(pal.accent),
                            ),
                        );
                        ui.label(RichText::new(what).size(12.4).color(pal.chrome_dim));
                    });
                }
                ui.add_space(16.0);
                ui.label(
                    RichText::new("也可以直接把文件拖到这个窗口里")
                        .size(12.0)
                        .color(pal.chrome_dim),
                );
            },
        );
    }

    fn draw_status_bar(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette) {
        ui.painter().rect_filled(rect, 0.0, pal.status_bg);
        let font = fonts::mono_font(11.8);
        let painter = ui.painter().with_clip_rect(rect);
        let y = rect.center().y;

        // Right side is measured first so the left side can avoid it.
        let mut right_items: Vec<(String, Color32)> = Vec::new();
        let mut left_items: Vec<(String, Color32)> = Vec::new();

        if let Some(tab) = self.tabs.get(self.active) {
            right_items.push((format!("[{}]", tab.title()), pal.status_fg));
            right_items.push((tab.language.name().to_owned(), pal.status_dim));
            if tab.dirty() {
                right_items.push(("未保存 ●".to_owned(), pal.accent));
            }

            left_items.push((format!("[{}]", tab.line_ending.as_str()), pal.status_fg));
            left_items.push((
                if tab.bom { "[UTF-8 BOM]" } else { "[UTF-8]" }.to_owned(),
                pal.status_fg,
            ));
            left_items.push((
                format!("[Spaces:{}]", self.settings.tab_width),
                pal.status_fg,
            ));
            let (line, col) = tab.line_col(tab.cursor);
            let selected = tab
                .selection
                .map(|(a, b)| b.saturating_sub(a))
                .filter(|n| *n > 0);
            let position = match selected {
                Some(n) => format!("{line}:{col}  ({n} 已选)"),
                None => format!("{line}:{col}"),
            };
            left_items.push((position, pal.status_fg));
            if tab.multi.len() >= 2 {
                left_items.push((format!("[{} 个光标]", tab.multi.len()), pal.accent));
            }
        } else {
            left_items.push((
                concat!("Edit GUI ", env!("CARGO_PKG_VERSION")).to_owned(),
                pal.status_dim,
            ));
        }

        if let Some(message) = self.current_status() {
            left_items.push((message.to_owned(), pal.accent));
        }

        let mut x = rect.right() - 10.0;
        for (text, color) in &right_items {
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), *color);
            x -= galley.size().x;
            painter.galley(Pos2::new(x, y - galley.size().y / 2.0), galley, *color);
            x -= 16.0;
        }
        let left_limit = (x - 12.0).max(rect.left());

        let mut x = rect.left() + 10.0;
        for (text, color) in &left_items {
            let galley = painter.layout_no_wrap(text.clone(), font.clone(), *color);
            if x + galley.size().x > left_limit {
                break;
            }
            painter.galley(Pos2::new(x, y - galley.size().y / 2.0), galley.clone(), *color);
            x += galley.size().x + 14.0;
        }
    }

    // -------------------------------------------------------------- dialogs

    fn draw_dialogs(&mut self, ctx: &Context, pal: &Palette) {
        about::show(ctx, &mut self.about_open, pal);

        if self.shortcuts_open {
            let mut open = self.shortcuts_open;
            Window::new("快捷键")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .default_width(430.0)
                .fixed_pos(center_dialog(ctx, Vec2::new(430.0, 470.0)))
                .show(ctx, |ui| {
                    for (keys, what) in SHORTCUTS {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [160.0, 18.0],
                                egui::Label::new(
                                    RichText::new(*keys).monospace().size(12.4).color(pal.accent),
                                ),
                            );
                            ui.label(RichText::new(*what).size(12.4).color(pal.panel_fg));
                        });
                    }
                });
            self.shortcuts_open = open;
        }

        if self.goto_open {
            let mut open = self.goto_open;
            let mut confirm = false;
            Window::new("转到行")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .fixed_pos(center_dialog(ctx, Vec2::new(300.0, 90.0)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("行号");
                        let response = ui.add(
                            TextEdit::singleline(&mut self.goto_input)
                                .desired_width(120.0)
                                .hint_text("1"),
                        );
                        if !response.has_focus() && self.goto_input.is_empty() {
                            response.request_focus();
                        }
                        let enter = ui.input(|i| i.key_pressed(Key::Enter));
                        if enter || ui.button("确定").clicked() {
                            confirm = true;
                        }
                    });
                });
            if confirm {
                self.goto_line();
                self.goto_open = false;
            } else {
                self.goto_open = open;
            }
        }

        let dialog = std::mem::replace(&mut self.dialog, Dialog::None);
        match dialog {
            Dialog::None => {}
            Dialog::File(mut file) => {
                let mut open = true;
                let save = matches!(file.mode, DialogMode::Save);
                let outcome = file.show(ctx, pal, &mut open);
                if file.show_hidden != self.settings.show_hidden {
                    self.settings.show_hidden = file.show_hidden;
                    self.settings.save();
                }
                match outcome {
                    Some(DialogOutcome::Cancelled) => {}
                    Some(DialogOutcome::Chosen(path)) => {
                        self.settings.last_dir = path
                            .parent()
                            .map(|p| p.to_path_buf())
                            .unwrap_or_else(|| self.settings.last_dir.clone());
                        self.settings.save();
                        if save {
                            self.save_as(path);
                        } else {
                            self.open_path(path, true);
                        }
                    }
                    None => {
                        if open {
                            self.dialog = Dialog::File(file);
                        }
                    }
                }
            }
            Dialog::Confirm { pending, message } => {
                let mut choice: Option<u8> = None;
                let mut open = true;
                Window::new("确认")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false)
                    .fixed_pos(center_dialog(ctx, Vec2::new(400.0, 130.0)))
                    .show(ctx, |ui| {
                        ui.label(RichText::new(&message).size(13.5).color(pal.panel_fg));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("保存").clicked() {
                                choice = Some(1);
                            }
                            if ui.button("不保存").clicked() {
                                choice = Some(2);
                            }
                            if ui.button("取消").clicked() {
                                choice = Some(3);
                            }
                        });
                    });
                match choice {
                    Some(1) => self.confirm_save(pending, ctx),
                    Some(2) => self.confirm_discard(pending, ctx),
                    Some(_) => {}
                    None => {
                        if open {
                            self.dialog = Dialog::Confirm { pending, message };
                        }
                    }
                }
            }
        }
    }

    fn confirm_save(&mut self, pending: Pending, ctx: &Context) {
        match pending {
            Pending::CloseTab(index) => self.save_then_close(index, ctx),
            Pending::Quit => {
                let mut needs_path = false;
                for index in 0..self.tabs.len() {
                    if self.tabs[index].dirty() {
                        self.active = index;
                        if self.tabs[index].path.is_none() {
                            self.save_active(true);
                            needs_path = true;
                            break;
                        }
                        self.write_active();
                    }
                }
                if !needs_path {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Pending::Reload(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                    self.reload_active();
                }
            }
        }
    }

    fn confirm_discard(&mut self, pending: Pending, ctx: &Context) {
        match pending {
            Pending::CloseTab(index) => self.close_tab(index),
            Pending::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Pending::Reload(index) => {
                if index < self.tabs.len() {
                    self.active = index;
                    if let Some(tab) = self.active_tab_mut() {
                        let _ = tab.reload();
                        tab.saved_text = tab.text.clone();
                    }
                    self.find_dirty = true;
                }
            }
        }
    }

    fn goto_line(&mut self) {
        let Ok(line_no) = self.goto_input.trim().parse::<usize>() else {
            return;
        };
        let Some(tab) = self.active_tab_mut() else {
            return;
        };
        let starts = tab.line_starts().clone();
        let index = line_no
            .saturating_sub(1)
            .min(starts.len().saturating_sub(1));
        let char_index = starts.get(index).copied().unwrap_or(0);
        tab.cursor = char_index;
        self.scroll_to_char = Some(char_index);
        self.focus_editor = true;
    }

    // ----------------------------------------------------------- screenshot

    fn maybe_screenshot(&mut self, ctx: &Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        self.frames += 1;
        // Windows fade in; capture only once the animation has settled.
        if self.frames < 4 || self.started.elapsed() < Duration::from_millis(700) {
            ctx.request_repaint();
            return;
        }
        if !self.screenshot_requested {
            self.screenshot_requested = true;
            let saved = Arc::clone(&self.screenshot_saved);
            let repaint = ctx.clone();
            ctx.request_screenshot(move |image| {
                let [width, height] = image.resolution();
                let mut rgba = Vec::with_capacity(width * height * 4);
                for pixel in image.pixels() {
                    rgba.extend_from_slice(&pixel.to_array());
                }
                match image::save_buffer(
                    &path,
                    &rgba,
                    width as u32,
                    height as u32,
                    image::ColorType::Rgba8,
                ) {
                    Ok(()) => eprintln!("saved screenshot to {}", path.display()),
                    Err(err) => eprintln!("failed to save screenshot: {err}"),
                }
                saved.store(true, Ordering::SeqCst);
                repaint.request_repaint();
            });
        }
        if self.screenshot_saved.load(Ordering::SeqCst) {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        } else {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
    }

    fn update_window_title(&mut self, ctx: &Context) {
        let title = match self.active_tab() {
            Some(tab) => {
                let mark = if tab.dirty() { "● " } else { "" };
                format!("{mark}{} — Edit GUI", tab.title())
            }
            None => "Edit GUI".to_owned(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }
}

impl eframe::App for EditApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let screen = ctx.content_rect();
        let pal = theme::palette(self.settings.theme);
        ui.painter().rect_filled(screen, 0.0, pal.window_bg);

        // Screenshot runs must not be disturbed by stray keystrokes.
        if self.screenshot.is_some() {
            ctx.input_mut(|input| input.events.clear());
        }
        self.last_typed = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Text(text) => Some(text.clone()),
                _ => None,
            })
        });

        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            if self.tabs.iter().any(|t| t.dirty()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.dialog = Dialog::Confirm {
                    pending: Pending::Quit,
                    message: "还有未保存的修改，要保存吗？".to_owned(),
                };
            } else {
                self.quitting = true;
            }
        }

        // Files dropped onto the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            self.open_path(path, true);
        }
        if !ctx.input(|i| i.raw.hovered_files.is_empty()) {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::unique("drop-overlay"),
            ));
            painter.rect_filled(screen, 0.0, Color32::from_black_alpha(130));
            painter.text(
                screen.center(),
                Align2::CENTER_CENTER,
                "松开以打开文件",
                fonts::ui_font(20.0),
                Color32::WHITE,
            );
        }

        let mut actions = Vec::new();
        if !self.dialogs_open() {
            actions = self.handle_shortcuts(&ctx);
        }
        for action in actions {
            self.apply(action, &ctx);
        }

        // Ctrl + wheel zooms the editor text.
        if ctx.input(|i| i.modifiers.ctrl) {
            let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.5 {
                let step = if scroll > 0.0 { 1.0 } else { -1.0 };
                let size = self.settings.font_size + step;
                self.set_font_size(&ctx, size);
            }
        }

        let mut actions: Vec<Action> = Vec::new();

        let tab_rect = Rect::from_min_size(screen.min, Vec2::new(screen.width(), TAB_BAR_HEIGHT));
        let menu_rect = Rect::from_min_size(
            Pos2::new(screen.left(), screen.top() + TAB_BAR_HEIGHT),
            Vec2::new(screen.width(), MENU_BAR_HEIGHT),
        );
        let status_rect = Rect::from_min_size(
            Pos2::new(screen.left(), screen.bottom() - STATUS_BAR_HEIGHT),
            Vec2::new(screen.width(), STATUS_BAR_HEIGHT),
        );
        let find_height = if !self.find_open {
            0.0
        } else if self.find_replace {
            FIND_BAR_HEIGHT_REPLACE
        } else {
            FIND_BAR_HEIGHT
        };
        let editor_rect = Rect::from_min_max(
            Pos2::new(screen.left(), menu_rect.bottom() + find_height),
            Pos2::new(screen.right(), status_rect.top()),
        );

        self.draw_tab_bar(ui, tab_rect, &pal, &mut actions);
        self.draw_menu_bar(ui, menu_rect, &pal, &mut actions);
        if self.find_open {
            let find_rect = Rect::from_min_max(
                Pos2::new(screen.left(), menu_rect.bottom()),
                Pos2::new(screen.right(), menu_rect.bottom() + find_height),
            );
            self.draw_find_bar(ui, find_rect, &pal, &mut actions);
        }
        if editor_rect.height() > 8.0 {
            self.draw_editor(ui, editor_rect, &pal, &mut actions);
        }
        if std::mem::take(&mut self.pending_completion) {
            self.trigger_completion();
        }
        self.draw_status_bar(ui, status_rect, &pal);

        for action in std::mem::take(&mut actions) {
            self.apply(action, &ctx);
        }

        if self.dialogs_open() {
            self.completion.close();
        } else {
            self.draw_completion(&ctx, &pal);
        }
        self.draw_dialogs(&ctx, &pal);
        self.update_window_title(&ctx);
        self.maybe_screenshot(&ctx);

        if self.current_status().is_some() || self.find_open {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

struct MenuState {
    has_tab: bool,
    can_undo: bool,
    can_redo: bool,
    wrap: bool,
    numbers: bool,
    autocomplete: bool,
    theme: ThemeKind,
    font_family: String,
    fonts: Vec<String>,
    recent: Vec<PathBuf>,
}

fn draw_menus(
    ui: &mut Ui,
    rect: Rect,
    pal: &Palette,
    actions: &mut Vec<Action>,
    state: &MenuState,
) {
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
        |ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            // Flat menu labels: no button chrome until hovered.
            ui.style_mut().spacing.button_padding = eframe::egui::vec2(9.0, 3.0);
            let visuals = &mut ui.style_mut().visuals;
            visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, pal.menu_fg);
            visuals.widgets.hovered.weak_bg_fill = pal.menu_hover_bg;
            visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, pal.menu_fg);
            visuals.widgets.active.weak_bg_fill = pal.menu_hover_bg;
            visuals.widgets.active.bg_stroke = Stroke::NONE;
            visuals.widgets.active.fg_stroke = Stroke::new(1.0, pal.menu_fg);
            let label = |text: &str| RichText::new(text).size(13.2).color(pal.menu_fg);

            ui.menu_button(label("文件"), |ui| {
                if menu_item(ui, pal, "新建", Some("Ctrl+N"), true) {
                    actions.push(Action::NewTab);
                    ui.close();
                }
                if menu_item(ui, pal, "打开…", Some("Ctrl+O"), true) {
                    actions.push(Action::OpenDialog);
                    ui.close();
                }
                ui.menu_button("最近打开", |ui| {
                    if state.recent.is_empty() {
                        ui.weak("（空）");
                    }
                    for path in &state.recent {
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| path.display().to_string());
                        if menu_item(ui, pal, &name, None, true) {
                            actions.push(Action::OpenPath(path.clone()));
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if menu_item(ui, pal, "保存", Some("Ctrl+S"), state.has_tab) {
                    actions.push(Action::Save);
                    ui.close();
                }
                if menu_item(ui, pal, "另存为…", Some("Ctrl+Shift+S"), state.has_tab) {
                    actions.push(Action::SaveAs);
                    ui.close();
                }
                if menu_item(ui, pal, "重新加载", None, state.has_tab) {
                    actions.push(Action::Reload);
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, pal, "关闭标签页", Some("Ctrl+W"), state.has_tab) {
                    actions.push(Action::CloseTab);
                    ui.close();
                }
                if menu_item(ui, pal, "退出", Some("Ctrl+Q"), true) {
                    actions.push(Action::Quit);
                    ui.close();
                }
            });

            ui.menu_button(label("编辑"), |ui| {
                if menu_item(ui, pal, "撤销", Some("Ctrl+Z"), state.can_undo) {
                    actions.push(Action::Undo);
                    ui.close();
                }
                if menu_item(ui, pal, "重做", Some("Ctrl+Y"), state.can_redo) {
                    actions.push(Action::Redo);
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, pal, "剪切", Some("Ctrl+X"), state.has_tab) {
                    actions.push(Action::Cut);
                    ui.close();
                }
                if menu_item(ui, pal, "复制", Some("Ctrl+C"), state.has_tab) {
                    actions.push(Action::Copy);
                    ui.close();
                }
                if menu_item(ui, pal, "粘贴", Some("Ctrl+V"), state.has_tab) {
                    actions.push(Action::Paste);
                    ui.close();
                }
                if menu_item(ui, pal, "全选", Some("Ctrl+A"), state.has_tab) {
                    actions.push(Action::SelectAll);
                    ui.close();
                }
                if menu_item(ui, pal, "下一个匹配处加光标", Some("Ctrl+D"), state.has_tab) {
                    actions.push(Action::AddCursor);
                    ui.close();
                }
                if menu_item(ui, pal, "选中所有匹配", Some("Ctrl+Shift+L"), state.has_tab) {
                    actions.push(Action::SelectAllOccurrences);
                    ui.close();
                }
                if menu_item(ui, pal, "触发补全", Some("Ctrl+Space"), state.has_tab) {
                    actions.push(Action::Complete);
                    ui.close();
                }
                ui.separator();
                if menu_item(ui, pal, "查找…", Some("Ctrl+F"), state.has_tab) {
                    actions.push(Action::Find { replace: false });
                    ui.close();
                }
                if menu_item(ui, pal, "替换…", Some("Ctrl+H"), state.has_tab) {
                    actions.push(Action::Find { replace: true });
                    ui.close();
                }
                if menu_item(ui, pal, "转到行…", Some("Ctrl+G"), state.has_tab) {
                    actions.push(Action::Goto);
                    ui.close();
                }
            });

            ui.menu_button(label("视图"), |ui| {
                let mut dark = state.theme == ThemeKind::Dark;
                if ui.checkbox(&mut dark, "深色主题").changed() {
                    let next = if dark { ThemeKind::Dark } else { ThemeKind::Light };
                    actions.push(Action::SetTheme(next));
                }
                let mut wrap = state.wrap;
                if ui.checkbox(&mut wrap, "自动换行").changed() {
                    actions.push(Action::ToggleWrap);
                }
                let mut numbers = state.numbers;
                if ui.checkbox(&mut numbers, "显示行号").changed() {
                    actions.push(Action::ToggleNumbers);
                }
                let mut autocomplete = state.autocomplete;
                if ui.checkbox(&mut autocomplete, "输入时自动补全").changed() {
                    actions.push(Action::ToggleAutocomplete);
                }
                ui.separator();
                ui.menu_button("字体", |ui| {
                    let auto_selected = state.font_family.is_empty();
                    let auto = if auto_selected { "✓ 自动（系统等宽）" } else { "  自动（系统等宽）" };
                    if menu_item(ui, pal, auto, None, true) {
                        actions.push(Action::SetFont(String::new()));
                        ui.close();
                    }
                    ui.separator();
                    if state.fonts.is_empty() {
                        ui.weak("（没有找到其他等宽字体）");
                    }
                    for name in &state.fonts {
                        let selected = state.font_family == *name;
                        let label = if selected {
                            format!("✓ {name}")
                        } else {
                            format!("   {name}")
                        };
                        if menu_item(ui, pal, &label, None, true) {
                            actions.push(Action::SetFont(name.clone()));
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if menu_item(ui, pal, "放大", Some("Ctrl++"), true) {
                    actions.push(Action::ZoomIn);
                    ui.close();
                }
                if menu_item(ui, pal, "缩小", Some("Ctrl+-"), true) {
                    actions.push(Action::ZoomOut);
                    ui.close();
                }
                if menu_item(ui, pal, "重置字号", Some("Ctrl+0"), true) {
                    actions.push(Action::ZoomReset);
                    ui.close();
                }
            });

            ui.menu_button(label("帮助"), |ui| {
                if menu_item(ui, pal, "快捷键", None, true) {
                    actions.push(Action::Shortcuts);
                    ui.close();
                }
                if menu_item(ui, pal, "关于 Edit GUI", None, true) {
                    actions.push(Action::About);
                    ui.close();
                }
            });
        },
    );
}

fn menu_item(
    ui: &mut Ui,
    pal: &Palette,
    text: &str,
    shortcut: Option<&str>,
    enabled: bool,
) -> bool {
    let font = fonts::ui_font(13.2);
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font.clone(),
            color: if enabled { pal.panel_fg } else { pal.chrome_dim },
            ..Default::default()
        },
    );
    if let Some(shortcut) = shortcut {
        job.append(
            &format!("        {shortcut}"),
            0.0,
            egui::TextFormat {
                font_id: font,
                color: pal.chrome_dim,
                ..Default::default()
            },
        );
    }
    ui.add_enabled(
        enabled,
        egui::Button::new(WidgetText::LayoutJob(std::sync::Arc::new(job))),
    )
        .clicked()
}

const SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+N", "新建文件"),
    ("Ctrl+O", "打开文件"),
    ("Ctrl+S", "保存"),
    ("Ctrl+Shift+S", "另存为"),
    ("Ctrl+W", "关闭标签页"),
    ("Ctrl+Q", "退出"),
    ("Ctrl+Z", "撤销"),
    ("Ctrl+Y / Ctrl+Shift+Z", "重做"),
    ("Ctrl+X / C / V", "剪切 / 复制 / 粘贴"),
    ("Ctrl+A", "全选"),
    ("Ctrl+D", "在下一个匹配处加光标"),
    ("Ctrl+Shift+L", "选中所有匹配"),
    ("Ctrl+Space", "触发单词补全"),
    ("Esc", "清除多光标 / 关闭查找"),
    ("Ctrl+H（文件对话框内）", "显示 / 隐藏点文件"),
    ("Ctrl+F", "查找"),
    ("Ctrl+H", "查找并替换"),
    ("F3 / Shift+F3", "下一个 / 上一个匹配"),
    ("Ctrl+G", "转到行"),
    ("Ctrl+Tab", "下一个标签页"),
    ("Ctrl+Shift+Tab", "上一个标签页"),
    ("Ctrl++ / Ctrl+-", "放大 / 缩小字号"),
    ("Ctrl+0", "重置字号"),
    ("Ctrl+滚轮", "调整字号"),
    ("Tab", "插入缩进"),
];

const DEMO_TEXT: &str = r##"//! Edit GUI 演示文件 —— 可以直接编辑体验。
//!
//! 这是一个用 Rust + egui 写的桌面文本编辑器。

use std::collections::HashMap;

/// 计算每个单词出现的次数（支持中文）。
fn word_counts(text: &str) -> HashMap<&str, usize> {
    let mut counts = HashMap::new();
    for word in text.split_whitespace() {
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    pub fn toggled(&self) -> Self {
        match self {
            Theme::Dark => Theme::Light,
            Theme::Light => Theme::Dark,
        }
    }

    /// 主题对应的强调色（十六进制）。
    pub fn accent(&self) -> &'static str {
        match self {
            Theme::Dark => "#6b8cff",
            Theme::Light => "#2f62d8",
        }
    }
}

fn main() {
    let text = "the quick brown fox jumps over the lazy dog the end";
    let counts = word_counts(text);

    let mut words: Vec<_> = counts.iter().collect();
    words.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));

    for (word, count) in words.iter().take(3) {
        println!("{word:>8} × {count}");
    }

    let theme = Theme::Dark;
    println!("accent = {}", theme.toggled().accent());
}
"##;

fn normalize_path(path: &PathBuf) -> PathBuf {
    if path.is_absolute() {
        path.clone()
    } else {
        std::env::current_dir()
            .map(|dir| dir.join(path))
            .unwrap_or_else(|_| path.clone())
    }
}

pub fn editor_id(tab_id: u64) -> Id {
    Id::unique(("editor", tab_id))
}

fn selection_chars(state: &egui::widgets::text_edit::TextEditState) -> Option<(usize, usize)> {
    let range = state.cursor.char_range()?;
    let a = range.primary.index.0;
    let b = range.secondary.index.0;
    Some((a.min(b), a.max(b)))
}

fn apply_cursor(ctx: &Context, id: Id, cursor: usize) {
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
    TextEdit::store_state(ctx, id, state);
    ctx.memory_mut(|m| m.request_focus(id));
}

/// `(top, bottom)` of the galley row containing `char_index`.
fn row_for_char(galley: &Galley, char_index: usize) -> Option<(f32, f32)> {
    let mut start = 0usize;
    for row in &galley.rows {
        let end = start + row.glyphs.len() + usize::from(row.ends_with_newline);
        if char_index >= start && char_index < end {
            return Some((row.pos.y, row.pos.y + row.size.y));
        }
        start = end;
    }
    galley
        .rows
        .last()
        .map(|row| (row.pos.y, row.pos.y + row.size.y))
}

fn line_for_char(line_starts: &[usize], char_index: usize) -> usize {
    match line_starts.binary_search(&char_index) {
        Ok(index) => index,
        Err(next) => next.saturating_sub(1),
    }
}



/// Shorten `text` with an ellipsis until it fits into `max_width`.
fn elide(
    text: &str,
    font: &egui::FontId,
    max_width: f32,
    painter: &egui::Painter,
    color: Color32,
) -> String {
    if painter
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x
        <= max_width
    {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut end = chars.len();
    while end > 0 {
        end -= 1;
        let candidate: String = chars[..end].iter().collect::<String>() + "…";
        if painter
            .layout_no_wrap(candidate.clone(), font.clone(), color)
            .size()
            .x
            <= max_width
        {
            return candidate;
        }
    }
    "…".to_owned()
}

/// Top-left position that centres a dialog of `size` in the window.
fn center_dialog(ctx: &Context, size: Vec2) -> Pos2 {
    let rect = ctx.content_rect();
    Pos2::new(
        rect.center().x - size.x / 2.0,
        rect.center().y - size.y / 2.0,
    )
}

/// A square button with a hand-drawn cross (no font glyph needed).
fn close_cross_button(ui: &mut Ui, pal: &Palette) -> eframe::egui::Response {
    let size = Vec2::new(24.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let visuals = ui.style().interact(&response);
    if response.hovered() {
        ui.painter().rect_filled(rect, 4.0, visuals.weak_bg_fill);
    }
    let center = rect.center();
    let color = if response.hovered() {
        pal.panel_fg
    } else {
        pal.chrome_dim
    };
    let d = 4.0;
    ui.painter().line_segment(
        [
            Pos2::new(center.x - d, center.y - d),
            Pos2::new(center.x + d, center.y + d),
        ],
        Stroke::new(1.4, color),
    );
    ui.painter().line_segment(
        [
            Pos2::new(center.x + d, center.y - d),
            Pos2::new(center.x - d, center.y + d),
        ],
        Stroke::new(1.4, color),
    );
    response
}

/// State of the word-completion popup.
struct CompletionState {
    open: bool,
    prefix: String,
    prefix_start: usize,
    items: Vec<String>,
    selected: usize,
    caret: Option<Rect>,
    suppress_until: f64,
}

impl Default for CompletionState {
    fn default() -> Self {
        Self {
            open: false,
            prefix: String::new(),
            prefix_start: 0,
            items: Vec::new(),
            selected: 0,
            caret: None,
            suppress_until: 0.0,
        }
    }
}

impl CompletionState {
    fn close(&mut self) {
        self.open = false;
        self.prefix.clear();
        self.items.clear();
    }
}

/// One keystroke applied to every selection.
enum MultiEdit {
    Insert(String),
    Backspace,
    Delete,
}

/// Character boundary one char before `at`.
fn prev_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    if at == 0 {
        return 0;
    }
    at -= 1;
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Character boundary one char after `at`.
fn next_boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    if at >= text.len() {
        return text.len();
    }
    at += 1;
    while at < text.len() && !text.is_char_boundary(at) {
        at += 1;
    }
    at
}

/// Select a byte range inside the text widget and focus it.
fn select_range(ctx: &Context, id: Id, text: &str, start: usize, end: usize) {
    let start_char = tab::char_of_byte(text, start);
    let end_char = tab::char_of_byte(text, end);
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(start_char),
        CCursor::new(end_char),
    )));
    TextEdit::store_state(ctx, id, state);
    ctx.memory_mut(|memory| memory.request_focus(id));
}

/// Screen rectangle of the caret, used to place the completion popup.
fn caret_rect(galley: &Galley, galley_pos: Pos2, char_index: usize) -> Rect {
    let mut start = 0usize;
    for row in &galley.rows {
        let len = row.glyphs.len();
        let end = start + len + usize::from(row.ends_with_newline);
        if char_index >= start && char_index < end {
            let local = char_index.saturating_sub(start).min(len);
            let x = row
                .glyphs
                .get(local)
                .map(|glyph| glyph.pos.x)
                .unwrap_or(row.size.x);
            return Rect::from_min_size(
                Pos2::new(galley_pos.x + row.pos.x + x, galley_pos.y + row.pos.y),
                Vec2::new(2.0, row.size.y),
            );
        }
        start = end;
    }
    if let Some(row) = galley.rows.last() {
        return Rect::from_min_size(
            Pos2::new(galley_pos.x + row.pos.x + row.size.x, galley_pos.y + row.pos.y),
            Vec2::new(2.0, row.size.y),
        );
    }
    Rect::from_min_size(galley_pos, Vec2::new(2.0, 16.0))
}

/// Byte spans that an edit should replace, one per selection.
///
/// Backspace/Delete grow each span by one character towards its neighbour, but
/// never overlap the neighbouring selection; everything is clamped to the text.
fn multi_edit_spans(text: &str, ranges: &[std::ops::Range<usize>], edit: &MultiEdit) -> Vec<std::ops::Range<usize>> {
    let mut spans = Vec::with_capacity(ranges.len());
    for (index, range) in ranges.iter().enumerate() {
        let mut start = range.start.min(text.len());
        let mut end = range.end.min(text.len());
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }
        while end < text.len() && !text.is_char_boundary(end) {
            end += 1;
        }
        if matches!(edit, MultiEdit::Backspace) {
            start = prev_boundary(text, start);
            if index > 0 {
                start = start.max(ranges[index - 1].end.min(text.len()));
            }
        }
        if matches!(edit, MultiEdit::Delete) {
            end = next_boundary(text, end);
            if index + 1 < ranges.len() {
                end = end.min(ranges[index + 1].start);
            }
        }
        spans.push(start..end.max(start));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_insert_keeps_spans() {
        let text = "aa bb aa";
        let spans = multi_edit_spans(text, &[0..2, 6..8], &MultiEdit::Insert("x".into()));
        assert_eq!(spans, vec![0..2, 6..8]);
    }

    #[test]
    fn multi_backspace_grows_left_and_clamps() {
        let text = "abcd";
        let spans = multi_edit_spans(text, &[1..2, 3..4], &MultiEdit::Backspace);
        assert_eq!(spans, vec![0..2, 2..4]);
        // Two adjacent selections must not overlap.
        let spans = multi_edit_spans(text, &[0..1, 1..2], &MultiEdit::Backspace);
        assert_eq!(spans, vec![0..1, 1..2]);
    }

    #[test]
    fn multi_delete_grows_right_and_clamps() {
        let text = "abcd";
        let spans = multi_edit_spans(text, &[0..1, 2..3], &MultiEdit::Delete);
        assert_eq!(spans, vec![0..2, 2..4]);
        let spans = multi_edit_spans(text, &[3..4], &MultiEdit::Delete);
        assert_eq!(spans, vec![3..4], "no growth past the end");
    }

    #[test]
    fn multi_spans_are_clamped_and_rounded_to_char_boundaries() {
        let text = "中文";
        // Stale range from an older, longer buffer.
        let spans = multi_edit_spans(text, &[4..99], &MultiEdit::Insert("x".into()));
        assert_eq!(spans, vec![3..6.min(text.len())]);
        let spans = multi_edit_spans(text, &[1..2], &MultiEdit::Insert("x".into()));
        assert_eq!(spans, vec![0..3.min(text.len())]);
    }

    #[test]
    fn apply_multi_insert_end_to_end() {
        let text = "let a = 1;\nlet b = 1;\n";
        let ranges = vec![8..9, 19..20];
        let spans = multi_edit_spans(text, &ranges, &MultiEdit::Insert("2".into()));
        let mut out = text.to_owned();
        for span in spans.iter().rev() {
            out.replace_range(span.clone(), "2");
        }
        assert_eq!(out, "let a = 2;\nlet b = 2;\n");
    }
}
