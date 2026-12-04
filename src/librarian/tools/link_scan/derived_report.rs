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
//! legacy form, nor is a hit in code: the grammar parses no code (spec § grammar "Escape"), so on
//! this path all code is literal. A bare token that names another document's entry is not
//! counted: the index keeps no row for it and most such words are prose. A path link's item names
//! the grammar form to use (`cite_as`) as the `[[key]]` of the document it resolves to, and a
//! `<stem>:TOKEN`'s as the `[[key:TOKEN]]` of the one document with that file stem; `cite_as` is
//! null where that key is shared or several documents have the stem.
//!
//! A 16-hex id is a `hex_id` whatever it names (K7: no instrument of this checkout can call one
//! dead), except the document's own id (the hash of its path at the git root or, in a
//! linked-worktree session, at the main checkout), which is skipped (the self-citation carve-out,
//! E4d-P8,
//! `legacy_id_verdict`). Its item names the grammar form to use (`cite_as`): the `[[key]]` of the
//! document of this checkout whose path the id is the hash of, at the git root or, in a
//! linked-worktree session, at the main checkout (`audit_doc_refs::rel_paths_of_ids`), where the
//! index gives that document a key no other document holds.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::extract::{self, CitationKind};
use super::{more_beyond, FindingWindow};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, CitationEdge};
use crate::librarian::identity::grammar;
use crate::librarian::read_door::ReadDoor;
use crate::librarian::tools::audit_doc_refs::{self, resolver::legacy_id_verdict, Verdict};
use crate::librarian::tools::derived_read::NodeNames;
use crate::librarian::tools::doc_ref::OldIds;
use crate::librarian::tools::get_derived::read_fresh;
use crate::librarian::tools::{managed_roots, ToolContext};

/// The refusal of `write=true` on a checkout that reads its derived index (E4d-R5).
pub(super) const WRITE_REFUSAL: &str = "link_scan write=true is refused: the derived index \
      derives every citation edge from the files on each read, so \
     there are no rows to materialize or prune. To change an edge, edit the citing file (cite a \
     document as [[key]], an entry as [[key:TOKEN]]); for the report, omit write.";

/// The refusal of a scope wider than the checkout: the index is one checkout's, and an answer for
/// the checkout alone would read as one for the wider scope.
pub(super) const SCOPE_REFUSAL: &str = "link_scan on this checkout reads its derived index, which \
     covers this checkout only: omit scope or pass scope=\"project\".";

const HINT: &str = "report of this checkout's derived index: citation edges come from the files \
     on every read, so there is nothing to write. Fix a dangling, ambiguous or malformed citation \
     by editing its file; cite a hex_id, path_link or stem_token as its cite_as, the [[key]] or \
     [[key:TOKEN]] of the document it names; a null cite_as means the key is shared, the stem is \
     not unique, or the form names no keyed document of the index; a hex_id names a document of \
     this checkout only when it is the hash of that document's path. Code is literal: no form \
     in code is counted.";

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
        CitationKind::ArtifactId => Some(HEX_ID),
        CitationKind::RelPathLink => Some("path_link"),
        CitationKind::CrossRepoToken => Some("stem_token"),
        CitationKind::MalformedQualifier => Some("double_qualified"),
        CitationKind::EntryToken => None,
    }
}

/// The report of `project`'s derived index, its finding arrays cut to `window`. The index is read
/// on a blocking thread ([`read_fresh`]), refreshed with no catalog lock held. It reads nothing of
/// the old catalog.
pub(super) async fn report(
    ctx: &ToolContext,
    project: &CurrentProject,
    window: FindingWindow,
) -> Result<Value> {
    let door = ReadDoor::new(managed_roots(ctx));
    let git_root = project.git_root.clone();
    let main_root = project.main_root.clone();
    read_fresh(project, move |fresh| {
        let ids = LegacyIds {
            own: std::iter::once(git_root.as_path())
                .chain(main_root.as_deref())
                .map(OldIds::for_root)
                .collect(),
            main_root: main_root.as_deref(),
        };
        build(&fresh.conn, &git_root, &door, &ids, window)
    })
    .await
}

/// How the report reads 16-hex ids: `own` gives each document's own ids (the self-citation
/// carve-out), the hash of its path at the git root and, in a linked-worktree session, at the main
/// checkout; `main_root` is that second root, whose paths the prose's ids were minted at.
struct LegacyIds<'a> {
    own: Vec<OldIds>,
    main_root: Option<&'a Path>,
}

fn build(
    conn: &rusqlite::Connection,
    git_root: &Path,
    door: &ReadDoor,
    ids: &LegacyIds<'_>,
    window: FindingWindow,
) -> Result<Value> {
    let mut names = NodeNames::new(conn)?;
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
    let (ambiguous, ambiguous_total) = arm(&AMBIGUOUS)?;
    let (cross_repo, cross_repo_total) = arm(&CROSS_REPO)?;
    let (malformed, malformed_total) = arm(&MALFORMED)?;
    let documents = query::document_keys(conn)?;
    let (legacy, unreadable) = legacy_forms(&documents, git_root, door, &ids.own);
    let rests_on_unresolvable = citations
        .iter()
        .filter(|c| c.rel == "rests_on" && c.kind != "cross_repo")
        .count();

    // Dangling: the unresolved key and token citations, by citing path, then citation order.
    let (dangling, dangling_total) = arm(&DANGLING)?;

    // The grammar form of each legacy form that names a document (`CITED_AS`), where the index
    // gives that document a key no other document holds: a 16-hex id's `[[key]]`, of the document
    // whose path it is the hash of (at the git root, or in a linked-worktree session at the main
    // checkout); a path link's `[[key]]`, of the document it resolves to; a `<stem>:TOKEN`'s
    // `[[key:TOKEN]]`, of the one document with that file stem.
    let hex_ids: BTreeSet<&str> = legacy
        .iter()
        .filter(|h| h.form == HEX_ID)
        .map(|h| h.raw.as_str())
        .collect();
    let rel_of = if hex_ids.is_empty() {
        HashMap::new()
    } else {
        let roots: Vec<&Path> = std::iter::once(git_root).chain(ids.main_root).collect();
        audit_doc_refs::rel_paths_of_ids(
            &roots,
            documents.iter().map(|(rel, _)| rel.as_str()),
            &hex_ids,
        )
    };
    let mut holders: HashMap<&str, usize> = HashMap::new();
    for key in documents.iter().filter_map(|(_, k)| k.as_deref()) {
        *holders.entry(key).or_default() += 1;
    }
    let key_at: HashMap<&str, &str> = documents
        .iter()
        .filter_map(|(rel, k)| Some((rel.as_str(), k.as_deref()?)))
        .filter(|(_, k)| holders.get(k) == Some(&1))
        .collect();
    let cite_as = |hit: &LegacyHit| -> Option<String> {
        match hit.form {
            HEX_ID => {
                let key = key_at.get(rel_of.get(&hit.raw)?.as_str())?;
                Some(format!("[[{key}]]"))
            }
            "path_link" => Some(format!("[[{}]]", key_at.get(hit.target.as_deref()?)?)),
            "stem_token" => {
                let key = key_at.get(hit.target.as_deref()?)?;
                let (_, token) = hit.raw.rsplit_once(':')?;
                Some(format!("[[{key}:{token}]]"))
            }
            _ => None,
        }
    };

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
        if CITED_AS.contains(&hit.form) {
            obj.insert("cite_as".into(), json!(cite_as(hit)));
        }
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
            // The unresolved key and token citations.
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

/// The findings of `items` that fall in `window`, rendered, and the total: only the shown
/// findings are rendered (naming a document reads the index).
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

/// The form of a 16-hex id.
const HEX_ID: &str = "hex_id";
/// The legacy forms whose item carries `cite_as`: the grammar form to use, or null where the
/// document's key is shared, no document is named, or (for a `<stem>:TOKEN`) several documents
/// have the stem. A double-qualified token has no grammar form.
const CITED_AS: [&str; 3] = [HEX_ID, "path_link", "stem_token"];

/// One legacy form in a document.
struct LegacyHit {
    rel_path: String,
    line: u32,
    form: &'static str,
    raw: String,
    /// The document of the index the form names, for its grammar form (`cite_as`): for a path
    /// link the document it resolves to, for a `<stem>:TOKEN` the one document with that file stem
    /// (`None` when several have it). A 16-hex id is named by the hash of a path instead.
    target: Option<String>,
}

/// The legacy forms of every document, by path (byte order), then line, form and text; and the
/// number of documents whose file could not be read. A hit in code is none: with a derived index
/// all code is literal (spec § grammar "Escape"), and `citation_spans` already skips fenced and
/// indented code, so a hit it marks `in_code` (inline code) is dropped here.
fn legacy_forms(
    documents: &[(String, Option<String>)],
    git_root: &Path,
    door: &ReadDoor,
    own: &[OldIds],
) -> (Vec<LegacyHit>, usize) {
    let paths: BTreeSet<&str> = documents.iter().map(|(p, _)| p.as_str()).collect();
    // File stem -> the documents with that stem: a `<stem>:TOKEN` names a document only where its
    // stem is one document's (the old scanner's `by_stem`, read over the index's documents).
    let mut by_stem: HashMap<&str, Vec<&str>> = HashMap::new();
    for rel in paths.iter().copied() {
        if let Some(stem) = Path::new(rel).file_stem().and_then(|s| s.to_str()) {
            by_stem.entry(stem).or_default().push(rel);
        }
    }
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
        let own_ids: Vec<String> = own.iter().map(|ids| ids.id_for(rel_path)).collect();
        let mut here: Vec<LegacyHit> = Vec::new();
        for span in extract::citation_spans(&text) {
            if span.in_code {
                continue;
            }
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
            let mut target = None;
            let counted = match span.kind {
                CitationKind::ArtifactId => own_ids
                    .iter()
                    .all(|own_id| legacy_id_verdict(&span.raw, own_id) != Verdict::Resolved),
                CitationKind::RelPathLink => {
                    target = linked_document(rel_path, &span.raw, &paths);
                    target.is_some()
                }
                CitationKind::CrossRepoToken => {
                    target = span.raw.rsplit_once(':').and_then(|(stem, _)| {
                        match by_stem.get(stem).map(Vec::as_slice) {
                            Some([only]) => Some((*only).to_owned()),
                            _ => None,
                        }
                    });
                    true
                }
                _ => true,
            };
            if counted {
                here.push(LegacyHit {
                    rel_path: rel_path.clone(),
                    line: span.line,
                    form,
                    raw: span.raw,
                    target,
                });
            }
        }
        here.sort_by(|a, b| (a.line, a.form, &a.raw).cmp(&(b.line, b.form, &b.raw)));
        hits.extend(here);
    }
    (hits, unreadable)
}

/// The document of the index a markdown link target written in the document at `src_rel` names:
/// read from the repository root first (the house style), then from the citing file's directory,
/// as the old scanner reads it; `None` when it names none.
fn linked_document(src_rel: &str, target: &str, paths: &BTreeSet<&str>) -> Option<String> {
    let dir = src_rel.rsplit_once('/').map_or("", |(dir, _)| dir);
    ["", dir]
        .iter()
        .filter_map(|base| joined(base, target))
        .find(|candidate| paths.contains(candidate.as_str()))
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
