//! `codescout box migrate`: the move from the old tracker layout to `docs/boxes`. This file holds
//! the refusal text of the old layout; the detection (`old_layout`) lives in the library, in
//! `librarian::lifecycle::layout`, where the loaders use it too.

pub use crate::librarian::lifecycle::layout::{old_layout, OLD_LAYOUT};

/// The refusal text for the old folders `found`: the line the tests compare, then what was found.
pub(crate) fn refusal_text(found: &[String]) -> String {
    let first = found.first().map_or("", String::as_str);
    format!(
        "{OLD_LAYOUT}\nfound {} old collection folder(s), the first {first}",
        found.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusal_names_the_count_and_the_first_folder_after_the_fixed_line() {
        let text = refusal_text(&[
            "docs/trackers/ledgers/a".into(),
            "docs/trackers/temp/z".into(),
        ]);
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some(OLD_LAYOUT));
        assert_eq!(
            lines.next(),
            Some("found 2 old collection folder(s), the first docs/trackers/ledgers/a")
        );
    }
}
