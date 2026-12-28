//! The pid-keyed handshake that lets a companion hook push a fresh conversation
//! id into an already-running server.
//!
//! MCP `initialize` runs before `SessionStart`, so the hook cannot mint an id the
//! server reads at startup: the server publishes a slot, the hook writes into it.
//! Keyed by server pid because a per-project file collides between two windows on
//! one repo — the 2026-08-16 attribution bug. A pid is a valid rendezvous within
//! one process lifetime even though it is useless as durable identity.
//!
//! Published ONLY from `CodeScoutServer::from_parts_with_env`. `codescout mux`
//! processes are children of a codescout, never of the harness, and never serve
//! guides — publishing from any shared init would mint entries no hook can match.

use crate::launcher::took_over::Moved;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One server's slot. `session` is what the server reads back; `hook_at` is how
/// it knows a hook — rather than only itself — has written for this conversation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Entry {
    pub pid: u32,
    pub ppid: u32,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub cwd: String,
    pub session: Option<String>,
    /// Written by the companion hook, or carried forward by [`Rendezvous::publish`]
    /// from a predecessor slot for the SAME conversation. `None` ⇒ no rendezvous is
    /// active.
    ///
    /// The inheritance is what makes this field mean "a hook has stamped a slot for
    /// this CONVERSATION" rather than "for this PROCESS". Hook installation is a
    /// property of the conversation; keying it to a process lost the fact on every
    /// `/mcp` reconnect. See
    /// docs/issues/archive/2026-08-19-mcp-reconnect-leaves-rendezvous-inactive-so-activate-clears-the-ledger.md
    pub hook_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The `source` of the most recent `SessionStart` for this conversation
    /// (`startup` / `resume` / `clear` / `compact`). Written ONLY by the companion's
    /// SessionStart hook — never by its liveness refresher — so unlike `hook_at` it
    /// is evidence about the event. Carried forward by [`Rendezvous::publish`] from
    /// a predecessor slot, like `hook_at`. `None` ⇒ unknown (no companion, or one
    /// predating the field) — and `serde(default)` keeps such a slot parsing.
    /// docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_source: Option<String>,
    /// When that `SessionStart` stamped. Orders predecessors in `inherited_stamp`,
    /// which `hook_at` cannot: the liveness refresher keeps moving it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook_source_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The launcher that runs this server as its child; `ppid` is then the client above it.
    /// `None`: the client started this server itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher: Option<u32>,
    /// The default project of this server, when it is not the one that it started with. The
    /// launcher reads it when this server died, and tells the next one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Moved>,
    /// The workspace root of `moved`, when the active project is a non-root member of a workspace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_workspace: Option<String>,
}

/// What the launcher needs of the slot of a dead server. It reads no other field, so that a later
/// release can change the others.
#[derive(Debug, Deserialize)]
pub struct Left {
    pub session: Option<String>,
    pub moved: Option<Moved>,
    #[serde(default)]
    pub moved_workspace: Option<String>,
}

/// What the server `pid` left in its slot. `None`: there is no slot, or it cannot be read.
pub fn left_by(dir: &Path, pid: u32) -> Option<Left> {
    let text = std::fs::read_to_string(slot_path(dir, pid)).ok()?;
    serde_json::from_str(&text).ok()
}

fn slot_path(dir: &Path, pid: u32) -> PathBuf {
    dir.join(format!("{pid}.json"))
}

/// The companion's own write cadence for this slot's `hook_at`, not invented here:
/// `refreshLivenessStamp` in
/// `../claude-plugins/codescout-companion/hooks/lib.mjs` rewrites `hook_at` on every
/// codescout tool call (`PostToolUse`, `cs-liveness.mjs`), throttled to skip a
/// rewrite less than this many ms after the last one
/// (`LIVENESS_THROTTLE_MS = 60_000`, `lib.mjs:457`). That throttle is the only
/// concrete number the companion publishes about how often it proves it is alive.
/// Reused directly below rather than re-typed, so the derivation stays traceable
/// in code and not only in prose.
const HOOK_LIVENESS_THROTTLE_MS: u64 = 60_000;

/// How long this slot's mtime may go unrefreshed before we stop believing a
/// companion is present. Five throttle windows, not the throttle itself: one
/// window (60s) is shorter than an ordinary tool-free gap (composing a reply,
/// waiting on the user), so gating on it would flip `active` false on nearly every
/// ordinary pause — the same false-deactivation that refuted the earlier
/// `hook_at`-age sketch in
/// docs/issues/archive/2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet.md
/// (healthy sessions measured 0.6h-25h stale under the OLD SessionStart-only
/// stamp, before the liveness refresh existed). Five windows tolerates several
/// consecutive tool-free turns while still resolving a genuinely dead hook in
/// single-digit minutes rather than hours.
const HOOK_STALE_AFTER: std::time::Duration =
    std::time::Duration::from_millis(HOOK_LIVENESS_THROTTLE_MS * 5);

/// The file `gc` appends to when it collects an entry: one JSON line per server that ended.
/// Not named `*.json`, so no reader of the slot directory takes it for a slot.
const ENDED_LOG: &str = "ended.log";
/// Past this size the log moves to `ended.log.1` and a fresh file starts, so the record is bounded
/// and the previous file is kept beside it.
// cap-class: NOT_A_CAP — rotation size of a diagnostic log file; it bounds on-disk growth and no tool result is derived from it
const ENDED_LOG_MAX_BYTES: u64 = 256 * 1024;

#[derive(Debug, Clone)]
pub struct Rendezvous {
    path: Option<PathBuf>,
    /// Last mtime we parsed at. `None` ⇒ never read.
    last_mtime: Option<std::time::SystemTime>,
    /// The session we currently believe we are serving.
    current: Option<String>,
    /// Set once a hook has written here.
    active: bool,
    /// `hook_source` as last read from our slot or inherited at publish.
    session_start_source: Option<String>,
    /// What our slot must say in [`Entry::moved`].
    moved: Option<Moved>,
    /// What our slot must say in [`Entry::moved_workspace`].
    moved_workspace: Option<String>,
}

impl Rendezvous {
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Write this process's slot, and collect slots whose process is gone.
    /// Best-effort throughout: a failure costs the `/clear` refresh, never
    /// correctness — the idle TTL and the next restart both still work.
    ///
    /// `current` is seeded with the session we just wrote, which is what makes
    /// the FIRST [`poll`](Self::poll) quiet: it re-reads the file it wrote,
    /// finds the same session, and reports no change. Seeding it `None` instead
    /// would re-arm the ledger on every server start.
    pub fn publish(dir: Option<PathBuf>, session: Option<&str>) -> Self {
        let (client, launcher) = (
            crate::platform::parent_pid(),
            crate::platform::launcher_pid(),
        );
        Self::publish_under(dir, session, client, launcher)
    }

    /// [`publish`](Self::publish) for a server that `client` started, through `launcher` if there
    /// is one.
    fn publish_under(
        dir: Option<PathBuf>,
        session: Option<&str>,
        client: u32,
        launcher: Option<u32>,
    ) -> Self {
        let inert = || Self {
            path: None,
            last_mtime: None,
            current: None,
            active: false,
            session_start_source: None,
            moved: None,
            moved_workspace: None,
        };
        let Some(dir) = dir else {
            return inert();
        };
        if std::fs::create_dir_all(&dir).is_err() {
            return inert();
        }
        // BEFORE `gc`, which is the only window in which the predecessor still
        // exists: a `/mcp` reconnect kills the old server and starts this one, so
        // by the time `gc` reaps dead-process slots the evidence is gone.
        let inherited = inherited_stamp(&dir, session);
        gc(&dir);
        let pid = std::process::id();
        let entry = Entry {
            pid,
            ppid: client,
            started_at: chrono::Utc::now(),
            cwd: std::env::current_dir()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            session: session.map(str::to_string),
            hook_at: inherited.hook_at,
            hook_source: inherited.source.as_ref().map(|(s, _)| s.clone()),
            hook_source_at: inherited.source.as_ref().map(|(_, at)| *at),
            launcher,
            moved: None,
            moved_workspace: None,
        };
        let path = slot_path(&dir, pid);
        match serde_json::to_string(&entry) {
            Ok(json) => match crate::util::fs::write_utf8(&path, &json) {
                Ok(()) => Self {
                    path: Some(path),
                    last_mtime: None,
                    current: entry.session,
                    active: inherited.hook_at.is_some(),
                    session_start_source: entry.hook_source,
                    moved: None,
                    moved_workspace: None,
                },
                Err(e) => {
                    tracing::debug!("rendezvous publish failed ({}): {e}", path.display());
                    inert()
                }
            },
            Err(e) => {
                tracing::debug!("rendezvous serialize failed: {e}");
                inert()
            }
        }
    }

    /// Says in the slot where the default project is now (and its workspace root, when it is a
    /// non-root member of a workspace). It is on disk when this returns.
    pub(crate) fn note_moved(&mut self, moved: Option<Moved>, moved_workspace: Option<String>) {
        self.moved = moved;
        self.moved_workspace = self.moved.as_ref().and(moved_workspace);
        self.write_moved();
    }

    fn write_moved(&self) {
        let Some(path) = &self.path else { return };
        let written = edit_slot(path, |fields| {
            match self.moved.as_ref().map(serde_json::to_value) {
                Some(Ok(moved)) => fields.insert("moved".into(), moved),
                _ => fields.remove("moved"),
            };
            match &self.moved_workspace {
                Some(workspace) if self.moved.is_some() => {
                    fields.insert("moved_workspace".into(), workspace.clone().into())
                }
                _ => fields.remove("moved_workspace"),
            };
        });
        if let Err(error) = written {
            tracing::warn!("cannot write the slot {}: {error}", path.display());
            if self.moved.is_some() {
                // It would go on naming the project of the start. Without a slot the launcher
                // takes the project for not known.
                let _ = std::fs::remove_file(path);
            }
        }
    }

    /// Has a companion hook written for this CONVERSATION — into our slot, or into a
    /// predecessor slot this one inherited from across a `/mcp` reconnect?
    ///
    /// Phase C gates its re-arm predicate on this: without a rendezvous the
    /// server cannot detect a conversation change, so the blunt
    /// clear-on-every-activate behaviour has to stay. Shipping the precise
    /// predicate ungated would remove the accidental mitigation for `/clear`
    /// without supplying the real one. Public — and covered by this module's
    /// own tests. The dispatcher copies it onto the request's adopted guide
    /// ledger before serving the tool.
    ///
    /// `self.active` alone is write-once and never reset by `poll()` — a
    /// companion that stamped once and then crashed, or a `/mcp` process that
    /// died, would otherwise read as active for the rest of the conversation
    /// (docs/issues/archive/2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet.md).
    /// So liveness is re-derived here, on every read, from `last_mtime` — the
    /// mtime `poll()` already cached the last time the slot's content changed —
    /// against wall-clock now: stale past `HOOK_STALE_AFTER` and this reports
    /// false even though the sticky flag is still set. `last_mtime == None`
    /// (never yet polled, e.g. right after a reconnect inherited an active flag
    /// from a predecessor slot) is treated as not-stale rather than
    /// unconditionally stale, so inheritance still activates before the first
    /// `poll()`. A future-relative-to-now mtime (this module's `stamp_as_hook`
    /// test helper backdates to a fixed epoch that happens to be in the future
    /// relative to "now" in code written years earlier) is likewise treated as
    /// fresh rather than as an error.
    pub fn is_active(&self) -> bool {
        self.active
            && self.last_mtime.is_none_or(|m| {
                std::time::SystemTime::now()
                    .duration_since(m)
                    .is_ok_and(|age| age <= HOOK_STALE_AFTER)
                    || std::time::SystemTime::now() < m
            })
    }

    /// The session we currently believe we are serving, if any — the same value
    /// [`poll`](Self::poll) just re-keyed to when it returns `Some`, and the value
    /// seeded at [`publish`](Self::publish) otherwise.
    ///
    /// This is the per-call correction for usage telemetry: unlike a caller's own
    /// construction-time snapshot, this field is updated by every `poll()` that
    /// observes a fresh stamp, so reading it after a poll reflects the CURRENT
    /// conversation rather than the one the process was born with.
    /// docs/issues/archive/2026-08-20-telemetry-session-id-frozen-while-the-ledger-re-keys-per-call.md
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// The `source` of this conversation's most recent `SessionStart`, as last read
    /// from our slot by [`poll`](Self::poll) or inherited at [`publish`](Self::publish).
    /// See [`Entry::hook_source`].
    pub fn session_start_source(&self) -> Option<&str> {
        self.session_start_source.as_deref()
    }

    /// Returns the new session id ONLY when it changed.
    ///
    /// Called on every guide-eligible request, so the unchanged path must stay
    /// cheap: one `metadata` call, and no read or parse unless the mtime moved.
    /// That is a cost budget, not an optimisation.
    ///
    /// Every I/O or parse failure yields `None` — a missing, truncated or
    /// corrupt slot costs the `/clear` refresh, never correctness.
    pub fn poll(&mut self) -> Option<String> {
        self.poll_for(None)
    }

    /// The session that the slot names now. It takes nothing: the next [`poll`](Self::poll)
    /// still reports a change.
    pub fn peek(&self) -> Option<String> {
        let mut now = self.clone();
        now.poll();
        now.current
    }

    /// Accept a slot stamp only from the expected conversation when the request has a native root.
    pub(crate) fn poll_for(&mut self, expected_session: Option<&str>) -> Option<String> {
        let path = self.path.as_deref()?;
        let mtime = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
        if self.last_mtime == Some(mtime) {
            return None;
        }
        // Retry an incomplete read. A torn and a complete write can share an mtime tick.
        let entry: Entry = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())?;
        if entry.moved != self.moved || entry.moved_workspace != self.moved_workspace {
            // A hook that read the slot before our last write put the old text back.
            self.write_moved();
        }
        if expected_session.is_some_and(|session| entry.session.as_deref() != Some(session)) {
            return None;
        }
        self.last_mtime = Some(mtime);
        if entry.hook_at.is_some() {
            self.active = true;
        }
        // Compaction can change the source while keeping the same session id.
        self.session_start_source = entry.hook_source;
        let session = entry.session?;
        if self.current.as_deref() == Some(session.as_str()) {
            return None;
        }
        self.current = Some(session.clone());
        Some(session)
    }
}

/// What a new slot carries forward from its conversation's predecessor slots. See
/// [`inherited_stamp`].
#[derive(Debug, Default)]
struct Inherited {
    /// The newest `hook_at` — presence is what matters, see `inherited_stamp`.
    hook_at: Option<chrono::DateTime<chrono::Utc>>,
    /// `(hook_source, hook_source_at)` of the LATEST session start.
    source: Option<(String, chrono::DateTime<chrono::Utc>)>,
}

/// The newest stamp any slot for `session` carries.
///
/// This is what makes a `/mcp` reconnect survivable. The server publishes a fresh
/// slot at construction with no stamp, and no hook fires on a reconnect. Without
/// this, `is_active()` reports false for the rest of the conversation with no path
/// back, and `ActivateProject::call` then takes its blunt `GuideLedger::clear()`
/// branch on every activation, re-sending every guide the conversation already holds.
///
/// **`hook_at` is a liveness stamp, NOT "when SessionStart last fired" — never read
/// its AGE as evidence about compaction or session start.** This comment claimed
/// SessionStart was its only writer until 2026-08-31; that has been false since the
/// companion gained a throttled liveness refresher
/// (`codescout-companion:hooks/lib.mjs`, `LIVENESS_THROTTLE_MS = 60_000`), added for
/// `docs/issues/archive/2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet.md`.
/// That refresher deliberately never stamps an unstamped slot, so it cannot open the
/// gate — which keeps the *presence* test here correct while making the *age*
/// meaningless. Measured 2026-08-31: a live slot reported `hook_at` 0 minutes old
/// with no `SessionStart` for hours.
///
/// The stale wording is recorded rather than merely deleted because it made a refuted
/// design look sound: a `post_compact` guard keyed on `hook_at` age was proposed from
/// this very comment, and `lib.mjs` had already refuted that idea by measurement. See
/// `docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md`.
///
/// **The session-start SOURCE is inherited too, and ordered by its own stamp.** What a
/// `post_compact` guard does need is `hook_source` — written only by SessionStart — so
/// a reconnect must carry it forward exactly as it carries `hook_at`. Across several
/// predecessors the LATEST session start wins, by `hook_source_at`; ordering by
/// `hook_at` would pick whichever slot's liveness refresher ran last.
///
/// Matched on the SESSION id, never on pid or cwd: a pid is useless as durable
/// identity (see this module's own doc) and cwd would wrongly inherit between two
/// conversations in one repo — the 2026-08-16 attribution bug, in a new place.
///
/// Absent a companion the scan finds nothing, so a hookless client keeps the blunt
/// behaviour exactly as before. That default is load-bearing: the keyed tier carries
/// no idle TTL (`GuideLedger::load` sets `idle_ttl: None`), so for such a client the
/// blunt clear is the ONLY thing standing between a `/clear` and permanent guide
/// starvation.
///
/// docs/issues/archive/2026-08-19-mcp-reconnect-leaves-rendezvous-inactive-so-activate-clears-the-ledger.md
fn inherited_stamp(dir: &Path, session: Option<&str>) -> Inherited {
    let mut out = Inherited::default();
    let Some(session) = session else {
        return out;
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        // Best-effort per slot: an unreadable or half-written neighbour costs this
        // one inheritance, never the publish.
        let Some(e) = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Entry>(&t).ok())
        else {
            continue;
        };
        if e.session.as_deref() != Some(session) {
            continue;
        }
        if let Some(at) = e.hook_at {
            out.hook_at = Some(out.hook_at.map_or(at, |n| n.max(at)));
        }
        if let (Some(source), Some(source_at)) = (e.hook_source, e.hook_source_at) {
            if out
                .source
                .as_ref()
                .is_none_or(|(_, newest)| source_at > *newest)
            {
                out.source = Some((source, source_at));
            }
        }
    }
    out
}

/// Where this user's server slots live: `<state>/codescout/servers`. The one place that names it, for
/// [`Rendezvous::publish`]'s caller and for [`mark_exit_for_this_server`].
pub fn default_servers_dir() -> Option<PathBuf> {
    crate::util::fs::per_user_state_dir().map(|d| d.join("codescout").join("servers"))
}

/// [`mark_exit`] for the slot of this process in the default directory. What a stdio server calls as it
/// leaves, with the reason it logs as `service_exit`.
pub fn mark_exit_for_this_server(reason: &str) {
    if let Some(dir) = default_servers_dir() {
        mark_exit(&dir, reason);
    }
}

/// Write why this server is ending into its own slot, on the way out, so [`gc`] can later say
/// whether a gone server went by a path it saw (`SIGTERM`, the client closing, the idle window) or
/// vanished with no word (`SIGKILL`, a crash, the machine). Best-effort, and a no-op without a slot.
///
/// See [`edit_slot`] for how it is written.
pub fn mark_exit(dir: &Path, reason: &str) {
    let _ = edit_slot(&slot_path(dir, std::process::id()), |fields| {
        fields.insert("exit".into(), reason.into());
        fields.insert("exit_at".into(), serde_json::json!(chrono::Utc::now()));
    });
}

/// Changes the fields of the slot at `path`.
///
/// The slot is edited as raw JSON, not as an [`Entry`]: the companion's refresher rewrites it too,
/// and a field this process adds must survive the round trip through either of them. A hook that
/// writes between the read and the write is not written over: the edit starts again.
fn edit_slot(
    path: &Path,
    edit: impl Fn(&mut serde_json::Map<String, serde_json::Value>),
) -> std::io::Result<()> {
    const TRIES: u32 = 20;
    let mut tries = 1;
    loop {
        let text = std::fs::read_to_string(path)?;
        let mut fields = serde_json::from_str(&text)?;
        edit(&mut fields);
        let json = serde_json::to_string(&fields)?;
        let unchanged = || std::fs::read_to_string(path).is_ok_and(|now| now == text);
        match crate::util::fs::atomic_write_if_unchanged(path, &json, &unchanged) {
            Err(error) if crate::util::fs::is_changed_since_read(&error) && tries < TRIES => {
                tries += 1;
            }
            done => return done,
        }
    }
}

/// Append one line to [`ENDED_LOG`] for a slot [`gc`] has just removed: who it was, and whether the
/// client process that started it (`ppid`) was still alive when its death was noticed. A server
/// that ended while its client lived (the 2026-11-21 disconnects, docs/trackers/
/// codescout-usage-frictions.md U-62) reads `"ppid_alive":true`; one that ended because its client
/// went away reads `false`. A slot that cannot be read still leaves its pid.
///
/// Best-effort like everything here: a failure to write costs the record, never the server.
fn record_ended(dir: &Path, pid: u32, slot_text: Option<&str>) {
    use std::io::Write;
    let seen_gone_at = chrono::Utc::now();
    let raw = slot_text.and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok());
    let record = match slot_text.and_then(|t| serde_json::from_str::<Entry>(t).ok()) {
        Some(e) => serde_json::json!({
            "pid": pid,
            "ppid": e.ppid,
            "ppid_alive": crate::platform::process_alive(e.ppid),
            "launcher": e.launcher,
            "session": e.session,
            "cwd": e.cwd,
            "started_at": e.started_at,
            "exit": raw.as_ref().map_or(serde_json::Value::Null, |v| v["exit"].clone()),
            "exit_at": raw.as_ref().map_or(serde_json::Value::Null, |v| v["exit_at"].clone()),
            "seen_gone_at": seen_gone_at,
        }),
        None => serde_json::json!({
            "pid": pid,
            "unreadable": true,
            "seen_gone_at": seen_gone_at,
        }),
    };
    let path = dir.join(ENDED_LOG);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > ENDED_LOG_MAX_BYTES) {
        let _ = std::fs::rename(&path, dir.join(format!("{ENDED_LOG}.1")));
    }
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    else {
        return;
    };
    // One write of one line: an append of this size is not interleaved with another server's.
    let _ = file.write_all(format!("{record}\n").as_bytes());
}

/// Remove slots whose process is gone. Marked cleanup, not discovery — see
/// `src/lsp/mux/mod.rs:68-72` (R-45) for why that distinction is written down.
fn gc(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(pid) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        if pid == 0 {
            // A stray `0.json` can only be garbage — `std::process::id()` is
            // never 0 — so collect it without consulting liveness at all.
            //
            // This arm was originally REQUIRED: `process_alive(0)` returned
            // true unconditionally on unix, because `kill(0, 0)` addresses the
            // caller's process GROUP rather than process number zero, so the
            // check below could never collect a `0.json`. That hole was closed
            // at the platform layer on 2026-09-05 (`addressable_pid` rejects
            // every value that does not name one process), and the check below
            // would now handle this case correctly.
            //
            // Kept anyway, deliberately: the claim "pid 0 is garbage" is a fact
            // about this directory's naming scheme, not about signal semantics,
            // and it should not silently start depending on a platform detail
            // that was wrong for months. `publish_collects_a_stray_pid_zero_file`
            // pins the behaviour from the caller's side either way.
            let _ = std::fs::remove_file(&path);
            continue;
        }
        if !crate::platform::process_alive(pid) {
            // Read BEFORE the remove: the slot is the only record of who this was. Recorded only
            // when THIS call removed it, so two servers starting together do not both write it.
            let text = std::fs::read_to_string(&path).ok();
            if std::fs::remove_file(&path).is_ok() {
                record_ended(dir, pid, text.as_deref());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry_at(dir: &std::path::Path, pid: u32) -> Option<Entry> {
        let text = std::fs::read_to_string(dir.join(format!("{pid}.json"))).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// A pid that is definitely not running.
    ///
    /// Spawned and reaped rather than a constant. Pid 0 used not to work here:
    /// `kill(0, 0)` targets the caller's process GROUP and succeeds, so
    /// `process_alive(0)` was true on unix (measured 2026-08-18: `kill -0 0`
    /// exits 0). `platform::unix::addressable_pid` closed that on 2026-09-05,
    /// but a real reaped pid stays the right fixture: it exercises `kill`
    /// itself, where a constant now stops at the range guard.
    fn a_dead_pid() -> u32 {
        #[cfg(windows)]
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "exit"])
            .spawn()
            .unwrap();
        #[cfg(unix)]
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    }

    #[test]
    fn publish_writes_an_entry_named_for_this_process() {
        let dir = tempfile::tempdir().unwrap();
        let r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));
        let me = std::process::id();
        let e = entry_at(dir.path(), me).expect("entry must exist under our own pid");
        assert_eq!(e.pid, me);
        assert_eq!(e.session.as_deref(), Some("sess-1"));
        assert!(
            e.hook_at.is_none(),
            "a freshly published entry is unstamped"
        );
        assert!(r.path().is_some());
    }

    #[test]
    fn publish_records_the_parent_pid_the_hook_matches_on() {
        // The hook selects entries whose ppid is on its own ancestry. A zero or
        // missing ppid makes every entry unmatchable — the feature silently dies.
        //
        // Unix only. Windows *does* resolve a real ppid via `ToolHelp32Snapshot` (see
        // the `#[cfg(windows)]` `parent_pid()` above, and
        // `docs/issues/archive/2026-08-19-rendezvous-parent-pid-stub-returns-zero-on-windows.md`,
        // which verified this exact assertion passing on native
        // `1.97.1-x86_64-pc-windows-gnu` on 2026-08-19) — this is NOT a "Windows has no
        // getppid" split. It exists because CI's windows-gnu job cross-compiles under
        // wine, where `CreateToolhelp32Snapshot` may not enumerate processes the same
        // way as real Windows; that is unverified from this machine (native Windows,
        // not wine), so the sibling test below stays lenient rather than asserting a
        // specific wine-only value. See
        // `docs/issues/archive/2026-08-31-rendezvous-windows-ppid-test-asserted-a-wine-specific-zero-as-windows-by-design.md`.
        #[cfg(unix)]
        {
            let dir = tempfile::tempdir().unwrap();
            Rendezvous::publish(Some(dir.path().to_path_buf()), None);
            let e = entry_at(dir.path(), std::process::id()).unwrap();
            assert_ne!(e.ppid, 0, "ppid must be recorded");
        }
        // Real Windows resolves a real ppid too (see comment above) — assert the same
        // invariant there, rather than skipping the platform this project runs on.
        #[cfg(windows)]
        {
            let dir = tempfile::tempdir().unwrap();
            Rendezvous::publish(Some(dir.path().to_path_buf()), None);
            let e = entry_at(dir.path(), std::process::id()).unwrap();
            assert_ne!(
                e.ppid, 0,
                "ppid must be recorded on native Windows — ToolHelp32Snapshot resolves \
                 a real parent pid here (verified 2026-08-19 and again 2026-08-31 on \
                 this VDI); a 0 would mean the snapshot API failed"
            );
        }
    }

    #[test]
    fn the_slot_names_the_client_as_parent_and_the_launcher() {
        let dir = tempfile::tempdir().unwrap();
        let publish = |launcher| {
            Rendezvous::publish_under(Some(dir.path().to_path_buf()), None, 4242, launcher);
            let path = dir.path().join(format!("{}.json", std::process::id()));
            let slot = std::fs::read_to_string(path).unwrap();
            serde_json::from_str::<serde_json::Value>(&slot).unwrap()
        };
        let slot = publish(Some(77));
        assert_eq!(slot["ppid"], 4242);
        assert_eq!(slot["launcher"], 77);
        let slot = publish(None);
        assert_eq!(slot["ppid"], 4242);
        assert!(slot.get("launcher").is_none(), "{slot}");
    }

    /// The slot of this process as JSON, and what the launcher reads there.
    fn slot_and_left(dir: &std::path::Path) -> (serde_json::Value, Left) {
        let pid = std::process::id();
        let text = std::fs::read_to_string(slot_path(dir, pid)).unwrap();
        let left = left_by(dir, pid).unwrap();
        (serde_json::from_str(&text).unwrap(), left)
    }

    #[test]
    fn the_slot_names_the_project_only_while_it_is_not_the_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("s"));
        let (first, left) = slot_and_left(dir.path());
        assert_eq!(first.get("moved"), None);
        assert_eq!(
            (left.session.as_deref(), left.moved.as_ref()),
            (Some("s"), None)
        );

        for moved in [Moved::To("/b".into()), Moved::NotKnown] {
            r.note_moved(Some(moved.clone()), None);
            let (slot, left) = slot_and_left(dir.path());
            assert_eq!(slot["moved"], serde_json::to_value(&moved).unwrap());
            assert_eq!(slot.get("moved_workspace"), None);
            assert_eq!(left.moved, Some(moved));
            assert_eq!(left.moved_workspace, None);
        }
        r.note_moved(Some(Moved::To("/b/api".into())), Some("/b".into()));
        let (slot, left) = slot_and_left(dir.path());
        assert_eq!(slot["moved"], serde_json::json!({"to": "/b/api"}));
        assert_eq!(slot["moved_workspace"], "/b");
        assert_eq!(left.moved, Some(Moved::To("/b/api".into())));
        assert_eq!(left.moved_workspace.as_deref(), Some("/b"));

        r.note_moved(None, None);
        assert_eq!(slot_and_left(dir.path()).0, first);
    }

    /// A hook reads the slot, this server writes it, and the hook writes back what it read.
    #[test]
    fn a_project_that_a_hook_wrote_over_is_back_after_the_next_poll() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("old"));
        let moved = Some(Moved::To("/b/api".into()));
        let workspace = Some("/b".to_string());
        let path = r.path().unwrap().to_path_buf();
        let before = std::fs::read_to_string(&path).unwrap();
        r.note_moved(moved.clone(), workspace.clone());
        std::fs::write(&path, before).unwrap();
        stamp_as_hook(&path, "new");
        assert_eq!(slot_and_left(dir.path()).1.moved, None);
        assert_eq!(r.poll().as_deref(), Some("new"));
        let (slot, left) = slot_and_left(dir.path());
        assert_eq!(left.moved, moved);
        assert_eq!(left.moved_workspace, workspace);
        assert_eq!(slot["session"], "new");
        assert!(!slot["hook_at"].is_null());
    }

    /// The hook writes between the read and the write of an edit.
    #[test]
    fn an_edit_of_the_slot_keeps_what_a_hook_writes_meanwhile() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("old"));
        let once = std::cell::Cell::new(true);
        let hook = crate::util::fs::set_before_publish(move |path| {
            if once.replace(false) {
                stamp_as_hook(path, "new");
            }
        });
        r.note_moved(Some(Moved::To("/b".into())), None);
        drop(hook);
        let (slot, left) = slot_and_left(dir.path());
        assert_eq!(slot["session"], "new");
        assert_eq!(left.moved, Some(Moved::To("/b".into())));
    }

    /// A slot that cannot be written must not go on saying that the project is the first one.
    #[cfg(unix)]
    #[test]
    fn a_slot_that_cannot_say_the_project_is_removed() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("s"));
        let path = r.path().unwrap().to_path_buf();
        std::fs::write(&path, "[]").unwrap();
        r.note_moved(Some(Moved::To("/b".into())), None);
        assert!(!path.exists());
        assert!(left_by(dir.path(), std::process::id()).is_none());
    }

    #[test]
    fn publish_with_no_directory_is_inert_and_never_panics() {
        let r = Rendezvous::publish(None, Some("sess-1"));
        assert!(r.path().is_none());
    }
    /// M10: both filesystem-failure branches in `publish` (the `create_dir_all`
    /// early return and the `write_utf8` match arm) were unguarded — flipping
    /// either to `Some(path)` kept the suite green. `path()` is exactly what
    /// Task 5's read side consumes, so a bogus `Some` is a lie: the read side
    /// would stat and parse a file that was never written.
    ///
    /// Two independent scenarios, one per branch, both proven with a real
    /// filesystem operation (not assumed): root and some exotic filesystems
    /// ignore mode bits, so each scenario checks its own precondition and
    /// degrades to a no-op rather than asserting on an untriggered condition.
    #[cfg(unix)]
    #[test]
    fn publish_degrades_to_none_on_filesystem_failure() {
        use std::os::unix::fs::PermissionsExt;

        // Branch A (create_dir_all fails): `dir` does not exist yet and its
        // parent is unwritable, so creating it fails outright.
        let parent = tempfile::tempdir().unwrap();
        std::fs::set_permissions(parent.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let candidate = parent.path().join("servers");
        if std::fs::create_dir(&candidate).is_ok() {
            let _ = std::fs::set_permissions(parent.path(), std::fs::Permissions::from_mode(0o700));
            return;
        }
        let r1 = Rendezvous::publish(Some(candidate), Some("sess"));
        assert!(
            r1.path().is_none(),
            "a create_dir_all failure must degrade to None, never claim a path \
             that was never written"
        );
        let _ = std::fs::set_permissions(parent.path(), std::fs::Permissions::from_mode(0o700));

        // Branch B (write_utf8 fails): `dir` already exists — create_dir_all
        // succeeds trivially — but the directory itself is unwritable, so
        // writing the entry file into it fails.
        let existing = tempfile::tempdir().unwrap();
        std::fs::set_permissions(existing.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
        let probe = existing.path().join("probe");
        if std::fs::write(&probe, "x").is_ok() {
            let _ = std::fs::remove_file(&probe);
            let _ =
                std::fs::set_permissions(existing.path(), std::fs::Permissions::from_mode(0o700));
            return;
        }
        let r2 = Rendezvous::publish(Some(existing.path().to_path_buf()), Some("sess"));
        assert!(
            r2.path().is_none(),
            "a write failure inside an existing-but-unwritable directory must \
             degrade to None, never claim a path that was never written"
        );
        let _ = std::fs::set_permissions(existing.path(), std::fs::Permissions::from_mode(0o700));
    }

    #[test]
    fn publish_collects_entries_whose_process_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let dead = a_dead_pid();
        std::fs::write(
            dir.path().join(format!("{dead}.json")),
            format!(
                r#"{{"pid":{dead},"ppid":1,"started_at":"2026-01-01T00:00:00Z","cwd":"/","session":null,"hook_at":null}}"#
            ),
        )
        .unwrap();
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        assert!(
            !dir.path().join(format!("{dead}.json")).exists(),
            "a dead pid's entry must be collected"
        );
    }

    fn seed_entry(dir: &std::path::Path, pid: u32, ppid: u32, session: Option<&str>) {
        let session = session.map_or("null".to_string(), |s| format!("\"{s}\""));
        std::fs::write(
            dir.join(format!("{pid}.json")),
            format!(
                r#"{{"pid":{pid},"ppid":{ppid},"started_at":"2026-01-01T00:00:00Z","cwd":"/work","session":{session},"hook_at":null}}"#
            ),
        )
        .unwrap();
    }

    fn ended_lines(dir: &std::path::Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(dir.join(ENDED_LOG))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).expect("every line of the ended log is JSON"))
            .collect()
    }

    /// docs/trackers/codescout-usage-frictions.md U-62: a server ended while its client lived,
    /// and the next server's `gc` removed its slot with nothing written down: pid, session and
    /// whether the client was still there were gone with the file.
    #[test]
    fn a_collected_entry_is_recorded_with_whether_its_parent_still_lived() {
        let dir = tempfile::tempdir().unwrap();
        let dead = a_dead_pid();
        seed_entry(dir.path(), dead, std::process::id(), Some("sess-9"));
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        let lines = ended_lines(dir.path());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0]["pid"], dead);
        assert_eq!(lines[0]["session"], "sess-9");
        assert_eq!(lines[0]["cwd"], "/work");
        assert_eq!(lines[0]["started_at"], "2026-01-01T00:00:00Z");
        assert_eq!(lines[0]["ppid"], std::process::id());
        assert_eq!(lines[0]["ppid_alive"], true, "{lines:?}");
        assert!(lines[0]["seen_gone_at"].is_string(), "{lines:?}");
    }

    #[test]
    fn a_collected_entry_whose_parent_is_gone_too_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let dead = a_dead_pid();
        let dead_parent = a_dead_pid();
        seed_entry(dir.path(), dead, dead_parent, None);
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        let lines = ended_lines(dir.path());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0]["ppid_alive"], false, "{lines:?}");
    }

    #[test]
    fn nothing_is_recorded_for_a_process_that_is_alive() {
        let dir = tempfile::tempdir().unwrap();
        // This test process: alive, and not our own slot's concern because `publish` rewrites it.
        seed_entry(dir.path(), std::process::id(), 1, None);
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        assert!(
            ended_lines(dir.path()).is_empty(),
            "a live process's slot is not an ending"
        );
    }

    #[test]
    fn each_collected_entry_is_recorded_once() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (a_dead_pid(), a_dead_pid());
        seed_entry(dir.path(), a, 1, Some("a"));
        seed_entry(dir.path(), b, 1, Some("b"));
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        let mut sessions: Vec<String> = ended_lines(dir.path())
            .iter()
            .map(|l| l["session"].as_str().unwrap_or("").to_string())
            .collect();
        sessions.sort();
        assert_eq!(
            sessions,
            ["a", "b"],
            "one line per collected entry, none on the second pass"
        );
    }

    #[test]
    fn mark_exit_writes_the_reason_into_the_servers_own_slot_and_keeps_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-x"));
        mark_exit(dir.path(), "SIGTERM");
        let text = std::fs::read_to_string(dir.path().join(format!("{}.json", std::process::id())))
            .unwrap();
        let slot: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(slot["exit"], "SIGTERM", "{text}");
        assert!(slot["exit_at"].is_string(), "{text}");
        assert_eq!(
            slot["session"], "sess-x",
            "the slot's other fields survive: {text}"
        );
        assert!(
            entry_at(dir.path(), std::process::id()).is_some(),
            "the slot still parses as an entry, so the hooks keep reading it"
        );
    }

    #[test]
    fn mark_exit_without_a_slot_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        mark_exit(dir.path(), "SIGTERM");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_collected_entry_carries_the_exit_it_recorded_and_says_none_when_it_recorded_none() {
        let dir = tempfile::tempdir().unwrap();
        let (clean, vanished) = (a_dead_pid(), a_dead_pid());
        seed_entry(dir.path(), vanished, 1, Some("vanished"));
        std::fs::write(
            dir.path().join(format!("{clean}.json")),
            format!(
                r#"{{"pid":{clean},"ppid":1,"started_at":"2026-01-01T00:00:00Z","cwd":"/work","session":"clean","hook_at":null,"launcher":77,"exit":"SIGTERM","exit_at":"2026-01-01T01:00:00Z"}}"#
            ),
        )
        .unwrap();
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        let lines = ended_lines(dir.path());
        let by = |s: &str| lines.iter().find(|l| l["session"] == s).unwrap().clone();
        assert_eq!(by("clean")["exit"], "SIGTERM", "{lines:?}");
        assert_eq!(by("clean")["exit_at"], "2026-01-01T01:00:00Z", "{lines:?}");
        assert_eq!(by("clean")["launcher"], 77, "{lines:?}");
        assert!(by("vanished")["launcher"].is_null(), "{lines:?}");
        assert!(
            by("vanished")["exit"].is_null(),
            "no exit on record is null: {lines:?}"
        );
    }

    #[test]
    fn a_collected_entry_that_cannot_be_read_is_still_recorded_by_its_pid() {
        let dir = tempfile::tempdir().unwrap();
        let dead = a_dead_pid();
        std::fs::write(dir.path().join(format!("{dead}.json")), "{ torn").unwrap();
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        let lines = ended_lines(dir.path());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0]["pid"], dead);
        assert_eq!(lines[0]["unreadable"], true, "{lines:?}");
    }

    #[test]
    fn the_ended_log_is_bounded_and_keeps_the_previous_file_aside() {
        let dir = tempfile::tempdir().unwrap();
        let big = "x".repeat(ENDED_LOG_MAX_BYTES as usize + 10);
        std::fs::write(dir.path().join(ENDED_LOG), format!("{big}\n")).unwrap();
        seed_entry(dir.path(), a_dead_pid(), 1, Some("fresh"));
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        assert!(
            dir.path().join("ended.log.1").exists(),
            "an oversize log moves aside, it is not truncated in place"
        );
        let lines = ended_lines(dir.path());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert_eq!(lines[0]["session"], "fresh");
    }

    #[test]
    fn the_ended_log_is_not_taken_for_a_slot() {
        let dir = tempfile::tempdir().unwrap();
        seed_entry(dir.path(), a_dead_pid(), 1, Some("gone"));
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        let names: Vec<String> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".json"))
            .collect();
        assert_eq!(
            names,
            [format!("{}.json", std::process::id())],
            "only slots end in .json: {names:?}"
        );
    }

    #[test]
    fn publish_collects_a_stray_pid_zero_file() {
        // Pid 0 has its own explicit collection path in `gc`. It was once
        // mandatory — `process_alive(0)` returned true unconditionally, POSIX
        // `kill(0, 0)` addressing the caller's process GROUP rather than process
        // number zero, so the liveness check could never fire for it. The
        // platform guard added 2026-09-05 would now catch it too; this test
        // pins the observable behaviour, which is unchanged either way.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("0.json"),
            r#"{"pid":0,"ppid":1,"started_at":"2026-01-01T00:00:00Z","cwd":"/","session":null,"hook_at":null}"#,
        )
        .unwrap();
        Rendezvous::publish(Some(dir.path().to_path_buf()), None);
        assert!(
            !dir.path().join("0.json").exists(),
            "a stray 0.json must be collected, not left immortal"
        );
    }

    #[test]
    fn publish_keeps_the_entry_of_a_live_process() {
        // NOTE: this does NOT kill a "gc collects the whole directory" mutation —
        // `publish()` unconditionally rewrites ITS OWN pid's entry right after
        // `gc()` runs, so the final state here is identical whether gc preserved
        // this file or deleted it and the rewrite recreated it. What this test
        // actually kills is a "skip if a file already exists" mutation to the
        // write step: the pre-seeded `session: "old"` must become `"new"`.
        // `gc_does_not_remove_the_entry_of_an_unrelated_live_process` below is
        // the one that proves gc itself preserves a live entry, using a pid that
        // publish() does not also unconditionally rewrite.
        let dir = tempfile::tempdir().unwrap();
        let live = std::process::id();
        std::fs::write(
            dir.path().join(format!("{live}.json")),
            format!(r#"{{"pid":{live},"ppid":1,"started_at":"2026-01-01T00:00:00Z","cwd":"/","session":"old","hook_at":null}}"#),
        )
        .unwrap();
        Rendezvous::publish(Some(dir.path().to_path_buf()), Some("new"));
        let e = entry_at(dir.path(), live).expect("a live pid's entry must survive");
        assert_eq!(
            e.session.as_deref(),
            Some("new"),
            "our own entry is rewritten"
        );
    }
    #[test]
    fn gc_does_not_remove_the_entry_of_an_unrelated_live_process() {
        // Kills a mutation that drops the `process_alive` check in `gc` and
        // removes every numeric-stem `.json` file unconditionally. That mutation
        // passes every other test in this file: the empty-dir tests never seed a
        // pre-existing file for gc to look at, `publish_collects_entries_...`
        // wants the file gone either way, and `publish_keeps_the_entry_of_a_live_
        // process` uses OUR OWN pid, whose entry gets rewritten unconditionally
        // by `publish()` after `gc()` runs regardless of what gc did to it. A pid
        // that is alive but is NOT our own is the only way to observe gc's
        // liveness check in isolation.
        let dir = tempfile::tempdir().unwrap();

        #[cfg(unix)]
        let mut other = std::process::Command::new("sleep")
            .arg("5")
            .spawn()
            .unwrap();
        #[cfg(windows)]
        let mut other = std::process::Command::new("cmd")
            .args(["/C", "timeout /T 5 /NOBREAK >NUL"])
            .spawn()
            .unwrap();
        let other_pid = other.id();

        std::fs::write(
            dir.path().join(format!("{other_pid}.json")),
            format!(
                r#"{{"pid":{other_pid},"ppid":1,"started_at":"2026-01-01T00:00:00Z","cwd":"/","session":null,"hook_at":null}}"#
            ),
        )
        .unwrap();

        Rendezvous::publish(Some(dir.path().to_path_buf()), None);

        let survived = dir.path().join(format!("{other_pid}.json")).exists();
        let _ = other.kill();
        let _ = other.wait();

        assert!(
            survived,
            "gc must not remove a live, unrelated process's entry"
        );
    }

    #[test]
    fn publish_ignores_non_json_and_unparseable_files() {
        // The directory is shared; a stray file must never panic or be deleted.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "hello").unwrap();
        std::fs::write(dir.path().join("garbage.json"), "{{{{").unwrap();
        // M4: a numeric-stemmed but non-`.json` file, keyed to a genuinely DEAD
        // pid. If the `.json` extension filter in `gc` were deleted, `gc` would
        // parse this stem as a pid, find it dead, and remove the file. Neither
        // `notes.txt` nor `garbage.json` would catch that mutation: both are
        // skipped by the stem-parse guard instead, for an unrelated reason
        // (neither stem is numeric) — this file is what actually exercises the
        // extension check.
        let dead = a_dead_pid();
        std::fs::write(dir.path().join(format!("{dead}.txt")), "not json").unwrap();

        Rendezvous::publish(Some(dir.path().to_path_buf()), None);

        assert!(
            dir.path().join("notes.txt").exists(),
            "non-json, non-numeric-stem file must be left alone"
        );
        assert!(
            dir.path().join("garbage.json").exists(),
            "a .json file with a non-numeric stem must be left alone"
        );
        assert!(
            dir.path().join(format!("{dead}.txt")).exists(),
            "a numeric-stemmed but non-.json file must be left alone, even for a dead pid"
        );
    }

    /// Rewrite an entry the way the companion hook does: new session, hook_at set.
    fn stamp_as_hook(path: &std::path::Path, session: &str) {
        stamp_as_hook_at(path, session, 2_000_000_000);
    }

    /// `stamp_as_hook` with an explicit mtime, so a test can hold the mtime
    /// still while changing the bytes underneath it.
    fn stamp_as_hook_at(path: &std::path::Path, session: &str, mtime_secs: i64) {
        let mut e: Entry = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        e.session = Some(session.to_string());
        e.hook_at = Some(chrono::Utc::now());
        std::fs::write(path, serde_json::to_string(&e).unwrap()).unwrap();
        // mtime resolution is coarse on some filesystems; make the change visible
        // deterministically rather than by sleeping.
        filetime::set_file_mtime(path, filetime::FileTime::from_unix_time(mtime_secs, 0)).unwrap();
    }

    #[test]
    fn poll_reports_a_session_written_by_the_hook() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("old"));
        stamp_as_hook(r.path().unwrap(), "new");
        assert_eq!(r.poll().as_deref(), Some("new"));
        assert!(r.is_active(), "a hook stamp activates the rendezvous");
    }

    #[test]
    fn poll_returns_none_when_nothing_changed() {
        // Kills a mutation that re-arms on every call — which would wipe the
        // ledger continuously and defeat the entire feature while looking fine.
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("old"));
        stamp_as_hook(r.path().unwrap(), "new");
        assert_eq!(r.poll().as_deref(), Some("new"));
        assert_eq!(
            r.poll(),
            None,
            "a second poll with no new write must be quiet"
        );
    }

    #[test]
    fn poll_ignores_a_stamp_repeating_the_session_we_already_have() {
        // Every SessionStart stamps, including `resume` on an unchanged
        // conversation. Re-arming there would punish resuming a session.
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("same"));
        stamp_as_hook(r.path().unwrap(), "same");
        assert_eq!(r.poll(), None);
    }

    #[test]
    fn poll_does_not_re_read_when_the_mtime_is_unchanged() {
        // The mtime check is a COST BUDGET, not an optimisation: `poll` runs on
        // every guide-eligible request, so the unchanged path must be one
        // `metadata` call with no read and no parse.
        //
        // Proven by making the file LIE: a third session id written back under
        // the mtime we already recorded must stay invisible. Nothing else in
        // this file kills a dropped short-circuit — the other tests all end in
        // `None` either way, because a re-read finds the same session.
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("old"));
        stamp_as_hook(r.path().unwrap(), "new");
        assert_eq!(r.poll().as_deref(), Some("new"));

        stamp_as_hook_at(r.path().unwrap(), "newer", 2_000_000_000);
        assert_eq!(
            r.poll(),
            None,
            "an unchanged mtime must short-circuit BEFORE the read"
        );
    }
    #[test]
    fn poll_retries_a_torn_write_once_repaired_at_the_same_mtime() {
        // The hook writes its stamp non-atomically. A poll landing mid-write
        // can read a truncated file at that mtime; if `poll` burned the mtime
        // anyway, the eventual completed write sharing that same mtime tick
        // would stay silently invisible until the slot moves to a new mtime.
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("old"));
        stamp_as_hook(r.path().unwrap(), "new");
        assert_eq!(r.poll().as_deref(), Some("new"));

        // A poll lands mid non-atomic write: malformed JSON at a fresh mtime.
        std::fs::write(r.path().unwrap(), "{{{{").unwrap();
        filetime::set_file_mtime(
            r.path().unwrap(),
            filetime::FileTime::from_unix_time(3_000_000_000, 0),
        )
        .unwrap();
        assert_eq!(r.poll(), None, "a torn read must not report a session");

        // The write completes and repairs the file, but lands at the SAME
        // mtime the torn read already saw (coarse mtime resolution can tick
        // both writes into one bucket). This is the regression: without the
        // fix, `poll` already burned this mtime on the failed parse and the
        // repaired stamp is lost until the slot is rewritten again.
        let repaired = Entry {
            pid: std::process::id(),
            ppid: 0,
            started_at: chrono::Utc::now(),
            cwd: String::new(),
            session: Some("newer".to_string()),
            hook_at: Some(chrono::Utc::now()),
            hook_source: None,
            hook_source_at: None,
            launcher: None,
            moved: None,
            moved_workspace: None,
        };
        std::fs::write(r.path().unwrap(), serde_json::to_string(&repaired).unwrap()).unwrap();
        filetime::set_file_mtime(
            r.path().unwrap(),
            filetime::FileTime::from_unix_time(3_000_000_000, 0),
        )
        .unwrap();

        assert_eq!(
            r.poll().as_deref(),
            Some("newer"),
            "a failed parse must not burn the mtime, or the repaired stamp is \
             lost until the next mtime tick"
        );
    }

    #[test]
    fn an_unstamped_entry_is_not_active_and_polls_quiet() {
        // The no-companion path. Must degrade, never mis-fire.
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("s"));
        assert!(!r.is_active());
        assert_eq!(r.poll(), None);
        // AFTER the poll too: `active` is only ever written inside `poll`, so a
        // pre-poll assertion alone cannot see an unconditional `active = true`
        // there — measured, not assumed (mutation M2b stayed green without this
        // line). Phase C gates its re-arm predicate on `is_active`, so a slot
        // that no hook ever touched reporting `true` would hand Phase C a
        // rendezvous it does not have.
        assert!(
            !r.is_active(),
            "reading an entry no hook has stamped must not activate it"
        );
    }

    #[test]
    fn a_path_less_rendezvous_polls_quiet_and_is_never_active() {
        // No servers dir (or a publish failure) ⇒ the server simply never learns
        // about a conversation change. The anonymous-tier idle TTL is what
        // catches `/clear` then, one interval late.
        let mut r = Rendezvous::publish(None, Some("s"));
        assert!(!r.is_active());
        assert_eq!(r.poll(), None);
    }

    #[test]
    fn a_corrupt_or_deleted_entry_polls_quiet_rather_than_panicking() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("s"));
        std::fs::write(r.path().unwrap(), "{{{{").unwrap();
        assert_eq!(r.poll(), None);
        std::fs::remove_file(r.path().unwrap()).unwrap();
        assert_eq!(r.poll(), None);
    }

    /// What a previous server for a conversation left behind, optionally stamped.
    fn seed_predecessor(dir: &std::path::Path, pid: u32, session: &str, stamped: bool) {
        let e = Entry {
            pid,
            ppid: 1,
            started_at: chrono::Utc::now(),
            cwd: "/tmp".to_string(),
            session: Some(session.to_string()),
            hook_at: stamped.then(chrono::Utc::now),
            hook_source: None,
            hook_source_at: None,
            launcher: None,
            moved: None,
            moved_workspace: None,
        };
        std::fs::write(
            dir.join(format!("{pid}.json")),
            serde_json::to_string(&e).unwrap(),
        )
        .unwrap();
    }

    #[test]
    fn publish_inherits_the_stamp_from_a_predecessor_slot_for_the_same_conversation() {
        let dir = tempfile::tempdir().unwrap();
        let dead = a_dead_pid();
        seed_predecessor(dir.path(), dead, "sess-1", true);

        let r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));

        assert!(
            r.is_active(),
            "a reconnect must not lose the fact that a hook is installed for this \
             conversation"
        );
        let mine = entry_at(dir.path(), std::process::id()).unwrap();
        assert!(
            mine.hook_at.is_some(),
            "the stamp is carried into the new slot, so a SECOND reconnect inherits too"
        );
        assert!(
            entry_at(dir.path(), dead).is_none(),
            "the predecessor is still collected — the scan must run BEFORE gc, not \
             instead of it"
        );
    }

    /// A predecessor slot as the companion's SessionStart hook leaves it: stamped, with
    /// the source of that session start.
    fn seed_predecessor_with_source(
        dir: &std::path::Path,
        pid: u32,
        session: &str,
        source: &str,
        at: chrono::DateTime<chrono::Utc>,
    ) {
        let e = Entry {
            pid,
            ppid: 1,
            started_at: at,
            cwd: "/tmp".to_string(),
            session: Some(session.to_string()),
            hook_at: Some(at),
            hook_source: Some(source.to_string()),
            hook_source_at: Some(at),
            launcher: None,
            moved: None,
            moved_workspace: None,
        };
        std::fs::write(
            dir.join(format!("{pid}.json")),
            serde_json::to_string(&e).unwrap(),
        )
        .unwrap();
    }

    /// No `SessionStart` fires on a `/mcp` reconnect, so the only way the new server can
    /// know whether the conversation's last session start was a compaction is to inherit
    /// it. docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md
    #[test]
    fn publish_inherits_the_session_start_source_from_a_predecessor_slot() {
        let dir = tempfile::tempdir().unwrap();
        seed_predecessor_with_source(
            dir.path(),
            a_dead_pid(),
            "sess-1",
            "resume",
            chrono::Utc::now(),
        );

        let r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));

        assert_eq!(r.session_start_source(), Some("resume"));
        let mine = entry_at(dir.path(), std::process::id()).unwrap();
        assert_eq!(
            mine.hook_source.as_deref(),
            Some("resume"),
            "written into the new slot, so a SECOND reconnect inherits it too"
        );
    }

    /// Two predecessors for one conversation: the LATER session start's source wins,
    /// ordered by `hook_source_at` — never by `hook_at`, which the liveness refresher
    /// keeps moving. The older slot here carries the newer `hook_at` on purpose, so a
    /// selection keyed on `hook_at` picks the wrong source and reds.
    #[test]
    fn publish_inherits_the_newest_session_start_source() {
        let dir = tempfile::tempdir().unwrap();
        let t0 = chrono::Utc::now() - chrono::Duration::hours(2);
        let t1 = chrono::Utc::now() - chrono::Duration::hours(1);
        seed_predecessor_with_source(dir.path(), a_dead_pid(), "sess-1", "compact", t1);
        let older = a_dead_pid();
        seed_predecessor_with_source(dir.path(), older, "sess-1", "startup", t0);
        // Load-bearing: the OLDER session start's slot gets the NEWEST liveness stamp.
        let mut e = entry_at(dir.path(), older).unwrap();
        e.hook_at = Some(chrono::Utc::now());
        std::fs::write(
            dir.path().join(format!("{older}.json")),
            serde_json::to_string(&e).unwrap(),
        )
        .unwrap();

        let r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));

        assert_eq!(r.session_start_source(), Some("compact"));
    }

    /// The same-server compaction: the hook re-stamps OUR slot with `compact` while the
    /// session id stays the same. `poll` stays silent about the session (a repeated
    /// stamp of the same session must not re-arm) but must still take the source.
    #[test]
    fn poll_reports_the_session_start_source_the_hook_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));
        let mut e = entry_at(dir.path(), std::process::id()).unwrap();
        e.hook_at = Some(chrono::Utc::now());
        e.hook_source = Some("compact".to_string());
        e.hook_source_at = e.hook_at;
        std::fs::write(r.path().unwrap(), serde_json::to_string(&e).unwrap()).unwrap();

        assert_eq!(r.poll(), None, "the session did not change");
        assert_eq!(r.session_start_source(), Some("compact"));
    }

    #[test]
    fn publish_does_not_inherit_a_stamp_from_a_different_conversation() {
        let dir = tempfile::tempdir().unwrap();
        seed_predecessor(dir.path(), a_dead_pid(), "someone-elses-session", true);

        let r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));

        assert!(
            !r.is_active(),
            "inheriting across conversations would let one window's hook vouch for \
             another's — the 2026-08-16 attribution bug in a new place"
        );
        assert!(entry_at(dir.path(), std::process::id())
            .unwrap()
            .hook_at
            .is_none());
    }

    #[test]
    fn publish_stays_inactive_when_no_predecessor_was_stamped() {
        let dir = tempfile::tempdir().unwrap();
        seed_predecessor(dir.path(), a_dead_pid(), "sess-1", false);

        let r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));

        assert!(
            !r.is_active(),
            "a client with no companion keeps the blunt clear: the keyed tier carries no \
             idle TTL, so that default is the only thing between a /clear and permanent \
             guide starvation"
        );
    }

    #[test]
    fn a_reconnect_keeps_the_rendezvous_active() {
        // The real sequence: the server publishes, the SessionStart hook stamps, that
        // server dies on `/mcp`, and a new one publishes. Only the pid differs between
        // the two — and a test cannot change its own — so the first slot is renamed onto
        // a dead pid to stand in for "that process is gone".
        let dir = tempfile::tempdir().unwrap();
        let r1 = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));
        assert!(!r1.is_active(), "unstamped at first publish, as before");
        stamp_as_hook(r1.path().unwrap(), "sess-1");

        let dead = a_dead_pid();
        std::fs::rename(
            dir.path().join(format!("{}.json", std::process::id())),
            dir.path().join(format!("{dead}.json")),
        )
        .unwrap();

        let r2 = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));

        assert!(
            r2.is_active(),
            "before this fix a reconnect reported inactive for the rest of the \
             conversation, and every workspace(activate) then cleared the whole guide \
             ledger — ~59-67 KB of guides re-sent into a context already holding them"
        );
    }

    #[test]
    fn poll_closes_the_gate_once_the_hook_has_gone_quiet_past_its_ttl() {
        // Point 1: inactive before any hook writes — the ordinary unstamped-publish
        // state.
        let dir = tempfile::tempdir().unwrap();
        let mut r = Rendezvous::publish(Some(dir.path().to_path_buf()), Some("sess-1"));
        assert!(!r.is_active(), "unstamped at publish, as before");

        // Point 2: the hook stamps this slot, freshly (mtime == now) — the gate
        // opens.
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        stamp_as_hook_at(r.path().unwrap(), "sess-1", now_secs);
        r.poll();
        assert!(r.is_active(), "a fresh hook stamp opens the gate");

        // Point 3: the hook goes quiet — no further writes — for longer than its
        // own liveness cadence allows (`HOOK_STALE_AFTER`, derived from the
        // companion's `LIVENESS_THROTTLE_MS`). Simulated by backdating the SAME
        // file's mtime rather than sleeping real wall-clock time — this module's
        // own established idiom for deterministic mtime control; see
        // `stamp_as_hook_at`'s own comment. Before this fix `active` was
        // write-once and never reset, so this poll (and every one after it) would
        // keep reporting active forever, which is the bug in
        // docs/issues/archive/2026-08-19-rendezvous-gate-latches-open-when-the-hook-goes-quiet.md
        filetime::set_file_mtime(
            r.path().unwrap(),
            filetime::FileTime::from_unix_time(now_secs - HOOK_STALE_AFTER.as_secs() as i64 - 1, 0),
        )
        .unwrap();
        r.poll();
        assert!(
            !r.is_active(),
            "a hook silent for longer than its own liveness cadence must close the \
             gate again, or a companion that crashed mid-conversation leaves it \
             latched open for the rest of the conversation"
        );
    }
}
