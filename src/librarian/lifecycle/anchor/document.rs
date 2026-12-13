//! Anchors on a document that is not a box entry: a spec or a plan under `docs/superpowers/`.
//! This module knows which documents are in scope, whether one is still live, which anchors it
//! holds, and how a `path:line` target becomes a `path#name_path` one. It reads text and the
//! working tree only; it writes nothing.

use std::path::Path;

use super::{parse_target, target_text, Anchor, KEY_ANCHORS};
use crate::markdown::frontmatter;
use crate::symbol_model::SymbolInfo;

/// The folders whose Markdown files may carry anchors.
pub const DOC_ROOTS: [&str; 2] = ["docs/superpowers/specs", "docs/superpowers/plans"];

/// A document whose frontmatter `status:` is one of these no longer rests on the code it names.
pub const ENDED_STATUSES: [&str; 6] = [
    "archived",
    "done",
    "complete",
    "shipped",
    "superseded",
    "validated",
];

/// Whether `rel_path` (repo-relative, `/`-separated) is a Markdown file under a [`DOC_ROOTS`]
/// folder with no path component that starts with `.`.
pub fn in_scope(rel_path: &str) -> bool {
    rel_path.ends_with(".md")
        && DOC_ROOTS.iter().any(|root| {
            rel_path
                .strip_prefix(root)
                .is_some_and(|r| r.starts_with('/'))
        })
        && !rel_path.split('/').any(|c| c.starts_with('.'))
}

/// What a document holds in its frontmatter, as far as anchors go.
#[derive(Debug, Clone, Default)]
pub struct DocAnchors {
    /// The anchors that read.
    pub anchors: Vec<Anchor>,
    /// `false` when `status:` is one of [`ENDED_STATUSES`].
    pub live: bool,
    /// Anchor items that do not read, as written.
    pub unread: Vec<String>,
}

/// Read the anchors and the liveness of `text`. It never fails: no frontmatter, a frontmatter that
/// does not parse, or a missing `status:` gives no anchors (or none that read) and `live: true`.
pub fn read_doc_anchors(text: &str) -> DocAnchors {
    let mut out = DocAnchors {
        live: true,
        ..DocAnchors::default()
    };
    let Ok((Some(fm), _)) = frontmatter::parse(text) else {
        return out;
    };
    if let Some(status) = fm.status.as_deref() {
        out.live = !ENDED_STATUSES.contains(&status.trim().to_lowercase().as_str());
    }
    if let Some(items) = fm.extra.get(KEY_ANCHORS).and_then(|v| v.as_array()) {
        for item in items {
            let text = item
                .as_str()
                .map_or_else(|| item.to_string(), str::to_string);
            match Anchor::parse(&text) {
                Some(a) => out.anchors.push(a),
                None => out.unread.push(text),
            }
        }
    } else if let Some(value) = fm.extra.get(KEY_ANCHORS).filter(|v| !v.is_null()) {
        // The key holds one value that is not a list: not an anchor, and not nothing.
        out.unread.push(
            value
                .as_str()
                .map_or_else(|| value.to_string(), str::to_string),
        );
    }
    out
}

/// Whether the spec or plan at `rel_path` (relative to `root`, `/`-separated) has no anchors to
/// speak of: it is in scope, reads, is live, and holds neither an anchor nor an anchor item that
/// does not read. Never fails: what cannot be read gives `false`.
pub fn lacks_anchors(root: &Path, rel_path: &str) -> bool {
    if !in_scope(rel_path) {
        return false;
    }
    let door = crate::librarian::read_door::for_project(root);
    let Ok(text) = door.text(&root.join(rel_path)) else {
        return false;
    };
    // A frontmatter that cannot be judged (a BOM before it, or a block that does not parse) may
    // hold anchors or an ended status: say nothing.
    if text.starts_with('\u{FEFF}') || frontmatter::parse(&text).is_err() {
        return false;
    }
    let doc = read_doc_anchors(&text);
    doc.live && doc.anchors.is_empty() && doc.unread.is_empty()
}

/// Turn a `path:N` target (`N` a 1-based line) into `path#<name_path>` of the innermost symbol
/// that holds line `N` in the working-tree file, with the one-line note saying so. Any other
/// `raw` passes through unchanged with no note. A line inside no symbol is refused with the line
/// and the file: the whole file is never anchored by accident.
pub fn resolve_target(root: &Path, raw: &str) -> Result<(String, Option<String>), String> {
    let Some((path, line)) = split_path_line(raw) else {
        return Ok((raw.to_string(), None));
    };
    let text = crate::librarian::read_door::for_project(root)
        .text(&root.join(path))
        .map_err(|e| format!("cannot read {path} for {raw}: {e}"))?;
    let nowhere = || {
        format!("{raw}: line {line} of {path} is inside no symbol; give path#symbol to anchor one")
    };
    let symbols = crate::ast::extract_anchorable_symbols_from_text(&text, Path::new(path))
        .map_err(|e| format!("{raw}: cannot read the symbols of {path}: {e}"))?;
    let name_path = innermost(&symbols, line - 1).ok_or_else(nowhere)?;
    let target = format!("{path}#{name_path}");
    // The name must cut: two symbols with one name path cannot be told apart.
    let parsed = parse_target(&target).map_err(|e| format!("{raw}: {e}"))?;
    target_text(&text, &parsed).map_err(|e| format!("{raw}: {e}"))?;
    let note = format!("understood {raw} as {target}");
    Ok((target, Some(note)))
}

/// `path:N` with a path that holds no `#` and an `N` of 1 or more.
fn split_path_line(raw: &str) -> Option<(&str, u32)> {
    let (path, n) = raw.rsplit_once(':')?;
    let line: u32 = n.parse().ok().filter(|n| *n >= 1)?;
    (!path.is_empty() && !path.contains('#')).then_some((path, line))
}

/// The `name_path` of the deepest symbol whose lines hold `line` (0-based, as `SymbolInfo`).
fn innermost(symbols: &[SymbolInfo], line: u32) -> Option<&str> {
    let outer = symbols
        .iter()
        .find(|s| s.start_line <= line && line <= s.end_line)?;
    Some(innermost(&outer.children, line).unwrap_or(&outer.name_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::anchor::{parse_target, target_text};

    const A_RS: &str = "struct S;\nimpl S {\n    fn f() {\n        let x = 1;\n    }\n}\n";

    fn repo_with_a_rs() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/a.rs"), A_RS).unwrap();
        dir
    }

    /// A repo with `text` at `rel`.
    fn repo_with_doc(rel: &str, text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
        dir
    }

    const SPEC: &str = "docs/superpowers/specs/s.md";

    #[test]
    fn lacks_anchors_is_true_for_a_live_spec_with_no_anchors_key() {
        for (rel, text) in [
            (SPEC, "---\nstatus: draft\n---\n# Spec\n"),
            (SPEC, "# No frontmatter at all\n"),
            ("docs/superpowers/plans/p.md", "---\ntitle: P\n---\n"),
        ] {
            let dir = repo_with_doc(rel, text);
            assert!(lacks_anchors(dir.path(), rel), "{rel}: {text:?}");
        }
    }

    #[test]
    fn lacks_anchors_is_false_for_a_spec_that_has_anchors() {
        let hash = "0".repeat(64);
        let dir = repo_with_doc(
            SPEC,
            &format!("---\nstatus: draft\nanchors:\n- src/a.rs#f sha256:{hash}\n---\n"),
        );
        assert!(!lacks_anchors(dir.path(), SPEC));
    }

    #[test]
    fn lacks_anchors_is_false_for_a_document_that_is_not_live_or_not_in_scope() {
        for status in ENDED_STATUSES {
            let dir = repo_with_doc(SPEC, &format!("---\nstatus: {status}\n---\n"));
            assert!(!lacks_anchors(dir.path(), SPEC), "{status}");
        }
        for rel in [
            "docs/superpowers/notes/n.md",
            "docs/superpowers/plans/.buddy/p.md",
            "docs/superpowers/specs/s.txt",
        ] {
            let dir = repo_with_doc(rel, "---\nstatus: draft\n---\n");
            assert!(!lacks_anchors(dir.path(), rel), "{rel}");
        }
        let empty = tempfile::tempdir().unwrap();
        assert!(!lacks_anchors(empty.path(), SPEC), "a missing file");
    }

    #[test]
    fn lacks_anchors_is_false_when_the_frontmatter_cannot_be_judged() {
        let hash = "0".repeat(64);
        let anchored = format!("status: draft\nanchors:\n- src/a.rs#f sha256:{hash}\n");
        for (what, text) in [
            ("a BOM", format!("\u{FEFF}---\n{anchored}---\n")),
            (
                "a typed field of the wrong type",
                format!("---\ntags: foo\n{anchored}---\n"),
            ),
        ] {
            let dir = repo_with_doc(SPEC, &text);
            assert!(!lacks_anchors(dir.path(), SPEC), "{what}");
        }
    }

    #[test]
    fn a_scalar_anchors_value_is_an_unread_item_not_nothing() {
        let hash = "0".repeat(64);
        let text = format!("---\nstatus: draft\nanchors: src/a.rs#f sha256:{hash}\n---\n");
        let d = read_doc_anchors(&text);
        assert!(d.anchors.is_empty());
        assert_eq!(d.unread.len(), 1, "{:?}", d.unread);
        let dir = repo_with_doc(SPEC, &text);
        assert!(!lacks_anchors(dir.path(), SPEC));
        // The control: an empty key is nothing, and is taught.
        let empty = repo_with_doc(SPEC, "---\nstatus: draft\nanchors:\n---\n");
        assert!(lacks_anchors(empty.path(), SPEC));
    }

    #[test]
    fn lacks_anchors_is_false_when_the_key_holds_items_that_do_not_read() {
        let dir = repo_with_doc(SPEC, "---\nstatus: draft\nanchors:\n- not an anchor\n---\n");
        assert!(!lacks_anchors(dir.path(), SPEC));
    }

    #[test]
    fn an_ended_status_matches_whatever_its_case() {
        for status in ["Archived", "DONE", " Shipped "] {
            let text = format!("---\nstatus: {status}\n---\n");
            assert!(!read_doc_anchors(&text).live, "{status}");
        }
        assert!(read_doc_anchors("---\nstatus: Draft\n---\n").live);
    }

    #[test]
    fn scope_is_the_two_folders_without_hidden_parts() {
        assert!(in_scope("docs/superpowers/specs/2026-11-21-x-design.md"));
        assert!(in_scope("docs/superpowers/plans/2026-11-21-x.md"));
        assert!(!in_scope("docs/superpowers/plans/.claude/notes.md"));
        assert!(!in_scope("docs/boxes/quality/bugs/x.md"));
        assert!(!in_scope("docs/superpowers/specs/x.txt"));
    }

    #[test]
    fn liveness_follows_the_status_and_a_missing_status_is_live() {
        assert!(read_doc_anchors("# no frontmatter\n").live);
        assert!(read_doc_anchors("---\ntitle: T\n---\n").live);
        assert!(read_doc_anchors("---\nstatus: draft\n---\n").live);
        assert!(!read_doc_anchors("---\nstatus: archived\n---\n").live);
        assert!(!read_doc_anchors("---\nstatus: validated\n---\n").live);
    }

    #[test]
    fn anchors_are_read_and_a_bad_item_is_kept_as_unread() {
        let good = format!("src/a.rs#f sha256:{}", "0".repeat(64));
        let doc = format!("---\nanchors:\n- {good}\n- nonsense\n---\n");
        let d = read_doc_anchors(&doc);
        assert_eq!(d.anchors.len(), 1);
        assert_eq!(d.unread, vec!["nonsense".to_string()]);
    }

    #[test]
    fn a_path_line_becomes_the_innermost_symbol() {
        let dir = repo_with_a_rs();
        let (t, note) = resolve_target(dir.path(), "src/a.rs:4").unwrap();
        // the form must be one the cutter resolves, to the method and not the impl block
        let cut = target_text(A_RS, &parse_target(&t).unwrap()).unwrap();
        assert!(cut.starts_with("    fn f()"), "{t} cut {cut:?}");
        assert_eq!(
            note.as_deref(),
            Some(format!("understood src/a.rs:4 as {t}").as_str())
        );
    }

    #[test]
    fn a_target_without_a_line_passes_through() {
        let dir = repo_with_a_rs();
        let (t, note) = resolve_target(dir.path(), "src/a.rs#S/f").unwrap();
        assert_eq!((t.as_str(), note), ("src/a.rs#S/f", None));
        let (t, note) = resolve_target(dir.path(), "docs/x.md#Head:1").unwrap();
        assert_eq!((t.as_str(), note), ("docs/x.md#Head:1", None));
    }

    #[test]
    fn a_path_line_outside_every_symbol_is_refused() {
        let dir = repo_with_a_rs();
        let err = resolve_target(dir.path(), "src/a.rs:99").unwrap_err();
        assert!(err.contains("src/a.rs:99"), "{err}");
    }

    #[test]
    fn a_path_line_on_a_blank_line_between_symbols_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/b.rs"), "fn a() {}\n\nfn b() {}\n").unwrap();
        let err = resolve_target(dir.path(), "src/b.rs:2").unwrap_err();
        assert!(err.contains("src/b.rs:2"), "{err}");
    }
}
