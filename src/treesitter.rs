//! Tree-sitter based syntax highlighting.
//!
//! Tree-sitter gives us a real syntax tree (so nested strings, comments inside
//! expressions and multi-line constructs are exact), which is a big step up from
//! the line-oriented lexer in [`crate::syntax`]. Only some languages ship a
//! grammar here; the rest keep using the built-in lexer.
//!
//! Rather than depending on per-language highlight *queries* (one more thing to
//! maintain and version), we classify node kinds directly: node kinds are stable
//! per grammar and good enough for colouring.

use std::ops::Range;

use tree_sitter::{Language as TsLanguage, Node, Parser};

use crate::syntax::{Language, Span, TokenKind};

/// Languages that have a tree-sitter grammar bundled.
pub fn ts_language(lang: Language) -> Option<TsLanguage> {
    Some(match lang {
        Language::Rust => tree_sitter_rust::LANGUAGE.into(),
        Language::Python => tree_sitter_python::LANGUAGE.into(),
        Language::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
        Language::Json => tree_sitter_json::LANGUAGE.into(),
        Language::Toml => tree_sitter_toml_ng::LANGUAGE.into(),
        Language::C => tree_sitter_c::LANGUAGE.into(),
        Language::Go => tree_sitter_go::LANGUAGE.into(),
        Language::Kdl => tree_sitter_kdl::LANGUAGE.into(),
        Language::Nix => tree_sitter_nix::LANGUAGE.into(),
        _ => return None,
    })
}

/// Highlight `text`, or `None` when the language has no grammar (or parsing
/// failed) so the caller can fall back to the lexer.
pub fn highlight(text: &str, lang: Language) -> Option<Vec<Span>> {
    if text.is_empty() {
        return Some(Vec::new());
    }
    let language = ts_language(lang)?;
    let mut parser = Parser::new();
    parser.set_language(&language).ok()?;
    let tree = parser.parse(text, None)?;

    let mut raw = Vec::new();
    walk(tree.root_node(), text.as_bytes(), lang, &mut raw, 0);

    raw.sort_by_key(|span| span.range.start);
    // Keep the first span at each offset (parents push before recursing).
    let mut spans: Vec<Span> = Vec::with_capacity(raw.len());
    let mut cursor = 0usize;
    for span in raw {
        if span.range.start >= cursor {
            cursor = span.range.end;
            spans.push(span);
        }
    }
    Some(spans)
}

fn push(out: &mut Vec<Span>, range: Range<usize>, kind: TokenKind) {
    if range.start < range.end {
        out.push(Span { range, kind });
    }
}

fn walk(node: Node<'_>, src: &[u8], lang: Language, out: &mut Vec<Span>, depth: usize) {
    if depth > 200 {
        return;
    }
    let kind = node.kind();
    let range = node.byte_range();

    if kind.contains("comment") {
        // Some grammars (KDL) include the trailing newline in the comment node.
        let mut end = range.end;
        while end > range.start && matches!(src.get(end - 1), Some(b'\n') | Some(b'\r')) {
            end -= 1;
        }
        push(out, range.start..end, TokenKind::Comment);
        return;
    }
    if is_string_kind(kind) {
        push(out, range, TokenKind::Str);
        return;
    }

    let mut skip: Option<Range<usize>> = None;

    match lang {
        Language::Rust => {
            if matches!(kind, "attribute_item" | "inner_attribute_item") {
                push(out, range, TokenKind::Attribute);
                return;
            }
            if kind == "macro_invocation"
                && let Some(mac) = node.child(0)
            {
                push(out, mac.byte_range(), TokenKind::Macro);
                skip = Some(mac.byte_range());
            }
            if kind == "lifetime" {
                push(out, range, TokenKind::TypeName);
                return;
            }
        }
        Language::Toml => {
            if matches!(kind, "table" | "table_array_element")
                && let Some(end) = header_end(src, &node)
            {
                push(out, range.start..end, TokenKind::Heading);
                skip = Some(range.start..end);
            }
            if kind == "pair"
                && let Some(key) = node.child(0)
            {
                push(out, key.byte_range(), TokenKind::Key);
                skip = Some(key.byte_range());
            }
        }
        Language::Json => {
            if kind == "pair"
                && let Some(key) = node.child_by_field_name("key").or_else(|| node.child(0))
            {
                push(out, key.byte_range(), TokenKind::Key);
                skip = Some(key.byte_range());
            }
        }
        Language::C => {
            if kind.starts_with("preproc_") {
                push(out, range, TokenKind::Attribute);
                return;
            }
        }
        Language::Kdl => {
            // `#true` / `#false` / `#null` literals.
            if matches!(kind, "keyword" | "boolean" | "null") {
                push(out, range, TokenKind::Keyword);
                return;
            }
            // Type annotations such as `(u8)10`.
            if kind == "type" {
                push(out, range, TokenKind::TypeName);
                return;
            }
            // The first identifier of a node is its name; inside `prop` it is
            // the property key.
            if matches!(kind, "node" | "prop") {
                let mut cursor = node.walk();
                if let Some(name) = node.children(&mut cursor).find(|child| child.kind() == "identifier")
                {
                    let token = if kind == "node" {
                        TokenKind::Function
                    } else {
                        TokenKind::Key
                    };
                    push(out, name.byte_range(), token);
                    skip = Some(name.byte_range());
                }
            }
        }
        Language::Nix => {
            // Attribute paths are the "keys" of Nix (bindings and selections).
            if kind == "attrpath" {
                push(out, range, TokenKind::Key);
                return;
            }
            if matches!(kind, "path_expression" | "uri_expression") {
                push(out, range, TokenKind::Str);
                return;
            }
        }
        _ => {}
    }

    if let Some(name) = function_name(kind, &node, lang) {
        let name_range = name.byte_range();
        let token = if is_type_declaration(kind) {
            TokenKind::TypeName
        } else {
            TokenKind::Function
        };
        push(out, name_range.clone(), token);
        skip = Some(name_range);
    }

    if node.child_count() == 0 {
        if let Some(token) = classify_leaf(kind, &src[range.clone()], lang) {
            push(out, range, token);
        }
        return;
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if skip.as_ref() == Some(&child.byte_range()) {
            continue;
        }
        walk(child, src, lang, out, depth + 1);
    }
}

fn header_end(src: &[u8], node: &Node<'_>) -> Option<usize> {
    let start = node.byte_range().start;
    let end = node.byte_range().end.min(src.len());
    let slice = &src[start..end];
    let close = slice.iter().position(|b| *b == b']')?;
    Some(start + close + 1)
}

fn is_string_kind(kind: &str) -> bool {
    kind.contains("string")
        || kind == "char_literal"
        || kind == "character"
        || kind == "regex"
        || kind == "rune_literal"
        || kind == "template_string"
}

fn is_number_kind(kind: &str) -> bool {
    kind.contains("integer")
        || kind.contains("float")
        || kind == "number"
        || kind.contains("int_literal")
        || kind == "imaginary_literal"
}

fn is_type_kind(kind: &str, lang: Language) -> bool {
    match kind {
        "type_identifier" | "primitive_type" | "sized_type_specifier" | "qualified_type" => true,
        "type" => matches!(lang, Language::Go),
        _ => false,
    }
}

fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_definition"
            | "class_declaration"
            | "struct_item"
            | "enum_item"
            | "trait_item"
            | "type_item"
            | "interface_declaration"
    )
}

fn is_function_parent(kind: &str, lang: Language) -> bool {
    match lang {
        Language::Rust => matches!(kind, "function_item" | "function_signature_item"),
        Language::Python => matches!(kind, "function_definition" | "class_definition"),
        Language::JavaScript => matches!(
            kind,
            "function_declaration"
                | "function_expression"
                | "method_definition"
                | "class_declaration"
                | "generator_function_declaration"
                | "variable_declarator"
        ),
        Language::C => kind == "function_declarator",
        Language::Go => matches!(kind, "function_declaration" | "method_declaration"),
        _ => false,
    }
}

fn function_name<'tree>(kind: &str, node: &Node<'tree>, lang: Language) -> Option<Node<'tree>> {
    if !is_function_parent(kind, lang) {
        return None;
    }
    if let Some(name) = node.child_by_field_name("name") {
        return Some(name);
    }
    // C has no `name` field on its declarators: the first identifier child is it.
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if matches!(
            child.kind(),
            "identifier" | "type_identifier" | "field_identifier" | "property_identifier"
        ) {
            return Some(child);
        }
        if child.kind() == "variable_declarator" {
            continue;
        }
    }
    None
}

fn classify_leaf(kind: &str, text: &[u8], lang: Language) -> Option<TokenKind> {
    let text = std::str::from_utf8(text).ok()?;

    if is_number_kind(kind) {
        return Some(TokenKind::Number);
    }
    if is_type_kind(kind, lang) {
        return Some(TokenKind::TypeName);
    }
    if matches!(
        kind,
        "true" | "false" | "null" | "none" | "nil" | "boolean" | "boolean_literal"
    ) {
        return Some(TokenKind::Keyword);
    }
    if !text.is_empty() && text.chars().count() <= 16 {
        if crate::syntax::is_keyword(lang, text) || crate::syntax::is_type(lang, text) {
            return Some(if crate::syntax::is_type(lang, text) {
                TokenKind::TypeName
            } else {
                TokenKind::Keyword
            });
        }
    }
    if is_operator_text(text) {
        return Some(TokenKind::Operator);
    }
    None
}

fn is_operator_text(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 3
        && text
            .chars()
            .all(|c| "=+-*/%<>!&|^~?".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(src: &str, lang: Language) -> Vec<(String, TokenKind)> {
        highlight(src, lang)
            .expect("grammar available")
            .into_iter()
            .map(|span| (src[span.range].to_owned(), span.kind))
            .collect()
    }

    fn has(list: &[(String, TokenKind)], text: &str, kind: TokenKind) -> bool {
        list.iter().any(|(t, k)| t == text && *k == kind)
    }

    #[test]
    fn rust_keywords_strings_comments() {
        let list = spans("// hi\nfn main() { let s = \"a\"; }", Language::Rust);
        assert!(has(&list, "// hi", TokenKind::Comment));
        assert!(has(&list, "fn", TokenKind::Keyword));
        assert!(has(&list, "main", TokenKind::Function));
        assert!(has(&list, "\"a\"", TokenKind::Str));
        assert!(has(&list, "=", TokenKind::Operator));
    }

    #[test]
    fn rust_attributes_and_macros() {
        let list = spans("#[derive(Debug)]\nfn f() { println!(\"x\"); }", Language::Rust);
        assert!(has(&list, "#[derive(Debug)]", TokenKind::Attribute));
        assert!(has(&list, "println", TokenKind::Macro));
    }

    #[test]
    fn rust_strings_are_not_split_by_comments() {
        let list = spans("let url = \"http://example.com\";", Language::Rust);
        assert!(has(&list, "\"http://example.com\"", TokenKind::Str));
        assert!(!list.iter().any(|(t, k)| *k == TokenKind::Comment && t.contains("//")));
    }

    #[test]
    fn python_function_and_string() {
        let list = spans("def f(x):\n    return \"s\" + x\n", Language::Python);
        assert!(has(&list, "def", TokenKind::Keyword));
        assert!(has(&list, "f", TokenKind::Function));
        assert!(has(&list, "\"s\"", TokenKind::Str));
    }

    #[test]
    fn json_keys_and_values() {
        let list = spans("{\"name\": \"e\", \"n\": 3, \"ok\": true}", Language::Json);
        assert!(has(&list, "\"name\"", TokenKind::Key));
        assert!(has(&list, "\"e\"", TokenKind::Str));
        assert!(has(&list, "3", TokenKind::Number));
        assert!(has(&list, "true", TokenKind::Keyword));
    }

    #[test]
    fn toml_tables_and_keys() {
        let list = spans("[package]\nname = \"x\"\n", Language::Toml);
        assert!(has(&list, "[package]", TokenKind::Heading));
        assert!(has(&list, "name", TokenKind::Key));
    }

    #[test]
    fn c_function_and_types() {
        let list = spans("int add(int a) { return a; }", Language::C);
        assert!(has(&list, "int", TokenKind::TypeName));
        assert!(has(&list, "add", TokenKind::Function));
        assert!(has(&list, "return", TokenKind::Keyword));
    }

    #[test]
    fn go_function_and_keywords() {
        let list = spans("package main\nfunc add(a int) int { return a }", Language::Go);
        assert!(has(&list, "func", TokenKind::Keyword));
        assert!(has(&list, "add", TokenKind::Function));
        assert!(has(&list, "int", TokenKind::TypeName));
    }

    #[test]
    fn spans_are_sorted_and_disjoint() {
        let src = "// c\nfn f(x: &str) -> String { format!(\"{x}\") }";
        let list = highlight(src, Language::Rust).unwrap();
        for pair in list.windows(2) {
            assert!(
                pair[0].range.end <= pair[1].range.start,
                "overlap: {:?} then {:?}",
                pair[0],
                pair[1]
            );
        }
        assert!(list.iter().all(|s| s.range.end <= src.len()));
    }

    #[test]
    fn kdl_nodes_props_and_values() {
        let list = spans("server port=8080 { tls #true }
", Language::Kdl);
        assert!(has(&list, "server", TokenKind::Function));
        assert!(has(&list, "port", TokenKind::Key));
        assert!(has(&list, "8080", TokenKind::Number));
        assert!(has(&list, "#true", TokenKind::Keyword));
    }

    #[test]
    fn kdl_comments_and_strings() {
        let list = spans("// note\nname \"value\"\n/* block */\n", Language::Kdl);
        assert!(has(&list, "// note", TokenKind::Comment));
        assert!(has(&list, "\"value\"", TokenKind::Str));
        assert!(has(&list, "/* block */", TokenKind::Comment));
    }

    #[test]
    fn nix_bindings_keywords_and_strings() {
        let list = spans(
            "let\n  name = \"hello\";\n  count = 42;\n  ok = true;\nin name\n",
            Language::Nix,
        );
        assert!(has(&list, "name", TokenKind::Key));
        assert!(has(&list, "\"hello\"", TokenKind::Str));
        assert!(has(&list, "42", TokenKind::Number));
        assert!(has(&list, "let", TokenKind::Keyword));
        assert!(has(&list, "true", TokenKind::Keyword));
    }

    #[test]
    fn nix_paths_are_string_like() {
        let list = spans("{ src = ./dir/file; }", Language::Nix);
        assert!(has(&list, "./dir/file", TokenKind::Str));
        assert!(has(&list, "src", TokenKind::Key));
    }

    #[test]
    fn languages_without_grammar_fall_back() {
        assert!(highlight("fn main() {}", Language::Markdown).is_none());
        assert!(highlight("fn main() {}", Language::PlainText).is_none());
    }
}
