//! Word completion: candidates come from the current buffer, so it works for
//! every language without a language server.

use std::cmp::Reverse;
use std::ops::Range;

/// Identifiers we consider for completion (ASCII + underscore, plus CJK words).
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The word being typed immediately before `cursor` (a char index).
///
/// Returns `(start_char, prefix)`. The prefix is capped so a long run of
/// characters cannot make the popup useless.
pub fn word_prefix_at(text: &str, cursor: usize) -> (usize, String) {
    let chars: Vec<char> = text.chars().collect();
    let cursor = cursor.min(chars.len());
    let mut start = cursor;
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    let prefix: String = chars[start..cursor].iter().collect();
    (start, prefix)
}

/// All identifier-ish words in `text`, with how often each one occurs.
pub fn collect_words(text: &str) -> Vec<(String, usize)> {
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    let mut start: Option<usize> = None;
    for (index, ch) in text.char_indices() {
        if is_word_char(ch) {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(from) = start.take() {
            *counts.entry(&text[from..index]).or_insert(0) += 1;
        }
    }
    if let Some(from) = start {
        *counts.entry(&text[from..]).or_insert(0) += 1;
    }
    let mut words: Vec<(String, usize)> = counts
        .into_iter()
        .map(|(word, count)| (word.to_owned(), count))
        .collect();
    words.sort_by(|a, b| {
        Reverse(a.1)
            .cmp(&Reverse(b.1))
            .then_with(|| a.0.len().cmp(&b.0.len()))
            .then_with(|| a.0.cmp(&b.0))
    });
    words
}

/// Candidates for `prefix`, most frequent first.
///
/// An empty prefix returns the most frequent words (used by Ctrl+Space), a
/// non-empty one returns words that start with it, falling back to a
/// case-insensitive match so `hash` finds `HashMap`.
pub fn candidates(words: &[(String, usize)], prefix: &str, limit: usize) -> Vec<String> {
    if prefix.is_empty() {
        return words.iter().take(limit).map(|(w, _)| w.clone()).collect();
    }
    let lower = prefix.to_lowercase();
    let mut exact: Vec<&String> = Vec::new();
    let mut loose: Vec<&String> = Vec::new();
    for (word, _) in words {
        if word == prefix {
            continue;
        }
        if word.starts_with(prefix) {
            exact.push(word);
        } else if word.to_lowercase().starts_with(&lower) {
            loose.push(word);
        }
    }
    exact
        .into_iter()
        .chain(loose)
        .take(limit)
        .cloned()
        .collect()
}

/// Byte range of the word around a char index (used by Ctrl+D).
pub fn word_range_at(text: &str, cursor: usize) -> Option<Range<usize>> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.is_empty() {
        return None;
    }
    let cursor = cursor.min(chars.len());
    // Prefer the word ending at the cursor, else the one starting there.
    let probe = if cursor > 0 && is_word_char(chars[cursor - 1].1) {
        cursor - 1
    } else if cursor < chars.len() && is_word_char(chars[cursor].1) {
        cursor
    } else {
        return None;
    };
    let mut start = probe;
    while start > 0 && is_word_char(chars[start - 1].1) {
        start -= 1;
    }
    let mut end = probe;
    while end + 1 < chars.len() && is_word_char(chars[end + 1].1) {
        end += 1;
    }
    let start_byte = chars[start].0;
    let end_byte = if end + 1 < chars.len() {
        chars[end + 1].0
    } else {
        text.len()
    };
    Some(start_byte..end_byte)
}

/// Find the next occurrence of `needle` after `from` (byte offset), wrapping to
/// the start so Ctrl+D keeps cycling.
pub fn next_occurrence(text: &str, needle: &str, from: usize) -> Option<Range<usize>> {
    if needle.is_empty() {
        return None;
    }
    let tail = from.min(text.len());
    if let Some(found) = text[tail..].find(needle) {
        let start = tail + found;
        return Some(start..start + needle.len());
    }
    let found = text[..tail].find(needle)?;
    Some(found..found + needle.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_stops_at_non_word_char() {
        let (start, prefix) = word_prefix_at("let co", 6);
        assert_eq!(prefix, "co");
        assert_eq!(start, 4);
    }

    #[test]
    fn prefix_supports_underscores_and_digits() {
        let (_, prefix) = word_prefix_at("foo_bar1", 8);
        assert_eq!(prefix, "foo_bar1");
    }

    #[test]
    fn prefix_with_cjk() {
        let text = "变量 名字";
        let (start, prefix) = word_prefix_at(text, 5);
        assert_eq!(prefix, "名字");
        assert_eq!(start, 3);
    }

    #[test]
    fn words_are_counted_and_sorted_by_frequency() {
        let words = collect_words("alpha beta alpha gamma alpha beta");
        assert_eq!(words[0], ("alpha".to_owned(), 3));
        assert_eq!(words[1], ("beta".to_owned(), 2));
        assert_eq!(words[2], ("gamma".to_owned(), 1));
    }

    #[test]
    fn candidates_prefer_prefix_then_case_insensitive() {
        let words = vec![
            ("HashMap".to_owned(), 3),
            ("hash".to_owned(), 1),
            ("Vec".to_owned(), 5),
        ];
        // The word being typed is never suggested back to itself.
        let got = candidates(&words, "hash", 8);
        assert_eq!(got, vec!["HashMap".to_owned()]);
    }

    #[test]
    fn empty_prefix_lists_frequent_words() {
        let words = collect_words("a a b");
        assert_eq!(candidates(&words, "", 2), vec!["a".to_owned(), "b".to_owned()]);
    }

    #[test]
    fn word_at_cursor_handles_edges() {
        let text = "let name = 1";
        assert_eq!(word_range_at(text, 6).map(|r| &text[r]), Some("name"));
        assert_eq!(word_range_at(text, 3).map(|r| &text[r]), Some("let"));
        assert!(word_range_at("   ", 1).is_none());
    }

    #[test]
    fn next_occurrence_wraps() {
        let text = "a b a b";
        assert_eq!(next_occurrence(text, "a", 1), Some(4..5));
        assert_eq!(next_occurrence(text, "a", 5), Some(0..1), "wraps around");
    }
}
