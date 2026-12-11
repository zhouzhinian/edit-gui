//! Plain-text search and replace.
//!
//! Matches are reported as byte ranges into the original string, which is what
//! the highlighter and the text widget work with. Searches are case-sensitive by
//! default only when the user asks for it; the Unicode path compares lowercased
//! characters and keeps the byte offsets of the haystack.

use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FindOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
}

impl Default for FindOptions {
    fn default() -> Self {
        Self {
            case_sensitive: false,
            whole_word: false,
        }
    }
}

pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// All non-overlapping matches, sorted by start offset.
pub fn find_all(hay: &str, needle: &str, opts: FindOptions) -> Vec<Range<usize>> {
    if needle.is_empty() || hay.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();

    if opts.case_sensitive {
        for (start, _) in hay.match_indices(needle) {
            let end = start + needle.len();
            if !opts.whole_word || is_whole_word(hay, start, end) {
                out.push(start..end);
            }
        }
        return out;
    }

    // Case-insensitive: walk the haystack by chars so byte offsets stay correct
    // even for multi-byte characters.
    let hay_chars: Vec<char> = hay.chars().collect();
    let byte_of: Vec<usize> = hay.char_indices().map(|(b, _)| b).collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    let n = needle_chars.len();
    let mut i = 0;
    while i + n <= hay_chars.len() {
        if chars_match(&hay_chars[i..i + n], &needle_chars) {
            let start = byte_of[i];
            let end = if i + n < byte_of.len() {
                byte_of[i + n]
            } else {
                hay.len()
            };
            if !opts.whole_word || is_whole_word(hay, start, end) {
                out.push(start..end);
                i += n;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn chars_match(a: &[char], b: &[char]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| char_eq(*x, *y, false))
}

fn char_eq(a: char, b: char, case_sensitive: bool) -> bool {
    if case_sensitive {
        return a == b;
    }
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(&b)
    } else {
        a.to_lowercase().eq(b.to_lowercase())
    }
}

fn is_whole_word(hay: &str, start: usize, end: usize) -> bool {
    let before = hay[..start].chars().next_back();
    let after = hay[end..].chars().next();
    !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
}

/// Which match the "next"/"previous" command should jump to.
///
/// `cursor` is a byte offset. When there is no match after/before the cursor we
/// wrap around, which is what users expect from Ctrl+F / F3.
pub fn step(matches: &[Range<usize>], cursor: usize, forward: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if forward {
        let next = matches.iter().position(|m| m.start > cursor);
        Some(next.unwrap_or(0))
    } else {
        let prev = matches.iter().rposition(|m| m.start < cursor);
        Some(prev.unwrap_or(matches.len() - 1))
    }
}

/// Replace every match. Returns the new text and how many replacements were made.
pub fn replace_all(
    text: &str,
    needle: &str,
    replacement: &str,
    opts: FindOptions,
) -> (String, usize) {
    let matches = find_all(text, needle, opts);
    if matches.is_empty() {
        return (text.to_owned(), 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in &matches {
        out.push_str(&text[last..m.start]);
        out.push_str(replacement);
        last = m.end;
    }
    out.push_str(&text[last..]);
    (out, matches.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(hay: &str, needle: &str) -> Vec<(usize, usize)> {
        find_all(hay, needle, FindOptions::default())
            .into_iter()
            .map(|r| (r.start, r.end))
            .collect()
    }

    #[test]
    fn case_insensitive_by_default() {
        assert_eq!(ranges("Hello hello HELLO", "hello"), [(0, 5), (6, 11), (12, 17)]);
    }

    #[test]
    fn case_sensitive_only_when_asked() {
        let found = find_all(
            "Hello hello",
            "hello",
            FindOptions {
                case_sensitive: true,
                whole_word: false,
            },
        );
        assert_eq!(found, vec![6..11]);
    }

    #[test]
    fn whole_word_respects_identifiers() {
        let text = "foo foo_bar foo.bar (foo)";
        let found = find_all(
            text,
            "foo",
            FindOptions {
                case_sensitive: true,
                whole_word: true,
            },
        );
        assert_eq!(found.len(), 3);
        assert_eq!(&text[found[0].clone()], "foo");
        assert_eq!(&text[found[1].clone()], "foo");
        assert_eq!(&text[found[2].clone()], "foo");
    }

    #[test]
    fn non_ascii_offsets_are_bytes() {
        let text = "中文测试 中";
        let found = find_all(text, "中", FindOptions::default());
        assert_eq!(found, vec![0..3, 13..16]);
        assert_eq!(&text[13..16], "中");
    }

    #[test]
    fn unicode_case_insensitive() {
        let text = "Ärger ärger";
        let found = find_all(text, "ÄRGER", FindOptions::default());
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn step_wraps_around() {
        let matches = find_all("a a a", "a", FindOptions::default());
        assert_eq!(step(&matches, 0, true), Some(1));
        assert_eq!(step(&matches, usize::MAX, true), Some(0));
        assert_eq!(step(&matches, 0, false), Some(2));
        assert_eq!(step(&matches, usize::MAX, false), Some(2));
    }

    #[test]
    fn replace_all_counts() {
        let (text, n) = replace_all("one two one", "one", "1", FindOptions::default());
        assert_eq!(text, "1 two 1");
        assert_eq!(n, 2);
    }

    #[test]
    fn empty_needle_matches_nothing() {
        assert!(find_all("abc", "", FindOptions::default()).is_empty());
    }
}
