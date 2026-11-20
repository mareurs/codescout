//! What `doc(get)` reads when the call reads the checkout's derived index (E4a Task 5).
//!
//! [`subject`] resolves `get`'s `id` itself (`resolve_doc_refs` leaves it as given there,
//! E4a-R14). A document of the index gives the answer's head block and an [`ArtifactRow`] built
//! from the index, so the rest of `get::call` (the body through the read door, `freshness`,
//! `preview::extract`, `readme_table`) runs unchanged; the old catalog's facts (augmentation,
//! links, entry links, observations, provenance, the overlay hint, `entry_filter`) are read by
//! the subject's old id (E4a-R8). The events are not among them: the two event facts of the
//! answer (`latest_event` and the freshness inputs) are read from the index's `event` table, the
//! store `event_list` reads (E4b2-R5).

use anyhow::Result;
use serde_json::{json, Value};

use super::derived_read::DocNames;
use super::doc_ref::{resolve_for_read, ReadResolution};
use super::{derived_checkout, LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::artifact::ArtifactRow;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query::{self, EventRecord};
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
}

/// The subject of `doc(get, id=<id>)`.
///
/// With no derived checkout ([`derived_checkout`] is `None`), `id` as given, for the old catalog.
/// Otherwise the checkout's index is opened and refreshed ([`open_fresh`], on a blocking thread and
/// with no catalog lock held, E4a-R20) and `id` is resolved over it ([`resolve_for_read`], whose
/// refusals never name `reindex`, E4a-R10). A refusal of the open is passed on; any other error of
/// it becomes a recoverable refusal that carries its outermost message only (an inner git message
/// can name an absolute path).
pub(super) async fn subject(ctx: &ToolContext, id: &str) -> Result<Subject> {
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
