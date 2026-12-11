//! One open document: its text, file metadata, undo history and caches.
//!
//! The text widget edits the `String` in place, so the tab keeps a generation
//! counter plus lazily rebuilt caches for line starts. The caches use
//! `RefCell` so the UI can read them through `&Tab`.

use std::cell::RefCell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::syntax::Language;

/// Seconds of continuous typing that are folded into one undo step.
const UNDO_COALESCE: f64 = 0.7;
const UNDO_MAX_STEPS: usize = 200;
const UNDO_MAX_BYTES: usize = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    Crlf,
    Cr,
}

impl LineEnding {
    pub fn as_str(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::Crlf => "CRLF",
            LineEnding::Cr => "CR",
        }
    }
}

struct Snapshot {
    text: String,
    cursor: usize,
}

pub struct Tab {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub text: String,
    /// The text as it is on disk; `text != saved_text` means "modified".
    pub saved_text: String,
    pub language: Language,
    pub line_ending: LineEnding,
    pub bom: bool,
    /// Number used for "未命名-N" placeholders.
    pub untitled_no: u32,
    /// Display name for buffers that have no path on disk (e.g. the demo).
    pub label: Option<String>,
    /// Cursor and selection in *char* indices, mirroring egui's text cursor.
    pub cursor: usize,
    pub selection: Option<(usize, usize)>,
    /// Extra selections for Ctrl+D style multi-cursor editing (byte ranges).
    pub multi: Vec<std::ops::Range<usize>>,
    pub modified_on_disk: Option<SystemTime>,

    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    undo_bytes: usize,
    last_undo_at: f64,

    generation: u64,
    line_starts_cache: RefCell<Option<(u64, Vec<usize>)>>,
    max_columns_cache: RefCell<Option<(u64, usize, usize)>>,
}

impl Tab {
    pub fn untitled(id: u64, untitled_no: u32) -> Self {
        Self {
            id,
            path: None,
            text: String::new(),
            saved_text: String::new(),
            language: Language::PlainText,
            line_ending: LineEnding::Lf,
            bom: false,
            untitled_no,
            label: None,
            cursor: 0,
            selection: None,
            multi: Vec::new(),
            modified_on_disk: None,
            undo: Vec::new(),
            redo: Vec::new(),
            undo_bytes: 0,
            last_undo_at: 0.0,
            generation: 1,
            line_starts_cache: RefCell::new(None),
            max_columns_cache: RefCell::new(None),
        }
    }

    pub fn open(id: u64, path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let mut tab = Self::from_bytes(id, Some(path.to_path_buf()), &bytes)?;
        tab.language = Language::detect(Some(path), &tab.text);
        tab.modified_on_disk = fs::metadata(path).ok().and_then(|m| m.modified().ok());
        Ok(tab)
    }

    pub fn from_bytes(id: u64, path: Option<PathBuf>, bytes: &[u8]) -> io::Result<Self> {
        let bom = bytes.starts_with(&[0xEF, 0xBB, 0xBF]);
        let body = if bom { &bytes[3..] } else { bytes };
        let raw = String::from_utf8(body.to_vec()).map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("不是有效的 UTF-8 文件 ({err})"),
            )
        })?;
        let (text, line_ending) = normalize_newlines(raw);
        let language = Language::detect(path.as_deref(), &text);
        Ok(Self {
            id,
            path,
            saved_text: text.clone(),
            text,
            language,
            line_ending,
            bom,
            untitled_no: 0,
            label: None,
            cursor: 0,
            selection: None,
            multi: Vec::new(),
            modified_on_disk: None,
            undo: Vec::new(),
            redo: Vec::new(),
            undo_bytes: 0,
            last_undo_at: 0.0,
            generation: 1,
            line_starts_cache: RefCell::new(None),
            max_columns_cache: RefCell::new(None),
        })
    }

    pub fn title(&self) -> String {
        match &self.path {
            Some(path) => path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
            None => self
                .label
                .clone()
                .unwrap_or_else(|| format!("未命名-{}", self.untitled_no.max(1))),
        }
    }

    pub fn display_path(&self) -> String {
        match &self.path {
            Some(path) => path.display().to_string(),
            None => self.title(),
        }
    }

    pub fn dirty(&self) -> bool {
        self.text != self.saved_text
    }

    /// Call whenever the text widget reports a change.
    pub fn touch_text(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        *self.line_starts_cache.borrow_mut() = None;
        *self.max_columns_cache.borrow_mut() = None;
    }

    pub fn set_text(&mut self, text: String) {
        self.text = text;
        self.touch_text();
    }

    /// `\n`-separated char offsets of every line start.
    pub fn line_starts(&self) -> std::cell::Ref<'_, Vec<usize>> {
        let needs_rebuild = self
            .line_starts_cache
            .borrow()
            .as_ref()
            .map(|(g, _)| *g != self.generation)
            .unwrap_or(true);
        if needs_rebuild {
            let mut starts = Vec::with_capacity(self.text.len() / 32 + 1);
            starts.push(0usize);
            let mut chars = 0usize;
            for ch in self.text.chars() {
                chars += 1;
                if ch == '\n' {
                    starts.push(chars);
                }
            }
            *self.line_starts_cache.borrow_mut() = Some((self.generation, starts));
        }
        std::cell::Ref::map(self.line_starts_cache.borrow(), |cache| {
            &cache.as_ref().expect("line starts were just computed").1
        })
    }

    pub fn line_of_char(&self, char_index: usize) -> usize {
        let starts = self.line_starts();
        match starts.binary_search(&char_index) {
            Ok(exact) => exact,
            Err(next) => next.saturating_sub(1),
        }
    }

    /// 1-based line and column for the status bar.
    pub fn line_col(&self, char_index: usize) -> (usize, usize) {
        let starts = self.line_starts();
        let line = match starts.binary_search(&char_index) {
            Ok(exact) => exact,
            Err(next) => next.saturating_sub(1),
        };
        let start = starts.get(line).copied().unwrap_or(0);
        (line + 1, char_index.saturating_sub(start) + 1)
    }

    pub fn line_count(&self) -> usize {
        self.line_starts().len()
    }

    pub fn char_count(&self) -> usize {
        self.text.chars().count()
    }

    /// Widest line in display columns (wide CJK characters count double).
    pub fn max_columns(&self, tab_width: usize) -> usize {
        let cached = self.max_columns_cache.borrow();
        if let Some((generation, width, value)) = cached.as_ref()
            && *generation == self.generation
            && *width == tab_width
        {
            return *value;
        }
        drop(cached);

        let mut max = 0usize;
        let mut current = 0usize;
        for ch in self.text.chars() {
            match ch {
                '\n' => {
                    max = max.max(current);
                    current = 0;
                }
                '\t' => current += tab_width.max(1),
                c if (c as u32) < 0x1100 => current += 1,
                _ => current += 2,
            }
        }
        max = max.max(current);
        *self.max_columns_cache.borrow_mut() = Some((self.generation, tab_width, max));
        max
    }

    // ---------------------------------------------------------------- undo

    /// Remember the state *before* an edit. Rapid keystrokes are folded together.
    pub fn record_undo(&mut self, previous_text: String, previous_cursor: usize, now: f64) {
        self.redo.clear();
        if now - self.last_undo_at < UNDO_COALESCE && !self.undo.is_empty() {
            self.last_undo_at = now;
            return;
        }
        self.last_undo_at = now;
        let bytes = previous_text.len();
        self.undo_bytes += bytes;
        self.undo.push(Snapshot {
            text: previous_text,
            cursor: previous_cursor,
        });
        while self.undo.len() > UNDO_MAX_STEPS
            || (self.undo_bytes > UNDO_MAX_BYTES && self.undo.len() > 1)
        {
            if let Some(dropped) = self.undo.first() {
                self.undo_bytes = self.undo_bytes.saturating_sub(dropped.text.len());
            }
            self.undo.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.push_redo();
        self.undo_bytes = self.undo_bytes.saturating_sub(previous.text.len());
        self.cursor = previous.cursor.min(self.char_count());
        self.set_text(previous.text);
        self.selection = None;
        self.last_undo_at = 0.0;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(Snapshot {
            text: self.text.clone(),
            cursor: self.cursor,
        });
        self.cursor = next.cursor.min(self.char_count());
        self.set_text(next.text);
        self.selection = None;
        self.last_undo_at = 0.0;
        true
    }

    fn push_redo(&mut self) {
        let text = std::mem::take(&mut self.text);
        let bytes = text.len();
        self.redo.push(Snapshot {
            text,
            cursor: self.cursor,
        });
        self.undo_bytes = self.undo_bytes.saturating_add(bytes);
    }

    // ---------------------------------------------------------------- files

    /// Write the buffer to `path` (or its own path) and mark it saved.
    pub fn save(&mut self, path: Option<&Path>) -> io::Result<()> {
        let target = match path {
            Some(path) => path.to_path_buf(),
            None => self
                .path
                .clone()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "没有文件路径"))?,
        };

        let mut data = String::with_capacity(self.text.len() + self.text.len() / 16 + 3);
        if self.bom {
            data.push('\u{feff}');
        }
        match self.line_ending {
            LineEnding::Lf => data.push_str(&self.text),
            LineEnding::Crlf => data.push_str(&self.text.replace('\n', "\r\n")),
            LineEnding::Cr => data.push_str(&self.text.replace('\n', "\r")),
        }

        write_atomic(&target, data.as_bytes())?;

        let became_new = self.path.as_deref() != Some(target.as_path());
        self.path = Some(target.clone());
        if became_new {
            self.language = Language::from_path(&target);
        }
        self.saved_text = self.text.clone();
        self.modified_on_disk = fs::metadata(&target).ok().and_then(|m| m.modified().ok());
        Ok(())
    }

    pub fn reload(&mut self) -> io::Result<()> {
        let Some(path) = self.path.clone() else {
            return Ok(());
        };
        let fresh = Tab::open(self.id, &path)?;
        self.text = fresh.text;
        self.saved_text = fresh.saved_text;
        self.line_ending = fresh.line_ending;
        self.bom = fresh.bom;
        self.language = fresh.language;
        self.modified_on_disk = fresh.modified_on_disk;
        self.undo.clear();
        self.redo.clear();
        self.undo_bytes = 0;
        self.touch_text();
        self.cursor = self.cursor.min(self.char_count());
        self.selection = None;
        self.multi.clear();
        Ok(())
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;

    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "untitled".to_owned());
    let temp = parent.join(format!(".{}.edit-gui-{}.tmp", file_name, std::process::id()));

    let previous_mode = fs::metadata(path).ok().map(|m| m.permissions());
    {
        let mut file = fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    if let Some(mode) = previous_mode {
        let _ = fs::set_permissions(&temp, mode);
    }
    if let Err(err) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    Ok(())
}

/// Convert CRLF/CR to LF and report the dominant ending.
fn normalize_newlines(text: String) -> (String, LineEnding) {
    if text.contains("\r\n") {
        (text.replace("\r\n", "\n"), LineEnding::Crlf)
    } else if text.contains('\r') {
        (text.replace('\r', "\n"), LineEnding::Cr)
    } else {
        (text, LineEnding::Lf)
    }
}

/// Byte offset of a char index (clamped).
pub fn byte_of_char(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

/// Char index of a byte offset (clamped to a char boundary).
pub fn char_of_byte(text: &str, byte_index: usize) -> usize {
    let mut byte_index = byte_index.min(text.len());
    while byte_index > 0 && !text.is_char_boundary(byte_index) {
        byte_index -= 1;
    }
    text[..byte_index].chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab_with(text: &str) -> Tab {
        let mut tab = Tab::from_bytes(7, None, text.as_bytes()).unwrap();
        tab.touch_text();
        tab
    }

    #[test]
    fn crlf_is_normalised_and_restored() {
        let mut tab =
            Tab::from_bytes(1, Some(PathBuf::from("/tmp/crlf.txt")), b"a\r\nb\r\n").unwrap();
        assert_eq!(tab.text, "a\nb\n");
        assert_eq!(tab.line_ending, LineEnding::Crlf);

        let dir = std::env::temp_dir().join(format!("edit-gui-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("crlf.txt");
        tab.save(Some(&path)).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"a\r\nb\r\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bom_is_kept() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice("你好\n".as_bytes());
        let tab = Tab::from_bytes(2, None, &bytes).unwrap();
        assert!(tab.bom);
        assert_eq!(tab.text, "你好\n");
    }

    #[test]
    fn invalid_utf8_is_rejected() {
        assert!(Tab::from_bytes(3, None, &[0xff, 0xfe, 0x00]).is_err());
    }

    #[test]
    fn line_and_column() {
        let tab = tab_with("abc\ndef\nghi");
        assert_eq!(tab.line_col(0), (1, 1));
        assert_eq!(tab.line_col(3), (1, 4));
        assert_eq!(tab.line_col(4), (2, 1));
        assert_eq!(tab.line_col(10), (3, 3));
        assert_eq!(tab.line_count(), 3);
    }

    #[test]
    fn line_and_column_with_cjk() {
        let tab = tab_with("中文\nab");
        assert_eq!(tab.line_col(2), (1, 3));
        assert_eq!(tab.line_col(3), (2, 1));
        assert_eq!(tab.line_starts().as_slice(), &[0, 3]);
        let tab = tab_with("//! 中文注释\nfn main() {}");
        assert_eq!(tab.line_col(8), (1, 9));
        assert_eq!(tab.line_col(9), (2, 1));
        assert_eq!(tab.line_of_char(15), 1);
    }

    #[test]
    fn undo_redo_roundtrip() {
        let mut tab = tab_with("one");
        tab.record_undo("one".to_owned(), 3, 100.0);
        tab.set_text("one two".to_owned());
        assert!(tab.can_undo());
        assert!(tab.undo());
        assert_eq!(tab.text, "one");
        assert!(tab.can_redo());
        assert!(tab.redo());
        assert_eq!(tab.text, "one two");
    }

    #[test]
    fn rapid_edits_are_one_undo_step() {
        let mut tab = tab_with("a");
        tab.record_undo("a".to_owned(), 1, 1.0);
        tab.record_undo("ab".to_owned(), 2, 1.2);
        tab.record_undo("abc".to_owned(), 3, 1.4);
        assert_eq!(tab.undo.len(), 1);
        tab.record_undo("abcd".to_owned(), 4, 5.0);
        assert_eq!(tab.undo.len(), 2);
    }

    #[test]
    fn dirty_tracks_saved_state() {
        let mut tab = tab_with("x");
        assert!(!tab.dirty());
        tab.set_text("xy".to_owned());
        assert!(tab.dirty());
    }

    #[test]
    fn char_byte_conversion() {
        let text = "a中b";
        assert_eq!(byte_of_char(text, 0), 0);
        assert_eq!(byte_of_char(text, 1), 1);
        assert_eq!(byte_of_char(text, 2), 4);
        assert_eq!(byte_of_char(text, 99), 5);
        assert_eq!(char_of_byte(text, 4), 2);
        assert_eq!(char_of_byte(text, 5), 3);
    }

    #[test]
    fn save_is_atomic_and_keeps_content() {
        let dir = std::env::temp_dir().join(format!("edit-gui-save-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.txt");
        let mut tab = tab_with("hello");
        tab.set_text("hello world".to_owned());
        tab.save(Some(&path)).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "hello world");
        assert!(!tab.dirty());
        assert_eq!(tab.path.as_deref(), Some(path.as_path()));
        let leftovers: usize = fs::read_dir(&dir).unwrap().count();
        assert_eq!(leftovers, 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn max_columns_counts_wide_chars() {
        let tab = tab_with("ab\n中文x\n\tz");
        assert_eq!(tab.max_columns(4), 5);
    }

    #[test]
    fn dotfiles_get_shell_highlighting() {
        let dir = std::env::temp_dir().join(format!("edit-gui-bashrc-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(".bashrc");
        fs::write(&path, "if [ -f ~/.bashrc ]; then\n  export PATH=~/bin:$PATH\nfi\n").unwrap();

        let tab = Tab::open(42, &path).unwrap();
        assert_eq!(tab.language, Language::Shell);
        assert!(!crate::syntax::tokenize(&tab.text, tab.language).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cache_invalidates_on_change() {
        let mut tab = tab_with("a\nb");
        assert_eq!(tab.line_count(), 2);
        tab.set_text("a\nb\nc".to_owned());
        assert_eq!(tab.line_count(), 3);
    }
}
