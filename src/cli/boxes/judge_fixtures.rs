//! Fixtures that the tests of `judge` and `timeline` share: the text of a decision or a law
//! file, an anchor line, a document set and the hash of an anchor.

use crate::librarian::lifecycle::timeline::load::{AnchorState, DocSet};

pub(super) fn hash_of(digit: char) -> AnchorState {
    AnchorState::Hash(digit.to_string().repeat(64))
}

/// A decision file created on `created`: `extra` is more frontmatter lines (newline-terminated).
pub(super) fn decision(
    title: &str,
    status: &str,
    created: &str,
    extra: &str,
    body: &str,
) -> String {
    format!(
        "---\nentry_kind: decision\ntitle: {title}\nstatus: {status}\nstatus_since: {created}\n\
         created: {created}\n{extra}---\n{body}\n"
    )
}

/// A law file created on `created`: like [`decision`], with the kind `law`.
pub(super) fn law(title: &str, status: &str, created: &str, extra: &str, body: &str) -> String {
    decision(title, status, created, extra, body).replace("entry_kind: decision", "entry_kind: law")
}

pub(super) fn set(docs: &[(String, String)]) -> DocSet {
    DocSet::from_texts(docs.iter().cloned())
}

pub(super) fn anchored(target: &str, digit: char) -> String {
    format!(
        "anchors:\n  - \"{target} sha256:{}\"\n",
        digit.to_string().repeat(64)
    )
}
