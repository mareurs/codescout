use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;

use crate::librarian::workspace::WorkspaceConfig;

pub mod artifact;
pub mod augmentation;
pub mod chunk;
pub(crate) mod cite_text;
pub mod commits;
pub(crate) mod dual_write;
pub mod entry_cite;
pub mod event_edges;
pub mod events;
pub mod find;
pub mod gc;
#[cfg(test)]
pub mod graft;
pub mod links;
mod migrate_v6;
pub mod observations;
pub mod sources;
pub mod worktree;

/// `RepoPath` stores its inner string in forward-slash normalized form
/// (see `src/util/fs.rs`). Implementing `ToSql` here keeps `fs.rs`
/// rusqlite-free while still letting every `params![repo_path]` call site
/// pass a `RepoPath` directly — no `.as_str()` boilerplate.
impl rusqlite::ToSql for crate::util::fs::RepoPath {
    fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
        self.as_str().to_sql()
    }
}

pub struct Catalog {
    pub conn: Connection,
    /// The caller's MANAGED roots (`tools::managed_roots`, git root first) for the duration of the
    /// tool call that holds this catalog's lock. Catalog-level writers (`allocate_entry_id`,
    /// `append_entry`, `update_entry`, the sidecar write-through) have no
    /// `ToolContext`, and the write door needs a root to judge "outside" against; a test arms it
    /// (`set_write_roots`, which returns a guard that removes its own arm). Kept as a STACK of arms: the roots in force are the newest live arm's, and a
    /// dropped guard removes ITS OWN entry only, so overlapping or out-of-order arms neither
    /// clear nor resurrect each other's roots. With none live the roots are empty, meaning "no
    /// managed root known": the door then works from the repositories the spelling names.
    /// Interior-mutable (and shared with the guards) so a `&Catalog` can arm it.
    write_roots: ArmedRoots,
}

/// The arms in force, oldest first: `(arm id, roots)`.
type ArmedRoots = std::sync::Arc<parking_lot::Mutex<Vec<(u64, Vec<std::path::PathBuf>)>>>;

/// Removes its own arm from the catalog's write roots when dropped. Returned by
/// `Catalog::set_write_roots`; hold it in a named local (`let _armed = ...`, never `let _ = ...`,
/// which drops at once) for the length of the tool call. It owns a handle on the roots, not a
/// borrow of the catalog, so the caller can keep using the catalog mutably while it lives.
#[cfg(test)]
#[must_use = "the roots are cleared when this is dropped; bind it for the whole call"]
pub(crate) struct WriteRootsArm {
    roots: ArmedRoots,
    id: u64,
}

#[cfg(test)]
impl Drop for WriteRootsArm {
    fn drop(&mut self) {
        self.roots.lock().retain(|(id, _)| *id != self.id);
    }
}

const SCHEMA_SQL: &str = include_str!("schema.sql");

/// Parses the column names declared by `CREATE TABLE [IF NOT EXISTS] <table> ( ... );`
/// in `schema_sql`. Used by the schema-invariant migration test so that every
/// column `SCHEMA_SQL` declares for `table` is checked automatically against
/// every migration path — no hand-maintained column list to fall out of sync.
/// Test-only: gated behind `#[cfg(test)]` so it doesn't count as dead code in
/// the non-test build (its only caller is the test module).
///
/// Grammar assumed (matches this file's schema.sql formatting): one column
/// per line between the opening `(` and a line that is exactly `);`. The
/// first whitespace-delimited token on each line is the column name; lines
/// that are blank, `--` comments, or table-level constraints (PRIMARY,
/// UNIQUE, FOREIGN, CHECK, CONSTRAINT) are skipped.
#[cfg(test)]
fn parse_create_table_columns(schema_sql: &str, table: &str) -> Vec<String> {
    let marker_if_not_exists = format!("CREATE TABLE IF NOT EXISTS {table} (");
    let marker_plain = format!("CREATE TABLE {table} (");
    let start = schema_sql
        .find(&marker_if_not_exists)
        .map(|i| i + marker_if_not_exists.len())
        .or_else(|| {
            schema_sql
                .find(&marker_plain)
                .map(|i| i + marker_plain.len())
        })
        .unwrap_or_else(|| panic!("no CREATE TABLE found for `{table}` in schema_sql"));

    let rest = &schema_sql[start..];
    let end = rest
        .find("\n);")
        .unwrap_or_else(|| panic!("no closing `);` found for CREATE TABLE `{table}`"));
    let body = &rest[..end];

    const TABLE_CONSTRAINT_KEYWORDS: &[&str] =
        &["PRIMARY", "UNIQUE", "FOREIGN", "CHECK", "CONSTRAINT"];

    body.lines()
        .filter_map(|line| {
            let trimmed = line.trim().trim_end_matches(',');
            if trimmed.is_empty() || trimmed.starts_with("--") {
                return None;
            }
            let first = trimmed.split_whitespace().next()?;
            if TABLE_CONSTRAINT_KEYWORDS.contains(&first.to_uppercase().as_str()) {
                return None;
            }
            Some(first.to_string())
        })
        .collect()
}

/// Register sqlite-vec as a global auto-extension. Delegates to the shared,
/// non-feature-gated registration in `crate::sqlite_vec_ext` so there is exactly
/// one `Once` across the librarian catalog and the retrieval stores (registering
/// the same auto-extension twice would run the `vec0` init twice per connection).
fn init_sqlite_vec() {
    crate::sqlite_vec_ext::register();
}
/// Apply `SCHEMA_SQL` and the baseline stamps. The script is all
/// `CREATE ... IF NOT EXISTS`, which on an existing object compiles to a read
/// and takes no write lock; the stamps live in Rust for that reason.
fn apply_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA_SQL).context("applying schema")?;
    stamp_baseline_versions(conn).context("applying schema")
}

const BASELINE_VERSIONS: [i64; 4] = [1, 2, 3, 6];
/// Stamps `apply_migrations_in_txn` writes (v7 and v8 are column-only).
const MIGRATION_VERSIONS: [i64; 8] = [4, 5, 9, 10, 11, 12, 13, 14];

/// Baseline `schema_version` stamps that `schema.sql` used to insert with
/// `INSERT OR IGNORE`. Read first, write only for a missing one.
fn stamp_baseline_versions(conn: &Connection) -> Result<()> {
    for version in BASELINE_VERSIONS {
        if !schema_version_present(conn, version)? {
            conn.execute(
                "INSERT OR IGNORE INTO schema_version (version) VALUES (?1)",
                [version],
            )?;
        }
    }
    Ok(())
}

fn schema_version_present(conn: &Connection, version: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM schema_version WHERE version = ?1)",
        [version],
        |r| r.get(0),
    )?)
}

/// Read-only: true when `apply_migrations_in_txn` and the v6 `add_columns` /
/// `backfill` steps would all do nothing, so `run_migrations` can skip its
/// write transaction. Checks the stamps, every column those blocks add, the
/// tables they create, and that no legacy v6 column is left to backfill.
/// Any miss returns false and the full migration path runs as before.
fn migrations_current(conn: &Connection) -> Result<bool> {
    for v in MIGRATION_VERSIONS {
        if !schema_version_present(conn, v)? {
            return Ok(false);
        }
    }
    const WANTED: &[(&str, &str)] = &[
        ("artifact_augmentation", "render_template"),
        ("artifact_augmentation", "params_schema"),
        ("artifact_augmentation", "append_mode"),
        ("artifact_augmentation", "history_cap"),
        ("artifact_augmentation", "entry_collection"),
        ("artifact_augmentation", "refreshed_at_commit"),
        ("artifact", "slug"),
        ("artifact", "missing_since"),
        ("artifact", "embedded_sha256"),
        ("artifact", "abs_path"),
        ("artifact_chunk", "entry_part"),
        ("artifact_chunk", "entry_parts"),
        ("artifact_chunk", "embedded_input_hash"),
        ("commits", "git_root"),
    ];
    for (table, column) in WANTED {
        if !column_exists(conn, table, column)? {
            return Ok(false);
        }
    }
    // Legacy v6 columns still present: backfill / drop work remains.
    for (table, column) in [
        ("artifact", "repo"),
        ("artifact", "rel_path"),
        ("commits", "repo"),
    ] {
        if column_exists(conn, table, column)? {
            return Ok(false);
        }
    }
    for table in [
        "entry_cite",
        "entry_reservation",
        "catalog_meta",
        "artifact_chunk",
        "artifact_vec_v2",
    ] {
        let present: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?1)",
            [table],
            |r| r.get(0),
        )?;
        if !present {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Idempotent post-baseline migrations. SCHEMA_SQL covers v1-v3 (CREATE TABLE
/// IF NOT EXISTS is naturally idempotent); v4+ uses ALTER TABLE which isn't,
/// so each migration checks for its own preconditions before running.
fn run_migrations(conn: &Connection, ws: Option<&WorkspaceConfig>) -> Result<()> {
    // Atomicity across connections. Each block in `apply_migrations_in_txn` is
    // guarded by `column_exists`, but that check and the following
    // `ALTER TABLE ADD COLUMN` are separate statements. In autocommit mode two
    // connections sharing this database file can both observe a column as
    // missing and both issue the ALTER; the loser fails with "duplicate column
    // name" (bug 33e4ae68 — a guide_hint CI test flake, and a real hazard when
    // two codescout instances open a shared catalog that still needs migration).
    // Running the whole sequence in one write transaction makes the
    // check-then-ALTER atomic; combined with the connection's `busy_timeout`,
    // the second writer blocks on BEGIN IMMEDIATE, then re-checks and no-ops.
    //
    // Read first: `BEGIN IMMEDIATE` takes the write lock even when every block
    // would no-op, so a second opener of an up-to-date catalog queued behind the
    // first. When every stamp, column and table is already present, skip it.
    if migrations_current(conn)? {
        return widen_events_kind_check(conn);
    }
    conn.execute_batch("BEGIN IMMEDIATE")?;
    match apply_migrations_in_txn(conn, ws) {
        Ok(()) => {
            conn.execute_batch("COMMIT")?;
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(e);
        }
    }
    // v9/v10: widen events.kind CHECK to allow 'worktree_fork' and
    // 'worktree_merge'. Table-copy, so it cannot run inside the BEGIN
    // IMMEDIATE above (needs its own foreign_keys=OFF window — see
    // widen_events_kind_check doc comment).
    widen_events_kind_check(conn)
}

/// The v4+ ALTER/backfill sequence run inside the write transaction opened by
/// `run_migrations`. Split out only so the transaction wrapper stays readable;
/// it assumes an open transaction and is not meant to be called directly.
fn apply_migrations_in_txn(conn: &Connection, ws: Option<&WorkspaceConfig>) -> Result<()> {
    // v4: render_template + params_schema columns on artifact_augmentation
    if !column_exists(conn, "artifact_augmentation", "render_template")? {
        conn.execute(
            "ALTER TABLE artifact_augmentation ADD COLUMN render_template TEXT",
            [],
        )?;
    }
    if !column_exists(conn, "artifact_augmentation", "params_schema")? {
        conn.execute(
            "ALTER TABLE artifact_augmentation ADD COLUMN params_schema TEXT",
            [],
        )?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (4)",
        [],
    )?;
    // v5: append_mode + history_cap columns on artifact_augmentation
    if !column_exists(conn, "artifact_augmentation", "append_mode")? {
        conn.execute(
            "ALTER TABLE artifact_augmentation ADD COLUMN append_mode INTEGER NOT NULL DEFAULT 0",
            [],
        )?;
    }
    if !column_exists(conn, "artifact_augmentation", "history_cap")? {
        conn.execute(
            "ALTER TABLE artifact_augmentation ADD COLUMN history_cap INTEGER",
            [],
        )?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (5)",
        [],
    )?;
    // v7: entry_collection column on artifact_augmentation (filterable trackers)
    if !column_exists(conn, "artifact_augmentation", "entry_collection")? {
        conn.execute(
            "ALTER TABLE artifact_augmentation ADD COLUMN entry_collection TEXT",
            [],
        )?;
    }
    // v8: refreshed_at_commit column on artifact_augmentation. No code reads or writes it now;
    // the column stays so an older catalog file migrates to the same table shape.
    if !column_exists(conn, "artifact_augmentation", "refreshed_at_commit")? {
        conn.execute(
            "ALTER TABLE artifact_augmentation ADD COLUMN refreshed_at_commit TEXT",
            [],
        )?;
    }
    // NOTE: the entry_collection block above is ordered before the v6 add/backfill for locality
    // with the other artifact_augmentation column adds. Order is irrelevant — each
    // block is independently guarded (column_exists / catalog_needs_v6_migration),
    // so run_migrations is correct top-to-bottom regardless of version sequence.
    // v9: entry-graph — artifact.slug + entry_cite table (Stage 2, TMR-1/TMR-7).
    if !column_exists(conn, "artifact", "slug")? {
        conn.execute("ALTER TABLE artifact ADD COLUMN slug TEXT", [])?;
    }
    // Note: no WHERE clause — SQLite requires a FK parent key to be covered by a
    // non-partial UNIQUE index (entry_cite.src_slug references artifact(slug) below).
    // NULLs are still treated as distinct by SQLite's UNIQUE index semantics, so this
    // still permits any number of NULL slugs; only non-null duplicates are rejected.
    conn.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS ux_artifact_slug ON artifact(slug)",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS entry_cite (
           src_slug   TEXT NOT NULL REFERENCES artifact(slug) ON DELETE CASCADE,
           src_local  TEXT NOT NULL,
           dst_ref    TEXT NOT NULL,
           rel        TEXT NOT NULL,
           origin     TEXT NOT NULL DEFAULT 'write',
           created_at INTEGER NOT NULL,
           PRIMARY KEY (src_slug, src_local, dst_ref, rel)
         )",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_entry_cite_dst ON entry_cite(dst_ref)",
        [],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (9)",
        [],
    )?;
    // v10: catalog GC lifecycle — missing_since on artifact + catalog_meta kv.
    if !column_exists(conn, "artifact", "missing_since")? {
        conn.execute("ALTER TABLE artifact ADD COLUMN missing_since INTEGER", [])?;
    }
    // v11: embed lifecycle — the content hash at the last SUCCESSFUL embed.
    // NULL on every pre-existing row, which is the correct reading rather than a
    // lossy default: this catalog has no per-artifact embed record, so "was this
    // content ever embedded?" is genuinely unknown for rows written before the
    // column existed. NULL means "not known to be embedded", so the next run
    // with an embedder configured queues them once and stamps the answer.
    // docs/issues/archive/2026-09-02-indexer-stamps-content-seen-before-it-embeds.md
    if !column_exists(conn, "artifact", "embedded_sha256")? {
        conn.execute("ALTER TABLE artifact ADD COLUMN embedded_sha256 TEXT", [])?;
    }
    // Entry-id reservations for ledgers. DELIBERATELY separate from
    // `artifact_augmentation`: a ledger's identity (`entry_prefix` in frontmatter)
    // is committed and portable, while a reservation is transient, local, and
    // re-derivable from the committed body — so binding the two would make a
    // portable declaration depend on a machine-local row. See HY-10.
    conn.execute(
        "CREATE TABLE IF NOT EXISTS entry_reservation (
           artifact_id   TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
           prefix        TEXT NOT NULL,
           max_allocated INTEGER NOT NULL,
           updated_at    TEXT NOT NULL,
           PRIMARY KEY (artifact_id, prefix)
         )",
        [],
    )?;
    conn.execute(
        "CREATE TABLE IF NOT EXISTS catalog_meta (
           key   TEXT PRIMARY KEY,
           value TEXT
         )",
        [],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (10)",
        [],
    )?;
    // v11: chunk-grain artifact embeddings — a chunk side table and a chunk-keyed
    // vec table. (The artifact-keyed v1 `artifact_vec` stayed alive beside it until
    // every writer and the KNN reader had moved over; v13 retires it.)
    //
    // `chunk_id` is an OPAQUE uuid, deliberately not derived from artifact_id:
    // `id = sha256(abs_path)`, so archiving re-keys an artifact, and a derived
    // chunk id would make every archive move an O(chunks) delete-then-insert loop
    // over the vec table, because vec0 rejects `UPDATE ... SET id`.
    conn.execute(
        "CREATE TABLE IF NOT EXISTS artifact_chunk (
           chunk_id     TEXT PRIMARY KEY,
           artifact_id  TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
           chunk_ix     INTEGER NOT NULL,
           start_line   INTEGER NOT NULL,
           end_line     INTEGER NOT NULL,
           entry_token  TEXT,
           entry_part   INTEGER,
           entry_parts  INTEGER,
           content      TEXT NOT NULL,
           content_hash TEXT NOT NULL,
           UNIQUE (artifact_id, chunk_ix)
         )",
        [],
    )?;
    conn.execute(
        "CREATE INDEX IF NOT EXISTS idx_artifact_chunk_artifact
           ON artifact_chunk(artifact_id)",
        [],
    )?;
    conn.execute(
        "CREATE VIRTUAL TABLE IF NOT EXISTS artifact_vec_v2 USING vec0(
           id        TEXT PRIMARY KEY,
           embedding FLOAT[768]
         )",
        [],
    )?;
    // `artifact_vec_v2` is keyed by `chunk_id`, not `artifact_id`, so no trigger
    // on `artifact` can reach it by id. `artifact_chunk`
    // rows vanish silently via the FK cascade above when an artifact is
    // deleted — this trigger is what turns that into a matching vector
    // delete instead of an orphan. Verified (not assumed): SQLite fires
    // `AFTER DELETE` triggers on the child table under an FK cascade delete
    // regardless of `recursive_triggers` (tested both OFF and ON).
    conn.execute(
        "CREATE TRIGGER IF NOT EXISTS artifact_vec_v2_cascade_delete
           AFTER DELETE ON artifact_chunk
         BEGIN
           DELETE FROM artifact_vec_v2 WHERE id = OLD.chunk_id;
         END",
        [],
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (11)",
        [],
    )?;
    // v12: entry_part / entry_parts on artifact_chunk — "you are holding part 3
    // of 7 of this entry". Nullable and unbackfilled on purpose: an existing row
    // reads `NULL` until its artifact is next chunked, and `NULL` is the honest
    // answer for "this index has not been rebuilt since the columns existed".
    // Defaulting them to 1 would have every legacy row claim to be a complete
    // entry, which is the same wrong answer a fragment gives today and would be
    // indistinguishable from a real one.
    if !column_exists(conn, "artifact_chunk", "entry_part")? {
        conn.execute(
            "ALTER TABLE artifact_chunk ADD COLUMN entry_part INTEGER",
            [],
        )?;
    }
    if !column_exists(conn, "artifact_chunk", "entry_parts")? {
        conn.execute(
            "ALTER TABLE artifact_chunk ADD COLUMN entry_parts INTEGER",
            [],
        )?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (12)",
        [],
    )?;
    // v13: retire `artifact_vec` (v1, artifact-keyed). Nothing has written or read
    // it since chunk-grain retrieval moved every writer and the KNN query onto
    // `artifact_vec_v2`; it survived as a table every open re-created and swept,
    // and as a dimension migration that rebuilt a table search never read.
    //
    // TRIGGER FIRST: `artifact_vec_cascade_delete` is declared ON `artifact` and
    // names `artifact_vec` only in its body, so dropping the table does not drop
    // it — left behind, it turns every artifact DELETE into
    // `no such table: main.artifact_vec`.
    //
    // ONE-SHOT, gated on the stamp rather than on the table's existence. The
    // catalog is shared across every codescout binary on the machine, and an
    // older one re-creates an empty `artifact_vec` + trigger from its own
    // schema.sql on its next open (and still issues `DELETE FROM artifact_vec`
    // from its store). Re-dropping on every open would pull the table out from
    // under that process repeatedly; once stamped, a re-created table is empty,
    // unread, and harmless.
    let v13_applied: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM schema_version WHERE version = 13)",
        [],
        |r| r.get(0),
    )?;
    if !v13_applied {
        conn.execute_batch(
            "DROP TRIGGER IF EXISTS artifact_vec_cascade_delete;
             DROP TABLE IF EXISTS artifact_vec;",
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO schema_version (version) VALUES (13)",
            [],
        )?;
    }
    // v14: `artifact_chunk.embedded_input_hash` — a hash of the exact text this chunk's vector
    // was embedded from (artifact title + composed chunk text), written only after the vector
    // landed in the store. The reindex drain skips a chunk whose current input hashes to the
    // stored value, so appending one entry to a 499-chunk ledger embeds that entry rather than
    // all 499. NULL means "not known to be embedded from any input", which is the honest reading
    // for every pre-existing row and queues it once. Nullable and unbackfilled on purpose, for
    // the same reason as v12's columns.
    //
    // It is NOT `content_hash`: that covers the chunk's bytes only, and the embedded text also
    // carries the entry's title (see `replace_chunks`' "reuse key is incomplete").
    if !column_exists(conn, "artifact_chunk", "embedded_input_hash")? {
        conn.execute(
            "ALTER TABLE artifact_chunk ADD COLUMN embedded_input_hash TEXT",
            [],
        )?;
    }
    conn.execute(
        "INSERT OR IGNORE INTO schema_version (version) VALUES (14)",
        [],
    )?;
    // v6: add abs_path/git_root alongside legacy columns, then backfill.
    // drop_legacy_and_stamp is called separately by open_with_workspace after
    // backfill — NOT here, because backfill requires a workspace config and
    // Catalog::open calls this function without one.
    migrate_v6::add_columns(conn)?;
    if let Some(ws) = ws {
        let drop_orphans = std::env::var("LIBRARIAN_MIGRATE_DROP_ORPHANS").as_deref() == Ok("1");
        migrate_v6::backfill(conn, ws, drop_orphans)?;
    }
    Ok(())
}

/// True if the `events` table's `kind` CHECK constraint already allows
/// `'worktree_merge'` (implies `'worktree_fork'` too — see the note below).
/// SQLite records a CHECK constraint's text only in the table's own
/// `CREATE TABLE` statement (`sqlite_master.sql`) — there is no `PRAGMA` to
/// introspect it column-wise the way `column_exists` does for plain
/// columns via `table_info`.
fn events_check_allows_worktree_merge(conn: &Connection) -> Result<bool> {
    let sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='events'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(match sql {
        // `worktree_merge` is always widened in together with `worktree_fork`
        // (see `widen_events_kind_check`'s table-copy CHECK text and
        // SCHEMA_SQL), so checking for `worktree_merge` alone is a sufficient
        // gate: any catalog with it present also has `worktree_fork`.
        Some(s) => s.contains("worktree_merge"),
        // No events table yet: SCHEMA_SQL (already run by the time this is
        // called) creates it fresh with the current (widened) CHECK text, so
        // there is nothing to migrate.
        None => true,
    })
}

/// v9/v10: widen the `events.kind` CHECK constraint to allow `'worktree_fork'`
/// and `'worktree_merge'` (the fork-on-first-write and merge-audit event
/// kinds — see docs/superpowers/specs/2026-07-17-worktree-overlay-design.md
/// §3/§"Merge"). A pre-existing catalog created before this constraint was
/// widened has the old CHECK baked into its `events` table and would reject
/// every `worktree_fork`/`worktree_merge` insert with `CHECK constraint
/// failed`; editing `schema.sql` alone only affects catalogs created from
/// scratch, since `CREATE TABLE IF NOT EXISTS` is a no-op once the table
/// exists.
///
/// SQLite has no `ALTER TABLE ... ALTER COLUMN` for CHECK constraints, so
/// this is a table-copy migration, following the same shape (and FK-pragma
/// caution) as `migrate_v6::drop_legacy_and_stamp`: `DROP TABLE events`
/// under `foreign_keys=ON` would cascade-delete every `event_edges` row
/// referencing it (both `src_event_id` and `dst_event_id` reference
/// `events(id) ON DELETE CASCADE`), so foreign keys are held OFF for the
/// swap and restored after — and, per that same function's note, this must
/// run OUTSIDE any already-open transaction, because `PRAGMA foreign_keys`
/// is a silent no-op inside one.
fn widen_events_kind_check(conn: &Connection) -> Result<()> {
    if events_check_allows_worktree_merge(conn)? {
        return Ok(());
    }
    conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
    let copy = conn.execute_batch(
        r#"
        BEGIN;
        DROP TABLE IF EXISTS events_new;
        CREATE TABLE events_new (
          id            TEXT PRIMARY KEY,
          artifact_id   TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
          kind          TEXT NOT NULL CHECK (kind IN (
                          'note', 'reviewed', 'status_change', 'field_patch',
                          'superseded_by', 'external_signal',
                          'intent', 'verdict', 'worktree_fork', 'worktree_merge'
                        )),
          payload       TEXT NOT NULL,
          anchor_commit TEXT,
          head_commit   TEXT,
          author        TEXT,
          created_at    INTEGER NOT NULL
        );
        INSERT INTO events_new
          SELECT id, artifact_id, kind, payload, anchor_commit, head_commit, author, created_at
          FROM events;
        DROP TABLE events;
        ALTER TABLE events_new RENAME TO events;
        CREATE INDEX idx_events_artifact ON events(artifact_id, created_at DESC);
        CREATE INDEX idx_events_head_commit ON events(head_commit);
        CREATE INDEX idx_events_anchor_commit ON events(anchor_commit);
        CREATE INDEX idx_events_kind ON events(kind);
        COMMIT;
        "#,
    );
    if copy.is_err() {
        // A failed batch leaves the transaction open; close it so the pragma
        // re-enable below is honored (it is ignored inside a transaction).
        let _ = conn.execute_batch("ROLLBACK;");
    }
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    copy?;
    Ok(())
}

fn column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table))?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Set the connection pragmas every catalog open needs: the busy timeout first, then WAL.
fn configure_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
    crate::sqlite_wal::switch_to_wal(conn, std::time::Duration::from_millis(5000))?;
    Ok(())
}

/// Whether `db_path` is a legacy (pre-v6) catalog that still carries the columns
/// `migrate_v6::drop_legacy_and_stamp` removes.
///
/// The decision rests on those columns, not on the version stamp alone: a file a peer opener has
/// just created (empty, or with the schema applied and the stamps not yet written) also reads as
/// version 0, and taking it for a legacy catalog makes every simultaneous opener back it up under
/// the same per-second name.
fn catalog_needs_v6_migration(db_path: &Path) -> Result<bool> {
    if !db_path.exists() {
        return Ok(false);
    }
    let conn = Connection::open(db_path)
        .with_context(|| format!("inspecting {} for v6 migration", db_path.display()))?;
    // A peer may be mid-write on a fresh file; wait for it rather than fail.
    conn.execute_batch("PRAGMA busy_timeout = 5000;")?;
    // schema_version may not exist on a truly fresh DB; default to 0.
    let version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_version",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if version >= 6 {
        return Ok(false);
    }
    // A missing table has no columns, so a fresh file reads as "no legacy columns".
    Ok(column_exists(&conn, "artifact", "repo")?
        || column_exists(&conn, "artifact", "rel_path")?
        || column_exists(&conn, "commits", "repo")?)
}

/// Back the catalog up before the destructive v6 migration.
///
/// Opens its **own** connection because this runs before `open_with_workspace`
/// has one — `catalog_needs_v6_migration`'s connection is already dropped by
/// here. That is also why the window is real rather than guaranteed: the
/// uncheckpointed WAL this has to capture belongs to *another* process sharing
/// the machine's catalog, not to us.
fn backup_db(db_path: &Path) -> Result<()> {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let bak = db_path.with_extension(format!("db.pre-v6-bak.{ts}"));
    let conn = Connection::open(db_path)
        .with_context(|| format!("opening {} to snapshot it", db_path.display()))?;
    snapshot_catalog(&conn, &bak).with_context(|| {
        format!(
            "backing up catalog before v6 migration: {} -> {}",
            db_path.display(),
            bak.display()
        )
    })?;
    tracing::info!("v6 migration backup created at {}", bak.display());
    Ok(())
}

/// Write a consistent snapshot of the catalog to `dest`.
///
/// **Deliberately not `std::fs::copy`.** `Catalog::open` sets
/// `journal_mode = WAL`, so the main `.db` file holds only what has been
/// CHECKPOINTED; everything committed since lives in the `-wal` sidecar, which a
/// single-file copy leaves behind. Measured 2026-09-15 against a WAL catalog in
/// this shape: **51** rows visible to the live connection, **1** row in the copy.
/// The loss is not the vectors, which are rebuilt from the documents, but
/// every artifact, event and augmentation committed since the last checkpoint, and
/// augmentations are not in git.
///
/// **`PRAGMA wal_checkpoint(TRUNCATE)` before a copy is NOT the fix, which is why
/// it is named here rather than left as the obvious thing to try.** It reports
/// `busy = 1` in its result row instead of failing when any other connection holds
/// a read lock, and `catalog.db` is shared by every codescout process on the
/// machine — so busy is the ORDINARY case here, not the edge one (measured: one
/// concurrent reader was enough). Checkpoint-then-copy therefore returns the same
/// stale backup through a call that looks like it succeeded.
///
/// `VACUUM INTO` takes a read transaction and writes a snapshot that includes WAL
/// content, unblocked by concurrent readers — verified 51/51 with a reader holding
/// a transaction open. It refuses to run inside an open transaction, and that error
/// is propagated rather than falling back to a copy **on purpose**: this backup is
/// the only thing between an operator and destroyed vectors, so the caller must not
/// proceed on a backup that cannot restore.
///
/// It serves `backup_db` and the doctor tests' `tools::testfixture::old_catalog_seeded` until
/// `catalog/` is deleted; the reader of an old catalog file (`derived::old_catalog`) holds its own
/// copy.
pub(crate) fn snapshot_catalog(conn: &Connection, dest: &Path) -> Result<()> {
    conn.execute("VACUUM INTO ?1", rusqlite::params![dest.to_string_lossy()])
        .with_context(|| {
            format!(
                "VACUUM INTO {} — a WAL-mode catalog cannot be backed up by copying \
                 the .db file alone; if this failed because a transaction is open, the \
                 rebuild is refused rather than run against a backup that cannot restore",
                dest.display()
            )
        })?;
    Ok(())
}

impl Catalog {
    fn from_conn(conn: Connection) -> Self {
        Self {
            conn,
            write_roots: std::sync::Arc::new(parking_lot::Mutex::new(Vec::new())),
        }
    }

    /// Arm the managed roots for the tool call that holds this catalog's lock (see the field). The
    /// returned guard removes this arm, and only this arm, when dropped.
    #[cfg(test)]
    pub(crate) fn set_write_roots(&self, roots: Vec<std::path::PathBuf>) -> WriteRootsArm {
        static NEXT_ARM: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT_ARM.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.write_roots.lock().push((id, roots));
        WriteRootsArm {
            roots: std::sync::Arc::clone(&self.write_roots),
            id,
        }
    }

    /// The managed roots of the newest live arm; empty when none is armed.
    pub(crate) fn write_roots(&self) -> Vec<std::path::PathBuf> {
        self.write_roots
            .lock()
            .last()
            .map(|(_, roots)| roots.clone())
            .unwrap_or_default()
    }

    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating catalog dir {}", parent.display()))?;
        }
        init_sqlite_vec();
        let conn =
            Connection::open(db_path).with_context(|| format!("opening {}", db_path.display()))?;
        // Cross-process writers (separate codescout server instances sharing one
        // catalog file) block and retry instead of failing immediately.
        configure_connection(&conn)?;
        apply_schema(&conn)?;
        run_migrations(&conn, None).context("running migrations")?;
        Ok(Self::from_conn(conn))
    }

    pub fn open_in_memory() -> Result<Self> {
        init_sqlite_vec();
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        apply_schema(&conn)?;
        run_migrations(&conn, None).context("running migrations")?;
        Ok(Self::from_conn(conn))
    }

    pub fn open_with_workspace(db_path: &Path, ws: &WorkspaceConfig) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating catalog dir {}", parent.display()))?;
        }
        let needs_v6 = catalog_needs_v6_migration(db_path)?;
        if needs_v6 {
            backup_db(db_path)?;
        }
        init_sqlite_vec();
        let conn =
            Connection::open(db_path).with_context(|| format!("opening {}", db_path.display()))?;
        // Cross-process writers (separate codescout server instances sharing one
        // catalog file) block and retry instead of failing immediately.
        configure_connection(&conn)?;
        apply_schema(&conn)?;
        run_migrations(&conn, Some(ws)).context("running migrations")?;
        if needs_v6 {
            migrate_v6::drop_legacy_and_stamp(&conn).context("dropping legacy columns")?;
        }
        Ok(Self::from_conn(conn))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_in_memory_and_applies_schema() {
        let cat = Catalog::open_in_memory().unwrap();
        let tables: Vec<String> = cat
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(tables.iter().any(|t| t == "artifact"));
        assert!(tables.iter().any(|t| t == "artifact_link"));
        assert!(tables.iter().any(|t| t == "artifact_observation"));
    }

    #[test]
    fn schema_has_timemachine_tables() {
        let cat = Catalog::open_in_memory().unwrap();
        let names: Vec<String> = cat
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        for t in ["events", "commits", "sources", "event_edges"] {
            assert!(
                names.iter().any(|n| n == t),
                "missing table {t}: {:?}",
                names
            );
        }
        let v: i64 = cat
            .conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 14);
    }

    #[test]
    fn migration_v4_adds_render_template_and_params_schema_columns() {
        let cat = Catalog::open_in_memory().unwrap();
        assert!(column_exists(&cat.conn, "artifact_augmentation", "render_template").unwrap());
        assert!(column_exists(&cat.conn, "artifact_augmentation", "params_schema").unwrap());
    }

    #[test]
    fn migration_v5_adds_append_mode_and_history_cap_columns() {
        let cat = Catalog::open_in_memory().unwrap();
        assert!(column_exists(&cat.conn, "artifact_augmentation", "append_mode").unwrap());
        assert!(column_exists(&cat.conn, "artifact_augmentation", "history_cap").unwrap());
    }
    #[test]
    fn migration_adds_abs_path_and_git_root_columns() {
        let cat = Catalog::open_in_memory().unwrap();
        assert!(column_exists(&cat.conn, "artifact", "abs_path").unwrap());
        assert!(column_exists(&cat.conn, "commits", "git_root").unwrap());
    }

    #[test]
    fn migrations_are_idempotent() {
        // Open twice on the same on-disk DB; second open must not error.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");
        let _ = Catalog::open(&path).unwrap();
        let _ = Catalog::open(&path).unwrap();
        let cat = Catalog::open(&path).unwrap();
        let v: i64 = cat
            .conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 14);
    }

    #[test]
    fn v10_adds_missing_since_and_catalog_meta() {
        let dir = tempfile::tempdir().unwrap();
        let cat = Catalog::open(&dir.path().join("c.db")).unwrap();
        // missing_since column exists and defaults NULL
        assert!(column_exists(&cat.conn, "artifact", "missing_since").unwrap());
        // catalog_meta table exists and is writable
        cat.conn
            .execute("INSERT INTO catalog_meta(key, value) VALUES ('k','v')", [])
            .unwrap();
        let v: String = cat
            .conn
            .query_row("SELECT value FROM catalog_meta WHERE key='k'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(v, "v");
        let ver: i64 = cat
            .conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert!(ver >= 10);
    }
    #[test]
    fn v11_creates_the_chunk_table_and_stamps_the_version() {
        let cat = Catalog::open_in_memory().unwrap();
        let v: i64 = cat
            .conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 14);
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_chunk", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
        // artifact_vec_v2 is the other half of v11's deliverable — dropping its
        // CREATE VIRTUAL TABLE left every other test green (Task 4 review Finding 1).
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn v11_is_idempotent() {
        let cat = Catalog::open_in_memory().unwrap();
        apply_migrations_in_txn(&cat.conn, None).unwrap();
        let v: i64 = cat
            .conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 14, "re-running must not advance or duplicate");
    }

    /// v12 adds `entry_part` / `entry_parts` to `artifact_chunk`.
    ///
    /// Both halves are checked because they fail differently and only one is
    /// visible from the version number. A missing column is a hard SQL error at
    /// the next read; a missing *stamp* is silent, and re-running the ALTER on a
    /// database that already has the column is a "duplicate column name" failure
    /// — which is exactly what `column_exists` guards and what a second
    /// `apply_migrations_in_txn` here exercises.
    ///
    /// LOAD-BEARING: the columns are asserted NULLABLE by inserting nothing and
    /// reading them back. A `NOT NULL DEFAULT 1` would make every row indexed
    /// before v12 claim to be a complete one-chunk entry — the same wrong answer
    /// a fragment gives, and indistinguishable from a real one.
    #[test]
    fn v12_adds_nullable_entry_part_columns_and_is_idempotent() {
        let cat = Catalog::open_in_memory().unwrap();
        for col in ["entry_part", "entry_parts"] {
            assert!(
                column_exists(&cat.conn, "artifact_chunk", col).unwrap(),
                "v12 must add {col}"
            );
        }
        // Re-running must not fail on "duplicate column name" and must not
        // advance the stamp.
        apply_migrations_in_txn(&cat.conn, None).unwrap();
        let v: i64 = cat
            .conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 14);

        // Nullable, and NULL is the value a pre-v12 row carries.
        {
            use crate::librarian::catalog::artifact;
            use crate::librarian::preview::row::TestArtifactRowBuilder;
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new("a")
                    .with_abs_path("/test/a.md")
                    .with_kind("tracker")
                    .with_status("active")
                    .with_file_sha256("x")
                    .build(),
            )
            .unwrap();
        }
        cat.conn
            .execute(
                "INSERT INTO artifact_chunk \
                 (chunk_id, artifact_id, chunk_ix, start_line, end_line, content, content_hash) \
                 VALUES ('c1', 'a', 0, 1, 2, 'x', 'h')",
                [],
            )
            .unwrap();
        let (p, n): (Option<i64>, Option<i64>) = cat
            .conn
            .query_row(
                "SELECT entry_part, entry_parts FROM artifact_chunk WHERE chunk_id = 'c1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(
            (p, n),
            (None, None),
            "a row written without them must read back NULL, not a fabricated 1-of-1"
        );
    }

    /// v14 adds `artifact_chunk.embedded_input_hash`, nullable, and re-running must not fail on
    /// "duplicate column name".
    ///
    /// LOAD-BEARING: NULL, not a default. The reindex drain skips a chunk whose marker equals its
    /// current input, so a row written before v14 must read as "not known to be embedded" and be
    /// embedded once. A NOT NULL column would also refuse every insert that does not name it,
    /// which `replace_chunks` does not.
    #[test]
    fn v14_adds_a_nullable_embedded_input_hash_and_is_idempotent() {
        let cat = Catalog::open_in_memory().unwrap();
        assert!(
            column_exists(&cat.conn, "artifact_chunk", "embedded_input_hash").unwrap(),
            "v14 must add embedded_input_hash"
        );
        apply_migrations_in_txn(&cat.conn, None).unwrap();
        assert!(
            migrations_current(&cat.conn).unwrap(),
            "the up-to-date check must agree that v14 is applied, or every open pays a write txn"
        );

        {
            use crate::librarian::catalog::artifact;
            use crate::librarian::preview::row::TestArtifactRowBuilder;
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new("a")
                    .with_abs_path("/test/a.md")
                    .with_kind("tracker")
                    .with_status("active")
                    .with_file_sha256("x")
                    .build(),
            )
            .unwrap();
        }
        cat.conn
            .execute(
                "INSERT INTO artifact_chunk \
                 (chunk_id, artifact_id, chunk_ix, start_line, end_line, content, content_hash) \
                 VALUES ('c1', 'a', 0, 1, 2, 'x', 'h')",
                [],
            )
            .unwrap();
        let marker: Option<String> = cat
            .conn
            .query_row(
                "SELECT embedded_input_hash FROM artifact_chunk WHERE chunk_id = 'c1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(marker, None, "a row written without it reads NULL");
    }

    fn sqlite_master_has(conn: &Connection, kind: &str, name: &str) -> bool {
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = ?1 AND name = ?2)",
            rusqlite::params![kind, name],
            |r| r.get(0),
        )
        .unwrap()
    }

    /// Put back what a pre-v13 catalog (or an older binary's schema.sql) leaves:
    /// the v1 table, its trigger on `artifact`, and a row in it.
    fn recreate_v1_vec_table(conn: &Connection) {
        conn.execute_batch(
            "CREATE VIRTUAL TABLE artifact_vec USING vec0(id TEXT PRIMARY KEY, embedding FLOAT[4]);
             CREATE TRIGGER artifact_vec_cascade_delete AFTER DELETE ON artifact
             BEGIN DELETE FROM artifact_vec WHERE id = OLD.id; END;",
        )
        .unwrap();
        let blob: Vec<u8> = [0.5f32; 4].iter().flat_map(|f| f.to_le_bytes()).collect();
        conn.execute(
            "INSERT INTO artifact_vec (id, embedding) VALUES ('stale', ?1)",
            [blob],
        )
        .unwrap();
    }

    /// v13 drops the retired v1 table AND its trigger from a catalog that has them.
    ///
    /// LOAD-BEARING: the artifact DELETE at the end. The trigger is declared ON
    /// `artifact`, so dropping only the table leaves it behind, and the absence
    /// assertions on the table alone stay green while every artifact delete fails
    /// with "no such table".
    #[test]
    fn v13_drops_the_v1_vec_table_and_its_trigger_from_a_pre_v13_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.db");
        {
            let cat = Catalog::open(&path).unwrap();
            recreate_v1_vec_table(&cat.conn);
            cat.conn
                .execute("DELETE FROM schema_version WHERE version = 13", [])
                .unwrap();
        }

        let cat = Catalog::open(&path).unwrap();
        assert!(
            !sqlite_master_has(&cat.conn, "table", "artifact_vec"),
            "v13 must drop artifact_vec"
        );
        assert!(
            !sqlite_master_has(&cat.conn, "trigger", "artifact_vec_cascade_delete"),
            "v13 must drop the trigger, which dropping the table does not"
        );
        let v: i64 = cat
            .conn
            .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 14);

        {
            use crate::librarian::catalog::artifact;
            use crate::librarian::preview::row::TestArtifactRowBuilder;
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new("a")
                    .with_abs_path("/test/a.md")
                    .with_kind("tracker")
                    .with_status("active")
                    .with_file_sha256("x")
                    .build(),
            )
            .unwrap();
        }
        cat.conn
            .execute("DELETE FROM artifact WHERE id = 'a'", [])
            .expect("an artifact DELETE must not hit a dangling v1 trigger");
    }

    /// A catalog stays free of the v1 table across reopens, not just on the open
    /// that ran v13.
    ///
    /// A single open cannot see a declaration left in schema.sql: SCHEMA_SQL
    /// creates the table and v13 drops it again moments later in the same open.
    /// Only the SECOND open, where the stamp skips the drop, would keep it.
    #[test]
    fn v13_stays_dropped_across_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.db");
        drop(Catalog::open(&path).unwrap());
        let cat = Catalog::open(&path).unwrap();
        assert!(
            !sqlite_master_has(&cat.conn, "table", "artifact_vec"),
            "a reopened catalog must not re-create artifact_vec"
        );
        assert!(!sqlite_master_has(
            &cat.conn,
            "trigger",
            "artifact_vec_cascade_delete"
        ));
    }

    /// v13 is one-shot: once stamped, a v1 table that an OLDER binary re-created
    /// from its own schema.sql is left alone.
    ///
    /// The catalog is shared by every codescout binary on the machine, and an
    /// older one still issues `DELETE FROM artifact_vec` from its store. Dropping
    /// on every open would pull the table out from under that process each time a
    /// newer binary opened the catalog; the re-created table is empty and unread.
    #[test]
    fn v13_is_one_shot_so_a_table_an_older_binary_recreated_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.db");
        {
            let cat = Catalog::open(&path).unwrap();
            recreate_v1_vec_table(&cat.conn);
        }
        let cat = Catalog::open(&path).unwrap();
        assert!(
            sqlite_master_has(&cat.conn, "table", "artifact_vec"),
            "a stamped catalog must not re-run the v13 drop"
        );
        assert!(sqlite_master_has(
            &cat.conn,
            "trigger",
            "artifact_vec_cascade_delete"
        ));
    }

    #[test]
    fn deleting_an_artifact_cascades_its_chunk_rows() {
        use crate::librarian::catalog::artifact;
        use crate::librarian::preview::row::TestArtifactRowBuilder;

        fn art(id: &str, kind: &str, status: &str) -> crate::librarian::preview::row::ArtifactRow {
            TestArtifactRowBuilder::new(id)
                .with_abs_path(format!("/test/{id}.md"))
                .with_kind(kind)
                .with_status(status)
                .with_file_sha256("x")
                .build()
        }

        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(&cat, &art("a", "spec", "active")).unwrap();
        cat.conn
            .execute(
                "INSERT INTO artifact_chunk
                   (chunk_id, artifact_id, chunk_ix, start_line, end_line, entry_token, content, content_hash)
                 VALUES ('c1','a',0,1,9,NULL,'body','h')",
                [],
            )
            .unwrap();
        cat.conn
            .execute("DELETE FROM artifact WHERE id='a'", [])
            .unwrap();
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_chunk", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "FK cascade must remove the chunk rows");
    }
    #[test]
    fn artifact_chunk_rejects_a_duplicate_chunk_ix_for_the_same_artifact() {
        // UNIQUE (artifact_id, chunk_ix) is what makes chunk_ix a stable
        // per-artifact ordinal — Task 5's replace_chunks (id preservation) and
        // Task 11's backfill both rest on it. Dropping the UNIQUE clause left
        // every other v11 test green (Task 4 review Finding 2).
        use crate::librarian::catalog::artifact;
        use crate::librarian::preview::row::TestArtifactRowBuilder;

        fn art(id: &str, kind: &str, status: &str) -> crate::librarian::preview::row::ArtifactRow {
            TestArtifactRowBuilder::new(id)
                .with_abs_path(format!("/test/{id}.md"))
                .with_kind(kind)
                .with_status(status)
                .with_file_sha256("x")
                .build()
        }

        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(&cat, &art("a", "spec", "active")).unwrap();
        cat.conn
            .execute(
                "INSERT INTO artifact_chunk
                   (chunk_id, artifact_id, chunk_ix, start_line, end_line, entry_token, content, content_hash)
                 VALUES ('c1','a',0,1,9,NULL,'body','h')",
                [],
            )
            .unwrap();
        let err = cat
            .conn
            .execute(
                "INSERT INTO artifact_chunk
                   (chunk_id, artifact_id, chunk_ix, start_line, end_line, entry_token, content, content_hash)
                 VALUES ('c2','a',0,10,19,NULL,'body2','h2')",
                [],
            )
            .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("UNIQUE") || msg.contains("unique"),
            "expected a UNIQUE constraint violation, got: {msg}"
        );
    }

    #[test]
    fn deleting_an_artifact_cascades_its_vec_v2_row_via_the_chunk_trigger() {
        // artifact_vec_v2 is keyed by chunk_id, so neither the existing
        // artifact_vec_cascade_delete trigger (keyed on artifact.id) nor the
        // startup orphan sweep reaches it. artifact_vec_v2_cascade_delete
        // (AFTER DELETE ON artifact_chunk) is what turns the FK-cascaded
        // artifact_chunk deletion into a matching vector delete instead of an
        // orphan (Task 4 review Finding 3) — this is what distinguishes a
        // live trigger from a decorative one.
        use crate::librarian::catalog::artifact;
        use crate::librarian::preview::row::TestArtifactRowBuilder;

        fn art(id: &str, kind: &str, status: &str) -> crate::librarian::preview::row::ArtifactRow {
            TestArtifactRowBuilder::new(id)
                .with_abs_path(format!("/test/{id}.md"))
                .with_kind(kind)
                .with_status(status)
                .with_file_sha256("x")
                .build()
        }

        let cat = Catalog::open_in_memory().unwrap();
        artifact::upsert(&cat, &art("a", "spec", "active")).unwrap();
        cat.conn
            .execute(
                "INSERT INTO artifact_chunk
                   (chunk_id, artifact_id, chunk_ix, start_line, end_line, entry_token, content, content_hash)
                 VALUES ('c1','a',0,1,9,NULL,'body','h')",
                [],
            )
            .unwrap();
        cat.conn
            .execute(
                "INSERT INTO artifact_vec_v2 (id, embedding) VALUES ('c1', ?1)",
                [vec![0u8; 768 * 4]],
            )
            .unwrap();
        cat.conn
            .execute("DELETE FROM artifact WHERE id='a'", [])
            .unwrap();
        let n: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact_vec_v2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            n, 0,
            "artifact_vec_v2_cascade_delete must remove the vec row"
        );
    }

    #[test]
    fn widen_events_kind_check_migrates_pre_existing_catalog_and_preserves_data() {
        // Regression: a catalog created before the events.kind CHECK constraint
        // was widened to allow 'worktree_fork' and 'worktree_merge' has the OLD
        // constraint baked into its on-disk `events` table forever — editing
        // schema.sql alone only affects catalogs created from scratch
        // (`CREATE TABLE IF NOT EXISTS` is a no-op once the table exists). Seed
        // exactly that pre-existing shape, with a pre-existing event + an
        // event_edges row referencing it, then confirm: (a) the migration
        // widens the CHECK so both a worktree_fork AND a worktree_merge event
        // can be inserted, (b) the pre-existing event and edge survive
        // (foreign_keys=OFF during the table-copy must not cascade-delete
        // them), (c) a second open is idempotent.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                    r#"
                    CREATE TABLE artifact (
                        id TEXT PRIMARY KEY, abs_path TEXT NOT NULL UNIQUE, kind TEXT NOT NULL,
                        status TEXT NOT NULL, title TEXT, owners TEXT NOT NULL DEFAULT '[]',
                        tags TEXT NOT NULL DEFAULT '[]', topic TEXT, time_scope TEXT, source TEXT,
                        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
                        file_mtime INTEGER NOT NULL, file_sha256 TEXT NOT NULL,
                        confidence REAL NOT NULL DEFAULT 1.0
                    );
                    CREATE TABLE events (
                        id            TEXT PRIMARY KEY,
                        artifact_id   TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
                        kind          TEXT NOT NULL CHECK (kind IN (
                                        'note', 'reviewed', 'status_change', 'field_patch',
                                        'superseded_by', 'external_signal',
                                        'intent', 'verdict'
                                      )),
                        payload       TEXT NOT NULL,
                        anchor_commit TEXT,
                        head_commit   TEXT,
                        author        TEXT,
                        created_at    INTEGER NOT NULL
                    );
                    CREATE TABLE event_edges (
                        id              INTEGER PRIMARY KEY AUTOINCREMENT,
                        src_event_id    TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE,
                        dst_event_id    TEXT REFERENCES events(id) ON DELETE CASCADE,
                        dst_artifact_id TEXT REFERENCES artifact(id) ON DELETE CASCADE,
                        dst_source_id   TEXT,
                        rel             TEXT NOT NULL
                    );
                    CREATE TABLE schema_version (version INTEGER PRIMARY KEY);
                    INSERT OR IGNORE INTO schema_version (version) VALUES (6);

                    INSERT INTO artifact(id, abs_path, kind, status, created_at, updated_at, file_mtime, file_sha256)
                      VALUES ('a1', '/test/a1.md', 'tracker', 'active', 0, 0, 0, 'sha');
                    INSERT INTO events(id, artifact_id, kind, payload, created_at)
                      VALUES ('e1', 'a1', 'note', '{}', 0);
                    INSERT INTO event_edges(src_event_id, rel) VALUES ('e1', 'parent');
                    "#,
                )
                .unwrap();
        }

        // Open via the real entry point, which runs widen_events_kind_check as
        // part of run_migrations.
        let cat = Catalog::open(&path).unwrap();

        // (a) the CHECK is now widened for both worktree event kinds.
        cat.conn
                .execute(
                    "INSERT INTO events(id, artifact_id, kind, payload, created_at) VALUES ('e2', 'a1', 'worktree_fork', '{}', 1)",
                    [],
                )
                .expect("events.kind CHECK must now allow 'worktree_fork'");
        cat.conn
                .execute(
                    "INSERT INTO events(id, artifact_id, kind, payload, created_at) VALUES ('e3', 'a1', 'worktree_merge', '{}', 2)",
                    [],
                )
                .expect("events.kind CHECK must now allow 'worktree_merge'");

        // (b) pre-existing event + edge survived the table-copy.
        let ev_count: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM events WHERE id='e1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            ev_count, 1,
            "pre-existing event must survive the CHECK-widening migration"
        );
        let edge_count: i64 = cat
            .conn
            .query_row(
                "SELECT COUNT(*) FROM event_edges WHERE src_event_id='e1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            edge_count, 1,
            "event_edges referencing the pre-existing event must survive the swap"
        );

        // (c) idempotent: re-opening (which re-runs widen_events_kind_check) must not error.
        drop(cat);
        let cat2 = Catalog::open(&path).unwrap();
        let ev_count2: i64 = cat2
            .conn
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ev_count2, 3, "second open must not duplicate or lose rows");
    }
    #[test]
    fn widen_events_kind_check_migrates_catalog_that_already_allows_worktree_fork_but_not_worktree_merge(
    ) {
        // Discriminating regression for `events_check_allows_worktree_merge`.
        // The guard MUST test for `'worktree_merge'` specifically. The sibling
        // test above (`..._migrates_pre_existing_catalog_and_preserves_data`)
        // only seeds a catalog whose CHECK has NEITHER worktree kind, so a
        // mutation reverting the guard to `contains("worktree_fork")` would
        // still pass it (both guards agree "needs migration" when fork is
        // absent too) — it does not discriminate the correct guard from the
        // buggy one.
        //
        // This test seeds the intermediate Task-4-era shape instead: CHECK
        // already lists 'worktree_fork' (added when forking landed) but not
        // yet 'worktree_merge' (added later, for this merge feature) — exactly
        // where the two guards diverge. The correct guard (checks for
        // 'worktree_merge') reports "still needs migration" and widens the
        // CHECK; the buggy guard (checks for 'worktree_fork') would report
        // "already migrated", skip the widen, and leave 'worktree_merge'
        // inserts rejected by the stale CHECK constraint.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                    r#"
                    CREATE TABLE artifact (
                        id TEXT PRIMARY KEY, abs_path TEXT NOT NULL UNIQUE, kind TEXT NOT NULL,
                        status TEXT NOT NULL, title TEXT, owners TEXT NOT NULL DEFAULT '[]',
                        tags TEXT NOT NULL DEFAULT '[]', topic TEXT, time_scope TEXT, source TEXT,
                        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL,
                        file_mtime INTEGER NOT NULL, file_sha256 TEXT NOT NULL,
                        confidence REAL NOT NULL DEFAULT 1.0
                    );
                    CREATE TABLE events (
                        id            TEXT PRIMARY KEY,
                        artifact_id   TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
                        kind          TEXT NOT NULL CHECK (kind IN (
                                        'note', 'reviewed', 'status_change', 'field_patch',
                                        'superseded_by', 'external_signal',
                                        'intent', 'verdict', 'worktree_fork'
                                      )),
                        payload       TEXT NOT NULL,
                        anchor_commit TEXT,
                        head_commit   TEXT,
                        author        TEXT,
                        created_at    INTEGER NOT NULL
                    );
                    CREATE TABLE event_edges (
                        id              INTEGER PRIMARY KEY AUTOINCREMENT,
                        src_event_id    TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE,
                        dst_event_id    TEXT REFERENCES events(id) ON DELETE CASCADE,
                        dst_artifact_id TEXT REFERENCES artifact(id) ON DELETE CASCADE,
                        dst_source_id   TEXT,
                        rel             TEXT NOT NULL
                    );
                    CREATE TABLE schema_version (version INTEGER PRIMARY KEY);
                    INSERT OR IGNORE INTO schema_version (version) VALUES (6);

                    INSERT INTO artifact(id, abs_path, kind, status, created_at, updated_at, file_mtime, file_sha256)
                      VALUES ('a1', '/test/a1.md', 'tracker', 'active', 0, 0, 0, 'sha');
                    INSERT INTO events(id, artifact_id, kind, payload, created_at)
                      VALUES ('e1', 'a1', 'worktree_fork', '{}', 0);
                    "#,
                )
                .unwrap();
        }

        // Open via the real entry point, which runs widen_events_kind_check as
        // part of run_migrations.
        let cat = Catalog::open(&path).unwrap();

        cat.conn
            .execute(
                "INSERT INTO events(id, artifact_id, kind, payload, created_at) VALUES ('e2', 'a1', 'worktree_merge', '{}', 1)",
                [],
            )
            .expect(
                "events.kind CHECK must allow 'worktree_merge' even when the catalog already \
                 allowed 'worktree_fork' before open — the guard must key off \
                 'worktree_merge' specifically, not 'worktree_fork'",
            );
    }

    #[test]
    fn run_migrations_is_safe_under_concurrent_connections() {
        // Reproduces bug 33e4ae68 (guide_hint CI flake) at its true root: the
        // check-then-ALTER blocks in run_migrations are not atomic, so two
        // connections opening the SAME catalog file can both observe a v4+
        // column as missing and both issue `ALTER TABLE ... ADD COLUMN`; the
        // loser fails with "duplicate column name". Also a real production
        // hazard when two codescout instances open a shared catalog that still
        // needs migration.
        use std::sync::{Arc, Barrier};

        // schema.sql references the `vec0` virtual table, so the sqlite-vec
        // auto-extension must be registered before any connection is opened
        // (Catalog::open does this internally; we call run_migrations directly).
        init_sqlite_vec();

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");

        // Seed ONLY the v3 baseline (SCHEMA_SQL) — no migrations yet — so every
        // connection below must attempt the v4+ ALTERs and can collide on them.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;")
                .unwrap();
            conn.execute_batch(SCHEMA_SQL).unwrap();
        }

        let n = 16;
        let barrier = Arc::new(Barrier::new(n));
        let handles: Vec<_> = (0..n)
            .map(|_| {
                let path = path.clone();
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    let conn = Connection::open(&path).unwrap();
                    conn.execute_batch("PRAGMA busy_timeout = 5000;").unwrap();
                    // Release all threads into run_migrations simultaneously to
                    // maximise overlap on the check-then-ALTER window.
                    barrier.wait();
                    run_migrations(&conn, None)
                })
            })
            .collect();

        for h in handles {
            h.join().unwrap().expect(
                "run_migrations must be safe under concurrent connections sharing a catalog",
            );
        }
    }

    #[test]
    fn schema_has_augmentation_table() {
        let cat = Catalog::open_in_memory().unwrap();
        let tables: Vec<String> = cat
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(
            tables.iter().any(|t| t == "artifact_augmentation"),
            "expected artifact_augmentation table, got: {tables:?}"
        );
    }
    #[test]
    fn migration_v9_adds_slug_column_and_entry_cite_table() {
        let cat = Catalog::open_in_memory().unwrap();
        assert!(column_exists(&cat.conn, "artifact", "slug").unwrap());
        let has_entry_cite: bool = cat
            .conn
            .query_row(
                "SELECT 1 FROM sqlite_master WHERE type='table' AND name='entry_cite'",
                [],
                |_| Ok(true),
            )
            .unwrap_or(false);
        assert!(has_entry_cite, "entry_cite table must exist");
    }

    #[test]
    fn parse_create_table_columns_extracts_artifact_columns() {
        let cols = parse_create_table_columns(SCHEMA_SQL, "artifact");
        assert_eq!(
                cols,
                vec![
                    "id",
                    "abs_path",
                    "kind",
                    "status",
                    "title",
                    "owners",
                    "tags",
                    "topic",
                    "time_scope",
                    "source",
                    "created_at",
                    "updated_at",
                    "file_mtime",
                    "file_sha256",
                    "confidence",
                    "slug",
                    "missing_since",
                    "embedded_sha256",
                    ],
                    "parse_create_table_columns must return every artifact column schema.sql declares, in order"
            );
    }

    /// Opening an already-initialised catalog must not need the write lock.
    ///
    /// Deterministic form of "two concurrent opens": a third connection holds
    /// `BEGIN IMMEDIATE` (the single write lock) for the whole race and only
    /// releases it after both openers have returned. Anything in `open` that
    /// writes, or even takes the write lock, queues behind it for the full
    /// `busy_timeout` (5 s) and then fails with "database is locked"; an open
    /// that only reads succeeds. Pass/fail does not depend on scheduling or
    /// on how long a commit takes.
    /// docs/issues/2026-10-24-catalog-open-takes-the-write-lock-and-fsyncs-trigger-ddl-on-every-open.md
    #[test]
    fn open_of_an_initialised_catalog_takes_no_write_lock() {
        use std::sync::{Arc, Barrier};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");
        drop(Catalog::open(&path).unwrap());

        // Holder: take and keep the write lock.
        let holder = Connection::open(&path).unwrap();
        holder
            .execute_batch("PRAGMA busy_timeout = 0; BEGIN IMMEDIATE")
            .unwrap();

        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let (path, barrier) = (path.clone(), Arc::clone(&barrier));
                std::thread::spawn(move || {
                    barrier.wait();
                    Catalog::open(&path).map(drop)
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        holder.execute_batch("ROLLBACK").unwrap();

        for r in results {
            r.expect("opening an up-to-date catalog must not need the write lock");
        }
    }

    /// `schema.sql` no longer stamps the baseline versions; the Rust side must
    /// still restore a missing one (an older catalog) on open.
    #[test]
    fn open_restores_a_missing_baseline_stamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");
        drop(Catalog::open(&path).unwrap());
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute("DELETE FROM schema_version WHERE version IN (1, 6, 12)", [])
                .unwrap();
        }
        let cat = Catalog::open(&path).unwrap();
        for v in [1i64, 6, 12] {
            assert!(
                schema_version_present(&cat.conn, v).unwrap(),
                "stamp {v} must be restored by a reopen"
            );
        }
    }

    /// Every audit object a connection sees, as `type name`: the `catalog_audit` table and each
    /// table, index or trigger named `audit…` or `idx_audit…`, in the main and the temp schema.
    fn audit_objects(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare(
                "SELECT type || ' ' || name FROM sqlite_master \
                 WHERE name = 'catalog_audit' OR name LIKE 'audit%' OR name LIKE 'idx_audit%' \
                 UNION ALL \
                 SELECT 'temp ' || type || ' ' || name FROM sqlite_temp_master \
                 WHERE name LIKE 'audit%'",
            )
            .unwrap();
        stmt.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// A fresh catalog has no audit trail, whichever constructor makes it: no `catalog_audit`
    /// table, no capture trigger, and no per-connection audit object.
    #[test]
    fn a_fresh_catalog_has_no_audit_table() {
        let dir = tempfile::tempdir().unwrap();
        let ws = WorkspaceConfig::default();
        for (how, cat) in [
            ("open_in_memory", Catalog::open_in_memory().unwrap()),
            ("open", Catalog::open(&dir.path().join("a.sqlite")).unwrap()),
            (
                "open_with_workspace",
                Catalog::open_with_workspace(&dir.path().join("b.sqlite"), &ws).unwrap(),
            ),
        ] {
            assert_eq!(audit_objects(&cat.conn), Vec::<String>::new(), "{how}");
        }
    }

    /// A catalog file an older build left with its `catalog_audit` table and capture triggers
    /// (the shape that build created on every open) still opens, keeps them, and takes a write to
    /// an audited table: the old triggers write their row with the default actor and need no
    /// per-connection object.
    #[test]
    fn a_catalog_that_holds_the_old_audit_trail_still_opens_and_takes_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");
        drop(Catalog::open(&path).unwrap());
        Connection::open(&path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE catalog_audit (
                   seq     INTEGER PRIMARY KEY AUTOINCREMENT,
                   at_ms   INTEGER NOT NULL,
                   tbl     TEXT NOT NULL,
                   op      TEXT NOT NULL CHECK (op IN ('insert','update','delete')),
                   row_id  TEXT NOT NULL,
                   actor   TEXT NOT NULL DEFAULT 'unknown',
                   verb    TEXT,
                   payload TEXT
                 );
                 CREATE INDEX idx_audit_tbl_row ON catalog_audit(tbl, row_id, seq);
                 CREATE TRIGGER audit_artifact_insert AFTER INSERT ON \"artifact\" BEGIN
                   INSERT INTO catalog_audit(at_ms, tbl, op, row_id)
                   VALUES(0, 'artifact', 'insert', NEW.id);
                 END;
                 CREATE TRIGGER audit_artifact_delete AFTER DELETE ON \"artifact\" BEGIN
                   INSERT INTO catalog_audit(at_ms, tbl, op, row_id, payload)
                   VALUES(0, 'artifact', 'delete', OLD.id, json_object('title', OLD.\"title\"));
                 END;",
            )
            .unwrap();

        let cat = Catalog::open_with_workspace(&path, &WorkspaceConfig::default()).unwrap();
        assert_eq!(
            audit_objects(&cat.conn),
            [
                "table catalog_audit",
                "index idx_audit_tbl_row",
                "trigger audit_artifact_insert",
                "trigger audit_artifact_delete",
            ],
            "the open keeps the old trail and adds nothing to it"
        );
        cat.conn
            .execute(
                "INSERT INTO artifact(id, abs_path, kind, status, title,
                                      owners, tags, created_at, updated_at,
                                      file_mtime, file_sha256)
                 VALUES ('old', '/r/x.md', 'tracker', 'active', 't',
                         '[]', '[]', 0, 0, 0, 'sha')",
                [],
            )
            .unwrap();
        cat.conn
            .execute("DELETE FROM artifact WHERE id = 'old'", [])
            .unwrap();
        let rows: Vec<(String, String)> = cat
            .conn
            .prepare("SELECT op, actor FROM catalog_audit WHERE row_id = 'old' ORDER BY seq")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                ("insert".to_string(), "unknown".to_string()),
                ("delete".to_string(), "unknown".to_string()),
            ]
        );
    }

    /// `migrations_current` only knows the stamps in `BASELINE_VERSIONS` and
    /// `MIGRATION_VERSIONS`. A migration added later that stamps a new version
    /// but is not added to those lists would be skipped as "already current" on
    /// an older catalog. A fresh open runs every migration, so every stamp it
    /// leaves behind must be a listed one: add the new version to the list (and
    /// its columns/tables to `migrations_current`) when this fails.
    #[test]
    fn every_stamped_version_is_known_to_the_up_to_date_check() {
        let cat = Catalog::open_in_memory().unwrap();
        let mut stmt = cat
            .conn
            .prepare("SELECT version FROM schema_version ORDER BY version")
            .unwrap();
        let stamped: Vec<i64> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        for v in stamped {
            assert!(
                BASELINE_VERSIONS.contains(&v) || MIGRATION_VERSIONS.contains(&v),
                "schema_version {v} is stamped but unknown to migrations_current; \
                 an older catalog would skip that migration"
            );
        }
    }

    #[test]
    fn open_sets_busy_timeout_for_cross_process_writers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.sqlite");
        let cat = Catalog::open(&path).unwrap();
        let ms: i64 = cat
            .conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ms, 5000);
    }

    /// Several openers released at once onto a catalog file that does not exist yet must all
    /// succeed. The `journal_mode = WAL` switch of a fresh file takes a lock the busy handler does
    /// not wait on; an open that issues it unguarded fails with "database is locked".
    /// docs/boxes/quality/bugs/2026-11-23-two-codescout-cli-processes-that-start-together-can-fail.md
    #[test]
    fn simultaneous_opens_of_a_fresh_catalog_all_succeed() {
        use std::sync::{Arc, Barrier};

        let ws = Arc::new(WorkspaceConfig::default());
        let dir = tempfile::tempdir().unwrap();
        // Three openers: they collide on the WAL switch and the migration write lock. More only
        // lengthen the queue for that lock, and under a loaded machine the last one waits out the
        // 5 s busy timeout, which is the machine and not the race. The backup-name collision is
        // pinned by `a_half_built_fresh_catalog_is_not_taken_for_a_legacy_one`, not by this test.
        let (rounds, openers) = (60, 3);
        let mut failures = Vec::new();
        for round in 0..rounds {
            let path = dir.path().join(format!("fresh-{round}")).join("cat.sqlite");
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let barrier = Arc::new(Barrier::new(openers));
            let handles: Vec<_> = (0..openers)
                .map(|_| {
                    let (path, ws, barrier) = (path.clone(), Arc::clone(&ws), Arc::clone(&barrier));
                    std::thread::spawn(move || {
                        barrier.wait();
                        let started = std::time::Instant::now();
                        Catalog::open_with_workspace(&path, &ws)
                            .map(drop)
                            .map_err(|e| format!("{e:#} (after {:?})", started.elapsed()))
                    })
                })
                .collect();
            for h in handles {
                if let Err(e) = h.join().unwrap() {
                    failures.push(format!("round {round}: {e}"));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {} opens failed; first: {:?}",
            failures.len(),
            rounds * openers,
            failures.first()
        );
    }

    /// Only a file that still carries the legacy v5 columns is a legacy catalog. A file a peer has
    /// just created (empty, or with the current schema but no `schema_version` stamp yet) is a
    /// fresh one: backing it up would collide on the per-second backup name with every other
    /// opener that sees the same half-built file.
    /// docs/boxes/quality/bugs/2026-11-23-two-codescout-cli-processes-that-start-together-can-fail.md
    #[test]
    fn a_half_built_fresh_catalog_is_not_taken_for_a_legacy_one() {
        let dir = tempfile::tempdir().unwrap();

        // Created by a peer's `Connection::open`, nothing written yet.
        let empty = dir.path().join("empty.sqlite");
        drop(Connection::open(&empty).unwrap());
        assert!(
            !catalog_needs_v6_migration(&empty).unwrap(),
            "an empty file is a fresh catalog, not a legacy one"
        );

        // Current schema applied, the version stamps not written yet.
        let unstamped = dir.path().join("unstamped.sqlite");
        drop(Catalog::open(&unstamped).unwrap());
        Connection::open(&unstamped)
            .unwrap()
            .execute("DELETE FROM schema_version", [])
            .unwrap();
        assert!(
            !catalog_needs_v6_migration(&unstamped).unwrap(),
            "a current-shape artifact table is not a legacy one"
        );

        // A real legacy catalog: the v5 columns are still there.
        let legacy = dir.path().join("legacy.sqlite");
        {
            let conn = Connection::open(&legacy).unwrap();
            conn.execute_batch(
                "CREATE TABLE artifact (id TEXT PRIMARY KEY, repo TEXT, rel_path TEXT);
                 CREATE TABLE commits (sha TEXT PRIMARY KEY, repo TEXT);",
            )
            .unwrap();
        }
        assert!(
            catalog_needs_v6_migration(&legacy).unwrap(),
            "a file with the legacy columns must still be migrated"
        );
    }

    /// L-2: arms are independent. The first version of the guard cleared whatever was armed, so an
    /// out-of-order drop took a LATER arm's roots with it, and the previous call's roots could not
    /// be restored by a nested one.
    #[test]
    fn overlapping_arms_neither_clear_nor_resurrect_each_others_roots() {
        let cat = Catalog::open_in_memory().unwrap();
        assert!(cat.write_roots().is_empty(), "nothing armed: empty");
        let r1 = vec![std::path::PathBuf::from("/r1")];
        let r2 = vec![std::path::PathBuf::from("/r2")];

        // Out of order: dropping the OLDER arm leaves the newer arm's roots in force.
        let a = cat.set_write_roots(r1.clone());
        let b = cat.set_write_roots(r2.clone());
        assert_eq!(
            cat.write_roots(),
            r2,
            "the newest arm's roots are in force, not a union"
        );
        drop(a);
        assert_eq!(
            cat.write_roots(),
            r2,
            "the older arm's drop must not clear the newer arm"
        );
        drop(b);
        assert!(
            cat.write_roots().is_empty(),
            "the last drop leaves nothing armed"
        );

        // Nested: dropping the newer arm restores the older arm's roots.
        let a = cat.set_write_roots(r1.clone());
        let b = cat.set_write_roots(r2);
        drop(b);
        assert_eq!(
            cat.write_roots(),
            r1,
            "the inner drop restores the outer arm's roots"
        );
        drop(a);
        assert!(cat.write_roots().is_empty());
    }

    /// Every row of `conn`'s `sqlite_master` as `type name ON table: sql`, the text with its `--`
    /// comments dropped and its whitespace collapsed, in name order. The text holds every column,
    /// type, default, `CHECK`, key and foreign key; an automatic index has no text and is named.
    fn schema_shape(conn: &Connection) -> Vec<String> {
        let text = |sql: &str| -> String {
            sql.lines()
                .map(|line| line.split("--").next().unwrap_or(""))
                .collect::<Vec<_>>()
                .join(" ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        conn.prepare("SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name")
            .unwrap()
            .query_map([], |r| {
                Ok(format!(
                    "{} {} ON {}: {}",
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    text(&r.get::<_, Option<String>>(3)?.unwrap_or_default())
                ))
            })
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    }

    /// The frozen old schema (`tests/fixtures/old-catalog-schema.sql`, applied by `OldFixture`)
    /// is what a freshly migrated `Catalog` holds, object for object, except the `vec0` table, its
    /// shadow tables and its trigger; `tests/fixtures/old-catalog-vec.sql` applied after it, with
    /// `vec0` registered, adds exactly those. This test dies with `catalog/` (E8-5 Task 4); the
    /// fixture files stay frozen after it.
    // mutation: drop a column, an index or a `CHECK` value from either fixture file, or add one.
    #[test]
    fn the_frozen_old_schema_is_a_migrated_catalogs_schema() {
        let migrated = schema_shape(&Catalog::open_in_memory().unwrap().conn);
        // An object named for the vec0 table, or one on a table of it (its shadow tables' indexes).
        let is_vec = |line: &String| {
            let mut words = line.split(' ');
            let (name, table) = (words.nth(1).unwrap(), words.nth(1).unwrap());
            name.starts_with("artifact_vec_v2") || table.starts_with("artifact_vec_v2")
        };
        let without_vec: Vec<String> = migrated.iter().filter(|l| !is_vec(l)).cloned().collect();
        assert!(
            migrated.len() > without_vec.len(),
            "precondition: a migrated catalog holds the vec0 table"
        );

        let fixture = crate::librarian::old_fixture::OldFixture::new();
        assert_same_schema("OldFixture", &schema_shape(&fixture.conn), &without_vec);

        init_sqlite_vec();
        let with_vec = Connection::open_in_memory().unwrap();
        with_vec
            .execute_batch(crate::librarian::old_fixture::OLD_CATALOG_SCHEMA)
            .unwrap();
        with_vec
            .execute_batch(include_str!("../../../tests/fixtures/old-catalog-vec.sql"))
            .unwrap();
        assert_same_schema("schema + vec files", &schema_shape(&with_vec), &migrated);
    }

    /// `got` and `want` hold the same lines; a failure names only the lines one side lacks.
    fn assert_same_schema(what: &str, got: &[String], want: &[String]) {
        let only_got: Vec<&String> = got.iter().filter(|l| !want.contains(l)).collect();
        let only_want: Vec<&String> = want.iter().filter(|l| !got.contains(l)).collect();
        assert!(
            only_got.is_empty() && only_want.is_empty() && got.len() == want.len(),
            "{what}: only in the fixture {only_got:#?}\nonly in a migrated catalog {only_want:#?}"
        );
    }
}
