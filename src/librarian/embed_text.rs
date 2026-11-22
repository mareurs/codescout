//! The text a chunk is embedded as. One rule, shared by the old catalog's embed queue and the
//! derived index's vector fill, so both produce the same `input_hash` for the same chunk.

/// Compose the embedding input of one chunk.
///
/// A MID-entry chunk gets its entry's identity: `## W-81 — Choose a gate's surface` may be
/// thousands of characters upstream, so a chunk from the middle of a five-chunk entry would
/// otherwise embed with no idea what it belongs to. The prefix is the token AND the title, not
/// the bare token: `W-81` is an opaque identifier no query can match. It is skipped when the
/// chunk already opens with its own heading, which is the common case.
///
/// `entry_title` is the title the entry's heading carries in this body. `None` means the token
/// came from scope rather than from a heading here, so the bare-token form is kept rather than
/// inventing a title.
pub fn compose(entry_token: Option<&str>, entry_title: Option<&str>, content: &str) -> String {
    match entry_token {
        Some(tok) if !content.trim_start().starts_with('#') => match entry_title {
            Some(title) => format!("{tok} — {title}\n\n{content}"),
            None => format!("{tok}\n\n{content}"),
        },
        _ => content.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::compose;

    #[test]
    fn no_token_gives_the_content_unchanged() {
        assert_eq!(compose(None, Some("T"), "body"), "body");
    }

    #[test]
    fn a_heading_chunk_is_not_prefixed() {
        let heading = "## F-3 — Title\nx";
        assert_eq!(compose(Some("F-3"), Some("Title"), heading), heading);
        let indented = "  ## F-3 — Title\nx";
        assert_eq!(compose(Some("F-3"), Some("Title"), indented), indented);
    }

    #[test]
    fn a_continuation_chunk_gets_token_and_title() {
        assert_eq!(compose(Some("F-3"), Some("Title"), "x"), "F-3 — Title\n\nx");
    }

    #[test]
    fn a_continuation_chunk_without_title_gets_the_token() {
        assert_eq!(compose(Some("F-3"), None, "x"), "F-3\n\nx");
    }
}
