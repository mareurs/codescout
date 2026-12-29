//! In-process, daemon-free [`CodeVectorStore`] backed by **sqlite-vec** (`vec0`).
//!
//! This is the "lite" stack's code-search backend (see
//! `docs/plans/archive/2026-06-16-two-stack-retrieval-lite.md`): no Qdrant, no Docker —
//! just a per-project SQLite file with a statically-linked `vec0` virtual table.
//! It survives a locked-down VDI (no runtime DLL for an EDR to quarantine) and
//! needs only a remote OpenAI-compatible embedding endpoint.
//!
//! Dense-only by design: `vec0` ranks on the dense vector; the `sparse` /
//! `bm25_boost` / `disable_sparse` query args are ignored (the lite stack has no
//! sparse leg). This mirrors how memory recall and the librarian sqlite-vec
//! artifact store already behave.
//!
//! ## Storage layout
//! One DB per project id under a data dir resolved by
//! `crate::retrieval::config::resolve_sqlite_dir` and carried on
//! `RetrievalConfig::sqlite_dir` — `$CODESCOUT_SQLITE_DIR` if set, else
//! `<project_root>/.codescout/embeddings/`, else (rootless callers only)
//! `<home>/.codescout/embeddings/`. This store does NOT read the environment;
//! it is handed a directory. Tables are created lazily; the `vec0`
//! dimension is inferred from the first batch of embeddings (so a remote model's
//! native dim is adopted automatically). A dimension change requires a reindex —
//! same caveat as switching Qdrant embedders (WIN-22).

use crate::retrieval::code_store::{ChunkKind, CodeVectorStore, DOCUMENT_LANGUAGE};
use crate::retrieval::drift::ChunkRef;
use crate::retrieval::embedder::{EmbedOutput, SparseVector};
use crate::retrieval::payload::CodePayload;
use crate::retrieval::search::Hit;
use crate::sqlite_vec_ext::dense_blob;
use anyhow::{Context, Result};
use async_trait::async_trait;
use parking_lot::Mutex;
use rusqlite::Connection;

/// sqlite-vec's own ceiling on `k` in a KNN query (`SQLITE_VEC_VEC0_K_MAX`); a larger `k` is an error.
// cap-class: NOT_A_CAP — an external engine limit on the neighbour count fetched before the post-filter; the page is still cut at `limit`
const VEC0_K_MAX: usize = 4096;
/// Crossover between per-row `code_vec` point lookups and a full-table `vec0` KNN scan.
/// Point lookups into `vec0` cost ~270 µs/row; below this count they beat a full KNN scan,
/// above it KNN (and, if KNN hits `VEC0_K_MAX`, a single sequential scan of `code_vec`) wins.
// cap-class: NOT_A_CAP — query-planner crossover between two exact scoring strategies; neither drops results
const SMALL_SCOPE_POINT_LOOKUP_MAX: usize = 128;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

fn path_matches(file_path: &str, scope_path: &str) -> bool {
    file_path == scope_path
        || file_path
            .strip_prefix(scope_path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Euclidean L2 distance between a `vec0` little-endian `f32` blob and `query`,
/// matching `sqlite-vec`'s `vec_distance_L2`.
fn l2_distance_blob(blob: &[u8], query: &[f32]) -> Option<f32> {
    if blob.len() != query.len().checked_mul(4)? {
        return None;
    }
    let mut sum = 0.0_f64;
    for (&bytes, &q) in blob.as_chunks::<4>().0.iter().zip(query.iter()) {
        let v = f32::from_le_bytes(bytes);
        let d = (v as f64) - (q as f64);
        sum += d * d;
    }
    Some(sum.sqrt() as f32)
}

/// Exact point-lookup path for small scopes (`<= SMALL_SCOPE_POINT_LOOKUP_MAX` rows).
#[allow(clippy::too_many_arguments)]
fn query_within_path_point_lookup(
    conn: &Connection,
    project_id: &str,
    dense: &[f32],
    limit: usize,
    kind: ChunkKind,
    exclude_paths: &[String],
    path: &str,
    descendant_start: &str,
    descendant_end: &str,
) -> Result<Vec<Hit>> {
    let mut stmt = conn.prepare(
        "WITH scoped AS (
             SELECT * FROM code_chunk WHERE project_id = ?2 AND file_path = ?3
             UNION ALL
             SELECT * FROM code_chunk
             WHERE project_id = ?2 AND file_path >= ?4 AND file_path < ?5
         )
         SELECT vec_distance_L2(v.embedding, vec_f32(?1)) AS distance,
                c.chunk_id, c.file_path, c.start_line, c.end_line, c.content
         FROM scoped c CROSS JOIN code_vec v ON v.chunk_id = c.chunk_id
         WHERE (?6 IS NULL OR (c.language = ?7) = ?6)
           AND c.file_path NOT IN (SELECT value FROM json_each(?8))
         ORDER BY distance, c.file_path, c.start_line, c.end_line, c.chunk_id LIMIT ?9",
    )?;
    let rows = stmt.query_map(
        rusqlite::params![
            dense_blob(dense),
            project_id,
            path,
            descendant_start,
            descendant_end,
            kind.wants_document(),
            DOCUMENT_LANGUAGE,
            serde_json::to_string(exclude_paths)?,
            limit as i64,
        ],
        |row| {
            let distance: f32 = row.get(0)?;
            Ok(Hit {
                chunk_id: row.get(1)?,
                file_path: row.get(2)?,
                start_line: row.get(3)?,
                end_line: row.get(4)?,
                content: row.get(5)?,
                score: 1.0 / (1.0 + distance),
                rerank_score: None,
            })
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Exact single-pass sequential scan of `code_vec` for a scoped query whose matches
/// fell past `VEC0_K_MAX` in the global KNN. Avoids N per-row `vec0` point lookups.
#[allow(clippy::too_many_arguments)]
fn query_within_path_sequential_scan(
    conn: &Connection,
    project_id: &str,
    dense: &[f32],
    limit: usize,
    kind: ChunkKind,
    exclude_paths: &[String],
    path: &str,
    descendant_start: &str,
    descendant_end: &str,
) -> Result<Vec<Hit>> {
    let mut id_stmt = conn.prepare(
        "SELECT chunk_id, language, file_path, start_line, end_line FROM code_chunk
          WHERE project_id = ?1 AND file_path = ?2
         UNION ALL
         SELECT chunk_id, language, file_path, start_line, end_line FROM code_chunk
          WHERE project_id = ?1 AND file_path >= ?3 AND file_path < ?4",
    )?;
    let mut eligible: HashMap<String, (String, i64, i64)> = HashMap::new();
    let id_rows = id_stmt.query_map(
        rusqlite::params![project_id, path, descendant_start, descendant_end],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, i64>(4)?,
            ))
        },
    )?;
    for row in id_rows {
        let (chunk_id, lang, file_path, start_line, end_line) = row?;
        if kind.allows(&lang) && !exclude_paths.contains(&file_path) {
            eligible.insert(chunk_id, (file_path, start_line, end_line));
        }
    }
    if eligible.is_empty() {
        return Ok(Vec::new());
    }

    let mut vec_stmt = conn.prepare("SELECT chunk_id, embedding FROM code_vec")?;
    let mut scored: Vec<(f32, String, i64, i64, String)> =
        Vec::with_capacity(eligible.len().min(limit * 4));
    let mut rows = vec_stmt.query([])?;
    while let Some(row) = rows.next()? {
        let chunk_id = row.get_ref(0)?.as_str()?;
        let Some((file_path, start_line, end_line)) = eligible.get(chunk_id) else {
            continue;
        };
        let blob = row.get_ref(1)?.as_blob()?;
        if let Some(dist) = l2_distance_blob(blob, dense) {
            scored.push((
                dist,
                file_path.clone(),
                *start_line,
                *end_line,
                chunk_id.to_owned(),
            ));
        }
    }
    scored.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
    });
    scored.truncate(limit);

    let mut hydrate = conn.prepare(
        "SELECT chunk_id, file_path, start_line, end_line, content
           FROM code_chunk
          WHERE chunk_id = ?1",
    )?;
    let mut hits = Vec::with_capacity(scored.len());
    for (distance, _, _, _, chunk_id) in scored {
        if let Ok(hit) = hydrate.query_row(rusqlite::params![chunk_id], |row| {
            Ok(Hit {
                chunk_id: row.get(0)?,
                file_path: row.get(1)?,
                start_line: row.get(2)?,
                end_line: row.get(3)?,
                content: row.get(4)?,
                score: 1.0 / (1.0 + distance),
                rerank_score: None,
            })
        }) {
            hits.push(hit);
        }
    }
    Ok(hits)
}

/// Score only rows under `path`, choosing the fast exact strategy for the scope size:
/// - 0 scoped rows → empty immediately;
/// - small scope (`<= SMALL_SCOPE_POINT_LOOKUP_MAX`) → per-row `vec0` point lookups;
/// - large scope → `vec0` KNN (selectivity-scaled `k`, growing up to `VEC0_K_MAX`), which
///   is mathematically exact whenever `>= limit` scoped rows survive or `fetched < k`;
///   if `VEC0_K_MAX` is exhausted with `< limit` hits, fall back to a single sequential scan
///   of `code_vec` rather than N point lookups.
fn query_within_path(
    conn: &Connection,
    project_id: &str,
    dense: &[f32],
    limit: usize,
    kind: ChunkKind,
    exclude_paths: &[String],
    path: &str,
) -> Result<Vec<Hit>> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    // '0' follows '/' in ASCII, so this range is precisely the "path/" prefix.
    // Two disjoint index lookups let SQLite use idx_code_chunk_path in both scans.
    let descendant_start = format!("{path}/");
    let descendant_end = format!("{path}0");
    let scoped_count: usize = conn.query_row(
        "SELECT
             (SELECT count(*) FROM code_chunk WHERE project_id = ?1 AND file_path = ?2)
           + (SELECT count(*) FROM code_chunk WHERE project_id = ?1 AND file_path >= ?3 AND file_path < ?4)",
        rusqlite::params![project_id, path, descendant_start, descendant_end],
        |r| r.get::<_, i64>(0),
    )? as usize;
    if scoped_count == 0 {
        return Ok(Vec::new());
    }
    if scoped_count <= SMALL_SCOPE_POINT_LOOKUP_MAX {
        return query_within_path_point_lookup(
            conn,
            project_id,
            dense,
            limit,
            kind,
            exclude_paths,
            path,
            &descendant_start,
            &descendant_end,
        );
    }

    let total_count: usize = conn.query_row(
        "SELECT count(*) FROM code_chunk WHERE project_id = ?1",
        rusqlite::params![project_id],
        |r| r.get::<_, i64>(0),
    )? as usize;
    let ratio = total_count.saturating_add(scoped_count - 1) / scoped_count;
    let initial_k = if kind == ChunkKind::Any && exclude_paths.is_empty() && ratio == 1 {
        limit.saturating_add(1)
    } else {
        limit.saturating_mul(ratio).saturating_mul(4)
    }
    .clamp(1, VEC0_K_MAX);

    if let Some(hits) = knn_query(
        conn,
        project_id,
        dense,
        limit,
        initial_k,
        kind,
        exclude_paths,
        Some(path),
    )? {
        return Ok(hits);
    }

    query_within_path_sequential_scan(
        conn,
        project_id,
        dense,
        limit,
        kind,
        exclude_paths,
        path,
        &descendant_start,
        &descendant_end,
    )
}

/// Run the `vec0` KNN loop, post-filtering by exclusions and optional `path`.
///
/// Returns `Some(hits)` when the result is guaranteed complete:
/// - `fetched < k` (the index is exhausted), or
/// - `kept.len() >= limit` AND `kept[limit - 1]` has a strictly smaller distance
///   than the last row of the `k`-batch (so no equal-distance tie spans the `k`
///   boundary and pagination across `offset` cannot duplicate or skip tied rows).
///
/// Otherwise `k` grows up to `VEC0_K_MAX`. At `VEC0_K_MAX`, a scoped query
/// (`path.is_some()`) returns `None` so the caller falls back to an exact
/// sequential scan; an unscoped query returns `Some(kept)` truncated to `limit`:
/// a rare `kind` with fewer than `limit` chunks among the 4096 nearest gives a
/// short list, and a tie group that crosses row 4096 is cut there.
#[allow(clippy::too_many_arguments)]
fn knn_query(
    conn: &Connection,
    project_id: &str,
    dense: &[f32],
    limit: usize,
    initial_k: usize,
    kind: ChunkKind,
    exclude_paths: &[String],
    path: Option<&str>,
) -> Result<Option<Vec<Hit>>> {
    if limit == 0 {
        return Ok(Some(Vec::new()));
    }
    let mut stmt = conn.prepare(
        "SELECT v.distance, c.chunk_id, c.file_path, c.language, c.start_line, c.end_line, c.content
           FROM code_vec v JOIN code_chunk c ON c.chunk_id = v.chunk_id
          WHERE v.embedding MATCH vec_f32(?1) AND k = ?3 AND c.project_id = ?2
          ORDER BY v.distance, c.file_path, c.start_line, c.end_line, c.chunk_id",
    )?;
    let mut k = initial_k.clamp(1, VEC0_K_MAX);
    loop {
        let rows = stmt
            .query_map(
                rusqlite::params![dense_blob(dense), project_id, k as i64],
                |row| {
                    let distance: f64 = row.get(0)?;
                    Ok((
                        distance,
                        Hit {
                            chunk_id: row.get(1)?,
                            file_path: row.get(2)?,
                            start_line: row.get(4)?,
                            end_line: row.get(5)?,
                            content: row.get(6)?,
                            score: 1.0 / (1.0 + distance as f32),
                            rerank_score: None,
                        },
                        row.get::<_, String>(3)?, // language
                    ))
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let fetched = rows.len();
        let boundary_dist = rows.last().map(|(d, _, _)| *d);
        let mut kept: Vec<(f64, Hit)> = rows
            .into_iter()
            .filter(|(_, hit, lang)| {
                path.is_none_or(|p| path_matches(&hit.file_path, p))
                    && kind.allows(lang)
                    && !exclude_paths.contains(&hit.file_path)
            })
            .map(|(d, hit, _)| (d, hit))
            .collect();
        let no_tie_at_cut = kept.len() >= limit
            && boundary_dist.is_some_and(|boundary| kept[limit - 1].0 < boundary);
        if fetched < k || no_tie_at_cut {
            kept.truncate(limit);
            return Ok(Some(kept.into_iter().map(|(_, hit)| hit).collect()));
        }
        if k >= VEC0_K_MAX {
            if path.is_some() {
                return Ok(None);
            }
            kept.truncate(limit);
            return Ok(Some(kept.into_iter().map(|(_, hit)| hit).collect()));
        }
        // Each round reads every vector of the project again, so few rounds matter more than a
        // tight `k`: a page of 10 of a rare kind gets to the ceiling in three scans.
        k = k.saturating_mul(8).clamp(1, VEC0_K_MAX);
    }
}

const DDL: &str = "CREATE TABLE IF NOT EXISTS code_chunk (
                 chunk_id     TEXT PRIMARY KEY,
                 project_id   TEXT NOT NULL,
                 file_path    TEXT NOT NULL,
                 language     TEXT NOT NULL,
                 start_line   INTEGER NOT NULL,
                 end_line     INTEGER NOT NULL,
                 content      TEXT NOT NULL,
                 content_hash TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_code_chunk_project ON code_chunk(project_id);
             CREATE INDEX IF NOT EXISTS idx_code_chunk_path ON code_chunk(project_id, file_path);";

pub struct SqliteVecCodeStore {
    dir: PathBuf,
    /// One cached connection per project id. `vec0` connections are `!Sync`, so
    /// each is wrapped in its own mutex; the outer mutex guards the cache map.
    conns: Mutex<HashMap<String, Arc<Mutex<Connection>>>>,
}

impl SqliteVecCodeStore {
    /// Construct a store rooted at `dir` (one DB file per project id beneath it).
    pub fn at(dir: PathBuf) -> Self {
        Self {
            dir,
            conns: Mutex::new(HashMap::new()),
        }
    }

    /// Open (once) and cache the connection for `project_id`, creating the base
    /// `code_chunk` table. The `vec0` table is created lazily on first upsert,
    /// when the embedding dimension is known.
    fn conn_for(&self, project_id: &str) -> Result<Arc<Mutex<Connection>>> {
        crate::sqlite_vec_ext::open_conn(&self.dir, &self.conns, project_id, ".db", DDL)
    }

    /// The connection of a read. A project with no file gets an empty database in memory, so
    /// that a search leaves nothing behind in the project that it asks about. A file that went
    /// missing takes its cached connection with it, so that the next write makes a new one.
    fn conn_to_read(&self, project_id: &str) -> Result<Arc<Mutex<Connection>>> {
        let stem = crate::sqlite_vec_ext::sanitize_db_name(project_id);
        let path = self.dir.join(format!("{stem}.db"));
        // Not `exists()`: it calls a file that it cannot reach a missing one.
        let found = path
            .try_exists()
            .with_context(|| format!("look for sqlite-vec db {}", path.display()))?;
        if found {
            return self.conn_for(project_id);
        }
        self.conns.lock().remove(project_id);
        let conn = Connection::open_in_memory().context("open an empty index")?;
        conn.execute_batch(DDL).context("create code_chunk")?;
        Ok(Arc::new(Mutex::new(conn)))
    }

    /// Ensure the `code_vec` virtual table exists with the given dim. Validates
    /// against the existing dim (reindex required on a mismatch).
    fn ensure_vec_table(conn: &Connection, dim: usize) -> Result<()> {
        use rusqlite::OptionalExtension;
        // Probe table existence via sqlite_master first so a genuine read error
        // (corruption, lock) propagates instead of being swallowed as "no table
        // yet" — only a missing or empty table yields None below.
        let present: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='code_vec'",
                [],
                |_| Ok(true),
            )
            .optional()
            .context("probe code_vec existence")?
            .unwrap_or(false);
        if present {
            let blob_len: Option<i64> = conn
                .query_row("SELECT length(embedding) FROM code_vec LIMIT 1", [], |r| {
                    r.get(0)
                })
                .optional()
                .context("read existing code_vec dim")?;
            if let Some(blob_len) = blob_len {
                let existing_dim = (blob_len / 4) as usize;
                if existing_dim != dim {
                    anyhow::bail!(
                        "sqlite-vec code index dim mismatch: existing={existing_dim}, batch={dim}. \
                         The embedding model/dim changed — reindex with force=true to rebuild."
                    );
                }
            }
            return Ok(());
        }
        // FLOAT[N] requires the dim as a literal at CREATE time. vec0 defaults to
        // L2 distance (not cosine); `query` maps it to a score via 1/(1+dist).
        // Ranking matches the server stack's cosine distance only for L2-normalized
        // embeddings (what OpenAI-compatible code embedders emit), which the lite
        // stack assumes. See the two-stack plan's quality tradeoff.
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE IF NOT EXISTS code_vec USING vec0(
                 chunk_id TEXT PRIMARY KEY,
                 embedding FLOAT[{dim}]
             );"
        ))
        .context("create code_vec table")?;
        Ok(())
    }
}

#[async_trait]
impl CodeVectorStore for SqliteVecCodeStore {
    async fn ensure_collection(&self, _collection: &str, _dim: u64) -> Result<()> {
        // Per-project tables are created lazily (conn_for / first upsert); the
        // dim is inferred from the embeddings, not this hint. Nothing to do.
        Ok(())
    }

    async fn chunk_refs(&self, _collection: &str, project_id: &str) -> Result<Vec<ChunkRef>> {
        let conn = self.conn_to_read(project_id)?;
        let conn = conn.lock();
        let mut stmt = conn.prepare(
            "SELECT chunk_id, content_hash, file_path FROM code_chunk WHERE project_id = ?1",
        )?;
        let rows = stmt
            .query_map(rusqlite::params![project_id], |row| {
                Ok(ChunkRef {
                    chunk_id: row.get(0)?,
                    content_hash: row.get(1)?,
                    file_path: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<ChunkRef>>>()?;
        Ok(rows)
    }

    async fn upsert_chunks(
        &self,
        _collection: &str,
        chunks: &[(CodePayload, EmbedOutput)],
    ) -> Result<()> {
        if chunks.is_empty() {
            return Ok(());
        }
        let project_id = chunks[0].0.project_id.clone();
        let dim = chunks[0].1.dense.len();
        if dim == 0 {
            anyhow::bail!("sqlite-vec upsert: embedding dim is 0 (embedder error sentinel?)");
        }
        let conn = self.conn_for(&project_id)?;
        let mut conn = conn.lock();
        Self::ensure_vec_table(&conn, dim)?;
        let tx = conn.transaction()?;
        for (p, e) in chunks {
            if e.dense.len() != dim {
                anyhow::bail!(
                    "sqlite-vec upsert: ragged batch dims ({} vs {})",
                    e.dense.len(),
                    dim
                );
            }
            // vec0 ignores INSERT OR REPLACE — DELETE then INSERT for idempotency
            // (same contract as the librarian artifact store / BUG-045).
            tx.execute(
                "DELETE FROM code_chunk WHERE chunk_id = ?1",
                rusqlite::params![p.chunk_id],
            )?;
            tx.execute(
                "DELETE FROM code_vec WHERE chunk_id = ?1",
                rusqlite::params![p.chunk_id],
            )?;
            tx.execute(
                "INSERT INTO code_chunk
                   (chunk_id, project_id, file_path, language, start_line, end_line, content, content_hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                rusqlite::params![
                    p.chunk_id,
                    p.project_id,
                    p.file_path,
                    p.language,
                    p.start_line,
                    p.end_line,
                    p.content,
                    p.content_hash,
                ],
            )?;
            tx.execute(
                "INSERT INTO code_vec (chunk_id, embedding) VALUES (?1, ?2)",
                rusqlite::params![p.chunk_id, dense_blob(&e.dense)],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    async fn delete_chunks(
        &self,
        _collection: &str,
        project_id: &str,
        ids: &[String],
    ) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        // Locate the per-project DB by the caller's `project_id`, NOT by parsing
        // the chunk_id prefix: chunk_id is `{project_id}:{rel}:{hash}` and a
        // project_id can itself contain a colon (libraries are `lib:{name}`), so
        // splitting on ':' would open the wrong DB (`lib.db` instead of
        // `lib_<name>.db`) and silently delete nothing.
        let conn = self.conn_for(project_id)?;
        let mut conn = conn.lock();
        let tx = conn.transaction()?;
        for id in ids {
            tx.execute(
                "DELETE FROM code_chunk WHERE chunk_id = ?1",
                rusqlite::params![id],
            )?;
            tx.execute(
                "DELETE FROM code_vec WHERE chunk_id = ?1",
                rusqlite::params![id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    async fn query(
        &self,
        _collection: &str,
        project_id: &str,
        dense: &[f32],
        _sparse: &SparseVector,
        limit: usize,
        _bm25_boost: f32,
        _disable_sparse: bool,
        kind: ChunkKind,
        exclude_paths: &[String],
        path: Option<&str>,
    ) -> Result<Vec<Hit>> {
        let conn = self.conn_to_read(project_id)?;
        let conn = conn.lock();
        // No vec0 table yet → nothing indexed → no hits.
        let has_vec: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='code_vec'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if !has_vec {
            return Ok(Vec::new());
        }
        if let Some(path) = path {
            return query_within_path(&conn, project_id, dense, limit, kind, exclude_paths, path);
        }
        // KNN on the dense leg, then hydrate payload + filter language/path in Rust.
        // `language` and `file_path` live in the JOINed code_chunk, not the vec0
        // table, so neither exclusion can be pushed into the KNN (the server stack
        // pre-filters both inside the search). vec0 returns exactly `k` nearest by
        // distance, so when the post-filter leaves fewer than `limit` rows and vec0
        // returned a full `k`, more rows may exist: raise `k` and ask again.
        if limit == 0 {
            return Ok(Vec::new());
        }
        // Ask for `limit + 1` on the first round when there are no exclusions so a
        // non-tied cut sees a strictly farther boundary row in a single round, while a
        // tie spanning the cut triggers `k` expansion. Exclusions start at 4x headroom.
        let initial_k = if kind == ChunkKind::Any && exclude_paths.is_empty() {
            limit.saturating_add(1)
        } else {
            limit.saturating_mul(4)
        }
        .min(VEC0_K_MAX);
        Ok(knn_query(
            &conn,
            project_id,
            dense,
            limit,
            initial_k,
            kind,
            exclude_paths,
            None,
        )?
        .unwrap_or_default())
    }

    async fn project_index_stats(
        &self,
        _collection: &str,
        project_id: &str,
    ) -> Result<(usize, usize)> {
        let conn = self.conn_to_read(project_id)?;
        let conn = conn.lock();
        let chunks: i64 = conn.query_row(
            "SELECT count(*) FROM code_chunk WHERE project_id = ?1",
            rusqlite::params![project_id],
            |r| r.get(0),
        )?;
        let files: i64 = conn.query_row(
            "SELECT count(DISTINCT file_path) FROM code_chunk WHERE project_id = ?1",
            rusqlite::params![project_id],
            |r| r.get(0),
        )?;
        Ok((chunks as usize, files as usize))
    }

    async fn project_has_chunks(&self, _collection: &str, project_id: &str) -> Result<bool> {
        let conn = self.conn_to_read(project_id)?;
        let conn = conn.lock();
        // EXISTS stops at the first row; count(*) would scan the project's rows to
        // produce a number the caller immediately discards.
        let present: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM code_chunk WHERE project_id = ?1)",
            rusqlite::params![project_id],
            |r| r.get(0),
        )?;
        Ok(present)
    }

    async fn collection_dim(&self, _collection: &str, project_id: &str) -> Result<Option<u64>> {
        use rusqlite::OptionalExtension;
        let conn = self.conn_to_read(project_id)?;
        let conn = conn.lock();
        let present: bool = conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='code_vec'",
                [],
                |_| Ok(true),
            )
            .optional()
            .context("probe code_vec existence")?
            .unwrap_or(false);
        if !present {
            return Ok(None);
        }
        let blob_len: Option<i64> = conn
            .query_row("SELECT length(embedding) FROM code_vec LIMIT 1", [], |r| {
                r.get(0)
            })
            .optional()
            .context("read existing code_vec dim")?;
        Ok(blob_len.map(|n| (n / 4) as u64))
    }

    /// Drop this project's vector table and chunk metadata so the next sync can
    /// recreate `code_vec` at a different dimension.
    ///
    /// Scoping is structural, not query-enforced: `conn_for(project_id)` opens one
    /// `.db` file per project (see its doc comment), so `DROP TABLE code_vec` here
    /// cannot reach a sibling project's vectors — there is no shared table to be
    /// careful about. The `DELETE` still carries its `project_id` predicate because
    /// `code_chunk` has the column and honouring it costs nothing.
    ///
    /// `DROP TABLE` on a `vec0` virtual table takes its shadow tables
    /// (`code_vec_chunks`, `code_vec_rowids`, `code_vec_info`,
    /// `code_vec_vector_chunks00`) with it — sqlite-vec implements `xDestroy`. If
    /// that ever regresses, the symptom is the subsequent `CREATE VIRTUAL TABLE`
    /// colliding with a leftover shadow, which
    /// `reset_then_reindex_migrates_the_vector_table_to_a_new_dimension` catches.
    async fn reset_project_index(&self, _collection: &str, project_id: &str) -> Result<()> {
        let conn = self.conn_for(project_id)?;
        let conn = conn.lock();
        conn.execute_batch("DROP TABLE IF EXISTS code_vec;")
            .context("drop code_vec for dimension migration")?;
        conn.execute(
            "DELETE FROM code_chunk WHERE project_id = ?1",
            rusqlite::params![project_id],
        )
        .context("clear code_chunk for dimension migration")?;
        Ok(())
    }

    /// The backend where this can genuinely be non-zero: `code_chunk` and `code_vec`
    /// are two tables written by two statements inside `upsert_chunks`, so an
    /// interrupted or partially-failed write can leave metadata without a vector.
    ///
    /// Joins on `code_vec.chunk_id`, which is a declared `TEXT PRIMARY KEY` column of
    /// the vec0 table and the same column `query` already joins on — deliberately
    /// NOT on sqlite-vec's `code_vec_rowids` shadow table, which is an
    /// implementation detail that a version bump may rename.
    ///
    /// A hole is invisible from every other surface: the chunk still answers
    /// `chunk_refs`, still counts toward `project_index_stats`, and still makes
    /// `codescout index --status` report `indexed: true` — it simply never matches a
    /// query. Measured on this repo 2026-08-26: 0 of 46 979.
    async fn count_chunks_without_vectors(
        &self,
        _collection: &str,
        project_id: &str,
    ) -> Result<usize> {
        let conn = self.conn_to_read(project_id)?;
        let conn = conn.lock();
        // No `code_vec` yet means nothing has been embedded, so every chunk row
        // (if any) is a hole — but a fresh project has no chunk rows either, so this
        // correctly returns 0 rather than erroring on a missing table.
        let vec_tables: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='code_vec'",
                [],
                |r| r.get(0),
            )
            .context("probe code_vec existence")?;
        if vec_tables == 0 {
            let orphans: i64 = conn
                .query_row(
                    "SELECT count(*) FROM code_chunk WHERE project_id = ?1",
                    rusqlite::params![project_id],
                    |r| r.get(0),
                )
                .context("count chunks with no vec table")?;
            return Ok(orphans as usize);
        }
        let missing: i64 = conn
            .query_row(
                "SELECT count(*) FROM code_chunk c
                   LEFT JOIN code_vec v ON v.chunk_id = c.chunk_id
                  WHERE c.project_id = ?1 AND v.chunk_id IS NULL",
                rusqlite::params![project_id],
                |r| r.get(0),
            )
            .context("count chunks without vectors")?;
        Ok(missing as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(id: &str, project: &str, file: &str, lang: &str, hash: &str) -> CodePayload {
        CodePayload {
            project_id: project.into(),
            file_path: file.into(),
            language: lang.into(),
            start_line: 1,
            end_line: 2,
            ast_header: String::new(),
            content: format!("content of {id}"),
            content_hash: hash.into(),
            last_indexed_commit: String::new(),
            chunk_id: id.into(),
        }
    }

    fn embed(dense: Vec<f32>) -> EmbedOutput {
        EmbedOutput {
            dense,
            sparse: SparseVector {
                indices: vec![],
                values: vec![],
            },
        }
    }

    fn empty_sparse() -> SparseVector {
        SparseVector {
            indices: vec![],
            values: vec![],
        }
    }

    #[tokio::test]
    async fn real_vec0_upsert_query_orders_by_distance() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        store
            .upsert_chunks(
                "code_chunks",
                &[
                    (
                        payload("proj:a.rs:h1", "proj", "a.rs", "rust", "h1"),
                        embed(vec![1.0, 0.0, 0.0]),
                    ),
                    (
                        payload("proj:b.rs:h2", "proj", "b.rs", "rust", "h2"),
                        embed(vec![0.0, 1.0, 0.0]),
                    ),
                ],
            )
            .await
            .unwrap();

        let hits = store
            .query(
                "code_chunks",
                "proj",
                &[0.9, 0.1, 0.0],
                &empty_sparse(),
                10,
                3.0,
                true,
                ChunkKind::Any,
                &[],
                None,
            )
            .await
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].chunk_id, "proj:a.rs:h1",
            "nearest vector ranks first"
        );
        assert_eq!(hits[0].file_path, "a.rs");
    }

    #[tokio::test]
    async fn collection_dim_reports_none_then_the_baked_dim() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        assert_eq!(
            store.collection_dim("code_chunks", "proj").await.unwrap(),
            None,
            "no table yet must be None, not an error"
        );
        let p = payload("c1", "proj", "a.rs", "rust", "h1");
        let e = embed(vec![0.1, 0.2, 0.3]);
        store.upsert_chunks("code_chunks", &[(p, e)]).await.unwrap();
        assert_eq!(
            store.collection_dim("code_chunks", "proj").await.unwrap(),
            Some(3),
            "vec0 bakes the dim at creation — report what it baked"
        );
    }

    /// The migration this bug is about, against a REAL `vec0` table: build at one
    /// dimension, reset, rebuild at another.
    ///
    /// This is the test that answers the residual risk the reconnaissance pass
    /// identified (`bug-fix-session-log:F-64`). `DROP TABLE` on a `vec0` virtual
    /// table must take its shadow tables with it — `code_vec_chunks`,
    /// `code_vec_rowids`, `code_vec_info`, `code_vec_vector_chunks00`, all four
    /// observed in a live index. If any survives, the rebuild's
    /// `CREATE VIRTUAL TABLE` collides with it and this test fails at the second
    /// `upsert_chunks`. That is the whole point: fail here, in a tempdir, rather
    /// than in a production migration that has already dropped the old index.
    ///
    /// A `RecordingStore` double cannot cover this — the question is entirely about
    /// what sqlite-vec's `xDestroy` actually does.
    #[tokio::test]
    async fn reset_then_reindex_migrates_the_vector_table_to_a_new_dimension() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());

        // Build at 3 dimensions.
        store
            .upsert_chunks(
                "code_chunks",
                &[(
                    payload("c1", "proj", "a.rs", "rust", "h1"),
                    embed(vec![0.1, 0.2, 0.3]),
                )],
            )
            .await
            .unwrap();
        assert_eq!(
            store.collection_dim("code_chunks", "proj").await.unwrap(),
            Some(3)
        );

        // The reset `force=true` could not previously perform.
        store
            .reset_project_index("code_chunks", "proj")
            .await
            .unwrap();
        assert_eq!(
            store.collection_dim("code_chunks", "proj").await.unwrap(),
            None,
            "the vector table must be GONE, not merely emptied — its dim is baked at \
             creation, so an emptied table would still refuse the new width"
        );
        assert!(
            store
                .chunk_refs("code_chunks", "proj")
                .await
                .unwrap()
                .is_empty(),
            "chunk metadata must go too, or the rebuild's prune step would delete the \
             very ids it is about to re-create"
        );

        // Rebuild at 5 dimensions — the migration itself.
        store
            .upsert_chunks(
                "code_chunks",
                &[(
                    payload("c2", "proj", "b.rs", "rust", "h2"),
                    embed(vec![0.1, 0.2, 0.3, 0.4, 0.5]),
                )],
            )
            .await
            .unwrap();
        assert_eq!(
            store.collection_dim("code_chunks", "proj").await.unwrap(),
            Some(5),
            "the rebuilt table must carry the NEW width — a surviving vec0 shadow \
             table surfaces right here"
        );

        // And the migrated index is actually searchable at the new width.
        let hits = store
            .query(
                "code_chunks",
                "proj",
                &[0.1, 0.2, 0.3, 0.4, 0.5],
                &empty_sparse(),
                10,
                0.0,
                true,
                ChunkKind::Any,
                &[],
                None,
            )
            .await
            .unwrap();
        assert_eq!(
            hits.len(),
            1,
            "a migrated index that is not queryable is not a migration"
        );
        assert_eq!(hits[0].file_path, "b.rs");
    }

    #[tokio::test]
    async fn real_vec0_refs_stats_delete_and_language_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        store
            .upsert_chunks(
                "c",
                &[
                    (
                        payload("proj:a.rs:h1", "proj", "a.rs", "rust", "h1"),
                        embed(vec![1.0, 0.0]),
                    ),
                    (
                        payload("proj:m.md:h2", "proj", "m.md", "markdown", "h2"),
                        embed(vec![1.0, 0.0]),
                    ),
                ],
            )
            .await
            .unwrap();

        assert_eq!(
            store.project_index_stats("c", "proj").await.unwrap(),
            (2, 2)
        );

        let mut refs = store.chunk_refs("c", "proj").await.unwrap();
        refs.sort_by(|a, b| a.chunk_id.cmp(&b.chunk_id));
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].file_path, "a.rs");
        assert_eq!(refs[1].file_path, "m.md");

        // markdown excluded → only the rust chunk
        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                10,
                3.0,
                true,
                ChunkKind::Code,
                &[],
                None,
            )
            .await
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].file_path, "a.rs");

        store
            .delete_chunks("c", "proj", &["proj:a.rs:h1".to_string()])
            .await
            .unwrap();
        assert_eq!(
            store.project_index_stats("c", "proj").await.unwrap(),
            (1, 1)
        );
    }

    /// Each kind is asked for alone and with a path, so the KNN filter and the SQL of the
    /// scoped point lookup both answer.
    #[tokio::test]
    async fn each_kind_of_chunk_is_found_past_nearer_chunks_of_the_other() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let mut chunks = Vec::new();
        for i in 0..40 {
            let (doc, code) = (format!("in/d{i}.md"), format!("in/c{i}.rs"));
            let near = embed(vec![1.0, 0.001 * i as f32]);
            let far = embed(vec![0.0, 1.0 + i as f32]);
            // Documents are nearer for the first store query, code for the mirrored one.
            chunks.push((payload(&doc, "p", &doc, "markdown", "h"), near));
            chunks.push((payload(&code, "p", &code, "rust", "h"), far));
        }
        store.upsert_chunks("c", &chunks).await.unwrap();
        for path in [None, Some("in")] {
            for (kind, query, want) in [
                (ChunkKind::Code, [1.0, 0.0], ["in/c0.rs", "in/c1.rs"]),
                (
                    ChunkKind::Documents,
                    [0.0, 60.0],
                    ["in/d39.md", "in/d38.md"],
                ),
            ] {
                let hits = store
                    .query(
                        "c",
                        "p",
                        &query,
                        &empty_sparse(),
                        2,
                        3.0,
                        true,
                        kind,
                        &[],
                        path,
                    )
                    .await
                    .unwrap();
                let files: Vec<_> = hits.iter().map(|h| h.file_path.as_str()).collect();
                assert_eq!(files, want, "{kind:?} under {path:?}");
            }
        }
    }

    #[tokio::test]
    async fn real_vec0_path_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        store
            .upsert_chunks(
                "c",
                &[
                    (
                        payload("proj:a.rs:h1", "proj", "a.rs", "rust", "h1"),
                        embed(vec![1.0, 0.0]),
                    ),
                    (
                        payload("proj:b.rs:h2", "proj", "b.rs", "rust", "h2"),
                        embed(vec![1.0, 0.0]),
                    ),
                ],
            )
            .await
            .unwrap();

        // "b.rs" excluded by path → only "a.rs" remains. Both directions matter: a
        // guard asserted only in the negative direction passes whether or not it
        // discriminates.
        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                10,
                3.0,
                true,
                ChunkKind::Any,
                &["b.rs".to_string()],
                None,
            )
            .await
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].file_path, "a.rs");
    }

    /// Pins the `k` loop in `query`: vec0 returns exactly `k` nearest by raw
    /// distance, so if the excluded chunk occupies one of the nearest `limit`
    /// slots, a naive fetch of exactly `limit` candidates would post-filter down
    /// to `limit - 1` even though enough non-excluded chunks exist to fill
    /// `limit`. Refetching with a larger `k` when the post-filter leaves the page short is
    /// what prevents that under-return (sqlite_code_store.rs query, the `k` loop).
    #[tokio::test]
    async fn real_vec0_path_exclusion_does_not_starve_the_post_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());

        // 5 chunks at strictly increasing L2 distance from the query vector
        // [1.0, 0.0]. "near.rs" is the single nearest neighbor.
        store
            .upsert_chunks(
                "c",
                &[
                    (
                        payload("p:near.rs:h0", "proj", "near.rs", "rust", "h0"),
                        embed(vec![1.0, 0.0]),
                    ),
                    (
                        payload("p:b.rs:h1", "proj", "b.rs", "rust", "h1"),
                        embed(vec![0.9, 0.1]),
                    ),
                    (
                        payload("p:c.rs:h2", "proj", "c.rs", "rust", "h2"),
                        embed(vec![0.8, 0.2]),
                    ),
                    (
                        payload("p:d.rs:h3", "proj", "d.rs", "rust", "h3"),
                        embed(vec![0.7, 0.3]),
                    ),
                    (
                        payload("p:e.rs:h4", "proj", "e.rs", "rust", "h4"),
                        embed(vec![0.6, 0.4]),
                    ),
                ],
            )
            .await
            .unwrap();

        // Excluding the nearest neighbor must not shrink the result below what's
        // actually available: 5 chunks total, 1 excluded, request 4 → 4 back.
        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                4,
                3.0,
                true,
                ChunkKind::Any,
                &["near.rs".to_string()],
                None,
            )
            .await
            .unwrap();

        assert!(
            hits.iter().all(|h| h.file_path != "near.rs"),
            "excluded path must not appear in results"
        );
        assert_eq!(
            hits.len(),
            4,
            "4 non-excluded chunks exist and `limit` is 4 — a naive top-`limit` \
         fetch (no k widening) would return only 3 because the excluded \
         chunk occupies the nearest slot"
        );
    }

    /// An exclusion list that covers the whole nearest neighbourhood must still
    /// leave a full page: the 8 nearest chunks are all excluded, `limit` is 2, and
    /// the old fixed `k = limit * 4` fetched only those 8.
    #[tokio::test]
    async fn exclusions_that_dominate_the_neighbourhood_still_fill_the_page() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());

        // 20 chunks at strictly increasing L2 distance from the query [1.0, 0.0].
        let chunks: Vec<_> = (0..20)
            .map(|i| {
                let off = 0.02 * i as f32;
                (
                    payload(
                        &format!("p:f{i}.rs:h{i}"),
                        "proj",
                        &format!("f{i}.rs"),
                        "rust",
                        &format!("h{i}"),
                    ),
                    embed(vec![1.0 - off, off]),
                )
            })
            .collect();
        store.upsert_chunks("c", &chunks).await.unwrap();

        let excluded: Vec<String> = (0..8).map(|i| format!("f{i}.rs")).collect();
        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                2,
                3.0,
                true,
                ChunkKind::Any,
                &excluded,
                None,
            )
            .await
            .unwrap();

        assert_eq!(hits.len(), 2, "12 non-excluded chunks exist: {hits:?}");
        assert!(hits.iter().all(|h| !excluded.contains(&h.file_path)));
        assert_eq!(hits[0].file_path, "f8.rs", "nearest live chunk first");
    }

    #[tokio::test]
    async fn an_index_that_cannot_be_read_is_an_error_not_an_empty_one() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("file");
        std::fs::write(&file, "").unwrap();
        let store = SqliteVecCodeStore::at(file.join("embeddings"));
        assert!(store.project_has_chunks("c", "proj").await.is_err());
    }

    #[tokio::test]
    async fn an_index_whose_file_was_deleted_reads_as_empty_and_can_be_built_again() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let chunk = || {
            (
                payload("c1", "proj", "a.rs", "rust", "h1"),
                embed(vec![0.1, 0.2]),
            )
        };
        store.upsert_chunks("c", &[chunk()]).await.unwrap();
        assert!(store.project_has_chunks("c", "proj").await.unwrap());

        for entry in std::fs::read_dir(tmp.path()).unwrap() {
            std::fs::remove_file(entry.unwrap().path()).unwrap();
        }
        assert!(!store.project_has_chunks("c", "proj").await.unwrap());

        store.upsert_chunks("c", &[chunk()]).await.unwrap();
        assert!(store.project_has_chunks("c", "proj").await.unwrap());
        assert!(tmp.path().join("proj.db").exists());
    }

    #[tokio::test]
    async fn reading_a_project_without_an_index_creates_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("embeddings");
        let store = SqliteVecCodeStore::at(dir.clone());
        let sparse = SparseVector {
            indices: vec![],
            values: vec![],
        };
        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &sparse,
                5,
                1.0,
                true,
                ChunkKind::Any,
                &[],
                None,
            )
            .await
            .unwrap();
        assert!(hits.is_empty());
        assert!(!store.project_has_chunks("c", "proj").await.unwrap());
        assert!(store.chunk_refs("c", "proj").await.unwrap().is_empty());
        assert_eq!(
            store.project_index_stats("c", "proj").await.unwrap(),
            (0, 0)
        );
        assert_eq!(store.collection_dim("c", "proj").await.unwrap(), None);
        assert_eq!(
            store
                .count_chunks_without_vectors("c", "proj")
                .await
                .unwrap(),
            0
        );
        assert!(!dir.exists(), "a read must not write into the project");
    }

    /// sqlite-vec refuses any `k` above 4096 ("k value in knn query too large").
    /// With every chunk excluded and more than 4096 stored, the growing loop must
    /// stop at the ceiling and return what it has, not error.
    #[tokio::test]
    async fn the_k_loop_stops_at_the_vec0_ceiling_instead_of_erroring() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let chunks: Vec<_> = (0..4100)
            .map(|i| {
                let off = 0.0001 * i as f32;
                (
                    payload(
                        &format!("p:f{i}.rs:h{i}"),
                        "proj",
                        &format!("f{i}.rs"),
                        "rust",
                        &format!("h{i}"),
                    ),
                    embed(vec![1.0 - off, off]),
                )
            })
            .collect();
        store.upsert_chunks("c", &chunks).await.unwrap();
        let excluded: Vec<String> = (0..4100).map(|i| format!("f{i}.rs")).collect();
        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                2,
                3.0,
                true,
                ChunkKind::Any,
                &excluded,
                None,
            )
            .await
            .expect("a k above the vec0 ceiling must never reach sqlite-vec");
        assert!(hits.is_empty(), "every chunk is excluded: {hits:?}");
    }

    #[tokio::test]
    async fn scoped_search_reaches_a_chunk_past_the_global_vec0_ceiling() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let mut chunks: Vec<_> = (0..=VEC0_K_MAX)
            .map(|i| {
                let file = format!("buddy-old/{i}.rs");
                (
                    payload(&file, "proj", &file, "rust", "h"),
                    embed(vec![1.0, 0.0]),
                )
            })
            .collect();
        chunks.push((
            payload("inside", "proj", "buddy/inside.rs", "rust", "h"),
            embed(vec![0.0, 1.0]),
        ));
        store.upsert_chunks("c", &chunks).await.unwrap();

        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                1,
                3.0,
                true,
                ChunkKind::Any,
                &[],
                Some("buddy"),
            )
            .await
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].file_path, "buddy/inside.rs");
    }

    /// When a scope has more than `SMALL_SCOPE_POINT_LOOKUP_MAX` rows and all of them
    /// sit past `VEC0_K_MAX` in the global KNN, `query_within_path` falls back to a single
    /// sequential scan of `code_vec` (instead of N point lookups) and still returns the
    /// exact nearest chunk inside the scope.
    #[tokio::test]
    async fn large_scope_past_vec0_ceiling_falls_back_to_sequential_scan() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let mut chunks: Vec<_> = (0..=VEC0_K_MAX)
            .map(|i| {
                let file = format!("other/{i}.rs");
                (
                    payload(&file, "proj", &file, "rust", "h"),
                    embed(vec![1.0, 0.0]),
                )
            })
            .collect();
        // More than SMALL_SCOPE_POINT_LOOKUP_MAX rows inside "target/", all farther
        // than "other/" from [1.0, 0.0]. Index 0 is closest within "target/".
        let scoped_n = SMALL_SCOPE_POINT_LOOKUP_MAX + 20;
        for i in 0..scoped_n {
            let file = format!("target/{i}.rs");
            let x = 0.5 - (i as f32) * 0.001;
            let y = 1.0 + (i as f32) * 0.001;
            chunks.push((
                payload(&file, "proj", &file, "rust", "h"),
                embed(vec![x, y]),
            ));
        }
        store.upsert_chunks("c", &chunks).await.unwrap();

        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                2,
                3.0,
                true,
                ChunkKind::Any,
                &["target/0.rs".to_string()],
                Some("target"),
            )
            .await
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].file_path, "target/1.rs");
        assert_eq!(hits[1].file_path, "target/2.rs");
    }

    /// All three exact strategies (point lookup, KNN, sequential scan) must agree on
    /// ranking and scores on the same dataset.
    #[tokio::test]
    async fn scoped_strategies_agree_on_ranking_and_scores() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let mut chunks = Vec::new();
        for i in 0..(SMALL_SCOPE_POINT_LOOKUP_MAX + 10) {
            let file = format!("src/{i}.rs");
            let off = 0.002 * i as f32;
            chunks.push((
                payload(&file, "proj", &file, "rust", "h"),
                embed(vec![1.0 - off, off, 0.25]),
            ));
        }
        // Sibling prefix must never match `src`.
        chunks.push((
            payload("src-other/0.rs", "proj", "src-other/0.rs", "rust", "h"),
            embed(vec![1.0, 0.0, 0.25]),
        ));
        store.upsert_chunks("c", &chunks).await.unwrap();

        let query_vec = [1.0_f32, 0.0, 0.25];
        let conn = store.conn_for("proj").unwrap();
        let conn = conn.lock();
        let pt = query_within_path_point_lookup(
            &conn,
            "proj",
            &query_vec,
            5,
            ChunkKind::Any,
            &[],
            "src",
            "src/",
            "src0",
        )
        .unwrap();
        let seq = query_within_path_sequential_scan(
            &conn,
            "proj",
            &query_vec,
            5,
            ChunkKind::Any,
            &[],
            "src",
            "src/",
            "src0",
        )
        .unwrap();
        let knn = knn_query(
            &conn,
            "proj",
            &query_vec,
            5,
            20,
            ChunkKind::Any,
            &[],
            Some("src"),
        )
        .unwrap()
        .expect("KNN should satisfy limit=5 on src/");

        assert_eq!(pt.len(), 5);
        for (a, b) in pt.iter().zip(seq.iter()) {
            assert_eq!(a.chunk_id, b.chunk_id);
            assert!(
                (a.score - b.score).abs() < 1e-5,
                "point={} seq={}",
                a.score,
                b.score
            );
        }
        for (a, b) in pt.iter().zip(knn.iter()) {
            assert_eq!(a.chunk_id, b.chunk_id);
            assert!(
                (a.score - b.score).abs() < 1e-5,
                "point={} knn={}",
                a.score,
                b.score
            );
        }
        assert!(knn.iter().all(|h| h.file_path.starts_with("src/")));
    }

    #[tokio::test]
    async fn delete_resolves_db_by_project_id_not_chunk_prefix() {
        // Regression: libraries use a colon-bearing project_id (`lib:foo`) and
        // chunk_id is `{project_id}:{rel}:{hash}`. delete_chunks must open the DB
        // for the FULL project_id (`lib_foo.db`), not the chunk_id's first
        // colon-delimited segment (`lib.db`), or it silently deletes nothing.
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let p = payload("lib:foo:a.rs:h1", "lib:foo", "a.rs", "rust", "h1");
        store
            .upsert_chunks("c", &[(p, embed(vec![1.0, 0.0]))])
            .await
            .unwrap();
        assert_eq!(
            store.project_index_stats("c", "lib:foo").await.unwrap(),
            (1, 1)
        );
        store
            .delete_chunks("c", "lib:foo", &["lib:foo:a.rs:h1".to_string()])
            .await
            .unwrap();
        assert_eq!(
            store.project_index_stats("c", "lib:foo").await.unwrap(),
            (0, 0)
        );
    }

    #[tokio::test]
    async fn real_vec0_reupsert_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let p = payload("proj:a.rs:h1", "proj", "a.rs", "rust", "h1");
        store
            .upsert_chunks("c", &[(p.clone(), embed(vec![1.0, 0.0]))])
            .await
            .unwrap();
        store
            .upsert_chunks("c", &[(p, embed(vec![0.0, 1.0]))])
            .await
            .unwrap();
        // Re-upsert replaces, does not duplicate.
        assert_eq!(
            store.project_index_stats("c", "proj").await.unwrap(),
            (1, 1)
        );
    }

    #[tokio::test]
    async fn query_before_index_returns_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
        let hits = store
            .query(
                "c",
                "proj",
                &[1.0, 0.0],
                &empty_sparse(),
                10,
                3.0,
                true,
                ChunkKind::Any,
                &[],
                None,
            )
            .await
            .unwrap();
        assert!(hits.is_empty());
    }

    /// Tied-distance chunks must emerge in identical `(file_path, start_line, end_line,
    /// chunk_id)` order across all three sqlite-vec strategies regardless of insertion order.
    #[tokio::test]
    async fn tied_distances_break_deterministically_across_all_strategies() {
        let make = |id: &str, file: &str, start: i64, end: i64| CodePayload {
            project_id: "proj".into(),
            file_path: file.into(),
            language: "rust".into(),
            start_line: start,
            end_line: end,
            ast_header: String::new(),
            content: format!("content of {id}"),
            content_hash: id.into(),
            last_indexed_commit: String::new(),
            chunk_id: id.into(),
        };

        // Deliberately unsorted by both file_path and chunk_id, all sharing the exact
        // same vector so every L2 distance is 0.0.
        let tied = vec![
            (make("id-z", "src/b.rs", 20, 30), embed(vec![1.0, 0.0, 0.0])),
            (make("id-a", "src/a.rs", 20, 25), embed(vec![1.0, 0.0, 0.0])),
            (make("id-m", "src/a.rs", 10, 20), embed(vec![1.0, 0.0, 0.0])),
            (make("id-b", "src/a.rs", 10, 15), embed(vec![1.0, 0.0, 0.0])),
            (make("id-c", "src/a.rs", 10, 15), embed(vec![1.0, 0.0, 0.0])),
        ];
        let expected = vec!["id-b", "id-c", "id-m", "id-a", "id-z"];

        for reversed in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
            let mut batch = tied.clone();
            if reversed {
                batch.reverse();
            }
            store.upsert_chunks("c", &batch).await.unwrap();

            let query_vec = [1.0_f32, 0.0, 0.0];
            let conn = store.conn_for("proj").unwrap();
            let conn = conn.lock();
            let pt = query_within_path_point_lookup(
                &conn,
                "proj",
                &query_vec,
                10,
                ChunkKind::Any,
                &[],
                "src",
                "src/",
                "src0",
            )
            .unwrap();
            let seq = query_within_path_sequential_scan(
                &conn,
                "proj",
                &query_vec,
                10,
                ChunkKind::Any,
                &[],
                "src",
                "src/",
                "src0",
            )
            .unwrap();
            let knn = knn_query(&conn, "proj", &query_vec, 10, 10, ChunkKind::Any, &[], None)
                .unwrap()
                .unwrap();

            fn ids(hits: &[Hit]) -> Vec<&str> {
                hits.iter().map(|h| h.chunk_id.as_str()).collect()
            }
            assert_eq!(ids(&pt), expected, "point_lookup reversed={reversed}");
            assert_eq!(ids(&seq), expected, "sequential_scan reversed={reversed}");
            assert_eq!(ids(&knn), expected, "knn_query reversed={reversed}");
        }
    }

    /// When more equal-distance rows exist than initial `k`, `knn_query` must widen
    /// `k` past the tie boundary so both insertion orders and multi-page pagination
    /// (`offset=0` vs `offset=limit`) yield identical, duplicate-free, skip-free pages.
    #[tokio::test]
    async fn knn_query_expands_k_past_ties_at_the_cut_for_stable_pagination() {
        let make = |i: usize, vec: Vec<f32>| {
            let file = format!("src/f{i:02}.rs");
            (
                CodePayload {
                    project_id: "proj".into(),
                    file_path: file.clone(),
                    language: "rust".into(),
                    start_line: 1,
                    end_line: 5,
                    ast_header: String::new(),
                    content: format!("fn f{i:02}() {{}}"),
                    content_hash: format!("h{i:02}"),
                    last_indexed_commit: String::new(),
                    chunk_id: format!("id-{i:02}"),
                },
                embed(vec),
            )
        };

        // 15 chunks all at exact distance 0.0 from [1.0, 0.0, 0.0], plus 5 farther
        // chunks at [0.0, 1.0, 0.0]. With limit=4 (initial_k=5), the tie group
        // spans far past initial_k.
        let mut base: Vec<_> = (0..15).map(|i| make(i, vec![1.0, 0.0, 0.0])).collect();
        base.extend((15..20).map(|i| make(i, vec![0.0, 1.0, 0.0])));

        let expected_page1: Vec<String> = (0..4).map(|i| format!("src/f{i:02}.rs")).collect();
        let expected_page2: Vec<String> = (4..8).map(|i| format!("src/f{i:02}.rs")).collect();

        for reversed in [false, true] {
            let tmp = tempfile::tempdir().unwrap();
            let store = SqliteVecCodeStore::at(tmp.path().to_path_buf());
            let mut batch = base.clone();
            if reversed {
                batch.reverse();
            }
            store.upsert_chunks("c", &batch).await.unwrap();

            // Page 1: limit = 4 (offset 0)
            let p1 = store
                .query(
                    "c",
                    "proj",
                    &[1.0, 0.0, 0.0],
                    &empty_sparse(),
                    4,
                    1.0,
                    true,
                    ChunkKind::Any,
                    &[],
                    None,
                )
                .await
                .unwrap();
            let p1_files: Vec<String> = p1.into_iter().map(|h| h.file_path).collect();
            assert_eq!(p1_files, expected_page1, "page 1 reversed={reversed}");

            // Page 2: limit + offset = 8, then skip offset=4
            let p2_all = store
                .query(
                    "c",
                    "proj",
                    &[1.0, 0.0, 0.0],
                    &empty_sparse(),
                    8,
                    1.0,
                    true,
                    ChunkKind::Any,
                    &[],
                    None,
                )
                .await
                .unwrap();
            let p2_files: Vec<String> = p2_all.into_iter().skip(4).map(|h| h.file_path).collect();
            assert_eq!(p2_files, expected_page2, "page 2 reversed={reversed}");

            // Zero overlap between page 1 and page 2.
            for f in &p1_files {
                assert!(
                    !p2_files.contains(f),
                    "duplicate {f} across pages (reversed={reversed})"
                );
            }
        }
    }
}
