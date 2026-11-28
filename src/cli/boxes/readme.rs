//! The readme an open prints, its measure and its budget line: what `codescout box <key>` shows of a
//! collection's readme, and the bytes `check` counts against the cap. One function reads the
//! text, so the open view, the `check` finding and the budget line agree.

use std::path::Path;

use sha2::{Digest, Sha256};

use super::core::Session;
use crate::librarian::frontmatter;
use crate::librarian::identity::key::is_folder_index;
use crate::tools::guide_ledger::GuideLedger;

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

/// What an open does with a readme in this session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Print {
    /// Print the readme.
    Full,
    /// Print [`repeat_line`] in its place: the session printed this text already.
    Repeat { bytes: usize },
}

/// The first 8 hex digits of the SHA-256 of `text`.
fn hash8(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .take(4)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The ledger topic of a printed readme: `box-readme#<project8>/<address key>/<hash8>`. The project
/// part keeps two projects that hold a same-named box with the same text apart; the text part makes
/// a changed readme a new topic.
pub fn topic(project: &Path, address_key: &str, text: &str) -> String {
    format!(
        "box-readme#{}/{address_key}/{}",
        hash8(&project.to_string_lossy()),
        hash8(text)
    )
}

/// Decide what an open prints of the readme `text` (trimmed) of `address_key` in `project`. With no
/// session id, or a Codex root id, the readme prints in full and nothing is recorded. `full` prints
/// it in full and records the topic.
pub fn print_once(
    session: &Session,
    project: &Path,
    address_key: &str,
    text: &str,
    full: bool,
) -> Print {
    let Some(id) = session
        .id
        .as_deref()
        .filter(|id| Session::codex_root(id).is_none())
    else {
        return Print::Full;
    };
    let new = GuideLedger::load(&format!("box-{id}"), session.hints_dir.clone()).insert(topic(
        project,
        address_key,
        text,
    ));
    if new || full {
        Print::Full
    } else {
        Print::Repeat { bytes: text.len() }
    }
}

/// The line an open prints in place of a readme that the session printed already.
pub fn repeat_line(key: &str, bytes: usize) -> String {
    format!(
        "readme printed earlier in this session ({bytes} bytes, unchanged); if you have not read it, run codescout box {key} --full."
    )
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

    fn session(id: &str, dir: &Path) -> Session {
        Session::new(Some(id.to_string()), Some(dir.to_path_buf()))
    }

    #[test]
    fn the_topic_has_the_spec_shape() {
        let t = topic(Path::new("/p"), "b/k", "text");
        let rest = t.strip_prefix("box-readme#").unwrap();
        let parts: Vec<&str> = rest.split('/').collect();
        assert_eq!(
            parts.len(),
            4,
            "the address `b/k` has a slash of its own: {t}"
        );
        assert_eq!((parts[1], parts[2]), ("b", "k"), "{t}");
        assert_eq!((parts[0].len(), parts[3].len()), (8, 8), "{t}");
        assert!(parts[0].bytes().all(|b| b.is_ascii_hexdigit()), "{t}");
        assert!(parts[3].bytes().all(|b| b.is_ascii_hexdigit()), "{t}");
        // A hash of the same text is the same; another text is another hash.
        assert_eq!(t, topic(Path::new("/p"), "b/k", "text"));
        assert_ne!(t, topic(Path::new("/p"), "b/k", "other"));
    }

    #[test]
    fn the_repeat_line_is_the_spec_text() {
        assert_eq!(
            repeat_line("b/k", 2100),
            "readme printed earlier in this session (2100 bytes, unchanged); if you have not read it, run codescout box b/k --full."
        );
    }

    #[test]
    fn the_first_print_is_full_and_the_second_is_a_repeat() {
        let h = tempfile::tempdir().unwrap();
        let s = session("s1", h.path());
        let p = Path::new("/p");
        assert_eq!(print_once(&s, p, "b/k", "text", false), Print::Full);
        assert_eq!(
            print_once(&s, p, "b/k", "text", false),
            Print::Repeat { bytes: 4 }
        );
    }

    #[test]
    fn a_changed_text_prints_in_full_again() {
        let h = tempfile::tempdir().unwrap();
        let s = session("s1", h.path());
        let p = Path::new("/p");
        assert_eq!(print_once(&s, p, "k", "text", false), Print::Full);
        assert_eq!(print_once(&s, p, "k", "text 2", false), Print::Full);
        assert_eq!(
            print_once(&s, p, "k", "text 2", false),
            Print::Repeat { bytes: 6 }
        );
    }

    #[test]
    fn no_session_id_and_a_codex_root_print_in_full() {
        let h = tempfile::tempdir().unwrap();
        let p = Path::new("/p");
        let none = Session::none();
        assert_eq!(print_once(&none, p, "k", "text", false), Print::Full);
        assert_eq!(print_once(&none, p, "k", "text", false), Print::Full);
        let codex = session("_codex-abc", h.path());
        assert_eq!(print_once(&codex, p, "k", "text", false), Print::Full);
        assert_eq!(print_once(&codex, p, "k", "text", false), Print::Full);
    }

    #[test]
    fn two_projects_with_the_same_text_do_not_share_a_topic() {
        let h = tempfile::tempdir().unwrap();
        let s = session("s1", h.path());
        assert_eq!(
            print_once(&s, Path::new("/p1"), "k", "text", false),
            Print::Full
        );
        assert_eq!(
            print_once(&s, Path::new("/p2"), "k", "text", false),
            Print::Full
        );
        assert_eq!(
            print_once(&s, Path::new("/p1"), "k", "text", false),
            Print::Repeat { bytes: 4 }
        );
    }

    #[test]
    fn full_prints_in_full_and_records_the_topic() {
        let h = tempfile::tempdir().unwrap();
        let s = session("s1", h.path());
        let p = Path::new("/p");
        assert_eq!(print_once(&s, p, "k", "text", true), Print::Full);
        assert_eq!(
            print_once(&s, p, "k", "text", false),
            Print::Repeat { bytes: 4 }
        );
        assert_eq!(print_once(&s, p, "k", "text", true), Print::Full);
    }

    #[test]
    fn two_threads_inserting_one_topic_leave_a_valid_ledger() {
        let h = tempfile::tempdir().unwrap();
        let dir = h.path().to_path_buf();
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    let s = Session::new(Some("s1".to_string()), Some(dir));
                    print_once(&s, Path::new("/p"), "k", "text", false)
                })
            })
            .collect();
        let prints: Vec<Print> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        assert!(prints.contains(&Print::Full), "{prints:?}");
        let ledger = std::fs::read_to_string(dir.join("box-s1.json")).unwrap();
        assert!(
            serde_json::from_str::<serde_json::Value>(&ledger).is_ok(),
            "{ledger}"
        );
    }
}
