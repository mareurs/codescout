-- The old catalog's schema, FROZEN. It is the `sqlite_master` of an old catalog that
-- `Catalog::open` created fresh and migrated to v14, read on 2026-12-04: the tables and columns
-- that `src/librarian/catalog/schema.sql` declared plus those its migrations added (v4-v14).
-- A real operator's file can hold more, and no reader reads it: a file migrated through v6 also
-- has the indexes `idx_artifact_abs_path` and `idx_commits_git_root`; a file an older build
-- opened may hold `catalog_audit` and its `audit_*` triggers.
--
-- Left out of this file: the sqlite-vec table `artifact_vec_v2` and its trigger
-- `artifact_vec_v2_cascade_delete`, which every catalog `Catalog::open` made holds. They need
-- `vec0` registered, so they are in `old-catalog-vec.sql`, which only `tests/cli_cutover.rs`
-- applies (it registers `vec0`; the `codescout` binary it runs never does). The in-crate
-- `OldFixture` opens its database without `vec0` and applies this file alone.
--
-- Also left out: `sqlite_sequence` (SQLite makes it with the first AUTOINCREMENT table) and the
-- v1 vec0 table `artifact_vec` with its trigger, which schema v13 dropped from a migrated file.
--
-- No code migrates to or from it. `librarian::old_fixture::OldFixture` and `tests/cli_cutover.rs`
-- apply it to build an old catalog; the readers of an old catalog (`derived::old_catalog`,
-- `cutover::old_rows`, `doctor fix=export_augmentations`) are tested against it. It dies with
-- `src/librarian/cutover/` in E8-6.

CREATE TABLE artifact (
  id              TEXT PRIMARY KEY,
  abs_path        TEXT NOT NULL UNIQUE,
  kind            TEXT NOT NULL,
  status          TEXT NOT NULL,
  title           TEXT,
  owners          TEXT NOT NULL DEFAULT '[]',
  tags            TEXT NOT NULL DEFAULT '[]',
  topic           TEXT,
  time_scope      TEXT,
  source          TEXT,
  created_at      INTEGER NOT NULL,
  updated_at      INTEGER NOT NULL,
  file_mtime      INTEGER NOT NULL,
  file_sha256     TEXT NOT NULL,
  confidence      REAL NOT NULL DEFAULT 1.0,
  slug            TEXT,
  missing_since   INTEGER,
  embedded_sha256 TEXT
);
CREATE INDEX idx_artifact_kind_status ON artifact(kind, status);
CREATE UNIQUE INDEX ux_artifact_slug ON artifact(slug);

CREATE TABLE artifact_link (
  src_id     TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
  dst_id     TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
  rel        TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (src_id, dst_id, rel)
);
CREATE INDEX idx_link_dst ON artifact_link(dst_id, rel);

CREATE TABLE artifact_observation (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  artifact_id TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
  text        TEXT NOT NULL,
  source      TEXT,
  created_at  INTEGER NOT NULL
);

CREATE TABLE schema_version (
  version INTEGER PRIMARY KEY
);

CREATE TABLE events (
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
CREATE INDEX idx_events_artifact ON events(artifact_id, created_at DESC);
CREATE INDEX idx_events_head_commit ON events(head_commit);
CREATE INDEX idx_events_anchor_commit ON events(anchor_commit);
CREATE INDEX idx_events_kind ON events(kind);

CREATE TABLE commits (
  hash        TEXT PRIMARY KEY,
  git_root    TEXT NOT NULL,
  authored_at INTEGER,
  subject     TEXT,
  topo_order  INTEGER
);

CREATE TABLE sources (
  id          TEXT PRIMARY KEY,
  uri         TEXT NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN (
                'chat','jira','gmail','confluence','drive','calendar','manual'
              )),
  payload     TEXT,
  ingested_at INTEGER NOT NULL
);

CREATE TABLE event_edges (
  id              INTEGER PRIMARY KEY AUTOINCREMENT,
  src_event_id    TEXT NOT NULL REFERENCES events(id) ON DELETE CASCADE,
  dst_event_id    TEXT REFERENCES events(id) ON DELETE CASCADE,
  dst_artifact_id TEXT REFERENCES artifact(id) ON DELETE CASCADE,
  dst_source_id   TEXT REFERENCES sources(id) ON DELETE CASCADE,
  rel             TEXT NOT NULL CHECK (rel IN (
                    'parent', 'mutates', 'triggered_by', 'merges_with', 'resolves'
                  ))
);
CREATE UNIQUE INDEX idx_event_edges_unique ON event_edges(
  src_event_id, rel,
  COALESCE(dst_event_id, ''),
  COALESCE(dst_artifact_id, ''),
  COALESCE(dst_source_id, '')
);
CREATE INDEX idx_event_edges_src ON event_edges(src_event_id, rel);
CREATE INDEX idx_event_edges_dst_artifact ON event_edges(dst_artifact_id);
CREATE INDEX idx_event_edges_dst_event ON event_edges(dst_event_id);

CREATE TABLE artifact_augmentation (
  artifact_id         TEXT    NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
  prompt              TEXT    NOT NULL,
  params              TEXT    NOT NULL DEFAULT '{}',
  last_refreshed_at   TEXT,
  refresh_count       INTEGER NOT NULL DEFAULT 0,
  created_at          TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  updated_at          TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
  render_template     TEXT,
  params_schema       TEXT,
  append_mode         INTEGER NOT NULL DEFAULT 0,
  history_cap         INTEGER,
  entry_collection    TEXT,
  refreshed_at_commit TEXT,
  PRIMARY KEY (artifact_id)
);
CREATE INDEX idx_augmentation_artifact ON artifact_augmentation(artifact_id);

CREATE TABLE worktree_registration (
  worktree_root TEXT PRIMARY KEY,
  main_root     TEXT NOT NULL,
  branch        TEXT,
  created_at    INTEGER NOT NULL,
  status        TEXT NOT NULL DEFAULT 'active',
  closed_at     INTEGER
);

CREATE TABLE catalog_meta (
  key   TEXT PRIMARY KEY,
  value TEXT
);

CREATE TABLE entry_cite (
  src_slug   TEXT NOT NULL REFERENCES artifact(slug) ON DELETE CASCADE,
  src_local  TEXT NOT NULL,
  dst_ref    TEXT NOT NULL,
  rel        TEXT NOT NULL,
  origin     TEXT NOT NULL DEFAULT 'write',
  created_at INTEGER NOT NULL,
  PRIMARY KEY (src_slug, src_local, dst_ref, rel)
);
CREATE INDEX idx_entry_cite_dst ON entry_cite(dst_ref);

CREATE TABLE entry_reservation (
  artifact_id   TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
  prefix        TEXT NOT NULL,
  max_allocated INTEGER NOT NULL,
  updated_at    TEXT NOT NULL,
  PRIMARY KEY (artifact_id, prefix)
);

CREATE TABLE artifact_chunk (
  chunk_id            TEXT PRIMARY KEY,
  artifact_id         TEXT NOT NULL REFERENCES artifact(id) ON DELETE CASCADE,
  chunk_ix            INTEGER NOT NULL,
  start_line          INTEGER NOT NULL,
  end_line            INTEGER NOT NULL,
  entry_token         TEXT,
  entry_part          INTEGER,
  entry_parts         INTEGER,
  content             TEXT NOT NULL,
  content_hash        TEXT NOT NULL,
  embedded_input_hash TEXT,
  UNIQUE (artifact_id, chunk_ix)
);
CREATE INDEX idx_artifact_chunk_artifact ON artifact_chunk(artifact_id);
