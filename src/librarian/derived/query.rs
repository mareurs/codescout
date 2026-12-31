//! Read-only row queries over the derived index.
//!
//! Nothing here writes. The times follow E4a-R15. Record: for an entry document (a row in
//! `entry_doc`) `created_at_ms` is its frontmatter `created` date at 00:00:00 UTC in milliseconds,
//! whatever the history says, a shallow clone included. Cache: every other `created_at_ms` and
//! every `updated_at_ms` are milliseconds since the epoch from `doc_history.committed_at`
//! (seconds), `updated_at_ms` from the document's newest row (the smallest `walk_pos`) and
//! `created_at_ms` from its `added` row. A cache value is `None` when there is no such row, and the
//! cache `created_at_ms` is `None` whenever the history is bounded (`history_meta.shallow = 1`):
//! the `added` row at a shallow boundary is the graft commit, not a creation. Nothing reads
//! `doc_history.author` or `doc_history.status`: authorship and status history live in the entry
//! file, because a squash merge destroys them in git. A document with a row in `worktree_layer` is
//! `uncommitted`.

use rusqlite::{params, Connection, OptionalExtension, Row};

use super::scan::Skip;
use crate::librarian::derived::chunk::ChunkHit;
use crate::librarian::identity::key::key_of;

/// One `document` row, with the times its history gives and whether the working tree changed it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DocumentRow {
    pub rel_path: String,
    pub key: Option<String>,
    pub kind: String,
    pub status: String,
    pub title: Option<String>,
    /// Sorted, as the build stores them.
    pub owners: Vec<String>,
    /// Sorted, as the build stores them.
    pub tags: Vec<String>,
    pub topic: Option<String>,
    pub time_scope: Option<String>,
    pub confidence: f64,
    /// The working tree's file is laid over the commit's (`worktree_layer` has a row for it).
    pub uncommitted: bool,
    pub created_at_ms: Option<i64>,
    pub updated_at_ms: Option<i64>,
}

/// The columns of a [`DocumentRow`], in field order. The `added` row is taken at the largest
/// `walk_pos` (the oldest), so that the choice is fixed should a history hold two.
///
/// Both times are seconds here, and [`millis`] makes them milliseconds. `created_at` has two
/// sources. A document with an `entry_doc` row is an entry document, and its creation is a fact its
/// file records: the `created` date (`%Y-%m-%d`, UTC midnight), whatever the history says and in a
/// bounded history too. The `CASE` is decided by the `entry_doc` row, not by the date's value:
/// should `strftime` give NULL for such a row, `created_at` is NULL and does not fall through to
/// the history, which a squash merge or a shallow clone makes wrong. Every other document takes the
/// history rule (the `added` row, NULL in a bounded history). `updated_at` is the newest history
/// row for every document.
const DOCUMENT_SELECT: &str = "SELECT d.rel_path, d.\"key\", d.kind, d.status, d.title, \
     d.owners, d.tags, d.topic, d.time_scope, d.confidence, \
     EXISTS (SELECT 1 FROM worktree_layer w WHERE w.rel_path = d.rel_path), \
     CASE WHEN EXISTS (SELECT 1 FROM entry_doc e WHERE e.rel_path = d.rel_path) \
          THEN (SELECT CAST(strftime('%s', e.created) AS INTEGER) FROM entry_doc e \
                WHERE e.rel_path = d.rel_path) \
          WHEN EXISTS (SELECT 1 FROM history_meta WHERE shallow = 1) THEN NULL \
          ELSE (SELECT h.committed_at FROM doc_history h \
                WHERE h.rel_path = d.rel_path AND h.change_kind = 'added' \
                ORDER BY h.walk_pos DESC LIMIT 1) END, \
     (SELECT h.committed_at FROM doc_history h WHERE h.rel_path = d.rel_path \
      ORDER BY h.walk_pos ASC LIMIT 1) \
     FROM document d";

/// The document at `rel_path`, or `None` when the index holds none there.
pub(crate) fn document_at(
    conn: &Connection,
    rel_path: &str,
) -> rusqlite::Result<Option<DocumentRow>> {
    conn.prepare_cached(&format!("{DOCUMENT_SELECT} WHERE d.rel_path = ?1"))?
        .query_row(params![rel_path], document_row)
        .optional()
}

/// The paths of the documents whose key is `key`, sorted (byte order).
pub(crate) fn documents_with_key(conn: &Connection, key: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare_cached("SELECT rel_path FROM document WHERE \"key\" = ?1 ORDER BY rel_path")?
        .query_map(params![key], |r| r.get(0))?
        .collect()
}

/// The keys more than one document holds: a key in this set names none of its holders alone
/// (E4c2-R3 (b)). One query, for a caller that names many documents at once.
pub(crate) fn shared_keys(
    conn: &Connection,
) -> rusqlite::Result<std::collections::BTreeSet<String>> {
    conn.prepare_cached(
        "SELECT \"key\" FROM document WHERE \"key\" IS NOT NULL GROUP BY \"key\" HAVING count(*) > 1",
    )?
    .query_map([], |r| r.get(0))?
    .collect()
}

/// Every document, sorted by path (byte order).
pub(crate) fn documents(conn: &Connection) -> rusqlite::Result<Vec<DocumentRow>> {
    conn.prepare_cached(&format!("{DOCUMENT_SELECT} ORDER BY d.rel_path"))?
        .query_map([], document_row)?
        .collect()
}

/// One chunk as the embed pass of a derived `reindex` reads it: its id, its document, the entry
/// it lies in, and its text.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkForEmbed {
    pub chunk_id: String,
    pub rel_path: String,
    pub entry_token: Option<String>,
    pub content: String,
}

/// Every chunk, ordered by path (byte order), then by position in its document.
pub fn chunks_for_embed(conn: &Connection) -> anyhow::Result<Vec<ChunkForEmbed>> {
    let rows = conn
        .prepare_cached(
            "SELECT chunk_id, rel_path, entry_token, content FROM chunk \
             ORDER BY rel_path, chunk_ix",
        )?
        .query_map([], |r| {
            Ok(ChunkForEmbed {
                chunk_id: r.get(0)?,
                rel_path: r.get(1)?,
                entry_token: r.get(2)?,
                content: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// The chunks of `ids` that the index holds, each with its document's path, in the order of `ids`;
/// an id with no `chunk` row (a stale vector's) is left out, so the caller counts it.
pub fn chunks_by_ids(conn: &Connection, ids: &[String]) -> anyhow::Result<Vec<(String, ChunkHit)>> {
    let mut stmt = conn.prepare_cached(
        "SELECT rel_path, chunk_ix, start_line, end_line, entry_token, entry_part, entry_parts, \
         content FROM chunk WHERE chunk_id = ?1",
    )?;
    let mut found = Vec::with_capacity(ids.len());
    for id in ids {
        let row = stmt
            .query_row(params![id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    ChunkHit {
                        chunk_id: id.clone(),
                        chunk_ix: r.get::<_, i64>(1)? as usize,
                        start_line: r.get::<_, i64>(2)? as usize,
                        end_line: r.get::<_, i64>(3)? as usize,
                        entry_token: r.get(4)?,
                        entry_part: r.get::<_, Option<i64>>(5)?.map(|v| v as usize),
                        entry_parts: r.get::<_, Option<i64>>(6)?.map(|v| v as usize),
                        content: r.get(7)?,
                    },
                ))
            })
            .optional()?;
        found.extend(row);
    }
    Ok(found)
}

/// The ids of the chunks with text to embed: the chunks the embed pass of a derived `reindex`
/// embeds (it skips a chunk whose content is blank).
pub fn embeddable_chunk_ids(
    conn: &Connection,
) -> anyhow::Result<std::collections::HashSet<String>> {
    let mut stmt = conn.prepare_cached("SELECT chunk_id, content FROM chunk")?;
    let mut ids = std::collections::HashSet::new();
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let content = row.get_ref(1)?.as_str()?;
        if !content.trim().is_empty() {
            ids.insert(row.get(0)?);
        }
    }
    Ok(ids)
}

/// The paths in `skipped` with reason `outside_key_space` whose key would be `key`, sorted: the
/// files the key space keeps out of the index under that key.
pub(crate) fn skipped_with_key(conn: &Connection, key: &str) -> rusqlite::Result<Vec<String>> {
    let paths: Vec<String> = conn
        .prepare_cached("SELECT rel_path FROM skipped WHERE reason = ?1 ORDER BY rel_path")?
        .query_map(params![Skip::OutsideKeySpace.reason()], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(paths
        .into_iter()
        .filter(|path| key_of(path).is_ok_and(|k| k.as_str() == key))
        .collect())
}

/// Whether `skipped` holds `rel_path`, for any reason: a file of the checkout (committed, or in
/// the working tree) that the index keeps no document for. The tests' precondition reader.
#[cfg(all(test, unix))]
pub(crate) fn is_skipped(conn: &Connection, rel_path: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT EXISTS (SELECT 1 FROM skipped WHERE rel_path = ?1)")?
        .query_row(params![rel_path], |r| r.get(0))
}

/// Whether `skipped` holds `rel_path` with reason `outside_key_space`: a file the key space keeps
/// out of the index, as opposed to a symlink or a file that is not UTF-8. The tests' precondition
/// reader.
#[cfg(all(test, unix))]
pub(crate) fn is_outside_key_space(conn: &Connection, rel_path: &str) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT EXISTS (SELECT 1 FROM skipped WHERE rel_path = ?1 AND reason = ?2)",
    )?
    .query_row(params![rel_path, Skip::OutsideKeySpace.reason()], |r| {
        r.get(0)
    })
}

/// The paths of the working-tree layer that git reports deleted and whose key would be `key`,
/// sorted: committed documents the working tree no longer holds. The index keeps no `document` row
/// for such a path.
pub(crate) fn deleted_with_key(conn: &Connection, key: &str) -> rusqlite::Result<Vec<String>> {
    let paths: Vec<String> = conn
        .prepare_cached(
            "SELECT rel_path FROM worktree_layer WHERE state = 'deleted' ORDER BY rel_path",
        )?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(paths
        .into_iter()
        .filter(|path| key_of(path).is_ok_and(|k| k.as_str() == key))
        .collect())
}

/// The repository name the index was built with and its source: `committed` when the commit's
/// `.codescout/repo.toml` gave it, `unconfirmed` for the literal `repo` (`build::repo_name_of`).
pub(crate) fn checkout_name(conn: &Connection) -> rusqlite::Result<(String, String)> {
    conn.query_row("SELECT repo_name, name_source FROM checkout", [], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
}
/// One `problem` row: a defect the build found, as it stored it. `kind` is the build's own word
/// (`invalid_key`, `duplicate_key`, `entry_unparsed`, `augmentation_unparseable`,
/// `sidecar_missing`, `sidecar_invalid`); `key` is the key it is about (`None` when there is none);
/// `rel_paths` the paths it names (every holder, for `duplicate_key`); `origin` the document the
/// problem came from (`None` for the two the whole key index decides).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProblemRecord {
    pub kind: String,
    pub key: Option<String>,
    pub rel_paths: Vec<String>,
    pub origin: Option<String>,
}

/// Every `problem` row of the index, in a fixed order (`kind`, then `rel_paths`, `key` and
/// `origin`), so that two reads of one index agree. A `rel_paths` text that is not a JSON array of
/// strings is an error that names the column. Takes a connection, so a caller reads each member
/// checkout of a wider scope with it (E4d-P2).
pub(crate) fn problems(conn: &Connection) -> anyhow::Result<Vec<ProblemRecord>> {
    let rows = conn
        .prepare_cached(
            "SELECT kind, \"key\", rel_paths, origin FROM problem \
             ORDER BY kind, rel_paths, \"key\", origin",
        )?
        .query_map([], |r| {
            Ok(ProblemRecord {
                kind: r.get(0)?,
                key: r.get(1)?,
                rel_paths: json_list(r, 2)?,
                origin: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}
/// A citation of a document of another repository, as written (`edge.kind = 'cross_repo'`): the
/// citing document, and the repository name and key the citation names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CrossRepoCite {
    pub src_rel_path: String,
    pub repo: String,
    pub key: String,
}

/// Every `cross_repo` edge of the index that names both a repository and a key, in citation order
/// per document. Doctor counts the ones that cross its scope's boundary (E4d Task 3c).
pub(crate) fn cross_repo_cites(conn: &Connection) -> rusqlite::Result<Vec<CrossRepoCite>> {
    conn.prepare_cached(
        "SELECT src_rel_path, target_repo, target_key FROM edge \
         WHERE kind = 'cross_repo' AND target_repo IS NOT NULL AND target_key IS NOT NULL \
         ORDER BY src_rel_path, ord",
    )?
    .query_map([], |r| {
        Ok(CrossRepoCite {
            src_rel_path: r.get(0)?,
            repo: r.get(1)?,
            key: r.get(2)?,
        })
    })?
    .collect()
}

/// One event section of a document, as the build stored it (E2-R7: a row per section, so two
/// sections with one `event_id` are two rows).
#[derive(Debug, Clone, PartialEq)]
pub struct EventRecord {
    pub rel_path: String,
    /// The line of the section's heading: with `rel_path` the row's identity.
    pub heading_line: u32,
    pub event_id: String,
    pub kind: String,
    pub created_at_ms: i64,
    pub author: Option<String>,
    pub anchor_commit: Option<String>,
    pub head_commit: Option<String>,
    pub parent: Option<String>,
    pub resolves: Option<String>,
    /// The event's source as the section's comment wrote it: `kind`, `uri` and maybe `payload`.
    pub source: Option<serde_json::Value>,
    pub mutates: Vec<String>,
    pub payload: serde_json::Value,
}

/// The columns of an [`EventRecord`], in field order.
const EVENT_SELECT: &str = "SELECT rel_path, heading_line, event_id, kind, created_at_ms, author, \
     anchor_commit, head_commit, parent, resolves, source_json, mutates, payload_json FROM event";

/// The events of the document at `rel_path`, newest first (`created_at_ms` descending, then the
/// section lower in the file first), at most `limit` of them.
///
/// `kinds` keeps the events of those kinds; `None` and an empty list both keep every kind. `since_ms`
/// and `until_ms` keep the events created at or after, and at or before, that time (both
/// inclusive). The bounds and the kinds are applied before `limit` cuts the set. A JSON column that
/// does not parse (`source_json`, `mutates`, `payload_json`) is an error, not a null.
pub fn events_of(
    conn: &Connection,
    rel_path: &str,
    kinds: Option<&[String]>,
    since_ms: Option<i64>,
    until_ms: Option<i64>,
    limit: usize,
) -> rusqlite::Result<Vec<EventRecord>> {
    let kinds = kinds.unwrap_or(&[]);
    let kind_filter = if kinds.is_empty() {
        String::new()
    } else {
        // Parameters 5 onwards, one per kind: no kind is ever spliced into the text.
        let marks = (0..kinds.len())
            .map(|i| format!("?{}", i + 5))
            .collect::<Vec<_>>()
            .join(", ");
        format!(" AND kind IN ({marks})")
    };
    let sql = format!(
        "{EVENT_SELECT} WHERE rel_path = ?1 AND (?2 IS NULL OR created_at_ms >= ?2) \
         AND (?3 IS NULL OR created_at_ms <= ?3){kind_filter} \
         ORDER BY created_at_ms DESC, heading_line DESC LIMIT ?4"
    );
    let limit = i64::try_from(limit).unwrap_or(i64::MAX);
    let mut bound: Vec<&dyn rusqlite::ToSql> = vec![&rel_path, &since_ms, &until_ms, &limit];
    bound.extend(kinds.iter().map(|k| k as &dyn rusqlite::ToSql));
    conn.prepare_cached(&sql)?
        .query_map(bound.as_slice(), event_row)?
        .collect()
}

/// The `event_id` of the newest event of the document at `rel_path` whose `resolves` is
/// `event_id`, or `None` when this document holds none. A verdict in another document that
/// resolves the same id is not looked at.
pub fn event_resolved_by(
    conn: &Connection,
    rel_path: &str,
    event_id: &str,
) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached(
        "SELECT event_id FROM event WHERE rel_path = ?1 AND resolves = ?2 \
         ORDER BY created_at_ms DESC, heading_line DESC LIMIT 1",
    )?
    .query_row(params![rel_path, event_id], |r| r.get(0))
    .optional()
}

/// One resolved citation of a document: the edge to the document its key names.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeRecord {
    pub src_rel_path: String,
    /// The path of the document whose key is `dst_key`.
    pub dst_rel_path: String,
    pub dst_key: String,
    /// The canonical relation label, or `cites` for a citation outside a relation paragraph.
    pub rel: String,
    /// `file` or `entry`.
    pub kind: String,
    /// The 1-indexed line of `src_rel_path` the citation is written on.
    pub line: u32,
    /// The entry token an `entry` citation names (`target_token`); `None` for a `file` one.
    pub token: Option<String>,
}

/// The `edge.kind`s that name a citation the index could not resolve. `local` (a token of the
/// document's own entries) and `cross_repo` (a document of another repository) are neither
/// resolved nor unresolved.
pub(crate) const UNRESOLVED_KINDS: [&str; 5] = [
    "unknown_key",
    "key_collision",
    "undefined_token",
    "ambiguous_token",
    "malformed",
];

/// The columns of an [`EdgeRecord`] over `edge e JOIN document d ON d."key" = e.dst_key`, in field
/// order ([`edge_record`]).
const EDGE_RECORD_SELECT: &str = "SELECT e.src_rel_path, d.rel_path, e.dst_key, \
     COALESCE(e.rel, 'cites'), e.kind, e.line, e.target_token \
     FROM edge e JOIN document d ON d.\"key\" = e.dst_key";

fn edge_record(r: &Row) -> rusqlite::Result<EdgeRecord> {
    Ok(EdgeRecord {
        src_rel_path: r.get(0)?,
        dst_rel_path: r.get(1)?,
        dst_key: r.get(2)?,
        rel: r.get(3)?,
        kind: r.get(4)?,
        line: r.get(5)?,
        token: r.get(6)?,
    })
}

/// The resolved edges out of the document at `rel_path` (`dst_key` set, kind `file` or `entry`) in
/// citation order, and the number of its citations that did not resolve (kinds `unknown_key`,
/// `key_collision`, `undefined_token`, `ambiguous_token` and `malformed`).
pub fn edges_from(conn: &Connection, rel_path: &str) -> rusqlite::Result<(Vec<EdgeRecord>, usize)> {
    // A resolved edge's `dst_key` is the key of exactly one document (a shared key resolves to
    // `key_collision`, not to `file`), so the inner join drops no resolved edge.
    let edges = conn
        .prepare_cached(&format!(
            "{EDGE_RECORD_SELECT} \
             WHERE e.src_rel_path = ?1 AND e.dst_key IS NOT NULL AND e.kind IN ('file', 'entry') \
             ORDER BY e.ord"
        ))?
        .query_map(params![rel_path], edge_record)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let unresolved: i64 = conn
        .prepare_cached(&format!(
            "SELECT count(*) FROM edge WHERE src_rel_path = ?1 AND kind IN ({})",
            UNRESOLVED_KINDS.map(|k| format!("'{k}'")).join(", ")
        ))?
        .query_row(params![rel_path], |r| r.get(0))?;
    Ok((edges, usize::try_from(unresolved).unwrap_or(0)))
}

/// The resolved edges INTO the document whose key is `dst_key` (kind `file` or `entry`), from
/// every citing document, ordered by citing path (byte order) and then citation order: `get`'s
/// incoming links (E4d-R6). The join is on `dst_key`, the key the citation resolved to, not on
/// `target_key`, the key as written (a folder index's key names the entry's own document).
pub fn edges_to(conn: &Connection, dst_key: &str) -> anyhow::Result<Vec<EdgeRecord>> {
    let edges = conn
        .prepare_cached(&format!(
            "{EDGE_RECORD_SELECT} \
             WHERE e.dst_key = ?1 AND e.kind IN ('file', 'entry') \
             ORDER BY e.src_rel_path, e.ord"
        ))?
        .query_map(params![dst_key], edge_record)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(edges)
}

/// One normalized Knowledge Graph edge (materializing inverse `blocks` -> `depends_on`,
/// symmetric `conflicts_with` / `duplicates` / `relates_to`, and frontmatter `type: ref` edges).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KgEdgeRecord {
    pub src_rel_path: String,
    pub src_key: Option<String>,
    pub dst_rel_path: String,
    pub dst_key: String,
    pub canonical_rel: String,
    pub written_rel: String,
    pub origin: String,
    pub direction: String,
    pub line: u32,
}

/// Normalized outgoing Knowledge Graph edges from `src_key` (`(src_key --canonical_rel--> dst_key)`),
/// including inverse edges written on `dst_key` (for example `dst_key` wrote `**Blocks:** [[src_key]]`,
/// which normalizes to `src_key --depends_on--> dst_key`) and symmetric edges on either side.
/// Optional `canonical_rel` filters to one canonical relation.
pub fn kg_edges_from(
    conn: &Connection,
    src_key: &str,
    canonical_rel: Option<&str>,
) -> rusqlite::Result<Vec<KgEdgeRecord>> {
    let forward = conn
        .prepare_cached(
            "SELECT s.rel_path, s.\"key\", d.rel_path, e.dst_key, e.canonical_rel, \
             COALESCE(e.rel, e.canonical_rel), e.origin, COALESCE(e.direction, 'forward'), e.line \
             FROM edge e \
             JOIN document s ON s.rel_path = e.src_rel_path \
             JOIN document d ON d.\"key\" = e.dst_key \
             WHERE s.\"key\" = ?1 AND e.canonical_rel IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM document s2 WHERE s2.\"key\" = s.\"key\" AND s2.rel_path != s.rel_path) \
             AND e.kind IN ('file', 'entry') \
             AND COALESCE(e.direction, 'forward') IN ('forward', 'symmetric') \
             AND (?2 IS NULL OR e.canonical_rel = ?2) \
             ORDER BY e.src_rel_path, e.ord",
        )?
        .query_map(params![src_key, canonical_rel], kg_edge_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let inverse = conn
        .prepare_cached(
            "SELECT d.rel_path, d.\"key\", s.rel_path, s.\"key\", e.canonical_rel, \
             COALESCE(e.rel, e.canonical_rel), e.origin, e.direction, e.line \
             FROM edge e \
             JOIN document s ON s.rel_path = e.src_rel_path \
             JOIN document d ON d.\"key\" = e.dst_key \
             WHERE e.dst_key = ?1 AND e.canonical_rel IS NOT NULL \
             AND e.kind IN ('file', 'entry') AND s.\"key\" IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM document s2 WHERE s2.\"key\" = s.\"key\" AND s2.rel_path != s.rel_path) \
             AND e.direction IN ('inverse', 'symmetric') \
             AND (?2 IS NULL OR e.canonical_rel = ?2) \
             ORDER BY e.src_rel_path, e.ord",
        )?
        .query_map(params![src_key, canonical_rel], kg_edge_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut all = forward;
    for rec in inverse {
        if !all.iter().any(|x| {
            x.src_key == rec.src_key
                && x.dst_key == rec.dst_key
                && x.canonical_rel == rec.canonical_rel
                && x.origin == rec.origin
        }) {
            all.push(rec);
        }
    }
    Ok(all)
}

/// Normalized incoming Knowledge Graph edges into `dst_key` (`(src_key --canonical_rel--> dst_key)`),
/// using `edge_dst_canonical` for forward/symmetric edges and `s."key" = dst_key` for inverse edges.
pub fn kg_edges_to(
    conn: &Connection,
    dst_key: &str,
    canonical_rel: Option<&str>,
) -> rusqlite::Result<Vec<KgEdgeRecord>> {
    let forward = conn
        .prepare_cached(
            "SELECT s.rel_path, s.\"key\", d.rel_path, e.dst_key, e.canonical_rel, \
             COALESCE(e.rel, e.canonical_rel), e.origin, COALESCE(e.direction, 'forward'), e.line \
             FROM edge e \
             JOIN document s ON s.rel_path = e.src_rel_path \
             JOIN document d ON d.\"key\" = e.dst_key \
             WHERE e.dst_key = ?1 AND e.canonical_rel IS NOT NULL \
             AND e.kind IN ('file', 'entry') AND s.\"key\" IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM document s2 WHERE s2.\"key\" = s.\"key\" AND s2.rel_path != s.rel_path) \
             AND COALESCE(e.direction, 'forward') IN ('forward', 'symmetric') \
             AND (?2 IS NULL OR e.canonical_rel = ?2) \
             ORDER BY e.src_rel_path, e.ord",
        )?
        .query_map(params![dst_key, canonical_rel], kg_edge_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let inverse = conn
        .prepare_cached(
            "SELECT d.rel_path, d.\"key\", s.rel_path, s.\"key\", e.canonical_rel, \
             COALESCE(e.rel, e.canonical_rel), e.origin, e.direction, e.line \
             FROM edge e \
             JOIN document s ON s.rel_path = e.src_rel_path \
             JOIN document d ON d.\"key\" = e.dst_key \
             WHERE s.\"key\" = ?1 AND e.canonical_rel IS NOT NULL \
             AND e.kind IN ('file', 'entry') AND s.\"key\" IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM document s2 WHERE s2.\"key\" = s.\"key\" AND s2.rel_path != s.rel_path) \
             AND e.direction IN ('inverse', 'symmetric') \
             AND (?2 IS NULL OR e.canonical_rel = ?2) \
             ORDER BY e.src_rel_path, e.ord",
        )?
        .query_map(params![dst_key, canonical_rel], kg_edge_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut all = forward;
    for rec in inverse {
        if !all.iter().any(|x| {
            x.src_key == rec.src_key
                && x.dst_key == rec.dst_key
                && x.canonical_rel == rec.canonical_rel
                && x.origin == rec.origin
        }) {
            all.push(rec);
        }
    }
    Ok(all)
}

fn kg_edge_row(r: &Row) -> rusqlite::Result<KgEdgeRecord> {
    Ok(KgEdgeRecord {
        src_rel_path: r.get(0)?,
        src_key: r.get(1)?,
        dst_rel_path: r.get(2)?,
        dst_key: r.get(3)?,
        canonical_rel: r.get(4)?,
        written_rel: r.get(5)?,
        origin: r.get(6)?,
        direction: r.get(7)?,
        line: r.get(8)?,
    })
}

/// One row of the `anchor` table joined with its owning document's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnchorRecord {
    pub src_rel_path: String,
    pub src_key: Option<String>,
    pub ord: u32,
    pub target_path: String,
    pub target_fragment: Option<String>,
    pub kind: String,
    pub anchor_scope: String,
    pub recorded_sha256: Option<String>,
}

const ANCHOR_SELECT: &str = "SELECT a.src_rel_path, d.\"key\", a.ord, a.target_path, \
     a.target_fragment, a.kind, a.anchor_scope, a.recorded_sha256 \
     FROM anchor a JOIN document d ON d.rel_path = a.src_rel_path";

fn anchor_row(r: &Row) -> rusqlite::Result<AnchorRecord> {
    Ok(AnchorRecord {
        src_rel_path: r.get(0)?,
        src_key: r.get(1)?,
        ord: r.get(2)?,
        target_path: r.get(3)?,
        target_fragment: r.get(4)?,
        kind: r.get(5)?,
        anchor_scope: r.get(6)?,
        recorded_sha256: r.get(7)?,
    })
}

/// All anchors declared on the document at `src_rel_path`, in declaration order.
pub fn anchors_of_doc(
    conn: &Connection,
    src_rel_path: &str,
) -> rusqlite::Result<Vec<AnchorRecord>> {
    conn.prepare_cached(&format!(
        "{ANCHOR_SELECT} WHERE a.src_rel_path = ?1 ORDER BY a.ord"
    ))?
    .query_map(params![src_rel_path], anchor_row)?
    .collect()
}

/// Anchors at `target_path`: when `target_fragment` is `None`, returns all anchors on `target_path`
/// (whole-file and fragment rollup via `anchor_target_path`); when `Some(frag)`, returns only
/// exact `(target_path, frag)` matches via `anchor_target_fragment`.
pub fn anchors_at_path(
    conn: &Connection,
    target_path: &str,
    target_fragment: Option<&str>,
) -> rusqlite::Result<Vec<AnchorRecord>> {
    match target_fragment {
        None => conn
            .prepare_cached(&format!(
                "{ANCHOR_SELECT} WHERE a.target_path = ?1 ORDER BY a.src_rel_path, a.ord"
            ))?
            .query_map(params![target_path], anchor_row)?
            .collect(),
        Some(frag) => conn
            .prepare_cached(&format!(
                "{ANCHOR_SELECT} WHERE a.target_path = ?1 AND a.target_fragment = ?2 \
                 ORDER BY a.src_rel_path, a.ord"
            ))?
            .query_map(params![target_path, frag], anchor_row)?
            .collect(),
    }
}

/// Anchors that overlap `(target_path, target_fragment)`: when `target_fragment` is `None`, every
/// anchor on `target_path` overlaps; when `Some(frag)`, whole-file anchors (`target_fragment IS NULL`)
/// and exact fragment matches (`target_fragment = frag`) overlap, while sibling symbols/headings do not.
pub fn anchors_overlapping(
    conn: &Connection,
    target_path: &str,
    target_fragment: Option<&str>,
) -> rusqlite::Result<Vec<AnchorRecord>> {
    match target_fragment {
        None => anchors_at_path(conn, target_path, None),
        Some(frag) => conn
            .prepare_cached(&format!(
                "{ANCHOR_SELECT} WHERE a.target_path = ?1 \
                 AND (a.target_fragment IS NULL OR a.target_fragment = ?2) \
                 ORDER BY a.src_rel_path, a.ord"
            ))?
            .query_map(params![target_path, frag], anchor_row)?
            .collect(),
    }
}

/// One citation of the index as written, whatever it resolved to: the citing document, the line,
/// the `edge.kind`, the parts the citation names (`target_repo`, `target_key`, `target_token`) and
/// its relation (`cites` outside a relation paragraph).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CitationEdge {
    pub src_rel_path: String,
    pub line: u32,
    pub kind: String,
    pub target_repo: Option<String>,
    pub target_key: Option<String>,
    pub target_token: Option<String>,
    pub rel: String,
}

/// Every citation of the index whose `edge.kind` is one of `kinds`, by citing path (byte order)
/// and then citation order. `link_scan` reads its report from these on the derived path (E4d-R5).
pub(crate) fn citations_of_kinds(
    conn: &Connection,
    kinds: &[&str],
) -> rusqlite::Result<Vec<CitationEdge>> {
    let placeholders = vec!["?"; kinds.len()].join(", ");
    conn.prepare(&format!(
        "SELECT src_rel_path, line, kind, target_repo, target_key, target_token, \
         COALESCE(rel, 'cites') FROM edge WHERE kind IN ({placeholders}) \
         ORDER BY src_rel_path, ord"
    ))?
    .query_map(rusqlite::params_from_iter(kinds), |r| {
        Ok(CitationEdge {
            src_rel_path: r.get(0)?,
            line: r.get(1)?,
            kind: r.get(2)?,
            target_repo: r.get(3)?,
            target_key: r.get(4)?,
            target_token: r.get(5)?,
            rel: r.get(6)?,
        })
    })?
    .collect()
}

/// The number of citations of each `edge.kind` the index holds, by kind. A kind with none is not a
/// key.
pub(crate) fn edge_kind_counts(
    conn: &Connection,
) -> rusqlite::Result<std::collections::BTreeMap<String, usize>> {
    conn.prepare_cached("SELECT kind, count(*) FROM edge GROUP BY kind")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
        .map(|row| row.map(|(kind, n)| (kind, usize::try_from(n).unwrap_or(0))))
        .collect()
}

/// The path and key (`None` for a file name that gives none) of every document, sorted by path:
/// the population `link_scan` reads for legacy forms, without the history columns of
/// [`documents`].
pub(crate) fn document_keys(conn: &Connection) -> rusqlite::Result<Vec<(String, Option<String>)>> {
    conn.prepare_cached("SELECT rel_path, \"key\" FROM document ORDER BY rel_path")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect()
}

/// What a document's committed sidecar says of its augmentation: the standing instruction, and the
/// entry collection a `find` item shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AugmentationShape {
    pub prompt: String,
    pub entry_collection: Option<String>,
}

/// The whole augmentation shape of the document at `rel_path`: the standing instruction and the
/// shape fields its sidecar gives. `None` for a document whose sidecar is missing, invalid or
/// gives no prompt.
pub(crate) struct AugmentationRecord {
    pub prompt: String,
    pub entry_collection: Option<String>,
    pub params_schema: Option<String>,
    pub append_mode: bool,
    pub history_cap: Option<i64>,
}

/// The augmentation shape of the document at `rel_path` ([`AugmentationRecord`]).
pub(crate) fn augmentation_of(
    conn: &Connection,
    rel_path: &str,
) -> rusqlite::Result<Option<AugmentationRecord>> {
    use rusqlite::OptionalExtension;
    conn.prepare_cached(
        "SELECT prompt, entry_collection, params_schema, append_mode, history_cap \
         FROM augmentation WHERE rel_path = ?1 AND prompt IS NOT NULL",
    )?
    .query_row([rel_path], |r| {
        Ok(AugmentationRecord {
            prompt: r.get(0)?,
            entry_collection: r.get(1)?,
            params_schema: r.get(2)?,
            append_mode: r.get::<_, Option<i64>>(3)?.unwrap_or(0) != 0,
            history_cap: r.get(4)?,
        })
    })
    .optional()
}

/// The augmentation shape of every document whose sidecar gives a prompt, by `rel_path`. A
/// declaration whose sidecar is missing or invalid has no prompt and no entry.
pub(crate) fn augmentation_shapes(
    conn: &Connection,
) -> rusqlite::Result<std::collections::HashMap<String, AugmentationShape>> {
    conn.prepare_cached(
        "SELECT rel_path, prompt, entry_collection FROM augmentation WHERE prompt IS NOT NULL",
    )?
    .query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            AugmentationShape {
                prompt: r.get(1)?,
                entry_collection: r.get(2)?,
            },
        ))
    })?
    .collect()
}

/// One commit of a document's first-parent history (`doc_history`), a cache of what git holds.
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryRow {
    /// How many first-parent steps from the indexed commit (`HEAD`, 0) the commit is: a larger
    /// position is an older commit. A document's newest row is at 0 only when `HEAD` changed it.
    pub walk_pos: i64,
    pub commit_sha: String,
    /// Seconds since the epoch, as `doc_history.committed_at` stores it.
    pub committed_at_s: i64,
}

/// The history rows of the document at `rel_path`, ascending by `walk_pos` (newest commit first).
pub fn history_of(conn: &Connection, rel_path: &str) -> rusqlite::Result<Vec<HistoryRow>> {
    conn.prepare_cached(
        "SELECT walk_pos, commit_sha, committed_at FROM doc_history WHERE rel_path = ?1 \
         ORDER BY walk_pos ASC",
    )?
    .query_map(params![rel_path], history_row)?
    .collect()
}

/// The history rows of every path `doc_history` holds, in one read: each path's rows ascending by
/// `walk_pos` (newest commit first), as [`history_of`] gives them. For a caller that reads the
/// history of many documents (`workspace_state_at`), so the index is not queried per document.
pub fn histories(
    conn: &Connection,
) -> rusqlite::Result<std::collections::HashMap<String, Vec<HistoryRow>>> {
    let mut out: std::collections::HashMap<String, Vec<HistoryRow>> =
        std::collections::HashMap::new();
    let mut stmt = conn.prepare_cached(
        "SELECT walk_pos, commit_sha, committed_at, rel_path FROM doc_history \
         ORDER BY rel_path, walk_pos ASC",
    )?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(3)?, history_row(r)?)))?;
    for row in rows {
        let (rel_path, row) = row?;
        out.entry(rel_path).or_default().push(row);
    }
    Ok(out)
}

/// The columns `walk_pos, commit_sha, committed_at` (the first three) of a `doc_history` row.
fn history_row(r: &Row) -> rusqlite::Result<HistoryRow> {
    Ok(HistoryRow {
        walk_pos: r.get(0)?,
        commit_sha: r.get(1)?,
        committed_at_s: r.get(2)?,
    })
}

/// Whether the history is bounded (`history_meta.shallow = 1`): a shallow clone, or a partial one
/// whose walk stopped at an object it lacks. An index with no `history_meta` row is not bounded.
pub fn history_is_bounded(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare_cached("SELECT EXISTS (SELECT 1 FROM history_meta WHERE shallow = 1)")?
        .query_row([], |r| r.get(0))
}

fn event_row(r: &Row) -> rusqlite::Result<EventRecord> {
    Ok(EventRecord {
        rel_path: r.get(0)?,
        heading_line: r.get(1)?,
        event_id: r.get(2)?,
        kind: r.get(3)?,
        created_at_ms: r.get(4)?,
        author: r.get(5)?,
        anchor_commit: r.get(6)?,
        head_commit: r.get(7)?,
        parent: r.get(8)?,
        resolves: r.get(9)?,
        source: r
            .get::<_, Option<String>>(10)?
            .map(|text| json_of(&text, 10))
            .transpose()?,
        mutates: json_list(r, 11)?,
        payload: json_of(&r.get::<_, String>(12)?, 12)?,
    })
}

fn document_row(r: &Row) -> rusqlite::Result<DocumentRow> {
    Ok(DocumentRow {
        rel_path: r.get(0)?,
        key: r.get(1)?,
        kind: r.get(2)?,
        status: r.get(3)?,
        title: r.get(4)?,
        owners: json_list(r, 5)?,
        tags: json_list(r, 6)?,
        topic: r.get(7)?,
        time_scope: r.get(8)?,
        confidence: r.get(9)?,
        uncommitted: r.get(10)?,
        created_at_ms: r.get::<_, Option<i64>>(11)?.map(millis),
        updated_at_ms: r.get::<_, Option<i64>>(12)?.map(millis),
    })
}

/// Seconds to milliseconds, saturating: no commit carries a time past the range of `i64`
/// milliseconds, and such a value is not worth failing a read for.
fn millis(seconds: i64) -> i64 {
    seconds.saturating_mul(1000)
}

/// The JSON array of strings in column `i` (`owners`, `tags`, `mutates`).
fn json_list(r: &Row, i: usize) -> rusqlite::Result<Vec<String>> {
    json_of(&r.get::<_, String>(i)?, i)
}

/// `text`, the content of column `i`, parsed as JSON into a `T`: a text that does not parse is an
/// error that names the column, never a null.
fn json_of<T: serde::de::DeserializeOwned>(text: &str, i: usize) -> rusqlite::Result<T> {
    serde_json::from_str(text).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(i, rusqlite::types::Type::Text, Box::new(e))
    })
}

#[cfg(test)]
mod tests {
    use rusqlite::{params, Connection};

    use super::*;
    use crate::librarian::derived::schema::open_in_memory;

    fn doc(conn: &Connection, rel: &str, key: Option<&str>, title: Option<&str>) {
        conn.execute(
            "INSERT INTO document (rel_path, \"key\", key_error, kind, status, title, owners, tags, \
             topic, time_scope, confidence, sha256, owner_key, parse_note) \
             VALUES (?1, ?2, NULL, 'tracker', 'active', ?3, '[\"amy\",\"bo\"]', '[\"x\"]', \
             'topic-t', 'scope-s', 0.5, '00', NULL, NULL)",
            params![rel, key, title],
        )
        .unwrap();
    }

    fn hist(conn: &Connection, rel: &str, walk_pos: i64, committed_at: i64, change_kind: &str) {
        conn.execute(
            "INSERT INTO doc_history (rel_path, walk_pos, commit_sha, committed_at, author, \
             change_kind, status) VALUES (?1, ?2, 'c', ?3, 'T', ?4, NULL)",
            params![rel, walk_pos, committed_at, change_kind],
        )
        .unwrap();
    }

    fn meta(conn: &Connection, shallow: i64) {
        conn.execute(
            "INSERT INTO history_meta (commit_sha, parser_version, shallow) VALUES ('c', '2', ?1)",
            params![shallow],
        )
        .unwrap();
    }

    fn skipped(conn: &Connection, rel: &str, reason: &str) {
        conn.execute(
            "INSERT INTO skipped (rel_path, reason) VALUES (?1, ?2)",
            params![rel, reason],
        )
        .unwrap();
    }

    // mutation: read a column from the wrong index, or store the lists as text.
    #[test]
    fn a_row_reads_every_column_and_decodes_the_lists() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "docs/a.md", Some("a"), Some("A title"));
        assert_eq!(
            document_at(&conn, "docs/a.md").unwrap(),
            Some(DocumentRow {
                rel_path: "docs/a.md".to_owned(),
                key: Some("a".to_owned()),
                kind: "tracker".to_owned(),
                status: "active".to_owned(),
                title: Some("A title".to_owned()),
                owners: vec!["amy".to_owned(), "bo".to_owned()],
                tags: vec!["x".to_owned()],
                topic: Some("topic-t".to_owned()),
                time_scope: Some("scope-s".to_owned()),
                confidence: 0.5,
                uncommitted: false,
                created_at_ms: None,
                updated_at_ms: None,
            })
        );
    }

    #[test]
    fn an_unknown_path_has_no_row() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "docs/a.md", Some("a"), None);
        assert_eq!(document_at(&conn, "docs/b.md").unwrap(), None);
    }

    // mutation: take `updated_at` from the oldest row, or `created_at` from any row but `added`;
    // forget the factor 1000.
    #[test]
    fn times_come_from_the_newest_row_and_the_added_row() {
        let conn = open_in_memory().unwrap();
        meta(&conn, 0);
        doc(&conn, "docs/a.md", Some("a"), None);
        hist(&conn, "docs/a.md", 0, 300, "modified");
        hist(&conn, "docs/a.md", 1, 200, "renamed");
        hist(&conn, "docs/a.md", 2, 100, "added");
        let row = document_at(&conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(row.updated_at_ms, Some(300_000));
        assert_eq!(row.created_at_ms, Some(100_000));
    }

    // mutation: take `created_at` from the oldest row when there is no `added` row.
    #[test]
    fn a_history_without_an_added_row_has_no_created_at() {
        let conn = open_in_memory().unwrap();
        meta(&conn, 0);
        doc(&conn, "docs/a.md", Some("a"), None);
        hist(&conn, "docs/a.md", 0, 300, "modified");
        let row = document_at(&conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(row.updated_at_ms, Some(300_000));
        assert_eq!(row.created_at_ms, None);
    }

    // mutation: ignore `history_meta.shallow`.
    #[test]
    fn a_bounded_history_has_no_created_at() {
        let conn = open_in_memory().unwrap();
        meta(&conn, 1);
        doc(&conn, "docs/a.md", Some("a"), None);
        hist(&conn, "docs/a.md", 0, 300, "modified");
        hist(&conn, "docs/a.md", 1, 100, "added");
        let row = document_at(&conn, "docs/a.md").unwrap().unwrap();
        assert_eq!(row.updated_at_ms, Some(300_000));
        assert_eq!(row.created_at_ms, None);
    }

    // mutation: read `uncommitted` from anything but `worktree_layer`.
    #[test]
    fn a_document_in_the_layer_is_uncommitted() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "docs/a.md", Some("a"), None);
        doc(&conn, "docs/b.md", Some("b"), None);
        conn.execute(
            "INSERT INTO worktree_layer (rel_path, state, sha256) VALUES ('docs/a.md', 'modified', 'ff')",
            [],
        )
        .unwrap();
        let rows = documents(&conn).unwrap();
        let flags: Vec<(&str, bool)> = rows
            .iter()
            .map(|r| (r.rel_path.as_str(), r.uncommitted))
            .collect();
        assert_eq!(flags, [("docs/a.md", true), ("docs/b.md", false)]);
    }

    // mutation: drop an `ORDER BY`.
    #[test]
    fn documents_and_documents_with_key_are_sorted_by_path() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "z/a.md", Some("a"), None);
        doc(&conn, "docs/b.md", Some("b"), None);
        doc(&conn, "m/a.md", Some("a"), None);
        assert_eq!(
            documents_with_key(&conn, "a").unwrap(),
            ["m/a.md".to_owned(), "z/a.md".to_owned()]
        );
        assert!(documents_with_key(&conn, "q").unwrap().is_empty());
        let all: Vec<String> = documents(&conn)
            .unwrap()
            .into_iter()
            .map(|r| r.rel_path)
            .collect();
        assert_eq!(all, ["docs/b.md", "m/a.md", "z/a.md"]);
    }

    // mutation: `HAVING count(*) >= 1` (every key), or drop `IS NOT NULL` (null joins the set).
    #[test]
    fn shared_keys_lists_each_key_more_than_one_document_holds() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "z/a.md", Some("a"), None);
        doc(&conn, "m/a.md", Some("a"), None);
        doc(&conn, "docs/b.md", Some("b"), None);
        doc(&conn, "docs/Bad_One.md", None, None);
        doc(&conn, "docs/Bad_Two.md", None, None);
        assert_eq!(
            shared_keys(&conn).unwrap(),
            std::collections::BTreeSet::from(["a".to_owned()])
        );
    }

    // mutation: drop the reason filter, or the key filter.
    #[test]
    fn skipped_with_key_lists_only_outside_key_space_paths_of_that_key() {
        let conn = open_in_memory().unwrap();
        skipped(&conn, "x/c.md", "outside_key_space");
        skipped(&conn, "contrib/c.md", "outside_key_space");
        skipped(&conn, "contrib/d.md", "outside_key_space");
        skipped(&conn, "links/c.md", "symlink");
        assert_eq!(
            skipped_with_key(&conn, "c").unwrap(),
            ["contrib/c.md".to_owned(), "x/c.md".to_owned()]
        );
        assert!(skipped_with_key(&conn, "e").unwrap().is_empty());
    }
    // mutation: read `origin` from the wrong column, keep the rel_paths as text, or leave the order
    // to the table.
    #[test]
    fn problems_reads_the_derived_problem_table() {
        let conn = open_in_memory().unwrap();
        assert_eq!(problems(&conn).unwrap(), vec![], "an index with no problem");
        for (kind, key, rel_paths, origin) in [
            (
                "sidecar_missing",
                Some("plan"),
                r#"["docs/plan.md","docs/plan.sidecar.toml"]"#,
                Some("docs/plan.md"),
            ),
            ("invalid_key", None, r#"["docs/a.txt"]"#, None),
            ("duplicate_key", Some("x"), r#"["a/x.md","b/x.md"]"#, None),
            (
                "invalid_key",
                Some("bad_name"),
                r#"["docs/Bad_Name.md"]"#,
                None,
            ),
        ] {
            conn.execute(
                "INSERT INTO problem (kind, \"key\", rel_paths, origin) VALUES (?1, ?2, ?3, ?4)",
                params![kind, key, rel_paths, origin],
            )
            .unwrap();
        }
        let record =
            |kind: &str, key: Option<&str>, paths: &[&str], origin: Option<&str>| ProblemRecord {
                kind: kind.to_owned(),
                key: key.map(str::to_owned),
                rel_paths: paths.iter().map(|p| (*p).to_owned()).collect(),
                origin: origin.map(str::to_owned),
            };
        assert_eq!(
            problems(&conn).unwrap(),
            vec![
                record("duplicate_key", Some("x"), &["a/x.md", "b/x.md"], None),
                record("invalid_key", Some("bad_name"), &["docs/Bad_Name.md"], None),
                record("invalid_key", None, &["docs/a.txt"], None),
                record(
                    "sidecar_missing",
                    Some("plan"),
                    &["docs/plan.md", "docs/plan.sidecar.toml"],
                    Some("docs/plan.md")
                ),
            ]
        );
    }

    // mutation: decode a `rel_paths` that does not parse as an empty list.
    #[test]
    fn problems_refuses_a_rel_paths_column_that_does_not_parse() {
        for text in ["not json", "{}", "[1, 2]"] {
            let conn = open_in_memory().unwrap();
            conn.execute(
                "INSERT INTO problem (kind, \"key\", rel_paths, origin) \
                 VALUES ('invalid_key', NULL, ?1, NULL)",
                params![text],
            )
            .unwrap();
            let err = problems(&conn).unwrap_err();
            assert!(
                matches!(
                    err.downcast_ref::<rusqlite::Error>(),
                    Some(rusqlite::Error::FromSqlConversionFailure(2, ..))
                ),
                "{text:?}: {err:#}"
            );
        }
    }

    // The tests below build a real index over a real repository: the entry date and the history
    // times are what the build wrote, not rows a test inserted.

    const T0: i64 = 1_700_000_000;
    /// `created: 2026-03-04` at 00:00:00 UTC, in milliseconds.
    const ENTRY_CREATED_MS: i64 = 1_772_582_400_000;
    const ENTRY: &str = "docs/entries/e.md";
    const PLAIN: &str = "docs/plain.md";

    /// An entry document `parse_entry` accepts, `created` 2026-03-04; `rev` varies the body.
    fn entry_text(rev: u8) -> String {
        format!(
            "---\nentry_kind: finding\ntitle: E\nstatus: open\nstatus_since: 2026-11-01\n\
             created: 2026-03-04\n---\n# E {rev}\n"
        )
    }

    fn plain_text(rev: u8) -> String {
        format!("---\ntitle: Plain\n---\n# Plain {rev}\n")
    }

    fn sig_at(seconds: i64) -> git2::Signature<'static> {
        git2::Signature::new("T", "t@example.invalid", &git2::Time::new(seconds, 0)).unwrap()
    }

    /// An origin with two commits, the entry document and the ordinary document in both: added at
    /// `T0`, changed at `T0 + 100`. `HEAD` is the second.
    fn origin_with_two_commits(dir: &std::path::Path) -> git2::Repository {
        use crate::librarian::derived::testkit::{commit_files_at, repo_with_commit};

        let first_sig = sig_at(T0);
        let (e1, p1) = (entry_text(1), plain_text(1));
        let origin = repo_with_commit(
            dir,
            &[
                (ENTRY, 0o100644, e1.as_bytes()),
                (PLAIN, 0o100644, p1.as_bytes()),
            ],
            &first_sig,
            &first_sig,
            "first",
        );
        let first = origin.head().unwrap().peel_to_commit().unwrap();
        let second_sig = sig_at(T0 + 100);
        let (e2, p2) = (entry_text(2), plain_text(2));
        let second = commit_files_at(
            &origin,
            &[(ENTRY, e2.as_bytes()), (PLAIN, p2.as_bytes())],
            &[&first],
            "second",
            &second_sig,
            &second_sig,
        );
        let branch = origin
            .find_reference("HEAD")
            .unwrap()
            .symbolic_target()
            .unwrap()
            .to_owned();
        origin.reference(&branch, second, true, "fixture").unwrap();
        drop(first);
        origin
    }

    /// The full build over `repo`'s `HEAD`.
    fn built_over(repo: &git2::Repository) -> Connection {
        use crate::librarian::derived::build::{build_full, BuildInput};
        use crate::librarian::derived::scan::open_commit;

        let commit = open_commit(repo, "HEAD").unwrap();
        let input =
            BuildInput::from_commit(repo, &commit, std::path::Path::new("/fixture")).unwrap();
        let mut conn = open_in_memory().unwrap();
        build_full(&mut conn, &input).unwrap();
        conn
    }

    /// The same origin cloned with `--depth 1` and built: a bounded history.
    fn shallow_build_of(parent: &std::path::Path, origin: &std::path::Path) -> Connection {
        use crate::librarian::derived::testkit::git;

        let clone_path = parent.join("clone");
        let url = format!("file://{}", origin.display());
        git(
            parent,
            &[
                "clone",
                "--quiet",
                "--depth",
                "1",
                &url,
                clone_path.to_str().unwrap(),
            ],
        );
        let clone = git2::Repository::open(&clone_path).unwrap();
        assert!(clone.is_shallow(), "precondition: the clone is shallow");
        let conn = built_over(&clone);
        let shallow: i64 = conn
            .query_row("SELECT shallow FROM history_meta", [], |r| r.get(0))
            .unwrap();
        assert_eq!(shallow, 1, "precondition: the history is bounded");
        conn
    }

    fn row_of(conn: &Connection, rel: &str) -> DocumentRow {
        document_at(conn, rel).unwrap().unwrap()
    }

    fn assert_entry_doc_row(conn: &Connection, rel: &str, created: &str) {
        let stored: String = conn
            .query_row(
                "SELECT created FROM entry_doc WHERE rel_path = ?1",
                params![rel],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored, created, "precondition: the entry_doc row");
    }

    // mutation: ignore the entry date and keep the history rule; take the history value in a
    // bounded history; give the entry date an offset or forget the factor 1000.
    #[test]
    fn an_entry_documents_created_at_is_its_frontmatter_date() {
        let parent = tempfile::tempdir().unwrap();
        let origin_path = parent.path().join("origin");
        let origin = origin_with_two_commits(&origin_path);

        // Full history: the `added` row says `T0`, and the record says 2026-03-04.
        let full = built_over(&origin);
        assert_entry_doc_row(&full, ENTRY, "2026-03-04");
        assert_eq!(row_of(&full, ENTRY).created_at_ms, Some(ENTRY_CREATED_MS));
        assert_ne!(ENTRY_CREATED_MS, T0 * 1000, "the history says another time");

        // A shallow clone: the history rule gives null, the record is still there.
        let shallow = shallow_build_of(parent.path(), &origin_path);
        assert_entry_doc_row(&shallow, ENTRY, "2026-03-04");
        assert_eq!(
            row_of(&shallow, ENTRY).created_at_ms,
            Some(ENTRY_CREATED_MS)
        );
    }

    // mutation: apply the entry date to every document (a document with no `entry_doc` row gets
    // NULL or the date); drop the history rule for an ordinary document.
    #[test]
    fn an_ordinary_documents_created_at_still_comes_from_the_added_row() {
        let parent = tempfile::tempdir().unwrap();
        let origin_path = parent.path().join("origin");
        let origin = origin_with_two_commits(&origin_path);

        let full = built_over(&origin);
        let count: i64 = full
            .query_row(
                "SELECT COUNT(*) FROM entry_doc WHERE rel_path = ?1",
                params![PLAIN],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0, "precondition: an ordinary document");
        assert_eq!(row_of(&full, PLAIN).created_at_ms, Some(T0 * 1000));

        // In a bounded history it stays the history rule's null.
        let shallow = shallow_build_of(parent.path(), &origin_path);
        assert_eq!(row_of(&shallow, PLAIN).created_at_ms, None);
    }

    // mutation: take `updated_at` from the entry date, or from the `added` row, for an entry
    // document.
    #[test]
    fn updated_at_is_still_the_newest_history_row_for_an_entry_document() {
        let parent = tempfile::tempdir().unwrap();
        let origin_path = parent.path().join("origin");
        let origin = origin_with_two_commits(&origin_path);

        let full = built_over(&origin);
        assert_entry_doc_row(&full, ENTRY, "2026-03-04");
        assert_eq!(row_of(&full, ENTRY).updated_at_ms, Some((T0 + 100) * 1000));

        // The bounded history's newest row is the clone's one commit, which is the second.
        let shallow = shallow_build_of(parent.path(), &origin_path);
        assert_entry_doc_row(&shallow, ENTRY, "2026-03-04");
        assert_eq!(
            row_of(&shallow, ENTRY).updated_at_ms,
            Some((T0 + 100) * 1000)
        );
    }

    // The tests below read events, edges and history that the build wrote from committed files.

    use crate::librarian::derived::testkit::{build_files, Built};
    use crate::librarian::text::event_text::{render_event_section, EventSource, EventText};

    /// Event times: a base and a step of one minute, so that a bound lands on a known event.
    const E0: i64 = 1_794_637_800_000;
    const STEP: i64 = 60_000;

    fn event(id: &str, kind: &str, at: i64) -> EventText {
        EventText {
            id: id.to_owned(),
            kind: kind.to_owned(),
            created_at_ms: E0 + at * STEP,
            author: Some("alice".to_owned()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: Vec::new(),
            payload: serde_json::json!({"text": id}),
        }
    }

    /// A document whose event sections are `events`, in that order, under one `## Events` heading.
    /// The first section's heading is on line 8.
    fn with_events(events: &[EventText]) -> String {
        let mut text = String::from("---\ntitle: Notes\n---\n# Notes\n\n## Events\n\n");
        for e in events {
            text.push_str(&render_event_section(e));
        }
        text
    }

    fn ids(events: &[EventRecord]) -> Vec<&str> {
        events.iter().map(|e| e.event_id.as_str()).collect()
    }

    /// `docs/n.md` with four events: `a` at 0, `b` and `c` both at 1 (`c` is below `b`), `d` at 2.
    fn four_events() -> Built {
        let text = with_events(&[
            event("a", "note", 0),
            event("b", "note", 1),
            event("c", "verdict", 1),
            event("d", "note", 2),
        ]);
        build_files(&[("docs/n.md", &text)])
    }

    // mutation: order by `created_at_ms` ascending, or by the event id, or leave out the heading
    // line tie-break; make a bound exclusive; apply `limit` before the bounds.
    #[test]
    fn events_of_returns_newest_first_and_honours_every_bound() {
        let built = four_events();
        let conn = &built.conn;
        let all = events_of(conn, "docs/n.md", None, None, None, 100).unwrap();
        // `b` and `c` share a millisecond: the section lower in the file comes first.
        assert_eq!(ids(&all), ["d", "c", "b", "a"]);
        assert!(all[1].heading_line > all[2].heading_line);

        let since = events_of(conn, "docs/n.md", None, Some(E0 + STEP), None, 100).unwrap();
        assert_eq!(ids(&since), ["d", "c", "b"], "since is inclusive");
        let until = events_of(conn, "docs/n.md", None, None, Some(E0 + STEP), 100).unwrap();
        assert_eq!(ids(&until), ["c", "b", "a"], "until is inclusive");
        let both = events_of(
            conn,
            "docs/n.md",
            None,
            Some(E0 + STEP),
            Some(E0 + STEP),
            100,
        );
        assert_eq!(ids(&both.unwrap()), ["c", "b"]);
        let crossed = events_of(conn, "docs/n.md", None, Some(E0 + 2 * STEP), Some(E0), 100);
        assert!(crossed.unwrap().is_empty(), "a crossed window is empty");

        // The limit cuts the filtered set, newest first.
        let page = events_of(conn, "docs/n.md", None, Some(E0 + STEP), None, 2).unwrap();
        assert_eq!(ids(&page), ["d", "c"]);
        let zero = events_of(conn, "docs/n.md", None, None, None, 0).unwrap();
        assert!(zero.is_empty());
        // Another document's events are not these.
        let other = events_of(conn, "docs/other.md", None, None, None, 100).unwrap();
        assert!(other.is_empty());
    }

    // mutation: key the rows on the event id, or collapse equal ids.
    #[test]
    fn events_of_keeps_two_sections_with_one_id_as_two_rows() {
        let mut first = event("same", "note", 0);
        first.payload = serde_json::json!({"text": "one"});
        let mut second = event("same", "note", 1);
        second.payload = serde_json::json!({"text": "two"});
        let text = with_events(&[first, second]);
        let built = build_files(&[("docs/n.md", &text)]);

        let rows = events_of(&built.conn, "docs/n.md", None, None, None, 100).unwrap();

        assert_eq!(ids(&rows), ["same", "same"]);
        assert_ne!(rows[0].heading_line, rows[1].heading_line);
        assert_eq!(rows[0].payload["text"], "two");
        assert_eq!(rows[1].payload["text"], "one");
    }

    // mutation: ignore the kinds filter, or negate it.
    #[test]
    fn events_of_with_a_kinds_filter_that_matches_none_is_empty() {
        let built = four_events();
        let conn = &built.conn;

        let kinds = ["decision".to_owned()];
        let none = events_of(conn, "docs/n.md", Some(&kinds), None, None, 100);
        assert!(none.unwrap().is_empty());

        let kinds = ["verdict".to_owned()];
        let one = events_of(conn, "docs/n.md", Some(&kinds), None, None, 100);
        assert_eq!(ids(&one.unwrap()), ["c"]);
        let kinds = ["verdict".to_owned(), "note".to_owned()];
        let two = events_of(conn, "docs/n.md", Some(&kinds), None, None, 100);
        assert_eq!(ids(&two.unwrap()), ["d", "c", "b", "a"]);
    }

    // mutation: read an empty list as `IN ()`, which matches no row.
    #[test]
    fn events_of_with_an_empty_kinds_list_is_no_filter() {
        let built = four_events();
        let conn = &built.conn;

        let unfiltered = events_of(conn, "docs/n.md", None, None, None, 100).unwrap();
        let empty = events_of(conn, "docs/n.md", Some(&[]), None, None, 100).unwrap();

        assert_eq!(empty.len(), 4);
        assert_eq!(empty, unfiltered);
    }

    // mutation: read a column from the wrong index, or leave a JSON column as text.
    #[test]
    fn events_of_decodes_every_column() {
        let mut e = event("n-1", "note", 0);
        e.anchor_commit = Some("a1".to_owned());
        e.head_commit = Some("h2".to_owned());
        e.parent = Some("p3".to_owned());
        e.resolves = Some("r4".to_owned());
        e.mutates = vec!["[[b]]".to_owned(), "[[c]]".to_owned()];
        e.source = Some(EventSource {
            kind: "url".to_owned(),
            uri: "https://example.invalid/x".to_owned(),
            payload: Some(serde_json::json!({"k": 1})),
        });
        let mut bare = event("n-2", "note", 1);
        bare.author = None;
        let text = with_events(&[e, bare]);
        let built = build_files(&[("docs/n.md", &text)]);

        let rows = events_of(&built.conn, "docs/n.md", None, None, None, 100).unwrap();

        let (bare, full) = (&rows[0], &rows[1]);
        assert_eq!(full.rel_path, "docs/n.md");
        assert_eq!(full.heading_line, 8);
        assert_eq!(full.kind, "note");
        assert_eq!(full.created_at_ms, E0);
        assert_eq!(full.author.as_deref(), Some("alice"));
        assert_eq!(full.anchor_commit.as_deref(), Some("a1"));
        assert_eq!(full.head_commit.as_deref(), Some("h2"));
        assert_eq!(full.parent.as_deref(), Some("p3"));
        assert_eq!(full.resolves.as_deref(), Some("r4"));
        assert_eq!(full.mutates, ["[[b]]", "[[c]]"]);
        assert_eq!(full.payload, serde_json::json!({"text": "n-1"}));
        assert_eq!(
            full.source,
            Some(serde_json::json!({
                "kind": "url", "uri": "https://example.invalid/x", "payload": {"k": 1}
            }))
        );
        assert_eq!(bare.author, None);
        assert_eq!(bare.source, None);
        assert!(bare.mutates.is_empty());
    }

    fn insert_event(conn: &Connection, source: Option<&str>, mutates: &str, payload: &str) {
        conn.execute(
            "INSERT INTO event (rel_path, heading_line, end_line, event_id, kind, created_at_ms, \
             author, anchor_commit, head_commit, parent, resolves, source_json, mutates, \
             payload_json) VALUES ('docs/n.md', 1, 2, 'x', 'note', 1, NULL, NULL, NULL, NULL, \
             NULL, ?1, ?2, ?3)",
            params![source, mutates, payload],
        )
        .unwrap();
    }

    // mutation: turn a column that does not parse into `Null` or an empty list.
    #[test]
    fn events_of_refuses_a_json_column_that_does_not_parse() {
        for (source, mutates, payload) in [
            (None, "[]", "{not json"),
            (Some("{not json"), "[]", "{}"),
            (None, "not a list", "{}"),
            (None, "[1, 2]", "{}"),
        ] {
            let conn = open_in_memory().unwrap();
            insert_event(&conn, source, mutates, payload);
            let err = events_of(&conn, "docs/n.md", None, None, None, 10).unwrap_err();
            assert!(
                matches!(err, rusqlite::Error::FromSqlConversionFailure(..)),
                "{source:?} {mutates:?} {payload:?}: {err:?}"
            );
        }
        let conn = open_in_memory().unwrap();
        insert_event(&conn, Some(r#"{"kind":"k"}"#), "[]", "{}");
        assert_eq!(
            events_of(&conn, "docs/n.md", None, None, None, 10).unwrap()[0].source,
            Some(serde_json::json!({"kind": "k"}))
        );
    }

    fn resolving(id: &str, resolves: &str, at: i64) -> EventText {
        let mut e = event(id, "verdict", at);
        e.resolves = Some(resolves.to_owned());
        e
    }

    // mutation: drop the `rel_path` condition, so that a verdict of another document answers.
    #[test]
    fn event_resolved_by_finds_the_verdict_in_the_same_document_only() {
        let here = with_events(&[event("i-1", "intent", 0), resolving("v-here", "i-1", 1)]);
        // The other document's verdict is the newer one: it must not answer for `docs/n.md`.
        let there = with_events(&[resolving("v-there", "i-1", 5)]);
        let bare = with_events(&[event("i-1", "intent", 0)]);
        let built = build_files(&[
            ("docs/n.md", &here),
            ("docs/other.md", &there),
            ("docs/bare.md", &bare),
        ]);
        let conn = &built.conn;

        let at = |rel: &str, id: &str| event_resolved_by(conn, rel, id).unwrap();

        assert_eq!(at("docs/n.md", "i-1").as_deref(), Some("v-here"));
        assert_eq!(at("docs/other.md", "i-1").as_deref(), Some("v-there"));
        assert_eq!(at("docs/bare.md", "i-1"), None, "nothing resolves it here");
        assert_eq!(at("docs/n.md", "no-such-event"), None);
    }

    // mutation: take the oldest verdict, or order by the heading line.
    #[test]
    fn event_resolved_by_with_two_verdicts_takes_the_newest() {
        // The newer verdict sits higher in the file, so a heading-line order picks the older.
        let text = with_events(&[
            resolving("v-new", "i-1", 4),
            resolving("v-old", "i-1", 2),
            event("i-1", "intent", 0),
        ]);
        let built = build_files(&[("docs/n.md", &text)]);

        let got = event_resolved_by(&built.conn, "docs/n.md", "i-1").unwrap();

        assert_eq!(got.as_deref(), Some("v-new"));
    }

    /// The citations of the fixtures below. `docs/a.md` carries one of each edge kind.
    const CITING: &str = "# A\n\n## L-1 — local definition\n\n\
         **Depends on:** [[target]]\n\n\
         See [[target]] and [[target:F-1]].\n\
         Back to L-1 here.\nUnknown [[nokey]].\n\
         Colliding [[same]].\nCross [[other-repo/target]].\n\
         Malformed [[Bad Key!]].\nUndefined [[target:Z-9]].\n\
         Ambiguous [[logs:F-1]].\n";

    fn citing() -> Built {
        build_files(&[
            ("docs/a.md", CITING),
            ("docs/target.md", "# Target\n\n## F-1 — the entry\n"),
            ("docs/dup/same.md", "# one\n"),
            ("docs/other/same.md", "# two\n"),
            ("logs/readme.md", "# Logs\n"),
            ("logs/x-log.md", "## F-1 — x\n"),
            ("logs/y-log.md", "## F-1 — y\n"),
        ])
    }

    // mutation: key the map by the sidecar's path; keep a row with no prompt.
    #[test]
    fn augmentation_shapes_give_the_prompt_of_each_declaring_document() {
        let declaring = |decl: &str| {
            format!("---\nkind: tracker\nstatus: active\nexpects_augmentation: {decl}\n---\n# T\n")
        };
        let built = build_files(&[
            ("docs/t.md", &declaring("docs/aug/t.yaml")),
            ("docs/aug/t.yaml", "prompt: P\n"),
            ("docs/u.md", &declaring("docs/aug/u.yaml")),
            ("docs/aug/u.yaml", "prompt: Q\n"),
            ("docs/missing.md", &declaring("docs/aug/none.yaml")),
            ("docs/plain.md", "# Plain\n"),
        ]);

        let shapes = augmentation_shapes(&built.conn).unwrap();

        let mut got: Vec<(&str, &str)> = shapes
            .iter()
            .map(|(k, v)| (k.as_str(), v.prompt.as_str()))
            .collect();
        got.sort();
        assert_eq!(got, [("docs/t.md", "P"), ("docs/u.md", "Q")]);
    }

    // mutation: give a NULL `rel` an empty string, or the kind; show a stored `rel` as `cites`.
    #[test]
    fn edges_from_gives_cites_for_a_null_rel() {
        let built = citing();

        let (edges, _) = edges_from(&built.conn, "docs/a.md").unwrap();

        let rels: Vec<(&str, &str)> = edges
            .iter()
            .map(|e| (e.kind.as_str(), e.rel.as_str()))
            .collect();
        // In `ord` order: the relation citation, the file citation, the entry citation.
        assert_eq!(
            rels,
            [
                ("file", "depends_on"),
                ("file", "cites"),
                ("entry", "cites")
            ]
        );
    }

    // mutation: count `local` or `cross_repo` as unresolved; leave a kind out of the count; count
    // a resolved edge.
    #[test]
    fn edges_from_counts_malformed_and_unknown_key_as_unresolved_but_not_local_or_cross_repo() {
        let built = citing();
        let kinds: Vec<String> = built
            .conn
            .prepare("SELECT kind FROM edge WHERE src_rel_path = 'docs/a.md' ORDER BY ord")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // The precondition: the fixture holds all nine kinds of the build, `local` and
        // `cross_repo` among them.
        for kind in [
            "file",
            "entry",
            "local",
            "unknown_key",
            "key_collision",
            "undefined_token",
            "ambiguous_token",
            "cross_repo",
            "malformed",
        ] {
            assert!(kinds.iter().any(|k| k == kind), "no {kind} edge: {kinds:?}");
        }

        let (edges, unresolved) = edges_from(&built.conn, "docs/a.md").unwrap();

        // unknown_key, key_collision, undefined_token, ambiguous_token, malformed.
        assert_eq!(unresolved, 5);
        assert_eq!(edges.len(), 3);
        // A document with no citation has neither.
        let (none, zero) = edges_from(&built.conn, "docs/target.md").unwrap();
        assert!(none.is_empty());
        assert_eq!(zero, 0);
    }

    // mutation: join on `target_key` (the key as written) instead of `dst_key`, or return the key
    // in place of the path. `[[logs:F-2]]` tells the columns apart: `F-2` is defined by
    // `logs/x-log.md` alone, so the edge's `dst_key` is `x-log` while its `target_key` is `logs`.
    #[test]
    fn edges_from_joins_dst_key_to_the_documents_path() {
        let built = build_files(&[
            (
                "docs/a.md",
                "# A\n\nSee [[guide]] and [[target:F-1]] and [[logs:F-2]].\n",
            ),
            ("docs/guide/README.md", "# Guide\n"),
            ("notes/target.md", "# Target\n\n## F-1 — entry\n"),
            ("logs/readme.md", "# Logs\n"),
            ("logs/x-log.md", "## F-2 — x\n"),
        ]);
        let written: Vec<(String, Option<String>)> = built
            .conn
            .prepare(
                "SELECT kind, target_key FROM edge WHERE src_rel_path = 'docs/a.md' ORDER BY ord",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        // The precondition: the folder-owned entry was cited by the folder's key, not its own.
        assert_eq!(written[2], ("entry".to_owned(), Some("logs".to_owned())));

        let (edges, unresolved) = edges_from(&built.conn, "docs/a.md").unwrap();

        assert_eq!(unresolved, 0);
        assert_eq!(
            edges,
            [
                EdgeRecord {
                    src_rel_path: "docs/a.md".to_owned(),
                    dst_rel_path: "docs/guide/README.md".to_owned(),
                    dst_key: "guide".to_owned(),
                    rel: "cites".to_owned(),
                    kind: "file".to_owned(),
                    line: 3,
                    token: None,
                },
                EdgeRecord {
                    src_rel_path: "docs/a.md".to_owned(),
                    dst_rel_path: "notes/target.md".to_owned(),
                    dst_key: "target".to_owned(),
                    rel: "cites".to_owned(),
                    kind: "entry".to_owned(),
                    line: 3,
                    token: Some("F-1".to_owned()),
                },
                EdgeRecord {
                    src_rel_path: "docs/a.md".to_owned(),
                    dst_rel_path: "logs/x-log.md".to_owned(),
                    dst_key: "x-log".to_owned(),
                    rel: "cites".to_owned(),
                    kind: "entry".to_owned(),
                    line: 3,
                    token: Some("F-2".to_owned()),
                },
            ]
        );
    }

    /// One edge of `edges_to`'s fixture, as the test spells it: `kind` is `entry` exactly when it
    /// names a token.
    fn edge_rec(
        src: &str,
        dst: &str,
        key: &str,
        rel: &str,
        line: u32,
        token: Option<&str>,
    ) -> EdgeRecord {
        EdgeRecord {
            src_rel_path: src.to_owned(),
            dst_rel_path: dst.to_owned(),
            dst_key: key.to_owned(),
            rel: rel.to_owned(),
            kind: if token.is_some() { "entry" } else { "file" }.to_owned(),
            line,
            token: token.map(str::to_owned),
        }
    }

    // E4d-R6: `get`'s incoming links. mutation: select by `target_key` (the key as written) instead
    // of `dst_key`; keep an unresolved kind; drop the line or the token; order by `ord` alone.
    // `[[logs:F-2]]` tells the key columns apart: its `target_key` is `logs`, its `dst_key` `x-log`.
    #[test]
    fn edges_to_gives_the_incoming_edges_of_a_key() {
        let built = build_files(&[
            (
                "docs/b.md",
                "# B\n\n**Depends on:** [[target]]\n\nSee [[target:F-1]] and [[target:Z-9]].\n",
            ),
            (
                "docs/a.md",
                "# A\n\nSee [[target]].\nAgain [[target]] and [[logs:F-2]].\n",
            ),
            ("notes/target.md", "# Target\n\n## F-1 — entry\n"),
            ("logs/readme.md", "# Logs\n"),
            ("logs/x-log.md", "## F-2 — x\n"),
        ]);
        let target = "notes/target.md";

        let to_target = edges_to(&built.conn, "target").unwrap();

        // By citing document (byte order), then citation order; `[[target:Z-9]]` names no entry
        // of `target` (`undefined_token`) and is not an edge into it.
        assert_eq!(
            to_target,
            [
                edge_rec("docs/a.md", target, "target", "cites", 3, None),
                edge_rec("docs/a.md", target, "target", "cites", 4, None),
                edge_rec("docs/b.md", target, "target", "depends_on", 3, None),
                edge_rec("docs/b.md", target, "target", "cites", 5, Some("F-1")),
            ]
        );
        assert_eq!(
            edges_to(&built.conn, "x-log").unwrap(),
            [edge_rec(
                "docs/a.md",
                "logs/x-log.md",
                "x-log",
                "cites",
                4,
                Some("F-2")
            )]
        );
        // The folder key `logs` was written, but the edge resolved to `x-log`.
        assert!(edges_to(&built.conn, "logs").unwrap().is_empty());
        assert!(edges_to(&built.conn, "nokey").unwrap().is_empty());
        // `edges_from` carries the same line and token, so both directions read alike.
        let (from_b, _) = edges_from(&built.conn, "docs/b.md").unwrap();
        assert_eq!(
            from_b,
            [
                edge_rec("docs/b.md", target, "target", "depends_on", 3, None),
                edge_rec("docs/b.md", target, "target", "cites", 5, Some("F-1")),
            ]
        );
    }

    // mutation: order by commit time ascending, or by the sha; read the time as milliseconds.
    #[test]
    fn history_of_is_ascending_and_in_seconds() {
        let dir = tempfile::tempdir().unwrap();
        let origin = origin_with_two_commits(dir.path());
        let second = origin.head().unwrap().peel_to_commit().unwrap();
        let first = second.parent(0).unwrap();
        let conn = built_over(&origin);

        let rows = history_of(&conn, ENTRY).unwrap();

        assert_eq!(
            rows,
            [
                HistoryRow {
                    walk_pos: 0,
                    commit_sha: second.id().to_string(),
                    committed_at_s: T0 + 100,
                },
                HistoryRow {
                    walk_pos: 1,
                    commit_sha: first.id().to_string(),
                    committed_at_s: T0,
                },
            ]
        );
        assert!(history_of(&conn, "docs/none.md").unwrap().is_empty());
    }

    // mutation: read `shallow` as true when the row is absent, or ignore the row.
    #[test]
    fn history_is_bounded_reads_the_meta_row() {
        let conn = open_in_memory().unwrap();
        assert!(!history_is_bounded(&conn).unwrap(), "no row is not bounded");
        meta(&conn, 0);
        assert!(!history_is_bounded(&conn).unwrap());
        conn.execute("UPDATE history_meta SET shallow = 1", [])
            .unwrap();
        assert!(history_is_bounded(&conn).unwrap());

        let parent = tempfile::tempdir().unwrap();
        let origin_path = parent.path().join("origin");
        let origin = origin_with_two_commits(&origin_path);
        assert!(!history_is_bounded(&built_over(&origin)).unwrap());
        assert!(history_is_bounded(&shallow_build_of(parent.path(), &origin_path)).unwrap());
    }

    #[test]
    fn kg_edges_and_anchor_queries_materialize_inverses_symmetrics_and_overlaps() {
        let conn = open_in_memory().unwrap();
        doc(&conn, "docs/a.md", Some("task-a"), Some("A"));
        doc(&conn, "docs/b.md", Some("task-b"), Some("B"));
        doc(&conn, "docs/c.md", Some("adr-c"), Some("C"));
        // `task-a` wrote `**Blocks:** [[task-b]]` -> inverse of `depends_on`, meaning `task-b depends_on task-a`
        conn.execute(
            "INSERT INTO edge (src_rel_path, ord, line, kind, target_key, dst_key, rel, origin, canonical_rel, direction) \
             VALUES ('docs/a.md', 0, 5, 'file', 'task-b', 'task-b', 'blocks', 'body_rel', 'depends_on', 'inverse')",
            [],
        )
        .unwrap();
        // `task-b` wrote `**Conflicts with:** [[adr-c]]` -> symmetric
        conn.execute(
            "INSERT INTO edge (src_rel_path, ord, line, kind, target_key, dst_key, rel, origin, canonical_rel, direction) \
             VALUES ('docs/b.md', 0, 8, 'file', 'adr-c', 'adr-c', 'conflicts_with', 'body_rel', 'conflicts_with', 'symmetric')",
            [],
        )
        .unwrap();

        let from_b = kg_edges_from(&conn, "task-b", Some("depends_on")).unwrap();
        assert_eq!(from_b.len(), 1);
        assert_eq!(from_b[0].src_key.as_deref(), Some("task-b"));
        assert_eq!(from_b[0].dst_key, "task-a");

        let to_a = kg_edges_to(&conn, "task-a", Some("depends_on")).unwrap();
        assert_eq!(to_a.len(), 1);
        assert_eq!(to_a[0].src_key.as_deref(), Some("task-b"));

        // Symmetric `conflicts_with` is visible outgoing from `adr-c` too.
        let from_c = kg_edges_from(&conn, "adr-c", Some("conflicts_with")).unwrap();
        assert_eq!(from_c.len(), 1);
        assert_eq!(from_c[0].dst_key, "task-b");

        // Anchors: whole-file on `docs/a.md`, `#alpha` on `docs/b.md`, `#beta` on `docs/c.md`.
        for (src, ord, frag, kind, scope) in [
            ("docs/a.md", 0_i64, None, "file", "full"),
            ("docs/b.md", 0, Some("alpha"), "symbol", "signature"),
            ("docs/c.md", 0, Some("beta"), "symbol", "full"),
        ] {
            conn.execute(
                "INSERT INTO anchor (src_rel_path, ord, target_path, target_fragment, kind, anchor_scope, recorded_sha256) \
                 VALUES (?1, ?2, 'src/x.rs', ?3, ?4, ?5, 'aa')",
                params![src, ord, frag, kind, scope],
            )
            .unwrap();
        }
        assert_eq!(
            anchors_of_doc(&conn, "docs/b.md").unwrap()[0].anchor_scope,
            "signature"
        );
        assert_eq!(anchors_at_path(&conn, "src/x.rs", None).unwrap().len(), 3);
        assert_eq!(
            anchors_at_path(&conn, "src/x.rs", Some("alpha"))
                .unwrap()
                .len(),
            1
        );
        // Overlapping `src/x.rs#alpha` includes whole-file (`task-a`) + `#alpha` (`task-b`), NOT `#beta` (`adr-c`).
        let overlap: Vec<Option<String>> = anchors_overlapping(&conn, "src/x.rs", Some("alpha"))
            .unwrap()
            .into_iter()
            .map(|a| a.src_key)
            .collect();
        assert_eq!(overlap, [Some("task-a".into()), Some("task-b".into())]);

        // Colliding `shared_keys` on `s."key"` (`dup-k` shared by `docs/d1/dup-k.md` and
        // `docs/d2/dup-k.md`) must be excluded from both `kg_edges_from` and `kg_edges_to`.
        doc(&conn, "docs/d1/dup-k.md", Some("dup-k"), Some("Dup 1"));
        doc(&conn, "docs/d2/dup-k.md", Some("dup-k"), Some("Dup 2"));
        conn.execute(
            "INSERT INTO edge (src_rel_path, ord, line, kind, target_key, dst_key, rel, origin, canonical_rel, direction) \
             VALUES ('docs/d1/dup-k.md', 0, 3, 'file', 'task-a', 'task-a', 'depends_on', 'body_rel', 'depends_on', 'forward')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO edge (src_rel_path, ord, line, kind, target_key, dst_key, rel, origin, canonical_rel, direction) \
             VALUES ('docs/d2/dup-k.md', 0, 3, 'file', 'task-a', 'task-a', 'blocks', 'body_rel', 'depends_on', 'inverse')",
            [],
        )
        .unwrap();
        assert!(
            kg_edges_from(&conn, "dup-k", None).unwrap().is_empty(),
            "colliding source key must not answer kg_edges_from"
        );
        assert!(
            kg_edges_to(&conn, "dup-k", None).unwrap().is_empty(),
            "colliding source key must not answer kg_edges_to"
        );
        // `task-a` must not receive a duplicate-key source edge either.
        assert_eq!(
            kg_edges_to(&conn, "task-a", Some("depends_on"))
                .unwrap()
                .len(),
            1
        );
        assert!(kg_edges_from(&conn, "task-a", Some("depends_on"))
            .unwrap()
            .is_empty());
    }
}
