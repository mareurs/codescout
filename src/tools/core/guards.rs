//! Guard functions and utility predicates used across tools.

/// `workspace(action='activate', path=<path>)` as a call a caller can paste: `path` is written as a
/// JSON string literal ([`crate::util::text::json_quote`]), not between two raw quotes, so a `"` or
/// `\` in a directory name (or a Windows separator) reads back as the path it names.
pub(crate) fn activate_call(path: &str) -> String {
    format!(
        "workspace(action='activate', path={})",
        crate::util::text::json_quote(path)
    )
}

/// True when `s` has the shape of a JS/TS callback symbol name that
/// `typescript-language-server` invents: `<callee>(<strings>) callback` or
/// `<callee>... callback` (when the callee exceeds 150 UTF-16 units).
///
/// The callee is a non-empty JS identifier chain (`test`, `test.skip`, `t.test`)
/// with no regex operators, while `<strings>` is arbitrary test-title text that
/// legitimately contains `(`, `)`, `.*`, `|`, `[a-z]`, `^`, `$`, etc.
pub(crate) fn is_callback_symbol_name(s: &str) -> bool {
    let Some(prefix) = s.strip_suffix(" callback") else {
        return false;
    };
    let is_callee = |c: &str| {
        !c.is_empty()
            && !c.starts_with('.')
            && !c.ends_with('.')
            && !c.contains("..")
            && c.chars()
                .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '$' | '.' | '#'))
    };
    if let Some(callee) = prefix.strip_suffix("...") {
        return is_callee(callee);
    }
    if let Some(open) = prefix.find('(') {
        if !prefix.ends_with(')') || !is_callee(&prefix[..open]) {
            return false;
        }
        let inner = &prefix[open + 1..prefix.len() - 1];
        return inner.is_empty() || inner.starts_with(['"', '\'', '`']);
    }
    false
}

/// Returns true if the input looks like it was intended as a regex pattern
/// rather than a plain symbol name or literal text.
// Used by symbols and search_pattern.
pub(crate) fn is_regex_like(s: &str) -> bool {
    // JS/TS callback symbol names invented by typescript-language-server
    // (`test("adds") callback`, `describe("foo.*bar|baz") callback`) always
    // contain `(...)` and may hold regex metacharacters inside the test title.
    if is_callback_symbol_name(s) {
        return false;
    }
    // Alternation: `foo|bar` but not `|leading` or `trailing|`
    if s.contains('|') {
        let parts: Vec<&str> = s.split('|').collect();
        if parts.iter().filter(|p| !p.is_empty()).count() >= 2 {
            return true;
        }
    }
    // Quantified wildcard: .* .+ .?
    if s.contains(".*") || s.contains(".+") || s.contains(".?") {
        return true;
    }
    // Anchors
    if s.starts_with('^') || s.ends_with('$') {
        return true;
    }
    // Character class with range: [A-Z] but not [u8]
    // Note: only inspects the first [...] pair in the string.
    if let Some(open) = s.find('[') {
        if let Some(close) = s[open..].find(']') {
            let inside = &s[open + 1..open + close];
            if inside.contains('-') && inside.len() > 2 {
                return true;
            }
        }
    }
    // Regex escape sequences
    if s.contains(r"\b") || s.contains(r"\w") || s.contains(r"\d") || s.contains(r"\s") {
        return true;
    }
    // Grouping: ( followed by )
    if let Some(open) = s.find('(') {
        if s[open..].contains(')') {
            return true;
        }
    }
    false
}
