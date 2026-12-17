//! A small, dependency-free syntax highlighter.
//!
//! It is a single-pass scanner over the whole buffer: fast enough to re-run on
//! every keystroke for files of a few hundred kilobytes, and it understands
//! block comments and multi-line strings because it keeps state across lines.
//! The result is a list of non-overlapping [`Span`]s which
//! [`layout_job`] turns into the [`LayoutJob`] that `egui::TextEdit` renders.

use std::ops::Range;
use std::path::Path;

use eframe::egui::Color32;
use eframe::egui::FontId;
use eframe::egui::text::{ByteIndex, LayoutJob, LayoutSection, TextFormat, TextWrapping};

use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    PlainText,
    Rust,
    Python,
    JavaScript,
    TypeScript,
    Json,
    Toml,
    Yaml,
    Markdown,
    C,
    Cpp,
    CSharp,
    Go,
    Java,
    Shell,
    Sql,
    Lua,
    Html,
    Css,
    Ini,
    Kdl,
    Nix,
}

impl Language {
    pub fn from_path(path: &Path) -> Self {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        match name.as_str() {
            "cargo.toml" | "cargo.lock" | "pyproject.toml" | "rust-toolchain.toml" => {
                return Language::Toml;
            }
            "flake.lock" | "package-lock.lock" => return Language::Json,
            "makefile" | "gnumakefile" | "dockerfile" | "containerfile" | "license" | "readme"
            | ".gitignore" | ".dockerignore" | ".gitattributes" => return Language::PlainText,
            // Dotfiles have no extension, so `.bashrc` would otherwise be plain text.
            ".bashrc" | ".bash_profile" | ".bash_login" | ".bash_aliases" | ".bash_logout"
            | ".profile" | ".zshrc" | ".zprofile" | ".zshenv" | ".zlogin" | ".zlogout"
            | ".kshrc" | ".mkshrc" | ".envrc" | ".xinitrc" | ".xprofile" | ".xsession"
            | "pkgbuild" | "apkbuild" => return Language::Shell,
            ".gitconfig" | ".npmrc" | ".yarnrc" | ".editorconfig" | ".flake8" | ".inputrc"
            | "setup.cfg" | "tox.ini" | "pytest.ini" | "mypy.ini" => return Language::Ini,
            _ => {}
        }

        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();

        match ext.as_str() {
            "rs" => Language::Rust,
            "py" | "pyi" | "pyw" => Language::Python,
            "js" | "mjs" | "cjs" | "jsx" => Language::JavaScript,
            "ts" | "mts" | "cts" | "tsx" => Language::TypeScript,
            "json" | "jsonc" | "json5" => Language::Json,
            "toml" => Language::Toml,
            "yaml" | "yml" => Language::Yaml,
            "md" | "markdown" | "mdx" => Language::Markdown,
            "c" | "h" => Language::C,
            "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" | "ino" => Language::Cpp,
            "cs" => Language::CSharp,
            "go" => Language::Go,
            "java" | "kt" | "kts" => Language::Java,
            "sh" | "bash" | "zsh" | "fish" | "env" => Language::Shell,
            "sql" => Language::Sql,
            "lua" => Language::Lua,
            "html" | "htm" | "xml" | "svg" | "vue" | "svelte" => Language::Html,
            "css" | "scss" | "sass" | "less" => Language::Css,
            "ini" | "conf" | "cfg" | "properties" | "editorconfig" => Language::Ini,
            "kdl" => Language::Kdl,
            "nix" => Language::Nix,
            _ => Language::PlainText,
        }
    }

    /// Pick a language for a buffer: file name first, then the `#!` line.
    ///
    /// Extension-less scripts (`.bashrc`, `configure`, a random `run` file) are
    /// common enough that guessing from the shebang is worth it.
    pub fn detect(path: Option<&Path>, text: &str) -> Self {
        let by_name = path.map(Language::from_path).unwrap_or(Language::PlainText);
        if by_name != Language::PlainText {
            return by_name;
        }
        shebang_language(text).unwrap_or(Language::PlainText)
    }

    pub fn name(self) -> &'static str {
        match self {
            Language::PlainText => "纯文本",
            Language::Rust => "Rust",
            Language::Python => "Python",
            Language::JavaScript => "JavaScript",
            Language::TypeScript => "TypeScript",
            Language::Json => "JSON",
            Language::Toml => "TOML",
            Language::Yaml => "YAML",
            Language::Markdown => "Markdown",
            Language::C => "C",
            Language::Cpp => "C++",
            Language::CSharp => "C#",
            Language::Go => "Go",
            Language::Java => "Java",
            Language::Shell => "Shell",
            Language::Sql => "SQL",
            Language::Lua => "Lua",
            Language::Html => "HTML",
            Language::Css => "CSS",
            Language::Ini => "INI",
            Language::Kdl => "KDL",
            Language::Nix => "Nix",
        }
    }

    fn rules(self) -> Rules {
        match self {
            Language::PlainText => Rules::empty(),
            Language::Rust => Rules {
                line_comments: &["//"],
                block_comment: Some(("/*", "*/")),
                quotes: &['"'],
                triple_quotes: false,
                rust_macros: true,
                json_keys: false,
                key_before: &[],
                section_headers: false,
                case_insensitive_keywords: false,
            },
            Language::C => Rules::c_like(&["//"]),
            Language::Cpp => Rules::c_like(&["//"]),
            Language::CSharp => Rules::c_like(&["//"]),
            Language::Go => Rules::c_like(&["//"]),
            Language::Java => Rules::c_like(&["//"]),
            Language::JavaScript | Language::TypeScript => Rules {
                quotes: &['"', '\'', '`'],
                ..Rules::c_like(&["//"])
            },
            Language::Python => Rules {
                line_comments: &["#"],
                block_comment: None,
                quotes: &['"', '\''],
                triple_quotes: true,
                rust_macros: false,
                json_keys: false,
                key_before: &[],
                section_headers: false,
                case_insensitive_keywords: false,
            },
            Language::Shell => Rules {
                line_comments: &["#"],
                block_comment: None,
                quotes: &['"', '\''],
                triple_quotes: false,
                rust_macros: false,
                json_keys: false,
                key_before: &[],
                section_headers: false,
                case_insensitive_keywords: false,
            },
            Language::Sql => Rules {
                line_comments: &["--"],
                block_comment: Some(("/*", "*/")),
                quotes: &['\'', '"'],
                triple_quotes: false,
                rust_macros: false,
                json_keys: false,
                key_before: &[],
                section_headers: false,
                case_insensitive_keywords: true,
            },
            Language::Lua => Rules {
                line_comments: &["--"],
                block_comment: Some(("--[[", "]]")),
                quotes: &['"', '\''],
                triple_quotes: false,
                rust_macros: false,
                json_keys: false,
                key_before: &[],
                section_headers: false,
                case_insensitive_keywords: false,
            },
            Language::Json => Rules {
                quotes: &['"'],
                json_keys: true,
                ..Rules::empty()
            },
            Language::Toml => Rules {
                line_comments: &["#"],
                quotes: &['"', '\''],
                key_before: &['='],
                section_headers: true,
                ..Rules::plain()
            },
            Language::Yaml => Rules {
                line_comments: &["#"],
                quotes: &['"', '\''],
                key_before: &[':'],
                ..Rules::plain()
            },
            Language::Ini => Rules {
                line_comments: &[";", "#"],
                quotes: &['"', '\''],
                key_before: &['=', ':'],
                section_headers: true,
                ..Rules::plain()
            },
            Language::Css => Rules {
                block_comment: Some(("/*", "*/")),
                quotes: &['"', '\''],
                key_before: &[':'],
                ..Rules::plain()
            },
            Language::Kdl => Rules {
                line_comments: &["//"],
                block_comment: Some(("/*", "*/")),
                quotes: &['"'],
                ..Rules::plain()
            },
            Language::Nix => Rules {
                line_comments: &["#"],
                block_comment: Some(("/*", "*/")),
                quotes: &['"'],
                ..Rules::plain()
            },
            Language::Markdown => Rules::plain(),
            Language::Html => Rules {
                line_comments: &[],
                block_comment: Some(("<!--", "-->")),
                quotes: &['"', '\''],
                ..Rules::plain()
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Keyword,
    TypeName,
    Str,
    Number,
    Comment,
    Function,
    Macro,
    Attribute,
    Operator,
    Heading,
    Link,
    Emphasis,
    Key,
    Tag,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub kind: TokenKind,
}

#[derive(Clone, Copy)]
struct Rules {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [char],
    triple_quotes: bool,
    rust_macros: bool,
    json_keys: bool,
    key_before: &'static [char],
    section_headers: bool,
    case_insensitive_keywords: bool,
}

impl Rules {
    const fn empty() -> Self {
        Self {
            line_comments: &[],
            block_comment: None,
            quotes: &[],
            triple_quotes: false,
            rust_macros: false,
            json_keys: false,
            key_before: &[],
            section_headers: false,
            case_insensitive_keywords: false,
        }
    }

    const fn plain() -> Self {
        Self::empty()
    }

    const fn c_like(line_comments: &'static [&'static str]) -> Self {
        Self {
            line_comments,
            block_comment: Some(("/*", "*/")),
            quotes: &['"', '\''],
            ..Self::empty()
        }
    }
}

/// Highlight `text`, preferring the tree-sitter grammar when one is bundled.
pub fn tokenize(text: &str, lang: Language) -> Vec<Span> {
    if let Some(spans) = crate::treesitter::highlight(text, lang) {
        return spans;
    }
    lex_tokens(text, lang)
}

/// The built-in line-oriented lexer, used for languages without a grammar and
/// as a fallback when tree-sitter cannot parse the buffer.
pub(crate) fn lex_tokens(text: &str, lang: Language) -> Vec<Span> {
    let mut out = Vec::new();
    if text.is_empty() {
        return out;
    }
    match lang {
        Language::PlainText => {}
        Language::Markdown => scan_markdown(text, &mut out),
        Language::Html => scan_html(text, &mut out),
        _ => scan_generic(text, lang, &lang.rules(), &mut out),
    }
    out
}

fn push(out: &mut Vec<Span>, range: Range<usize>, kind: TokenKind) {
    if range.start >= range.end {
        return;
    }
    if let Some(last) = out.last_mut()
        && last.kind == kind
        && last.range.end == range.start
    {
        last.range.end = range.end;
        return;
    }
    out.push(Span { range, kind });
}

fn line_end(src: &str, from: usize) -> usize {
    match src[from..].find('\n') {
        Some(i) => from + i,
        None => src.len(),
    }
}

fn next_non_space(src: &str, mut i: usize) -> usize {
    while i < src.len() {
        let c = src.as_bytes()[i];
        if c == b' ' || c == b'\t' || c == b'\r' {
            i += 1;
        } else {
            break;
        }
    }
    i
}

fn starts_with_at(src: &str, at: usize, pat: &str) -> bool {
    src[at..].starts_with(pat)
}

/// Scan a quoted string starting at `start` (which points at the quote).
/// Returns the end offset, past the closing quote when there is one.
fn scan_string(src: &str, start: usize, quote: char, allow_newline: bool) -> usize {
    let bytes = src.as_bytes();
    let mut i = start + quote.len_utf8();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' {
            i += 2;
            continue;
        }
        if b == b'\n' && !allow_newline {
            return i;
        }
        if src[i..].starts_with(quote) {
            return i + quote.len_utf8();
        }
        i += utf8_len(b);
    }
    src.len()
}

fn utf8_len(b: u8) -> usize {
    if b < 0x80 {
        1
    } else if b >> 5 == 0b110 {
        2
    } else if b >> 4 == 0b1110 {
        3
    } else {
        4
    }
}

fn scan_generic(src: &str, lang: Language, rules: &Rules, out: &mut Vec<Span>) {
    let bytes = src.as_bytes();
    let mut i = 0;
    // Does the current line already contain something else than indentation?
    let mut line_has_code = false;

    while i < bytes.len() {
        let b = bytes[i];

        if b == b'\n' {
            line_has_code = false;
            i += 1;
            continue;
        }
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            continue;
        }

        // Line comments.
        if rules.line_comments.iter().any(|p| starts_with_at(src, i, p)) {
            let end = line_end(src, i);
            push(out, i..end, TokenKind::Comment);
            i = end;
            continue;
        }

        // Block comments.
        if let Some((open, close)) = rules.block_comment
            && starts_with_at(src, i, open)
        {
            let end = src[i + open.len()..]
                .find(close)
                .map(|p| i + open.len() + p + close.len())
                .unwrap_or(src.len());
            push(out, i..end, TokenKind::Comment);
            i = end;
            continue;
        }

        // Section headers such as `[package]` in TOML/INI.
        if rules.section_headers && b == b'[' && !line_has_code {
            let end = src[i..]
                .find(']')
                .map(|p| i + p + 1)
                .unwrap_or_else(|| line_end(src, i));
            push(out, i..end, TokenKind::Heading);
            i = end;
            line_has_code = true;
            continue;
        }

        // Rust attributes: `#[derive(...)]` / `#![allow(...)]`.
        if lang == Language::Rust && b == b'#' {
            let attribute = starts_with_at(src, i, "#[") || starts_with_at(src, i, "#!");
            if attribute {
                let mut depth = 0i32;
                let mut j = i;
                while j < bytes.len() {
                    match bytes[j] {
                        b'[' => depth += 1,
                        b']' => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        b'\n' => break,
                        _ => {}
                    }
                    j += 1;
                }
                push(out, i..j, TokenKind::Attribute);
                i = j;
                line_has_code = true;
                continue;
            }
        }

        // Strings, including Python's triple-quoted ones.
        if let Some(&quote) = rules.quotes.iter().find(|q| src[i..].starts_with(**q)) {
            if rules.triple_quotes {
                let triple: String = std::iter::repeat_n(quote, 3).collect();
                if starts_with_at(src, i, &triple) {
                    let end = src[i + triple.len()..]
                        .find(&triple)
                        .map(|p| i + triple.len() + p + triple.len())
                        .unwrap_or(src.len());
                    push(out, i..end, TokenKind::Str);
                    i = end;
                    line_has_code = true;
                    continue;
                }
            }
            let allow_newline = quote == '`';
            let end = scan_string(src, i, quote, allow_newline);
            // In JSON (and friends) a string followed by `:` is an object key.
            let kind = if rules.json_keys && src[next_non_space(src, end)..].starts_with(':') {
                TokenKind::Key
            } else {
                TokenKind::Str
            };
            push(out, i..end, kind);
            i = end;
            line_has_code = true;
            continue;
        }

        // Numbers.
        if b.is_ascii_digit() {
            let mut j = i;
            let mut prev = b'0';
            while j < bytes.len() {
                let c = bytes[j];
                let keep = c.is_ascii_alphanumeric()
                    || c == b'_'
                    || c == b'.'
                    || ((c == b'+' || c == b'-') && (prev == b'e' || prev == b'E'));
                if !keep {
                    break;
                }
                prev = c;
                j += 1;
            }
            push(out, i..j, TokenKind::Number);
            i = j;
            line_has_code = true;
            continue;
        }

        // Identifiers / keywords / function names.
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let start = i;
            let mut j = i;
            while j < bytes.len() {
                let c = bytes[j];
                if c.is_ascii_alphanumeric() || c == b'_' || c == b'$' {
                    j += 1;
                } else {
                    break;
                }
            }
            let word = &src[start..j];

            // Rust raw strings: r"..." / r#"..."# / br#"..."#
            if lang == Language::Rust
                && matches!(word, "r" | "br" | "cr")
                && let Some(end) = scan_raw_string(src, j)
            {
                push(out, start..end, TokenKind::Str);
                i = end;
                line_has_code = true;
                continue;
            }

            let after = next_non_space(src, j);
            let next_char = src[after..].chars().next();

            if rules.rust_macros && next_char == Some('!') {
                push(out, start..after + 1, TokenKind::Macro);
                i = after + 1;
                line_has_code = true;
                continue;
            }

            let key_value = !line_has_code
                && !rules.key_before.is_empty()
                && next_char.is_some_and(|c| rules.key_before.contains(&c));
            let lookup = if rules.case_insensitive_keywords {
                word.to_ascii_uppercase()
            } else {
                word.to_string()
            };
            let lookup = lookup.as_str();
            let kind = if key_value {
                Some(TokenKind::Key)
            } else if is_keyword(lang, lookup) {
                Some(TokenKind::Keyword)
            } else if is_type(lang, lookup) {
                Some(TokenKind::TypeName)
            } else if next_char == Some('(') {
                Some(TokenKind::Function)
            } else {
                None
            };
            if let Some(kind) = kind {
                push(out, start..j, kind);
            }
            i = j;
            line_has_code = true;
            continue;
        }

        // Character literals (C-like) — but not Rust lifetimes like `'a`.
        if b == b'\''
            && rules.quotes.contains(&'\'')
            && lang != Language::Rust
        {
            let end = scan_string(src, i, '\'', false);
            push(out, i..end, TokenKind::Str);
            i = end;
            line_has_code = true;
            continue;
        }

        // Operators.
        if b"=+-*/%<>!&|^~?".contains(&b) {
            let mut j = i;
            while j < bytes.len() && b"=+-*/%<>!&|^~?".contains(&bytes[j]) {
                j += 1;
            }
            push(out, i..j, TokenKind::Operator);
            i = j;
            line_has_code = true;
            continue;
        }

        i += utf8_len(b);
    }
}

fn scan_raw_string(src: &str, mut i: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut hashes = 0;
    while i < bytes.len() && bytes[i] == b'#' {
        hashes += 1;
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'"' {
        return None;
    }
    i += 1;
    let closing = format!("\"{}", "#".repeat(hashes));
    let end = src[i..].find(&closing)?;
    Some(i + end + closing.len())
}

/// Language hinted by a `#!/usr/bin/env <interpreter>` first line.
fn shebang_language(text: &str) -> Option<Language> {
    let first = text.lines().next()?.trim_end();
    let rest = first.strip_prefix("#!")?.trim();
    let mut words = rest.split_whitespace();
    let mut program = words.next()?.rsplit('/').next()?;
    if program == "env" {
        program = words
            .find(|word| !word.starts_with('-') && !word.contains('='))?
            .rsplit('/')
            .next()?;
    }
    Some(if program.starts_with("python") {
        Language::Python
    } else if program.starts_with("node") || matches!(program, "deno" | "bun") {
        Language::JavaScript
    } else if program.starts_with("lua") {
        Language::Lua
    } else if matches!(
        program,
        "sh" | "bash" | "zsh" | "ksh" | "mksh" | "dash" | "ash" | "fish"
    ) {
        Language::Shell
    } else {
        return None;
    })
}

/// Keyword lookup. Kept as plain slices for zero setup cost.
pub(crate) fn is_keyword(lang: Language, word: &str) -> bool {
    let table: &[&str] = match lang {
        Language::Rust => &[
            "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
            "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod",
            "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super",
            "trait", "true", "type", "union", "unsafe", "use", "where", "while", "yield",
        ],
        Language::Python => &[
            "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del",
            "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import",
            "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return",
            "True", "try", "while", "with", "yield",
        ],
        Language::JavaScript | Language::TypeScript => &[
            "as", "async", "await", "break", "case", "catch", "class", "const", "continue",
            "debugger", "default", "delete", "do", "else", "export", "extends", "false", "finally",
            "for", "from", "function", "get", "if", "import", "in", "instanceof", "let", "new",
            "null", "of", "return", "set", "static", "super", "switch", "this", "throw", "true",
            "try", "typeof", "undefined", "var", "void", "while", "with", "yield",
        ],
        Language::Json => &["true", "false", "null"],
        Language::C => &[
            "auto", "break", "case", "char", "const", "continue", "default", "do", "double",
            "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long",
            "register", "restrict", "return", "short", "signed", "sizeof", "static", "struct",
            "switch", "typedef", "union", "unsigned", "void", "volatile", "while",
        ],
        Language::Cpp => &[
            "alignas", "auto", "bool", "break", "case", "catch", "char", "class", "const",
            "constexpr", "continue", "default", "delete", "do", "double", "else", "enum",
            "explicit", "extern", "false", "float", "for", "friend", "if", "inline", "int",
            "mutable", "namespace", "new", "noexcept", "nullptr", "operator", "override",
            "private", "protected", "public", "return", "sizeof", "static", "struct", "switch",
            "template", "this", "throw", "true", "try", "typedef", "typename", "union", "using",
            "virtual", "void", "volatile", "while",
        ],
        Language::CSharp => &[
            "abstract", "as", "async", "await", "base", "bool", "break", "byte", "case", "catch",
            "char", "class", "const", "continue", "decimal", "default", "delegate", "do", "double",
            "else", "enum", "event", "explicit", "extern", "false", "finally", "float", "for",
            "foreach", "if", "implicit", "in", "int", "interface", "internal", "is", "lock",
            "long", "namespace", "new", "null", "object", "operator", "out", "override", "params",
            "private", "protected", "public", "readonly", "ref", "return", "sealed", "static",
            "string", "struct", "switch", "this", "throw", "true", "try", "typeof", "using",
            "var", "virtual", "void", "while",
        ],
        Language::Go => &[
            "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough",
            "false", "for", "func", "go", "goto", "if", "import", "interface", "map", "nil",
            "package", "range", "return", "select", "struct", "switch", "true", "type", "var",
        ],
        Language::Java => &[
            "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class",
            "const", "continue", "default", "do", "double", "else", "enum", "extends", "false",
            "final", "finally", "float", "for", "if", "implements", "import", "instanceof", "int",
            "interface", "long", "native", "new", "null", "package", "private", "protected",
            "public", "return", "short", "static", "strictfp", "super", "switch", "synchronized",
            "this", "throw", "throws", "transient", "true", "try", "var", "void", "volatile",
            "while",
        ],
        Language::Shell => &[
            "case", "do", "done", "elif", "else", "esac", "export", "fi", "for", "function", "if",
            "in", "local", "readonly", "return", "select", "shift", "source", "then", "until",
            "while",
        ],
        Language::Sql => &[
            "ALTER", "AND", "AS", "ASC", "BEGIN", "BETWEEN", "BY", "CASE", "COMMIT", "CREATE",
            "DEFAULT", "DELETE", "DESC", "DISTINCT", "DROP", "ELSE", "END", "EXISTS", "FROM",
            "GROUP", "HAVING", "IF", "IN", "INDEX", "INNER", "INSERT", "INTO", "IS", "JOIN",
            "KEY", "LEFT", "LIKE", "LIMIT", "NOT", "NULL", "OFFSET", "ON", "OR", "ORDER",
            "OUTER", "PRIMARY", "REFERENCES", "RIGHT", "ROLLBACK", "SELECT", "SET", "TABLE",
            "THEN", "UNION", "UNIQUE", "UPDATE", "VALUES", "WHEN", "WHERE",
        ],
        Language::Lua => &[
            "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto",
            "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until",
            "while",
        ],
        Language::Kdl => &["true", "false", "null"],
        Language::Nix => &[
            "and", "assert", "else", "false", "if", "import", "in", "inherit", "let", "not", "null",
            "or", "rec", "then", "true", "with",
        ],
        Language::Css => &[],
        Language::Html => &[],
        Language::Toml | Language::Yaml | Language::Ini | Language::Markdown | Language::PlainText => {
            &["true", "false", "null"]
        }
    };
    table.contains(&word)
}

pub(crate) fn is_type(lang: Language, word: &str) -> bool {
    let table: &[&str] = match lang {
        Language::Rust => &[
            "bool", "char", "f32", "f64", "i128", "i16", "i32", "i64", "i8", "isize", "str",
            "u128", "u16", "u32", "u64", "u8", "usize", "String", "Vec", "Option", "Result", "Box",
            "Rc", "Arc", "Cow", "HashMap", "HashSet", "BTreeMap", "PathBuf", "Path", "Self",
        ],
        Language::C => &[
            "bool", "char", "double", "float", "int", "int16_t", "int32_t", "int64_t", "int8_t",
            "long", "short", "size_t", "uint16_t", "uint32_t", "uint64_t", "uint8_t", "void",
        ],
        Language::Cpp => &[
            "auto", "bool", "char", "double", "float", "int", "long", "short", "size_t", "string",
            "uint32_t", "uint64_t", "uint8_t", "void", "wchar_t",
        ],
        Language::CSharp => &[
            "bool", "byte", "char", "decimal", "double", "float", "int", "long", "object",
            "sbyte", "short", "string", "uint", "ulong", "ushort", "void",
        ],
        Language::Go => &[
            "bool", "byte", "complex64", "complex128", "error", "float32", "float64", "int",
            "int8", "int16", "int32", "int64", "rune", "string", "uint", "uint8", "uint16",
            "uint32", "uint64", "uintptr",
        ],
        Language::Java => &[
            "boolean", "byte", "char", "double", "float", "int", "long", "short", "String", "Object",
        ],
        Language::TypeScript => &[
            "any", "bigint", "boolean", "never", "number", "object", "string", "symbol", "unknown",
            "void",
        ],
        Language::Python => &["bool", "bytes", "dict", "float", "int", "list", "set", "str", "tuple"],
        _ => &[],
    };
    table.contains(&word)
}

// ---------------------------------------------------------------------------
// Markdown
// ---------------------------------------------------------------------------

fn scan_markdown(src: &str, out: &mut Vec<Span>) {
    let mut i = 0;
    let mut in_fence: Option<String> = None;

    while i < src.len() {
        let end = line_end(src, i);
        let line = &src[i..end];

        if let Some(fence) = in_fence.clone() {
            if line.trim_start().starts_with(&fence) {
                push(out, i..end, TokenKind::Comment);
                in_fence = None;
            } else {
                push(out, i..end, TokenKind::Str);
            }
            i = end + 1;
            continue;
        }

        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();

        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            let fence: String = trimmed.chars().take(3).collect();
            push(out, i + indent..i + line.len(), TokenKind::Comment);
            in_fence = Some(fence);
            i = end + 1;
            continue;
        }

        // ATX headings.
        if trimmed.starts_with('#') {
            let hashes = trimmed.chars().take_while(|c| *c == '#').count();
            if hashes <= 6 && trimmed[hashes..].starts_with(' ') {
                push(out, i + indent..end, TokenKind::Heading);
                i = end + 1;
                continue;
            }
        }

        // Setext underline (=== or ---).
        if !trimmed.is_empty()
            && (trimmed.chars().all(|c| c == '=') || trimmed.chars().all(|c| c == '-'))
            && trimmed.len() >= 3
        {
            push(out, i + indent..end, TokenKind::Heading);
            i = end + 1;
            continue;
        }

        // Block quotes and list markers.
        if trimmed.starts_with('>') {
            push(out, i + indent..i + indent + 1, TokenKind::Emphasis);
        } else if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ")
        {
            push(out, i + indent..i + indent + 1, TokenKind::Operator);
        } else if let Some(dot) = trimmed.find(". ")
            && dot > 0
            && trimmed[..dot].chars().all(|c| c.is_ascii_digit())
        {
            push(out, i + indent..i + indent + dot + 1, TokenKind::Operator);
        }

        scan_markdown_inline(src, i, end, out);
        i = end + 1;
    }
}

fn scan_markdown_inline(src: &str, start: usize, end: usize, out: &mut Vec<Span>) {
    let mut i = start;
    while i < end {
        let rest = &src[i..end];
        let c = rest.chars().next().unwrap();
        match c {
            '`' => {
                if let Some(close) = rest[1..].find('`') {
                    let stop = i + 1 + close + 1;
                    push(out, i..stop, TokenKind::Str);
                    i = stop;
                } else {
                    i += 1;
                }
            }
            '[' => {
                if let Some(close) = rest.find(']') {
                    let after = i + close + 1;
                    if src[after..end].starts_with('(')
                        && let Some(paren) = src[after..end].find(')')
                    {
                        let stop = after + paren + 1;
                        push(out, i..stop, TokenKind::Link);
                        i = stop;
                        continue;
                    }
                }
                i += 1;
            }
            '*' => {
                let double = rest.starts_with("**");
                let marker = if double { "**" } else { "*" };
                if let Some(close) = rest[marker.len()..].find(marker) {
                    let stop = i + marker.len() + close + marker.len();
                    push(out, i..stop, TokenKind::Emphasis);
                    i = stop;
                } else {
                    i += 1;
                }
            }
            '_' => {
                let double = rest.starts_with("__");
                let marker = if double { "__" } else { "_" };
                if let Some(close) = rest[marker.len()..].find(marker) {
                    let stop = i + marker.len() + close + marker.len();
                    push(out, i..stop, TokenKind::Emphasis);
                    i = stop;
                } else {
                    i += 1;
                }
            }
            _ => i += c.len_utf8(),
        }
    }
}

// ---------------------------------------------------------------------------
// HTML
// ---------------------------------------------------------------------------

fn scan_html(src: &str, out: &mut Vec<Span>) {
    let mut i = 0;
    while i < src.len() {
        if starts_with_at(src, i, "<!--") {
            let end = src[i + 4..]
                .find("-->")
                .map(|p| i + 4 + p + 3)
                .unwrap_or(src.len());
            push(out, i..end, TokenKind::Comment);
            i = end;
            continue;
        }
        if src.as_bytes()[i] == b'<' {
            let mut j = i + 1;
            if j < src.len() && src.as_bytes()[j] == b'/' {
                j += 1;
            }
            let name_start = j;
            while j < src.len() && (src.as_bytes()[j].is_ascii_alphanumeric() || src.as_bytes()[j] == b'-')
            {
                j += 1;
            }
            if j == name_start {
                i += 1;
                continue;
            }
            push(out, i..j, TokenKind::Tag);

            // Attributes until the closing `>`.
            while j < src.len() && src.as_bytes()[j] != b'>' {
                let b = src.as_bytes()[j];
                if b == b'"' || b == b'\'' {
                    let quote = b as char;
                    let end = scan_string(src, j, quote, false);
                    push(out, j..end, TokenKind::Str);
                    j = end;
                } else if b.is_ascii_alphabetic() || b == b':' || b == b'-' || b == b'_' {
                    let start = j;
                    while j < src.len() {
                        let c = src.as_bytes()[j];
                        if c.is_ascii_alphanumeric() || c == b':' || c == b'-' || c == b'_' {
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    push(out, start..j, TokenKind::Attribute);
                } else {
                    j += 1;
                }
            }
            if j < src.len() {
                push(out, j..j + 1, TokenKind::Tag);
                j += 1;
            }
            i = j;
            continue;
        }
        i += utf8_len(src.as_bytes()[i]);
    }
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

pub struct SearchMarks<'a> {
    pub matches: &'a [Range<usize>],
    /// Index of the match the user is standing on.
    pub active: Option<usize>,
}

pub fn token_color(kind: TokenKind, pal: &Palette) -> Color32 {
    match kind {
        TokenKind::Keyword => pal.syn_keyword,
        TokenKind::TypeName => pal.syn_type,
        TokenKind::Str => pal.syn_string,
        TokenKind::Number => pal.syn_number,
        TokenKind::Comment => pal.syn_comment,
        TokenKind::Function => pal.syn_function,
        TokenKind::Macro => pal.syn_macro,
        TokenKind::Attribute => pal.syn_attribute,
        TokenKind::Operator => pal.syn_operator,
        TokenKind::Heading => pal.syn_heading,
        TokenKind::Link => pal.syn_link,
        TokenKind::Emphasis => pal.text,
        TokenKind::Key => pal.syn_type,
        TokenKind::Tag => pal.syn_keyword,
    }
}

/// Build the [`LayoutJob`] for a buffer: syntax colours, search-highlight
/// backgrounds and a monospace font, wrapped at `wrap_width`.
#[allow(clippy::too_many_arguments)]
pub fn layout_job(
    text: &str,
    spans: &[Span],
    pal: &Palette,
    font: &FontId,
    wrap_width: f32,
    line_height: Option<f32>,
    search: Option<SearchMarks<'_>>,
    multi: &[Range<usize>],
) -> LayoutJob {
    let mut job = LayoutJob {
        text: text.to_owned(),
        ..Default::default()
    };
    job.wrap = TextWrapping {
        max_width: wrap_width,
        max_rows: usize::MAX,
        break_anywhere: false,
        overflow_character: None,
    };
    job.keep_trailing_whitespace = true;

    let format_for = |kind: Option<TokenKind>, background: Color32, italic: bool| {
        let mut format = TextFormat {
            font_id: font.clone(),
            color: kind.map_or(pal.text, |k| token_color(k, pal)),
            background,
            italics: italic,
            ..Default::default()
        };
        if let Some(height) = line_height {
            format.line_height = Some(height);
        }
        if background != Color32::TRANSPARENT {
            format.background_corner_radius = eframe::egui::CornerRadius::same(2);
            format.expand_bg = 1.0;
        }
        format
    };

    if text.is_empty() {
        job.sections.push(LayoutSection::new(
            ByteIndex(0)..ByteIndex(0),
            format_for(None, Color32::TRANSPARENT, false),
        ));
        return job;
    }

    // Collect every boundary where the style can change.
    let mut cuts: Vec<usize> = Vec::with_capacity(spans.len() * 2 + 8);
    cuts.push(0);
    cuts.push(text.len());
    for span in spans {
        cuts.push(span.range.start.min(text.len()));
        cuts.push(span.range.end.min(text.len()));
    }
    if let Some(search) = &search {
        for m in search.matches {
            cuts.push(m.start.min(text.len()));
            cuts.push(m.end.min(text.len()));
        }
    }
    for m in multi {
        cuts.push(m.start.min(text.len()));
        cuts.push(m.end.min(text.len()));
    }
    cuts.sort_unstable();
    cuts.dedup();

    let matches = search.as_ref().map(|s| s.matches).unwrap_or(&[]);
    let active = search.as_ref().and_then(|s| s.active);
    let mut match_index = 0usize;

    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        if start >= end {
            continue;
        }
        let kind = spans
            .iter()
            .find(|s| s.range.start <= start && start < s.range.end)
            .map(|s| s.kind);

        while match_index < matches.len() && matches[match_index].end <= start {
            match_index += 1;
        }
        let background = if match_index < matches.len()
            && matches[match_index].start <= start
            && start < matches[match_index].end
        {
            if active == Some(match_index) {
                pal.search_active_bg
            } else {
                pal.search_bg
            }
        } else if multi.iter().any(|r| r.start <= start && start < r.end) {
            pal.selection_bg
        } else {
            Color32::TRANSPARENT
        };

        let italic = matches!(kind, Some(TokenKind::Comment) | Some(TokenKind::Emphasis));
        job.sections.push(LayoutSection::new(
            ByteIndex(start)..ByteIndex(end),
            format_for(kind, background, italic),
        ));
    }

    if job.sections.is_empty() {
        job.sections.push(LayoutSection::new(
            ByteIndex(0)..ByteIndex(text.len()),
            format_for(None, Color32::TRANSPARENT, false),
        ));
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, lang: Language) -> Vec<(String, TokenKind)> {
        lex_tokens(text, lang)
            .into_iter()
            .map(|s| (text[s.range].to_owned(), s.kind))
            .collect()
    }

    #[test]
    fn rust_highlights_keywords_strings_comments() {
        let src = "// hi\nfn main() { let x = \"a\"; }";
        let found = kinds(src, Language::Rust);
        assert!(found.contains(&("// hi".to_owned(), TokenKind::Comment)));
        assert!(found.contains(&("fn".to_owned(), TokenKind::Keyword)));
        assert!(found.contains(&("main".to_owned(), TokenKind::Function)));
        assert!(found.contains(&("\"a\"".to_owned(), TokenKind::Str)));
    }

    #[test]
    fn rust_macros_and_attributes() {
        let found = kinds("#[derive(Debug)]\nfn f() { println!(\"x\"); }", Language::Rust);
        assert!(found.iter().any(|(t, k)| t == "#[derive(Debug)]" && *k == TokenKind::Attribute));
        assert!(found.iter().any(|(t, k)| t == "println!" && *k == TokenKind::Macro));
    }

    #[test]
    fn rust_raw_strings() {
        let found = kinds(r##"let s = r#"a "b" c"#;"##, Language::Rust);
        assert!(found.iter().any(|(t, k)| t == r##"r#"a "b" c"#"## && *k == TokenKind::Str));
    }

    #[test]
    fn python_triple_quoted_strings() {
        let found = kinds("x = \"\"\"line1\nline2\"\"\"\ny = 1", Language::Python);
        assert!(found.iter().any(|(t, k)| t.starts_with("\"\"\"line1") && *k == TokenKind::Str));
    }

    #[test]
    fn json_keys_and_values() {
        let found = kinds("{\"name\": \"edit\", \"n\": 3, \"ok\": true}", Language::Json);
        assert!(found.contains(&("\"name\"".to_owned(), TokenKind::Key)));
        assert!(found.contains(&("\"edit\"".to_owned(), TokenKind::Str)));
        assert!(found.contains(&("3".to_owned(), TokenKind::Number)));
        assert!(found.contains(&("true".to_owned(), TokenKind::Keyword)));
    }

    #[test]
    fn toml_sections_and_keys() {
        let found = kinds("[package]\nname = \"x\"\n", Language::Toml);
        assert!(found.contains(&("[package]".to_owned(), TokenKind::Heading)));
        assert!(found.contains(&("name".to_owned(), TokenKind::Key)));
    }

    #[test]
    fn yaml_keys() {
        let found = kinds("name: edit\nlist:\n  - a\n", Language::Yaml);
        assert!(found.contains(&("name".to_owned(), TokenKind::Key)));
    }

    #[test]
    fn markdown_headings_and_inline_code() {
        let found = kinds("# Title\n\nUse `cargo run` here.\n", Language::Markdown);
        assert!(found.contains(&("# Title".to_owned(), TokenKind::Heading)));
        assert!(found.contains(&("`cargo run`".to_owned(), TokenKind::Str)));
    }

    #[test]
    fn markdown_fenced_code_is_not_inline_scanned() {
        let found = kinds("```rust\nlet x = 1;\n```\n", Language::Markdown);
        assert!(found.iter().any(|(t, k)| t == "let x = 1;" && *k == TokenKind::Str));
    }

    #[test]
    fn spans_are_sorted_and_non_overlapping() {
        let src = "#[a]\nfn f<'a>(x: &'a str) -> \"s\" { 1 } // c\n";
        let spans = lex_tokens(src, Language::Rust);
        for pair in spans.windows(2) {
            assert!(pair[0].range.end <= pair[1].range.start, "{pair:?}");
        }
        assert!(spans.iter().all(|s| s.range.start < s.range.end && s.range.end <= src.len()));
    }

    #[test]
    fn sql_keywords_are_case_insensitive() {
        let found = kinds("select * FROM users", Language::Sql);
        assert!(found.contains(&("select".to_owned(), TokenKind::Keyword)));
        assert!(found.contains(&("FROM".to_owned(), TokenKind::Keyword)));
    }

    #[test]
    fn html_tags_and_attributes() {
        let found = kinds("<div class=\"x\">hi</div>", Language::Html);
        assert!(found.iter().any(|(t, k)| t == "<div" && *k == TokenKind::Tag));
        assert!(found.iter().any(|(t, k)| t == "class" && *k == TokenKind::Attribute));
    }

    #[test]
    fn unknown_extension_is_plain() {
        let lang = Language::from_path(Path::new("/tmp/file.zzz"));
        assert_eq!(lang, Language::PlainText);
        assert!(lex_tokens("hello world", lang).is_empty());
    }

    #[test]
    fn dotfiles_and_scripts_are_recognised() {
        for name in [".bashrc", ".zshrc", ".profile", ".bash_aliases", "PKGBUILD"] {
            assert_eq!(Language::from_path(Path::new(name)), Language::Shell, "{name}");
        }
        assert_eq!(Language::from_path(Path::new(".gitconfig")), Language::Ini);
        assert_eq!(Language::from_path(Path::new("flake.lock")), Language::Json);
    }

    #[test]
    fn shebang_detection() {
        assert_eq!(
            Language::detect(None, "#!/usr/bin/env python3\nprint(1)\n"),
            Language::Python
        );
        assert_eq!(
            Language::detect(Some(Path::new("script")), "#!/bin/bash\necho hi\n"),
            Language::Shell
        );
        assert_eq!(
            Language::detect(
                Some(Path::new("run")),
                "#!/usr/bin/env -S node --experimental-modules\n"
            ),
            Language::JavaScript
        );
        assert_eq!(
            Language::detect(Some(Path::new("x")), "#!/usr/bin/perl\nprint 1;\n"),
            Language::PlainText
        );
        // A known extension still wins over the shebang.
        assert_eq!(
            Language::detect(Some(Path::new("a.md")), "#!/bin/bash\n# title\n"),
            Language::Markdown
        );
        assert_eq!(Language::detect(None, "no shebang here"), Language::PlainText);
    }

    #[test]
    fn language_by_extension() {
        assert_eq!(Language::from_path(Path::new("a.rs")), Language::Rust);
        assert_eq!(Language::from_path(Path::new("a.RS")), Language::Rust);
        assert_eq!(Language::from_path(Path::new("Cargo.toml")), Language::Toml);
        assert_eq!(Language::from_path(Path::new("a.md")), Language::Markdown);
    }
}
