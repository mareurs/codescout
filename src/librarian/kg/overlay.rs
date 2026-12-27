//! Repo-wide liveness-filtered `<resident>/<repo>/overlay.db` (§ 4.1.4).
//!
//! Shared automatically across the main checkout and all linked git worktrees of one repository via
//! [`resident::resident_repo_root`], keyed by [`resident::checkout_id`] (`--git-common-dir`) so two
//! unrelated repositories sharing a directory basename never see each other's rows.
//!
//! Strict zero-write read discipline:
//! - Every read query checks `overlay_path.is_file()` first and opens via
//!   [`open_sqlite_readonly_no_sidefiles`], never creating `<resident>/<repo>/`, `overlay.db`,
//!   `-wal`, or `-shm` on a read.
//! - Only write operations open `overlay.db` read-write (`WAL` + `busy_timeout(2000)`), creating
//!   `<resident_repo_root>` on first write and opportunistically pruning dead/expired rows.
//! - Zero `DEFAULT` clauses appear in `overlay.db` DDL; timestamps and defaults are supplied
//!   explicitly from Rust (`now_unix: i64`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::cli::boxes::liveness::{liveness_from, Liveness};
use crate::cli::boxes::Session;
use crate::librarian::current_project::lookup_git_root;
use crate::librarian::derived::reader::open_sqlite_readonly_no_sidefiles;
use crate::librarian::lifecycle::anchor::parse_target;
use crate::librarian::lifecycle::resident;
use crate::librarian::lifecycle::timeline::is_in_force_status;

/// Freshness window (`3600` seconds = 1 hour, matching `SCRATCH_FRESH_GUARD_SECS`) within which an
/// `Unknown` session (one that no registry and no open lock shows) counts as active.
pub const OVERLAY_FRESH_GUARD_SECS: i64 = 3600;

/// Maximum advisory peer-activity rows attached to one write or `show` response.
// cap-class: NOT_A_CAP — bounds optional advisory peer-activity hints attached to write and show responses; the primary entry payload is returned whole
pub const MAX_PEER_ACTIVITY: usize = 5;

const OVERLAY_DDL: &str = "\
CREATE TABLE IF NOT EXISTS overlay_claim (
    checkout_id TEXT NOT NULL,
    entry_key TEXT NOT NULL,
    box_key TEXT NOT NULL,
    session_id TEXT NOT NULL,
    worktree_root TEXT NOT NULL,
    title TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (checkout_id, entry_key)
);
CREATE TABLE IF NOT EXISTS overlay_plan (
    checkout_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    scratch_key TEXT NOT NULL,
    worktree_root TEXT NOT NULL,
    title TEXT NOT NULL,
    anchors_json TEXT NOT NULL,
    rels_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (checkout_id, session_id, scratch_key)
);
CREATE TABLE IF NOT EXISTS overlay_decision (
    checkout_id TEXT NOT NULL,
    worktree_root TEXT NOT NULL,
    entry_key TEXT NOT NULL,
    box_key TEXT NOT NULL,
    entry_kind TEXT NOT NULL,
    status TEXT NOT NULL,
    title TEXT NOT NULL,
    session_id TEXT NOT NULL,
    anchors_json TEXT NOT NULL,
    conflicts_json TEXT NOT NULL,
    distinct_json TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (checkout_id, worktree_root, entry_key)
);
CREATE TABLE IF NOT EXISTS overlay_edit (
    checkout_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    worktree_root TEXT NOT NULL,
    rel_path TEXT NOT NULL,
    symbol TEXT NOT NULL,
    tool_name TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (checkout_id, session_id, worktree_root, rel_path, symbol)
);";

/// Liveness state of a session ID for `overlay.db` filtering, unified with [`Liveness`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayLiveness {
    Live,
    Dead,
    Unknown,
}

impl From<Liveness> for OverlayLiveness {
    fn from(value: Liveness) -> Self {
        match value {
            Liveness::Live { .. } => OverlayLiveness::Live,
            Liveness::Dead => OverlayLiveness::Dead,
            Liveness::Unknown => OverlayLiveness::Unknown,
        }
    }
}

/// Shared runtime dependencies for `overlay.db` reads and writes, resolved at the CLI/MCP edge or
/// injected explicitly in tests (`docs/conventions/test-env-isolation.md` Option A).
#[derive(Clone)]
pub struct OverlayContext {
    /// Explicit resident root override (`None` resolves via [`resident::overlay_db`] at the edge).
    pub resident_root: Option<PathBuf>,
    /// Caller's session/conversation ID (`None` or empty when anonymous).
    pub session_id: Option<String>,
    /// Session liveness probe.
    pub liveness: Arc<dyn Fn(&str) -> OverlayLiveness + Send + Sync>,
    /// Current Unix timestamp in seconds.
    pub now_unix: i64,
}

impl OverlayContext {
    /// Construct from the process environment at the CLI/MCP edge.
    pub fn from_env() -> Self {
        Self::from_session_and_home(Session::from_env().id, crate::platform::home_dir())
    }

    /// Construct with a pre-resolved session ID and `home` directory (for `Recorder` / `GuideLedger`).
    pub fn from_session_and_home(session_id: Option<String>, home: Option<PathBuf>) -> Self {
        let probe = liveness_from(home);
        Self {
            resident_root: None,
            session_id: session_id.filter(|s| !s.trim().is_empty() && s != "anonymous"),
            liveness: Arc::new(move |sid| OverlayLiveness::from(probe(sid))),
            now_unix: Utc::now().timestamp(),
        }
    }

    /// Explicit builder for hermetic unit tests (zero `std::env` reads or mutations).
    pub fn new(
        resident_root: Option<PathBuf>,
        session_id: Option<String>,
        liveness: Arc<dyn Fn(&str) -> OverlayLiveness + Send + Sync>,
        now_unix: i64,
    ) -> Self {
        Self {
            resident_root,
            session_id: session_id.filter(|s| !s.trim().is_empty() && s != "anonymous"),
            liveness,
            now_unix,
        }
    }

    pub fn caller_session(&self) -> &str {
        self.session_id.as_deref().unwrap_or("")
    }
}

/// Whether a row written by `session_id` at `updated_at` is active at `now_unix`.
///
/// Active iff:
/// - `liveness(session_id)` is [`OverlayLiveness::Live`], OR
/// - `liveness(session_id)` is [`OverlayLiveness::Unknown`] (or `session_id` is empty/anonymous)
///   AND `now_unix.saturating_sub(updated_at) < OVERLAY_FRESH_GUARD_SECS` (`3600`s).
/// - [`OverlayLiveness::Dead`] sessions (and `Unknown` sessions `>= 3600`s idle) expire immediately.
pub fn is_session_active(
    session_id: &str,
    updated_at: i64,
    now_unix: i64,
    liveness: &dyn Fn(&str) -> OverlayLiveness,
) -> bool {
    let trimmed = session_id.trim();
    if trimmed.is_empty() || trimmed == "anonymous" {
        return now_unix.saturating_sub(updated_at) < OVERLAY_FRESH_GUARD_SECS;
    }
    match liveness(trimmed) {
        OverlayLiveness::Live => true,
        OverlayLiveness::Dead => false,
        OverlayLiveness::Unknown => now_unix.saturating_sub(updated_at) < OVERLAY_FRESH_GUARD_SECS,
    }
}

/// Resolved repository & worktree coordinates for `overlay.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayLocation {
    pub db_path: PathBuf,
    pub checkout_id: String,
    pub worktree_root: String,
}

#[cfg(test)]
fn test_process_resident_root() -> &'static Path {
    static ROOT: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| tempfile::tempdir().expect("tempdir for test overlay resident root"))
        .path()
}

/// Resolve [`OverlayLocation`] for `checkout` without touching or creating any directory on disk.
/// Returns `None` cleanly when `checkout` is not inside a git repository.
pub fn resolve_location(checkout: &Path, resident_root: Option<&Path>) -> Option<OverlayLocation> {
    let checkout_id = resident::checkout_id(checkout).ok()?;
    let worktree_root = resident::worktree_root(checkout).ok()?;
    let db_path = match resident_root {
        Some(root) => resident::overlay_db_under(checkout, root).ok()?,
        None => {
            #[cfg(test)]
            {
                resident::overlay_db_under(checkout, test_process_resident_root()).ok()?
            }
            #[cfg(not(test))]
            {
                resident::overlay_db(checkout).ok()?
            }
        }
    };
    Some(OverlayLocation {
        db_path,
        checkout_id,
        worktree_root,
    })
}

/// Active `taken` claim row in `overlay_claim`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayClaim {
    pub checkout_id: String,
    pub entry_key: String,
    pub box_key: String,
    pub session_id: String,
    pub worktree_root: String,
    pub title: String,
    pub updated_at: i64,
}

/// Active `scratch --kind plan` row in `overlay_plan`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayPlan {
    pub checkout_id: String,
    pub session_id: String,
    pub scratch_key: String,
    pub worktree_root: String,
    pub title: String,
    pub anchors: Vec<String>,
    /// `(canonical_rel, target_key)` pairs declared on the plan.
    pub rels: Vec<(String, String)>,
    pub updated_at: i64,
}

/// Active worktree `judged` entry row in `overlay_decision`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayDecision {
    pub checkout_id: String,
    pub worktree_root: String,
    pub entry_key: String,
    pub box_key: String,
    pub entry_kind: String,
    pub status: String,
    pub title: String,
    pub session_id: String,
    pub anchors: Vec<String>,
    pub conflicts_with: Vec<String>,
    pub distinct_from: Vec<String>,
    pub updated_at: i64,
}

/// Active observed file/symbol edit row in `overlay_edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayEdit {
    pub checkout_id: String,
    pub session_id: String,
    pub worktree_root: String,
    pub rel_path: String,
    pub symbol: String,
    pub tool_name: String,
    pub updated_at: i64,
}

/// Compact peer-activity notice surfaced on `add`, `edit`, `reaffirm`, and `show`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerActivityItem {
    /// `"claim" | "plan" | "decision" | "edit"`
    pub kind: String,
    pub session: String,
    pub session_short: String,
    pub worktree: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collection: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub target: String,
    pub why: String,
}

impl PeerActivityItem {
    /// Compact single-line text representation for `peer_activity:` lines and `show` `Edges:`.
    pub fn render_compact(&self) -> String {
        let who = if self.session_short.is_empty() {
            "anonymous".to_owned()
        } else {
            self.session_short.clone()
        };
        match (self.collection.as_deref(), self.key.as_deref()) {
            (Some(coll), Some(k)) => format!(
                "[{}] [[{coll}/{k}]] (session {who}, {})",
                self.kind, self.why
            ),
            (None, Some(k)) if self.kind == "plan" => format!(
                "[plan {k}] {:?} (session {who}, {})",
                self.title.as_deref().unwrap_or(""),
                self.why
            ),
            (None, Some(k)) => format!("[{}] [[{k}]] (session {who}, {})", self.kind, self.why),
            _ => format!(
                "[{}] {} (session {who}, {})",
                self.kind, self.target, self.why
            ),
        }
    }
}

fn short_session_label(session_id: &str) -> String {
    let trimmed = session_id.trim();
    if trimmed.is_empty() || trimmed == "anonymous" {
        "anonymous".to_owned()
    } else {
        resident::short_session_label(trimmed)
    }
}

fn worktree_basename(worktree_root: &str) -> &str {
    Path::new(worktree_root)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(worktree_root)
}

fn is_peer(
    row_session: &str,
    row_worktree: &str,
    caller_session: &str,
    caller_worktree: &str,
) -> bool {
    row_session.trim() != caller_session.trim() || row_worktree != caller_worktree
}

fn split_anchor_target(raw: &str) -> (String, Option<String>) {
    let before_hash = raw.split(" sha256:").next().unwrap_or(raw).trim();
    if let Ok(parsed) = parse_target(before_hash) {
        (parsed.path().to_owned(), parsed.fragment())
    } else {
        match before_hash.split_once('#') {
            Some((p, f)) => (
                normalize_rel_path(p),
                (!f.trim().is_empty()).then(|| f.trim().to_owned()),
            ),
            None => (normalize_rel_path(before_hash), None),
        }
    }
}

fn normalize_rel_path(raw: &str) -> String {
    raw.replace('\\', "/")
        .split('/')
        .filter(|seg| !seg.is_empty() && *seg != ".")
        .collect::<Vec<_>>()
        .join("/")
}

fn strip_scope(frag: &str) -> &str {
    let trimmed = frag.trim();
    match trimmed.rsplit_once('@') {
        Some((b, _)) if !b.trim().is_empty() => b.trim(),
        _ => trimmed,
    }
}

fn overlay_decision_entry_path(worktree_root: &str, box_key: &str, entry_key: &str) -> PathBuf {
    let bk = box_key.trim_matches('/');
    let base = Path::new(worktree_root);
    let coll_dir = if bk.starts_with("docs/boxes/") {
        base.join(bk)
    } else {
        base.join("docs/boxes").join(bk)
    };
    coll_dir.join(format!("{entry_key}.md"))
}

/// Inspect a sibling `overlay_decision`'s actual `.md` file on disk (strictly zero writes).
/// Returns `Some(status)` when the file still exists inside `worktree_root`, is not archived, and
/// parses a non-empty frontmatter `status:`. Returns `None` if deleted/reverted, archived, or
/// unparseable.
fn sibling_decision_disk_status(
    worktree_root: &str,
    box_key: &str,
    entry_key: &str,
) -> Option<String> {
    let path = overlay_decision_entry_path(worktree_root, box_key, entry_key);
    if !path.is_file() {
        return None;
    }
    let raw = crate::librarian::read_door::for_project(Path::new(worktree_root))
        .text(&path)
        .ok()?;
    let (fm_opt, _) = crate::markdown::frontmatter::parse(&raw).ok()?;
    let fm = fm_opt?;
    if fm.extra.get("archived").is_some_and(|v| !v.is_null()) {
        return None;
    }
    fm.status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn fragments_overlap(a: Option<&str>, b: Option<&str>) -> bool {
    let (Some(fa), Some(fb)) = (a, b) else {
        return true;
    };
    let ba = strip_scope(fa);
    let bb = strip_scope(fb);
    if ba == bb || fa == fb {
        return true;
    }
    let la = ba.rsplit('/').next().unwrap_or(ba);
    let lb = bb.rsplit('/').next().unwrap_or(bb);
    !la.is_empty() && la == lb && (!ba.contains('/') || !bb.contains('/'))
}

/// True when two anchor target strings overlap on the same file (exact/leaf symbol match OR either
/// side anchors the whole file).
pub fn overlay_anchors_overlap(a: &str, b: &str) -> bool {
    let (pa, fa) = split_anchor_target(a);
    let (pb, fb) = split_anchor_target(b);
    !pa.is_empty() && pa == pb && fragments_overlap(fa.as_deref(), fb.as_deref())
}

fn open_readonly(loc: &OverlayLocation) -> Option<Connection> {
    if !std::fs::symlink_metadata(&loc.db_path).is_ok_and(|m| m.is_file()) {
        return None;
    }
    open_sqlite_readonly_no_sidefiles(&loc.db_path)
}

fn open_readwrite_and_prune(
    loc: &OverlayLocation,
    ctx: &OverlayContext,
) -> anyhow::Result<Connection> {
    if let Some(parent) = loc.db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let conn = Connection::open(&loc.db_path)?;
    conn.busy_timeout(Duration::from_millis(2000))?;
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL;")?;
    conn.execute_batch(OVERLAY_DDL)?;
    prune_inactive_rows(&conn, &loc.checkout_id, &*ctx.liveness, ctx.now_unix);
    Ok(conn)
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

/// Opportunistically delete rows belonging to `Dead` sessions, expired `Unknown` sessions
/// (`>= 3600`s idle), or removed git worktrees.
pub fn prune_inactive_rows(
    conn: &Connection,
    checkout_id: &str,
    liveness: &dyn Fn(&str) -> OverlayLiveness,
    now_unix: i64,
) {
    if table_exists(conn, "overlay_claim") {
        let mut stale: Vec<String> = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT entry_key, session_id, updated_at FROM overlay_claim WHERE checkout_id = ?1",
        ) {
            if let Ok(rows) = stmt.query_map([checkout_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            }) {
                for (ek, sid, ts) in rows.flatten() {
                    if !is_session_active(&sid, ts, now_unix, liveness) {
                        stale.push(ek);
                    }
                }
            }
        }
        for ek in stale {
            let _ = conn.execute(
                "DELETE FROM overlay_claim WHERE checkout_id = ?1 AND entry_key = ?2",
                params![checkout_id, ek],
            );
        }
    }

    if table_exists(conn, "overlay_plan") {
        let mut stale: Vec<(String, String)> = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT session_id, scratch_key, updated_at FROM overlay_plan WHERE checkout_id = ?1",
        ) {
            if let Ok(rows) = stmt.query_map([checkout_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            }) {
                for (sid, sk, ts) in rows.flatten() {
                    if !is_session_active(&sid, ts, now_unix, liveness) {
                        stale.push((sid, sk));
                    }
                }
            }
        }
        for (sid, sk) in stale {
            let _ = conn.execute(
                "DELETE FROM overlay_plan WHERE checkout_id = ?1 AND session_id = ?2 AND scratch_key = ?3",
                params![checkout_id, sid, sk],
            );
        }
    }

    if table_exists(conn, "overlay_decision") {
        let mut stale: Vec<(String, String)> = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT worktree_root, entry_key, box_key, session_id, updated_at \
             FROM overlay_decision WHERE checkout_id = ?1",
        ) {
            if let Ok(rows) = stmt.query_map([checkout_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            }) {
                for (wt, ek, bk, sid, ts) in rows.flatten() {
                    let disk_live = matches!(
                        sibling_decision_disk_status(&wt, &bk, &ek),
                        Some(ref st) if !matches!(st.as_str(), "dropped" | "superseded" | "promoted")
                    );
                    if !Path::new(&wt).is_dir()
                        || !is_session_active(&sid, ts, now_unix, liveness)
                        || !disk_live
                    {
                        stale.push((wt, ek));
                    }
                }
            }
        }
        for (wt, ek) in stale {
            let _ = conn.execute(
                "DELETE FROM overlay_decision WHERE checkout_id = ?1 AND worktree_root = ?2 AND entry_key = ?3",
                params![checkout_id, wt, ek],
            );
        }
    }

    if table_exists(conn, "overlay_edit") {
        let mut stale: Vec<(String, String, String, String)> = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT session_id, worktree_root, rel_path, symbol, updated_at \
             FROM overlay_edit WHERE checkout_id = ?1",
        ) {
            if let Ok(rows) = stmt.query_map([checkout_id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            }) {
                for (sid, wt, rp, sym, ts) in rows.flatten() {
                    if !is_session_active(&sid, ts, now_unix, liveness) {
                        stale.push((sid, wt, rp, sym));
                    }
                }
            }
        }
        for (sid, wt, rp, sym) in stale {
            let _ = conn.execute(
                "DELETE FROM overlay_edit \
                 WHERE checkout_id = ?1 AND session_id = ?2 AND worktree_root = ?3 AND rel_path = ?4 AND symbol = ?5",
                params![checkout_id, sid, wt, rp, sym],
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Incremental Writers
// ---------------------------------------------------------------------------

/// Upsert an active `taken` claim on `entry_key` in `overlay_claim`.
pub fn upsert_claim(
    checkout: &Path,
    entry_key: &str,
    box_key: &str,
    title: &str,
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    conn.execute(
        "INSERT INTO overlay_claim \
         (checkout_id, entry_key, box_key, session_id, worktree_root, title, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(checkout_id, entry_key) DO UPDATE SET \
             box_key = excluded.box_key, \
             session_id = excluded.session_id, \
             worktree_root = excluded.worktree_root, \
             title = excluded.title, \
             updated_at = excluded.updated_at",
        params![
            loc.checkout_id,
            entry_key,
            box_key,
            ctx.caller_session(),
            loc.worktree_root,
            title,
            ctx.now_unix,
        ],
    )?;
    Ok(())
}

/// Remove an `entry_key` claim from `overlay_claim` (when closed, promoted, or moved off `taken`).
/// Never creates `overlay.db` if it does not already exist on disk.
pub fn remove_claim(checkout: &Path, entry_key: &str, ctx: &OverlayContext) -> anyhow::Result<()> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    if !std::fs::symlink_metadata(&loc.db_path).is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    conn.execute(
        "DELETE FROM overlay_claim WHERE checkout_id = ?1 AND entry_key = ?2",
        params![loc.checkout_id, entry_key],
    )?;
    Ok(())
}

/// Upsert a live `scratch --kind plan` into `overlay_plan`.
pub fn upsert_plan(
    checkout: &Path,
    scratch_session_id: &str,
    scratch_key: &str,
    title: &str,
    anchors: &[String],
    rels: &[(String, String)],
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    let anchors_json = serde_json::to_string(anchors)?;
    let rels_json = serde_json::to_string(rels)?;
    conn.execute(
        "INSERT INTO overlay_plan \
         (checkout_id, session_id, scratch_key, worktree_root, title, anchors_json, rels_json, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
         ON CONFLICT(checkout_id, session_id, scratch_key) DO UPDATE SET \
             worktree_root = excluded.worktree_root, \
             title = excluded.title, \
             anchors_json = excluded.anchors_json, \
             rels_json = excluded.rels_json, \
             updated_at = excluded.updated_at",
        params![
            loc.checkout_id,
            scratch_session_id,
            scratch_key,
            loc.worktree_root,
            title,
            anchors_json,
            rels_json,
            ctx.now_unix,
        ],
    )?;
    Ok(())
}

/// Delete one closed or promoted plan from `overlay_plan`.
/// Never creates `overlay.db` if it does not already exist on disk.
pub fn remove_plan(
    checkout: &Path,
    scratch_session_id: &str,
    scratch_key: &str,
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    if !std::fs::symlink_metadata(&loc.db_path).is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    conn.execute(
        "DELETE FROM overlay_plan \
         WHERE checkout_id = ?1 AND session_id = ?2 AND scratch_key = ?3",
        params![loc.checkout_id, scratch_session_id, scratch_key],
    )?;
    Ok(())
}

/// Delete all `overlay_plan` rows for `scratch_session_id` (when `scratch end` removes its box).
/// Never creates `overlay.db` if it does not already exist on disk.
pub fn remove_session_plans(
    checkout: &Path,
    scratch_session_id: &str,
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    if !std::fs::symlink_metadata(&loc.db_path).is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    conn.execute(
        "DELETE FROM overlay_plan WHERE checkout_id = ?1 AND session_id = ?2",
        params![loc.checkout_id, scratch_session_id],
    )?;
    Ok(())
}

/// Parameters for upserting a live `judged` entry into `overlay_decision`.
pub struct UpsertDecision<'a> {
    pub entry_key: &'a str,
    pub box_key: &'a str,
    pub entry_kind: &'a str,
    pub status: &'a str,
    pub title: &'a str,
    pub anchors: &'a [String],
    pub conflicts_with: &'a [String],
    pub distinct_from: &'a [String],
}

/// Upsert a live (`proposed` or `in_force`) `judged` entry for the caller's worktree.
pub fn upsert_decision(
    checkout: &Path,
    dec: &UpsertDecision<'_>,
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    let anchors_json = serde_json::to_string(dec.anchors)?;
    let conflicts_json = serde_json::to_string(dec.conflicts_with)?;
    let distinct_json = serde_json::to_string(dec.distinct_from)?;
    conn.execute(
        "INSERT INTO overlay_decision \
         (checkout_id, worktree_root, entry_key, box_key, entry_kind, status, title, session_id, \
          anchors_json, conflicts_json, distinct_json, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12) \
         ON CONFLICT(checkout_id, worktree_root, entry_key) DO UPDATE SET \
             box_key = excluded.box_key, \
             entry_kind = excluded.entry_kind, \
             status = excluded.status, \
             title = excluded.title, \
             session_id = excluded.session_id, \
             anchors_json = excluded.anchors_json, \
             conflicts_json = excluded.conflicts_json, \
             distinct_json = excluded.distinct_json, \
             updated_at = excluded.updated_at",
        params![
            loc.checkout_id,
            loc.worktree_root,
            dec.entry_key,
            dec.box_key,
            dec.entry_kind,
            dec.status,
            dec.title,
            ctx.caller_session(),
            anchors_json,
            conflicts_json,
            distinct_json,
            ctx.now_unix,
        ],
    )?;
    Ok(())
}

/// Remove an ended/superseded/dropped/promoted `judged` entry for the caller's worktree.
/// Never creates `overlay.db` if it does not already exist on disk.
pub fn remove_decision(
    checkout: &Path,
    entry_key: &str,
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    if !std::fs::symlink_metadata(&loc.db_path).is_ok_and(|m| m.is_file()) {
        return Ok(());
    }
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    conn.execute(
        "DELETE FROM overlay_decision \
         WHERE checkout_id = ?1 AND worktree_root = ?2 AND entry_key = ?3",
        params![loc.checkout_id, loc.worktree_root, entry_key],
    )?;
    Ok(())
}

/// Record an observed live file/symbol edit into `overlay_edit`.
/// No-op when `checkout` is outside git or `ctx.session_id` is absent/anonymous.
pub fn record_observed_edit(
    checkout: &Path,
    rel_path: &str,
    symbol: &str,
    tool_name: &str,
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let sid = ctx.caller_session().trim();
    if sid.is_empty() || sid == "anonymous" {
        return Ok(());
    }
    let norm_rel = normalize_rel_path(rel_path);
    if norm_rel.is_empty() {
        return Ok(());
    }
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    let norm_sym = symbol.trim();
    conn.execute(
        "INSERT INTO overlay_edit \
         (checkout_id, session_id, worktree_root, rel_path, symbol, tool_name, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
         ON CONFLICT(checkout_id, session_id, worktree_root, rel_path, symbol) DO UPDATE SET \
             tool_name = excluded.tool_name, \
             updated_at = excluded.updated_at",
        params![
            loc.checkout_id,
            sid,
            loc.worktree_root,
            norm_rel,
            norm_sym,
            tool_name,
            ctx.now_unix,
        ],
    )?;
    Ok(())
}

/// Best-effort helper for `create_file` / `edit_file` / `edit_code` given an absolute edited file
/// path on disk. Resolves the enclosing git root, computes `rel_path`, and records into
/// `overlay_edit`, swallowing all errors so tool execution never fails if `overlay.db` is
/// unreachable.
pub fn record_observed_edit_for_abs_path(
    abs_file: &Path,
    symbol: &str,
    tool_name: &str,
    session_id: Option<&str>,
) {
    let Some(sid) = session_id
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "anonymous")
    else {
        return;
    };
    let parent = abs_file.parent().unwrap_or(abs_file);
    let Some(git_root) = lookup_git_root(parent) else {
        return;
    };
    let canon_root = std::fs::canonicalize(&git_root).unwrap_or(git_root);
    let canon_file = std::fs::canonicalize(abs_file).unwrap_or_else(|_| abs_file.to_path_buf());
    let Ok(rel) = canon_file.strip_prefix(&canon_root) else {
        return;
    };
    let rel_str = crate::util::fs::to_forward_slash(rel);
    let ctx =
        OverlayContext::from_session_and_home(Some(sid.to_owned()), crate::platform::home_dir());
    let _ = record_observed_edit(&canon_root, &rel_str, symbol, tool_name, &ctx);
}

/// Record a batch of observed whole-file edits (`symbol = ""`) for `checkout` in a single SQLite
/// transaction. No-op when `checkout` is outside git, `ctx.session_id` is absent/anonymous, or
/// `rel_paths` normalizes to empty. Works for deleted paths too because `rel_paths` are already
/// checkout-relative and need not exist on disk.
///
/// When `skip_peer_edits_since` is `Some(since_unix)`, any path that another active session
/// already recorded in `overlay_edit` for the same `worktree_root` via a direct edit tool
/// (`tool_name != 'run_command'`) at `updated_at >= since_unix` is skipped so a concurrent peer
/// direct edit landing mid-command is not falsely attributed to a shell snapshot. Overlapping
/// `run_command` sessions do not suppress each other so both record their shell-observed row
/// regardless of finish order.
pub fn record_observed_edits(
    checkout: &Path,
    rel_paths: &[String],
    tool_name: &str,
    skip_peer_edits_since: Option<i64>,
    ctx: &OverlayContext,
) -> anyhow::Result<()> {
    let sid = ctx.caller_session().trim();
    if sid.is_empty() || sid == "anonymous" {
        return Ok(());
    }
    let mut normalized: BTreeSet<String> = rel_paths
        .iter()
        .map(|p| normalize_rel_path(p))
        .filter(|p| !p.is_empty())
        .collect();
    if normalized.is_empty() {
        return Ok(());
    }
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Ok(());
    };
    let conn = open_readwrite_and_prune(&loc, ctx)?;
    if let Some(since_unix) = skip_peer_edits_since {
        let mut peer_recent = BTreeSet::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT rel_path, session_id, updated_at FROM overlay_edit \
             WHERE checkout_id = ?1 AND worktree_root = ?2 AND session_id != ?3 \
               AND tool_name != 'run_command' AND updated_at >= ?4",
        ) {
            if let Ok(rows) = stmt.query_map(
                params![loc.checkout_id, loc.worktree_root, sid, since_unix],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                    ))
                },
            ) {
                for (rp, peer_sid, ts) in rows.flatten() {
                    if is_session_active(&peer_sid, ts, ctx.now_unix, &*ctx.liveness) {
                        peer_recent.insert(rp);
                    }
                }
            }
        }
        normalized.retain(|p| !peer_recent.contains(p));
        if normalized.is_empty() {
            return Ok(());
        }
    }
    let tx = conn.unchecked_transaction()?;
    {
        let mut stmt = tx.prepare(
            "INSERT INTO overlay_edit \
             (checkout_id, session_id, worktree_root, rel_path, symbol, tool_name, updated_at) \
             VALUES (?1, ?2, ?3, ?4, '', ?5, ?6) \
             ON CONFLICT(checkout_id, session_id, worktree_root, rel_path, symbol) DO UPDATE SET \
                 tool_name = excluded.tool_name, \
                 updated_at = excluded.updated_at",
        )?;
        for norm_rel in normalized {
            stmt.execute(params![
                loc.checkout_id,
                sid,
                loc.worktree_root,
                norm_rel,
                tool_name,
                ctx.now_unix,
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Best-effort batch helper for `run_command` given a checkout root and repo-relative changed
/// paths. Swallows all errors so shell execution never fails if `overlay.db` is unreachable.
pub fn record_observed_edits_for_checkout(
    checkout: &Path,
    rel_paths: &[String],
    tool_name: &str,
    session_id: Option<&str>,
    skip_peer_edits_since: Option<i64>,
) {
    if rel_paths.is_empty() {
        return;
    }
    let Some(sid) = session_id
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "anonymous")
    else {
        return;
    };
    let canon_root = std::fs::canonicalize(checkout).unwrap_or_else(|_| checkout.to_path_buf());
    let ctx =
        OverlayContext::from_session_and_home(Some(sid.to_owned()), crate::platform::home_dir());
    let _ = record_observed_edits(
        &canon_root,
        rel_paths,
        tool_name,
        skip_peer_edits_since,
        &ctx,
    );
}

#[cfg(test)]
pub(crate) fn active_edits_readonly(checkout: &Path, ctx: &OverlayContext) -> Vec<OverlayEdit> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Vec::new();
    };
    let Some(conn) = open_readonly(&loc) else {
        return Vec::new();
    };
    load_active_edits(&conn, &loc.checkout_id, ctx)
}

// ---------------------------------------------------------------------------
// Strictly Zero-Write Readers
// ---------------------------------------------------------------------------

/// Look up an active `overlay_claim` for `entry_key` in `checkout` (zero writes on disk).
pub fn find_active_claim_readonly(
    checkout: &Path,
    entry_key: &str,
    ctx: &OverlayContext,
) -> Option<OverlayClaim> {
    let loc = resolve_location(checkout, ctx.resident_root.as_deref())?;
    let conn = open_readonly(&loc)?;
    if !table_exists(&conn, "overlay_claim") {
        return None;
    }
    let claim = conn
        .query_row(
            "SELECT checkout_id, entry_key, box_key, session_id, worktree_root, title, updated_at \
             FROM overlay_claim WHERE checkout_id = ?1 AND entry_key = ?2",
            params![loc.checkout_id, entry_key],
            |r| {
                Ok(OverlayClaim {
                    checkout_id: r.get(0)?,
                    entry_key: r.get(1)?,
                    box_key: r.get(2)?,
                    session_id: r.get(3)?,
                    worktree_root: r.get(4)?,
                    title: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            },
        )
        .ok()?;
    is_session_active(
        &claim.session_id,
        claim.updated_at,
        ctx.now_unix,
        &*ctx.liveness,
    )
    .then_some(claim)
}

/// Return all active claimed `entry_key`s in `overlay_claim` for `checkout` (zero writes on disk).
pub fn active_claimed_keys_readonly(checkout: &Path, ctx: &OverlayContext) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return out;
    };
    let Some(conn) = open_readonly(&loc) else {
        return out;
    };
    if !table_exists(&conn, "overlay_claim") {
        return out;
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT entry_key, session_id, updated_at FROM overlay_claim WHERE checkout_id = ?1",
    ) else {
        return out;
    };
    let Ok(rows) = stmt.query_map([&loc.checkout_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    }) else {
        return out;
    };
    for (ek, sid, ts) in rows.flatten() {
        if is_session_active(&sid, ts, ctx.now_unix, &*ctx.liveness) {
            out.insert(ek);
        }
    }
    out
}

/// Load active `overlay_decision` rows from **other** live worktrees of the same repository using
/// an already-resolved [`OverlayLocation`] and open read-only SQLite connection. Verifies the
/// sibling entry file still exists on disk and reflects its current frontmatter status (so deleted,
/// reverted, archived, or hand-edited entries never phantom-block writes). Strictly zero writes.
fn load_active_sibling_decisions(
    conn: &Connection,
    loc: &OverlayLocation,
    ctx: &OverlayContext,
) -> Vec<OverlayDecision> {
    let mut out = Vec::new();
    if !table_exists(conn, "overlay_decision") {
        return out;
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT checkout_id, worktree_root, entry_key, box_key, entry_kind, status, title, \
                session_id, anchors_json, conflicts_json, distinct_json, updated_at \
         FROM overlay_decision \
         WHERE checkout_id = ?1 \
         ORDER BY entry_key ASC, worktree_root ASC",
    ) else {
        return out;
    };
    let Ok(rows) = stmt.query_map([&loc.checkout_id], |r| {
        let anchors_raw: String = r.get(8)?;
        let conflicts_raw: String = r.get(9)?;
        let distinct_raw: String = r.get(10)?;
        Ok(OverlayDecision {
            checkout_id: r.get(0)?,
            worktree_root: r.get(1)?,
            entry_key: r.get(2)?,
            box_key: r.get(3)?,
            entry_kind: r.get(4)?,
            status: r.get(5)?,
            title: r.get(6)?,
            session_id: r.get(7)?,
            anchors: serde_json::from_str(&anchors_raw).unwrap_or_default(),
            conflicts_with: serde_json::from_str(&conflicts_raw).unwrap_or_default(),
            distinct_from: serde_json::from_str(&distinct_raw).unwrap_or_default(),
            updated_at: r.get(11)?,
        })
    }) else {
        return out;
    };
    for mut dec in rows.flatten() {
        if dec.worktree_root == loc.worktree_root {
            continue;
        }
        if !Path::new(&dec.worktree_root).is_dir() {
            continue;
        }
        if !is_session_active(
            &dec.session_id,
            dec.updated_at,
            ctx.now_unix,
            &*ctx.liveness,
        ) {
            continue;
        }
        let Some(disk_status) =
            sibling_decision_disk_status(&dec.worktree_root, &dec.box_key, &dec.entry_key)
        else {
            continue;
        };
        if matches!(disk_status.as_str(), "dropped" | "superseded" | "promoted") {
            continue;
        }
        dec.status = disk_status;
        out.push(dec);
    }
    out
}

/// Return active `overlay_decision` rows from **other** live worktrees of the same repository
/// (`row.worktree_root != current_worktree_root`, `Path::new(&row.worktree_root).is_dir()`, and
/// entry file still present on disk with a live status). Strictly zero writes on disk.
pub fn active_sibling_decisions_readonly(
    checkout: &Path,
    ctx: &OverlayContext,
) -> Vec<OverlayDecision> {
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return Vec::new();
    };
    let Some(conn) = open_readonly(&loc) else {
        return Vec::new();
    };
    load_active_sibling_decisions(&conn, &loc, ctx)
}

fn load_active_plans(
    conn: &Connection,
    checkout_id: &str,
    ctx: &OverlayContext,
) -> Vec<OverlayPlan> {
    let mut out = Vec::new();
    if !table_exists(conn, "overlay_plan") {
        return out;
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT checkout_id, session_id, scratch_key, worktree_root, title, \
                anchors_json, rels_json, updated_at \
         FROM overlay_plan WHERE checkout_id = ?1 \
         ORDER BY updated_at DESC, session_id ASC, scratch_key ASC",
    ) else {
        return out;
    };
    let Ok(rows) = stmt.query_map([checkout_id], |r| {
        let anchors_raw: String = r.get(5)?;
        let rels_raw: String = r.get(6)?;
        Ok(OverlayPlan {
            checkout_id: r.get(0)?,
            session_id: r.get(1)?,
            scratch_key: r.get(2)?,
            worktree_root: r.get(3)?,
            title: r.get(4)?,
            anchors: serde_json::from_str(&anchors_raw).unwrap_or_default(),
            rels: serde_json::from_str(&rels_raw).unwrap_or_default(),
            updated_at: r.get(7)?,
        })
    }) else {
        return out;
    };
    for plan in rows.flatten() {
        if is_session_active(
            &plan.session_id,
            plan.updated_at,
            ctx.now_unix,
            &*ctx.liveness,
        ) {
            out.push(plan);
        }
    }
    out
}

fn load_active_claims(
    conn: &Connection,
    checkout_id: &str,
    ctx: &OverlayContext,
) -> Vec<OverlayClaim> {
    let mut out = Vec::new();
    if !table_exists(conn, "overlay_claim") {
        return out;
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT checkout_id, entry_key, box_key, session_id, worktree_root, title, updated_at \
         FROM overlay_claim WHERE checkout_id = ?1 \
         ORDER BY updated_at DESC, entry_key ASC",
    ) else {
        return out;
    };
    let Ok(rows) = stmt.query_map([checkout_id], |r| {
        Ok(OverlayClaim {
            checkout_id: r.get(0)?,
            entry_key: r.get(1)?,
            box_key: r.get(2)?,
            session_id: r.get(3)?,
            worktree_root: r.get(4)?,
            title: r.get(5)?,
            updated_at: r.get(6)?,
        })
    }) else {
        return out;
    };
    for claim in rows.flatten() {
        if is_session_active(
            &claim.session_id,
            claim.updated_at,
            ctx.now_unix,
            &*ctx.liveness,
        ) {
            out.push(claim);
        }
    }
    out
}

fn load_active_edits(
    conn: &Connection,
    checkout_id: &str,
    ctx: &OverlayContext,
) -> Vec<OverlayEdit> {
    let mut out = Vec::new();
    if !table_exists(conn, "overlay_edit") {
        return out;
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT checkout_id, session_id, worktree_root, rel_path, symbol, tool_name, updated_at \
         FROM overlay_edit WHERE checkout_id = ?1 \
         ORDER BY updated_at DESC, rel_path ASC, symbol ASC",
    ) else {
        return out;
    };
    let Ok(rows) = stmt.query_map([checkout_id], |r| {
        Ok(OverlayEdit {
            checkout_id: r.get(0)?,
            session_id: r.get(1)?,
            worktree_root: r.get(2)?,
            rel_path: r.get(3)?,
            symbol: r.get(4)?,
            tool_name: r.get(5)?,
            updated_at: r.get(6)?,
        })
    }) else {
        return out;
    };
    for edit in rows.flatten() {
        if is_session_active(
            &edit.session_id,
            edit.updated_at,
            ctx.now_unix,
            &*ctx.liveness,
        ) {
            out.push(edit);
        }
    }
    out
}

/// Query parameters for matching active peer activity on write (`add`/`edit`/`reaffirm`) or `show`.
pub struct PeerActivityQuery<'a> {
    pub self_key: &'a str,
    pub anchors: &'a [String],
    pub rel_targets: &'a BTreeSet<String>,
}

/// Inspect active peer rows in `overlay.db` (`overlay_claim`, `overlay_plan`, `overlay_decision`,
/// `overlay_edit`) overlapping `query`. Strictly read-only (zero writes on disk).
pub fn query_peer_activity_readonly(
    checkout: &Path,
    query: &PeerActivityQuery<'_>,
    ctx: &OverlayContext,
) -> Vec<PeerActivityItem> {
    let mut items = Vec::new();
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return items;
    };
    let Some(conn) = open_readonly(&loc) else {
        return items;
    };
    let caller_sid = ctx.caller_session();

    // 1. Active peer claims on `self_key` or any of `query.rel_targets`.
    for claim in load_active_claims(&conn, &loc.checkout_id, ctx) {
        if !is_peer(
            &claim.session_id,
            &claim.worktree_root,
            caller_sid,
            &loc.worktree_root,
        ) {
            continue;
        }
        let matches_self = !query.self_key.is_empty() && claim.entry_key == query.self_key;
        let matches_rel = query.rel_targets.contains(&claim.entry_key);
        if !matches_self && !matches_rel {
            continue;
        }
        let wt_base = worktree_basename(&claim.worktree_root);
        let why = if matches_self {
            format!("claimed in worktree {wt_base}")
        } else {
            format!("related item claimed in worktree {wt_base}")
        };
        items.push(PeerActivityItem {
            kind: "claim".to_owned(),
            session: claim.session_id.clone(),
            session_short: short_session_label(&claim.session_id),
            worktree: claim.worktree_root.clone(),
            key: Some(claim.entry_key.clone()),
            collection: Some(claim.box_key.clone()),
            title: (!claim.title.is_empty()).then_some(claim.title),
            target: claim.entry_key,
            why,
        });
        if items.len() >= MAX_PEER_ACTIVITY {
            return items;
        }
    }

    // 2. Active peer `scratch --kind plan` overlapping anchors or relation targets.
    for plan in load_active_plans(&conn, &loc.checkout_id, ctx) {
        if !is_peer(
            &plan.session_id,
            &plan.worktree_root,
            caller_sid,
            &loc.worktree_root,
        ) {
            continue;
        }
        let matched_anchor = plan.anchors.iter().find(|pa| {
            query
                .anchors
                .iter()
                .any(|ma| overlay_anchors_overlap(ma, pa))
        });
        let matched_rel = plan.rels.iter().find(|(_rel, tgt)| {
            (!query.self_key.is_empty() && tgt == query.self_key) || query.rel_targets.contains(tgt)
        });
        let (target, why) = match (matched_anchor, matched_rel) {
            (Some(anc), Some((rel, tgt))) => (
                anc.clone(),
                format!("scratch plan anchors {anc} and links {rel}=[[{tgt}]]"),
            ),
            (Some(anc), None) => (anc.clone(), format!("scratch plan anchors {anc}")),
            (None, Some((rel, tgt))) => {
                (tgt.clone(), format!("scratch plan links {rel}=[[{tgt}]]"))
            }
            (None, None) => continue,
        };
        items.push(PeerActivityItem {
            kind: "plan".to_owned(),
            session: plan.session_id.clone(),
            session_short: short_session_label(&plan.session_id),
            worktree: plan.worktree_root,
            key: Some(plan.scratch_key),
            collection: None,
            title: (!plan.title.is_empty()).then_some(plan.title),
            target,
            why,
        });
        if items.len() >= MAX_PEER_ACTIVITY {
            return items;
        }
    }

    // 3. Active sibling-worktree `overlay_decision` rows overlapping anchors or entry keys.
    for dec in load_active_sibling_decisions(&conn, &loc, ctx) {
        let matched_anchor = dec.anchors.iter().find(|da| {
            query
                .anchors
                .iter()
                .any(|ma| overlay_anchors_overlap(ma, da))
        });
        let matches_key = (!query.self_key.is_empty()
            && (dec.entry_key == query.self_key
                || dec.conflicts_with.iter().any(|c| c == query.self_key)))
            || query.rel_targets.contains(&dec.entry_key);
        let wt_base = worktree_basename(&dec.worktree_root);
        let (target, why) = match (matched_anchor, matches_key) {
            (Some(anc), _) => (
                anc.clone(),
                format!(
                    "unmerged {} ({}) in worktree {wt_base} anchors {anc}",
                    dec.entry_kind, dec.status
                ),
            ),
            (None, true) => (
                dec.entry_key.clone(),
                format!(
                    "unmerged {} ({}) in worktree {wt_base}",
                    dec.entry_kind, dec.status
                ),
            ),
            (None, false) => continue,
        };
        items.push(PeerActivityItem {
            kind: "decision".to_owned(),
            session: dec.session_id.clone(),
            session_short: short_session_label(&dec.session_id),
            worktree: dec.worktree_root,
            key: Some(dec.entry_key),
            collection: Some(dec.box_key),
            title: (!dec.title.is_empty()).then_some(dec.title),
            target,
            why,
        });
        if items.len() >= MAX_PEER_ACTIVITY {
            return items;
        }
    }

    // 4. Active peer observed file/symbol edits overlapping `query.anchors`.
    if !query.anchors.is_empty() {
        for edit in load_active_edits(&conn, &loc.checkout_id, ctx) {
            if !is_peer(
                &edit.session_id,
                &edit.worktree_root,
                caller_sid,
                &loc.worktree_root,
            ) {
                continue;
            }
            let edit_target = if edit.symbol.is_empty() {
                edit.rel_path.clone()
            } else {
                format!("{}#{}", edit.rel_path, edit.symbol)
            };
            if !query
                .anchors
                .iter()
                .any(|ma| overlay_anchors_overlap(ma, &edit_target))
            {
                continue;
            }
            let wt_base = worktree_basename(&edit.worktree_root).to_owned();
            let why = if edit.tool_name == "run_command" {
                format!("changed during run_command on {edit_target} in worktree {wt_base}")
            } else {
                format!(
                    "active {} on {edit_target} in worktree {wt_base}",
                    edit.tool_name
                )
            };
            items.push(PeerActivityItem {
                kind: "edit".to_owned(),
                session: edit.session_id.clone(),
                session_short: short_session_label(&edit.session_id),
                worktree: edit.worktree_root,
                key: None,
                collection: None,
                title: None,
                target: edit_target,
                why,
            });
            if items.len() >= MAX_PEER_ACTIVITY {
                return items;
            }
        }
    }

    items
}

/// Active peer collision on a specific `rel_path` (and optional touched `symbols`) for Post-S2
/// Tier 1 path delivery (`delivery.rs` § 8.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeerPathCollision {
    pub ledger_key: String,
    pub symbol_match: bool,
    pub sort_key: String,
    pub line: String,
    pub min_identity_bytes: usize,
}

fn path_and_symbols_match(target: &str, norm_path: &str, symbols: &[&str]) -> Option<bool> {
    let (tp, tf) = split_anchor_target(target);
    if tp != norm_path {
        return None;
    }
    let sym_match = match tf.as_deref() {
        Some(frag) if !symbols.is_empty() => symbols
            .iter()
            .any(|s| !s.trim().is_empty() && fragments_overlap(Some(frag), Some(s.trim()))),
        _ => false,
    };
    Some(sym_match)
}

/// Query active peer `overlay.db` collisions (`overlay_plan` anchors, sibling-worktree
/// `overlay_decision` anchors, `overlay_edit`) on `rel_path` / `symbols` (zero writes on disk).
pub fn query_peer_path_collisions_readonly(
    checkout: &Path,
    rel_path: &str,
    symbols: &[&str],
    ctx: &OverlayContext,
) -> Vec<PeerPathCollision> {
    let mut out = Vec::new();
    let norm_path = normalize_rel_path(rel_path);
    if norm_path.is_empty() {
        return out;
    }
    let Some(loc) = resolve_location(checkout, ctx.resident_root.as_deref()) else {
        return out;
    };
    let Some(conn) = open_readonly(&loc) else {
        return out;
    };
    let caller_sid = ctx.caller_session();

    // 1. Sibling-worktree live `overlay_decision` anchors on `norm_path`.
    for dec in load_active_sibling_decisions(&conn, &loc, ctx) {
        if !is_in_force_status(&dec.status) && dec.status != "proposed" {
            continue;
        }
        let mut hit_file = false;
        let mut hit_sym: Option<String> = None;
        for anc in &dec.anchors {
            if let Some(sym_match) = path_and_symbols_match(anc, &norm_path, symbols) {
                hit_file = true;
                if sym_match && hit_sym.is_none() {
                    hit_sym = split_anchor_target(anc).1;
                }
            }
        }
        if !hit_file {
            continue;
        }
        let wt_base = worktree_basename(&dec.worktree_root);
        let id_prefix = format!(
            "- [PEER DECISION in {wt_base}] {} {}",
            dec.box_key, dec.entry_key
        );
        let sym_tag = hit_sym
            .as_deref()
            .map(|f| format!(" (#{f})"))
            .unwrap_or_default();
        let min_identity_bytes = id_prefix.len();
        out.push(PeerPathCollision {
            ledger_key: format!("overlay:decision:{wt_base}:{}", dec.entry_key),
            symbol_match: hit_sym.is_some(),
            sort_key: format!("0:{}:{}", dec.box_key, dec.entry_key),
            line: format!("{id_prefix}{sym_tag}: {} ({})", dec.title, dec.status),
            min_identity_bytes,
        });
    }

    // 2. Peer `overlay_plan` anchors on `norm_path`.
    for plan in load_active_plans(&conn, &loc.checkout_id, ctx) {
        if !is_peer(
            &plan.session_id,
            &plan.worktree_root,
            caller_sid,
            &loc.worktree_root,
        ) {
            continue;
        }
        let mut hit_file = false;
        let mut hit_sym: Option<String> = None;
        for anc in &plan.anchors {
            if let Some(sym_match) = path_and_symbols_match(anc, &norm_path, symbols) {
                hit_file = true;
                if sym_match && hit_sym.is_none() {
                    hit_sym = split_anchor_target(anc).1;
                }
            }
        }
        if !hit_file {
            continue;
        }
        let who = short_session_label(&plan.session_id);
        let id_prefix = format!("- [PEER PLAN session {who}] {}", plan.scratch_key);
        let sym_tag = hit_sym
            .as_deref()
            .map(|f| format!(" (#{f})"))
            .unwrap_or_default();
        let min_identity_bytes = id_prefix.len();
        out.push(PeerPathCollision {
            ledger_key: format!("overlay:plan:{}:{}", plan.session_id, plan.scratch_key),
            symbol_match: hit_sym.is_some(),
            sort_key: format!("1:{}:{}", plan.session_id, plan.scratch_key),
            line: format!("{id_prefix}{sym_tag}: {}", plan.title),
            min_identity_bytes,
        });
    }

    // 3. Peer `overlay_edit` rows on `norm_path`.
    for edit in load_active_edits(&conn, &loc.checkout_id, ctx) {
        if !is_peer(
            &edit.session_id,
            &edit.worktree_root,
            caller_sid,
            &loc.worktree_root,
        ) {
            continue;
        }
        if edit.rel_path != norm_path {
            continue;
        }
        let sym_match = !edit.symbol.is_empty()
            && !symbols.is_empty()
            && symbols.iter().any(|s| {
                !s.trim().is_empty() && fragments_overlap(Some(&edit.symbol), Some(s.trim()))
            });
        let who = short_session_label(&edit.session_id);
        let target_disp = if edit.symbol.is_empty() {
            edit.rel_path.clone()
        } else {
            format!("{}#{}", edit.rel_path, edit.symbol)
        };
        let id_prefix = format!("- [PEER EDIT session {who}] {target_disp}");
        let min_identity_bytes = id_prefix.len();
        let wt_base = worktree_basename(&edit.worktree_root);
        let detail = if edit.tool_name == "run_command" {
            format!("changed during run_command in {wt_base}")
        } else {
            format!("active {} in {wt_base}", edit.tool_name)
        };
        out.push(PeerPathCollision {
            ledger_key: format!("overlay:edit:{}:{target_disp}", edit.session_id),
            symbol_match: sym_match,
            sort_key: format!("2:{}:{target_disp}", edit.session_id),
            line: format!("{id_prefix}: {detail}"),
            min_identity_bytes,
        });
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn git(dir: &Path, args: &[&str]) {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(dir);
        for v in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(v);
        }
        let s = cmd.args(args).status().unwrap();
        assert!(s.success(), "git {args:?}");
    }

    fn init_repo(parent: &Path, name: &str) -> PathBuf {
        let dir = parent.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "-q"]);
        git(&dir, &["config", "user.email", "t@t"]);
        git(&dir, &["config", "user.name", "t"]);
        git(&dir, &["commit", "-q", "--allow-empty", "-m", "init"]);
        dir.canonicalize().unwrap()
    }

    fn ctx_with(
        resident: &Path,
        sid: Option<&str>,
        now_unix: i64,
        probe: impl Fn(&str) -> OverlayLiveness + Send + Sync + 'static,
    ) -> OverlayContext {
        OverlayContext::new(
            Some(resident.to_path_buf()),
            sid.map(str::to_owned),
            Arc::new(probe),
            now_unix,
        )
    }

    #[test]
    fn readonly_queries_create_zero_directories_or_sqlite_files_when_absent_or_outside_git() {
        let tmp = tempfile::tempdir().unwrap();
        let non_git = tmp.path().join("plain");
        std::fs::create_dir_all(&non_git).unwrap();
        let main = init_repo(tmp.path(), "repo");
        let resident = tmp.path().join("resident");
        let ctx = ctx_with(&resident, Some("sess-a"), 1_000_000, |_| {
            OverlayLiveness::Live
        });

        // Non-git directory degrades cleanly with zero errors and zero disk writes.
        assert!(active_claimed_keys_readonly(&non_git, &ctx).is_empty());
        assert!(upsert_claim(&non_git, "t1", "runtime/tasks", "Title", &ctx).is_ok());
        assert!(!resident.exists());

        // Read queries on a real git checkout before first write MUST NOT create `<resident>/repo`
        // or `overlay.db` / `-wal` / `-shm`.
        assert!(find_active_claim_readonly(&main, "t1", &ctx).is_none());
        assert!(active_claimed_keys_readonly(&main, &ctx).is_empty());
        assert!(active_sibling_decisions_readonly(&main, &ctx).is_empty());
        assert!(query_peer_activity_readonly(
            &main,
            &PeerActivityQuery {
                self_key: "t1",
                anchors: &["src/auth.rs#verify".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &ctx,
        )
        .is_empty());
        assert!(
            query_peer_path_collisions_readonly(&main, "src/auth.rs", &["verify"], &ctx).is_empty()
        );
        assert!(
            !resident.exists(),
            "zero-write read invariant violated: {} was created!",
            resident.display()
        );
    }

    #[test]
    fn linked_worktrees_share_overlay_while_unrelated_same_named_repos_stay_isolated() {
        let tmp = tempfile::tempdir().unwrap();
        let resident = tmp.path().join("resident");
        let repo_a = init_repo(&tmp.path().join("org-a"), "service");
        let wt_a2 = tmp.path().join("org-a/wt-feature");
        git(
            &repo_a,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat",
                wt_a2.to_str().unwrap(),
            ],
        );
        let wt_a2 = wt_a2.canonicalize().unwrap();

        // Second completely unrelated repository that also happens to have folder name `service`!
        let repo_b = init_repo(&tmp.path().join("org-b"), "service");

        let ctx_s1 = ctx_with(&resident, Some("sess-11111111"), 10_000, |_| {
            OverlayLiveness::Live
        });
        let ctx_s2 = ctx_with(&resident, Some("sess-22222222"), 10_005, |_| {
            OverlayLiveness::Live
        });

        // Both `repo_a`, `wt_a2`, and `repo_b` map to `<resident>/service/overlay.db`,
        // disambiguated by `checkout_id`!
        let loc_a = resolve_location(&repo_a, Some(&resident)).unwrap();
        let loc_wt = resolve_location(&wt_a2, Some(&resident)).unwrap();
        let loc_b = resolve_location(&repo_b, Some(&resident)).unwrap();
        assert_eq!(loc_a.db_path, loc_wt.db_path);
        assert_eq!(loc_a.db_path, loc_b.db_path);
        assert_eq!(loc_a.checkout_id, loc_wt.checkout_id);
        assert_ne!(loc_a.checkout_id, loc_b.checkout_id);

        upsert_claim(
            &wt_a2,
            "2026-12-24-task-1",
            "runtime/tasks",
            "Task 1",
            &ctx_s1,
        )
        .unwrap();
        let wt_adr_path = wt_a2.join("docs/boxes/knowledge/adr/2026-12-24-adr-auth.md");
        std::fs::create_dir_all(wt_adr_path.parent().unwrap()).unwrap();
        std::fs::write(
            &wt_adr_path,
            "---\nentry_kind: decision\ntitle: Verify JWT in auth\nstatus: accepted\nstatus_since: 2026-12-24\ncreated: 2026-12-24\n---\nVerify JWT.\n",
        )
        .unwrap();
        upsert_decision(
            &wt_a2,
            &UpsertDecision {
                entry_key: "2026-12-24-adr-auth",
                box_key: "knowledge/adr",
                entry_kind: "decision",
                status: "accepted",
                title: "Verify JWT in auth",
                anchors: &["src/auth.rs#verify".to_owned()],
                conflicts_with: &[],
                distinct_from: &[],
            },
            &ctx_s1,
        )
        .unwrap();

        // Visible immediately in `repo_a` (sibling worktree of `wt_a2`):
        assert!(active_claimed_keys_readonly(&repo_a, &ctx_s2).contains("2026-12-24-task-1"));
        let sib_decs = active_sibling_decisions_readonly(&repo_a, &ctx_s2);
        assert_eq!(sib_decs.len(), 1);
        assert_eq!(sib_decs[0].entry_key, "2026-12-24-adr-auth");

        // Completely invisible in unrelated `repo_b` despite sharing `<resident>/service/overlay.db`!
        assert!(active_claimed_keys_readonly(&repo_b, &ctx_s2).is_empty());
        assert!(active_sibling_decisions_readonly(&repo_b, &ctx_s2).is_empty());
    }

    #[test]
    fn liveness_filter_immediately_ignores_dead_and_stale_unknown_sessions_and_prunes_on_write() {
        let tmp = tempfile::tempdir().unwrap();
        let resident = tmp.path().join("resident");
        let main = init_repo(tmp.path(), "main");

        let probe = |sid: &str| match sid {
            "live-sess" => OverlayLiveness::Live,
            "dead-sess" => OverlayLiveness::Dead,
            _ => OverlayLiveness::Unknown,
        };

        // Write rows at t = 1_000 for live-sess, dead-sess, and codex-unknown.
        for (sid, key) in [
            ("live-sess", "task-live"),
            ("dead-sess", "task-dead"),
            ("_codex-thread1", "task-unknown"),
        ] {
            let wctx = ctx_with(&resident, Some(sid), 1_000, probe);
            upsert_claim(&main, key, "runtime/tasks", key, &wctx).unwrap();
        }

        // At t = 1_500 (< 3600s): `live-sess` and `_codex-thread1` (Unknown, age 500s) are active;
        // `dead-sess` is immediately ignored on read!
        let rctx_fresh = ctx_with(&resident, Some("observer"), 1_500, probe);
        let fresh_keys = active_claimed_keys_readonly(&main, &rctx_fresh);
        assert!(fresh_keys.contains("task-live"));
        assert!(fresh_keys.contains("task-unknown"));
        assert!(!fresh_keys.contains("task-dead"), "{fresh_keys:?}");

        // At t = 5_000 (age = 4000s >= 3600s): `live-sess` stays active (process still running!),
        // while `_codex-thread1` (`Unknown` >= 3600s idle) expires automatically!
        let rctx_later = ctx_with(&resident, Some("observer"), 5_000, probe);
        let later_keys = active_claimed_keys_readonly(&main, &rctx_later);
        assert_eq!(
            later_keys,
            BTreeSet::from(["task-live".to_owned()]),
            "{later_keys:?}"
        );

        // Next write opportunistically deletes both `task-dead` and expired `task-unknown` from SQLite!
        upsert_claim(&main, "task-observer", "runtime/tasks", "Obs", &rctx_later).unwrap();
        let loc = resolve_location(&main, Some(&resident)).unwrap();
        let conn = open_readonly(&loc).unwrap();
        let remaining: i64 = conn
            .query_row("SELECT count(*) FROM overlay_claim", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            remaining, 2,
            "only task-live and task-observer should remain"
        );
    }

    #[test]
    fn peer_activity_matches_overlapping_plans_edits_claims_and_excludes_self() {
        let tmp = tempfile::tempdir().unwrap();
        let resident = tmp.path().join("resident");
        let main = init_repo(tmp.path(), "main");

        let peer_ctx = ctx_with(&resident, Some("peer-12345678"), 2_000, |_| {
            OverlayLiveness::Live
        });
        let self_ctx = ctx_with(&resident, Some("self-87654321"), 2_010, |_| {
            OverlayLiveness::Live
        });

        upsert_plan(
            &main,
            "peer-12345678",
            "2026-12-24-refactor-auth",
            "Refactor auth verification",
            &["src/auth.rs#verify".to_owned()],
            &[("implements".to_owned(), "2026-12-01-auth-adr".to_owned())],
            &peer_ctx,
        )
        .unwrap();
        record_observed_edit(&main, "src/auth.rs", "Auth/verify", "edit_code", &peer_ctx).unwrap();

        // Self does NOT see its own plan/edit as peer activity:
        let self_see_own = query_peer_activity_readonly(
            &main,
            &PeerActivityQuery {
                self_key: "2026-12-01-auth-adr",
                anchors: &["src/auth.rs#verify".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert!(self_see_own.is_empty(), "{self_see_own:?}");

        // Peer session sees BOTH the overlapping `scratch` plan and the observed `edit_code`!
        let hits = query_peer_activity_readonly(
            &main,
            &PeerActivityQuery {
                self_key: "2026-12-01-auth-adr",
                anchors: &["src/auth.rs".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &self_ctx,
        );
        assert_eq!(hits.len(), 2, "{hits:?}");
        assert_eq!(hits[0].kind, "plan");
        assert_eq!(hits[1].kind, "edit");
    }

    #[test]
    fn segment_anchors_do_not_falsely_overlap_other_segments_while_symbol_scopes_do() {
        // Distinct Markdown `@segment` anchors on the same file MUST NOT overlap!
        assert!(!overlay_anchors_overlap(
            "CLAUDE.md#@iron-law",
            "CLAUDE.md#@git-workflow"
        ));
        // Same `@segment` or file-level anchor MUST overlap!
        assert!(overlay_anchors_overlap(
            "CLAUDE.md#@iron-law",
            "CLAUDE.md#@iron-law"
        ));
        assert!(overlay_anchors_overlap("CLAUDE.md#@iron-law", "CLAUDE.md"));
        assert!(overlay_anchors_overlap("CLAUDE.md", "CLAUDE.md#@iron-law"));
        // Code symbol scopes (`#sym@signature` vs `#sym@contract` / `#sym`) MUST still overlap!
        assert!(overlay_anchors_overlap(
            "src/db.rs#foo@signature",
            "src/db.rs#foo@contract"
        ));
        assert!(overlay_anchors_overlap(
            "src/db.rs#foo@signature",
            "src/db.rs#foo"
        ));
        assert!(!overlay_anchors_overlap(
            "src/db.rs#foo@signature",
            "src/db.rs#bar@signature"
        ));
    }

    #[test]
    fn sibling_overlay_decision_respects_disk_deletion_and_frontmatter_status_edits() {
        let tmp = tempfile::tempdir().unwrap();
        let resident = tmp.path().join("resident");
        let main = init_repo(tmp.path(), "main");
        let wt_b = tmp.path().join("wt-b");
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat-b",
                wt_b.to_str().unwrap(),
            ],
        );
        let wt_b = wt_b.canonicalize().unwrap();

        let ctx_b = ctx_with(&resident, Some("sess-b"), 10_000, |_| OverlayLiveness::Live);
        let ctx_a = ctx_with(&resident, Some("sess-a"), 10_005, |_| OverlayLiveness::Live);

        let adr_path = wt_b.join("docs/boxes/knowledge/adr/2026-12-24-router-rule.md");
        std::fs::create_dir_all(adr_path.parent().unwrap()).unwrap();
        std::fs::write(
            &adr_path,
            "---\nentry_kind: decision\ntitle: Router rule\nstatus: accepted\nstatus_since: 2026-12-24\ncreated: 2026-12-24\n---\nRule body.\n",
        )
        .unwrap();
        upsert_decision(
            &wt_b,
            &UpsertDecision {
                entry_key: "2026-12-24-router-rule",
                box_key: "knowledge/adr",
                entry_kind: "decision",
                status: "accepted",
                title: "Router rule",
                anchors: &["src/router.rs#dispatch".to_owned()],
                conflicts_with: &[],
                distinct_from: &[],
            },
            &ctx_b,
        )
        .unwrap();

        // Initially visible as `accepted`:
        let sibs = active_sibling_decisions_readonly(&main, &ctx_a);
        assert_eq!(sibs.len(), 1);
        assert_eq!(sibs[0].status, "accepted");

        // Direct on-disk frontmatter edit to `proposed` is reflected immediately on read:
        std::fs::write(
            &adr_path,
            "---\nentry_kind: decision\ntitle: Router rule\nstatus: proposed\nstatus_since: 2026-12-24\ncreated: 2026-12-24\n---\nRule body.\n",
        )
        .unwrap();
        let sibs_prop = active_sibling_decisions_readonly(&main, &ctx_a);
        assert_eq!(sibs_prop.len(), 1);
        assert_eq!(sibs_prop[0].status, "proposed");

        // Direct on-disk deletion drops the decision immediately and next write prunes it:
        std::fs::remove_file(&adr_path).unwrap();
        assert!(active_sibling_decisions_readonly(&main, &ctx_a).is_empty());
        upsert_claim(&main, "trigger-prune", "runtime/tasks", "Prune", &ctx_a).unwrap();
        let loc = resolve_location(&main, Some(&resident)).unwrap();
        let conn = open_readonly(&loc).unwrap();
        let remaining: i64 = conn
            .query_row("SELECT count(*) FROM overlay_decision", [], |r| r.get(0))
            .unwrap();
        assert_eq!(remaining, 0, "deleted entry row must be pruned on write");
    }

    #[test]
    fn record_observed_edits_batches_normalizes_and_handles_deleted_paths_and_non_git() {
        let tmp = tempfile::tempdir().unwrap();
        let resident = tmp.path().join("resident");
        let main = init_repo(tmp.path(), "main");
        let non_git = tmp.path().join("plain");
        std::fs::create_dir_all(&non_git).unwrap();

        let writer_ctx = ctx_with(&resident, Some("sess-writer"), 3_000, |_| {
            OverlayLiveness::Live
        });
        let peer_ctx = ctx_with(&resident, Some("sess-peer"), 3_005, |_| {
            OverlayLiveness::Live
        });
        let anon_ctx = ctx_with(&resident, None, 3_000, |_| OverlayLiveness::Live);

        // Non-git, anonymous, and empty batches create nothing.
        record_observed_edits(
            &non_git,
            &["a.rs".to_owned()],
            "run_command",
            None,
            &writer_ctx,
        )
        .unwrap();
        record_observed_edits(&main, &["a.rs".to_owned()], "run_command", None, &anon_ctx).unwrap();
        record_observed_edits(&main, &[], "run_command", None, &writer_ctx).unwrap();
        assert!(!resident.exists());

        // Batch with duplicates, backslashes, leading `./`, empty string, and a path not on disk.
        record_observed_edits(
            &main,
            &[
                "./src\\new.rs".to_owned(),
                "src/new.rs".to_owned(),
                "gone/deleted.rs".to_owned(),
                "".to_owned(),
            ],
            "run_command",
            None,
            &writer_ctx,
        )
        .unwrap();

        let edits = active_edits_readonly(&main, &peer_ctx);
        let recorded: Vec<(&str, &str, &str)> = edits
            .iter()
            .map(|e| (e.rel_path.as_str(), e.symbol.as_str(), e.tool_name.as_str()))
            .collect();
        assert_eq!(
            recorded,
            vec![
                ("gone/deleted.rs", "", "run_command"),
                ("src/new.rs", "", "run_command"),
            ]
        );

        let hits = query_peer_activity_readonly(
            &main,
            &PeerActivityQuery {
                self_key: "",
                anchors: &["gone/deleted.rs".to_owned()],
                rel_targets: &BTreeSet::new(),
            },
            &peer_ctx,
        );
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].kind, "edit");
        assert!(
            hits[0].why.contains("changed during run_command"),
            "{hits:?}"
        );

        let collisions =
            query_peer_path_collisions_readonly(&main, "gone/deleted.rs", &[], &peer_ctx);
        assert_eq!(collisions.len(), 1, "{collisions:?}");
        assert!(
            collisions[0].line.contains("changed during run_command"),
            "{collisions:?}"
        );
    }

    #[test]
    fn record_observed_edits_skips_paths_recorded_by_concurrent_peer_in_same_worktree() {
        let tmp = tempfile::tempdir().unwrap();
        let resident = tmp.path().join("resident");
        let main = init_repo(tmp.path(), "main");
        let wt_b = tmp.path().join("wt-b");
        git(
            &main,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat-b",
                wt_b.to_str().unwrap(),
            ],
        );
        let wt_b = wt_b.canonicalize().unwrap();

        // Peer A edits `earlier.rs` before the shell command starts, `concurrent.rs` during it
        // (same worktree), and `other_wt.rs` during it in a different worktree.
        let peer_early = ctx_with(&resident, Some("sess-peer"), 4_900, |_| {
            OverlayLiveness::Live
        });
        let peer_during = ctx_with(&resident, Some("sess-peer"), 5_000, |_| {
            OverlayLiveness::Live
        });
        let peer_other_wt = ctx_with(&resident, Some("sess-peer"), 5_005, |_| {
            OverlayLiveness::Live
        });
        record_observed_edit(&main, "earlier.rs", "", "edit_file", &peer_early).unwrap();
        record_observed_edit(&main, "concurrent.rs", "", "edit_file", &peer_during).unwrap();
        record_observed_edit(&wt_b, "other_wt.rs", "", "edit_file", &peer_other_wt).unwrap();

        // Shell session starts at 5_000 and finishes at 5_010.
        let shell_ctx = ctx_with(&resident, Some("sess-shell"), 5_010, |_| {
            OverlayLiveness::Live
        });
        record_observed_edits(
            &main,
            &[
                "concurrent.rs".to_owned(),
                "earlier.rs".to_owned(),
                "other_wt.rs".to_owned(),
                "mine.rs".to_owned(),
            ],
            "run_command",
            Some(5_000),
            &shell_ctx,
        )
        .unwrap();

        let edits = active_edits_readonly(&main, &shell_ctx);
        let mut shell_paths: Vec<String> = edits
            .into_iter()
            .filter(|e| e.session_id == "sess-shell")
            .map(|e| e.rel_path)
            .collect();
        shell_paths.sort();
        assert_eq!(
            shell_paths,
            vec![
                "earlier.rs".to_owned(),
                "mine.rs".to_owned(),
                "other_wt.rs".to_owned(),
            ]
        );
    }

    #[test]
    fn overlapping_run_commands_do_not_suppress_each_other_in_either_finish_order() {
        for a_finishes_first in [true, false] {
            let tmp = tempfile::tempdir().unwrap();
            let resident = tmp.path().join("resident");
            let main = init_repo(tmp.path(), "main");

            // Direct tool edit (`create_file`) from a third session during the window MUST still
            // suppress both shell sessions, while overlapping `run_command` sessions MUST NOT
            // suppress each other regardless of which finishes first.
            let direct_ctx = ctx_with(&resident, Some("sess-direct"), 6_002, |_| {
                OverlayLiveness::Live
            });
            record_observed_edit(&main, "direct.rs", "", "create_file", &direct_ctx).unwrap();

            let ctx_a = ctx_with(&resident, Some("sess-shell-a"), 6_005, |_| {
                OverlayLiveness::Live
            });
            let ctx_b = ctx_with(&resident, Some("sess-shell-b"), 6_008, |_| {
                OverlayLiveness::Live
            });
            let paths = ["shared.rs".to_owned(), "direct.rs".to_owned()];

            if a_finishes_first {
                record_observed_edits(&main, &paths, "run_command", Some(6_000), &ctx_a).unwrap();
                record_observed_edits(&main, &paths, "run_command", Some(6_001), &ctx_b).unwrap();
            } else {
                record_observed_edits(&main, &paths, "run_command", Some(6_001), &ctx_b).unwrap();
                record_observed_edits(&main, &paths, "run_command", Some(6_000), &ctx_a).unwrap();
            }

            let observer = ctx_with(&resident, Some("sess-obs"), 6_010, |_| {
                OverlayLiveness::Live
            });
            let edits = active_edits_readonly(&main, &observer);
            let mut got: Vec<(String, String, String)> = edits
                .into_iter()
                .map(|e| (e.session_id, e.rel_path, e.tool_name))
                .collect();
            got.sort();
            assert_eq!(
                got,
                vec![
                    (
                        "sess-direct".to_owned(),
                        "direct.rs".to_owned(),
                        "create_file".to_owned(),
                    ),
                    (
                        "sess-shell-a".to_owned(),
                        "shared.rs".to_owned(),
                        "run_command".to_owned(),
                    ),
                    (
                        "sess-shell-b".to_owned(),
                        "shared.rs".to_owned(),
                        "run_command".to_owned(),
                    ),
                ],
                "a_finishes_first={a_finishes_first}"
            );
        }
    }
}
