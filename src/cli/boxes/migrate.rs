//! `codescout box migrate`: the move from the old tracker layout to `docs/boxes`. This file holds
//! the detection of the old layout; the dispatcher refuses every box command while it is found.

use std::path::Path;

/// The refusal of every box command (but `migrate` and `help`) on the old layout, printed as
/// `NOT DONE — {OLD_LAYOUT}`.
pub const OLD_LAYOUT: &str = "the boxes use the old layout (docs/trackers/<lifecycle>/); run codescout box migrate (a dry run) first";

/// The folders `docs/trackers/<lifecycle>/` that held collections in the old layout.
const OLD_LIFECYCLES: [&str; 3] = ["ledgers", "streams", "temp"];

/// The old collection folders: `docs/trackers/{ledgers,streams,temp}/<key>/` that hold a
/// `readme.md`, as sorted repository-relative paths with `/`. A flat file, or a folder without a
/// readme, is no collection. A missing `docs/trackers` gives an empty list.
pub fn old_layout(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    for lifecycle in OLD_LIFECYCLES {
        let rel = format!("docs/trackers/{lifecycle}");
        let Ok(entries) = std::fs::read_dir(root.join(&rel)) else {
            continue;
        };
        for entry in entries.flatten() {
            let dir = entry.path();
            let has_readme = std::fs::metadata(dir.join("readme.md")).is_ok_and(|m| m.is_file());
            if has_readme && std::fs::metadata(&dir).is_ok_and(|m| m.is_dir()) {
                if let Some(name) = entry.file_name().to_str() {
                    found.push(format!("{rel}/{name}"));
                }
            }
        }
    }
    found.sort();
    found
}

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

    fn touch(root: &Path, rel: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x\n").unwrap();
    }

    #[test]
    fn a_missing_docs_trackers_is_an_empty_list() {
        let dir = tempfile::tempdir().unwrap();
        assert!(old_layout(dir.path()).is_empty());
    }

    #[test]
    fn flat_files_and_folders_without_a_readme_do_not_count() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "docs/trackers/temp/note.md");
        touch(dir.path(), "docs/trackers/ledgers/loose/entry.md");
        touch(dir.path(), "docs/trackers/other/x/readme.md");
        assert!(old_layout(dir.path()).is_empty());
    }

    #[test]
    fn old_collections_are_listed_sorted() {
        let dir = tempfile::tempdir().unwrap();
        touch(dir.path(), "docs/trackers/temp/z/readme.md");
        touch(dir.path(), "docs/trackers/streams/s/readme.md");
        touch(dir.path(), "docs/trackers/ledgers/b/readme.md");
        touch(dir.path(), "docs/trackers/ledgers/a/readme.md");
        assert_eq!(
            old_layout(dir.path()),
            [
                "docs/trackers/ledgers/a",
                "docs/trackers/ledgers/b",
                "docs/trackers/streams/s",
                "docs/trackers/temp/z",
            ]
        );
    }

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
