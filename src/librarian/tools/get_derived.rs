//! What `doc(get)` reads when the call reads the checkout's derived index (E4a Task 5).
//!
//! [`subject`] resolves `get`'s `id` itself (`resolve_doc_refs` leaves it as given there,
//! E4a-R14). A document of the index gives the answer's head block and an [`ArtifactRow`] built
//! from the index, so the rest of `get::call` (the body through the read door, `freshness`,
//! `preview::extract`, `readme_table`) runs unchanged; the old catalog's facts (augmentation,
//! observations, provenance, the overlay hint, `entry_filter`) are read by the subject's old id
//! (E4a-R8). The events are not among them: the two event facts of the answer (`latest_event` and
//! the freshness inputs) are read from the index's `event` table, the store `event_list` reads
//! (E4b2-R5). Neither are the links: `links` and `entry_links` are the index's `edge` rows from
//! and to the document ([`links_of`], E4d-R6), with [`LINKS_NOTE`] saying what they leave out.

use anyhow::Result;
use serde_json::{json, Value};

use super::derived_read::{DocNames, NodeNames};
use super::doc_ref::{old_ids, resolve_for_read, OldIds, ReadResolution};
use super::{derived_checkout, LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::artifact::ArtifactRow;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, EdgeRecord, EventRecord};
use crate::librarian::derived::reader::{open_fresh, Fresh};

/// What a `doc(get)` call reads.
pub(super) enum Subject {
    /// The old catalog's row with this id serves the whole call: the context does not read the
    /// derived index (the id is the one `resolve_doc_refs` gave), or the index sends a hex id to
    /// the old catalog ([`ReadResolution::OldCatalog`], E4a-R18).
    OldCatalog(String),
    /// A document of the checkout's derived index.
    Derived(Box<Derived>),
}

/// A document of the checkout's derived index, as `get::call` reads it.
pub(super) struct Derived {
    /// `id` is the old id (E4a-R8), `abs_path` the git root joined with the document's path, the
    /// metadata the index's, `file_mtime` the file's own (milliseconds; 0 when the filesystem
    /// gives none).
    pub row: ArtifactRow,
    /// The answer's head block.
    pub head: Value,
    /// The newest event section of the document, any kind (E4b2-R5).
    pub latest_event: Option<EventRecord>,
    /// The `created_at_ms` of the newest `reviewed` event section: the freshness input
    /// `latest_reviewed_at`.
    pub latest_reviewed_at: Option<i64>,
    /// The `head_commit` of the newest `reviewed` event section that carries one: the
    /// `refreshed_at_commit` of the provenance when the augmentation has none.
    pub reviewed_head_commit: Option<String>,
    /// The document is superseded: its status is `superseded`, or a `superseded_by` event section
    /// exists anywhere in its history (the old catalog's `has_kind` rule).
    pub superseded: bool,
    /// The document's links, when the call asked for them (E4d-R6).
    pub links: Option<DerivedLinks>,
}

/// What a `doc(get, include_links=true)` call asks of the links: `links_direction` as given
/// (`out`, `in` or `both`; `None` is `both`) and `links_rel` (`None` keeps every relation).
pub(super) struct LinkQuery {
    pub direction: Option<String>,
    pub rel: Option<String>,
}

/// The links of a document of the index (E4d-R6).
pub(super) struct DerivedLinks {
    /// `{outgoing, incoming}`: the resolved edges from and to the document, `file` and `entry`.
    pub links: Value,
    /// `{outgoing, incoming}` of the `entry` edges, each with its `token`; `None` when both are
    /// empty, as the old path leaves `entry_links` out.
    pub entry_links: Option<Value>,
}

/// The hint a derived `get` with links carries (E4d-R6): the index holds the citations the files
/// write, so what lives only in the old catalog, or is written in a form the grammar does not take,
/// is not a link here until the cutover writes it into the files.
pub(super) const LINKS_NOTE: &str = "links come from this checkout's derived index: the \
     citations its files write ([[key]], [[key:TOKEN]], a bare token of the document, a relation \
     line). Not shown until the cutover writes them into files: links recorded in the catalog \
     alone (by doc(link) before it wrote relation lines, or where it skipped the line: \
     supersedes, implements, relates, related, peer_of, worktree_of), entry cites written by \
     append_entry, and citations by a 16-hex id, a markdown path link or <stem>:TOKEN";

/// The links of the document at `rel_path`, whose key is `key`, over the index `conn`: outgoing
/// from [`query::edges_from`], incoming from [`query::edges_to`] (none for a keyless document,
/// which no citation can name). Each item names the document at the edge's other end by `key` and
/// `rel_path`, its old `id` only where the key cannot address it ([`NodeNames`], E4c2-R3), with
/// the edge's `rel`, `kind` and `line`; `entry_links` keeps the `entry` edges and adds `token`.
/// `links_direction` and `links_rel` narrow both. A direction other than `out`, `in` and `both` is
/// refused as the old path refuses it.
fn links_of(
    conn: &rusqlite::Connection,
    rel_path: &str,
    key: Option<&str>,
    q: &LinkQuery,
    ids: &OldIds,
) -> Result<DerivedLinks> {
    let direction = super::get::checked_links_direction(q.direction.as_deref())?;
    let keep = |e: &EdgeRecord| q.rel.as_deref().is_none_or(|r| e.rel == r);
    let outgoing: Vec<EdgeRecord> = if direction == "in" {
        Vec::new()
    } else {
        query::edges_from(conn, rel_path)?
            .0
            .into_iter()
            .filter(keep)
            .collect()
    };
    let incoming: Vec<EdgeRecord> = match (direction, key) {
        ("out", _) | (_, None) => Vec::new(),
        (_, Some(key)) => query::edges_to(conn, key)?
            .into_iter()
            .filter(keep)
            .collect(),
    };
    let mut names = NodeNames::new(conn, ids)?;
    let mut item = |other: &str, e: &EdgeRecord, with_token: bool| -> Result<Value> {
        let mut obj = names.object(other)?;
        obj.insert("rel".into(), json!(e.rel));
        obj.insert("kind".into(), json!(e.kind));
        obj.insert("line".into(), json!(e.line));
        if with_token {
            obj.insert("token".into(), json!(e.token));
        }
        Ok(Value::Object(obj))
    };
    let mut side =
        |edges: &[EdgeRecord], outward: bool, entries_only: bool| -> Result<Vec<Value>> {
            edges
                .iter()
                .filter(|e| !entries_only || e.kind == "entry")
                .map(|e| {
                    let other = if outward {
                        &e.dst_rel_path
                    } else {
                        &e.src_rel_path
                    };
                    item(other, e, entries_only)
                })
                .collect()
        };
    let links = json!({
        "outgoing": side(&outgoing, true, false)?,
        "incoming": side(&incoming, false, false)?,
    });
    let (entry_out, entry_in) = (side(&outgoing, true, true)?, side(&incoming, false, true)?);
    let entry_links = (!entry_out.is_empty() || !entry_in.is_empty())
        .then(|| json!({"outgoing": entry_out, "incoming": entry_in}));
    Ok(DerivedLinks { links, entry_links })
}

/// The subject of `doc(get, id=<id>)`.
///
/// With no derived checkout ([`derived_checkout`] is `None`), `id` as given, for the old catalog.
/// Otherwise the checkout's index is opened and refreshed ([`open_fresh`], on a blocking thread and
/// with no catalog lock held, E4a-R20) and `id` is resolved over it ([`resolve_for_read`], whose
/// refusals never name `reindex`, E4a-R10). A refusal of the open is passed on; any other error of
/// it becomes a recoverable refusal that carries its outermost message only (an inner git message
/// can name an absolute path). With `links`, the document's links are read over the same open
/// index ([`links_of`]).
pub(super) async fn subject(
    ctx: &ToolContext,
    id: &str,
    links: Option<&LinkQuery>,
) -> Result<Subject> {
    let Some(project) = derived_checkout(ctx)? else {
        return Ok(Subject::OldCatalog(id.to_string()));
    };
    let fresh = read_fresh(project, Ok).await?;
    let target = match resolve_for_read(ctx, project, &fresh, "id", id)? {
        ReadResolution::OldCatalog { id } => return Ok(Subject::OldCatalog(id)),
        ReadResolution::Checkout(target) => target,
    };
    let Some(document) = query::document_at(&fresh.conn, &target.rel_path)? else {
        anyhow::bail!(
            "internal: the read target `{}` is not a document of the derived index",
            target.rel_path
        );
    };

    let abs_path = project.git_root.join(&target.rel_path);
    let file_mtime = std::fs::metadata(&abs_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    let mut head = json!({
        "id": target.old_id,
        "abs_path": abs_path.display().to_string(),
        "kind": document.kind,
        "status": document.status,
        "title": document.title,
        "owners": document.owners,
        "tags": document.tags,
        "topic": document.topic,
        "time_scope": document.time_scope,
        // `created_at` is the RECORD for an entry document (its frontmatter `created` date at
        // 00:00:00 UTC, in milliseconds) and a CACHE value for every other document; `updated_at`
        // is a CACHE value for all (E4a-R15). A cache value comes from `doc_history.committed_at`
        // in milliseconds, the newest row and the `added` row, `null` when there is none; the
        // cache `created_at` is also `null` in a shallow history, where the `added` row is the
        // graft commit. Status history and authorship are not read from the cache: an entry
        // document keeps them in its entry file, and an ordinary document has no entry file.
        "created_at": document.created_at_ms,
        "updated_at": document.updated_at_ms,
    });
    // `key` (or `null`) and the git-root-relative `rel_path` (E4c1-R4); `abs_path` goes, and `id`
    // goes when the key addresses the document: one document of the index holds it (E4c2-R3).
    let holders = match document.key.as_deref() {
        Some(key) => query::documents_with_key(&fresh.conn, key)?.len(),
        None => 0,
    };
    let names = DocNames::from_row(&document).shared(holders);
    if let Some(obj) = head.as_object_mut() {
        names.put(obj);
    }
    if document.uncommitted {
        head["uncommitted"] = json!(true);
    }
    // The note sends the caller to `[[key]]`, so only where that key names this document alone
    // (M7): a keyless or shared-key document keeps its `id` and gets no note.
    if let (true, Some(key), false) = (target.hex_input, document.key.as_deref(), names.needs_id) {
        // E4a-R11: the input as given, without its outer whitespace (`classify` trims it so).
        let hex = id.trim_matches(|c: char| c.is_ascii_whitespace());
        head["id_note"] = json!(format!(
            "`{hex}` is a 16-hex id; this document's key is `{key}`, so pass id=\"[[{key}]]\""
        ));
    }
    let latest_event = query::events_of(&fresh.conn, &target.rel_path, None, None, None, 1)?
        .into_iter()
        .next();
    // A document holds few `reviewed` events, and the newest one with a head commit is wanted.
    let reviewed = query::events_of(
        &fresh.conn,
        &target.rel_path,
        Some(&["reviewed".to_owned()]),
        None,
        None,
        usize::MAX,
    )?;
    let latest_reviewed_at = reviewed.first().map(|e| e.created_at_ms);
    let reviewed_head_commit = reviewed.into_iter().find_map(|e| e.head_commit);
    // The old catalog's rule, over the whole history: a `superseded_by` event section anywhere,
    // not only the newest one, so a later event does not hide it. The index has no such section
    // today (E4b2-R4), so the status says it too (E4b2-R5).
    let superseded = document.status == "superseded"
        || !query::events_of(
            &fresh.conn,
            &target.rel_path,
            Some(&["superseded_by".to_owned()]),
            None,
            None,
            1,
        )?
        .is_empty();
    let links = match links {
        Some(q) => {
            let ids = old_ids(ctx, project)?;
            Some(links_of(
                &fresh.conn,
                &target.rel_path,
                document.key.as_deref(),
                q,
                &ids,
            )?)
        }
        None => None,
    };
    let row = ArtifactRow {
        id: target.old_id,
        abs_path,
        kind: document.kind,
        status: document.status,
        title: document.title,
        owners: document.owners,
        tags: document.tags,
        topic: document.topic,
        time_scope: document.time_scope,
        source: None,
        created_at: document.created_at_ms.unwrap_or(0),
        updated_at: document.updated_at_ms.unwrap_or(0),
        file_mtime,
        file_sha256: String::new(),
        confidence: document.confidence,
    };
    Ok(Subject::Derived(Box::new(Derived {
        row,
        head,
        latest_event,
        latest_reviewed_at,
        reviewed_head_commit,
        superseded,
        links,
    })))
}

/// `read` over the derived index of `project`'s checkout, opened and refreshed by [`open_fresh`]:
/// both run on a blocking thread, with no catalog lock held (E4a-R20), and give back owned data.
/// A refusal is passed on; any other error becomes a recoverable refusal that carries its
/// outermost message only (an inner git message can name an absolute path), and its full chain is
/// logged server-side at `warn` so a cause such as `SQLITE_BUSY` or an I/O error stays
/// diagnosable. A panic of the thread stays a plain error: it is a bug.
pub(super) async fn read_fresh<T: Send + 'static>(
    project: &CurrentProject,
    read: impl FnOnce(Fresh) -> Result<T> + Send + 'static,
) -> Result<T> {
    let git_root = project.git_root.clone();
    tokio::task::spawn_blocking(move || {
        #[cfg(test)]
        count_open(&git_root);
        read(open_fresh(&git_root)?)
    })
    .await
    .map_err(|e| anyhow::anyhow!("reading the derived index of this checkout failed: {e}"))?
    .map_err(refuse_unless_recoverable)
}

/// A refusal is passed on; any other error becomes a recoverable refusal that carries its
/// outermost message only (an inner git message can name an absolute path), its full chain logged
/// at `warn` ([`read_fresh`]).
pub(super) fn refuse_unless_recoverable(e: anyhow::Error) -> anyhow::Error {
    if e.downcast_ref::<LibrarianRecoverableError>().is_some() {
        e
    } else {
        tracing::warn!("reading the derived index of this checkout failed: {e:#}");
        LibrarianRecoverableError::new(format!(
            "the derived index of this checkout could not be read: {e}"
        ))
    }
}

/// How often [`read_fresh`] opened the index of each git root, in this process. Keyed by root, not
/// one counter: tests run in parallel in one process, each in its own temp checkout, and the open
/// runs on a blocking thread, so a thread-local would not see it.
#[cfg(test)]
static OPENS: std::sync::Mutex<std::collections::BTreeMap<std::path::PathBuf, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

#[cfg(test)]
fn count_open(git_root: &std::path::Path) {
    *OPENS
        .lock()
        .unwrap()
        .entry(git_root.to_path_buf())
        .or_default() += 1;
}

/// How often [`read_fresh`] has opened the index of `git_root` (a test reads the difference).
#[cfg(test)]
pub(super) fn opens_of(git_root: &std::path::Path) -> usize {
    OPENS.lock().unwrap().get(git_root).copied().unwrap_or(0)
}
