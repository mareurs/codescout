//! The text of a cite: the line that holds an entry's citations, its label, and the refusal of a
//! citation that names another repository. The functions read no database.
//!
//! The database half (`catalog::cite_text`) resolves a cite to its grammar text against the
//! catalog's rows; this half is what the writers, derived or not, then place in a section.

use crate::librarian::identity::key::Key;
use crate::librarian::identity::repo_name::RepoName;
use crate::librarian::text::entry_section::PendingSection;
use crate::librarian::tools::LibrarianRecoverableError;

/// The label of the line that holds an entry's citations.
pub(crate) const CITES_LABEL: &str = "**Cites:**";

/// The refusal of `[[qualifier/key]]` where `qualifier` is not this repository's name: across
/// repositories a citation is report-only. The derived resolver (`doc_ref::resolve_for_read`)
/// refuses with this text.
pub(crate) fn another_repository_refusal(qualifier: &RepoName, key: &Key) -> anyhow::Error {
    neutral_refusal(format!(
        "`[[{qualifier}/{key}]]` names another repository; across repositories a citation is \
         report-only, so only a key of this repository can address a document here"
    ))
}

/// A refusal that is not about a cite: the same recoverable, input-driven error as [`refused`],
/// without its "cite refused:" lead, for a caller that is not a cite.
fn neutral_refusal(message: String) -> anyhow::Error {
    LibrarianRecoverableError::new(message)
}

/// The one line that holds an entry's citations: `**Cites:** [[a]], [[b:F-3]]`, in input order,
/// an exact repeat dropped. No forms give an empty string: a label with nothing after it is not a
/// citation line.
pub(crate) fn cites_line(forms: &[String]) -> String {
    let mut seen = std::collections::HashSet::new();
    let kept: Vec<&str> = forms
        .iter()
        .map(String::as_str)
        .filter(|form| seen.insert(*form))
        .collect();
    if kept.is_empty() {
        String::new()
    } else {
        format!("{CITES_LABEL} {}", kept.join(", "))
    }
}

/// `section` with its citations as one labelled line at the end of its body, after a blank line;
/// a plain clone when there are none.
pub(crate) fn with_cites(section: &PendingSection, forms: &[String]) -> PendingSection {
    if forms.is_empty() {
        return section.clone();
    }
    PendingSection {
        body: format!("{}\n\n{}", section.body.trim_end(), cites_line(forms)),
        ..section.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cites_line_of_nothing_is_empty() {
        assert_eq!(cites_line(&[]), "");
    }

    #[test]
    fn cites_line_keeps_order_and_drops_repeats() {
        assert_eq!(
            cites_line(&["[[b]]".into(), "[[a:F-1]]".into(), "[[b]]".into()]),
            "**Cites:** [[b]], [[a:F-1]]"
        );
    }

    #[test]
    fn with_cites_appends_one_labelled_line() {
        let section = PendingSection {
            title: "t".into(),
            body: "x\n".into(),
            anchor_heading: "## Template".into(),
            index_row: None,
        };
        let with = with_cites(&section, &["[[a]]".into()]);
        assert_eq!(with.body, "x\n\n**Cites:** [[a]]");
        assert_eq!(
            (with.title.as_str(), with.anchor_heading.as_str()),
            ("t", "## Template")
        );
        assert_eq!(with_cites(&section, &[]).body, "x\n");
    }
}
