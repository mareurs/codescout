//! codescout call names that no tool answers to any more, and the check that finds them in a
//! project's custom instructions.
//!
//! The custom instructions are a file the project owns and the server only serves, so a rename
//! here leaves them behind, and nothing else says so.

/// `(name, what to call instead)`. A name that ends in `(` or `(action` counts only in that
/// form, because the bare word is ordinary prose (`artifact`, `index`). The same table is the
/// denylist of this repository's own prompt surfaces.
pub(crate) const RETIRED_CALLS: &[(&str, &str)] = &[
    ("find_symbol", "symbols"),
    ("list_symbols", "symbols"),
    ("find_references", "references"),
    ("replace_symbol", "edit_code"),
    ("insert_code", "edit_code"),
    ("rename_symbol", "edit_code"),
    ("search_pattern", "grep"),
    ("read_markdown", "read_file"),
    ("edit_markdown", "edit_file"),
    ("artifact_augment", "codescout call doc"),
    ("artifact_event", "codescout call doc"),
    ("artifact_refresh", "codescout call doc"),
    ("artifact(", "codescout call doc"),
    ("semantic_search", "search_by_description"),
    (
        "approve_write(",
        "the @ack_* handle the refused write answers with",
    ),
    ("index(action", "codescout index"),
    ("onboarding(", "codescout onboard"),
    (
        "call_graph(",
        "references, then grep(pattern, whole_word=true)",
    ),
];

/// One line naming the retired calls `instructions` refers to, or `None`.
pub(crate) fn warning(instructions: &str) -> Option<String> {
    let found: Vec<String> = RETIRED_CALLS
        .iter()
        .filter(|(name, _)| refers_to(instructions, name))
        .map(|(name, instead)| {
            let shown = name.split('(').next().unwrap_or(name);
            format!("{shown} → {instead}")
        })
        .collect();
    (!found.is_empty()).then(|| {
        format!(
            "⚠ The custom instructions (.codescout/system-prompt.md or project.toml) name \
             codescout calls that no longer exist: {}. Fix the file.",
            found.join(", ")
        )
    })
}

/// Whether `text` refers to the tool `name`: written after a backtick, followed by `(`, or
/// with the `mcp__codescout__` prefix. A name glued to an identifier, `.` or `:` on the left is
/// the project's own code (`self.semantic_search(`), and a bare word is prose. A project whose
/// own free function has one of these names, backticked or called, is still reported: the text
/// alone cannot tell the two apart.
fn refers_to(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.match_indices(name).any(|(at, _)| {
        let before = &text[..at];
        let after = &text[at + name.len()..];
        let is_call_form = name.contains('(');
        // `index(action` and `artifact(` end inside the call, so any letter may follow.
        if !is_call_form && after.starts_with(word) {
            return false;
        }
        if before.ends_with("mcp__codescout__") {
            return true;
        }
        if before.ends_with(|c: char| word(c) || c == '.' || c == ':') {
            return false;
        }
        is_call_form || before.ends_with('`') || after.starts_with('(')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backticked_a_called_and_a_prefixed_name_are_found_once_each_in_table_order() {
        let text = "Run semantic_search(\"auth\") first, then `read_markdown` the doc.\n\
                    Never mcp__codescout__find_symbol; `semantic_search` again.\n\
                    Use artifact(action=\"get\").";

        assert_eq!(
            warning(text).as_deref(),
            Some(
                "⚠ The custom instructions (.codescout/system-prompt.md or project.toml) name \
                 codescout calls that no longer exist: find_symbol → symbols, read_markdown → \
                 read_file, artifact → codescout call doc, semantic_search → \
                 search_by_description. Fix the file."
            )
        );
    }

    /// The same letters as part of the project's own code, as an ordinary noun, or in a call
    /// that exists.
    #[test]
    fn a_projects_own_identifiers_and_plain_prose_are_not_findings() {
        for text in [
            "self.semantic_search(query) ranks the rows",
            "Retriever::semantic_search(query)",
            "my_semantic_search(x) and `semantic_search_index`",
            "The artifact (a jar) lands in build/. Our semantic search is slow.",
            "upload_artifact(path)",
            "doc(action=\"find\") goes through codescout call; run codescout index",
        ] {
            assert_eq!(warning(text), None, "{text}");
        }
    }
}
