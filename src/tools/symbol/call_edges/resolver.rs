//! Tree-sitter call counting for the `references` completeness check
//! (`callers_check.rs`): which call nodes name a symbol, per language.

/// Parse `src` with the tree-sitter grammar for `language_id`.
///
/// Returns `None` if the language is not supported or the parse fails.
fn parse_ts_tree(src: &str, language_id: &str) -> Option<tree_sitter::Tree> {
    let lang = crate::ast::get_ts_language(language_id)?;
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&lang).ok()?;
    parser.parse(src, None)
}

/// Tree-sitter call-kind node names per language.
///
/// Returns an empty slice for languages we don't classify.
fn call_kinds_for(language_id: &str) -> &'static [&'static str] {
    match language_id {
        "rust" => &[
            "call_expression",
            "method_call_expression",
            "macro_invocation",
        ],
        "python" => &["call"],
        "typescript" | "javascript" | "tsx" | "jsx" => &["call_expression", "new_expression"],
        "kotlin" => &["call_expression"],
        "java" => &["method_invocation", "object_creation_expression"],
        _ => &[],
    }
}

/// Extract the callee identifier from a call-expression node.
///
/// Returns the rightmost / final segment of the call target:
/// - Rust: `b()` → `b`; `obj.m()` → `m`; `d::e()` → `e`; `m!(...)` → `m`.
/// - Python: `b()` → `b`; `o.c()` → `c`.
/// - TS/JS/TSX/JSX: `b()` → `b`; `o.c()` → `c`; `new D(...)` → `D`.
/// - Kotlin: `b()` → `b`; `o.c()` → `c`.
/// - Java: `b()` → `b`; `o.c()` → `c`; `new D(...)` → `D`.
fn callee_identifier(node: tree_sitter::Node<'_>, src: &str, language_id: &str) -> Option<String> {
    let src_bytes = src.as_bytes();
    let text = |n: tree_sitter::Node<'_>| n.utf8_text(src_bytes).ok().map(str::to_owned);

    // Walk a "scoped"/"path"/"member"/"navigation" expression down to its
    // rightmost identifier-like child.
    fn rightmost_ident<'a>(mut n: tree_sitter::Node<'a>, src_bytes: &[u8]) -> Option<String> {
        loop {
            match n.kind() {
                "identifier"
                | "simple_identifier"
                | "property_identifier"
                | "type_identifier"
                | "field_identifier"
                | "shorthand_property_identifier" => {
                    return n.utf8_text(src_bytes).ok().map(str::to_owned);
                }
                _ => {}
            }
            // Drop to the last non-trivial named child and keep descending.
            let count = n.named_child_count() as u32;
            if count == 0 {
                return n.utf8_text(src_bytes).ok().map(str::to_owned);
            }
            let mut next: Option<tree_sitter::Node<'a>> = None;
            for i in (0..count).rev() {
                if let Some(c) = n.named_child(i) {
                    next = Some(c);
                    break;
                }
            }
            match next {
                Some(c) if c.id() != n.id() => n = c,
                _ => return n.utf8_text(src_bytes).ok().map(str::to_owned),
            }
        }
    }

    match (language_id, node.kind()) {
        // ── Rust ──────────────────────────────────────────────────────────
        ("rust", "call_expression") => {
            let f = node.child_by_field_name("function")?;
            match f.kind() {
                "identifier" => text(f),
                _ => rightmost_ident(f, src_bytes),
            }
        }
        ("rust", "method_call_expression") => {
            let name = node.child_by_field_name("method")?;
            text(name)
        }
        ("rust", "macro_invocation") => {
            let name = node.child_by_field_name("macro")?;
            // `macro` can be `identifier` or `scoped_identifier`.
            match name.kind() {
                "identifier" => text(name),
                _ => rightmost_ident(name, src_bytes),
            }
        }
        // ── Python ────────────────────────────────────────────────────────
        ("python", "call") => {
            let f = node.child_by_field_name("function")?;
            match f.kind() {
                "identifier" => text(f),
                "attribute" => {
                    let attr = f.child_by_field_name("attribute")?;
                    text(attr)
                }
                _ => rightmost_ident(f, src_bytes),
            }
        }
        // ── TS / JS / TSX / JSX ──────────────────────────────────────────
        ("typescript" | "javascript" | "tsx" | "jsx", "call_expression") => {
            let f = node.child_by_field_name("function")?;
            match f.kind() {
                "identifier" => text(f),
                "member_expression" => {
                    let p = f.child_by_field_name("property")?;
                    text(p)
                }
                _ => rightmost_ident(f, src_bytes),
            }
        }
        ("typescript" | "javascript" | "tsx" | "jsx", "new_expression") => {
            let c = node.child_by_field_name("constructor")?;
            match c.kind() {
                "identifier" => text(c),
                _ => rightmost_ident(c, src_bytes),
            }
        }
        // ── Kotlin ────────────────────────────────────────────────────────
        ("kotlin", "call_expression") => {
            // Kotlin grammar: the callee is the first named child; for
            // `obj.foo()` the call_expression is wrapped in a
            // navigation_expression where the rightmost simple_identifier is
            // the method name. For bare `foo()` the first child is the
            // simple_identifier directly.
            let first = node.named_child(0)?;
            rightmost_ident(first, src_bytes)
        }
        // ── Java ──────────────────────────────────────────────────────────
        ("java", "method_invocation") => {
            let name = node.child_by_field_name("name")?;
            text(name)
        }
        ("java", "object_creation_expression") => {
            let typ = node.child_by_field_name("type")?;
            match typ.kind() {
                "type_identifier" => text(typ),
                _ => rightmost_ident(typ, src_bytes),
            }
        }
        _ => None,
    }
}

/// Whether `count_calls_named` can classify calls for `language_id` at all. `false`
/// means every `None` from it is structural, not a parse failure on one file.
pub(crate) fn classifies_calls(language_id: &str) -> bool {
    !call_kinds_for(language_id).is_empty()
}

/// Count the call nodes in `src` whose callee identifier equals `name`.
///
/// Only real call nodes count: a name used as an argument, inside a string
/// literal or in a comment is not a call, and Rust macro invocations (`warn!(..)`)
/// are skipped on purpose, so a function named like a macro is not "called".
/// Returns `None` when the language has
/// no call kinds or the parse fails, so "cannot classify" is never `Some(0)`.
pub(crate) fn count_calls_named(src: &str, language_id: &str, name: &str) -> Option<usize> {
    let kinds = call_kinds_for(language_id);
    if kinds.is_empty() {
        return None;
    }
    let tree = parse_ts_tree(src, language_id)?;

    // Iterative pre-order walk: recursion depth would follow the input's nesting.
    let mut count = 0;
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if kinds.contains(&node.kind())
            && node.kind() != "macro_invocation"
            && callee_identifier(node, src, language_id).as_deref() == Some(name)
        {
            count += 1;
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return Some(count);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_calls_named_counts_function_and_method_calls_in_rust() {
        let src = "fn main() { a(1); x.a(2); b(a); let s = \"a(3)\"; /* a(4) */ }";
        assert_eq!(count_calls_named(src, "rust", "a"), Some(2));
    }

    #[test]
    fn count_calls_named_ignores_rust_macro_invocations() {
        assert_eq!(
            count_calls_named("fn m(){ tracing::warn!(\"x\"); }", "rust", "warn"),
            Some(0)
        );
        assert_eq!(
            count_calls_named("fn m(){ warn(1); a!(2); }", "rust", "warn"),
            Some(1)
        );
    }

    #[test]
    fn count_calls_named_counts_calls_in_python() {
        let src = "a(1)\nobj.a(2)\nprint(a)\n";
        assert_eq!(count_calls_named(src, "python", "a"), Some(2));
    }

    #[test]
    fn count_calls_named_counts_calls_in_typescript() {
        let src = "a(1); obj.a(2); foo(a);";
        assert_eq!(count_calls_named(src, "typescript", "a"), Some(2));
    }

    #[test]
    fn count_calls_named_is_none_for_a_language_without_call_kinds() {
        let src = "package main\nfunc main() { a(1) }\n";
        assert_eq!(count_calls_named(src, "go", "a"), None);
    }

    #[test]
    fn classifies_calls_is_true_only_for_a_language_with_call_kinds() {
        assert!(classifies_calls("rust"));
        assert!(classifies_calls("python"));
        assert!(!classifies_calls("go"));
    }
}
