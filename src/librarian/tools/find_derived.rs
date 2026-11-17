//! The page of a structured `doc(find)` at effective scope `project` when the call reads the
//! checkout's derived index (E4a Task 6, E4a-R9).
//!
//! [`derived_page`] lists the documents of the checkout's committed files and working tree,
//! filtered by the caller's AST as `filter::eval_catalog` matches it (E4a-R19) and ordered as
//! E4a-R9 rules. Everything else of `find` stays on the old catalog: `semantic`, the scopes
//! `repo`, `umbrella` and `all`, the widening hints, the `augmented` id list (E4a-R8), and the
//! claim hint. The page's ids are the old ids (E4a-R8), so those facts are read by them.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::doc_ref::old_ids;
use super::find::PageItem;
use super::get_derived::read_fresh;
use super::ToolContext;
use crate::librarian::catalog::artifact::ArtifactRow;
use crate::librarian::catalog::{augmentation, Catalog};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, DocumentRow};
use crate::librarian::filter::{self, FilterNode};

/// What a document of the derived index adds to its [`PageItem`]'s row.
pub(super) struct DerivedFacts {
    /// The document's key; `None` for a file whose name gives none.
    pub key: Option<String>,
    /// The document is in the working-tree layer (E4a-R15).
    pub uncommitted: bool,
    /// Milliseconds of the newest `doc_history.committed_at` of the document, `None` without
    /// history: a value of the history CACHE (E4a-R15), which the item shows as `updated_at`.
    pub updated_at_ms: Option<i64>,
}

/// One page of the derived documents that match, with what the rest of `find` needs of the whole
/// match set.
pub(super) struct DerivedPage {
    /// The page, in E4a-R9's order.
    pub items: Vec<PageItem>,
    /// What `find`'s hints read of the whole match set.
    pub counts: DerivedCounts,
    /// The matches by kind (the cold-call `catalog` summary).
    pub by_kind: BTreeMap<String, usize>,
    /// The old ids of every match (the summary's `augmented` count).
    pub matched_ids: Vec<String>,
}

/// The counts of the derived path that `find`'s hints of this scope are measured from.
#[derive(Clone, Copy)]
pub(super) struct DerivedCounts {
    /// How many documents match in all (`more_in_scope`).
    pub total: usize,
    /// How many documents the archived-hide keeps off the page (`hidden_archived`); `None` when
    /// the call hides nothing ([`ArchivedCount::NotHidden`]).
    pub hidden_archived: Option<usize>,
}

/// Whether the page hides archived documents, and so whether [`derived_page`] counts them.
pub(super) enum ArchivedCount<'a> {
    /// Nothing is hidden: `include_archived`, or the caller's filter constrains `status`.
    NotHidden,
    /// `find`'s archived-hide is part of the filter; this is the caller's filter without it
    /// (`None`: no filter, every document in scope). The documents it matches and the page's
    /// filter does not are the hidden ones.
    Hidden(Option<&'a FilterNode>),
}

impl DerivedPage {
    /// The cold-call `catalog` summary on the derived path: the derived documents in scope
    /// (`total`, `by_kind`), and the old catalog's augmentation rows among their old ids
    /// (`augmented`, E4a-R8).
    pub(super) fn catalog_summary(&self, cat: &Catalog) -> Result<Value> {
        let augmented_ids: HashSet<String> = augmentation::list_all_ids(cat)?.into_iter().collect();
        let augmented = self
            .matched_ids
            .iter()
            .filter(|id| augmented_ids.contains(*id))
            .count();
        Ok(json!({
            "total": self.counts.total,
            "by_kind": self.by_kind,
            "augmented": augmented,
        }))
    }
}

/// The documents of `project`'s checkout that `filter` matches, the page `offset..offset + limit`
/// of them, and their counts.
///
/// `filter` is `find`'s `base`: the caller's AST with the `kind`/`status` shortcuts, the
/// `rel_path` lift, the archived-hide and the `augmented` id list merged in, before `apply_scope`
/// (whose `abs_path` prefixes and worktree exclusion describe the old catalog's rows). It is
/// refused as `compile` refuses it, with `key` accepted too ([`filter::check_allowed`]), whatever
/// the documents in scope, and each document is matched as [`document_json`] shapes it. A project
/// that is a subdirectory of its git root keeps the documents under it only; `rel_path` stays
/// relative to the git root there, so `docs/a.md` of project `sub` is matched as `sub/docs/a.md`
/// (E4a-R19).
///
/// With [`ArchivedCount::Hidden`], the documents the caller's filter matches without the
/// archived-hide are counted over the same documents, and the difference is
/// [`DerivedCounts::hidden_archived`].
///
/// The order is E4a-R9's, a total one: uncommitted documents first, then `updated_at` descending
/// (a document with no history after every dated one), then `rel_path` ascending.
///
/// The index is opened, refreshed and read on a blocking thread with no catalog lock held
/// ([`read_fresh`]); the old ids come from one read of the old catalog after it ([`old_ids`]).
pub(super) async fn derived_page(
    ctx: &ToolContext,
    project: &CurrentProject,
    filter: Option<&FilterNode>,
    archived: ArchivedCount<'_>,
    limit: usize,
    offset: usize,
) -> Result<DerivedPage> {
    let unhidden = match archived {
        ArchivedCount::NotHidden => None,
        ArchivedCount::Hidden(unhidden) => Some(unhidden),
    };
    for f in [filter, unhidden.flatten()].into_iter().flatten() {
        filter::check_allowed(f, &["key"])?;
    }
    let documents = read_fresh(project, |fresh| Ok(query::documents(&fresh.conn)?)).await?;
    let ids = old_ids(ctx, project)?;
    let under = subdirectory_prefix(project)?;

    let mut matched: Vec<(DocumentRow, String)> = Vec::new();
    let mut unhidden_matches = 0usize;
    for document in documents {
        if under
            .as_deref()
            .is_some_and(|prefix| !document.rel_path.starts_with(prefix))
        {
            continue;
        }
        let id = ids.id_for(&document.rel_path);
        let abs_path = project.git_root.join(&document.rel_path);
        let entry = document_json(&document, &id, &abs_path);
        let matches =
            |f: Option<&FilterNode>| f.map_or(Ok(true), |f| filter::eval_catalog(f, &entry));
        if let Some(unhidden) = unhidden {
            if matches(unhidden)? {
                unhidden_matches += 1;
            }
        }
        if matches(filter)? {
            matched.push((document, id));
        }
    }
    matched.sort_by(|(a, _), (b, _)| {
        b.uncommitted
            .cmp(&a.uncommitted)
            .then_with(|| match (a.updated_at_ms, b.updated_at_ms) {
                (Some(x), Some(y)) => y.cmp(&x),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });

    let total = matched.len();
    let counts = DerivedCounts {
        total,
        hidden_archived: unhidden.map(|_| unhidden_matches.saturating_sub(total)),
    };
    let mut by_kind = BTreeMap::new();
    for (document, _) in &matched {
        *by_kind.entry(document.kind.clone()).or_insert(0) += 1;
    }
    let matched_ids = matched.iter().map(|(_, id)| id.clone()).collect();
    let items = matched
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(document, id)| page_item(project, document, id))
        .collect();
    Ok(DerivedPage {
        items,
        counts,
        by_kind,
        matched_ids,
    })
}

/// `"<dir>/"` for a project that is the subdirectory `<dir>` of its git root, `None` for a project
/// that is its git root.
fn subdirectory_prefix(project: &CurrentProject) -> Result<Option<String>> {
    let Ok(rel) = project.abs_path.strip_prefix(&project.git_root) else {
        anyhow::bail!("internal: the current project is not inside its git root");
    };
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Ok((!parts.is_empty()).then(|| format!("{}/", parts.join("/"))))
}

/// The JSON a document is matched as (E4a-R19): the fields of `compile`'s field list and `key`.
/// `tags` and `owners` are always arrays; a scalar the document has not got and a time it has
/// not got are absent keys, never `null`. `rel_path` is the repository-relative path, `abs_path`
/// the git root joined with it (forward slashes, as the old catalog stores it), `id` the old id.
fn document_json(document: &DocumentRow, id: &str, abs_path: &Path) -> Map<String, Value> {
    let mut entry = Map::new();
    entry.insert("id".into(), json!(id));
    entry.insert("kind".into(), json!(document.kind));
    entry.insert("status".into(), json!(document.status));
    entry.insert("confidence".into(), json!(document.confidence));
    entry.insert("tags".into(), json!(document.tags));
    entry.insert("owners".into(), json!(document.owners));
    entry.insert("rel_path".into(), json!(document.rel_path));
    entry.insert(
        "abs_path".into(),
        json!(crate::util::fs::RepoPath::from(abs_path).into_string()),
    );
    for (field, value) in [
        ("key", &document.key),
        ("title", &document.title),
        ("topic", &document.topic),
        ("time_scope", &document.time_scope),
    ] {
        if let Some(value) = value {
            entry.insert(field.into(), json!(value));
        }
    }
    for (field, value) in [
        ("created_at", document.created_at_ms),
        ("updated_at", document.updated_at_ms),
    ] {
        if let Some(value) = value {
            entry.insert(field.into(), json!(value));
        }
    }
    entry
}

/// The [`PageItem`] of a matched document: its row carries the old id, the absolute path and the
/// index's metadata (the row's two times are 0: rendering reads [`DerivedFacts`] instead).
fn page_item(project: &CurrentProject, document: DocumentRow, id: String) -> PageItem {
    let derived = DerivedFacts {
        key: document.key,
        uncommitted: document.uncommitted,
        updated_at_ms: document.updated_at_ms,
    };
    PageItem {
        row: ArtifactRow {
            id,
            abs_path: project.git_root.join(&document.rel_path),
            kind: document.kind,
            status: document.status,
            title: document.title,
            owners: document.owners,
            tags: document.tags,
            topic: document.topic,
            time_scope: document.time_scope,
            source: None,
            created_at: 0,
            updated_at: 0,
            file_mtime: 0,
            file_sha256: String::new(),
            confidence: document.confidence,
        },
        distance: None,
        chunk: None,
        derived: Some(derived),
    }
}

#[cfg(test)]
#[path = "find_derived_tests.rs"]
mod find_derived_tests;
