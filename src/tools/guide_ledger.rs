//! Session-scoped guide-hint ledger with disk persistence.
//!
//! An in-memory map of `get_guide(topic)` topics already surfaced to the
//! model in the current Claude Code conversation, each stamped with the time
//! it was delivered. Optionally backed by a per-session JSON file in a
//! caller-supplied directory (per-user state in production, a tempdir in
//! tests) so the set **survives MCP server restarts** — a `/mcp` reconnect
//! re-spawns the codescout process, which would otherwise reborn an empty
//! in-memory set and re-inject every guide body the conversation already
//! holds. Fix for
//! `docs/issues/archive/2026-06-14-get-guide-reinjects-on-mcp-restart.md`.
//! One deliberate exception since 2026-08-18: the constructor re-arms the
//! session-opening topic alone on any non-empty reloaded ledger, and flags the
//! restart, so the model gets a short reminder instead of the guide body again, whatever
//! the project — see `CodeScoutServer::from_parts_with_env`.
//!
//! Keyed by `CLAUDE_CODE_SESSION_ID` (set by Claude Code in the MCP subprocess
//! env since v2.1.154) — per-process, so concurrent CC windows on one project
//! get distinct files and never collide. A `Default`-constructed ledger is
//! ephemeral (no path → no persistence); that is what the many internal/test
//! `ToolContext` builders get for free, so they compile unchanged.

use chrono::{DateTime, TimeZone, Utc};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Prune a ledger once it has been idle this long. Measured 2026-08-18 across
/// 258 sessions: 0.0% of live sessions would be pruned at 30 days (observed
/// maxima: 28.9-day lifespan, 27.0-day idle gap), so 35 gives six extra days
/// of headroom, at a cost of ~60 bytes per file. See
/// `docs/superpowers/specs/2026-08-18-guide-ledger-session-identity-design.md` § 8.
// cap-class: NOT_A_CAP — garbage-collection retention window for idle ledger files; it deletes bookkeeping state and no tool result reads it
const GC_MAX_IDLE_DAYS: i64 = 35;

/// The file of the ledger directory whose mtime is the time of the last sweep ([`gc`]). Its name
/// does not end in `.json`, so the sweep never reads it as a ledger.
const GC_MARKER: &str = ".gc-stamp";

/// How long a sweep stays fresh: [`gc`] opens every ledger file, so a CLI call must not run it
/// each time. A day keeps the 35-day retention within a day of exact.
// cap-class: NOT_A_CAP — how often the cleanup runs; it bounds no tool result
const GC_INTERVAL: std::time::Duration = std::time::Duration::from_secs(86_400);

/// The topic of the core card in the box ledger `box-<session id>`, which the box CLI writes.
pub const BOX_CARD_TOPIC: &str = "box-core";

/// The topic prefix of a printed readme in the box ledger: `box-readme#<project>/<address>/<hash>`.
pub const BOX_README_TOPIC: &str = "box-readme";

/// Idle window after which an anonymous-tier topic re-arms. Two hours: measured
/// over 258 sessions this fires spuriously on 34.5% of live conversations, but
/// the alternative for a client with no conversation identity is permanent
/// starvation of every conversation after the first. Spec §7.
pub const DEFAULT_IDLE_TTL_SECS: u64 = 7200;

/// Topics emitted this session, each stamped with when it was delivered,
/// optionally backed by a per-session JSON file. Reads go through the in-memory
/// map; mutations write through.
///
/// The stamps are what make expiry (`expire_idle`) and garbage collection
/// expressible. The pre-2026-08-18 shape was a bare `Vec<String>`, which is still
/// read and migrated — see `read_entries`.
#[derive(Debug, Default, Clone)]
pub struct GuideLedger {
    /// Per-session file (`<dir>/<session_id>.json`). `None` ⇒ ephemeral.
    path: Option<PathBuf>,
    emitted: BTreeMap<String, DateTime<Utc>>,
    /// One-shot session notices that are NOT guide topics.
    ///
    /// Deliberately a SEPARATE set from `emitted`, and not persisted:
    ///
    /// - the opener's trigger — `engines::emitters::emit_session_opener`
    ///   (`src/engines/emitters.rs`), which fires whenever the bootstrap topic
    ///   specifically is absent from the ledger — only
    ///   cares whether that one literal topic string is present. A
    ///   sentinel key stashed in `emitted` therefore only risks suppressing
    ///   the opener if it collides with that exact string — the same
    ///   collision the next bullet already rules out by keeping notices out
    ///   of the topic namespace. (Before 2026-08-18 the trigger was
    ///   `emitted.is_empty()`, under which ANY sentinel key made that false
    ///   and silently suppressed `SESSION_OPENING_GUIDE` for exactly the
    ///   sessions a notice fires in — the reason this split existed
    ///   originally.)
    /// - keeping it out of `emitted` also keeps it out of the topic
    ///   namespace, so a notice key can never collide with a future guide
    ///   topic, and out of the persisted JSON — which now carries a
    ///   `BTreeMap<String, DateTime<Utc>>`, so a notice key would need a
    ///   meaningless delivery timestamp and would be read back as a topic
    ///   by `read_entries`.
    ///
    /// Ephemeral by design: a notice describes this process's view of the
    /// tree, not something the model has been taught.
    notices: HashSet<String>,
    /// Anonymous tier only. `None` ⇒ never expire by time.
    idle_ttl: Option<std::time::Duration>,
    /// The conversation this ledger is currently keyed to; `None` on the
    /// anonymous tier and before any key is adopted.
    ///
    /// Exists so a PER-REQUEST identity source can be consulted on every call.
    /// The rendezvous reports only *changes*, so its caller can hand `rekey` a
    /// session and know it is new; a `_meta` id arrives on every request, so
    /// without this comparison `rekey_if_changed` would clear the ledger on
    /// every call and re-deliver every guide forever.
    key: Option<String>,
    /// Whether a companion hook is live for this request. The dispatcher copies
    /// `Rendezvous::is_active()` onto the adopted ledger before calling the tool.
    rendezvous_active: bool,
    /// The `source` of this conversation's most recent `SessionStart`
    /// (`startup` / `resume` / `clear` / `compact`), as the companion stamped it
    /// into the rendezvous slot — carried across `/mcp` by `inherited_stamp`.
    /// Copied in by `call_tool_inner` on every request, AFTER principal adoption,
    /// so it is right for whichever ledger is live. `None` ⇒ unknown (no
    /// companion, or one predating the field).
    ///
    /// What `workspace(post_compact=true)` needs and `hook_at` cannot give: a
    /// liveness-refreshed stamp says nothing about compaction, while this says
    /// whether the last session start WAS one.
    /// docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md
    session_start_source: Option<String>,
    /// Why this ledger lost keys since the last delivery was recorded. Filled by
    /// the paths that remove keys (`clear`, `re_arm`, `expire_idle`) and emptied
    /// by [`take_rearm_causes`](Self::take_rearm_causes), which the coordinator
    /// calls once, for the first delivery it records. The cause therefore rides
    /// the next delivery rather than being written when the re-arm happens.
    ///
    /// `rekey` and `adopt` record nothing: they point the ledger at another
    /// conversation, and `usage.db` groups repeats by conversation, so a session
    /// change cannot produce a repeat to explain.
    rearm_causes: Vec<RearmCause>,
    /// Whether the call being served is a SUBAGENT's: the companion stamped a principal
    /// carrying an `agent_id`. Set per call by `dispatch_tool_call`, beside
    /// `session_start_source`, and never persisted — it says who is calling now, not
    /// something the model was taught. Read by `engines::emitters::emit_session_opener`,
    /// which ships a subagent the short bootstrap body.
    caller_is_subagent: bool,
    /// The session id this server was spawned with. Before a `/clear`, `codescout box` runs under
    /// it; a command that `run_command` starts after a `/clear` carries the new conversation id
    /// (`invocation_context::scope_claude_session`), so the box ledgers of both ids are re-armed.
    /// The box CLI keeps its own ledger `box-<id>` under it. `None` when the server has none.
    cli_session: Option<String>,
    /// Set once, when a server starts against a ledger that a prior server already
    /// filled: the model holds the bootstrap guide from before the restart, so the
    /// session opener ships a short reminder instead of the whole guide. Taken by
    /// [`take_reminder_pending`](Self::take_reminder_pending), reset by `clear`, and
    /// never persisted: it says what THIS server start did, not what the model was taught.
    reminder_pending: bool,
}

/// What made a ledger forget keys it held. One variant per path that removes keys
/// from a live conversation's ledger; `as_str` is the value recorded in
/// `DeliveryRecord::rearm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RearmCause {
    /// `workspace(activate)` on a server with no companion rendezvous: the blunt
    /// total clear.
    Activate,
    /// `workspace(post_compact=true)` that found no proof of a plain reconnect.
    PostCompact,
    /// A project switch, or a reconnect to a ledger that was not empty: only the
    /// project-scoped guide re-arms.
    ProjectSwitch,
    /// A `SubagentStart` or resume request file re-armed topics for one subagent.
    SubagentRearm,
    /// The anonymous tier's idle TTL.
    IdleTtl,
    /// `rekey`: the ledger now serves a different conversation (a `/clear`, a resume,
    /// a new session id from the rendezvous), and the old one's keys are gone.
    Rekey,
    /// `adopt`: a principal re-adopted with the history on disk, and a key the ledger
    /// held is not in it.
    Adopt,
}

impl RearmCause {
    /// The recorded name. Stable: scripts group `deliveries_json` rows by it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Activate => "activate",
            Self::PostCompact => "post_compact",
            Self::ProjectSwitch => "project_switch",
            Self::SubagentRearm => "subagent_rearm",
            Self::IdleTtl => "idle_ttl",
            Self::Rekey => "rekey",
            Self::Adopt => "adopt",
        }
    }
}

/// Accepts both on-disk shapes. `untagged` is unambiguous here because a JSON
/// array can only match `Legacy` and a JSON object can only match `Stamped`.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum LedgerFile {
    Stamped(BTreeMap<String, DateTime<Utc>>),
    Legacy(Vec<String>),
}

impl GuideLedger {
    /// Load the persisted ledger for `session_id` under `dir`. Best-effort: a
    /// missing, unreadable or malformed file yields an empty set — degrading to
    /// re-sending a guide, never to suppressing one. `dir = None` ⇒ ephemeral.
    pub fn load(session_id: &str, dir: Option<PathBuf>) -> Self {
        if let Some(d) = dir.as_deref() {
            gc(d, &d.join(format!("{}.json", sanitize(session_id))));
        }
        Self::load_without_gc(session_id, dir)
    }

    /// [`load`](Self::load) without the garbage collection of idle ledger files, which scans
    /// every file in `dir`. For a caller that holds a lock while it loads (the anchored ledger).
    pub fn load_without_gc(session_id: &str, dir: Option<PathBuf>) -> Self {
        let path = dir
            .as_ref()
            .map(|d| d.join(format!("{}.json", sanitize(session_id))));
        let emitted = path.as_deref().map(read_entries).unwrap_or_default();
        Self {
            path,
            emitted,
            notices: HashSet::new(),
            idle_ttl: None,
            key: Some(session_id.to_string()),
            rendezvous_active: false,
            session_start_source: None,
            rearm_causes: Vec::new(),
            caller_is_subagent: false,
            cli_session: None,
            reminder_pending: false,
        }
    }

    /// The ledger `name` in the directory of this ledger's file, loaded as [`load`](Self::load)
    /// loads it: another conversation-scoped ledger of the same session, such as the box ledger
    /// the CLI writes (`box-<session id>`). A ledger with no file (an anonymous one) has no
    /// directory, so its sibling is anonymous too.
    pub fn sibling(&self, name: &str) -> GuideLedger {
        match self.path.as_deref().and_then(Path::parent) {
            Some(dir) => GuideLedger::load(name, Some(dir.to_path_buf())),
            None => GuideLedger::anonymous(None),
        }
    }

    /// Record the session id under which `codescout box` runs for this conversation (see the
    /// `cli_session` field). The server sets it once, at construction.
    pub fn set_cli_session(&mut self, id: Option<String>) {
        self.cli_session = id.filter(|id| !id.is_empty());
    }

    /// Re-arm what the box CLI printed in the box ledgers of this conversation: `box-<key>` for
    /// the ledger's own key, and `box-<id>` for the `cli_session` that the box CLI writes under.
    /// A compaction summarizes the printed readmes out of the model's context, so they print
    /// again. The core card does not: an agent that ran `codescout box` before the compaction
    /// still holds the pattern, and the card in front of its next answer cuts that answer off.
    /// A `/clear` and the other causes forget both.
    pub fn re_arm_box_ledgers(&self, cause: RearmCause) {
        let topics: &[&str] = match cause {
            RearmCause::PostCompact => &[BOX_README_TOPIC],
            _ => &[BOX_README_TOPIC, BOX_CARD_TOPIC],
        };
        let mut ids: Vec<&str> = self.key().into_iter().collect();
        ids.extend(self.cli_session.as_deref());
        ids.sort_unstable();
        ids.dedup();
        for id in ids {
            self.sibling(&format!("box-{id}")).re_arm(topics, cause);
        }
    }

    /// A ledger for a client exposing no conversation identity: in-process only,
    /// bounded by `idle_ttl` rather than keyed by a session.
    pub fn anonymous(idle_ttl: Option<std::time::Duration>) -> Self {
        Self {
            path: None,
            emitted: Default::default(),
            notices: HashSet::new(),
            idle_ttl,
            key: None,
            rendezvous_active: false,
            session_start_source: None,
            rearm_causes: Vec::new(),
            caller_is_subagent: false,
            cli_session: None,
            reminder_pending: false,
        }
    }

    /// The raw stamps, for tests that assert on migration and expiry.
    #[cfg(test)]
    pub fn stamps_for_test(&self) -> Vec<(String, DateTime<Utc>)> {
        self.emitted.iter().map(|(k, v)| (k.clone(), *v)).collect()
    }

    /// The backing path, for tests asserting a ledger is ephemeral.
    #[cfg(test)]
    pub fn path_for_test(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
    }

    /// Push a topic's stamp back in time, so expiry is testable without sleeping.
    #[cfg(test)]
    pub fn backdate_for_test(&mut self, topic: &str, by: chrono::Duration) {
        if let Some(at) = self.emitted.get_mut(topic) {
            *at -= by;
        }
    }

    /// Has this topic already been surfaced this session?
    pub fn contains(&self, topic: &str) -> bool {
        self.emitted.contains_key(topic)
    }

    /// The keys currently stamped, as an owned set.
    ///
    /// Record-only: `engines::coordinator::run_post_in` snapshots it around each
    /// engine's `emit` and diffs the two, to attribute the keys that engine added
    /// for `usage.db`'s `deliveries_json`. Owned rather than borrowed because the
    /// engine takes `&mut self` between the two snapshots.
    pub(crate) fn key_set(&self) -> std::collections::BTreeSet<String> {
        self.emitted.keys().cloned().collect()
    }

    /// Has nothing been surfaced yet this session?
    ///
    /// True at session start and again after [`clear`](Self::clear) (workspace
    /// activate / post-compact re-arm). An empty ledger always lacks
    /// `SESSION_OPENING_GUIDE`, so this used to double as the session-opening
    /// guide's firing condition. As of 2026-08-18 the opener
    /// (`engines::emitters::emit_session_opener`, `src/engines/emitters.rs`)
    /// fires on the strictly weaker condition of that topic being absent, so a non-empty
    /// ledger that merely lacks the bootstrap topic — e.g. after a surgical
    /// `re_arm` — also fires it. `is_empty` is no longer that condition.
    ///
    /// Its one production caller is `CodeScoutServer::from_parts_with_env`,
    /// immediately after the ledger is loaded at construction — every other
    /// reference is a test. That call site asks a narrower question than
    /// "is this session fresh": whether a prior server already served this
    /// conversation at all, which is what decides whether the
    /// project-scoped bootstrap topic needs re-arming on a reconnect.
    pub fn is_empty(&self) -> bool {
        self.emitted.is_empty()
    }

    /// Record whether the rendezvous has reported in. See the field's docs.
    pub fn set_rendezvous_active(&mut self, active: bool) {
        self.rendezvous_active = active;
    }

    /// Is it safe to re-arm surgically rather than bluntly? See the field's docs.
    pub fn rendezvous_active(&self) -> bool {
        self.rendezvous_active
    }

    /// Record the source of this conversation's latest `SessionStart`. See the
    /// field's docs.
    pub fn set_session_start_source(&mut self, source: Option<String>) {
        self.session_start_source = source;
    }

    /// The source of this conversation's latest `SessionStart`, if known.
    pub fn session_start_source(&self) -> Option<&str> {
        self.session_start_source.as_deref()
    }
    /// Record whether THIS call's caller is a subagent. See the field's docs.
    pub fn set_caller_is_subagent(&mut self, is: bool) {
        self.caller_is_subagent = is;
    }

    /// Whether the call being served is a subagent's.
    pub fn caller_is_subagent(&self) -> bool {
        self.caller_is_subagent
    }

    /// Mark that this server start found a filled ledger. See the field's docs.
    pub fn set_reminder_pending(&mut self, on: bool) {
        self.reminder_pending = on;
    }

    /// Return the restart flag and reset it, so the reminder ships once.
    pub fn take_reminder_pending(&mut self) -> bool {
        std::mem::take(&mut self.reminder_pending)
    }

    /// A ledger that behaves as if the session has already opened.
    ///
    /// Test-only. The session opener (`prompts::SESSION_OPENING_GUIDE`) fires on
    /// the first guide-eligible call of any session and appends a second content
    /// block, so a test asserting on *primary-block shape* must start
    /// mid-session or it measures the opener instead. Guide delivery itself is
    /// covered by `server::guide_hint_tests`.
    #[cfg(test)]
    pub fn mid_session() -> Self {
        let mut ledger = Self::default();
        // Default has no path, so this insert stamps in memory and persists nothing.
        ledger.insert(crate::prompts::SESSION_OPENING_GUIDE.to_string());
        ledger
    }

    /// Record a topic, stamping it with the current time. Returns `true` if the
    /// topic was newly added (matching `HashSet::insert`'s contract, which
    /// `src/tools/guide.rs:92` relies on for its `first_fetch` signal).
    ///
    /// A repeat insert REFRESHES the stamp rather than preserving the original:
    /// the stamp means "last delivered", because that is what `expire_idle`'s TTL
    /// and the GC's idle-age both need. Persists unconditionally — the map changed
    /// either way, and skipping the write on a repeat would let the in-memory
    /// stamps drift ahead of the on-disk ones the GC reads.
    pub fn insert(&mut self, topic: String) -> bool {
        // The opener stamped by any path (an explicit `get_guide`, say) spends the restart
        // reminder: the model now holds the guide, so the opener must not remind it later.
        if topic == crate::prompts::SESSION_OPENING_GUIDE {
            self.reminder_pending = false;
        }
        let added = self.emitted.insert(topic, Utc::now()).is_none();
        self.persist();
        added
    }

    /// Forget all topics (workspace activate / post-compact re-arm). Persists
    /// by removing the file so a later reload re-arms every guide. Also removes
    /// the principal's anchored sibling ledger (`anchored_ledger::clear_anchored_ledger`),
    /// outside the non-empty branch: the anchored ledger re-arms with this one, and
    /// records no cause.
    pub fn clear(&mut self, cause: RearmCause) {
        let was_nonempty = !self.emitted.is_empty();
        self.emitted.clear();
        // Notices re-arm with the guides: an `activate` is precisely the act a
        // worktree notice asks the caller to perform, and a post-compact
        // re-arm means the model no longer remembers being told.
        self.notices.clear();
        self.reminder_pending = false;
        if was_nonempty {
            self.note_rearm(cause);
            self.persist();
        }
        // The principal's anchored ledger re-arms with it, whether or not this ledger held a
        // topic: a session that only met the native hook has an empty guide ledger and
        // anchored stamps a compaction must still clear. The anchored and box ledgers are
        // siblings, not principals: clearing them never cascades.
        if let (Some(dir), Some(key)) = (self.path.as_deref().and_then(Path::parent), &self.key) {
            if !key.starts_with(crate::tools::anchored_ledger::ANCHORED_PREFIX)
                && !key.starts_with("box-")
            {
                crate::tools::anchored_ledger::clear_anchored_ledger(dir, key);
            }
        }
    }

    /// Remember `cause` for the next recorded delivery. Called only when keys
    /// were actually removed, and keeps one entry per cause.
    fn note_rearm(&mut self, cause: RearmCause) {
        if !self.rearm_causes.contains(&cause) {
            self.rearm_causes.push(cause);
        }
    }

    /// Hand over, and forget, the causes recorded since the last call. The
    /// coordinator calls this once, when it records a delivery, so a cause rides
    /// the first delivery after the re-arm and no other.
    pub fn take_rearm_causes(&mut self) -> Vec<&'static str> {
        std::mem::take(&mut self.rearm_causes)
            .into_iter()
            .map(RearmCause::as_str)
            .collect()
    }

    /// Point this ledger at a different conversation, discarding everything the
    /// old one held. A new conversation holds nothing, so the re-arm is TOTAL —
    /// the surgical twin is [`re_arm`](Self::re_arm), not this.
    ///
    /// The old session's file is left alone: it may still belong to a live
    /// sibling process, and the 35-day GC collects it otherwise. Nothing is
    /// persisted here either — [`persist`](Self::persist) on an empty map
    /// DELETES the file, which on the freshly-adopted path would wipe the
    /// incoming conversation's own ledger. The first `insert` writes it.
    ///
    /// An anonymous ledger has no path and stays path-less. Claude Code before
    /// v2.1.154 runs the companion hook but does not set
    /// `CLAUDE_CODE_SESSION_ID`, so the env chain yields `Anonymous` while a
    /// session id still arrives through the rendezvous. Promoting
    /// anonymous → keyed here would mean running GC and load against a
    /// directory this process already decided not to touch; the session change
    /// still re-arms correctly, and only cross-restart persistence is missing —
    /// which that Claude Code version never had.
    pub fn rekey(&mut self, session: &str) {
        // Computed before the assignment: `self.path` is borrowed to reach its
        // parent, and the borrow must end before the write.
        let repointed = self
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(|dir| dir.join(format!("{}.json", sanitize(session))));
        if repointed.is_some() {
            self.path = repointed;
        }
        self.key = Some(session.to_string());
        let dropped = !self.emitted.is_empty();
        self.emitted.clear();
        if dropped {
            self.note_rearm(RearmCause::Rekey);
        }
        // Notices re-arm with the guides, for the same reason `clear` re-arms
        // them: the model on the other end has never been told.
        self.notices.clear();
        self.reminder_pending = false;
    }

    /// Adopt `session`, re-arming everything, but ONLY when it differs from the
    /// conversation this ledger already holds. Returns whether a re-arm happened.
    ///
    /// The guard is the entire point. [`rekey`](Self::rekey) is unconditional,
    /// which is correct for the rendezvous — `Rendezvous::poll` yields a session
    /// only when the slot *changed*, so its caller never offers the same one
    /// twice. A per-request source has no such filter: it re-states the same id
    /// on every call, so an unguarded rekey would clear the ledger on every call
    /// and re-deliver every guide forever — the delivery bug this mechanism
    /// exists to prevent, wearing the costume of a fix for it.
    pub fn rekey_if_changed(&mut self, session: &str) -> bool {
        if self.key.as_deref() == Some(session) {
            return false;
        }
        self.rekey(session);
        true
    }

    /// Point this ledger at a different conversation, restoring its on-disk
    /// history if one exists rather than assuming there is none.
    ///
    /// The surgical twin of [`rekey`](Self::rekey): `rekey` always starts the
    /// new key empty, which is correct for a conversation that provably
    /// cannot have a file yet (a fresh `/clear` mints an id that has never
    /// existed) but wrong for a principal re-adopted by a DIFFERENT server
    /// process than the one that last served it — `parked_ledgers`
    /// (`CodeScoutServer`) is in-memory only and does not survive a server
    /// restart, so the on-disk file is the only place that principal's
    /// history still lives. Reads like [`load`](Self::load), minus the GC
    /// pass, which stays the responsibility of the process constructing the
    /// base ledger rather than every later re-adoption.
    ///
    /// docs/issues/archive/2026-09-24-rekey-never-consults-the-on-disk-ledger-of-the-principal-it-targets.md
    pub fn adopt(&mut self, session: &str) {
        let repointed = self
            .path
            .as_deref()
            .and_then(Path::parent)
            .map(|dir| dir.join(format!("{}.json", sanitize(session))));
        let restored = repointed.as_deref().map(read_entries).unwrap_or_default();
        let dropped = self.emitted.keys().any(|k| !restored.contains_key(k));
        self.emitted = restored;
        if dropped {
            self.note_rearm(RearmCause::Adopt);
        }
        if repointed.is_some() {
            self.path = repointed;
        }
        self.key = Some(session.to_string());
        // Not persisted (see `persist`'s doc comment — it writes `emitted`
        // only), so there is nothing on disk to restore; clear for the same
        // reason `rekey` does: the model on the other end has never been told.
        self.notices.clear();
        self.reminder_pending = false;
    }

    /// The conversation this ledger is currently keyed to, if any.
    ///
    /// `None` means anonymous — no session identity was resolvable at
    /// construction — and is distinct from "keyed to the parent": a parent with a
    /// resolved session id has `Some(base)`. The server's park-and-restore map
    /// uses this as the key to file the outgoing ledger under, so an anonymous
    /// ledger is deliberately never parked; there is nothing to file it as, and
    /// re-arming is this ledger's documented safe direction.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// The directory of this ledger's file: the hints directory its sibling ledgers (the box and
    /// anchored ledgers of the same principal) live in. `None` for a ledger with no file.
    pub fn dir(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }

    /// Mark `topics` delivered because the conversation on the other end ALREADY
    /// HOLDS them — a `fork` subagent's inherited context — so the next triggering
    /// call does not ship them a second time. Returns how many were added.
    ///
    /// Only seeds an EMPTY ledger and is a no-op otherwise. The topics are the
    /// parent's key set as of the fork's dispatch, but the companion's
    /// `SubagentStart` hook fires again on a `SendMessage` resume and would then
    /// name the parent's LATER keys: marking those delivered on a fork that has
    /// already been served would withhold guides it never received, the unsafe
    /// direction (docs/superpowers/specs/2026-08-18-guide-ledger-session-identity-design.md,
    /// Decision #8). A fork with any history of its own has, by construction, already
    /// had its inherited context accounted for. Persists only when it seeded.
    pub fn seed_inherited(&mut self, topics: &[&str]) -> usize {
        if !self.emitted.is_empty() {
            return 0;
        }
        let now = Utc::now();
        for topic in topics {
            self.emitted.insert((*topic).to_string(), now);
        }
        if !topics.is_empty() {
            self.persist();
        }
        self.emitted.len()
    }

    /// Forget the named topics so they inject again, leaving every other topic
    /// in place. This is the surgical twin of [`clear`](Self::clear): a project
    /// switch re-teaches only the project-scoped guide, not the tool-contract
    /// guides the model already holds.
    ///
    /// Matches a bare topic key AND its `topic#heading` section keys. The `#`
    /// separator is what keeps `librarian` from sweeping `librarian-runtime`:
    /// a bare `starts_with(topic)` would, and the failure would be silent
    /// starvation of an unrelated guide.
    ///
    /// Persists only when something was actually removed.
    pub fn re_arm(&mut self, topics: &[&str], cause: RearmCause) {
        if self.re_arm_unsaved(topics, cause) {
            self.persist();
        }
    }

    /// [`re_arm`](Self::re_arm) without the write: the topics are forgotten in memory and the
    /// file is left as it is. For a server start, which must not erase from disk what the
    /// model holds: a second start before any stamp would load a ledger without it. The next
    /// `insert` persists the new state. Returns whether anything was removed.
    pub fn re_arm_unsaved(&mut self, topics: &[&str], cause: RearmCause) -> bool {
        let mut changed = false;
        self.emitted.retain(|key, _| {
            let matches = topics.iter().any(|t| {
                key == t
                    || (key.len() > t.len() + 1
                        && key.starts_with(t)
                        && key.as_bytes()[t.len()] == b'#')
            });
            if matches {
                changed = true;
            }
            !matches
        });
        if changed {
            self.note_rearm(cause);
        }
        changed
    }

    /// Re-arm every topic delivered longer ago than `ttl`. Returns how many.
    ///
    /// This is the only mechanism available to clients that expose no
    /// conversation identity at all — where one MCP process serves many
    /// conversations, an unbounded ledger starves every conversation after the
    /// first. Re-sending a guide the model still holds costs tokens once;
    /// withholding one it never received is silent. Persists only on a change.
    pub fn expire_idle(&mut self, ttl: std::time::Duration) -> usize {
        let Ok(ttl) = chrono::Duration::from_std(ttl) else {
            return 0;
        };
        let cutoff = Utc::now() - ttl;
        let before = self.emitted.len();
        self.emitted.retain(|_topic, at| *at > cutoff);
        let removed = before - self.emitted.len();
        if removed > 0 {
            self.note_rearm(RearmCause::IdleTtl);
            self.persist();
        }
        removed
    }

    /// Apply the configured idle TTL, if any. Returns how many topics re-armed.
    /// Cheap enough for every guide-eligible request: a `BTreeMap::retain` over a
    /// handful of entries, persisting only on an actual change.
    pub fn tick(&mut self) -> usize {
        match self.idle_ttl {
            Some(ttl) => self.expire_idle(ttl),
            None => 0,
        }
    }

    /// Record a one-shot session notice. Returns `true` the FIRST time this
    /// key is seen and `false` forever after (until [`clear`](Self::clear)),
    /// so the caller can write `if ledger.notice_once(K) { emit }`.
    ///
    /// Notices live beside guide topics, never inside them — see the `notices`
    /// field for why that separation is load-bearing rather than tidy.
    pub fn notice_once(&mut self, key: &str) -> bool {
        self.notices.insert(key.to_string())
    }

    /// Best-effort write-through. Persistence is an optimization, not a
    /// correctness requirement — failures are logged at debug, never raised.
    ///
    /// Writes go through `util::fs::write_utf8`, which stages to a uniquely named sibling
    /// and renames, so a reader can never observe a file torn by one of
    /// *this process's* writes. For the guide ledger this assumes a single writer per
    /// session id; two live processes writing the same session id is a distinct,
    /// dismissed-as-unreachable case (see below). The principal's anchored ledger
    /// is a `GuideLedger` too, but it is multi-writer by design (the MCP server and
    /// every `codescout box at` process write it): its safety is not this method's but
    /// the exclusive sidecar lock that `anchored_ledger::with_anchored_ledger` holds
    /// across its load, mutation and this write.
    ///
    /// Deliberately NOT read-modify-write: merging the on-disk set back in would
    /// resurrect exactly the topics `re_arm` and `expire_idle` just removed. The
    /// in-memory map is authoritative for this process; last writer wins. Two
    /// live processes sharing one session id would need to write simultaneously
    /// for that to matter, and an MCP reconnect is kill-then-spawn, not overlap.
    ///
    /// Deleting on empty is load-bearing beyond tidiness: an empty ledger
    /// always lacks `SESSION_OPENING_GUIDE`, so the opener's trigger
    /// (`engines::emitters::emit_session_opener`, `src/engines/emitters.rs`:
    /// fires when that topic is absent from the ledger) — holds again once loaded, so a ledger
    /// emptied by `expire_idle` re-opens the session on its next load. That
    /// is intended for a client idle past its TTL — spec §7. Writing `{}`
    /// here instead would suppress the opener permanently.
    fn persist(&self) {
        let Some(path) = &self.path else { return };
        if self.emitted.is_empty() {
            let _ = std::fs::remove_file(path);
            return;
        }
        match serde_json::to_string(&self.emitted) {
            Ok(json) => {
                if let Err(e) = crate::util::fs::write_utf8(path, &json) {
                    tracing::debug!("guide ledger persist failed ({}): {e}", path.display());
                }
            }
            Err(e) => tracing::debug!("guide ledger serialize failed: {e}"),
        }
    }
}

/// Delete ledgers whose newest stamp is older than [`GC_MAX_IDLE_DAYS`].
///
/// Keyed on the NEWEST stamp, deliberately: a long-running session keeps writing,
/// so idle age is what distinguishes a dead ledger from a quiet one. A file whose
/// oldest topic is ancient but whose newest is fresh belongs to a live session.
///
/// `skip` is the caller's own file, which is never pruned — loading a stale
/// ledger must return its contents, not delete them out from under the caller.
///
/// This `read_dir` is CLEANUP, not discovery: nothing locates a ledger by
/// scanning, so the directory can be relocated without auditing this call.
/// (Same note as `src/lsp/mux/mod.rs:68-72`; recon ledger R-45.)
fn gc(dir: &Path, skip: &Path) {
    let marker = dir.join(GC_MARKER);
    let fresh = file_mtime(&marker).is_some_and(|at| {
        Utc::now()
            .signed_duration_since(at)
            .to_std()
            .is_ok_and(|age| age < GC_INTERVAL)
    });
    if fresh {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    // Stamped before the walk: a sweep that is cut short still counts, so the next load does not
    // start the same walk again. A directory that cannot hold the marker sweeps every time.
    let _ = std::fs::write(&marker, b"");
    let cutoff = Utc::now() - chrono::Duration::days(GC_MAX_IDLE_DAYS);
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path == skip || path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let newest = read_entries(&path).into_values().max();
        // An unparseable or empty ledger carries no evidence of life; fall back
        // to the file's own mtime rather than deleting it on the spot.
        let idle_since = newest.or_else(|| file_mtime(&path));
        if let Some(at) = idle_since {
            if at < cutoff {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

/// Read one ledger file, migrating the legacy `Vec<String>` shape on the way.
/// A legacy file has no per-topic stamps, so every topic inherits the file's
/// mtime: the best available evidence of when those guides were delivered, and
/// it keeps a freshly-migrated ledger from looking instantly expired.
///
/// The `LedgerFile::Legacy` arm is unreachable in normal production operation:
/// legacy files only ever existed under the old `<project>/.codescout/guide_hints/`
/// location, which the server no longer reads — those files are abandoned, not
/// migrated. This arm only fires on a hand-copied file; it is kept as cheap
/// forward-insurance, not as evidence that upgrade-migration works end to end.
fn read_entries(path: &Path) -> BTreeMap<String, DateTime<Utc>> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return BTreeMap::new();
    };
    match serde_json::from_str::<LedgerFile>(&raw) {
        Ok(LedgerFile::Stamped(m)) => m,
        Ok(LedgerFile::Legacy(topics)) => {
            let stamp = file_mtime(path).unwrap_or_else(Utc::now);
            topics.into_iter().map(|t| (t, stamp)).collect()
        }
        Err(_) => BTreeMap::new(),
    }
}

/// Best-effort: any conversion failure (a mtime chrono can't represent, or one
/// that predates the Unix epoch) yields `None` rather than panicking, so the
/// caller's `unwrap_or_else(Utc::now)` fallback is what actually fires.
fn file_mtime(path: &Path) -> Option<DateTime<Utc>> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let since_epoch = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    let secs = i64::try_from(since_epoch.as_secs()).ok()?;
    Utc.timestamp_opt(secs, since_epoch.subsec_nanos()).single()
}

/// Session ids are uuids, but the env value / file fallback is untrusted — keep
/// the basename to a safe charset so it can't escape the directory.
pub(crate) fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn ledger_survives_reload_and_isolates_sessions() {
        let dir = tempdir().unwrap();
        let hints_dir = dir.path().join(".codescout").join("guide_hints");

        // First "process": record a topic.
        let mut l = GuideLedger::load("sess-A", Some(hints_dir.clone()));
        assert!(!l.contains("librarian"));
        assert!(l.insert("librarian".to_string()), "first insert is new");
        assert!(
            !l.insert("librarian".to_string()),
            "second insert is a no-op"
        );
        drop(l);

        // Second "process" (simulated /mcp restart): same session reloads from disk.
        let l2 = GuideLedger::load("sess-A", Some(hints_dir.clone()));
        assert!(
            l2.contains("librarian"),
            "ledger must survive reconstruction (the bug)"
        );

        // A concurrent session on the same project sees nothing of A's.
        let l3 = GuideLedger::load("sess-B", Some(hints_dir.clone()));
        assert!(!l3.contains("librarian"), "sessions must be isolated");

        // Clear persists (removes the file) → next reload re-arms (compaction).
        let mut l4 = GuideLedger::load("sess-A", Some(hints_dir.clone()));
        l4.clear(RearmCause::PostCompact);
        drop(l4);
        let l5 = GuideLedger::load("sess-A", Some(hints_dir));
        assert!(!l5.contains("librarian"), "clear must persist");
    }

    #[test]
    fn ephemeral_ledger_is_in_memory_only() {
        // The Default ledger (no path) is what the 30+ test/internal ToolContext
        // builders get — pure in-memory, no files touched.
        let mut l = GuideLedger::default();
        assert!(l.insert("x".to_string()));
        assert!(l.contains("x"));
        l.clear(RearmCause::PostCompact);
        assert!(!l.contains("x"));
    }

    #[test]
    fn a_legacy_vec_file_is_read_and_stamped_from_its_mtime() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();
        // The pre-2026-08-18 on-disk shape: a bare array, no timestamps.
        let file = hints.join("sess-legacy.json");
        std::fs::write(&file, r#"["librarian","tracker-conventions"]"#).unwrap();

        // Ground truth: the file's own mtime. A `Utc::now()` fallback mutant
        // would stamp strictly later than this, since load happens after write.
        let expected = DateTime::<Utc>::from(std::fs::metadata(&file).unwrap().modified().unwrap());

        let l = GuideLedger::load("sess-legacy", Some(hints.clone()));
        assert!(
            l.contains("librarian"),
            "legacy topics must survive the shape change"
        );
        assert!(l.contains("tracker-conventions"));

        // Every legacy topic is stamped with the file's mtime — not load time,
        // and not some other placeholder — so it is neither instantly expired
        // nor immortal.
        let stamps = l.stamps_for_test();
        assert_eq!(stamps.len(), 2);
        for (topic, at) in stamps {
            assert_eq!(
                at, expected,
                "legacy stamp for {topic} must come from mtime, not load time"
            );
        }
    }

    #[test]
    fn the_new_shape_round_trips_through_disk() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");

        let before = Utc::now();
        let mut l = GuideLedger::load("sess-new", Some(hints.clone()));
        assert!(l.insert("librarian".to_string()));
        let after = Utc::now();

        // insert() must stamp with the current time, not a placeholder — this
        // is the primary producer of the stamps expiry/GC will consume.
        let stamps = l.stamps_for_test();
        assert_eq!(stamps.len(), 1);
        let (topic, at) = &stamps[0];
        assert_eq!(topic, "librarian");
        assert!(
            *at >= before && *at <= after,
            "insert must stamp with now(): {at} not within [{before}, {after}]"
        );

        drop(l);

        // On disk it is now an object, not an array.
        let raw = std::fs::read_to_string(hints.join("sess-new.json")).unwrap();
        assert!(raw.starts_with('{'), "expected a stamped map, got: {raw}");
        assert!(raw.contains("librarian"));

        // The persisted value carries the same stamp that was held in memory,
        // not a re-derived or placeholder one.
        let persisted: BTreeMap<String, DateTime<Utc>> = serde_json::from_str(&raw).unwrap();
        assert_eq!(persisted.get("librarian"), Some(at));

        let l2 = GuideLedger::load("sess-new", Some(hints));
        assert!(l2.contains("librarian"), "the new shape must reload");
    }

    #[test]
    fn a_repeat_insert_refreshes_the_stamp_and_persists_it() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        let file = hints.join("sess-refresh.json");

        let mut l = GuideLedger::load("sess-refresh", Some(hints.clone()));
        assert!(l.insert("librarian".to_string()), "first insert is new");
        let first_stamp = l.stamps_for_test()[0].1;

        // Force a measurable gap so a refreshed stamp is provably later.
        std::thread::sleep(std::time::Duration::from_millis(10));

        assert!(
            !l.insert("librarian".to_string()),
            "second insert on an existing topic is not newly-added"
        );
        let second_stamp = l.stamps_for_test()[0].1;
        assert!(
            second_stamp > first_stamp,
            "a repeat insert must refresh the in-memory stamp (last-delivered semantics)"
        );

        // The refreshed stamp must reach disk even though the returned bool is
        // `false` — a repeat insert still changed the map, and expire_idle/GC
        // read the on-disk stamp, not just the in-memory one.
        let raw = std::fs::read_to_string(&file).unwrap();
        let persisted: BTreeMap<String, DateTime<Utc>> = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            persisted.get("librarian"),
            Some(&second_stamp),
            "the on-disk stamp must match the refreshed in-memory stamp, not the stale first one"
        );
    }

    #[test]
    fn persist_never_leaves_a_partial_file_behind() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("nested").join("guide_hints");

        let mut l = GuideLedger::load("sess-atomic", Some(hints.clone()));
        l.insert("librarian".to_string());
        l.insert("tracker-conventions".to_string());
        drop(l);

        // Parent directories are created by the writer.
        let target = hints.join("sess-atomic.json");
        assert!(
            target.exists(),
            "persist must create its parent directories"
        );

        // The atomic writer stages through a sibling `.tmp` and renames; no stray
        // temp file may survive a successful write.
        let leftovers: Vec<_> = std::fs::read_dir(&hints)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "stray temp files: {leftovers:?}");

        // And the file that landed is complete, parseable JSON.
        let raw = std::fs::read_to_string(&target).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&raw).expect("complete JSON");
        assert_eq!(parsed.as_object().unwrap().len(), 2);
    }

    #[test]
    fn a_malformed_file_yields_an_empty_ledger_rather_than_a_panic() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();
        std::fs::write(hints.join("sess-bad.json"), "{not json at all").unwrap();

        let l = GuideLedger::load("sess-bad", Some(hints));
        assert!(!l.contains("librarian"));
        assert!(
            l.is_empty(),
            "an unreadable ledger degrades to re-sending, never to suppressing"
        );
    }

    #[test]
    fn seed_inherited_marks_topics_delivered_on_an_empty_ledger_and_persists() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");

        let mut l = GuideLedger::load("sess-fork-seed", Some(hints.clone()));
        assert_eq!(l.seed_inherited(&["librarian", "symbol-navigation"]), 2);
        assert!(l.contains("librarian"));
        assert!(l.contains("symbol-navigation"));
        drop(l);

        // Survives a reload: an /mcp reconnect must not re-serve the inherited guides.
        let l2 = GuideLedger::load("sess-fork-seed", Some(hints));
        assert!(l2.contains("librarian"), "seed_inherited must persist");
    }

    #[test]
    fn seed_inherited_is_a_no_op_once_the_ledger_has_its_own_history() {
        // The seed is the parent's keys as of dispatch; a later one (a resume
        // re-fires SubagentStart) would mark guides delivered that this
        // conversation never received.
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");

        let mut l = GuideLedger::load("sess-fork-late", Some(hints.clone()));
        l.insert("tracker-conventions".to_string());
        let before = std::fs::metadata(hints.join("sess-fork-late.json"))
            .unwrap()
            .modified()
            .unwrap();

        assert_eq!(l.seed_inherited(&["librarian"]), 0);
        assert!(!l.contains("librarian"), "a late seed must not land");
        assert!(l.contains("tracker-conventions"));
        let after = std::fs::metadata(hints.join("sess-fork-late.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after, "a refused seed must not rewrite the file");
    }

    #[test]
    fn re_arm_removes_only_the_named_topics_and_persists() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");

        let mut l = GuideLedger::load("sess-rearm", Some(hints.clone()));
        l.insert("project-activation-bootstrap".to_string());
        l.insert("librarian".to_string());
        l.insert("symbol-navigation".to_string());

        l.re_arm(&["project-activation-bootstrap"], RearmCause::ProjectSwitch);

        assert!(
            !l.contains("project-activation-bootstrap"),
            "named topic re-arms"
        );
        assert!(l.contains("librarian"), "unnamed topics are untouched");
        assert!(l.contains("symbol-navigation"));
        drop(l);

        // The removal must survive a reload, or an /mcp reconnect resurrects it.
        let l2 = GuideLedger::load("sess-rearm", Some(hints));
        assert!(
            !l2.contains("project-activation-bootstrap"),
            "re_arm must persist"
        );
        assert!(l2.contains("librarian"));
    }

    #[test]
    fn re_arm_of_an_absent_topic_is_a_no_op() {
        // File-backed rather than `GuideLedger::default()`: a `default()` ledger
        // has `path: None`, so `persist()` early-returns unconditionally and this
        // test could not tell a real no-op from a mutant that calls `persist()`
        // regardless of whether anything was removed. Reading and asserting the
        // file's mtime, as `expire_idle_that_changes_nothing_does_not_touch_the_file`
        // does, closes that gap.
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");

        let mut l = GuideLedger::load("sess-rearm-absent", Some(hints.clone()));
        l.insert("librarian".to_string());
        let before = std::fs::metadata(hints.join("sess-rearm-absent.json"))
            .unwrap()
            .modified()
            .unwrap();

        l.re_arm(&["never-emitted"], RearmCause::ProjectSwitch);
        assert!(l.contains("librarian"));

        let after = std::fs::metadata(hints.join("sess-rearm-absent.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(
            before, after,
            "re_arm of an absent topic must not rewrite the file"
        );
    }

    #[test]
    fn re_arm_removes_section_keys_of_the_named_topic() {
        let mut l = GuideLedger::anonymous(None);
        l.insert("librarian#Artifact Model".to_string());
        l.insert("librarian#Filter AST".to_string());
        l.insert("tracker-conventions".to_string());
        l.re_arm(&["librarian"], RearmCause::ProjectSwitch);
        assert!(!l.contains("librarian#Artifact Model"));
        assert!(!l.contains("librarian#Filter AST"));
        // Unrelated topics survive; and a topic that merely SHARES a prefix must not
        // be swept — `librarian` must not take `librarian-runtime` with it.
        assert!(l.contains("tracker-conventions"));
    }

    #[test]
    fn re_arm_does_not_sweep_a_topic_that_shares_a_name_prefix() {
        let mut l = GuideLedger::anonymous(None);
        l.insert("librarian-runtime".to_string());
        l.insert("librarian-runtime#Trackers".to_string());
        l.re_arm(&["librarian"], RearmCause::ProjectSwitch);
        assert!(l.contains("librarian-runtime"));
        assert!(l.contains("librarian-runtime#Trackers"));
    }
    #[test]
    fn every_rearm_path_records_the_cause_of_what_it_removed() {
        use std::time::Duration;
        let causes = |l: &mut GuideLedger| l.take_rearm_causes();

        let mut l = GuideLedger::anonymous(None);
        l.insert("librarian".to_string());
        l.clear(RearmCause::PostCompact);
        assert_eq!(causes(&mut l), vec!["post_compact"]);

        l.insert("librarian".to_string());
        l.clear(RearmCause::Activate);
        assert_eq!(causes(&mut l), vec!["activate"]);

        l.insert("librarian".to_string());
        l.re_arm(&["librarian"], RearmCause::ProjectSwitch);
        assert_eq!(causes(&mut l), vec!["project_switch"]);

        l.insert("librarian".to_string());
        l.re_arm(&["librarian"], RearmCause::SubagentRearm);
        assert_eq!(causes(&mut l), vec!["subagent_rearm"]);

        l.insert("librarian".to_string());
        l.backdate_for_test("librarian", chrono::Duration::hours(6));
        assert_eq!(l.expire_idle(Duration::from_secs(2 * 60 * 60)), 1);
        assert_eq!(causes(&mut l), vec!["idle_ttl"]);

        // A conversation change drops what the old one held, and says why.
        l.insert("librarian".to_string());
        l.rekey("conv-b");
        assert_eq!(causes(&mut l), vec!["rekey"]);

        // Nothing held, nothing dropped: no cause.
        l.rekey("conv-c");
        assert!(causes(&mut l).is_empty());

        // An adopt with no history to restore drops the held keys, and says why.
        l.insert("librarian".to_string());
        l.adopt("conv-d");
        assert_eq!(causes(&mut l), vec!["adopt"]);
    }

    #[test]
    fn adopt_records_no_cause_when_the_restored_history_holds_every_key_it_replaced() {
        let dir = tempdir().unwrap();
        let mut l = GuideLedger::load("conv-a", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());

        // The same conversation re-read from its own file: nothing was forgotten.
        l.adopt("conv-a");

        assert!(l.contains("librarian"));
        assert!(
            l.take_rearm_causes().is_empty(),
            "a key that survived the adopt must not be reported as re-armed"
        );
    }

    #[test]
    fn a_rearm_that_removed_nothing_records_no_cause() {
        let mut l = GuideLedger::anonymous(None);
        l.clear(RearmCause::PostCompact);
        l.re_arm(&["never-emitted"], RearmCause::ProjectSwitch);
        assert!(l.take_rearm_causes().is_empty());
    }

    #[test]
    fn reminder_pending_is_taken_once() {
        let mut l = GuideLedger::anonymous(None);
        assert!(!l.take_reminder_pending(), "a new ledger holds no reminder");
        l.set_reminder_pending(true);
        assert!(l.take_reminder_pending());
        assert!(!l.take_reminder_pending(), "taking resets the flag");
    }

    #[test]
    fn reminder_pending_is_not_persisted() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("reminder-session", Some(dir.path().to_path_buf()));
        l.insert("a".to_string());
        l.set_reminder_pending(true);
        l.insert("b".to_string());
        let mut reloaded = GuideLedger::load("reminder-session", Some(dir.path().to_path_buf()));
        assert!(
            !reloaded.take_reminder_pending(),
            "the flag says what this server start did, so a later start must not inherit it"
        );
    }

    #[test]
    fn clear_drops_the_reminder_pending() {
        let mut l = GuideLedger::anonymous(None);
        l.insert("a".to_string());
        l.set_reminder_pending(true);
        l.clear(RearmCause::PostCompact);
        assert!(
            !l.take_reminder_pending(),
            "after a compaction the model needs the whole guide, not a reminder"
        );
    }

    #[test]
    fn a_sibling_loads_the_file_next_to_the_ledger() {
        let hints = tempfile::tempdir().unwrap();
        let mut box_ledger = GuideLedger::load("box-sess", Some(hints.path().to_path_buf()));
        box_ledger.insert("box-core".to_string());
        let main = GuideLedger::load("sess", Some(hints.path().to_path_buf()));
        let sibling = main.sibling("box-sess");
        assert!(sibling.contains("box-core"));
        assert_eq!(sibling.key(), Some("box-sess"));
        assert!(
            !main.contains("box-core"),
            "the main ledger is another file"
        );
    }

    #[test]
    fn a_sibling_of_an_anonymous_ledger_is_anonymous() {
        let mut sibling = GuideLedger::anonymous(None).sibling("box-sess");
        assert_eq!(sibling.key(), None);
        assert!(sibling.insert("x".to_string()));
        assert!(sibling.contains("x"), "it still works in memory");
    }

    #[test]
    fn re_arm_box_ledgers_reaches_the_box_ledger_of_the_cli_session_and_of_the_key() {
        let hints = tempfile::tempdir().unwrap();
        let dir = Some(hints.path().to_path_buf());
        for id in ["spawn-a", "conv-b"] {
            let mut box_ledger = GuideLedger::load(&format!("box-{id}"), dir.clone());
            box_ledger.insert("box-core".to_string());
            box_ledger.insert("box-readme#aaaa1111/k/bbbb2222".to_string());
            box_ledger.insert("another-topic".to_string());
        }
        // The server was spawned under `spawn-a`; a `/clear` gave the conversation the key `conv-b`.
        let mut led = GuideLedger::load("spawn-a", dir.clone());
        led.set_cli_session(Some("spawn-a".to_string()));
        led.rekey("conv-b");
        led.re_arm_box_ledgers(RearmCause::Rekey);
        for id in ["spawn-a", "conv-b"] {
            let after = GuideLedger::load(&format!("box-{id}"), dir.clone());
            assert!(!after.contains("box-core"), "box-{id}");
            assert!(
                !after.contains("box-readme#aaaa1111/k/bbbb2222"),
                "box-{id}"
            );
            assert!(
                after.contains("another-topic"),
                "box-{id}: other topics stay"
            );
        }
    }

    #[test]
    fn re_arm_box_ledgers_with_no_cli_session_reaches_only_the_key() {
        let hints = tempfile::tempdir().unwrap();
        let dir = Some(hints.path().to_path_buf());
        let mut only = GuideLedger::load("box-conv-b", dir.clone());
        only.insert("box-core".to_string());
        let mut other = GuideLedger::load("box-spawn-a", dir.clone());
        other.insert("box-core".to_string());
        let led = GuideLedger::load("conv-b", dir.clone());
        led.re_arm_box_ledgers(RearmCause::Rekey);
        assert!(!GuideLedger::load("box-conv-b", dir.clone()).contains("box-core"));
        assert!(GuideLedger::load("box-spawn-a", dir).contains("box-core"));
    }

    #[test]
    fn a_compaction_re_arms_the_printed_readmes_and_keeps_the_core_card() {
        let hints = tempfile::tempdir().unwrap();
        let dir = Some(hints.path().to_path_buf());
        let mut box_ledger = GuideLedger::load("box-conv-b", dir.clone());
        box_ledger.insert("box-core".to_string());
        box_ledger.insert("box-readme#aaaa1111/k/bbbb2222".to_string());
        box_ledger.insert("another-topic".to_string());
        GuideLedger::load("conv-b", dir.clone()).re_arm_box_ledgers(RearmCause::PostCompact);
        let after = GuideLedger::load("box-conv-b", dir);
        assert!(after.contains("box-core"), "the card is not printed twice");
        assert!(
            !after.contains("box-readme#aaaa1111/k/bbbb2222"),
            "a readme prints again after a compaction"
        );
        assert!(after.contains("another-topic"));
    }

    #[test]
    fn a_new_conversation_does_not_inherit_the_reminder_pending() {
        // `/clear` after a restart: the new conversation never saw the guide.
        for adopt in [false, true] {
            let mut l = GuideLedger::anonymous(None);
            l.insert("a".to_string());
            l.set_reminder_pending(true);
            if adopt {
                l.adopt("other-conversation");
            } else {
                l.rekey("other-conversation");
            }
            assert!(
                !l.take_reminder_pending(),
                "a re-keyed ledger (adopt={adopt}) belongs to a conversation that holds no guide"
            );
        }
    }

    #[test]
    fn the_reminder_pending_is_spent_when_the_opener_is_stamped_by_other_means() {
        // The first call after a restart may be `get_guide("project-activation-bootstrap")`:
        // it stamps the topic, so the opener declines and the flag would stay armed.
        let mut l = GuideLedger::anonymous(None);
        l.set_reminder_pending(true);
        l.insert(crate::prompts::SESSION_OPENING_GUIDE.to_string());
        assert!(!l.take_reminder_pending());
    }

    #[test]
    fn an_unsaved_re_arm_forgets_in_memory_and_leaves_the_file_for_the_next_start() {
        // Two server starts with no call between them: the first start's re-arm must not
        // delete the opener from disk, or the second start loads an empty ledger and
        // cannot tell that the model holds the guide.
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("unsaved-rearm", Some(dir.path().to_path_buf()));
        l.insert("project-activation-bootstrap".to_string());
        l.re_arm_unsaved(&["project-activation-bootstrap"], RearmCause::ProjectSwitch);
        assert!(
            !l.contains("project-activation-bootstrap"),
            "forgotten in memory"
        );
        assert_eq!(l.take_rearm_causes(), vec!["project_switch"]);
        let next = GuideLedger::load("unsaved-rearm", Some(dir.path().to_path_buf()));
        assert!(
            next.contains("project-activation-bootstrap"),
            "the file must keep the opener until the next stamp persists the new state"
        );
    }

    #[test]
    fn causes_wait_for_the_next_delivery_and_are_taken_once() {
        let mut l = GuideLedger::anonymous(None);
        l.insert("a".to_string());
        l.clear(RearmCause::PostCompact);
        l.insert("b".to_string());
        l.re_arm(&["b"], RearmCause::PostCompact);
        assert_eq!(l.take_rearm_causes(), vec!["post_compact"], "deduplicated");
        assert!(l.take_rearm_causes().is_empty(), "taken once");
    }

    #[test]
    fn expire_idle_rearms_only_topics_older_than_the_ttl() {
        use std::time::Duration;
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();

        // Hand-build a file with one stale topic and one fresh one, so the test
        // does not have to sleep.
        let stale = chrono::Utc::now() - chrono::Duration::hours(6);
        let fresh = chrono::Utc::now();
        let body = serde_json::json!({
            "librarian": stale.to_rfc3339(),
            "symbol-navigation": fresh.to_rfc3339(),
        });
        std::fs::write(hints.join("sess-ttl.json"), body.to_string()).unwrap();

        let mut l = GuideLedger::load("sess-ttl", Some(hints));
        let rearmed = l.expire_idle(Duration::from_secs(2 * 60 * 60)); // 2h

        assert_eq!(rearmed, 1);
        assert!(!l.contains("librarian"), "6h-old topic is past a 2h TTL");
        assert!(l.contains("symbol-navigation"), "fresh topic survives");
    }

    #[test]
    fn expire_idle_that_changes_nothing_does_not_touch_the_file() {
        use std::time::Duration;
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");

        let mut l = GuideLedger::load("sess-noop", Some(hints.clone()));
        l.insert("librarian".to_string());
        let before = std::fs::metadata(hints.join("sess-noop.json"))
            .unwrap()
            .modified()
            .unwrap();

        let rearmed = l.expire_idle(Duration::from_secs(86_400)); // 24h — nothing is that old
        assert_eq!(rearmed, 0);

        let after = std::fs::metadata(hints.join("sess-noop.json"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(before, after, "a no-op expiry must not rewrite the file");
    }

    #[test]
    fn expire_idle_of_an_unconvertible_duration_is_a_no_op() {
        // std::time::Duration::MAX is far outside chrono::Duration's representable
        // range, so `from_std` fails and the `else { return 0 }` branch fires
        // without ever touching `self.emitted`. A mutant that returns
        // `self.emitted.len()` instead of `0` here would return 1, not 0 — this
        // is the only test that exercises that branch at all.
        let mut l = GuideLedger::default();
        l.insert("librarian".to_string());
        assert_eq!(l.expire_idle(std::time::Duration::MAX), 0);
        assert!(l.contains("librarian"));
    }

    #[test]
    fn gc_drops_ledgers_idle_past_the_window_and_keeps_the_rest() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();

        let ancient = chrono::Utc::now() - chrono::Duration::days(40);
        let recent = chrono::Utc::now() - chrono::Duration::days(3);
        std::fs::write(
            hints.join("dead.json"),
            serde_json::json!({ "librarian": ancient.to_rfc3339() }).to_string(),
        )
        .unwrap();
        std::fs::write(
            hints.join("alive.json"),
            serde_json::json!({ "librarian": recent.to_rfc3339() }).to_string(),
        )
        .unwrap();

        // GC runs as a side effect of loading any ledger in that directory.
        let _ = GuideLedger::load("some-other-session", Some(hints.clone()));

        assert!(
            !hints.join("dead.json").exists(),
            "40-day-idle ledger must be pruned"
        );
        assert!(
            hints.join("alive.json").exists(),
            "3-day-idle ledger must survive"
        );
    }

    #[test]
    fn gc_keeps_a_ledger_whose_newest_stamp_is_fresh_even_if_its_oldest_is_not() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();

        // A long-running session: first guide delivered 40 days ago, still active.
        let old = chrono::Utc::now() - chrono::Duration::days(40);
        let now = chrono::Utc::now();
        std::fs::write(
            hints.join("long-runner.json"),
            serde_json::json!({
                "project-activation-bootstrap": old.to_rfc3339(),
                "librarian": now.to_rfc3339(),
            })
            .to_string(),
        )
        .unwrap();

        let _ = GuideLedger::load("some-other-session", Some(hints.clone()));

        assert!(
            hints.join("long-runner.json").exists(),
            "idle age is the NEWEST stamp; a 28.9-day session was observed in the wild"
        );
    }

    #[test]
    fn gc_never_prunes_the_ledger_being_loaded() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();
        let ancient = chrono::Utc::now() - chrono::Duration::days(40);
        std::fs::write(
            hints.join("mine.json"),
            serde_json::json!({ "librarian": ancient.to_rfc3339() }).to_string(),
        )
        .unwrap();

        // Loading my own stale ledger must return its contents, not delete them
        // mid-call and hand me an empty set.
        let l = GuideLedger::load("mine", Some(hints.clone()));
        assert!(l.contains("librarian"));
    }

    #[test]
    fn gc_ignores_non_json_files_even_when_ancient() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();

        // A stray non-ledger file with an ancient mtime must survive: gc's
        // directory walk is scoped to files it recognizes as ledgers (`.json`),
        // never to "anything old in this directory". This directory may be
        // relocated to a user-level state dir in future, which is why the
        // filter is by extension, not by age.
        let stray = hints.join("notes.txt");
        std::fs::write(&stray, "not a ledger").unwrap();
        let ancient_mtime =
            std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 24 * 60 * 60);
        filetime::set_file_mtime(&stray, filetime::FileTime::from_system_time(ancient_mtime))
            .unwrap();

        let _ = GuideLedger::load("some-other-session", Some(hints.clone()));

        assert!(
            stray.exists(),
            "gc must never delete a file without a .json extension"
        );
    }

    #[test]
    fn gc_keeps_an_unparseable_json_file_with_a_fresh_mtime() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();

        // Garbage content: read_entries returns an empty map, so `newest` is
        // None and gc must fall back to file_mtime. A fresh mtime means the
        // file is not idle yet — this pins the fallback's "keep" direction.
        let garbage = hints.join("garbage.json");
        std::fs::write(&garbage, "not valid json").unwrap();

        let _ = GuideLedger::load("some-other-session", Some(hints.clone()));

        assert!(
            garbage.exists(),
            "an unparseable .json file with a fresh mtime must survive"
        );
    }

    #[test]
    fn gc_prunes_an_unparseable_json_file_with_an_ancient_mtime() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();

        // Same garbage content, but an ancient mtime: the mtime fallback must
        // still catch a genuinely idle file. This is the branch
        // `newest.or_else(|| file_mtime(&path))` exists for, and it pins the
        // fallback's "prune" direction — without it, an unparseable ledger
        // would never be collected (a leak).
        let garbage = hints.join("garbage.json");
        std::fs::write(&garbage, "not valid json").unwrap();
        let ancient_mtime =
            std::time::SystemTime::now() - std::time::Duration::from_secs(40 * 24 * 60 * 60);
        filetime::set_file_mtime(
            &garbage,
            filetime::FileTime::from_system_time(ancient_mtime),
        )
        .unwrap();

        let _ = GuideLedger::load("some-other-session", Some(hints.clone()));

        assert!(
            !garbage.exists(),
            "an unparseable .json file with an ancient mtime must be pruned via the mtime fallback"
        );
    }

    #[test]
    fn gc_keeps_a_json_file_whose_mtime_predates_the_unix_epoch() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();

        // A pre-epoch mtime makes `modified.duration_since(UNIX_EPOCH)` return
        // Err, so `file_mtime` yields None too — the fail-safe path where
        // NEITHER a stamp NOR a usable mtime exists. `idle_since` must then be
        // None, and the file must survive: a mutant that substitutes any
        // "assume idle" default here (e.g. `.or(Some(cutoff))`) would delete a
        // file gc has no evidence about, which is the inversion the design
        // exists to prevent.
        //
        // Portability: FileTime::from_unix_time(-100, 0) sets a mtime just
        // before 1970. On Windows this remains a valid, in-range FILETIME
        // (which natively supports dates back to 1601), and std's SystemTime
        // on every supported platform can represent pre-epoch instants, so
        // `duration_since(UNIX_EPOCH)` returning Err is expected everywhere,
        // not a Unix-only artifact. Not #[cfg(unix)]-gated on that basis.
        let garbage = hints.join("garbage.json");
        std::fs::write(&garbage, "not valid json").unwrap();
        filetime::set_file_mtime(&garbage, filetime::FileTime::from_unix_time(-100, 0)).unwrap();

        let _ = GuideLedger::load("some-other-session", Some(hints.clone()));

        assert!(
            garbage.exists(),
            "a file with neither a parseable stamp nor a usable mtime must never be pruned"
        );
    }

    #[test]
    fn an_anonymous_ledger_never_persists_even_with_a_ttl() {
        // Tier 2's whole contract: in-process only. A path here would mint files
        // under a key nothing can ever match.
        use std::time::Duration;
        let mut l = GuideLedger::anonymous(Some(Duration::from_secs(7200)));
        l.insert("librarian".to_string());
        assert!(l.contains("librarian"));
        assert!(
            l.path_for_test().is_none(),
            "anonymous ledger must have no path"
        );
    }

    #[test]
    fn tick_expires_topics_older_than_the_ttl_and_leaves_fresh_ones() {
        use std::time::Duration;
        let mut l = GuideLedger::anonymous(Some(Duration::from_secs(3600)));
        l.insert("stale".to_string());
        l.insert("fresh".to_string());
        l.backdate_for_test("stale", chrono::Duration::hours(2));
        assert_eq!(l.tick(), 1);
        assert!(!l.contains("stale"));
        assert!(l.contains("fresh"));
    }

    #[test]
    fn tick_on_a_ledger_with_no_ttl_expires_nothing_however_old() {
        // Tier 1 must never expire by time — the rendezvous is its mechanism.
        // Kills a mutation applying DEFAULT_IDLE_TTL_SECS unconditionally.
        let mut l = GuideLedger::anonymous(None);
        l.insert("ancient".to_string());
        l.backdate_for_test("ancient", chrono::Duration::days(30));
        assert_eq!(l.tick(), 0);
        assert!(l.contains("ancient"));
    }

    #[test]
    fn a_keyed_ledger_loaded_from_disk_has_no_ttl_by_default() {
        // Kills a mutation giving every ledger the anonymous TTL.
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("s1", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());
        l.backdate_for_test("librarian", chrono::Duration::days(30));
        assert_eq!(l.tick(), 0, "tier 1 must not expire by time");
    }

    #[test]
    fn expiring_the_last_topic_deletes_the_file_so_the_session_opener_re_fires() {
        // DECISION, not an accident (spec §7, confirmed 2026-08-18): a fully
        // expired ledger re-opens the session. An empty ledger always lacks
        // `SESSION_OPENING_GUIDE`, so the opener's trigger
        // (`engines::emitters::emit_session_opener`, `src/engines/emitters.rs`:
        // fires when that topic is absent from the ledger) — holds again
        // once loaded; persist deletes the file when the map empties, so a
        // reload comes back empty and the opener fires. Pinned because both
        // halves look like reasonable refactors: making persist write `{}`
        // instead of deleting would suppress the opener permanently, and
        // nothing else would catch it.
        use std::time::Duration;
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("s-expire", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());
        let path = dir.path().join("s-expire.json");
        assert!(path.exists(), "precondition: the ledger was persisted");

        l.backdate_for_test("librarian", chrono::Duration::hours(3));
        assert_eq!(l.expire_idle(Duration::from_secs(3600)), 1);

        assert!(!path.exists(), "an emptied ledger must remove its file");
        let reloaded = GuideLedger::load("s-expire", Some(dir.path().to_path_buf()));
        assert!(
            reloaded.is_empty(),
            "a reloaded empty ledger must re-fire the opener"
        );
    }

    #[test]
    fn rekey_repoints_the_path_and_forgets_every_topic() {
        // A new conversation holds nothing, so the re-arm is TOTAL — not the
        // surgical `re_arm(&[...])` a project switch uses.
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("conv-a", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());
        l.insert("progressive-disclosure".to_string());
        assert!(dir.path().join("conv-a.json").exists());

        l.rekey("conv-b");

        assert!(l.is_empty(), "a new conversation holds nothing");
        assert!(!l.contains("librarian"));
        assert!(!l.contains("progressive-disclosure"));
        assert_eq!(
            l.path_for_test(),
            Some(dir.path().join("conv-b.json").as_path()),
            "storage repoints at the new conversation"
        );
        assert!(
            dir.path().join("conv-a.json").exists(),
            "the old session's file is left alone: it may still belong to a live \
             sibling process, and the 35-day GC collects it otherwise"
        );
    }

    #[test]
    fn rekey_does_not_persist_over_the_new_sessions_file() {
        // `persist()` on an empty map DELETES the file. Calling it from `rekey`
        // would wipe the incoming conversation's own ledger — which may belong
        // to a sibling process that is still serving it.
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("conv-a", Some(dir.path().to_path_buf()));
        std::fs::write(
            dir.path().join("conv-b.json"),
            r#"{"librarian":"2026-08-18T00:00:00Z"}"#,
        )
        .unwrap();
        l.insert("librarian".to_string());

        l.rekey("conv-b");

        assert!(
            dir.path().join("conv-b.json").exists(),
            "rekey must not write (and therefore must not delete) the new key's file"
        );
    }

    #[test]
    fn rekey_clears_notices_so_the_new_conversation_is_told_again() {
        // Notices are one-shot per conversation, like guides. A conversation
        // that has never been told must be told — `clear` re-arms them for the
        // same reason, and `rekey` is the stronger event.
        let mut l = GuideLedger::default();
        assert!(l.notice_once("worktree-read-root"));
        assert!(!l.notice_once("worktree-read-root"));

        l.rekey("conv-b");

        assert!(
            l.notice_once("worktree-read-root"),
            "a new conversation has never been told"
        );
    }

    #[test]
    fn rekey_on_an_anonymous_ledger_clears_state_and_stays_path_less() {
        // Claude Code before v2.1.154 runs the companion hook but does not set
        // CLAUDE_CODE_SESSION_ID, so the env chain yields Anonymous while a
        // session id still arrives through the rendezvous. Promoting
        // anonymous -> keyed here would mean running GC and load against a
        // directory this process already decided not to touch, so the ledger
        // re-arms in memory and stays ephemeral. Only cross-restart persistence
        // is missing, which that Claude Code version never had.
        let mut l = GuideLedger::anonymous(None);
        l.insert("librarian".to_string());
        assert!(l.notice_once("worktree-read-root"));

        l.rekey("conv-b");

        assert!(l.is_empty(), "the session change still re-arms every topic");
        assert!(l.notice_once("worktree-read-root"));
        assert!(
            l.path_for_test().is_none(),
            "an anonymous ledger stays path-less"
        );
    }

    #[test]
    fn rekey_sanitizes_the_session_id_it_is_handed() {
        // The id arrives from a file some other process wrote, so it is exactly
        // as untrusted as the env value `load` already sanitizes. Without the
        // sanitize the ledger would escape its own directory.
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("conv-a", Some(dir.path().to_path_buf()));

        l.rekey("../../escape");

        let p = l.path_for_test().expect("still keyed");
        assert_eq!(
            p.parent(),
            Some(dir.path()),
            "a sanitized basename cannot escape the ledger directory"
        );
        assert_eq!(p.file_name().unwrap(), "______escape.json");
    }

    #[test]
    fn a_fresh_ledger_reports_no_rendezvous() {
        // The gate must default CLOSED. A ledger that reports an active
        // rendezvous it never had would let Task 3 take the precise path on a
        // client where conversation changes are invisible — silently starving
        // the new conversation, which is the one thing the invariant forbids.
        let l = GuideLedger::anonymous(None);
        assert!(!l.rendezvous_active());
    }

    #[test]
    fn the_rendezvous_flag_round_trips() {
        let mut l = GuideLedger::anonymous(None);
        l.set_rendezvous_active(true);
        assert!(l.rendezvous_active());
    }

    #[test]
    fn rekey_preserves_the_rendezvous_flag() {
        // A session change means a NEW conversation, not a new server. The hook
        // that stamped our slot is still installed, so the gate must stay open
        // across a rekey — closing it would drop the whole feature the first
        // time /clear fires, which is exactly when it is needed.
        let mut l = GuideLedger::anonymous(None);
        l.set_rendezvous_active(true);
        l.rekey("conv-B");
        assert!(l.rendezvous_active(), "rekey must not close the gate");
    }

    #[test]
    fn rekey_if_changed_re_arms_only_when_the_conversation_actually_changes() {
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("conv-a", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());
        assert!(l.contains("librarian"));

        // The same conversation, restated — which is exactly what a PER-REQUEST
        // identity source does on every single call. This must be a no-op. If it
        // is not, the ledger is cleared on every call and every guide is
        // re-delivered forever: the delivery bug, reintroduced by its own fix.
        assert!(
            !l.rekey_if_changed("conv-a"),
            "an unchanged id must not re-arm"
        );
        assert!(
            l.contains("librarian"),
            "an unchanged conversation must keep the topics it was already sent"
        );

        // A different conversation holds nothing, so the re-arm is total.
        assert!(l.rekey_if_changed("conv-b"), "a new id must re-arm");
        assert!(!l.contains("librarian"));
    }

    #[test]
    fn a_freshly_loaded_ledger_already_knows_its_own_conversation() {
        // Kills the mutation where `load` leaves `key` unset. The first
        // meta-bearing request would then read as a conversation CHANGE to the
        // very conversation already being served, and wipe a correct ledger.
        let dir = tempfile::tempdir().unwrap();
        let mut l = GuideLedger::load("conv-a", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());
        assert!(!l.rekey_if_changed("conv-a"));
        assert!(l.contains("librarian"));
    }

    #[test]
    fn an_anonymous_ledger_adopts_a_conversation_once_and_then_holds_it() {
        // The anonymous tier has no key to start with, so the first assertion is
        // a genuine change; the second must not be. Covers the `None` arm of the
        // comparison, which the keyed tests above never reach.
        let mut l = GuideLedger::anonymous(None);
        l.insert("librarian".to_string());
        assert!(l.rekey_if_changed("conv-a"), "first adoption is a change");
        assert!(!l.contains("librarian"));

        l.insert("librarian".to_string());
        assert!(!l.rekey_if_changed("conv-a"), "re-stating it is not");
        assert!(l.contains("librarian"));
    }

    #[test]
    fn clear_preserves_the_rendezvous_flag() {
        // Same reasoning for the blunt path: clearing what the ledger holds
        // says nothing about whether a hook is installed.
        let mut l = GuideLedger::anonymous(None);
        l.set_rendezvous_active(true);
        l.insert("librarian".to_string());
        l.clear(RearmCause::PostCompact);
        assert!(l.rendezvous_active(), "clear must not close the gate");
    }

    #[test]
    fn clearing_the_guide_ledger_removes_its_anchored_sibling() {
        use crate::tools::anchored_ledger::with_anchored_ledger;
        let dir = tempdir().unwrap();
        let mut l = GuideLedger::load("s1", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());
        with_anchored_ledger(dir.path(), "s1", |a| a.insert("anchored:b/k".into()));
        with_anchored_ledger(dir.path(), "other", |a| a.insert("anchored:b/k".into()));

        l.clear(RearmCause::PostCompact);

        assert!(!dir.path().join("anchored-s1.json").exists());
        assert!(
            dir.path().join("anchored-other.json").exists(),
            "another principal's anchored ledger is untouched"
        );
    }

    #[test]
    fn clearing_an_empty_guide_ledger_still_removes_a_native_only_sessions_anchored_stamps() {
        use crate::tools::anchored_ledger::with_anchored_ledger;
        let dir = tempdir().unwrap();
        // A session that only ever met the native hook: no guide topic, anchored stamps only.
        with_anchored_ledger(dir.path(), "s1", |a| a.insert("anchored:b/k".into()));
        let mut l = GuideLedger::load("s1", Some(dir.path().to_path_buf()));
        assert!(l.is_empty(), "precondition: the guide ledger holds nothing");

        l.clear(RearmCause::PostCompact);

        assert!(
            !dir.path().join("anchored-s1.json").exists(),
            "a compaction re-arms a session whose guide ledger was already empty"
        );
    }

    #[test]
    fn clearing_an_anchored_or_box_ledger_does_not_cascade() {
        use crate::tools::anchored_ledger::with_anchored_ledger;
        let dir = tempdir().unwrap();
        with_anchored_ledger(dir.path(), "box-s1", |a| a.insert("x".into()));
        // `anchored-box-s1` is the anchored sibling of the principal `box-s1`; clearing the
        // box ledger `box-s1` must not look for `anchored-box-s1`.
        let mut b = GuideLedger::load("box-s1", Some(dir.path().to_path_buf()));
        b.insert("box-core".to_string());
        b.clear(RearmCause::PostCompact);
        assert!(dir.path().join("anchored-box-s1.json").exists());

        // Clearing the anchored ledger itself never recurses into `anchored-anchored-...`.
        with_anchored_ledger(dir.path(), "anchored-s1", |a| a.insert("y".into()));
        let mut a = GuideLedger::load("anchored-s1", Some(dir.path().to_path_buf()));
        a.clear(RearmCause::PostCompact);
        assert!(!dir.path().join("anchored-s1.json").exists());
        assert!(dir.path().join("anchored-anchored-s1.json").exists());
    }

    #[test]
    fn load_without_gc_does_not_prune() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();
        let ancient = chrono::Utc::now() - chrono::Duration::days(GC_MAX_IDLE_DAYS + 5);
        let stale = hints.join("dead.json");
        std::fs::write(
            &stale,
            serde_json::json!({ "librarian": ancient.to_rfc3339() }).to_string(),
        )
        .unwrap();

        let _ = GuideLedger::load_without_gc("other", Some(hints.clone()));
        assert!(
            stale.exists(),
            "load_without_gc leaves an idle ledger alone"
        );

        let _ = GuideLedger::load("other", Some(hints.clone()));
        assert!(!stale.exists(), "load prunes it");
    }

    /// The sweep opens every ledger of the directory (6672 files cost ~43 ms of each CLI call on
    /// 2026-12-15), so it runs once a day, not on every load. A stale ledger planted after a
    /// sweep stays until the day is over.
    #[test]
    fn a_load_within_a_day_of_a_sweep_does_not_sweep_again() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();
        let _ = GuideLedger::load("first", Some(hints.clone()));

        let ancient = chrono::Utc::now() - chrono::Duration::days(GC_MAX_IDLE_DAYS + 5);
        let stale = hints.join("dead.json");
        std::fs::write(
            &stale,
            serde_json::json!({ "librarian": ancient.to_rfc3339() }).to_string(),
        )
        .unwrap();

        let _ = GuideLedger::load("second", Some(hints.clone()));
        assert!(
            stale.exists(),
            "the second load found the sweep still fresh"
        );
    }

    /// A sweep older than a day runs again, so the retention window still holds.
    #[test]
    fn a_load_a_day_after_a_sweep_sweeps_again() {
        let dir = tempdir().unwrap();
        let hints = dir.path().join("guide_hints");
        std::fs::create_dir_all(&hints).unwrap();
        let _ = GuideLedger::load("first", Some(hints.clone()));

        let ancient = chrono::Utc::now() - chrono::Duration::days(GC_MAX_IDLE_DAYS + 5);
        let stale = hints.join("dead.json");
        std::fs::write(
            &stale,
            serde_json::json!({ "librarian": ancient.to_rfc3339() }).to_string(),
        )
        .unwrap();
        let marker = std::fs::File::options()
            .write(true)
            .open(hints.join(GC_MARKER))
            .expect("the first sweep left its marker");
        marker
            .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 86_400))
            .unwrap();

        let _ = GuideLedger::load("second", Some(hints.clone()));
        assert!(
            !stale.exists(),
            "a sweep two days old is due, so load pruned it"
        );
    }

    #[test]
    fn load_without_gc_reads_the_same_file_as_load() {
        let dir = tempdir().unwrap();
        let mut l = GuideLedger::load("s1", Some(dir.path().to_path_buf()));
        l.insert("librarian".to_string());
        let r = GuideLedger::load_without_gc("s1", Some(dir.path().to_path_buf()));
        assert!(r.contains("librarian"));
        assert_eq!(r.key(), Some("s1"));
    }
}
