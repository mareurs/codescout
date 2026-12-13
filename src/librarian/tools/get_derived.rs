//! What `doc(get)` reads when the call reads the checkout's derived index (E4a Task 5).
//!
//! [`subject`] resolves `get`'s `id` itself (`refuse_read_with_no_index` leaves it as given there,
//! E4a-R14). A document of the index gives the answer's head block and an [`ArtifactRow`] built
//! from the index, so the rest of `get::call` (the body through the read door, `freshness`,
//! `preview::extract`, `readme_table`) runs unchanged. The
//! two event facts of the answer (`latest_event` and
//! the freshness inputs) are read from the index's `event` table, the store `event_list` reads
//! (E4b2-R5). So are the links: `links` and `entry_links` are the index's `edge` rows from
//! and to the document ([`links_of`], E4d-R6), with [`LINKS_NOTE`] saying what they leave out.

use anyhow::Result;
use serde_json::{json, Value};

use super::derived_read::{DocNames, NodeNames};
use super::doc_ref::resolve_for_read;
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, EdgeRecord, EventRecord};
use crate::librarian::derived::reader::{open_fresh, Fresh};
use crate::librarian::preview::row::ArtifactRow;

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
    /// The `content_sha256` of the newest `reviewed` event section (`None` when it recorded none):
    /// the freshness input `reviewed_digest`.
    pub reviewed_digest: Option<String>,
    /// The digest of the document's text outside its event sections as the file reads now (`None`
    /// when the file cannot be read): the freshness input `content_digest`.
    pub content_digest: Option<String>,
    /// The `head_commit` of the newest `reviewed` event section that carries one: the
    /// `refreshed_at_commit` of the provenance.
    pub reviewed_head_commit: Option<String>,
    /// The shape its committed sidecar gives, when it has one with a prompt.
    pub augmentation: Option<query::AugmentationRecord>,
    /// The document is superseded: its status is `superseded`, or a `superseded_by` event section
    /// exists anywhere in its history.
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
/// write in the grammar, and a form the grammar does not take is no link.
pub(super) const LINKS_NOTE: &str = "links come from this checkout's derived index: the \
     citations its files write ([[key]], [[key:TOKEN]], a bare token of the document, a relation \
     line, an entry's Cites line). A citation by a 16-hex id, a markdown path link or \
     <stem>:TOKEN is no link";

/// The links of the document at `rel_path`, whose key is `key`, over the index `conn`: outgoing
/// from [`query::edges_from`], incoming from [`query::edges_to`] (none for a keyless document,
/// which no citation can name). Each item names the document at the edge's other end by `key` and
/// `rel_path`, never a 16-hex `id` ([`NodeNames`], E4c2-R3, K3), with
/// the edge's `rel`, `kind` and `line`; `entry_links` keeps the `entry` edges and adds `token`.
/// `links_direction` and `links_rel` narrow both. A direction other than `out`, `in` and `both` is
/// refused as the old path refuses it.
fn links_of(
    conn: &rusqlite::Connection,
    rel_path: &str,
    key: Option<&str>,
    q: &LinkQuery,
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
    let mut names = NodeNames::new(conn)?;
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

/// The subject of `doc(get, id=<id>)`: a document of the checkout's derived index.
///
/// The checkout's index is opened and refreshed ([`read_fresh`], on a blocking thread and with no
/// catalog lock held, E4a-R20) and `id` is resolved over it ([`resolve_for_read`], whose refusals
/// never name `reindex`, E4a-R10). A call with no checkout that has opted in is refused
/// ([`derived_checkout_for_read`](super::derived_checkout_for_read)). A refusal of the open is
/// passed on; any other error of it becomes a recoverable refusal that carries its outermost
/// message only (an inner git message can name an absolute path). With `links`, the document's
/// links are read over the same open index ([`links_of`]).
pub(super) async fn subject(
    ctx: &ToolContext,
    id: &str,
    links: Option<&LinkQuery>,
) -> Result<Derived> {
    let project = super::derived_checkout_for_read(ctx)?;
    let fresh = read_fresh(project, Ok).await?;
    let target = resolve_for_read(project, &fresh, "id", id)?;
    let Some(document) = query::document_at(&fresh.conn, &target.rel_path)? else {
        anyhow::bail!(
            "internal: the read target `{}` is not a document of the derived index",
            target.rel_path
        );
    };

    let abs_path = project.git_root.join(&target.rel_path);
    let content_digest = crate::librarian::read_door::for_project(&project.git_root)
        .text(&abs_path)
        .ok()
        .map(|text| crate::librarian::text::event_text::content_digest(&text));
    let file_mtime = std::fs::metadata(&abs_path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64);
    let mut head = json!({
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
    // `key` and the git-root-relative `rel_path` (E4c1-R4); `abs_path` goes, and no 16-hex `id`
    // is offered (K3).
    if let Some(obj) = head.as_object_mut() {
        DocNames::from_row(&document).put(obj);
    }
    if document.uncommitted {
        head["uncommitted"] = json!(true);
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
    let reviewed_digest = reviewed
        .first()
        .and_then(|e| crate::librarian::freshness::digest_in_payload(&e.payload));
    let reviewed_head_commit = reviewed.into_iter().find_map(|e| e.head_commit);
    // The rule runs over the whole history: a `superseded_by` event section anywhere,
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
    let augmentation = query::augmentation_of(&fresh.conn, &target.rel_path)?;
    let links = match links {
        Some(q) => Some(links_of(
            &fresh.conn,
            &target.rel_path,
            document.key.as_deref(),
            q,
        )?),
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
    Ok(Derived {
        row,
        head,
        latest_event,
        latest_reviewed_at,
        reviewed_digest,
        content_digest,
        reviewed_head_commit,
        augmentation,
        superseded,
        links,
    })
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
