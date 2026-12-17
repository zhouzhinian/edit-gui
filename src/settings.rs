//! Tiny `key = value` settings file, so the editor keeps its theme, font size,
//! font family, recent files and last directory between runs without extra
//! dependencies.

use std::path::{Path, PathBuf};

use crate::theme::ThemeKind;

pub const FONT_SIZE_MIN: f32 = 9.0;
pub const FONT_SIZE_MAX: f32 = 34.0;

#[derive(Clone, Debug)]
pub struct Settings {
    pub theme: ThemeKind,
    pub font_size: f32,
    pub word_wrap: bool,
    pub line_numbers: bool,
    pub autocomplete: bool,
    /// Preferred monospace family for the editor; empty means "pick automatically".
    pub font_family: String,
    /// Show dotfiles in the file picker.
    pub show_hidden: bool,
    pub tab_width: usize,
    pub recent: Vec<PathBuf>,
    pub last_dir: PathBuf,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeKind::Dark,
            font_size: 15.0,
            word_wrap: false,
            line_numbers: true,
            autocomplete: true,
            font_family: String::new(),
            show_hidden: false,
            tab_width: 4,
            recent: Vec::new(),
            last_dir: home_dir(),
        }
    }
}

pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        let dir = PathBuf::from(dir);
        if !dir.as_os_str().is_empty() {
            return dir.join("edit-gui");
        }
    }
    home_dir().join(".config").join("edit-gui")
}

pub fn config_file() -> PathBuf {
    config_dir().join("settings.conf")
}

impl Settings {
    pub fn load() -> Self {
        let mut settings = Settings::default();
        let Ok(text) = std::fs::read_to_string(config_file()) else {
            return settings;
        };
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let key = key.trim();
            let value = value.trim();
            match key {
                "theme" => {
                    if let Some(theme) = ThemeKind::parse(value) {
                        settings.theme = theme;
                    }
                }
                "font_size" => {
                    if let Ok(size) = value.parse::<f32>() {
                        settings.font_size = size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX);
                    }
                }
                "word_wrap" => settings.word_wrap = value == "true",
                "line_numbers" => settings.line_numbers = value == "true",
                "autocomplete" => settings.autocomplete = value == "true",
                "font_family" => settings.font_family = unescape(value),
                "show_hidden" => settings.show_hidden = value == "true",
                "tab_width" => {
                    if let Ok(width) = value.parse::<usize>() {
                        settings.tab_width = width.clamp(1, 16);
                    }
                }
                "recent" if !value.is_empty() => {
                    let path = PathBuf::from(unescape(value));
                    if !settings.recent.contains(&path) {
                        settings.recent.push(path);
                    }
                }
                "last_dir" if !value.is_empty() => settings.last_dir = PathBuf::from(unescape(value)),
                _ => {}
            }
        }
        settings.recent.truncate(12);
        settings
    }

    pub fn save(&self) {
        let dir = config_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let mut out = String::new();
        out.push_str("# Edit GUI settings\n");
        out.push_str(&format!("theme={}\n", self.theme.as_str()));
        out.push_str(&format!("font_size={}\n", self.font_size));
        out.push_str(&format!("word_wrap={}\n", self.word_wrap));
        out.push_str(&format!("line_numbers={}\n", self.line_numbers));
        out.push_str(&format!("autocomplete={}\n", self.autocomplete));
        out.push_str(&format!("font_family={}\n", escape(Path::new(&self.font_family))));
        out.push_str(&format!("show_hidden={}\n", self.show_hidden));
        out.push_str(&format!("tab_width={}\n", self.tab_width));
        out.push_str(&format!("last_dir={}\n", escape(&self.last_dir)));
        for path in &self.recent {
            out.push_str(&format!("recent={}\n", escape(path)));
        }
        let _ = std::fs::write(dir.join("settings.conf"), out);
    }

    /// Remember a file at the top of the recent list.
    pub fn add_recent(&mut self, path: &Path) {
        let path = path.to_path_buf();
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(12);
        if let Some(parent) = self.recent.first().and_then(|p| p.parent()) {
            self.last_dir = parent.to_path_buf();
        }
    }
}

/// Newlines and backslashes would break the one-line-per-key format.
fn escape(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_roundtrip() {
        let path = PathBuf::from("/tmp/a b/中文 目录/x.txt");
        assert_eq!(unescape(&escape(&path)), path.to_string_lossy());
    }

    #[test]
    fn parse_values_are_clamped() {
        let text = "font_size=999\ntheme=light\ntab_width=0\nword_wrap=true\n";
        let mut settings = Settings::default();
        for line in text.lines() {
            let (key, value) = line.split_once('=').unwrap();
            match key {
                "theme" => settings.theme = ThemeKind::parse(value).unwrap_or(settings.theme),
                "font_size" => {
                    settings.font_size = value.parse::<f32>().unwrap().clamp(FONT_SIZE_MIN, FONT_SIZE_MAX)
                }
                "tab_width" => settings.tab_width = value.parse::<usize>().unwrap().clamp(1, 16),
                "word_wrap" => settings.word_wrap = value == "true",
                _ => {}
            }
        }
        assert_eq!(settings.font_size, FONT_SIZE_MAX);
        assert_eq!(settings.tab_width, 1);
        assert_eq!(settings.theme, ThemeKind::Light);
        assert!(settings.word_wrap);
    }
}
