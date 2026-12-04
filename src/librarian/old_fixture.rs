//! An old catalog for tests: an in-memory database with the frozen old schema
//! (`tests/fixtures/old-catalog-schema.sql`), filled by raw SQL that writes the same column values
//! the old catalog's writers wrote. The readers of an old catalog (`derived::old_catalog`,
//! `cutover::old_rows`, `doctor fix=export_augmentations`) are tested against it. The database has
//! no `vec0` table: `vec0` is not registered here (`tests/cli_cutover.rs` adds the table). It dies
//! with `cutover/` in E8-6.

use std::path::Path;

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};

use crate::librarian::cutover::old_rows::{get_by_conn, AugmentationRow};
use crate::librarian::preview::row::ArtifactRow;

/// The old catalog's full frozen schema: the tables, columns and indexes of a freshly migrated old
/// catalog, without its `vec0` table and trigger (see the file's header).
pub(crate) const OLD_CATALOG_SCHEMA: &str =
    include_str!("../../tests/fixtures/old-catalog-schema.sql");

/// A row of the old `events` table.
#[derive(Debug, Clone)]
pub(crate) struct EventRow {
    pub id: String,
    pub artifact_id: String,
    pub kind: String,
    pub payload: String,
    pub anchor_commit: Option<String>,
    pub head_commit: Option<String>,
    pub author: Option<String>,
    pub created_at: i64,
}

/// A row of the old `artifact_link` table.
#[derive(Debug, Clone)]
pub(crate) struct LinkRow {
    pub src_id: String,
    pub dst_id: String,
    pub rel: String,
    pub created_at: i64,
}

/// A row of the old `artifact_observation` table (its `id` is assigned on insert).
#[derive(Debug, Clone)]
pub(crate) struct ObservationRow {
    pub artifact_id: String,
    pub text: String,
    pub source: Option<String>,
    pub created_at: i64,
}

/// A row of the old `entry_cite` table.
#[derive(Debug, Clone)]
pub(crate) struct EntryCiteRow {
    pub src_slug: String,
    pub src_local: String,
    pub dst_ref: String,
    pub rel: String,
    pub origin: String,
    pub created_at: i64,
}

/// A row of the old `sources` table.
#[derive(Debug, Clone)]
pub(crate) struct SourceRow {
    pub id: String,
    pub uri: String,
    pub kind: String,
    pub payload: Option<String>,
    pub ingested_at: i64,
}

/// A row of the old `event_edges` table.
#[derive(Debug, Clone)]
pub(crate) struct EdgeRow {
    pub src_event_id: String,
    pub dst_event_id: Option<String>,
    pub dst_artifact_id: Option<String>,
    pub dst_source_id: Option<String>,
    pub rel: String,
}

/// An in-memory old catalog. A test fills it, then reads it as an [`OldCatalog`] (its `conn`) or
/// writes it to a file ([`OldFixture::snapshot_to_file`]).
///
/// [`OldCatalog`]: crate::librarian::derived::diff::OldCatalog
pub(crate) struct OldFixture {
    pub(crate) conn: Connection,
}

impl OldFixture {
    /// The frozen schema in a new in-memory database, with foreign keys on as the old catalog
    /// had them. No migration runs and no trigger is created.
    pub(crate) fn new() -> OldFixture {
        let conn = Connection::open_in_memory().expect("an in-memory database opens");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("foreign keys are switched on");
        conn.execute_batch(OLD_CATALOG_SCHEMA)
            .expect("the frozen old schema applies");
        OldFixture { conn }
    }

    /// The database written to `dest` as one plain file with no side file (`VACUUM INTO`).
    pub(crate) fn snapshot_to_file(&self, dest: &Path) -> Result<()> {
        self.conn
            .execute("VACUUM INTO ?1", params![dest.to_string_lossy()])
            .with_context(|| format!("VACUUM INTO {}", dest.display()))?;
        Ok(())
    }

    /// The old `artifact::upsert`: a row at the same `abs_path` under another id is deleted
    /// first, then the row is inserted or updated by id (`missing_since` cleared). `slug`,
    /// `missing_since` and `embedded_sha256` are not written on insert.
    pub(crate) fn upsert_artifact(&self, row: &ArtifactRow) -> Result<()> {
        let abs_path = crate::util::fs::RepoPath::from(&row.abs_path);
        self.conn.execute(
            "DELETE FROM artifact WHERE abs_path = ?1 AND id != ?2",
            params![abs_path.as_str(), row.id],
        )?;
        self.conn.execute(
            "INSERT INTO artifact (id, abs_path, kind, status, title, owners, tags,
                topic, time_scope, source, created_at, updated_at, file_mtime, file_sha256, confidence)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
             ON CONFLICT(id) DO UPDATE SET
                abs_path=excluded.abs_path,
                kind=excluded.kind, status=excluded.status,
                title=excluded.title, owners=excluded.owners, tags=excluded.tags,
                topic=excluded.topic, time_scope=excluded.time_scope,
                source=excluded.source, updated_at=excluded.updated_at,
                file_mtime=excluded.file_mtime, file_sha256=excluded.file_sha256,
                confidence=excluded.confidence,
                missing_since=NULL",
            params![
                row.id,
                abs_path.as_str(),
                row.kind,
                row.status,
                row.title,
                serde_json::to_string(&row.owners)?,
                serde_json::to_string(&row.tags)?,
                row.topic,
                row.time_scope,
                row.source,
                row.created_at,
                row.updated_at,
                row.file_mtime,
                row.file_sha256,
                row.confidence,
            ],
        )?;
        Ok(())
    }

    /// The old `artifact::upsert_and_mint_slug`: [`Self::upsert_artifact`], then
    /// [`Self::ensure_slug`].
    pub(crate) fn upsert_artifact_and_mint_slug(&self, row: &ArtifactRow) -> Result<()> {
        self.upsert_artifact(row)?;
        self.ensure_slug(&row.id)?;
        Ok(())
    }

    /// The old `artifact::ensure_slug`: the row's slug, minted and stored when it has none. The
    /// base is the slugified title, else the slugified file stem, else `tracker`, cut to 50
    /// bytes; a taken slug, or one shaped like a 16-hex id, gets `-2`, `-3`, ...
    pub(crate) fn ensure_slug(&self, artifact_id: &str) -> Result<String> {
        let found: Option<(Option<String>, Option<String>, String)> = self
            .conn
            .query_row(
                "SELECT slug, title, abs_path FROM artifact WHERE id = ?1",
                params![artifact_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((slug, title, abs_path)) = found else {
            bail!("ensure_slug: no artifact with id {artifact_id}");
        };
        if let Some(s) = slug {
            return Ok(s);
        }
        let mut base = title.as_deref().map(slugify).unwrap_or_default();
        if base.is_empty() {
            let stem = Path::new(&abs_path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("tracker");
            base = slugify(stem);
        }
        if base.is_empty() {
            base = "tracker".to_owned();
        }
        base = truncate_slug_base(&base, SLUG_BASE_MAX);
        let mut candidate = base.clone();
        let mut n = 2;
        loop {
            let taken = self
                .conn
                .query_row(
                    "SELECT 1 FROM artifact WHERE slug = ?1",
                    params![candidate],
                    |_| Ok(()),
                )
                .optional()?
                .is_some();
            if !taken && !looks_like_artifact_id(&candidate) {
                break;
            }
            candidate = format!("{base}-{n}");
            n += 1;
        }
        self.conn.execute(
            "UPDATE artifact SET slug = ?1 WHERE id = ?2",
            params![candidate, artifact_id],
        )?;
        Ok(candidate)
    }

    /// The artifact row of `id`, as the old `artifact::get` read it.
    pub(crate) fn get_artifact(&self, id: &str) -> Result<Option<ArtifactRow>> {
        self.conn
            .query_row(
                "SELECT id, abs_path, kind, status, title, owners, tags, topic, time_scope, source,
                    created_at, updated_at, file_mtime, file_sha256, confidence
                 FROM artifact WHERE id = ?1",
                params![id],
                |r| {
                    let json = |i: usize| -> rusqlite::Result<Vec<String>> {
                        let text: String = r.get(i)?;
                        serde_json::from_str(&text).map_err(|e| {
                            rusqlite::Error::FromSqlConversionFailure(
                                i,
                                rusqlite::types::Type::Text,
                                Box::new(e),
                            )
                        })
                    };
                    Ok(ArtifactRow {
                        id: r.get(0)?,
                        abs_path: std::path::PathBuf::from(r.get::<_, String>(1)?),
                        kind: r.get(2)?,
                        status: r.get(3)?,
                        title: r.get(4)?,
                        owners: json(5)?,
                        tags: json(6)?,
                        topic: r.get(7)?,
                        time_scope: r.get(8)?,
                        source: r.get(9)?,
                        created_at: r.get(10)?,
                        updated_at: r.get(11)?,
                        file_mtime: r.get(12)?,
                        file_sha256: r.get(13)?,
                        confidence: r.get(14)?,
                    })
                },
            )
            .optional()
            .map_err(Into::into)
    }

    /// The old `augmentation::upsert`: the nine row columns, and on a conflict every column but
    /// `created_at`, with `updated_at` set to now.
    pub(crate) fn upsert_augmentation(&self, row: &AugmentationRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO artifact_augmentation
               (artifact_id, prompt, params, created_at, updated_at,
                params_schema, append_mode, history_cap, entry_collection)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(artifact_id) DO UPDATE SET
               prompt = excluded.prompt,
               params = excluded.params,
               params_schema = excluded.params_schema,
               append_mode = excluded.append_mode,
               history_cap = excluded.history_cap,
               entry_collection = excluded.entry_collection,
               updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')",
            params![
                row.artifact_id,
                row.prompt,
                row.params,
                row.created_at,
                row.updated_at,
                row.params_schema,
                row.append_mode as i64,
                row.history_cap,
                row.entry_collection,
            ],
        )?;
        Ok(())
    }

    /// The augmentation row of `artifact_id`, read as the cutover reads it.
    pub(crate) fn get_augmentation(&self, artifact_id: &str) -> Result<Option<AugmentationRow>> {
        get_by_conn(&self.conn, artifact_id)
    }

    /// The old `events::insert`.
    pub(crate) fn insert_event(&self, ev: &EventRow) -> Result<()> {
        insert_event_with(&self.conn, ev)
    }

    /// The old `links::insert`: `INSERT OR IGNORE`.
    pub(crate) fn insert_link(&self, link: &LinkRow) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO artifact_link (src_id, dst_id, rel, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![link.src_id, link.dst_id, link.rel, link.created_at],
        )?;
        Ok(())
    }

    /// The old `observations::insert`. Returns the new row's id.
    pub(crate) fn insert_observation(&self, obs: &ObservationRow) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO artifact_observation (artifact_id, text, source, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![obs.artifact_id, obs.text, obs.source, obs.created_at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// The old `entry_cite::insert_with`: `INSERT OR IGNORE`. Returns 1 when a row was written,
    /// 0 when one with the same key was there.
    pub(crate) fn insert_entry_cite(&self, row: &EntryCiteRow) -> Result<usize> {
        Ok(self.conn.execute(
            "INSERT OR IGNORE INTO entry_cite
               (src_slug, src_local, dst_ref, rel, origin, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                row.src_slug,
                row.src_local,
                row.dst_ref,
                row.rel,
                row.origin,
                row.created_at
            ],
        )?)
    }

    /// The old `sources::upsert`.
    pub(crate) fn upsert_source(&self, s: &SourceRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO sources (id, uri, kind, payload, ingested_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
                uri=excluded.uri, kind=excluded.kind,
                payload=excluded.payload, ingested_at=excluded.ingested_at",
            params![s.id, s.uri, s.kind, s.payload, s.ingested_at],
        )?;
        Ok(())
    }

    /// The old `event_edges::insert_many`: every `rel` checked first, then `INSERT OR IGNORE`
    /// in one transaction.
    pub(crate) fn insert_event_edges(&self, edges: &[EdgeRow]) -> Result<()> {
        const VALID_RELS: &[&str] = &[
            "parent",
            "mutates",
            "triggered_by",
            "merges_with",
            "resolves",
        ];
        for e in edges {
            if !VALID_RELS.contains(&e.rel.as_str()) {
                bail!("invalid rel {:?}; must be one of {:?}", e.rel, VALID_RELS);
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        for e in edges {
            tx.execute(
                "INSERT OR IGNORE INTO event_edges
                 (src_event_id, dst_event_id, dst_artifact_id, dst_source_id, rel)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    e.src_event_id,
                    e.dst_event_id,
                    e.dst_artifact_id,
                    e.dst_source_id,
                    e.rel
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

/// The old `events::insert_with`, on any connection to an old catalog (a test that holds the file
/// open as a server would).
pub(crate) fn insert_event_with(conn: &Connection, ev: &EventRow) -> Result<()> {
    conn.execute(
        "INSERT INTO events (id, artifact_id, kind, payload, anchor_commit, head_commit, author,
            created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            ev.id,
            ev.artifact_id,
            ev.kind,
            ev.payload,
            ev.anchor_commit,
            ev.head_commit,
            ev.author,
            ev.created_at
        ],
    )?;
    Ok(())
}

/// Lowercase; every run of other characters becomes one `-`; no `-` at either end.
fn slugify(s: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_owned()
}

/// The longest base a minted slug had, before a `-2` suffix.
// cap-class: NOT_A_CAP — bounds a generated slug string in a test fixture; it shortens no returned collection or body
const SLUG_BASE_MAX: usize = 50;

/// `base` cut to `cap` bytes, at a `-` when that keeps at least half of it.
fn truncate_slug_base(base: &str, cap: usize) -> String {
    if base.len() <= cap {
        return base.to_owned();
    }
    let cut = &base[..cap];
    if base.as_bytes().get(cap) == Some(&b'-') {
        return cut.to_owned();
    }
    match cut.rfind('-') {
        Some(i) if i >= cap / 2 => cut[..i].to_owned(),
        _ => cut.to_owned(),
    }
}

/// Sixteen lowercase hex characters: the shape of an old artifact id.
fn looks_like_artifact_id(s: &str) -> bool {
    s.len() == 16
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::cutover::old_rows::{load, AUGMENTATION_COLUMNS};
    use crate::librarian::derived::diff::RootMap;
    use crate::librarian::derived::old_catalog::{connect_old_for_reading, open_old_for_reading};
    use crate::librarian::preview::row::TestArtifactRowBuilder;
    use std::collections::BTreeSet;
    use std::path::PathBuf;

    const ROOT: &str = "/work/proj";

    /// The fixture with one row in every table a reader of an old catalog reads: two documents,
    /// an augmentation, two events joined by a `parent` and a `triggered_by` edge, a source, an
    /// observation, a manual link and a write cite.
    fn filled() -> OldFixture {
        let fx = OldFixture::new();
        for id in ["a", "b"] {
            fx.upsert_artifact_and_mint_slug(
                &TestArtifactRowBuilder::new(id)
                    .with_abs_path(format!("{ROOT}/{id}.md"))
                    .build(),
            )
            .unwrap();
        }
        fx.upsert_augmentation(&AugmentationRow {
            artifact_id: "a".into(),
            prompt: "p".into(),
            params: r#"{"entries":[]}"#.into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            updated_at: "2026-01-01T00:00:00Z".into(),
            params_schema: Some(r#"{"type":"object"}"#.into()),
            append_mode: true,
            history_cap: Some(3),
            entry_collection: Some("entries".into()),
        })
        .unwrap();
        for id in ["e1", "e2"] {
            fx.insert_event(&EventRow {
                id: id.into(),
                artifact_id: "a".into(),
                kind: "note".into(),
                payload: "{}".into(),
                anchor_commit: None,
                head_commit: None,
                author: None,
                created_at: 1,
            })
            .unwrap();
        }
        fx.upsert_source(&SourceRow {
            id: "s1".into(),
            uri: "https://example.test/1".into(),
            kind: "jira".into(),
            payload: None,
            ingested_at: 1,
        })
        .unwrap();
        fx.insert_event_edges(&[
            EdgeRow {
                src_event_id: "e2".into(),
                dst_event_id: Some("e1".into()),
                dst_artifact_id: None,
                dst_source_id: None,
                rel: "parent".into(),
            },
            EdgeRow {
                src_event_id: "e2".into(),
                dst_event_id: None,
                dst_artifact_id: None,
                dst_source_id: Some("s1".into()),
                rel: "triggered_by".into(),
            },
        ])
        .unwrap();
        fx.insert_observation(&ObservationRow {
            artifact_id: "a".into(),
            text: "seen".into(),
            source: None,
            created_at: 1,
        })
        .unwrap();
        fx.insert_link(&LinkRow {
            src_id: "a".into(),
            dst_id: "b".into(),
            rel: "depends_on".into(),
            created_at: 1,
        })
        .unwrap();
        let slug = fx.ensure_slug("a").unwrap();
        fx.insert_entry_cite(&EntryCiteRow {
            src_slug: slug,
            src_local: "R-1".into(),
            dst_ref: "0123456789abcdef".into(),
            rel: "cites".into(),
            origin: "write".into(),
            created_at: 1,
        })
        .unwrap();
        fx
    }

    /// The frozen schema is the shape every reader of an old catalog reads: the diff's check
    /// (`OldCatalog::from_connection`, through `open_old_for_reading` on a file), the cutover's
    /// load (`old_rows::load`, every query it prepares), and the export's narrow check
    /// (`connect_old_for_reading` and the two statements `doctor fix=export_augmentations` runs).
    /// Each reader returns the row the fixture holds for it.
    // mutation: drop `entry_cite` or `artifact_chunk` from the fixture schema (the diff's check
    // fails); drop `entry_collection` from `artifact_augmentation` (the column check and the
    // export's row read fail).
    #[test]
    fn the_frozen_schema_serves_every_reader() {
        let fx = filled();
        let columns: BTreeSet<String> = fx
            .conn
            .prepare("SELECT name FROM pragma_table_info('artifact_augmentation')")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for column in AUGMENTATION_COLUMNS.split(',').map(str::trim) {
            assert!(
                columns.contains(column),
                "`artifact_augmentation` has no column `{column}`"
            );
        }

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("catalog.db");
        fx.snapshot_to_file(&file).unwrap();

        let old = open_old_for_reading(&file).expect("the diff's check accepts the fixture");
        let rows = load(&old, &RootMap::new(PathBuf::from(ROOT))).expect("the cutover loads it");
        assert_eq!(
            rows.documents
                .keys()
                .map(String::as_str)
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(rows.augmentations.len(), 1);
        assert_eq!(rows.events.len(), 2);
        let e2 = rows.events.iter().find(|e| e.id == "e2").unwrap();
        assert_eq!(e2.parent.as_deref(), Some("e1"));
        assert_eq!(e2.source.as_ref().map(|s| s.kind.as_str()), Some("jira"));
        assert_eq!(rows.observations.len(), 1);
        assert_eq!(rows.links.len(), 1);
        assert_eq!(rows.write_cites.len(), 1);

        // The export's two statements, as `doctor::export_augmentation_sidecars` runs them.
        let conn = connect_old_for_reading(&file).unwrap();
        let augmented: Vec<(String, String)> = conn
            .prepare(
                "SELECT a.id, a.abs_path FROM artifact a \
                 JOIN artifact_augmentation g ON g.artifact_id = a.id \
                 WHERE a.missing_since IS NULL \
                 ORDER BY a.abs_path",
            )
            .expect("the export's population query prepares")
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(augmented, [("a".to_owned(), format!("{ROOT}/a.md"))]);
        let row = get_by_conn(&conn, "a").unwrap().expect("the row reads");
        assert_eq!(row.entry_collection.as_deref(), Some("entries"));
        assert!(row.append_mode);
        assert_eq!(row.history_cap, Some(3));
    }

    /// `ensure_slug` mints the old catalog's slug: the slugified title, else the file stem, else
    /// `tracker`, cut to 50 bytes; a taken base gets `-2`; a base shaped like a 16-hex id is
    /// suffixed too; a second call returns the stored slug.
    // mutation: drop the `looks_like_artifact_id` check, start the suffix at 1, drop the
    // `tracker` fallback, change `SLUG_BASE_MAX`, or drop either branch of `truncate_slug_base`.
    #[test]
    fn ensure_slug_mints_the_old_catalogs_slug() {
        let fx = OldFixture::new();
        let add = |id: &str, title: Option<&str>, path: &str| {
            let mut row = TestArtifactRowBuilder::new(id).with_abs_path(path);
            if let Some(t) = title {
                row = row.with_title(t);
            }
            fx.upsert_artifact(&row.build()).unwrap();
            fx.ensure_slug(id).unwrap()
        };
        assert_eq!(add("t", Some("My Plan: A!"), "/r/x.md"), "my-plan-a");
        assert_eq!(add("s", None, "/r/Read_Me.md"), "read-me");
        assert_eq!(add("d", None, "/r/read-me.md"), "read-me-2");
        assert_eq!(
            add("h", None, "/r/0123456789abcdef.md"),
            "0123456789abcdef-2"
        );
        assert_eq!(fx.ensure_slug("t").unwrap(), "my-plan-a");
        assert!(fx.ensure_slug("nobody").is_err());

        // The `tracker` fallback: neither the title nor the stem leaves a character.
        assert_eq!(add("f", Some("!!!"), "/r/___.md"), "tracker");
        // A title that slugifies to nothing falls back to the stem.
        assert_eq!(add("g", Some("?"), "/r/Stem Name.md"), "stem-name");

        // The 50-byte cut (63 bytes here), in its three cases: the cut lands on a `-` (kept as
        // is), inside a word (back to the last `-`), and inside a first word longer than half the
        // budget (a plain cut).
        let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa lambda";
        assert_eq!(
            add("c1", Some(words), "/r/c1.md"),
            "alpha-beta-gamma-delta-epsilon-zeta-eta-theta-iota"
        );
        let mid_word = "alpha beta gamma delta epsilon zeta eta theta iotas kappa";
        assert_eq!(
            add("c2", Some(mid_word), "/r/c2.md"),
            "alpha-beta-gamma-delta-epsilon-zeta-eta-theta"
        );
        let one_word = "x".repeat(60);
        assert_eq!(add("c3", Some(&one_word), "/r/c3.md"), "x".repeat(50));
    }
}
