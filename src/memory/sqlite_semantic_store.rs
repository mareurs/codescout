//! In-process, daemon-free [`SemanticMemoryStore`] backed by **sqlite-vec**.
//!
//! The memory-recall counterpart to `retrieval::sqlite_code_store` — the lite
//! stack's memory backend (see `docs/plans/archive/2026-06-16-two-stack-retrieval-lite.md`).
//! One SQLite file per project under the shared data dir; the full
//! [`SemanticMemory`] is stored as JSON in `memory_item`, its dense vector in a
//! `vec0` `memory_vec` table. Dense-only ranking, no daemon, EDR-safe (statically
//! linked `vec0`, no foreign DLL).

use crate::memory::semantic_store::{MemoryFilter, MemoryOrder, SemanticMemoryStore};
use crate::retrieval::memory::MemoryHit;
use crate::retrieval::memory_payload::SemanticMemory;
use crate::sqlite_vec_ext::dense_blob;
use anyhow::{Context, Result};
use async_trait::async_trait;
use parking_lot::Mutex;
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use uuid::Uuid;

const DB_SUFFIX: &str = ".memories.db";
const DDL: &str = "CREATE TABLE IF NOT EXISTS memory_item (
    point_id   TEXT PRIMARY KEY,
    project_id TEXT NOT NULL,
    bucket     TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    json       TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_memory_project ON memory_item(project_id);";

pub struct SqliteVecSemanticMemoryStore {
    dir: PathBuf,
    conns: Mutex<HashMap<String, Arc<Mutex<Connection>>>>,
}

impl SqliteVecSemanticMemoryStore {
    pub fn at(dir: PathBuf) -> Self {
        Self {
            dir,
            conns: Mutex::new(HashMap::new()),
        }
    }

    fn conn_for(&self, project_id: &str) -> Result<Arc<Mutex<Connection>>> {
        crate::sqlite_vec_ext::open_conn(&self.dir, &self.conns, project_id, DB_SUFFIX, DDL)
    }

    /// The connection of a search, a list or a delete: it creates no file
    /// ([`crate::sqlite_vec_ext::open_existing_conn`]).
    fn conn_if_present(&self, project_id: &str) -> Result<Arc<Mutex<Connection>>> {
        crate::sqlite_vec_ext::open_existing_conn(
            &self.dir,
            &self.conns,
            project_id,
            DB_SUFFIX,
            DDL,
        )
    }

    fn ensure_vec_table(conn: &Connection, dim: usize) -> Result<()> {
        use rusqlite::OptionalExtension;
        // Probe existence first so a genuine read error (corruption, lock)
        // propagates instead of being swallowed as "no table yet".
        if Self::vec_table_present(conn) {
            let blob_len: Option<i64> = conn
                .query_row(
                    "SELECT length(embedding) FROM memory_vec LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .context("read existing memory_vec dim")?;
            if let Some(blob_len) = blob_len {
                let existing_dim = (blob_len / 4) as usize;
                if existing_dim != dim {
                    anyhow::bail!(
                        "sqlite-vec memory index dim mismatch: existing={existing_dim}, batch={dim}. \
                         The embedding model/dim changed. Stop writers, make a coherent copy, then use codescout rebuild-memory-vectors --help with a fresh backup destination."
                    );
                }
            }
            return Ok(());
        }
        // vec0 defaults to L2 distance (not cosine); search maps it to a score via
        // 1/(1+dist). Ranking matches the Qdrant store's cosine distance only for
        // L2-normalized embeddings (what the remote embedders emit), which the lite
        // stack assumes. See the two-stack plan's quality tradeoff.
        conn.execute_batch(&format!(
            "CREATE VIRTUAL TABLE IF NOT EXISTS memory_vec USING vec0(
                 point_id TEXT PRIMARY KEY,
                 embedding FLOAT[{dim}]
             );"
        ))
        .context("create memory_vec table")?;
        Ok(())
    }

    fn vec_table_present(conn: &Connection) -> bool {
        conn.query_row(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='memory_vec'",
            [],
            |_| Ok(true),
        )
        .unwrap_or(false)
    }
}

#[async_trait]
impl SemanticMemoryStore for SqliteVecSemanticMemoryStore {
    async fn upsert(&self, m: &SemanticMemory, dense: &[f32]) -> Result<()> {
        let dim = dense.len();
        if dim == 0 {
            anyhow::bail!(
                "sqlite-vec memory upsert: embedding dim is 0 (embedder error sentinel?)"
            );
        }
        let conn = self.conn_for(&m.project_id)?;
        let mut conn = conn.lock();
        Self::ensure_vec_table(&conn, dim)?;
        let pid = m.point_id().to_string();
        let json = serde_json::to_string(m).context("serialize SemanticMemory")?;
        let tx = conn.transaction()?;
        // vec0 ignores INSERT OR REPLACE — DELETE then INSERT for idempotency.
        tx.execute(
            "DELETE FROM memory_item WHERE point_id = ?1",
            rusqlite::params![pid],
        )?;
        tx.execute(
            "DELETE FROM memory_vec WHERE point_id = ?1",
            rusqlite::params![pid],
        )?;
        tx.execute(
            "INSERT INTO memory_item (point_id, project_id, bucket, updated_at, json)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![pid, m.project_id, m.bucket, m.updated_at, json],
        )?;
        tx.execute(
            "INSERT INTO memory_vec (point_id, embedding) VALUES (?1, ?2)",
            rusqlite::params![pid, dense_blob(dense)],
        )?;
        tx.commit()?;
        Ok(())
    }

    async fn search(
        &self,
        project_id: &str,
        query: &[f32],
        top_n: usize,
        bucket: Option<&str>,
    ) -> Result<Vec<MemoryHit>> {
        let conn = self.conn_if_present(project_id)?;
        let conn = conn.lock();
        if !Self::vec_table_present(&conn) {
            return Ok(Vec::new());
        }
        let blob = dense_blob(query);
        // (distance, point_id, json) — bucket filter folded into the SQL. Each
        // branch binds the collected rows to a local so `stmt` outlives the query.
        let raw: Vec<(f64, String, String)> = if let Some(b) = bucket {
            let mut stmt = conn.prepare(
                "SELECT v.distance, m.point_id, m.json
                   FROM memory_vec v JOIN memory_item m ON m.point_id = v.point_id
                  WHERE v.embedding MATCH vec_f32(?1) AND k = ?2 AND m.project_id = ?3 AND m.bucket = ?4
                  ORDER BY v.distance",
            )?;
            let rows = stmt
                .query_map(rusqlite::params![blob, top_n as i64, project_id, b], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        } else {
            let mut stmt = conn.prepare(
                "SELECT v.distance, m.point_id, m.json
                   FROM memory_vec v JOIN memory_item m ON m.point_id = v.point_id
                  WHERE v.embedding MATCH vec_f32(?1) AND k = ?2 AND m.project_id = ?3
                  ORDER BY v.distance",
            )?;
            let rows = stmt
                .query_map(rusqlite::params![blob, top_n as i64, project_id], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        Ok(raw
            .into_iter()
            .filter_map(|(dist, pid, json)| {
                let memory: SemanticMemory = serde_json::from_str(&json).ok()?;
                let id = Uuid::parse_str(&pid).ok()?;
                Some(MemoryHit {
                    id,
                    memory,
                    score: Some(1.0 / (1.0 + dist as f32)),
                })
            })
            .collect())
    }

    async fn delete(&self, project_id: &str, id: Uuid) -> Result<()> {
        let conn = self.conn_if_present(project_id)?;
        let conn = conn.lock();
        let pid = id.to_string();
        conn.execute(
            "DELETE FROM memory_item WHERE point_id = ?1",
            rusqlite::params![pid],
        )?;
        if Self::vec_table_present(&conn) {
            conn.execute(
                "DELETE FROM memory_vec WHERE point_id = ?1",
                rusqlite::params![pid],
            )?;
        }
        Ok(())
    }

    async fn list(&self, project_id: &str, filter: MemoryFilter) -> Result<Vec<MemoryHit>> {
        let conn = self.conn_if_present(project_id)?;
        let conn = conn.lock();
        let rows: Vec<(String, String)> = if let Some(b) = filter.bucket.as_deref() {
            let mut stmt = conn.prepare(
                "SELECT point_id, json FROM memory_item WHERE project_id = ?1 AND bucket = ?2",
            )?;
            let rows = stmt
                .query_map(rusqlite::params![project_id, b], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        } else {
            let mut stmt =
                conn.prepare("SELECT point_id, json FROM memory_item WHERE project_id = ?1")?;
            let rows = stmt
                .query_map(rusqlite::params![project_id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let mut hits: Vec<MemoryHit> = rows
            .into_iter()
            .filter_map(|(pid, json)| {
                let memory: SemanticMemory = serde_json::from_str(&json).ok()?;
                let id = Uuid::parse_str(&pid).ok()?;
                Some(MemoryHit {
                    id,
                    memory,
                    score: None,
                })
            })
            // anchor_path lives inside the JSON payload — filter in Rust (mirrors
            // the in-memory + Qdrant stores).
            .filter(|h| {
                filter
                    .anchor_path
                    .as_deref()
                    .is_none_or(|p| h.memory.anchors.iter().any(|a| a.path == p))
            })
            .collect();
        if filter.order_by == MemoryOrder::UpdatedAtDesc {
            hits.sort_by(|a, b| b.memory.updated_at.cmp(&a.memory.updated_at));
        }
        if let Some(n) = filter.limit {
            hits.truncate(n);
        }
        Ok(hits)
    }

    #[cfg(test)]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::retrieval::memory_payload::MemoryAnchor;

    fn mem(project: &str, bucket: &str, title: &str, anchor: Option<&str>) -> SemanticMemory {
        SemanticMemory {
            project_id: project.into(),
            bucket: bucket.into(),
            title: title.into(),
            content: format!("content of {title}"),
            anchors: anchor
                .map(|p| vec![MemoryAnchor { path: p.into() }])
                .unwrap_or_default(),
            created_at: "2026-06-16T00:00:00Z".into(),
            updated_at: format!("2026-06-16T00:00:0{}Z", title.len() % 10),
        }
    }

    #[tokio::test]
    async fn real_vec0_memory_upsert_search_orders_by_distance() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecSemanticMemoryStore::at(tmp.path().to_path_buf());
        store
            .upsert(&mem("p", "notes", "a", None), &[1.0, 0.0])
            .await
            .unwrap();
        store
            .upsert(&mem("p", "notes", "b", None), &[0.0, 1.0])
            .await
            .unwrap();

        let hits = store.search("p", &[0.9, 0.1], 10, None).await.unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].memory.title, "a", "nearest vector ranks first");
        assert!(hits[0].score.is_some());
    }

    #[tokio::test]
    async fn real_vec0_memory_bucket_filter_delete_and_list() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecSemanticMemoryStore::at(tmp.path().to_path_buf());
        store
            .upsert(&mem("p", "notes", "n1", Some("src/a.rs")), &[1.0, 0.0])
            .await
            .unwrap();
        store
            .upsert(&mem("p", "prefs", "p1", None), &[1.0, 0.0])
            .await
            .unwrap();

        // search scoped to a bucket
        let hits = store
            .search("p", &[1.0, 0.0], 10, Some("notes"))
            .await
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].memory.bucket, "notes");

        // list with anchor_path filter
        let listed = store
            .list(
                "p",
                MemoryFilter {
                    anchor_path: Some("src/a.rs".into()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].memory.title, "n1");

        // delete by id
        let id = mem("p", "notes", "n1", None).point_id();
        store.delete("p", id).await.unwrap();
        let all = store.list("p", MemoryFilter::default()).await.unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].memory.bucket, "prefs");
    }

    #[tokio::test]
    async fn memory_search_before_upsert_is_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecSemanticMemoryStore::at(tmp.path().to_path_buf());
        let hits = store.search("p", &[1.0, 0.0], 10, None).await.unwrap();
        assert!(hits.is_empty());
    }

    #[tokio::test]
    async fn a_project_without_memories_gets_no_file_from_a_search_a_list_or_a_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("embeddings");
        let store = SqliteVecSemanticMemoryStore::at(dir.clone());

        let hits = store.search("p", &[1.0, 0.0], 10, None).await.unwrap();
        assert!(hits.is_empty());
        assert!(!dir.exists(), "search");
        let all = store.list("p", MemoryFilter::default()).await.unwrap();
        assert!(all.is_empty());
        assert!(!dir.exists(), "list");
        store.delete("p", Uuid::nil()).await.unwrap();
        assert!(!dir.exists(), "delete");

        // The empty answers above are not kept: the first write makes the file and is found.
        store
            .upsert(&mem("p", "notes", "n1", None), &[1.0, 0.0])
            .await
            .unwrap();
        assert!(dir.join("p.memories.db").exists());
        let hits = store.search("p", &[1.0, 0.0], 10, None).await.unwrap();
        assert_eq!(hits.len(), 1);
    }

    #[tokio::test]
    async fn a_memory_store_that_cannot_be_reached_is_an_error_not_an_empty_one() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("file");
        std::fs::write(&file, "").unwrap();
        let store = SqliteVecSemanticMemoryStore::at(file.join("embeddings"));
        assert!(store.search("p", &[1.0, 0.0], 10, None).await.is_err());
        assert!(store.list("p", MemoryFilter::default()).await.is_err());
    }

    /// The premise the in-memory test store's scoped `delete` models: the sqlite-vec store
    /// opens `project_id`'s own database, so a key naming another project deletes nothing there.
    #[tokio::test]
    async fn a_delete_under_another_projects_key_removes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SqliteVecSemanticMemoryStore::at(tmp.path().to_path_buf());
        store
            .upsert(&mem("p", "notes", "n1", None), &[1.0, 0.0])
            .await
            .unwrap();
        let id = mem("p", "notes", "n1", None).point_id();

        store.delete("q", id).await.unwrap();
        assert_eq!(
            store
                .list("p", MemoryFilter::default())
                .await
                .unwrap()
                .len(),
            1,
            "a key naming another project must not delete this project's point"
        );

        store.delete("p", id).await.unwrap();
        assert!(store
            .list("p", MemoryFilter::default())
            .await
            .unwrap()
            .is_empty());
    }
}
