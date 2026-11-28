//! The readme an open prints, its measure and its budget line: what `codescout box <key>` shows of a
//! collection's readme, and the bytes `check` counts against the cap. One function reads the
//! text, so the open view, the `check` finding and the budget line agree.

use std::path::Path;

use crate::librarian::frontmatter;
use crate::librarian::identity::key::is_folder_index;

/// The most bytes a readme body may hold before `check` reports it. The span measured is the bytes
/// after the frontmatter's closing `---` line (`\n---\n`), untrimmed and counted in bytes, not
/// characters: it is the length of [`Served::text`]. The open view trims leading and trailing
/// whitespace, so it prints fewer bytes than this measure.
// cap-class: NOT_A_CAP — a threshold that turns a readme body above it into a `check` finding naming the size; nothing is read, shown or returned in part because of it
pub const README_BODY_BUDGET: usize = 3000;

/// The size from which the open view prints the budget line and `check` notes the size: 90% of
/// [`README_BODY_BUDGET`].
// cap-class: NOT_A_CAP — a threshold that adds a line naming the size to the open view and a note to `check`; nothing is read, shown or returned in part because of it
pub const README_NOTE_AT: usize = 2700;

/// What every note and budget line says after the size.
pub const LESSON: &str = "Every open of this box prints these bytes once per session; keep a rule here only if the core or the template does not already say it.";

/// The readme of a collection folder as an open prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// The repo-relative readme file.
    pub path: String,
    /// The bytes after the frontmatter, untrimmed.
    pub text: String,
}

/// The readme of the folder `dir` (repo-relative). A readme with no frontmatter is read whole.
/// `None` when the folder has no readme or it cannot be read as text.
pub fn served(root: &Path, dir: &str) -> Option<Served> {
    let mut names: Vec<String> = std::fs::read_dir(root.join(dir))
        .ok()?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|n| is_folder_index(n))
        .collect();
    names.sort();
    let name = names.into_iter().next()?;
    let text = std::fs::read_to_string(root.join(dir).join(&name)).ok()?;
    let body = match frontmatter::parse(&text) {
        Ok((_, body)) => body.to_string(),
        Err(_) => text,
    };
    Some(Served {
        path: format!("{dir}/{name}"),
        text: body,
    })
}

/// The line the open view prints above the readme from [`README_NOTE_AT`] bytes.
pub fn budget_line(bytes: usize) -> Option<String> {
    (bytes >= README_NOTE_AT)
        .then(|| format!("readme: {bytes} of {README_BODY_BUDGET} bytes. {LESSON}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budget_line_text_is_the_spec_text() {
        assert_eq!(budget_line(2699), None);
        assert_eq!(
            budget_line(2700).as_deref(),
            Some("readme: 2700 of 3000 bytes. Every open of this box prints these bytes once per session; keep a rule here only if the core or the template does not already say it.")
        );
        assert!(budget_line(3200)
            .unwrap()
            .starts_with("readme: 3200 of 3000 bytes."));
    }

    #[test]
    fn served_reads_the_body_after_the_frontmatter_untrimmed() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("docs/boxes/b/b");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("readme.md"), "---\ntitle: B\n---\n\nBody.\n\n").unwrap();
        let s = served(d.path(), "docs/boxes/b/b").unwrap();
        assert_eq!(s.path, "docs/boxes/b/b/readme.md");
        assert_eq!(s.text, "\nBody.\n\n");
    }
}
