//! Read legacy sqlite-vec memories and upsert them into Qdrant.
//!
//! ## Migration semantics
//!
//! - **Re-embed, don't copy.** Legacy embeddings used whatever local model was
//!   active at write time (typically fastembed bge-small, 384 dim). The new
//!   Qdrant `memories` collection is dimensioned to the HTTP embedder's output
//!   (e.g. CodeRankEmbed-Q4, 768 dim). Copying the legacy vector would either
//!   fail the dim check or produce semantically meaningless search results.
//! - **Idempotent.** Point ids in Qdrant are UUIDv5(project_id, bucket, title).
//!   Running migration twice overwrites the same point rather than duplicating.
//! - **Best-effort anchors.** `memory_anchors` rows are read by
//!   `(memory_type, memory_key) == (bucket, title)`. Missing or malformed
//!   anchor rows are skipped, never fatal.
//! - **Best-effort per memory.** A single memory's embed/upsert failure logs
//!   and increments `skipped`, but does not abort the run.
//!
//! ## On-disk layout
//!
//! The legacy database lives at `.codescout/embeddings/project.db` relative
//! to the project root (see `embed::index::project_db_path`). The CLI default
//! resolves this path; callers can override with `--db-path`.

use anyhow::{Context, Result};
use async_trait::async_trait;
use rusqlite::Connection;
use std::path::Path;

use crate::memory::semantic_store::SemanticMemoryStore;
use crate::retrieval::memory_payload::{MemoryAnchor, SemanticMemory};

/// Minimal embedder contract for migration. Production code wraps the
/// project's `EmbedderHttp` via [`HttpMigrationEmbedder`]; tests can supply
/// a fake without spinning up the retrieval stack.
#[async_trait]
pub trait MigrationEmbedder: Send + Sync {
    async fn embed(&self, text: &str) -> Result<Vec<f32>>;
}

/// Production embedder backed by the project's `EmbedderHttp`. Returns the
/// dense vector only — sparse is not stored on memory points.
///
/// Carries `budget_chars` so an oversized document is segmented and mean-pooled rather
/// than rejected. Without it this type embedded raw, which meant `migrate-memories` — the
/// command whose job is repairing what the unsegmented path lost — could not repair the
/// largest memory in the corpus. Measured 2026-08-26: `eval-design` (31 596 B) failed with
/// llama.cpp's `input is too large to process. increase the physical batch size` while
/// every smaller memory succeeded.
/// `docs/issues/archive/2026-08-26-migration-embedder-lacks-the-segmentation-the-tool-path-has.md`
pub struct HttpMigrationEmbedder {
    inner: std::sync::Arc<dyn crate::retrieval::embedder::CodeEmbedder>,
    budget_chars: usize,
}

impl HttpMigrationEmbedder {
    /// `budget_chars` should come from `chunk_size_for_model(&model_spec)` for the model
    /// this embedder is configured with — the same source the tool-layer write path uses,
    /// so a migration and a live write segment identically. A caller with no model spec to
    /// hand can pass `usize::MAX` to opt out, which restores the raw pre-`26feb1aa`
    /// behaviour and its failure mode.
    pub fn new(
        inner: std::sync::Arc<dyn crate::retrieval::embedder::CodeEmbedder>,
        budget_chars: usize,
    ) -> Self {
        Self {
            inner,
            budget_chars,
        }
    }
}

#[async_trait]
impl MigrationEmbedder for HttpMigrationEmbedder {
    async fn embed(&self, text: &str) -> Result<Vec<f32>> {
        // Routed through `embed_document_pooled`, which segments and mean-pools above the
        // budget. It calls `DenseEmbedder::embed_document` — the DOCUMENT side, same
        // reason the raw call used `embed_document_one` and not `embed_one`: a migration
        // re-embeds *stored* content, and the query seam applies an asymmetric model's
        // query prefix, re-creating the very defect a re-embed exists to repair.
        // docs/issues/archive/2026-08-11-memory-documents-stored-query-prefixed.md
        //
        // `CodeDenseAdapter` is the sanctioned bridge: `CodeEmbedder` deliberately does
        // NOT have `DenseEmbedder` as a supertrait, because that trait's `embed` collides
        // by name with `EmbedderHttp`'s inherent `embed` and inherent resolution would
        // silently win (src/retrieval/embedder.rs:37-39).
        let adapter = crate::retrieval::embedder::CodeDenseAdapter(self.inner.clone());
        crate::embed::document::embed_document_pooled(&adapter, text, self.budget_chars).await
    }
}

/// Summary of a migration run, returned to the CLI for reporting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MigrationReport {
    /// Memory rows discovered in the source database.
    pub read: usize,
    /// Memories successfully upserted into Qdrant.
    pub upserted: usize,
    /// Memories that failed to embed or upsert. Logged at warn level.
    pub skipped: usize,
    /// Anchor rows attached to upserted memories.
    pub anchors_attached: usize,
    /// Of `upserted`: the topics whose text was taken from their file, because the store held
    /// another one.
    pub refreshed: Vec<String>,
    /// Of `upserted`: the facts copied from the name that this project shared with another one
    /// ([`copy_facts_from_before_the_split`]), as `<bucket>/<title>`.
    pub copied: Vec<String>,
    /// The preferences from before the split, which are not copied: a person adds the right ones.
    pub preferences_not_copied: Vec<String>,
    /// True if `dry_run` was requested — no writes were performed.
    pub dry_run: bool,
}

/// Run a memory migration end-to-end.
///
/// - `db_path` points at the legacy database. If it does not exist the
///   function returns an empty report (no error) — re-running on a system that
///   has already been migrated and cleaned up is a no-op.
/// - `project_id` is the namespace stored in the new Qdrant points
///   (typically the active project's `config.project.name`).
/// - `dry_run` reads + counts but skips embedding and upsert. Use to preview.
pub async fn migrate_memories(
    db_path: &Path,
    store: &dyn SemanticMemoryStore,
    embedder: &dyn MigrationEmbedder,
    project_id: &str,
    dry_run: bool,
) -> Result<MigrationReport> {
    let mut report = MigrationReport {
        dry_run,
        ..Default::default()
    };

    if !db_path.exists() {
        tracing::info!(
            "migrate-memories: no legacy database at {} — nothing to migrate",
            db_path.display()
        );
        return Ok(report);
    }

    let conn = Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| format!("open legacy db at {}", db_path.display()))?;

    let rows = read_legacy_memories(&conn).context("read legacy memories table")?;
    report.read = rows.len();

    for row in rows {
        let anchors = read_legacy_anchors(&conn, &row.bucket, &row.title).unwrap_or_else(|e| {
            tracing::warn!(
                "migrate-memories: anchor read failed for {}/{}: {e} (continuing without anchors)",
                row.bucket,
                row.title
            );
            Vec::new()
        });
        report.anchors_attached += anchors.len();

        if dry_run {
            report.upserted += 1;
            continue;
        }

        let dense = match embedder.embed(&row.content).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(
                    "migrate-memories: embed failed for {}/{}: {e}",
                    row.bucket,
                    row.title
                );
                report.skipped += 1;
                continue;
            }
        };

        let mem = SemanticMemory {
            project_id: project_id.to_string(),
            bucket: row.bucket.clone(),
            title: row.title.clone(),
            content: row.content,
            anchors,
            created_at: row.created_at,
            updated_at: row.updated_at,
        };

        if let Err(e) = store.upsert(&mem, &dense).await {
            tracing::warn!(
                "migrate-memories: upsert failed for {}/{}: {e}",
                row.bucket,
                row.title
            );
            report.skipped += 1;
            continue;
        }
        report.upserted += 1;
    }

    Ok(report)
}

/// Re-embed every memory already in the store, in place, from the content the
/// store itself holds.
///
/// This is the repair half of
/// `docs/issues/archive/2026-08-11-memory-documents-stored-query-prefixed.md`. Fixing
/// the write path only fixes *future* writes; vectors already stored under the
/// old convention stay where they are, and once queries move to the corrected
/// convention those rows are stranded — a real mismatch where before there was
/// a harmless symmetric shift. This re-derives vectors after an embedding
/// convention or model change only when the store accepts the resulting width.
/// SQLite dimension changes require `rebuild-memory-vectors`, which replaces
/// the fixed-width vector table after a verified backup; ordinary upsert refuses them.
///
/// Distinct from [`migrate_memories`], which reads a legacy sqlite db and writes
/// somewhere else. This reads and writes the same store.
///
/// **Safety properties**, each covered by a test below:
/// - **Logical metadata retained.** The `SemanticMemory` is passed back
///   unchanged, except a topic whose file in `disk` holds another text
///   ([`crate::memory::TopicFiles::differing_text`]): it takes that text and a new `updated_at`,
///   and keeps its anchors. Ordinary upsert derives the UUIDv5 from project/bucket/title.
///   It may serialize raw JSON again and regenerate a stored literal ID. Use
///   `rebuild-memory-vectors` for exact SQLite row/JSON/ID preservation.
/// - **Failure is non-destructive.** An embed or upsert error skips that row and
///   leaves its existing point intact, so a broken embedder cannot degrade the
///   corpus; it just does nothing. Counted in `skipped`.
/// - **Idempotent.** Re-running is a no-op beyond rewriting identical vectors.
///
/// A *partial* run does leave a mixed corpus (some rows re-embedded, some not) —
/// unavoidable without transactional writes across the store. The report
/// distinguishes the two, and re-running is safe.
///
/// Report fields in this mode: `read` = memories found, `upserted` = re-embedded
/// and written, `skipped` = embed-or-upsert failures. `anchors_attached` counts
/// anchors **carried through unchanged** — nothing is newly derived here, unlike
/// in [`migrate_memories`].
pub async fn reembed_memories_in_place(
    disk: &crate::memory::TopicFiles,
    store: &dyn SemanticMemoryStore,
    embedder: &dyn MigrationEmbedder,
    project_id: &str,
    dry_run: bool,
) -> Result<MigrationReport> {
    let mut report = MigrationReport {
        dry_run,
        ..Default::default()
    };

    let hits = store
        .list(
            project_id,
            crate::memory::semantic_store::MemoryFilter::default(),
        )
        .await
        .with_context(|| format!("list memories for project {project_id}"))?;
    report.read = hits.len();

    for hit in hits {
        let mut memory = hit.memory;
        report.anchors_attached += memory.anchors.len();
        let new_text = match disk.differing_text(&memory) {
            Ok(text) => text,
            Err(e) => {
                tracing::warn!("reembed-memories: {e:#} (existing row left in place)");
                report.skipped += 1;
                continue;
            }
        };
        let refreshed = new_text.is_some().then(|| memory.title.clone());

        if dry_run {
            report.upserted += 1;
            report.refreshed.extend(refreshed);
            continue;
        }

        if let Some(text) = new_text {
            memory.content = text;
            memory.updated_at = chrono::Utc::now().to_rfc3339();
        }

        let dense = match embedder.embed(&memory.content).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!(
                    "reembed-memories: embed failed for {}/{}: {e} (existing row left in place)",
                    memory.bucket,
                    memory.title
                );
                report.skipped += 1;
                continue;
            }
        };

        // Same point id, anchors and `created_at`. The text changes only when its file differs.
        if let Err(e) = store.upsert(&memory, &dense).await {
            tracing::warn!(
                "reembed-memories: upsert failed for {}/{}: {e} (existing row left in place)",
                memory.bucket,
                memory.title
            );
            report.skipped += 1;
            continue;
        }
        report.upserted += 1;
        report.refreshed.extend(refreshed);
    }

    Ok(report)
}

/// What `migrate-memories --in-place` does for the project at `root`: refresh and re-embed the rows
/// of the store ([`reembed_memories_in_place`]), then add the topics that have no row
/// ([`embed_missing_memories`]), which the first pass cannot see because it lists the store, and
/// the facts from before a split ([`copy_facts_from_before_the_split`]).
/// docs/issues/archive/2026-08-26-dense-embedder-slot-context-drops-large-embeds.md
pub async fn refresh_memories_in_place(
    root: &Path,
    store: &dyn SemanticMemoryStore,
    embedder: &dyn MigrationEmbedder,
    keys: &crate::memory::checkout::CheckoutKeys,
    dry_run: bool,
) -> Result<MigrationReport> {
    if !dry_run {
        keys.claim()?;
    }
    let project_id = &keys.own;
    let disk = crate::agent::project_topic_files(root).await;
    let mut r = reembed_memories_in_place(&disk, store, embedder, project_id, dry_run).await?;
    let missing = embed_missing_memories(&disk, store, embedder, project_id, dry_run).await?;
    let copied = copy_facts_from_before_the_split(keys, store, embedder, dry_run).await?;
    tracing::info!(
        "migrate-memories --in-place: {} re-derived ({} with the text of their file), {} newly embedded from disk, {} copied from before the split",
        r.upserted,
        r.refreshed.len(),
        missing.upserted,
        copied.upserted
    );
    for part in [missing, copied] {
        r.read += part.read;
        r.upserted += part.upserted;
        r.skipped += part.skipped;
        r.anchors_attached += part.anchors_attached;
        r.copied.extend(part.copied);
        r.preferences_not_copied.extend(part.preferences_not_copied);
    }
    Ok(r)
}

/// Copy the remembered facts that a checkout filed under a name before another project owned it.
///
/// Two projects of one name had one set of points, and a fact does not say which of them wrote it.
/// So the project that got a new key copies every fact that is older than the split, and the owner
/// of the name keeps its own: neither loses one, and no point is deleted. A topic is not copied,
/// because its file is the truth ([`embed_missing_memories`]). A preference is only reported: it
/// enters the system prompt, and it can be the other project's.
///
/// Runs once, so a fact that is forgotten later does not come back. A failed row leaves it open for
/// the next run. A linked worktree copies nothing: a remembered fact belongs to the main checkout.
async fn copy_facts_from_before_the_split(
    keys: &crate::memory::checkout::CheckoutKeys,
    store: &dyn SemanticMemoryStore,
    embedder: &dyn MigrationEmbedder,
    dry_run: bool,
) -> Result<MigrationReport> {
    use crate::memory::semantic_store::MemoryFilter;
    let mut report = MigrationReport {
        dry_run,
        ..Default::default()
    };
    if keys.main.is_some() {
        return Ok(report);
    }
    let shared = keys
        .uncopied_facts(store)
        .await
        .with_context(|| format!("list memories for project {}", keys.name))?;
    let own: std::collections::HashSet<(String, String)> = store
        .list(&keys.own, MemoryFilter::default())
        .await
        .with_context(|| format!("list memories for project {}", keys.own))?
        .into_iter()
        .map(|h| (h.memory.bucket, h.memory.title))
        .collect();
    for mut memory in shared {
        let slot = (memory.bucket.clone(), memory.title.clone());
        if own.contains(&slot) {
            continue;
        }
        if memory.bucket == "preferences" {
            report.preferences_not_copied.push(memory.title);
            continue;
        }
        report.read += 1;
        if !dry_run {
            memory.project_id = keys.own.clone();
            let stored = match embedder.embed(&memory.content).await {
                Ok(dense) => store.upsert(&memory, &dense).await,
                Err(e) => Err(e),
            };
            if let Err(e) = stored {
                tracing::warn!("copy-facts: {}/{} not copied: {e}", slot.0, slot.1);
                report.skipped += 1;
                continue;
            }
        }
        report.upserted += 1;
        report.anchors_attached += memory.anchors.len();
        report.copied.push(format!("{}/{}", slot.0, slot.1));
    }
    if !dry_run && report.skipped == 0 {
        keys.set_copied();
    }
    Ok(report)
}

/// Embed the markdown memories that have **no point in the store at all**.
///
/// The complement of [`reembed_memories_in_place`], and the two are not
/// interchangeable. That one enumerates via `store.list()`, so it re-derives vectors for
/// memories that already have points and **cannot see** one whose point was never
/// written. This one enumerates from disk, which is the only side that sees them.
///
/// Why the gap exists: `cross_embed_memory` is best-effort and non-fatal
/// (`src/tools/memory/mod.rs:871-877`) — a failed embed logs a warning, the markdown write
/// proceeds, and no point is created. Measured on this repo 2026-08-26: 23 memories on
/// disk, 17 in the store, 8 undiscoverable via `recall`, `eval-design` at 31 KB among
/// them.
///
/// **Why this is a command and not an instruction.** `codescout index --verify` first told
/// callers to re-run `memory(action="write")` with each memory's current content. That is
/// fine for a human with the file open and wrong for an agent: it routes the bytes through
/// the caller's context, making the caller a lossy channel with no checksum until after
/// the write has already overwritten the file — and at 31 KB it is not possible at all,
/// since a result that large comes back as a buffer handle that cannot be re-emitted as an
/// argument. Reading from disk server-side removes the channel.
///
/// Deliberately reuses [`crate::memory::TOPIC_BUCKET`] and lets `store.upsert` derive the
/// point id (UUIDv5 over `project_id`/`bucket`/`title`) rather than computing one here. A
/// divergent bucket or title would write a DUPLICATE point instead of the intended one, so
/// the constant is the mitigation for the one hazard this function has.
///
/// Report fields: `read` = memories on disk with no point, `upserted` = newly embedded,
/// `skipped` = embed-or-upsert failures (existing state untouched — a broken embedder does
/// nothing rather than degrading the corpus). `anchors_attached` is always 0: anchors are
/// seeded by the tool-layer write path, and inventing them here would diverge from it.
pub async fn embed_missing_memories(
    disk: &crate::memory::TopicFiles,
    store: &dyn SemanticMemoryStore,
    embedder: &dyn MigrationEmbedder,
    project_id: &str,
    dry_run: bool,
) -> Result<MigrationReport> {
    use std::collections::BTreeSet;

    let mut report = MigrationReport {
        dry_run,
        ..Default::default()
    };

    let topics = disk.topics().context("list memories on disk")?;
    let stored: BTreeSet<String> = store
        .list(
            project_id,
            crate::memory::semantic_store::MemoryFilter {
                bucket: Some(crate::memory::TOPIC_BUCKET.to_string()),
                ..Default::default()
            },
        )
        .await
        .with_context(|| format!("list stored memories for {project_id}"))?
        .into_iter()
        .map(|h| h.memory.title)
        .collect();

    for topic in topics {
        if stored.contains(&topic) {
            continue;
        }
        // A topic the walk found but whose file cannot be read is a real anomaly, not a
        // missing memory — skip it loudly rather than embedding an empty body over it.
        let content = match disk.text(&topic) {
            Ok(Some(c)) => c,
            Ok(None) | Err(_) => {
                tracing::warn!("embed-missing: {topic} listed but empty or unreadable — skipped");
                report.skipped += 1;
                continue;
            }
        };
        report.read += 1;

        if dry_run {
            report.upserted += 1;
            continue;
        }

        let dense = match embedder.embed(&content).await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("embed-missing: embed failed for {topic}: {e}");
                report.skipped += 1;
                continue;
            }
        };

        let now = chrono::Utc::now().to_rfc3339();
        let memory = crate::retrieval::memory_payload::SemanticMemory {
            project_id: project_id.to_string(),
            bucket: crate::memory::TOPIC_BUCKET.to_string(),
            title: topic.clone(),
            content,
            anchors: Vec::new(),
            created_at: now.clone(),
            updated_at: now,
        };
        if let Err(e) = store.upsert(&memory, &dense).await {
            tracing::warn!("embed-missing: upsert failed for {topic}: {e}");
            report.skipped += 1;
            continue;
        }
        report.upserted += 1;
    }

    Ok(report)
}

#[derive(Debug)]
struct LegacyRow {
    bucket: String,
    title: String,
    content: String,
    created_at: String,
    updated_at: String,
}

fn read_legacy_memories(conn: &Connection) -> Result<Vec<LegacyRow>> {
    let mut stmt = conn.prepare(
        "SELECT bucket, title, content, created_at, updated_at \
         FROM memories ORDER BY id ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(LegacyRow {
                bucket: r.get(0)?,
                title: r.get(1)?,
                content: r.get(2)?,
                created_at: r.get(3)?,
                updated_at: r.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn read_legacy_anchors(
    conn: &Connection,
    memory_type: &str,
    memory_key: &str,
) -> Result<Vec<MemoryAnchor>> {
    // memory_anchors is optional in older DBs — return empty if it doesn't
    // exist rather than failing the whole migration.
    let has_table: bool = conn.prepare("SELECT 1 FROM memory_anchors LIMIT 0").is_ok();
    if !has_table {
        return Ok(Vec::new());
    }
    let mut stmt = conn.prepare(
        "SELECT file_path FROM memory_anchors \
         WHERE memory_type = ?1 AND memory_key = ?2 \
         ORDER BY file_path ASC",
    )?;
    let paths = stmt
        .query_map(rusqlite::params![memory_type, memory_key], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(paths
        .into_iter()
        .map(|path| MemoryAnchor { path })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use std::sync::Arc;
    use tempfile::tempdir;

    struct FixedEmbedder {
        vec: Vec<f32>,
    }

    #[async_trait]
    impl MigrationEmbedder for FixedEmbedder {
        async fn embed(&self, _text: &str) -> Result<Vec<f32>> {
            Ok(self.vec.clone())
        }
    }

    struct ErrEmbedder;

    #[async_trait]
    impl MigrationEmbedder for ErrEmbedder {
        async fn embed(&self, _text: &str) -> Result<Vec<f32>> {
            anyhow::bail!("embed offline")
        }
    }

    fn seed_legacy_db(path: &Path) -> Connection {
        let conn = Connection::open(path).unwrap();
        conn.execute_batch(
            "CREATE TABLE memories (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                bucket TEXT NOT NULL DEFAULT 'unstructured',
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE memory_anchors (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                memory_type TEXT NOT NULL,
                memory_key TEXT NOT NULL,
                file_path TEXT NOT NULL,
                file_hash TEXT,
                similarity REAL,
                created_at TEXT,
                stale INTEGER NOT NULL DEFAULT 0,
                UNIQUE(memory_type, memory_key, file_path)
            );",
        )
        .unwrap();
        conn
    }

    #[tokio::test]
    async fn missing_db_returns_empty_report() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("does-not-exist.db");
        let store = InMemorySemanticMemoryStore::new();
        let emb = FixedEmbedder { vec: vec![0.0; 8] };
        let report = migrate_memories(&db, &store, &emb, "p", false)
            .await
            .unwrap();
        assert_eq!(report, MigrationReport::default());
    }

    #[tokio::test]
    async fn migrates_memories_and_anchors() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("legacy.db");
        let conn = seed_legacy_db(&db);
        conn.execute(
            "INSERT INTO memories (bucket, title, content, created_at, updated_at) \
             VALUES ('system', 'arch', 'architecture body', '2026-01-01', '2026-01-02')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO memories (bucket, title, content, created_at, updated_at) \
             VALUES ('preferences', 'rust-style', 'prefs body', '2026-02-01', '2026-02-02')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO memory_anchors \
               (memory_type, memory_key, file_path, file_hash, similarity, created_at, stale) \
             VALUES ('system', 'arch', 'src/lib.rs', 'h1', 0.9, '2026-01-02', 0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO memory_anchors \
               (memory_type, memory_key, file_path, file_hash, similarity, created_at, stale) \
             VALUES ('system', 'arch', 'src/agent/mod.rs', 'h2', 0.8, '2026-01-02', 0)",
            [],
        )
        .unwrap();
        drop(conn);

        let store: Arc<InMemorySemanticMemoryStore> = Arc::new(InMemorySemanticMemoryStore::new());
        let emb = FixedEmbedder { vec: vec![1.0; 8] };

        let report = migrate_memories(&db, store.as_ref(), &emb, "proj-x", false)
            .await
            .unwrap();
        assert_eq!(report.read, 2);
        assert_eq!(report.upserted, 2);
        assert_eq!(report.skipped, 0);
        assert_eq!(report.anchors_attached, 2);
        assert!(!report.dry_run);

        let hits = store.list("proj-x", MemoryFilter::default()).await.unwrap();
        assert_eq!(hits.len(), 2);
        let arch = hits.iter().find(|h| h.memory.title == "arch").unwrap();
        assert_eq!(arch.memory.bucket, "system");
        assert_eq!(arch.memory.anchors.len(), 2);
        assert_eq!(arch.memory.anchors[0].path, "src/agent/mod.rs");
    }

    #[tokio::test]
    async fn dry_run_does_not_write() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("legacy.db");
        let conn = seed_legacy_db(&db);
        conn.execute(
            "INSERT INTO memories (bucket, title, content, created_at, updated_at) \
             VALUES ('s', 't', 'c', '2026-01-01', '2026-01-01')",
            [],
        )
        .unwrap();
        drop(conn);

        let store = InMemorySemanticMemoryStore::new();
        let emb = ErrEmbedder; // would fail if invoked

        let report = migrate_memories(&db, &store, &emb, "p", true)
            .await
            .unwrap();
        assert_eq!(report.read, 1);
        assert_eq!(report.upserted, 1); // counted but not embedded
        assert_eq!(report.skipped, 0);
        assert!(report.dry_run);

        // Store must be empty — dry_run skips embed + upsert
        let hits = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(hits.len(), 0);
    }

    #[tokio::test]
    async fn embed_failure_skips_row_without_aborting_run() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("legacy.db");
        let conn = seed_legacy_db(&db);
        for i in 0..3 {
            conn.execute(
                "INSERT INTO memories (bucket, title, content, created_at, updated_at) \
                 VALUES (?1, ?2, ?3, '2026-01-01', '2026-01-01')",
                rusqlite::params!["s", format!("t{i}"), format!("c{i}")],
            )
            .unwrap();
        }
        drop(conn);

        let store = InMemorySemanticMemoryStore::new();
        let emb = ErrEmbedder;
        let report = migrate_memories(&db, &store, &emb, "p", false)
            .await
            .unwrap();
        assert_eq!(report.read, 3);
        assert_eq!(report.upserted, 0);
        assert_eq!(report.skipped, 3);
    }

    #[tokio::test]
    async fn migration_is_idempotent_via_deterministic_point_id() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("legacy.db");
        let conn = seed_legacy_db(&db);
        conn.execute(
            "INSERT INTO memories (bucket, title, content, created_at, updated_at) \
             VALUES ('s', 'only', 'c', '2026-01-01', '2026-01-01')",
            [],
        )
        .unwrap();
        drop(conn);

        let store = InMemorySemanticMemoryStore::new();
        let emb = FixedEmbedder { vec: vec![0.5; 8] };
        migrate_memories(&db, &store, &emb, "p", false)
            .await
            .unwrap();
        migrate_memories(&db, &store, &emb, "p", false)
            .await
            .unwrap();

        let hits = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(hits.len(), 1, "second run must overwrite, not duplicate");
    }

    /// Seed one memory whose stored vector is `seed`, then re-embed in place with
    /// an embedder returning `fresh`.
    async fn seeded_store(
        seed: Vec<f32>,
    ) -> (
        Arc<InMemorySemanticMemoryStore>,
        crate::retrieval::memory_payload::SemanticMemory,
    ) {
        let store: Arc<InMemorySemanticMemoryStore> = Arc::new(InMemorySemanticMemoryStore::new());
        let mem = crate::retrieval::memory_payload::SemanticMemory {
            project_id: "p".into(),
            bucket: "structured".into(),
            title: "t".into(),
            content: "the stored content".into(),
            anchors: vec![MemoryAnchor {
                path: "src/lib.rs".into(),
            }],
            created_at: "2026-01-01".into(),
            updated_at: "2026-01-01".into(),
        };
        store.upsert(&mem, &seed).await.unwrap();
        (store, mem)
    }

    /// The vector is replaced; the identity and payload are not. Asserted through
    /// `search` rather than by reaching into the store: a query equal to the fresh
    /// vector must score ~1.0, and one equal to the (orthogonal) seed ~0.0.
    /// docs/issues/archive/2026-08-11-memory-documents-stored-query-prefixed.md
    #[tokio::test]
    async fn reembed_in_place_replaces_the_vector_and_preserves_everything_else() {
        let seed = vec![1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let fresh = vec![0.0_f32, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let (store, mem) = seeded_store(seed.clone()).await;

        let report = reembed_memories_in_place(
            &Default::default(),
            store.as_ref(),
            &FixedEmbedder { vec: fresh.clone() },
            "p",
            false,
        )
        .await
        .unwrap();
        assert_eq!(report.read, 1);
        assert_eq!(report.upserted, 1);
        assert_eq!(report.skipped, 0);
        assert_eq!(report.anchors_attached, 1, "anchors carried through");

        let all = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(all.len(), 1, "in place: must not duplicate the row");
        assert_eq!(all[0].id, mem.point_id(), "same deterministic point id");
        assert_eq!(all[0].memory.content, "the stored content");
        assert_eq!(all[0].memory.anchors.len(), 1);
        assert_eq!(all[0].memory.created_at, "2026-01-01");

        let by_fresh = store.search("p", &fresh, 1, None).await.unwrap();
        assert!(
            by_fresh[0].score.unwrap() > 0.99,
            "stored vector must now be the fresh one, got score {:?}",
            by_fresh[0].score
        );
        let by_seed = store.search("p", &seed, 1, None).await.unwrap();
        assert!(
            by_seed[0].score.unwrap() < 0.01,
            "the seed vector must no longer be what is stored, got score {:?}",
            by_seed[0].score
        );
    }

    /// A failing embedder must not degrade the corpus: the row keeps the vector it
    /// had. This is what makes the command safe to run against a live store with a
    /// possibly-misconfigured embedder.
    #[tokio::test]
    async fn reembed_in_place_leaves_the_existing_vector_when_embedding_fails() {
        let seed = vec![1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let (store, _mem) = seeded_store(seed.clone()).await;

        let report = reembed_memories_in_place(
            &Default::default(),
            store.as_ref(),
            &ErrEmbedder,
            "p",
            false,
        )
        .await
        .unwrap();
        assert_eq!(report.read, 1);
        assert_eq!(report.upserted, 0);
        assert_eq!(report.skipped, 1);

        let by_seed = store.search("p", &seed, 1, None).await.unwrap();
        assert!(
            by_seed[0].score.unwrap() > 0.99,
            "the original vector must survive a failed re-embed"
        );
    }

    /// Dry run counts without embedding or writing — `ErrEmbedder` would error if
    /// invoked, so a passing run proves the embedder was never called.
    #[tokio::test]
    async fn reembed_in_place_dry_run_neither_embeds_nor_writes() {
        let seed = vec![1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let (store, _mem) = seeded_store(seed.clone()).await;

        let report =
            reembed_memories_in_place(&Default::default(), store.as_ref(), &ErrEmbedder, "p", true)
                .await
                .unwrap();
        assert_eq!(report.read, 1);
        assert_eq!(report.upserted, 1, "counted");
        assert_eq!(report.skipped, 0);
        assert!(report.dry_run);

        let by_seed = store.search("p", &seed, 1, None).await.unwrap();
        assert!(
            by_seed[0].score.unwrap() > 0.99,
            "dry run must not have rewritten the vector"
        );
    }

    /// Only the requested project is touched — the command is per-project, and a
    /// shared collection holds several.
    #[tokio::test]
    async fn reembed_in_place_ignores_other_projects() {
        let seed = vec![1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let fresh = vec![0.0_f32, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let (store, mem) = seeded_store(seed.clone()).await;

        let mut other = mem.clone();
        other.project_id = "other".into();
        store.upsert(&other, &seed).await.unwrap();

        let report = reembed_memories_in_place(
            &Default::default(),
            store.as_ref(),
            &FixedEmbedder { vec: fresh },
            "p",
            false,
        )
        .await
        .unwrap();
        assert_eq!(report.read, 1, "only project p's memory is in scope");

        let other_hits = store.search("other", &seed, 1, None).await.unwrap();
        assert!(
            other_hits[0].score.unwrap() > 0.99,
            "the other project's vector must be untouched"
        );
    }

    /// An empty store is a clean no-op, not an error — matches
    /// `missing_db_returns_empty_report` for the legacy path.
    #[tokio::test]
    async fn reembed_in_place_on_an_empty_store_is_a_no_op() {
        let store = InMemorySemanticMemoryStore::new();
        let report =
            reembed_memories_in_place(&Default::default(), &store, &ErrEmbedder, "p", false)
                .await
                .unwrap();
        assert_eq!(report, MigrationReport::default());
    }

    // --- embed_missing_memories: the disk-driven complement ---

    fn disk_with(topics: &[(&str, &str)]) -> (tempfile::TempDir, crate::memory::TopicFiles) {
        let dir = tempdir().unwrap();
        let store = crate::memory::MemoryStore::open(dir.path()).unwrap();
        for (topic, content) in topics {
            store.write(topic, content).unwrap();
        }
        let files = crate::memory::TopicFiles::new(vec![store.dir().to_path_buf()]);
        (dir, files)
    }

    /// The whole point: a memory on disk with no point gets one, and
    /// `reembed_memories_in_place` provably cannot do it.
    ///
    /// Both passes run against the same pair of stores. The store-driven one reports
    /// `read: 0` — it enumerates from the store, and the store is empty — while the
    /// disk-driven one embeds the memory. That contrast is the bug
    /// `docs/issues/archive/2026-08-26-dense-embedder-slot-context-drops-large-embeds.md`
    /// step 4 asked about, so it is asserted rather than described.
    #[tokio::test]
    async fn embed_missing_recovers_what_the_store_driven_pass_cannot_see() {
        let (_d, disk) = disk_with(&[("gotchas", "beware the thing")]);
        let store = InMemorySemanticMemoryStore::default();
        let emb = FixedEmbedder {
            vec: vec![0.5, 0.5],
        };

        let store_driven = reembed_memories_in_place(&Default::default(), &store, &emb, "p", false)
            .await
            .unwrap();
        assert_eq!(
            store_driven.read, 0,
            "the store-driven pass cannot see a memory with no point"
        );

        let r = embed_missing_memories(&disk, &store, &emb, "p", false)
            .await
            .unwrap();

        assert_eq!((r.read, r.upserted, r.skipped), (1, 1, 0), "{r:?}");
        let hits = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].memory.title, "gotchas");
        assert_eq!(
            hits[0].memory.bucket,
            crate::memory::TOPIC_BUCKET,
            "must land in the bucket the topic-backed write path uses, or `forget` and \
             the coverage check will both miss it"
        );
        assert_eq!(hits[0].memory.content, "beware the thing");
    }

    /// A memory that already has a point must NOT be re-embedded here.
    ///
    /// Not an optimisation — this function writes `anchors: Vec::new()`, so re-embedding
    /// an existing memory would silently strip anchors that the tool-layer write path had
    /// seeded. The store-driven pass is the one that touches existing rows, and it passes
    /// `&hit.memory` verbatim precisely to preserve them.
    #[tokio::test]
    async fn embed_missing_leaves_already_stored_memories_alone() {
        let (_d, disk) = disk_with(&[("gotchas", "on disk")]);
        let store = InMemorySemanticMemoryStore::default();
        let existing = crate::retrieval::memory_payload::SemanticMemory {
            project_id: "p".to_string(),
            bucket: crate::memory::TOPIC_BUCKET.to_string(),
            title: "gotchas".to_string(),
            content: "already stored, with anchors".to_string(),
            anchors: vec![MemoryAnchor {
                path: "src/lib.rs".to_string(),
            }],
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        };
        store.upsert(&existing, &[0.1, 0.9]).await.unwrap();

        let r = embed_missing_memories(
            &disk,
            &store,
            &FixedEmbedder {
                vec: vec![0.5, 0.5],
            },
            "p",
            false,
        )
        .await
        .unwrap();

        assert_eq!((r.read, r.upserted), (0, 0), "nothing was missing: {r:?}");
        let hits = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(hits[0].memory.content, "already stored, with anchors");
        assert_eq!(hits[0].memory.anchors.len(), 1, "anchors must survive");
    }

    /// A point in another bucket does not count as coverage for a topic.
    ///
    /// `memory(action="remember")` and the preferences surface both write store-only
    /// memories in their own buckets. If those counted, a topic sharing a title with one
    /// would be skipped forever and stay invisible to `recall`.
    #[tokio::test]
    async fn embed_missing_does_not_treat_another_bucket_as_coverage() {
        let (_d, disk) = disk_with(&[("gotchas", "on disk")]);
        let store = InMemorySemanticMemoryStore::default();
        let elsewhere = crate::retrieval::memory_payload::SemanticMemory {
            project_id: "p".to_string(),
            bucket: "preferences".to_string(),
            title: "gotchas".to_string(),
            content: "a preference that happens to share the title".to_string(),
            anchors: vec![],
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        };
        store.upsert(&elsewhere, &[0.1, 0.9]).await.unwrap();

        let r = embed_missing_memories(
            &disk,
            &store,
            &FixedEmbedder {
                vec: vec![0.5, 0.5],
            },
            "p",
            false,
        )
        .await
        .unwrap();

        assert_eq!(r.upserted, 1, "the topic was still missing: {r:?}");
    }

    /// A failing embedder must leave the corpus exactly as it was — doing nothing is the
    /// correct outcome, never a partial or empty-vector write.
    #[tokio::test]
    async fn embed_missing_writes_nothing_when_the_embedder_is_down() {
        let (_d, disk) = disk_with(&[("a", "x"), ("b", "y")]);
        let store = InMemorySemanticMemoryStore::default();

        let r = embed_missing_memories(&disk, &store, &ErrEmbedder, "p", false)
            .await
            .unwrap();

        assert_eq!((r.upserted, r.skipped), (0, 2), "{r:?}");
        assert!(store
            .list("p", MemoryFilter::default())
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn embed_missing_dry_run_neither_embeds_nor_writes() {
        let (_d, disk) = disk_with(&[("a", "x")]);
        let store = InMemorySemanticMemoryStore::default();

        let r = embed_missing_memories(&disk, &store, &ErrEmbedder, "p", true)
            .await
            .unwrap();

        assert!(r.dry_run);
        assert_eq!(
            (r.read, r.upserted),
            (1, 1),
            "reports what it WOULD do: {r:?}"
        );
        assert!(
            store
                .list("p", MemoryFilter::default())
                .await
                .unwrap()
                .is_empty(),
            "dry run must not write — and must not even embed, hence ErrEmbedder passing"
        );
    }

    /// Nested topics are slash-joined by `MemoryStore::list` and must round-trip through
    /// `read` unchanged, or `infra/friction-measurement` would be re-embedded every run.
    #[tokio::test]
    async fn embed_missing_handles_nested_topics() {
        let (_d, disk) = disk_with(&[("infra/friction-measurement", "nested body")]);
        let store = InMemorySemanticMemoryStore::default();
        let emb = FixedEmbedder {
            vec: vec![0.5, 0.5],
        };

        let first = embed_missing_memories(&disk, &store, &emb, "p", false)
            .await
            .unwrap();
        assert_eq!(first.upserted, 1);
        let hits = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(hits[0].memory.title, "infra/friction-measurement");

        let second = embed_missing_memories(&disk, &store, &emb, "p", false)
            .await
            .unwrap();
        assert_eq!(
            second.upserted, 0,
            "a nested topic must match its stored title, or it re-embeds forever: {second:?}"
        );
    }

    // --- reembed_memories_in_place: a topic whose file changed outside the memory tool ---

    fn topic_point(title: &str, bucket: &str, content: &str) -> SemanticMemory {
        SemanticMemory {
            project_id: "p".into(),
            bucket: bucket.into(),
            title: title.into(),
            content: content.into(),
            anchors: vec![MemoryAnchor {
                path: "src/lib.rs".into(),
            }],
            created_at: "2026-01-01".into(),
            updated_at: "2026-01-01".into(),
        }
    }

    /// A git merge or pull changes the file and never the point, so recall answers with the old
    /// text. The refreshed row keeps its identity: same id, same anchors, same `created_at`.
    #[tokio::test]
    async fn reembed_in_place_takes_the_text_of_a_file_that_changed_through_git() {
        let (_d, disk) = disk_with(&[("gotchas", "the merged text")]);
        let store = InMemorySemanticMemoryStore::new();
        let old = topic_point("gotchas", crate::memory::TOPIC_BUCKET, "the old text");
        store.upsert(&old, &[1.0, 0.0]).await.unwrap();

        let r = reembed_memories_in_place(
            &disk,
            &store,
            &FixedEmbedder {
                vec: vec![0.0, 1.0],
            },
            "p",
            false,
        )
        .await
        .unwrap();

        assert_eq!((r.read, r.upserted, r.refreshed.len()), (1, 1, 1), "{r:?}");
        let all = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, old.point_id());
        assert_eq!(all[0].memory.content.trim_end(), "the merged text");
        assert_eq!(all[0].memory.anchors.len(), 1, "anchors are kept");
        assert_eq!(all[0].memory.created_at, "2026-01-01");
        assert_ne!(all[0].memory.updated_at, "2026-01-01");
    }

    /// The command opens a member by its directory, and the member's topics are under the workspace.
    #[tokio::test]
    async fn refresh_in_place_reads_the_workspace_files_of_a_member() {
        let host = tempfile::tempdir().unwrap();
        let ws = std::fs::canonicalize(host.path()).unwrap();
        let member = ws.join("addon");
        std::fs::create_dir_all(&member).unwrap();
        let memories = ws.join(".codescout/projects/addon-id/memories");
        std::fs::create_dir_all(&memories).unwrap();
        std::fs::write(
            crate::config::workspace::workspace_config_path(&ws),
            "[workspace]\nname = \"home\"\n\n[[project]]\nid = \"addon-id\"\nroot = \"addon\"\n",
        )
        .unwrap();
        std::fs::write(memories.join("gotchas.md"), "the merged text").unwrap();
        std::fs::write(memories.join("added.md"), "a new topic").unwrap();
        let store = InMemorySemanticMemoryStore::new();
        let old = topic_point("gotchas", crate::memory::TOPIC_BUCKET, "the old text");
        store.upsert(&old, &[1.0, 0.0]).await.unwrap();

        let embedder = FixedEmbedder {
            vec: vec![0.0, 1.0],
        };
        let keys = crate::memory::checkout::CheckoutKeys::unshared("p", None);
        let r = refresh_memories_in_place(&member, &store, &embedder, &keys, false)
            .await
            .unwrap();

        assert_eq!((r.read, r.upserted), (2, 2), "{r:?}");
        assert_eq!(r.refreshed, ["gotchas"]);
        let mut texts: Vec<String> = store
            .list("p", MemoryFilter::default())
            .await
            .unwrap()
            .into_iter()
            .map(|h| h.memory.content)
            .collect();
        texts.sort();
        assert_eq!(texts, ["a new topic", "the merged text"]);
    }

    /// The dry run is how an operator learns how many texts are old, so it counts them and
    /// writes nothing.
    #[tokio::test]
    async fn reembed_in_place_dry_run_counts_the_old_texts_and_keeps_them() {
        let (_d, disk) = disk_with(&[("gotchas", "the merged text"), ("same", "equal")]);
        let store = InMemorySemanticMemoryStore::new();
        for (t, c) in [("gotchas", "the old text"), ("same", "equal")] {
            let p = topic_point(t, crate::memory::TOPIC_BUCKET, c);
            store.upsert(&p, &[1.0, 0.0]).await.unwrap();
        }

        let r = reembed_memories_in_place(&disk, &store, &ErrEmbedder, "p", true)
            .await
            .unwrap();

        assert_eq!((r.read, r.upserted, r.refreshed.len()), (2, 2, 1), "{r:?}");
        let all = store.list("p", MemoryFilter::default()).await.unwrap();
        assert!(all.iter().any(|h| h.memory.content == "the old text"));
    }

    /// Three rows that no file may overwrite: a memory of another bucket that shares a topic's
    /// name, a topic whose file is gone, and a topic whose only difference is the end-of-file
    /// newline.
    #[tokio::test]
    async fn reembed_in_place_keeps_a_text_that_no_newer_file_holds() {
        let (_d, disk) = disk_with(&[("gotchas", "file text"), ("newline", "equal\n")]);
        let store = InMemorySemanticMemoryStore::new();
        for (t, b, c) in [
            ("gotchas", "preferences", "a preference"),
            ("deleted", crate::memory::TOPIC_BUCKET, "no file"),
            ("newline", crate::memory::TOPIC_BUCKET, "equal"),
        ] {
            store
                .upsert(&topic_point(t, b, c), &[1.0, 0.0])
                .await
                .unwrap();
        }

        let r = reembed_memories_in_place(
            &disk,
            &store,
            &FixedEmbedder {
                vec: vec![0.0, 1.0],
            },
            "p",
            false,
        )
        .await
        .unwrap();

        assert_eq!((r.upserted, r.refreshed.len()), (3, 0), "{r:?}");
        let mut texts: Vec<String> = store
            .list("p", MemoryFilter::default())
            .await
            .unwrap()
            .into_iter()
            .map(|h| h.memory.content)
            .collect();
        texts.sort();
        assert_eq!(texts, ["a preference", "equal", "no file"]);
    }

    /// A failed embed keeps the whole old row. New text beside the old vector would match the
    /// wrong queries and no longer look old.
    #[tokio::test]
    async fn reembed_in_place_keeps_the_old_text_when_the_new_one_cannot_be_embedded() {
        let (_d, disk) = disk_with(&[("gotchas", "the merged text")]);
        let store = InMemorySemanticMemoryStore::new();
        let old = topic_point("gotchas", crate::memory::TOPIC_BUCKET, "the old text");
        store.upsert(&old, &[1.0, 0.0]).await.unwrap();

        let r = reembed_memories_in_place(&disk, &store, &ErrEmbedder, "p", false)
            .await
            .unwrap();

        assert_eq!(
            (r.upserted, r.skipped, r.refreshed.len()),
            (0, 1, 0),
            "{r:?}"
        );
        let all = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(all[0].memory.content, "the old text");
    }

    // --- HttpMigrationEmbedder segments, like the tool path does ---

    /// A `CodeEmbedder` double that counts document embeds and rejects anything longer
    /// than `max_chars`, standing in for the backend's per-request ceiling.
    struct CeilingEmbedder {
        max_chars: usize,
        calls: std::sync::atomic::AtomicUsize,
    }

    #[async_trait]
    impl crate::retrieval::embedder::BatchEmbedder for CeilingEmbedder {
        async fn embed_batch_dyn(
            &self,
            _texts: &[String],
        ) -> Result<Vec<crate::retrieval::embedder::EmbedOutput>> {
            unreachable!("the migration path embeds one document at a time")
        }
    }

    #[async_trait]
    impl crate::retrieval::embedder::CodeEmbedder for CeilingEmbedder {
        async fn embed_one(&self, _t: &str) -> Result<crate::retrieval::embedder::EmbedOutput> {
            unreachable!("a migration must never touch the QUERY seam")
        }
        async fn embed_dense_one(&self, _t: &str) -> Result<Vec<f32>> {
            unreachable!("a migration must never touch the QUERY seam")
        }
        async fn embed_document_one(&self, text: &str) -> Result<Vec<f32>> {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if text.chars().count() > self.max_chars {
                // The shape llama.cpp actually returns, measured 2026-08-26.
                anyhow::bail!("input is too large to process. increase the physical batch size");
            }
            Ok(vec![1.0, 0.0])
        }
        fn known_dim(&self) -> Option<usize> {
            Some(2)
        }
    }

    /// The regression test for
    /// `docs/issues/archive/2026-08-26-migration-embedder-lacks-the-segmentation-the-tool-path-has.md`.
    ///
    /// The double refuses any input over 20 chars, exactly as the real backend refused
    /// `eval-design` at 31 596 B. With a 10-char budget the content is segmented so every
    /// request clears the ceiling and a pooled unit vector comes back. Embedding raw —
    /// the pre-fix behaviour — sends 35 chars in one request and gets the error, so this
    /// fails on the exact defect rather than on a proxy for it.
    #[tokio::test]
    async fn http_migration_embedder_segments_past_the_backend_ceiling() {
        let inner = std::sync::Arc::new(CeilingEmbedder {
            max_chars: 20,
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let emb = HttpMigrationEmbedder::new(inner.clone(), 10);

        let content = "0123456789\n0123456789\n0123456789\n"; // 33 chars, 3 lines
        let v = emb
            .embed(content)
            .await
            .expect("segmenting must keep every request under the backend ceiling");

        assert!(
            inner.calls.load(std::sync::atomic::Ordering::SeqCst) >= 3,
            "must have segmented: one raw call would have exceeded the ceiling"
        );
        let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        assert!(
            (norm - 1.0).abs() < 1e-5,
            "pooled vector must be unit-norm — the sqlite-vec store's metric is L2, so a \
             short norm would rank every segmented memory systematically further away: \
             {norm}"
        );
    }

    /// Below the budget nothing changes: one call, no pooling. The common case must not
    /// pay for the fix.
    #[tokio::test]
    async fn http_migration_embedder_leaves_small_documents_as_one_call() {
        let inner = std::sync::Arc::new(CeilingEmbedder {
            max_chars: 1000,
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let emb = HttpMigrationEmbedder::new(inner.clone(), 1000);

        emb.embed("short").await.unwrap();

        assert_eq!(
            inner.calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "under budget must be a single un-pooled call"
        );
    }

    /// `usize::MAX` is the documented opt-out, and it must genuinely restore raw
    /// behaviour — otherwise the escape hatch in the constructor doc is a lie.
    #[tokio::test]
    async fn http_migration_embedder_budget_opt_out_embeds_raw() {
        let inner = std::sync::Arc::new(CeilingEmbedder {
            max_chars: 20,
            calls: std::sync::atomic::AtomicUsize::new(0),
        });
        let emb = HttpMigrationEmbedder::new(inner.clone(), usize::MAX);

        let err = emb
            .embed("0123456789\n0123456789\n0123456789\n")
            .await
            .expect_err("opting out must send it raw, and raw hits the ceiling");

        assert!(format!("{err:#}").contains("too large"), "{err:#}");
        assert_eq!(
            inner.calls.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "raw means exactly one request"
        );
    }
}
