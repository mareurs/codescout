//! `librarian(action="link_scan")` on a checkout that reads its derived index (E4d-R5).
//!
//! The index derives every citation edge from the files on each read, so there is nothing to
//! materialize: `write=true` is refused ([`WRITE_REFUSAL`]) and the report reads the index's
//! `edge` rows. Dangling is `unknown_key` and `undefined_token`, ambiguous is `ambiguous_token`
//! and `key_collision`, then `cross_repo` and `malformed`, each a finding that names its citing
//! document by `key` and `rel_path` (an `id` only where the key cannot address it, E4c2-R3).
//!
//! The index holds the closed grammar only (`[[key]]`, `[[key:TOKEN]]`, a bare local token), so
//! the forms the old scanner turned into edges are lint here (`legacy_forms`, spec § grammar: "a
//! 16-hex id ... `link_scan` reports them as lint with the grammar form to use"): a 16-hex id, a
//! markdown link to a document of the index, a `<stem>:TOKEN`, and a double-qualified
//! `<a>:<b>:TOKEN`, found by the old scanner's own extractor (`extract::citation_spans`, kept by
//! E4d-R5) in the working-tree file of each document. A hit inside a grammar `[[...]]` is not a
//! legacy form. A document quoting its own 16-hex id is skipped, as `audit_doc_refs` skips it
//! (E4d-P8); whether a 16-hex id still resolves is `audit_doc_refs`'s question (`legacy_id` against
//! `artifact_missing`, E4d-R7), not this report's. A bare token that names another document's
//! entry is not counted: the index keeps no row for it and most such words are prose.

use std::collections::BTreeSet;
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::extract::{self, CitationKind};
use super::{more_beyond, FindingWindow};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, CitationEdge};
use crate::librarian::identity::grammar;
use crate::librarian::read_door::ReadDoor;
use crate::librarian::tools::derived_read::NodeNames;
use crate::librarian::tools::doc_ref::{old_ids, OldIds};
use crate::librarian::tools::get_derived::read_fresh;
use crate::librarian::tools::{managed_roots, ToolContext};

/// The refusal of `write=true` on a checkout that reads its derived index (E4d-R5).
pub(super) const WRITE_REFUSAL: &str = "link_scan write=true is refused on this checkout: it \
     reads its derived index, which derives every citation edge from the files on each read, so \
     there are no rows to materialize or prune. To change an edge, edit the citing file (cite a \
     document as [[key]], an entry as [[key:TOKEN]]); for the report, omit write.";

/// The refusal of a scope wider than the checkout: the index is one checkout's, and an answer for
/// the checkout alone would read as one for the wider scope.
pub(super) const SCOPE_REFUSAL: &str = "link_scan on this checkout reads its derived index, which \
     covers this checkout only: omit scope or pass scope=\"project\".";

const HINT: &str = "report of this checkout's derived index: citation edges come from the files \
     on every read, so there is nothing to write. Fix a dangling, ambiguous or malformed citation \
     by editing its file; cite a legacy form as [[key]] or [[key:TOKEN]].";

/// The report's arms, each the `edge.kind`s it reads.
const DANGLING: [&str; 2] = ["unknown_key", "undefined_token"];
const AMBIGUOUS: [&str; 2] = ["ambiguous_token", "key_collision"];
const CROSS_REPO: [&str; 1] = ["cross_repo"];
const MALFORMED: [&str; 1] = ["malformed"];

/// The legacy forms, in the order the report lists them.
const FORMS: [&str; 4] = ["hex_id", "path_link", "stem_token", "double_qualified"];

/// The legacy form of an old-scanner hit, or `None` for a bare entry token.
fn form_of(kind: CitationKind) -> Option<&'static str> {
    match kind {
        CitationKind::ArtifactId => Some("hex_id"),
        CitationKind::RelPathLink => Some("path_link"),
        CitationKind::CrossRepoToken => Some("stem_token"),
        CitationKind::MalformedQualifier => Some("double_qualified"),
        CitationKind::EntryToken => None,
    }
}

/// The report of `project`'s derived index, its finding arrays cut to `window`. The index is read
/// on a blocking thread with no catalog lock held ([`read_fresh`]); the old ids, which take the
/// catalog, are read before it.
pub(super) async fn report(
    ctx: &ToolContext,
    project: &CurrentProject,
    window: FindingWindow,
) -> Result<Value> {
    let ids = old_ids(ctx, project)?;
    let door = ReadDoor::new(managed_roots(ctx));
    let git_root = project.git_root.clone();
    read_fresh(project, move |fresh| {
        build(&fresh.conn, &git_root, &door, &ids, window)
    })
    .await
}

fn build(
    conn: &rusqlite::Connection,
    git_root: &Path,
    door: &ReadDoor,
    ids: &OldIds,
    window: FindingWindow,
) -> Result<Value> {
    let mut names = NodeNames::new(conn, ids)?;
    let by_kind = query::edge_kind_counts(conn)?;
    let all_kinds: Vec<&str> = [&DANGLING[..], &AMBIGUOUS, &CROSS_REPO, &MALFORMED].concat();
    let citations = query::citations_of_kinds(conn, &all_kinds)?;

    let mut arm = |kinds: &[&str]| -> Result<(Vec<Value>, usize)> {
        windowed(
            window,
            citations
                .iter()
                .filter(|c| kinds.contains(&c.kind.as_str())),
            |c| {
                let mut obj = names.object(&c.src_rel_path)?;
                obj.insert("line".into(), json!(c.line));
                obj.insert("kind".into(), json!(c.kind));
                obj.insert("cited".into(), json!(cited(c)));
                obj.insert("rel".into(), json!(c.rel));
                Ok(Value::Object(obj))
            },
        )
    };
    let (dangling, dangling_total) = arm(&DANGLING)?;
    let (ambiguous, ambiguous_total) = arm(&AMBIGUOUS)?;
    let (cross_repo, cross_repo_total) = arm(&CROSS_REPO)?;
    let (malformed, malformed_total) = arm(&MALFORMED)?;
    let rests_on_unresolvable = citations
        .iter()
        .filter(|c| c.rel == "rests_on" && c.kind != "cross_repo")
        .count();

    let documents = query::document_keys(conn)?;
    let (legacy, unreadable) = legacy_forms(&documents, git_root, door, ids);
    let mut per_form: Map<String, Value> = FORMS.iter().map(|f| ((*f).into(), json!(0))).collect();
    for hit in &legacy {
        let n = per_form[hit.form].as_u64().unwrap_or(0);
        per_form.insert(hit.form.into(), json!(n + 1));
    }
    let (legacy_items, legacy_total) = windowed(window, legacy.iter(), |hit| {
        let mut obj = names.object(&hit.rel_path)?;
        obj.insert("line".into(), json!(hit.line));
        obj.insert("form".into(), json!(hit.form));
        obj.insert("raw".into(), json!(hit.raw));
        Ok(Value::Object(obj))
    })?;
    let legacy_shown = legacy_items.len();
    per_form.insert("items".into(), json!(legacy_items));

    let (repo, _) = query::checkout_name(conn)?;
    Ok(json!({
        "scope": {"applied": "project", "source": "derived", "repo": repo},
        "write": false,
        "counts": {
            "documents": documents.len(),
            "unreadable": unreadable,
            // Every citation the index holds, by `edge.kind`: the denominator of the arms below.
            "by_kind": by_kind,
            "dangling": dangling_total,
            "ambiguous": ambiguous_total,
            "cross_repo": cross_repo_total,
            "malformed": malformed_total,
            // Of the unresolved citations (dangling, ambiguous, malformed), those on a
            // `**Rests on:**` line: a statement whose declared basis does not resolve.
            "rests_on_unresolvable": rests_on_unresolvable,
            "legacy_forms": legacy_total,
            "findings_window": { "offset": window.offset, "limit": window.limit },
            "truncated": {
                "dangling": more_beyond(window, dangling_total, dangling.len()),
                "ambiguous": more_beyond(window, ambiguous_total, ambiguous.len()),
                "cross_repo": more_beyond(window, cross_repo_total, cross_repo.len()),
                "malformed": more_beyond(window, malformed_total, malformed.len()),
                "legacy_forms": more_beyond(window, legacy_total, legacy_shown),
            },
        },
        "dangling": dangling,
        "ambiguous": ambiguous,
        "cross_repo": cross_repo,
        "malformed": malformed,
        "legacy_forms": per_form,
        "hint": HINT,
    }))
}

/// The findings of `items` that fall in `window`, rendered, and the total: the windowing of
/// [`push_windowed`](super::push_windowed), with only the shown findings rendered (naming a
/// document reads the index).
fn windowed<T>(
    window: FindingWindow,
    items: impl Iterator<Item = T>,
    mut render: impl FnMut(T) -> Result<Value>,
) -> Result<(Vec<Value>, usize)> {
    let (mut shown, mut total) = (Vec::new(), 0usize);
    for item in items {
        if total >= window.offset && shown.len() < window.limit {
            shown.push(render(item)?);
        }
        total += 1;
    }
    Ok((shown, total))
}

/// A citation as written, in the grammar's spelling: a bare token, or `[[repo/key:TOKEN]]` with
/// the parts it names (a malformed one keeps its raw text as its key).
fn cited(c: &CitationEdge) -> String {
    match (&c.target_key, &c.target_token) {
        (None, Some(token)) => token.clone(),
        (key, token) => {
            let mut out = String::from("[[");
            if let Some(repo) = &c.target_repo {
                out.push_str(repo);
                out.push('/');
            }
            if let Some(key) = key {
                out.push_str(key);
            }
            if let Some(token) = token {
                out.push(':');
                out.push_str(token);
            }
            out.push_str("]]");
            out
        }
    }
}

/// One legacy form in a document.
struct LegacyHit {
    rel_path: String,
    line: u32,
    form: &'static str,
    raw: String,
}

/// The legacy forms of every document, by path (byte order), then line, form and text; and the
/// number of documents whose file could not be read.
fn legacy_forms(
    documents: &[(String, Option<String>)],
    git_root: &Path,
    door: &ReadDoor,
    ids: &OldIds,
) -> (Vec<LegacyHit>, usize) {
    let paths: BTreeSet<&str> = documents.iter().map(|(p, _)| p.as_str()).collect();
    let mut hits = Vec::new();
    let mut unreadable = 0usize;
    for (rel_path, _) in documents {
        let Ok(text) = door.text(&git_root.join(rel_path)) else {
            unreadable += 1;
            continue;
        };
        let wiki: Vec<std::ops::Range<usize>> = grammar::extract_spanned(&text)
            .into_iter()
            .map(|s| s.range)
            .filter(|r| text.get(r.clone()).is_some_and(|t| t.starts_with("[[")))
            .collect();
        let own_id = ids.id_for(rel_path);
        let mut here: Vec<LegacyHit> = Vec::new();
        for span in extract::citation_spans(&text) {
            let Some(form) = form_of(span.kind) else {
                continue;
            };
            let in_grammar = span
                .range
                .as_ref()
                .is_some_and(|r| wiki.iter().any(|w| w.start <= r.start && r.end <= w.end));
            if in_grammar {
                continue;
            }
            let counted = match span.kind {
                CitationKind::ArtifactId => span.raw != own_id,
                CitationKind::RelPathLink => link_names_a_document(rel_path, &span.raw, &paths),
                _ => true,
            };
            if counted {
                here.push(LegacyHit {
                    rel_path: rel_path.clone(),
                    line: span.line,
                    form,
                    raw: span.raw,
                });
            }
        }
        here.sort_by(|a, b| (a.line, a.form, &a.raw).cmp(&(b.line, b.form, &b.raw)));
        hits.extend(here);
    }
    (hits, unreadable)
}

/// Whether a markdown link target written in the document at `src_rel` names a document of the
/// index: read from the repository root first (the house style), then from the citing file's
/// directory, as the old scanner reads it.
fn link_names_a_document(src_rel: &str, target: &str, paths: &BTreeSet<&str>) -> bool {
    let dir = src_rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    ["", dir]
        .iter()
        .filter_map(|base| joined(base, target))
        .any(|candidate| paths.contains(candidate.as_str()))
}

/// `base` (a repository-relative directory, `""` for the root) joined with `rel`, its `.` and `..`
/// segments resolved; `None` when `..` climbs out of the repository.
fn joined(base: &str, rel: &str) -> Option<String> {
    let mut stack: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop()?;
            }
            s => stack.push(s),
        }
    }
    Some(stack.join("/"))
}
