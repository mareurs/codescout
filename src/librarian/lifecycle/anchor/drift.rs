//! The drift of one spec or plan: which of the anchors it names now hash to another value
//! ([`Reason::AnchorChanged`]) or cannot be hashed ([`Reason::AnchorGone`]). The judge is
//! [`anchor_list_reasons`](crate::librarian::lifecycle::timeline::anchor_list_reasons); this
//! module only gathers the document's anchors.

use std::path::Path;

use super::document::{in_scope, read_doc_anchors};
use crate::librarian::lifecycle::timeline::load::WorktreeHasher;
use crate::librarian::lifecycle::timeline::{anchor_list_reasons, Reason};

/// The anchors of one document that no longer match the working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocDrift {
    /// The document, relative to the project root, with `/` separators.
    pub doc: String,
    /// The number of anchors the document carries.
    pub total: usize,
    /// Only [`Reason::AnchorChanged`] and [`Reason::AnchorGone`], in anchor order.
    pub reasons: Vec<Reason>,
}

/// The drift of the spec or plan at `rel_path` (relative to `root`, `/`-separated). `None` unless
/// the path is in scope, the file reads, the document is live with at least one anchor, and at
/// least one anchor changed or is gone. One [`WorktreeHasher`] serves the call, so each target
/// file is read and parsed once. It never fails: what cannot be read gives `None`.
pub fn doc_drift(root: &Path, rel_path: &str) -> Option<DocDrift> {
    if !in_scope(rel_path) {
        return None;
    }
    let door = crate::librarian::read_door::for_project(root);
    let text = door.text(&root.join(rel_path)).ok()?;
    let doc = read_doc_anchors(&text);
    if !doc.live || doc.anchors.is_empty() {
        return None;
    }
    let hasher = WorktreeHasher::new(root);
    let reasons = anchor_list_reasons(&doc.anchors, &|t| hasher.hash(t));
    (!reasons.is_empty()).then(|| DocDrift {
        doc: rel_path.to_string(),
        total: doc.anchors.len(),
        reasons,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::anchor::{hash_text, parse_target, target_text};

    const A_RS: &str = "fn f() { 1 }\nfn g() { 2 }\n";
    const SPEC: &str = "docs/superpowers/specs/s.md";

    /// An anchor item for `target`, hashed against `source` (zeros when there is none).
    fn item(target: &str, source: Option<&str>) -> String {
        let hash = source.map_or_else(
            || "0".repeat(64),
            |s| hash_text(&target_text(s, &parse_target(target).unwrap()).unwrap()),
        );
        format!("- {target} sha256:{hash}")
    }

    fn write(root: &std::path::Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    /// A repo whose `src/a.rs` is [`A_RS`] and whose spec at `rel` carries `anchors`.
    fn repo(rel: &str, status: &str, anchors: &[String]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "src/a.rs", A_RS);
        write(dir.path(), "data.xyz", "k = 1\n");
        let list = anchors.join("\n");
        let anchors = if anchors.is_empty() {
            String::new()
        } else {
            format!("anchors:\n{list}\n")
        };
        write(
            dir.path(),
            rel,
            &format!("---\nstatus: {status}\n{anchors}---\n# Spec\n"),
        );
        dir
    }

    fn two_anchors() -> Vec<String> {
        vec![
            item("src/a.rs#f", Some(A_RS)),
            item("src/a.rs#g", Some(A_RS)),
        ]
    }

    #[test]
    fn a_fresh_spec_has_no_drift() {
        let dir = repo(SPEC, "draft", &two_anchors());
        assert!(doc_drift(dir.path(), SPEC).is_none());
    }

    #[test]
    fn a_changed_body_is_reported_as_changed() {
        let dir = repo(SPEC, "draft", &two_anchors());
        write(dir.path(), "src/a.rs", &A_RS.replace("{ 1 }", "{ 100 }"));
        let d = doc_drift(dir.path(), SPEC).unwrap();
        assert_eq!(d.doc, SPEC);
        assert_eq!(d.total, 2);
        assert_eq!(
            d.reasons,
            vec![Reason::AnchorChanged {
                target: "src/a.rs#f".into()
            }]
        );
    }

    #[test]
    fn a_removed_symbol_is_reported_as_gone_with_its_why() {
        let dir = repo(SPEC, "draft", &two_anchors());
        write(dir.path(), "src/a.rs", "fn f() { 1 }\n");
        let d = doc_drift(dir.path(), SPEC).unwrap();
        let [Reason::AnchorGone { target, why }] = d.reasons.as_slice() else {
            panic!("expected one gone reason, got {:?}", d.reasons);
        };
        assert_eq!(target, "src/a.rs#g");
        assert!(!why.is_empty());
    }

    #[test]
    fn a_target_in_a_file_with_no_grammar_is_gone_not_a_failure() {
        let dir = repo(SPEC, "draft", &[item("data.xyz#k", None)]);
        let d = doc_drift(dir.path(), SPEC).unwrap();
        assert!(
            matches!(d.reasons.as_slice(), [Reason::AnchorGone { target, .. }] if target == "data.xyz#k"),
            "{:?}",
            d.reasons
        );
    }

    #[test]
    fn an_ended_spec_has_no_drift() {
        let dir = repo(SPEC, "archived", &two_anchors());
        write(dir.path(), "src/a.rs", &A_RS.replace("{ 1 }", "{ 100 }"));
        assert!(doc_drift(dir.path(), SPEC).is_none());
    }

    #[test]
    fn a_file_outside_scope_has_no_drift() {
        let dir = repo("docs/notes.md", "draft", &two_anchors());
        write(dir.path(), "src/a.rs", &A_RS.replace("{ 1 }", "{ 100 }"));
        assert!(doc_drift(dir.path(), "docs/notes.md").is_none());
    }

    #[test]
    fn a_spec_with_no_anchors_has_no_drift() {
        let dir = repo(SPEC, "draft", &[]);
        assert!(doc_drift(dir.path(), SPEC).is_none());
    }

    #[test]
    fn a_missing_document_has_no_drift() {
        let dir = tempfile::tempdir().unwrap();
        assert!(doc_drift(dir.path(), SPEC).is_none());
    }
}
