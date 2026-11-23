//! MCP server — bridges our `Tool` registry to rmcp's `ServerHandler`.

use std::path::PathBuf;
use std::sync::Arc;

use crate::lsp::{LspManager, LspProvider};

use anyhow::{Context, Result};
#[cfg(feature = "http")]
use axum::response::IntoResponse;
use rmcp::{
    model::{
        CallToolRequestParams, CallToolResult, Content, ListToolsResult, PaginatedRequestParams,
        ServerCapabilities, ServerInfo, Tool as McpTool,
    },
    service::RequestContext,
    ErrorData as McpError, Peer, RoleServer, ServerHandler, ServiceExt,
};
use serde_json::Value;

use crate::agent::Agent;
use crate::tools::{
    approve_write::ApproveWrite,
    config::{Workspace, PROJECT_SCOPED},
    create_file::CreateFile,
    edit_file::EditFile,
    grep::Grep,
    library::Library,
    memory::Memory,
    progress,
    read_file::ReadFile,
    semantic::{Index, SemanticSearch},
    symbol::{CallGraph, EditCode, References, SymbolAt, Symbols},
    tree::Tree,
    Onboarding, RunCommand, Tool, ToolContext,
};
use crate::usage::UsageRecorder;
use crate::util::fs::display_path;
// Only the test modules reach for the forward-slash spelling, through `use super::*`.
#[cfg(test)]
use crate::util::fs::to_forward_slash;

// Note: `library` (action='register') writes libraries.json but is intentionally excluded —
// it is idempotent and write-lock overhead on registration is not warranted.
// `onboarding` writes memory but is also excluded — it is infrequent and
// memory writes are small; the `memory` tool's write actions cover the
// common case.

/// Everything `CodeScoutServer::from_parts` would otherwise read from the process
/// environment, captured as data so tests can inject it.
///
/// Tests must never call `std::env::set_var`: mutating `environ` while other test
/// threads call `getenv` is UB (glibc may `realloc` it under a concurrent reader), and
/// the reader set is effectively the whole suite — every `Agent::new` reads `HOME`.
/// See `docs/issues/archive/2026-07-13-test-env-access-ub-nonserial-writers-race-build-tool-context.md`.
#[derive(Debug, Clone, Default)]
pub struct ServerEnv {
    /// `CODESCOUT_PROBE` — registers the oversized-description probe tool.
    pub probe: bool,
    /// `CODESCOUT_GUARDS` — strictness of the `run_command` speed-bump gates (built-in
    /// dangerous-command patterns, source-file shell block, IL-3 pipe refusal). `from_env` resolves unset to
    /// `Permissive`; `Default` is `Strict`, so every test environment keeps the gates until
    /// it says otherwise.
    pub guard_mode: crate::util::path_security::GuardMode,
    /// `CLAUDE_CODE_SESSION_ID` — correlation id for `usage.db`. NOT the ledger
    /// key: see `session_id_explicit` / `harness_session_ids`, which resolve the
    /// ledger's identity under different collision requirements.
    pub cc_session_id: Option<String>,
    /// `CODESCOUT_SESSION_ID` — rank 1 of the ledger key chain. Trusted when set;
    /// documented as unique-per-conversation, since a value pinned in MCP config
    /// is constant across every conversation in that project.
    pub session_id_explicit: Option<String>,
    /// `(name, value)` for each of `session_key::HARNESS_SESSION_VARS` that is
    /// set, in probe order. Captured as data so tests inject without `set_var`.
    pub harness_session_ids: Vec<(&'static str, String)>,
    /// Overrides the per-user guide-hint ledger directory. `None` ⇒ derive it from
    /// `per_user_state_dir()`. Tests set this to a tempdir so they never touch — or
    /// depend on — the developer's real state directory.
    pub guide_hints_dir: Option<PathBuf>,
    /// `CODESCOUT_GUIDE_TTL_SECS` — anonymous-tier idle window. `None` ⇒ the
    /// default; `Some(0)` ⇒ no expiry at all, an explicit opt-out.
    pub guide_idle_ttl: Option<std::time::Duration>,
    /// Overrides the per-user rendezvous directory — pid-keyed slots a companion
    /// hook stamps with a fresh conversation id. `None` ⇒ derive it from
    /// `per_user_state_dir()`. Tests set this to a tempdir, same rationale as
    /// `guide_hints_dir`: no test may read, write, or garbage-collect the
    /// developer's real state directory.
    pub servers_dir: Option<PathBuf>,
    /// Overrides the per-user directory for pending subagent guide-rearm
    /// requests (`guide_rearm.rs`) — written by the companion's
    /// `SubagentStart` hook, consumed by the already-running server on its
    /// next request. `None` ⇒ derive it from `per_user_state_dir()`. Tests
    /// set this to a tempdir, same rationale as `guide_hints_dir` and
    /// `servers_dir`.
    pub guide_rearm_dir: Option<PathBuf>,
    /// `CODESCOUT_PEER_ENABLED` — raw value, layered against `[peer] enabled` in
    /// project.toml by `peer_enabled_at_runtime`. `None` ⇒ not set in the
    /// environment; captured raw (not pre-parsed to bool) so the layering function
    /// stays a pure, independently-testable unit — see `parse_rerank_opt_in` for
    /// why an inline env read is avoided here too.
    #[cfg(unix)]
    pub peer_enabled: Option<String>,
    /// Inputs for the librarian runtime (workspace/db/embed/cwd).
    pub librarian: crate::librarian::LibrarianEnv,
}

/// Ceiling for an operator-supplied `CODESCOUT_GUIDE_TTL_SECS`: 100 years, far
/// past any plausible idle window and comfortably inside the range chrono can
/// subtract from `Utc::now()` without overflowing.
///
/// `std::time::Duration::from_std` (the guard `expire_idle` already applies,
/// `src/tools/guide_ledger.rs`) only rejects values adjacent to `u64::MAX` — it
/// converts happily for anything chrono's own `TimeDelta` cannot represent
/// below that. `chrono::DateTime::sub` is `checked_sub_signed(rhs).expect(...)`,
/// which panics once the subtraction overflows chrono's range, so an
/// unclamped huge value reaches a live panic band `from_std` does not cover —
/// on the anonymous tier's per-request `tick()` path, not at startup. Clamping
/// at the parse site (rather than in `expire_idle`, which this task does not
/// own) means a malicious or fat-fingered env var degrades to "TTL effectively
/// never fires" instead of unwinding every guide-eligible call.
// cap-class: NOT_A_CAP — clamp on a parsed env-var duration guarding a chrono overflow panic; it bounds a TTL, not any returned content
const MAX_GUIDE_TTL_SECS: u64 = 60 * 60 * 24 * 365 * 100;

/// Parse `CODESCOUT_GUIDE_TTL_SECS`, clamped to [`MAX_GUIDE_TTL_SECS`]. `None`
/// on anything unparseable — a typo'd env var falls back to the caller's
/// default rather than erroring.
fn parse_guide_idle_ttl(raw: &str) -> Option<std::time::Duration> {
    raw.trim()
        .parse::<u64>()
        .ok()
        .map(|secs| std::time::Duration::from_secs(secs.min(MAX_GUIDE_TTL_SECS)))
}

impl ServerEnv {
    /// Read the real process environment. The production entry point.
    pub fn from_env() -> Self {
        Self {
            probe: std::env::var("CODESCOUT_PROBE")
                .ok()
                .filter(|v| !v.is_empty() && v != "0")
                .is_some(),
            cc_session_id: std::env::var("CLAUDE_CODE_SESSION_ID")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            session_id_explicit: std::env::var("CODESCOUT_SESSION_ID").ok(),
            harness_session_ids: crate::tools::session_key::HARNESS_SESSION_VARS
                .iter()
                .filter_map(|name| std::env::var(name).ok().map(|v| (*name, v)))
                .collect(),
            guide_hints_dir: None,
            guard_mode: crate::util::path_security::GuardMode::from_process_env(),
            guide_idle_ttl: std::env::var("CODESCOUT_GUIDE_TTL_SECS")
                .ok()
                .and_then(|v| parse_guide_idle_ttl(&v)),
            servers_dir: None,
            guide_rearm_dir: None,
            #[cfg(unix)]
            peer_enabled: std::env::var("CODESCOUT_PEER_ENABLED").ok(),
            librarian: crate::librarian::LibrarianEnv::from_env(),
        }
    }
}

/// A shared handle to one principal's guide ledger. See `CodeScoutServer::live_ledger`.
type LedgerHandle = Arc<parking_lot::Mutex<crate::tools::guide_ledger::GuideLedger>>;

#[derive(Clone)]
pub struct CodeScoutServer {
    agent: Agent,
    lsp: Arc<dyn LspProvider>,
    output_buffer: Arc<crate::tools::output_buffer::OutputBuffer>,
    // Arc<dyn Tool>: heterogeneous collection of 23+ different tool types dispatched by name at runtime.
    tools: Vec<Arc<dyn Tool>>,
    /// Pre-computed at construction, wrapped in `Arc<RwLock<>>` so that
    /// `activate_project` can refresh the string mid-session without
    /// reconstructing the server. `get_info()` is sync so we read-lock;
    /// `refresh_instructions()` write-locks after each `activate_project`.
    instructions: Arc<parking_lot::RwLock<String>>,
    section_coverage: Arc<std::sync::Mutex<crate::tools::section_coverage::SectionCoverage>>,
    /// Session-scoped set of guide topics already hinted to the model.
    /// `workspace(action="activate")` touches this conditionally, not always:
    /// a genuine project switch re-arms just the project-scoped topic when a
    /// companion rendezvous is active, falls back to clearing the whole set
    /// when it isn't (a `/clear` would otherwise be invisible to the server),
    /// and a same-project re-activation leaves it alone entirely. See
    /// `ActivateProject::call` (`PROJECT_SCOPED`, `rendezvous_active`). The
    /// ledger can also arrive non-empty straight from construction — a
    /// reconnect within one conversation — in which case
    /// `CodeScoutServer::from_parts_with_env` re-arms the project-scoped
    /// topic itself, before any `activate` runs.
    ///
    /// **A slot holding a HANDLE, not the ledger itself.** Adoption swaps which
    /// principal's ledger the slot points at; it never rewrites a ledger's contents
    /// in place. Each call resolves its handle once, at adoption, and carries that
    /// handle in its `ToolContext` for the whole call. So a call still running when a
    /// sibling principal adopts keeps writing to its own ledger. When adoption used to
    /// swap contents under one shared `Arc`, a slow call decided its guide delivery
    /// against whichever principal adopted last: measured 2026-09-24 as 2 of 4 parallel
    /// subagents denied a first-call guide while a third got it three times
    /// (docs/issues/archive/2026-09-24-concurrent-subagents-guide-deliveries-land-in-the-wrong-subagent.md).
    /// Read it through [`live_ledger`](Self::live_ledger); inside a call, use
    /// `ctx.guide_hints_emitted`, never the slot.
    live_ledger: Arc<parking_lot::Mutex<LedgerHandle>>,
    /// Ledgers for principals this process has served but is not serving right
    /// now — the "restore" half that [`GuideLedger::rekey`] alone cannot provide,
    /// because its re-arm is total by design.
    ///
    /// Without this, adopting a principal FIXES the subagent and moves the defect
    /// to the parent's return leg: the subagent's adoption clears the parent's
    /// delivered-set, and a parent's later call asserts nothing, so nothing keys
    /// back. The parent is then served from the subagent's ledger and suppressed
    /// on every topic the subagent consumed — starvation, the unsafe direction.
    /// Measured before it could ship, at `context-injection-session-log:F-3`.
    ///
    /// **Unbounded by construction, and that is the lesser evil.** One entry per
    /// principal for the life of the process; a long session spawning many
    /// subagents accumulates them. Eviction is deliberately not implemented here
    /// rather than implemented badly: evicting a live principal's ledger
    /// re-delivers its guides, which is this ledger's documented safe direction,
    /// but evicting on any policy keyed to recency would silently re-introduce
    /// the starvation above for a principal that merely paused. An entry is a
    /// `BTreeMap` of topic→timestamp, so the cost is bytes rather than anything
    /// structural.
    ///
    /// **Never holds the live ledger.** `poll_rendezvous` rekeys the live ledger IN
    /// PLACE on `/clear`, so if it were also filed here under its old key, that entry
    /// would silently point at a ledger keyed to the new conversation, and a later
    /// re-adoption of the old key would restore the wrong history. Adoption therefore
    /// MOVES handles: the target leaves this map as it becomes live, and the outgoing
    /// handle enters it as it stops being live (`bug-fix-session-log:W-145`).
    parked_ledgers: Arc<parking_lot::Mutex<std::collections::HashMap<String, LedgerHandle>>>,
    /// The ledger key this process was constructed with — the PARENT's identity.
    ///
    /// A parent's calls assert no principal, so `None` cannot mean "leave the
    /// ledger alone": after a subagent has been adopted, that is exactly how the
    /// parent ends up served from its child's ledger. `None` means "restore
    /// this", and this field is what it restores to. `None` here in turn means
    /// the ledger was anonymous at construction, where there is no identity to
    /// return to and the pre-existing behaviour is correct.
    base_ledger_key: Option<String>,
    /// This MCP server process's own id — a fresh uuid per construction.
    session_id: String,
    /// Receive sequence within this connection, separate from reusable JSON-RPC IDs.
    #[cfg(target_os = "linux")]
    observation_sequence: Arc<std::sync::atomic::AtomicU64>,
    /// The Claude Code session's id, resolved ONCE here (env var, then the
    /// shared file, then a uuid) and handed to every consumer.
    ///
    /// Resolved once on purpose. `src/usage/mod.rs` used to re-derive this by
    /// reading `.codescout/cc_session_id` directly, which is per-PROJECT: with
    /// two Claude Code sessions open on one repo, both attributed their calls to
    /// whichever id the file held last, so telemetry could not tell them apart
    /// — exactly the case the env var exists to disambiguate.
    /// docs/issues/archive/2026-08-16-usage-db-attributes-calls-to-a-shared-session-id-file.md
    cc_session_id: String,
    /// Resolved conversation identity for the guide ledger. Distinct from
    /// `cc_session_id`, which is usage-correlation only.
    ///
    /// Unread for now: Task 1 (this) only resolves and stores it. Tasks 2, 4
    /// and 5 of the guide-ledger-phase-b-identity plan branch on it (the
    /// Anonymous-tier ledger, idle re-arm, and eviction). `expect` (not
    /// `allow`) so `unfulfilled_lint_expectations` fires the moment a later
    /// task adds the first read, instead of riding silently forever.
    #[expect(
        dead_code,
        reason = "read by tasks 2/4/5 of guide-ledger-phase-b-identity"
    )]
    session_key: crate::tools::session_key::SessionKey,
    /// Pid-keyed rendezvous slot published at construction so a companion hook
    /// can stamp a fresh conversation id into an already-running server.
    ///
    /// Behind a `Mutex` because [`Rendezvous::poll`] memoizes the last mtime it
    /// parsed at, and the request path only ever holds `&self`.
    rendezvous: Arc<parking_lot::Mutex<crate::tools::rendezvous::Rendezvous>>,
    /// Pending subagent guide-rearm requests, written by the companion's
    /// `SubagentStart` hook and polled on every request (`poll_guide_rearm`,
    /// alongside `poll_rendezvous`) — see `src/tools/guide_rearm.rs` module docs.
    /// Plain field, no `Arc<Mutex<_>>`: `poll()` takes `&self` and does only
    /// filesystem I/O, with no in-memory state to synchronize.
    guide_rearm: crate::tools::guide_rearm::GuideRearmInbox,
    debug: bool,
    /// Last capabilities snapshot that was broadcast to the client via
    /// `notifications/tools/list_changed`. Used to suppress redundant broadcasts.
    last_broadcast_caps: Arc<parking_lot::Mutex<Option<crate::tools::ToolCapabilities>>>,
    /// MCP resource registry — replaceable on `activate_project` to pick up a new
    /// memory dir. Held behind `RwLock<Arc<...>>` so list/read only need a read lock
    /// while replacement takes a write lock.
    resources: Arc<tokio::sync::RwLock<Arc<crate::mcp_resources::ResourceRegistry>>>,
    /// Tracks whether the `[codescout] paths are relative to <root>` annotation
    /// has been emitted since the last activation. Replaces the per-session cap
    /// (`_path_note_count`) that the U-23 fix removed.
    ///
    /// Gate logic (`post_process`): emit only on the FIRST eligible response
    /// (tool is not `run_command` and a project root resolves) since (a)
    /// server start or (b) a successful `activate_project`. The activation
    /// reset is wired into `call_tool_inner`, immediately before THAT SAME
    /// call's own `post_process` invocation — not into the `is_activate`
    /// branch of `call_tool` (which runs `refresh_resources` /
    /// `refresh_instructions` after `call_tool_inner` returns, i.e. after
    /// this same activate response already went through `post_process`).
    /// Resetting there instead of here doubled the banner: the activate
    /// response would consume the gate, then that later reset would re-arm
    /// it in the same breath, so the very next ordinary response fired the
    /// banner again.
    ///
    /// Why a per-activation gate, not the U-23 "every-call" cadence: the
    /// cold-reader signal U-23 protected (later tools rewriting paths look
    /// like raw catalog data) is now carried by the **Active project** +
    /// **Worktree** lines in `build_server_instructions`, which compaction
    /// preserves as system-prompt content. The per-response annotation
    /// becomes redundant after the first eligible call. See U-25 in
    /// `docs/trackers/codescout-usage-frictions.md` and the bug file at
    /// `docs/issues/archive/2026-05-28-path-annotation-spam.md`.
    ///
    /// **That redundancy holds for the ROOT and not for the CONVENTION**, which is why
    /// the reset also fires on compaction. `- **Active project:** <name> at <path>` tells
    /// a reader where the project is; it never says that allowlisted path fields in
    /// responses are rendered relative to it. This banner is the only surface that says so
    /// in push form, and `/compact` discards it with the rest of the conversation.
    /// `get_guide("progressive-disclosure")` § Path-relative annotation states the
    /// convention in pull form. An overflow does not deliver that section (it is pull-only),
    /// so an agent reads it only by fetching the guide. See
    /// `docs/issues/archive/2026-08-21-path-relative-banner-not-rearmed-after-compaction.md`.
    path_note_emitted_since_activation: Arc<std::sync::atomic::AtomicBool>,
    /// Tracks whether the `## Project Status (details)` block has been emitted since the
    /// last activation **or compaction**.
    ///
    /// Same novelty-gate shape as `path_note_emitted_since_activation`, and a SEPARATE
    /// flag because the two are CONSUMED against different facts — but since 2026-08-26
    /// the same reset, in one branch. This comment previously called the wider reset
    /// deliberate, on the grounds that the path note goes redundant once the persistent
    /// surface names the root. That holds for the root and not for the convention, and
    /// the two gates quietly drifting apart is what cost the banner every post-compaction
    /// session. Reset them together; consume them separately. This block is not redundant
    /// with anything either: it holds the
    /// `Substitutable` segments — languages, memories, index state, workspace topology,
    /// Kotlin known issues — which used to live in `server_instructions` and moved here
    /// because that channel is 2048 characters and they were the first thing dropped.
    ///
    /// It is conversation content, so `/compact` discards it. That is the whole reason the
    /// reset also fires on `workspace(post_compact=true)`: without the compaction re-arm,
    /// one `/compact` removes the block for the rest of the session and nothing brings it
    /// back. `guide_hints_emitted` re-arms on the same signal for the same reason
    /// (`src/tools/config/mod.rs`, `post_compact_rearms_guide_hints`).
    ///
    /// A client that never sends `post_compact` degrades to losing the block after its
    /// first compaction — recoverable, and recoverable by exactly the route that makes
    /// these segments `Substitutable` in the first place (`memory(action="list")`,
    /// `index(action="status")`, `workspace(action="status")`).
    status_block_emitted_since_activation: Arc<std::sync::atomic::AtomicBool>,
    /// Tokio-clock instant of the most recent `call_tool`, watched by the optional
    /// idle-shutdown watchdog in `run()`.
    ///
    /// Updated on **tool calls only**. `list_tools`, resource reads and pings deliberately do
    /// not count, so "idle" means *did no work* rather than *sent no traffic* — a client that
    /// polls capabilities forever would otherwise pin the server open, which is the leak this
    /// exists to close (`docs/issues/archive/2026-07-28-mcp-servers-outlive-their-clients.md`).
    ///
    /// `tokio::time::Instant`, not `std::time::Instant`: the former is virtualised under
    /// `#[tokio::test(start_paused = true)]`, so the watchdog's tests are deterministic
    /// instead of wall-clock dependent. Same substitution WIN-30's budget test needed.
    last_activity: Arc<parking_lot::Mutex<tokio::time::Instant>>,
}

impl CodeScoutServer {
    pub async fn new(agent: Agent) -> Self {
        Self::new_with_env(agent, ServerEnv::from_env()).await
    }

    /// [`Self::new`] with the environment supplied explicitly — the test seam for
    /// callers (peer-serve, `make_server_no_project`) that build through `new`
    /// rather than `from_parts` directly. See [`ServerEnv`].
    pub async fn new_with_env(agent: Agent, env: ServerEnv) -> Self {
        let lsp = match agent.project_root().await {
            Some(root) => LspManager::new_arc_with_root(root),
            None => LspManager::new_arc(),
        };
        Self::from_parts_with_env(agent, lsp, false, env).await
    }

    /// Create a server with an existing LspManager (used for HTTP multi-session).
    pub async fn from_parts(agent: Agent, lsp: Arc<dyn LspProvider>, debug: bool) -> Self {
        Self::from_parts_with_env(agent, lsp, debug, ServerEnv::from_env()).await
    }

    /// [`Self::from_parts`] with the environment supplied explicitly — the test seam.
    /// See [`ServerEnv`] for why tests inject rather than `set_var`.
    pub async fn from_parts_with_env(
        agent: Agent,
        lsp: Arc<dyn LspProvider>,
        debug: bool,
        env: ServerEnv,
    ) -> Self {
        // The gates' strictness is a process-level choice made at the edge, so it is stamped
        // on the agent here, before any tool context clones it.
        let agent = agent.with_guard_mode(env.guard_mode);
        let status = agent.project_status().await;
        let instructions = crate::prompts::build_server_instructions(status.as_ref());
        let mut tools: Vec<Arc<dyn Tool>> = vec![
            // File tools (fully implemented)
            Arc::new(ReadFile),
            Arc::new(Tree),
            Arc::new(Grep),
            Arc::new(CreateFile),
            Arc::new(EditFile),
            // Workflow tools
            Arc::new(RunCommand),
            Arc::new(Onboarding),
            Arc::new(ApproveWrite),
            // Symbol tools (stub — require LSP)
            Arc::new(Symbols),
            Arc::new(References),
            Arc::new(SymbolAt),
            Arc::new(CallGraph),
            Arc::new(EditCode),
            // Memory tools
            Arc::new(Memory),
            // Semantic search tools
            Arc::new(SemanticSearch),
            Arc::new(Index),
            // Config tools
            Arc::new(Workspace),
            // Library tools
            Arc::new(Library),
            // Deep-guidance tool — see docs/architecture/mcp-channel-caps.md
            Arc::new(crate::tools::guide::GetGuide::new()),
        ];
        // Peer delegation tool (Unix-only — uses Unix domain sockets) — opt-in,
        // not opt-out: see peer_enabled_at_runtime for why.
        #[cfg(unix)]
        if peer_enabled_at_runtime(
            env.peer_enabled.as_deref(),
            status.as_ref().map(|s| s.path.as_str()),
        ) {
            tools.push(Arc::new(crate::tools::peer::PeerTool));
        }
        if env.probe {
            tools.push(Arc::new(crate::tools::probe::ProbeTool));
            tracing::warn!(
                "CODESCOUT_PROBE=1 — registering __probe_description_cap__ \
                 (debug-only; ~8.8KB description with sentinel markers)"
            );
        }
        if librarian_enabled_at_runtime(
            std::env::var("LIBRARIAN_ENABLED").ok().as_deref(),
            status.as_ref().map(|s| s.path.as_str()),
        ) {
            if let Some(lib_ctx) =
                crate::librarian::try_build_runtime_with(lsp.clone(), &env.librarian).await
            {
                // The markdown guard needs the catalog to recognise augmented
                // artifacts whose frontmatter carries no id. BL-33.
                crate::librarian::install_augmentation_guard_oracle(&lib_ctx);
                // The write-side twin: a direct frontmatter edit moves catalog-indexed
                // columns, and nothing else brings the row back into step. BL-48.
                crate::librarian::install_catalog_frontmatter_sync(&lib_ctx);
                let adapters = crate::librarian::adapters_for(lib_ctx);
                // The box route of `memory` calls `doc` in-process, so it gets the registered
                // tool itself. Without the runtime the slot stays empty and box actions refuse.
                match adapters.iter().find(|t| t.name() == "doc") {
                    Some(doc) => agent.set_box_doc(Arc::clone(doc)),
                    None => tracing::warn!(
                        "the librarian adapters hold no `doc` tool; memory box actions will refuse"
                    ),
                }
                tools.extend(adapters);
            }
        }
        let output_buffer = Arc::new(server_output_buffer());
        let section_coverage = Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        ));
        // Persisted guide-hint ledger keyed by the Claude Code conversation id,
        // so it survives /mcp restarts within one conversation instead of
        // re-injecting every guide body — except the session-opening guide,
        // which the non-empty-ledger re-arm below deliberately re-sends on
        // every reconnect. Prefer CLAUDE_CODE_SESSION_ID (set in
        // the MCP subprocess env since CC v2.1.154; per-process, so concurrent
        // CC windows don't collide), fall back to the companion's
        // .codescout/cc_session_id file, then a random uuid. See
        // docs/issues/archive/2026-06-14-get-guide-reinjects-on-mcp-restart.md and
        // memory `claude-code-mcp-env`.
        let guide_project_root = agent.project_root().await;
        let cc_session_id =
            resolve_cc_session_id(env.cc_session_id.clone(), guide_project_root.as_deref());
        // The ledger's key is resolved separately from the usage-correlation id
        // above: usage tolerates a collision between two windows on one repo,
        // the ledger does not. See the plan's Ruling 3 and spec §1.
        let session_key = crate::tools::session_key::resolve(
            env.session_id_explicit.clone(),
            env.harness_session_ids.clone(),
        );
        if session_key.id().is_none() {
            tracing::info!(
                "no conversation id available (checked CODESCOUT_SESSION_ID and {:?}); \
                     guide ledger is in-process only and re-arms after idle",
                crate::tools::session_key::HARNESS_SESSION_VARS,
            );
        }
        // Per-USER state, not per-project: the ledger follows the conversation,
        // and one conversation can span worktrees, sub-projects and repos. Keeping
        // it under a project root made it depend on the companion plugin's
        // worktree symlink and made it silently ephemeral whenever the cwd was not
        // a project. See docs/superpowers/specs/2026-08-18-guide-ledger-session-identity-design.md §2.
        //
        // The `or_else` fallback below (real `per_user_state_dir()`) is deliberately
        // untested: every test constructs its server with an injected
        // `guide_hints_dir`, so no test reads, writes, or garbage-collects the real
        // per-user state directory — exercising this branch directly would mean
        // doing exactly that. The one test that spawns the real binary as a child
        // process (`tests/cross_process_write_lock.rs`) can't reach `ServerEnv`
        // injection at all — it gets there by overriding `XDG_STATE_HOME` on the
        // child's environment instead, which the fallback above reads through
        // `per_user_state_dir()`. See
        // docs/issues/archive/2026-08-18-spawned-binary-test-points-guide-gc-at-real-state-dir.md.
        let guide_hints_dir = env.guide_hints_dir.clone().or_else(|| {
            crate::util::fs::per_user_state_dir().map(|d| d.join("codescout").join("guide_hints"))
        });
        // Published ONLY here — see `src/tools/rendezvous.rs` module doc for why
        // this must not move into any shared init path that `codescout mux` also
        // runs (W-47, docs/trackers/bug-fix-session-log.md).
        let servers_dir = env
            .servers_dir
            .clone()
            .or_else(crate::tools::rendezvous::default_servers_dir);
        let rendezvous = Arc::new(parking_lot::Mutex::new(
            crate::tools::rendezvous::Rendezvous::publish(servers_dir, session_key.id()),
        ));
        // Resolved and constructed the same way as `guide_hints_dir`/`servers_dir`
        // above: `None` in tests that inject a tempdir, real per-user state
        // otherwise. `GuideRearmInbox::new` GCs orphaned requests from a since-dead
        // server as part of construction — see its own doc comment.
        let guide_rearm_dir = env.guide_rearm_dir.clone().or_else(|| {
            crate::util::fs::per_user_state_dir().map(|d| d.join("codescout").join("guide_rearm"))
        });
        let guide_rearm = crate::tools::guide_rearm::GuideRearmInbox::new(guide_rearm_dir);
        let idle_ttl = env.guide_idle_ttl.unwrap_or(std::time::Duration::from_secs(
            crate::tools::guide_ledger::DEFAULT_IDLE_TTL_SECS,
        ));
        let guide_hints_emitted = Arc::new(parking_lot::Mutex::new(match session_key.id() {
            Some(id) => crate::tools::guide_ledger::GuideLedger::load(id, guide_hints_dir),
            // Zero is an explicit operator opt-out, accepting starvation.
            None => crate::tools::guide_ledger::GuideLedger::anonymous(
                (!idle_ttl.is_zero()).then_some(idle_ttl),
            ),
        }));
        // A non-empty ledger at construction means a prior server already served
        // this conversation. Either this is a reconnect against the same project
        // (re-arming the bootstrap costs one re-send) or against a different one
        // (re-arming is exactly right, and closes the suppression Phase A
        // knowingly created when it dropped the project from the ledger key —
        // see the guide-ledger-phase-c-rearm plan, Task 4).
        //
        // Deliberately NOT a root comparison: nothing persists the root a session
        // was last seen with (`GuideLedger::persist` serializes only `emitted`),
        // and adding one means a third on-disk shape plus migration from two
        // predecessors. See the plan's Ruling 2.
        {
            let mut led = guide_hints_emitted.lock();
            if !led.is_empty() {
                led.re_arm(
                    PROJECT_SCOPED,
                    crate::tools::guide_ledger::RearmCause::ProjectSwitch,
                );
            }
        }
        let resources = Arc::new(tokio::sync::RwLock::new(Arc::new(
            build_resource_registry(&agent, Arc::clone(&lsp), &tools).await,
        )));

        // Pre-warm JVM LSP servers if the startup project contains java/kotlin.
        if let Some(root) = agent.project_root().await {
            let prewarm_langs = agent
                .with_project(|p| Ok(p.config.project.languages.clone()))
                .await
                .unwrap_or_default();
            crate::lsp::prewarm_lsp_background(Arc::clone(&lsp), root, &prewarm_langs);
        }

        // Captured into a local, NOT inline in the struct literal below: the
        // `MutexGuard` temporary would live to the end of the enclosing block
        // rather than the end of its field, so the borrow outlives the move of
        // `guide_hints_emitted` into the literal (E0505/E0597). Field evaluation
        // order is what I first reasoned about, and it is not the binding
        // constraint — temporary lifetime is.
        let base_ledger_key = guide_hints_emitted.lock().key().map(str::to_string);

        Self {
            agent,
            lsp,
            output_buffer,
            tools,
            instructions: Arc::new(parking_lot::RwLock::new(instructions)),
            section_coverage,
            base_ledger_key,
            parked_ledgers: Arc::new(parking_lot::Mutex::new(std::collections::HashMap::new())),
            live_ledger: Arc::new(parking_lot::Mutex::new(guide_hints_emitted)),
            session_id: uuid::Uuid::new_v4().to_string(),
            #[cfg(target_os = "linux")]
            observation_sequence: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            cc_session_id,
            session_key,
            rendezvous,
            guide_rearm,
            debug,
            last_broadcast_caps: Arc::new(parking_lot::Mutex::new(None)),
            resources,
            path_note_emitted_since_activation: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            status_block_emitted_since_activation: Arc::new(std::sync::atomic::AtomicBool::new(
                false,
            )),
            last_activity: Arc::new(parking_lot::Mutex::new(tokio::time::Instant::now())),
        }
    }

    /// Clone of the last-activity clock for the serve loop, which cannot borrow the server
    /// because `serve()` consumes it.
    pub(crate) fn last_activity_handle(&self) -> Arc<parking_lot::Mutex<tokio::time::Instant>> {
        self.last_activity.clone()
    }

    fn find_tool(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.iter().find(|t| t.name() == name).cloned()
    }

    fn resolve_tool(&self, name: &str) -> std::result::Result<Arc<dyn Tool>, McpError> {
        self.find_tool(name)
            .ok_or_else(|| McpError::invalid_params(format!("unknown tool: '{}'", name), None))
    }

    /// Returns true if this tool call will mutate project state.
    ///
    /// Dispatches to `Tool::is_write(input)` on the resolved tool. Unknown
    /// tools return false — they never reach dispatch (resolve_tool rejects
    /// them first), so the answer is immaterial; returning false avoids a
    /// second lookup failure.
    fn is_write_call(&self, tool_name: &str, input: &serde_json::Value) -> bool {
        self.find_tool(tool_name)
            .map(|t| t.is_write(input))
            .unwrap_or(false)
    }

    // Peer-serve helper; the only non-test caller is the cfg(unix) peer module,
    // so it reads as dead in non-test Windows builds. Keep compiled (tests use it).
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) fn tool_names(&self) -> Vec<String> {
        self.tools.iter().map(|t| t.name().to_string()).collect()
    }
    #[cfg_attr(not(unix), allow(dead_code))] // peer-serve helper (cfg(unix) caller)
    pub(crate) fn output_buffer_ref(
        &self,
    ) -> std::sync::Arc<crate::tools::output_buffer::OutputBuffer> {
        self.output_buffer.clone()
    }

    #[cfg_attr(not(unix), allow(dead_code))] // peer-serve helper (cfg(unix) caller)
    pub(crate) async fn project_root_string(&self) -> String {
        self.agent
            .project_root()
            .await
            .map(|r| r.display().to_string())
            .unwrap_or_default()
    }

    #[cfg_attr(not(unix), allow(dead_code))] // peer-serve helper (cfg(unix) caller)
    pub(crate) async fn project_name(&self) -> String {
        self.agent
            .project_root()
            .await
            .and_then(|r| r.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default()
    }

    #[cfg(all(test, unix))]
    pub(crate) async fn agent_security_config(
        &self,
    ) -> crate::util::path_security::PathSecurityConfig {
        self.agent.security_config().await
    }

    fn parse_input(arguments: Option<serde_json::Map<String, Value>>) -> Value {
        arguments
            .map(Value::Object)
            .unwrap_or(Value::Object(Default::default()))
    }

    /// `is_write` is threaded from the dispatcher's own `Tool::is_write(input)`
    /// rather than re-derived here: the gate below must agree with the predicate
    /// that already decided whether to take the write lock, or the two disagree
    /// and the narrower one silently wins.
    ///
    /// `input` is kept, under an `@ack_*` handle, when the refusal is a read-only
    /// activation and the call carries no pin. The refusal's own remedy (a pin)
    /// makes the caller send the same payload twice; the handle lets
    /// `ack="@ack_…"` replay it ([`Self::replay_read_only_ack`]).
    /// docs/issues/archive/2026-11-08-read-only-refusal-makes-the-agent-resend-the-whole-write.md
    async fn check_tool_access(
        &self,
        name: &str,
        is_write: bool,
        workspace_override: Option<&std::path::Path>,
        input: &Value,
    ) -> std::result::Result<(), Box<CallToolResult>> {
        // A write is decided against the config that carries the pin's consent (for this
        // call only); everything else against the plain one. `is_write` here is the gate's
        // question, so an exempt exit call (`workspace(activate)`) takes the plain config.
        let security = if is_write {
            self.agent
                .security_config_for_write(workspace_override)
                .await
        } else {
            self.agent.security_config_for(workspace_override).await
        };
        let refusal = match crate::util::path_security::check_tool_access(name, is_write, &security)
        {
            Ok(()) => return Ok(()),
            Err(e) => e,
        };
        // Read AFTER the gate above: that call is what re-reads a stale file, so a load error
        // from this very edit is already recorded. A refusal is the one response a writer
        // cannot miss, and for an unparseable file it would otherwise blame a
        // `file_write_enabled = false` the file does not contain.
        let mut text = refusal.to_string();
        if let Some(load_error) = self.agent.config_load_error_for(workspace_override).await {
            text.push_str("\n\n");
            text.push_str(&crate::config::project::failed_reload_notice(&load_error));
        }
        // Only a cause a pin lifts gets a handle: a handle for `file_write_enabled = false`
        // would replay into the same refusal. A pinned call is never `ActivatedReadOnly`.
        if workspace_override.is_none() {
            if let Some(crate::util::path_security::WriteBlock {
                root,
                cause: crate::util::path_security::WriteBlockCause::ActivatedReadOnly,
            }) = &security.write_block
            {
                let handle = self.output_buffer.store_pin_replayable_write(
                    name.to_string(),
                    input.clone(),
                    root.clone(),
                );
                text.push_str(&format!(
                    "\n\nNothing was written, and this call's input is kept. To make the write \
                     for this one call, without changing the read-only activation, call \
                     {name}(ack=\"{handle}\") and send nothing else."
                ));
            }
        }
        Err(Box::new(CallToolResult::error(vec![Content::text(text)])))
    }

    /// Replay a write that [`Self::check_tool_access`] kept, when `input` carries
    /// `ack="@ack_…"`.
    ///
    /// On success `input` is the kept input with `workspace=<root>` added, so the existing
    /// pin path does the rest: consent for this call alone, the write lock, the recorder.
    /// The activation is not touched. Runs before the pin is read, for that reason.
    ///
    /// `ack` is taken off `input` whether or not it is valid, so no tool ever sees it.
    /// A handle is refused when it is unknown or evicted, when another tool minted it, and
    /// when it is an out-of-scope-write handle (those replay through `path`, in the tool).
    fn replay_ack(
        &self,
        tool_name: &str,
        input: &mut Value,
    ) -> std::result::Result<(), crate::tools::RecoverableError> {
        let Some(raw) = input.as_object_mut().and_then(|m| m.remove("ack")) else {
            return Ok(());
        };
        let handle = raw.as_str().unwrap_or_default().trim().to_string();
        let kept = if crate::tools::output_buffer::looks_like_ack_handle(&handle) {
            self.output_buffer.get_pending_write(&handle)
        } else {
            None
        };
        let Some(kept) = kept else {
            return Err(crate::tools::RecoverableError::with_hint(
                "ack handle expired or unknown",
                "Send the write again. A handle is held for the server's lifetime only, and the oldest are dropped first.",
            ));
        };
        if kept.tool_name != tool_name {
            return Err(crate::tools::RecoverableError::with_hint(
                format!(
                    "ack handle was minted by '{}', not '{}'",
                    kept.tool_name, tool_name
                ),
                format!("Call {}(ack=\"{handle}\") instead.", kept.tool_name),
            ));
        }
        let mut replayed = kept.input;
        match (kept.pin_root, kept.overwrite_guard) {
            // A refusal that a `workspace=<root>` pin answers: replay with that pin.
            (Some(root), _) => {
                if let Some(map) = replayed.as_object_mut() {
                    map.insert(
                        "workspace".to_string(),
                        Value::String(root.to_string_lossy().into_owned()),
                    );
                }
            }
            // `create_file` refused to overwrite a file: replay with `overwrite=true` (and
            // `force=true` when the shrink guard refused), but only over the file the caller was
            // told about.
            (None, Some(guard)) => {
                if !guard.still_holds() {
                    return Err(crate::tools::RecoverableError::with_hint(
                        format!(
                            "{} changed since create_file refused to overwrite it, so the kept write was not replayed",
                            guard.path.display()
                        ),
                        "Read the file again, then send create_file(path=..., content=..., overwrite=true) or edit it.",
                    ));
                }
                if let Some(map) = replayed.as_object_mut() {
                    map.insert("overwrite".to_string(), Value::Bool(true));
                    if guard.force {
                        map.insert("force".to_string(), Value::Bool(true));
                    }
                }
            }
            (None, None) => {
                return Err(crate::tools::RecoverableError::with_hint(
                    "ack handle is for an out-of-scope write, not a refusal that a pin or an overwrite answers",
                    format!(
                        "Pass it as the path: {tool_name}(path=\"{handle}\"). `ack` replays a write that a read-only activation, the worktree guard or an existing path refused."
                    ),
                ));
            }
        }
        *input = replayed;
        Ok(())
    }

    /// `ledger` is the handle adoption resolved for this call. It is a parameter,
    /// not a read of the slot, so a sibling principal's concurrent adoption has no
    /// window in which to hand this call the sibling's ledger
    /// (docs/issues/archive/2026-09-24-concurrent-subagents-guide-deliveries-land-in-the-wrong-subagent.md).
    fn build_context(
        &self,
        progress: Option<Arc<progress::ProgressReporter>>,
        peer: Option<Peer<RoleServer>>,
        ledger: LedgerHandle,
    ) -> ToolContext {
        ToolContext {
            agent: self.agent.clone(),
            lsp: self.lsp.clone(),
            output_buffer: self.output_buffer.clone(),
            progress,
            peer,
            section_coverage: self.section_coverage.clone(),
            guide_hints_emitted: ledger,
            workspace_override: None,
        }
    }

    /// The ledger handle the slot points at RIGHT NOW. A snapshot: a concurrent
    /// adoption can repoint the slot the moment this returns. So a tool call must
    /// never use this to decide delivery. It uses the handle
    /// `adopt_request_conversation` resolved for it, carried in its `ToolContext`.
    /// Fine for server-level work that runs before adoption (`poll_rendezvous`) and
    /// for tests.
    fn live_ledger(&self) -> LedgerHandle {
        self.live_ledger.lock().clone()
    }

    /// Phase 2: extract an optional `workspace` pin from tool input. The value
    /// is a path string, canonicalized to match the registry's canonical-root
    /// keys. See docs/plans/2026-05-30-per-request-workspace-pinning.md.
    ///
    /// A pin that does not name an existing directory is REFUSED here, at the dispatch
    /// boundary, with a `RecoverableError`. It used to be kept as a raw (possibly
    /// relative) root, and the first touch built a project there, so a placeholder pin
    /// such as `workspace="x"` left `x/.codescout/` in the server's cwd. An absent or
    /// `null` value, and an empty or blank string, are "no pin". Any OTHER JSON type is
    /// refused too: it used to be read as "no pin", so `workspace: 5` was answered by the
    /// session's default project, a different project from the one the caller meant. A
    /// relative pin that exists still resolves against the server's cwd. See
    /// [`crate::agent::existing_project_dir`].
    /// docs/issues/2026-10-18-a-workspace-pin-naming-a-path-that-does-not-exist-creates-a-project-there.md
    fn extract_workspace_override(
        input: &Value,
    ) -> std::result::Result<Option<std::path::PathBuf>, crate::tools::RecoverableError> {
        let raw = match input.get("workspace") {
            None | Some(Value::Null) => return Ok(None),
            Some(Value::String(raw)) => raw,
            Some(other) => {
                let kind = match other {
                    Value::Bool(_) => "a boolean",
                    Value::Number(_) => "a number",
                    Value::Array(_) => "an array",
                    _ => "an object",
                };
                return Err(crate::tools::RecoverableError::with_hint(
                    format!("`workspace` must be a string path, got {kind}"),
                    "Pass the absolute path of an existing project root as a string, or omit \
                     `workspace` to use the active project.",
                ));
            }
        };
        if raw.trim().is_empty() {
            return Ok(None);
        }
        crate::agent::existing_project_dir(std::path::PathBuf::from(raw), "workspace pin").map(Some)
    }

    /// Inject the optional `workspace` pin into a pinnable tool's advertised
    /// input schema (regime-3). Optional (never added to `required`); idempotent —
    /// an existing `workspace` property is left untouched.
    fn inject_workspace_param(schema_obj: &mut serde_json::Map<String, Value>) {
        let props = schema_obj
            .entry("properties")
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
        if let Some(props) = props.as_object_mut() {
            props.entry("workspace").or_insert_with(|| {
                serde_json::json!({
                    "type": "string",
                    "description": "Absolute workspace path to resolve this call against; omit for the active project. For concurrent subagents in different workspaces."
                })
            });
        }
    }

    /// Build the exact `Tool` payloads `list_tools` advertises for `caps`.
    ///
    /// **Five things happen between a tool's raw `input_schema()` and the wire** — the
    /// `availability` filter, the schema subtraction (`advertised_schema` drops the hidden
    /// `doc` actions from the callable schema), the `workspace` pin injection, the
    /// description pairing, and the annotation attachment. Each is a place a
    /// re-implementation can fall out of step, and the failure is silent: the surface still
    /// serialises, just differently from what any gate measured.
    ///
    /// Extracted 2026-09-03 when annotations were added, because **no test called
    /// `ServerHandler::list_tools`** — every "advertised" helper re-derived the filter, so
    /// the attachment line itself was unreachable by the suite. `list_tools` now delegates
    /// here and `annotations_reach_the_advertised_payload` exercises this function, which
    /// is the path the wire actually takes.
    pub(crate) fn advertised_mcp_tools(
        &self,
        caps: &crate::tools::ToolCapabilities,
    ) -> Vec<McpTool> {
        self.tools
            .iter()
            .filter(|t| t.availability(caps).is_available(caps))
            .map(|t| {
                // The advertised schema, not the callable one: `doc` lists nine of its eighteen
                // actions here, and all eighteen stay callable (`input_schema()` is unchanged).
                let schema =
                    crate::librarian::advertised::advertised_schema(t.name(), t.input_schema());
                let mut schema_obj = schema.as_object().cloned().unwrap_or_default();
                if t.pinnable() {
                    Self::inject_workspace_param(&mut schema_obj);
                }
                let mut tool =
                    McpTool::new(t.name().to_owned(), t.description().to_owned(), schema_obj);
                tool.annotations = t.annotations();
                tool
            })
            .collect()
    }

    /// Write one usage row for a call that was refused before the recorder saw it, and wait for
    /// it for at most [`REFUSAL_RECORD_BUDGET`].
    ///
    /// `workspace` names the project that holds the row: `None` is the session's DEFAULT
    /// project, which is what a refused `workspace=` pin must use (nothing may be created at the
    /// pinned path); `Some(root)` is a pin that was already accepted and made resident.
    ///
    /// `held` is `(started_at, latency_ms)` for a call that waited before it was refused, the
    /// write-lock refusal. The recorder's own clock starts only when the row is written, so it
    /// would say 0 ms for a call held up to `write_lock_timeout_secs`; the caller's clock is
    /// used instead, as `UsageRecorder::record_abandoned` does for a timeout. `None` keeps the
    /// recorder's clock, which is right for a refusal that returns at once.
    ///
    /// Best-effort in three ways, none of which changes the answer the caller gets:
    /// - it is skipped when the default project's root is gone: `open_db` no longer re-creates
    ///   a missing root (it creates only `.codescout/`), and a row for a project that is gone has
    ///   nowhere to live;
    /// - it runs on the blocking pool under a short budget, because the database waits out
    ///   SQLite's 5 s busy timeout when another process holds it, and the caller must not;
    /// - what it stores is the refusal's message, which is already capped and escaped.
    ///
    /// The caller is resolved the way `call_tool_inner` records ordinary rows: the stamped
    /// principal, else the `_meta` conversation, else the request's native Codex root, else the
    /// rendezvous poll, else the server's own id. The poll is consumed once per call, so a call
    /// that already made it passes the result in [`CallIdentity::rendezvous`].
    async fn record_refusal_row(
        &self,
        tool: &str,
        input: &Value,
        error: anyhow::Error,
        workspace: Option<&std::path::Path>,
        identity: &CallIdentity,
        held: Option<&(String, i64)>,
    ) {
        if workspace.is_none()
            && !self
                .agent
                .project_root()
                .await
                .is_some_and(|root| root.is_dir())
        {
            return;
        }
        let polled = match &identity.rendezvous {
            Some(already) => already.clone(),
            None => self.poll_rendezvous(),
        };
        let cc_session = identity
            .principal
            .clone()
            .or_else(|| identity.conversation.clone())
            .or_else(|| identity.native_root.clone())
            .or(polled)
            .unwrap_or_else(|| self.cc_session_id.clone());
        let recorder = UsageRecorder::new(
            self.agent.clone(),
            self.debug,
            self.session_id.clone(),
            cc_session,
            identity.agent_id.clone(),
            identity.tool_use_id.clone(),
        );
        let (name, input) = (tool.to_string(), input.clone());
        let workspace = workspace.map(std::path::Path::to_path_buf);
        let held = held.cloned();
        let runtime = tokio::runtime::Handle::current();
        let job = tokio::task::spawn_blocking(move || {
            runtime.block_on(async move {
                match held {
                    Some((started_at, latency_ms)) => {
                        recorder
                            .record_abandoned(
                                &name,
                                &started_at,
                                latency_ms,
                                &input,
                                workspace.as_deref(),
                                error,
                            )
                            .await;
                    }
                    None => {
                        let _ = recorder
                            .record_content(&name, &input, workspace.as_deref(), || async move {
                                Err::<Vec<Content>, anyhow::Error>(error)
                            })
                            .await;
                    }
                }
            })
        });
        // The job keeps running past the budget; only the wait for it is bounded.
        let _ = tokio::time::timeout(REFUSAL_RECORD_BUDGET, job).await;
    }

    /// Answer a call whose `workspace=` pin is unusable: the recoverable refusal, plus a usage
    /// row for it.
    ///
    /// The row is written against the session's DEFAULT project, never the pinned one (nothing
    /// may be created at the pinned path), and is best-effort in three ways:
    /// - it is skipped when the default project's root is gone: `open_db` no longer re-creates
    ///   a missing root (it creates only `.codescout/`), but a refusal row for a project that is
    ///   gone has nowhere to live, and the skip keeps this path from attempting the open at all;
    /// - it runs on the blocking pool under a short budget, because the database waits out
    ///   SQLite's 5 s busy timeout when another process holds it, and the caller must not;
    /// - what it stores is the refusal's message, which is already capped and escaped.
    ///
    /// The caller is resolved as the access-gate refusal resolves it: the stamped principal,
    /// else the `_meta` conversation, else the request's native Codex root, else the rendezvous
    /// poll (consumed once per call; this early return is that call's only poll), else the
    /// server's own id. The same order `call_tool_inner` records ordinary rows under.
    #[allow(clippy::too_many_arguments)]
    async fn refuse_pin(
        &self,
        tool: &str,
        input: &Value,
        refusal: crate::tools::RecoverableError,
        principal: Option<&str>,
        conversation: Option<&str>,
        native_root: Option<&str>,
        agent_id: Option<String>,
        tool_use_id: Option<String>,
    ) -> CallToolResult {
        // A copy for the recorder: the response and the recorded row must say the same thing.
        let recorded = crate::tools::RecoverableError::with_hint(
            refusal.message.clone(),
            refusal.hint().unwrap_or_default(),
        );
        let response = route_tool_error(refusal.into());
        let identity = CallIdentity {
            principal: principal.map(str::to_owned),
            conversation: conversation.map(str::to_owned),
            native_root: native_root.map(str::to_owned),
            agent_id,
            tool_use_id,
            rendezvous: None,
        };
        // Against the DEFAULT project (`None`), never the pin: nothing may be created at the
        // pinned path.
        self.record_refusal_row(tool, input, recorded.into(), None, &identity, None)
            .await;
        response
    }

    async fn acquire_write_guard_if_writing(
        &self,
        name: &str,
        input: &Value,
        override_root: Option<&std::path::Path>,
    ) -> std::result::Result<
        std::result::Result<Option<crate::agent::WriteGuard>, CallToolResult>,
        McpError,
    > {
        if !self.is_write_call(name, input) {
            return Ok(Ok(None));
        }
        // regime-3: pin the write guard to the SAME workspace the tool body will
        // resolve. A write pinned via `workspace` must acquire that project's
        // write_lock/file_lock, not the session default's — otherwise a
        // concurrent subagent's activate() steals the lock target.
        //
        // `override_root` is the pin `call_tool_inner` already resolved (and validated as an
        // existing directory) for this call. It is taken as a parameter rather than re-derived
        // from `input`, so the lock and the tool body cannot disagree about the target.
        //
        // A pin accepted there can still fail HERE: the directory vanished since, it cannot be
        // entered, or its project.toml does not parse. For a pinned call that is the caller's
        // input, so it is the same recoverable refusal the tool bodies give
        // (`agent::pin_resolution_refusal`), never a protocol error. Only the session's own
        // default project, which no caller chose, keeps the protocol error.
        let (mutex, fd_lock, holder_path, timeout_secs) = match self
            .agent
            .with_project_at(override_root, |p| {
                Ok((
                    p.write_lock.clone(),
                    p.file_lock.clone(),
                    crate::agent::holder_record_path(&p.root),
                    p.config.security.write_lock_timeout_secs,
                ))
            })
            .await
        {
            Ok(parts) => parts,
            Err(e) => match override_root {
                Some(root) => {
                    return Ok(Err(route_tool_error(
                        crate::agent::pin_resolution_refusal(root, e).into(),
                    )));
                }
                None => return Err(McpError::internal_error(format!("write gate: {}", e), None)),
            },
        };
        let session = crate::tools::session_key::resolve(
            std::env::var("CODESCOUT_SESSION_ID").ok(),
            crate::tools::session_key::HARNESS_SESSION_VARS
                .iter()
                .filter_map(|v| std::env::var(v).ok().map(|val| (*v, val))),
        );
        let holder = format!("codescout:{} {name}", session.id().unwrap_or("anonymous"));
        match crate::agent::acquire_write_guard(
            mutex,
            fd_lock,
            holder_path,
            std::time::Duration::from_secs(timeout_secs),
            &holder,
        )
        .await
        {
            Ok(g) => Ok(Ok(Some(g))),
            // Route to isError: false so sibling calls survive.
            Err(rec_err) => Ok(Err(route_tool_error(rec_err.into()))),
        }
    }

    /// Race the tool call against (a) the server-level timeout and (b) the
    /// per-request cancellation token. Cancellation is the load-bearing arm:
    /// when the user presses Escape, rmcp cancels `cancel_token`, the select!
    /// arm fires, and the tool future is dropped — which kills any spawned
    /// child via `kill_on_drop`. Without this, the future runs to completion
    /// and the late response makes Claude Code close the MCP connection.
    ///
    /// `release_on_cancel` is dropped **before** parking with `pending()`.
    /// Use this to release any guards (e.g. `WriteGuard`) that must not be
    /// held while the task is parked waiting for rmcp to drop it on disconnect.
    async fn race_against_cancel<F, G>(
        tool_call_fut: F,
        cancel_token: tokio_util::sync::CancellationToken,
        timeout_secs: Option<u64>,
        tool_name: &str,
        release_on_cancel: G,
    ) -> Result<Vec<Content>, anyhow::Error>
    where
        F: std::future::Future<Output = Result<Vec<Content>, anyhow::Error>>,
        G: Send + 'static,
    {
        if let Some(secs) = timeout_secs {
            tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    // Suppress response after cancel: Claude Code closes the MCP
                    // stdio connection if it receives ANY response for a cancelled
                    // request (confirmed 2026-04-16 by pending() experiment — see
                    // docs/issues/archive/2026-04-16-mcp-cancel-disconnect.md).
                    //
                    // We park the task here permanently instead. tool_call_fut was
                    // dropped by select!, so the shell child is already reaped via
                    // kill_on_drop + PgidKillGuard. Only this task's stack persists
                    // until rmcp drops it when the connection closes.
                    drop(release_on_cancel);
                    #[cfg(target_os = "linux")]
                    crate::observations::server::observe_cancelled();
                    std::future::pending::<Result<Vec<Content>, anyhow::Error>>().await
                }
                res = tokio::time::timeout(
                    std::time::Duration::from_secs(secs),
                    tool_call_fut,
                ) => res.unwrap_or_else(|_| {
                    // Typed, so `dispatch_tool_call` can tell this error from one the tool
                    // returned (which `record_content` already wrote a row for). The text is
                    // the one the caller always got.
                    Err(anyhow::Error::new(ToolTimedOut {
                        tool: tool_name.to_string(),
                        secs,
                    }))
                }),
            }
        } else {
            tokio::select! {
                biased;
                _ = cancel_token.cancelled() => {
                    // Suppress response after cancel: Claude Code closes the MCP
                    // stdio connection if it receives ANY response for a cancelled
                    // request (confirmed 2026-04-16 by pending() experiment — see
                    // docs/issues/archive/2026-04-16-mcp-cancel-disconnect.md).
                    //
                    // We park the task here permanently instead. tool_call_fut was
                    // dropped by select!, so the shell child is already reaped via
                    // kill_on_drop + PgidKillGuard. Only this task's stack persists
                    // until rmcp drops it when the connection closes.
                    drop(release_on_cancel);
                    #[cfg(target_os = "linux")]
                    crate::observations::server::observe_cancelled();
                    std::future::pending::<Result<Vec<Content>, anyhow::Error>>().await
                }
                res = tool_call_fut => res,
            }
        }
    }

    /// Append the once-per-activation `[codescout] paths are relative to <root>`
    /// banner, and the author-side build notice when one is pending.
    ///
    /// This method no longer transforms result text. Project-root stripping is
    /// field-aware and happens upstream, on the typed `Value`, inside
    /// `Tool::call_content` — see `src/tools/core/path_strip.rs`. Doing it here,
    /// on rendered text, meant guessing from a one-character lookbehind: it
    /// stripped path literals out of file content and collapsed root-valued
    /// fields to `""`
    /// (docs/issues/archive/2026-08-09-path-strip-corrupts-file-content-and-root-fields.md).
    ///
    /// `run_command` needs no special case any more. Its payload is
    /// `{"exit_code", "stdout", ...}` and `stdout` is not an allowlisted path
    /// key, so raw shell bytes are left verbatim by the allowlist itself
    /// rather than by a tool-name branch. It is excluded here only from the
    /// banner, which would be noise on raw shell output.
    async fn post_process(
        &self,
        mut call_result: CallToolResult,
        tool_name: &str,
        workspace_override: Option<&std::path::Path>,
    ) -> CallToolResult {
        if tool_name == "run_command" {
            return call_result;
        }
        let Some(root) = self.agent.project_root_for(workspace_override).await else {
            return call_result;
        };

        // Novelty-gated: emit only the FIRST eligible response since server
        // start or the last `activate_project`. `call_tool_inner` resets the
        // flag right before this very call, for any `workspace(activate)`
        // request — matched on request shape only, regardless of whether the
        // call actually succeeds — so the reset can never lag behind this
        // method's own read of it. See [`path_note_emitted_since_activation`].
        let already_emitted = self
            .path_note_emitted_since_activation
            .swap(true, std::sync::atomic::Ordering::Relaxed);
        if !already_emitted {
            let root = display_path(&root);
            call_result.content.push(Content::text(format!(
                "\n[codescout] paths are relative to {root}"
            )));
        }

        // The half of `## Project Status` that the 2048-char instructions channel could not
        // carry: the `Substitutable` segments, and the user's own custom instructions when they
        // did not fit (the trim note says they left; this is where they went). With custom
        // instructions present, several of these segments never arrived at all. Here they arrive
        // whole: no fitting, no memory-name cap, no trim note.
        //
        // Status is fetched only when the gate is open, so the ordinary path costs one
        // relaxed atomic load and nothing else. The gate is claimed AFTER the block is
        // known to be non-empty, mirroring the root check above: consuming it to emit
        // nothing would silently spend the one chance this session had.
        if !self
            .status_block_emitted_since_activation
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            if let Some(status) = self.agent.project_status().await {
                if let Some(block) = crate::prompts::build_status_response_block(&status) {
                    self.status_block_emitted_since_activation
                        .store(true, std::sync::atomic::Ordering::Relaxed);
                    call_result.content.push(Content::text(block));
                }
            }
        }

        // Author-side build notice. Attached here, beside the banner, for the reason the
        // banner is here: it is cross-cutting, so it belongs at the response boundary
        // rather than in a tool-name branch. Consumed on read, so a break is announced
        // once and not on every later call.
        //
        // The author of a tree-reddening uncommitted write is otherwise the one party
        // never told — `run_command`'s WIP attribution tells the READER whose file broke
        // their gate, and the author, who alone can end the lock, sees nothing. See
        // `crate::agent::build_check` for the measurements and the three silent ceilings.
        if let Some(notice) = self.agent.take_build_notice() {
            call_result.content.push(Content::text(notice));
        }
        call_result
    }

    /// Replace the resource registry after an `activate_project` call that may have
    /// changed the active memory directory.
    async fn refresh_resources(&self) {
        let new_rr = build_resource_registry(&self.agent, Arc::clone(&self.lsp), &self.tools).await;
        *self.resources.write().await = Arc::new(new_rr);
    }

    /// Refresh the pre-computed instructions string after `activate_project`.
    /// Keeps stdio-transport clients from seeing stale project state
    /// (e.g. memories written by a just-completed onboarding run).
    async fn refresh_instructions(&self) {
        let status = self.agent.project_status().await;
        let new_instructions = crate::prompts::build_server_instructions(status.as_ref());
        *self.instructions.write() = new_instructions;
    }

    /// Probe the current project state and return a snapshot of its capabilities.
    ///
    /// All probes are non-panicking — unknown or missing state falls back to `false`.
    /// Called by `list_tools` and by `call_tool` (to detect capability changes after
    /// `activate_project`).
    async fn current_capabilities(&self) -> crate::tools::ToolCapabilities {
        // has_lsp: true when any language in the active project has a registered LSP server config.
        let has_lsp = self
            .agent
            .with_project(|p| {
                let has = p
                    .config
                    .project
                    .languages
                    .iter()
                    .any(|lang| crate::lsp::servers::has_lsp_config(lang));
                Ok(has)
            })
            .await
            .unwrap_or(false);

        // has_embeddings: compile-time guard — true whenever at least one embedding backend
        // is compiled in. `remote-embed` is in the default feature set; `local-embed` is opt-in.
        // No runtime "model loaded?" check exists without actually attempting a connection,
        // so we rely on the feature flags alone.
        let has_embeddings = cfg!(any(
            feature = "local-embed",
            feature = "local-embed-dynamic",
            feature = "remote-embed"
        ));

        // has_git_remote: read the value cached at activation time. The original
        // implementation called `git2::Repository::open(&root)` here, which ran
        // on every `list_tools` call — list_tools fires frequently and opening
        // a repo walks parent directories looking for .git.
        let has_git_remote = self
            .agent
            .with_project(|p| Ok(p.has_git_remote))
            .await
            .unwrap_or(false);

        // has_libraries: true when at least one library is registered for the active project.
        let has_libraries = self
            .agent
            .library_registry()
            .await
            .map(|reg| !reg.all().is_empty())
            .unwrap_or(false);

        // shell_enabled: false only when this project sets
        // security.shell_command_mode = "disabled". Read through `with_project`
        // rather than `agent.security_config()` for the same reason
        // `has_git_remote` reads a cached field: `security_config()` also
        // populates `library_paths` from the library registry, and list_tools
        // fires frequently enough that a second registry read for one string is
        // not worth it.
        //
        // `!= "disabled"` and not `== "warn" || == "unrestricted"`: an
        // unrecognised mode must leave the tool VISIBLE, so the call lands on
        // `run_command_inner`'s `unknown shell_command_mode: '<x>'` error.
        // Whitelisting the good values would turn a config typo into a silently
        // absent tool, which tells the caller nothing.
        //
        // Defaults to `true` with no active project, matching
        // `PathSecurityConfig::default()`'s "warn".
        let shell_enabled = self
            .agent
            .with_project(|p| Ok(p.config.security.shell_command_mode != "disabled"))
            .await
            .unwrap_or(true);

        // doc_over_mcp: false only when this project sets `[librarian] doc_over_mcp = false`.
        // Read like `shell_enabled`, through `with_project`, because `list_tools` fires often.
        // Defaults to `true` with no active project: an absent config leaves `doc` advertised.
        let doc_over_mcp = self
            .agent
            .with_project(|p| Ok(p.config.librarian.doc_over_mcp))
            .await
            .unwrap_or(true);

        crate::tools::ToolCapabilities {
            has_lsp,
            has_embeddings,
            has_git_remote,
            has_libraries,
            shell_enabled,
            doc_over_mcp,
        }
    }

    #[cfg_attr(not(unix), allow(dead_code))] // peer-serve dispatch entry (cfg(unix) caller)
    /// Dispatch a tool by name with raw JSON args, returning the full
    /// `CallToolResult`. Routes through `call_tool_inner`, so access checks, the
    /// write-guard, usage recording, and error routing all apply. Used by the
    /// peer-serve endpoint; carries no rmcp request/progress/peer coupling.
    ///
    /// `CallToolRequestParams` has no direct constructor in this crate (it is only
    /// ever received from rmcp), so it is rebuilt from the canonical MCP params
    /// shape via its `Deserialize` impl.
    pub(crate) async fn call_tool_by_name(
        &self,
        name: &str,
        args: Value,
    ) -> std::result::Result<CallToolResult, McpError> {
        let req: CallToolRequestParams = serde_json::from_value(serde_json::json!({
            "name": name,
            "arguments": args,
        }))
        .map_err(|e| {
            McpError::invalid_params(format!("failed to build tool request: {e}"), None)
        })?;
        self.call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
    }

    /// Notice a conversation change stamped into our rendezvous slot, and re-arm
    /// the guide ledger for the new conversation.
    ///
    /// This is the `/clear` fix: Claude Code mints a new conversation id WITHOUT
    /// respawning the MCP subprocess, so the server keeps serving the new
    /// conversation under the old key and suppresses guides it should re-send.
    /// The server has to be *told*, and the companion hook is what tells it.
    /// docs/issues/archive/2026-08-18-clear-leaves-mcp-session-id-stale.md
    ///
    /// Called from `call_tool_inner`, which is the single production funnel for
    /// every tool call — MCP requests and peer-served ones alike (see
    /// [`call_tool_by_name`](Self::call_tool_by_name)) — and therefore covers
    /// every guide-eligible request, since `Tool::call_content` (where guide
    /// delivery is decided) has no other production caller.
    ///
    /// Agent-agnostic: with no companion hook installed nothing ever stamps the
    /// slot, [`Rendezvous::poll`] stays quiet forever, and the anonymous-tier
    /// idle TTL is what eventually catches `/clear` — one interval late. The
    /// companion *adds* enforcement; the server degrades without it.
    ///
    /// Returns the rendezvous's current conversation id, if it has one, so the
    /// caller can use it for usage-telemetry attribution instead of the
    /// construction-time `cc_session_id` snapshot — which is otherwise never
    /// updated for the lifetime of the process.
    /// docs/issues/archive/2026-08-20-telemetry-session-id-frozen-while-the-ledger-re-keys-per-call.md
    fn poll_rendezvous(&self) -> Option<String> {
        // Two independent mutexes, never held together: the rendezvous guard is
        // scoped to the block below and drops before the ledger lock is taken.
        let (changed, active, current) = {
            let mut rv = self.rendezvous.lock();
            let changed = rv.poll();
            (changed, rv.is_active(), rv.current().map(str::to_string))
        };
        let live = self.live_ledger();
        let mut led = live.lock();
        led.set_rendezvous_active(active);
        if let Some(session) = changed {
            tracing::info!(
                session = %session,
                "conversation changed via the rendezvous slot; re-arming the guide ledger"
            );
            led.rekey(&session);
        }
        current
    }
    /// Consume the pending subagent guide-rearm request addressed to this process
    /// AND to the calling principal's agent, re-arming the named topics on that
    /// principal's ledger. Called from `call_tool_inner` immediately after adoption,
    /// with the handle adoption resolved: the same "before `tool.call_content`
    /// decides guide delivery" requirement as `poll_rendezvous`, so a re-armed topic
    /// can be delivered in THIS response rather than one call late.
    ///
    /// `ledger` is the handle adoption resolved for THIS call, never the slot, which
    /// a concurrent adoption may already have repointed at a sibling
    /// (docs/issues/archive/2026-09-24-concurrent-subagents-guide-deliveries-land-in-the-wrong-subagent.md).
    ///
    /// `agent` is `None` for a parent (unstamped) call, which consumes nothing.
    /// Consuming on whichever principal called next re-armed the PARENT's whole
    /// ledger after every subagent dispatch or resume — measured live as 11 topics
    /// lost to one zero-tool-call resume
    /// (docs/issues/archive/2026-09-24-guide-rearm-request-is-consumed-by-whichever-principal-calls-next.md).
    /// Cost of the scoping, accepted there: an unstamped subagent is
    /// indistinguishable from its parent and no longer receives a re-arm.
    ///
    /// See `src/tools/guide_rearm.rs` module docs for why this exists at all.
    fn poll_guide_rearm(&self, agent: Option<&str>, ledger: &LedgerHandle) {
        let Some(agent) = agent else {
            return;
        };
        let request = self.guide_rearm.poll(agent);
        if request.topics.is_empty() {
            return;
        }
        let refs: Vec<&str> = request.topics.iter().map(String::as_str).collect();
        if request.fork {
            // A fork inherits its parent's conversation: these are topics it already
            // HOLDS, so they are marked delivered, not forgotten. Adoption started
            // its ledger empty (a never-seen principal has no file), which is what
            // `seed_inherited` requires.
            let seeded = ledger.lock().seed_inherited(&refs);
            tracing::info!(
                topics = ?refs,
                agent,
                seeded,
                "seeded a fork subagent's guide ledger with the topics it inherited"
            );
            return;
        }
        tracing::info!(topics = ?refs, agent, "re-arming guide topics for the subagent that requested them");
        ledger
            .lock()
            .re_arm(&refs, crate::tools::guide_ledger::RearmCause::SubagentRearm);
    }

    /// Serve `asserted`'s ledger, parking whichever principal's we were serving, and
    /// return the handle THIS call must use for the rest of its life.
    ///
    /// **The returned handle is the point.** The slot is process-wide and a sibling
    /// principal's call can repoint it at any moment, so everything downstream in
    /// the same call — `set_session_start_source`, `poll_guide_rearm`, and the
    /// `ToolContext` guide delivery reads — takes this handle and never re-reads the
    /// slot. Swapping ledger CONTENTS under one shared `Arc` is what let a slow call
    /// decide delivery against the last principal to adopt
    /// (docs/issues/archive/2026-09-24-concurrent-subagents-guide-deliveries-land-in-the-wrong-subagent.md).
    /// The slot lock is held for the whole decision, so two concurrent adoptions
    /// cannot interleave their park and restore. Lock order: slot, then
    /// `parked_ledgers`, then a ledger's own lock, each briefly. No tool holds a
    /// ledger lock while taking either of the first two.
    ///
    /// **`None` means "the parent", never "leave the ledger alone".** That
    /// distinction is the whole of this function. A parent's calls carry no
    /// principal stamp, so treating `None` as a no-op leaves the ledger keyed to
    /// whichever subagent last called — and since [`GuideLedger::rekey`] clears
    /// `emitted`, the parent is then served from its child's ledger and
    /// suppressed on every topic that child consumed. That is starvation, the
    /// unsafe direction, and it is the original subagent defect in mirror image.
    /// Caught before it could ship, at `context-injection-session-log:F-3`.
    ///
    /// **`rendezvous_fallback` must outrank `base_ledger_key`, not merely
    /// exist alongside it.** `base_ledger_key` is a construction-time
    /// snapshot, frozen for the process's life — it is not the field
    /// `poll_rendezvous` updates when a `/clear` rekeys `live` earlier in
    /// THIS SAME call. Falling back to the stale key instead of the
    /// rendezvous's current belief made this function re-adopt the OLD
    /// conversation moments after `poll_rendezvous` had correctly moved off
    /// it — invisible while the re-adopt used a blind [`rekey`](GuideLedger::rekey)
    /// (both land on empty), and a real regression once it became
    /// [`adopt`](GuideLedger::adopt): the old conversation's on-disk history
    /// was resurrected right back into the ledger the rekey had just
    /// cleared. Guarded by `guide_hint_tests::a_tool_call_polls_the_rendezvous_and_re_arms`.
    ///
    /// So the three cases are:
    ///
    /// | asserted | slot already on it | action |
    /// |---|---|---|
    /// | any | yes | nothing — the common case, every call after the first |
    /// | seen before, by THIS process | no | park the outgoing handle, RESTORE the parked one |
    /// | never seen by this process | no | park the outgoing handle, [`adopt`](GuideLedger::adopt) a copy of it — read the principal's on-disk file if an earlier process left one, else start empty |
    ///
    /// Restoring from `parked_ledgers` is what a bare [`rekey`](GuideLedger::rekey)
    /// cannot do within one process's memory. `adopt` extends that one step
    /// further, past this process's own lifetime: a principal `parked_ledgers`
    /// has never held (a subagent's first call after THIS server restarted,
    /// or the parent itself reconnecting mid-conversation) may still have a
    /// rich history on disk from an earlier process, and `rekey`'s "start
    /// empty" contract — correct for a conversation that provably has no
    /// file yet, such as a fresh `/clear` — silently discarded it.
    /// docs/issues/archive/2026-09-24-rekey-never-consults-the-on-disk-ledger-of-the-principal-it-targets.md
    ///
    /// An **anonymous** ledger (no identity at construction) is never parked —
    /// there is no key to file it under — so a process with no resolvable session
    /// behaves exactly as it did before this existed.
    ///
    /// The first return value is deliberately `asserted` rather than the resolved
    /// target: it feeds `serving_session`, where `None` must keep falling through
    /// to the rendezvous. Restoring the parent is a ledger operation, not a claim
    /// about which conversation the rendezvous should report.
    fn adopt_request_conversation(
        &self,
        asserted: Option<String>,
        rendezvous_fallback: Option<String>,
    ) -> (Option<String>, LedgerHandle) {
        let mut slot = self.live_ledger.lock();
        let Some(target) = asserted
            .clone()
            .or(rendezvous_fallback)
            .or_else(|| self.base_ledger_key.clone())
        else {
            return (asserted, slot.clone());
        };
        if slot.lock().key() == Some(target.as_str()) {
            return (asserted, slot.clone());
        }

        let mut parked = self.parked_ledgers.lock();
        let outgoing = slot.clone();
        let incoming = match parked.remove(&target) {
            Some(restored) => {
                tracing::info!(
                    principal = %target,
                    "restored the guide ledger of a previously served principal"
                );
                restored
            }
            None => {
                let mut fresh = outgoing.lock().clone();
                fresh.adopt(&target);
                tracing::info!(
                    principal = %target,
                    "principal not parked by this process; adopted its on-disk ledger, if any"
                );
                Arc::new(parking_lot::Mutex::new(fresh))
            }
        };
        let outgoing_key = outgoing.lock().key().map(str::to_string);
        if let Some(key) = outgoing_key {
            parked.insert(key, outgoing);
        }
        *slot = incoming.clone();
        (asserted, incoming)
    }

    /// Drive [`poll_rendezvous`](Self::poll_rendezvous) without routing a tool
    /// call through the whole request path.
    ///
    /// Test-only; its callers live in `guide_hint_tests`.
    #[cfg(test)]
    pub(crate) fn rendezvous_poll_for_test(&self) {
        self.poll_rendezvous();
    }

    /// The entry point tests and the MCP handler call. Runs [`Self::dispatch_tool_call`] and
    /// gives any call that never reached the usage recorder its row, so `usage.db` has one row
    /// per call that had a project to hold it.
    ///
    /// The recorder wraps only the tool body. An exit taken before it (a gate refusal, a
    /// refused write lock, an unknown tool) used to leave nothing in `tool_calls`, and every
    /// analysis over that table was blind to those calls. [`Exit`] closes that by type: a new
    /// early return does not compile until it says whether the recorder covers it.
    ///
    /// Not covered here, on purpose (a later step): a call cancelled by Escape. The cancel arm
    /// parks the task instead of returning, so it never reaches this code. A call that hits
    /// `tool_timeout_secs` is recorded by `dispatch_tool_call` itself (`record_abandoned`).
    /// docs/issues/archive/2026-11-08-access-gate-refusals-leave-no-usage-row.md
    async fn call_tool_inner(
        &self,
        req: CallToolRequestParams,
        progress: Option<Arc<progress::ProgressReporter>>,
        peer: Option<Peer<RoleServer>>,
        cancel_token: tokio_util::sync::CancellationToken,
    ) -> std::result::Result<CallToolResult, McpError> {
        #[cfg(target_os = "linux")]
        let mut req = req;
        let name = req.name.clone();
        #[cfg(target_os = "linux")]
        let observation = {
            let client = peer.as_ref().and_then(|p| p.peer_info()).map(|info| {
                crate::tools::ClientIdentity {
                    name: info.client_info.name.clone(),
                    version: Some(info.client_info.version.clone()).filter(|v| !v.is_empty()),
                }
            });
            // Inspect a workspace pin without activating or creating a project.
            let pinned = req
                .arguments
                .as_ref()
                .and_then(|m| m.get("workspace"))
                .and_then(Value::as_str)
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_absolute())
                .and_then(|p| crate::observations::store::checkout(&p).ok());
            let root = if pinned.is_some() {
                pinned
            } else {
                self.agent.project_root().await
            };
            let context = crate::observations::server::ObservationContext::from_meta(
                root,
                req.meta.as_ref().map(|m| &m.0),
                client.as_ref(),
            );
            let invocation = crate::observations::server::LocalInvocationId::new(
                &self.session_id,
                self.observation_sequence
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            );
            // Move the map out and back to fingerprint it without cloning file bodies.
            let had_arguments = req.arguments.is_some();
            let arguments = Value::Object(req.arguments.take().unwrap_or_default());
            let fingerprint = crate::observations::contract::fingerprint(&arguments);
            if let Value::Object(map) = arguments {
                req.arguments = had_arguments.then_some(map);
            }
            (context, invocation, fingerprint)
        };
        let dispatch = async {
            match self
                .dispatch_tool_call(req, progress, peer, cancel_token)
                .await
            {
                Exit::Recorded(result) => Ok(result),
                Exit::Unrecorded(exit) => {
                    self.record_unrecorded(&name, &exit).await;
                    exit.result
                }
            }
        };
        #[cfg(target_os = "linux")]
        {
            crate::observations::server::observe_call(
                observation.0,
                observation.1,
                &name,
                observation.2,
                dispatch,
            )
            .await
        }
        #[cfg(not(target_os = "linux"))]
        {
            dispatch.await
        }
    }

    /// Write the row for a call that left [`Self::dispatch_tool_call`] before the recorder.
    ///
    /// The row carries the refusal's own message (the first text block; a recoverable answer
    /// is `{"ok": false, "error": …, "hint": …}`, so its `error` and `hint` are read back out,
    /// which is how `classify_content_result` stores a tool's own recoverable error) and the
    /// family `normalize_err_family` gives it. The answer to the caller is not touched.
    async fn record_unrecorded(&self, tool: &str, exit: &Unrecorded) {
        let error: anyhow::Error = match &exit.result {
            Err(e) => anyhow::anyhow!("{}", e.message),
            Ok(result) => {
                let text = result
                    .content
                    .iter()
                    .find_map(|c| c.as_text().map(|t| t.text.clone()))
                    .unwrap_or_default();
                match serde_json::from_str::<Value>(&text) {
                    Ok(v) if v.get("ok") == Some(&Value::Bool(false)) => {
                        let message = v.get("error").and_then(Value::as_str).unwrap_or(&text);
                        let hint = v.get("hint").and_then(Value::as_str).unwrap_or_default();
                        crate::tools::RecoverableError::with_hint(message, hint).into()
                    }
                    _ => anyhow::anyhow!("{text}"),
                }
            }
        };
        self.record_refusal_row(
            tool,
            &exit.input,
            error,
            exit.workspace.as_deref(),
            &exit.identity,
            exit.held.as_ref(),
        )
        .await;
    }

    /// Core tool dispatch, separated from the MCP trait method so tests can
    /// call it without constructing a `RequestContext`.
    ///
    /// `cancel_token` carries the per-request cancellation signal from rmcp
    /// (driven by `CancelledNotification` from the client when the user presses
    /// Escape). When the token fires we drop the in-flight tool future, which
    /// cascades through to `kill_on_drop` on any spawned shell child — so the
    /// process tree is reaped instead of running to completion in the background
    /// while Claude Code closes the MCP connection. Tests that don't care about
    /// cancellation can pass `tokio_util::sync::CancellationToken::new()` —
    /// a fresh token never fires.
    #[tracing::instrument(skip_all, fields(tool = %req.name))]
    async fn dispatch_tool_call(
        &self,
        req: CallToolRequestParams,
        progress: Option<Arc<progress::ProgressReporter>>,
        peer: Option<Peer<RoleServer>>,
        cancel_token: tokio_util::sync::CancellationToken,
    ) -> Exit {
        tracing::debug!(args = ?req.arguments, "tool call");

        let arg_keys: Vec<&str> = req
            .arguments
            .as_ref()
            .map(|m| m.keys().map(|k| k.as_str()).collect())
            .unwrap_or_default();
        tracing::info!(tool = %req.name, ?arg_keys, "tool_call");
        // Record the in-flight tool for the durable heartbeat (OOM forensics):
        // if RSS climbs during this call, the heartbeat line names the operation.
        crate::heartbeat::note_tool(&req.name);
        let tool_start = std::time::Instant::now();

        // Read before `req.arguments` moves on the next line: that partial move
        // makes `req` unusable as a whole afterwards, and `meta` is the only
        // other field anything on this path needs.
        let asserted_conversation =
            crate::tools::session_key::conversation_from_meta(req.meta.as_ref().map(|m| &m.0));
        // Record-only — see `db::MeasurementLinkage`. Read here, beside the
        // conversation key, for the same reason: `req.arguments` moves next.
        let asserted_tool_use_id =
            crate::tools::session_key::tool_use_id_from_meta(req.meta.as_ref().map(|m| &m.0));

        let mut input: Value = Self::parse_input(req.arguments);

        // Take the companion's principal stamp BEFORE anything else reads `input`.
        // This is the one site every call passes through, so stripping here keeps
        // an internal routing key out of every tool's input without any tool
        // needing to know it exists. NOT an outage guard: measured 2026-09-14, an
        // unknown top-level key is silently IGNORED at the live tool surface. The
        // reason is hygiene, and `session_key::PRINCIPAL_ARG_KEY` carries the
        // measurement that corrected the stronger claim this comment used to make.
        let asserted_principal = crate::tools::session_key::principal_from_arguments(&mut input);

        // The `agent_id` half, taken BEFORE `asserted_principal` is moved into the
        // ledger adoption below. The companion composes the stamp as
        // `<session_id>/<agent_id>` (principal-stamp.mjs), and session ids are UUIDs,
        // so the first `/` is the only separator. Split rather than re-derived: the
        // token is the one value that already distinguishes a subagent from its parent,
        // and re-deriving the composition here is the drift
        // `principal_from_arguments`' own doc comment declines to risk.
        //
        // This does NOT change what `serving_session` carries into `cc_session_id` —
        // that conflation is real and separately filed; this only stops telemetry from
        // being the place a reader has to un-pick it.
        let asserted_agent = asserted_principal
            .as_deref()
            .and_then(|p| p.split_once('/'))
            .map(|(_, agent)| agent.to_string());

        // The native Codex root the request itself carries, parsed once for the recorder (here
        // and in `refuse_pin`) and for the task-local scope below. It is per-call, unlike the
        // rendezvous slot: several Codex servers share one ppid, so a slot can name ANOTHER
        // thread's session, and the commit guard reads `usage.db.cc_session_id` as the writer of
        // a path (ce484db75532c7f0). Read from `peer` before `build_context`
        // takes it, mirroring `ToolContext::client_identity`.
        let client =
            peer.as_ref()
                .and_then(|p| p.peer_info())
                .map(|info| crate::tools::ClientIdentity {
                    name: info.client_info.name.clone(),
                    version: Some(info.client_info.version.clone()).filter(|v| !v.is_empty()),
                });
        let native = crate::tools::invocation_context::NativeInvocation::from_meta(
            req.meta.as_ref().map(|m| &m.0),
            client.as_ref(),
        );
        // The BARE root id, never `codex:<id>`: usage.db holds bare ids and the guard strips the
        // qualifier from commit trailers before comparing (`foreign_writer` in
        // `scripts/post-index-change-stage-log.sh`). Ranked below an asserted principal or
        // conversation, above the rendezvous slot and the construction-time snapshot. A client
        // that is not Codex, or a Codex call without a root, yields `Absent` and keeps the
        // order it always had.
        let native_root = match &native {
            crate::tools::invocation_context::NativeInvocation::Codex { session_id, .. } => {
                Some(session_id.clone())
            }
            _ => None,
        };

        // Who this call is, for the row an exit before the recorder gets (see `Exit`). Cloned
        // here because the exits below move the originals.
        let mut identity = CallIdentity {
            principal: asserted_principal.clone(),
            conversation: asserted_conversation.clone(),
            native_root: native_root.clone(),
            agent_id: asserted_agent.clone(),
            tool_use_id: asserted_tool_use_id.clone(),
            rendezvous: None,
        };

        // An unknown tool name stays the protocol error it was. It now also leaves a row.
        let tool = match self.resolve_tool(&req.name) {
            Ok(tool) => tool,
            Err(e) => {
                return Exit::unrecorded(Unrecorded {
                    result: Err(e),
                    input,
                    workspace: None,
                    identity,
                    held: None,
                });
            }
        };

        // `ack="@ack_…"` replays a write that a read-only activation refused (see
        // `check_tool_access`). It must run BEFORE the pin is read: the replay puts the
        // refusal's own remedy, `workspace=<root>`, into `input`, and everything below then
        // treats the call as the pinned call it now is. A bad handle is refused like a bad
        // pin: the recoverable answer, plus a usage row.
        // docs/issues/archive/2026-11-08-read-only-refusal-makes-the-agent-resend-the-whole-write.md
        if let Err(refusal) = self.replay_ack(&req.name, &mut input) {
            return Exit::Recorded(
                self.refuse_pin(
                    &req.name,
                    &input,
                    refusal,
                    asserted_principal.as_deref(),
                    asserted_conversation.as_deref(),
                    native_root.as_deref(),
                    asserted_agent,
                    asserted_tool_use_id,
                )
                .await,
            );
        }

        // A `workspace=` pin that is not an existing directory, or whose project cannot be made
        // resident (an unparseable project.toml, an unopenable directory), is refused HERE,
        // once, before anything resolves it: every later consumer (the access gate, the write
        // lock, the tool body) would otherwise make that path resident and build a project
        // there, or answer with a wrong cause. Returned as the recoverable answer it is, so
        // sibling calls in the turn survive.
        //
        // The refusal is still RECORDED, against the session's DEFAULT project, never the pin
        // (see `refuse_pin`). The incident that found this was diagnosed from a usage row, and
        // a refused call that left none would have been invisible.
        // docs/issues/2026-10-18-a-workspace-pin-naming-a-path-that-does-not-exist-creates-a-project-there.md
        let workspace_override = match Self::extract_workspace_override(&input) {
            Ok(pin) => pin,
            Err(refusal) => {
                return Exit::Recorded(
                    self.refuse_pin(
                        &req.name,
                        &input,
                        refusal,
                        asserted_principal.as_deref(),
                        asserted_conversation.as_deref(),
                        native_root.as_deref(),
                        asserted_agent,
                        asserted_tool_use_id,
                    )
                    .await,
                );
            }
        };
        if let Some(root) = workspace_override.as_deref() {
            if let Err(e) = self.agent.ensure_resident(root.to_path_buf()).await {
                return Exit::Recorded(
                    self.refuse_pin(
                        &req.name,
                        &input,
                        crate::agent::pin_resolution_refusal(root, e),
                        asserted_principal.as_deref(),
                        asserted_conversation.as_deref(),
                        native_root.as_deref(),
                        asserted_agent,
                        asserted_tool_use_id,
                    )
                    .await,
                );
            }
        }

        // Computed ONCE and threaded to its consumers — the write lock and the access gate
        // below. Deriving it twice is how the two halves of this decision drift apart, which
        // is the defect in
        // docs/issues/archive/2026-09-14-read-only-blocks-five-tool-names-not-the-writes-it-promises.md
        let is_write = tool.is_write(&input);

        // A per-request workspace= pin is the caller's explicit, deliberate choice of target
        // — they named the exact path — and for a write call that is its consent to write
        // there. That consent used to be recorded by upgrading the pinned workspace's SHARED
        // registry entry to writable (`ensure_resident(root, Some(false))`), so one pinned
        // write lifted a read-only activation another caller had made on purpose, for every
        // caller, persistently. It is now applied to this call alone, inside
        // `check_tool_access` below (`Agent::security_config_for_write`), and nothing is
        // written to the registry. Residency itself is on demand, at the first touch.
        // docs/issues/archive/2026-09-28-a-pinned-write-lifts-a-read-only-activation-for-every-caller.md

        // The gate asks a NARROWER question than the lock does. `is_write` is "takes the
        // cross-process write lock"; the gate refuses writes under a write block, except
        // the call that is the documented way out of one (`Tool::lifts_write_block`).
        // Both are derived here, once, from the same tool and input, so the two answers
        // cannot be derived from different inputs. The lock keeps `is_write`: an exempt
        // call still serialises behind it.
        let gated_as_write = is_write && !tool.lifts_write_block(&input);

        // Awaited into its own binding, not inside the `if let`: a temporary in an `if let`
        // scrutinee lives to the end of the block, and the refusal below moves `input` and
        // `workspace_override` out.
        let gate = self
            .check_tool_access(
                &req.name,
                gated_as_write,
                workspace_override.as_deref(),
                &input,
            )
            .await;
        if let Err(mut err) = gate {
            // The harmed party's first signal is often THIS refusal: a subagent's
            // read-only activation became the default, and the parent's next write was
            // refused with text that names nothing about who moved it. Carry the
            // displaced-default notice on the refusal too. The caller is resolved here
            // the way it is below, INCLUDING the rendezvous poll (consumed once per call,
            // and this branch returns, so the later poll is not reached twice): resolving
            // from the construction-time key alone would call a parent a stranger after
            // a `/clear`. A pinned call named its own tree and is owed nothing.
            // docs/issues/archive/2026-10-16-a-write-refused-by-the-gate-carries-no-displaced-default-notice.md
            if workspace_override.is_none() {
                // The poll is consumed once per call. `record_unrecorded` runs after this
                // branch returns, so what it found is handed on in `identity` rather than
                // polled a second time and read as empty.
                let mut polled = None;
                let caller = asserted_principal
                    .clone()
                    .or_else(|| asserted_conversation.clone())
                    .or_else(|| {
                        let p = self.poll_rendezvous();
                        polled = Some(p.clone());
                        p
                    })
                    .or_else(|| self.base_ledger_key.clone());
                identity.rendezvous = polled;
                if let Some(n) = self.agent.displaced_default_notice(caller.as_deref()).await {
                    err.content
                        .push(crate::tools::guide_emit::trailing_block(format!(
                            "\u{26a0} {}",
                            n.text
                        )));
                    self.agent.mark_displaced_told(&n).await;
                }
            }
            return Exit::unrecorded(Unrecorded {
                result: Ok(*err),
                input,
                workspace: workspace_override,
                identity,
                held: None,
            });
        }

        // BEFORE the ledger this request will consult, and therefore before
        // `tool.call_content` below decides guide delivery: a `/clear` mints a
        // new conversation id without respawning us, so the ledger has to be
        // re-armed for it here rather than at construction. Position is
        // load-bearing, not stylistic — polling after the tool ran would let
        // the first post-`/clear` response answer from the stale ledger and
        // suppress a guide the new conversation never received. Guarded by
        // `guide_hint_tests::a_tool_call_polls_the_rendezvous_and_re_arms`.
        //
        // The returned id is ALSO the fix for
        // docs/issues/archive/2026-08-20-telemetry-session-id-frozen-while-the-ledger-re-keys-per-call.md:
        // `self.cc_session_id` is a construction-time snapshot that a `/clear` or a
        // subagent reusing this live process never updates, while the rendezvous is
        // polled on every call and tracks the conversation we are CURRENTLY serving.
        let rendezvous_session = self.poll_rendezvous();
        // Handed to an exit below that is taken after this poll, so the row it gets does not poll
        // again (the poll is consumed once per call).
        identity.rendezvous = Some(rendezvous_session.clone());
        // A principal or conversation asserted on the REQUEST outranks the
        // rendezvous slot: both are per-call rather than per-process, and they are
        // the only sources that can separate a subagent's calls from its parent's.
        //
        // The principal stamp outranks the `_meta` conversation because it is the
        // one that exists: measured 2026-09-14, a subagent's `PreToolUse` payload
        // carries `agent_id` and `agent_type` while a parent's carries neither, so
        // the companion can compose a conversation-unique token today. The `_meta`
        // tier is still `None` on every live call — no client sends a
        // conversation-scoped key — and is kept as the path that needs no plugin
        // once one does. Without the companion both are `None` and this leaves the
        // rendezvous result exactly as it was.
        let (asserted_back, ledger) = self.adopt_request_conversation(
            asserted_principal.or(asserted_conversation),
            rendezvous_session.clone(),
        );
        // Kept apart from `serving_session`: the recorder ranks the request's native Codex root
        // BETWEEN the asserted tier and the rendezvous slot (see `recorded_session` below).
        let asserted_session = asserted_back.clone();
        let serving_session = asserted_back.or(rendezvous_session);
        // WHO is making this call, for the tools that must tell a parent from its
        // subagent. The same value that picked the ledger above — the stamped
        // principal (`<session_id>/<agent_id>`) for a subagent, else the session's
        // own id — and for the same reason: the process environment cannot tell them
        // apart, since they share it. `None` only when nothing identifies the caller
        // at all, and a reader of it must treat that as "unknown", never "same".
        // Read by `ActivateProject::call` (guard) and `displaced_default_notice`.
        let caller = serving_session
            .clone()
            .or_else(|| self.base_ledger_key.clone());
        // On THIS call's resolved ledger, never the slot: after adoption, so it lands
        // on the principal being served, and through `ledger`, so a sibling adopting
        // concurrently cannot redirect it. Two locks in sequence, never held
        // together. See `GuideLedger::session_start_source`.
        let session_start = self
            .rendezvous
            .lock()
            .session_start_source()
            .map(str::to_string);
        // Per call, and set where `asserted_agent` is still in hand: the opener ships a
        // subagent the short bootstrap body. Not derived from the ledger key's shape — a
        // `_meta` conversation id or a Codex root could contain `/` without being a subagent.
        ledger
            .lock()
            .set_caller_is_subagent(asserted_agent.is_some());
        ledger.lock().set_session_start_source(session_start);
        self.poll_guide_rearm(asserted_agent.as_deref(), &ledger);

        let mut ctx = self.build_context(progress, peer, ledger);
        ctx.workspace_override = workspace_override;

        let timeout_secs = if tool_skips_server_timeout(&req.name, &input) {
            None
        } else {
            self.agent
                .with_project_at(ctx.workspace_override.as_deref(), |p| {
                    Ok(p.config.project.tool_timeout_secs)
                })
                .await
                .ok()
        };

        let recorded_session = asserted_session
            .or(native_root)
            .or(serving_session)
            .unwrap_or_else(|| self.cc_session_id.clone());
        let recorder = UsageRecorder::new(
            self.agent.clone(),
            self.debug,
            self.session_id.clone(),
            recorded_session,
            asserted_agent,
            asserted_tool_use_id,
        )
        .with_client(client.as_ref().map(|c| c.name.clone()));
        let input_for_record = input.clone();

        // Acquire the write guard if this is a mutating call. Read calls skip
        // the lock entirely. The guard is passed into race_against_cancel and
        // dropped there — either naturally when the tool future completes, or
        // explicitly before parking if the request is cancelled. This ensures
        // the cross-process write lock is released even when the task is parked
        // waiting for rmcp to drop it on connection close.
        let lock_started_at = crate::usage::db::now_timestamp();
        let lock_clock = std::time::Instant::now();
        let write_guard = match self
            .acquire_write_guard_if_writing(
                &req.name,
                &input_for_record,
                ctx.workspace_override.as_deref(),
            )
            .await
        {
            Ok(Ok(g)) => g,
            // A refused lock is a refusal, not a call the recorder saw: it returns here,
            // before `record_content` is built below. The call may have waited for the lock for
            // up to `write_lock_timeout_secs`, so the row takes that wait as its latency.
            Ok(Err(result)) => {
                return Exit::unrecorded(Unrecorded {
                    result: Ok(result),
                    input: input_for_record,
                    workspace: ctx.workspace_override.clone(),
                    identity,
                    held: Some((lock_started_at, lock_clock.elapsed().as_millis() as i64)),
                });
            }
            Err(e) => {
                return Exit::unrecorded(Unrecorded {
                    result: Err(e),
                    input: input_for_record,
                    workspace: ctx.workspace_override.clone(),
                    identity,
                    held: None,
                });
            }
        };

        let tool_call_fut = recorder.record_content(
            &req.name,
            &input_for_record,
            ctx.workspace_override.as_deref(),
            || async {
                #[cfg(target_os = "linux")]
                if let Some(root) = ctx
                    .agent
                    .project_root_for(ctx.workspace_override.as_deref())
                    .await
                {
                    crate::observations::server::dispatch_at(&root);
                }
                tool.call_content(input, &ctx).await
            },
        );

        let tool_call_fut = crate::tools::session_key::scope_caller(caller, tool_call_fut);

        let tool_call_fut = crate::tools::invocation_context::scope(native, tool_call_fut);

        let tool_call_fut = crate::tools::provenance_fence_context::scope(
            &ctx,
            self.is_write_call(&req.name, &input_for_record),
            &req.name,
            &input_for_record,
            req.meta.as_ref().map(|meta| &meta.0),
            // Keep the large dispatch future on the heap before another task-local wrapper.
            Box::pin(tool_call_fut),
        );

        // The recorder's write runs after the tool body, and the timeout drops that future, so a
        // call that times out is recorded here instead, with the time it was held. The start is
        // taken beside the race, not inside `record_content`, which is the future being dropped.
        // docs/issues/archive/2026-11-08-cancelled-and-timed-out-calls-leave-no-usage-row.md
        let race_started_at = crate::usage::db::now_timestamp();
        let race_clock = std::time::Instant::now();
        let result = Self::race_against_cancel(
            tool_call_fut,
            cancel_token,
            timeout_secs,
            &req.name,
            write_guard,
        )
        .await;
        if let Err(e) = &result {
            if let Some(timed_out) = e.downcast_ref::<ToolTimedOut>() {
                recorder
                    .record_abandoned(
                        &req.name,
                        &race_started_at,
                        race_clock.elapsed().as_millis() as i64,
                        &input_for_record,
                        ctx.workspace_override.as_deref(),
                        anyhow::anyhow!("{timed_out}"),
                    )
                    .await;
            }
        }

        // Assemble the result — success or error both produce a CallToolResult
        // so we can apply post-processing in one place.
        let call_result = match result {
            Ok(blocks) => CallToolResult::success(blocks),
            Err(e) => {
                // Attach the gate CONDITION to the first refusal of each family
                // per session. This is the only point where it can be done:
                // `Tool::call_content`'s guide hook sits after `self.call(..)?`,
                // so an `Err` never reaches it, and `post_process` returns early
                // for `run_command` — which is exactly where IL-3 fires.
                //
                // Agents obey an Iron-Law refusal on the next call 96% of the
                // time and re-offend later in 47% of sessions: the message
                // teaches the CALL, never the PREDICATE. See
                // `prompts::refusal_predicate`. GF-4 / GF-5 in
                // docs/trackers/2026-08-16-iron-law-gate-firing-audit.md.
                let family = crate::usage::db::normalize_err_family(&req.name, &e.to_string());
                let mut result = route_tool_error(e);
                // The worktree write guard refuses inside the tool, which never sees the input,
                // so the handle is minted here, where the kept input is. The remedy the guard
                // names is a `workspace=<root>` pin; `ack` replays it without the payload.
                // Matched on the family because the guard's text is already pinned to it by
                // `normalize_err_family` and its tests; a pinned call is never refused by this
                // guard, so `workspace_override` is `None` here by construction.
                // docs/issues/archive/2026-11-08-worktree-write-guard-refusal-makes-the-agent-resend-the-whole-write.md
                if family == Some("worktree_activate_required") && ctx.workspace_override.is_none()
                {
                    if let Ok(root) = self.agent.require_project_root_for(None).await {
                        let handle = self.output_buffer.store_pin_replayable_write(
                            req.name.to_string(),
                            input_for_record.clone(),
                            root,
                        );
                        result.content.push(crate::tools::guide_emit::trailing_block(format!(
                            "Nothing was written, and this call's input is kept. To make the write \
                             to the main repo for this one call, without changing the session, call \
                             {}(ack=\"{handle}\") and send nothing else.",
                            req.name
                        )));
                    }
                }
                if let Some(text) =
                    family
                        .and_then(crate::prompts::refusal_predicate)
                        .filter(|_| {
                            // `notice_once`, not `insert`: under the opener's
                            // trigger (`engines::emitters::emit_session_opener`,
                            // `src/engines/emitters.rs`: fires when the bootstrap
                            // topic is absent from the ledger) a key in `emitted`
                            // only risks suppressing the
                            // opener if it collides with that literal topic
                            // string — which this refusal key does not.
                            // `notice_once` still keeps it in the separate
                            // `notices` set regardless; see `GuideLedger::notices`.
                            ctx.guide_hints_emitted
                                .lock()
                                .notice_once(&format!("refusal-predicate:{}", family.unwrap_or("")))
                        })
                {
                    result
                        .content
                        .push(crate::tools::guide_emit::trailing_block(text));
                }
                // A refusal that tells the agent to call `doc(action=…)` names a tool it cannot
                // call when `doc` is not on the MCP list; say what the same words are through
                // the shell. docs/trackers/codescout-usage-frictions.md U-58
                let refusal_text = result
                    .content
                    .iter()
                    .filter_map(|c| c.as_text().map(|t| t.text.as_str()))
                    .collect::<Vec<_>>()
                    .join("\n");
                if let Some(note) = crate::prompts::door_note(
                    &refusal_text,
                    self.current_capabilities().await.doc_over_mcp,
                ) {
                    result
                        .content
                        .push(crate::tools::guide_emit::trailing_block(note));
                }
                result
            }
        };

        let ok = call_result.is_error.is_none_or(|e| !e);
        tracing::debug!(ok, "tool result");
        tracing::info!(
            tool = %req.name,
            duration_ms = tool_start.elapsed().as_millis() as u64,
            ok,
            "tool_done"
        );

        // A `workspace(activate)` request resets the path-annotation novelty
        // gate HERE, right before this same call's own `post_process` below —
        // not afterward, in `call_tool`'s `is_activate` branch (the old
        // location). Resetting afterward meant this activate response would
        // consume the gate via `post_process`, then get it re-armed one line
        // later in the caller, so the very next ordinary response fired the
        // banner again — two banners per activation. Detected from
        // `input_for_record` rather than `req.arguments` because the latter
        // was already moved into `input` above; `input_for_record` is the
        // untouched clone `record_content` only borrowed.
        let is_activate = req.name == "workspace"
            && input_for_record.get("action").and_then(|v| v.as_str()) == Some("activate");

        // Both gates below re-arm on activation AND on compaction. Matched on request
        // shape here rather than in `ProjectStatus::call`'s `post_compact` arm for a
        // mechanical reason: the flags live on `CodeScoutServer` and that handler has
        // only `ToolContext`.
        //
        // `post_compact` is read WITHOUT requiring `action` to be absent — passing it with
        // no action infers `action="status"` (`src/tools/config/mod.rs`), so a match that
        // demanded a missing action would silently never fire on the common call.
        let is_post_compact = req.name == "workspace"
            && input_for_record
                .get("post_compact")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        // Reset together, in one block, because they carry the same kind of fact:
        // something stated once INTO THE CONVERSATION, which is precisely what
        // `/compact` discards. The path banner used to re-arm on activation only while
        // the status block already re-armed on both — one clause apart in this same
        // function — so after a compaction every response carried project-relative
        // paths with nothing left in context saying they were relative. Keeping the two
        // stores adjacent is what stops them drifting apart again.
        // docs/issues/archive/2026-08-21-path-relative-banner-not-rearmed-after-compaction.md
        if is_activate || is_post_compact {
            self.path_note_emitted_since_activation
                .store(false, std::sync::atomic::Ordering::Relaxed);
            self.status_block_emitted_since_activation
                .store(false, std::sync::atomic::Ordering::Relaxed);
        }

        let call_result = self
            .post_process(call_result, &req.name, ctx.workspace_override.as_deref())
            .await;

        Exit::Recorded(call_result)
    }
}

/// Returns true for tools that manage their own timeout internally and must not
/// be wrapped by the server-level `tool_timeout_secs` guard.
///
/// - `index` / `index_library`: embedding loops that run for many minutes.
/// - `run_command`: the caller supplies `timeout_secs` in the request params; the
///   server-level timeout is unaware of that value and would fire first, making
///   the per-request `timeout_secs` parameter effectively ignored.
/// - `librarian(action="reindex")`: also an embedding loop — `reembed=true` awaits
///   `embed_artifact` once per queued chunk and can run well past the default budget
///   on a large corpus (measured 2026-09-03: 12m10s for 27,762 vectors). Scoped to
///   this one action, not the whole tool: `librarian` multiplexes ten actions, and
///   `doctor` / `link_scan` / `context` / `audit_log` are ordinary calls that must
///   keep their runaway-protection — exempting the tool wholesale would let a hung
///   one of those park forever instead of returning a timeout error.
///   docs/issues/archive/2026-09-03-librarian-is-an-embedding-loop-omitted-from-the-embedding-loop-exemption.md
fn tool_skips_server_timeout(name: &str, arguments: &Value) -> bool {
    matches!(name, "index" | "index_library" | "run_command")
        || (name == "librarian" && arguments["action"] == "reindex")
}

/// The server's one buffer pool: 50 handles and [`MAX_POOL_BYTES`] of text. A setting that
/// lowers the byte limit would be read here (beside [`ServerEnv`]'s other knobs) and passed as
/// the second argument; `OutputBuffer::with_byte_limit` clamps it to [1 MiB, 128 MiB] and logs
/// the clamp.
///
/// [`MAX_POOL_BYTES`]: crate::tools::output_buffer::MAX_POOL_BYTES
pub(crate) fn server_output_buffer() -> crate::tools::output_buffer::OutputBuffer {
    crate::tools::output_buffer::OutputBuffer::with_byte_limit(
        50,
        crate::tools::output_buffer::MAX_POOL_BYTES,
    )
}

use crate::util::fs::MAX_SESSION_ID_FILE_BYTES;

/// The Claude Code session id the companion plugin left in `<root>/.codescout/cc_session_id`, or
/// `None`. Used only when no session id is in the environment.
///
/// The file is inside the repository, so it can be a link to anything readable: a FIFO held
/// startup, and a link to `/dev/stdin` made the server take the client's `initialize` request
/// for a session id. It is read like a config file, as a bounded regular file.
fn read_cc_session_id(root: &std::path::Path) -> Option<String> {
    crate::util::fs::read_regular_text(
        &root.join(".codescout").join("cc_session_id"),
        MAX_SESSION_ID_FILE_BYTES,
    )
    .ok()
}

/// The Claude Code session id the server uses as its guide-ledger key, in the order the
/// constructor documents: the one from the environment, else the companion's
/// `<root>/.codescout/cc_session_id` (trimmed, non-empty, read as a bounded regular file), else
/// a random uuid. Split out of the constructor so the file leg is tested through the real
/// resolution and not only through [`read_cc_session_id`].
fn resolve_cc_session_id(from_env: Option<String>, root: Option<&std::path::Path>) -> String {
    from_env
        .or_else(|| {
            root.and_then(read_cc_session_id)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
}

#[cfg(all(test, unix))]
mod cc_session_id_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    fn with_codescout_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        dir
    }

    /// A FIFO held startup for 20 s; a link to a FIFO the same.
    #[test]
    fn a_fifo_or_a_link_to_one_is_no_session_id_and_never_a_hang() {
        for linked in [false, true] {
            let dir = with_codescout_dir();
            let file = dir.path().join(".codescout").join("cc_session_id");
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &file).unwrap();
            } else {
                make_fifo(&file);
            }
            let root = dir.path().to_path_buf();
            let got = within_deadline("read_cc_session_id on a FIFO", move || {
                read_cc_session_id(&root)
            });
            assert_eq!(got, None, "linked={linked}");
        }
    }

    /// `/dev/stdin` was read as the session id: the server took the client's first request for
    /// it. A character device is not a regular file, so it is no session id.
    #[test]
    fn a_link_to_a_device_is_no_session_id() {
        let dir = with_codescout_dir();
        std::os::unix::fs::symlink(
            "/dev/null",
            dir.path().join(".codescout").join("cc_session_id"),
        )
        .unwrap();
        assert_eq!(read_cc_session_id(dir.path()), None);
    }

    #[test]
    fn a_regular_file_and_a_link_to_one_are_read_and_an_oversized_one_is_not() {
        let dir = with_codescout_dir();
        let file = dir.path().join(".codescout").join("cc_session_id");
        std::fs::write(&file, "abc-123\n").unwrap();
        assert_eq!(read_cc_session_id(dir.path()).as_deref(), Some("abc-123\n"));

        std::fs::remove_file(&file).unwrap();
        let real = dir.path().join("elsewhere");
        std::fs::write(&real, "linked-id\n").unwrap();
        std::os::unix::fs::symlink(&real, &file).unwrap();
        assert_eq!(
            read_cc_session_id(dir.path()).as_deref(),
            Some("linked-id\n")
        );

        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "x".repeat(MAX_SESSION_ID_FILE_BYTES as usize + 1)).unwrap();
        assert_eq!(read_cc_session_id(dir.path()), None);
    }

    /// The resolution the constructor runs: a FIFO or a `/dev/null` link at the file leaves a
    /// fresh uuid (no hang, and not the empty string); a regular file is trimmed and used; the
    /// environment value wins over the file.
    #[test]
    fn the_resolution_never_hangs_on_a_special_file_and_still_uses_a_regular_one() {
        let dir = with_codescout_dir();
        let file = dir.path().join(".codescout").join("cc_session_id");
        let root = dir.path().to_path_buf();
        make_fifo(&file);
        let r = root.clone();
        let id = within_deadline("resolve_cc_session_id on a FIFO", move || {
            resolve_cc_session_id(None, Some(&r))
        });
        assert!(
            uuid::Uuid::parse_str(&id).is_ok(),
            "a fresh uuid, got {id:?}"
        );

        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink("/dev/null", &file).unwrap();
        let id = resolve_cc_session_id(None, Some(&root));
        assert!(
            uuid::Uuid::parse_str(&id).is_ok(),
            "a fresh uuid, got {id:?}"
        );

        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "  abc-123 \n").unwrap();
        assert_eq!(resolve_cc_session_id(None, Some(&root)), "abc-123");
        assert_eq!(
            resolve_cc_session_id(Some("from-env".into()), Some(&root)),
            "from-env"
        );
    }
}
/// `<project>/.codescout/project.toml` is read again by the `*_enabled_at_runtime` switches after
/// the bounded loader read it; a path swapped in since would hold a plain read.
/// docs/issues/2026-10-20-reads-of-repository-files-that-remain-unbounded-after-the-config-loader-fix.md
#[cfg(all(test, unix))]
mod project_toml_enabled_tests {
    use super::*;
    use crate::util::fs::special_file_fixtures::{make_fifo, within_deadline};

    fn project_with(body: Option<&str>) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        if let Some(body) = body {
            std::fs::write(dir.path().join(".codescout/project.toml"), body).unwrap();
        }
        dir
    }

    fn root(dir: &tempfile::TempDir) -> String {
        dir.path().to_str().unwrap().to_string()
    }

    /// A FIFO, and a link to one, at `project.toml` leave the default: not a hang.
    #[test]
    fn a_fifo_or_a_link_to_one_leaves_the_default_and_never_a_hang() {
        for linked in [false, true] {
            let dir = project_with(None);
            let file = dir.path().join(".codescout/project.toml");
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &file).unwrap();
            } else {
                make_fifo(&file);
            }
            let r = root(&dir);
            let (flag, peer) = within_deadline("project_toml_enabled on a FIFO", move || {
                let _keep = dir;
                (
                    project_toml_enabled(&r, "peer"),
                    peer_enabled_at_runtime(None, Some(&r)),
                )
            });
            assert_eq!(flag, None, "linked={linked}");
            assert!(!peer, "peer defaults off, linked={linked}");
        }
    }

    /// Control: a regular file sets the switch as before; absent, no key, invalid TOML and a
    /// wrong type all leave the default. At the limit is read, one byte over is the default
    /// (whitespace padding, so a read without the limit would find the key).
    #[test]
    fn a_regular_project_toml_still_sets_the_switch_and_an_oversized_one_does_not() {
        let dir = project_with(Some(
            "[peer]\nenabled = true\n[librarian]\nenabled = false\n",
        ));
        let r = root(&dir);
        assert_eq!(project_toml_enabled(&r, "peer"), Some(true));
        assert_eq!(project_toml_enabled(&r, "librarian"), Some(false));
        assert_eq!(project_toml_enabled(&r, "other"), None);
        assert!(peer_enabled_at_runtime(None, Some(&r)));

        for (body, what) in [
            (None, "absent"),
            (Some("[peer]\n"), "no key"),
            (Some("[peer\nenabled = true"), "invalid toml"),
            (Some("[peer]\nenabled = \"yes\"\n"), "wrong type"),
        ] {
            let dir = project_with(body);
            assert_eq!(project_toml_enabled(&root(&dir), "peer"), None, "{what}");
        }

        let limit = crate::util::fs::MAX_CONFIG_FILE_BYTES as usize;
        let head = "[peer]\nenabled = true\n";
        let dir = project_with(Some(&format!("{head}{}", " ".repeat(limit - head.len()))));
        assert_eq!(
            project_toml_enabled(&root(&dir), "peer"),
            Some(true),
            "at the limit"
        );
        let dir = project_with(Some(&format!(
            "{head}{}",
            " ".repeat(limit + 1 - head.len())
        )));
        assert_eq!(
            project_toml_enabled(&root(&dir), "peer"),
            None,
            "over the limit"
        );
        assert!(!peer_enabled_at_runtime(None, Some(&root(&dir))));
    }

    /// `librarian_enabled_at_runtime` itself, through all of its layers: a FIFO or a link to one at
    /// `project.toml` leaves the default (enabled) and does not hang; an ordinary file sets it;
    /// the env override wins over the file; one byte over the limit is ignored (the padding is
    /// whitespace, so a plain read would honour `enabled = false`).
    #[test]
    fn librarian_enabled_at_runtime_reads_project_toml_bounded_and_keeps_its_layers() {
        for linked in [false, true] {
            let dir = project_with(None);
            let file = dir.path().join(".codescout/project.toml");
            if linked {
                let fifo = dir.path().join("elsewhere-pipe");
                make_fifo(&fifo);
                std::os::unix::fs::symlink(&fifo, &file).unwrap();
            } else {
                make_fifo(&file);
            }
            let r = root(&dir);
            let got = within_deadline("librarian_enabled_at_runtime on a FIFO", move || {
                let _keep = dir;
                librarian_enabled_at_runtime(None, Some(&r))
            });
            assert!(got, "the default is enabled, linked={linked}");
        }

        let off = "[librarian]\nenabled = false\n";
        let dir = project_with(Some(off));
        let r = root(&dir);
        assert!(
            !librarian_enabled_at_runtime(None, Some(&r)),
            "file sets it"
        );
        assert!(
            librarian_enabled_at_runtime(Some("on"), Some(&r)),
            "env on wins"
        );
        assert!(
            !librarian_enabled_at_runtime(Some("0"), None),
            "env off wins"
        );
        assert!(
            !librarian_enabled_at_runtime(Some("banana"), Some(&r)),
            "junk env falls to file"
        );
        assert!(librarian_enabled_at_runtime(None, None), "default");

        let limit = crate::util::fs::MAX_CONFIG_FILE_BYTES as usize;
        let dir = project_with(Some(&format!("{off}{}", " ".repeat(limit - off.len()))));
        assert!(
            !librarian_enabled_at_runtime(None, Some(&root(&dir))),
            "at the limit"
        );
        let dir = project_with(Some(&format!("{off}{}", " ".repeat(limit + 1 - off.len()))));
        assert!(
            librarian_enabled_at_runtime(None, Some(&root(&dir))),
            "over the limit"
        );
    }
}

/// `[<section>] enabled = true|false` from `<root>/.codescout/project.toml`, or `None` when the
/// file is absent, cannot be read as a bounded regular file (a FIFO or a link to a device, or one
/// over the config limit: the bounded loader read the same path first, but a path swapped since
/// would hold a plain read), does not parse, or does not set the key. The caller supplies the
/// default, exactly as it did when a failed read fell through.
fn project_toml_enabled(root: &str, section: &str) -> Option<bool> {
    let cfg = std::path::Path::new(root)
        .join(".codescout")
        .join("project.toml");
    let text = crate::util::fs::read_regular_config_text(&cfg).ok()?;
    let parsed = toml::from_str::<toml::Value>(&text).ok()?;
    parsed
        .get(section)
        .and_then(|t| t.get("enabled"))
        .and_then(|v| v.as_bool())
}

/// Whether to register the embedded librarian tool surface for this session.
///
/// Layered defaults:
/// 1. `LIBRARIAN_ENABLED=0|false|off` env var disables (overrides everything).
/// 2. `LIBRARIAN_ENABLED=1|true|on` env var enables (overrides config).
/// 3. `[librarian] enabled = true|false` in `<project>/.codescout/project.toml`.
/// 4. Default: enabled (set `LIBRARIAN_ENABLED=0` or `[librarian] enabled = false` to opt out).
///
/// `env_override` is the value of `LIBRARIAN_ENABLED`; the one production caller reads the
/// variable and passes it, so the layers behave as before and a test can supply the value
/// without touching the process environment (as for [`peer_enabled_at_runtime`]).
fn librarian_enabled_at_runtime(env_override: Option<&str>, project_path: Option<&str>) -> bool {
    if let Some(v) = env_override {
        let v = v.trim().to_ascii_lowercase();
        if matches!(v.as_str(), "0" | "false" | "off" | "no") {
            return false;
        }
        if matches!(v.as_str(), "1" | "true" | "on" | "yes") {
            return true;
        }
    }
    if let Some(root) = project_path {
        if let Some(v) = project_toml_enabled(root, "librarian") {
            return v;
        }
    }
    true
}

/// Whether to register the peer-delegation tool for this session.
///
/// Layered defaults — same shape as [`librarian_enabled_at_runtime`], opposite
/// resting state:
/// 1. `env_override` `0|false|off|no` disables (overrides everything).
/// 2. `env_override` `1|true|on|yes` enables (overrides config).
/// 3. `[peer] enabled = true|false` in `<project>/.codescout/project.toml`.
/// 4. Default: **disabled** (opt in with `CODESCOUT_PEER_ENABLED=1` or
///    `[peer] enabled = true`).
///
/// Measured 2026-08-26 across every `.codescout/usage.db` on this machine (29
/// projects, every session that has ever run here): `peer` was called twice,
/// ever — once a success with no recorded detail, once an error from a guessed
/// `action="list"` (the tool only accepts `status` for that). Opt-out was
/// exposing a schema and description nobody was using by default.
///
/// `env_override` is taken as a parameter rather than read from
/// `std::env::var` directly (contrast `librarian_enabled_at_runtime`) so this
/// function stays a pure, independently-testable unit — see
/// `retrieval::config::parse_rerank_opt_in`'s doc comment for why an inline env
/// read is UB-risky against the test suite's concurrent `getenv` readers.
#[cfg(unix)]
fn peer_enabled_at_runtime(env_override: Option<&str>, project_path: Option<&str>) -> bool {
    if let Some(v) = env_override {
        let v = v.trim().to_ascii_lowercase();
        if matches!(v.as_str(), "0" | "false" | "off" | "no") {
            return false;
        }
        if matches!(v.as_str(), "1" | "true" | "on" | "yes") {
            return true;
        }
    }
    if let Some(root) = project_path {
        if let Some(v) = project_toml_enabled(root, "peer") {
            return v;
        }
    }
    false
}

impl ServerHandler for CodeScoutServer {
    fn get_info(&self) -> ServerInfo {
        let capabilities = ServerCapabilities::builder()
            .enable_tools()
            .enable_tool_list_changed()
            .enable_resources()
            .build();
        #[cfg(unix)]
        let capabilities = {
            let mut capabilities = capabilities;
            capabilities.experimental.get_or_insert_default().insert(
                "codescout/nativeExecutionFence".to_owned(),
                serde_json::json!({"version": 2, "protocol": "coordinated-checkout-v1"})
                    .as_object()
                    .expect("capability is an object")
                    .clone(),
            );
            capabilities
        };
        ServerInfo::new(capabilities).with_instructions(self.instructions.read().clone())
    }

    async fn list_tools(
        &self,
        _req: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> std::result::Result<ListToolsResult, McpError> {
        let caps = self.current_capabilities().await;
        Ok(ListToolsResult::with_all_items(
            self.advertised_mcp_tools(&caps),
        ))
    }

    async fn list_resources(
        &self,
        _req: Option<PaginatedRequestParams>,
        _ctx: RequestContext<RoleServer>,
    ) -> std::result::Result<rmcp::model::ListResourcesResult, McpError> {
        use rmcp::model::{AnnotateAble as _, RawResource};
        let rr = self.resources.read().await.clone();
        let resources = rr
            .list()
            .into_iter()
            .map(|d| {
                let mut raw = RawResource::new(d.uri, d.name);
                if let Some(desc) = d.description {
                    raw = raw.with_description(desc);
                }
                raw = raw.with_mime_type(d.mime_type);
                raw.no_annotation()
            })
            .collect();
        Ok(rmcp::model::ListResourcesResult {
            meta: None,
            resources,
            next_cursor: None,
        })
    }

    async fn read_resource(
        &self,
        req: rmcp::model::ReadResourceRequestParams,
        _ctx: RequestContext<RoleServer>,
    ) -> std::result::Result<rmcp::model::ReadResourceResult, McpError> {
        use crate::mcp_resources::{ResourceBytes, ResourceError};
        use rmcp::model::{ReadResourceResult, ResourceContents};
        let rr = self.resources.read().await.clone();
        match rr.read(&req.uri).await {
            Ok(ResourceBytes::Text(t)) => {
                Ok(ReadResourceResult::new(vec![ResourceContents::text(
                    t, &req.uri,
                )]))
            }
            // Blob resources are not yet produced by any current provider;
            // callers should not encounter this in practice.
            Ok(ResourceBytes::Blob(_)) => Err(McpError::internal_error(
                "blob resource encoding not supported in this build",
                None,
            )),
            Err(ResourceError::NotFound(u)) => Err(McpError::resource_not_found(
                format!("resource not found: {u}"),
                None,
            )),
            Err(e) => Err(McpError::internal_error(e.to_string(), None)),
        }
    }

    async fn call_tool(
        &self,
        mut req: CallToolRequestParams,
        req_ctx: RequestContext<RoleServer>,
    ) -> std::result::Result<CallToolResult, McpError> {
        // Idle-shutdown clock: a tool call is the definition of activity. Set before any
        // early return so a rejected or cancelled call still counts as the client being alive.
        *self.last_activity.lock() = tokio::time::Instant::now();
        let is_activate = req.name == "workspace"
            && req
                .arguments
                .as_ref()
                .and_then(|m| m.get("action"))
                .and_then(|v| v.as_str())
                == Some("activate");
        // Emit progress ONLY when the client opted in via `_meta.progressToken`.
        // The old behavior synthesized a token from `req_ctx.id`, producing
        // UNSOLICITED `notifications/progress` — which crash Claude Code 2.x (it
        // closes stdin on a progress notification it never requested; BUG-038).
        // `None` makes `ctx.progress.report()` a documented no-op, the correct
        // MCP behavior for a request that carried no progress token. This mirrors
        // rmcp's own server transport (`get_meta().get_progress_token()`).
        let progress = req_ctx
            .meta
            .get_progress_token()
            .map(|token| progress::ProgressReporter::new(req_ctx.peer.clone(), token.0));
        let peer = Some(req_ctx.peer.clone());
        // rmcp's `WithMeta<P>` deserialization proxy (`model/serde_impl.rs`) has a
        // named `_meta` field beside `P`'s `#[serde(flatten)] _rest`; serde gives a
        // flattened field only the keys no named field already claimed, so
        // `req.meta` (`CallToolRequestParams.meta`) is ALWAYS `None` for a real,
        // wire-deserialized request — rmcp stashes the parsed `Meta` into
        // `RequestContext.meta` instead. That is why `call_tool_inner`'s reads of
        // `req.meta` (`conversation_from_meta`, `tool_use_id_from_meta`) saw `None`
        // on every live call. See
        // docs/issues/archive/2026-09-26-call-tool-inner-reads-meta-from-a-params-field-rmcp-never-fills.md.
        // Fold it back into `req.meta` here, before `call_tool_inner` runs, without
        // changing that function's signature. Precedence mirrors rmcp's own
        // `WithMeta` serializer, which merges the same two sources as
        // `params_meta.extend(ext_meta)`: params-level meta is the base, and
        // context (`req_ctx.meta`) keys win on conflict. That precedence decides
        // nothing reachable today — `call_tool` only ever receives
        // wire-deserialized params, whose `meta` is always `None` — so no test
        // pins it, deliberately.
        let mut merged_meta = req.meta.take().unwrap_or_default();
        merged_meta.extend(req_ctx.meta.clone());
        req.meta = if merged_meta.is_empty() {
            None
        } else {
            Some(merged_meta)
        };
        // `req_ctx.ct` is rmcp's per-request CancellationToken. It is cancelled
        // when the client sends a CancelledNotification (Escape in Claude Code).
        // Hand it to call_tool_inner so the tool future can be aborted instead
        // of running to completion and triggering a connection close.
        let result = self
            .call_tool_inner(req, progress, peer, req_ctx.ct.clone())
            .await?;

        // After a successful activate_project, check whether the capability set has
        // changed. If it has, emit notifications/tools/list_changed so the client
        // can refresh its tool list without a full reconnect.
        if is_activate {
            let new_caps = self.current_capabilities().await;
            let caps_changed = {
                let mut last = self.last_broadcast_caps.lock();
                let changed = last.as_ref() != Some(&new_caps);
                if changed {
                    *last = Some(new_caps);
                }
                changed
            };
            if caps_changed {
                let _ = req_ctx.peer.notify_tool_list_changed().await;
            }

            // Rebuild the resource registry to pick up the new memory dir,
            // and refresh instructions so stdio clients see current project state.
            self.refresh_resources().await;
            self.refresh_instructions().await;

            // The path-annotation novelty-gate reset for this activation
            // already happened inside `call_tool_inner`, right before ITS OWN
            // `post_process` call — not here. Resetting here (after
            // `call_tool_inner` had already returned, i.e. after this same
            // activate response had already been through `post_process`)
            // used to double-fire the banner: once on the activate response,
            // then again on the very next ordinary response once this line
            // re-armed the gate. See the docstring on
            // `path_note_emitted_since_activation`.
        }

        Ok(result)
    }
}

/// Static documentation resources whose bodies ship inside the binary.
///
/// Bodies are embedded via `include_str!` so doc URIs (`doc://...`) resolve
/// identically regardless of the active project root. A regression test
/// (`static_doc_sources_all_readable`) asserts every URI in this list is
/// readable so a stale path here turns into a compile-time `include_str!`
/// failure rather than a runtime `-32603` at call time.
fn static_doc_sources() -> Vec<crate::mcp_resources::doc::DocSource> {
    use crate::mcp_resources::doc::DocSource;
    vec![
        DocSource {
            uri: "doc://progressive-disclosure".into(),
            name: "progressive-disclosure".into(),
            description: Some(
                "Output sizing, overflow hints, agent guidance for codescout tools.".into(),
            ),
            content: include_str!("../docs/PROGRESSIVE_DISCOVERABILITY.md"),
        },
        DocSource {
            uri: "doc://librarian-guide".into(),
            name: "librarian-guide".into(),
            description: Some(
                "Full reference: artifact model, filter syntax, tracker workflow, \
                 augmentation lifecycle, librarian actions."
                    .into(),
            ),
            content: include_str!("prompts/guides/librarian.md"),
        },
    ]
}

/// Build a fresh [`crate::mcp_resources::ResourceRegistry`] from the current agent state.
///
/// Called at server construction and again after each `activate_project` to pick up
/// the new memory directory.  Any provider that can't be constructed (e.g. the project
/// root is not yet set) is silently skipped — the registry is always valid even when
/// empty.
///
/// `tools` is passed so that the tool-guide resource is always current; each
/// `refresh_resources` call simply re-registers with the same tool slice.
async fn build_resource_registry(
    agent: &Agent,
    lsp: Arc<dyn LspProvider>,
    tools: &[Arc<dyn Tool>],
) -> crate::mcp_resources::ResourceRegistry {
    use crate::mcp_resources::{
        doc::DocProvider,
        memory::MemoryProvider,
        project_summary::{AgentSummarySource, ProjectSummaryProvider},
        tool_guide::ToolGuideProvider,
        tool_usage::{AgentUsageSource, ToolUsageProvider},
        ResourceRegistry,
    };

    let mut rr = ResourceRegistry::new();

    // Static docs — always available; bodies are embedded via include_str! so
    // they resolve identically regardless of the active project root.
    let _ = rr.try_register(Box::new(DocProvider::new(static_doc_sources())));

    // Memory dir — derived from the active project's MemoryStore.
    if let Ok(memory_dir) = agent
        .with_project(|p| Ok(p.memory.dir().to_path_buf()))
        .await
    {
        let _ = rr.try_register(Box::new(MemoryProvider::new(memory_dir)));
    }

    // Project summary — always registered; falls back gracefully when no project is active.
    let _ = rr.try_register(Box::new(ProjectSummaryProvider::new(
        AgentSummarySource::new(agent.clone(), lsp),
    )));

    // Tool guide — always registered; renders long_docs() for each registered tool.
    let _ = rr.try_register(Box::new(ToolGuideProvider::new(tools.to_vec())));

    // Tool usage doctor — reports per-tool call counts and prune candidates.
    // Always registered; returns empty snapshot when usage.db is absent.
    let _ = rr.try_register(Box::new(ToolUsageProvider::new(AgentUsageSource::new(
        agent.clone(),
        tools.to_vec(),
    ))));

    // Probe — debug-only, gated on CODESCOUT_PROBE=1.
    if std::env::var("CODESCOUT_PROBE")
        .ok()
        .filter(|v| !v.is_empty() && v != "0")
        .is_some()
    {
        let _ = rr.try_register(Box::new(crate::mcp_resources::probe::ProbeProvider));
    }

    rr
}

/// The two response SHAPES `route_tool_error` can produce, chosen by
/// [`select_error_render`] and finished by [`route_tool_error`].
///
/// **This type is the mechanism, and it is why the fix for `85856feb201949bc` was not a
/// second `downcast_ref` inside the arm that was missing one.** That arm was the second
/// of three outcomes to be added and the second to be written without the advisory;
/// closing it in place would have made the count three and left outcome four — whenever
/// it arrives — exposed in exactly the same way. With the dispatch returning a shape
/// rather than a finished `CallToolResult`, an arm added below **cannot** skip the
/// advisory: there is nothing for it to return early with.
///
/// The two variants are not two arms — they are the two CARRIERS the advisory has. An
/// object-shaped body can hold it at `corrections.param_aliases`, the address the
/// success path and the buffered envelope also use; plain text cannot hold an object at
/// all, so there it becomes a `⚠ {hint}` prefix. Arms 1 and 2 both produce `Body` today;
/// that is the point — they share one attachment site because they share one carrier.
enum ErrorRender {
    /// An object-shaped body, rendered as pretty JSON with `isError: false` so sibling
    /// parallel tool calls are not aborted.
    Body(serde_json::Value),
    /// Plain wire text, rendered with `isError: true`. Only the outermost message —
    /// the `anyhow` context chain is logged server-side by the arm that chose this.
    Fatal(String),
}

/// Choose which shape `route_tool_error` renders, WITHOUT finishing the response.
///
/// The return type is the guard described on [`ErrorRender`]: this function is not
/// permitted to build a `CallToolResult`, so no arm here can return past the advisory
/// attachment that follows it. Add an arm by returning another `ErrorRender`.
///
/// Side effects belong here rather than at the call site because they are properties of
/// the arm, not of the shape: the transient arm logs at WARN (it renders as `ok: true`
/// and would otherwise be invisible in diagnostic logs), the fatal arm logs the full
/// `anyhow` context chain at ERROR.
fn select_error_render(e: &anyhow::Error) -> ErrorRender {
    if let Some(rec) = e.downcast_ref::<crate::tools::RecoverableError>() {
        ErrorRender::Body(rec.to_body())
    } else if e.to_string().contains("code -32800") || e.to_string().contains("code -32801") {
        // Transient LSP errors:
        // - -32800 RequestCancelled: server cancelled (workspace lock, cold indexing).
        // - -32801 ContentModified: server's analysis snapshot advanced mid-request
        //   (typical post-/mcp warmup; rust-analyzer publishes diagnostics and
        //   cancels requests against the stale snapshot).
        // Treat both as recoverable so sibling parallel tool calls are not aborted.
        // Log at WARN so this is visible in diagnostic logs (otherwise it appears as ok=true).
        //
        // `e.to_string()` is the INNER error's text when `e` is an `AdvisedError`, whose
        // Display delegates by design — which is precisely how a wrapped LSP failure
        // reaches this arm rather than the fatal one, and why the advisory could not be
        // left to a downcast that lived only down there (`85856feb201949bc`).
        let code = if e.to_string().contains("code -32801") {
            "-32801"
        } else {
            "-32800"
        };
        tracing::warn!("LSP transient error ({}): {}", code, e);
        ErrorRender::Body(serde_json::json!({
            "error": e.to_string(),
            "hint": "The LSP server returned a transient error (RequestCancelled -32800 or \
                     ContentModified -32801). The client already auto-retries idempotent \
                     methods on these codes; this surfaces only when the retry budget is \
                     exhausted or the method is non-idempotent. Common causes:\n\
                     (1) Cold indexing window — server still building its workspace index \
                     (can take 1-5 minutes after `/mcp` reconnect or fresh launch).\n\
                     (2) Workspace lock contention — another codescout instance or editor \
                     LSP holds the workspace. For kotlin-lsp, each instance needs a separate \
                     --system-path to avoid contention on the IntelliJ platform's .app.lock.\n\
                     Wait and retry; or for non-idempotent methods (rename, applyEdit) \
                     re-issue manually after confirming server state."
        }))
    } else {
        // Log the full context chain server-side (`{:#}` walks `.source()`
        // chain). Only the outermost message crosses the wire. Unchanged by
        // the prefix the caller adds: `AdvisedError`'s Display/Debug delegate
        // fully to its inner error, so this line's output is identical whether
        // `e` is bare or wrapped.
        tracing::error!(error = format!("{e:#}"), "tool error");
        ErrorRender::Fatal(e.to_string())
    }
}

/// How long a refused pin waits for its usage row to be written before answering anyway. The
/// row is best-effort; the answer is not.
// cap-class: NOT_A_CAP — a wait budget for a telemetry write, a timeout; the caller's answer is complete whether or not the row landed
const REFUSAL_RECORD_BUDGET: std::time::Duration = std::time::Duration::from_millis(500);

/// The server's own `tool_timeout_secs` expired. A type and not a message, so
/// `dispatch_tool_call` can tell it from an error the tool returned: `record_content` already
/// wrote a row for those, and nothing wrote one for this. `Display` is the text the caller has
/// always been given.
/// docs/issues/archive/2026-11-08-cancelled-and-timed-out-calls-leave-no-usage-row.md
#[derive(Debug)]
struct ToolTimedOut {
    tool: String,
    secs: u64,
}

impl std::fmt::Display for ToolTimedOut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Tool '{}' timed out after {}s. \
             Increase tool_timeout_secs in .codescout/project.toml if needed.",
            self.tool, self.secs
        )
    }
}

impl std::error::Error for ToolTimedOut {}

/// Who made a call, as far as a usage row needs it. Cloned out of `dispatch_tool_call` once the
/// call is known, because the exits move the originals.
#[derive(Clone, Default)]
struct CallIdentity {
    principal: Option<String>,
    conversation: Option<String>,
    native_root: Option<String>,
    agent_id: Option<String>,
    tool_use_id: Option<String>,
    /// `Some(found)`: this call already polled the rendezvous slot and found `found`. The poll
    /// is consumed once per call, so a row written afterwards must not poll again and read an
    /// empty slot. `None`: not polled yet.
    rendezvous: Option<Option<String>>,
}

/// A call that left `dispatch_tool_call` before the usage recorder saw it. `call_tool_inner`
/// writes its row from this, then returns `result` unchanged.
struct Unrecorded {
    /// What the caller gets. An unknown tool stays `Err`, a protocol error.
    result: std::result::Result<CallToolResult, McpError>,
    input: Value,
    /// The project that holds the row: `None` is the session default.
    workspace: Option<std::path::PathBuf>,
    identity: CallIdentity,
    /// When the call was held before it was refused, as `(started_at, latency_ms)`. Only the
    /// write-lock refusal has a wait: it blocks for up to `write_lock_timeout_secs`. Every
    /// other exit returns at once and leaves this `None`, so its row keeps the recorder's own 0 ms.
    held: Option<(String, i64)>,
}

/// How `dispatch_tool_call` ended. Every `return` in it picks one, so a new early return cannot
/// be added without saying whether the usage recorder covers it. Before this existed, three
/// exits (the access gate, the write lock, an unknown tool) returned before the recorder was
/// built and left no row, and nothing in the code said they should have.
/// docs/issues/archive/2026-11-08-access-gate-refusals-leave-no-usage-row.md
enum Exit {
    /// A row was written, or `refuse_pin` wrote it itself.
    Recorded(CallToolResult),
    /// No row yet. Boxed: it is far larger than the other variant.
    Unrecorded(Box<Unrecorded>),
}

impl Exit {
    fn unrecorded(exit: Unrecorded) -> Self {
        Exit::Unrecorded(Box::new(exit))
    }
}

/// Route a tool `Err(e)` to the appropriate `CallToolResult`.
///
/// - [`RecoverableError`] → `isError: false` with a JSON body containing
///   `"error"`, optional guidance under its variant-named key
///   (`hint` / `warning` / `must_follow`), and any `extra` fields spliced
///   in at the top level.  Sibling parallel calls are **not** aborted.
/// - A transient LSP error (`-32800` / `-32801`) → `isError: false` with its own
///   `{"error", "hint"}` body, so sibling parallel calls survive a cold-index window.
/// - Any other error → `isError: true` (fatal; something truly broke).
///   The full `anyhow` context chain is logged server-side via
///   `tracing::error!`; only the outermost message goes over the wire. This
///   keeps `with_context` chains (which often include absolute paths) out
///   of MCP responses for the HTTP transport, where error oracles can leak
///   filesystem layout to an authenticated-but-untrusted client.
///
/// **Arm selection and advisory attachment are two steps, deliberately.**
/// [`select_error_render`] chooses the shape; this function attaches the
/// parameter-alias advisory to whichever shape came back. A wrapped
/// [`crate::tools::AdvisedError`] means a parameter alias was silently corrected
/// before the call failed: on an object-shaped body the advisory lands at
/// `corrections.param_aliases` (the address arm 1, the success path and the buffered
/// envelope all use), and on the fatal text — which has no body to splice into — as a
/// `⚠ {hint}` prefix. Either way the message itself is untouched, so a caller reading
/// past the prefix still sees exactly what the tool would have said unwrapped.
///
/// [`RecoverableError`]: crate::tools::RecoverableError
fn route_tool_error(e: anyhow::Error) -> CallToolResult {
    // Read ONCE, above the dispatch, for every arm. `AdvisedError` never wraps a
    // `RecoverableError` — `attach_param_corrections_to_error` merges into `extra` on
    // that branch and wraps only on the other — so this is `None` for the
    // `RecoverableError` arm and the advisory is already spliced into its body by the
    // time we get here. No double attach; `merge_param_corrections` would be
    // idempotent regardless (same key, same value).
    let advised = e.downcast_ref::<crate::tools::AdvisedError>();
    // `Null` is "no alias advisory": the wrapper may exist only to carry a notice.
    let advisory = advised.map(|adv| &adv.corrections).filter(|c| !c.is_null());
    let notice = advised.and_then(|adv| adv.notice.as_deref());
    match select_error_render(&e) {
        ErrorRender::Body(mut body) => {
            if let (Some(c), Some(obj)) = (advisory, body.as_object_mut()) {
                // The SAME function `call_content`'s small-output success path calls,
                // so the advisory's address is a property of the mechanism rather than
                // of which branch you landed on. Merges under `corrections`, so an
                // arm's own `hint` — the LSP retry guidance, in particular — is
                // preserved rather than overwritten: the bug's whole point is that
                // both facts must arrive together.
                crate::tools::merge_param_corrections(obj, c);
            }
            if let (Some(n), Some(obj)) = (notice, body.as_object_mut()) {
                obj.insert(
                    crate::tools::WORKSPACE_NOTICE_KEY.to_string(),
                    serde_json::Value::String(n.to_string()),
                );
            }
            let text = serde_json::to_string_pretty(&body).unwrap_or_else(|_| body.to_string());
            CallToolResult::success(vec![Content::text(text)])
        }
        ErrorRender::Fatal(message) => {
            // No JSON body on this shape, just text — so the advisory is prefixed, not
            // spliced, matching `call_content`'s own compact-text success renderer's
            // choice for this same `hint` string: the notice changes how the message
            // below it should be read, so it has to arrive first. See
            // `attach_param_corrections_to_error`. A workspace notice is prefixed the
            // same way (it is what `inject_notice` does to a `stdout` string).
            let alias_prefix = advisory
                .and_then(|c| c.get("hint"))
                .and_then(|v| v.as_str())
                .filter(|h| !h.is_empty())
                .map(|h| format!("⚠ {h}\n\n"))
                .unwrap_or_default();
            let notice_prefix = notice.map(|n| format!("⚠ {n}\n\n")).unwrap_or_default();
            CallToolResult::error(vec![Content::text(format!(
                "{notice_prefix}{alias_prefix}{message}"
            ))])
        }
    }
}

/// Entry point: start the MCP server with the chosen transport.
/// Generate a bearer token for HTTP transport authentication.
///
/// # Deprecated
///
/// Uses timestamp + PID, which is NOT cryptographically secure. Kept only
/// for external callers that may reference this symbol. New code should call
/// `os_random_auth_token()` (private) or pass `--auth-token` explicitly.
#[deprecated(
    since = "0.9.0",
    note = "Not cryptographically secure. Use os_random_auth_token() internally or pass --auth-token."
)]
pub fn generate_auth_token() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id() as u64;
    let hi = nanos as u64;
    let lo = pid.wrapping_mul(0x517cc1b727220a95);
    format!("{:016x}{:016x}", hi, lo)
}

/// The signals that ask this server to shut down, registered when the value is built.
///
/// On unix, registering a signal replaces its default action, which ends the process at once
/// and leaves nothing on record. A signal that arrives after `install` and before the first
/// `recv` is held, and that `recv` returns it. So a server that installs these before it can
/// answer `initialize` handles every shutdown signal a client can send it once it is reachable.
///
/// SIGINT is `SignalKind::interrupt()`, the signal `tokio::signal::ctrl_c()` waits for on unix.
/// On other targets only Ctrl-C is watched, and it is registered by the first `recv`.
pub(crate) struct ShutdownSignals {
    #[cfg(unix)]
    sigterm: tokio::signal::unix::Signal,
    #[cfg(unix)]
    sighup: tokio::signal::unix::Signal,
    #[cfg(unix)]
    sigint: tokio::signal::unix::Signal,
}

impl ShutdownSignals {
    /// Register SIGTERM, SIGHUP and SIGINT now (unix). Fails only when tokio cannot register a
    /// handler for one of them.
    pub(crate) fn install() -> std::io::Result<Self> {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{signal, SignalKind};
            Ok(Self {
                sigterm: signal(SignalKind::terminate())?,
                sighup: signal(SignalKind::hangup())?,
                sigint: signal(SignalKind::interrupt())?,
            })
        }

        #[cfg(not(unix))]
        {
            Ok(Self {})
        }
    }

    /// Wait for the next shutdown signal and return its name: "SIGTERM", "SIGHUP" or "SIGINT".
    pub(crate) async fn recv(&mut self) -> &'static str {
        #[cfg(unix)]
        {
            // `biased`: when two signals are waiting, the one recorded is the first listed, not a
            // random one.
            tokio::select! {
                biased;
                _ = self.sigterm.recv() => "SIGTERM",
                _ = self.sighup.recv() => "SIGHUP",
                _ = self.sigint.recv() => "SIGINT",
            }
        }

        #[cfg(not(unix))]
        {
            tokio::signal::ctrl_c().await.ok();
            "SIGINT"
        }
    }
}

/// Wait for SIGINT (Ctrl-C), SIGTERM, or SIGHUP and return the signal name.
///
/// SIGHUP is sent when the parent process (e.g. Claude Code) exits abruptly without
/// sending SIGTERM first. Without this handler, codescout dies silently with no log entry.
///
/// The signals are registered when this future is first polled, so a signal that arrives
/// before then has its default action. A caller that must not lose an early signal installs
/// [`ShutdownSignals`] itself before it becomes reachable.
#[cfg(any(feature = "http", feature = "dashboard"))]
pub(crate) async fn shutdown_signal() -> &'static str {
    ShutdownSignals::install()
        .expect("failed to install the SIGTERM, SIGHUP and SIGINT handlers")
        .recv()
        .await
}

/// The idle window after which a stdio server exits, parsed from
/// `CODESCOUT_IDLE_SHUTDOWN_SECS`.
///
/// `None` — unset, blank, unparseable, or `0` — means the watchdog never fires and behaviour is
/// exactly what it was. There is deliberately **no default**, and that is a design position, not
/// an omission: how long an MCP server may sit idle is a property of the operator's workflow,
/// which codescout cannot measure for them (memory `conventions` § *Environment-Agnostic
/// Tuning*). The inert default is also the safe one — a server that exits while its client is
/// merely quiet costs the user a reconnect, which is worse than one that lingers.
///
/// Note the mux's 180 s is **not** a precedent: a mux is re-dialled transparently on the next
/// navigation call, whereas an MCP server exiting is user-visible.
///
/// Kept pure — parsing a `&str` rather than reading the environment — so it is testable without
/// `std::env::set_var`, which is UB against the suite's concurrent `getenv` readers. See
/// `ServerEnv`.
pub(crate) fn parse_idle_shutdown(raw: Option<&str>) -> Option<std::time::Duration> {
    let secs: u64 = raw?.trim().parse().ok()?;
    (secs > 0).then(|| std::time::Duration::from_secs(secs))
}

/// Resolve `parse_idle_shutdown` against the live environment. Called only from `run()`.
fn idle_shutdown_from_env() -> Option<std::time::Duration> {
    parse_idle_shutdown(
        std::env::var("CODESCOUT_IDLE_SHUTDOWN_SECS")
            .ok()
            .as_deref(),
    )
}

/// Run `fut` to completion, or give up after `deadline` and return anyway.
///
/// A shutdown step that hangs (a wedged LSP client, a stuck lock) must never keep this
/// process alive past a signal that asked it to exit — see
/// `docs/issues/archive/2026-08-26-zombie-servers-on-deleted-binaries-stamp-stale-config-into-shared-state.md`:
/// a correctly-installed `SIGTERM` handler is worthless if the code it hands off to can
/// block forever. `what` names the step in the warning log so a timed-out shutdown is
/// diagnosable after the fact.
pub(crate) async fn shutdown_with_deadline<F>(fut: F, deadline: std::time::Duration, what: &str)
where
    F: std::future::Future<Output = ()>,
{
    if tokio::time::timeout(deadline, fut).await.is_err() {
        tracing::warn!(
            what,
            deadline_secs = deadline.as_secs(),
            "shutdown_deadline_exceeded_abandoning"
        );
    }
}

/// Shut down every LSP server, giving up after 20 s.
///
/// Bounded: a wedged LSP client must never keep this process alive past a signal that asked it
/// to exit — see `shutdown_with_deadline`'s doc comment. The stdio transport calls this on every
/// way out of `run` that is not an error.
async fn shutdown_lsp_servers(lsp: &LspManager) {
    const LSP_SHUTDOWN_DEADLINE: std::time::Duration = std::time::Duration::from_secs(20);
    tracing::info!("Shutting down LSP servers...");
    shutdown_with_deadline(
        lsp.shutdown_all(),
        LSP_SHUTDOWN_DEADLINE,
        "lsp_shutdown_all",
    )
    .await;
    tracing::info!("All LSP servers shut down");
}

/// Complete once no tool call has arrived for `limit`; never complete when `limit` is `None`.
///
/// The `None` arm awaits `pending()`, so the caller's `select!` arm stays unconditional and the
/// disabled case is *structurally* inert rather than guarded by a flag someone can get wrong.
pub(crate) async fn idle_watchdog(
    limit: Option<std::time::Duration>,
    last_activity: Arc<parking_lot::Mutex<tokio::time::Instant>>,
) {
    let Some(limit) = limit else {
        std::future::pending::<()>().await;
        return;
    };
    // Poll at a tenth of the window, bounded so a multi-hour window does not wake every few
    // seconds and a short one still resolves promptly.
    let tick = (limit / 10).clamp(
        std::time::Duration::from_secs(1),
        std::time::Duration::from_secs(60),
    );
    loop {
        tokio::time::sleep(tick).await;
        if last_activity.lock().elapsed() >= limit {
            return;
        }
    }
}

/// Wraps `tokio::io::Stdin` to absorb transient `WouldBlock`/`EAGAIN` errors.
///
/// rmcp's `AsyncRwTransport::receive()` converts *any* IO error into `None`
/// (stream closed), causing the service loop to exit with `QuitReason::Closed`.
/// A transient `EAGAIN` (os error 11) on stdin — observed when Claude Code's
/// Node.js runtime temporarily sets the pipe to non-blocking mode — kills the
/// entire MCP server.
///
/// On `WouldBlock`, this wrapper arms a short timer and returns `Poll::Pending`
/// with the waker registered via tokio's timer reactor. This avoids both failure
/// modes: "hang forever" (no waker registered) and "CPU spin" (`wake_by_ref()`
/// immediately reschedules the task, causing a tight busy-loop when EAGAIN is
/// persistent).
struct ResilientStdin<R = tokio::io::Stdin> {
    /// Generic so the backoff state machine below can be tested against the
    /// REAL type. It was concrete until 2026-09-09, and the only test for it
    /// therefore re-implemented `poll_read` inside the test function and
    /// asserted about the copy — coverage of this type was zero while reading
    /// as coverage. The default type parameter keeps every production call
    /// site (`ResilientStdin::new(tokio::io::stdin())`) unchanged.
    /// `docs/issues/archive/2026-09-08-resilient-stdin-is-tested-only-through-a-copy-of-itself.md`
    inner: R,
    /// Short sleep armed on `WouldBlock` to prevent CPU spinning.
    backoff: Option<std::pin::Pin<Box<tokio::time::Sleep>>>,
}

impl<R> ResilientStdin<R> {
    fn new(inner: R) -> Self {
        Self {
            inner,
            backoff: None,
        }
    }
}

impl<R: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for ResilientStdin<R> {
    fn poll_read(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        use std::future::Future;
        let this = self.get_mut();

        // Drain any active backoff sleep before attempting a read.
        // The sleep registers the waker via tokio's timer reactor, so we are
        // woken after the delay rather than spinning immediately.
        if let Some(ref mut sleep) = this.backoff {
            if sleep.as_mut().poll(cx).is_pending() {
                return std::task::Poll::Pending;
            }
            this.backoff = None;
        }

        match std::pin::Pin::new(&mut this.inner).poll_read(cx, buf) {
            std::task::Poll::Ready(Err(ref e)) if e.kind() == std::io::ErrorKind::WouldBlock => {
                // EAGAIN from stdin: Node.js briefly set the pipe O_NONBLOCK.
                // Returning Poll::Pending without a registered waker would hang
                // the task forever. Calling wake_by_ref() immediately would spin
                // at scheduler rate (the original BUG-047 flaw). Instead, arm a
                // 1ms sleep — polling it registers the waker via the timer
                // reactor so the task resumes after the delay, not immediately.
                tracing::trace!("stdin EAGAIN — backing off 1ms before retry");
                let mut sleep = Box::pin(tokio::time::sleep(std::time::Duration::from_millis(1)));
                let _ = sleep.as_mut().poll(cx);
                this.backoff = Some(sleep);
                std::task::Poll::Pending
            }
            other => other,
        }
    }
}

/// Generate a random bearer token for HTTP transport auth.
///
/// Uses the OS CSPRNG exclusively. Aborts startup on failure rather than
/// falling back to a weak token — a predictable bearer on a network-reachable
/// endpoint is equivalent to no auth.
///
/// Only reachable from the `#[cfg(feature = "http")]` transport arm, so it is
/// gated to match — otherwise `--no-default-features` builds warn dead_code.
#[cfg(feature = "http")]
fn os_random_auth_token() -> Result<String> {
    let mut buf = [0u8; 32];
    // File::open + read_exact, not std::fs::read — device nodes have no EOF.
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .map_err(|e| anyhow::anyhow!("Failed to read /dev/urandom for auth token: {e}"))?;
    Ok(hex::encode(buf))
}

/// Constant-time bearer string comparison. Prevents timing oracles that let
/// an attacker enumerate valid token bytes by measuring response latency.
///
/// Gated with its only caller, the `http` transport arm.
#[cfg(feature = "http")]
fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter()
        .zip(b.iter())
        .fold(0u8, |acc, (x, y)| acc | (x ^ y))
        == 0
}

#[allow(clippy::too_many_arguments)]
pub async fn run(
    project: Option<PathBuf>,
    transport: &str,
    host: &str,
    port: u16,
    auth_token: Option<String>,
    debug: bool,
    instance_id: Option<String>,
) -> Result<()> {
    // If no --project given, auto-detect from CWD (Claude Code launches servers from the project dir).
    // Canonicalize early so every downstream consumer (Agent, LspManager) sees the same
    // absolute path.  Without this, a relative `--project .` would store `home_root = "."`
    // while `activate_project(".")` later canonicalizes to `/abs/path`, making `is_home()`
    // return false and causing path-form drift across the system.
    let project = match project.or_else(|| std::env::current_dir().ok()) {
        Some(p) => Some(std::fs::canonicalize(&p).with_context(|| {
            format!(
                "failed to canonicalize project path {} — check it exists and is readable",
                p.display()
            )
        })?),
        None => None,
    };
    let lsp = match project.clone() {
        Some(root) => LspManager::new_arc_with_root(root),
        None => LspManager::new_arc(),
    };
    let agent = Agent::new(project).await?;

    let instance_tag = instance_id.as_deref().unwrap_or("----");

    let project_display = agent
        .project_root()
        .await
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "<none>".to_string());

    if debug {
        tracing::info!(
            pid = std::process::id(),
            version = env!("CARGO_PKG_VERSION"),
            instance = %instance_tag,
            project = %project_display,
            transport = %transport,
            "codescout_start"
        );
    }

    // Always-on durable OOM-forensics heartbeat: a synchronous, SIGKILL-proof
    // RSS line per tick to <cache>/codescout/heartbeats/<pid>.log. Survives the
    // kill and the unknown-cwd discoverability gap that lost the 68 GB instance's
    // diagnostic log. See docs/issues/archive/2026-06-19-mcp-server-oom-68gb.md.
    crate::heartbeat::spawn_durable(instance_tag.to_owned(), project_display);

    // Heartbeat: distinguishes idle from hung. (Rich fields, --debug only; rides
    // the lossy non-blocking appender — the durable sink above is the forensic one.)
    if debug {
        let agent_hb = agent.clone();
        let lsp_hb = lsp.clone();
        let start = tokio::time::Instant::now();
        let instance_tag_hb = instance_tag.to_owned();
        let _heartbeat = tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
            interval.tick().await; // Skip the immediate first tick
            loop {
                interval.tick().await;
                let uptime_secs = start.elapsed().as_secs();
                let lsp_servers = lsp_hb.active_languages().await;
                let active_projects: usize = if agent_hb.project_root().await.is_some() {
                    1
                } else {
                    0
                };
                let mem = crate::heartbeat::read_self_memory_kb();
                tracing::info!(
                    instance = %instance_tag_hb,
                    uptime_secs,
                    active_projects,
                    ?lsp_servers,
                    vm_size_kb = mem.vm_size_kb,
                    vm_rss_kb = mem.vm_rss_kb,
                    vm_data_kb = mem.vm_data_kb,
                    vm_peak_kb = mem.vm_peak_kb,
                    "heartbeat"
                );
            }
        });
    }

    match transport {
        "stdio" => {
            // Registered before the server can answer `initialize`, so a client that sends a
            // shutdown signal as soon as it can reach this server never meets the signal's default
            // action, which would end the process with no exit on record. A signal that arrives
            // while `from_parts` runs is held and handled once the race below starts.
            let mut signals = ShutdownSignals::install()
                .context("failed to install the SIGTERM, SIGHUP and SIGINT handlers")?;
            if auth_token.is_some() {
                tracing::warn!("--auth-token is ignored for stdio transport");
            }
            tracing::info!("codescout MCP server ready (stdio)");
            let server = CodeScoutServer::from_parts(agent, lsp.clone(), debug).await;

            // Opt-in idle shutdown. Neither channel codescout can watch will ever fire for a
            // session whose client has been abandoned but not exited: stdin stays open because
            // the parent holds the socketpair, and no signal arrives because the parent is
            // alive. Time since the last tool call is the only remaining observable. Unset =>
            // `None` => the watchdog below never resolves, so this is inert by default.
            let idle_after = idle_shutdown_from_env();
            let last_activity = server.last_activity_handle();
            if let Some(limit) = idle_after {
                tracing::info!(
                    instance = %instance_tag,
                    idle_shutdown_secs = limit.as_secs(),
                    "idle shutdown armed"
                );
            }

            let (stdin, stdout) = rmcp::transport::stdio();
            // A signal during the handshake ends the server the way one after it does.
            let service = tokio::select! {
                served = server.serve((ResilientStdin::new(stdin), stdout)) => {
                    served.map_err(|e| anyhow::anyhow!("MCP server error: {}", e))?
                }
                reason = signals.recv() => {
                    tracing::info!(instance = %instance_tag, reason, "service_exit");
                    crate::tools::rendezvous::mark_exit_for_this_server(reason);
                    shutdown_lsp_servers(&lsp).await;
                    return Ok(());
                }
            };

            // Wait for service to end OR shutdown signal OR the idle window to elapse. The reason is
            // also written into this server's slot on the way out, so a server that is later found
            // gone can be told apart from one that left by a path it saw (U-62).
            let exit_reason: String = tokio::select! {
                result = service.waiting() => {
                    match result {
                        Ok(reason) => {
                            tracing::info!(instance = %instance_tag, ?reason, "service_exit");
                            format!("service:{reason:?}")
                        }
                        Err(e) => {
                            tracing::info!(instance = %instance_tag, %e, "service_exit join_error");
                            crate::tools::rendezvous::mark_exit_for_this_server(&format!("join_error:{e}"));
                            return Err(anyhow::anyhow!("MCP server exited: {}", e));
                        }
                    }
                }
                reason = signals.recv() => {
                    tracing::info!(instance = %instance_tag, reason, "service_exit");
                    reason.to_string()
                }
                _ = idle_watchdog(idle_after, last_activity) => {
                    tracing::info!(
                        instance = %instance_tag,
                        reason = "idle_timeout",
                        idle_shutdown_secs = idle_after.map(|d| d.as_secs()),
                        "service_exit"
                    );
                    "idle_timeout".to_string()
                }
            };
            crate::tools::rendezvous::mark_exit_for_this_server(&exit_reason);

            shutdown_lsp_servers(&lsp).await;
            Ok(())
        }
        #[cfg(feature = "http")]
        "http" => {
            use rmcp::transport::streamable_http_server::{
                session::local::LocalSessionManager, StreamableHttpServerConfig,
                StreamableHttpService,
            };

            // Build the server once (async), then clone per session.
            let server = CodeScoutServer::from_parts(agent, lsp.clone(), debug).await;

            let ct = tokio_util::sync::CancellationToken::new();
            let service = StreamableHttpService::new(
                move || {
                    let mut s = server.clone();
                    s.session_id = uuid::Uuid::new_v4().to_string();
                    #[cfg(target_os = "linux")]
                    {
                        s.observation_sequence = Arc::new(std::sync::atomic::AtomicU64::new(0));
                    }
                    Ok(s)
                },
                LocalSessionManager::default().into(),
                StreamableHttpServerConfig::default().with_cancellation_token(ct.child_token()),
            );

            // Bearer token auth middleware
            let token = match auth_token {
                Some(t) => t,
                None => {
                    let t = os_random_auth_token()?;
                    eprintln!("Generated auth token: {t}");
                    t
                }
            };

            let router =
                axum::Router::new()
                    .nest_service("/mcp", service)
                    .layer(axum::middleware::from_fn(
                        move |req: axum::extract::Request, next: axum::middleware::Next| {
                            let expected = format!("Bearer {token}");
                            async move {
                                let ok = req
                                    .headers()
                                    .get("authorization")
                                    .map(|v| ct_eq(v.as_bytes(), expected.as_bytes()))
                                    .unwrap_or(false);
                                if ok {
                                    next.run(req).await
                                } else {
                                    axum::http::StatusCode::UNAUTHORIZED.into_response()
                                }
                            }
                        },
                    ));

            let bind_addr = format!("{host}:{port}");
            let tcp_listener = tokio::net::TcpListener::bind(&bind_addr)
                .await
                .map_err(|e| anyhow::anyhow!("Failed to bind {bind_addr}: {e}"))?;

            tracing::info!(
                %bind_addr,
                instance = %instance_tag,
                "codescout MCP server ready (HTTP)"
            );
            eprintln!("codescout listening on http://{bind_addr}/mcp");

            let ct_shutdown = ct.clone();
            let instance_tag_http = instance_tag.to_owned();
            axum::serve(tcp_listener, router)
                .with_graceful_shutdown(async move {
                    let reason = shutdown_signal().await;
                    tracing::info!(instance = %instance_tag_http, reason, "service_exit");
                    ct_shutdown.cancel();
                })
                .await
                .map_err(|e| anyhow::anyhow!("HTTP server error: {e}"))?;

            // Gracefully shut down all LSP servers
            tracing::info!("Shutting down LSP servers...");
            lsp.shutdown_all().await;
            tracing::info!("All LSP servers shut down");
            Ok(())
        }
        #[cfg(not(feature = "http"))]
        "http" => {
            let _ = (host, port, auth_token);
            anyhow::bail!(
                "HTTP transport is not available in this build. \
                 Build with `--features http` to enable it."
            );
        }
        other => anyhow::bail!("Unknown transport '{}'. Use 'stdio' or 'http'.", other),
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{make_server, make_server_no_project, make_server_with_project_toml};
    // Only the `cfg(unix)` test on a backslash root name reads this one.
    #[cfg(unix)]
    use super::test_support::make_server_in_root;
    use super::*;
    // `test_env` and `Agent` reach exactly four consumers in this module — the
    // `#[cfg(unix)]` `peer_tool_*` tests below — because `peer` delegation is
    // Unix-domain-socket based and `peer_enabled_at_runtime` is gated to match.
    // Ungated here, they become `unused_imports` the moment that arm is erased,
    // which is `-D warnings` in the `windows-gnu` cross lane and invisible to
    // every command the local gate runs. Same cfg boundary as
    // `peer_enabled_at_runtime_tests` below, one severity down: an ungated `use`
    // there is E0432 and fails the build outright, so it could never ship — this
    // half only warns, so it did.
    #[cfg(unix)]
    use super::test_support::test_env;
    #[cfg(unix)]
    use crate::agent::Agent;
    use tempfile::tempdir;

    /// `100_000_000_000_000` secs is inside the measured live panic band:
    /// `Duration::from_std`'s own guard only rejects values adjacent to
    /// `u64::MAX`, but feeding this unclamped value into `Utc::now() - ttl`
    /// panics inside chrono's `checked_sub_signed(...).expect(...)`. A clamp
    /// that only special-cased `u64::MAX` would let this value straight
    /// through — that split (one safe, one panicking, at opposite ends of the
    /// u64 range) is exactly the trap this test pins against.
    #[test]
    fn parse_guide_idle_ttl_clamps_a_value_from_the_chrono_panic_band() {
        let ttl = parse_guide_idle_ttl("100000000000000").expect("a valid u64 must parse");
        assert!(
            ttl <= std::time::Duration::from_secs(MAX_GUIDE_TTL_SECS),
            "must be clamped to the 100-year ceiling, got {ttl:?}"
        );

        // Prove it end-to-end: feed the clamped value through the exact chrono
        // subtraction `expire_idle` performs on every anonymous-tier `tick()`.
        // An unclamped value here panics; a clamped one does not, and correctly
        // reports nothing expired for a stamp inserted moments ago.
        let mut ledger = crate::tools::guide_ledger::GuideLedger::anonymous(Some(ttl));
        ledger.insert("librarian".to_string());
        assert_eq!(
            ledger.tick(),
            0,
            "a fresh stamp must not expire under a 100-year TTL"
        );
    }

    #[tokio::test]
    async fn server_registers_all_tools() {
        let (_dir, server) = make_server().await;
        // `peer` is opt-in (see peer_enabled_at_runtime) and not registered by
        // `make_server()`'s default env, on any platform.
        let expected_tools = vec![
            "read_file",
            "tree",
            "grep",
            "create_file",
            "edit_file",
            "run_command",
            "onboarding",
            "approve_write",
            "symbols",
            "references",
            "call_graph",
            "edit_code",
            "symbol_at",
            "memory",
            "semantic_search",
            "index",
            "workspace",
            "library",
            "get_guide",
        ];
        let core_count = server
            .tools
            .iter()
            .filter(|t| !is_librarian_tool(t.name()))
            .count();
        assert_eq!(
            core_count,
            expected_tools.len(),
            "core tool count mismatch: expected {}, got {}\nregistered: {:?}",
            expected_tools.len(),
            core_count,
            server.tools.iter().map(|t| t.name()).collect::<Vec<_>>()
        );
        for name in &expected_tools {
            assert!(
                server.find_tool(name).is_some(),
                "tool '{}' not found in server",
                name
            );
        }
    }

    #[tokio::test]
    async fn server_tool_count_is_l3_target() {
        let (_dir, server) = make_server().await;
        let core_count = server
            .tools
            .iter()
            .filter(|t| !is_librarian_tool(t.name()))
            .count();
        // `peer` is opt-in (see peer_enabled_at_runtime) and not registered by
        // `make_server()`'s default env, so the L3 target is 19 core tools
        // regardless of platform. Was 21 until `read_markdown` was folded into
        // `read_file` (heading-addressed by default on markdown paths), then 20
        // until `edit_markdown` was folded into `edit_file` (Task 8) the same way.
        let expected = 19;
        assert_eq!(
            core_count,
            expected,
            "L3 target is {expected} core tools; got {}: {:?}",
            core_count,
            server.tools.iter().map(|t| t.name()).collect::<Vec<_>>()
        );
    }

    /// Regression for the near-zero-adoption finding (2 calls across every
    /// `.codescout/usage.db` on the machine, one an error from a wrong action
    /// guess): `peer` must be opt-in, not opt-out, so its schema and description
    /// stop reaching every session by default.
    #[cfg(unix)]
    #[tokio::test]
    async fn peer_tool_absent_by_default() {
        let (_dir, server) = make_server().await;
        assert!(
            server.find_tool("peer").is_none(),
            "peer must not be registered without an explicit opt-in"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn peer_tool_present_when_env_enabled() {
        let dir = tempdir().unwrap();
        let codescout_dir = dir.path().join(".codescout");
        std::fs::create_dir_all(&codescout_dir).unwrap();
        std::fs::write(codescout_dir.join("librarian-workspace.toml"), "").unwrap();
        let env = ServerEnv {
            peer_enabled: Some("1".to_string()),
            ..test_env(dir.path())
        };
        let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
        assert!(
            server.find_tool("peer").is_some(),
            "CODESCOUT_PEER_ENABLED=1 must register peer"
        );
    }

    /// The mode is resolved at the edge (`ServerEnv`) and reaches the security config every
    /// tool call reads. Asserted at that read, not at the field: a stamp that never reached
    /// `security_config` would pass a field check and gate nothing.
    #[tokio::test]
    async fn from_parts_with_env_stamps_the_guard_mode_on_the_security_config() {
        use crate::util::path_security::GuardMode;
        assert_eq!(ServerEnv::default().guard_mode, GuardMode::Strict);
        for mode in [GuardMode::Permissive, GuardMode::Strict] {
            let dir = tempdir().unwrap();
            let codescout_dir = dir.path().join(".codescout");
            std::fs::create_dir_all(&codescout_dir).unwrap();
            std::fs::write(codescout_dir.join("librarian-workspace.toml"), "").unwrap();
            let env = ServerEnv {
                guard_mode: mode,
                ..test_env(dir.path())
            };
            let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
            let lsp = LspManager::new_arc();
            let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
            assert_eq!(server.agent.security_config().await.guard_mode, mode);
            assert_eq!(
                server.agent.security_config_for(None).await.guard_mode,
                mode,
                "the pinned-call path stamps it too"
            );
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn peer_tool_present_when_project_toml_enables_it() {
        let dir = tempdir().unwrap();
        let codescout_dir = dir.path().join(".codescout");
        std::fs::create_dir_all(&codescout_dir).unwrap();
        std::fs::write(codescout_dir.join("librarian-workspace.toml"), "").unwrap();
        std::fs::write(
            codescout_dir.join("project.toml"),
            "[project]\nname = \"proj\"\n\n[peer]\nenabled = true\n",
        )
        .unwrap();
        let env = test_env(dir.path());
        let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
        assert!(
            server.find_tool("peer").is_some(),
            "[peer] enabled = true in project.toml must register peer"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn peer_tool_env_var_off_overrides_project_toml_on() {
        let dir = tempdir().unwrap();
        let codescout_dir = dir.path().join(".codescout");
        std::fs::create_dir_all(&codescout_dir).unwrap();
        std::fs::write(codescout_dir.join("librarian-workspace.toml"), "").unwrap();
        std::fs::write(
            codescout_dir.join("project.toml"),
            "[project]\nname = \"proj\"\n\n[peer]\nenabled = true\n",
        )
        .unwrap();
        let env = ServerEnv {
            peer_enabled: Some("0".to_string()),
            ..test_env(dir.path())
        };
        let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
        assert!(
            server.find_tool("peer").is_none(),
            "CODESCOUT_PEER_ENABLED=0 must override [peer] enabled = true in project.toml"
        );
    }

    /// Gated to match the function under test. `peer_enabled_at_runtime` is
    /// `#[cfg(unix)]` — peer delegation uses Unix domain sockets — so on a Windows
    /// target an ungated `use super::…` here resolves to an item that was configured
    /// out. That is E0432, a hard compile failure of the whole test binary rather
    /// than a skipped test, and the host `cargo clippy` / `cargo test` cannot see it
    /// because the cfg erases the arm they compile.
    #[cfg(unix)]
    mod peer_enabled_at_runtime_tests {
        use super::peer_enabled_at_runtime;

        #[test]
        fn defaults_to_disabled_with_no_env_no_config() {
            assert!(!peer_enabled_at_runtime(None, None));
        }

        #[test]
        fn env_var_1_enables_regardless_of_project() {
            assert!(peer_enabled_at_runtime(Some("1"), None));
            assert!(peer_enabled_at_runtime(Some("true"), None));
            assert!(peer_enabled_at_runtime(Some("ON"), None));
        }

        #[test]
        fn env_var_0_disables_regardless_of_project() {
            assert!(!peer_enabled_at_runtime(Some("0"), None));
            assert!(!peer_enabled_at_runtime(Some("false"), None));
            assert!(!peer_enabled_at_runtime(Some("OFF"), None));
        }

        #[test]
        fn unrecognised_env_value_falls_through_to_default() {
            assert!(!peer_enabled_at_runtime(Some("banana"), None));
        }

        #[test]
        fn project_toml_enabled_true_wins_over_default() {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
            std::fs::write(
                dir.path().join(".codescout").join("project.toml"),
                "[peer]\nenabled = true\n",
            )
            .unwrap();
            assert!(peer_enabled_at_runtime(
                None,
                Some(dir.path().to_str().unwrap())
            ));
        }

        #[test]
        fn missing_project_toml_is_disabled() {
            let dir = tempfile::tempdir().unwrap();
            assert!(!peer_enabled_at_runtime(
                None,
                Some(dir.path().to_str().unwrap())
            ));
        }
    }

    /// One cap per tool, declared by the tool. Replaces the name-prefix list
    /// `is_librarian_tool`, which `artifact → doc` would have silently emptied:
    /// `doc` matches none of its prefixes, so the 300 cap would have applied and
    /// the test would have failed for the wrong reason — or, had the list been
    /// widened by reflex, passed for none. Characters, not bytes: the same unit
    /// `TOOL_SURFACE_CHAR_BUDGET` uses, for the same em-dash reason.
    #[tokio::test]
    async fn every_tool_description_is_under_its_cap() {
        let (_dir, server) = make_server().await;
        let over: Vec<String> = server
            .tools
            .iter()
            .filter(|t| t.description().chars().count() > t.description_cap())
            .map(|t| {
                format!(
                    "{} is {} chars, cap {}",
                    t.name(),
                    t.description().chars().count(),
                    t.description_cap()
                )
            })
            .collect();
        assert!(
            over.is_empty(),
            "descriptions over their cap:\n  {}",
            over.join("\n  ")
        );
    }

    /// The raised cap is a property of multi-action dispatchers, not a convenience.
    /// Pin the set so a third tool cannot raise its own cap without appearing here.
    ///
    /// `doc` and `librarian` are registered in every build, so the same two tools are expected
    /// in every lane.
    #[tokio::test]
    async fn only_the_two_dispatchers_raise_the_description_cap() {
        let (_dir, server) = make_server().await;
        let mut raised: Vec<&str> = server
            .tools
            .iter()
            .filter(|t| t.description_cap() > 300)
            .map(|t| t.name())
            .collect();
        raised.sort();
        assert_eq!(raised, vec!["doc", "librarian"]);
    }

    /// Name-prefix classifier for the librarian tool family (`doc`,
    /// `librarian`, `tracker_design`,
    /// `workspace_state_at`, ...), used only to size the "core"
    /// (non-librarian) tool surface in `server_registers_all_tools` and
    /// `server_tool_count_is_l3_target`. NOT used for the description-cap
    /// exemption anymore — see `Tool::description_cap` for that, which a
    /// tool rename (e.g. `artifact` → `doc`) cannot silently orphan the way
    /// this prefix list can. This helper is scoped to the two tool-count
    /// tests below and is expected to be retired alongside them; Task 4 of
    /// the tool-surface-collapse plan already folded the `artifact_*` family
    /// into `doc` (`artifact` itself no longer exists).
    fn is_librarian_tool(name: &str) -> bool {
        name.starts_with("artifact_")
            || name.starts_with("librarian_")
            || name.starts_with("tracker_")
            || name == "workspace_state_at"
            || name == "tracker_design"
            || name == "doc"
            || name == "librarian"
    }

    /// Which contract a tool's `description()` makes about its `action` enum.
    ///
    /// **Declared, never inferred** — the same rule `entry_prefix` follows, for the same
    /// reason. The bug that prompted this gate proposed sniffing for an "enumeration
    /// marker" (`Actions:`, `action='…'`, a `/`-joined run) to decide which descriptions
    /// promise an inventory. That is a parser over a namespace with no escape —
    /// `CLAUDE.md` § *Parsers Over a Namespace*, this corpus's largest defect class at 27
    /// instances — and it fails in BOTH directions: a description mentioning "Actions:"
    /// in passing is conscripted into a promise it never made, and one that enumerates
    /// without the marker is silently exempted. Neither errors; both return a smaller
    /// number that looks like an answer.
    ///
    /// A tool declared in NEITHER arm fails the gate, so adding a tool with an `action`
    /// enum forces the decision rather than defaulting to unguarded. That is also what
    /// makes this survive the tool-surface collapse: renamed or merged tools arrive
    /// undeclared and stop the build, instead of silently leaving the surface unguarded.
    enum ActionContract {
        /// The description IS an inventory: it names every value in the enum.
        Inventory,
        /// The description is thematic — it says what the tool is for and deliberately
        /// does not enumerate. Guarded in the opposite direction; see the test.
        Thematic,
    }

    /// The declared contract for every tool whose schema carries an `action` enum.
    ///
    /// Returning `None` is what makes an unclassified tool a failure rather than a pass.
    fn action_contract(tool: &str) -> Option<ActionContract> {
        Some(match tool {
            "workspace" | "library" | "edit_code" | "index" | "memory" | "doc" | "librarian" => {
                ActionContract::Inventory
            }
            // `edit_file` (5 markdown actions, folded in from `edit_markdown`) describes
            // by theme on purpose: an inventory would not fit the surface budget, and the
            // client already receives the `action` enum itself in the schema. The
            // thematic arm is an escape hatch, so the test asserts against it in the
            // opposite direction rather than treating it as an exemption. `doc` used to
            // sit here too (Task 6 folded `artifact_refresh` in as `gather` /
            // `list_stale` and rewrote the description to name all 17 actions, which
            // moved it to Inventory — an enumerating description under a Thematic
            // contract fails the gate by design).
            "edit_file" => ActionContract::Thematic,
            _ => return None,
        })
    }

    /// Does `haystack` name `token` as a standalone word?
    ///
    /// Plain substring matching is wrong here and the counter-example is LIVE, not
    /// hypothetical: `doc`'s action enum includes `list_stale`, so a
    /// substring test for a `list` action would be satisfied by `list_stale`, and the
    /// gate would certify an inventory that never named it. The reference probe in the
    /// bug report used Python's `in` and inherits exactly this hole.
    ///
    /// Case-SENSITIVE for the mirror reason: `edit_file`'s description opens "Edit a
    /// file", where `Edit` is the English verb and not the `edit` action.
    /// Folding case would let ordinary prose discharge an inventory's obligation.
    fn names_action(haystack: &str, token: &str) -> bool {
        let is_word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        haystack.match_indices(token).any(|(i, _)| {
            haystack[..i]
                .chars()
                .next_back()
                .is_none_or(|c| !is_word(c))
                && haystack[i + token.len()..]
                    .chars()
                    .next()
                    .is_none_or(|c| !is_word(c))
        })
    }

    /// A tool's `description()` must not under-report its own `action` enum.
    ///
    /// The failure this catches is silent by construction: adding a variant to an
    /// `action` enum compiles, dispatches, is covered by its own tests and ships, while
    /// the description — a hand-written string literal in a different method of the same
    /// `impl` — keeps naming the old set. Nothing in the language relates the two.
    ///
    /// Observer and reader, per `CLAUDE.md` § *Observer Blindness*: the party who
    /// structurally cannot see the drift is the enum's author, because the description is
    /// not in their diff and the compiler is silent about it; the party who acts on it is
    /// every agent reading `tools/list` before its first call, which learns an inventory
    /// short by one and never calls the missing action. "Review more carefully" is the
    /// wrong instrument — this is the check that runs when nobody is worried.
    ///
    /// **This gate has one site but several members, so verify it per MEMBER**
    /// (`CLAUDE.md` § *Testing Discipline*): revert each description independently, and
    /// do not credit a single kill to the rest.
    ///
    /// Measured at HEAD `7d2b3ee7`: two members failed — `index` omitted `verify`
    /// (17 calls in `usage.db`) and `memory` omitted `refresh_anchors` (35 calls). Both
    /// descriptions are fixed in the same commit that adds this test.
    ///
    /// A declared tool that is absent from `server.tools` must not be a failure, so the
    /// population is derived from `server.tools` rather than from `action_contract`'s arms.
    ///
    /// **Extended 2026-09-26 to also check `long_docs()`**, not just `description()` —
    /// the archived `memory` fix above patched only the short description, leaving
    /// `long_docs()` (read on demand via the tool-guide resource) with no test of its own.
    /// Checked only for tools declaring `ActionContract::Inventory` and only when
    /// `long_docs()` is `Some`; `memory` is currently the only member (`edit_file` has
    /// `long_docs()` but is `Thematic`). Verified red: mangling one action name in
    /// `memory`'s `long_docs()` failed this test naming exactly that action, then passed
    /// again on revert.
    ///
    /// docs/issues/archive/2026-09-02-index-description-omits-the-verify-action.md
    /// docs/issues/archive/2026-09-02-memory-description-omits-the-refresh-anchors-action.md
    /// docs/issues/archive/2026-09-24-residual-memory-tool-doc-gate-reads-long-docs.md
    #[tokio::test]
    async fn tool_descriptions_name_every_action_they_claim_to_enumerate() {
        let (_dir, server) = make_server().await;
        let mut undeclared: Vec<String> = Vec::new();
        let mut under_reported: Vec<String> = Vec::new();
        let mut under_reported_long_docs: Vec<String> = Vec::new();
        let mut thematic_but_complete: Vec<String> = Vec::new();

        for t in &server.tools {
            let schema = t.input_schema();
            let Some(actions) = schema
                .get("properties")
                .and_then(|p| p.get("action"))
                .and_then(|a| a.get("enum"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            let actions: Vec<&str> = actions.iter().filter_map(Value::as_str).collect();
            if actions.is_empty() {
                continue;
            }

            let d = t.description();
            let missing: Vec<&str> = actions
                .iter()
                .copied()
                .filter(|a| !names_action(d, a))
                .collect();
            let missing_long_docs: Vec<&str> = match t.long_docs() {
                Some(long) => actions
                    .iter()
                    .copied()
                    .filter(|a| !names_action(long, a))
                    .collect(),
                None => Vec::new(),
            };

            match action_contract(t.name()) {
                None => undeclared.push(format!("{} (enum: {})", t.name(), actions.join(", "))),
                Some(ActionContract::Inventory) => {
                    if !missing.is_empty() {
                        under_reported.push(format!(
                            "{} omits {:?} of {}",
                            t.name(),
                            missing,
                            actions.len()
                        ));
                    }
                    if !missing_long_docs.is_empty() {
                        under_reported_long_docs.push(format!(
                            "{} long_docs() omits {:?} of {}",
                            t.name(),
                            missing_long_docs,
                            actions.len()
                        ));
                    }
                }
                // The thematic arm is guarded in the OPPOSITE direction. An
                // `Inventory`-style assertion is monotone under widening the
                // description, so it can never fire on an over-broad exemption; without
                // this, `Thematic` would be a list that only ever grows and silences.
                // A thematic description that has grown to name every action IS an
                // inventory and must be declared one.
                Some(ActionContract::Thematic) if missing.is_empty() => {
                    thematic_but_complete.push(format!("{} names all {}", t.name(), actions.len()))
                }
                Some(_) => {}
            }
        }

        assert!(
            undeclared.is_empty(),
            "these tools declare an `action` enum but no contract in `action_contract`: {}.\n\
             Add each to the `Inventory` arm (its description names every action) or the \
             `Thematic` arm (it describes by theme and does not enumerate). Unclassified \
             is a failure on purpose — the decision is the point.",
            undeclared.join("; ")
        );
        assert!(
            under_reported.is_empty(),
            "these descriptions promise an inventory of their `action` enum and are short: \
             {}.\n\
             An agent reads the description before its first call, so an omitted action is \
             one it never learns exists. Add the missing action(s) to the description, or \
             re-declare the tool `Thematic` in `action_contract` if it no longer \
             enumerates. Mind `TOOL_SURFACE_CHAR_BUDGET`.",
            under_reported.join("; ")
        );
        assert!(
            under_reported_long_docs.is_empty(),
            "these tools' long_docs() promise an inventory of their `action` enum (same \
             `Inventory` contract as the short description) and omit one or more actions: \
             {}.\n\
             long_docs() is the fuller reference an agent reads on demand via the \
             tool-guide resource — it must not describe a NARROWER surface than the short \
             description already promised. Add the missing action(s) to long_docs(), or \
             stop using the `action=\"...\"` enumeration style there if it is meant to stay \
             thematic (only the short description's contract is declared in \
             `action_contract`; long_docs() is checked only when present, for whichever \
             tools declare `Inventory`).",
            under_reported_long_docs.join("; ")
        );
        assert!(
            thematic_but_complete.is_empty(),
            "these tools are declared `Thematic` but their descriptions now name every \
             action: {}.\n\
             That is an inventory. Move them to the `Inventory` arm so the gate holds them \
             to it from here on.",
            thematic_but_complete.join("; ")
        );
    }

    #[tokio::test]
    async fn tool_descriptions_report_lengths() {
        // Companion to `every_tool_description_is_under_its_cap` — no assertions,
        // just prints each tool's description length sorted descending. Run
        // with `cargo test --lib tool_descriptions_report_lengths -- --nocapture`
        // to audit how close each tool is to its cap. Useful when adding new
        // tools or trimming overgrown descriptions; do NOT delete this even
        // though it has no assertions — its purpose is observability.
        let (_dir, server) = make_server().await;
        let mut lengths: Vec<(String, usize, usize)> = server
            .tools
            .iter()
            .map(|t| {
                (
                    t.name().to_string(),
                    t.description().chars().count(),
                    t.description_cap(),
                )
            })
            .collect();
        lengths.sort_by_key(|b| std::cmp::Reverse(b.1));
        println!("\n  len  cap  tool");
        println!("  ---  ---  ---------------------------------------------");
        for (name, len, cap) in &lengths {
            let flag = if *len > cap.saturating_sub(30) {
                "  ⚠ near cap"
            } else {
                ""
            };
            println!("  {len:>3}  {cap:>3}  {name:<45}{flag}");
        }
    }

    // ---------- Registry-wide schema honesty gates (Task 3) ----------

    /// Every advertised TOP-LEVEL property carries a description. A param with type and
    /// default only is one the model cannot choose to use. Measured 2026-09-02: 12 such
    /// params across 7 tools; this test listed them and each was described in the same
    /// change. Scope: walks `properties` at the schema root only — nested item schemas
    /// (e.g. `edit_file.edits.items.properties.*`, `doc.augment.properties.*`) are
    /// invisible to it and are not asserted here.
    ///
    /// Also asserts `required ⊆ properties`, registry-wide, no hand-list: deleting
    /// `path_requiring_tools_never_name_path_or_an_alias_in_required` (correct, post-collapse
    /// `required: ["path"]` is honest) left its residue uncovered — `required: ["file_path"]`
    /// (a key no caller can discover, since `path_requiring_tools_never_name_path_or_an_alias_
    /// in_required` is exactly the check that used to catch this) would red nothing. This
    /// loop already walks every tool's top-level schema for the description check above, so
    /// the subset check rides the same iteration rather than adding a second one.
    #[tokio::test]
    async fn every_property_has_a_description() {
        let (_dir, server) = make_server().await;
        let mut blank = Vec::new();
        let mut required_not_advertised = Vec::new();
        for t in &server.tools {
            let schema = t.input_schema();
            let Some(props) = schema.get("properties").and_then(|p| p.as_object()) else {
                continue;
            };
            for (name, def) in props {
                let has = def
                    .get("description")
                    .and_then(|d| d.as_str())
                    .is_some_and(|d| !d.trim().is_empty());
                if !has {
                    blank.push(format!("{}.{}", t.name(), name));
                }
            }
            if let Some(required) = schema.get("required").and_then(|r| r.as_array()) {
                for key in required {
                    if let Some(key) = key.as_str() {
                        if !props.contains_key(key) {
                            required_not_advertised.push(format!(
                                "{}: required names {key:?}, not in properties",
                                t.name()
                            ));
                        }
                    }
                }
            }
        }
        assert!(
            blank.is_empty(),
            "params with no description:\n  {}",
            blank.join("\n  ")
        );
        assert!(
            required_not_advertised.is_empty(),
            "a key in `required` a caller cannot discover (not in `properties`):\n  {}",
            required_not_advertised.join("\n  ")
        );
    }

    /// `doc` says which action a param serves through a `<action>[/<action>]:` prefix, or
    /// `all:`. The honesty direction is already tested (labelled ⇒ honoured, in
    /// `artifact.rs`); this is completeness: every param carries a well-formed label and
    /// every action has at least one param labelled for it. Measured 2026-09-02 before the
    /// rewrite: `delete` had zero and four params had no label at all.
    #[tokio::test]
    async fn every_doc_param_is_labelled_and_every_action_has_a_param() {
        let (_dir, server) = make_server().await;
        let doc = server.find_tool("doc").expect("doc is registered");
        let schema = doc.input_schema();
        let props = schema["properties"].as_object().unwrap();
        let actions: Vec<String> = props["action"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let mut unlabelled = Vec::new();
        let mut covered: std::collections::HashSet<String> = Default::default();
        for (name, def) in props {
            if name == "action" {
                continue;
            }
            let desc = def["description"].as_str().unwrap_or("");
            let label = desc.split(':').next().unwrap_or("");
            let tokens: Vec<&str> = label.split('/').map(str::trim).collect();
            let well_formed = !label.is_empty()
                && !label.contains(' ')
                && tokens
                    .iter()
                    .all(|t| *t == "all" || actions.iter().any(|a| a == t));
            if !well_formed {
                unlabelled.push(format!("{name}: {label:?}"));
                continue;
            }
            for t in tokens {
                if t == "all" {
                    covered.extend(actions.iter().cloned());
                } else {
                    covered.insert(t.to_string());
                }
            }
        }
        let uncovered: Vec<&String> = actions.iter().filter(|a| !covered.contains(*a)).collect();
        assert!(
            unlabelled.is_empty() && uncovered.is_empty(),
            "unlabelled params: {unlabelled:?}\nactions with no labelled param: {uncovered:?}"
        );
    }

    /// The tools whose `call()` reaches `require_path_param` with `path` (or an alias)
    /// genuinely required. Declared once, consumed by
    /// `no_tool_schema_declares_a_top_level_combinator` below (the non-vacuity check
    /// that the defect's tool class is actually in the registry).
    const TOOLS_REQUIRING_PATH_VIA_ALIASES: &[&str] = &[
        "read_file",
        "create_file",
        "edit_file",
        "edit_code",
        "call_graph",
        "references",
        "symbol_at",
    ];

    /// The population for the shrink-guard coverage gate below: a property name
    /// that, at the TOP LEVEL of a tool's input schema, means the caller hands
    /// this tool content to write.
    ///
    /// Derived from the registry rather than from a grep over write primitives,
    /// and the difference is measured. Deriving it as "source files that read
    /// existing content and then write over it" (`read_to_string` plus one of
    /// `atomic_write`/`fs::write`/`write_lines`) selected 70 files under `src/`,
    /// 66 of which would have needed an exemption — a list nobody reads, which
    /// registers as coverage while checking nothing. That predicate also MISSED
    /// `create_file`, which overwrites without reading and so matches neither half
    /// of its conjunction. Schema-derived, the population is 5 of 21 tools.
    const CONTENT_PROPS: &[&str] = &["body", "content", "new_string"];

    /// Tool name -> a source path that must contain a `shrink_guard::check` call.
    ///
    /// The mapping is declared, but every entry is VERIFIED against the filesystem
    /// by `every_guarded_call_site_still_holds_its_guard`, so a path that rots or a
    /// guard that is deleted reds here instead of decaying into a list of claims
    /// nobody rechecks.
    const GUARDED: &[(&str, &str)] = &[
        ("doc", "src/librarian/tools/update.rs"),
        ("edit_file", "src/tools/markdown/edit_markdown.rs"),
        ("memory", "src/memory/mod.rs"),
        ("edit_code", "src/tools/symbol/edit_code.rs"),
        ("create_file", "src/tools/create_file.rs"),
    ];

    /// A content-bearing tool that deliberately runs no shrink guard, with the
    /// reason. Same shape as `tests/feature_lanes.rs`'s `EXEMPT` and for the same
    /// purpose: an escape hatch that must state its own justification, so the
    /// silent option is the one removed.
    const EXEMPT: &[(&str, &str)] = &[];

    fn shrink_gate_repo_root() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
    }

    /// Every registered tool that accepts caller-supplied content, by name.
    fn content_bearing_tools(server: &CodeScoutServer) -> Vec<String> {
        server
            .tools
            .iter()
            .filter(|t| {
                let schema = t.input_schema();
                CONTENT_PROPS
                    .iter()
                    .any(|p| schema.get("properties").and_then(|o| o.get(*p)).is_some())
            })
            .map(|t| t.name().to_string())
            .collect()
    }

    /// The class gate for the shrink-guard bug (docs/issues/, 2026-09-10, "the
    /// shrink guard covers three prose write paths and not the code one").
    ///
    /// `shrink_guard::check` was wired to three of four destructive-write surfaces
    /// for months. A fourth call site closes that instance; this closes the class,
    /// which is what the bug file asked for and what the guard module's own header
    /// argues for when it records that "three copies is how the gap below
    /// survived". A fifth content-bearing tool now reds here unless it is guarded
    /// or given a reason.
    ///
    /// CEILING, stated because a reader would otherwise credit this with more than
    /// it proves: it establishes that each surface's module CONTAINS a guard call,
    /// not that the call runs on the right operands or is even reachable. A guard
    /// handed the whole file instead of the replaced range satisfies this test.
    /// The runtime class gate below exercises every registered content writer;
    /// edit_code's fixture measures a small symbol surrounded by many siblings.
    /// Per-surface tests separately discriminate byte-only and line-only reductions.
    #[tokio::test]
    async fn every_content_bearing_tool_is_shrink_guarded_or_has_a_reason() {
        let (_dir, server) = make_server().await;
        let population = content_bearing_tools(&server);

        let guarded: std::collections::BTreeSet<&str> = GUARDED.iter().map(|(t, _)| *t).collect();
        let exempt: std::collections::BTreeSet<&str> = EXEMPT.iter().map(|(t, _)| *t).collect();

        let uncovered: Vec<&String> = population
            .iter()
            .filter(|t| !guarded.contains(t.as_str()) && !exempt.contains(t.as_str()))
            .collect();

        assert!(
            uncovered.is_empty(),
            "these tools accept caller-supplied content and write it, but run no shrink \
             guard and are not exempt: {uncovered:?}\n\n\
             Pick one:\n  \
             - call `crate::util::shrink_guard::check(old, new)` on the content being \
             REPLACED — not the whole file, which is monotone under this defect for any \
             region that is a small fraction of it — and add the tool to GUARDED with its \
             call-site path, or\n  \
             - add it to EXEMPT with the reason it cannot be guarded.\n\n\
             Silently leaving it unguarded is the option this test removes: `edit_code` was \
             unguarded while being the surface Iron Law 2 MANDATES for structural edits, and \
             it returned `status: \"ok\"` on a write that deleted 27 lines."
        );
    }

    /// `GUARDED` is a list of claims about other files. Unchecked it decays the way
    /// every hand-maintained citation list decays — and it would decay into looking
    /// like coverage, because the gate above reads only the tool NAMES.
    #[test]
    fn every_guarded_call_site_still_holds_its_guard() {
        for (tool, path) in GUARDED {
            let full = shrink_gate_repo_root().join(path);
            let src = std::fs::read_to_string(&full)
                .unwrap_or_else(|e| panic!("GUARDED names {path} for `{tool}`, unreadable: {e}"));
            assert!(
                src.contains("shrink_guard::check"),
                "GUARDED claims `{tool}` is guarded at {path}, but that file contains no \
                 `shrink_guard::check` call. Either the guard was removed — in which case that \
                 surface silently accepts arbitrary deletion again — or the call moved and \
                 this entry needs repointing."
            );
        }
    }

    /// Inventory plus runtime evidence: every registered content writer needs a
    /// fixture that refuses a shrink, permits a proportionate edit, and allows an
    /// explicitly forced reduction. Future tools cannot inherit a textual claim.
    #[tokio::test]
    async fn every_content_bearing_tool_runs_its_shrink_guard_before_writing() {
        use crate::lsp::{MockLspClient, MockLspProvider, SymbolInfo, SymbolKind};
        use serde_json::json;

        let (dir, server) = make_server().await;
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let mut ctx = crate::server::test_support::shared_ctx(&server);
        let original = format!("# Probe\n\n{}", "original line\n".repeat(40));
        let target = format!(
            "fn target() {{\n{}    42\n}}",
            "    let original_value = compute_a_long_intermediate_value();\n".repeat(6)
        );
        let rust_path = root.join("runtime.rs");
        let siblings = (0..80)
            .map(|i| format!("fn sibling_{i}() {{}}\n"))
            .collect::<String>();
        std::fs::write(&rust_path, format!("{siblings}{target}\n")).unwrap();
        ctx.lsp = MockLspProvider::with_client(MockLspClient::new().with_symbols(
            rust_path.clone(),
            vec![SymbolInfo {
                name: "target".into(),
                name_path: "target".into(),
                kind: SymbolKind::Function,
                file: rust_path.clone(),
                start_line: 80,
                end_line: 88,
                start_col: 0,
                children: vec![],
                range_start_line: None,
                detail: None,
            }],
        ));

        let population = content_bearing_tools(&server);
        assert!(
            population.len() >= 5,
            "a truncated registry makes the runtime walk vacuous"
        );
        for name in population {
            let tool = server.find_tool(&name).unwrap();
            let (input, proportionate, backing_path) = match name.as_str() {
                "create_file" => {
                    let path = root.join("runtime.txt");
                    std::fs::write(&path, &original).unwrap();
                    (
                        json!({"path":"runtime.txt","content":"tiny","overwrite":true}),
                        json!({"path":"runtime.txt","content":original.replace("original", "modified"),"overwrite":true}),
                        Some(path),
                    )
                }
                "edit_file" => {
                    let path = root.join("runtime.md");
                    std::fs::write(&path, &original).unwrap();
                    (
                        json!({"path":"runtime.md","heading":"# Probe","action":"replace","body":"tiny"}),
                        json!({"path":"runtime.md","heading":"# Probe","action":"replace","body":"modified line\n".repeat(40)}),
                        Some(path),
                    )
                }
                "edit_code" => (
                    json!({"path":"runtime.rs","symbol":"target","action":"replace","body":"fn target() {\n    42\n}"}),
                    json!({"path":"runtime.rs","symbol":"target","action":"replace","body":target.replace("original", "modified")}),
                    Some(rust_path.clone()),
                ),
                "memory" => {
                    tool.call(json!({"action":"write","topic":"runtime-probe","private":true,"content":original}), &ctx).await.unwrap();
                    (
                        json!({"action":"write","topic":"runtime-probe","private":true,"content":"tiny"}),
                        json!({"action":"write","topic":"runtime-probe","private":true,"content":original.replace("original", "modified")}),
                        None,
                    )
                }
                "doc" => {
                    let seeded = tool
                        .call(
                            json!({
                                "action":"create","kind":"spec","title":"Runtime probe",
                                "rel_path":"docs/runtime-probe.md","body":original
                            }),
                            &ctx,
                        )
                        .await
                        .unwrap();
                    let id = seeded["id"].as_str().expect("creation must return an id");
                    (
                        json!({"action":"update","id":id,"patch":{"body":"tiny"}}),
                        json!({"action":"update","id":id,"patch":{"body":original.replace("original", "modified")}}),
                        Some(root.join("docs/runtime-probe.md")),
                    )
                }
                _ => panic!("content-bearing tool {name} has no runtime shrink fixture"),
            };
            let read_current = || async {
                if let Some(path) = &backing_path {
                    std::fs::read_to_string(path).unwrap()
                } else {
                    let read = tool
                        .call(
                            json!({"action":"read","topic":"runtime-probe","private":true}),
                            &ctx,
                        )
                        .await
                        .unwrap();
                    read["content"].as_str().unwrap().to_string()
                }
            };
            let before = read_current().await;
            for force in [None, Some(false)] {
                let mut refused = input.clone();
                if let Some(force) = force {
                    refused["force"] = json!(force);
                }
                let err = tool
                    .call(refused, &ctx)
                    .await
                    .expect_err("shrink must be refused before writing")
                    .to_string();
                assert!(err.contains("shrink"), "{name}: wrong refusal: {err}");
                if name == "edit_code" {
                    assert!(
                        err.contains("9 → 3 lines"),
                        "{name}: guard measured the file instead of the symbol: {err}"
                    );
                }
                assert_eq!(
                    read_current().await,
                    before,
                    "{name}: refusal changed existing content"
                );
            }
            tool.call(proportionate, &ctx)
                .await
                .unwrap_or_else(|e| panic!("{name}: proportionate edit refused: {e}"));
            assert!(
                read_current().await.contains("modified"),
                "{name}: allow control did not write"
            );
            let mut forced = input;
            forced["force"] = json!(true);
            tool.call(forced, &ctx)
                .await
                .unwrap_or_else(|e| panic!("{name}: intentional reduction refused: {e}"));
            let after = read_current().await;
            assert!(
                after.contains(if name == "edit_code" {
                    "fn target() {\n    42\n}"
                } else {
                    "tiny"
                }),
                "{name}: forced write did not land"
            );
        }
    }

    /// The two gates above are worth their green only if their inputs are real. A
    /// renamed schema property, a registry change, or a typo in `CONTENT_PROPS`
    /// would empty the population and make both pass by finding nothing to check —
    /// vacuous green, the exact failure `the_guard_is_not_vacuous` in
    /// `tests/feature_lanes.rs` exists to prevent, reproduced one level up.
    ///
    /// The known answers are load-bearing, measured 2026-09-11: `edit_code` must be
    /// IN (it is the surface the bug was about), `create_file` must be IN (it is
    /// the fixture the previous grep-derived predicate missed, which is why that
    /// predicate was discarded), and `read_file` must be OUT (the control — it
    /// takes a path and writes nothing). Losing any one means the predicate has
    /// drifted into selecting on something other than caller-supplied content.
    #[tokio::test]
    async fn the_content_bearing_population_is_not_vacuous() {
        let (_dir, server) = make_server().await;
        let population = content_bearing_tools(&server);

        assert!(
            population.len() >= 4,
            "expected at least the four known content-bearing tools; got {population:?} — \
             CONTENT_PROPS or the tool registry has moved"
        );
        assert!(
            population.len() < server.tools.len(),
            "the predicate selected EVERY registered tool ({} of {}), so it discriminates nothing",
            population.len(),
            server.tools.len()
        );
        assert!(
            population.iter().any(|t| t == "edit_code"),
            "`edit_code` must be selected — it is the surface this gate exists for. got: \
             {population:?}"
        );
        assert!(
            population.iter().any(|t| t == "create_file"),
            "`create_file` must be selected — it is the known-answer fixture. A predicate that \
             misses it is the grep-derived one this gate replaced, which failed for exactly \
             that reason. got: {population:?}"
        );
        assert!(
            !population.iter().any(|t| t == "read_file"),
            "`read_file` is the control: it takes a path and writes nothing. Selecting it means \
             the predicate matches something other than caller-supplied content. got: \
             {population:?}"
        );
    }

    /// **Schema ACCEPTABILITY — the question the four schema-honesty gates could not ask.**
    ///
    /// The Anthropic Messages API rejects a tool whose `input_schema` carries `oneOf`,
    /// `allOf` or `anyOf` at the top level:
    ///
    /// ```text
    /// tools.N.custom.input_schema: input_schema does not support oneOf, allOf, or
    /// anyOf at the top level
    /// ```
    ///
    /// A client cannot forward one — the entire request 400s and the session dies — so
    /// Claude Code drops the offending tool instead. **That is why no server-side check
    /// could have caught this: the drop happens in the client, and the server is never
    /// consulted.** Seven tools shipped unreachable for eight days (2026-09-02 →
    /// 2026-09-10) behind four green schema gates, because every one of them asked
    /// whether a schema was *honest* and none asked whether it was *sendable*.
    ///
    /// The defect had no observer by construction, in both directions: on a sanitizing
    /// client (the one this was found on rewrites the construct into a synthesized
    /// `Input constraint:` description line) all seven tools are present and the bug
    /// cannot be reproduced, while on a forwarding client they are simply absent — with
    /// no error naming a cause, since a tool that was never advertised is
    /// indistinguishable from one that does not exist.
    ///
    /// Nested combinators are fine and deliberately unchecked — only the root object is
    /// restricted. Scoped to the whole registry rather than a hand-list, because the
    /// constraint belongs to the transport, not to any tool's semantics.
    #[tokio::test]
    async fn no_tool_schema_declares_a_top_level_combinator() {
        const FORBIDDEN: &[&str] = &["oneOf", "allOf", "anyOf"];
        let (_dir, server) = make_server().await;
        let mut offenders = Vec::new();
        for t in &server.tools {
            let schema = t.input_schema();
            for key in FORBIDDEN {
                if schema.get(*key).is_some() {
                    offenders.push(format!(
                        "{}: input_schema has top-level {key:?} — the Anthropic Messages \
                         API rejects it and the client drops the tool, so it goes \
                         unreachable with no server-side symptom. State the constraint at \
                         runtime instead (see require_path_param, src/fs/mod.rs); a \
                         combinator nested inside a property is fine.",
                        t.name()
                    ));
                }
            }
        }
        // Non-vacuity: an empty or truncated registry would satisfy the assertion below
        // by finding nothing. Pin that the sweep saw the tools this defect actually hit.
        assert!(
            server.tools.len() >= 15,
            "expected the full tool registry, saw {} — this sweep passes trivially over \
             an empty or truncated registry",
            server.tools.len()
        );
        for name in TOOLS_REQUIRING_PATH_VIA_ALIASES {
            assert!(
                server.tools.iter().any(|t| t.name() == *name),
                "{name} is absent from the registry this sweep walks, so the sweep says \
                 nothing about the tool class the defect hit"
            );
        }
        assert!(
            offenders.is_empty(),
            "these tools carry an API-illegal top-level schema combinator and will be \
             dropped client-side:\n  {}",
            offenders.join("\n  ")
        );
    }

    /// The one-line predicate `no_schema_property_declares_itself_an_alias` sweeps the
    /// registry with, extracted so the fixture test below can pin it directly against
    /// real strings rather than re-typing the registry sweep as a second copy of the
    /// loop — which would be an un-annotated fixture, not a control.
    fn description_declares_an_alias(d: &str) -> bool {
        d.starts_with("Alias for ") || d.contains("(alias of ")
    }

    /// No property may describe itself as an alias, because no property IS one any
    /// more — `Tool::param_aliases` holds the accept-set and the schema advertises
    /// exactly one name per concept. Reds if a collapsed alias is reintroduced as a
    /// property, which is the regression this collapse invites.
    ///
    /// Scoped to the TWO prose forms collapsed alias properties actually used, and no
    /// wider. `"Alias for path"` / `"Alias for body"` was the form the 26 properties of
    /// the 2026-09-10 batch carried (verified by `git log -p` over those four files);
    /// `"(alias of query)"` / `"(alias of symbol)"` was `symbols.rs`'s, collapsed
    /// 2026-09-11. The parenthetical arm was deliberately NOT matched until then,
    /// because it would have red against `symbols` — code that batch did not touch —
    /// rather than against a regression. `read_file`'s `offset`/`limit` say
    /// "Native-Read-style alias" and are still deliberately not matched: they are a
    /// second calling convention, not a rename, and remain advertised on purpose. So is
    /// `librarian.old_root`'s "Preferred alias of root", which carries no open paren.
    ///
    /// **Uncovered residue, named rather than silently left:** a schema-only alias
    /// resolved inside `call()` and never declared via `param_aliases()` reds nothing
    /// in this gate or anywhere else in this file. That was exactly `symbols.rs`'s
    /// shape and is now gone, but nothing stops the next one.
    #[tokio::test]
    async fn no_schema_property_declares_itself_an_alias() {
        let (_dir, server) = make_server().await;
        let mut offenders = Vec::new();
        for t in &server.tools {
            let schema = t.input_schema();
            let Some(props) = schema.get("properties").and_then(|p| p.as_object()) else {
                continue;
            };
            for (name, def) in props {
                let Some(d) = def.get("description").and_then(|v| v.as_str()) else {
                    continue;
                };
                if description_declares_an_alias(d) {
                    offenders.push(format!(
                        "{}.{name}: description declares an alias — move it to \
                         param_aliases() and delete the property",
                        t.name()
                    ));
                }
            }
        }
        assert!(
            server.tools.len() >= 15,
            "truncated registry: {} tools",
            server.tools.len()
        );
        assert!(offenders.is_empty(), "{}", offenders.join("\n  "));
    }

    /// Positive/negative control for `description_declares_an_alias`, using REAL
    /// strings rather than synthetic ones. Positives: the exact deleted
    /// `read_file.output_id` description (`git log -p -S '"output_id"' --
    /// src/tools/read_file.rs`) for the `"Alias for "` arm, and the exact deleted
    /// `symbols.name` description for the parenthetical arm. Negatives: `read_file`'s
    /// LIVE `limit` description and `librarian`'s LIVE `old_root` description — both
    /// contain the word "alias" and neither is this prose form, which is the
    /// discriminating case a blind `contains("alias")` would get wrong.
    #[test]
    fn description_declares_an_alias_matches_only_the_real_alias_prose() {
        assert!(description_declares_an_alias(
            "Alias for path — pass a returned @tool_*/@cmd_*/@file_* buffer handle here to read it back."
        ));
        assert!(description_declares_an_alias(
            "Substring or exact symbol name (alias of query)."
        ));
        assert!(!description_declares_an_alias(
            "Native-Read-style alias: line count from offset (end_line = offset + limit - 1). offset defaults to line 1 if omitted."
        ));
        assert!(!description_declares_an_alias(
            "For fix=rehome: absolute path of the repo's previous location (must not exist on disk). Alias of root — use this name; doctor hints and error text surface it."
        ));
    }

    /// Per-tool declared-alias-pair counts, restoring the SHAPE of the deleted
    /// `EXPECTED_ALIAS_COUNTS_BY_TOOL` (`68262001`) — which counted schema-property
    /// descriptions and correctly went to zero once the collapse deleted them — over
    /// the domain that replaced it: alias PAIRS declared via `param_aliases()`. A
    /// population floor (`checked >= 20` against a true population of 28) leaves 8
    /// pairs of slack, more than any single tool's entire alias set, so a member
    /// shrink (e.g. `edit_code`'s hand-written 5-pair array collapsed to the shared
    /// 3-pair `PATH_PARAM_ALIAS_MAP` "for consistency") reds nothing under it — a
    /// POPULATION assertion cannot verify a per-MEMBER claim. Counts derived directly
    /// from each tool's `param_aliases()` body this session, not transcribed from any
    /// plan or prior report: `edit_file`/`call_graph`/`references`/`create_file` each
    /// return the shared 3-pair `PATH_PARAM_ALIAS_MAP`; `edit_code` and `read_file`
    /// each carry an independent 5-pair array. `grep` and `symbol_at` were widened on
    /// 2026-09-10 (measured tool-surface fix batch): `grep` now carries its own
    /// 5-pair array (the shared 3-pair path family plus `("query","pattern")` and
    /// `("regex","pattern")`, previously a SILENT `require_str_param_or` repair inside
    /// `call()`); `symbol_at` now carries its own 4-pair array (the shared 3-pair path
    /// family plus `("column","col")`, a pure addition — `column` was never read
    /// anywhere in that file before). `doc` gained its FIRST `param_aliases()`
    /// override, a 2-pair array `("query","semantic")`/`("q","semantic")` — `find`'s
    /// search parameter is `semantic`, not `query`, and the mismatch previously
    /// no-op'd silently rather than erroring (verified live: `query="zzz-nonexistent"`
    /// returned unfiltered results with no warning). `symbols` gained one on 2026-09-11,
    /// and it was WIDENED to three pairs on 2026-09-12
    /// (`("query","name")`/`("symbol","name")`/`("name_path","name")`): it advertised FOUR
    /// name-ish properties for two concepts, then TWO, and now ONE. The last collapse is
    /// not cosmetic — while `symbol` remained a property, the key a caller reached for
    /// still selected the matching ALGORITHM (exact name-path vs substring), which is the
    /// shape `8b396343` removed for `is_name_path`. The mode now comes from the VALUE
    /// (`/` present) with a boolean `exact` as the two-way override. 4*3 + 2*5 + 1*5 +
    /// 1*4 + 1*2 + 1*3 = 36 until `edit_file` gained `("content", "body")` on 2026-09-12,
    /// which is the same rename `edit_code` already carries and makes the count 37 —
    /// row for row the table below, and entry for entry `EXPECTED_ALIAS_PAIRS`' 37.
    /// The rule is derivable rather than a vocabulary: a tool's text parameter is
    /// `body` when the tool also takes a contrasting sibling (`frontmatter` on
    /// `edit_file` and `doc`, `attributes` on `edit_code`), `content` otherwise
    /// (`create_file`, `memory`). `edit_file` was the one tool on the wrong side.
    ///
    /// This sentence read `= 37` until 2026-09-11, then `= 35`. `8b396343`'s own commit
    /// message reported its change as "35 -> 37" when the pre-collapse population was 33 over
    /// nine tools, and both numbers were transcribed here rather than derived. **Nothing
    /// caught it because no assertion reads this comment:**
    /// `every_declared_alias_pair_normalizes_to_its_own_canonical` compares
    /// `EXPECTED_ALIAS_PAIRS.len()` against the sum of the table below — both derived
    /// from the arrays — so the prose can hold any integer at all and the gate stays
    /// green. Pinning it would red on every rewording, which this repo declines; deriving
    /// it at the point of writing is the whole remedy available here.
    const EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL: &[(&str, usize)] = &[
        ("edit_file", 4),
        ("call_graph", 3),
        ("references", 3),
        ("symbol_at", 4),
        ("edit_code", 9),
        ("grep", 10),
        ("create_file", 3),
        ("read_file", 5),
        ("doc", 2),
        ("symbols", 3),
    ];

    /// The honesty gate, inverted. A name in `param_aliases()` must NOT also be a
    /// property: advertising it re-creates the ambiguity the collapse removed, and
    /// makes `required` unstateable again — which is what produced the API-illegal
    /// top-level `anyOf` (see `no_tool_schema_declares_a_top_level_combinator`).
    ///
    /// PER TOOL below, not aggregate — see `EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL`'s own
    /// comment for why a population floor was not enough.
    #[tokio::test]
    async fn every_declared_alias_is_absent_from_the_schema() {
        let (_dir, server) = make_server().await;
        let mut offenders = Vec::new();
        let mut counted: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for t in &server.tools {
            let schema = t.input_schema();
            let props = schema.get("properties").and_then(|p| p.as_object());
            for (received, canonical) in t.param_aliases() {
                *counted.entry(t.name()).or_insert(0) += 1;
                if props.is_some_and(|p| p.contains_key(*received)) {
                    offenders.push(format!(
                        "{}: {received:?} is both a declared alias and an advertised \
                         property; delete the property",
                        t.name()
                    ));
                }
                if !props.is_some_and(|p| p.contains_key(*canonical)) {
                    offenders.push(format!(
                        "{}: alias {received:?} canonicalises to {canonical:?}, which is \
                         not an advertised property — the rewrite would produce a key no \
                         caller can discover",
                        t.name()
                    ));
                }
            }
        }
        let expected_counts: Vec<(&str, usize)> = EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL.to_vec();
        assert_eq!(
            counted.len(),
            expected_counts.len(),
            "an alias-declaring tool is not named in EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL \
             (or a named one declared zero pairs): {counted:?}"
        );
        for (tool, expected) in &expected_counts {
            let actual = counted.get(tool).copied().unwrap_or(0);
            assert_eq!(
                actual, *expected,
                "{tool}: declared {actual} alias pairs, expected {expected} — a \
                 per-tool member shrink is invisible to a population floor"
            );
        }
        assert!(offenders.is_empty(), "{}", offenders.join("\n  "));
    }

    /// A declared alias's CANONICAL must never appear in that tool's schema
    /// `required` array.
    ///
    /// **Why.** A client validates `input_schema` *before* the server ever runs
    /// `normalize_params`. So if `X` is in `required` and some alias canonicalises to
    /// `X`, a caller using the alias sends no `X` key, fails validation client-side,
    /// and is rejected for a call the server would have repaired perfectly — the
    /// alias mechanism exists precisely to repair those calls. The two halves of the
    /// contract point in opposite directions and only this gate holds them together:
    /// `every_declared_alias_is_absent_from_the_schema` (above) says the alias must
    /// NOT be a property, which is what makes `required` unable to name the pair as
    /// a legal alternation without the top-level `anyOf` the Anthropic Messages API
    /// rejects (`no_tool_schema_declares_a_top_level_combinator`). Given that, the
    /// only honest resolution is to leave the canonical out of `required` and state
    /// the obligation in its own `description` — which is what `edit_code.symbol` and
    /// `grep.pattern` now do.
    ///
    /// **The client in front of us does NOT validate, so this is latent here and real
    /// for any validating client.** Verified on the wire 2026-09-11 against binary
    /// `7e08645f`: `grep(path="Cargo.toml")` with no `pattern` reached the server and
    /// came back as a server-side `RecoverableError`, and `symbols(query=…)` still
    /// arrived after `query` was removed from the schema. So this is a contract
    /// defect, not a live outage — and it cannot be "verified absent" by observing
    /// that a call works from here, which it will whether or not the contract holds.
    ///
    /// **Two live violations at the time of writing, both fixed by the same commit** —
    /// `edit_code` (`required: ["symbol", "action"]` against the alias
    /// `("name_path", "symbol")`) and `grep` (`required: ["pattern"]` against
    /// `("query", "pattern")` / `("regex", "pattern")`). The second was not in the
    /// report that prompted this gate; it surfaced from running the rule over the
    /// whole registry instead of over the one reported instance.
    ///
    /// **Deleting the alias is not the alternative fix.** Both tools keep a second,
    /// redundant resolver inside `call()` (`require_str_param_or_hint` in
    /// `edit_code`, `require_str_param_or` in `grep`) that accepts the same spellings
    /// whether or not `param_aliases()` declares them. Dropping the declaration would
    /// leave the tool still accepting `name_path` / `query`, still advertising the
    /// canonical as required, and merely make the repair SILENT again — the defect
    /// hidden rather than fixed.
    ///
    /// **What this replaces.** A near-namesake,
    /// `path_requiring_tools_never_name_path_or_an_alias_in_required`, was deleted
    /// earlier in this work stream during the alias collapse. That deletion was
    /// correct — post-collapse a bare `required: ["path"]` is honest for a tool with
    /// no path alias — but it was the only carrier of the general rule, so the rule
    /// went with it. This is not that gate restored: it states the rule over every
    /// alias family rather than the `path` family, and derives its population from
    /// each tool's live `param_aliases()` rather than a hand-list of tools.
    ///
    /// **It also settles an open question from the same work stream: `path` is
    /// correctly ABSENT from `references`, `call_graph`, `symbol_at` and
    /// `edit_code`'s `required` arrays.** All four alias `path`, so adding
    /// `required: ["path"]` to any of them — which reads like tightening an
    /// under-specified schema — would create four fresh instances of this very
    /// defect. After this gate that absence is a checked fact rather than an
    /// accident, and an attempt to "tighten" it reds here.
    ///
    /// **Scope, stated because the guard cannot see past it.** It reads
    /// `Tool::param_aliases()` only. The second-layer per-call resolvers
    /// (`src/fs/mod.rs`'s `PATH_PARAM_ALIASES`, the inline alias slices passed to
    /// `require_str_param_or_hint`) are invisible to it, exactly as they are to
    /// `every_declared_alias_is_absent_from_the_schema`. A tool that accepted an
    /// alias ONLY at that second layer while naming the canonical in `required`
    /// would carry this defect and red nothing here.
    ///
    /// Tools that declare `required` and no aliases at all — `approve_write`
    /// (`required: ["path"]`), `run_command` (`["command"]`), `semantic_search`
    /// (`["query"]`) — must PASS, and are the negative control that this is a
    /// contract check rather than a ban on `required`.
    #[tokio::test]
    async fn no_declared_alias_canonicalises_to_a_required_param() {
        let (_dir, server) = make_server().await;
        let mut offenders = Vec::new();
        // Pairs actually COMPARED against a non-empty `required` array. The whole
        // gate is a `contains` over that array, so if this reaches zero every
        // assertion below is satisfied by a loop that never ran.
        let mut pairs_checked_against_a_nonempty_required = 0usize;
        // Tools with a non-empty `required` and NO declared aliases — the negative
        // control. At zero, the gate would be passing a registry in which `required`
        // had been emptied everywhere, which is not what it asks for.
        let mut alias_free_required_bearing = 0usize;
        for t in &server.tools {
            let schema = t.input_schema();
            let required: Vec<&str> = schema
                .get("required")
                .and_then(|r| r.as_array())
                .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            let aliases = t.param_aliases();
            if !required.is_empty() && aliases.is_empty() {
                alias_free_required_bearing += 1;
            }
            if required.is_empty() {
                continue;
            }
            for (received, canonical) in aliases {
                pairs_checked_against_a_nonempty_required += 1;
                if required.contains(canonical) {
                    offenders.push(format!(
                        "{tool}: {canonical:?} is in `required` AND is the canonical of the \
                         declared alias {received:?}. A validating client rejects \
                         {tool}({received}=…) before the server can normalize it — the very \
                         call the alias exists to repair. Drop {canonical:?} from `required` \
                         and state the obligation in its own description (see \
                         edit_code.symbol / grep.pattern); do NOT drop the alias, which only \
                         makes the repair silent again.",
                        tool = t.name()
                    ));
                }
            }
        }
        assert!(
            server.tools.len() >= 15,
            "truncated registry: {} tools",
            server.tools.len()
        );
        // Member-shaped non-vacuity, not a population floor: name the two tools whose
        // `required` this gate changed and assert the ALIAS half survives. A later
        // tidy-up deleting `("name_path","symbol")` or the `pattern` pair would make
        // this gate green for the wrong reason — nothing left to compare — while the
        // descriptions stayed the only place the obligation lives.
        let edit_code = server
            .find_tool("edit_code")
            .expect("edit_code is registered");
        assert!(
            edit_code
                .param_aliases()
                .iter()
                .any(|(r, c)| *r == "name_path" && *c == "symbol"),
            "edit_code no longer declares (\"name_path\", \"symbol\") — this gate's \
             motivating pair is gone, so its silence here means nothing"
        );
        let grep = server.find_tool("grep").expect("grep is registered");
        assert!(
            grep.param_aliases()
                .iter()
                .filter(|(_, c)| *c == "pattern")
                .count()
                >= 2,
            "grep no longer declares both aliases canonicalising to \"pattern\" — same \
             hazard as the edit_code pair above"
        );
        assert!(
            pairs_checked_against_a_nonempty_required > 0,
            "no declared alias was compared against a non-empty `required` — the gate's \
             `contains` never ran, so green here is silence rather than evidence"
        );
        assert!(
            alias_free_required_bearing > 0,
            "no registered tool declares `required` without aliases — the negative \
             control is missing, so this gate is indistinguishable from a ban on \
             `required` itself"
        );
        assert!(offenders.is_empty(), "{}", offenders.join("\n  "));
    }

    /// Item 1, Opus review of Task 5 (2026-09-10): nothing previously drove
    /// `normalize_params` over any REAL tool's `param_aliases()` map. Every
    /// existing exerciser used a synthetic fixture map instead — `param_alias.rs`'s
    /// own unit tests build a local `const MAP`, and Task 3's tests in
    /// `src/tools/core/tests.rs` do the same — or, like the two gates directly
    /// above, read `input_schema()`/`param_aliases()` and never call
    /// `normalize_params` at all. That hole was opened by `0711600d`, which deleted
    /// `every_declared_alias_is_normalized_and_announced` on the argument that
    /// `the_dispatch_boundary_normalizes_and_announces_for_real_tool_calls` below
    /// subsumes it. True for the four tools that gate drives (`grep`, `read_file`,
    /// `create_file`, `edit_file`) — false for `edit_code`, `references`,
    /// `symbol_at` and `call_graph`, which are LSP-blocked at that boundary (see
    /// its own "NOT covered" paragraph), so for those four nothing remained.
    ///
    /// **`EXPECTED_ALIAS_PAIRS` below is HARDCODED, deliberately independent of
    /// `t.param_aliases()`, and that independence is the entire point.** A first
    /// draft of this gate derived "the declared canonical" from the very
    /// `param_aliases()` array under test — so `normalize_params` was checked
    /// for internal self-consistency only, and mutating `edit_code`'s
    /// `("content", "body")` to `("content", "symbol")` moved BOTH the actual
    /// output and the "expected" value together, staying green. Verified by
    /// running that draft against the mutation before replacing it: no red.
    /// The table below is transcribed by hand from each tool's live
    /// `param_aliases()` body this session (`src/tools/symbol/edit_code.rs`,
    /// `src/tools/read_file.rs`, `src/fs/mod.rs`'s `PATH_PARAM_ALIAS_MAP` for the
    /// other six) — the same population `EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL`
    /// counts (37 pairs, 10 tools) — so a live-array mutation and this table now
    /// disagree, which is what makes the check non-vacuous.
    ///
    /// For each hardcoded `(tool, received, canonical)` triple: feed a synthetic
    /// single-key input through `normalize_params`, driven by the tool's CURRENT
    /// `param_aliases()` (never a copy of this table), and assert the value
    /// lands under the HARDCODED `canonical` and that `correction_notice` names
    /// both keys. PER-MEMBER, not per-tool: a per-tool loop that only checked
    /// "some pair normalized" would miss a same-count key-identity substitution,
    /// exactly the gap `read_file_still_declares_its_two_extra_alias_pairs`'s own
    /// comment names one layer up, for one tool only.
    ///
    /// Each synthetic input carries ONLY the one `received` key under test, so a
    /// tool with several aliases sharing one canonical (`read_file`'s five all
    /// resolve to `path`) never manufactures the `conflicted`/`superseded_by`
    /// states `normalize_params`'s own unit tests already cover — this gate's
    /// claim is narrower and orthogonal: THIS pair, alone, normalizes correctly.
    ///
    /// **Counterfactual, observed RED, not committed as a mutation test:**
    /// changing `edit_code`'s `("content", "body")` to `("content", "symbol")` in
    /// `src/tools/symbol/edit_code.rs` reds this gate — the live array now sends
    /// the sentinel to `symbol`, which disagrees with this table's hardcoded
    /// `("edit_code", "content", "body")` entry — while leaving
    /// `every_declared_alias_is_absent_from_the_schema` and
    /// `EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL` green: both `body` and `symbol` stay
    /// advertised schema properties and the pair count is unchanged, so neither
    /// the per-tool table nor the schema-presence check sees anything wrong.
    /// That three-way split (this gate red, those two green) is the finding
    /// motivating this gate; this doc comment records it as evidence, not as
    /// something this file executes on every run.
    const EXPECTED_ALIAS_PAIRS: &[(&str, &str, &str)] = &[
        ("edit_file", "file_path", "path"),
        ("edit_file", "relative_path", "path"),
        ("edit_file", "file", "path"),
        ("edit_file", "content", "body"),
        ("call_graph", "file_path", "path"),
        ("call_graph", "relative_path", "path"),
        ("call_graph", "file", "path"),
        ("references", "file_path", "path"),
        ("references", "relative_path", "path"),
        ("references", "file", "path"),
        ("symbol_at", "file_path", "path"),
        ("symbol_at", "relative_path", "path"),
        ("symbol_at", "file", "path"),
        ("symbol_at", "column", "col"),
        ("grep", "file_path", "path"),
        ("grep", "relative_path", "path"),
        ("grep", "file", "path"),
        ("grep", "query", "pattern"),
        ("grep", "regex", "pattern"),
        ("grep", "-i", "ignore_case"),
        ("grep", "-C", "context_lines"),
        ("grep", "-A", "context_lines"),
        ("grep", "-B", "context_lines"),
        ("grep", "context", "context_lines"),
        ("create_file", "file_path", "path"),
        ("create_file", "relative_path", "path"),
        ("create_file", "file", "path"),
        ("edit_code", "file_path", "path"),
        ("edit_code", "relative_path", "path"),
        ("edit_code", "file", "path"),
        ("edit_code", "name_path", "symbol"),
        ("edit_code", "content", "body"),
        ("edit_code", "code", "body"),
        ("edit_code", "new_body", "body"),
        ("edit_code", "new_code", "body"),
        ("edit_code", "new_source", "body"),
        ("read_file", "file_path", "path"),
        ("read_file", "relative_path", "path"),
        ("read_file", "file", "path"),
        ("read_file", "output_id", "path"),
        ("read_file", "file_id", "path"),
        ("doc", "query", "semantic"),
        ("doc", "q", "semantic"),
        ("symbols", "query", "name"),
        ("symbols", "symbol", "name"),
        ("symbols", "name_path", "name"),
    ];

    #[tokio::test]
    async fn every_declared_alias_pair_normalizes_to_its_own_canonical() {
        assert_eq!(
            EXPECTED_ALIAS_PAIRS.len(),
            EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL
                .iter()
                .map(|(_, n)| n)
                .sum::<usize>(),
            "EXPECTED_ALIAS_PAIRS's length must match the per-tool counts above — a \
             mismatch means this table and that one now disagree about the population"
        );
        let (_dir, server) = make_server().await;
        let mut offenders = Vec::new();
        for (tool_name, received, canonical) in EXPECTED_ALIAS_PAIRS {
            let Some(t) = server.tools.iter().find(|t| t.name() == *tool_name) else {
                offenders.push(format!("{tool_name}: not found in the registry"));
                continue;
            };
            let aliases = t.param_aliases();
            let mut input = Value::Object({
                let mut m = serde_json::Map::new();
                m.insert(received.to_string(), Value::String("sentinel-value".into()));
                m
            });
            let corrections = crate::tools::param_alias::normalize_params(&mut input, aliases);
            let matches: Vec<_> = corrections
                .iter()
                .filter(|c| c.received == *received)
                .collect();
            if matches.len() != 1 {
                offenders.push(format!(
                    "{tool_name}: ({received:?}, {canonical:?}) -> expected exactly one \
                     Correction for {received:?} from the tool's CURRENT param_aliases(), got \
                     {}: {aliases:?}",
                    matches.len()
                ));
                continue;
            }
            let c = matches[0];
            if c.canonical != *canonical {
                offenders.push(format!(
                    "{tool_name}: {received:?} normalized to canonical {:?}, expected {canonical:?} \
                     — param_aliases() no longer matches EXPECTED_ALIAS_PAIRS",
                    c.canonical
                ));
            }
            if input.get(*canonical).and_then(Value::as_str) != Some("sentinel-value") {
                offenders.push(format!(
                    "{tool_name}: {received:?} -> {canonical:?} did not carry the caller's \
                     value: {input}"
                ));
            }
            let notice = crate::tools::param_alias::correction_notice(t.name(), &corrections);
            match notice {
                Some(n) if n.contains(received) && n.contains(&format!("'{canonical}'")) => {}
                other => offenders.push(format!(
                    "{tool_name}: correction_notice for ({received:?}, {canonical:?}) did not \
                     name both keys: {other:?}"
                )),
            }
        }
        assert!(offenders.is_empty(), "{}", offenders.join("\n  "));
    }

    /// Replaces `every_declared_alias_is_normalized_and_announced` and
    /// `call_content_overriders_declare_no_aliases` (both deleted): the two were proxies
    /// for one claim — the dispatch boundary normalizes and announces for every
    /// alias-declaring tool — and NEITHER drove the boundary. The deleted gate's own doc
    /// comment said it "drives the real dispatch path, because a direct `call()` bypasses
    /// the normalizer and would prove nothing" — that sentence was FALSE: the gate only
    /// ever called the pure `normalize_params`/`correction_notice` functions directly, and
    /// never touched `call_content`. This gate drives `call_tool_inner`, the real MCP
    /// entry point (the same harness `no_absolute_project_paths_in_rendered_output` uses),
    /// for four real, registered tools:
    ///
    /// - `grep(pattern=…, file_path=…)` — `OutputForm::Text`, small output: pins the
    ///   compact-text `⚠ '…' is not a parameter …` hint form (Site B in `call_content`).
    /// - `read_file(output_id=…)` — also `OutputForm::Text`, but its `format_compact`
    ///   NEVER returns `None` (unconditionally `Some(format_read_file(result))` outside
    ///   the markdown branch), so its small-output path takes the SAME compact-text
    ///   branch as grep and can never show the JSON `corrections.param_aliases` address.
    ///   Only `call_content`'s OUTER buffered-envelope path (Site A — JSON
    ///   unconditionally, regardless of `output_form()`) carries that address. The
    ///   fixture file below (6000 `"` characters, one line) is sized so the ESCAPED,
    ///   wrapped JSON (`\"` doubles every byte, ~12KB) crosses the ~10,000-byte
    ///   buffering threshold while the RAW file text (6000 bytes) stays under
    ///   `read_full_file`'s own, separate, inner `exceeds_inline_limit` check — so
    ///   `read_file`'s own file-summarization buffering never fires and `call_content`'s
    ///   outer one does, which is the only way this tool's JSON corrections address is
    ///   ever reachable. **That premise is retired**: a read whose ESCAPED response crossed the
    ///   limit while its raw text did not was the byte-unit defect, and `read_file` now decides on
    ///   the serialized response, so no `read_file` fixture can reach the outer envelope. The
    ///   `read_file` case below pins the compact-text hint and the one-handle result instead; the
    ///   JSON address on the outer buffered path is pinned in `src/tools/core/tests.rs` by
    ///   `correction_reaches_the_caller_on_the_buffered_path`, with a fixture that really overflows.
    /// - `create_file(file_path=…, content=…)` and `edit_file(file_path=…, old_string=…,
    ///   new_string=…)` — `OutputForm::Json` (the default), small output: pin the JSON
    ///   `corrections.param_aliases.hint` address directly, no buffering trick needed.
    ///
    /// Each case asserts BOTH the real side effect (the alias's value actually reached
    /// the tool — a file was searched/read/created/edited) and the tool-appropriate
    /// advisory surface: a population count of "some tools have an advisory" does not
    /// establish that a GIVEN tool's real boundary call does. `Onboarding.param_aliases()
    /// .is_empty()` is asserted directly below, preserving the deleted
    /// `call_content_overriders_declare_no_aliases` gate's concern (the one in-tree
    /// `call_content` override) without a hand-list of tool names whose only job was to
    /// repeat that concern.
    ///
    /// **NOT covered, and why:** `call_graph`, `references`, `symbol_at` and `edit_code`
    /// all declare aliases too, but their `call()` paths need a live LSP session —
    /// `make_server` below gives an empty tempdir with no language server attached, and no
    /// LSP-fixture harness exists in this module. Their aliases ARE exercised at the
    /// pure-function level, over each tool's REAL `param_aliases()` map, by
    /// `every_declared_alias_pair_normalizes_to_its_own_canonical` above — `normalize_params`
    /// needs no language server, so that gate is not LSP-blocked the way a real `call()`
    /// is. `every_declared_alias_is_absent_from_the_schema` / `EXPECTED_ALIAS_PAIR_COUNTS_
    /// BY_TOOL` cover a different claim (schema presence/absence and pair counts, never a
    /// call into `normalize_params`) and do not provide this. What remains genuinely NOT
    /// covered for these four is the real dispatch boundary itself — `call_content`
    /// end-to-end through a live `call()` — which still needs the LSP-fixture harness this
    /// module does not have. That narrower gap is real and is not closed here.
    ///
    /// **THE FOURTH RENDER PATH — the ERROR path — IS COVERED BY A SIBLING GATE, NOT BY
    /// THIS ONE.** Every case below deliberately asserts `is_error != Some(true)`, so
    /// this gate is the SUCCESS path by construction. `call_content` used to consume the
    /// advisory at three sites all sitting below the `?` on `self.call(input, ctx).await`,
    /// so any `Err` returned before the advisory was attached and `route_tool_error`
    /// composed the whole response from the error value alone — a caller sending
    /// `read_file(file_path=…)` with a bad path was repaired, failed on the path, and
    /// never learned `file_path` is not a parameter. Fixed; the error path now carries the
    /// advisory at the same `corrections.param_aliases` address, and
    /// `the_dispatch_boundary_announces_the_repair_when_call_errs` (directly below) is its
    /// gate. Do not add error cases here — the two gates differ in the fact they hold
    /// fixed, and merging them would lose the Ok/Err contrast that is the whole design.
    ///
    /// This paragraph exists because the count itself was the blind spot: the design spec
    /// said three render paths, the governing ADR's Consequences said "all three", and
    /// three separate reviews confirmed all three were covered — two of them tracing the
    /// paths deliberately. Nobody asked whether three was the right number. A count
    /// published as a scope is not a scope that was verified, so this gate states its own
    /// scope rather than leaving a reader to infer it from the cases present.
    #[tokio::test]
    async fn the_dispatch_boundary_normalizes_and_announces_for_real_tool_calls() {
        assert!(
            Onboarding.param_aliases().is_empty(),
            "onboarding overrides call_content AND would declare aliases, so they'd never be \
             normalized or announced — either drop the override or normalize inside it"
        );

        let (dir, server) = make_server().await;

        macro_rules! call {
            ($tool:expr, $input:tt) => {{
                let req = CallToolRequestParams::new($tool)
                    .with_arguments(serde_json::from_value(serde_json::json!($input)).unwrap());
                let result = server
                    .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                    .await
                    .unwrap();
                assert_ne!(
                    result.is_error,
                    Some(true),
                    "{}: call errored — an alias that fails to reach its canonical key \
                     typically shows up here as \"missing required parameter\": {result:?}",
                    $tool
                );
                // Only the PRIMARY content block (index 0) is the tool's own
                // render. `call_tool_inner` may append auto-injected guide-hint
                // blocks after it (see `guide_blocks`'s doc comment above) — an
                // unrelated side channel whose own prose can carry `{`/`}` and
                // would corrupt an exact-shape assertion on the tool's render.
                result
                    .content
                    .iter()
                    .find_map(|c| c.as_text().map(|t| t.text.clone()))
                    .unwrap_or_default()
            }};
        }

        // --- grep: OutputForm::Text, small output -> compact-text ⚠ hint (Site B) ---
        std::fs::write(dir.path().join("grep_target.txt"), "needle sentence one\n").unwrap();
        let text = call!("grep", { "pattern": "needle", "file_path": "." });
        assert!(
            text.contains("needle sentence one"),
            "grep: the file_path alias's value did not reach the real search: {text}"
        );
        assert!(
            text.contains("⚠ 'file_path' is not a parameter of grep"),
            "grep: compact-text alias advisory missing or malformed: {text}"
        );
        assert!(
            text.contains("corrected to 'path'"),
            "grep: advisory must name the canonical key: {text}"
        );
        assert!(
            !text.contains('{'),
            "grep: this is the compact-text form, not JSON — a `{{` means the tool fell \
             back to pretty-JSON and this pin is no longer testing what it claims: {text}"
        );

        // --- read_file: OutputForm::Text -> the SAME compact-text ⚠ hint as grep. A 6000-`"`
        // one-line file is 6,000 raw bytes and ~12 KB escaped: this fixture used to push the
        // ESCAPED response over the limit while the raw text stayed under `read_file`'s own
        // gate, so `call_content`'s outer envelope fired. That was the defect (a size measured
        // raw, returned escaped, the whole response re-buffered under a second handle). The read
        // now decides on the serialized response and comes back as ONE summary under its own
        // handle, so the advisory takes the compact-text form and no `@tool_*` is minted.
        let big = "\"".repeat(6000);
        std::fs::write(dir.path().join("big.txt"), &big).unwrap();
        let text = call!("read_file", { "output_id": "big.txt" });
        assert!(
            text.contains("\"\"\"\"\"\"\"\""),
            "read_file: the output_id alias's value did not reach the real read: {text:.300}"
        );
        assert!(
            text.contains("⚠ 'output_id' is not a parameter of read_file")
                && text.contains("corrected to 'path'"),
            "read_file: compact-text alias advisory missing or malformed: {text:.600}"
        );
        assert!(
            !text.contains("@tool_"),
            "read_file: a read whose escaped response is over the limit must keep its ONE \
             handle, not be re-buffered under @tool_*: {text:.600}"
        );

        // --- create_file: OutputForm::Json, small output -> JSON corrections.param_aliases ---
        let text = call!(
            "create_file",
            { "file_path": "created.txt", "content": "hello" }
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("created.txt")).unwrap(),
            "hello",
            "create_file: the file_path alias's value did not reach the real write"
        );
        let val: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("create_file: response was not JSON: {e}\n{text}"));
        let hint = val["corrections"]["param_aliases"]["hint"]
            .as_str()
            .unwrap_or_else(|| {
                panic!("create_file: corrections.param_aliases.hint missing: {val}")
            });
        assert!(
            hint.contains("file_path") && hint.contains("create_file"),
            "create_file: {hint}"
        );

        // --- edit_file: OutputForm::Json, small output -> JSON corrections.param_aliases ---
        std::fs::write(dir.path().join("edit_target.txt"), "hello world\n").unwrap();
        let text = call!(
            "edit_file",
            {
                "file_path": "edit_target.txt",
                "old_string": "hello",
                "new_string": "hi"
            }
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("edit_target.txt")).unwrap(),
            "hi world\n",
            "edit_file: the file_path alias's value did not reach the real edit"
        );
        let val: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("edit_file: response was not JSON: {e}\n{text}"));
        let hint = val["corrections"]["param_aliases"]["hint"]
            .as_str()
            .unwrap_or_else(|| panic!("edit_file: corrections.param_aliases.hint missing: {val}"));
        assert!(
            hint.contains("file_path") && hint.contains("edit_file"),
            "edit_file: {hint}"
        );
    }

    /// The ERROR twin of the gate above, and the fourth render path that spec, ADR and
    /// three reviews all enumerated as three.
    ///
    /// `call_content` repairs aliases at its first statement and renders the advisory
    /// below `self.call(input, ctx).await`. That call used to carry a bare `?`, so an
    /// `Err` early-returned past every render site and `route_tool_error` composed the
    /// response from the error value alone — the caller was told what was wrong with the
    /// *value* it sent and never that the *key* it sent is not a parameter of the tool.
    /// Wire-confirmed 2026-09-11 against binary `7e08645f`:
    /// `symbols(query="OutputGuard")` announced the repair,
    /// `symbols(query="Tool|Doc", symbol="x")` returned the regex refusal with no mention
    /// of `query` — and that refusal's own remedy ("fix the pattern, resend") routes the
    /// caller straight back through the alias it was not told about.
    /// `docs/issues/archive/2026-09-10-a-repaired-alias-is-never-announced-on-the-error-path.md`.
    ///
    /// **Why a separate gate rather than more cases in the one above.** The two hold
    /// opposite things fixed. That gate varies the RENDER PATH (compact text / buffered
    /// envelope / pretty JSON) with `Ok` constant; this one varies `Ok`/`Err` with the
    /// tool and the alias constant, which is the same two-cell design the bug file's wire
    /// reproduction used and the only shape that rules out "this tool never announces
    /// anything". Merging them would lose the contrast.
    ///
    /// **One shape, not two, and that is a decision.** On the error path there is no
    /// compact-text render at all — `route_tool_error` always emits pretty JSON — so the
    /// `⚠`-prefixed string form the success path gives `OutputForm::Text` tools has
    /// nowhere to live here. Rather than invent a second carrier, the advisory lands at
    /// `corrections.param_aliases` for EVERY tool, with the same human notice inside its
    /// `hint`. The two cases below are deliberately one tool of each `output_form()`
    /// (`read_file` is `Text`, `create_file` is `Json`) asserting the IDENTICAL address —
    /// that agreement is the claim, not an accident of picking similar tools.
    ///
    /// **Scope, stated rather than left to be inferred from the cases present.**
    /// `RecoverableError` (`isError: false`) carries the advisory via `extra`; a plain
    /// `anyhow` error (`isError: true`) carries it via `AdvisedError`, a wrapper that
    /// leaves the tool's own message and `.source()` chain untouched and only adds a
    /// `⚠ {hint}` prefix to the wire text — see `attach_param_corrections_to_error`
    /// (`src/tools/core/types.rs`) for why a bare `.context()`/`format!` could not do
    /// this. The fatal-error case is a SEPARATE gate directly below
    /// (`the_dispatch_boundary_prefixes_the_repair_onto_a_fatal_error_too`), not folded
    /// into this one, to keep the RecoverableError/anyhow contrast this gate's own
    /// design depends on. The fixture-level twin of both, including the fatal-error
    /// boundary and the merge arms, is `src/tools/core/tests.rs`'s `*_on_the_error_path`
    /// block.
    #[tokio::test]
    async fn the_dispatch_boundary_announces_the_repair_when_call_errs() {
        let (dir, server) = make_server().await;

        // Same harness as the success gate above — `call_tool_inner`, the real MCP entry
        // point — but asserting the RecoverableError envelope rather than a result.
        macro_rules! call_expecting_recoverable_error {
            ($tool:expr, $input:tt) => {{
                let req = CallToolRequestParams::new($tool)
                    .with_arguments(serde_json::from_value(serde_json::json!($input)).unwrap());
                let result = server
                    .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                    .await
                    .unwrap();
                // `RecoverableError` routes to `isError: false` so sibling parallel calls
                // survive. A `Some(true)` here means the tool bailed instead, and this
                // case is no longer exercising the branch it claims to.
                assert_ne!(
                    result.is_error,
                    Some(true),
                    "{}: expected a RecoverableError envelope (isError: false), got a fatal \
                     error — this case no longer drives the branch under test: {result:?}",
                    $tool
                );
                let text = result
                    .content
                    .iter()
                    .find_map(|c| c.as_text().map(|t| t.text.clone()))
                    .unwrap_or_default();
                let val: serde_json::Value = serde_json::from_str(&text).unwrap_or_else(|e| {
                    panic!("{}: error envelope was not JSON: {e}\n{text}", $tool)
                });
                assert_eq!(
                    val["ok"], false,
                    "{}: expected the error envelope's `ok: false`: {val}",
                    $tool
                );
                val
            }};
        }

        // --- read_file: OutputForm::Text, call() errs on a path that does not exist ---
        let val = call_expecting_recoverable_error!("read_file", { "file_path": "no-such.rs" });
        // The ORIGINAL error text must survive: the advisory is ADDITIVE. The bug file's
        // own analysis is that the current output routes the caller past the second defect
        // in their call, so both facts have to arrive together — asserting only the
        // advisory would be green for an implementation that replaced the error with it.
        let err = val["error"].as_str().unwrap_or_default();
        assert!(
            err.contains("no-such.rs"),
            "read_file: the original error text must survive the advisory: {val}"
        );
        let hint = val["corrections"]["param_aliases"]["hint"]
            .as_str()
            .unwrap_or_else(|| {
                panic!("read_file: corrections.param_aliases.hint missing on the ERROR path — this is the 2026-09-10 bug: {val}")
            });
        assert!(
            hint.contains("file_path") && hint.contains("read_file") && hint.contains("'path'"),
            "read_file: the advisory must name the alias sent, the tool, and the canonical \
             it was rewritten to: {hint}"
        );
        assert_eq!(
            val["corrections"]["param_aliases"]["params"][0]["received"], "file_path",
            "read_file: the structured half must be the Ruling-9 {{params, hint}} object, \
             not a bare string: {val}"
        );
        assert_eq!(
            val["corrections"]["param_aliases"]["params"][0]["canonical"], "path",
            "read_file: params[0].canonical must name the key the alias was rewritten to: {val}"
        );

        // --- create_file: OutputForm::Json, call() errs refusing to overwrite ---
        // The file must EXIST for the refusal to fire; if this write is removed the call
        // succeeds and the case silently stops testing the error path.
        std::fs::write(dir.path().join("occupied.txt"), "already here\n").unwrap();
        let val = call_expecting_recoverable_error!(
            "create_file",
            { "file_path": "occupied.txt", "content": "hello" }
        );
        assert_eq!(
            std::fs::read_to_string(dir.path().join("occupied.txt")).unwrap(),
            "already here\n",
            "create_file: the refusal must not have written — otherwise this case is on \
             the success path"
        );
        let err = val["error"].as_str().unwrap_or_default();
        assert!(
            err.contains("occupied.txt") || err.contains("exists"),
            "create_file: the original refusal text must survive the advisory: {val}"
        );
        let hint = val["corrections"]["param_aliases"]["hint"]
            .as_str()
            .unwrap_or_else(|| {
                panic!(
                    "create_file: corrections.param_aliases.hint missing on the ERROR path: {val}"
                )
            });
        assert!(
            hint.contains("file_path") && hint.contains("create_file"),
            "create_file: {hint}"
        );

        // Non-vacuity for the ONE-SHAPE claim above: both tools reached the identical
        // address, and they sit on opposite sides of `output_form()`. Asserting the two
        // addresses agree is the claim; asserting each separately is not.
        assert_eq!(
            server.find_tool("read_file").unwrap().output_form(),
            crate::tools::OutputForm::Text,
            "read_file is this gate's OutputForm::Text half; if it changed, the \
             one-shape claim is no longer being tested across both forms"
        );
        assert_eq!(
            server.find_tool("create_file").unwrap().output_form(),
            crate::tools::OutputForm::Json,
            "create_file is this gate's OutputForm::Json half; same hazard as above"
        );
    }

    /// The follow-up to the gate above: a plain `anyhow` error (`isError: true`) now
    /// ALSO carries the advisory, via `AdvisedError` — closing the gap that gate's own
    /// "Scope" paragraph used to describe as deliberate and permanent.
    /// `symbol_at` on a file whose language `ast::detect_language` does not recognize
    /// is a real, in-tree `anyhow::anyhow!("unsupported language")` failure (never a
    /// `RecoverableError`), reached with an aliased `file_path` — the reproduction
    /// shape named in
    /// `docs/issues/archive/2026-09-11-the-alias-advisory-still-does-not-reach-the-plain-anyhow-error-path.md`.
    #[tokio::test]
    async fn the_dispatch_boundary_prefixes_the_repair_onto_a_fatal_error_too() {
        let (dir, server) = make_server().await;
        std::fs::write(dir.path().join("blob.xyz"), b"not source code\n").unwrap();

        let req = CallToolRequestParams::new("symbol_at").with_arguments(
            serde_json::from_value(serde_json::json!({ "file_path": "blob.xyz", "line": 1 }))
                .unwrap(),
        );
        let result = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();
        assert_eq!(
            result.is_error,
            Some(true),
            "unsupported-language is a genuinely fatal error and must stay isError: true \
             — the advisory must not have flipped it into a RecoverableError: {result:?}"
        );
        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.clone()))
            .unwrap_or_default();
        assert!(
            text.contains("unsupported language"),
            "the tool's own message must survive verbatim, not be overwritten: {text}"
        );
        assert!(
            text.contains("file_path") && text.contains("symbol_at"),
            "the alias advisory must reach the fatal-error text, naming the alias \
             actually sent and the tool: {text}"
        );
        let advisory_pos = text.find('⚠').unwrap_or_else(|| {
            panic!("expected a '⚠'-prefixed advisory ahead of the tool's own message: {text}")
        });
        let message_pos = text.find("unsupported language").unwrap();
        assert!(
            advisory_pos < message_pos,
            "the advisory must be PREFIXED, not appended — it changes how the message \
             below it should be read, same convention as the success path's compact-text \
             renderer: {text}"
        );
    }

    /// `ReadFile::param_aliases()` is a THIRD copy of the path accept-set and
    /// deliberately does NOT return `crate::fs::PATH_PARAM_ALIAS_MAP`: it adds
    /// `("output_id", "path")` and `("file_id", "path")`, which that constant does not
    /// carry. `path_aliases_and_alias_map_agree` (`src/fs/mod.rs`) pins the other two
    /// copies against each other and cannot see this one. A narrowing of the COUNT (e.g.
    /// collapsing this 5-pair array down to the shared 3-pair `PATH_PARAM_ALIAS_MAP`) is
    /// now caught above, by `every_declared_alias_is_absent_from_the_schema`'s per-tool
    /// table (`EXPECTED_ALIAS_PAIR_COUNTS_BY_TOOL`, true population 37 — derived from each
    /// tool's `param_aliases()` body, not transcribed): `read_file` is asserted to declare
    /// exactly 5 pairs, so dropping either extra pair reds it directly. What a COUNT
    /// cannot catch is a same-count KEY-IDENTITY substitution — e.g. `("output_id",
    /// "path")` silently rewritten to `("output_ref", "path")` — which is exactly why this
    /// gate is kept rather than deleted once the count table landed. Narrowing this array
    /// back to the shared map costs two things, neither of which the per-tool COUNT alone
    /// names: `read_file(output_id=…, heading=…)` starts refusing with "missing required
    /// parameter 'path'" (the `call()` fallback resolves the alias into a local and never
    /// writes `input["path"]`), and a plain `read_file(output_id="@tool_x")` silently
    /// loses its `corrections` advisory while still succeeding — `output_id` is the
    /// highest-traffic alias in the corpus, so that silent branch is the common one. The
    /// fixture-line annotation on `read_file.rs` states the same fact in prose; this is
    /// the half that reds.
    #[tokio::test]
    async fn read_file_still_declares_its_two_extra_alias_pairs() {
        let aliases = ReadFile.param_aliases();
        assert!(
            aliases.contains(&("output_id", "path")),
            "ReadFile::param_aliases() lost (\"output_id\", \"path\"): {aliases:?}"
        );
        assert!(
            aliases.contains(&("file_id", "path")),
            "ReadFile::param_aliases() lost (\"file_id\", \"path\"): {aliases:?}"
        );
    }

    /// `workspace` declared `action` required while its code accepted `post_compact`
    /// alone (31 of 120 such calls in 30 days, per the `config/mod.rs` `None if
    /// post_compact => "status"` arm). `required` is a claim about `call()`; pin the
    /// schema half here and the behaviour half in `config/mod.rs`.
    #[tokio::test]
    async fn workspace_does_not_require_action() {
        let (_dir, server) = make_server().await;
        let ws = server
            .find_tool("workspace")
            .expect("workspace is registered");
        let schema = ws.input_schema();
        let required: Vec<&str> = schema["required"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        assert!(
            !required.contains(&"action"),
            "workspace accepts post_compact=true with no action; `action` must not be in required: {required:?}"
        );
        let d = schema["properties"]["action"]["description"]
            .as_str()
            .unwrap();
        assert!(
            d.contains("post_compact"),
            "action's description must say when it may be omitted: {d}"
        );
    }

    // ---------- Tool surface budget (spec 2026-08-18-tool-surface-budget-design) ----------

    /// Count the tool surface exactly as `list_tools` advertises it.
    ///
    /// Calls `CodeScoutServer::advertised_mcp_tools`, the function `list_tools` delegates
    /// to, so the count is of the payload the wire carries: the availability filter, the
    /// `workspace` pin injection, the description pairing and the annotation attachment
    /// all happen there. A budget computed from bare `input_schema()` would measure a
    /// string nobody receives, which is the defect
    /// `prompts::redesign_invariants::production_render_fits_the_client_channel`
    /// exists to prevent on the sibling surface.
    ///
    /// Measured against ALL capabilities true: that is the maximal advertised
    /// surface, and the only one that must be guaranteed to fit.
    ///
    /// Returns `(name, description_chars, schema_chars, annotation_chars)` per tool.
    fn advertised_surface(server: &CodeScoutServer) -> Vec<(String, usize, usize, usize)> {
        let caps = crate::tools::ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            has_libraries: true,
            shell_enabled: true,
            doc_over_mcp: true,
        };
        server
            .advertised_mcp_tools(&caps)
            .into_iter()
            .map(|t| {
                let schema_chars = Value::Object((*t.input_schema).clone())
                    .to_string()
                    .chars()
                    .count();
                let annot_chars = t
                    .annotations
                    .as_ref()
                    .and_then(|a| serde_json::to_string(a).ok())
                    .map(|s| s.chars().count())
                    .unwrap_or(0);
                (
                    t.name.to_string(),
                    t.description.as_deref().unwrap_or("").chars().count(),
                    schema_chars,
                    annot_chars,
                )
            })
            .collect()
    }

    /// Characters of authored tool text delivered on **every request of every session**.
    ///
    /// Descriptions were already capped per tool (300 chars, 1800 for the librarian
    /// family) and the surface still reached ~59K characters, because **a per-item cap
    /// does not bound a sum**: growth moved sideways into `input_schema()`, which no
    /// test had ever measured, and N items may each sit at their own limit. So the
    /// budget lives on the payload, where the cost is actually paid.
    ///
    /// The cost is recurring, not one-time. Measured 2026-08-18 across four Claude Code
    /// sessions (three models): **100.0% of input reads are cache hits**, so this block
    /// is re-read on every request for the life of a session — ~5% of a long session's
    /// cached prefix and ~10% of a short one's.
    ///
    /// Characters, not bytes — same reasoning as `CLIENT_INSTRUCTIONS_CHAR_LIMIT`, where
    /// a byte comparison over-counted an em-dash-dense surface and stayed green while
    /// shipping truncated.
    ///
    /// **Do not raise this number to pass a red. Find the bytes.** When a tool needs a new parameter,
    /// pay for it — trim a param description that duplicates `get_guide`, or drop prose
    /// the schema does not need. Lower it whenever a trim frees room. A raise needs a harness
    /// reason, recorded in the raising commit (`src/prompts/README.md` § *Caps follow the harness*).
    ///
    /// Spec: `docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md`.
    /// Measured 2026-08-18 by `tool_surface_report_lengths` against this harness:
    /// 27 tools, 8,521 description + 47,745 schema. Set as a hard ratchet at that
    /// value — there is deliberately zero headroom.
    ///
    /// It has been paid down twice. Declaring `anchor_heading` on `artifact` cost +808
    /// and breached the then-current 58,572; compressing the injected `workspace`
    /// description (225 chars to 131, times 24 pinnable tools) returned 2,232, and the
    /// constant was ratcheted to the new total rather than left slack. Then hamsa A-27
    /// cut `artifact_augment`'s five per-field restatements of the merge=false rule,
    /// returning 882 (4,436 to 3,554) and ratcheting 57,148 to 56,266. That cut is the
    /// only one here backed by a measured eval rather than by inspection: five arms,
    /// ten runs each, and the schema with ZERO statements of the rule still produced
    /// `merge=true` 10/10 with the preservation cue removed. See
    /// `augment_schema_does_not_restate_the_merge_rule_per_field` before re-adding any
    /// of it.
    ///
    /// Take this number from the report test, never from an external probe. A
    /// scratch probe that re-serialised the payload with Python's `json.dumps`
    /// (`ensure_ascii=True`) read 58,882 — it expands each em-dash into a
    /// six-character ASCII escape, so the over-count tracked prose density and
    /// every per-tool delta came out a multiple of 5. `serde_json` emits UTF-8
    /// directly, as the wire does.
    /// **Raised 2026-08-28, 56_266 → 56_519, deliberately and against this
    /// test's own advice — this is DEBT, not a clean baseline.**
    ///
    /// `memory`'s `force` param (the CM-6 shrink guard) cost ~280 chars and the
    /// surface had ~27 of headroom, so it breached on arrival. The owner chose to
    /// raise now and sweep later rather than block the data-loss fix on a
    /// prose-golf pass across 26 tools. Recorded here because a raised budget is
    /// indistinguishable from an earned one once the reason leaves the room.
    ///
    /// **Raised 2026-09-02, 56_519 → 56_547, again against this test's own advice
    /// — also DEBT, not an earned baseline.**
    ///
    /// `workspace`'s `read_only` description was WRONG rather than merely terse:
    /// it read "(default: false)" while any non-home root defaults to `true`.
    /// Stating both defaults plus the precedence costs 31 chars, and the surface
    /// had 3 of headroom (measured baseline 56_516). The owner chose to raise
    /// rather than ship a sentence that is still wrong about half its domain, or
    /// spend the last 3 bytes unremarked. The precedence clause is load-bearing
    /// and NEW: until
    /// docs/issues/archive/2026-09-02-read-only-true-is-inert-at-every-root.md was fixed,
    /// `read_only: true` was inert at every root, so "explicit wins" was not a
    /// true statement about this tool and could not have been documented.
    ///
    /// **Lowered 2026-09-02, 56_547 → 56_497 — the first payback, and it retires one
    /// of the two debts above by its exact size.**
    ///
    /// `memory`'s `project_id` description carried "(key is project_id; project
    /// accepted as an alias)" — 50 characters spent documenting an UNDOCUMENTED
    /// param, since the schema advertised one name while the runtime honoured two.
    /// The alias is now a refusal naming `project_id`, and the sentence went with
    /// it. The bytes came back from a correctness fix, not from prose-golf, which
    /// is the cheapest kind of payback and the one to look for first: **a
    /// description that is long because the tool is wrong.**
    ///
    /// **Raised 2026-09-02, 56_497 → 56_735 (+238) — `artifact`'s `semantic` param,
    /// for a RESPONSE SHAPE a caller cannot discover from the response itself.**
    ///
    /// Semantic hits became chunk-grain, so each item now carries `matched` (line
    /// range, enclosing entry token, bounded snippet) and the page carries
    /// `hints.cap_suppressed`. The old description ended at "(requires embedder)",
    /// which stayed true and became materially incomplete: a caller reading it has
    /// no reason to look for `matched`, and — the part that actually buys the bytes
    /// — no reason to know the page is ONE CHUNK PER ARTIFACT. A ledger answering
    /// the query six times looks exactly like one answering it once, and the
    /// suppressed chunks leave **no trace in `items`**, so this is not a fact the
    /// response can teach.
    ///
    /// 30 bytes were paid back before raising: the first draft spelled out "with
    /// the line range, the enclosing entry token (e.g. `W-81`) and a bounded
    /// snippet" and named the preamble twice. That is prose-golf rather than a
    /// correctness fix — the weaker kind of payback, recorded so a later sweep does
    /// not count it as one of the good ones.
    ///
    /// **RAISING THIS IS ALLOWED — it is a ratchet, not a ceiling.** The assertion
    /// says "find the bytes" because that is the right FIRST move, not because a
    /// raise is forbidden; two of the entries above are raises and both were
    /// correct. Raise it when the bytes buy something the surface genuinely owes:
    /// a default that was documented wrong, an action no agent could discover, a
    /// guard whose absence loses data. Do not raise it to avoid re-reading a
    /// paragraph.
    ///
    /// Two hard requirements, and they are what make the permission safe. Set it
    /// to the exact measured total from the report test. And add an entry here
    /// saying what the bytes bought — a raised budget is indistinguishable from an
    /// earned one once the reason leaves the room, which is why this comment is a
    /// log rather than a number. Fuller rationale:
    /// docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md.
    ///
    /// Set to the exact measured total, never rounded up: the ratchet still bites
    /// on the very next added byte, which is the only thing keeping this honest.
    /// The sweep that pays it back should LOWER this line, and any pass that
    /// cannot is a pass that did not happen.
    ///
    /// Provisional: raised by Task 3's schema descriptions; Task 10 ratchets it to
    /// the post-collapse measurement.
    ///
    /// Re-measured 2026-09-02 after the review-remediation pass on Task 3 (nine
    /// tools' `anyOf` path-alias branches added, Fix 6's own trims applied): actual
    /// total was 59_338, already over the stale 57_497 figure — this line raises the
    /// budget to match rather than trims further, since nothing here was padding.
    ///
    /// Ratcheted DOWN 2026-09-02, fix round on Task 7 (folding `read_markdown` into
    /// `read_file` deleted a whole tool's `desc`+`schema` from the sum): re-measured
    /// via `cargo test --lib tool_surface_report_lengths -- --nocapture`, actual
    /// total 57_406 across 22 tools. Set to the exact measured total, not padded,
    /// per the rule above.
    ///
    /// CORRECTED to 57_644 on 2026-09-02. **These bytes bought nothing — the entry
    /// above recorded a figure that did not match the tree it shipped with.**
    /// `git diff 3d5ac6cb..HEAD` over `src/librarian/tools/`, `src/tools/` and this
    /// file is EMPTY, and the surface is a pure function of that source, so the tree
    /// measured 57_644 the whole time; two consecutive report runs agree.
    ///
    /// Why a wrong number survived a green gate, which is the part worth keeping:
    /// **this budget is gated by ONE of the two test lanes.** The lean lane
    /// (`--no-default-features`) advertises 20 tools totalling 29_812 — `doc`
    /// (17_726) and `librarian` (10_106) are librarian-gated and absent — so it
    /// passes with 27_594 chars of headroom and cannot fire at any plausible value.
    /// Only the default lane measures the real surface, and between `3d5ac6cb` and
    /// this correction the default lane never ran to completion here: it aborted on
    /// a `ReadMarkdown` compile error left by a rebase, then on `doc_tool_refs`,
    /// then on a restart. Each time the lean lane went green and read as coverage.
    ///
    /// So do not read a green `tool_surface_under_budget` in a lean run as evidence
    /// about this constant. It is `CLAUDE.md` § *Testing Discipline*'s loudness law
    /// at lane granularity: an alarm nothing reaches is exactly as informative as no
    /// alarm, and here the unreached lane is the one that would have spoken.
    /// (Since 2026-11-11 the librarian is compiled into every lane, so the lean lane measures
    /// the same surface as the default one; the paragraph above records the failure as it was.)
    ///
    /// Ratcheted DOWN to 55_421 on 2026-09-03 by Task 8, which folded `edit_markdown`
    /// into `edit_file`: **22 tools -> 21**, and the sum fell 57_644 -> 55_421. The
    /// saving is smaller than the deleted tool because the fold MOVES a schema rather
    /// than deleting one — `edit_markdown` contributed 4_953, and `edit_file` grew
    /// 1_588 -> 4_323 absorbing its eight markdown params. The 2_223 that actually
    /// went is the duplicated envelope: one `description`, one set of four path
    /// aliases, one `anyOf` required-branch block, one tool-name entry.
    ///
    /// Set to the exact measured total, per the rule above — the 2_223 of headroom
    /// this pass created is removed rather than banked, because headroom is precisely
    /// what stops the ratchet biting on the next added byte.
    /// **Raised 2026-09-03, 55_421 → 55_519 (+98) — `librarian`'s `doctor` clause
    /// now names `claim_liveness`, the check this feature adds.**
    ///
    /// The +98 was first measured against the PRE-collapse 56_735 surface and is
    /// re-measured here against the post-collapse 55_421 one, because the two are
    /// different sums and a carried-forward delta is arithmetic on a number that no
    /// longer exists. It happens to be 98 both times — `librarian`'s description is
    /// the only thing this feature touches and the collapse did not move it — but
    /// that is a measured result, not a derivation. Report run 2026-09-03:
    /// TOTAL (21 tools) = 55_519.
    ///
    /// `doctor` already runs it; the check added immediately before this one,
    /// `non_terminal_status_with_fix_anchor`, shipped on none of the three prose
    /// surfaces that describe `doctor`, so an agent had no way to learn it existed
    /// short of reading the `scan_*` functions directly
    /// (`docs/issues/archive/2026-09-02-doctor-doc-surfaces-describe-six-of-its-twenty-three-checks.md`).
    /// Naming `claim_liveness` here is exactly "an action no agent could discover"
    /// from the policy below. There was zero headroom before this change too, so a
    /// raise was unavoidable once the clause was trimmed as far as it would go
    /// without losing the fact that the remedy differs by outcome (dead session vs
    /// unresolvable host).
    ///
    /// **Raised 2026-09-03, 55_519 → 56_276 (+757) — MCP tool annotations on the 17 tools
    /// whose behaviour differs from the MCP defaults.** They let a CLIENT gate destructive
    /// calls, and stop the nine pure readers being given destructive-by-default treatment,
    /// without a byte of protective prose in any description.
    ///
    /// **This raise was meant to be funded, was not, and the reason is worth more than the
    /// bytes.** The plan was to pay for it by trimming `librarian`'s `fix` description (980
    /// chars) to a pointer at `get_guide("librarian")` § *doctor repairs*, which carries
    /// `serves: librarian.doctor`. The trim was written and measured at a net −17 — then
    /// reverted, because
    /// `librarian::adapter::tests::doctor_results_route_away_from_librarian_so_fix_modes_stay_in_the_schema`
    /// reds on it: `relevant_guide_topic` picks the topic from the RESULT, and a real doctor
    /// result names tracker paths (128 of 138, measured 2026-08-31), so that section is
    /// never consulted on a doctor call. The identical move had already shipped once
    /// (`d94dd53d`) and been reverted (`c7d66f94`). The test exists to stop a third attempt
    /// and it stopped this one — its own "mutations that must kill this" names the change.
    ///
    /// The lesson is narrower than "don't move prose": **a `serves:` marker proves the
    /// section is DECLARED, not that the call REACHES it.** Routing is chosen from the
    /// result, so the destination can be a different topic entirely. Check
    /// `relevant_guide_topic` for the tool, not just the marker on the section.
    ///
    /// "Find the bytes" held; there were none to find there. The addition is owed on its own
    /// merits, so it is taken as a raise rather than deferred.
    ///
    /// **The total now counts a THIRD component.** `advertised_surface` returns
    /// `annotation_chars` beside description and schema, because `list_tools` attaches
    /// annotations after `input_schema()` returns, and a payload this gate cannot see is
    /// one that can grow without limit — the failure its own doc comment warns about.
    /// Report run 2026-09-03: TOTAL (21 tools) = 56_276
    /// (desc 6_997 / schema 48_522 / annot 757).
    ///
    /// **Raised again 2026-09-03, 56_276 → 56_476 (+200) — `doc`'s `force` now advertises
    /// the `delete`/`graft` dry-run gate (SM-2, narrow scope).** Both actions destroyed on
    /// their first call; they now return a preview of what would be destroyed and require
    /// `force=true` to apply.
    ///
    /// The +200 is the *discoverability* half and is not optional: without it a caller
    /// receives a dry run with nothing in the schema explaining why, which is a worse
    /// failure than the one the gate prevents.
    ///
    /// **Blast radius was measured before shipping, and it is what chose the scope.**
    /// Over the same 30-day window `delete` ran **15** times and `graft` **once**, against
    /// `update`'s **2,555**. So the gate is on the two rare irreversible actions and NOT on
    /// the frequent write actions, where a per-call round-trip would cost far more than the
    /// prose it could retire — an `@ack_*`-style handle is minted per call, not per session,
    /// and at session grain `server_instructions` already does the job for free. Report run
    /// 2026-09-03: TOTAL (21 tools) = 56_476 (desc 6_997 / schema 48_722 / annot 757).
    ///
    /// 2026-09-04, +37 → 56_513 (desc 6_997 / schema 48_759 / annot 757). `doc`'s `filter`
    /// description gained the `rel_path` contract: values are repo-relative, and the four
    /// ordering ops are refused rather than answered. The bytes buy a correctness
    /// statement, not a convenience — `rel_path` is an alias onto the absolute `abs_path`
    /// column, so before `b0d5ea33`'s fix nine of its ten ops compared unrelated strings
    /// and returned a clean, error-free, wrong result in BOTH directions (`eq`/`prefix`
    /// matched nothing, `ne`/`nin` returned the rows they excluded). The gross addition was
    /// 180; 143 of it was paid for on the spot by compressing the same description's
    /// `LIKE '%v%'` / `LIKE 'v%'` SQL idioms — which were verbose AND, for `rel_path`
    /// specifically, describing a comparison that no longer happens.
    ///
    /// 2026-09-04, +61 → 56_574. `doc`'s `semantic` description had to stop promising
    /// "One chunk per artifact": `find` now passes `max_per_artifact = 2` (BL-72), so a
    /// single document can occupy TWO items on one page with different `matched` spans.
    /// The bytes buy a shape statement, not advice — a caller that assumes one item per
    /// artifact will mis-count a page or dedupe away the better chunk, and nothing in
    /// the response would look wrong. Gross addition was 85; 24 was paid on the spot by
    /// compressing the same description's "not the file's opening lines" to "not the
    /// file's head", which says the same thing.
    /// 2026-09-05, +72 → 56_646 (desc 7_060 / schema 48_829 / annot 757). `librarian`
    /// gained a `status` action: is a reindex running, and how far along? The bytes buy
    /// an OBSERVABLE that did not previously exist anywhere. A long
    /// `reindex(reembed=true)` published nothing any observer could reach, and during a
    /// re-embed every side effect is flat — `upsert` is idempotent on `chunk_id`, no new
    /// chunk rows appear for unchanged content, the `embedded_sha256` stamp lands after
    /// the loop — so a healthy 40-minute run and a wedged one were the same observation.
    /// Measured 2026-09-04: a 28,379-vector run was diagnosed "wedged" in writing, from
    /// six separate proxies, every one consistent with a working run.
    ///
    /// The description clause is not optional and could not have been traded away:
    /// `action_contract` declares `librarian` an **Inventory**, so `under_reported`
    /// requires the description to name every action in the enum — and its own message
    /// is the argument for these bytes, that "an omitted action is one it never learns
    /// exists". For a diagnostic that is the whole of its value.
    ///
    /// Gross addition was 79 (70 description + 9 for the schema enum entry); 7 was paid
    /// on the spot inside `link_scan`'s own clause, which said "cites edges" twice in
    /// one sentence. Nothing was taken from a NEIGHBOURING action's description to fund
    /// this one: trimming prose I am not changing, to pay for prose I am, degrades a
    /// surface on the quiet and hides the true cost of the addition in the diff.
    ///
    /// 2026-09-07, +450 → 57_096. `doc(append_entry)` gained `index_row` +
    /// `index_after_line`, which write a ledger's index-table row in the SAME file write
    /// as the section. The bytes buy REACHABILITY and nothing else: `Args` has no
    /// `deny_unknown_fields`, so before these were declared a caller passing `index_row`
    /// got `Ok` with no row and no error — the capability existed in
    /// `allocate_entry_id` and could not be used, which is `IC-3` exactly.
    ///
    /// What they close is a window no caller discipline can: the row cannot be written
    /// FIRST, because the allocator counts `| PREFIX-N |` as a claimed id and it would
    /// consume the number it names — so a second call always leaves the entry row-less
    /// in between. Measured 2026-09-07: 21 of 49 guarded ledgers keep a row table, so
    /// this is not a minority shape.
    ///
    /// Gross addition was 870; **420 was paid on the spot** by cutting my own two new
    /// descriptions to their operative facts — `{id}` substitution, both-or-neither,
    /// first-match-trimmed anchor, and that a missing anchor writes nothing. The
    /// rationale above lives in the code comment and the bug file, not on a surface every
    /// session pays for on every request. Nothing was taken from a neighbouring
    /// description, per the rule below.
    ///
    /// **57_096 → 57_296 (2026-09-08, +200): the preamble sentinel, named where a caller
    /// reads.** `heading: "^"` targets the text before the first heading. It shipped
    /// 2026-08-21, is tested end to end, and was named on no caller-facing surface — so a
    /// session met three correct refusals in a row, concluded the region was unreachable by
    /// any sanctioned path, edited around the librarian guard with `python3`, and published
    /// that false conclusion in a commit message. Being tested end-to-end is precisely why
    /// it was expensive: the feature works, nothing fails loudly, and the only observable is
    /// a caller doing something worse.
    ///
    /// Gross addition was 462; **262 was paid on the spot** by cutting all three
    /// descriptions to their operative facts — the token, the region's name, and
    /// `action="edit"` only. Why the region is unaddressable, and why `insert_before` on the
    /// first heading already covers appending, live in the bug file and in
    /// `PREAMBLE_SENTINEL`'s own doc comment, not on a surface every session pays for on
    /// every request. The remaining 200 buys the sentinel on all three call shapes
    /// (`edit_file` single, `edit_file` batch, `doc`'s `body_edits`); dropping any one
    /// reintroduces the gap for that shape. The two ERROR texts carry the fuller sentence
    /// and cost nothing here — they are runtime messages, not schema, and they reach the
    /// caller who is already failing at exactly this.
    /// docs/issues/archive/2026-09-08-the-preamble-sentinel-is-absent-from-every-surface-a-caller-reads.md
    ///
    /// **Ratcheted DOWN 2026-09-03… → 2026-09-10, 57_296 → 56_485 (−811), by removing the
    /// top-level `anyOf` path-alias block from all seven path-requiring tools.** These
    /// bytes are not a saving that was earned by trimming prose — they were *unshippable*.
    /// The Anthropic Messages API rejects `input_schema` carrying `oneOf`/`allOf`/`anyOf`
    /// at the top level, so a client must drop the whole tool rather than forward it; the
    /// 811 chars bought seven tools being invisible to any session on a non-sanitizing
    /// client. The path alternation they stated is now enforced only by
    /// `require_path_param` (`src/fs/mod.rs`) and gated by
    /// `no_tool_schema_declares_a_top_level_combinator`.
    ///
    /// The headroom is removed rather than banked, per the rule above. Report run
    /// 2026-09-10: TOTAL (21 tools) = 56_485.
    ///
    /// **56_485 → 56_492 (2026-09-10, +7): `doctor` named on the shared `scope` clause.**
    /// `doctor`'s `scope` argument was accepted and consumed by the tool, but the shared
    /// `scope` clause on `librarian`'s schema never named `doctor` among the actions it
    /// covers — so a caller reading the schema alone had no signal that the argument does
    /// anything for this action (2026-09-09 whole-branch review round 2, I4). Gross
    /// addition was 7 (`/doctor` appended to the action list); nothing was paid on the
    /// spot — the clause was already at its operative-facts minimum, and trimming a
    /// neighbouring action's coverage to fund this one is the thing this log exists to
    /// forbid. docs/issues/archive/2026-09-09-doctor-accepts-a-scope-argument-and-never-reads-it.md
    ///
    /// **56_492 → 56_548 → 56_492 (2026-09-10, +56 then −56): a documented exception,
    /// then the fix that removed the thing it documented.** The `fix` param's schema said
    /// every fix "is a DRY RUN until confirm=true" without qualification while
    /// `reseat_worktree` never read `confirm` at all, so 56 chars bought
    /// `" (reseat_worktree: applies immediately, ignores confirm)"` mid-clause
    /// (2026-09-09 whole-branch review round 2, I1). Later the same day
    /// `reseat_worktree` was given a real dry-run branch, which made the warning FALSE,
    /// and it came out again.
    ///
    /// **The 56 came back by fixing the mechanism, not by trimming the warning — and the
    /// difference is the whole reason this entry survives its own round trip.** A reader
    /// scanning for reclaimed bytes must not read this as a precedent for shortening an
    /// operative fact to fund something else, which is what the rule above forbids; the
    /// warning was not shortened, it was made untrue. The general form is worth having on
    /// this surface: **documenting a defect costs schema budget every session pays for on
    /// every request, so a doc-only fix for a code defect is a rental, not a settlement.**
    /// docs/issues/archive/2026-09-10-reseat-worktree-applies-immediately-and-drops-confirm.md
    ///
    /// **The `+7` entry above was authored against the 57_296 baseline** on
    /// `doctor-per-project-isolation` and re-based onto the −811 ratchet when that branch
    /// merged on 2026-09-10. Its GROSS cost (+7) is what the addition actually bought and
    /// is unchanged by the rebasing; only the endpoints moved, and they are restated from
    /// the ratcheted base so the log reads as one sequence rather than two that disagree
    /// about where they start. Every figure here was re-measured by a report run rather
    /// than carried across the merge or derived by arithmetic — including the return to
    /// 56_492, which the run confirms rather than the subtraction implying.
    ///
    /// Report run 2026-09-10 after the `confirm` fix: TOTAL (21 tools) = 56_492,
    /// headroom 0.
    ///
    /// **Ratcheted DOWN 2026-09-10, 56_492 → 54_873 (−1_619), by collapsing duplicate
    /// alias properties out of eight tools' schemas.** `create_file`, `edit_file`,
    /// `edit_code`, `grep`, `read_file`, `call_graph`, `references` and `symbol_at`
    /// each used to declare a second schema property purely to spell an alias
    /// (`file_path`/`relative_path`/`name_path` and friends) — roughly 26 such
    /// properties across the eight tools, each one a full property block (name, type,
    /// description) paid on every advertised surface for a fact that is really "this
    /// argument has two spellings". The Anthropic Messages API rejects a top-level
    /// `anyOf`/`oneOf`/`allOf` in `input_schema` (the same constraint the 57_296 →
    /// 56_485 entry above hit for path alternation), so a schema-level union was never
    /// shippable either — the honest fix was to drop the surface entirely and repair
    /// aliases at runtime via `Tool::param_aliases()` (`src/tools/core/param_alias.rs`),
    /// which normalizes an alias to its canonical key before the tool ever sees `Args`.
    /// This is not a saving earned by trimming prose: the deleted properties were
    /// redundant schema, not description budget, and the bytes bought nothing a caller
    /// couldn't already get from the alias resolving silently at call time. Per the rule
    /// above, the headroom this freed is removed, not banked. Report run 2026-09-10:
    /// TOTAL (21 tools) = 54_873, headroom 0.
    ///
    /// **Ratcheted UP 2026-09-10, 54_873 → 55_056 (+183), for `scope`'s `Scope::parse`
    /// silent-fallback mismatch.** `symbols`, `references`, `semantic_search` and `index`
    /// each declared `"scope"` as a bare `"type": "string"` — no `enum` — while their
    /// shared runtime (`crate::library::scope::Scope::parse`) silently coerces ANY
    /// unrecognized string to `Project`, so a caller who mistyped `scope="libary"` got a
    /// project-scoped result with no error and no advisory. A flat `enum` cannot express
    /// the real accepted set honestly: `lib:<name>` is an open-ended prefix, not a fixed
    /// member, and a bare enum would falsely reject every valid library name. Each
    /// property now carries a NESTED `oneOf` (`{"enum":[...]} | {"pattern":"^lib:.+$"}`)
    /// — nested, not root-level, so `no_tool_schema_declares_a_top_level_combinator`
    /// (which exists because the Anthropic Messages API rejects only ROOT `oneOf`) stays
    /// satisfied. `index`'s accepted set is narrower than the other three (`"project"` or
    /// `lib:<name>` only — never `"libraries"`/`"all"`), so its `oneOf` uses `{"const":
    /// "project"}` rather than the 3-member enum the other three share, which is most of
    /// the per-tool byte variance. This is a genuinely owed cost, not reclaimable
    /// elsewhere: the alternative (leaving the mismatch undocumented in the schema) is
    /// the exact defect this batch exists to fix. Report run 2026-09-10: TOTAL
    /// (21 tools) = 55_056, headroom 0.
    ///
    /// **Ratcheted UP 2026-09-11, 55_056 → 55_355 (+299), because the entry above
    /// documented the schema half of the fix but not the runtime half.** The nested
    /// `oneOf` only stopped a client that validates its own tool schema before
    /// sending — probed live: `references(scope="umbrella", ...)` returned identical
    /// results to no `scope` at all, so nothing client-side was actually enforcing it.
    /// The defect was `Scope::parse` (`src/library/scope.rs`) itself: it took `Option<&str>
    /// -> Self` and could not fail, so ANY unrecognized string — not just the ones a
    /// `oneOf` happens to catch — silently coerced to `Scope::Project`. Fixed at the
    /// source: `parse` now returns `Result<Self, String>`, and its three tool-argument
    /// call sites (`symbols`, `references`, `semantic_search` — `list_overview` is
    /// `symbols`' own path, not a fourth caller) map `Err` to a `RecoverableError`
    /// naming the rejected value. `index` shares the same parser but has a narrower
    /// accepted set (no `libraries`/`all`), so its call site additionally rejects those
    /// two post-parse with its own hint (`INDEX_SCOPE_ACCEPTED_HINT`) rather than reusing
    /// `SCOPE_ACCEPTED_HINT` — otherwise its schema would still be lying about what it
    /// accepts. The +299 bytes are one added clause per schema (all four `scope`
    /// descriptions, plus `index`'s, now state in one clause that this `scope` is a
    /// different axis from `doc`/`librarian`'s `scope`) — the cross-reference
    /// previously existed only in a runtime response hint (`src/prompts/mod.rs`),
    /// never in the schema a caller actually reads before calling. Report run
    /// 2026-09-11: TOTAL (21 tools) = 55_355, headroom 0.
    ///
    /// **Ratcheted DOWN 2026-09-11, 55_355 → 55_093 (−262), by collapsing `symbols`'
    /// four name-ish properties to two.** `symbols` advertised `name`, `query`,
    /// `symbol` AND `name_path` for two concepts — substring match and exact
    /// name-path — with two of the four describing themselves as aliases of the
    /// other two. `query` and `name_path` are now declared via
    /// `Tool::param_aliases()` (`("query","name")`, `("name_path","symbol")`) and
    /// deleted from the schema, which is the same trade the −1_619 entry above made
    /// for eight other tools. DERIVATION, not arithmetic on a remembered number:
    /// `symbols` is the only tool whose `description()` or `input_schema()` this
    /// change touches, so the whole −262 is its row (2_222 → 1_960). −6 of it is the
    /// literal `query/` leaving the one-line description (114 → 108 chars, counted);
    /// the other −256 is schema — two deleted property blocks, plus the "(alias of
    /// query)" / "Alternative to query" clauses the two survivors no longer need,
    /// plus `kind`'s "Ignored when name_path is given.", which stopped being true:
    /// `kind` now applies in BOTH modes. The bytes bought nothing a caller could not
    /// already get from the alias resolving at call time — and they bought something
    /// worse than nothing, because `call()` read the exact-vs-substring MODE off
    /// which of the four keys were PRESENT rather than off the one that supplied the
    /// pattern, so a key that lost the precedence race still flipped the mode and
    /// silently discarded `kind`. Per the rule above, the freed headroom is removed,
    /// not banked. Report run 2026-09-11: TOTAL (21 tools) = 55_093, headroom 0.
    ///
    /// **Ratcheted DOWN 2026-09-11, 55_093 → 55_081 (−12), by removing two aliased
    /// canonicals from `required`** (`edit_code.symbol`, `grep.pattern` — see
    /// `no_declared_alias_canonicalises_to_a_required_param` for the contract). Two
    /// rows move and they move in OPPOSITE directions, which is why this entry
    /// derives the figure rather than restating it. `edit_code`: schema 2_000 →
    /// 2_001, i.e. **+1** — `"required":["symbol","action"]` → `"required":["action"]`
    /// drops the 9 bytes `"symbol",`, and `symbol`'s own description gains the 10
    /// bytes `REQUIRED. ` that now carry the obligation. `grep`: schema 1_189 →
    /// 1_176, i.e. **−13** — `pattern` was the only entry, so the whole
    /// `"required":["pattern"],` key goes (23 bytes) against the same +10 on
    /// `pattern`'s description. +1 − 13 = −12, which is the observed total delta
    /// exactly; no third row is involved. The saving is incidental and is removed
    /// rather than banked per the rule above — the point of the change is the
    /// contract, not the bytes. Report run 2026-09-11: TOTAL (21 tools) = 55_081,
    /// headroom 0.
    ///
    /// **Ratcheted UP 2026-09-12, 55_081 → 55_382 (+301), by collapsing `symbols`'
    /// LAST two name properties to one.** `symbols` advertised `name` (substring)
    /// and `symbol` (exact name-path), so the KEY a caller reached for still chose
    /// the matching ALGORITHM — the shape `8b396343` removed for `is_name_path`,
    /// surviving one layer up. `symbol` is now a third declared alias of `name`
    /// (with `query` and `name_path`), the mode comes from the VALUE (`/` present),
    /// and a new boolean `exact` is the two-way override.
    ///
    /// DERIVATION — and it needs two subtractions, not one, because the constant
    /// and the tree had already drifted apart before this change. A report run on
    /// this tree with `symbols.rs` reverted to HEAD measured TOTAL = 55_067, i.e.
    /// **headroom 14** against the 55_081 above: someone shaved 14 chars without
    /// lowering the constant. So the GROSS cost of this change is 55_382 − 55_067 =
    /// **+315**, and the +301 in the heading is that gross figure net of the 14
    /// chars of unbanked headroom this entry also removes, per the rule above.
    ///
    /// All of the +315 is `symbols`' own row (1_960 → 2_275); no second row moves.
    /// −7 is the literal `/symbol` leaving the one-line description (108 → 101,
    /// counted). The other +322 is schema, and it is three property blocks, each
    /// measured as serialized JSON rather than estimated: `name` 74 → 282 (+208,
    /// it now has to state the value-shape rule and name its override), `symbol`
    /// 88 → 0 (−88, deleted), `exact` 0 → 202 (+202, added). 208 − 88 + 202 = 322,
    /// which is the observed schema delta exactly.
    ///
    /// **The `exact` +202 is owed, not decoration** — § *Parsers Over a Namespace*
    /// says a parser over a namespace owes an escape, and the value-shape rule
    /// makes two inputs unrepresentable without one: an exact match on a bare
    /// top-level name (`exact=true`), and a substring search for a value that
    /// legitimately contains `/` (`exact=false`). One boolean covers both
    /// directions, so nothing is left to document as a cost at the refusal site.
    /// Report run 2026-09-12: TOTAL (21 tools) = 55_382, headroom 0.
    ///
    /// **Ratcheted UP 2026-09-12, 55_382 → 55_711 (+329), by renaming `edit_file`'s
    /// `content` to `body` and saying at both read surfaces which is which.** The
    /// rule is derivable rather than a vocabulary: a tool's text parameter is `body`
    /// when the tool also takes a contrasting sibling, `content` otherwise.
    /// `edit_file` has `frontmatter`, `edit_code` has `attributes` and `doc` has
    /// frontmatter — all three are `body`; `create_file` and `memory` have no such
    /// sibling and correctly keep `content`. `edit_file` was the one tool on the
    /// wrong side, and its own schema already admitted so: the deleted description
    /// read *"new content … (body only — heading preserved on replace)"*.
    ///
    /// DERIVATION. `edit_file` is the only row that moves (4_184 → 4_513), its
    /// `description()` is untouched, and both property blocks were measured as
    /// serialized JSON: top-level `content` 142 → `body` 296 (**+154**), and the
    /// `edits[]` ITEM's `content` 28 → 203 (**+175**). 154 + 175 = 329, the observed
    /// total delta exactly.
    ///
    /// **The +175 buys a non-rename, and that is the point.** `edits[]` items keep
    /// `content` — an item carries no `frontmatter` sibling, so the rule does not
    /// reach it, and `normalize_params` rewrites top-level keys only and could not
    /// repair a renamed item key anyway. Undocumented, that asymmetry reads as drift
    /// to the next reader and invites a "consistency" fix that would break every
    /// batch caller silently. Both descriptions were cut once after the first
    /// measurement (+529 → +329) to drop implementation detail a CALLER cannot act
    /// on; what remains is the rule and the exception, which is what a caller needs
    /// to predict the surface. Report run 2026-09-12: TOTAL (21 tools) = 55_711,
    /// headroom 0.
    ///
    /// **Ratcheted UP 2026-09-12, 55_711 → 55_740 (+29), by declaring
    /// `"additionalProperties": false` on `doc`'s `event.source` object** — the
    /// caller-facing half of a fix that added `#[serde(deny_unknown_fields)]` to
    /// `event_create::SourceArg`. The attribute alone would have refused a call the
    /// published schema still permitted, which is the same schema/code contradiction
    /// the fix closes, pointing the other way; the pair must ship together.
    ///
    /// DERIVATION. Both ends measured on this tree, because the previous entry
    /// records the constant and the tree drifting apart once. Baseline report run =
    /// 55_711 — equal to the constant, so unlike that entry there is no unbanked
    /// headroom to net out and gross equals net. `doc` is the only row that moves
    /// (18_552 → 18_581), all of it schema (17_130 → 17_159); `desc` is unchanged at
    /// 1_422. The +29 is the serialized JSON `,"additionalProperties":false` and
    /// nothing else.
    ///
    /// **29 chars is what the promise costs to keep, and the alternative was not
    /// cheaper.** `event` already declared the same key and did not enforce it for
    /// months; `event.source` deserialises through its own type, so its parent's
    /// strictness does not reach it. Dropping this line would have left that second
    /// site silently discarding a caller's typo — the defect being fixed, one level
    /// down. Report run 2026-09-12: TOTAL (21 tools) = 55_740, headroom 0.
    ///
    /// **Ratcheted UP 2026-09-14, 55_740 → 55_977 (+237), to correct `index_row` and
    /// `index_after_line`, whose descriptions stated a `both-or-neither` coupling the code
    /// had stopped honouring.** `append_entry.rs`'s `(Some(row), None)` arm defers a row with
    /// no per-call anchor to the artifact's declared `snapshot_anchor`, and
    /// `a_declared_snapshot_anchor_places_the_row_at_the_blocks_tail` pins that — so
    /// `index_row` alone is legal and the published schema said it was not.
    ///
    /// DERIVATION. Baseline report run = 55_740, equal to the constant, so headroom was 0 and
    /// gross equals net. `doc` is the only row that moves (18_581 → 18_818), all of it schema;
    /// `desc` unchanged at 1_422. Both property descriptions measured as serialized JSON:
    /// `index_row` 176 → 294 (**+118**) and `index_after_line` 173 → 292 (**+119**). 118 + 119
    /// = 237, the observed total delta exactly. Report run 2026-09-14: TOTAL (21 tools) =
    /// 55_977, headroom 0.
    ///
    /// **What the bytes bought is a schema that was WRONG rather than merely terse, and the
    /// cost of leaving it is measured rather than argued.** On 2026-09-14 a session read this
    /// string, believed a bug file's instruction to *prefer the schema, because it is generated
    /// from the code* — it is not; it is the hand-written literal a few lines up — and
    /// propagated `both-or-neither` into four prescriptive surfaces across two repos in one
    /// afternoon, including the failure text of a guard added that same day to stop exactly
    /// this drift (`context-injection-session-log:F-10`). `index_row_description_names_every_way_to_anchor_a_row`
    /// now couples the string to the arms so the next divergence reds here.
    ///
    /// **Cut once after the first measurement, +575 → +237**, on the precedent two entries
    /// above: dropped the `patch={"extra": …}` call shape (a caller can get that from the
    /// refusal, which names it) and the *NOT symmetric* restatement, which belongs on the
    /// sibling key and is stated there. Also deleted rather than kept: the original's *"usually
    /// the table separator"*, which is **actively wrong** — one live ledger repeats
    /// `|---|---|---|` nine times, so that anchor silently places a `W-N` row into the `F-N`
    /// table (`context-injection-session-log:F-9`). That deletion is a correctness fix that
    /// happens to save bytes, not a trim.
    /// **Ratcheted UP 2026-09-17, 55_977 → 56_817 (+840), for the 18th `doc` action,
    /// `rekey_prefix`.** It is the surface `update_entry`'s `id` refusal points at: entry ids
    /// key `entry_cite` rows, so re-keying one through a field patch strands its citations —
    /// correct, and its remedy ("append a new entry and mark this one superseded") does not
    /// repair a prefix collision, which is what
    /// `docs/issues/archive/2026-09-02-prefix-t-collides-again-with-the-zero-padding-protection-gone.md`
    /// has been blocked on three times.
    ///
    /// DERIVATION, and the baseline is MEASURED rather than read off this log. Report run in
    /// a detached worktree at `6d5cc540`: TOTAL (21 tools) = 55_977, `doc` = 18_818
    /// (desc 1_422 / schema 17_396) — equal to the constant, so headroom was 0 and gross
    /// equals net. With the change: TOTAL = 56_817, `doc` = 19_658 (desc 1_613 /
    /// schema 18_045). **`doc` is the only row that moves, and 18_818 + 840 = 19_658**, so
    /// the whole delta is this change and none of it is drift elsewhere.
    ///
    /// Split: desc **+191** (one sentence naming the action, required by
    /// `tool_descriptions_name_every_action_they_claim_to_enumerate` — a description that
    /// promises an inventory and omits an action leaves an agent unable to learn it exists).
    /// Schema **+649**, of which 484 is genuinely new — `from` 186, `to` 283, the enum entry
    /// 15, all measured as serialized JSON — and the remaining 165 extends three existing
    /// descriptions (`force`, `fields`, `id`) to route to the new action.
    ///
    /// **What the bytes bought, in the one case where it is not the new capability:** the
    /// 165. `fields`' description said *"`id` is rejected — entry ids key entry_cite rows, so
    /// re-keying one would strand its citations."* True of `update_entry` and, from this
    /// commit, misleading — its implication is that re-keying is impossible, which is exactly
    /// what this action overturns. A schema that describes a capability as unavailable is the
    /// `cluster/doc-contradicted-by-code` shape, and no reference check reaches prose.
    ///
    /// **Cut before measuring, not after:** `from` and `to` were first written at 175 and 295
    /// serialized chars. Dropped from `to` the fact that an over-long prefix is *"accepted
    /// into frontmatter"* — a caller cannot act on it and the consequence that matters is
    /// kept: it is honoured by the allocator and INVISIBLE to the citation scanner, which is
    /// the silent half.
    ///
    /// **Ratcheted UP 2026-09-24, 56_817 → 56_972 (+155), for `run_command`'s `effect`
    /// property (#56).** Measured, not estimated: `tool_surface_report_lengths` before
    /// reports TOTAL 56_817 with `run_command` schema 970; after, 56_972 and 1_125.
    /// **`run_command` is the only row that moves, and 970 + 155 = 1_125**, so the whole delta
    /// is this property. What the bytes buy: the one field that lets telemetry tell
    /// `run_command "ls"` from `run_command "git reset --hard"`, plus the four words *"takes
    /// no lock"* — the operator ruling a caller would otherwise read the property as
    /// contradicting.
    ///
    /// **Ratcheted UP 2026-09-30, 56_972 → 57_150 (+178), for `edit_code`'s `reindent`
    /// property (acf3e131).** Measured, not estimated, `tool_surface_report_lengths` on a clean
    /// worktree at HEAD against the working tree: TOTAL 56_916 before, 57_150 after, and
    /// **`edit_code` is the only row that moves: schema 2_001 → 2_235 (+234)**; the description
    /// and annotation columns are identical. The budget rises +178 and the surface +234 because
    /// the old budget had 56 of headroom. What the bytes buy: the one switch that lets a caller
    /// say "my indentation is final". Without it `insert`/`replace` re-base the whole body onto
    /// the target's column, so a method plus a top-level class, both written at the left margin,
    /// nest the class inside the enclosing one. In Python that is still valid code, so nothing
    /// reports it: pytest silently collected 48 of 54 tests in the reported incident.
    ///
    /// **Ratcheted UP 2026-10-08, 57_150 → 57_491 (+341), for shrink refusal on
    /// `edit_code(replace)` and `create_file(overwrite)`.** The report test measured
    /// 57_713 before shortening the new descriptions, then 57_491. The bytes buy
    /// two explicit `force` switches, their size thresholds, and the separate
    /// overwrite requirement. Removing that guidance would hide how to acknowledge
    /// an intentional reduction; both tools now refuse instead of silently writing.
    ///
    /// **Ratcheted UP 2026-10-31, 57_607 → 57_688 (+81), for `grep`'s `time_budget_ms`.**
    /// Measured by the failing `tool_surface_under_budget` itself: TOTAL 57_688 with the
    /// property, 57_607 without. What the bytes buy: the one input that lets a caller raise
    /// (or, in a test, zero) the walk's wall-clock budget; the description was already cut to
    /// `Walk wall-clock ms (default 20000)` and the `default` key dropped before measuring.
    /// Bug 731747939c0bb764.
    ///
    /// **Ratcheted UP 2026-10-10, 57_491 → 57_607 (+116), for the librarian param-honored
    /// sweep's labels and `update_entry`'s `key` addressing.** Measured, not estimated:
    /// `tool_surface_report_lengths` at the tip `f2b30bf7` reports TOTAL 57_491 (headroom 0)
    /// with `doc` schema 17_989 and `librarian` schema 8_371; with the change, TOTAL 57_607,
    /// `doc` 18_017 (+28) and `librarian` 8_459 (+88). **Those two rows are the only ones
    /// that move, and 28 + 88 = 116.** What the bytes buy: `doc`'s +28 names the `key` that
    /// addresses a row with no `id` (`entry_id`); `librarian`'s +88 is the
    /// `<action>/<action>:` labels on `write`, `root`, `old_root`, `new_root`, `confirm` and
    /// `limit`, which put 9 more action/key pairs under the sweep (30 → 39) and clear five of
    /// the thirteen keys it could not read. The first draft was +239; the rewrites that only
    /// restated a description were cut before measuring.
    ///
    /// **Lowered 2026-11-13, 57_688 → 57_665 (−23), returning bytes.** The `doc` schema texts
    /// for `entry_collection`, `id_prefix` and `anchor_heading` and the `doc` description were
    /// reworded to say that a params `append_entry` writes its section (`title`, `body` and
    /// `anchor_heading` required) and that the id counts the frontmatter high-water mark; the
    /// rewrite came out shorter. Measured: `tool_surface_report_lengths` reports TOTAL 57_665
    /// (headroom 0); the `doc` row is 19_692 (description 1_625, schema 18_067), 23 below its
    /// previous total, and no other row moves.
    ///
    /// **Lowered 2026-11-13, 57_665 → 57_664 (−1), returning a byte.** The `doc` schema text for
    /// `cites` was reworded to say that each ref is written into the entry as grammar text and
    /// that a ref into another repository needs its committed name; it came out one character
    /// shorter (278 → 277). Measured: `tool_surface_report_lengths` reports TOTAL 57_664
    /// (headroom 0).
    ///
    /// **Lowered 2026-11-17, 57_664 → 57_574 (−90), returning bytes.** The `doc` schema texts
    /// for `id`, `src_id` and `dst_id` were reworded to say that a key or `[[key]]` is accepted
    /// besides a 16-hex id: `id` (the replaced tail) 64 → 64 characters, `src_id` 24 → 22, `dst_id` 29 → 27.
    /// Measured: `tool_surface_report_lengths` reports TOTAL 57_574 (headroom 0). The tip before
    /// the change measured 57_578 (headroom 86: earlier rewordings had come out shorter without
    /// lowering this constant), so 86 of the 90 returned bytes were headroom already free and 4
    /// are this change; the `doc` row (19_605 → 19_601) is the only one that moves.
    ///
    /// **Kept 2026-11-19, 57_574, after nine `doc` actions left the advertised list.** `doc`
    /// advertises 9 of its 18 actions in `list_tools` now (`1d1ceccbb`); the other nine and the 17 parameters only they use are
    /// out of the advertised schema. Measured: `tool_surface_report_lengths` reports TOTAL
    /// 57_443 (headroom 131) before and 55_008 (headroom 2_566) after, 2_435 characters
    /// freed: 2_351 are the nine enum entries (94) plus the 17 parameters (2_257), measured
    /// on the callable schema before the change, and 84 are hidden action names stripped
    /// from the labels of kept parameters. **`doc` is the only row that moves: schema
    /// 18_119 → 15_684, row 19_601 → 17_166**; descriptions (7_003) and annotations (757)
    /// are identical. The constant is NOT lowered: the freed room is headroom for the next
    /// project (later additions to the tool surface), not a ratchet to spend. The nine
    /// actions stay callable: the door, the MCP call path and `codescout py` accept all 18.
    ///
    /// **Kept 2026-11-19, 57_574, after seven description edits and one nested property left
    /// the advertised `doc` schema.** `DOC_TEXT_EDITS` (`src/librarian/advertised.rs`) removes
    /// the references to hidden parameters and the clauses for hidden actions from `limit`,
    /// `force`, `augment`, `augment.prompt` and `augment.params`, and `DOC_HIDDEN_NESTED`
    /// removes `augment.params_path`, which `create` always refuses; all on the advertised copy
    /// only. Measured: `tool_surface_report_lengths` reports TOTAL 53_843 (headroom 3_731),
    /// 1_165 characters below the entry above; the `doc` schema 15_684 → 14_519, row
    /// 17_166 → 16_001; no other row moves. The constant is NOT lowered, for the reason given
    /// above.
    // cap-class: NOT_A_CAP — test-only ratchet on the advertised tool surface; it bounds no runtime path
    const TOOL_SURFACE_CHAR_BUDGET: usize = 57_574;

    #[tokio::test]
    async fn tool_surface_under_budget() {
        let (_dir, server) = make_server().await;
        let rows = advertised_surface(&server);
        let total: usize = rows.iter().map(|(_, d, s, a)| d + s + a).sum();
        // FLOOR FIRST, and it is not decoration: the ceiling below is monotone under
        // REMOVAL. An empty registry sums to 0 and passes it, and every tool that
        // disappears makes it MORE comfortable — so the assertion that reads like a
        // guard is precisely blind to a registry that shrank. Both sibling gates in
        // this module carry `server.tools.len() >= 15`; this one did not until
        // 2026-09-11, which is the `total <= CEILING`-with-no-floor shape CLAUDE.md
        // § Testing Discipline records as a measured prior defect.
        //
        // Deliberately NOT `total > 0`: that is the OTHER half of the same recorded
        // defect and one surviving tool satisfies it. The ROW COUNT is what
        // discriminates, because the failure being guarded is a registry that lost
        // members, not a surface that emptied.
        //
        // 15 rather than today's population (19 lean / 21 default) on purpose: a
        // floor equal to the current count reds on every deliberate removal, which
        // trains the next person to raise it without looking at why it fired.
        assert!(
            rows.len() >= 15,
            "advertised surface holds only {} tools; expected at least 15. The budget \
             assertion below CANNOT catch this — it is a ceiling, and a registry that \
             lost tools passes it more easily than a full one. If tools were removed \
             deliberately, lower this floor in the same commit and name them.",
            rows.len(),
        );
        assert!(
            total <= TOOL_SURFACE_CHAR_BUDGET,
            "advertised tool surface is {total} chars across {} tools; budget is {}. \
             Find the bytes FIRST — the cheapest are in a description that is long \
             because the tool is wrong. Run \
             `cargo test --lib tool_surface_report_lengths -- --nocapture` for the \
             per-tool map. If the addition is genuinely owed, raising the budget IS \
             allowed: set it to the exact measured total and add an entry to \
             `TOOL_SURFACE_CHAR_BUDGET`'s log saying what the bytes bought and the harness \
             reason (src/prompts/README.md § Caps follow the harness). See \
             docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md.",
            rows.len(),
            TOOL_SURFACE_CHAR_BUDGET,
        );
    }

    /// Companion to `tool_surface_under_budget` — no assertions, prints the per-tool
    /// map so a breach names *where* the bytes went. A budget that reports only a total
    /// tells an author to give up rather than to choose. Do NOT delete for having no
    /// assertions; observability is its purpose.
    ///
    /// `cargo test --lib tool_surface_report_lengths -- --nocapture`
    #[tokio::test]
    async fn tool_surface_report_lengths() {
        let (_dir, server) = make_server().await;
        let mut rows = advertised_surface(&server);
        rows.sort_by_key(|r| std::cmp::Reverse(r.1 + r.2 + r.3));

        let desc_total: usize = rows.iter().map(|r| r.1).sum();
        let schema_total: usize = rows.iter().map(|r| r.2).sum();
        let annot_total: usize = rows.iter().map(|r| r.3).sum();
        let total = desc_total + schema_total + annot_total;

        println!(
            "\n  {:<22}{:>8}{:>9}{:>7}{:>9}",
            "tool", "desc", "schema", "annot", "total"
        );
        println!("  {}", "-".repeat(55));
        for (name, d, s, a) in &rows {
            println!("  {:<22}{:>8}{:>9}{:>7}{:>9}", name, d, s, a, d + s + a);
        }
        println!("  {}", "-".repeat(55));
        println!(
            "  {:<22}{:>8}{:>9}{:>7}{:>9}",
            format!("TOTAL ({} tools)", rows.len()),
            desc_total,
            schema_total,
            annot_total,
            total
        );
        println!(
            "  budget {}, headroom {}",
            TOOL_SURFACE_CHAR_BUDGET,
            TOOL_SURFACE_CHAR_BUDGET.saturating_sub(total)
        );
    }
    /// The box route of `memory` calls the registered `doc` tool in-process, through the slot on
    /// `Agent` the server fills after it registers the librarian adapters. The slot must hold that
    /// same tool, not a second instance over another context.
    #[tokio::test]
    async fn the_server_hands_the_registered_doc_tool_to_the_memory_box_route() {
        let (_dir, server) = make_server().await;
        let registered = server
            .tools
            .iter()
            .find(|t| t.name() == "doc")
            .expect("make_server starts the librarian runtime");
        let slot = server
            .agent
            .box_doc()
            .expect("the server filled the box_doc slot");
        assert_eq!(
            Arc::as_ptr(registered) as *const (),
            Arc::as_ptr(&slot) as *const (),
            "the slot holds the registered `doc` tool"
        );
    }

    /// `anchor_heading` shipped implemented and **unadvertised** in `5d5ed457`, so the
    /// one `append_entry` path that structurally cannot produce an uncitable entry was
    /// reachable only by first doing it the fallible way and reading the follow-up
    /// hint. Nothing in the repo could have caught that: `all_tools_have_valid_schemas`
    /// checks `is_object` and `type == "object"` only.
    ///
    /// This pins the instance. The general form — every field the server accepts is
    /// advertised — wants the schema derived from `Args` via `schemars` (already a
    /// dependency), deferred under rule-of-three; see the spec's Revisit-when.
    ///
    /// `docs/issues/archive/2026-08-18-append-entry-body-writer-undeclared-in-artifact-schema.md`
    ///
    /// The `doc` tool is registered in every build, so this runs in every lane.
    #[tokio::test]
    async fn artifact_advertises_the_append_entry_section_writer() {
        let (_dir, server) = make_server().await;
        let artifact = server
            .find_tool("doc")
            .expect("artifact tool is registered");
        let schema = artifact.input_schema();
        let props = schema
            .get("properties")
            .and_then(|p| p.as_object())
            .expect("artifact schema exposes properties");
        for field in ["title", "body", "anchor_heading"] {
            assert!(
                props.contains_key(field),
                "artifact does not advertise `{field}`, but append_entry accepts it \
                 (src/librarian/tools/append_entry.rs). All three are required together \
                 for the server to write the entry section; an agent that cannot see \
                 them can only discover the path by getting it wrong first."
            );
        }
    }

    /// Guard against prompt-surface drift: every backticked snake_case identifier
    /// in `server_instructions.md`, `onboarding_prompt.md`, the generated
    /// `build_system_prompt_draft` output, and the committed
    /// `.codescout/system-prompt.md` must resolve to a real registered tool
    /// name or appear in the known-non-tool allowlist below. When you rename or
    /// remove a tool, the compiler won't catch stale prompt mentions — this test
    /// does.
    ///
    /// **The fourth surface is read from DISK, and that is why it was ungated until
    /// 2026-09-11.** The other three are `include_str!`'d constants or a builder's
    /// output, so they arrive as `&'static str` and the population looked closed.
    /// `.codescout/system-prompt.md` is generated by `onboarding`, committed, and
    /// injected into every session in this repo at project activation — the widest
    /// audience of the four — while being reachable only by reading a file. What stood
    /// in for this test was a sentence in `CLAUDE.md` § *Docs* telling a reader to
    /// sweep it by hand, which is a policy where its three neighbours have a mechanism.
    ///
    /// **An absent file FAILS; it must never skip.** The file is tracked, so absence
    /// means a broken checkout, not a fresh clone awaiting `onboarding` — and a skip
    /// is monotone under exactly the deletion this gate should shout about. Same
    /// choice, and the same `panic!`-on-read, as
    /// `prompts::tests::claude_md_contains_no_deprecated_tool_names`.
    ///
    /// **Two-way tripwire (I-01 Phase 3 follow-on):** the test also asserts every
    /// allowlist entry actually appears backticked in at least one surface. When
    /// a section is rewritten or a token disappears from the surfaces, the
    /// allowlist must shrink — otherwise stale entries decay into permanent
    /// false-negatives that mask real drift later. Both directions are required
    /// for the allowlist to remain trustworthy.
    ///
    /// Scope: **snake_case tokens only** (regex `[a-z][a-z_0-9]{2,}`). This
    /// deliberately skips PascalCase identifiers — host-harness tool names
    /// (`EnterWorktree`, `TaskCreate`), Rust type names, and tree-sitter node
    /// kinds use PascalCase and would explode the allowlist with non-codescout
    /// tokens. Codescout's own tool names are all snake_case, so this coverage
    /// matches the drift surface we care about. If a codescout tool is ever
    /// added in PascalCase (none today), widen the regex and grow the allowlist.
    #[tokio::test]
    async fn prompt_surfaces_reference_only_real_tools() {
        use std::collections::{HashMap, HashSet};

        let (_dir, server) = make_server().await;
        let real_tools: HashSet<&str> = server.tools.iter().map(|t| t.name()).collect();

        // Tokens that appear backticked in the surfaces but are not tool names.
        // Grow this list as prompts evolve; the unused-entry tripwire below will
        // tell you when to shrink it. Keep entries sorted.
        let allowlist_entries: &[&str] = &[
            "architecture",
            "conventions",
            // The branch name, from the fourth surface's SHA-plus-patch-id rule.
            "experiments",
            "gotchas",
            "hardware",
            "model",
            "model_options",
            // A prompt SLICE, named by the fourth surface's own rule about which
            // surfaces a tool rename touches. Not a tool and never will be.
            "onboarding_prompt",
            "protected_memories",
            "untracked",
            "url",
        ];
        let allowlist: HashSet<&str> = allowlist_entries.iter().copied().collect();
        let mut allowlist_hits: HashMap<&str, usize> = allowlist_entries
            .iter()
            .copied()
            .map(|s| (s, 0usize))
            .collect();

        let draft = crate::prompts::builders::build_system_prompt_draft(&[], &[], None, None, &[]);
        // Read, not `include_str!`, and the difference is operational rather than
        // stylistic: a compile-time include bakes the bytes into the test binary, so
        // verifying this gate's own red costs a full rebuild. A runtime read makes the
        // mutation observable in seconds, which on a shared checkout is the difference
        // between a blink and a window other sessions build through.
        let fourth_path = concat!(env!("CARGO_MANIFEST_DIR"), "/.codescout/system-prompt.md");
        let fourth = std::fs::read_to_string(fourth_path).unwrap_or_else(|e| {
            panic!(
                "cannot read the fourth prompt surface at {fourth_path}: {e}\n\
                 It is TRACKED in git and injected into every session in this repo at \
                 project activation, so absence is a broken checkout — not a fresh clone \
                 awaiting `onboarding`. Restore it (`git checkout -- \
                 .codescout/system-prompt.md`) rather than making this test skip: a skip \
                 is green in exactly the state this gate exists to report."
            )
        });
        let surfaces: &[(&str, &str)] = &[
            (
                "server_instructions.md",
                crate::prompts::SERVER_INSTRUCTIONS,
            ),
            (
                "onboarding_prompt.md",
                crate::prompts::RAW_ONBOARDING_PROMPT,
            ),
            ("build_system_prompt_draft", draft.as_str()),
            (".codescout/system-prompt.md", fourth.as_str()),
        ];

        let re = regex::Regex::new(r"`([a-z][a-z_0-9]{2,})`").unwrap();
        // Call form — `name(` — the shape that says "this is how you invoke it", and so
        // the costlier half to get wrong. The bare-form regex above cannot see it: it
        // requires the closing backtick to follow the identifier IMMEDIATELY, so
        // `librarian_context(topic)` matched nothing and a tool retired on 2026-05-02 sat
        // in the rendered onboarding prompt for four months with this gate green.
        //
        // No allowlist of its own, and that is measured rather than hoped: `(` is
        // self-anchoring — English prose does not put an open paren flush against a
        // snake_case word — so over `source.md` this pass sees 16 tokens and every one but
        // the defect resolves to a live tool. Deliberately NOT backtick-scoped: the
        // backticked variant sees only 11 and buys nothing, and anchoring on markup is the
        // mistake the bare-form regex already makes (`4e4762b735deb392`).
        //
        // `allowlist_hits` is deliberately NOT incremented here, so the two-way tripwire
        // below keeps measuring bare-form presence only. That restriction is what makes
        // the SEPARATE list below necessary rather than merely tidy — see it for the
        // measurement that broke this pass's original premise.
        // docs/issues/2026-09-05-the-prompt-surface-gate-misses-a-backticked-tool-name-in-call-form.md
        let call_re = regex::Regex::new(r"\b([a-z][a-z_0-9]{2,})\(").unwrap();

        // CALL-FORM NON-TOOLS — a second list, and the split is load-bearing.
        //
        // The pass above shipped with no allowlist, on a measurement taken over
        // `source.md`: `(` is self-anchoring, so every call-form token in a PROSE surface
        // but the defect resolved to a live tool. `.codescout/system-prompt.md` falsified
        // that premise the day it entered the population (2026-09-11, 4 findings): it is a
        // surface that documents CODE ENTRY POINTS, so it writes Rust methods in call form
        // — `call()`, `call_content()` — legitimately and by its whole purpose.
        //
        // Kept OUT of `allowlist_entries` for a reason that is not style: the two-way
        // tripwire counts bare-form hits only, and the call-form pass does not touch it.
        // An entry that appears ONLY in call form would
        // therefore score zero hits and be reported as an unused allowlist
        // entry — redding the gate on a token that is present and correct. The
        // original comment predicted exactly this ("if one ever does ... the tripwire
        // still reports it unused"); this is that day.
        //
        // The cost of a second, untracked list is that it cannot decay-detect: a method
        // renamed out of the surface leaves a stale entry here silently. That is the
        // deliberate trade, and it is the smaller one — the tripwire's own failure mode
        // would be a permanent red nobody can fix without deleting a true statement.
        let call_form_non_tools: HashSet<&str> = [
            "call",            // `Tool::call` — every tool implements it
            "call_content",    // the MCP entry point
            "call_tool_inner", // `CodeScoutServer`'s dispatch
            "with_project",    // `ctx.agent.with_project()`
        ]
        .into_iter()
        .collect();
        let mut drift = Vec::<String>::new();
        for (surface, body) in surfaces {
            for cap in re.captures_iter(body) {
                let ident = cap.get(1).unwrap().as_str();
                if real_tools.contains(ident) {
                    continue;
                }
                if allowlist.contains(ident) {
                    *allowlist_hits.get_mut(ident).unwrap() += 1;
                    continue;
                }
                drift.push(format!(
                    "{surface}: `{ident}` looks like a tool name but is not \
                     registered — rename the reference to a real tool, or add \
                     it to the allowlist in this test if it's a non-tool token"
                ));
            }
            // Call-form pass: an `ident(` written as a tool call must name a registered tool.
            for cap in call_re.captures_iter(body) {
                let ident = cap.get(1).unwrap().as_str();
                if real_tools.contains(ident)
                    || allowlist.contains(ident)
                    || call_form_non_tools.contains(ident)
                {
                    continue;
                }
                drift.push(format!(
                    "{surface}: `{ident}(` is written as a tool CALL but names no \
                     registered tool — that is an instruction to invoke something \
                     that does not exist. Rename it to the live tool."
                ));
            }
        }

        let mut unused: Vec<&str> = allowlist_hits
            .iter()
            .filter(|(_, count)| **count == 0)
            .map(|(token, _)| *token)
            .collect();
        unused.sort();

        let mut messages = drift;
        if !unused.is_empty() {
            messages.push(format!(
                "unused allowlist entries (no longer appear backticked in any \
                 surface — remove them from the allowlist): {}",
                unused.join(", ")
            ));
        }

        assert!(
            messages.is_empty(),
            "prompt-surface drift detected:\n  {}",
            messages.join("\n  ")
        );
    }

    /// The Pi integration names codescout tools in three tracked files, and until
    /// 2026-10-13 nothing checked any of them against the tools the server registers.
    ///
    /// `read_markdown` and `edit_markdown` were folded into `read_file` / `edit_file` on
    /// 2026-09-03 with no alias, and `contrib/pi/` kept naming them. The cost was not a
    /// wrong word in a document: `codescout-mode.ts` arms its block of Pi's native `edit`
    /// only when EVERY name in `EDIT_TOOLS` is registered, so one dead name left the guard
    /// permanently off, and `AGENTS.md` sent the model to tools that answer with the MCP
    /// unknown-tool error.
    /// docs/issues/archive/2026-10-13-pi-integration-names-the-retired-read-and-edit-markdown-tools-so-its-native-edit-block-cannot-arm.md
    ///
    /// Three surfaces, three shapes, one question — is each name a tool the server
    /// registers:
    ///
    /// - `mcp.json.example` — the `directTools` array of the `codescout` server.
    /// - `codescout-mode.ts` — `"codescout_<tool>"` literals (pi-mcp-adapter's prefixed
    ///   registration names), and the tool lists inside the refusal `reason:` strings.
    /// - `AGENTS.md` — backticked snake_case tokens, minus the allowlist of names that are
    ///   Pi's own or another server's.
    ///
    /// The refusal strings are checked as `a/b/c` chains, and only a chain that already holds
    /// one real tool: prose such as "read/search path" names two non-tools and is not a tool
    /// list. A chain with one real tool and one dead one is exactly the defect.
    ///
    /// An absent file FAILS rather than skips, for the reason the prompt-surface gate gives:
    /// these are tracked, so absence is a broken checkout.
    #[tokio::test]
    async fn pi_integration_references_only_real_tools() {
        use std::collections::HashSet;

        let (_dir, server) = make_server().await;
        let real_tools: HashSet<&str> = server.tools.iter().map(|t| t.name()).collect();
        let pi_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("contrib/pi");
        let read = |name: &str| {
            std::fs::read_to_string(pi_dir.join(name)).unwrap_or_else(|e| {
                panic!(
                    "cannot read contrib/pi/{name}: {e} — it is TRACKED, so absence is a broken \
                 checkout; restore it rather than making this test skip"
                )
            })
        };
        let mut drift = Vec::<String>::new();

        // 1. `directTools` of the codescout server in the shipped example config.
        let example: serde_json::Value = serde_json::from_str(&read("mcp.json.example"))
            .expect("mcp.json.example is valid JSON");
        let direct = example["mcpServers"]["codescout"]["directTools"]
            .as_array()
            .expect("mcp.json.example names directTools for the codescout server");
        assert!(!direct.is_empty(), "directTools must not be empty");
        for tool in direct {
            let name = tool.as_str().expect("directTools entries are strings");
            if !real_tools.contains(name) {
                drift.push(format!(
                    "mcp.json.example directTools: `{name}` is not a registered tool"
                ));
            }
        }

        // 2. `codescout-mode.ts`: prefixed registration names, then refusal-string tool lists.
        let mode = read("codescout-mode.ts");
        let prefixed = regex::Regex::new(r#""codescout_([a-z][a-z_0-9]*)""#).unwrap();
        let mut prefixed_seen = 0;
        for cap in prefixed.captures_iter(&mode) {
            prefixed_seen += 1;
            let name = cap.get(1).unwrap().as_str();
            if !real_tools.contains(name) {
                drift.push(format!(
                    "codescout-mode.ts: \"codescout_{name}\" names no registered tool"
                ));
            }
        }
        assert!(
            prefixed_seen > 0,
            "codescout-mode.ts names no \"codescout_<tool>\" literal — the pattern this gate reads \
         has drifted from the file"
        );
        let chain = regex::Regex::new(r"[a-z][a-z_0-9]*(?:/[a-z][a-z_0-9]*)+").unwrap();
        for line in mode.lines().filter(|l| l.contains("reason")) {
            for m in chain.find_iter(line) {
                let names: Vec<&str> = m.as_str().split('/').collect();
                if names.iter().any(|n| real_tools.contains(n)) {
                    for n in names.iter().filter(|n| !real_tools.contains(**n)) {
                        drift.push(format!(
                            "codescout-mode.ts refusal text lists `{n}` beside real tools, but it \
                         is not a registered tool"
                        ));
                    }
                }
            }
        }

        // 3. `AGENTS.md`: backticked tokens that are neither tools nor on the allowlist.
        // Names of Pi's own tools, of other servers' tools, of shell utilities the file
        // explains, and of codescout PARAMETERS it tells the model to pass. Keep sorted.
        let not_codescout: HashSet<&str> = [
            "action",
            "awk",
            "bash",
            "cat",
            "edit",
            "head",
            "heading",
            "include_body",
            "mcp",
            "read",
            "researcher_research_run",
            "sed",
            "tail",
            "tool_call",
            "write",
        ]
        .into_iter()
        .collect();
        let backticked = regex::Regex::new(r"`([a-z][a-z_0-9]{2,})`").unwrap();
        for cap in backticked.captures_iter(&read("AGENTS.md")) {
            let name = cap.get(1).unwrap().as_str();
            let bare = name.strip_prefix("codescout_").unwrap_or(name);
            if !real_tools.contains(bare) && !not_codescout.contains(name) {
                drift.push(format!(
                    "AGENTS.md: `{name}` is neither a registered tool nor on this test's allowlist"
                ));
            }
        }

        assert!(
            drift.is_empty(),
            "the Pi integration names tools the server does not register:\n  {}",
            drift.join("\n  ")
        );
    }

    /// The same drift guard as `prompt_surfaces_reference_only_real_tools`, one directory
    /// over, for the PROBES — which were outside its population until 2026-09-08.
    ///
    /// `scripts/file-provenance.py` answers *"which session wrote this working-tree file?"*
    /// by matching tool names in Claude Code transcripts — the positive identifier
    /// `CLAUDE.md` § *Reaching a Peer Session* sends you to when a shared-`target/` red
    /// carries no author. On 2026-09-02 `ceb5b57a` renamed the `artifact` tool to `doc`. The
    /// probe kept matching `artifact` and went blind to **every librarian write for six
    /// days** (501 write-action calls in this project) while `docs/PROBES.md` still
    /// advertised the route as handled.
    ///
    /// Its 58 CI-enforced cases all stayed green, and that is why `tests/file-provenance.sh`
    /// is in the population beside the probe: the FIXTURE re-types the same dead string the
    /// matcher holds, so the two halves agreed with each other and neither with the running
    /// server (§ *Testing Discipline* — *"mutate the PRODUCTION path, not the test's
    /// inputs"*). Gating only the probe would leave the suite free to keep vouching for a
    /// name nothing answers to.
    ///
    /// TWO DIRECTIONS, and only the first catches the defect above:
    ///
    /// - **Positive** — every write-capable tool must APPEAR in the probe. A live write tool
    ///   *missing* is the defect; a dead name merely sitting in a set is inert, because it
    ///   only ever fails to match. This is the half that reds on a rename.
    /// - **Negative** — no unmarked dead name. Weaker alone: its cheapest repair is to mark
    ///   the old name legacy, which leaves the blindness exactly where it was. It earns its
    ///   place by forcing a DECISION at each site instead of letting a rename pass in
    ///   silence.
    ///
    /// TWO FORMS, and the second was added 2026-09-08 after the first shipped without it. The
    /// qualified `mcp__codescout__<name>` form is what a transcript carries. The **bare** form
    /// is what `usage.db` carries, and it is invisible to the qualified check — which was
    /// stated as this gate's measured ceiling and then immediately cost two more probes:
    /// `probe_entry_read_grain.py`'s *recent* bucket read **0** for every row while the
    /// behaviour it measures was happening 252 times, and `probe_librarian_scope.py` was short
    /// **916 of 10110** calls, moving every ratio it prints.
    ///
    /// The bare form is addressable only because the convention was already there to find:
    /// every tool-name list in `scripts/` is a module-level `*_TOOLS` constant. Outside such a
    /// block a bare `"artifact"` is indistinguishable from prose, so **hoisting an inline
    /// comparison into one is part of the fix rather than tidying** — it is what makes the
    /// site checkable at all.
    ///
    /// PascalCase entries are skipped: those are host-harness tools (`Edit`, `Write`,
    /// `MultiEdit`), which no codescout registry contains. Same discriminator, and the same
    /// reasoning, as the sibling test's snake_case scope above.
    ///
    /// `legacy` on the line is the escape, and it is OWED rather than a convenience: retired
    /// names are still present in older transcripts, so the probe must keep matching them. A
    /// gate over a namespace with no escape refuses work you can describe (§ *Parsers Over a
    /// Namespace*).
    #[tokio::test]
    async fn provenance_probes_reference_only_real_tool_names() {
        use std::collections::HashSet;

        const PROBE_PY: &str = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scripts/file-provenance.py"
        ));
        const WRITE_TARGETS_PY: &str = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scripts/write_targets.py"
        ));
        const PROBE_SH: &str = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/file-provenance.sh"
        ));
        // `write_targets.py` holds the write-tool names since CIW-10 moved the pure extraction
        // out of `file-provenance.py`, so the positive check below reads the UNION of the two.
        let surfaces: &[(&str, &str)] = &[
            ("scripts/file-provenance.py", PROBE_PY),
            ("scripts/write_targets.py", WRITE_TARGETS_PY),
            ("tests/file-provenance.sh", PROBE_SH),
        ];

        // Kept explicit because the registry cannot answer it: `Tool` carries no
        // writes-files flag, and inferring one from the name is precisely how `doc` — which
        // does not look like an editor — was missed. The list is checked back against the
        // registry below so it cannot itself go stale.
        let write_capable: &[&str] = &[
            "create_file",
            "doc",
            "edit_code",
            "edit_file",
            "run_command",
        ];

        // NON-VACUITY FIRST. Every check below is a filter, and a filter over an empty input
        // passes — so a broken extraction would report a clean gate. Same reason as
        // `the_guard_is_not_vacuous` in tests/feature_lanes.rs.
        assert!(
            !write_capable.is_empty(),
            "write_capable is empty — the positive half cannot fail"
        );
        let re = regex::Regex::new(r"mcp__codescout__([a-z][a-z_0-9]*)").unwrap();
        let occurrences: usize = surfaces.iter().map(|(_, b)| re.find_iter(b).count()).sum();
        assert!(
            occurrences > 0,
            "no mcp__codescout__ tokens found across {} surfaces — the extraction is broken \
             and every assertion below would pass on nothing",
            surfaces.len()
        );

        let mut problems = Vec::<String>::new();

        for tool in write_capable {
            if !PROBE_PY.contains(&format!("mcp__codescout__{tool}"))
                && !WRITE_TARGETS_PY.contains(&format!("mcp__codescout__{tool}"))
            {
                problems.push(format!(
                    "scripts/file-provenance.py and scripts/write_targets.py never name \
                     `mcp__codescout__{tool}`, a \
                     write-capable tool — so every write through it is invisible to the \
                     instrument built to attribute writes. This is the shape of the \
                     2026-09-02 doc() regression, which returned UNKNOWN rather than an \
                     error and went unnoticed for six days."
                ));
            }
        }

        // Registry-dependent: `real` comes from the live registry.
        let (_dir, server) = make_server().await;
        let real: HashSet<&str> = server.tools.iter().map(|t| t.name()).collect();

        for (surface, body) in surfaces {
            for line in body.lines() {
                if line.contains("legacy") {
                    continue;
                }
                for cap in re.captures_iter(line) {
                    let ident = cap.get(1).unwrap().as_str();
                    if real.contains(ident) {
                        continue;
                    }
                    problems.push(format!(
                        "{surface}: `mcp__codescout__{ident}` names no registered tool. \
                         Point it at the live tool, or — if the probe must keep matching \
                         it for older transcripts — mark that line `legacy`."
                    ));
                }
            }
        }

        for tool in write_capable {
            if !real.contains(tool) {
                problems.push(format!(
                    "write_capable names `{tool}`, which is not a registered tool — this \
                     list has drifted and is asserting about something that no longer \
                     exists"
                ));
            }
        }

        // BARE-NAME FORM — every module-level `*_TOOLS` constant under scripts/.
        let scripts_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts");
        let decl = regex::Regex::new(r"^[A-Z][A-Z_0-9]*_TOOLS\s*=").unwrap();
        let lit = regex::Regex::new("\"([A-Za-z][A-Za-z_0-9]*)\"").unwrap();
        let (mut blocks, mut names) = (0usize, 0usize);
        // (file, block-ordinal, name). A successor declared by a `legacy ->` marker must
        // appear as a live name in the SAME block — block-scoped, because a successor
        // present in a different constant does not make this one non-blind.
        let mut successors_required: Vec<(String, usize, String)> = Vec::new();
        let mut live_in_block: Vec<(String, usize, String)> = Vec::new();

        let mut entries: Vec<_> = std::fs::read_dir(scripts_dir)
            .expect("scripts/ must exist — this gate is defined over it")
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "py"))
            .collect();
        entries.sort();

        for path in entries {
            let Ok(body) = std::fs::read_to_string(&path) else {
                continue;
            };
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            let mut depth = 0i32;
            for line in body.lines() {
                let opening = depth == 0 && decl.is_match(line);
                if opening {
                    blocks += 1;
                }
                if opening || depth > 0 {
                    // Track bracket depth so a multi-line tuple is one block and the
                    // statement after it is not swept in.
                    for ch in line.chars() {
                        match ch {
                            '(' | '[' | '{' => depth += 1,
                            ')' | ']' | '}' => depth -= 1,
                            _ => {}
                        }
                    }
                    // `legacy` is line-scoped, so a retired name can sit beside a live one
                    // without exempting it — which is why these lists are written one name
                    // per line.
                    //
                    // A marker may name the retired tool's SUCCESSOR — `# legacy -> doc:` —
                    // and that turns the escape into the positive check. Without it this
                    // half is negative-only, and negative-only is satisfied BY the defect:
                    // deleting `"doc"` from a block leaves every remaining name live-or-
                    // legacy, so the gate passes while the probe goes blind. Measured — the
                    // first version of this scan SURVIVED exactly that mutation on two
                    // separate probes.
                    if let Some(succ) = line
                        .split("legacy ->")
                        .nth(1)
                        .and_then(|t| t.split(':').next())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        successors_required.push((file.clone(), blocks, succ.to_string()));
                    }
                    if !line.contains("legacy") {
                        for cap in lit.captures_iter(line) {
                            let ident = cap.get(1).unwrap().as_str();
                            if ident.starts_with(char::is_uppercase) {
                                continue; // host-harness tool
                            }
                            // A `*_TOOLS` block may hold either form: `file-provenance.py`
                            // reads transcripts, which carry the qualified name, while the
                            // usage.db probes carry the bare one. Normalise rather than
                            // splitting the population — caught by this gate's own first
                            // run, which reported three live tools as unregistered.
                            let ident = ident.strip_prefix("mcp__codescout__").unwrap_or(ident);
                            names += 1;
                            if !real.contains(ident) {
                                problems.push(format!(
                                    "scripts/{file}: a `*_TOOLS` constant names `{ident}`, \
                                     which is not a registered tool. Point it at the live \
                                     name, or mark that line `legacy -> <successor>:` if \
                                     the corpus it reads still contains the retired one."
                                ));
                            }
                            live_in_block.push((file.clone(), blocks, ident.to_string()));
                        }
                    }
                    if depth <= 0 {
                        depth = 0;
                    }
                }
            }
        }

        assert!(
            blocks > 0 && names > 0,
            "scanned {blocks} `*_TOOLS` blocks and {names} bare names under scripts/ — \
             the extraction is broken and the bare-form half would pass on nothing"
        );

        // THE POSITIVE HALF, and the one that reds on a rename. A retired name whose
        // successor is missing from its own block is the exact shape that blinded three
        // probes to `doc` for six days: the block stays internally consistent, every check
        // above passes, and the probe silently reports a shrinking share of reality.
        for (file, block, succ) in &successors_required {
            let present = live_in_block
                .iter()
                .any(|(f, b, n)| f == file && b == block && n == succ);
            if !present {
                problems.push(format!(
                    "scripts/{file}: a `*_TOOLS` constant marks a name `legacy -> {succ}` \
                     but never lists `{succ}` itself. The retired name is matched and its \
                     live successor is not, so every call through the current tool is \
                     invisible to this probe — which is the 2026-09-02 rename defect \
                     exactly. Add `{succ}` to that same constant."
                ));
            }
            if !real.contains(succ.as_str()) {
                problems.push(format!(
                    "scripts/{file}: `legacy -> {succ}` names a successor that is not a \
                     registered tool — the marker itself has gone stale."
                ));
            }
        }
        assert!(
            !successors_required.is_empty(),
            "no `legacy -> <successor>` marker found under scripts/ — the positive half \
             has nothing to check and would pass on any amount of drift"
        );

        assert!(
            problems.is_empty(),
            "provenance-probe tool-name drift:\n  {}",
            problems.join("\n  ")
        );
    }

    /// A param a prompt surface names for a tool must be a param that tool advertises.
    ///
    /// Sibling of [`prompt_surfaces_reference_only_real_tools`], which checks backticked
    /// **tool names** against the registry and deliberately nothing finer. That is one
    /// grain too coarse: a sentence can name three real tools and a param that two of
    /// them do not have, and pass. Exactly that shipped —
    /// *"Use `project: "<id>"` in `symbols` / `semantic_search` / `memory`"* — where
    /// `symbols` advertises no project param and silently ignored one, `semantic_search`
    /// spells it `project_id`, and only `memory` honoured `project`, via an alias added
    /// for a 2026-06-09 bug filed against **this same sentence**. The prose was fixed
    /// once, on one tool of three.
    ///
    /// **It also scans a surface the sibling never did.** That sentence is emitted from
    /// `build_project_status_segments`, not from `SERVER_INSTRUCTIONS` or the onboarding
    /// prompt — so the token-level gate could not have caught it at any grain. The status
    /// block is rendered here through the public `build_status_response_block` and scanned
    /// with the other three.
    ///
    /// Scope, stated so nobody credits it with more: it reads `` `param: …` `` declarations
    /// and attributes them to backticked tool names **in the same sentence**. A param named
    /// far from its tool, or written as `tool(param=…)`, is not covered — the call-form is a
    /// larger population and is left to a later pass rather than smuggled in untested here.
    ///
    /// docs/issues/archive/2026-09-02-activation-banner-names-a-project-param-symbols-does-not-have.md
    #[tokio::test]
    async fn prompt_surfaces_name_only_params_their_tools_advertise() {
        use std::collections::HashMap;

        let (_dir, server) = make_server().await;
        let schemas: HashMap<&str, Value> = server
            .tools
            .iter()
            .map(|t| (t.name(), t.input_schema()))
            .collect();

        // Two projects, because the workspace table is only emitted for a real workspace —
        // a single-project status renders no table and would make this surface silently
        // empty rather than merely unchecked.
        let status = crate::prompts::ProjectStatus {
            name: "codescout".into(),
            path: "/tmp/codescout".into(),
            languages: vec!["rust".into()],
            memories: vec![],
            has_index: false,
            system_prompt: None,
            workspace: Some(vec![
                crate::prompts::WorkspaceProjectSummary {
                    id: "codescout".into(),
                    root: ".".into(),
                    languages: vec!["rust".into()],
                    depends_on: vec![],
                },
                crate::prompts::WorkspaceProjectSummary {
                    id: "codescout-embed".into(),
                    root: "crates/codescout-embed".into(),
                    languages: vec!["rust".into()],
                    depends_on: vec![],
                },
            ]),
            worktree: None,
        };
        let status_block = crate::prompts::build_status_response_block(&status).unwrap_or_default();
        assert!(
            status_block.contains("## Workspace Projects"),
            "fixture must actually render the workspace table, or this surface is inert \
             rather than clean"
        );

        let draft = crate::prompts::builders::build_system_prompt_draft(&[], &[], None, None, &[]);
        let surfaces: &[(&str, &str)] = &[
            (
                "server_instructions.md",
                crate::prompts::SERVER_INSTRUCTIONS,
            ),
            (
                "onboarding_prompt.md",
                crate::prompts::RAW_ONBOARDING_PROMPT,
            ),
            ("build_system_prompt_draft", draft.as_str()),
            ("project_status_block", status_block.as_str()),
        ];

        // A backticked `param: …` declaration, then the tools named in the same sentence.
        let decl = regex::Regex::new(r"`([a-z_][a-z_0-9]*):[^`]*`").unwrap();
        let tick = regex::Regex::new(r"`([a-z][a-z_0-9]{2,})`").unwrap();

        let mut drift = Vec::<String>::new();
        let mut checked = 0usize;

        for (surface, body) in surfaces {
            for m in decl.captures_iter(body) {
                let param = m.get(1).unwrap().as_str();
                let rest = &body[m.get(0).unwrap().end()..];
                let sentence = rest.split(['.', '\n']).next().unwrap_or("");
                for t in tick.captures_iter(sentence) {
                    let tool = t.get(1).unwrap().as_str();
                    // Not a registered tool — that is the sibling test's question, and
                    // answering it here too would double-report one drift as two.
                    let Some(schema) = schemas.get(tool) else {
                        continue;
                    };
                    checked += 1;
                    let advertised = schema
                        .get("properties")
                        .and_then(Value::as_object)
                        .is_some_and(|p| p.contains_key(param));
                    if !advertised {
                        drift.push(format!(
                            "{surface}: `{param}:` is named for `{tool}`, which advertises \
                             no such param"
                        ));
                    }
                }
            }
        }

        assert!(
            checked > 0,
            "no param/tool pair was reached in any surface — the pattern this test looks \
             for has been reworded away, and a green run here now means nothing. Re-aim it \
             or delete it; do not leave it passing."
        );
        assert!(
            drift.is_empty(),
            "prompt surfaces name params their tools do not advertise:\n  {}\n\n\
             An agent reads these before its first call and passes what it was told; an \
             unadvertised param is dropped silently, so the agent gets an unscoped result \
             that looks scoped. Fix the prose to the param the tool actually takes, or add \
             the param to the tool — but do not fix it on one tool and leave the sentence \
             naming the others, which is how this one survived a prior bug filed against it.",
            drift.join("\n  ")
        );
    }

    /// Every tool name this project has retired, with why — the single source of
    /// truth for both tests that care about dead names.
    ///
    /// **Why it is shared rather than restated.** Two hand-maintained copies of
    /// this list already existed and had drifted apart:
    /// `the_registry_is_exactly_the_post_collapse_surface` held the six names the
    /// 2026-09-02 collapse retired, while `companion_surfaces_reference_only_real_tools`
    /// held five *older* ones and none of the six. So the companion gate would pass
    /// a hook that told the model to call `read_markdown`, which is exactly what it
    /// existed to prevent and exactly what shipped
    /// (docs/issues/2026-09-04-companion-tool-name-gate-skips-every-mjs-hook.md).
    /// Retiring a tool is now one edit here, and both directions — "must not be
    /// registered" and "must not be named in companion text" — follow from it.
    ///
    /// The two lists were *both* correct for their own author's moment, which is
    /// the tell for this class: neither is stale in isolation, and only their
    /// union is the real population.
    /// `(name, note, ambiguous_as_english)`.
    ///
    /// `ambiguous_as_english` marks a retired name that is also an ordinary word in
    /// this codebase's own vocabulary. Exactly one qualifies — `artifact` — and it
    /// is the domain's most common noun ("a librarian-managed artifact"), so a bare
    /// `\bartifact\b` match reds the build on correct prose. Ambiguous names are
    /// matched only in a *tool-reference* context (adjacent to a backtick, quote,
    /// `|`, `_`, `(`, or preceded by `codescout `); unambiguous ones match as bare
    /// words, which is what catches un-delimited drift like
    /// `read_markdown/edit_markdown` in a bullet list.
    ///
    /// **The limitation, stated here rather than discovered later:** for an
    /// ambiguous name, prose of the form `codescout artifact find` written with no
    /// delimiters is caught only by the `codescout ` prefix, and a bare sentence
    /// using the word as a verb-object would not be caught at all. That is the
    /// price of not redding the build on the word "artifact", and it is the right
    /// trade only because every *mechanical* reference — a CLI argv entry, a
    /// matcher alternation, a call form, a backticked mention — carries a
    /// delimiter by construction.
    const RETIRED_TOOL_NAMES: &[(&str, &str, bool)] = &[
        // Pre-collapse consolidations. `edit_lines` and `create_or_update_file`
        // have no individually-documented successor in-tree — recorded in
        // `codescout-usage-frictions` only as nonexistent handles still being
        // matched — so their notes stay generic rather than inventing a lineage.
        ("replace_symbol", "consolidated into `edit_code`", false),
        ("insert_code", "consolidated into `edit_code`", false),
        ("remove_symbol", "consolidated into `edit_code`", false),
        (
            "edit_lines",
            "retired; use the live write-tool surface",
            false,
        ),
        (
            "create_or_update_file",
            "retired; use `create_file` / `edit_file`",
            false,
        ),
        // The 2026-09-02 tool-surface collapse: five folded into `doc`, two
        // markdown tools folded into `read_file`/`edit_file`. No alias shim by
        // design — these return the MCP unknown-tool error.
        // The only ambiguous entry: also this domain's most common noun.
        ("artifact", "renamed to `doc` (2026-09-02 collapse)", true),
        (
            "artifact_event",
            "folded into `doc(action=event_create|event_list)` (2026-09-02)",
            false,
        ),
        (
            "artifact_augment",
            "folded into `doc(action=augment)` (2026-09-02)",
            false,
        ),
        ("artifact_refresh", "folded into `doc` (2026-09-02)", false),
        (
            "read_markdown",
            "folded into `read_file` (2026-09-02)",
            false,
        ),
        (
            "edit_markdown",
            "folded into `edit_file` (2026-09-02)",
            false,
        ),
    ];

    /// Build the match pattern for one [`RETIRED_TOOL_NAMES`] entry.
    ///
    /// Extracted so `companion_surfaces_reference_only_real_tools` and the test
    /// that pins this behaviour share **one** implementation. A test asserting
    /// about its own copy of this regex would be green whatever the gate does.
    fn retired_name_regex(name: &str, ambiguous: bool) -> regex::Regex {
        let esc = regex::escape(name);
        let pattern = if ambiguous {
            // Tool-reference contexts only: adjacent to a delimiter that prose
            // does not put next to a bare noun, or introduced by `codescout `.
            // Note the trailing set omits `'`, which the leading set has. An
            // apostrophe after the word is the English possessive ("this
            // artifact's vectors"), not a delimiter — and nothing is lost, because
            // every quoted form (`'artifact'`, `"artifact"`) carries a LEADING
            // quote that the first branch already catches. Caught by
            // `retired_name_matching_discriminates_tool_references_from_prose` on
            // its first run, against a sentence taken from this repo's own ledger.
            format!(r#"(?:[`'"|_(]{esc}\b|\b{esc}[`"|_(]|codescout\s+{esc}\b)"#)
        } else {
            format!(r"\b{esc}\b")
        };
        regex::Regex::new(&pattern).unwrap()
    }

    /// Pins the discrimination that [`retired_name_regex`] exists for, because the
    /// gate going green after `artifact` was made ambiguous is exactly what a
    /// *broken* loosening also looks like.
    ///
    /// The three positives below are the real defects the broad `\bartifact\b`
    /// caught on 2026-09-04 and that the narrowed form must keep catching: an argv
    /// entry in `goal-stop-hook.mjs`, a call form in `subagent-guidance.mjs`, and a
    /// matcher alternation in `hooks.json`. The negatives are the prose that made
    /// narrowing necessary — including a string this repo's own hook messages now
    /// contain, so a regression here reds immediately rather than at the next
    /// unrelated edit.
    #[test]
    fn retired_name_matching_discriminates_tool_references_from_prose() {
        let amb = retired_name_regex("artifact", true);
        for fires in [
            r#"run(['artifact', 'find', '--kind', 'tracker'])"#,
            r#"artifact(action="find", kind="bug")"#,
            "use `artifact` with `action=get`",
            r#""matcher": "mcp__.*__(symbols|artifact|memory)""#,
            "codescout artifact find failed or returned empty",
            "artifact_event with action=create",
        ] {
            assert!(
                amb.is_match(fires),
                "narrowed `artifact` pattern stopped catching a real tool reference: {fires}"
            );
        }
        for quiet in [
            "For a librarian-managed artifact (docs/trackers), prefer doc(action=\"get\")",
            "the artifact catalog is machine-local and gitignored",
            "every archive-move strands its artifact's vectors",
        ] {
            assert!(
                !amb.is_match(quiet),
                "narrowed `artifact` pattern still reds on ordinary prose: {quiet}"
            );
        }

        // An unambiguous name must keep matching bare, un-delimited words — that is
        // what caught `read_markdown/edit_markdown` in a slash-separated bullet.
        let plain = retired_name_regex("read_markdown", false);
        assert!(plain.is_match("• Markdown: read_markdown/edit_markdown, NOT read_file"));
        assert!(!plain.is_match("read_markdownish is not the tool"));

        // And the table must stay honest about which entry is ambiguous: exactly
        // one qualifies, and silently adding a second would widen the blind spot
        // this test exists to bound.
        let ambiguous: Vec<&str> = RETIRED_TOOL_NAMES
            .iter()
            .filter(|(_, _, a)| *a)
            .map(|(n, _, _)| *n)
            .collect();
        assert_eq!(
            ambiguous,
            vec!["artifact"],
            "a retired name was marked ambiguous-as-English; that weakens matching for it, \
         so it needs its own entry in this test's positive/negative cases first"
        );
    }

    /// The `.mjs` twin of the test-local `scrub_shell_comments`, and it is not
    /// optional once `.mjs` is walked.
    ///
    /// The companion hooks cross-reference codescout's *Rust* symbols in comments
    /// (`guide_ledger.rs`'s `read_entries`, `src/util/fs.rs`'s `state_dir_from()`),
    /// which is exactly the "document the history without tripping the lint" case
    /// the shell scrub already exists for. Measured 2026-09-04: scrubbing removes
    /// **7 of the 8** non-tool snake_case identifiers in those files, and all seven
    /// are such cross-references.
    ///
    /// Deliberately crude — it does not track string literals, so a `//` inside a
    /// string truncates that line. That fails toward **silence** (scrubbing too
    /// much), never toward a false accusation, which is the safe direction for a
    /// gate that reaches into another repo and reds this one.
    fn scrub_js_comments(content: &str) -> String {
        let mut out = String::with_capacity(content.len());
        let mut rest = content;
        while let Some(start) = rest.find("/*") {
            out.push_str(&rest[..start]);
            match rest[start + 2..].find("*/") {
                Some(end) => rest = &rest[start + 2 + end + 2..],
                None => {
                    rest = "";
                    break;
                }
            }
        }
        out.push_str(rest);
        out.lines()
            .map(|l| match l.find("//") {
                Some(i) => &l[..i],
                None => l,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// `(file, captured name)` pairs of `mcp__codescout__<name>` that are deliberate negative
    /// inputs in a companion test, not references to a codescout tool. See
    /// `negative_fixture_exemption_is_exactly_the_four_relocate_tokens` for why each is here.
    /// There is no check that an entry is still needed: if the fixture is removed from the
    /// plugin, the entry stays inert until the same token reappears in that file.
    const NEGATIVE_FIXTURE_TOKENS: &[(&str, &str)] = &[
        ("cs-verified-relocate.test.mjs", "y"),
        ("cs-verified-relocate.test.mjs", "evil__"),
        ("cs-verified-relocate.test.mjs", "evil__edit_code"),
        ("cs-verified-relocate.test.mjs", "_edit_code"),
    ];

    fn is_negative_fixture_token(fname: &str, name: &str) -> bool {
        NEGATIVE_FIXTURE_TOKENS.contains(&(fname, name))
    }

    /// Bug `ecf86374143251f0`: `cs-verified-relocate.test.mjs` feeds the hook tool names of OTHER
    /// servers (`mcp__codescout__evil__edit_code` is a tool of a server named `codescout__evil`)
    /// to prove it stays silent. The companion-surface scan reads those as stale references to
    /// codescout tools. Only these exact `(file, token)` pairs are exempt; every other token in
    /// every other file, and any new token in this file, is still checked.
    #[test]
    fn negative_fixture_exemption_is_exactly_the_four_relocate_tokens() {
        let relocate = "cs-verified-relocate.test.mjs";
        for name in ["y", "evil__", "evil__edit_code", "_edit_code"] {
            assert!(
                is_negative_fixture_token(relocate, name),
                "`{name}` in {relocate} is a deliberate negative input"
            );
        }
        // A new nonexistent token in the same file is real drift, not a fixture.
        assert!(!is_negative_fixture_token(relocate, "replace_symbol"));
        // The same names in a live hook are real drift: the exemption is per file.
        assert!(!is_negative_fixture_token(
            "cs-verified-relocate.mjs",
            "evil__"
        ));
        assert!(!is_negative_fixture_token(
            "host-normalization.test.mjs",
            "y"
        ));
    }

    /// Companion plugin surfaces (`../claude-plugins/codescout-companion/hooks/*`)
    /// reference codescout tool names as plain text in matcher regexes, case
    /// statements, and message bodies. They drift independently of the codescout
    /// repo — the existing `prompt_surfaces_reference_only_real_tools` test does
    /// not cover them. This catches two kinds of drift:
    ///
    /// 1. **Positive match (matcher shape):** every `mcp__codescout__<name>` token
    ///    in companion hook scripts or `hooks.json` must name a real tool. Catches
    ///    PreToolUse matchers and case-statement filters.
    /// 2. **Stale-name sentinel:** known-removed names (`replace_symbol`,
    ///    `insert_code`, `remove_symbol`, `edit_lines`, `create_or_update_file`)
    ///    must not appear in live (non-comment) code in companion hook files.
    ///    Catches the wider text drift — message bodies that list nonexistent
    ///    tools to the model on SessionStart, BLOCKED notices, etc.
    ///
    /// Filters:
    /// - `*.test.sh` files: skip entirely — those exercise stale names on purpose
    ///   as regression sentinels for matcher coverage.
    /// - `NEGATIVE_FIXTURE_TOKENS`: exact `(file, token)` pairs that are deliberate negative
    ///   inputs in a companion test (another server's tool name, fed to a hook to prove it
    ///   stays silent). Per token, not per file, so the rest of that file stays checked.
    /// - Shell comments (`#`-prefixed lines): scrub before stale-name check so
    ///   header comments can document consolidation history ("replace_symbol/
    ///   insert_code/remove_symbol were consolidated into edit_code") without
    ///   tripping the lint. Matcher-shape positive checks still run on full text.
    /// - `non_codescout_tools` allowlist: host-harness tools the companion
    ///   legitimately matches alongside codescout's own (e.g. `activate_project`
    ///   is the host equivalent of codescout's `workspace`).
    ///
    /// Skips gracefully when the sibling repo isn't present (e.g. sandbox builds
    /// of just codescout). Originating evidence: U-6 (text drift) and U-14
    /// (matcher drift causing silent worktree-write-guard failure). H-3 in the
    /// hookify ledger covers the lint extension itself.
    #[tokio::test]
    async fn companion_surfaces_reference_only_real_tools() {
        use std::collections::HashSet;
        use std::path::PathBuf;

        let hooks_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .map(|p| p.join("claude-plugins/codescout-companion/hooks"));
        let hooks_dir = match hooks_dir {
            Some(p) if p.is_dir() => p,
            _ => {
                eprintln!(
                    "companion_surfaces_reference_only_real_tools: skipping — \
                 ../claude-plugins/codescout-companion/hooks not present"
                );
                return;
            }
        };

        let (_dir, server) = make_server().await;
        let real_tools: HashSet<&str> = server.tools.iter().map(|t| t.name()).collect();

        let non_codescout_tools: HashSet<&str> = ["activate_project"].into_iter().collect();

        // Read from the shared list rather than restated here — see
        // RETIRED_TOOL_NAMES for why this test previously held five names that
        // did not include any of the six the 2026-09-02 collapse retired.
        let stale_names = RETIRED_TOOL_NAMES;

        let positive_re = regex::Regex::new(r"mcp__codescout__\(?([a-z_|]+)\)?").unwrap();
        let case_re = regex::Regex::new(r"\*__([a-z_]+)").unwrap();

        let mut stale_regexes: Vec<(&str, &str, regex::Regex)> = Vec::new();
        for (name, note, ambiguous) in stale_names {
            stale_regexes.push((name, note, retired_name_regex(name, *ambiguous)));
        }

        fn scrub_shell_comments(content: &str) -> String {
            content
                .lines()
                .map(|l| {
                    let trimmed = l.trim_start();
                    if trimmed.starts_with('#') {
                        ""
                    } else {
                        l
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        }

        let mut drift = Vec::<String>::new();
        let entries: Vec<_> = std::fs::read_dir(&hooks_dir)
            .unwrap()
            .filter_map(Result::ok)
            .collect();

        for entry in entries {
            let path = entry.path();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            // `mjs` is the load-bearing addition. Every hook in the companion
            // plugin is `.mjs`; with only sh|json this walked 3 of 41 files and
            // 0 of the 20 that carry the message bodies this gate exists to
            // police. Measured 2026-09-04.
            if !matches!(ext, "sh" | "json" | "mjs") {
                continue;
            }
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("?")
                .to_string();
            if fname.ends_with(".test.sh") {
                continue;
            }
            let content = match std::fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };

            // Positive matcher-shape check runs on full text (matchers in shebang
            // lines and JSON keys don't live inside shell `#` comments).
            for cap in positive_re.captures_iter(&content) {
                let group = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                for name in group.split('|') {
                    if name.is_empty()
                        || real_tools.contains(name)
                        || is_negative_fixture_token(&fname, name)
                    {
                        continue;
                    }
                    drift.push(format!(
                        "{fname}: matcher references nonexistent tool \
                     `mcp__codescout__{name}` — update to a registered \
                     tool name or remove the alternation branch"
                    ));
                }
            }

            if ext == "sh" {
                for cap in case_re.captures_iter(&content) {
                    let name = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                    if name.is_empty()
                        || real_tools.contains(name)
                        || non_codescout_tools.contains(name)
                    {
                        continue;
                    }
                    drift.push(format!(
                        "{fname}: case-statement branch `*__{name}` cannot \
                     fire — no codescout tool named `{name}` is registered \
                     (add to non_codescout_tools allowlist if it is a \
                     host-harness tool)"
                    ));
                }
            }

            // Stale-name sentinel runs on comment-scrubbed text so header
            // documentation explaining consolidation history doesn't false-trip.
            let scrubbed = match ext {
                "sh" => scrub_shell_comments(&content),
                "mjs" => scrub_js_comments(&content),
                _ => content.clone(),
            };
            for (stale, note, re) in &stale_regexes {
                if re.is_match(&scrubbed) {
                    drift.push(format!(
                        "{fname}: contains retired tool name `{stale}` in live \
                         (non-comment) code — {note}"
                    ));
                }
            }
        }

        assert!(
            drift.is_empty(),
            "companion-surface drift detected:\n  {}",
            drift.join("\n  ")
        );
    }

    #[tokio::test]
    async fn static_doc_sources_all_readable() {
        use crate::mcp_resources::{doc::DocProvider, ResourceProvider};
        let sources = super::static_doc_sources();
        assert!(
            !sources.is_empty(),
            "static_doc_sources() should register at least one doc URI"
        );
        let provider = DocProvider::new(sources.clone());
        for src in &sources {
            let res = provider.read(&src.uri).await;
            assert!(
                res.is_ok(),
                "doc:// URI {} failed to read: {:?}",
                src.uri,
                res.err()
            );
            assert!(
                !src.content.is_empty(),
                "doc:// URI {} embedded content is empty",
                src.uri
            );
        }
    }

    #[tokio::test]
    async fn find_tool_returns_none_for_unknown() {
        let (_dir, server) = make_server().await;
        assert!(server.find_tool("nonexistent_tool").is_none());
        assert!(server.find_tool("").is_none());
        assert!(server.find_tool("READ_FILE").is_none()); // case-sensitive
    }
    /// The advertised surface after the 2026-09-02 tool-surface collapse.
    ///
    /// **A pin, not a count.** `tool_surface_under_budget` next door bounds the surface's
    /// SIZE and is satisfied by any set that fits; this bounds its MEMBERSHIP. The two fail
    /// in different directions, which is the point — a tool swapped for one of equal length
    /// moves neither the budget nor the tool count, and only this test notices.
    ///
    /// Adding a tool is a deliberate edit here, and the assertion names it. A RETIRED name
    /// reappearing is a regression, and the second loop is what catches that specifically:
    /// an equality check alone would report "left != right" over two 21-element lists and
    /// leave the reader to diff them, where the loop names the offender and the date it went.
    ///
    /// The dead list is exactly the six the collapse retired — five folded into `doc`
    /// (Tasks 3-6) and two markdown tools folded into `read_file`/`edit_file` (Tasks 7-8).
    /// There is deliberately **no alias shim**: these names return the MCP unknown-tool
    /// error rather than resolving, so the failure is loud at the call site rather than a
    /// silent redirect that outlives the rename.
    ///
    /// **The two assertions are ORDERED, and the second is only reachable when the first
    /// passes.** Verified 2026-09-03 by mutation: renaming `ReadFile::name()` to
    /// `read_markdown` fires the equality assert, and the loop never runs. Reaching the loop
    /// took a two-part mutation — rename the tool AND swap the name in `expected` — which is
    /// precisely the case it exists for. The equality assert catches an ACCIDENT (a
    /// registration leaked in, a tool vanished); the loop catches a considered-but-wrong
    /// edit, where someone updated both sides and made a retired name look intended. Neither
    /// is redundant with the other, and only the loop names the retirement date.
    #[tokio::test]
    async fn the_registry_is_exactly_the_post_collapse_surface() {
        let (_dir, server) = make_server().await;
        let mut names: Vec<&str> = server.tools.iter().map(|t| t.name()).collect();
        names.sort();

        let mut expected = vec![
            "approve_write",
            "call_graph",
            "create_file",
            "edit_code",
            "edit_file",
            "get_guide",
            "grep",
            "index",
            "library",
            "memory",
            "onboarding",
            "read_file",
            "references",
            "run_command",
            "semantic_search",
            "symbol_at",
            "symbols",
            "tree",
            "workspace",
        ];
        // `doc` and `librarian` are registered in every build, so the surface is 21 tools in
        // every lane.
        expected.extend(["doc", "librarian"]);
        expected.sort();

        assert_eq!(
            names, expected,
            "the advertised tool set changed. Adding a tool is a deliberate edit to this \
         list; if you did not intend one, a registration leaked in."
        );

        // Reads the shared RETIRED_TOOL_NAMES rather than restating six of
        // them. The companion-surface gate reads the same list, so retiring a
        // tool is one edit and both directions follow — "must not be
        // registered" here, "must not be named in companion hook text" there.
        // They had drifted into two disjoint lists; see RETIRED_TOOL_NAMES.
        for (dead, note, _ambiguous) in RETIRED_TOOL_NAMES {
            assert!(
                server.find_tool(dead).is_none(),
                "`{dead}` was retired ({note}) and must not be registered again. There is no \
                 alias shim by design — the old name returns the MCP unknown-tool error."
            );
        }
    }

    #[tokio::test]
    async fn the_document_tool_is_named_doc() {
        let (_dir, server) = make_server().await;
        assert!(server.find_tool("doc").is_some(), "doc must be registered");
        assert!(
            server.find_tool("artifact").is_none(),
            "artifact was renamed to doc on 2026-09-02; nothing may register the old name"
        );
    }

    #[tokio::test]
    async fn tool_names_are_unique() {
        let (_dir, server) = make_server().await;
        let mut names: Vec<&str> = server.tools.iter().map(|t| t.name()).collect();
        let original_len = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), original_len, "duplicate tool names found");
    }

    #[tokio::test]
    async fn all_tools_have_valid_schemas() {
        let (_dir, server) = make_server().await;
        for tool in &server.tools {
            let schema = tool.input_schema();
            assert!(
                schema.is_object(),
                "tool '{}' schema is not an object",
                tool.name()
            );
            // Every schema should have "type": "object" at minimum
            assert_eq!(
                schema["type"],
                "object",
                "tool '{}' schema missing type:object",
                tool.name()
            );
        }
    }

    /// Phase 5: pinnable tools must advertise the optional `workspace` pin in
    /// their list_tools schema; session/global/librarian tools must not.
    #[tokio::test]
    async fn pinnable_tools_advertise_workspace_param() {
        let (_dir, server) = make_server().await;
        let (mut saw_pinnable, mut saw_unpinnable) = (false, false);
        for tool in &server.tools {
            if tool.pinnable() {
                let mut schema_obj = tool.input_schema().as_object().cloned().unwrap_or_default();
                CodeScoutServer::inject_workspace_param(&mut schema_obj);
                let has_ws = schema_obj
                    .get("properties")
                    .and_then(|p| p.as_object())
                    .is_some_and(|p| p.contains_key("workspace"));
                assert!(
                    has_ws,
                    "pinnable tool '{}' must advertise the `workspace` param",
                    tool.name()
                );
                saw_pinnable = true;
            } else {
                saw_unpinnable = true;
            }
        }
        assert!(
            saw_pinnable && saw_unpinnable,
            "partition must be non-trivial"
        );

        let pinnable: std::collections::HashSet<&str> = server
            .tools
            .iter()
            .filter(|t| t.pinnable())
            .map(|t| t.name())
            .collect();
        for n in ["read_file", "edit_file", "memory", "grep"] {
            assert!(pinnable.contains(n), "{n} must be pinnable");
        }
        // `doc` and `librarian` are registered in every build.
        for n in ["doc", "librarian"] {
            assert!(pinnable.contains(n), "{n} must be pinnable");
        }
        // Positive form first. `!pinnable.contains(n)` is also true for a name no tool
        // produces — rename `Workspace` and the loop below keeps passing while guarding
        // nothing. So each listed name must be a REGISTERED tool before its absence from
        // `pinnable` means anything.
        let registered: std::collections::HashSet<&str> =
            server.tools.iter().map(|t| t.name()).collect();
        for n in ["workspace", "get_guide"] {
            assert!(
                registered.contains(n),
                "'{n}' is not a registered tool, so asserting it is not pinnable is vacuous — \
                 update this list to the tool's current name"
            );
            assert!(!pinnable.contains(n), "{n} must NOT be pinnable");
        }
    }
    /// Names in `Tool::pinnable`'s exclusion arm that no registered tool produces and are
    /// not on `exempt`. Pure over its inputs so the red case can be driven from a fixture.
    fn unaccounted_pinnable_arm_names<'a>(
        arm: &'a [String],
        registered: &std::collections::HashSet<&str>,
        exempt: &[&str],
    ) -> Vec<&'a str> {
        arm.iter()
            .map(String::as_str)
            .filter(|n| !registered.contains(n) && !exempt.contains(n))
            .collect()
    }

    /// The string literals inside `Tool::pinnable`'s `matches!( self.name(), … )` arm,
    /// read from the source so a name added to the arm is checked without being restated
    /// here. Balanced-paren scan: a bare `find(')')` lands on `self.name()`'s own paren,
    /// which precedes every literal (the same trap `tests/doc_tool_refs.rs` documents).
    fn pinnable_arm_names(src: &str) -> Vec<String> {
        let Some(at) = src.find("fn pinnable(&self) -> bool {") else {
            return Vec::new();
        };
        let Some(m) = src[at..].find("matches!").map(|i| at + i) else {
            return Vec::new();
        };
        let Some(open) = src[m..].find('(').map(|i| m + i) else {
            return Vec::new();
        };
        let mut depth = 0usize;
        let mut close = open;
        for (i, b) in src.as_bytes()[open..].iter().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        close = open + i;
                        break;
                    }
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        let mut rest = &src[open..close];
        while let Some(s) = rest.find('"') {
            let after = &rest[s + 1..];
            let Some(e) = after.find('"') else { break };
            out.push(after[..e].to_string());
            rest = &after[e + 1..];
        }
        out
    }

    /// Every name in `Tool::pinnable`'s exclusion arm is produced by a registered tool, or is
    /// on a NAMED exemption. The arm is the other half of the pair
    /// `pinnable_tools_advertise_workspace_param` asserts: a name here that no tool
    /// produces is a dead arm, and a renamed tool silently drops out of the exclusion.
    #[tokio::test]
    async fn every_pinnable_exclusion_names_a_registered_tool_or_a_named_exemption() {
        let (_dir, server) = make_server().await;
        let registered: std::collections::HashSet<&str> =
            server.tools.iter().map(|t| t.name()).collect();

        // The exemption is tied to the TYPE that owns the name, so renaming the type's
        // name without updating the arm reds here rather than leaving a free-floating string.
        //  * `__probe_description_cap__`: registered only under `CODESCOUT_PROBE=1`.
        //
        // `activate_project` used to be a second exemption: `ActivateProject` is dispatched
        // to by `Workspace` (`action="activate"`) and never registered on its own, so its arm
        // was dead for the wire surface. The arm is gone, and putting the name back reds
        // below, because no registered tool produces it.
        let exempt = [crate::tools::probe::ProbeTool.name()];
        assert_eq!(
            exempt,
            ["__probe_description_cap__"],
            "an exemption's owning type no longer carries the name the arm lists"
        );

        let src = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/tools/core/types.rs"
        ))
        .unwrap();
        let arm = pinnable_arm_names(&src);
        assert!(
            arm.len() >= 4,
            "control: parsed only {} names from `Tool::pinnable`'s arm ({arm:?}); an empty \
         parse would make this test pass over nothing",
            arm.len()
        );
        // Control that the production names the other test relies on were actually parsed.
        for n in ["workspace", "get_guide", "onboarding"] {
            assert!(
                arm.iter().any(|a| a == n),
                "control: `{n}` missing from {arm:?}"
            );
        }

        let bad = unaccounted_pinnable_arm_names(&arm, &registered, &exempt);
        assert!(
            bad.is_empty(),
            "`Tool::pinnable` lists {bad:?}, which no registered tool produces and no named \
         exemption covers — a renamed tool has dropped out of the exclusion, or the arm \
         names a tool that does not exist"
        );
    }

    /// Positive twin and negative control for `unaccounted_pinnable_arm_names`: a name no tool
    /// produces is reported; a registered one and an exempt one are not.
    #[test]
    fn unaccounted_pinnable_arm_names_reports_only_the_unproduced() {
        let registered: std::collections::HashSet<&str> =
            ["workspace", "onboarding"].into_iter().collect();
        let arm: Vec<String> = ["workspace", "onboarding", "gone_tool", "probe_only"]
            .into_iter()
            .map(String::from)
            .collect();
        assert_eq!(
            unaccounted_pinnable_arm_names(&arm, &registered, &["probe_only"]),
            vec!["gone_tool"]
        );
        assert!(
            unaccounted_pinnable_arm_names(&arm[..2], &registered, &[]).is_empty(),
            "all-registered arm must report nothing"
        );
    }

    /// `pinnable_arm_names` against a fixture shaped like the production arm, including the
    /// `self.name()` paren that precedes every literal.
    #[test]
    fn pinnable_arm_names_reads_every_literal_in_the_matches_arm() {
        let src = r#"
        fn pinnable(&self) -> bool {
            !matches!(
                self.name(),
                "workspace"
                    | "a_b"
            )
        }
        fn other() { let _ = "not_in_arm"; }
    "#;
        assert_eq!(pinnable_arm_names(src), vec!["workspace", "a_b"]);
        assert!(pinnable_arm_names("fn nothing() {}").is_empty());
    }

    /// The injected `workspace` param is optional (never added to `required`),
    /// preserves existing properties, and is idempotent.
    #[test]
    fn inject_workspace_param_is_optional_and_idempotent() {
        let mut schema = serde_json::json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        })
        .as_object()
        .unwrap()
        .clone();
        CodeScoutServer::inject_workspace_param(&mut schema);
        let props = schema["properties"].as_object().unwrap();
        assert!(
            props.contains_key("workspace"),
            "workspace must be injected"
        );
        assert!(
            props.contains_key("path"),
            "existing properties must be preserved"
        );
        let required: Vec<&str> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert!(
            !required.contains(&"workspace"),
            "workspace must stay optional"
        );
        // Idempotent: a second injection neither duplicates nor panics.
        CodeScoutServer::inject_workspace_param(&mut schema);
        assert_eq!(schema["properties"].as_object().unwrap().len(), 2);
    }

    /// Forward guard: pins the PRESENCE of the routing clause, because this string is
    /// the single most attractive compression target on the entire surface and the
    /// analysis that finds it cannot see why it must stay.
    ///
    /// This one description is injected into all 24 pinnable tools, so it costs 179
    /// chars x 24 = 4,296 on the wire — 7.6% of the surface for one sentence, and the
    /// only 24x multiplier there is. An n-gram redundancy sweep ranks it FIRST. hamsa
    /// A-28 nearly cut its last clause on exactly that reasoning and measured it
    /// instead:
    ///
    /// | arm | description | passed |
    /// |---|---|---|
    /// | base | 132 chars, all three claims | **10/10** |
    /// | treatment | 53 chars, routing clause dropped | 8/10 |
    /// | control-null | description removed, knob kept | 9/10 |
    /// | control-positive | + mandatory directive forbidding the pin | **0/10** |
    ///
    /// Every failure in the two cut arms was the SAME one, and none occurred in base:
    /// the model reached for `workspace(action="activate", ...)`, which is GLOBAL and
    /// clobbers a concurrently-working parent session — the exact condition the
    /// per-call pin exists for. So `For concurrent subagents in different workspaces`
    /// does not DESCRIBE the parameter, it DISPLACES a competing prior.
    ///
    /// The counts are small (10/10 vs 8/10 is Fisher p~0.47) and the disposition does
    /// not rest on them. P-4 puts the burden on the DELETION to show it does not
    /// regress; 8/10 against 10/10 does not discharge it. A cut that cannot prove
    /// safety does not ship — it need not be proven harmful.
    ///
    /// Contrast `augment_schema_does_not_restate_the_merge_rule_per_field`, whose cut
    /// DID ship: prose restating what a parameter NAME already implies is cargo cult
    /// (A-27, 882 chars, 20/20 with zero statements and no cue). The discriminator is
    /// not redundancy but function — does the sentence DESCRIBE the parameter, or
    /// DISPLACE something the model would otherwise reach for?
    ///
    /// Shortening this string needs a NEW base arm (P-3), not a byte budget.
    ///
    /// Ledger: `docs/trackers/prompt-hamsa-audit-log.md` A-28.
    /// Scenario: `prompt-engineering/scenarios/workspace-pin-routing/`.
    #[test]
    fn injected_workspace_description_keeps_the_routing_clause() {
        let mut schema = serde_json::Map::new();
        CodeScoutServer::inject_workspace_param(&mut schema);
        let desc = schema["properties"]["workspace"]["description"]
            .as_str()
            .expect("injected workspace param must carry a description");

        assert!(
            desc.contains("concurrent subagents in different workspaces"),
            "the routing clause is gone. A-28 measured its removal: 10/10 -> 8/10, and \
             every failure was the model reaching for the globally-scoped \
             workspace(action=\"activate\") instead of the per-call pin. It displaces a \
             competing prior rather than describing the parameter, so it does not come \
             out for bytes — re-cutting needs a new base arm. Got: {desc:?}"
        );
        assert!(
            desc.contains("omit for the active project"),
            "the default-behaviour clause is gone; A-28 tested dropping the ROUTING \
             clause only, so cutting this one is a separate intervention needing its \
             own arm. Got: {desc:?}"
        );
    }

    #[tokio::test]
    async fn all_tools_have_descriptions() {
        let (_dir, server) = make_server().await;
        for tool in &server.tools {
            let desc = tool.description();
            assert!(
                !desc.is_empty(),
                "tool '{}' has empty description",
                tool.name()
            );
        }
    }

    /// Every observed call shape that routes to a topic which has opted into
    /// section-grain delivery must be served by some declared section, or
    /// waived with a reason. Gate 2. Replaces
    /// `every_guide_topic_is_triggered_or_declared_pull_only`, whose
    /// triggered-or-pull-only check is now subsumed: a call shape that reaches
    /// a declaring topic but no section is the section-grain form of the same
    /// defect that gate caught at whole-topic grain.
    ///
    /// Finite because call shapes are: 88 distinct rows in
    /// `src/prompts/shape_census.txt`, generated from real transcripts across
    /// every profile on this machine (script in
    /// `docs/superpowers/plans/2026-08-27-get-guide-section-grain.md` Task 9).
    ///
    /// Scoped to topics that have opted into section grain via
    /// `GUIDE_INDEX.declares(topic)` — `librarian` and `tracker-conventions` today — so it is
    /// meaningful in Phase 1 and widens automatically as later phases land
    /// declarations on other topics.
    ///
    /// Blind to any shape the census does not hold: it was recorded before
    /// `doc.rekey_prefix`, `doc.state_at`, `doc.graft` and `librarian.audit_log` existed.
    #[tokio::test]
    async fn every_observed_shape_of_a_declaring_topic_has_a_section() {
        // Gate 2. Finite because call shapes are: 88 distinct across 170,465 observed
        // calls. Scoped to topics that have opted into section grain, so it is
        // meaningful in Phase 1 and widens automatically as Phases 2-3 land.
        use crate::prompts::guide_index::GUIDE_INDEX;
        let (_dir, server) = make_server().await;

        // Each probe stands for a RESULT SHAPE a real call returns, because
        // `relevant_guide_topic` reads the result's content to pick the topic. The
        // doctor-shaped probe is not decoration: `names_tracker_path` scans `path`
        // inside a `violations` array, and a real doctor scan names tracker and bug
        // files (measured 2026-08-31: 128 of 138), so without it the content branch
        // is unreachable from this test and every `serves: librarian.doctor`
        // declaration reads as covered while never being delivered.
        // docs/issues/archive/2026-08-31-a-served-section-can-be-unreachable-via-topic-routing.md
        let probes = [
            serde_json::json!({}),
            serde_json::json!({"abs_path": "docs/issues/x.md"}),
            serde_json::json!({"abs_path": "docs/trackers/x.md"}),
            serde_json::json!({"violations": [{"path": "docs/trackers/x.md"}]}),
        ];

        let registered: Vec<&str> = server.tools.iter().map(|t| t.name()).collect();
        // (tool, topic) pairs actually JUDGED: a probe that routed to a declaring topic and was
        // checked for coverage. Counted after the `declares` check, not when the row resolves,
        // so a router that stopped reaching any declaring topic cannot leave this gate green
        // having judged nothing.
        let mut judged: std::collections::BTreeMap<(String, String), usize> = Default::default();
        let mut uncovered: Vec<String> = Vec::new();

        for census_shape in census_shapes() {
            // A row whose tool is neither registered, renamed nor recorded as retired is a
            // stale census, not a row to step over: skipping it is how every `doc.*` shape
            // went unchecked after the `artifact` -> `doc` rename.
            // docs/issues/2026-10-16-observed-shapes-gate-skips-every-doc-shape.md
            let shape = match resolve_census_row(census_shape, &registered) {
                CensusRow::Live(shape) => shape,
                CensusRow::Retired(_) => continue,
                CensusRow::Unresolved => panic!(
                    "census row `{census_shape}` names no registered tool and is neither \
                 renamed nor retired; see \
                 every_census_row_resolves_to_a_live_tool_or_a_recorded_retirement"
                ),
            };
            let shape = shape.as_str();
            let tool_name = shape.split('.').next().unwrap();
            let tool = server
                .tools
                .iter()
                .find(|t| t.name() == tool_name)
                .expect("resolve_census_row returned Live only for a registered tool");
            // Pair each probe with the topic IT routes to, rather than fixing one
            // topic for all of them. `find_map` took the first `Some`, and the empty
            // probe yields `Some("librarian")` unconditionally — so coverage was only
            // ever evaluated against `librarian`, and a shape whose real results route
            // elsewhere was never checked against the topic it actually reaches.
            // That is the runtime relationship this gate exists to model.
            for generic_probe in &probes {
                // The generic probes stand for results that name a tracker path, which is
                // all a `find` or `get` returns. A real `list_stale` result also carries
                // `threshold_hours`, which the router reads (`names_tracker_path`) to send it
                // to `librarian`; probing it with the bare path shape judged a call that
                // cannot happen, and needed a waiver to excuse it.
                // docs/issues/2026-10-17-doc-list-stale-on-an-augmented-tracker-routes-to-tracker-conventions-and-gets-only-the-preamble.md
                let probe = &probe_as_the_shape_returns(shape, generic_probe);
                let Some(topic) = tool.relevant_guide_topic(probe) else {
                    continue;
                };
                if !GUIDE_INDEX.declares(topic) {
                    continue;
                }
                judge_shape(tool_name, topic, shape, probe, &mut judged, &mut uncovered);
            }
        }
        assert!(
            uncovered.is_empty(),
            "call shapes route to a declaring topic but no section there serves them, and no \
         SECTION_WAIVERS entry carries the shape as a whole word: {uncovered:#?}. Add a \
         `serves:` declaration in that topic, or a SECTION_WAIVERS entry naming the shape and \
         saying why. An undeclared shape gets only the preamble."
        );
        // The loop above is evidence only for the (tool, topic) pairs it judged. Name the four
        // this gate exists for, so a router or registry change that leaves one unjudged fails
        // here instead of narrowing the gate silently.
        for (tool, topic) in [
            ("doc", "librarian"),
            ("doc", "tracker-conventions"),
            ("librarian", "librarian"),
            ("librarian", "tracker-conventions"),
        ] {
            assert!(
                judged
                    .get(&(tool.to_string(), topic.to_string()))
                    .copied()
                    .unwrap_or(0)
                    > 0,
                "Gate 2 judged no `{tool}` census shape against `{topic}` (judged: {judged:?}): \
             it would pass while checking none of them."
            );
        }
    }
    /// The (tool, topic) pairs Gate 2 has judged, with how many probes each took.
    type JudgedPairs = std::collections::BTreeMap<(String, String), usize>;

    /// Gate 2's decision, on its own so it can be tested: a call shape that routes to declaring
    /// `topic` on a result shaped like `probe` is acceptable when some section there serves it
    /// (`GUIDE_INDEX`) or a `SECTION_WAIVERS` row for the topic names it as a whole word
    /// (`prompts::shape_is_waived`). It takes the real inputs rather than two booleans, so a test
    /// of it exercises the real coverage lookup and the real waiver matcher.
    ///
    /// Inline in the gate this was `if !(covered || shape_is_waived(..))`, and nothing read that
    /// condition but the gate: forcing it to `false`, or either operand to `true`, left every test
    /// green, so the gate could not fail on a coverage gap. Measured 2026-10-17 by mutation.
    /// docs/issues/2026-10-16-observed-shapes-gate-skips-every-doc-shape.md
    fn shape_is_served_or_waived(topic: &str, shape: &str, probe: &serde_json::Value) -> bool {
        use crate::prompts::guide_index::GUIDE_INDEX;
        let served = !GUIDE_INDEX
            .match_sections(topic, Some(shape), probe)
            .is_empty();
        served || crate::prompts::shape_is_waived(topic, shape)
    }

    /// Judge one (shape, topic, probe) the router reached: count the pair as judged, and record the
    /// shape in `uncovered` when [`shape_is_served_or_waived`] refuses it. The counter and the
    /// decision live in this one function, so a pair can never be counted without being decided.
    fn judge_shape(
        tool_name: &str,
        topic: &str,
        shape: &str,
        probe: &serde_json::Value,
        judged: &mut JudgedPairs,
        uncovered: &mut Vec<String>,
    ) {
        *judged
            .entry((tool_name.to_string(), topic.to_string()))
            .or_default() += 1;
        if !shape_is_served_or_waived(topic, shape, probe) {
            uncovered.push(format!(
                "`{shape}` -> `{topic}` on a result shaped like {probe}"
            ));
        }
    }

    /// The result shape a real call of `shape` returns, given a generic probe that names a path.
    ///
    /// Only `doc.list_stale` differs: its result carries `threshold_hours` (a key no other
    /// librarian result has, `refresh_stale.rs`), which is what `names_tracker_path` reads to
    /// keep it off `tracker-conventions`. Every other shape is probed as given.
    fn probe_as_the_shape_returns(shape: &str, probe: &serde_json::Value) -> serde_json::Value {
        let mut probe = probe.clone();
        if shape == "doc.list_stale" {
            probe["threshold_hours"] = serde_json::json!(24);
        }
        probe
    }

    /// How a `shape_census.txt` row stands against the tool registry today.
    #[derive(Debug, PartialEq, Eq)]
    enum CensusRow {
        /// Resolves to a registered tool; carries the shape under today's name.
        Live(String),
        /// Names a tool that no longer exists, with the recorded reason.
        Retired(&'static str),
        /// Neither registered, renamed nor retired: the census and these tables disagree.
        Unresolved,
    }

    /// Exact census shapes whose tool AND action both changed in a rename.
    const CENSUS_RENAMED_SHAPES: &[(&str, &str)] = &[
        // The 2026-09-02 collapse folded the sibling `artifact_*` tools into `doc` actions.
        ("artifact_augment", "doc.augment"),
        ("artifact_refresh.list_stale", "doc.list_stale"),
        ("artifact_refresh.gather", "doc.gather"),
        ("artifact_event.list", "doc.event_list"),
        ("artifact_event.create", "doc.event_create"),
    ];

    /// Census tool names that were renamed, the action keeping its spelling: `old.x` is `new.x`.
    const CENSUS_RENAMED_TOOLS: &[(&str, &str)] = &[("artifact", "doc")];

    /// Census tool names the registry does not have and `RETIRED_TOOL_NAMES` does not cover:
    /// stray transcript rows with no successor, each with its reason. The 2026-09-02 collapse
    /// retirements (`read_markdown`, `edit_markdown`, ...) are deliberately NOT repeated here;
    /// they come from `RETIRED_TOOL_NAMES`, the one table of dead tool names.
    const CENSUS_STRAY_TOOLS: &[(&str, &str)] = &[
        (
            "Edit",
            "Claude Code's built-in editor, not a codescout tool; the row is a misrouted call.",
        ),
        (
            "peer",
            "PeerTool registers only when `peer_enabled_at_runtime` opts in, which `make_server` \
         does not; the one row (`peer.list`, count 1) also names an action `peer` does not \
         have (status, query, explore, knowledge), so it could not be judged when registered.",
        ),
        (
            "replace_all",
            "Spells an `edit_file` parameter, not a tool; a single stray row (count 1) with no successor.",
        ),
        (
            "run_file",
            "Not registered in this server today; a single stray row (count 1) with no successor.",
        ),
    ];
    /// Why a census tool name that is not registered may be stepped over, if it may.
    ///
    /// A name the rename tables map to a live tool never gets retired here (it resolves through
    /// the rename), so an unknown action under a renamed prefix (`artifact_refresh.other`) stays
    /// `Unresolved` rather than being retired by `RETIRED_TOOL_NAMES`'s entry for the old name.
    fn census_retirement(tool: &str) -> Option<&'static str> {
        if let Some((_, why)) = CENSUS_STRAY_TOOLS.iter().find(|(t, _)| *t == tool) {
            return Some(why);
        }
        let renamed = CENSUS_RENAMED_TOOLS.iter().any(|(old, _)| *old == tool)
            || CENSUS_RENAMED_SHAPES
                .iter()
                .any(|(old, _)| old.split('.').next() == Some(tool));
        if renamed {
            return None;
        }
        RETIRED_TOOL_NAMES
            .iter()
            .find(|(name, _, _)| *name == tool)
            .map(|(_, note, _)| *note)
    }

    /// Resolve one census row against the registered tool names. Never skips: a row is
    /// `Live`, `Retired` with a recorded reason, or `Unresolved`, which callers must fail on.
    fn resolve_census_row(shape: &str, registered: &[&str]) -> CensusRow {
        let current = CENSUS_RENAMED_SHAPES
            .iter()
            .find(|(old, _)| *old == shape)
            .map(|(_, new)| (*new).to_string())
            .or_else(|| {
                let (tool, action) = match shape.split_once('.') {
                    Some((t, a)) => (t, Some(a)),
                    None => (shape, None),
                };
                CENSUS_RENAMED_TOOLS
                    .iter()
                    .find(|(old, _)| *old == tool)
                    .map(|(_, new)| match action {
                        Some(a) => format!("{new}.{a}"),
                        None => (*new).to_string(),
                    })
            })
            .unwrap_or_else(|| shape.to_string());
        let current_tool = current.split('.').next().unwrap();
        if registered.contains(&current_tool) {
            return CensusRow::Live(current);
        }
        let census_tool = shape.split('.').next().unwrap();
        match census_retirement(census_tool) {
            Some(why) => CensusRow::Retired(why),
            None => CensusRow::Unresolved,
        }
    }

    /// The census rows, comments and blanks removed, each as the shape it names.
    fn census_shapes() -> Vec<&'static str> {
        include_str!("prompts/shape_census.txt")
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| l.split_whitespace().next().unwrap())
            .collect()
    }

    /// Gate 2's loop used to `continue` past a census row whose tool name resolved to nothing.
    /// The census was recorded while the document tool was `artifact`; it is `doc` now, so every
    /// `artifact.*` row (about 10,100 of the calls, against about 830 `librarian.*` ones) was
    /// skipped and the gate verified only the rows whose name had not changed — green because it
    /// skipped its subject. This is the guard on the skip: every row must resolve to a live tool
    /// or carry a recorded retirement, so the next rename fails here instead of narrowing Gate 2.
    ///
    /// It also refuses to pass on an empty or truncated census: the unresolved check alone is
    /// monotone under removal (a census with no rows has no unresolved ones), so the row count and
    /// the per-tool Live counts are floors, not totals. They sit below today's counts (88 rows,
    /// 16 resolving to `doc`, 9 to `librarian`) and census rows are never added without
    /// regenerating it, so they never need revising upward.
    /// docs/issues/2026-10-16-observed-shapes-gate-skips-every-doc-shape.md
    #[tokio::test]
    async fn every_census_row_resolves_to_a_live_tool_or_a_recorded_retirement() {
        let (_dir, server) = make_server().await;
        let registered: Vec<&str> = server.tools.iter().map(|t| t.name()).collect();
        let rows = census_shapes();
        let mut unresolved: Vec<&str> = Vec::new();
        let mut live_by_tool: std::collections::BTreeMap<String, usize> = Default::default();
        for row in &rows {
            match resolve_census_row(row, &registered) {
                CensusRow::Live(shape) => {
                    *live_by_tool
                        .entry(shape.split('.').next().unwrap().to_string())
                        .or_default() += 1;
                }
                CensusRow::Retired(_) => {}
                CensusRow::Unresolved => unresolved.push(row),
            }
        }
        assert!(
            unresolved.is_empty(),
            "census rows {unresolved:?} name no registered tool, no rename in \
         CENSUS_RENAMED_SHAPES / CENSUS_RENAMED_TOOLS and no retirement in \
         CENSUS_STRAY_TOOLS or RETIRED_TOOL_NAMES (registered: {registered:?}). Gate 2 would \
         skip them. Rename them to today's tool, or record why the tool is gone."
        );
        assert!(
            rows.len() >= 60,
            "the census parsed to only {} rows: it is empty or truncated, and every check here \
         would pass over it",
            rows.len()
        );
        for (tool, floor) in [("doc", 10usize), ("librarian", 5)] {
            let live = live_by_tool.get(tool).copied().unwrap_or(0);
            assert!(
                live >= floor,
                "only {live} census rows resolve to a live `{tool}` shape (floor {floor}; live: \
             {live_by_tool:?}): the renames that carry the census to today's names are missing"
            );
        }
    }
    /// The tables above must not outlive their reason: a retirement for a tool that is registered
    /// again, or a rename whose target does not exist, would let the census row resolve to
    /// nothing the gate checks. A rename must also land on a real ACTION of its target (the
    /// way Gate 6 checks a declared shape), since a renamed shape naming an action `doc` does not
    /// have is judged against a call no one can make. And the resolver must fail an unknown name
    /// rather than skip it.
    #[tokio::test]
    async fn census_renames_and_retirements_are_not_stale() {
        let (_dir, server) = make_server().await;
        let registered: Vec<&str> = server.tools.iter().map(|t| t.name()).collect();
        let actions_of = |tool: &str| -> Vec<String> {
            server
                .tools
                .iter()
                .find(|t| t.name() == tool)
                .expect("checked registered before asking for its actions")
                .input_schema()
                .get("properties")
                .and_then(|p| p.get("action"))
                .and_then(|a| a.get("enum"))
                .and_then(|e| e.as_array())
                .map(|v| {
                    v.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };

        for (old, new) in CENSUS_RENAMED_SHAPES {
            let (target, action) = new.split_once('.').unwrap_or_else(|| {
                panic!("CENSUS_RENAMED_SHAPES `{old}` -> `{new}` names no action")
            });
            assert!(
                registered.contains(&target),
                "CENSUS_RENAMED_SHAPES `{old}` -> `{new}`: `{target}` is not a registered tool"
            );
            assert!(
                actions_of(target).iter().any(|a| a == action),
                "CENSUS_RENAMED_SHAPES `{old}` -> `{new}`: `{action}` is not one of `{target}`'s \
             actions ({})",
                actions_of(target).join(", ")
            );
        }
        for (old, new) in CENSUS_RENAMED_TOOLS {
            assert!(
                registered.contains(new),
                "CENSUS_RENAMED_TOOLS `{old}` -> `{new}`: `{new}` is not a registered tool"
            );
            assert!(
                !registered.contains(old),
                "CENSUS_RENAMED_TOOLS `{old}` is a registered tool again; drop the rename so \
             its rows are checked under their own name"
            );
        }
        // Every census row a rename carried over must land on a real action of its new tool.
        for row in census_shapes() {
            if let CensusRow::Live(now) = resolve_census_row(row, &registered) {
                if now != row {
                    if let Some((tool, action)) = now.split_once('.') {
                        assert!(
                            actions_of(tool).iter().any(|a| a == action),
                            "census row `{row}` resolves to `{now}`, but `{action}` is not one of \
                         `{tool}`'s actions ({})",
                            actions_of(tool).join(", ")
                        );
                    }
                }
            }
        }
        for (tool, why) in CENSUS_STRAY_TOOLS {
            assert!(
                !registered.contains(tool),
                "CENSUS_STRAY_TOOLS `{tool}` is a registered tool again; drop the entry"
            );
            assert!(
                !RETIRED_TOOL_NAMES.iter().any(|(name, _, _)| name == tool),
                "CENSUS_STRAY_TOOLS `{tool}` is already in RETIRED_TOOL_NAMES; one table per fact"
            );
            assert!(
                why.len() > 40,
                "CENSUS_STRAY_TOOLS `{tool}` needs a real reason, not a placeholder"
            );
        }

        // The resolver's outcomes, on a fixed registry so the tables cannot change them.
        let fixed = ["doc", "symbols"];
        assert_eq!(
            resolve_census_row("symbols", &fixed),
            CensusRow::Live("symbols".to_string())
        );
        assert_eq!(
            resolve_census_row("artifact.update", &fixed),
            CensusRow::Live("doc.update".to_string()),
            "an `artifact.*` row must be checked as the `doc.*` shape it became"
        );
        assert_eq!(
            resolve_census_row("artifact_event.create", &fixed),
            CensusRow::Live("doc.event_create".to_string())
        );
        assert_eq!(
            resolve_census_row("artifact_augment", &fixed),
            CensusRow::Live("doc.augment".to_string()),
            "a whole-shape rename (tool AND action) resolves through CENSUS_RENAMED_SHAPES"
        );
        assert_eq!(
            resolve_census_row("artifact_refresh.list_stale", &fixed),
            CensusRow::Live("doc.list_stale".to_string())
        );
        assert_eq!(
            resolve_census_row("no_such_tool.x", &fixed),
            CensusRow::Unresolved,
            "an unknown tool must be Unresolved (a failure), never skipped"
        );
        assert_eq!(
            resolve_census_row("artifact_refresh.other", &fixed),
            CensusRow::Unresolved,
            "an unknown action under a renamed prefix must not be retired by the old name's entry \
         in RETIRED_TOOL_NAMES"
        );
        assert!(matches!(
            resolve_census_row("Edit", &fixed),
            CensusRow::Retired(_)
        ));
        // The markdown retirements come from RETIRED_TOOL_NAMES, not from a second copy.
        let from_table = RETIRED_TOOL_NAMES
            .iter()
            .find(|(name, _, _)| *name == "read_markdown")
            .map(|(_, note, _)| *note)
            .expect("RETIRED_TOOL_NAMES records read_markdown");
        assert_eq!(
            resolve_census_row("read_markdown", &fixed),
            CensusRow::Retired(from_table)
        );
    }
    /// Gate 2's decision is pinned here, because the gate cannot be: it reads the real corpus, which
    /// is green, so a decision that always said yes would leave it green too. Each case below is one a
    /// mutation of the decision (`false`, an operand forced true, `||` to `&&`, a `contains` waiver
    /// match) gets wrong.
    ///
    /// The precondition asserts matter as much as the verdicts: "served without a waiver" is only a
    /// test of the served arm if no waiver names the shape, and likewise the other way round.
    #[test]
    fn gate_two_refuses_a_gap_and_accepts_a_served_or_a_waived_shape() {
        use crate::prompts::guide_index::GUIDE_INDEX;
        let tracker = serde_json::json!({"abs_path": "docs/trackers/x.md"});
        let served_by = |topic: &str, shape: &str, probe: &serde_json::Value| {
            !GUIDE_INDEX
                .match_sections(topic, Some(shape), probe)
                .is_empty()
        };

        // Served, not waived: accepted on the section alone.
        assert!(served_by("tracker-conventions", "doc.get", &tracker));
        assert!(!crate::prompts::shape_is_waived(
            "tracker-conventions",
            "doc.get"
        ));
        assert!(
            shape_is_served_or_waived("tracker-conventions", "doc.get", &tracker),
            "a shape a section serves needs no waiver"
        );
        // The same shape on a result that names no path is not served (`path~` reads the probe).
        assert!(!served_by(
            "tracker-conventions",
            "doc.get",
            &serde_json::json!({})
        ));
        assert!(
            !shape_is_served_or_waived("tracker-conventions", "doc.get", &serde_json::json!({})),
            "coverage must read the probe, not only the shape"
        );

        // Waived, not served: accepted on the waiver alone.
        assert!(!served_by("tracker-conventions", "doc.graph", &tracker));
        assert!(crate::prompts::shape_is_waived(
            "tracker-conventions",
            "doc.graph"
        ));
        assert!(
            shape_is_served_or_waived("tracker-conventions", "doc.graph", &tracker),
            "a shape a waiver names needs no section"
        );

        // Neither: REFUSED, on both declaring topics. This is the case that fails when the decision
        // is forced to accept.
        for topic in ["librarian", "tracker-conventions"] {
            assert!(!served_by(topic, "doc.no_such_action", &tracker));
            assert!(!crate::prompts::shape_is_waived(
                topic,
                "doc.no_such_action"
            ));
            assert!(
                !shape_is_served_or_waived(topic, "doc.no_such_action", &tracker),
                "a shape nothing serves and no waiver names must be refused on `{topic}`"
            );
        }

        // A waiver naming a LONGER shape does not waive a prefix of it: `tracker-conventions` names
        // `doc.update_entry`, and `doc.update_ent` is a substring of that.
        assert!(crate::prompts::shape_is_waived(
            "tracker-conventions",
            "doc.update_entry"
        ));
        assert!(!served_by(
            "tracker-conventions",
            "doc.update_ent",
            &tracker
        ));
        assert!(
            !shape_is_served_or_waived("tracker-conventions", "doc.update_ent", &tracker),
            "a waiver that merely contains the shape as a substring must not waive it"
        );
    }

    /// The same decision through the gate's own loop body: a gap is recorded as uncovered and the pair
    /// is counted either way, in the one function the gate calls. Fails if the recording is dropped
    /// (`if false`), if the count is dropped, or if the verdict is not the one above.
    #[test]
    fn judge_shape_counts_every_pair_and_records_only_the_gaps() {
        let tracker = serde_json::json!({"abs_path": "docs/trackers/x.md"});
        let mut judged = JudgedPairs::default();
        let mut uncovered = Vec::new();

        judge_shape(
            "doc",
            "tracker-conventions",
            "doc.get",
            &tracker,
            &mut judged,
            &mut uncovered,
        );
        assert!(uncovered.is_empty(), "served: {uncovered:?}");
        judge_shape(
            "doc",
            "tracker-conventions",
            "doc.graph",
            &tracker,
            &mut judged,
            &mut uncovered,
        );
        assert!(uncovered.is_empty(), "waived: {uncovered:?}");
        judge_shape(
            "doc",
            "tracker-conventions",
            "doc.no_such_action",
            &tracker,
            &mut judged,
            &mut uncovered,
        );
        assert_eq!(
            uncovered.len(),
            1,
            "the gap must be recorded: {uncovered:?}"
        );
        assert!(
            uncovered[0].starts_with("`doc.no_such_action` -> `tracker-conventions`"),
            "{uncovered:?}"
        );
        assert_eq!(
            judged.get(&("doc".to_string(), "tracker-conventions".to_string())),
            Some(&3),
            "every pair is counted, gap or not: {judged:?}"
        );
    }

    /// The whole-word waiver matcher at the boundaries a `contains` gets wrong, and the ones a too
    /// strict boundary would. `waiver_reason_names_a_shape_as_a_whole_word_not_a_substring` (in
    /// `prompts`) holds the first group; these are the neighbour and punctuation cases a peer branch
    /// pinned for its own matcher, checked here against ours.
    #[test]
    fn the_waiver_matcher_does_not_read_a_neighbour_or_a_path_as_the_shape() {
        use crate::prompts::waiver_reason_names_shape as names;
        // A longer token that begins or ends with the shape is not the shape.
        assert!(!names("covers doc.update_entry only", "doc.update"));
        assert!(!names("covers undoc.update", "doc.update"));
        assert!(!names("covers x.doc.update", "doc.update"));
        assert!(!names("covers doc.update.x", "doc.update"));
        assert!(!names("see docs/issues/doc.update.md", "doc.update"));
        // A sentence's full stop, a comma, a backtick or a parenthesis does not hide it.
        assert!(names("ends a sentence with doc.graph.", "doc.graph"));
        assert!(names("covers doc.graph, doc.link", "doc.graph"));
        assert!(names("(doc.graph)", "doc.graph"));
        assert!(names("`doc.graph`", "doc.graph"));
        assert!(names("doc.graph", "doc.graph"));
        // Shapes joined by a slash are one word to this matcher, so a waiver must separate them with
        // a space or a comma (a boundary-scanning matcher would read both halves).
        assert!(!names("covers doc.update/doc.move", "doc.move"));
    }

    /// Every DECLARED shape must name a real tool, and a real action on that tool.
    /// Gate 6.
    ///
    /// Gate 2 above runs the opposite direction — observed shape → some section serves
    /// it — so until now nothing checked that a declaration is reachable *at all*. A
    /// shape naming a nonexistent action passes Gate 1 (`parse_shape` validates only
    /// that both halves are identifiers), passes Gate 2 (which iterates the census and
    /// never the declarations), and passes Gate 5 (which asserts `serves` is non-empty,
    /// not that it is live). The section then silently stops being delivered — the exact
    /// failure section-grain delivery exists to prevent, one level up. This is
    /// `observer-blindness:OB-7`'s shape: a declaration that is well-formed and that
    /// nothing in production reaches.
    ///
    /// The oracle is the tool REGISTRY plus each tool's `input_schema()` action enum,
    /// and deliberately **not** `shape_census.txt`. The census records what has been
    /// *called*, so it rejects every genuinely new action: measured 2026-09-01,
    /// `librarian.audit_log` is declared, real, and absent from the census. A
    /// census-based gate would have demanded a waiver for a correct declaration, which
    /// trains authors to waive rather than to fix.
    #[tokio::test]
    async fn every_declared_shape_names_a_live_tool_and_action() {
        use crate::prompts::guide_index::GUIDE_INDEX;
        let (_dir, server) = make_server().await;

        let mut checked = 0usize;
        for topic in crate::prompts::GUIDE_TOPICS {
            let Some(entry) = GUIDE_INDEX.topic(topic) else {
                continue;
            };
            for sec in &entry.sections {
                for shape in &sec.serves {
                    let tool = server
                        .tools
                        .iter()
                        .find(|t| t.name() == shape.tool)
                        .unwrap_or_else(|| {
                            panic!(
                                "{topic} § {} declares `serves: {}`, but no registered tool \
                                 is named `{}`. A shape naming an unregistered tool can \
                                 never match, so that section is undeliverable.",
                                sec.heading, shape.tool, shape.tool
                            )
                        });

                    if let Some(action) = &shape.action {
                        let schema = tool.input_schema();
                        let allowed: Vec<String> = schema
                            .get("properties")
                            .and_then(|p| p.get("action"))
                            .and_then(|a| a.get("enum"))
                            .and_then(|e| e.as_array())
                            .map(|v| {
                                v.iter()
                                    .filter_map(|x| x.as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default();
                        assert!(
                            !allowed.is_empty(),
                            "{topic} § {} declares `serves: {}.{action}`, but tool `{}` \
                             exposes no `action` enum in its input_schema. Either the shape \
                             should be tool-only (`serves: {}`), or the schema moved.",
                            sec.heading,
                            shape.tool,
                            shape.tool,
                            shape.tool
                        );
                        assert!(
                            allowed.iter().any(|a| a == action),
                            "{topic} § {} declares `serves: {}.{action}`, which is not one \
                             of `{}`'s real actions ({}). It parses, clears every other \
                             gate, and is delivered to nothing.",
                            sec.heading,
                            shape.tool,
                            shape.tool,
                            allowed.join(", ")
                        );
                    }
                    checked += 1;
                }
            }
        }

        // Anti-vacuity floor, not a total: the loop above is silent on an empty corpus,
        // and a gate that passes by scanning nothing is the defect it is here to catch.
        // 24 distinct shapes were declared when this landed and declarations only ever
        // grow, so this is a floor that never needs revising upward — deliberately not
        // an equality, which would turn every new declaration into a failing gate.
        assert!(
            checked >= 24,
            "the gate scanned only {checked} declared shapes — it is reading an empty or \
             truncated corpus and would otherwise pass vacuously"
        );
    }
    /// Every registered tool must supply a selector key. This is the routing
    /// PRECONDITION, and it is the direction no other gate runs in.
    ///
    /// `emit_operator_rules` declines on `if ctx.selector.is_none()`
    /// (`src/engines/emitters.rs`), so a tool returning `None` is unreachable by every
    /// `triggered` rule — permanently, and with no observable symptom: no error, no
    /// empty result, nothing in a log. The rule simply never fires.
    ///
    /// *(Until 2026-09-02 this paragraph named `call_content` and
    /// `if selector.is_some()` in `src/tools/core/types.rs`. **Both halves of that
    /// citation rotted, in opposite ways and in different commits:** `cb6aed69`
    /// authored the emitter with the condition already inverted, and `a8d2e0d9`
    /// deleted the inlined original — so the location moved AND the quoted expression
    /// became its own negation. Recorded here because this plan had just ruled "cite
    /// an expression, not a line", and the expression is what went stale. Name the
    /// FUNCTION: it survived both changes.)*
    ///
    /// **Measured 2026-09-01, before `Tool::selector_key`'s default was inverted: 17 of
    /// the 21 registered tools returned `None`, and the entire routing suite was green.**
    /// It was green because the only caller exercising the path was `RoutedEchoTool`, a
    /// `#[cfg(test)]` stub *named* `"memory"` that projected the key the real tool did
    /// not — a green suite and a dead feature, consistent with each other for as long as
    /// the stub was the only caller. See
    /// `docs/issues/archive/2026-08-28-triggered-operator-rules-route-nothing-in-production.md`.
    ///
    /// This gate is what makes opting out *visible*. The default now opts every tool in,
    /// so an override returning `None` is the only way to leave the set, and it reds here
    /// naming the tool that left.
    ///
    /// **A selector is necessary, NOT sufficient — do not read a green here as "routing
    /// works".** A rule also needs its predicate to be able to match. `OP-4`
    /// (`serves: edit_file(path~/.claude), create_file(path~/.claude)`) needed BOTH halves and
    /// took two commits: `2447f709` gave those tools a selector, without which `route()` never
    /// ran, and `a6b4fc35` added `annotate_write_path` so the response names the file actually
    /// written, without which the `path~` predicate had nothing to match. Either alone changed
    /// nothing observable. Both are archived at
    /// `docs/issues/archive/2026-08-28-op-4-path-predicate-can-never-fire.md`.
    ///
    /// *(Corrected 2026-09-01. This paragraph shipped in `30b6fc41` claiming OP-4 "still cannot
    /// fire" against a response "which carries no path", and cited the bug as open at its
    /// pre-archive path. Three errors in one sentence, from reading a superseded middle layer of
    /// that file — its `## Fix` section opens with the authoritative "Fixed 2026-08-31 at
    /// `a6b4fc35`" and preserves the earlier deferral text below it, which is what I quoted. The
    /// status came from a sibling bug's `related:` field rather than from opening the file:
    /// `reconnaissance-patterns:R-166`'s law, committed an hour after writing it.)*
    ///
    /// The caveat this annotation exists for still stands, and OP-2 is now the cleaner example:
    /// it declares `Serves: Agent, Task`, which are Claude Code HARNESS tools and not
    /// `crate::tools::Tool` implementors in this process, so no selector work in this codebase
    /// can ever route it. A green here says every tool is reachable, never that every rule is
    /// live. This annotation is also the reason the two write tools' own `selector_key`
    /// overrides could be deleted — it is where their doc comments carried this caveat, and this
    /// is the site where someone is most likely to mistake a supplied selector for a working
    /// route.
    ///
    /// The positive end-to-end proof, for the one rule that does route, is
    /// `crate::tools::memory::tests::a_real_memory_write_call_delivers_op_3`.
    #[tokio::test]
    async fn every_registered_tool_supplies_a_selector_key() {
        let (_dir, server) = make_server().await;

        let mut checked = 0usize;
        for tool in &server.tools {
            let name = tool.name().to_string();

            // Action-less shape: the key must be the bare tool name, never `None`.
            // `Shape::matches` reads `None` as "cannot match", so a tool-only rule or
            // section declaration would be permanently unmatchable.
            let bare = tool.selector_key(&serde_json::json!({}));
            assert_eq!(
                bare.as_deref(),
                Some(name.as_str()),
                "tool `{name}` returned {bare:?} for an action-less call. It is therefore \
                 unreachable by every triggered operator rule and by section-grain guide \
                 matching. If this tool genuinely must opt out, say why at the override \
                 and update this gate deliberately — do not silence it."
            );

            // A tool taking an `action` must carry it into the key, or two actions on one
            // tool are indistinguishable to a rule that means only one of them. The
            // oracle is the tool's own `input_schema` action enum, so a new action needs
            // no edit here.
            let actions: Vec<String> = tool
                .input_schema()
                .get("properties")
                .and_then(|p| p.get("action"))
                .and_then(|a| a.get("enum"))
                .and_then(|e| e.as_array())
                .map(|v| {
                    v.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            for action in &actions {
                let key = tool.selector_key(&serde_json::json!({"action": action}));
                let want = format!("{name}.{action}");
                assert_eq!(
                    key.as_deref(),
                    Some(want.as_str()),
                    "tool `{name}` projected {key:?} for action `{action}`, not `{want}`. \
                     A rule serving one action of this tool would match the wrong calls, \
                     or none."
                );
                checked += 1;
            }
            checked += 1;
        }

        // Anti-vacuity floor, not a total: the loop is silent on an empty registry, which
        // is the state this gate is least useful in and most likely to be read as green.
        // 21 tools are registered unconditionally (the librarian family and `PeerTool` are
        // feature- and runtime-conditional and only add to this), and `checked` also
        // counts one per action, so this floor holds in both the lean and default lanes
        // and never needs revising upward. Deliberately not an equality — that would red
        // on every tool or action added.
        assert!(
            checked >= 21,
            "the gate scanned only {checked} tool shapes — it is reading an empty or \
             truncated registry and would otherwise pass vacuously"
        );
    }

    /// Annotations must not contradict `is_write` in the one direction that costs
    /// something.
    ///
    /// The two are different axes — `annotations()` is PER-TOOL and static, `is_write` is
    /// PER-CALL — so this gate runs in ONE direction deliberately. A tool that writes for
    /// at least one action must not advertise `readOnlyHint: true`, because a client
    /// filtering on that hint to decide what to auto-approve would run a mutation
    /// unprompted.
    ///
    /// **The converse is NOT asserted, and must not be.** `is_write` gates the
    /// cross-process write lock and nothing else, so it is not a reader-oracle:
    /// `run_command` has no override and reports `false` for every input including
    /// `rm -rf src`. Asserting "`is_write == false` implies read-only" would encode that gap
    /// as a rule and red on a tool that is annotated correctly.
    ///
    /// Annotations are hints, not guarantees — nothing enforces them at runtime. This gate
    /// is only about not shipping a hint that is actively wrong.
    #[tokio::test]
    async fn annotations_agree_with_is_write() {
        let (_dir, server) = make_server().await;

        let mut checked = 0usize;
        let mut saw_read_only = false;
        let mut saw_unannotated = false;

        for tool in &server.tools {
            let name = tool.name().to_string();
            let ann = tool.annotations();

            // Same oracle as `every_registered_tool_supplies_a_selector_key`: the tool's
            // own action enum, so an action added later is covered with no edit here.
            let mut inputs = vec![serde_json::json!({})];
            if let Some(actions) = tool
                .input_schema()
                .get("properties")
                .and_then(|p| p.get("action"))
                .and_then(|a| a.get("enum"))
                .and_then(|e| e.as_array())
            {
                for a in actions.iter().filter_map(|x| x.as_str()) {
                    inputs.push(serde_json::json!({ "action": a }));
                }
            }

            let writes = inputs.iter().any(|i| tool.is_write(i));
            let read_only = ann.as_ref().and_then(|a| a.read_only_hint) == Some(true);

            assert!(
                !(writes && read_only),
                "tool `{name}` reports is_write=true for at least one action but advertises \
                 `readOnlyHint: true`. A client auto-approving on that hint would run a \
                 mutation unprompted. Fix the annotation, not this gate."
            );

            // Spec coherence: `destructiveHint` is meaningful only when `readOnlyHint` is
            // false, so pairing them is both self-contradictory and dead bytes on every
            // request.
            if let Some(a) = ann.as_ref() {
                assert!(
                    !(a.read_only_hint == Some(true) && a.destructive_hint == Some(true)),
                    "tool `{name}` sets both `readOnlyHint: true` and \
                     `destructiveHint: true`; the MCP spec makes the second meaningless \
                     when the first holds."
                );
            }

            saw_read_only |= read_only;
            saw_unannotated |= ann.is_none();
            checked += 1;
        }

        // Non-triviality in BOTH directions. Without these, a regression that annotated
        // nothing — or one that annotated everything read-only — reads as green. Same
        // shape as `pinnable_tools_advertise_workspace_param`'s saw/saw-not pair, and for
        // the same reason: a population-level assertion satisfied in one direction is not
        // evidence about the other.
        assert!(
            saw_read_only,
            "no tool advertises `readOnlyHint: true` — the annotation surface is inert and \
             this gate passed vacuously"
        );
        assert!(
            saw_unannotated,
            "every tool carries annotations, so the `None` default is unexercised — a \
             regression that annotated the destructive tools would not red here"
        );

        // Anti-vacuity floor, not an equality: 19 is the count of the non-librarian tools, and
        // the librarian family only adds to it, so this never needs revising upward.
        assert!(
            checked >= 19,
            "the gate scanned only {checked} tools — it is reading a truncated registry \
             and would otherwise pass vacuously"
        );
    }

    /// Every call the dispatcher classifies as a write must be refused under a
    /// write block — walked over the REAL registry, never a name list.
    ///
    /// **What makes this fail:** reverting `check_tool_access` to match on the
    /// five literal tool names it carried from 2026-03 to 2026-09-14
    /// (`approve_write | create_file | edit_file | edit_code | library`). By then
    /// `doc`, `librarian`, `memory` and `onboarding` had all become writes and
    /// wrote straight through a read-only activation, each having already taken
    /// the cross-process write lock on the strength of the same `is_write` the
    /// gate was not consulting.
    ///
    /// **A name list is precisely what this test must not be.** One here would
    /// drift exactly as the production list did, and would stay green while a
    /// write tool added tomorrow went unguarded — the defect reproduced one level
    /// up, which CLAUDE.md § *Testing Discipline* calls an assertion computed over
    /// a population that cannot falsify. So the oracle is each tool's own
    /// `is_write`, and the inputs come from its own `action` enum, the same
    /// two-source idiom as [`annotations_agree_with_is_write`] above.
    ///
    /// `indexing_enabled: true` is load-bearing: it keeps `index` and
    /// `semantic_search` off the indexing arm so this asserts about the WRITE
    /// gate. With indexing off, `index` would be refused for an unrelated reason
    /// and the test would pass without exercising what it names.
    #[tokio::test]
    async fn every_write_call_is_refused_under_a_write_block() {
        let (_dir, server) = make_server().await;

        let blocked = crate::util::path_security::PathSecurityConfig {
            file_write_enabled: false,
            indexing_enabled: true,
            write_block: Some(crate::util::path_security::WriteBlock {
                root: std::path::PathBuf::from("/work/browsed-repo"),
                cause: crate::util::path_security::WriteBlockCause::ActivatedReadOnly,
            }),
            ..crate::util::path_security::PathSecurityConfig::default()
        };

        let mut refused = 0usize;
        let mut reads_allowed = 0usize;
        let mut leaked: Vec<String> = Vec::new();

        for tool in &server.tools {
            let name = tool.name().to_string();

            let mut inputs = vec![serde_json::json!({})];
            if let Some(actions) = tool
                .input_schema()
                .get("properties")
                .and_then(|p| p.get("action"))
                .and_then(|a| a.get("enum"))
                .and_then(|e| e.as_array())
            {
                for a in actions.iter().filter_map(|x| x.as_str()) {
                    inputs.push(serde_json::json!({ "action": a }));
                }
            }

            for input in &inputs {
                // The oracle is the GATE's question, not the lock's: a write call is refused
                // unless its tool declares it the documented exit (`lifts_write_block`). The
                // exemption itself is pinned separately, by
                // `only_the_documented_exit_is_exempt_from_the_write_block`, so this walk
                // cannot be made green by quietly widening it.
                let is_write = tool.is_write(input) && !tool.lifts_write_block(input);
                let verdict =
                    crate::util::path_security::check_tool_access(&name, is_write, &blocked);
                match (is_write, verdict.is_ok()) {
                    (true, true) => leaked.push(format!("{name} {input}")),
                    (true, false) => refused += 1,
                    (false, true) => reads_allowed += 1,
                    (false, false) => {}
                }
            }
        }

        assert!(
            leaked.is_empty(),
            "these calls are is_write=true but reached the tool body under a read-only \
             activation: {leaked:?}"
        );

        // Non-triviality in both directions. Without the first, a registry that
        // returned nothing reads as green; without the second, a gate that refused
        // EVERYTHING — reads included — also reads as green, and that regression
        // would make activate(read_only: false) unreachable from inside a read-only
        // project, i.e. break the escape every refusal message prescribes.
        assert!(
            refused >= 10,
            "only {refused} write call(s) were exercised — the walk is reading a truncated \
             registry and this gate would otherwise pass vacuously"
        );
        assert!(
            reads_allowed > 0,
            "no read call was allowed through the write block — the gate is refusing reads too, \
             which would strand a caller inside a read-only project with no way out"
        );
    }
    /// Pins the ONE exemption `every_write_call_is_refused_under_a_write_block` relies on.
    ///
    /// That walk's oracle is `is_write && !lifts_write_block`, so a tool that claimed the
    /// exemption would drop out of it and the walk would stay green while a write went
    /// unguarded — the same "two enumerations of what a write is" defect that test exists
    /// to prevent, reintroduced through the exemption. This is the second source: it does
    /// not ask whether writes are refused, it asks which calls are excused, and fails on any
    /// addition. Widening the exemption then takes a deliberate edit HERE, in review.
    ///
    /// Exact-set, not "workspace is in it": a subset check is satisfied by an exemption that
    /// also covers `memory`. The non-triviality bound is the usual one — a registry walk that
    /// saw no writes would pass `exempt == [activate]` only by accident of an empty tool list
    /// being impossible, so it is asserted rather than assumed.
    #[tokio::test]
    async fn only_the_documented_exit_is_exempt_from_the_write_block() {
        let (_dir, server) = make_server().await;

        let mut exempt: Vec<String> = Vec::new();
        let mut writes_seen = 0usize;
        for tool in &server.tools {
            let mut inputs = vec![serde_json::json!({})];
            if let Some(actions) = tool
                .input_schema()
                .get("properties")
                .and_then(|p| p.get("action"))
                .and_then(|a| a.get("enum"))
                .and_then(|e| e.as_array())
            {
                for a in actions.iter().filter_map(|x| x.as_str()) {
                    inputs.push(serde_json::json!({ "action": a }));
                }
            }
            for input in &inputs {
                let is_write = tool.is_write(input);
                if is_write {
                    writes_seen += 1;
                }
                if tool.lifts_write_block(input) {
                    assert!(
                        is_write,
                        "{} {input} claims to lift the write block but is not a write, so the \
                         claim is meaningless and would hide a mistaken predicate",
                        tool.name()
                    );
                    exempt.push(format!("{} {input}", tool.name()));
                }
            }
        }

        assert!(
            writes_seen >= 10,
            "only {writes_seen} write call(s) were walked — the registry is truncated and this \
             pin would be vacuous"
        );
        assert_eq!(
            exempt,
            vec![r#"workspace {"action":"activate"}"#.to_string()],
            "the set of calls exempt from the write block changed. `workspace(activate)` is the \
             documented exit; anything else exempt is a write that a read-only activation no \
             longer guards"
        );
    }

    /// The attachment itself, on the path the wire takes.
    ///
    /// `annotations_agree_with_is_write` reads `Tool::annotations()` directly, so it stays
    /// green even if nothing ever attaches the result to the payload — an alarm on a path
    /// no caller reaches. This exercises `advertised_mcp_tools`, which
    /// `ServerHandler::list_tools` delegates to, and asserts the hint survives to the
    /// serialised tool.
    #[tokio::test]
    async fn annotations_reach_the_advertised_payload() {
        let (_dir, server) = make_server().await;
        let caps = crate::tools::ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            has_libraries: true,
            shell_enabled: true,
            doc_over_mcp: true,
        };
        let payload = server.advertised_mcp_tools(&caps);

        let grep = payload
            .iter()
            .find(|t| t.name == "grep")
            .expect("`grep` is advertised unconditionally");
        assert_eq!(
            grep.annotations.as_ref().and_then(|a| a.read_only_hint),
            Some(true),
            "`grep` reached the advertised payload without its readOnlyHint. The override \
             exists but nothing is attaching it, so every client still applies the \
             destructive-by-default treatment this annotation was added to remove."
        );

        // The other direction, and the one a byte-budgeted surface needs: a tool whose real
        // behaviour already matches the MCP defaults must carry NO annotations object.
        let run_command = payload
            .iter()
            .find(|t| t.name == "run_command")
            .expect("`run_command` is advertised when shell is enabled");
        assert!(
            run_command.annotations.is_none(),
            "`run_command` carries an annotations object. The MCP defaults — destructive, \
             non-idempotent, open-world — already describe it exactly, so anything emitted \
             here is dead weight paid on every request of every session."
        );
    }

    /// Why a `path~` selector served by `tool` could never match, or `None` if it can.
    ///
    /// The router matches `path~` against the path `call_content` annotates onto a WRITE
    /// response, and that annotation (`write_path`) is read from the literal input key `path`
    /// and skipped for `WRITE_ROOT_ANNOTATION_EXEMPT` tools. So three shapes are dead on
    /// arrival, none of which `parse_shape` or the tool-existence check can see: the tool
    /// is not a write call under this selector's action, it is exempt from the annotation,
    /// or it names its target under another key. A selector with no `path~` predicate asks
    /// nothing of the tool and is never a defect here.
    ///
    /// Reads the tool's own `is_write` and schema rather than a restated list, so a new
    /// write tool is judged by what it declares. Pure over `(tool, selector)` so the red
    /// case can be driven from a fixture.
    fn path_predicate_defect(
        tool: &dyn Tool,
        sel: &crate::operator_rules::rule::Selector,
    ) -> Option<String> {
        sel.path_contains.as_ref()?;
        let probe = match &sel.action {
            Some(a) => serde_json::json!({ "action": a }),
            None => serde_json::json!({}),
        };
        if !tool.is_write(&probe) {
            return Some(format!(
                "serves `{}` with a `path~` predicate, but that is not a write call under this \
             selector — the path is annotated only onto write responses, so it can never match",
                tool.name()
            ));
        }
        if crate::tools::WRITE_ROOT_ANNOTATION_EXEMPT.contains(&tool.name()) {
            return Some(format!(
                "serves `{}` with a `path~` predicate, but `{}` is exempt from the write-path \
             annotation, so it can never match",
                tool.name(),
                tool.name()
            ));
        }
        let has_path = tool
            .input_schema()
            .get("properties")
            .and_then(|p| p.as_object())
            .is_some_and(|p| p.contains_key("path"));
        if !has_path {
            return Some(format!(
                "serves `{}` with a `path~` predicate, but `{}` has no `path` parameter and \
             `call_content` captures the write path only from `input[\"path\"]` — the rule \
             would be dead. Either name the target `path`, or teach `write_path` this tool's key",
                tool.name(),
                tool.name()
            ));
        }
        None
    }

    /// `path_predicate_defect`, driven from fixtures: the live `path~` targets are clean, and
    /// each dead shape is named. The controls pin WHY each fixture is dead, so a tool gaining
    /// or losing a `path` parameter reds here rather than turning a case vacuous.
    #[tokio::test]
    async fn a_path_predicate_on_a_tool_that_cannot_deliver_it_is_a_defect() {
        use crate::operator_rules::rule::Selector;
        let (_dir, server) = make_server().await;
        let tool = |n: &str| {
            server
                .tools
                .iter()
                .find(|t| t.name() == n)
                .unwrap_or_else(|| panic!("control: fixture tool `{n}` is not registered"))
                .clone()
        };
        let sel = |tool: &str, action: Option<&str>, path: Option<&str>| Selector {
            tool: tool.to_string(),
            action: action.map(str::to_string),
            path_contains: path.map(str::to_string),
        };
        let has_path = |t: &dyn Tool| {
            t.input_schema()
                .get("properties")
                .and_then(|p| p.as_object())
                .is_some_and(|p| p.contains_key("path"))
        };

        // Positive twin: the shapes the live ledger actually serves.
        for n in ["edit_file", "create_file"] {
            let t = tool(n);
            assert!(has_path(t.as_ref()), "control: `{n}` must carry `path`");
            assert_eq!(
                path_predicate_defect(t.as_ref(), &sel(n, None, Some("/.claude"))),
                None,
                "`{n}(path~…)` is deliverable and must not be a defect"
            );
        }

        // A write tool keyed differently: `memory.write` writes but has no `path` parameter.
        let memory = tool("memory");
        assert!(
            memory.is_write(&serde_json::json!({"action": "write"})),
            "control: memory.write must be a write call"
        );
        assert!(
            !has_path(memory.as_ref()),
            "control: memory must have no `path`"
        );
        let d = path_predicate_defect(
            memory.as_ref(),
            &sel("memory", Some("write"), Some("/.claude")),
        )
        .expect("a write tool without a `path` parameter must be a defect");
        assert!(d.contains("no `path` parameter"), "wrong defect: {d}");

        // A tool that carries `path` but does not write: nothing is annotated onto its result.
        let read = tool("read_file");
        assert!(
            has_path(read.as_ref()),
            "control: read_file must carry `path`"
        );
        assert!(
            !read.is_write(&serde_json::json!({})),
            "control: read_file reads"
        );
        let d = path_predicate_defect(read.as_ref(), &sel("read_file", None, Some("/.claude")))
            .expect("a read tool with `path~` must be a defect");
        assert!(d.contains("not a write call"), "wrong defect: {d}");

        // The same tool under a non-write action of an action-dispatched tool.
        let d = path_predicate_defect(
            memory.as_ref(),
            &sel("memory", Some("read"), Some("/.claude")),
        )
        .expect("a non-write action with `path~` must be a defect");
        assert!(d.contains("not a write call"), "wrong defect: {d}");

        // Exempt from the annotation although it writes and has `path`.
        let approve = tool("approve_write");
        assert!(
            approve.is_write(&serde_json::json!({})) && has_path(approve.as_ref()),
            "control: approve_write must write and carry `path` so only the exemption makes it dead"
        );
        let d = path_predicate_defect(
            approve.as_ref(),
            &sel("approve_write", None, Some("/.claude")),
        )
        .expect("an annotation-exempt tool with `path~` must be a defect");
        assert!(d.contains("exempt"), "wrong defect: {d}");

        // No `path~` predicate asks nothing of the tool: never a defect, whatever the tool is.
        assert_eq!(
            path_predicate_defect(memory.as_ref(), &sel("memory", Some("write"), None)),
            None
        );
        assert_eq!(
            path_predicate_defect(read.as_ref(), &sel("read_file", None, None)),
            None
        );
    }

    /// Every `triggered` rule must name a tool that can actually deliver it — or declare, by
    /// id, that it cannot.
    ///
    /// **The trap this closes.** A `triggered` rule whose selector names something this process
    /// never sees is not merely unwired; it fires for **nobody, forever**, and produces no
    /// error, no empty result and no log line while doing so. The ledger still reports
    /// `Status: active`. Every other signal agrees with it: `parse_shape` accepts the selector
    /// (`Agent` is a valid identifier), the router's own tests pass against synthetic corpora,
    /// the delivery tests for its *siblings* are green, and the ledger's index can honestly say
    /// "routing landed". So the defect is invisible from every direction at once — which is
    /// `observer-blindness:OB-7`, and is exactly the state `OP-2` was in from the day it was
    /// written until it was retired.
    ///
    /// The exemption list is keyed by rule id and carries a reason, so adding a rule that
    /// cannot fire requires **writing down that it cannot**. That is the whole mechanism: not a
    /// prohibition, an admission. A one-entry list is defensible where an acquired allowlist
    /// would not be — and `no_stale_exemptions` below is what stops it becoming one, by
    /// reddening when an exempted rule *becomes* routable rather than quietly covering for it.
    ///
    /// **What this gate cannot see, stated so its green is not over-read.** It checks that a
    /// rule's trigger is *reachable*, never that the trigger observes the **violation** the
    /// rule forbids. `OP-3` passes here and routes on a real call, yet its selector is
    /// `memory.write` — *codescout's* memory tool — while the violation it forbids is a write to
    /// Claude Code's built-in store, which never enters this process. So `OP-3` fires precisely
    /// when the agent is already complying. That distinction is recorded in the ledger's own
    /// index and in `crate::tools::memory::tests::a_real_memory_write_call_delivers_op_3`, and
    /// it is the reason `OP-3`'s resident copy in `~/.claude*/CLAUDE.md` is **not** made
    /// redundant by its routing. No test can check that; it needs a reader.
    ///
    /// **Mutations, per arm — a single kill would establish only one of them
    /// (`reconnaissance-patterns:R-164`).**
    ///
    /// | arm | mutation | result |
    /// |---|---|---|
    /// | unregistered tool | empty `HARNESS_BLOCKED` | fired naming `OP-2` and `Agent` while `OP-2` was active. **No live rule exercises this arm since `OP-2` was retired (2026-10-28)**; the list is empty and the arm is written but unproven against the live corpus |
    /// | stale exemption | add `OP-9` to `HARNESS_BLOCKED` | fires, naming `OP-9` |
    /// | selector precondition | — | **not exercised here.** A tool returning `None` reds `every_registered_tool_supplies_a_selector_key` too, so this arm is a second, better-located signal rather than the only one |
    /// | action enum | — | **NOT exercised, and left unclaimed.** Reaching it means mutating `Serves:` in the live ledger, a guarded artifact and a real corpus. The arm is written and untested; do not read this gate's green as covering it |
    /// | `path~` predicate | `path_predicate_defect` returns `None` unconditionally | the fixture test `a_path_predicate_on_a_tool_that_cannot_deliver_it_is_a_defect` fires. **The arm's call site here is only exercised by the live corpus (`edit_file` / `create_file`, both clean)** — a dead live rule is not authored to prove it, so the helper's red lives in the fixture test |
    #[tokio::test]
    async fn every_triggered_rule_names_a_tool_that_can_deliver_it() {
        use crate::operator_rules::rule::{Binding, Status};

        // Deliberate, reasoned exemptions — never an acquired allowlist. An entry here is an
        // admission that the rule reaches no one, not permission to ship it.
        // Empty since `OP-2` (serves `Agent` / `Task`, Claude Code HARNESS tools that are not
        // `crate::tools::Tool` implementors) was retired on 2026-10-28.
        const HARNESS_BLOCKED: &[(&str, &str)] = &[];

        let (_dir, server) = make_server().await;

        let mut checked = 0usize;
        let mut blocked_seen: Vec<String> = Vec::new();

        for rule in crate::operator_rules::corpus::OPERATOR_RULES.iter() {
            if rule.binding != Binding::Triggered || rule.status != Status::Active {
                continue;
            }
            for sel in &rule.serves {
                let Some(tool) = server.tools.iter().find(|t| t.name() == sel.tool) else {
                    let exempt = HARNESS_BLOCKED.iter().find(|(id, _)| *id == rule.id);
                    assert!(
                        exempt.is_some(),
                        "{} declares `serves: {}`, but no tool by that name is registered, so \
                         this rule can never be delivered to anyone — silently, with every \
                         other signal reporting healthy. Either point it at a real tool, or \
                         add it to HARNESS_BLOCKED with the reason it is unreachable. Do NOT \
                         change its status to hide it: a `triggered` rule that fires for \
                         nobody is the defect this gate exists to surface.",
                        rule.id,
                        sel.tool
                    );
                    blocked_seen.push(rule.id.clone());
                    continue;
                };

                // Routing precondition: `emit_operator_rules` declines on
                // `if ctx.selector.is_none()` before ever calling `route()`, so a tool
                // returning `None` makes every rule serving it undeliverable.
                assert!(
                    tool.selector_key(&serde_json::json!({})).is_some(),
                    "{} serves `{}`, which is registered but returns `None` from \
                     `selector_key` — `Shape::matches` reads that as \"cannot match\", so \
                     `route()` is never consulted and this rule is dead. See \
                     `every_registered_tool_supplies_a_selector_key`.",
                    rule.id,
                    sel.tool
                );

                // If the selector names an action, that action must be real, or the shape
                // matches nothing. Same oracle as the guide-side Gate 6: the tool's own
                // schema, so a new action needs no edit here.
                if let Some(action) = &sel.action {
                    let allowed: Vec<String> = tool
                        .input_schema()
                        .get("properties")
                        .and_then(|p| p.get("action"))
                        .and_then(|a| a.get("enum"))
                        .and_then(|e| e.as_array())
                        .map(|v| {
                            v.iter()
                                .filter_map(|x| x.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    assert!(
                        allowed.iter().any(|a| a == action),
                        "{} declares `serves: {}.{action}`, which is not one of `{}`'s real \
                         actions ({}). It parses, and it matches no call.",
                        rule.id,
                        sel.tool,
                        sel.tool,
                        if allowed.is_empty() {
                            "that tool exposes no action enum".to_string()
                        } else {
                            allowed.join(", ")
                        }
                    );
                }
                // A `path~` predicate matches against the path the router captured from a
                // WRITE call's `path` key (`call_content`'s `write_path`). A rule serving a
                // tool that does not write, or writes under another key, gets no path to
                // match — dead exactly as the unregistered-tool case, and just as silent.
                if let Some(defect) = path_predicate_defect(tool.as_ref(), sel) {
                    panic!("{} {defect}", rule.id);
                }
                checked += 1;
            }
        }

        // No stale exemptions. An id listed here that no longer needs listing means the rule
        // became routable and the entry is now suppressing a live check — the good failure.
        for (id, why) in HARNESS_BLOCKED {
            assert!(
                blocked_seen.iter().any(|seen| seen == id),
                "{id} is exempted as harness-blocked ({why}), but every tool it serves is now \
                 registered — delete the exemption and let this gate check it for real. This \
                 is the GOOD failure: it means the rule became deliverable."
            );
        }

        // Anti-vacuity floor, not a total: the loop is silent if the corpus fails to load or
        // every rule is `always`, which are the states this gate is least useful in and most
        // likely to be read as green. Two deliverable selectors exist today (`memory.write`
        // for OP-3, and `edit_file` + `create_file` for OP-4), and rules only grow.
        assert!(
            checked >= 2,
            "the gate checked only {checked} deliverable selectors — it is reading an empty or \
             `always`-only corpus and would otherwise pass vacuously"
        );
    }

    /// A declaring topic must have at least one LIVE route from a real call to at least
    /// one of its declared sections. Gate 7.
    ///
    /// Gate 6 checks that a declared shape names a real tool and a real action. This
    /// checks the step after it: that some call which actually ROUTES to this topic can
    /// produce a selector key one of its shapes matches. Different failures, and this is
    /// the dangerous direction — `Shape::matches` returns `false` when `selector_key` is
    /// `None`, deliberately ("do not turn it into a wildcard"). So declaring sections on
    /// a topic whose triggering tools all opt out of `selector_key` does not merely fail
    /// to improve delivery: it REPLACES whole-topic delivery with the preamble alone,
    /// while Gates 1–6 all stay green.
    ///
    /// Measured 2026-09-01 while scoping the T-15a annotation pass, which this gate then
    /// refuted: at that date every tool routing to `progressive-disclosure` (nine of
    /// them), `symbol-navigation` (three) and `workspace-state` (one) returned `None`
    /// from `selector_key`, so annotating any of those topics would have been a silent
    /// content regression. That premise has since changed: since `30b6fc41` the default
    /// `selector_key` is the tool name, or `tool.action` (`action_selector_key`), and
    /// nothing overrides it. `progressive-disclosure` now declares sections, served to the
    /// eight tools it names, and this gate is what verifies that route is live. (Ten tools
    /// route an overflow to it; `doc` and `librarian` are the two it must not declare,
    /// because the librarian topics own their shapes.) `project-activation-bootstrap` still
    /// has no `relevant_guide_topic` at all — it is the
    /// session-opening special case.
    ///
    /// The inputs are derived from each tool's own `input_schema()` action enum — the
    /// same oracle Gate 6 uses — rather than hand-listed, so a new action is covered
    /// without editing this test.
    ///
    /// **Two caveats a reader of this gate needs, both from peer sessions on 2026-09-01.**
    ///
    /// Its live population is **three files**: `grep -l 'serves:' src/prompts/guides/*.md`
    /// returns `librarian.md`, since the `tracker-conventions` decomposition
    /// `tracker-conventions.md`, and since 2026-11-10 `progressive-disclosure.md` — so the
    /// configuration this gate refuses is still
    /// unreachable on seven of the ten topics. Cheap to hold, and *thinly exercised*: a
    /// bug in the declaring path has little testing it, and a further declaring member is a
    /// deliberate act rather than something the corpus will supply. The `verified >= 1`
    /// floor below is honest about that; it is not a claim of coverage.
    ///
    /// And the reason this gate is a separate one rather than a stronger Gate 6:
    /// `reconnaissance-patterns:R-159` — *verifying a MECHANISM is not verifying its
    /// REACHABILITY, and a clean mechanism check feels like the strong form.* Gate 6
    /// establishes that a declared shape is well-formed against the registry, which reads
    /// as the thorough answer precisely because it is exact. It says nothing about whether
    /// any call arrives. That is this gate's whole subject.
    #[tokio::test]
    async fn every_declaring_topic_has_a_live_route_to_a_declared_section() {
        use crate::prompts::guide_index::GUIDE_INDEX;
        let (_dir, server) = make_server().await;

        // Result shapes, not inputs: `relevant_guide_topic` reads the RESULT to pick a
        // topic. Mirrors Gate 2's probe set, including the doctor-shaped one.
        //
        // The `output_id` / `overflow` probe was INERT until 2026-11-10, when
        // `progressive-disclosure` first declared sections. `symbols`, `references` and
        // `call_graph` branch on those keys to route overflowing results to it, so this row is
        // what lets the gate see their route. The librarian adapter's router reads `abs_path` /
        // `violations`, and routes `doc` and `librarian` overflows here on `output_id` too, but
        // this topic declares no `doc.*` or `librarian.*` shape (the librarian topics own them).
        // Keep the row: a topic reached only through the overflow branch needs it to be judged.
        let result_probes = [
            serde_json::json!({}),
            serde_json::json!({"output_id": "@x", "overflow": true}),
            serde_json::json!({"abs_path": "docs/issues/x.md"}),
            serde_json::json!({"abs_path": "docs/trackers/x.md"}),
            serde_json::json!({"violations": [{"path": "docs/trackers/x.md"}]}),
        ];

        let mut verified = 0usize;
        for topic in crate::prompts::GUIDE_TOPICS {
            if !GUIDE_INDEX.declares(topic) {
                continue;
            }
            let mut route: Option<String> = None;
            'search: for tool in &server.tools {
                let mut inputs = vec![serde_json::json!({})];
                if let Some(actions) = tool
                    .input_schema()
                    .get("properties")
                    .and_then(|p| p.get("action"))
                    .and_then(|a| a.get("enum"))
                    .and_then(|e| e.as_array())
                {
                    for a in actions.iter().filter_map(|v| v.as_str()) {
                        inputs.push(serde_json::json!({"action": a}));
                    }
                }
                for result in &result_probes {
                    if tool.relevant_guide_topic(result) != Some(*topic) {
                        continue;
                    }
                    for input in &inputs {
                        let Some(sel) = tool.selector_key(input) else {
                            continue;
                        };
                        if !GUIDE_INDEX
                            .match_sections(topic, Some(&sel), result)
                            .is_empty()
                        {
                            route = Some(format!("{} -> {sel}", tool.name()));
                            break 'search;
                        }
                    }
                }
            }
            assert!(
                route.is_some(),
                "`{topic}` declares `serves:` sections, but no registered tool both routes \
                 to it AND returns a selector_key matching any of them. `Shape::matches` \
                 treats `selector_key == None` as no-match by design, so these declarations \
                 do not add delivery — they REPLACE whole-topic delivery with the preamble \
                 alone. Either implement `selector_key` on a tool that routes here (see \
                 `crate::tools::core::types::action_selector_key`), or remove the \
                 declarations. Do not waive this one: a waiver would record the regression \
                 as intentional."
            );
            verified += 1;
        }

        // Anti-vacuity: the loop is silent if nothing declares, which is the state this
        // gate is least useful in and most likely to be mistaken for green. `librarian`
        // declares today, so a floor of one is the honest assertion — deliberately not a
        // count of declaring topics, which grows.
        assert!(
            verified >= 1,
            "no topic declares any section, so this gate verified nothing — it is reading \
             an empty corpus rather than passing"
        );
    }

    /// Every registered guide topic must either fire from some tool, or be declared
    /// pull-only with a reason — and not both. This is the triggered-xor-pull-only half
    /// of the deleted `every_guide_topic_is_triggered_or_declared_pull_only` (see Gate 2
    /// above for the section-grain half, and
    /// `pull_only_guide_topics_are_registered_with_real_reasons` in `src/prompts/mod.rs`
    /// for the membership/reason-length half). Restored rather than dropped: Gate 2 is
    /// scoped to declaring topics only (`librarian` today), so it says nothing about
    /// whether the other nine topics still have a live trigger or a stale pull-only entry
    /// — that recurrence gate from
    /// `docs/issues/archive/2026-08-16-cap-evicted-guidance-lands-in-guides-nothing-triggers.md`
    /// still applies to them and needs a running `Server` to probe `relevant_guide_topic`,
    /// which is why it lives here rather than next to the reason-length checks.
    #[tokio::test]
    async fn every_guide_topic_is_triggered_xor_declared_pull_only() {
        use crate::prompts::{GUIDE_TOPICS, PULL_ONLY_GUIDE_TOPICS};

        let (_dir, server) = make_server().await;

        let probes = [
            serde_json::json!({}),
            serde_json::json!({"overflow": {"shown": 1, "total": 2}}),
            serde_json::json!({"abs_path": "docs/trackers/x.md"}),
            serde_json::json!({"abs_path": "docs/issues/x.md"}),
            serde_json::json!({"abs_path": "src/main.rs"}),
        ];
        let mut triggered: std::collections::BTreeSet<&str> =
            [crate::prompts::SESSION_OPENING_GUIDE]
                .into_iter()
                .collect();
        for tool in &server.tools {
            for probe in &probes {
                if let Some(topic) = tool.relevant_guide_topic(probe) {
                    triggered.insert(topic);
                }
            }
        }

        for topic in GUIDE_TOPICS {
            let declared = PULL_ONLY_GUIDE_TOPICS.iter().any(|(t, _)| t == topic);
            assert!(
                triggered.contains(topic) || declared,
                "guide topic `{topic}` has no `relevant_guide_topic()` trigger and is not \
                 declared pull-only. Authoring a guide nothing fires is the same as \
                 deleting it: either wire a trigger, or add it to \
                 prompts::PULL_ONLY_GUIDE_TOPICS with the reason."
            );
            assert!(
                !(triggered.contains(topic) && declared),
                "guide topic `{topic}` is declared pull-only but IS triggered — remove the \
                 stale entry from prompts::PULL_ONLY_GUIDE_TOPICS, or the list stops \
                 describing reality."
            );
        }
    }

    #[tokio::test]
    async fn get_info_contains_instructions() {
        let (_dir, server) = make_server().await;
        let info = server.get_info();
        assert!(info.instructions.is_some());
        let instructions = info.instructions.unwrap();
        assert!(!instructions.is_empty());
    }

    #[tokio::test]
    async fn get_info_without_project_still_works() {
        let (_dir, server) = make_server_no_project().await;
        let info = server.get_info();
        assert!(info.instructions.is_some());
    }

    #[tokio::test]
    async fn server_instructions_mention_project_when_active() {
        let (_dir, server) = make_server().await;
        let info = server.get_info();
        let instructions = info.instructions.unwrap();
        // When a project is active, instructions should reference it
        assert!(
            instructions.contains("Project:") || instructions.contains("project"),
            "instructions should mention the active project"
        );
    }

    #[test]
    #[allow(deprecated)]
    fn generate_auth_token_produces_nonempty_hex() {
        let token = super::generate_auth_token();
        assert!(!token.is_empty(), "token must not be empty");
        assert_eq!(token.len(), 32, "token should be 32 hex chars");
        assert!(
            token.chars().all(|c| c.is_ascii_hexdigit()),
            "token must be valid hex: {}",
            token
        );
    }

    #[test]
    #[allow(deprecated)]
    fn generate_auth_token_is_unique_across_calls() {
        let t1 = super::generate_auth_token();
        let t2 = super::generate_auth_token();
        // The nanos component changes between calls, so tokens should differ.
        // In the astronomically unlikely case of a collision, the test is still
        // correct — but practically this always passes.
        assert_ne!(t1, t2, "consecutive tokens should differ");
    }

    #[tokio::test]
    async fn shell_tool_allowed_by_default() {
        let (_dir, server) = make_server().await;
        let security = server.agent.security_config().await;
        // Shell is allowed by default: shell_command_mode defaults to "warn"
        // and check_tool_access no longer gates run_command.
        assert_eq!(security.shell_command_mode, "warn");
        assert!(
            crate::util::path_security::check_tool_access("run_command", false, &security).is_ok()
        );
    }

    // ── route_tool_error ───────────────────────────────────────────────────

    #[test]
    fn recoverable_error_routes_to_success_not_is_error() {
        let err = anyhow::Error::new(crate::tools::RecoverableError::new("path not found"));
        let result = route_tool_error(err);
        assert!(
            result.is_error != Some(true),
            "RecoverableError must not set isError:true"
        );
    }

    #[test]
    fn recoverable_error_body_has_ok_false() {
        let err = anyhow::Error::new(crate::tools::RecoverableError::new("old_string not found"));
        let result = route_tool_error(err);
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(
            body["ok"],
            serde_json::Value::Bool(false),
            "RecoverableError body must include ok:false so models cannot confuse it with the success string \"ok\""
        );
    }

    #[test]
    fn recoverable_error_body_has_error_key() {
        let err = anyhow::Error::new(crate::tools::RecoverableError::new(
            "path not found: foo/bar",
        ));
        let result = route_tool_error(err);
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(body["error"], "path not found: foo/bar");
    }

    #[test]
    fn recoverable_error_body_includes_hint_when_present() {
        let err = anyhow::Error::new(crate::tools::RecoverableError::with_hint(
            "not found",
            "use tree to explore",
        ));
        let result = route_tool_error(err);
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(body["hint"], "use tree to explore");
    }

    #[test]
    fn recoverable_error_without_hint_omits_hint_from_body() {
        let err = anyhow::Error::new(crate::tools::RecoverableError::new("not found"));
        let result = route_tool_error(err);
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(body.get("hint").is_none(), "hint key must be absent");
    }

    #[test]
    fn recoverable_error_body_serializes_warning_under_warning_key() {
        let err = anyhow::Error::new(crate::tools::RecoverableError::with_warning(
            "too many results",
            "narrow with path=",
        ));
        let result = route_tool_error(err);
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(body["warning"], "narrow with path=");
        assert!(body.get("hint").is_none());
        assert!(body.get("must_follow").is_none());
    }

    #[test]
    fn recoverable_error_body_serializes_must_follow_under_must_follow_key() {
        let err = anyhow::Error::new(crate::tools::RecoverableError::with_must_follow(
            "heading too large",
            "IRON LAW #6: use @file_xxx",
        ));
        let result = route_tool_error(err);
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(body["must_follow"], "IRON LAW #6: use @file_xxx");
        assert!(body.get("hint").is_none());
        assert!(body.get("warning").is_none());
    }

    #[test]
    fn recoverable_error_body_splices_extra_fields_at_top_level() {
        let err_struct =
            crate::tools::RecoverableError::with_must_follow("heading too large", "IRON LAW #6")
                .with_extra("file_id", serde_json::json!("@file_abc"))
                .with_extra(
                    "section_map",
                    serde_json::json!([{"level": 2, "text": "## X", "line": 10}]),
                );
        let err: anyhow::Error = err_struct.into();
        let result = route_tool_error(err);
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(body["file_id"], "@file_abc");
        assert_eq!(body["section_map"][0]["line"], 10);
        assert_eq!(body["ok"], serde_json::Value::Bool(false));
        assert_eq!(body["error"], "heading too large");
        assert_eq!(body["must_follow"], "IRON LAW #6");
    }

    #[test]
    fn plain_anyhow_error_routes_to_is_error_true() {
        let err = anyhow::anyhow!("LSP crashed unexpectedly");
        let result = route_tool_error(err);
        assert_eq!(result.is_error, Some(true));
    }

    #[test]
    fn lsp_request_cancelled_routes_to_recoverable_not_fatal() {
        // Kotlin-lsp (and other IntelliJ-based servers) send code -32800 when
        // they cancel a request due to concurrent load.  This must NOT produce
        // isError:true, otherwise Claude Code aborts all sibling parallel calls.
        let err = anyhow::anyhow!("LSP error (code -32800): cancelled");
        let result = route_tool_error(err);
        assert!(
            result.is_error != Some(true),
            "LSP RequestCancelled must not set isError:true"
        );
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(body.get("hint").is_some(), "must include retry hint");
    }

    #[test]
    fn lsp_content_modified_routes_to_recoverable_not_fatal() {
        // Code -32801 (ContentModified) — rust-analyzer cancels in-flight
        // requests when its analysis snapshot advances (typical during
        // post-restart indexer warmup). Must NOT produce isError:true,
        // same as -32800 RequestCancelled.
        let err = anyhow::anyhow!("LSP error (code -32801): content modified");
        let result = route_tool_error(err);
        assert!(
            result.is_error != Some(true),
            "LSP ContentModified must not set isError:true"
        );
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert!(body.get("hint").is_some(), "must include retry hint");
        assert!(
            body["hint"].as_str().unwrap().contains("-32801")
                || body["hint"].as_str().unwrap().contains("ContentModified"),
            "hint should mention -32801 / ContentModified, got: {}",
            body["hint"]
        );
    }

    #[test]
    fn other_lsp_errors_still_route_to_is_error_true() {
        // Only -32800 gets the recoverable treatment; other LSP errors are fatal.
        let err = anyhow::anyhow!("LSP error (code -32603): internal error");
        let result = route_tool_error(err);
        assert_eq!(result.is_error, Some(true));
    }

    // ── route_tool_error × the parameter-alias advisory, ONE GATE PER ARM ───
    //
    // `route_tool_error` dispatches to three outcomes and the advisory has to reach
    // all three. It reached two: bug `85856feb201949bc` — the LSP-transient arm
    // composed its own body and consulted no advisory, so an aliased call to any of
    // the five LSP-backed alias-declaring tools lost it during a cold-index window,
    // while that arm's own `hint` ("Wait and retry") routed the caller straight back
    // through the alias they were never told about.
    //
    // One gate per ARM rather than one per feature: a mutation run answers a question
    // about one site, and these three sites have different carriers
    // (`RecoverableError.extra`, `AdvisedError` + JSON body, `AdvisedError` + text
    // prefix). Arms 1 and 3 already worked at filing time and are kept as POSITIVE
    // CONTROLS — they are what makes a red in arm 2 a measurement rather than a broken
    // harness, which is exactly how the bug's own reproduction was run.

    /// The advisory object the three gates below share — the same Ruling-9
    /// `{params, hint}` shape `call_content` builds, hand-built here only because these
    /// gates drive `route_tool_error` directly rather than through a whole tool call.
    ///
    /// **Load-bearing fixture detail:** `hint` must stay non-empty and must keep naming
    /// `file_path`, a token that appears in no arm's own output. Replace it with
    /// anything an arm could have produced by itself (e.g. wording drawn from the LSP
    /// boilerplate) and all three gates keep passing while discriminating nothing.
    fn alias_advisory_fixture() -> serde_json::Value {
        serde_json::json!({
            "params": [{
                "received": "file_path",
                "canonical": "path",
                "conflicted": false,
                "superseded_by": serde_json::Value::Null,
            }],
            "hint": "'file_path' is not a parameter of references — corrected to 'path'. \
                     Use 'path' next time.",
        })
    }

    /// ARM 1 — `RecoverableError`, whose carrier is `extra` (merged by
    /// `attach_param_corrections_to_error`'s `Ok` branch) and whose address is
    /// `corrections.param_aliases`.
    ///
    /// POSITIVE CONTROL. This arm already carried the advisory when
    /// `85856feb201949bc` was filed, so a red here says the harness or the carrier
    /// broke, not that the arm regressed — and without it a red in
    /// `..._lsp_transient_arm...` below could not be distinguished from
    /// "`attach_param_corrections_to_error` stopped attaching anything at all".
    #[test]
    fn the_advisory_reaches_the_recoverable_arm_of_route_tool_error() {
        let advisory = alias_advisory_fixture();
        let err = crate::tools::attach_param_corrections_to_error(
            crate::tools::RecoverableError::new("path not found: no-such.rs").into(),
            Some(&advisory),
        );
        let result = route_tool_error(err);
        assert_ne!(
            result.is_error,
            Some(true),
            "arm 1 is the RecoverableError arm and must stay isError:false"
        );
        let text = &result.content[0].as_text().unwrap().text;
        let body: serde_json::Value = serde_json::from_str(text).unwrap();
        assert_eq!(
            body["error"], "path not found: no-such.rs",
            "the tool's own message must survive the advisory — it is ADDITIVE: {body}"
        );
        let hint = body["corrections"]["param_aliases"]["hint"]
            .as_str()
            .unwrap_or_else(|| panic!("arm 1: corrections.param_aliases.hint missing: {body}"));
        assert!(
            hint.contains("file_path"),
            "arm 1: the advisory must name the alias actually sent: {hint}"
        );
    }

    /// ARM 2 — the LSP-transient `-32800` / `-32801` branch. THE BUG
    /// (`85856feb201949bc`): this arm builds `{"error", "hint"}` from scratch and,
    /// before the fix, never consulted `AdvisedError`.
    ///
    /// `AdvisedError`'s `Display` delegates to its inner error by design (so the tool's
    /// own message survives), and that delegation is exactly what lets a wrapped LSP
    /// error satisfy this arm's `contains` and never reach the downcast that used to
    /// live only in arm 3.
    ///
    /// Asserts BOTH facts arrive: the arm's own LSP retry guidance is preserved
    /// verbatim in `hint`, and the advisory lands beside it at
    /// `corrections.param_aliases` — the same address arm 1 and the success path use.
    /// Overwriting `hint` with the advisory would reproduce this defect in the other
    /// direction, so the LSP half is asserted too.
    #[test]
    fn the_advisory_reaches_the_lsp_transient_arm_of_route_tool_error() {
        for raw in [
            "LSP request failed: code -32800 (RequestCancelled)",
            "LSP request failed: code -32801 (ContentModified)",
        ] {
            let advisory = alias_advisory_fixture();
            let err = crate::tools::attach_param_corrections_to_error(
                anyhow::anyhow!(raw),
                Some(&advisory),
            );
            let result = route_tool_error(err);
            assert_ne!(
                result.is_error,
                Some(true),
                "{raw}: the transient arm routes to isError:false so sibling parallel \
                 calls survive — if this flips, the case is no longer on arm 2"
            );
            let text = &result.content[0].as_text().unwrap().text;
            let body: serde_json::Value = serde_json::from_str(text)
                .unwrap_or_else(|e| panic!("{raw}: arm-2 body was not JSON: {e}\n{text}"));
            assert_eq!(
                body["error"], raw,
                "{raw}: the inner error text must survive — AdvisedError's Display \
                 delegates, so a change here means the wrapper started leaking"
            );
            let lsp_hint = body["hint"].as_str().unwrap_or_default();
            assert!(
                lsp_hint.contains("Wait and retry"),
                "{raw}: the arm's own LSP retry guidance must be PRESERVED, not \
                 overwritten by the advisory — both facts have to arrive together: \
                 {lsp_hint}"
            );
            let advisory_hint = body["corrections"]["param_aliases"]["hint"]
                .as_str()
                .unwrap_or_else(|| {
                    panic!(
                        "{raw}: corrections.param_aliases.hint missing on the LSP-transient \
                         arm — this is bug 85856feb201949bc: {body}"
                    )
                });
            assert!(
                advisory_hint.contains("file_path"),
                "{raw}: the advisory must name the alias actually sent: {advisory_hint}"
            );
            assert_eq!(
                body["corrections"]["param_aliases"]["params"][0]["canonical"], "path",
                "{raw}: the structured half must ride along too, not just the prose: {body}"
            );
        }
    }

    /// ARM 3 — the fatal `else`, whose carrier is the `⚠ {hint}` text prefix because
    /// there is no JSON body to splice into.
    ///
    /// SECOND POSITIVE CONTROL, and it holds a different thing fixed than arm 1: arm 1
    /// checks the `RecoverableError` carrier, this one checks the `AdvisedError`
    /// carrier. Arm 2 shares arm 3's carrier, so a green here beside a red there
    /// localises the defect to the arm rather than to the wrapper.
    #[test]
    fn the_advisory_reaches_the_fatal_arm_of_route_tool_error() {
        let advisory = alias_advisory_fixture();
        let err = crate::tools::attach_param_corrections_to_error(
            anyhow::anyhow!("unsupported language"),
            Some(&advisory),
        );
        let result = route_tool_error(err);
        assert_eq!(
            result.is_error,
            Some(true),
            "arm 3 is genuinely fatal and must stay isError:true — the advisory must \
             not have flipped it into a RecoverableError"
        );
        let text = &result.content[0].as_text().unwrap().text;
        assert!(
            text.contains("unsupported language"),
            "arm 3: the tool's own message must survive verbatim: {text}"
        );
        assert!(
            text.contains("file_path"),
            "arm 3: the advisory must name the alias actually sent: {text}"
        );
        let advisory_pos = text
            .find('⚠')
            .unwrap_or_else(|| panic!("arm 3: expected a '⚠'-prefixed advisory: {text}"));
        let message_pos = text.find("unsupported language").unwrap();
        assert!(
            advisory_pos < message_pos,
            "arm 3: the advisory must be PREFIXED, not appended — it changes how the \
             message below it should be read: {text}"
        );
    }

    // ── timeout dispatch ───────────────────────────────────────────────────

    #[test]
    fn run_command_skips_server_timeout() {
        // Regression: run_command accepts a per-request timeout_secs parameter.
        // The server-level tool_timeout_secs (default 60s) must not wrap it,
        // otherwise the server fires first and the per-request value is ignored.
        assert!(
            tool_skips_server_timeout("run_command", &Value::Null),
            "run_command must not be wrapped by the server-level timeout"
        );
    }

    #[test]
    fn indexing_tools_skip_server_timeout() {
        assert!(tool_skips_server_timeout("index", &Value::Null));
        assert!(tool_skips_server_timeout("index_library", &Value::Null));
    }

    #[test]
    fn other_tools_do_not_skip_server_timeout() {
        for name in &["read_file", "edit_file", "symbols", "semantic_search"] {
            assert!(
                !tool_skips_server_timeout(name, &Value::Null),
                "tool '{}' should be subject to the server-level timeout",
                name
            );
        }
    }

    /// The discriminating test the bug's own "Tests added" note called for: the three
    /// tests above assert about names the author was already thinking about, and none
    /// would have caught `librarian` being left out. This asserts the actual population —
    /// the one action that runs a real embedding loop is exempt, the ordinary actions on
    /// the same multiplexed tool are not.
    /// docs/issues/archive/2026-09-03-librarian-is-an-embedding-loop-omitted-from-the-embedding-loop-exemption.md
    #[test]
    fn librarian_reindex_skips_server_timeout_but_other_actions_dont() {
        assert!(
            tool_skips_server_timeout("librarian", &serde_json::json!({"action": "reindex"})),
            "librarian(action=\"reindex\") is an embedding loop that can run for minutes, \
             the same shape as index"
        );
        for action in &["doctor", "link_scan", "context", "audit_log"] {
            assert!(
                !tool_skips_server_timeout("librarian", &serde_json::json!({"action": action})),
                "librarian(action=\"{action}\") is an ordinary call and must keep its \
                 runaway-protection from the server-level timeout"
            );
        }
    }

    #[tokio::test]
    async fn call_tool_strips_project_root_from_output() {
        let (dir, server) = make_server().await;
        // Canonicalize like `Agent::new` does (src/agent/mod.rs:389) before any
        // path is rendered. On macOS `tempfile::tempdir()` returns a `/var/...`
        // path while production renders the canonicalized `/private/var/...`
        // form, so a needle built from the raw tempdir path can never match —
        // making `!text.contains(&root)` vacuously true. See the `canonical`
        // helper documented at src/agent/mod.rs:1775-1777.
        let root = std::fs::canonicalize(dir.path())
            .unwrap()
            .to_string_lossy()
            .to_string();

        let req = CallToolRequestParams::new("tree")
            .with_arguments(serde_json::from_value(serde_json::json!({"path": "."})).unwrap());
        let result = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();

        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("");

        assert!(
            !text.is_empty(),
            "tree returned empty output — the strip test is not actually exercising anything"
        );
        assert!(
            !text.contains(&root),
            "Expected absolute root to be stripped, but found it in output:\n{text}"
        );
    }
    /// Regression (2026-07-18-tree-strip-bare-root-not-stripped): when a
    /// listing's sole common prefix IS the project root, `format_list_dir`
    /// renders that prefix WITHOUT a trailing slash. The old text strip needed
    /// a dedicated bare-root branch to catch that shape; field-aware stripping
    /// does not, because `entries` is allowlisted, so `common_path_prefix` runs
    /// over already-relative names and `dir_display` collapses to ".". This
    /// test guards the rendered outcome, which is unchanged — `make_server`'s
    /// tempdir needs a visible top-level entry or the listing short-circuits to
    /// "(empty directory)" and exercises nothing.
    #[tokio::test]
    async fn call_tool_strips_bare_project_root_from_list_dir_output() {
        let (dir, server) = make_server().await;
        // Canonicalize like `Agent::new` does (src/agent/mod.rs:389) — see the
        // sibling test above for why a needle built from the raw tempdir path
        // is vacuous on macOS.
        let root = std::fs::canonicalize(dir.path())
            .unwrap()
            .to_string_lossy()
            .to_string();
        std::fs::write(dir.path().join("visible.txt"), "hello").unwrap();

        let req = CallToolRequestParams::new("tree")
            .with_arguments(serde_json::from_value(serde_json::json!({"path": "."})).unwrap());
        let result = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();

        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("");

        assert!(
            text.contains("visible.txt"),
            "listing must show the visible entry — the bare-root branch is not \
             actually being exercised otherwise; got:\n{text}"
        );
        assert!(
            !text.contains(&root),
            "Expected absolute root to be stripped even in its bare (no trailing \
             slash) form, but found it in output:\n{text}"
        );
    }

    #[tokio::test]
    async fn no_absolute_project_paths_in_rendered_output() {
        // The PATH_KEYS allowlist in src/tools/core/path_strip.rs is a co-change
        // contract. This gate is what enforces it: a tool emitting paths under a
        // key nobody added fails here instead of silently costing tokens forever.
        //
        // Liveness guard: three of these four cases are vacuous *today* — `read_file`
        // never echoes a path key at all, `symbols` pre-relativizes
        // inside the tool, and `tree` is masked by its own `common_path_prefix`. Only
        // `grep` can actually fail the negative assertion below right now. That is
        // fine — this gate is a forward-looking canary for keys added later — but a
        // canary with only a negative assertion cannot report its own death: if a
        // case stops reaching its tool (error envelope, empty text, wrong branch),
        // `!joined.contains(&needle)` passes silently and the gate advertises safety
        // it no longer provides. Each case therefore also asserts a positive token
        // that only appears if the tool actually ran and rendered real content.
        let (dir, server) = make_server().await;
        // Canonicalize before building the needle, matching `Agent::new`
        // (src/agent/mod.rs:389) — production always renders paths derived
        // from the canonicalized root, so the needle must be built the same
        // way or this gate is structurally inert on macOS (tempdir() yields
        // `/var/...` there while production renders `/private/var/...`; see
        // src/agent/mod.rs:1772-1777 and the `canonical` test helper).
        let root_fwd = to_forward_slash(&std::fs::canonicalize(dir.path()).unwrap());
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/lib.rs"), "pub fn a() {}\n").unwrap();
        std::fs::write(dir.path().join("notes.md"), "# Notes\n\nbody\n").unwrap();

        let cases: Vec<(&str, serde_json::Value, &str)> = vec![
            ("tree", serde_json::json!({ "path": "." }), "notes.md"),
            ("grep", serde_json::json!({ "pattern": "pub fn" }), "pub fn"),
            (
                "read_file",
                serde_json::json!({ "path": "src/lib.rs" }),
                "pub fn a",
            ),
            (
                "symbols",
                serde_json::json!({ "path": "src/lib.rs" }),
                "Function",
            ),
        ];

        let needle = format!("{root_fwd}/");
        for (tool, input, expect_token) in cases {
            let req = CallToolRequestParams::new(tool)
                .with_arguments(serde_json::from_value(input).unwrap());
            let result = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap();
            let joined: String = result
                .content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains(expect_token),
                "tool `{tool}` did not render its expected content (`{expect_token}`) — \
                 this case has stopped exercising the tool (error envelope, empty \
                 output, or wrong branch), so the absence check below would pass \
                 silently and the gate would advertise safety it no longer provides. \
                 Output:\n{joined}"
            );
            assert!(
                !joined.contains(&needle),
                "tool `{tool}` leaked an absolute project path. Either its path key \
                 is missing from PATH_KEYS in src/tools/core/path_strip.rs, or it \
                 introduced a new one. Output:\n{joined}"
            );
        }
    }

    #[tokio::test]
    async fn read_file_and_grep_show_a_path_literal_in_content_verbatim() {
        let (dir, server) = make_server().await;
        // Canonicalize before building the needle-adjacent literal — see
        // `no_absolute_project_paths_in_rendered_output` above for why the
        // raw tempdir path is the wrong thing to render from (macOS
        // /var/... vs production's canonicalized /private/var/...).
        let root_fwd = to_forward_slash(&std::fs::canonicalize(dir.path()).unwrap());
        let literal = format!("REPO = \"{root_fwd}/.worktrees/single-stage\"");
        std::fs::write(dir.path().join("probe.txt"), format!("{literal}\n")).unwrap();

        for (tool, input) in [
            ("read_file", serde_json::json!({ "path": "probe.txt" })),
            (
                "grep",
                serde_json::json!({ "pattern": "REPO", "path": "probe.txt" }),
            ),
        ] {
            let req = CallToolRequestParams::new(tool)
                .with_arguments(serde_json::from_value(input).unwrap());
            let result = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap();
            let joined: String = result
                .content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                joined.contains(&literal),
                "`{tool}` must show the file's path literal verbatim — an edit keyed \
                 on this text has to match the bytes on disk. Got:\n{joined}"
            );
        }
    }

    #[tokio::test]
    async fn call_tool_inner_honors_workspace_override_for_security_config() {
        // BUG (sibling of the edit_code write-path pin bug): check_tool_access
        // ran BEFORE ctx.workspace_override was even extracted from the input,
        // so it always gated against the session-default project's security
        // config. Workspace A disables writes (file_write_enabled = false);
        // the session-default project B (from make_server) allows them.
        // Pinning a write-tool call to A must be rejected using A's config —
        // proving the pin is honored before the access check runs, not after.
        let dir_a = tempdir().unwrap();
        let (_dir_b, server) = make_server().await;
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        std::fs::write(
            dir_a.path().join(".codescout").join("project.toml"),
            "[project]\nname = \"pin-test-a\"\n\n[security]\nfile_write_enabled = false\n",
        )
        .unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

        let req = CallToolRequestParams::new("create_file").with_arguments(
            serde_json::from_value(serde_json::json!({
                "path": "new_file.txt",
                "content": "hello",
                "workspace": root_a.to_string_lossy(),
            }))
            .unwrap(),
        );
        let result = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();

        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("")
            .to_string();
        assert_eq!(
            result.is_error,
            Some(true),
            "write call pinned to workspace A (file_write_enabled=false) must be \
             rejected using A's config, not B's (session-default, writes enabled); got: {text}"
        );
        assert!(
            !dir_a.path().join("new_file.txt").exists(),
            "file must not have been created in pinned workspace A"
        );
    }
    /// docs/trackers/ledgers/bugs/2026-11-22-edit-file-s-heading-grammar-was-reported-writing-to-the-main.md
    ///
    /// A subagent reported `edit_file(workspace=<worktree>, heading=..., action=...)` on
    /// librarian-managed markdown landing in the MAIN checkout, each response carrying a
    /// `wrote_to` naming main. `wrote_to` is attached only to UNPINNED writes, so that
    /// response shape means the call reached the server without a pin. This pins both halves
    /// through the whole dispatch path (`call_tool_inner`: pin extraction, access gate,
    /// `call_content`, post-processing), not just `EditFile::call`:
    ///
    /// - a PINNED heading-grammar edit on a stamped file changes the pinned workspace's file,
    ///   leaves main's file byte-identical, and carries no `wrote_to`, for a relative path
    ///   and for an absolute path inside the pinned workspace, single-edit and batch grammar;
    /// - the UNPINNED control, on a main checkout that has linked worktrees, does carry
    ///   `wrote_to` — so a `wrote_to` on a call you pinned does mean the pin was lost
    ///   before the server.
    #[tokio::test]
    async fn a_pinned_heading_edit_on_a_stamped_file_writes_the_pinned_workspace_not_main() {
        const STAMPED: &str = "---\nid: abc513d3ee0f0b50\nkind: tracker\n---\n\n## S\n\nalpha\n";
        let (main_dir, server) = make_server().await;
        let main_root = std::fs::canonicalize(main_dir.path()).unwrap();
        // Main looks like a checkout with one linked worktree, the way `list_git_worktrees`
        // reads it — which is what makes the unpinned control annotate.
        let linked = main_root.join(".git").join("worktrees").join("wt");
        std::fs::create_dir_all(&linked).unwrap();
        let wt_root = tempdir().unwrap();
        let wt = std::fs::canonicalize(wt_root.path()).unwrap();
        std::fs::write(linked.join("gitdir"), format!("{}/.git\n", wt.display())).unwrap();
        std::fs::create_dir_all(wt.join(".codescout")).unwrap();
        for root in [&main_root, &wt] {
            std::fs::create_dir_all(root.join("docs")).unwrap();
            std::fs::write(root.join("docs/m.md"), STAMPED).unwrap();
        }

        async fn run(server: &CodeScoutServer, args: serde_json::Value) -> (String, Option<bool>) {
            let req = CallToolRequestParams::new("edit_file")
                .with_arguments(serde_json::from_value(args).unwrap());
            let result = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap();
            let text = result
                .content
                .iter()
                .find_map(|c| c.as_text().map(|t| t.text.clone()))
                .unwrap_or_default();
            (text, result.is_error)
        }

        let edit = |path: String| {
            serde_json::json!({
                "path": path, "heading": "## S", "action": "edit",
                "old_string": "alpha", "new_string": "beta",
                "workspace": wt.to_string_lossy(),
            })
        };
        let batch = |path: String| {
            serde_json::json!({
                "path": path,
                "edits": [{"heading": "## S", "action": "edit",
                           "old_string": "alpha", "new_string": "beta"}],
                "workspace": wt.to_string_lossy(),
            })
        };
        let abs_in_wt = wt.join("docs/m.md").to_string_lossy().to_string();
        let mut failures: Vec<String> = Vec::new();
        for (label, args) in [
            ("relative/single", edit("docs/m.md".into())),
            ("relative/batch", batch("docs/m.md".into())),
            ("absolute-in-worktree/single", edit(abs_in_wt.clone())),
            ("absolute-in-worktree/batch", batch(abs_in_wt)),
        ] {
            std::fs::write(wt.join("docs/m.md"), STAMPED).unwrap();
            let (text, is_error) = run(&server, args).await;
            let wt_after = std::fs::read_to_string(wt.join("docs/m.md")).unwrap();
            let main_after = std::fs::read_to_string(main_root.join("docs/m.md")).unwrap();
            if is_error == Some(true) || !wt_after.contains("beta") {
                failures.push(format!(
                    "{label}: the pinned edit did not apply to the pinned workspace: {text}"
                ));
            }
            if main_after != STAMPED {
                failures.push(format!("{label}: MAIN's file changed: {main_after:?}"));
            }
            if text.contains("wrote_to") {
                failures.push(format!(
                    "{label}: a pinned write must not carry wrote_to: {text}"
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));

        // Control: the same shape UNPINNED, session chosen, annotates the checkout.
        server
            .agent
            .activate(main_root.clone(), None)
            .await
            .unwrap();
        let (text, is_error) = run(
            &server,
            serde_json::json!({
                "path": "docs/m.md", "heading": "## S", "action": "edit",
                "old_string": "alpha", "new_string": "beta",
            }),
        )
        .await;
        assert_ne!(is_error, Some(true), "unpinned control failed: {text}");
        // `text` is serialised JSON, so a Windows backslash in `wrote_to` is written `\\`.
        assert!(
            text.contains("wrote_to")
                && text.contains(&crate::util::text::json_quote(&main_root.to_string_lossy())),
            "an unpinned write in a repo with linked worktrees names the checkout it reached: {text}"
        );
        assert!(
            std::fs::read_to_string(main_root.join("docs/m.md"))
                .unwrap()
                .contains("beta"),
            "the unpinned control must write main"
        );
    }

    #[tokio::test]
    async fn post_process_annotates_against_the_pinned_root_without_mutating_text() {
        // post_process no longer strips — stripping moved to Tool::call_content.
        // What survives here is the banner, which must still name the PINNED
        // root rather than the session default.
        let dir_a = tempdir().unwrap();
        let (_dir_b, server) = make_server().await;
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();
        let root_a_fwd = to_forward_slash(&root_a);

        let literal = format!("REPO = \"{root_a_fwd}/.worktrees/x\"");
        let payload = CallToolResult::success(vec![Content::text(literal.clone())]);

        let processed = server
            .post_process(payload, "read_file", Some(&root_a))
            .await;
        let joined: String = processed
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");

        assert!(
            joined.contains(&literal),
            "post_process must not mutate result text at all; got: {joined}"
        );
        assert!(
            joined.contains(&format!("paths are relative to {root_a_fwd}")),
            "the banner must name the PINNED root A; got: {joined}"
        );
    }

    /// THE OTHER HALF OF THE WIRING. `agent::build_check`'s own tests prove
    /// `take_notice` renders once and stays silent otherwise; not one of them proves the
    /// notice ever reaches a response. This is the only assertion that `post_process`
    /// attaches it — delete the `take_build_notice` block and this reds alone.
    ///
    /// The state is seeded directly rather than by driving a real `cargo check`: the
    /// production path under test is the ATTACHMENT, and making the test spawn cargo
    /// would buy nothing here while making it slow and environment-dependent. What the
    /// seeding must not do is re-implement the rendering, so it sets the same
    /// `Done { my_break }` shape the real runner writes and lets `render_notice` produce
    /// the text.
    #[tokio::test]
    async fn post_process_delivers_a_pending_build_notice_exactly_once() {
        let (dir, server) = make_server().await;
        let root = std::fs::canonicalize(dir.path()).unwrap();

        {
            let mut st = server
                .agent
                .build_check
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            st.state = crate::agent::build_check::BuildCheckState::Done {
                my_break: Some("  src/mine.rs:12  mismatched types".to_string()),
                delivered: false,
            };
        }

        let joined = |r: CallToolResult| -> String {
            r.content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .collect::<Vec<_>>()
                .join("\n")
        };

        let first = joined(
            server
                .post_process(
                    CallToolResult::success(vec![Content::text("body")]),
                    "read_file",
                    Some(&root),
                )
                .await,
        );
        assert!(
            first.contains("src/mine.rs:12"),
            "post_process must deliver a pending build notice; got: {first}"
        );
        assert!(
            first.contains("not a request"),
            "the notice must arrive whole, including the clause that keeps it \
             informational; got: {first}"
        );

        let second = joined(
            server
                .post_process(
                    CallToolResult::success(vec![Content::text("body")]),
                    "read_file",
                    Some(&root),
                )
                .await,
        );
        assert!(
            !second.contains("src/mine.rs:12"),
            "a delivered notice must not repeat on the next response — an advisory that \
             reprints on every call becomes noise and then gets switched off; got: {second}"
        );
    }

    /// The server's own appended blocks (the paths banner, the status block, the build
    /// notice) each follow the tool's last line in a reply a client lays end to end.
    /// The banner, the status block and the build notice (`render_notice` in
    /// `src/agent/build_check.rs`) all already open with a newline, so this test is a pin, not
    /// a catch: it passed before the block-seam fix. One reply carrying all three, so the
    /// check covers each seam; the second half isolates the build notice, whose own newline
    /// is masked behind the status block (which ends with one).
    /// docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
    #[tokio::test]
    async fn post_process_appended_blocks_each_start_on_their_own_line() {
        let (dir, server) = make_server().await;
        let root = std::fs::canonicalize(dir.path()).unwrap();
        {
            let mut st = server
                .agent
                .build_check
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            st.state = crate::agent::build_check::BuildCheckState::Done {
                my_break: Some("  src/mine.rs:12  mismatched types".to_string()),
                delivered: false,
            };
        }
        let out = server
            .post_process(
                CallToolResult::success(vec![Content::text("{\n  \"k\": 1\n}")]),
                "read_file",
                Some(&root),
            )
            .await;
        let texts: Vec<String> = out
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect();
        // Premise: all three appended blocks are present, so each seam is on the table.
        assert!(
            texts.iter().any(|t| t.contains("paths are relative to"))
                && texts
                    .iter()
                    .any(|t| t.contains("## Project Status (details)"))
                && texts.iter().any(|t| t.contains("src/mine.rs:12")),
            "premise: banner, status block and build notice must all ride this reply: {texts:?}"
        );
        assert!(
            crate::tools::guide_emit::seam_defects(&out.content).is_empty(),
            "{:?}",
            crate::tools::guide_emit::seam_defects(&out.content)
        );

        // The build notice's own newline is invisible in the reply above, because the status
        // block it follows ends with one. Behind the tool's own block alone (the banner and
        // the status block are spent after one delivery) its seam is the only one on the table.
        {
            let mut st = server
                .agent
                .build_check
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            st.state = crate::agent::build_check::BuildCheckState::Done {
                my_break: Some("  src/mine.rs:12  mismatched types".to_string()),
                delivered: false,
            };
        }
        let alone = server
            .post_process(
                CallToolResult::success(vec![Content::text("{\n  \"k\": 1\n}")]),
                "read_file",
                Some(&root),
            )
            .await;
        assert_eq!(
            alone.content.len(),
            2,
            "premise: only the build notice rides this reply: {:?}",
            alone.content
        );
        assert!(
            crate::tools::guide_emit::seam_defects(&alone.content).is_empty(),
            "{:?}",
            crate::tools::guide_emit::seam_defects(&alone.content)
        );
    }

    #[tokio::test]
    async fn call_tool_inner_grants_write_access_to_a_fresh_pinned_workspace() {
        // FINDING (docs/issues/archive/2026-07-09-edit-code-write-path-ignores-workspace-pin.md,
        // "Live-verification finding"): a workspace pin defaulted to read-only
        // on first residency (Agent::ensure_resident's documented default),
        // and Agent::activate clears every other resident workspace on every
        // call — so a per-request `workspace=` pin could never succeed at
        // writing to a workspace that was never separately `activate`d, even
        // though naming it in `workspace=` is already the caller's explicit
        // consent. A write-tool call with a pin must therefore succeed on first touch:
        // the pin is that call's consent (`Agent::security_config_for_write`). It is NOT
        // recorded on the shared registry entry, which used to be upgraded to writable and
        // so lifted read-only guards for every caller — see
        // `a_pinned_write_does_not_lift_an_explicit_read_only_for_unpinned_callers`.
        let dir_a = tempdir().unwrap();
        let (_dir_b, server) = make_server().await;
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

        // dir_a is NEVER explicitly activated — only referenced via the pin.
        let req = CallToolRequestParams::new("create_file").with_arguments(
            serde_json::from_value(serde_json::json!({
                "path": "new_file.txt",
                "content": "hello",
                "workspace": root_a.to_string_lossy(),
            }))
            .unwrap(),
        );
        let result = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();

        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("")
            .to_string();
        assert_ne!(
            result.is_error,
            Some(true),
            "write pinned to a never-activated workspace must succeed \
             (the pin is the caller's explicit consent); got: {text}"
        );
        assert!(
            dir_a.path().join("new_file.txt").exists(),
            "file must be created in the pinned workspace A"
        );
    }

    /// End-to-end on the REAL dispatch path: a read-only activation must refuse an
    /// unpinned write, not merely fail `check_tool_access`'s unit tests.
    ///
    /// **Why a test and not the manual probe.** The bug record's § *Reproduction*
    /// asks for `activate(read_only=true)` followed by a write. That replaces the
    /// default project for this session's own server and every caller sharing it
    /// (subagents included), and would have to be restored afterwards; driving
    /// `call_tool_inner` reaches the same two calls against a private server with
    /// no shared state to disturb, no restore step, and it runs again tomorrow.
    ///
    /// An earlier version of this comment said the manual probe would have
    /// disabled writes for six live PEER sessions. That was wrong and is retracted
    /// (`bug-fix-session-log:F-145`): `pgrep -a -f codescout` shows ~26 separate
    /// `codescout start` processes, one per Claude Code session, so activation
    /// reaches this session and its subagents and nobody else. The preference for
    /// a test stands on repeatability, not on peer safety.
    ///
    /// **What makes this fail:** reverting `check_tool_access` to the five literal
    /// tool names. `memory` is not among them, so step 2 would reach the tool body
    /// and write the topic.
    ///
    /// `memory` rather than `doc` on purpose: `memory` is a core tool, so this probe does not
    /// depend on the librarian runtime being registered.
    ///
    /// Step 2 sends VALID params. An invalid call would be refused either way and
    /// the two outcomes would be indistinguishable; with valid params, a gate that
    /// fails to refuse actually writes, so the assertion has something to catch.
    #[tokio::test]
    async fn a_read_only_activation_refuses_an_unpinned_write_end_to_end() {
        let (_home, server) = make_server().await;
        let browsed = tempdir().unwrap();
        std::fs::create_dir_all(browsed.path().join(".codescout")).unwrap();
        let root = std::fs::canonicalize(browsed.path()).unwrap();

        // 1. Activate it read-only — the call the record's § Reproduction names.
        let activate = CallToolRequestParams::new("workspace").with_arguments(
            serde_json::from_value(serde_json::json!({
                "action": "activate",
                "path": root.to_string_lossy(),
                "read_only": true,
            }))
            .unwrap(),
        );
        let activated = server
            .call_tool_inner(
                activate,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_ne!(
            activated.is_error,
            Some(true),
            "the activation itself must succeed, or step 2 proves nothing"
        );

        // 2. An UNPINNED write, through the same dispatch every real call takes.
        let write = CallToolRequestParams::new("memory").with_arguments(
            serde_json::from_value(serde_json::json!({
                "action": "write",
                "topic": "read-only-probe",
                "content": "if this lands, the gate did not refuse",
            }))
            .unwrap(),
        );
        let result = server
            .call_tool_inner(
                write,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();

        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("")
            .to_string();

        assert_eq!(
            result.is_error,
            Some(true),
            "memory(action=write) is is_write=true; a read-only activation must refuse it. \
             Got: {text}"
        );
        assert!(
            text.contains("File writes are disabled"),
            "the refusal must be the WRITE refusal, not some other failure: {text}"
        );
        // The refusal has to NAME the project. A session that believes it is working
        // in one repo and is refused by another has its diagnosis in one line — and
        // the remedy this bug's ruling prescribes is per-call pinning, which is
        // unusable if you cannot tell which project answered.
        assert!(
            text.contains(&root.display().to_string()),
            "the refusal must name the read-only project so the caller can pin past it: {text}"
        );
    }
    /// docs/issues/archive/2026-09-24-workspace-activate-read-only-false-refused-by-the-write-guard-it-lifts-unreproduced.md
    /// § *Mechanism A*: `workspace(action="activate")` is `is_write=true` (it persists
    /// `.codescout/libraries.json`, so it must take the write lock), and the read-only gate
    /// refused every `is_write` call — including the one call its own refusal text names as
    /// the way out. A read-only activation guarded the only unpinned call that could lift it.
    ///
    /// The fixture is the probe table's rows 2, 5 and 8 on the real dispatch path, in the
    /// order that makes each half falsifiable:
    ///
    /// * the CONTROL write is refused first, so the block is demonstrably armed. Without it,
    ///   a lift that "succeeds" on a block that was never there proves nothing, and a gate
    ///   gutted to allow everything satisfies the lift assertion (the two halves are
    ///   monotone in opposite directions; only the pair discriminates);
    /// * the lift is UNPINNED. A pinned activate always worked (it upgrades residency), so
    ///   pinning it would test the workaround and not the defect;
    /// * the write AFTER the lift must land. A lift that returns ok while leaving the block
    ///   in place is a different defect and this is what catches it.
    ///
    /// `memory` rather than `doc` for the writes, for the same lean-lane reason as
    /// `a_read_only_activation_refuses_an_unpinned_write_end_to_end`.
    #[tokio::test]
    async fn a_read_only_activation_can_be_lifted_by_an_unpinned_activate_end_to_end() {
        let (_home, server) = make_server().await;
        let browsed = tempdir().unwrap();
        std::fs::create_dir_all(browsed.path().join(".codescout")).unwrap();
        let root = std::fs::canonicalize(browsed.path()).unwrap();

        async fn call(
            server: &CodeScoutServer,
            name: &str,
            args: serde_json::Value,
        ) -> CallToolResult {
            let req = CallToolRequestParams::new(name.to_string())
                .with_arguments(serde_json::from_value(args).unwrap());
            server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap()
        }
        fn text(r: &CallToolResult) -> String {
            r.content
                .iter()
                .find_map(|c| c.as_text().map(|t| t.text.clone()))
                .unwrap_or_default()
        }
        let write = |topic: &'static str| serde_json::json!({ "action": "write", "topic": topic, "content": "probe" });

        let armed = call(
            &server,
            "workspace",
            serde_json::json!({
                "action": "activate", "path": root.to_string_lossy(), "read_only": true
            }),
        )
        .await;
        assert_ne!(armed.is_error, Some(true), "precondition: {}", text(&armed));

        // Control: the block is armed.
        let blocked = call(&server, "memory", write("lift-probe-before")).await;
        assert_eq!(
            blocked.is_error,
            Some(true),
            "control: an unpinned write must be refused while read-only; got: {}",
            text(&blocked)
        );

        // Treatment: the exit the refusal names, UNPINNED.
        let lifted = call(
            &server,
            "workspace",
            serde_json::json!({
                "action": "activate", "path": root.to_string_lossy(), "read_only": false
            }),
        )
        .await;
        assert_ne!(
            lifted.is_error,
            Some(true),
            "activate(read_only=false) is the remedy the write refusal prescribes; it must not \
             be refused by the very block it lifts. Got: {}",
            text(&lifted)
        );

        // The lift must have TAKEN EFFECT, not merely returned ok.
        let after = call(&server, "memory", write("lift-probe-after")).await;
        assert_ne!(
            after.is_error,
            Some(true),
            "the block must be gone after the lift; got: {}",
            text(&after)
        );
    }

    /// The other observed shape of the same defect: the refusal also fired for an activate
    /// of a DIFFERENT root ("the activate call is gated by the CURRENT activation's
    /// read-only state, so a read-only activation guards … a call to a DIFFERENT root").
    /// Moving on from a read-only project must not require lifting it first.
    #[tokio::test]
    async fn a_read_only_activation_does_not_block_activating_a_different_root() {
        let (_home, server) = make_server().await;
        let (first, second) = (tempdir().unwrap(), tempdir().unwrap());
        for d in [&first, &second] {
            std::fs::create_dir_all(d.path().join(".codescout")).unwrap();
        }
        let activate = |root: &std::path::Path, read_only: bool| {
            let req = CallToolRequestParams::new("workspace").with_arguments(
                serde_json::from_value(serde_json::json!({
                    "action": "activate",
                    "path": std::fs::canonicalize(root).unwrap().to_string_lossy(),
                    "read_only": read_only,
                }))
                .unwrap(),
            );
            server.call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
        };

        let armed = activate(first.path(), true).await.unwrap();
        assert_ne!(armed.is_error, Some(true), "precondition");
        let moved = activate(second.path(), false).await.unwrap();
        assert_ne!(
            moved.is_error,
            Some(true),
            "activating another root must not be refused by the first root's read-only \
             state; got: {:?}",
            moved
                .content
                .iter()
                .find_map(|c| c.as_text().map(|t| t.text.clone()))
        );
    }
    async fn dispatch_tool(
        server: &CodeScoutServer,
        name: &str,
        args: serde_json::Value,
    ) -> CallToolResult {
        let req = CallToolRequestParams::new(name.to_string())
            .with_arguments(serde_json::from_value(args).unwrap());
        server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap()
    }

    fn result_text(r: &CallToolResult) -> String {
        r.content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.clone()))
            .unwrap_or_default()
    }

    include!("server/workspace_pin_tests.rs");

    /// docs/issues/archive/2026-09-28-a-pinned-write-lifts-a-read-only-activation-for-every-caller.md
    /// (mechanism B, probe rows 5, 7 and 8).
    ///
    /// A `workspace=` pin is documented as per-call, but a pinned WRITE ran
    /// `ensure_resident(root, Some(false))`, which set `read_only = false` on the registry
    /// entry every caller shares. So one pinned write silently lifted a read-only
    /// activation that another caller made on purpose (a scouting subagent, say), for
    /// everyone, and the lift persisted.
    ///
    /// The order is what makes each half falsifiable, and the assertion that fails on the
    /// unfixed code is the LAST one:
    ///
    /// * the CONTROL unpinned write is refused first (row 8), so the guard is demonstrably
    ///   armed and a later "still refused" is not vacuous;
    /// * the PINNED write must SUCCEED (row 5). Refusing it would "fix" the leak by making
    ///   the pin useless, and it is the behaviour the controller in the 2026-09-28 incident
    ///   depends on: its writes must not be blocked by a subagent's guard;
    /// * the UNPINNED write afterwards must be refused AGAIN (row 7 flips from ok to
    ///   refused). That is the whole defect: the guard survives another caller's pinned
    ///   write. A gate gutted to allow everything would satisfy the second bullet and fail
    ///   the first and third, so only the triple discriminates.
    ///
    /// `memory` for the writes, for the lean-lane reason given on
    /// `a_read_only_activation_refuses_an_unpinned_write_end_to_end`.
    #[tokio::test]
    async fn a_pinned_write_does_not_lift_an_explicit_read_only_for_unpinned_callers() {
        let (_home, server) = make_server().await;
        let browsed = tempdir().unwrap();
        std::fs::create_dir_all(browsed.path().join(".codescout")).unwrap();
        let root = std::fs::canonicalize(browsed.path()).unwrap();
        let pin = root.to_string_lossy().to_string();
        let write = |topic: &str, pinned: bool| {
            let mut a = serde_json::json!({
                "action": "write", "topic": topic, "content": "probe"
            });
            if pinned {
                a["workspace"] = serde_json::json!(pin);
            }
            a
        };

        let armed = dispatch_tool(
            &server,
            "workspace",
            serde_json::json!({ "action": "activate", "path": pin, "read_only": true }),
        )
        .await;
        assert_ne!(
            armed.is_error,
            Some(true),
            "precondition: {}",
            result_text(&armed)
        );

        let control = dispatch_tool(&server, "memory", write("pin-control", false)).await;
        assert_eq!(
            control.is_error,
            Some(true),
            "control: an unpinned write must be refused while explicitly read-only; got: {}",
            result_text(&control)
        );

        let pinned = dispatch_tool(&server, "memory", write("pin-write", true)).await;
        assert_ne!(
            pinned.is_error,
            Some(true),
            "a pinned write is the caller's consent for THAT call and must still succeed; got: {}",
            result_text(&pinned)
        );

        let after = dispatch_tool(&server, "memory", write("pin-after", false)).await;
        assert_eq!(
            after.is_error,
            Some(true),
            "a pin is per-call: the pinned write above must not have lifted the read-only \
             activation for an UNPINNED caller. Got: {}",
            result_text(&after)
        );
    }

    /// The other enforcement site. `approve_write` reads `security_config_for` itself and
    /// refuses when `file_write_enabled` is false, separately from the server's gate, so a
    /// fix that scoped consent only in the gate would leave a pinned `approve_write` refused
    /// under a read-only guard — or, done the other way, would lift it. It must behave
    /// exactly like any other pinned write: succeed for that call, lift nothing.
    #[tokio::test]
    async fn a_pinned_approve_write_under_read_only_lifts_nothing_for_unpinned_callers() {
        let (_home, server) = make_server().await;
        let browsed = tempdir().unwrap();
        std::fs::create_dir_all(browsed.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(browsed.path().join("notes")).unwrap();
        let root = std::fs::canonicalize(browsed.path()).unwrap();
        let pin = root.to_string_lossy().to_string();

        let armed = dispatch_tool(
            &server,
            "workspace",
            serde_json::json!({ "action": "activate", "path": pin, "read_only": true }),
        )
        .await;
        assert_ne!(
            armed.is_error,
            Some(true),
            "precondition: {}",
            result_text(&armed)
        );

        let approved = dispatch_tool(
            &server,
            "approve_write",
            serde_json::json!({ "path": "notes", "workspace": pin }),
        )
        .await;
        // NOT `is_error`: `approve_write` refuses through a `RecoverableError`, which comes back
        // with `is_error == false` so sibling calls survive. Asserting `is_error != Some(true)`
        // is therefore satisfied by the very refusal this test exists to catch — it survived
        // the mutation that puts `approve_write` back on the plain config. The refusal's own
        // text is the discriminator.
        let approved_text = result_text(&approved);
        assert!(
            !approved_text.contains("file writes are disabled"),
            "a pinned approve_write is a pinned write and must succeed for that call; got: \
             {approved_text}"
        );

        let after = dispatch_tool(
            &server,
            "memory",
            serde_json::json!({ "action": "write", "topic": "approve-after", "content": "probe" }),
        )
        .await;
        assert_eq!(
            after.is_error,
            Some(true),
            "the pinned approve_write must not have lifted the read-only activation; got: {}",
            result_text(&after)
        );
    }
    /// An approved write root cannot widen a write past a read-only guard, because the gate
    /// refuses BEFORE any root is consulted. This is the claim that keeps `approve_write`'s
    /// per-project, session-shared `session_write_roots` list from being a way around a
    /// read-only activation: a pinned caller may record an approval (a pin is consent for its
    /// own call), and an unpinned caller writing into that directory afterwards is still
    /// refused by `check_tool_access`, which never reaches `validate_write_path`.
    ///
    /// The approved directory is OUTSIDE the project root on purpose. A directory inside it
    /// needs no approval, so an in-root write would be refused (or allowed) for reasons that
    /// have nothing to do with the approved-roots list, and the test could not tell the
    /// difference.
    #[tokio::test]
    async fn an_approved_root_cannot_widen_a_write_past_a_read_only_guard() {
        let (_home, server) = make_server().await;
        let browsed = tempdir().unwrap();
        let outside = tempdir().unwrap();
        std::fs::create_dir_all(browsed.path().join(".codescout")).unwrap();
        let root = std::fs::canonicalize(browsed.path()).unwrap();
        let outside_dir = std::fs::canonicalize(outside.path()).unwrap();
        let pin = root.to_string_lossy().to_string();

        let armed = dispatch_tool(
            &server,
            "workspace",
            serde_json::json!({ "action": "activate", "path": pin, "read_only": true }),
        )
        .await;
        assert_ne!(
            armed.is_error,
            Some(true),
            "precondition: {}",
            result_text(&armed)
        );

        let approved = dispatch_tool(
            &server,
            "approve_write",
            serde_json::json!({ "path": outside_dir.to_string_lossy(), "workspace": pin }),
        )
        .await;
        let approved_text = result_text(&approved);
        assert!(
            !approved_text.contains("file writes are disabled"),
            "precondition: the pinned approval must have been RECORDED, or the assertion below \
             proves nothing about the roots list; got: {approved_text}"
        );

        let target = outside_dir.join("widened.txt");
        let write = dispatch_tool(
            &server,
            "create_file",
            serde_json::json!({ "path": target.to_string_lossy(), "content": "x" }),
        )
        .await;
        assert_eq!(
            write.is_error,
            Some(true),
            "the read-only guard must refuse this write even though its directory was approved; \
             got: {}",
            result_text(&write)
        );
        assert!(
            result_text(&write).contains("File writes are disabled"),
            "and it must be the GATE that refused, not a later stage; got: {}",
            result_text(&write)
        );
        assert!(!target.exists(), "nothing may have been written");
    }

    #[tokio::test]
    async fn artifact_find_honors_workspace_pin() {
        // BUG (docs/issues/archive/2026-07-17-artifact-find-ignores-workspace-pin.md): the
        // librarian adapter derived current_project from the session-default
        // active_project() and ignored ctx.workspace_override, so doc(find)
        // pinned to a foreign workspace silently returned the SESSION project's
        // rows (fails silent-wrong). A pinned find must scope to the pinned
        // workspace, not the default.
        let dir_a = tempdir().unwrap();
        let (_dir_b, server) = make_server().await; // default (session) workspace B
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

        // Seed ONE tracker in the session-default workspace B via an UNPINNED
        // create — unaffected by the bug, so the fixture is stable regardless of
        // the fix.
        let create = CallToolRequestParams::new("doc").with_arguments(
            serde_json::from_value(serde_json::json!({
                "action": "create",
                "kind": "tracker",
                "title": "B-only tracker",
                "rel_path": "docs/trackers/b-only.md",
                "body": "seed",
            }))
            .unwrap(),
        );
        let created = server
            .call_tool_inner(
                create,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        assert_ne!(
            created.is_error,
            Some(true),
            "seed create in the default workspace B must succeed"
        );

        // Find pinned to A (which has NO rows). It must scope to A and return
        // zero rows — NOT fall back to B and hand back B's tracker.
        let find_a = CallToolRequestParams::new("doc").with_arguments(
            serde_json::from_value(serde_json::json!({
                "action": "find",
                "kind": "tracker",
                "workspace": root_a.to_string_lossy(),
            }))
            .unwrap(),
        );
        let res_a = server
            .call_tool_inner(
                find_a,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        let text_a = res_a
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("")
            .to_string();
        let body_a: serde_json::Value = serde_json::from_str(&text_a).unwrap();
        assert_eq!(
            body_a["count"].as_u64(),
            Some(0),
            "find pinned to workspace A (no rows) must return zero, not B's rows; got: {text_a}"
        );

        // Sanity: the UNPINNED find still sees B's tracker (default preserved).
        let find_default = CallToolRequestParams::new("doc").with_arguments(
            serde_json::from_value(serde_json::json!({
                "action": "find",
                "kind": "tracker",
            }))
            .unwrap(),
        );
        let res_d = server
            .call_tool_inner(
                find_default,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        let text_d = res_d
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("")
            .to_string();
        let body_d: serde_json::Value = serde_json::from_str(&text_d).unwrap();
        assert_eq!(
            body_d["count"].as_u64(),
            Some(1),
            "unpinned find must still see the session-default workspace B's tracker; got: {text_d}"
        );
    }

    #[tokio::test]
    async fn artifact_create_honors_workspace_pin() {
        // Whole-family pin (docs/issues/archive/2026-07-17-artifact-find-ignores-workspace-pin.md):
        // resolving the pin in the adapter's call() covers writes too — a pinned
        // doc(create) must land in the PINNED workspace, not the default.
        let dir_a = tempdir().unwrap();
        let (dir_b, server) = make_server().await; // default (session) workspace B
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

        let create = CallToolRequestParams::new("doc").with_arguments(
            serde_json::from_value(serde_json::json!({
                "action": "create",
                "kind": "tracker",
                "title": "A tracker",
                "rel_path": "docs/trackers/a.md",
                "body": "seed",
                "workspace": root_a.to_string_lossy(),
            }))
            .unwrap(),
        );
        let res = server
            .call_tool_inner(
                create,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();
        let text = res
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("")
            .to_string();
        assert_ne!(
            res.is_error,
            Some(true),
            "create pinned to a never-activated workspace must succeed; got: {text}"
        );
        assert!(
            dir_a.path().join("docs/trackers/a.md").exists(),
            "artifact must be created in the PINNED workspace A"
        );
        assert!(
            !dir_b.path().join("docs/trackers/a.md").exists(),
            "artifact must NOT be created in the session-default workspace B"
        );
    }

    /// The `Substitutable` half of `## Project Status` rides the first eligible response.
    ///
    /// These segments used to live in `server_instructions`, where the 2048-char ceiling
    /// dropped them first — on a Kotlin project with custom instructions, several never
    /// arrived at all. The response channel has no ceiling, so they arrive whole.
    #[tokio::test]
    async fn the_status_block_rides_the_first_eligible_response_then_stays_quiet() {
        let (_dir, server) = make_server().await;
        let payload = || CallToolResult::success(vec![Content::text("{}")]);
        let joined = |r: &CallToolResult| -> String {
            r.content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .collect::<Vec<_>>()
                .join("\n")
        };

        let first = server.post_process(payload(), "read_file", None).await;
        let text = joined(&first);
        assert!(
            text.contains("## Project Status (details)"),
            "the first eligible response must carry the substitutable block, got:\n{text}"
        );
        assert!(
            text.contains("Semantic index:"),
            "and it must carry the segments themselves, not just a heading:\n{text}"
        );

        // Its own heading, deliberately not a second `## Project Status`: the persistent
        // half is fixed at activation while this one is re-rendered per emission, so two
        // blocks under one title would read as a contradiction the moment they disagree.
        assert!(
            !text.contains("**Active project:**"),
            "anchors stay in the persistent channel; duplicating them here spends the \
             budget the split exists to free:\n{text}"
        );

        for tool_name in ["read_file", "tree", "symbols", "grep"] {
            let again = server.post_process(payload(), tool_name, None).await;
            assert!(
                !joined(&again).contains("## Project Status (details)"),
                "tool '{tool_name}' must not re-emit it inside one activation window"
            );
        }
    }

    /// **Compaction re-arms it, and the re-armed block rides the compaction call's own
    /// response.** This is the test the whole carrier decision turns on.
    ///
    /// The block is conversation content, which is exactly what `/compact` discards —
    /// unlike `server_instructions`, which rides the system prompt and is re-sent on every
    /// request. Without this re-arm, one compaction removes the block for the rest of the
    /// session and nothing brings it back: strictly worse than the channel it moved off.
    /// `guide_hints_emitted` re-arms on the same signal for the same reason
    /// (`post_compact_rearms_guide_hints`); this makes the two agree.
    ///
    /// The re-delivery is IMMEDIATE, not deferred to the next call, and that falls out of
    /// where the reset sits: `call_tool_inner` resets the flag just before invoking
    /// `post_process` on that same call, so the `workspace(post_compact=true)` response is
    /// itself the first eligible response of the new window. Same ordering the
    /// `path_note_emitted_since_activation` comment describes for `activate` — where it was
    /// a bug to reset later, here it is exactly what you want: the agent that just told the
    /// server it compacted gets the block back in the reply.
    #[tokio::test]
    async fn a_compaction_rearms_the_status_block() {
        let (_dir, server) = make_server().await;
        let payload = || CallToolResult::success(vec![Content::text("{}")]);
        let has_block = |r: &CallToolResult| -> bool {
            r.content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .any(|t| t.contains("## Project Status (details)"))
        };

        assert!(has_block(
            &server.post_process(payload(), "read_file", None).await
        ));
        assert!(!has_block(
            &server.post_process(payload(), "read_file", None).await
        ));

        // The compaction signal, sent the way the companion hook sends it: `post_compact`
        // with no `action`, which infers `action="status"`. A reset keyed on a MISSING
        // action would never fire on this, the common call.
        let req = CallToolRequestParams::new("workspace").with_arguments(
            serde_json::from_value(serde_json::json!({"post_compact": true})).unwrap(),
        );
        let compaction_response = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();

        assert!(
            has_block(&compaction_response),
            "post_compact must re-arm the block AND carry it in its own response — \
             compaction summarized it out of context and nothing else re-delivers it"
        );
        assert!(
            !has_block(&server.post_process(payload(), "read_file", None).await),
            "and the gate is then consumed again, so the block does not repeat on every \
             call for the rest of the window"
        );
    }

    /// Both shapes of the compaction signal re-arm it.
    ///
    /// Written from an observed surviving mutation, not from a coverage argument. Adding
    /// `action.is_none()` to the reset condition — the exact trap the code comment warns
    /// about — left `a_compaction_rearms_the_status_block` green, because that test's
    /// fixture sends `post_compact` with no action and the extra clause is invisible to it.
    /// A comment describing a hazard is not a test for it.
    ///
    /// Both shapes are real: the companion hook sends `{post_compact: true}` bare, and
    /// `post_compact_rearms_guide_hints` — the sibling this mechanism is modelled on —
    /// sends `{action: "status", post_compact: true}`. The tool accepts either, inferring
    /// `action="status"` when absent, so a reset that handles only one silently drops the
    /// re-arm for half of its callers.
    #[tokio::test]
    async fn both_shapes_of_the_compaction_signal_rearm_the_status_block() {
        let has_block = |r: &CallToolResult| -> bool {
            r.content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .any(|t| t.contains("## Project Status (details)"))
        };

        for args in [
            serde_json::json!({"post_compact": true}),
            serde_json::json!({"action": "status", "post_compact": true}),
        ] {
            let (_dir, server) = make_server().await;
            let payload = || CallToolResult::success(vec![Content::text("{}")]);

            // Consume the gate.
            let _ = server.post_process(payload(), "read_file", None).await;
            assert!(!has_block(
                &server.post_process(payload(), "read_file", None).await
            ));

            let req = CallToolRequestParams::new("workspace")
                .with_arguments(serde_json::from_value(args.clone()).unwrap());
            let response = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap();

            assert!(
                has_block(&response),
                "compaction signalled as {args} must re-arm the status block"
            );
        }
    }

    /// `run_command` returns before the gate is consulted, so raw shell output stays
    /// verbatim — and, critically, the gate is NOT consumed. A `run_command` first call
    /// must not cost the session its one status block; the next eligible tool gets it.
    #[tokio::test]
    async fn run_command_neither_carries_the_status_block_nor_consumes_the_gate() {
        let (_dir, server) = make_server().await;
        let payload = || CallToolResult::success(vec![Content::text("{}")]);
        let has_block = |r: &CallToolResult| -> bool {
            r.content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .any(|t| t.contains("## Project Status (details)"))
        };

        assert!(
            !has_block(&server.post_process(payload(), "run_command", None).await),
            "raw shell output must stay verbatim"
        );
        assert!(
            has_block(&server.post_process(payload(), "read_file", None).await),
            "and the gate must survive it — otherwise an agent whose first call is \
             run_command silently loses the block for the whole session"
        );
    }

    #[tokio::test]
    async fn responses_emit_paths_relative_annotation_once_per_activation() {
        // Novelty-gated annotation (replaces the U-23 "every-call" cadence):
        // post_process emits `[codescout] paths are relative to <root>` only on
        // the FIRST eligible response since server start or the last
        // `activate_project`. Subsequent eligible responses skip the
        // annotation — the agent already carries the signal via the
        // `Active project` line in `build_server_instructions`, which
        // compaction preserves in the system-prompt slot.
        let (_dir, server) = make_server().await;
        // Build the payload from the server's *own* project-root form — the exact
        // string post_process strips against. On Windows the agent canonicalizes to
        // an extended-length path that differs from dir.path()'s plain/8.3 form, so
        // using dir.path() here would never match the strip prefix and the
        // annotation would never fire.
        // to_forward_slash, NOT .display() — post_process builds its strip prefix
        // with to_forward_slash, so on Windows a .display() form would never match
        // the string the code under test actually produces.
        let root = to_forward_slash(
            &server
                .agent
                .project_root()
                .await
                .expect("server has an active project root"),
        );
        let trimmed_root = root.trim_end_matches('/');

        let make_payload = || {
            CallToolResult::success(vec![Content::text(format!(
                r#"{{"file":"{root}/src/main.rs","line":1}}"#
            ))])
        };

        // First eligible response — annotation MUST appear.
        let first = server.post_process(make_payload(), "read_file", None).await;
        let joined: String = first
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            joined.contains(&format!("[codescout] paths are relative to {trimmed_root}")),
            "first eligible response must carry the annotation, got:\n{joined}"
        );

        // Subsequent eligible responses across multiple tool names — annotation
        // MUST NOT re-appear within the same activation window.
        for tool_name in ["read_file", "tree", "symbols", "librarian", "grep"] {
            let processed = server.post_process(make_payload(), tool_name, None).await;
            let joined: String = processed
                .content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(
                !joined.contains("[codescout] paths are relative to"),
                "tool '{tool_name}' must not re-emit the annotation within the same activation window, got:\n{joined}"
            );
        }

        // Negative case: run_command is exempt from stripping, so the
        // annotation must NOT be appended even when its payload happens to
        // contain the project root. Independent of the novelty gate — the
        // run_command branch in post_process returns immediately, before the
        // gate or the banner are ever consulted.
        let processed = server
            .post_process(make_payload(), "run_command", None)
            .await;
        let joined: String = processed
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !joined.contains("[codescout] paths are relative to"),
            "run_command must not get the annotation (its raw stdout is left unstripped), got:\n{joined}"
        );

        // Activation reset: flipping the gate manually (as `call_tool_inner` does,
        // right before its own `post_process` call, for a `workspace(activate)`
        // request) must restore single-shot emission.
        server
            .path_note_emitted_since_activation
            .store(false, std::sync::atomic::Ordering::Relaxed);
        let after_reset = server.post_process(make_payload(), "read_file", None).await;
        let joined: String = after_reset
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            joined.contains(&format!("[codescout] paths are relative to {trimmed_root}")),
            "post-activation reset: next eligible response must re-emit the annotation, got:\n{joined}"
        );
    }

    /// A project root whose own name holds a backslash is an ordinary Linux directory. The banner
    /// names the root as it is on disk: `aw/proj` is a different path (857d783e8b548294).
    #[cfg(unix)]
    #[tokio::test]
    async fn the_banner_names_a_root_whose_name_holds_a_backslash_as_it_is_on_disk() {
        let (_dir, server) = make_server_in_root(None, Some("aw\\proj")).await;
        let root = server
            .agent
            .project_root()
            .await
            .expect("server has an active project root");
        assert!(
            root.to_string_lossy().ends_with("aw\\proj"),
            "the fixture root must hold a backslash: {root:?}"
        );

        let first = server
            .post_process(
                CallToolResult::success(vec![Content::text("{}")]),
                "read_file",
                None,
            )
            .await;
        let joined: String = first
            .content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");
        let banner = format!("[codescout] paths are relative to {}", root.display());
        assert!(
            joined.contains(&banner),
            "the banner must name the real root.\nwant: {banner}\ngot:\n{joined}"
        );
    }

    #[tokio::test]
    async fn activation_and_the_next_two_calls_carry_the_banner_exactly_once() {
        // Regression (fix round 1 on the field-aware-path-strip Task 3 review):
        // the novelty gate used to get reset AFTER call_tool_inner returned, in
        // call_tool's `is_activate` branch — which runs after THIS SAME activate
        // response had already been through call_tool_inner's own post_process
        // call. That let the activate response consume the gate via
        // post_process, then the later reset re-armed it in the same breath, so
        // the very next ordinary response fired the banner again — two banners
        // per activation. Fixed by resetting the gate inside call_tool_inner,
        // right before ITS OWN post_process call, whenever the call itself is
        // a `workspace(activate)` request (matched on request shape only,
        // regardless of outcome). This test goes through
        // call_tool_inner (not post_process directly, unlike the test above) so
        // it actually exercises that ordering.
        let (dir, server) = make_server().await;

        let activate_req = CallToolRequestParams::new("workspace").with_arguments(
            serde_json::from_value(serde_json::json!({
                "action": "activate",
                "path": dir.path().to_string_lossy(),
            }))
            .unwrap(),
        );
        let activate_result = server
            .call_tool_inner(
                activate_req,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();

        let tree_req_1 = CallToolRequestParams::new("tree")
            .with_arguments(serde_json::from_value(serde_json::json!({"path": "."})).unwrap());
        let tree_result_1 = server
            .call_tool_inner(
                tree_req_1,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();

        let tree_req_2 = CallToolRequestParams::new("tree")
            .with_arguments(serde_json::from_value(serde_json::json!({"path": "."})).unwrap());
        let tree_result_2 = server
            .call_tool_inner(
                tree_req_2,
                None,
                None,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
            .unwrap();

        let banner = "[codescout] paths are relative to";
        let carries_banner = |r: &CallToolResult| {
            r.content
                .iter()
                .any(|c| c.as_text().is_some_and(|t| t.text.contains(banner)))
        };
        let flags = [
            carries_banner(&activate_result),
            carries_banner(&tree_result_1),
            carries_banner(&tree_result_2),
        ];

        assert_eq!(
            flags.iter().filter(|f| **f).count(),
            1,
            "exactly one of the activate response and the next two ordinary \
             responses must carry the banner; activate={}, tree_1={}, tree_2={}",
            flags[0],
            flags[1],
            flags[2],
        );
    }

    #[tokio::test]
    async fn compaction_rearms_the_path_relative_banner() {
        // The banner lives in the CONVERSATION, and `/compact` is exactly what
        // discards it. Its novelty gate used to be re-armed only by
        // `workspace(activate)` — while the sibling
        // `status_block_emitted_since_activation` gate, reset one clause later in this
        // same function, already re-armed on `post_compact` too. Two gates of identical
        // shape, adjacent in one function, disagreed; only one was right. The
        // consequence: after a compaction every later response carried project-relative
        // paths with nothing in context saying they were relative, and an agent
        // resolving one against its own cwd resolves against the wrong base.
        //
        // Reproduced live before fixing: in the 2026-08-26 session the post-compact
        // `workspace(post_compact=true)` response and every call after it went
        // bannerless until an `/mcp` restart re-constructed the server.
        // docs/issues/archive/2026-08-21-path-relative-banner-not-rearmed-after-compaction.md
        let banner = "[codescout] paths are relative to";
        let carries = |r: &CallToolResult| {
            r.content
                .iter()
                .any(|c| c.as_text().is_some_and(|t| t.text.contains(banner)))
        };

        // Both shapes, for the reason `both_shapes_of_the_compaction_signal_rearm_the_
        // status_block` documents: the companion hook sends `{post_compact: true}`
        // bare, the guide-hint sibling sends `{action: "status", post_compact: true}`,
        // and a reset handling only one silently drops half its callers. The two gates
        // now share a single `if`, which makes looping look redundant with that test —
        // it is not. "Covered by construction" is exactly the argument a mutation
        // defeats, and that test was itself written from a surviving one.
        for args in [
            serde_json::json!({"post_compact": true}),
            serde_json::json!({"action": "status", "post_compact": true}),
        ] {
            let (dir, server) = make_server().await;
            let tree = || {
                CallToolRequestParams::new("tree").with_arguments(
                    serde_json::from_value(serde_json::json!({"path": "."})).unwrap(),
                )
            };
            let token = tokio_util::sync::CancellationToken::new;

            // Spend the activation window the way a real session does.
            server
                .call_tool_inner(
                    CallToolRequestParams::new("workspace").with_arguments(
                        serde_json::from_value(serde_json::json!({
                            "action": "activate",
                            "path": dir.path().to_string_lossy(),
                        }))
                        .unwrap(),
                    ),
                    None,
                    None,
                    token(),
                )
                .await
                .unwrap();

            let before = server
                .call_tool_inner(tree(), None, None, token())
                .await
                .unwrap();
            assert!(
                !carries(&before),
                "precondition ({args}): the activation window must already be spent, so \
                 a plain call carries no banner"
            );

            // `/compact` happened; the agent reports it.
            let post_compact = server
                .call_tool_inner(
                    CallToolRequestParams::new("workspace")
                        .with_arguments(serde_json::from_value(args.clone()).unwrap()),
                    None,
                    None,
                    token(),
                )
                .await
                .unwrap();

            let after_1 = server
                .call_tool_inner(tree(), None, None, token())
                .await
                .unwrap();
            let after_2 = server
                .call_tool_inner(tree(), None, None, token())
                .await
                .unwrap();

            // Asserted as a count, not against one particular response: the contract is
            // "compaction brings the fact back, once", not "it rides on the
            // post_compact reply". Without the fix this is 0; a double-arming bug of the
            // kind `activation_and_the_next_two_calls_carry_the_banner_exactly_once`
            // guards would make it 2.
            let flags = [carries(&post_compact), carries(&after_1), carries(&after_2)];
            assert_eq!(
                flags.iter().filter(|f| **f).count(),
                1,
                "compaction signalled as {args} must re-arm the path-relative banner \
                 exactly once; post_compact={}, next={}, next2={}",
                flags[0],
                flags[1],
                flags[2],
            );
        }
    }

    #[tokio::test]
    async fn run_command_output_keeps_absolute_project_paths() {
        // Regression: docs/issues/archive/2026-05-21-run-command-strips-project-root-from-path-literals.md
        // run_command stdout is raw shell output; an absolute path literal under
        // the project root (e.g. from readlink/realpath) must be returned
        // verbatim, not silently rewritten to a relative-looking string.
        let (dir, server) = make_server().await;
        // Spell the path in the form the executing shell survives. Commands run
        // through a POSIX shell on both platforms (Git Bash on Windows), where
        // `\` is an escape character — a native `C:\a\b` literal would reach
        // `echo` as `C:ab` and this test would be asserting on shell escaping
        // rather than on the regression it guards, which is codescout rewriting
        // absolute path literals in stdout. Separator style is irrelevant to that.
        let abs =
            crate::platform::shell_path_str(&dir.path().join("some").join("nested").join("path"));

        let req = CallToolRequestParams::new("run_command").with_arguments(
            serde_json::from_value(serde_json::json!({
                "command": format!("echo {abs}"),
            }))
            .unwrap(),
        );
        let result = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();

        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("");

        // Parse the JSON response and inspect `stdout` directly — this avoids
        // matching against JSON-escaped backslashes that the serialized `text`
        // contains on Windows (`C:\\Users` in JSON is two chars per `\`).
        let parsed: serde_json::Value =
            serde_json::from_str(text).expect("run_command result should be JSON");
        let stdout = parsed["stdout"]
            .as_str()
            .expect("run_command result should expose `stdout` as a string");

        assert!(
            stdout.contains(&abs),
            "run_command stdout must keep the absolute project path verbatim.\n  expected substring: {abs}\n  actual stdout: {stdout}"
        );
    }

    #[tokio::test]
    async fn edit_failure_hint_reproduces_the_files_real_bytes() {
        // The "Nearest content" hint (src/tools/edit_file/mod.rs:196) embeds RAW
        // file bytes. Before this change it returned through the same strip as
        // read_file, so a path literal was rewritten identically in both and the
        // mismatch could not be falsified from inside the session.
        let (dir, server) = make_server().await;
        let root_fwd = to_forward_slash(dir.path());
        let literal = format!("REPO = \"{root_fwd}/.worktrees/single-stage\"");
        // A leading anchor line is required: `nearest_window_hint` only surfaces
        // a window when at least one of its lines matches `old_string` exactly
        // (after trimming) — a probe file of just the `literal` line scores zero
        // against a deliberately-mismatched `old_string` and yields no window at
        // all, which would make this test unable to observe the hint's bytes
        // regardless of stripping.
        std::fs::write(dir.path().join("probe.txt"), format!("MARKER\n{literal}\n")).unwrap();

        let req = CallToolRequestParams::new("edit_file").with_arguments(
            serde_json::from_value(serde_json::json!({
                "path": "probe.txt",
                "old_string": "MARKER\nREPO = \".worktrees/single-stage\"",
                "new_string": "x",
            }))
            .unwrap(),
        );
        let result = server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();
        let text = result
            .content
            .iter()
            .find_map(|c| c.as_text().map(|t| t.text.as_str()))
            .unwrap_or("");

        // Parse the JSON response and inspect `error` directly, the same way
        // `run_command_output_keeps_absolute_project_paths` does — a raw
        // substring check against `text` would compare `literal`'s bare `"`
        // bytes against the `\"` two-byte escape `route_tool_error`'s
        // `to_string_pretty` produces for the same quote inside a JSON string,
        // which never matches regardless of whether stripping happened.
        let parsed: serde_json::Value =
            serde_json::from_str(text).expect("edit_file failure should be JSON");
        let error_msg = parsed["error"].as_str().unwrap_or("");

        assert!(
            error_msg.contains(&literal),
            "the failure must quote the file's REAL bytes so the caller can see \
             why the match failed; got: {error_msg}"
        );
    }

    #[tokio::test]
    async fn call_tool_cancellation_kills_long_running_run_command() {
        // Regression for the "codescout disconnects after Escape on long
        // run_command" bug.
        //
        // When the per-request CancellationToken fires, the tool future is
        // dropped (killing the child via kill_on_drop + PgidKillGuard) and
        // call_tool_inner parks on pending() — no response is ever sent.
        // Sending a response for a cancelled request causes Claude Code to
        // close the MCP stdio connection (confirmed 2026-04-16).
        //
        // This test verifies the child-reaping half: run `sleep 5 && touch
        // <marker>` with timeout_secs=30, cancel after 200ms, confirm the
        // marker is never created (sleep was killed before reaching touch).
        // We abort the task after checking since it parks permanently.
        let (dir, server) = make_server().await;
        let marker = dir.path().join("cancel-test-marker");
        let marker_str = marker.to_string_lossy().to_string();

        let req = CallToolRequestParams::new("run_command").with_arguments(
            serde_json::from_value(serde_json::json!({
                "command": format!("sleep 5 && touch '{}'", marker_str),
                "timeout_secs": 30u64,
            }))
            .unwrap(),
        );

        let ct = tokio_util::sync::CancellationToken::new();
        let server_clone = server.clone();
        let ct_clone = ct.clone();
        let handle = tokio::spawn(async move {
            server_clone
                .call_tool_inner(req, None, None, ct_clone)
                .await
        });

        // Let the shell child actually start before cancelling.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        ct.cancel();

        // Give kill_on_drop + PgidKillGuard time to reap the child, then
        // abort the handler task (it parks on pending() by design — no
        // response is sent for cancelled requests).
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        handle.abort();

        // Wait past the original sleep window. If the child survived the
        // cancel, touch would have run and the marker would exist by now.
        tokio::time::sleep(std::time::Duration::from_secs(6)).await;
        assert!(
            !marker.exists(),
            "marker file {marker:?} exists — sleep child was NOT killed by cancel"
        );
    }

    #[tokio::test]
    async fn list_tools_hides_lsp_tools_when_no_lsp() {
        use crate::tools::{Availability, ToolCapabilities};

        // Verify Availability filtering logic directly — no LSP config in the
        // temp project, so has_lsp should be false and LSP tools should be hidden.
        let caps_no_lsp = ToolCapabilities {
            has_lsp: false,
            has_embeddings: true,
            has_git_remote: false,
            has_libraries: false,
            shell_enabled: true,
            doc_over_mcp: true,
        };
        let caps_with_lsp = ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: false,
            has_libraries: false,
            shell_enabled: true,
            doc_over_mcp: true,
        };

        assert!(
            !Availability::RequiresLsp.is_available(&caps_no_lsp),
            "RequiresLsp should not be available when has_lsp=false"
        );
        assert!(
            Availability::RequiresLsp.is_available(&caps_with_lsp),
            "RequiresLsp should be available when has_lsp=true"
        );

        // Verify server-level filtering: build a server and check that the tool
        // names returned by current_capabilities + filter match expectations.
        let (_dir, server) = make_server().await;
        let caps = server.current_capabilities().await;

        // In a fresh temp dir with no languages configured, has_lsp should be false.
        // LSP tools (symbol_at, references) must be hidden.
        if !caps.has_lsp {
            let visible: Vec<&str> = server
                .tools
                .iter()
                .filter(|t| t.availability(&caps).is_available(&caps))
                .map(|t| t.name())
                .collect();
            for lsp_tool in &["symbol_at", "references"] {
                assert!(
                    !visible.contains(lsp_tool),
                    "LSP tool '{}' should be hidden when has_lsp=false",
                    lsp_tool
                );
            }
            // Non-LSP tools must still be visible.
            for always_tool in &["read_file", "tree", "memory", "workspace"] {
                assert!(
                    visible.contains(always_tool),
                    "Always-available tool '{}' should remain visible",
                    always_tool
                );
            }
        }
    }

    /// Regression: `library` is the only surface on which a library can be registered
    /// (`register` is one of its actions), and its `availability` gated on `has_libraries`,
    /// which `current_capabilities` computes as *"at least one library is already registered"*.
    /// The tool that establishes the precondition was hidden by that precondition.
    ///
    /// Measured 2026-09-01 before the fix, in a fresh git repo with no registered libraries:
    /// **15** tools advertised and `library` absent — while `library(action="register", path=…)`
    /// dispatched normally and returned `Registered library 'codescout' (rust)`. Discovery and
    /// dispatch disagreed, and discovery is the only surface an agent can read.
    ///
    /// **The load-bearing fixture detail is `has_libraries: false`.** Flip it to `true` and
    /// this test passes against the *unfixed* code, because `true` is exactly the state the old
    /// gate admitted. The assertion discriminates in one direction only, so the `false` is what
    /// makes it a test rather than a restatement.
    #[tokio::test]
    async fn library_is_advertised_when_no_library_is_registered_yet() {
        use crate::tools::ToolCapabilities;

        let caps = ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            // Load-bearing: the state the old gate hid `library` in. See doc comment.
            has_libraries: false,
            shell_enabled: true,
            doc_over_mcp: true,
        };

        let (_dir, server) = make_server().await;
        let visible: Vec<&str> = server
            .tools
            .iter()
            .filter(|t| t.availability(&caps).is_available(&caps))
            .map(|t| t.name())
            .collect();

        assert!(
            visible.contains(&"library"),
            "`library` must be advertised when has_libraries=false — it is the only surface \
             that can register the first library, so gating it on one already existing hides \
             the bootstrap path in exactly the state that needs it. Visible: {visible:?}"
        );
    }

    #[tokio::test]
    async fn list_tools_shows_lsp_tools_when_has_lsp() {
        use crate::tools::ToolCapabilities;

        let caps_with_lsp = ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: false,
            has_libraries: false,
            shell_enabled: true,
            doc_over_mcp: true,
        };

        let (_dir, server) = make_server().await;
        let visible: Vec<&str> = server
            .tools
            .iter()
            .filter(|t| t.availability(&caps_with_lsp).is_available(&caps_with_lsp))
            .map(|t| t.name())
            .collect();

        for lsp_tool in &["symbol_at", "references"] {
            assert!(
                visible.contains(lsp_tool),
                "LSP tool '{}' should be visible when has_lsp=true",
                lsp_tool
            );
        }
    }

    /// The tool names `list_tools` would advertise for `server`'s CURRENT
    /// capabilities, applying the same filter `ServerHandler::list_tools` does
    /// (`src/server.rs`, `.filter(|t| t.availability(&caps).is_available(&caps))`).
    async fn advertised_tool_names(server: &CodeScoutServer) -> Vec<&str> {
        let caps = server.current_capabilities().await;
        server
            .tools
            .iter()
            .filter(|t| t.availability(&caps).is_available(&caps))
            .map(|t| t.name())
            .collect()
    }

    #[tokio::test]
    async fn run_command_hidden_when_shell_command_mode_is_disabled() {
        let (_dir, server) = make_server_with_project_toml(Some(
            "[project]\nname = \"t\"\n\n[security]\nshell_command_mode = \"disabled\"\n",
        ))
        .await;

        let caps = server.current_capabilities().await;
        assert!(
            !caps.shell_enabled,
            "shell_command_mode = \"disabled\" must clear shell_enabled"
        );

        let visible = advertised_tool_names(&server).await;
        assert!(
            !visible.contains(&"run_command"),
            "run_command must not be advertised when shell is disabled, got: {visible:?}"
        );
        // Hiding must be surgical: prove we removed one tool rather than
        // emptying the surface, which would make the assertion above vacuous.
        for still_there in &["read_file", "tree", "grep", "memory", "workspace"] {
            assert!(
                visible.contains(still_there),
                "'{still_there}' must stay advertised when only shell is disabled"
            );
        }
    }

    #[tokio::test]
    async fn run_command_advertised_when_shell_command_mode_is_warn() {
        // Pinned explicitly rather than relying on the default, so the test is
        // hermetic against a global ~/.config/codescout/config.toml that sets
        // shell_command_mode — project.toml overlays the global layer.
        let (_dir, server) = make_server_with_project_toml(Some(
            "[project]\nname = \"t\"\n\n[security]\nshell_command_mode = \"warn\"\n",
        ))
        .await;

        let caps = server.current_capabilities().await;
        assert!(caps.shell_enabled, "\"warn\" must leave shell_enabled set");
        assert!(
            advertised_tool_names(&server)
                .await
                .contains(&"run_command"),
            "run_command must be advertised under the default \"warn\" mode"
        );
    }

    /// A ledger file: the guard refuses every access to it and its hint is written as `doc(action=…)`
    /// calls. The fixture the guard's own tests use for the same refusal.
    fn write_a_ledger(root: &std::path::Path) {
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/ledger.md"),
            "---\nkind: template\nentry_prefix: F\n---\n\n## Prose\n",
        )
        .unwrap();
    }

    fn all_result_text(r: &CallToolResult) -> String {
        r.content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// docs/trackers/codescout-usage-frictions.md U-58: with `[librarian] doc_over_mcp = false` the
    /// guard's refusal still says `doc(action="get", …)`, which names a tool the agent cannot call.
    #[tokio::test]
    async fn a_refusal_that_names_doc_says_how_to_call_it_when_doc_is_not_an_mcp_tool() {
        let (dir, server) = make_server_with_project_toml(Some(
            "[project]\nname = \"t\"\n\n[librarian]\ndoc_over_mcp = false\n",
        ))
        .await;
        write_a_ledger(dir.path());
        let r = server
            .call_tool_by_name("read_file", serde_json::json!({"path": "docs/ledger.md"}))
            .await
            .expect("dispatch ok");
        let text = all_result_text(&r);
        assert!(
            text.contains("doc(action="),
            "precondition: the refusal names doc as a call: {text}"
        );
        assert!(
            text.contains("codescout call doc"),
            "a refusal that names `doc(action=` must say the door when doc is not an MCP tool: {text}"
        );
    }

    #[tokio::test]
    async fn a_refusal_that_names_doc_adds_no_door_note_when_doc_is_an_mcp_tool() {
        let (dir, server) = make_server_with_project_toml(Some(
            "[project]\nname = \"t\"\n\n[librarian]\ndoc_over_mcp = true\n",
        ))
        .await;
        write_a_ledger(dir.path());
        let r = server
            .call_tool_by_name("read_file", serde_json::json!({"path": "docs/ledger.md"}))
            .await
            .expect("dispatch ok");
        let text = all_result_text(&r);
        assert!(text.contains("doc(action="), "precondition: {text}");
        assert!(
            !text.contains("codescout call doc"),
            "no note where the tool is advertised: {text}"
        );
    }

    #[tokio::test]
    async fn a_refusal_that_does_not_name_doc_adds_no_door_note_when_doc_is_not_an_mcp_tool() {
        let (_dir, server) = make_server_with_project_toml(Some(
            "[project]\nname = \"t\"\n\n[librarian]\ndoc_over_mcp = false\n",
        ))
        .await;
        let r = server
            .call_tool_by_name(
                "read_file",
                serde_json::json!({"path": "does-not-exist.md"}),
            )
            .await
            .expect("dispatch ok");
        let text = all_result_text(&r);
        assert!(!text.contains("doc(action="), "precondition: {text}");
        assert!(!text.contains("codescout call doc"), "{text}");
    }

    /// An unrecognised mode must leave `run_command` VISIBLE.
    ///
    /// This is the interesting case, and it is why `shell_enabled` is derived as
    /// `mode != "disabled"` rather than by whitelisting the two good values.
    /// Whitelisting would turn a config typo into a silently absent tool — the
    /// one symptom that gives the caller nothing to act on. Left visible, the
    /// call instead reaches `run_command_inner`'s
    /// `unknown shell_command_mode: '<x>'` error, which names the bad value.
    #[tokio::test]
    async fn run_command_advertised_when_shell_command_mode_is_unrecognised() {
        let (_dir, server) = make_server_with_project_toml(Some(
            "[project]\nname = \"t\"\n\n[security]\nshell_command_mode = \"disabledd\"\n",
        ))
        .await;

        let caps = server.current_capabilities().await;
        assert!(
            caps.shell_enabled,
            "a typo'd mode must NOT be read as \"disabled\""
        );
        assert!(
            advertised_tool_names(&server)
                .await
                .contains(&"run_command"),
            "a typo'd mode must leave run_command visible so its call can report the bad value"
        );
    }

    /// `RunCommand` must actually be wired to the shell gate.
    ///
    /// Asserted on the variant rather than only through a filtered list: a
    /// regression that reverted `availability()` to the `Always` default would
    /// still pass the two positive tests above, since `Always` is also visible.
    #[tokio::test]
    async fn run_command_declares_the_shell_availability_gate() {
        use crate::tools::{Availability, Tool};

        let caps = crate::tools::ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            has_libraries: true,
            shell_enabled: false,
            doc_over_mcp: true,
        };
        assert!(matches!(
            crate::tools::RunCommand.availability(&caps),
            Availability::RequiresShell
        ));
    }

    #[cfg(any(
        feature = "local-embed",
        feature = "local-embed-dynamic",
        feature = "remote-embed"
    ))]
    #[tokio::test]
    async fn current_capabilities_returns_without_panic() {
        // Smoke test: current_capabilities must not panic even for a fresh project.
        let (_dir, server) = make_server().await;
        let caps = server.current_capabilities().await;
        // has_embeddings is compile-time — must be true in default feature set.
        assert!(
            caps.has_embeddings,
            "has_embeddings should be true when local-embed or remote-embed feature is active"
        );
    }

    // -------------------------------------------------------------------------
    // Resource registry tests (T7)
    // -------------------------------------------------------------------------

    #[tokio::test]
    async fn list_resources_includes_doc_and_summary() {
        let (_dir, server) = make_server().await;
        let rr = server.resources.read().await.clone();
        let uris: Vec<String> = rr.list().into_iter().map(|d| d.uri).collect();

        assert!(
            uris.iter().any(|u| u.starts_with("doc://")),
            "expected at least one doc:// URI, got: {uris:?}"
        );
        assert!(
            uris.contains(&"project://summary".to_string()),
            "expected project://summary URI, got: {uris:?}"
        );
    }

    #[tokio::test]
    async fn read_resource_roundtrips_project_summary() {
        let (_dir, server) = make_server().await;
        let rr = server.resources.read().await.clone();
        let bytes = rr.read("project://summary").await.unwrap();
        let text = match bytes {
            crate::mcp_resources::ResourceBytes::Text(t) => t,
            _ => panic!("expected text resource"),
        };
        let json: serde_json::Value =
            serde_json::from_str(&text).expect("project://summary must be valid JSON");
        for key in ["active_project", "index_status", "language", "lsp_ready"] {
            assert!(
                json.get(key).is_some(),
                "missing key '{}' in summary JSON",
                key
            );
        }
    }

    #[tokio::test]
    async fn read_resource_unknown_returns_not_found() {
        let (_dir, server) = make_server().await;
        let rr = server.resources.read().await.clone();
        let err = rr
            .read("doc://does-not-exist")
            .await
            .expect_err("reading unknown URI must fail");
        assert!(
            matches!(err, crate::mcp_resources::ResourceError::NotFound(_)),
            "expected NotFound, got: {err}"
        );
    }

    #[tokio::test]
    async fn get_info_advertises_resources_capability() {
        let (_dir, server) = make_server().await;
        let info = server.get_info();
        assert!(
            info.capabilities.resources.is_some(),
            "server must advertise resources capability"
        );
    }

    #[tokio::test]
    async fn is_write_call_classifies_plain_writes() {
        use serde_json::json;
        let (_dir, server) = make_server().await;
        assert!(server.is_write_call("edit_file", &json!({})));
        assert!(server.is_write_call("create_file", &json!({})));
        assert!(server.is_write_call("edit_code", &json!({"action": "replace"})));
        assert!(server.is_write_call("edit_code", &json!({"action": "insert"})));
        assert!(server.is_write_call("edit_code", &json!({"action": "remove"})));
        assert!(server.is_write_call("edit_code", &json!({"action": "rename"})));
        assert!(server.is_write_call("index", &json!({"action": "build"})));
        assert!(!server.is_write_call("index", &json!({"action": "status"})));
        assert!(server.is_write_call("onboarding", &json!({})));
        assert!(server.is_write_call("library", &json!({"action": "register"})));
        assert!(!server.is_write_call("library", &json!({"action": "list"})));
        assert!(!server.is_write_call("read_file", &json!({})));
        assert!(!server.is_write_call("symbols", &json!({})));
    }

    /// #56, operator ruling 2026-09-24: `run_command` DECLARES an effect (recorded in
    /// usage.db) but NEVER takes the cross-process write lock, whatever it declares. The lock
    /// is held for the whole call and waiters are refused after `write_lock_timeout_secs`
    /// (5), so a default-write lock would turn one session's foreground `cargo test`
    /// (run_command p95 43 s) into every peer's refused edits.
    ///
    /// INERT for a red on the fixing commit — `is_write` returned false before it too. It
    /// guards the other direction: someone later "fixing" the missing override by returning
    /// the declared effect, which is the natural reading of the bug file's title. That change
    /// reds here and points at the ruling.
    #[tokio::test]
    async fn run_command_never_takes_the_write_lock_whatever_it_declares() {
        use serde_json::json;
        let (_dir, server) = make_server().await;
        for input in [
            json!({"command": "rm -rf target"}),
            json!({"command": "x", "effect": "write"}),
            json!({"command": "x", "effect": "read"}),
        ] {
            assert!(
                !server.is_write_call("run_command", &input),
                "run_command must not take the write lock (ruling on #56): {input}"
            );
        }
    }

    /// Every librarian action outside a **declared read set** classifies as a write.
    ///
    /// This replaces a membership assertion that could not fail on the defect it
    /// was standing next to. [`is_write_call_classifies_plain_writes`] asserts
    /// that listed actions *are* classified — a shape monotone under omission, so
    /// the three unguarded `artifact` actions (`graft`, `append_entry`,
    /// `update_entry`) sat beside a green test for months, and `audit_log` was
    /// missed again by the bug report that found them.
    ///
    /// The population is derived from each tool's own `action` enum rather than
    /// listed here, which fixes the monotonicity in the direction that matters:
    ///
    /// - a **new action** added to the schema is asserted to be a write with no
    ///   edit to this test, and passes only because `is_write` now defaults that
    ///   way — the two changes agree by construction rather than by upkeep;
    /// - a **new read opt-out** added to `is_write` and not declared below turns
    ///   this red, which is the safe direction to be wrong in;
    /// - a **typo'd or stale** entry in a read set below is reported as dead
    ///   rather than silently classifying its intended action as a write.
    ///
    /// Mutation-checked per MEMBER, not per feature (`CLAUDE.md` § *Testing
    /// Discipline*): drop any single action from a read set below, or add any
    /// single action to one, and this fires naming that action.
    ///
    /// A read-set tool that `server.tools` does not advertise is skipped in the loop, and the
    /// `covered` count at the end fails the test unless every read-set tool was reached, so a
    /// registration change cannot turn this test inert.
    ///
    /// docs/issues/archive/2026-09-02-is-write-omits-five-mutating-actions-so-the-write-guard-never-fires.md
    #[tokio::test]
    async fn is_write_classifies_every_action_outside_a_declared_read_set_as_a_write() {
        use serde_json::json;
        let (_dir, server) = make_server().await;

        // Each tool's CLOSED read set — the only actions permitted to classify as
        // reads WHEN CALLED BARE. `link_scan`, `doctor` and `audit_log` are here
        // because their flagless forms read; each also has a write form, and both
        // polarities are asserted below. An entry here is therefore not a claim
        // that the action never writes — only that its no-argument call does not.
        let read_sets: &[(&str, &[&str])] = &[
            (
                "doc",
                &[
                    "find",
                    "get",
                    "graph",
                    "state_at",
                    "event_list",
                    "gather",
                    "list_stale",
                ],
            ),
            (
                "librarian",
                &[
                    "context",
                    "tracker_design",
                    "workspace_state_at",
                    // Reads one `catalog_meta` row and resolves each holder's
                    // liveness. Writing nothing is necessary but not the reason
                    // it is here: `status` answers "is a reindex running?", and a
                    // running reindex HOLDS the cross-process write lock — so
                    // classified as a write it would block until that run ended
                    // and then report, truthfully, that nothing was running. The
                    // one action whose usefulness depends on this entry.
                    "status",
                    "link_scan",
                    "doctor",
                    "audit_log",
                ],
            ),
        ];

        let mut misclassified: Vec<String> = Vec::new();
        let mut dead_reads: Vec<String> = Vec::new();
        let mut covered = 0usize;

        for &(tool, reads) in read_sets {
            let Some(t) = server.tools.iter().find(|t| t.name() == tool) else {
                continue; // not advertised; the `covered` assert below fails on it
            };
            covered += 1;
            let schema = t.input_schema();
            let actions: Vec<&str> = schema
                .get("properties")
                .and_then(|p| p.get("action"))
                .and_then(|a| a.get("enum"))
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            assert!(!actions.is_empty(), "{tool} advertises no `action` enum");

            dead_reads.extend(
                reads
                    .iter()
                    .filter(|r| !actions.contains(r))
                    .map(|r| format!("{tool}.{r}")),
            );

            for a in &actions {
                let got = server.is_write_call(tool, &json!({ "action": a }));
                let want = !reads.contains(a);
                if got != want {
                    misclassified.push(format!("{tool}.{a}: is_write={got}, expected {want}"));
                }
            }
        }

        assert!(
            dead_reads.is_empty(),
            "these read-set entries name no action in their tool's `action` enum: {}.\n\
             A stale or misspelled entry here is worse than absent: the action it was \
             meant to exempt now classifies as a write (safe), while the entry itself \
             exempts nothing and reads as if it does.",
            dead_reads.join("; ")
        );
        assert!(
            misclassified.is_empty(),
            "is_write disagrees with the declared read sets: {} (tools reached: {covered}).\n\
             If the action MUTATES, the fix is in `LibrarianAdapter::is_write` — it should \
             not be reachable as a read. If it genuinely only reads, add it to the read set \
             in this test in the same commit that exempts it there, so the exemption is \
             stated twice and by two different people's reading.",
            misclassified.join("; ")
        );

        // Both polarities of every conditional arm — the half a bare-action probe
        // structurally cannot reach, and the half that stops the read sets above
        // from reading as "these actions never write".
        //
        // The defaults are NOT uniform, and that is the trap: audit_doc_refs and
        // legibility_scan WRITE unless a flag says otherwise, while link_scan,
        // doctor and audit_log READ unless a flag says otherwise. Copying one
        // arm's polarity onto another inverts a guard silently, so each is pinned
        // in both directions rather than by family.
        if server.tools.iter().any(|t| t.name() == "librarian") {
            let w = |v: Value| server.is_write_call("librarian", &v);
            assert!(w(json!({"action": "audit_doc_refs"})));
            assert!(!w(
                json!({"action": "audit_doc_refs", "emit_tracker": false})
            ));
            assert!(w(json!({"action": "legibility_scan"})));
            assert!(!w(json!({"action": "legibility_scan", "write": false})));
            assert!(!w(json!({"action": "link_scan"})));
            assert!(w(json!({"action": "link_scan", "write": true})));
            // doctor guards on `fix` ALONE, dry run included — the guard has to
            // cover the run that decides whether to write, not only the one that
            // does. audit_log has two independent write keys and neither implies
            // the other: `export` appends to the committed shard, `confirm` (with
            // prune_before_ms) runs DELETE FROM catalog_audit.
            assert!(!w(json!({"action": "doctor"})));
            assert!(w(json!({"action": "doctor", "fix": "prune_missing"})));
            assert!(w(
                json!({"action": "doctor", "fix": "prune_missing", "confirm": true})
            ));
            assert!(!w(json!({"action": "audit_log"})));
            assert!(w(json!({"action": "audit_log", "export": true})));
            assert!(w(
                json!({"action": "audit_log", "prune_before_ms": 1, "confirm": true})
            ));
        }

        // Not vacuous. Without this, a registration change that stopped advertising the
        // librarian tools would turn every assertion above into a no-op and still read green.
        assert_eq!(
            covered,
            read_sets.len(),
            "expected every read-set tool to be advertised; reached {covered} of {}",
            read_sets.len()
        );
    }

    #[tokio::test]
    async fn is_write_call_memory_depends_on_action() {
        use serde_json::json;
        let (_dir, server) = make_server().await;
        assert!(server.is_write_call("memory", &json!({"action": "write"})));
        assert!(server.is_write_call("memory", &json!({"action": "remember"})));
        assert!(server.is_write_call("memory", &json!({"action": "forget"})));
        assert!(server.is_write_call("memory", &json!({"action": "delete"})));
        assert!(server.is_write_call("memory", &json!({"action": "refresh_anchors"})));
        assert!(!server.is_write_call("memory", &json!({"action": "read"})));
        assert!(!server.is_write_call("memory", &json!({"action": "list"})));
        assert!(!server.is_write_call("memory", &json!({"action": "recall"})));
        assert!(!server.is_write_call("memory", &json!({})));
    }
    #[tokio::test]
    async fn call_tool_by_name_dispatches_a_read_tool() {
        let (_dir, server) = make_server().await;
        let result = server
            .call_tool_by_name("tree", serde_json::json!({ "path": "." }))
            .await
            .expect("dispatch ok");
        assert!(result.is_error.is_none_or(|e| !e), "tree should succeed");
    }

    #[tokio::test]
    async fn call_tool_by_name_rejects_unknown_tool() {
        let (_dir, server) = make_server().await;
        let err = server
            .call_tool_by_name("does_not_exist", serde_json::json!({}))
            .await;
        assert!(err.is_err(), "unknown tool must error");
    }
    /// The nine `doc` actions in `DOC_HIDDEN` are not advertised by `list_tools`; the full
    /// eighteen stay in the callable schema. Asserted on `advertised_mcp_tools` (the function
    /// `list_tools` delegates to) and on the registered tool's own `input_schema()`, so a wiring
    /// that subtracted in the wrong place (the callable schema, or neither) is red.
    #[tokio::test]
    async fn list_tools_advertises_nine_doc_actions() {
        let (_dir, server) = make_server().await;
        let caps = crate::tools::ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            has_libraries: true,
            shell_enabled: true,
            doc_over_mcp: true,
        };
        let enum_len = |schema: &Value| -> usize {
            schema["properties"]["action"]["enum"]
                .as_array()
                .expect("the doc schema has an action enum")
                .len()
        };
        let advertised = server.advertised_mcp_tools(&caps);
        let doc = advertised
            .iter()
            .find(|t| t.name == "doc")
            .expect("`doc` is advertised");
        let advertised_schema = Value::Object((*doc.input_schema).clone());
        assert_eq!(enum_len(&advertised_schema), 9, "{advertised_schema}");
        let callable = server
            .find_tool("doc")
            .expect("`doc` is registered")
            .input_schema();
        assert_eq!(enum_len(&callable), 18, "the callable schema keeps all 18");
        // Another tool's schema is untouched by the subtraction.
        let lib_adv = advertised
            .iter()
            .find(|t| t.name == "librarian")
            .map(|t| Value::Object((*t.input_schema).clone()))
            .expect("`librarian` is advertised");
        let lib = server
            .find_tool("librarian")
            .expect("`librarian` is registered");
        let mut expected = lib.input_schema().as_object().cloned().unwrap_or_default();
        if lib.pinnable() {
            CodeScoutServer::inject_workspace_param(&mut expected);
        }
        assert_eq!(lib_adv, Value::Object(expected));
        // The pin is injected after the subtraction, so the subtracted schema keeps it.
        assert!(
            advertised_schema["properties"]["workspace"].is_object(),
            "the advertised doc schema lost its `workspace` property: {advertised_schema}"
        );
    }
    /// With `[librarian] doc_over_mcp = false` the `doc` tool is not advertised, `librarian` still is,
    /// and `doc` stays registered, so a client that calls it by name, and the door, still reach it. The
    /// capability is the one `current_capabilities` reads from the project config, so the test also
    /// pins that read: a default project advertises `doc`.
    #[tokio::test]
    async fn doc_over_mcp_false_hides_doc_from_the_list_and_nothing_else() {
        let (_dir, server) = make_server().await;
        let all_on = server.current_capabilities().await;
        assert!(
            all_on.doc_over_mcp,
            "a project with no [librarian] section advertises doc"
        );
        let hidden = crate::tools::ToolCapabilities {
            has_lsp: true,
            has_embeddings: true,
            has_git_remote: true,
            has_libraries: true,
            shell_enabled: true,
            doc_over_mcp: false,
        };
        let names: Vec<String> = server
            .advertised_mcp_tools(&hidden)
            .iter()
            .map(|t| t.name.to_string())
            .collect();
        assert!(
            !names.iter().any(|n| n == "doc"),
            "doc is hidden: {names:?}"
        );
        assert!(
            names.iter().any(|n| n == "librarian"),
            "the other librarian tool is still advertised: {names:?}"
        );
        assert!(
            server.find_tool("doc").is_some(),
            "doc stays registered, so a call by name is still served"
        );
        let shown = crate::tools::ToolCapabilities {
            doc_over_mcp: true,
            ..hidden
        };
        assert!(server
            .advertised_mcp_tools(&shown)
            .iter()
            .any(|t| t.name == "doc"));
    }

    /// The budget gate counts what `list_tools` sends, so the subtraction must show in the
    /// `doc` row of `advertised_surface`. If the helper re-derived the payload from
    /// `input_schema()`, this row would equal the full schema and the test would be red.
    #[tokio::test]
    async fn the_budget_counts_the_subtracted_doc_schema() {
        let (_dir, server) = make_server().await;
        let doc = server.find_tool("doc").expect("`doc` is registered");
        let mut full = doc.input_schema().as_object().cloned().unwrap_or_default();
        if doc.pinnable() {
            CodeScoutServer::inject_workspace_param(&mut full);
        }
        let full_chars = Value::Object(full).to_string().chars().count();
        let row = advertised_surface(&server)
            .into_iter()
            .find(|r| r.0 == "doc")
            .expect("the `doc` row");
        assert!(
            row.2 + 2351 <= full_chars,
            "the doc schema row is {} chars; the full callable schema with the pin is {full_chars}; \
             the subtraction must save at least 2351",
            row.2
        );
    }

    /// A hidden action is not advertised and still dispatches: each of the nine, called with the
    /// arguments that get it past `LibrarianAdapter`'s preflight (`probe_required`, the one table
    /// of an action's minimum type-valid arguments, plus `depth` for `graph`), is answered by
    /// ITS OWN handler, never with `unknown action`. Called with `action` alone, `link`,
    /// `rekey_prefix` and `augment` are refused by the preflight that runs ahead of the handler,
    /// so their rows would stay green even if the action left the callable enum.
    /// Goes through `call_tool_by_name`, the path a tool call takes (`call_tool_inner`).
    #[tokio::test]
    async fn a_hidden_action_still_reaches_its_arm_over_the_server_call_path() {
        // What only that action's handler says for these arguments: every id is a nonexistent
        // one, so each handler answers from its own lookup or its own argument check.
        const OWN_ANSWER: &[(&str, &str)] = &[
            ("graft", "unknown from_id"),
            ("state_at", "supply exactly one of `commit` or `timestamp`"),
            ("rekey_prefix", "durable_outbound_repointed"),
            ("gather", "no augmentation for artifact"),
            ("link", "src artifact `0000000000000000` not found"),
            ("graph", "\"nodes\""),
            ("list_stale", "No stale augmented artifacts in scope."),
            ("event_list", "\"truncated\""),
            ("augment", "artifact '0000000000000000' not found"),
        ];
        let (_dir, server) = make_server().await;
        assert_eq!(crate::librarian::advertised::DOC_HIDDEN.len(), 9);
        assert_eq!(OWN_ANSWER.len(), 9);
        for (action, _) in crate::librarian::advertised::DOC_HIDDEN {
            let mut args = crate::librarian::tools::artifact::tests::probe_required(action);
            args.insert("action".into(), serde_json::json!(action));
            if *action == "graph" {
                args.insert("depth".into(), serde_json::json!(1));
            }
            let result = server
                .call_tool_by_name("doc", serde_json::Value::Object(args))
                .await
                .unwrap_or_else(|e| panic!("`{action}` was refused by the server: {e:?}"));
            let body = serde_json::to_string(&result).expect("a result serialises");
            assert!(
                !body.contains("unknown action"),
                "`{action}` is callable but fell to the unknown-action arm: {body}"
            );
            let (_, own) = OWN_ANSWER
                .iter()
                .find(|(a, _)| a == action)
                .unwrap_or_else(|| panic!("no expected answer for `{action}`"));
            let text = result.content[0]
                .as_text()
                .unwrap_or_else(|| panic!("`{action}` answered no text: {body}"))
                .text
                .clone();
            assert!(
                text.contains(own),
                "`{action}` was not answered by its own handler (wanted `{own}`): {text}"
            );
        }
    }

    /// Hiding an action from `list_tools` changes no guard: the four write-capable hidden
    /// actions are still writes, and the destructive ones are still held on their EFFECT. The
    /// oracle for the full matrix is `the_gate_holds_exactly_the_applied_destructive_shapes`
    /// and `doc_call_can_write` tests in `librarian/adapter.rs`; this pins the registered `doc`
    /// tool the server dispatches.
    #[tokio::test]
    async fn a_hidden_write_action_keeps_its_guard() {
        let (_dir, server) = make_server().await;
        let doc = server.find_tool("doc").expect("`doc` is registered");
        // The write guard is keyed on "not a read": every hidden mutating action is a write,
        // `graft` included even unforced (`librarian_call_is_write`'s read set is closed).
        for action in ["graft", "link", "rekey_prefix", "augment"] {
            assert!(
                doc.is_write(&serde_json::json!({ "action": action })),
                "doc({action}) is a write"
            );
        }
        // The hidden reads stay reads: hiding them must not make them take the write lock.
        for action in ["graph", "state_at", "gather", "list_stale", "event_list"] {
            assert!(
                !doc.is_write(&serde_json::json!({ "action": action })),
                "doc({action}) is a read"
            );
        }
        // Held by the pre-call gate on the effect: forced graft/rekey_prefix, never link/augment.
        for (action, forced, held) in [
            ("graft", false, false),
            ("graft", true, true),
            ("rekey_prefix", false, false),
            ("rekey_prefix", true, true),
            ("link", true, false),
            ("augment", true, false),
        ] {
            assert_eq!(
                doc.is_destructive(&serde_json::json!({ "action": action, "force": forced })),
                held,
                "doc({action}, force={forced}) is_destructive"
            );
        }
    }

    #[test]
    fn parse_idle_shutdown_disables_on_anything_but_a_positive_integer() {
        // Every shape that is not a positive integer must DISABLE the watchdog rather than
        // fall back to a window we invented — see the fn's doc comment.
        for raw in [
            None,
            Some(""),
            Some("   "),
            Some("0"),
            Some("-30"),
            Some("abc"),
            Some("30s"),
            Some("1.5"),
        ] {
            assert_eq!(
                parse_idle_shutdown(raw),
                None,
                "{raw:?} must leave idle shutdown disabled"
            );
        }
        assert_eq!(
            parse_idle_shutdown(Some(" 3600 ")),
            Some(std::time::Duration::from_secs(3600)),
            "a positive integer arms the window, whitespace tolerated"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn idle_watchdog_never_resolves_when_disabled() {
        // The inert default. A day of virtual time passes and the watchdog stays pending.
        let last = Arc::new(parking_lot::Mutex::new(tokio::time::Instant::now()));
        tokio::select! {
            _ = idle_watchdog(None, last) => panic!("a disabled watchdog must never resolve"),
            _ = tokio::time::sleep(std::time::Duration::from_secs(86_400)) => {}
        }
    }

    #[tokio::test(start_paused = true)]
    async fn idle_watchdog_resolves_only_after_the_full_window() {
        let last = Arc::new(parking_lot::Mutex::new(tokio::time::Instant::now()));
        let t0 = tokio::time::Instant::now();
        idle_watchdog(Some(std::time::Duration::from_secs(600)), last).await;
        // `tokio::time::Instant` is virtualised under start_paused, so this is an exact
        // statement about the schedule rather than a tolerance for jitter.
        assert!(
            t0.elapsed() >= std::time::Duration::from_secs(600),
            "resolved early, at {:?}",
            t0.elapsed()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_with_deadline_returns_after_deadline_when_inner_never_resolves() {
        let t0 = tokio::time::Instant::now();
        shutdown_with_deadline(
            std::future::pending::<()>(),
            std::time::Duration::from_secs(20),
            "test_never_resolves",
        )
        .await;
        assert!(
            t0.elapsed() >= std::time::Duration::from_secs(20),
            "resolved early, at {:?}",
            t0.elapsed()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_with_deadline_returns_promptly_when_inner_resolves() {
        let t0 = tokio::time::Instant::now();
        shutdown_with_deadline(
            async {},
            std::time::Duration::from_secs(20),
            "test_resolves_immediately",
        )
        .await;
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(20),
            "waited out the deadline instead of returning promptly, at {:?}",
            t0.elapsed()
        );
    }

    #[tokio::test(start_paused = true)]
    async fn activity_defers_the_idle_window() {
        // The discriminating case: a watchdog that ignored `last_activity` entirely would
        // still pass both tests above. Bumping the clock at t=300s must push the deadline
        // from t=600s to t=900s.
        let last = Arc::new(parking_lot::Mutex::new(tokio::time::Instant::now()));
        let bump = last.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            *bump.lock() = tokio::time::Instant::now();
        });
        let t0 = tokio::time::Instant::now();
        idle_watchdog(Some(std::time::Duration::from_secs(600)), last).await;
        assert!(
            t0.elapsed() >= std::time::Duration::from_secs(900),
            "activity at t=300s must defer the deadline to t=900s; resolved at {:?}",
            t0.elapsed()
        );
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! Test-only helpers shared by more than one test module.
    //!
    //! `call_tool_checked` lives here rather than in each consumer because
    //! codescout routes `RecoverableError` to a SUCCESS result carrying
    //! `{"ok": false}` — so `is_error` alone silently passes a failed call
    //! (pinned by `recoverable_error_routes_to_success_not_is_error`). A
    //! second copy is a second place to get that wrong, and a probe that
    //! scored a rejected call as "capped, no marker" would report a
    //! plausible finding instead of an error.
    use super::*;
    use crate::agent::Agent;
    use serde_json::Value;
    use tempfile::tempdir;

    /// Test `ServerEnv` with the guide-hint ledger pinned inside `dir`, so no test
    /// ever reads, writes, or garbage-collects the real per-user state directory.
    pub(crate) fn test_env(dir: &std::path::Path) -> ServerEnv {
        ServerEnv {
            guide_hints_dir: Some(dir.join("guide_hints")),
            servers_dir: Some(dir.join("servers")),
            ..Default::default()
        }
    }
    /// A `LibrarianEnv` that names its OWN empty workspace file and catalog inside `dir`.
    ///
    /// A literal `LibrarianEnv { db: Some(..), ..Default::default() }` leaves `workspace` at `None`,
    /// and `None` means "the global `$HOME/.config/librarian/workspace.toml`". A machine that has
    /// that file (every developer's) builds the librarian runtime and registers `doc`; a CI runner
    /// does not, `build_tool_context_with` fails, `try_build_runtime_with` swallows the error, and
    /// the first call to `doc` answers `unknown tool: 'doc'`. Seven tests failed that way on every
    /// ubuntu CI run, and they passed or failed by the order a file-creating test ran in. An empty
    /// file is a valid workspace (`WorkspaceConfig` is all `#[serde(default)]`).
    ///
    /// Every test that builds a server should take its `LibrarianEnv` from
    /// here, not write the literal.
    pub(crate) fn librarian_env(dir: &std::path::Path) -> crate::librarian::LibrarianEnv {
        let workspace = dir.join("librarian-workspace.toml");
        std::fs::write(&workspace, "").expect("write the empty librarian workspace file");
        crate::librarian::LibrarianEnv {
            workspace: Some(workspace),
            db: Some(dir.join("librarian.db")),
            ..Default::default()
        }
    }

    pub(crate) async fn make_server() -> (tempfile::TempDir, CodeScoutServer) {
        make_server_with_project_toml(None).await
    }

    /// `make_server`, plus an optional `.codescout/project.toml`.
    ///
    /// The file must be written BEFORE `Agent::new`, which is the only window in
    /// which it is read: `ProjectConfig::load_or_default` runs during agent
    /// construction, so a config written afterwards is invisible to the session.
    /// That ordering is the whole reason this helper exists rather than callers
    /// writing the file themselves after `make_server()`.
    pub(crate) async fn make_server_with_project_toml(
        project_toml: Option<&str>,
    ) -> (tempfile::TempDir, CodeScoutServer) {
        make_server_in_root(project_toml, None).await
    }
    /// What a test prints when a `usage.db` row it expected is missing: the contents of
    /// `<dir>/.codescout/usage-dropped-rows.log`, which `UsageRecorder::note_dropped_row` appends
    /// to when the write of a row fails. An absent file means no write was reported as failed.
    /// docs/trackers/ledgers/bugs/2026-11-22-tests-that-read-a-usage-db-row-after-a-refused-call-fail.md
    pub(crate) fn dropped_rows_log(dir: &std::path::Path) -> String {
        match std::fs::read_to_string(dir.join(".codescout").join("usage-dropped-rows.log")) {
            Ok(text) => text.trim_end().replace('\n', " | "),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                "absent: no write was reported as failed".to_string()
            }
            Err(e) => format!("unreadable: {e}"),
        }
    }

    /// `make_server_with_project_toml`, with the project root one directory below the temp dir.
    ///
    /// `root_name` names that directory, so a test can give the project a root whose own name
    /// holds a character the display code rewrites, such as a backslash. `None` roots the
    /// project at the temp dir, as `make_server` always did.
    pub(crate) async fn make_server_in_root(
        project_toml: Option<&str>,
        root_name: Option<&str>,
    ) -> (tempfile::TempDir, CodeScoutServer) {
        let dir = tempdir().unwrap();
        let root = match root_name {
            Some(name) => dir.path().join(name),
            None => dir.path().to_path_buf(),
        };
        let codescout_dir = root.join(".codescout");
        std::fs::create_dir_all(&codescout_dir).unwrap();
        let ws_path = codescout_dir.join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();
        if let Some(project_toml) = project_toml {
            std::fs::write(codescout_dir.join("project.toml"), project_toml).unwrap();
        }

        let env = ServerEnv {
            librarian: crate::librarian::LibrarianEnv {
                workspace: Some(ws_path),
                db: Some(codescout_dir.join("librarian.db")),
                ..Default::default()
            },
            ..test_env(&root)
        };

        let agent = Agent::new(Some(root)).await.unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
        (dir, server)
    }

    pub(crate) async fn make_server_no_project() -> (tempfile::TempDir, CodeScoutServer) {
        let dir = tempfile::tempdir().unwrap();
        let agent = Agent::new(None).await.unwrap();
        let env = test_env(dir.path());
        let server = CodeScoutServer::new_with_env(agent, env).await;
        (dir, server)
    }

    pub(crate) fn shared_ctx(server: &CodeScoutServer) -> crate::tools::ToolContext {
        crate::tools::ToolContext {
            agent: server.agent.clone(),
            lsp: server.lsp.clone(),
            output_buffer: server.output_buffer.clone(),
            progress: None,
            peer: None,
            section_coverage: server.section_coverage.clone(),
            guide_hints_emitted: server.live_ledger(),
            workspace_override: None,
        }
    }

    /// Consume the session-opening guide slot.
    ///
    /// The opener fires on the first guide-eligible call of ANY session
    /// (`prompts::SESSION_OPENING_GUIDE`, dispatched from `Tool::call_content`).
    /// Tests that measure a *domain* guide's own trigger must warm the ledger
    /// first, or they measure the opener instead — which is exactly what made
    /// seven of these tests fail when the opener was widened on 2026-08-16.
    pub(crate) fn warm_ledger(ctx: &crate::tools::ToolContext) {
        ctx.guide_hints_emitted
            .lock()
            .insert(crate::prompts::SESSION_OPENING_GUIDE.to_string());
    }

    /// Same dispatch as `call_tool`, but asserts the call actually succeeded
    /// before returning its content. Guide injection only fires on
    /// `call_content`'s success path, so a silently-failed call produces 0 B
    /// of guide — indistinguishable from legitimate cross-call dedup unless
    /// the call is checked for BOTH failure shapes: `is_error: true` (fatal
    /// `anyhow` errors, e.g. `update`'s unknown-id path at
    /// `librarian/tools/update.rs:369`) AND a `RecoverableError`, which
    /// `route_tool_error` (this file) deliberately routes to `is_error: false`
    /// with an `{"ok": false, "error": ...}` body (e.g. `get`'s unknown-id
    /// path at `librarian/tools/get.rs:125-134`) — pinned by
    /// `recoverable_error_routes_to_success_not_is_error`. Checking `is_error`
    /// alone would silently pass a `RecoverableError`, undercounting the
    /// session's real guide draw with no test failure to show for it.
    /// `label` identifies the failing shape in the panic message.
    pub(crate) async fn call_tool_checked(
        server: &CodeScoutServer,
        name: &str,
        input: Value,
        label: &str,
    ) -> Vec<rmcp::model::Content> {
        let ctx = shared_ctx(server);
        warm_ledger(&ctx);
        let result = server
            .call_tool_by_name(name, input)
            .await
            .expect("dispatch ok");
        assert!(
            result.is_error.is_none_or(|e| !e),
            "{label} call must succeed for its guide bytes to count — got: {:?}",
            result.content
        );
        if let Some(primary) = result.content.first().and_then(|c| c.as_text()) {
            if let Ok(body) = serde_json::from_str::<Value>(&primary.text) {
                assert_ne!(
                    body.get("ok"),
                    Some(&Value::Bool(false)),
                    "{label} call returned a RecoverableError (isError:false, but \
                     ok:false) — its guide bytes cannot count: {body}"
                );
            }
        }
        result.content
    }

    /// Every content block after the primary (index 0) — the auto-injected
    /// guide blocks `call_content` appends, whether that is the single
    /// whole-topic block (non-declaring topic) or N section-slice blocks
    /// (declaring topic).
    pub(crate) fn guide_blocks(content: &[rmcp::model::Content]) -> Vec<String> {
        content
            .iter()
            .skip(1)
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect()
    }
}

#[cfg(test)]
mod guide_hint_tests {
    use super::test_support::{call_tool_checked, guide_blocks, shared_ctx, warm_ledger};
    use super::*;
    use serde_json::{json, Value};

    // No `use serial_test::serial` and no `#[serial]` anywhere in this module: the
    // librarian workspace/db and the CC session id are INJECTED per server
    // (see `ServerEnv`), so these tests are isolated by construction rather than by
    // taking turns. They used to serialize only because they mutated process env.

    /// Test `ServerEnv` with the guide-hint ledger pinned inside `dir`, so no test
    /// ever reads, writes, or garbage-collects the real per-user state directory.
    fn test_env(dir: &std::path::Path) -> ServerEnv {
        ServerEnv {
            guide_hints_dir: Some(dir.join("guide_hints")),
            servers_dir: Some(dir.join("servers")),
            guide_rearm_dir: Some(dir.join("guide_rearm")),
            ..Default::default()
        }
    }

    /// Build a server with a per-test librarian workspace + catalog, INJECTED.
    ///
    /// This used to `set_var` LIBRARIAN_WORKSPACE / LIBRARIAN_DB behind an RAII guard.
    /// It no longer touches the environment at all — see [`ServerEnv`].
    ///
    /// The two values it injects are still load-bearing, for the reasons the old
    /// comment recorded:
    /// - **workspace:** without it, `build_tool_context` falls back to
    ///   `dirs::config_dir()/librarian/workspace.toml`, which is absent under
    ///   wine/windows-gnu — the deterministic cause of the 8-test guide_hint wine
    ///   cluster (`docs/issues/archive/2026-07-02-windows-gnu-wine-20-test-failures.md`): the
    ///   missing file fails the build, `try_build_runtime` returns None, and the
    ///   `artifact` tool never registers. An empty file is valid — `WorkspaceConfig`
    ///   is `#[derive(Default)]` with all fields `#[serde(default)]`.
    /// - **db:** without per-test isolation every test resolves the shared default
    ///   catalog (`dirs::data_local_dir()/librarian/catalog.db`) and they race on it —
    ///   intermittent on Linux (advisory locks), routine hangs on Windows (mandatory).
    ///
    /// Injecting gives strictly BETTER isolation than the env guards did: the values
    /// are scoped to this one server, so tests need no `#[serial]` to keep them apart.
    ///
    /// Also injects a `session_id_explicit` — a fresh uuid per call — so every test
    /// built through this helper gets a `SessionKey::Keyed` identity and the guide
    /// ledger persists, matching this module's pre-`session_key` assumption that a
    /// conversation id is always available. Tests of the `Anonymous` (no-identity)
    /// tier construct `ServerEnv` directly instead of going through this helper.
    async fn make_server() -> (tempfile::TempDir, CodeScoutServer) {
        // Delegates. The prefix is `tempfile`'s own default, so every existing caller's
        // root is byte-identical to what it was before the split.
        make_server_with_root_prefix(".tmp").await
    }

    /// `make_server`, with control over the temp root's FILENAME length. See
    /// `make_server` for why the workspace/db/session values below are injected —
    /// this function is its implementation and that reasoning is unchanged.
    ///
    /// Exists for one test and one reason: the p50 emission budget counts a block
    /// that interpolates the project root's absolute path, so the budget was a
    /// function of where the fixture happened to land on disk — 1 B of budget per
    /// character of root, measured. A short Linux `/tmp` root hid that; macOS's
    /// `/var/folders/xy/<43-char hash>/T` did not, and the same commit was green on
    /// one and red on the other (CI run 34222332438). Giving that test a
    /// deliberately LONG root reproduces the macOS geometry on EVERY platform, so
    /// the normalisation guarding it reds here rather than only on a runner nobody
    /// can attach a debugger to.
    ///
    /// `prefix` is a filename component, not a path — `tempfile` rejects separators.
    ///
    /// See `docs/issues/2026-09-08-the-emission-byte-ceiling-measures-the-fixtures-tempdir-path-length.md`.
    async fn make_server_with_root_prefix(prefix: &str) -> (tempfile::TempDir, CodeScoutServer) {
        let dir = tempfile::Builder::new().prefix(prefix).tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let ws_path = dir.path().join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();

        let env = ServerEnv {
            session_id_explicit: Some(uuid::Uuid::new_v4().to_string()),
            librarian: crate::librarian::LibrarianEnv {
                workspace: Some(ws_path),
                db: Some(dir.path().join("librarian.db")),
                ..Default::default()
            },
            ..test_env(dir.path())
        };

        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
        (dir, server)
    }

    /// M11: nothing previously pinned that construction publishes the
    /// rendezvous slot at ALL. The module's own unit tests
    /// (`src/tools/rendezvous.rs`) call `Rendezvous::publish` directly, so they
    /// can't see whether `from_parts_with_env` ever actually calls it; every
    /// other test here builds a server and never inspects `servers_dir`.
    /// Replacing the real call with `Rendezvous::publish(None, session_key.id())`
    /// left the whole suite green.
    #[tokio::test]
    async fn from_parts_with_env_publishes_the_rendezvous_slot() {
        let (dir, _server) = make_server().await;
        let slot = dir
            .path()
            .join("servers")
            .join(format!("{}.json", std::process::id()));
        assert!(
            slot.exists(),
            "CodeScoutServer::from_parts_with_env must publish a rendezvous slot \
             at construction — Task 5's read side has nothing to read otherwise"
        );
    }

    fn tool_by_name(server: &CodeScoutServer, name: &str) -> Arc<dyn crate::tools::Tool> {
        server
            .tools
            .iter()
            .find(|t| t.name() == name)
            .unwrap_or_else(|| panic!("tool '{}' not registered", name))
            .clone()
    }

    fn extract_hint(content: &[rmcp::model::Content]) -> Option<String> {
        let text = content.first()?.as_text()?.text.clone();
        let v: Value = serde_json::from_str(&text).ok()?;
        v.get("_guide_hint")
            .and_then(|h| h.as_str())
            .map(String::from)
    }

    /// Render a content payload into a failure message, truncated.
    ///
    /// A bare `assert!(hint.contains(...))` reads the same in at least four different
    /// broken worlds — the command timed out, produced no output, produced too little to
    /// overflow, or was refused by a gate. On the windows-gnu lane that ambiguity cost a
    /// CI round trip, because the only way to tell them apart is the envelope the
    /// assertion was throwing away (`docs/trackers/bug-fix-session-log.md` W-60).
    ///
    /// Truncated on purpose: a PASSING payload here is 2000 lines, and a failure message
    /// that dumps it is its own kind of unreadable.
    fn render_content(content: &[rmcp::model::Content]) -> String {
        match content.first().and_then(|c| c.as_text()) {
            Some(t) => t.text.chars().take(600).collect(),
            None => format!("<{} content item(s), none textual>", content.len()),
        }
    }

    /// Concatenate every content block of a result, for asserting on the
    /// second (appended) block without indexing past the end on failure.
    fn all_text(r: &CallToolResult) -> String {
        r.content
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Scan every content block for the auto-injected guide-body marker for
    /// `topic`. `extract_hint` parses block 0 as JSON and returns `None`
    /// whenever the tool's primary block is text-form rather than JSON — so
    /// it cannot see the opener fire for those tools at all. This reads the
    /// guide-body block `call_content` appends instead: that marker is
    /// pushed regardless of the tool's output form, so it is the reliable
    /// probe for "did the opener actually fire."
    fn content_carries_guide_body(content: &[rmcp::model::Content], topic: &str) -> bool {
        let marker = format!("<!-- auto-injected get_guide('{topic}')");
        content
            .iter()
            .filter_map(|c| c.as_text())
            .any(|t| t.text.contains(&marker))
    }
    /// Call a tool by name against a fresh, warmed context (the session opener
    /// slot is pre-consumed so the assertion measures the tool's OWN guide
    /// delivery, not `project-activation-bootstrap`). Used by the section-grain
    /// tests (Task 8), which call several different tools/shapes against the
    /// same server and want each call's guide content in isolation.
    async fn call_tool(
        server: &CodeScoutServer,
        name: &str,
        input: Value,
    ) -> Vec<rmcp::model::Content> {
        // `shared_ctx`/`warm_ledger` touch the SAME `Arc<Mutex<GuideLedger>>`
        // the server itself dispatches with, so warming here pre-consumes the
        // opener slot for the `call_tool_by_name` call below too.
        let ctx = shared_ctx(server);
        warm_ledger(&ctx);
        // Route through the same dispatch path production traffic uses
        // (`call_tool_inner`, via `call_tool_by_name`), not a raw
        // `tool.call_content(...).await.unwrap()` — a call whose underlying
        // tool returns `RecoverableError` must come back as a graceful
        // `CallToolResult`, not panic the test harness. `call_content` itself
        // only runs the guide-injection logic on a call that actually
        // succeeds (the `?` on `self.call(...)` short-circuits past it on any
        // error, recoverable or not), so tests that need genuine guide
        // delivery must use inputs that genuinely succeed.
        server
            .call_tool_by_name(name, input)
            .await
            .expect("dispatch ok")
            .content
    }

    /// Substitute every known rendering of a fixture root out of one emitted block.
    ///
    /// Extracted from `a_p50_session_stays_under_the_committed_emission_byte_ceiling`
    /// for ONE reason, and it is not tidiness: inline, the substitution could only be
    /// exercised on a platform where the renderings actually differ. Linux spells the
    /// native and forward-slash forms identically, so deleting either from the caller's
    /// list is a no-op there and no mutation on the gating platform can red — which is
    /// precisely how the first version of this fix shipped a Windows regression
    /// (12262 → 12313 B, CI 34235396900) inside the commit fixing the same class for
    /// macOS.
    ///
    /// As a named function it takes its renderings as an argument, so a test can hand it
    /// a Windows-shaped pair on any machine. `roots` must be ordered longest-first: a
    /// shorter rendering that prefixes a longer one would consume its head and strand
    /// the tail.
    fn strip_fixture_roots(block: &str, roots: &[String], token: &str) -> (String, bool) {
        let mut s = block.to_string();
        let mut hit = false;
        for r in roots {
            if s.contains(r.as_str()) {
                hit = true;
                s = s.replace(r.as_str(), token);
            }
        }
        (s, hit)
    }

    /// The guard the inline version could not have: a Windows-shaped root pair, on
    /// whatever platform happens to be running.
    ///
    /// LOAD-BEARING: the two renderings differ only in separator, which is the case
    /// Linux cannot produce and therefore cannot test by mutation. Drop either entry
    /// from `roots` and this reds here, today, on the gating platform.
    #[test]
    fn stripping_a_fixture_root_covers_every_rendering_not_just_the_native_one() {
        let native = r"C:\Users\runner\AppData\Local\Temp\emulates-macos-x".to_string();
        let posix = "C:/Users/runner/AppData/Local/Temp/emulates-macos-x".to_string();
        let roots = vec![native.clone(), posix.clone()];

        // One block per rendering — the shape `post_process` and the workspace notice
        // produce between them, and the shape that made the miss invisible: whichever
        // one IS replaced satisfies an existence check on behalf of the one that is not.
        let block = format!("banner {native}\nnotice {posix}\n");
        let (out, hit) = strip_fixture_roots(&block, &roots, "<R>");

        assert!(
            hit,
            "control: at least one rendering must have been present"
        );
        assert!(
            !out.contains("emulates-macos-x"),
            "every rendering must be substituted, not merely one — the prefix has no \
             separator in it, so its survival proves a rendering escaped: {out}"
        );
    }

    #[tokio::test]
    async fn a_refusal_carries_the_gate_condition_once_per_family() {
        let (_dir, server) = make_server().await;

        // IL-3: a BACKGROUND pipe is refused pre-execution, so nothing actually runs. (Foreground
        // would run `cargo test`.)
        let first = server
            .call_tool_by_name(
                "run_command",
                json!({"command": "cargo test | grep FAILED", "run_in_background": true}),
            )
            .await
            .expect("dispatch ok");
        assert_eq!(
            first.content.len(),
            2,
            "a refusal must carry the gate condition as a second block: {}",
            all_text(&first)
        );
        let predicate = all_text(&first);
        assert!(
            predicate.contains("IL-3 gate condition"),
            "got: {predicate}"
        );
        assert!(
            predicate.contains("--oneline"),
            "the predicate must name the EXCEPTION, which is the part a refusal \
             cannot convey: {predicate}"
        );
        // The condition is appended to the refusal text by `call_tool_inner`; a client
        // that lays the blocks end to end must not glue it onto the refusal's last line.
        // docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
        assert!(
            crate::tools::guide_emit::seam_defects(&first.content).is_empty(),
            "{:?}",
            crate::tools::guide_emit::seam_defects(&first.content)
        );

        // Same family again: the condition is not repeated.
        let second = server
            .call_tool_by_name(
                "run_command",
                json!({"command": "cargo build | head -5", "run_in_background": true}),
            )
            .await
            .expect("dispatch ok");
        assert_eq!(
            second.content.len(),
            1,
            "second refusal of the same family must not repeat it: {}",
            all_text(&second)
        );
    }

    #[tokio::test]
    async fn a_refusal_does_not_suppress_the_session_opening_guide() {
        // The hazard this design had to avoid. Before 2026-08-18 the opener's
        // trigger was `GuideLedger::emitted.is_empty()`, so stashing the
        // refusal key (`refusal-predicate:<family>`) in `emitted` via `insert`
        // rather than `notice_once` would have silently cost every session
        // that happens to start with a refusal its orientation guide — ANY
        // key landing in `emitted` made it non-empty. As of 2026-08-18 the
        // trigger is `engines::emitters::emit_session_opener`
        // (`src/engines/emitters.rs`), which fires when the bootstrap topic
        // is absent from the ledger, under which a
        // refusal key would only matter if it collided with that literal
        // topic string — which it does not. `notice_once` keeps it in the
        // separate `notices` set regardless, since that also protects the
        // topic namespace and the persisted stamp shape (see
        // `GuideLedger::notices`).
        let (_dir, server) = make_server().await;

        let refused = server
            .call_tool_by_name(
                "run_command",
                json!({"command": "cargo test | grep FAILED", "run_in_background": true}),
            )
            .await
            .expect("dispatch ok");
        assert_eq!(refused.content.len(), 2, "precondition: predicate attached");

        // Now the first SUCCESSFUL call. The opener must still fire.
        let ok = server
            .call_tool_by_name("tree", json!({"path": "."}))
            .await
            .expect("dispatch ok");
        // `content_carries_guide_body`, not a bare substring match on the topic
        // string: `SESSION_OPENING_GUIDE` ("project-activation-bootstrap") also
        // appears inside the `_guide_hint` prose, so a substring check on
        // `all_text` would pass on the hint alone, without the guide body ever
        // riding out — a green result that does not prove the opener fired.
        assert!(
            content_carries_guide_body(&ok.content, crate::prompts::SESSION_OPENING_GUIDE),
            "a prior refusal must not consume the session-opening slot: {}",
            all_text(&ok)
        );
    }

    #[tokio::test]
    async fn an_unrecognised_error_family_attaches_nothing() {
        // The table is deliberately partial — only families whose gate
        // condition is not inferable from the refusal get an entry. Everything
        // else must be untouched, so this cannot become a per-error tax.
        let (_dir, server) = make_server().await;
        let r = server
            .call_tool_by_name("read_file", json!({"path": "does-not-exist.md"}))
            .await
            .expect("dispatch ok");
        let text = all_text(&r);
        // Asserted on TEXT, not block count: `post_process` appends its own
        // path banner to every non-`run_command` result, so a count here would
        // measure that instead. (The two cases above CAN count, because
        // `post_process` returns early for `run_command`.)
        assert!(
            !text.contains("gate condition"),
            "an unrecognised family must attach no predicate: {text}"
        );
    }

    #[tokio::test]
    async fn first_artifact_call_emits_librarian_hint() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "doc");
        let result = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&result)
                .unwrap_or_default()
                .contains("librarian"),
            "expected _guide_hint mentioning 'librarian' on first artifact call"
        );
    }

    /// An artifact call that touches a tracker or bug file delivers the guide about
    /// tracker conventions, not the general librarian guide.
    ///
    /// `tracker-conventions` (frontmatter, the status vocabulary,
    /// archive-through-the-catalog) was authored, cited from prose, and wired to nothing
    /// — one of the 7 of 10 topics BL-25 found firing for nobody. Two guides serve this
    /// tool and only one is delivered per call, so the choice is made from what the call
    /// actually touched.
    ///
    /// Note the coupling with `first_artifact_call_emits_librarian_hint` above: that test
    /// runs `find kind=tracker` and still expects `librarian`, which holds because its
    /// catalog is empty and `items: []` names no path. Populate that fixture and it would
    /// route here instead. Stated so the dependency is visible rather than a trap.
    ///
    /// See `docs/issues/archive/2026-08-16-cap-evicted-guidance-lands-in-guides-nothing-triggers.md`.
    #[tokio::test]
    async fn an_artifact_call_naming_a_tracker_path_delivers_the_tracker_guide() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "doc");

        let result = tool
            .call_content(
                json!({
                    "action": "create",
                    "kind": "tracker",
                    "title": "Guide routing probe",
                    "rel_path": "docs/trackers/guide-routing-probe.md",
                    "body": "probe",
                    "augment": { "prompt": "keep the probe" }
                }),
                &ctx,
            )
            .await
            .unwrap();

        let hint = extract_hint(&result).unwrap_or_default();
        assert!(
            hint.contains("tracker-conventions"),
            "a call creating a docs/trackers/ artifact must deliver the tracker guide, \
             got: {hint}"
        );
        assert!(
            !hint.contains("get_guide(\"librarian\")"),
            "one guide per call — the general librarian guide must not also fire: {hint}"
        );
    }

    /// The session opener must reach a session that never calls `workspace`.
    ///
    /// Before 2026-08-16 `project-activation-bootstrap` was triggered ONLY by
    /// the `workspace` tool, and `progressive-disclosure` is conditional on
    /// actual overflow — so a session opening with a small `run_command`
    /// received no guide at all. This pins that gap closed: the very call that
    /// `run_command_without_overflow_no_progressive_hint` asserts emits no
    /// *progressive-disclosure* hint must still open the session.
    #[tokio::test]
    async fn session_opens_with_bootstrap_from_a_non_workspace_tool() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        let tool = tool_by_name(&server, "run_command");
        let result = tool
            .call_content(json!({"command": "echo small"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&result)
                .unwrap_or_default()
                .contains(crate::prompts::SESSION_OPENING_GUIDE),
            "a session's first call must open with the orientation guide, whatever the tool"
        );
        assert_eq!(
            result.len(),
            2,
            "opener rides a second content block (primary + guide), got {}",
            result.len()
        );
        let second = result[1].as_text().expect("second block must be text");
        assert!(
            second.text.contains("ALWAYS VERIFY"),
            "the opener must carry the verification imperative that measured 100% \
             plausibility-verified as eval arm s1 — delivering the guide without it \
             would ship the trigger fix and drop the payload it exists for"
        );
    }

    /// `onboarding` overrides `call_content`, so it once skipped the engines' post phase: a
    /// session whose first call was `onboarding` got no orientation guide (CIW-11). The guide
    /// must ride a block after the tool's own answer, as it does for every other tool.
    #[tokio::test]
    async fn a_session_that_opens_with_onboarding_gets_the_opener() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        let tool = tool_by_name(&server, "onboarding");
        let result = tool.call_content(json!({}), &ctx).await.unwrap();
        let texts: Vec<&str> = result
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.as_str()))
            .collect();
        assert!(
            texts.len() >= 2,
            "the opener must ride a block after onboarding's own answer, got {} block(s)",
            texts.len()
        );
        assert!(
            texts[1..].iter().any(|t| t.contains("ALWAYS VERIFY")),
            "the later blocks must carry the opener's verification imperative"
        );
    }
    /// The cold twin of `a_p50_session_stays_under_the_committed_emission_byte_ceiling` (CIW-12).
    ///
    /// The warm fixture marks the session opener as delivered before every call, so it can
    /// never see the opener's bytes. A real session's first call draws the bootstrap guide on
    /// top of the call's own section, and this test prices that: the same six `doc` shapes,
    /// no `warm_ledger`, the fixture root normalised the same way.
    ///
    /// `COLD_CEILING` is DERIVED, not chosen: 15,543 B measured on 2026-11-04 (create 3,552,
    /// get 2,733, update 2,685, append_entry 1,634, find 2,649, move 2,290), plus the 128 B
    /// margin the warm ceiling uses. It is 3,299 B above the warm ceiling. Raising it is a
    /// spec amendment, not a fix: when it fires, compress the guide that grew.
    #[tokio::test]
    async fn a_cold_p50_session_stays_under_the_committed_cold_emission_byte_ceiling() {
        const COLD_CEILING: usize = 15_671;
        const ROOT_TOKEN: &str = "<ROOT>";
        let (dir, server) = make_server().await;
        let mut roots = vec![
            dir.path().to_string_lossy().into_owned(),
            to_forward_slash(dir.path()),
        ];
        if let Ok(c) = std::fs::canonicalize(dir.path()) {
            roots.push(c.to_string_lossy().into_owned());
            roots.push(to_forward_slash(&c));
        }
        roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
        roots.dedup();
        let mut total = 0usize;
        let mut first_call_blocks: Vec<String> = Vec::new();
        let mut shapes: Vec<(&str, Value)> = vec![(
            "create",
            json!({"action": "create", "rel_path": "docs/specs/p50-fixture.md", "kind": "tracker",
                   "title": "p50 ceiling fixture", "body": "fixture body",
                   "extra": {"entry_prefix": "T"}}),
        )];
        let mut id = String::new();
        while !shapes.is_empty() {
            let (label, input) = shapes.remove(0);
            let result = server
                .call_tool_by_name("doc", input)
                .await
                .expect("dispatch ok");
            // Guide injection runs only on a call's success path, so a failed call would
            // report 0 B, which looks exactly like legitimate dedup. Check both shapes.
            assert!(
                result.is_error.is_none_or(|e| !e),
                "{label} call must succeed for its bytes to count: {:?}",
                result.content
            );
            let primary = result.content[0].as_text().expect("primary is text");
            if let Ok(body) = serde_json::from_str::<Value>(&primary.text) {
                assert_ne!(body.get("ok"), Some(&Value::Bool(false)), "{label}: {body}");
                if label == "create" {
                    id = body["id"]
                        .as_str()
                        .expect("create returns an id")
                        .to_string();
                    shapes.extend([
                        ("get", json!({"action": "get", "id": id})),
                        (
                            "update",
                            json!({"action": "update", "id": id, "patch": {"status": "active"}}),
                        ),
                        (
                            "append_entry",
                            json!({"action": "append_entry", "id": id, "id_prefix": "T"}),
                        ),
                        ("find", json!({"action": "find"})),
                        (
                            "move",
                            json!({"action": "move", "id": id,
                                        "new_rel_path": "docs/specs/p50-fixture-moved.md"}),
                        ),
                    ]);
                }
            }
            let blocks = guide_blocks(&result.content);
            for b in &blocks {
                let (s, _) = strip_fixture_roots(b, &roots, ROOT_TOKEN);
                total += s.len();
            }
            if label == "create" {
                first_call_blocks = blocks;
            }
        }
        assert!(!id.is_empty(), "the create call must thread its id through");
        // The discriminator: this test is cold only if the opener really rode the first call.
        assert!(
            first_call_blocks
                .iter()
                .any(|b| b.contains("ALWAYS VERIFY")),
            "the first call of a cold session must carry the session opener, or this \
             fixture is warm and measures nothing the warm ceiling does not"
        );
        assert!(
            total <= COLD_CEILING,
            "a cold p50 session emitted {total} B after the primary (cold ceiling \
             {COLD_CEILING} B, margin {} B). Raising COLD_CEILING is a spec amendment, not \
             a fix: compress the guide section or the opener that grew.",
            COLD_CEILING as i64 - total as i64
        );
    }
    /// Prices `librarian.doctor`, the largest per-shape draw in the corpus (CIW-13).
    ///
    /// Neither `declared_sections_are_within_the_size_cap` (per section) nor
    /// `a_p50_session_stays_under_the_committed_emission_byte_ceiling` (six `doc.*` shapes)
    /// sees it: `doctor` draws § *Reference* (2,423 B, 77 B under its cap) AND § *doctor
    /// repairs* (2,486 B, 14 B under it), 4,909 B of section bytes; measured 2026-11-22, the call
    /// emitted 5,692 B against this ceiling. This
    /// fixture calls `librarian(action="doctor")` on a warm ledger and counts every block
    /// after the primary, the fixture root normalised as in the sibling fixtures.
    ///
    /// `DOCTOR_CEILING` is DERIVED, not chosen: the measured total plus the 128 B margin the
    /// sibling ceilings use. Raising it is a spec amendment, not a fix: compress the section
    /// that grew.
    #[tokio::test]
    async fn librarian_doctor_stays_under_its_committed_emission_byte_ceiling() {
        const DOCTOR_CEILING: usize = 5_735;
        const ROOT_TOKEN: &str = "<ROOT>";
        let (dir, server) = make_server().await;
        let mut roots = vec![
            dir.path().to_string_lossy().into_owned(),
            to_forward_slash(dir.path()),
        ];
        if let Ok(c) = std::fs::canonicalize(dir.path()) {
            roots.push(c.to_string_lossy().into_owned());
            roots.push(to_forward_slash(&c));
        }
        roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
        roots.dedup();
        let out =
            call_tool_checked(&server, "librarian", json!({"action": "doctor"}), "doctor").await;
        let blocks = guide_blocks(&out);
        // The discriminator: both sections must really have been delivered, or the total
        // prices some other shape.
        assert!(
            blocks.iter().any(|b| b.contains("doctor repairs")),
            "doctor must draw its repairs section, or this fixture prices another shape"
        );
        assert!(
            blocks
                .iter()
                .any(|b| b.contains("librarian(action=...) — Reference")),
            "doctor must draw the Reference section"
        );
        let total: usize = blocks
            .iter()
            .map(|b| strip_fixture_roots(b, &roots, ROOT_TOKEN).0.len())
            .sum();
        assert!(
            total <= DOCTOR_CEILING,
            "librarian.doctor emitted {total} B after the primary (ceiling {DOCTOR_CEILING} B, \
             margin {} B). Raising DOCTOR_CEILING is a spec amendment, not a fix.",
            DOCTOR_CEILING as i64 - total as i64
        );
    }

    /// Once per session, not once per call — the opener is subject to the same
    /// ledger dedup as every other topic.
    #[tokio::test]
    async fn session_opener_fires_once_not_on_every_call() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        let tool = tool_by_name(&server, "run_command");
        let _ = tool
            .call_content(json!({"command": "echo one"}), &ctx)
            .await
            .unwrap();
        let second = tool
            .call_content(json!({"command": "echo two"}), &ctx)
            .await
            .unwrap();
        assert!(
            !extract_hint(&second)
                .unwrap_or_default()
                .contains(crate::prompts::SESSION_OPENING_GUIDE),
            "the opener must not re-fire on later calls"
        );
    }

    /// A conversation asserted on the REQUEST re-arms the ledger; re-stating the
    /// same one does not.
    ///
    /// Drives `call_tool_inner` — the single production funnel — and not
    /// `call_content`, deliberately: the `_meta` read and the adoption both live
    /// on that path, so a `call_content` test would stay green with the entire
    /// wiring deleted. This is the only test here that touches the wire shape.
    #[tokio::test]
    async fn a_conversation_asserted_on_the_request_rearms_the_ledger_once() {
        async fn call(server: &CodeScoutServer, conversation: Option<&str>) -> Vec<String> {
            let mut params = json!({
                "name": "run_command",
                "arguments": {"command": "echo hi"},
            });
            if let Some(id) = conversation {
                let mut meta = serde_json::Map::new();
                meta.insert(
                    crate::tools::session_key::CONVERSATION_META_KEYS[0].to_string(),
                    json!(id),
                );
                params["_meta"] = Value::Object(meta);
            }
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            let out = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap();
            guide_blocks(&out.content)
        }

        let (_dir, server) = make_server().await;

        // 1. The opener fires on the first guide-eligible call of the session.
        assert!(
            !call(&server, None).await.is_empty(),
            "the session opener must fire on the first call"
        );

        // 2. POSITIVE CONTROL. Ordinary dedup holds. Without this assertion the
        //    next step proves nothing: a guide that fired on every call would
        //    satisfy step 3 just as well as a genuine re-arm would.
        assert!(
            call(&server, None).await.is_empty(),
            "a second call in the same conversation must be deduped"
        );

        // 3. A DIFFERENT conversation, asserted on the request. This is the
        //    subagent case: same process, same session id, same connection —
        //    only `_meta` differs, and it is the only thing that can.
        assert!(
            !call(&server, Some("conv-child")).await.is_empty(),
            "a newly asserted conversation must be re-armed"
        );

        // 4. The SAME conversation restated, which is what every subsequent call
        //    from that subagent looks like. Must NOT re-arm.
        assert!(
            call(&server, Some("conv-child")).await.is_empty(),
            "re-stating the same conversation must not re-arm"
        );
    }

    /// NOT "the production funnel": this pins `call_tool_inner`'s own read of
    /// `tool_use_id_from_meta` given a params-level `_meta`, deserialized
    /// directly onto `CallToolRequestParams` — it does not exercise `call_tool`'s
    /// fold (rmcp strips `_meta` into `RequestContext.meta` before `call_tool`
    /// ever hands `req` to `call_tool_inner`, so a real request's `req.meta` is
    /// always `None` here; see the fold's comment in `call_tool`). The wire path
    /// — `_meta` on an actual `tools/call`, folded by `call_tool` — is covered by
    /// `call_tool_records_the_wire_meta_tool_use_id` below.
    #[tokio::test]
    async fn call_tool_inner_records_the_meta_tool_use_id() {
        let (dir, server) = make_server().await;

        let mut params = json!({
            "name": "run_command",
            "arguments": {"command": "echo hi"},
        });
        let mut meta = serde_json::Map::new();
        meta.insert(
            crate::tools::session_key::TOOL_USE_ID_META_KEY.to_string(),
            json!("toolu_srv1"),
        );
        params["_meta"] = Value::Object(meta);
        let req: CallToolRequestParams = serde_json::from_value(params).unwrap();

        server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .unwrap();

        let db = dir.path().join(".codescout").join("usage.db");
        let tool_use_id: Option<String> = rusqlite::Connection::open(db)
            .unwrap()
            .query_row(
                "SELECT tool_use_id FROM tool_calls ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            tool_use_id.as_deref(),
            Some("toolu_srv1"),
            "the meta-asserted tool_use_id must reach the tool_calls row"
        );
    }
    /// The wire path, over rmcp's real transport: `_meta` travels as bytes
    /// through `server.serve(...)`, so rmcp's `WithMeta<P>` deserialization
    /// proxy actually runs and strips `_meta` into `RequestContext.meta` before
    /// `call_tool` ever sees it — the one entry point a hand-built
    /// `CallToolRequestParams` (as in the test above) cannot reach, which is
    /// exactly the defect's blind spot
    /// (docs/issues/archive/2026-09-26-call-tool-inner-reads-meta-from-a-params-field-rmcp-never-fills.md).
    #[tokio::test]
    async fn call_tool_records_the_wire_meta_tool_use_id() {
        let (dir, server) = make_server().await;

        let (client, transport) = tokio::io::duplex(65536);
        let (read_half, write_half) = tokio::io::split(transport);
        // The request MUST travel as bytes through `serve` for rmcp's real
        // `WithMeta<P>` proxy to run — a hand-built `CallToolRequestParams`
        // bypasses that proxy entirely and cannot exercise this defect.
        let serve_task = tokio::spawn(async move {
            let running = server
                .serve((read_half, write_half))
                .await
                .expect("server should start serving over the duplex transport");
            let _ = running.waiting().await;
        });

        // `BufReader` forwards `AsyncWrite` straight through for a type that is
        // both (no buffering on the write side), so the client end needs no
        // split of its own — only the server end, per the transport's own shape.
        let mut client = tokio::io::BufReader::new(client);
        let thirty_s = std::time::Duration::from_secs(30);

        async fn send(w: &mut (impl tokio::io::AsyncWrite + Unpin), msg: &Value) {
            let mut line = msg.to_string();
            line.push('\n');
            tokio::io::AsyncWriteExt::write_all(w, line.as_bytes())
                .await
                .expect("write to duplex transport");
            tokio::io::AsyncWriteExt::flush(w)
                .await
                .expect("flush duplex transport");
        }

        async fn recv_id(r: &mut (impl tokio::io::AsyncBufRead + Unpin), id: u64) -> Value {
            loop {
                let mut line = String::new();
                let n = tokio::io::AsyncBufReadExt::read_line(r, &mut line)
                    .await
                    .expect("read from duplex transport");
                assert!(n > 0, "server closed the transport unexpectedly");
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let v: Value = serde_json::from_str(trimmed).expect("response line is JSON");
                if v.get("id").and_then(|x| x.as_u64()) == Some(id) {
                    return v;
                }
            }
        }

        tokio::time::timeout(
            thirty_s,
            send(
                &mut client,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "initialize",
                    "params": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": {},
                        "clientInfo": {"name": "test", "version": "0.1"}
                    }
                }),
            ),
        )
        .await
        .expect("send initialize should not time out");

        tokio::time::timeout(thirty_s, recv_id(&mut client, 1))
            .await
            .expect("read initialize response should not time out");

        tokio::time::timeout(
            thirty_s,
            send(
                &mut client,
                &json!({
                    "jsonrpc": "2.0",
                    "method": "notifications/initialized",
                    "params": {}
                }),
            ),
        )
        .await
        .expect("send notifications/initialized should not time out");

        // The `_meta` key is the LITERAL string, not `TOOL_USE_ID_META_KEY`: a
        // const-built fixture would drift silently with the const, same reason
        // the neighbouring test above gives for its own literal key.
        tokio::time::timeout(
            thirty_s,
            send(
                &mut client,
                &json!({
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "tools/call",
                    "params": {
                        "name": "run_command",
                        "arguments": {"command": "echo hi"},
                        "_meta": {"claudecode/toolUseId": "toolu_wire1"}
                    }
                }),
            ),
        )
        .await
        .expect("send tools/call should not time out");

        let response = tokio::time::timeout(thirty_s, recv_id(&mut client, 2))
            .await
            .expect("read tools/call response should not time out");
        assert!(
            response.get("error").is_none(),
            "tools/call over the wire returned an error: {response:?}"
        );

        serve_task.abort();

        let db = dir.path().join(".codescout").join("usage.db");
        let tool_use_id: Option<String> = rusqlite::Connection::open(db)
            .unwrap()
            .query_row(
                "SELECT tool_use_id FROM tool_calls ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            tool_use_id.as_deref(),
            Some("toolu_wire1"),
            "the wire-level _meta tool_use_id must reach the tool_calls row through call_tool's fold"
        );
    }

    include!("server/native_context_tests.rs");

    /// `tool_calls.deliveries_json` through the production funnel
    /// (`call_tool_inner`), for the same reason as the test above: a
    /// `UsageRecorder` test cannot see the sink's scope or the fan-out's `record`
    /// call being deleted. Two calls in one conversation, so the second is the
    /// deduplicated one: its fan-out RUNS and delivers nothing, which is `"[]"`,
    /// never NULL.
    #[tokio::test]
    async fn call_tool_inner_records_opener_then_empty_deliveries() {
        use sha2::Digest as _;

        async fn call(server: &CodeScoutServer) -> Vec<rmcp::model::Content> {
            let params = json!({
                "name": "run_command",
                "arguments": {"command": "echo hi"},
            });
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap()
                .content
        }

        let (dir, server) = make_server().await;
        let first = call(&server).await;
        let second = call(&server).await;

        let db = dir.path().join(".codescout").join("usage.db");
        let conn = rusqlite::Connection::open(db).unwrap();
        let rows: Vec<Option<String>> = conn
            .prepare("SELECT deliveries_json FROM tool_calls WHERE tool_name = 'run_command' ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows.len(), 2, "one row per call, got {rows:?}");

        // POSITIVE CONTROL: the opener really rode the first response, so the
        // record below describes a delivery that happened.
        assert!(
            !guide_blocks(&first).is_empty(),
            "the session opener must fire on the first call"
        );
        let entries: Vec<Value> = serde_json::from_str(
            rows[0]
                .as_deref()
                .expect("the first call's fan-out ran, so its row must not be NULL"),
        )
        .unwrap();
        let opener = entries
            .iter()
            .find(|e| e["engine"] == "session-opener")
            .unwrap_or_else(|| panic!("no session-opener entry in {entries:?}"));
        assert_eq!(opener["hint"], true, "the opener's hint is the one kept");
        assert!(
            opener["ledger_keys"]
                .as_array()
                .is_some_and(|k| k.contains(&json!(crate::prompts::SESSION_OPENING_GUIDE))),
            "the opener stamps its topic: {opener}"
        );

        // Record-only: every recorded digest names a block the caller actually
        // received. `recorded` is checked non-empty first, or "every" is vacuous.
        let returned: std::collections::HashSet<String> = first
            .iter()
            .filter_map(|c| c.as_text())
            .map(|t| hex::encode(sha2::Sha256::digest(t.text.as_bytes())))
            .collect();
        let recorded: Vec<String> = entries
            .iter()
            .flat_map(|e| e["blocks"].as_array().cloned().unwrap_or_default())
            .filter_map(|b| b["sha256"].as_str().map(str::to_string))
            .collect();
        assert!(!recorded.is_empty(), "the opener recorded no block digest");
        for sha in &recorded {
            assert!(
                returned.contains(sha),
                "recorded digest {sha} matches no block in the response"
            );
        }

        // The deduplicated call: nothing rode it, and its row says so explicitly.
        assert!(
            guide_blocks(&second).is_empty(),
            "a second call in the same conversation must be deduped"
        );
        assert_eq!(
            rows[1].as_deref(),
            Some("[]"),
            "the fan-out ran and delivered nothing: \"[]\", not NULL and not an empty claim"
        );
    }

    /// A principal stamped into the ARGUMENTS re-arms the ledger; re-stating the
    /// same one does not.
    ///
    /// Sibling of the `_meta` test above, and it exists separately for the reason
    /// that law keeps earning: a unit test on `principal_from_arguments` cannot
    /// catch a `call_tool_inner` that routes around it. The extraction and the
    /// adoption are two sites, and only this one asserts they are connected —
    /// deleting the `principal_from_arguments` call from `call_tool_inner` leaves
    /// every `session_key` unit test green and kills steps 3 and 4 here.
    ///
    /// Unlike the `_meta` tier, this path is **live**: measured 2026-09-14, a
    /// subagent's `PreToolUse` payload carries `agent_id` and `agent_type` while a
    /// parent's carries neither, so a companion hook can stamp a conversation-unique
    /// token today. See `docs/trackers/ledgers/adr/2026-11-23-a-subagent-is-a-principal-its-identity-is-the-session-id.md`.
    #[tokio::test]
    async fn a_principal_stamped_into_the_arguments_rearms_the_ledger_once() {
        async fn call(server: &CodeScoutServer, principal: Option<&str>) -> Vec<String> {
            let mut arguments = serde_json::Map::new();
            arguments.insert("command".to_string(), json!("echo hi"));
            if let Some(p) = principal {
                arguments.insert(
                    crate::tools::session_key::PRINCIPAL_ARG_KEY.to_string(),
                    json!(p),
                );
            }
            let params = json!({
                "name": "run_command",
                "arguments": Value::Object(arguments),
            });
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            let out = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .expect(
                    "a stamped call must still execute — the stamp is stripped before dispatch",
                );
            guide_blocks(&out.content)
        }

        let (_dir, server) = make_server().await;

        // 1. The opener fires on the first guide-eligible call of the session.
        assert!(
            !call(&server, None).await.is_empty(),
            "the session opener must fire on the first call"
        );

        // 2. POSITIVE CONTROL. Without it, step 3 proves nothing: a guide that
        //    fired on every call would satisfy step 3 just as well as a re-arm.
        assert!(
            call(&server, None).await.is_empty(),
            "a second call from the same principal must be deduped"
        );

        // 3. A subagent's first call. Same process, same session id, same
        //    connection — only the stamp differs, and it is the only thing that can.
        assert!(
            !call(&server, Some("sess-1/agent-a")).await.is_empty(),
            "a newly asserted principal must be re-armed"
        );

        // 4. That subagent's SECOND call, which is what all its later calls look
        //    like. Must NOT re-arm, or the ledger over-delivers on every call —
        //    the exact failure that keying on a per-CALL token would produce.
        assert!(
            call(&server, Some("sess-1/agent-a")).await.is_empty(),
            "re-stating the same principal must not re-arm"
        );

        // 5. A CONCURRENT sibling subagent. Distinct principal, so it re-arms —
        //    and this is the case no arrival-order scheme could serve, because
        //    agent-a is still live and interleaved with it.
        assert!(
            !call(&server, Some("sess-1/agent-b")).await.is_empty(),
            "a second concurrent principal must be re-armed independently"
        );
    }

    /// A subagent that moves the default is named to its PARENT, through the real
    /// dispatch — and the activation guard tells a parent from its subagent.
    ///
    /// Two sites, so a test of each alone proves nothing: `call_tool_inner` must hand
    /// the stamped principal to the tools (`scope_caller`), and the tools must read it
    /// (`current_caller`). Deleting the `scope_caller` call leaves every `Agent` unit
    /// test green and kills every assertion here.
    ///
    /// Before this, `note_activation` read `CLAUDE_CODE_SESSION_ID` — one value for the
    /// whole process — so step 2's warning never fired under Claude Code, and the harmed
    /// party (step 3) was never told at all.
    #[tokio::test]
    async fn a_subagent_moving_the_default_is_reported_to_the_parent_via_the_stamped_principal() {
        async fn call(
            server: &CodeScoutServer,
            tool: &str,
            mut arguments: Value,
            principal: Option<&str>,
        ) -> String {
            if let Some(p) = principal {
                arguments[crate::tools::session_key::PRINCIPAL_ARG_KEY] = json!(p);
            }
            let req: CallToolRequestParams =
                serde_json::from_value(json!({"name": tool, "arguments": arguments})).unwrap();
            let out = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .expect("dispatch");
            out.content
                .iter()
                .filter_map(|c| c.as_text().map(|t| t.text.clone()))
                .collect::<Vec<_>>()
                .join("\n")
        }
        let activate = |dir: &tempfile::TempDir| json!({"action": "activate", "path": dir.path(), "read_only": false});

        let (home, server) = make_server().await;
        // The "rapid switch" verdict is decided by wall-clock time between two activations. Install
        // a window no loaded host can outlast, so a slow second activation cannot turn the notice
        // this test asserts into silence. The pure `concurrent_switch_warning` tests pin only that
        // a switch well inside a window warns and one far outside it does not; neither the `<`
        // boundary nor the production 5 s constant is pinned by them.
        server
            .agent
            .set_activation_window_for_test(std::time::Duration::from_secs(24 * 3600));
        let (f1, f2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());

        // 1. The parent (unstamped) activates a foreign root, as the documented
        //    cross-project pattern does. Nothing is displaced FOR the parent.
        let out = call(&server, "workspace", activate(&f1), None).await;
        assert!(
            !out.contains("concurrent_activation_warning"),
            "first move, nobody to race: {out}"
        );

        // 2. A stamped subagent moves it again, rapidly. Parent and subagent share the
        //    process and its session id, so only the stamp can tell them apart.
        let out = call(&server, "workspace", activate(&f2), Some("sess-1/agent-a")).await;
        assert!(
            out.contains("concurrent_activation_warning"),
            "a subagent displacing its parent inside the window must warn the switcher: {out}"
        );

        // 2b. A PINNED call names its own tree, so nothing was resolved by default and
        //     there is nothing to disclose. It must also not CONSUME the notice owed to
        //     the parent's next unpinned call (step 3 proves that).
        let out = call(
            &server,
            "run_command",
            json!({"command": "echo hi", "workspace": home.path()}),
            None,
        )
        .await;
        assert!(
            !out.contains("sess-1/agent-a"),
            "a pinned call resolved nothing by default: {out}"
        );

        // 3. THE HARMED PARTY. The parent's next unpinned call resolves against the
        //    subagent's root, and must hear who moved it.
        let out = call(&server, "run_command", json!({"command": "echo hi"}), None).await;
        assert!(
            out.contains("sess-1/agent-a") && out.contains("workspace=<absolute path>"),
            "the parent must be told which principal moved the default, and the pin \
             that fixes it: {out}"
        );

        // 4. Once per move.
        let out = call(&server, "run_command", json!({"command": "echo hi"}), None).await;
        assert!(
            !out.contains("sess-1/agent-a"),
            "the same move is not repeated to the same caller: {out}"
        );

        // 5. The mover is never told. POSITIVE CONTROL for step 3: without it, a notice
        //    that fires for nobody would satisfy step 4 just as well as dedup does.
        let out = call(
            &server,
            "run_command",
            json!({"command": "echo hi"}),
            Some("sess-1/agent-a"),
        )
        .await;
        assert!(
            !out.contains("workspace=<absolute path>"),
            "the principal that moved the default must not be told someone else did: {out}"
        );
        let out = call(
            &server,
            "run_command",
            json!({"command": "echo hi"}),
            Some("sess-1/agent-b"),
        )
        .await;
        assert!(
            out.contains("sess-1/agent-a"),
            "a sibling that did not move it is owed the notice: {out}"
        );
    }

    /// `make_server`, with a discoverable sub-project (`packages/api`, id `api`) written
    /// BEFORE the agent is built — discovery runs at construction, so a project created
    /// afterwards is invisible to the session.
    async fn make_server_with_subproject() -> (tempfile::TempDir, CodeScoutServer) {
        let dir = tempfile::Builder::new().prefix(".tmp").tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let sub = dir.path().join("packages").join("api");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            sub.join("package.json"),
            r#"{"name":"api","scripts":{"build":"tsc"}}"#,
        )
        .unwrap();
        let ws_path = dir.path().join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();
        let env = ServerEnv {
            session_id_explicit: Some(uuid::Uuid::new_v4().to_string()),
            librarian: crate::librarian::LibrarianEnv {
                workspace: Some(ws_path),
                db: Some(dir.path().join("librarian.db")),
                ..Default::default()
            },
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
        (dir, server)
    }

    /// One dispatch through the real `call_tool_inner`, every content block as text.
    async fn dispatch_text(
        server: &CodeScoutServer,
        tool: &str,
        arguments: Value,
        principal: Option<&str>,
    ) -> String {
        dispatch_blocks(server, tool, arguments, principal)
            .await
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The same dispatch with the blocks left as the client receives them. `dispatch_text`
    /// joins with "\n", which is exactly the separator a seam check must not be given.
    async fn dispatch_blocks(
        server: &CodeScoutServer,
        tool: &str,
        mut arguments: Value,
        principal: Option<&str>,
    ) -> Vec<rmcp::model::Content> {
        if let Some(p) = principal {
            arguments[crate::tools::session_key::PRINCIPAL_ARG_KEY] = json!(p);
        }
        let req: CallToolRequestParams =
            serde_json::from_value(json!({"name": tool, "arguments": arguments})).unwrap();
        server
            .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
            .await
            .expect("dispatch")
            .content
    }

    /// A subagent that switches PROJECTS BY ID inside the home workspace moves where
    /// unpinned calls resolve exactly as a path activation does, so its parent is owed
    /// the same notice. `activate_within_workspace` skipped `note_activation`, so that
    /// move was never recorded and never reported.
    #[tokio::test]
    async fn a_subagent_switching_projects_by_id_is_reported_to_the_parent() {
        let (home, server) = make_server_with_subproject().await;
        // See the first subagent-notice test: pin the window so wall-clock delay between the two
        // activations cannot decide the verdict.
        server
            .agent
            .set_activation_window_for_test(std::time::Duration::from_secs(24 * 3600));
        let activate = |path: &str| json!({"action": "activate", "path": path, "read_only": false});

        // The parent activates home explicitly, as an ordinary session does; it moves
        // nothing (home is already the default).
        dispatch_text(
            &server,
            "workspace",
            activate(home.path().to_str().unwrap()),
            None,
        )
        .await;

        let out = dispatch_text(
            &server,
            "workspace",
            activate("api"),
            Some("sess-1/agent-a"),
        )
        .await;
        assert!(
            out.contains("concurrent_activation_warning"),
            "a by-id switch by a different principal inside the window must warn the switcher: {out}"
        );

        let out = dispatch_text(&server, "run_command", json!({"command": "echo hi"}), None).await;
        // Separators differ by platform (and JSON doubles a Windows backslash), so compare with
        // every `/` and `\` removed: `sess-1/agent-a` and `packages/api` stay adjacent words.
        let flat = out.replace(['/', '\\'], "");
        assert!(
            flat.contains("sess-1agent-a") && flat.contains("packagesapi"),
            "the parent must be told the by-id switch moved it, and to where: {out}"
        );

        // Back at the workspace root by id: nothing is displaced any more.
        dispatch_text(
            &server,
            "workspace",
            activate(crate::workspace::ROOT_PROJECT_ID),
            Some("sess-1/agent-a"),
        )
        .await;
        let out = dispatch_text(
            &server,
            "run_command",
            json!({"command": "echo hi"}),
            Some("sess-1/agent-b"),
        )
        .await;
        assert!(
            !out.contains("workspace=<absolute path>"),
            "default is home again: {out}"
        );
    }

    /// The harmed party's FIRST signal used to be the gate's refusal, which carries
    /// nothing about who moved the default. A write refused because a subagent's
    /// read-only activation is now the default must name that subagent.
    /// docs/issues/archive/2026-10-16-a-write-refused-by-the-gate-carries-no-displaced-default-notice.md
    #[tokio::test]
    async fn a_write_refused_by_the_gate_names_the_principal_that_moved_the_default() {
        let (_home, server) = make_server().await;
        let foreign = tempfile::tempdir().unwrap();

        // The subagent activates a foreign root with no `read_only`: foreign defaults ro.
        dispatch_text(
            &server,
            "workspace",
            json!({"action": "activate", "path": foreign.path()}),
            Some("sess-1/agent-a"),
        )
        .await;

        // POSITIVE CONTROL for the whole test: the call IS refused by the gate.
        let out = dispatch_text(
            &server,
            "create_file",
            json!({"path": "x.txt", "content": "hi"}),
            None,
        )
        .await;
        assert!(
            out.to_lowercase().contains("disabled") || out.to_lowercase().contains("read-only"),
            "the unpinned write must be refused by the gate: {out}"
        );
        assert!(
            out.contains("sess-1/agent-a") && out.contains("workspace=<absolute path>"),
            "the refusal must name who moved the default and the pin that fixes it: {out}"
        );

        // Spent: the next unpinned call does not repeat it.
        let out = dispatch_text(&server, "run_command", json!({"command": "echo hi"}), None).await;
        assert!(!out.contains("sess-1/agent-a"), "told once: {out}");

        // The mover's own refused write is not told it moved the default.
        let out = dispatch_text(
            &server,
            "create_file",
            json!({"path": "y.txt", "content": "hi"}),
            Some("sess-1/agent-a"),
        )
        .await;
        assert!(!out.contains("workspace=<absolute path>"), "{out}");
    }

    /// The notice a refused write carries (`call_tool_inner`'s early return, which pushes
    /// onto the refusal's own content) is a block appended to the refusal text, so it is a
    /// seam of its own. `dispatch_text` joins with "\n" and cannot see it.
    /// docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
    #[tokio::test]
    async fn the_displaced_notice_on_a_refused_write_starts_on_its_own_line() {
        let (_home, server) = make_server().await;
        let foreign = tempfile::tempdir().unwrap();
        dispatch_text(
            &server,
            "workspace",
            json!({"action": "activate", "path": foreign.path()}),
            Some("sess-1/agent-a"),
        )
        .await;

        let blocks = dispatch_blocks(
            &server,
            "create_file",
            json!({"path": "x.txt", "content": "hi"}),
            None,
        )
        .await;
        let texts: Vec<String> = blocks
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect();
        // Premise: the notice is its OWN block behind the refusal text.
        assert!(
            texts.len() >= 2 && texts[1..].iter().any(|t| t.contains("sess-1/agent-a")),
            "premise: the notice must ride a block of its own: {texts:?}"
        );
        assert!(
            crate::tools::guide_emit::seam_defects(&blocks).is_empty(),
            "{:?}",
            crate::tools::guide_emit::seam_defects(&blocks)
        );
    }

    /// A parent's call after a subagent's restores the PARENT's own ledger,
    /// rather than leaving it served from its child's.
    ///
    /// This is `context-injection-session-log:F-3`, and it is the reason the
    /// parked-ledger map exists at all. Adopting a principal without it fixes the
    /// subagent and moves the starvation to the parent: `rekey` clears `emitted`,
    /// a parent's call asserts nothing, so nothing keys back and the parent is
    /// suppressed on every topic its child consumed.
    ///
    /// **The subagent calls FIRST here, and that ordering is the whole test.**
    /// With the parent served first, both the old and new behaviours dedupe at
    /// every later step — the two converge, and the test would pass against the
    /// defect. Serving the subagent first is what makes the parent's very first
    /// call the one that must not be suppressed, which only restoration can do.
    #[tokio::test]
    async fn a_parent_call_after_a_subagent_restores_the_parents_own_ledger() {
        async fn call(server: &CodeScoutServer, principal: Option<&str>) -> Vec<String> {
            let mut arguments = serde_json::Map::new();
            arguments.insert("command".to_string(), json!("echo hi"));
            if let Some(p) = principal {
                arguments.insert(
                    crate::tools::session_key::PRINCIPAL_ARG_KEY.to_string(),
                    json!(p),
                );
            }
            let params = json!({
                "name": "run_command",
                "arguments": Value::Object(arguments),
            });
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            let out = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap();
            guide_blocks(&out.content)
        }

        let (_dir, server) = make_server().await;

        // 1. The SUBAGENT is served first, before the parent has received anything.
        assert!(
            !call(&server, Some("sess-1/agent-a")).await.is_empty(),
            "a subagent's first call must be served"
        );

        // 2. THE ASSERTION THIS TEST EXISTS FOR. The parent has still never been
        //    served. Without the parked map the ledger is keyed to agent-a, whose
        //    delivered-set already holds the opener, and the parent is silently
        //    suppressed on a guide it has not received a byte of.
        assert!(
            !call(&server, None).await.is_empty(),
            "the parent must not be suppressed by what its subagent consumed"
        );

        // 3. POSITIVE CONTROL. The parent's own dedup must still work, or step 2
        //    would be satisfied by a ledger that simply re-arms on every call.
        assert!(
            call(&server, None).await.is_empty(),
            "the parent's second call must dedupe"
        );

        // 4. The subagent returns. Its ledger was PARKED at step 2, so it must be
        //    restored and deduped — not re-armed as a newly-seen principal.
        assert!(
            call(&server, Some("sess-1/agent-a")).await.is_empty(),
            "a returning principal must be restored, not re-armed"
        );
    }

    /// A subagent principal returning after the codescout SERVER PROCESS
    /// itself restarted — not merely after another principal's call within
    /// the same process — must be restored from its on-disk ledger file,
    /// not treated as never-served.
    ///
    /// `docs/issues/archive/2026-09-24-rekey-never-consults-the-on-disk-ledger-of-the-principal-it-targets.md`.
    /// `parked_ledgers` is in-memory only and empty at construction, so a
    /// fresh process has nothing parked for ANY principal that isn't the
    /// base session — even one with a rich, previously-persisted history.
    /// Two SEPARATE `CodeScoutServer`s sharing one `guide_hints_dir` and one
    /// session id is what distinguishes this from
    /// `a_parent_call_after_a_subagent_restores_the_parents_own_ledger`
    /// above, which tests one process's in-memory park/restore and cannot
    /// see a restart at all.
    #[tokio::test]
    async fn a_subagent_returning_after_a_server_restart_is_restored_from_its_on_disk_ledger() {
        async fn call(server: &CodeScoutServer, principal: Option<&str>) -> Vec<String> {
            let mut arguments = serde_json::Map::new();
            arguments.insert("command".to_string(), json!("echo hi"));
            if let Some(p) = principal {
                arguments.insert(
                    crate::tools::session_key::PRINCIPAL_ARG_KEY.to_string(),
                    json!(p),
                );
            }
            let params = json!({
                "name": "run_command",
                "arguments": Value::Object(arguments),
            });
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            let out = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .unwrap();
            guide_blocks(&out.content)
        }

        async fn server_at(
            dir: &std::path::Path,
            session_id: &str,
            ws_path: &std::path::Path,
        ) -> CodeScoutServer {
            let env = ServerEnv {
                session_id_explicit: Some(session_id.to_string()),
                librarian: crate::librarian::LibrarianEnv {
                    workspace: Some(ws_path.to_path_buf()),
                    db: Some(dir.join("librarian.db")),
                    ..Default::default()
                },
                ..test_env(dir)
            };
            let agent = crate::agent::Agent::new(Some(dir.to_path_buf()))
                .await
                .unwrap();
            let lsp = LspManager::new_arc();
            CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await
        }

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let ws_path = dir.path().join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();
        let session_id = uuid::Uuid::new_v4().to_string();
        let principal = format!("{session_id}/agent-a");

        // 1. FIRST PROCESS. The subagent is served, accumulating real
        //    on-disk history under its principal key.
        let server_a = server_at(dir.path(), &session_id, &ws_path).await;
        assert!(
            !call(&server_a, Some(&principal)).await.is_empty(),
            "a subagent's first call must be served"
        );
        drop(server_a); // the process exits — parked_ledgers dies with it

        // 2. SECOND PROCESS, same session id, same guide_hints_dir —
        //    simulates a restart (`/mcp` reconnect, crash, sleep/wake).
        //    Its `parked_ledgers` starts empty; nothing in THIS process
        //    remembers serving agent-a.
        let server_b = server_at(dir.path(), &session_id, &ws_path).await;

        // 3. THE ASSERTION THIS TEST EXISTS FOR. agent-a already has a
        //    populated on-disk ledger file from step 1. It must be
        //    restored, not re-armed just because this process is new.
        assert!(
            call(&server_b, Some(&principal)).await.is_empty(),
            "a principal with existing on-disk history must not be re-armed just because this process never served it"
        );
    }

    /// The opener defers the calling tool's own topic by one call — it must not
    /// consume it. Without this, a session opening with `artifact` would never
    /// receive the librarian guide at all.
    #[tokio::test]
    async fn session_opener_defers_but_does_not_consume_the_tools_topic() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        let tool = tool_by_name(&server, "doc");
        let first = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&first)
                .unwrap_or_default()
                .contains(crate::prompts::SESSION_OPENING_GUIDE),
            "first call opens the session"
        );
        let second = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&second)
                .unwrap_or_default()
                .contains("librarian"),
            "the tool's own guide must still arrive, one call later"
        );
    }

    /// The §5 predicate. A ledger holding other topics but NOT the bootstrap
    /// must still fire the opener. Under the old `is_empty()` trigger this is
    /// false — which is why a surgical re-arm would inject nothing.
    #[tokio::test]
    async fn opener_fires_when_bootstrap_absent_from_a_nonempty_set() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);

        // Seed a non-empty ledger that deliberately lacks the bootstrap topic.
        {
            let live = server.live_ledger();
            let mut led = live.lock();
            led.insert("librarian".to_string());
            led.insert("progressive-disclosure".to_string());
            assert!(!led.is_empty());
            assert!(!led.contains(crate::prompts::SESSION_OPENING_GUIDE));
        }

        let tool = tool_by_name(&server, "run_command");
        let result = tool
            .call_content(json!({"command": "echo hi"}), &ctx)
            .await
            .unwrap();

        assert!(
            content_carries_guide_body(&result, crate::prompts::SESSION_OPENING_GUIDE),
            "a ledger without the bootstrap topic must re-open the session, \
             even though it is not empty"
        );
    }

    /// Retires a latent bug: an explicit get_guide as the session's first call
    /// made the set non-empty and suppressed the opener for the whole session.
    #[tokio::test]
    async fn explicit_get_guide_first_does_not_suppress_the_opener() {
        // Retires a latent bug: `GetGuide::call` inserts the requested topic
        // into the ledger BEFORE `call_content`'s opener check runs (it runs
        // via `self.call()`, which executes first in `call_content`). Under
        // the old `is_empty()` trigger that insert alone made the ledger
        // non-empty, so the opener never fired on this call — and, since
        // `is_empty()` never turns true again on its own, never fired for
        // the REST OF THE SESSION either.
        //
        // Under the new `!contains(bootstrap)` predicate the ledger is
        // non-empty (it holds "librarian") but still lacks the bootstrap
        // topic specifically, so the SAME call_content invocation that just
        // inserted "librarian" also fires the opener — deterministically,
        // because the ledger check runs after `self.call()` returns within
        // one invocation. So the guide body lands on THIS first call's own
        // response, not a later one. Verified empirically: asserting on the
        // second (`run_command`) call's content fails even with the fix
        // applied, because the opener already fired and deduped by then.
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);

        let guide = tool_by_name(&server, "get_guide");
        let first = guide
            .call_content(json!({"topic": "librarian"}), &ctx)
            .await
            .unwrap();

        assert!(
            content_carries_guide_body(&first, crate::prompts::SESSION_OPENING_GUIDE),
            "an explicit get_guide must not consume the session opener — the \
             bootstrap guide must still ride out, on this very call"
        );

        // Corollary: having fired once, it must not re-fire on the next call
        // (same dedup as every other topic).
        let tool = tool_by_name(&server, "run_command");
        let second = tool
            .call_content(json!({"command": "echo hi"}), &ctx)
            .await
            .unwrap();
        assert!(
            !content_carries_guide_body(&second, crate::prompts::SESSION_OPENING_GUIDE),
            "the opener must not re-fire once already delivered"
        );
    }

    /// Regression for docs/issues/archive/2026-06-01-librarian-adapter-stale-is-write.md:
    /// LibrarianAdapter::is_write matched dead tool names, so every librarian tool
    /// classified as a read and the main server's write-guard never engaged for
    /// catalog mutations. Pins the real names + per-action classification.
    #[tokio::test]
    async fn is_write_call_classifies_librarian_surface() {
        let (_dir, server) = make_server().await;
        // artifact: mutating actions write; queries read.
        assert!(server.is_write_call("doc", &json!({"action": "create"})));
        assert!(server.is_write_call("doc", &json!({"action": "update"})));
        assert!(server.is_write_call("doc", &json!({"action": "move"})));
        assert!(server.is_write_call("doc", &json!({"action": "delete"})));
        assert!(server.is_write_call("doc", &json!({"action": "link"})));
        assert!(!server.is_write_call("doc", &json!({"action": "find"})));
        assert!(!server.is_write_call("doc", &json!({"action": "get"})));
        assert!(!server.is_write_call("doc", &json!({"action": "graph"})));
        assert!(!server.is_write_call("doc", &json!({"action": "state_at"})));
        // doc(event_create/event_list): create writes, list reads (folded from
        // the deleted `artifact_event` tool in Task 4).
        assert!(server.is_write_call("doc", &json!({"action": "event_create"})));
        assert!(!server.is_write_call("doc", &json!({"action": "event_list"})));
        // doc(action="augment") always writes (no read action) — folded from the
        // deleted `artifact_augment` tool in Task 5.
        assert!(server.is_write_call("doc", &json!({"action": "augment", "id": "x"})));
        // doc's gather/list_stale (folded in from the deleted artifact_refresh
        // tool) are read-only.
        assert!(!server.is_write_call("doc", &json!({"action": "gather", "id": "x"})));
        assert!(!server.is_write_call("doc", &json!({"action": "list_stale"})));
        // librarian: reindex + (default) audit_doc_refs write; the rest read.
        assert!(server.is_write_call("librarian", &json!({"action": "reindex"})));
        assert!(server.is_write_call("librarian", &json!({"action": "audit_doc_refs"})));
        assert!(!server.is_write_call(
            "librarian",
            &json!({"action": "audit_doc_refs", "emit_tracker": false})
        ));
        assert!(!server.is_write_call("librarian", &json!({"action": "context"})));
        assert!(!server.is_write_call("librarian", &json!({"action": "doctor"})));
        assert!(!server.is_write_call("librarian", &json!({"action": "tracker_design"})));
        assert!(server.is_write_call("librarian", &json!({"action": "legibility_scan"})));
        assert!(server.is_write_call(
            "librarian",
            &json!({"action": "legibility_scan", "write": true})
        ));
        assert!(!server.is_write_call(
            "librarian",
            &json!({"action": "legibility_scan", "write": false})
        ));
        // link_scan is READ-default — the polarity inverse of legibility_scan.
        assert!(!server.is_write_call("librarian", &json!({"action": "link_scan"})));
        assert!(server.is_write_call("librarian", &json!({"action": "link_scan", "write": true})));
        assert!(!server.is_write_call("librarian", &json!({"action": "link_scan", "write": false})));
    }

    #[tokio::test]
    async fn second_artifact_call_no_hint() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "doc");
        let _ = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        let result = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&result).is_none(),
            "second call must not re-emit the hint"
        );
    }

    #[tokio::test]
    /// Updated for Task 8 (`feat(guides): emit section slices for declaring
    /// topics, preamble on no match`). `librarian` now declares `serves:`
    /// sections (Phase 1's only declaring topic), so an `artifact.find` call —
    /// which matches `## Filter Syntax`'s declaration — receives that ONE
    /// section, not the whole ~20 KB librarian body. This assertion is a
    /// deliberate behaviour change, not a relaxed regression: the whole-body
    /// append this test used to check is exactly what section grain replaces.
    async fn first_artifact_call_appends_librarian_guide_body_v2() {
        // V2 hard-injection: first call to a tool whose relevant_guide_topic
        // returns Some("librarian") gets a SECOND Content block. For a
        // declaring topic that block is the matching section, wrapped in
        // `<!-- auto-injected get_guide('librarian') § <heading> ... -->`
        // markers, not the whole guide body.
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "doc");
        let result = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        assert_eq!(
            result.len(),
            2,
            "expected 2 content blocks on first librarian-topic call (primary + auto-injected guide section), got {}",
            result.len()
        );
        let second = result[1].as_text().expect("second block must be text");
        assert!(
            second
                .text
                .contains("<!-- auto-injected get_guide('librarian') § Filter Syntax"),
            "second block missing the section-scoped auto-inject opening marker: {:?}",
            &second.text[..second.text.len().min(200)]
        );
        assert!(
            second
                .text
                .contains("<!-- end auto-injected get_guide('librarian') § Filter Syntax -->"),
            "second block missing the section-scoped auto-inject closing marker"
        );
        assert!(
            second.text.contains("doc.find"),
            "second block should contain the Filter Syntax section (mentions 'doc.find')"
        );
        let whole = crate::prompts::topic_body("librarian").unwrap();
        assert!(
            second.text.len() < whole.len() / 4,
            "delivered {} B of a {} B guide — section grain is not engaged",
            second.text.len(),
            whole.len()
        );
    }

    #[tokio::test]
    async fn second_artifact_call_no_guide_body_block_v2() {
        // V2: dedup applies — second call within the same session does NOT
        // re-append the guide body block. Only the primary response block.
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "doc");
        let _ = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        let result = tool
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        assert_eq!(
            result.len(),
            1,
            "second call must not re-inject the guide body block, got {} blocks",
            result.len()
        );
    }

    /// Pre-Task-8 name retained; behaviour updated deliberately for section-grain
    /// (Task 8, `feat(guides): emit section slices for declaring topics, preamble
    /// on no match`). Before that change, `librarian` was delivered as one whole
    /// topic gated on a bare `"librarian"` ledger key, so ANY second
    /// librarian-topic tool call in the same session — regardless of shape — hit
    /// the same key and got nothing. `librarian.md` declares
    /// `doc.event_create, doc.event_list` (a section distinct from `doc.find`'s),
    /// so under section grain a genuinely different declared shape now
    /// legitimately delivers its own section once; only a REPEAT of the same
    /// shape delivers nothing. The old blanket "no hint" assertion is now false
    /// by design, not a regression. Task 4 folded `artifact_event` into `doc`
    /// (`action="event_list"`), so both calls now go through the single `doc`
    /// tool handle instead of two distinct tools.
    #[tokio::test]
    async fn a_distinct_declared_shape_delivers_its_own_section_but_a_repeat_does_not() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let doc = tool_by_name(&server, "doc");
        let _ = doc
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        let first = doc
            .call_content(
                json!({"action": "event_list", "id": "0123456789abcdef"}),
                &ctx,
            )
            .await
            .unwrap();
        // `extract_hint` only proves SOMETHING shipped — the `_guide_hint`
        // field fires for a matched section AND for the preamble fallback
        // alike, so it cannot tell "doc.event_list matched its declared
        // section" apart from "no section matched, here's the preamble".
        // Deleting `librarian.md`'s `<!-- serves: doc.event_create,
        // doc.event_list -->` declaration would leave this assertion
        // green while its stated claim ("delivers its own section") went
        // false. Assert on the actual section marker instead.
        let first_guide = guide_blocks(&first).join("");
        assert!(
            first_guide.contains("§ doc — Event Log"),
            "a distinct declared shape (doc.event_list) must deliver its own \
             `doc — Event Log` section, even though a differently-shaped \
             librarian-topic call already fired this session; got: {}",
            first_guide.chars().take(400).collect::<String>()
        );
        let second = doc
            .call_content(
                json!({"action": "event_list", "id": "0123456789abcdef"}),
                &ctx,
            )
            .await
            .unwrap();
        assert!(
            extract_hint(&second).is_none(),
            "repeating the SAME shape must not re-emit the hint"
        );
    }

    #[tokio::test]
    /// Re-activating the SAME project must leave the ledger alone. This is the
    /// saving: today every activate wipes ~10 guide bodies out of the ledger and
    /// they all re-inject on the next call.
    ///
    /// Checks BOTH a non-project-scoped topic (`librarian`) and the
    /// project-scoped one (`SESSION_OPENING_GUIDE`) via `content_carries_guide_body`
    /// on the activate response itself — not a post-call `ledger.contains` check,
    /// which an inverted `switched` would pass anyway: if the bug wrongly re-armed
    /// the bootstrap topic, the opener would fire on THIS response and immediately
    /// re-insert it, making a post-call `contains` check blind to the mutation.
    async fn activate_same_project_keeps_hints() {
        let (dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        ctx.guide_hints_emitted.lock().set_rendezvous_active(true);
        ctx.guide_hints_emitted
            .lock()
            .insert("librarian".to_string());
        ctx.guide_hints_emitted
            .lock()
            .insert(crate::prompts::SESSION_OPENING_GUIDE.to_string());

        let workspace = tool_by_name(&server, "workspace");
        let result = workspace
            .call_content(
                json!({"action": "activate", "path": dir.path().to_str().unwrap()}),
                &ctx,
            )
            .await
            .unwrap();

        assert!(
            ctx.guide_hints_emitted.lock().contains("librarian"),
            "re-activating the SAME project must not clear the ledger"
        );
        assert!(
            !content_carries_guide_body(&result, crate::prompts::SESSION_OPENING_GUIDE),
            "re-activating the SAME project must not re-arm the project-scoped topic \
             either — a same-project activation is not a switch"
        );
    }

    #[tokio::test]
    /// A genuine project switch re-arms the project-scoped topic and NOTHING
    /// else — the tool-contract guides the model already holds must survive.
    /// The bootstrap re-arm and the session-opener check both run inside this
    /// one `call_content` invocation, so the opener's guide body must ride out
    /// on THIS activate response — asserted directly via
    /// `content_carries_guide_body`, not the `_guide_hint` field (which never
    /// reaches the wire for a text-form tool, and `workspace` renders text via
    /// `format_compact`).
    async fn activate_different_project_rearms_bootstrap_only() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        ctx.guide_hints_emitted.lock().set_rendezvous_active(true);
        ctx.guide_hints_emitted
            .lock()
            .insert(crate::prompts::SESSION_OPENING_GUIDE.to_string());
        ctx.guide_hints_emitted
            .lock()
            .insert("librarian".to_string());

        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(other.path().join(".codescout")).unwrap();

        let workspace = tool_by_name(&server, "workspace");
        let result = workspace
            .call_content(
                json!({"action": "activate", "path": other.path().to_str().unwrap()}),
                &ctx,
            )
            .await
            .unwrap();

        assert!(
            content_carries_guide_body(&result, crate::prompts::SESSION_OPENING_GUIDE),
            "a genuine project switch must re-arm the project-scoped bootstrap topic, \
             and the opener must fire on this very activate response"
        );
        assert!(
            ctx.guide_hints_emitted.lock().contains("librarian"),
            "a project switch must not touch tool-contract topics the model already holds"
        );
    }

    #[tokio::test]
    /// The bare-project-id focus switch returns early via
    /// `activate_within_workspace` and must not touch the ledger at all.
    async fn subproject_focus_switch_does_not_rearm() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let sub = dir.path().join("packages").join("api");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            sub.join("package.json"),
            r#"{"name":"api","scripts":{"build":"tsc"}}"#,
        )
        .unwrap();
        let ws_path = dir.path().join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();

        let env = ServerEnv {
            session_id_explicit: Some(uuid::Uuid::new_v4().to_string()),
            librarian: crate::librarian::LibrarianEnv {
                workspace: Some(ws_path),
                db: Some(dir.path().join("librarian.db")),
                ..Default::default()
            },
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        let ctx = shared_ctx(&server);
        ctx.guide_hints_emitted
            .lock()
            .insert("librarian".to_string());

        let workspace = tool_by_name(&server, "workspace");
        let _ = workspace
            .call_content(json!({"action": "activate", "path": "api"}), &ctx)
            .await
            .unwrap();

        assert!(
            ctx.guide_hints_emitted.lock().contains("librarian"),
            "a bare-project-id focus switch must not touch the ledger at all"
        );
    }

    #[tokio::test]
    /// F-52 regression: the comparand must be `default_workspace_root`, not
    /// `Agent::project_root()` (== `focused_project_root()`). Focusing a
    /// sub-project via `activate_within_workspace` never touches
    /// `default_workspace_root` — only `ws.focused` — so a later
    /// re-activation of the WORKSPACE ROOT is still the SAME project by that
    /// measure. `project_root()` would disagree (it'd report the focused
    /// sub-project as "current"), reading the root re-activation as a switch
    /// and wrongly re-arming the bootstrap topic.
    async fn root_reactivation_with_subproject_focused_does_not_rearm() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let sub = dir.path().join("packages").join("api");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            sub.join("package.json"),
            r#"{"name":"api","scripts":{"build":"tsc"}}"#,
        )
        .unwrap();
        let ws_path = dir.path().join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();

        let env = ServerEnv {
            session_id_explicit: Some(uuid::Uuid::new_v4().to_string()),
            librarian: crate::librarian::LibrarianEnv {
                workspace: Some(ws_path),
                db: Some(dir.path().join("librarian.db")),
                ..Default::default()
            },
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        let ctx = shared_ctx(&server);
        let workspace = tool_by_name(&server, "workspace");

        // Focus the sub-project. Does NOT touch `default_workspace_root`.
        let _ = workspace
            .call_content(json!({"action": "activate", "path": "api"}), &ctx)
            .await
            .unwrap();

        ctx.guide_hints_emitted.lock().set_rendezvous_active(true);
        ctx.guide_hints_emitted
            .lock()
            .insert(crate::prompts::SESSION_OPENING_GUIDE.to_string());

        // Re-activate the WORKSPACE ROOT while "api" is still focused.
        let result = workspace
            .call_content(
                json!({"action": "activate", "path": dir.path().to_str().unwrap()}),
                &ctx,
            )
            .await
            .unwrap();

        assert!(
            !content_carries_guide_body(&result, crate::prompts::SESSION_OPENING_GUIDE),
            "re-activating the repo root while a sub-project is focused must \
             NOT read as a project switch"
        );
    }

    #[tokio::test]
    /// A missing/malformed `path`, or a `path` naming a nonexistent directory,
    /// must not wipe the ledger. Today both do, because the clear is the
    /// function's first statement and both checks happen later.
    async fn malformed_activate_leaves_ledger_intact() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        ctx.guide_hints_emitted
            .lock()
            .insert("librarian".to_string());

        let workspace = tool_by_name(&server, "workspace");
        let result = workspace
            .call_content(json!({"action": "activate"}), &ctx)
            .await;
        assert!(result.is_err(), "a missing path must still error");

        assert!(
            ctx.guide_hints_emitted.lock().contains("librarian"),
            "a malformed activate call must not wipe the ledger"
        );

        let result = workspace
            .call_content(
                json!({"action": "activate", "path": "/nonexistent/does-not-exist-9c3f1a"}),
                &ctx,
            )
            .await;
        assert!(result.is_err(), "a nonexistent directory must still error");

        assert!(
            ctx.guide_hints_emitted.lock().contains("librarian"),
            "a nonexistent-directory activate call must not wipe the ledger either"
        );
    }

    #[tokio::test]
    /// Without a rendezvous a `/clear` is invisible, so the precise path would
    /// starve the new conversation. The gate must fall back to the blunt clear.
    async fn without_a_rendezvous_activate_still_clears_everything() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        // Rendezvous gate left at its default (inactive) — no companion hook has
        // ever stamped this server's slot.
        //
        // Deliberately NOT `SESSION_OPENING_GUIDE`: the opener
        // (`engines::emitters::emit_session_opener`, `src/engines/emitters.rs`)
        // re-inserts that exact topic
        // on every response where it's absent, including this one — so it would
        // read back as present after the call REGARDLESS of clear vs. re-arm, and
        // could not distinguish the two paths. `librarian` and
        // `progressive-disclosure` are ordinary tool-contract topics `workspace`
        // never touches on its own, so their presence/absence isolates what the
        // re-arm predicate itself did.
        ctx.guide_hints_emitted
            .lock()
            .insert("librarian".to_string());
        ctx.guide_hints_emitted
            .lock()
            .insert("progressive-disclosure".to_string());

        let other = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(other.path().join(".codescout")).unwrap();

        let workspace = tool_by_name(&server, "workspace");
        let _ = workspace
            .call_content(
                json!({"action": "activate", "path": other.path().to_str().unwrap()}),
                &ctx,
            )
            .await
            .unwrap();

        let ledger = ctx.guide_hints_emitted.lock();
        assert!(
            !ledger.contains("librarian"),
            "without a rendezvous, activate must fall back to the blunt clear — \
             including tool-contract topics"
        );
        assert!(
            !ledger.contains("progressive-disclosure"),
            "the blunt clear must be total, not the project-scoped-only re-arm"
        );
    }

    #[tokio::test]
    /// The fix for docs/issues/archive/2026-06-14-get-guide-reinjects-on-mcp-restart.md:
    /// the guide-hint ledger is persisted per CLAUDE_CODE_SESSION_ID, so a `/mcp`
    /// reconnect (which re-spawns the codescout process) reloads it instead of
    /// re-injecting every guide body the conversation already holds.
    ///
    /// No `#[serial]`, no `set_var`: the session id and librarian db are INJECTED, so
    /// this test's state cannot collide with any other's. See [`ServerEnv`].
    async fn guide_ledger_survives_mcp_restart() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

        // Pin the ledger key explicitly (CODESCOUT_SESSION_ID) so both server
        // incarnations key on the same persisted file — the ledger no longer
        // falls back to a random uuid, it goes Anonymous instead, which would
        // make this test non-deterministic-by-omission rather than pass.
        let env_for = |session: &str| ServerEnv {
            session_id_explicit: Some(session.to_string()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let build = |session: &'static str| {
            let dir_path = dir.path().to_path_buf();
            let env = env_for(session);
            async move {
                let agent = crate::agent::Agent::new(Some(dir_path)).await.unwrap();
                CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await
            }
        };

        // First MCP process: record a guide topic (write-through persists to disk).
        {
            let server = build("restart-survival-session").await;
            assert!(
                !server.live_ledger().lock().contains("librarian"),
                "a fresh session starts with an empty ledger"
            );
            server.live_ledger().lock().insert("librarian".to_string());
        } // server dropped — simulates a /mcp reconnect re-spawning the process.

        // Second MCP process, same project + same session id: must RELOAD the
        // persisted ledger, not re-arm. This is the regression bar.
        let server2 = build("restart-survival-session").await;
        assert!(
            server2.live_ledger().lock().contains("librarian"),
            "guide ledger must survive MCP restart within one conversation"
        );

        // A different conversation id on the same project sees a fresh ledger —
        // concurrent CC windows must not inherit each other's emitted set.
        let server3 = build("other-session").await;
        assert!(
            !server3.live_ledger().lock().contains("librarian"),
            "a different session must not inherit another session's ledger"
        );
    }
    #[tokio::test]
    /// The Phase A debt, recorded rather than patched by Phase A's whole-branch
    /// review: one conversation, MCP server restarts against a DIFFERENT
    /// `--project`. Before this task the session-keyed ledger carried the first
    /// project's topics into the second server's construction, so the reloaded
    /// ledger already `contains(SESSION_OPENING_GUIDE)` and
    /// `project-activation-bootstrap` is suppressed for a project that never
    /// received it.
    async fn a_restart_against_a_different_project_reopens_the_session() {
        let ledger_dir = tempfile::tempdir().unwrap();
        let dir_a = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();

        // Same session id, same ledger dir for both constructions — only the
        // project root differs between the two server incarnations.
        let session_id = "different-project-reopen-session";
        let env_for = |project_dir: &std::path::Path| {
            let ws_path = project_dir.join("librarian-workspace.toml");
            std::fs::write(&ws_path, "").unwrap();
            ServerEnv {
                session_id_explicit: Some(session_id.to_string()),
                guide_hints_dir: Some(ledger_dir.path().to_path_buf()),
                servers_dir: Some(ledger_dir.path().join("servers")),
                librarian: crate::librarian::LibrarianEnv {
                    workspace: Some(ws_path),
                    db: Some(project_dir.join("librarian.db")),
                    ..Default::default()
                },
                ..Default::default()
            }
        };
        let build = |project_dir: std::path::PathBuf, env: ServerEnv| async move {
            let agent = crate::agent::Agent::new(Some(project_dir)).await.unwrap();
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await
        };

        // 1. Build against dir_a, drive a call, confirm the opener fired.
        {
            let server = build(dir_a.path().to_path_buf(), env_for(dir_a.path())).await;
            let result = server
                .call_tool_by_name("tree", json!({"path": "."}))
                .await
                .expect("dispatch ok");
            assert!(
                content_carries_guide_body(&result.content, crate::prompts::SESSION_OPENING_GUIDE),
                "precondition: the first call in a fresh session must fire the opener"
            );
        } // dropped — simulates the MCP server restarting against a different --project.

        // 2. Build against dir_b, the SAME session id: reloads the session-keyed
        // ledger built up under dir_a.
        let server2 = build(dir_b.path().to_path_buf(), env_for(dir_b.path())).await;

        // 3. Before any call on server2: the reloaded ledger must NOT carry the
        // bootstrap topic forward from dir_a — that suppression is what this
        // task closes. Safe to assert on ledger state here specifically because
        // no opener has fired yet on this server.
        assert!(
            !server2
                .live_ledger()
                .lock()
                .contains(crate::prompts::SESSION_OPENING_GUIDE),
            "a restart against a different project must re-open the session for \
             the bootstrap topic, not inherit the previous project's ledger state"
        );

        // And a call against the new server must re-emit the guide body.
        // Asserted on the RESPONSE, not ledger state: `Tool::call_content`
        // re-inserts the bootstrap topic as part of firing it, so a post-call
        // ledger check would pass whether or not a re-arm actually happened.
        let result2 = server2
            .call_tool_by_name("tree", json!({"path": "."}))
            .await
            .expect("dispatch ok");
        assert!(
            content_carries_guide_body(&result2.content, crate::prompts::SESSION_OPENING_GUIDE),
            "the new project's server must re-send the bootstrap guide on its first call"
        );
    }

    #[tokio::test]
    /// The accepted cost of Ruling 2, pinned so it is a decision and not a
    /// surprise: a SAME-project reconnect also re-arms the bootstrap — one
    /// guide body re-sent per `/mcp` reconnect, deliberately, rather than
    /// persisting a project root and a third on-disk ledger shape. The second
    /// assertion is what keeps this honest: if the startup path used `clear()`
    /// instead of `re_arm()`, the first assertion alone would not notice —
    /// only the survival of a tool-contract topic tells the two apart.
    async fn a_same_project_restart_also_rearms_the_bootstrap() {
        let ledger_dir = tempfile::tempdir().unwrap();
        let dir_a = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        let ws_path = dir_a.path().join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();

        let session_id = "same-project-rearm-session";
        let env = ServerEnv {
            session_id_explicit: Some(session_id.to_string()),
            guide_hints_dir: Some(ledger_dir.path().to_path_buf()),
            servers_dir: Some(ledger_dir.path().join("servers")),
            librarian: crate::librarian::LibrarianEnv {
                workspace: Some(ws_path),
                db: Some(dir_a.path().join("librarian.db")),
                ..Default::default()
            },
            ..Default::default()
        };
        let build = || {
            let project_dir = dir_a.path().to_path_buf();
            let env = env.clone();
            async move {
                let agent = crate::agent::Agent::new(Some(project_dir)).await.unwrap();
                CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await
            }
        };

        // First server: fire the opener, then record a tool-contract topic the
        // model already holds — this must survive the reconnect below.
        {
            let server = build().await;
            server
                .call_tool_by_name("tree", json!({"path": "."}))
                .await
                .expect("dispatch ok");
            server.live_ledger().lock().insert("librarian".to_string());
        } // dropped — simulates an /mcp reconnect against the SAME project.

        let server2 = build().await;

        // Bootstrap absent before any call — the reconnect re-opened the session.
        assert!(
            !server2
                .live_ledger()
                .lock()
                .contains(crate::prompts::SESSION_OPENING_GUIDE),
            "a same-project reconnect must also re-arm the bootstrap topic"
        );
        // The tool-contract topic must survive: this is what distinguishes a
        // surgical re-arm from a blunt clear().
        assert!(
            server2.live_ledger().lock().contains("librarian"),
            "a re-arm must not touch tool-contract topics the model already holds \
             — if this fails, the startup path used clear() instead of re_arm()"
        );
    }

    #[tokio::test]
    /// A new conversation holds nothing, so a session change re-arms the WHOLE
    /// ledger — not just the project-scoped topic. This is the `/clear` fix:
    /// docs/issues/archive/2026-08-18-clear-leaves-mcp-session-id-stale.md.
    ///
    /// No `#[serial]`, no `set_var`: session id and directories are INJECTED.
    async fn session_change_rearms_everything() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let servers = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            servers_dir: Some(servers.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        server.live_ledger().lock().insert("librarian".to_string());
        server
            .live_ledger()
            .lock()
            .insert("progressive-disclosure".to_string());

        // The companion hook stamps our slot with a DIFFERENT conversation.
        let slot = servers.path().join(format!("{}.json", std::process::id()));
        let mut entry: crate::tools::rendezvous::Entry =
            serde_json::from_str(&std::fs::read_to_string(&slot).unwrap()).unwrap();
        entry.session = Some("conv-B".to_string());
        entry.hook_at = Some(chrono::Utc::now());
        std::fs::write(&slot, serde_json::to_string(&entry).unwrap()).unwrap();
        // Deterministic rather than sleep-dependent: `poll` short-circuits on an
        // unchanged mtime, and mtime resolution is coarse on some filesystems.
        filetime::set_file_mtime(&slot, filetime::FileTime::from_unix_time(2_000_000_000, 0))
            .unwrap();

        server.rendezvous_poll_for_test();

        let live = server.live_ledger();
        let ledger = live.lock();
        assert!(
            !ledger.contains("librarian"),
            "a new conversation re-arms every topic"
        );
        assert!(
            !ledger.contains("progressive-disclosure"),
            "re-arm must be total, not just the project-scoped topic"
        );
        // Storage has to follow the conversation too. A plain `clear()` here
        // would look identical to the two assertions above while leaving the
        // ledger writing conv-B's topics into conv-A's file — which is the
        // "degrade to SUPPRESSING" direction: resuming conv-A would then find
        // guides marked delivered that it never received.
        assert_eq!(
            ledger.path_for_test(),
            Some(dir.path().join("guide_hints").join("conv-B.json").as_path()),
            "the ledger must repoint at the new conversation's file"
        );
    }

    #[tokio::test]
    /// The Agent-Agnostic half of the contract: with no companion hook writing
    /// into the slot, the server must NOT re-arm. Guides stay suppressed for the
    /// conversation that already received them, and the anonymous-tier idle TTL
    /// is what eventually catches `/clear` — one interval late.
    ///
    /// Kills a mutation that re-arms on every poll, which no assertion in
    /// `session_change_rearms_everything` can see.
    async fn an_unstamped_slot_leaves_the_ledger_alone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let servers = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            servers_dir: Some(servers.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        server.live_ledger().lock().insert("librarian".to_string());

        server.rendezvous_poll_for_test();
        server.rendezvous_poll_for_test();

        assert!(
            server.live_ledger().lock().contains("librarian"),
            "no hook stamp ⇒ no re-arm; the server must not depend on the companion"
        );
        assert!(
            !server.live_ledger().lock().rendezvous_active(),
            "no hook stamp ⇒ the gate stays closed; a hardcoded `true` here \
             would send Task 3 down the precise path on a hookless client"
        );
    }

    #[tokio::test]
    /// The wiring itself: an ordinary tool call must poll the rendezvous.
    ///
    /// The two tests above drive `poll_rendezvous` directly, so deleting the
    /// call from `call_tool_inner` — which is the entire point of the task —
    /// leaves both of them green. This one goes through the real request path,
    /// the same funnel MCP requests and peer-served calls both use.
    async fn a_tool_call_polls_the_rendezvous_and_re_arms() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let servers = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            servers_dir: Some(servers.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        server.live_ledger().lock().insert("librarian".to_string());

        let slot = servers.path().join(format!("{}.json", std::process::id()));
        let mut entry: crate::tools::rendezvous::Entry =
            serde_json::from_str(&std::fs::read_to_string(&slot).unwrap()).unwrap();
        entry.session = Some("conv-B".to_string());
        entry.hook_at = Some(chrono::Utc::now());
        std::fs::write(&slot, serde_json::to_string(&entry).unwrap()).unwrap();
        filetime::set_file_mtime(&slot, filetime::FileTime::from_unix_time(2_000_000_000, 0))
            .unwrap();

        let result = server
            .call_tool_by_name("tree", json!({ "path": "." }))
            .await
            .expect("dispatch ok");
        assert!(result.is_error.is_none_or(|e| !e), "tree should succeed");

        // THE POSITION GUARD — this is the assertion that pins WHERE the poll
        // sits, and the ledger assertion below cannot do its job.
        //
        // Inspecting the ledger AFTER the call is satisfied by BOTH orderings:
        // polling before `tool.call_content` and polling after it leave the same
        // end state, which is why moving `self.poll_rendezvous()` below the tool
        // call left all 4050 lib tests green. This assertion reads THIS
        // response instead. A re-armed ledger is empty, and an empty ledger
        // always lacks `SESSION_OPENING_GUIDE` — the opener's trigger
        // (`engines::emitters::emit_session_opener`, `src/engines/emitters.rs`:
        // fires when that topic is absent from the ledger) — so the opener
        // can only ride this very response if the rekey landed first.
        //
        // The off-by-one is not cosmetic: with the poll after the tool ran, the
        // first call following a `/clear` answers from the STALE conv-A ledger
        // and suppresses a guide the new conversation never received — one lost
        // re-send per `/clear`, in the degrade-to-SUPPRESSING direction the
        // phase's global constraints forbid, and the exact defect this phase
        // exists to remove.
        //
        // Probed via the APPENDED GUIDE BODY, not via `_guide_hint`. Measured,
        // not assumed: `tree` is `OutputForm::Text` with a `format_compact`
        // (src/tools/tree.rs:58-69), so its primary block is rendered text and
        // the `_guide_hint` field injected into the `Value` never reaches the
        // wire — `extract_hint` returns `None` here even when the opener fired.
        // The second block is pushed regardless of output form, and it is also
        // the stronger probe: the body is what actually costs tokens and what
        // the model reads.
        let marker = format!(
            "<!-- auto-injected get_guide('{}')",
            crate::prompts::SESSION_OPENING_GUIDE
        );
        assert!(
            all_text(&result).contains(&marker),
            "the re-arm must land BEFORE call_content, so this same response \
             carries the opener's guide body; blocks: {:?}",
            result
                .content
                .iter()
                .map(|c| c
                    .as_text()
                    .map(|t| t.text.chars().take(80).collect::<String>()))
                .collect::<Vec<_>>()
        );

        assert!(
            !server.live_ledger().lock().contains("librarian"),
            "a tool call must poll the rendezvous and re-arm for the new conversation"
        );
    }

    /// The wiring for `docs/issues/archive/2026-08-31-post-compact-clears-the-ledger-with-no-compaction-check.md`:
    /// the session-start source the companion stamps into OUR slot must reach the ledger
    /// that `workspace(post_compact=true)` reads, through the real request funnel. The
    /// gate itself is pinned in `tools::config::tests`; this is what fails if
    /// `call_tool_inner` stops copying the source, or copies it before adoption swaps
    /// the live ledger.
    #[tokio::test]
    async fn post_compact_after_a_plain_session_start_keeps_the_ledger_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let servers = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            servers_dir: Some(servers.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        server.live_ledger().lock().insert("librarian".to_string());

        // As the SessionStart hook leaves the slot after a plain (non-compaction) start
        // of THIS conversation: same session id, a stamp, and the source.
        let slot = servers.path().join(format!("{}.json", std::process::id()));
        let mut entry: crate::tools::rendezvous::Entry =
            serde_json::from_str(&std::fs::read_to_string(&slot).unwrap()).unwrap();
        entry.session = Some("conv-A".to_string());
        entry.hook_at = Some(chrono::Utc::now());
        entry.hook_source = Some("resume".to_string());
        entry.hook_source_at = entry.hook_at;
        std::fs::write(&slot, serde_json::to_string(&entry).unwrap()).unwrap();
        filetime::set_file_mtime(&slot, filetime::FileTime::from_unix_time(2_000_000_000, 0))
            .unwrap();

        let result = server
            .call_tool_by_name("workspace", json!({ "post_compact": true }))
            .await
            .expect("dispatch ok");
        assert!(
            result.is_error.is_none_or(|e| !e),
            "post_compact should succeed"
        );

        assert!(
            server.live_ledger().lock().contains("librarian"),
            "the last session start was a resume, not a compaction — the ledger must survive"
        );
    }

    #[tokio::test]
    /// The wiring itself: a request file addressed to this server's own pid AND to
    /// the calling subagent must be consumed by that subagent's ordinary tool call,
    /// and the re-arm must land BEFORE `tool.call_content` decides guide delivery —
    /// same position requirement as `poll_rendezvous`, proven the same way: via the
    /// SESSION_OPENING_GUIDE body actually appearing in THIS response, not merely via
    /// the ledger state after. The parent must NOT consume it —
    /// `a_parent_call_does_not_consume_a_subagents_guide_rearm_request`.
    async fn a_tool_call_polls_the_guide_rearm_inbox_and_re_arms_named_topics() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let rearm_dir = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            guide_rearm_dir: Some(rearm_dir.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        let as_subagent = |mut args: Value| {
            args[crate::tools::session_key::PRINCIPAL_ARG_KEY] = json!("conv-A/testagent");
            args
        };

        // The subagent's first call opens ITS ledger (the opener lands there); it then
        // also holds an unrelated topic. The request below names only the opener, so
        // a surgical re-arm must forget the opener while leaving the other in place.
        server
            .call_tool_by_name("tree", as_subagent(json!({ "path": "." })))
            .await
            .expect("first dispatch ok");
        server.live_ledger().lock().insert("librarian".to_string());

        let request_path = rearm_dir.path().join(format!(
            "{}-{}.json",
            std::process::id(),
            crate::tools::guide_rearm::request_hash("testagent")
        ));
        std::fs::write(
            &request_path,
            serde_json::json!({ "topics": [crate::prompts::SESSION_OPENING_GUIDE] }).to_string(),
        )
        .unwrap();

        let result = server
            .call_tool_by_name("tree", as_subagent(json!({ "path": "." })))
            .await
            .expect("dispatch ok");
        assert!(result.is_error.is_none_or(|e| !e), "tree should succeed");

        let marker = format!(
            "<!-- auto-injected get_guide('{}')",
            crate::prompts::SESSION_OPENING_GUIDE
        );
        assert!(
            all_text(&result).contains(&marker),
            "the re-arm must land before call_content, so this same response carries \
             the opener's guide body"
        );

        assert!(
            server
                .live_ledger()
                .lock()
                .contains(crate::prompts::SESSION_OPENING_GUIDE),
            "the requested topic must be RE-DELIVERED and therefore re-marked \
             delivered by this same call — re-arm only forgets delivery for one \
             beat, it does not leave the topic permanently un-marked; the marker \
             assertion above is the actual proof the re-arm reached the ledger \
             before call_content decided"
        );
        assert!(
            server.live_ledger().lock().contains("librarian"),
            "an unrequested topic must survive — a surgical re-arm, not a wholesale clear"
        );
        assert!(
            !request_path.exists(),
            "the request file must be consumed (deleted) once acted on"
        );
    }
    // The subagent short opener (docs/superpowers/specs/2026-11-09-subagent-bootstrap-short-variant-design.md).
    // The three literals below separate the two bodies: the short block's own marker, the whole
    // block's marker, and a heading that exists only in the full guide.
    const OPEN_SHORT: &str =
        "<!-- auto-injected get_guide('project-activation-bootstrap') subagent";
    const OPEN_WHOLE: &str =
        "<!-- auto-injected get_guide('project-activation-bootstrap') — first call";
    const FULL_ONLY: &str = "## Phase 2";

    async fn first_call_text(server: &CodeScoutServer, principal: Option<&str>) -> String {
        dispatch_text(
            server,
            "run_command",
            json!({"command": "echo hi"}),
            principal,
        )
        .await
    }

    #[tokio::test]
    async fn a_subagent_opener_ships_the_short_body() {
        let (_dir, server) = make_server().await;
        let text = first_call_text(&server, Some("conv-A/testagent")).await;
        assert!(text.contains(OPEN_SHORT), "no short marker in: {text}");
        assert!(text.contains("ALWAYS VERIFY"));
        // The hint rides the primary block. It must point at the full guide: `Whole`'s
        // "do not re-call" would forbid the fetch the short body recommends (F-20).
        assert!(
            text.contains("short subagent form"),
            "no short hint in: {text}"
        );
        assert!(
            !text.contains("do not re-call"),
            "the whole-guide hint shipped: {text}"
        );
        assert!(!text.contains(OPEN_WHOLE), "the whole guide also shipped");
        assert!(
            !text.contains(FULL_ONLY),
            "full-guide content leaked into the short body"
        );
    }

    #[tokio::test]
    async fn a_parent_opener_still_ships_the_whole_guide() {
        let (_dir, server) = make_server().await;
        let text = first_call_text(&server, None).await;
        assert!(text.contains(OPEN_WHOLE), "no whole marker in: {text}");
        assert!(text.contains(FULL_ONLY));
        assert!(!text.contains(OPEN_SHORT));
    }

    #[tokio::test]
    async fn the_subagent_flag_does_not_leak_to_the_parent() {
        // One server, one process: the flag is per call, never per server.
        let (_dir, server) = make_server().await;
        let sub = first_call_text(&server, Some("conv-A/testagent")).await;
        assert!(
            sub.contains(OPEN_SHORT),
            "precondition: the subagent got the short form"
        );
        let parent = first_call_text(&server, None).await;
        assert!(
            parent.contains(OPEN_WHOLE),
            "the parent inherited the subagent's flag: {parent}"
        );
        assert!(!parent.contains(OPEN_SHORT));
    }

    #[tokio::test]
    async fn a_never_seen_principal_without_an_agent_is_not_served_as_a_subagent() {
        // `adopt_request_conversation` hands a principal this process has never seen a COPY
        // of the outgoing ledger, flag included. After a subagent call that copy carries
        // `caller_is_subagent == true`; only the per-call reset in `dispatch_tool_call`
        // keeps it from deciding the next caller's opener. A stamp with no `/` carries no
        // `agent_id`, so its caller is not a subagent. (Review Focus 2 and 4.)
        let (_dir, server) = make_server().await;
        let sub = first_call_text(&server, Some("conv-A/testagent")).await;
        assert!(
            sub.contains(OPEN_SHORT),
            "precondition: the subagent got the short form"
        );

        let other = first_call_text(&server, Some("conv-B")).await;
        assert!(
            other.contains(OPEN_WHOLE),
            "a stamp with no agent_id inherited the subagent flag: {other}"
        );
        assert!(!other.contains(OPEN_SHORT));
    }

    #[tokio::test]
    async fn an_explicit_fetch_after_the_short_opener_returns_the_full_guide() {
        let (_dir, server) = make_server().await;
        first_call_text(&server, Some("conv-A/testagent")).await;
        let fetched = dispatch_text(
            &server,
            "get_guide",
            json!({"topic": "project-activation-bootstrap"}),
            Some("conv-A/testagent"),
        )
        .await;
        assert!(
            fetched.contains(FULL_ONLY),
            "get_guide did not return the full body: {fetched}"
        );
    }

    #[tokio::test]
    async fn a_re_armed_subagent_gets_the_short_form_again() {
        // A resumed subagent has a non-empty ledger with the bootstrap key removed: the
        // path `a_tool_call_polls_the_guide_rearm_inbox_and_re_arms_named_topics` proves
        // reaches the opener. It must come back short, not whole.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let rearm_dir = tempfile::tempdir().unwrap();
        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            guide_rearm_dir: Some(rearm_dir.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        let as_subagent = |mut args: Value| {
            args[crate::tools::session_key::PRINCIPAL_ARG_KEY] = json!("conv-A/testagent");
            args
        };

        let first = server
            .call_tool_by_name("tree", as_subagent(json!({ "path": "." })))
            .await
            .expect("first dispatch ok");
        assert!(
            all_text(&first).contains(OPEN_SHORT),
            "precondition: short on first call"
        );
        server.live_ledger().lock().insert("librarian".to_string());

        let request_path = rearm_dir.path().join(format!(
            "{}-{}.json",
            std::process::id(),
            crate::tools::guide_rearm::request_hash("testagent")
        ));
        std::fs::write(
            &request_path,
            serde_json::json!({ "topics": [crate::prompts::SESSION_OPENING_GUIDE] }).to_string(),
        )
        .unwrap();

        let again = server
            .call_tool_by_name("tree", as_subagent(json!({ "path": "." })))
            .await
            .expect("second dispatch ok");
        let text = all_text(&again);
        assert!(
            text.contains(OPEN_SHORT),
            "the re-armed opener was not short: {text}"
        );
        assert!(!text.contains(OPEN_WHOLE));
    }

    #[tokio::test]
    /// The same request file must never re-fire: consumed once, a second call
    /// must not find it again.
    async fn a_consumed_guide_rearm_request_does_not_re_arm_twice() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let rearm_dir = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            guide_rearm_dir: Some(rearm_dir.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        let as_subagent = |mut args: Value| {
            args[crate::tools::session_key::PRINCIPAL_ARG_KEY] = json!("conv-A/testagent");
            args
        };

        // Opens the subagent's own ledger, so the opener is already delivered there.
        server
            .call_tool_by_name("tree", as_subagent(json!({ "path": "." })))
            .await
            .expect("opening dispatch ok");
        let request_path = rearm_dir.path().join(format!(
            "{}-{}.json",
            std::process::id(),
            crate::tools::guide_rearm::request_hash("testagent")
        ));
        std::fs::write(
            &request_path,
            serde_json::json!({ "topics": [crate::prompts::SESSION_OPENING_GUIDE] }).to_string(),
        )
        .unwrap();

        server
            .call_tool_by_name("tree", as_subagent(json!({ "path": "." })))
            .await
            .expect("first dispatch ok");
        // The first call already re-armed and re-delivered the opener, which
        // re-marks it delivered — so a second ordinary call must not show it again.
        let second = server
            .call_tool_by_name("tree", as_subagent(json!({ "path": "." })))
            .await
            .expect("second dispatch ok");

        let marker = format!(
            "<!-- auto-injected get_guide('{}')",
            crate::prompts::SESSION_OPENING_GUIDE
        );
        assert!(
            !all_text(&second).contains(&marker),
            "a consumed request must not re-arm the topic a second time"
        );
    }

    /// Regression for
    /// docs/issues/archive/2026-09-24-guide-rearm-request-is-consumed-by-whichever-principal-calls-next.md.
    /// A re-arm request names ONE subagent — `<pid>-<shortHash(agent_id)>.json` —
    /// and consuming it on the parent's call re-armed the PARENT's whole ledger:
    /// measured live as 11 topics lost to a single zero-tool-call subagent resume.
    /// The parent must leave the request alone; only the named subagent's own call
    /// consumes it.
    #[tokio::test]
    async fn a_parent_call_does_not_consume_a_subagents_guide_rearm_request() {
        async fn call(server: &CodeScoutServer, principal: Option<&str>) -> Vec<String> {
            let mut arguments = serde_json::Map::new();
            arguments.insert("command".to_string(), json!("echo hi"));
            if let Some(p) = principal {
                arguments.insert(
                    crate::tools::session_key::PRINCIPAL_ARG_KEY.to_string(),
                    json!(p),
                );
            }
            let params = json!({
                "name": "run_command",
                "arguments": Value::Object(arguments),
            });
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            let out = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .expect("dispatch ok");
            guide_blocks(&out.content)
        }

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let rearm_dir = tempfile::tempdir().unwrap();
        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            guide_rearm_dir: Some(rearm_dir.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        assert!(
            !call(&server, None).await.is_empty(),
            "the opener fires on the parent's first call"
        );
        server.live_ledger().lock().insert("librarian".to_string());

        // A LIVE pair, not an invented one: on 2026-09-24 the companion wrote
        // `<pid>-e6143c2506b9f291.json` for agent `a3ba615808d91a57d`. An invented
        // hash would pass against a server that hashes differently from the hook —
        // the one mismatch that silently disables the mechanism for every subagent.
        let request_path = rearm_dir
            .path()
            .join(format!("{}-e6143c2506b9f291.json", std::process::id()));
        std::fs::write(
            &request_path,
            json!({ "topics": [crate::prompts::SESSION_OPENING_GUIDE, "librarian"] }).to_string(),
        )
        .unwrap();

        assert!(
            call(&server, None).await.is_empty(),
            "a request addressed to a subagent must not re-arm the parent"
        );
        assert!(
            server.live_ledger().lock().contains("librarian"),
            "the parent's other topics must survive a subagent's pending request"
        );
        assert!(
            request_path.exists(),
            "the request must be left for the subagent it names"
        );

        call(&server, Some("conv-A/a3ba615808d91a57d")).await;
        assert!(
            !request_path.exists(),
            "the named subagent's own call consumes its request"
        );
    }

    /// Regression for
    /// docs/issues/archive/2026-09-24-concurrent-subagents-guide-deliveries-land-in-the-wrong-subagent.md.
    /// Adoption used to swap the CONTENTS of one process-wide ledger slot, and every
    /// call's `ToolContext` held that same slot. So a slow call adopted as X, still
    /// running when Y's call adopted Y, decided its guide delivery against Y's
    /// ledger: X was denied its first-call guide and Y's ledger was stamped with it.
    /// Measured live 2026-09-24 as 2 of 4 parallel verifiers starved of a guide
    /// while a third received it three times.
    ///
    /// The overlap is real, not simulated. X's command sleeps, and Y's call starts
    /// inside that sleep, so Y's adoption lands between X's adoption and X's
    /// post-phase. Both calls pass `effect: "read"`: a write call takes the write
    /// guard, which would serialize the two and hide the race, so this test would
    /// pass against the defect.
    #[tokio::test]
    async fn concurrent_principals_each_receive_their_own_first_call_guide() {
        async fn call(server: &CodeScoutServer, principal: &str, command: &str) -> Vec<String> {
            let mut arguments = serde_json::Map::new();
            arguments.insert("command".to_string(), json!(command));
            arguments.insert("effect".to_string(), json!("read"));
            arguments.insert(
                crate::tools::session_key::PRINCIPAL_ARG_KEY.to_string(),
                json!(principal),
            );
            let params = json!({
                "name": "run_command",
                "arguments": Value::Object(arguments),
            });
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            let out = server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .expect("dispatch ok");
            guide_blocks(&out.content)
        }

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        let x = "conv-A/agentXXXXXXXXXXXX";
        let y = "conv-A/agentYYYYYYYYYYYY";
        let (x_first, y_first) = tokio::join!(call(&server, x, "sleep 0.8; echo x"), async {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            call(&server, y, "echo y").await
        });

        assert!(
            !y_first.is_empty(),
            "Y's first call must receive the opener (control: the fast call is not the victim)"
        );
        assert!(
            !x_first.is_empty(),
            "X's first call must receive the opener even though Y adopted while X was running \
             — an empty result here is X's delivery decided against Y's ledger"
        );
        assert!(
            call(&server, x, "echo x2").await.is_empty(),
            "X's ledger must have been stamped by X's own first delivery; a guide here means \
             that stamp landed in another principal's ledger"
        );
        assert!(
            call(&server, y, "echo y2").await.is_empty(),
            "Y's ledger must record exactly its own delivery"
        );
    }

    /// `parked_ledgers` is what carries a principal's IN-MEMORY state across a hop
    /// to another principal and back, and a one-shot notice is the state that
    /// proves it. Guide topics write through to disk, so a re-adoption that missed
    /// the parked handle would silently reload them from the principal's file, and
    /// every topic-based restore test stays green (measured 2026-09-24: dropping the
    /// `parked.insert` in `adopt_request_conversation` SURVIVED all 57
    /// `guide_hint_tests`). `notices` are never persisted, so only the parked handle
    /// can bring them back. Without it, the parent's next refusal would repeat a
    /// gate condition it has already been shown.
    #[tokio::test]
    async fn a_parent_keeps_its_one_shot_notices_across_a_subagent_hop() {
        async fn call(server: &CodeScoutServer, principal: Option<&str>, command: &str) -> usize {
            let mut arguments = serde_json::Map::new();
            arguments.insert("command".to_string(), json!(command));
            // A background pipe is refused; a foreground one ending in a filter would run `cargo test`.
            if command.contains(" | ") {
                arguments.insert("run_in_background".to_string(), json!(true));
            }
            if let Some(p) = principal {
                arguments.insert(
                    crate::tools::session_key::PRINCIPAL_ARG_KEY.to_string(),
                    json!(p),
                );
            }
            let params = json!({
                "name": "run_command",
                "arguments": Value::Object(arguments),
            });
            let req: CallToolRequestParams = serde_json::from_value(params).unwrap();
            server
                .call_tool_inner(req, None, None, tokio_util::sync::CancellationToken::new())
                .await
                .expect("dispatch ok")
                .content
                .len()
        }

        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let env = ServerEnv {
            // Keyed, so the parent's ledger has a key to be parked under: an
            // anonymous ledger is never parked, and this test would then prove
            // nothing about the parked path.
            session_id_explicit: Some("conv-A".to_string()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        // IL-3 refuses pre-execution, so nothing runs. The first refusal of the
        // family carries the gate condition as a second block.
        assert_eq!(
            call(&server, None, "cargo test | grep FAILED").await,
            2,
            "control: the parent's first IL-3 refusal carries the gate condition"
        );
        call(&server, Some("conv-A/agentZZZZZZZZZZZZ"), "echo sub").await;
        assert_eq!(
            call(&server, None, "cargo build | head -5").await,
            1,
            "the parent's second IL-3 refusal must not repeat the gate condition after a \
             subagent hop: its one-shot notices live only in memory, so a repeat here \
             means the parent was restored from disk instead of from its parked handle"
        );
    }

    #[tokio::test]
    /// Regression guard for `poll_rendezvous`'s own suite: with no request file
    /// ever written (the no-companion / nothing-pending case), an ordinary tool
    /// call must leave the ledger untouched.
    async fn no_guide_rearm_request_present_leaves_the_ledger_untouched() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let rearm_dir = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            guide_rearm_dir: Some(rearm_dir.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        server
            .live_ledger()
            .lock()
            .insert(crate::prompts::SESSION_OPENING_GUIDE.to_string());

        server
            .call_tool_by_name("tree", json!({ "path": "." }))
            .await
            .expect("dispatch ok");

        assert!(
            server
                .live_ledger()
                .lock()
                .contains(crate::prompts::SESSION_OPENING_GUIDE),
            "with no request file, the ledger must be unaffected by guide-rearm polling"
        );
    }
    /// Regression for
    /// docs/issues/2026-09-24-a-fork-child-is-re-served-every-guide-it-inherited.md.
    ///
    /// A `fork` subagent inherits its parent's whole conversation, guides included,
    /// but its principal is never-seen so adoption starts its ledger EMPTY and the
    /// first triggering call re-ships what it already holds. The companion's
    /// `SubagentStart` hook knows it is a fork and writes a request carrying
    /// `"fork": true` and the parent's key set as of dispatch: those topics are
    /// ALREADY HELD, so they must be marked delivered rather than re-armed.
    ///
    /// One test per direction, since each is monotone the other way: the fork
    /// receives nothing it inherited, and a FRESH sibling with no such request still
    /// receives the opener (the fix must not become blanket suppression).
    #[tokio::test]
    async fn a_fork_principals_first_call_ships_nothing_the_parent_held_at_dispatch() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let rearm_dir = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            guide_rearm_dir: Some(rearm_dir.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        let as_principal = |name: &'static str| {
            move |mut args: Value| {
                args[crate::tools::session_key::PRINCIPAL_ARG_KEY] =
                    json!(format!("conv-A/{name}"));
                args
            }
        };
        let marker = format!(
            "<!-- auto-injected get_guide('{}')",
            crate::prompts::SESSION_OPENING_GUIDE
        );

        // The parent's own first call delivers the opener, as it would before it
        // dispatched a fork.
        let parent = server
            .call_tool_by_name("tree", json!({ "path": "." }))
            .await
            .expect("parent call ok");
        assert!(
            all_text(&parent).contains(&marker),
            "premise: the parent holds the opener before the dispatch"
        );

        let request_path = rearm_dir.path().join(format!(
            "{}-{}.json",
            std::process::id(),
            crate::tools::guide_rearm::request_hash("forkagent")
        ));
        std::fs::write(
            &request_path,
            serde_json::json!({
                "topics": [crate::prompts::SESSION_OPENING_GUIDE],
                "fork": true,
            })
            .to_string(),
        )
        .unwrap();

        let fork = server
            .call_tool_by_name("tree", as_principal("forkagent")(json!({ "path": "." })))
            .await
            .expect("fork call ok");
        assert!(
            !all_text(&fork).contains(&marker),
            "a fork already holds the opener in its inherited context; shipping it \
             again is the over-delivery this request exists to prevent"
        );
        assert!(
            !request_path.exists(),
            "the request must be consumed by the fork's own call"
        );

        // Control: a fresh child with NO request has zero inherited context.
        let fresh = server
            .call_tool_by_name("tree", as_principal("freshagent")(json!({ "path": "." })))
            .await
            .expect("fresh call ok");
        assert!(
            all_text(&fresh).contains(&marker),
            "a fresh subagent with no request must still receive the opener"
        );
    }

    /// The seed names the parent's keys AS OF DISPATCH. Applied to a fork that has
    /// already been served (a `SendMessage` resume fires `SubagentStart` again, so
    /// the request can be re-written with the parent's LATER keys), it would mark
    /// topics delivered that the fork never saw: starvation, the unsafe direction.
    /// A request that finds a non-empty fork ledger is consumed and ignored.
    #[tokio::test]
    async fn a_fork_seed_is_ignored_once_the_fork_has_its_own_history() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let rearm_dir = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            guide_rearm_dir: Some(rearm_dir.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        let as_fork = |mut args: Value| {
            args[crate::tools::session_key::PRINCIPAL_ARG_KEY] = json!("conv-A/forkagent");
            args
        };

        // The fork's first call opens its own ledger (opener delivered there).
        server
            .call_tool_by_name("tree", as_fork(json!({ "path": "." })))
            .await
            .expect("first fork call ok");

        let request_path = rearm_dir.path().join(format!(
            "{}-{}.json",
            std::process::id(),
            crate::tools::guide_rearm::request_hash("forkagent")
        ));
        std::fs::write(
            &request_path,
            serde_json::json!({ "topics": ["librarian"], "fork": true }).to_string(),
        )
        .unwrap();

        server
            .call_tool_by_name("tree", as_fork(json!({ "path": "." })))
            .await
            .expect("second fork call ok");

        assert!(
            !server.live_ledger().lock().contains("librarian"),
            "a late seed must not mark a topic delivered that this fork never received"
        );
        assert!(
            !request_path.exists(),
            "the stale seed must still be consumed, not retried forever"
        );
    }

    /// A server with a keyed (conversation-bound) ledger and a librarian catalog, so the
    /// pre-call gate is live, plus the project dir. Shared by the gate tests below.
    async fn gate_server() -> (tempfile::TempDir, CodeScoutServer) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;
        (dir, server)
    }

    /// Create a spec artifact at `rel_path` and return its id.
    async fn gate_create_doc(server: &CodeScoutServer, rel_path: &str) -> String {
        let created = call_tool_checked(
            server,
            "doc",
            json!({
                "action": "create", "rel_path": rel_path, "kind": "spec",
                "title": rel_path, "body": "fixture body",
            }),
            "create",
        )
        .await;
        serde_json::from_str::<Value>(&created[0].as_text().expect("primary is text").text).unwrap()
            ["id"]
            .as_str()
            .expect("create response carries an id")
            .to_string()
    }

    /// Review finding 2026-10-16 (MED, confirmed): the gate was keyed on the guide
    /// SECTION, so of two parallel first `doc(move)` calls on different docs one was
    /// held and the other ran (`a: held, moved=false; b: held=false, moved=true`).
    /// A batch is composed before ANY response is read, so every call in it is a first
    /// call: none may run until its own identical re-issue. Closed by recording a digest
    /// of each held input; a call runs only once a call with its digest was held.
    /// Asserted on the files.
    #[tokio::test]
    async fn parallel_first_destructive_calls_are_all_held() {
        let (dir, server) = gate_server().await;
        let id_a = gate_create_doc(&server, "docs/specs/par-a.md").await;
        let id_b = gate_create_doc(&server, "docs/specs/par-b.md").await;
        let mv_a = json!({"action": "move", "id": id_a, "new_rel_path": "docs/specs/par-a2.md"});
        let mv_b = json!({"action": "move", "id": id_b, "new_rel_path": "docs/specs/par-b2.md"});

        let (ra, rb) = tokio::join!(
            server.call_tool_by_name("doc", mv_a.clone()),
            server.call_tool_by_name("doc", mv_b.clone()),
        );
        let (ra, rb) = (ra.expect("a dispatch ok"), rb.expect("b dispatch ok"));
        assert!(
            dir.path().join("docs/specs/par-a.md").exists()
                && dir.path().join("docs/specs/par-b.md").exists()
                && !dir.path().join("docs/specs/par-a2.md").exists()
                && !dir.path().join("docs/specs/par-b2.md").exists(),
            "neither parallel first call may run: a={} b={}",
            all_text(&ra),
            all_text(&rb)
        );
        for r in [&ra, &rb] {
            assert!(
                all_text(r).contains("\"executed\":false"),
                "each held response says so: {}",
                all_text(r)
            );
            assert!(
                all_text(r).contains("<!-- auto-injected get_guide('librarian') §"),
                "each caller composed its call without the section, so each is shown it"
            );
        }

        // Each identical re-issue then runs.
        server.call_tool_by_name("doc", mv_a).await.expect("ok");
        server.call_tool_by_name("doc", mv_b).await.expect("ok");
        assert!(
            dir.path().join("docs/specs/par-a2.md").exists()
                && dir.path().join("docs/specs/par-b2.md").exists(),
            "every held call runs on its identical re-issue"
        );
    }

    /// A DIFFERENT call is held again until one re-issue has run; after that the
    /// section is acknowledged and nothing else is held.
    #[tokio::test]
    async fn a_different_call_is_held_until_one_reissue_has_run() {
        let (dir, server) = gate_server().await;
        let id_a = gate_create_doc(&server, "docs/specs/seq-a.md").await;
        let id_b = gate_create_doc(&server, "docs/specs/seq-b.md").await;
        let mv_a = json!({"action": "move", "id": id_a, "new_rel_path": "docs/specs/seq-a2.md"});
        let mv_b = json!({"action": "move", "id": id_b, "new_rel_path": "docs/specs/seq-b2.md"});

        server.call_tool_by_name("doc", mv_a.clone()).await.unwrap(); // held
                                                                      // A different call arrives before A's re-issue: held, not run.
        server.call_tool_by_name("doc", mv_b.clone()).await.unwrap();
        assert!(
            dir.path().join("docs/specs/seq-b.md").exists(),
            "a call that was not the held one must not run on the strength of another's hold"
        );
        server.call_tool_by_name("doc", mv_a).await.unwrap(); // A's re-issue runs
        assert!(dir.path().join("docs/specs/seq-a2.md").exists());
        // The section is now acknowledged: B's re-issue runs, and so would any new call.
        server.call_tool_by_name("doc", mv_b).await.unwrap();
        assert!(dir.path().join("docs/specs/seq-b2.md").exists());
    }

    /// Review finding 2026-10-16 (MED, confirmed): `doc(delete, force=true)` first call
    /// ran, and the "Archiving / Moving Trackers" section arrived after the delete.
    /// The decision is on the EFFECT: a forced delete applies, an unforced one is a dry
    /// run and stays unheld.
    #[tokio::test]
    async fn a_forced_delete_is_held_and_an_unforced_one_is_not() {
        // (a) The first thing a session does is a FORCED delete: held, then runs.
        let (dir, server) = gate_server().await;
        let id = gate_create_doc(&server, "docs/specs/del-a.md").await;
        let file = dir.path().join("docs/specs/del-a.md");
        let forced = json!({"action": "delete", "id": id, "force": true});
        let held = server
            .call_tool_by_name("doc", forced.clone())
            .await
            .unwrap();
        assert!(
            file.exists() && all_text(&held).contains("\"executed\":false"),
            "the first forced delete must not run: {}",
            all_text(&held)
        );
        server.call_tool_by_name("doc", forced).await.unwrap();
        assert!(!file.exists(), "the identical re-issue deletes");

        // (b) The dry run is harmless on a first call and is NOT held; its ordinary
        // post-call delivery puts the section in front of the caller BEFORE any forced
        // delete, so the forced one then runs at once. That is the section arriving
        // ahead of the damage, which is all the gate is for.
        let (dir, server) = gate_server().await;
        let id = gate_create_doc(&server, "docs/specs/del-b.md").await;
        let file = dir.path().join("docs/specs/del-b.md");
        let dry = server
            .call_tool_by_name("doc", json!({"action": "delete", "id": id}))
            .await
            .unwrap();
        assert!(
            !all_text(&dry).contains("\"executed\":false"),
            "a dry run is not held"
        );
        assert!(file.exists(), "and it deleted nothing");
        server
            .call_tool_by_name("doc", json!({"action": "delete", "id": id, "force": true}))
            .await
            .unwrap();
        assert!(
            !file.exists(),
            "the section was already delivered; the forced call runs"
        );
    }

    /// The forced shapes of the other three dry-run-by-default / guarded actions are
    /// held on their first call too; asserted at the trait method, because a held
    /// call needs a declared section and `graft`/`rekey_prefix` have none (the gate
    /// then runs the call: it never holds without text to show).
    #[tokio::test]
    async fn a_forced_update_is_held_on_its_first_call() {
        let (dir, server) = gate_server().await;
        let id = gate_create_doc(&server, "docs/specs/upd-a.md").await;
        let file = dir.path().join("docs/specs/upd-a.md");
        let before = std::fs::read_to_string(&file).unwrap();
        let forced = json!({"action": "update", "id": id, "force": true,
                            "patch": {"body": "x"}});
        let held = server
            .call_tool_by_name("doc", forced.clone())
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            before,
            "the first forced update must not rewrite the body: {}",
            all_text(&held)
        );
        assert!(all_text(&held).contains("\"executed\":false"));
        server.call_tool_by_name("doc", forced).await.unwrap();
        assert_ne!(std::fs::read_to_string(&file).unwrap(), before);
    }

    /// Review finding 2026-10-16 (LOW, confirmed): a caller who already read the whole
    /// guide (`get_guide("librarian")` stamps the bare topic) was still held. A stamped
    /// bare topic covers all of its sections. A fork whose seed holds only the
    /// topic-level key is the same case.
    #[tokio::test]
    async fn a_caller_who_read_the_whole_guide_is_not_held() {
        let (dir, server) = gate_server().await;
        let id = gate_create_doc(&server, "docs/specs/whole-a.md").await;
        server.live_ledger().lock().insert("librarian".to_string());
        server
            .call_tool_by_name(
                "doc",
                json!({"action": "move", "id": id, "new_rel_path": "docs/specs/whole-a2.md"}),
            )
            .await
            .unwrap();
        assert!(
            dir.path().join("docs/specs/whole-a2.md").exists(),
            "the whole guide was already delivered; holding the call buys nothing"
        );
    }

    /// Regression for
    /// docs/issues/2026-08-31-served-guide-sections-arrive-after-the-call-they-inform.md.
    ///
    /// A `serves:` section reached the caller only inside the RESPONSE of the call it
    /// informs, so for a destructive call the guidance arrived with the result of
    /// having made the mistake. `doc(action="move")` mints a new id and dangles every
    /// citation of the old one, and is not dry-run by default. The first such call in
    /// a session must NOT execute: it serves the section instead, and the identical
    /// re-issue then runs. Asserted on the side effect (the file did not move), never
    /// on the response shape alone — a response that merely carried the section
    /// alongside a completed move would pass any shape check.
    #[tokio::test]
    async fn the_first_destructive_call_is_held_and_serves_its_guide_before_the_side_effect() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        let created = call_tool_checked(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/specs/gate-fixture.md",
                "kind": "spec",
                "title": "gate fixture",
                "body": "fixture body",
            }),
            "create",
        )
        .await;
        let id = serde_json::from_str::<Value>(
            &created[0].as_text().expect("primary block is text").text,
        )
        .unwrap()["id"]
            .as_str()
            .expect("create response carries an id")
            .to_string();
        let old = dir.path().join("docs/specs/gate-fixture.md");
        let new = dir.path().join("docs/specs/gate-fixture-moved.md");
        assert!(old.exists(), "premise: the fixture file was created");
        let mv = json!({
            "action": "move", "id": id, "new_rel_path": "docs/specs/gate-fixture-moved.md"
        });

        // First move: held. Nothing on disk changes; the section is in the response.
        let held = server
            .call_tool_by_name("doc", mv.clone())
            .await
            .expect("dispatch ok");
        assert!(
            old.exists() && !new.exists(),
            "the first destructive call must NOT execute — the file moved before the \
             caller could read the section that warns about exactly this"
        );
        let held_text = all_text(&held);
        assert!(
            held_text.contains("\"executed\":false"),
            "the response must say the call did not run, got: {held_text}"
        );
        assert!(
            held_text.contains("<!-- auto-injected get_guide('librarian') §"),
            "the section that informs the call rides in the held response"
        );
        // The held reply is its own assembly (`{"executed": false}` + the section blocks,
        // not the `call_content` tail), so it is its own place for a block to start
        // mid-line. docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
        assert!(
            crate::tools::guide_emit::seam_defects(&held.content).is_empty(),
            "held reply: {:?}",
            crate::tools::guide_emit::seam_defects(&held.content)
        );

        // The identical re-issue executes, and does not serve the section a second time.
        let ran = server
            .call_tool_by_name("doc", mv)
            .await
            .expect("dispatch ok");
        assert!(
            !old.exists() && new.exists(),
            "the re-issued call must execute: {}",
            all_text(&ran)
        );
        assert!(
            !all_text(&ran).contains("<!-- auto-injected get_guide('librarian') § "),
            "the gate already delivered the section; the post-call path must not repeat it"
        );
    }

    #[tokio::test]
    /// Regression for
    /// docs/issues/archive/2026-08-20-telemetry-session-id-frozen-while-the-ledger-re-keys-per-call.md:
    /// `cc_session_id` used to be a construction-time snapshot, so a `/clear` (or a
    /// subagent reusing this live process) kept attributing calls to the OLD
    /// conversation forever. The fix reads the rendezvous's current id per call — the
    /// same signal the ledger already polls — falling back to the snapshot only when
    /// the rendezvous has none.
    async fn a_tool_call_after_a_rendezvous_rekey_writes_the_new_cc_session_id() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let servers = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            servers_dir: Some(servers.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        let result = server
            .call_tool_by_name("tree", json!({ "path": "." }))
            .await
            .expect("dispatch ok");
        assert!(result.is_error.is_none_or(|e| !e), "tree should succeed");

        let db = dir.path().join(".codescout").join("usage.db");
        let last_cc_session_id = |db: &std::path::Path| -> String {
            rusqlite::Connection::open(db)
                .unwrap()
                .query_row(
                    "SELECT cc_session_id FROM tool_calls ORDER BY id DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .unwrap()
        };
        let before = last_cc_session_id(&db);

        // The companion hook stamps our slot with a NEW conversation — the `/clear`
        // (or subagent-reusing-a-live-server) case.
        let slot = servers.path().join(format!("{}.json", std::process::id()));
        let mut entry: crate::tools::rendezvous::Entry =
            serde_json::from_str(&std::fs::read_to_string(&slot).unwrap()).unwrap();
        entry.session = Some("conv-after-clear".to_string());
        entry.hook_at = Some(chrono::Utc::now());
        std::fs::write(&slot, serde_json::to_string(&entry).unwrap()).unwrap();
        filetime::set_file_mtime(&slot, filetime::FileTime::from_unix_time(2_000_000_000, 0))
            .unwrap();

        let result = server
            .call_tool_by_name("tree", json!({ "path": "." }))
            .await
            .expect("dispatch ok");
        assert!(result.is_error.is_none_or(|e| !e), "tree should succeed");

        let after = last_cc_session_id(&db);

        assert_ne!(
            before, after,
            "a rendezvous re-key must change the id written to tool_calls, not just the ledger"
        );
        assert_eq!(
            after, "conv-after-clear",
            "the newly stamped conversation must be what gets recorded, not the \
             construction-time cc_session_id snapshot"
        );
    }

    #[tokio::test]
    /// Phase C's first production caller of `Rendezvous::is_active()`: an
    /// ordinary tool call must copy it onto the ledger, not just poll for a
    /// session change. Task 3's re-arm predicate gates on
    /// `GuideLedger::rendezvous_active()`, so this proves the wiring reaches it
    /// through the real request path, not just through a direct unit call.
    async fn a_tool_call_copies_rendezvous_activity_onto_the_ledger() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let servers = tempfile::tempdir().unwrap();

        let env = ServerEnv {
            session_id_explicit: Some("conv-A".to_string()),
            servers_dir: Some(servers.path().to_path_buf()),
            librarian: crate::server::test_support::librarian_env(dir.path()),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let server =
            CodeScoutServer::from_parts_with_env(agent, LspManager::new_arc(), false, env).await;

        assert!(
            !server.live_ledger().lock().rendezvous_active(),
            "no hook has stamped our slot yet"
        );

        let slot = servers.path().join(format!("{}.json", std::process::id()));
        let mut entry: crate::tools::rendezvous::Entry =
            serde_json::from_str(&std::fs::read_to_string(&slot).unwrap()).unwrap();
        entry.hook_at = Some(chrono::Utc::now());
        std::fs::write(&slot, serde_json::to_string(&entry).unwrap()).unwrap();
        filetime::set_file_mtime(&slot, filetime::FileTime::from_unix_time(2_000_000_000, 0))
            .unwrap();

        let result = server
            .call_tool_by_name("tree", json!({ "path": "." }))
            .await
            .expect("dispatch ok");
        assert!(result.is_error.is_none_or(|e| !e), "tree should succeed");

        assert!(
            server.live_ledger().lock().rendezvous_active(),
            "an ordinary tool call must copy Rendezvous::is_active onto the ledger"
        );
    }

    /// The ledger must NOT live under the project root any more: a git worktree,
    /// a cross-project session, and a cwd that is not a project all resolve to
    /// different roots for the same conversation, and the ledger has to follow
    /// the conversation. See the spec's §2.
    ///
    /// Both halves matter: the negative assertion alone survives the binding being
    /// hard-coded to `None`, `persist()` becoming a no-op, or `env.guide_hints_dir`
    /// being ignored in favour of the real-state fallback — all three still leave
    /// `<project>/.codescout/guide_hints` absent. The positive assertion is what
    /// catches the third case (an injection silently dropped), which the negative
    /// assertion alone lets through as a false green.
    #[tokio::test]
    async fn guide_ledger_lives_in_the_injected_dir_not_under_the_project_root() {
        let (dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        let tool = tool_by_name(&server, "run_command");
        let _ = tool
            .call_content(json!({"command": "echo hi"}), &ctx)
            .await
            .unwrap();

        let in_project = dir.path().join(".codescout").join("guide_hints");
        assert!(
            !in_project.exists(),
            "guide_hints must no longer be written under the project root"
        );

        let injected = dir.path().join("guide_hints");
        assert!(
            injected
                .read_dir()
                .map(|mut e| e.next().is_some())
                .unwrap_or(false),
            "the ledger must land in the injected per-user directory"
        );
    }

    /// Inverse of the test above: with no identity available at all, the ledger
    /// must stay fully in-process and must never touch the injected per-user
    /// directory. `make_server()` always injects an identity (`session_id_explicit`),
    /// so this test builds its own `ServerEnv` directly — the one path in this
    /// module that deliberately withholds one.
    ///
    /// Kills the mutation `None => GuideLedger::load("anonymous", guide_hints_dir)`:
    /// that keeps `session_key` reading `Anonymous` (so a bare identity assertion
    /// alone would not catch it) while persisting every anonymous conversation
    /// under one constant, shared file — letting one conversation's emitted set
    /// suppress another's guides, exactly what "degrade to re-sending, never to
    /// suppressing" forbids.
    #[tokio::test]
    async fn no_identity_ledger_never_touches_the_injected_dir() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

        let env = ServerEnv {
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;

        // Not asserted directly: `server.session_key` is not read anywhere yet
        // (Task 1 only stores it — see the `#[expect(dead_code)]` on the field),
        // and a test-side read here would satisfy that expectation early and
        // mask the day a later task's *production* code first reads it. The
        // ledger-placement assertions below are what this test is for.

        // Drive a guide-eligible call — the session opener fires on the first
        // call of any kind (see `Tool::call_content`), the same trigger the
        // positive-dir test above relies on.
        let ctx = shared_ctx(&server);
        let tool = tool_by_name(&server, "run_command");
        let _ = tool
            .call_content(json!({"command": "echo hi"}), &ctx)
            .await
            .unwrap();
        assert!(
            !server.live_ledger().lock().is_empty(),
            "the session opener must still fire in-memory for an anonymous session"
        );

        let injected = dir.path().join("guide_hints");
        assert!(
            !injected.exists(),
            "an anonymous session must never create or write the injected \
             per-user guide_hints directory"
        );
    }

    /// `:341-349` (the anonymous-arm construction) resolve `idle_ttl` from
    /// `env.guide_idle_ttl.unwrap_or(DEFAULT_IDLE_TTL_SECS)`, gated by a
    /// `!idle_ttl.is_zero()` guard, before ever calling `GuideLedger::anonymous`.
    /// `GuideLedger::anonymous`'s own unit tests (in `guide_ledger.rs`) build a
    /// `GuideLedger` directly and can't see whether *production* construction
    /// ever actually reaches it with `Some(ttl)` — this test drives the real
    /// `ServerEnv` → `CodeScoutServer::from_parts_with_env` path with NO
    /// explicit `guide_idle_ttl` override, so the 2h default must survive
    /// construction intact.
    ///
    /// Kills three independent mutations to the construction site, all of
    /// which collapse the anonymous ledger to a permanently un-expiring one:
    /// - `None => GuideLedger::anonymous(None)` (drop the ttl argument
    ///   entirely) — no TTL ever reaches the ledger.
    /// - `unwrap_or(Duration::ZERO)` — `idle_ttl` becomes zero, and the
    ///   (unmutated) guard turns a zero ttl into `None` too.
    /// - the guard inverted to `idle_ttl.is_zero().then_some(idle_ttl)` — for
    ///   the non-zero default `idle_ttl`, `is_zero()` is `false`, so the
    ///   inverted guard also yields `None`.
    ///
    /// A topic backdated 3h — past the 2h default — must re-arm under the
    /// correct implementation and must NOT re-arm under any of the three.
    #[tokio::test]
    async fn anonymous_session_default_ttl_expires_a_stamp_backdated_past_two_hours() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

        let env = test_env(dir.path()); // no `guide_idle_ttl` override — exercises the default
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;

        {
            let live = server.live_ledger();
            let mut ledger = live.lock();
            ledger.insert("librarian".to_string());
            ledger.backdate_for_test("librarian", chrono::Duration::hours(3));
        }

        let rearmed = server.live_ledger().lock().tick();
        assert_eq!(
            rearmed, 1,
            "a topic backdated 3h past the 2h default TTL must re-arm"
        );
        assert!(!server.live_ledger().lock().contains("librarian"));
    }

    /// The `CODESCOUT_GUIDE_TTL_SECS=0` opt-out (`ServerEnv.guide_idle_ttl =
    /// Some(Duration::ZERO)`) must mean "never expire, accepting starvation" —
    /// not "expire on every tick." The plan explicitly rejected renaming it to
    /// `=never` because the `=0` spelling's incidental other reading ("expire
    /// immediately") is the one behavior that must NEVER happen: it would
    /// re-arm every topic on every guide-eligible call, a token flood.
    ///
    /// Kills the guard-inverted mutation from the opposite direction the test
    /// above exercises: with a non-zero default `idle_ttl`, inversion yields
    /// `None` (caught above); with `idle_ttl` already zero, inversion instead
    /// yields `Some(Duration::ZERO)`, which is the token-flood behavior this
    /// test rules out directly.
    #[tokio::test]
    async fn anonymous_session_zero_ttl_opt_out_never_re_arms() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

        let env = ServerEnv {
            guide_idle_ttl: Some(std::time::Duration::ZERO),
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;

        {
            let live = server.live_ledger();
            let mut ledger = live.lock();
            ledger.insert("librarian".to_string());
            ledger.backdate_for_test("librarian", chrono::Duration::days(100));
        }

        let rearmed = server.live_ledger().lock().tick();
        assert_eq!(
            rearmed, 0,
            "the =0 opt-out must never re-arm, however stale"
        );
        assert!(server.live_ledger().lock().contains("librarian"));
    }

    /// The compaction side of the fix: `/compact` summarizes the guide bodies
    /// out of context, so `workspace(post_compact=true)` must clear the ledger to
    /// let them re-inject. A bare `/mcp` restart is not the same event: it
    /// re-arms the session-opening guide only, on any non-empty reloaded ledger
    /// (see the constructor's re-arm below); every other topic survives a
    /// restart, but compaction clears them all.
    #[tokio::test]
    async fn post_compact_rearms_guide_hints() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        let artifact = tool_by_name(&server, "doc");
        let workspace = tool_by_name(&server, "workspace");

        // Emit once — topic is now in the ledger.
        let _ = artifact
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();

        // Compaction signal: must clear the ledger.
        let _ = workspace
            .call_content(json!({"action": "status", "post_compact": true}), &ctx)
            .await
            .unwrap();

        // Next call re-emits, because the body was summarized out of context.
        let result = artifact
            .call_content(json!({"action": "find", "kind": "tracker"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&result)
                .unwrap_or_default()
                .contains("librarian"),
            "post_compact must re-arm guide hints so they re-inject after compaction"
        );
    }

    #[tokio::test]
    async fn run_command_without_overflow_no_progressive_hint() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "run_command");
        let result = tool
            .call_content(json!({"command": "echo small"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&result).is_none(),
            "small output should not trigger progressive-disclosure hint"
        );
    }

    // Previously #[ignore]d on Windows for two reasons, both now resolved:
    // `yes`/`head` were Unix-only under cmd.exe (commands run through Git Bash
    // on both platforms now), and inject_tee's path validator rejected every
    // Windows temp path (it accepts the `:` drive letter and the `~` of 8.3
    // short names, and the path is rendered forward-slashed). Re-enabled so the
    // overflow -> progressive-disclosure-hint path is actually covered here.
    #[tokio::test]
    async fn run_command_with_overflow_emits_progressive_hint_once() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "run_command");
        let big = tool
            .call_content(json!({"command": "yes filler | head -2000"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&big)
                .unwrap_or_default()
                .contains("progressive-disclosure"),
            "overflowing output should emit progressive-disclosure hint; got: {}",
            render_content(&big)
        );
        let second = tool
            .call_content(json!({"command": "yes filler | head -2000"}), &ctx)
            .await
            .unwrap();
        assert!(
            extract_hint(&second).is_none(),
            "second overflow must not re-emit the hint; got: {}",
            render_content(&second)
        );
    }
    /// Review of 281ff16b3, Minor 7. The eight tools that `progressive-disclosure` serves are
    /// derived from the registry, not hand-listed: a tool added later that routes an overflow
    /// here but is not in a `serves:` line would get only the preamble while every other test
    /// stayed green (Gate 7 needs one live route, Gate 2 reads a frozen census).
    ///
    /// `doc` and `librarian` route here on overflow through the adapter, and are the two this
    /// topic must NOT declare: `librarian` and `tracker-conventions` own every `doc.*` and
    /// `librarian.*` shape, and `no_two_topics_declare_an_overlapping_shape` enforces it. Their
    /// overflow gets the preamble, or the librarian section first
    /// (`a_doc_overflow_ships_its_librarian_section_before_the_overflow_preamble`).
    #[tokio::test]
    async fn every_tool_that_routes_an_overflow_to_progressive_disclosure_is_served_a_core_section()
    {
        use crate::prompts::guide_index::GUIDE_INDEX;
        let (_dir, server) = make_server().await;
        const TOPIC: &str = "progressive-disclosure";
        const OWNED_ELSEWHERE: [&str; 2] = ["doc", "librarian"];
        let probes = [
            serde_json::json!({}),
            serde_json::json!({"output_id": "@x", "overflow": true}),
        ];
        let mut routed: std::collections::BTreeSet<String> = Default::default();
        for tool in &server.tools {
            for probe in &probes {
                if tool.relevant_guide_topic(probe) != Some(TOPIC) {
                    continue;
                }
                routed.insert(tool.name().to_string());
                if OWNED_ELSEWHERE.contains(&tool.name()) {
                    continue;
                }
                let sel = tool.selector_key(&serde_json::json!({}));
                let hit: Vec<&str> = GUIDE_INDEX
                    .match_sections(TOPIC, sel.as_deref(), probe)
                    .iter()
                    .map(|s| s.heading.as_str())
                    .collect();
                assert!(
                    hit.contains(&"Output budgets") && hit.contains(&"Reading a buffer"),
                    "`{}` routes an overflow to {TOPIC} but no core section serves it \
                     (selector {sel:?}, matched {hit:?}): add it to the `serves:` lines of \
                     `## Output budgets` and `## Reading a buffer`",
                    tool.name()
                );
            }
        }
        let routed_here: Vec<&str> = routed
            .iter()
            .map(String::as_str)
            .filter(|t| !OWNED_ELSEWHERE.contains(t))
            .collect();
        assert_eq!(
            routed_here,
            vec![
                "call_graph",
                "grep",
                "read_file",
                "references",
                "run_command",
                "semantic_search",
                "symbols",
                "tree"
            ],
            "the tools that route an overflow to {TOPIC} changed; check each is served"
        );
    }

    /// End to end: an overflowing `run_command` ships the sections written for it, with the
    /// section markers, and not the whole guide (bug 7579b32b1cd2362f).
    #[tokio::test]
    async fn a_run_command_overflow_ships_sections_not_the_whole_guide() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let tool = tool_by_name(&server, "run_command");
        let big = tool
            .call_content(json!({"command": "yes filler | head -2000"}), &ctx)
            .await
            .unwrap();
        // Every block: the guide sections ride behind the primary block, which is all
        // `render_content` shows.
        let rendered = big
            .iter()
            .filter_map(|c| c.as_text().map(|t| t.text.clone()))
            .collect::<Vec<_>>()
            .join("\n");
        for marker in [
            "auto-injected get_guide('progressive-disclosure') § Output budgets",
            "auto-injected get_guide('progressive-disclosure') § Reading a buffer",
            "auto-injected get_guide('progressive-disclosure') § Background jobs: when no wake arrives",
        ] {
            assert!(
                rendered.contains(marker),
                "an overflowing run_command must ship {marker:?}; got: {rendered}"
            );
        }
        for pull_only in [
            "## Path-relative annotation",
            "## Buffer internals",
            "## Anti-patterns",
            "## Background jobs: start, end the turn",
            "### Reading the stderr of a buffered command",
        ] {
            assert!(
                !rendered.contains(pull_only),
                "the pull-only part {pull_only:?} must not ship on an overflow"
            );
        }
        assert!(
            !rendered.contains("auto-injected get_guide('progressive-disclosure') — first call"),
            "the whole-topic block must not ship for a declaring topic"
        );
    }

    // --- Section-grain delivery (Task 8) ---------------------------------
    //
    // `GUIDE_INDEX.declares(topic)` is true only for `librarian` in Phase 1.
    // These tests exercise the section-slice path for that topic and pin the
    // whole-topic path (byte-identical to pre-Task-8 behaviour) for a
    // non-declaring topic.

    /// Create a real tracker artifact via the `artifact` tool's `create` action
    /// and return its id. `append_entry`/`state_at` need a real, existing
    /// artifact to succeed — `call_content`'s guide-injection logic only
    /// runs on the underlying tool call's SUCCESS path (the `?` on
    /// `self.call(...)` short-circuits past it on any error), so an
    /// unmatched-shape or section-slice test that wants genuine guide
    /// delivery cannot use a placeholder id.
    ///
    /// Declares `entry_prefix: "T"` via `extra` — a prose-ledger
    /// `append_entry` call (no `entry_collection`) reads its id namespace
    /// from frontmatter (`allocate_entry_id`) and refuses with a
    /// `RecoverableError` JSON envelope (`ok: false`) otherwise. That
    /// envelope is itself a SUCCESSFUL `Tool::call` return (not a Rust
    /// `Err`), but `call_content`'s guide logic only fires past a genuine
    /// tool-level success — discovered by adding a temporary `eprintln!` in
    /// `guide_blocks_for` and seeing zero output for the append_entry call:
    /// the underlying `append_entry::call` was itself returning
    /// `Err(RecoverableError)` (`allocate_entry_id: ... does not declare an
    /// entry_prefix`), which `call_content`'s `?` on `self.call(...)`
    /// propagates straight past the hint computation.
    async fn create_tracker(server: &CodeScoutServer, rel_path: &str) -> String {
        let out = call_tool(
            server,
            "doc",
            json!({
                "action": "create",
                "rel_path": rel_path,
                "kind": "tracker",
                "title": "section-grain fixture",
                "body": "fixture body\n\n## Template for new entries\n\nboilerplate\n",
                "extra": {"entry_prefix": "T"}
            }),
        )
        .await;
        let primary = out[0].as_text().expect("primary block is text");
        let v: Value = serde_json::from_str(&primary.text).expect("primary block is JSON");
        v["id"]
            .as_str()
            .expect("create response carries an id")
            .to_string()
    }

    #[tokio::test]
    async fn append_entry_receives_only_the_entry_sections_not_the_whole_librarian_guide() {
        let (_dir, server) = make_server().await;
        // Deliberately NOT under docs/trackers/ or docs/issues/. `names_tracker_path`
        // (src/librarian/adapter.rs) routes a result naming such a path to the
        // `tracker-conventions` topic instead of `librarian`, and what that topic
        // serves for `create`/`get`/`find` is its own section set. (Measured
        // 2026-10-16: an `append_entry` result names no path, so it would reach
        // `librarian` either way; the fixture stays under `docs/specs/` so this
        // test measures only the librarian section it targets.)
        let id = create_tracker(&server, "docs/specs/fixture-a.md").await;
        let out = call_tool(
            &server,
            "doc",
            json!({"action": "append_entry", "id": id, "id_prefix": "T"}),
        )
        .await;
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("don't hand-maintain the table"),
            "expected the append_entry section, got: {}",
            guide.chars().take(400).collect::<String>()
        );
        let whole = crate::prompts::topic_body("librarian").unwrap();
        assert!(
            guide.len() < whole.len() / 2,
            "delivered {} B of a {} B guide — section grain is not engaged",
            guide.len(),
            whole.len()
        );
        // GuideDeliveryShape::Section must produce a hint distinguishable from
        // Whole — a collapse back to the single pre-fix "Full guide auto-injected"
        // string would pass every other assertion here while re-introducing a
        // hint that lies about what shipped (a slice, not the full topic).
        let hint = extract_hint(&out).unwrap_or_default();
        assert!(
            hint.contains("Section(s) of"),
            "expected a Section-shape hint, got: {hint}"
        );
    }

    #[tokio::test]
    async fn a_second_differently_shaped_call_delivers_a_different_section() {
        let (_dir, server) = make_server().await;
        // See the rel_path comment in the append_entry test above — a docs/trackers/
        // path here would route to `tracker-conventions` (no declared sections) and
        // starve both calls of a section-grain hint.
        let id = create_tracker(&server, "docs/specs/fixture-b.md").await;
        let first = guide_blocks(
            &call_tool(
                &server,
                "doc",
                json!({"action": "append_entry", "id": id, "id_prefix": "T"}),
            )
            .await,
        )
        .join("");
        let second =
            guide_blocks(&call_tool(&server, "doc", json!({"action": "find"})).await).join("");
        assert!(
            !second.is_empty(),
            "per-section ledger must allow a second slice"
        );
        assert_ne!(first, second);
    }

    #[tokio::test]
    async fn the_same_shape_twice_delivers_nothing_the_second_time() {
        let (_dir, server) = make_server().await;
        let _ = call_tool(&server, "doc", json!({"action": "find"})).await;
        let again =
            guide_blocks(&call_tool(&server, "doc", json!({"action": "find"})).await).join("");
        assert!(again.is_empty());
    }

    /// A declared section is still reachable after the result-based topic is spent.
    ///
    /// The two topic sources disagree for any librarian call touching
    /// `docs/trackers/` or `docs/issues/`: `names_tracker_path` sends it to
    /// `tracker-conventions` (which declares `path~`-qualified sections for the shapes
    /// that route to it, and before it declared any took the whole-topic path: a
    /// one-line pointer, its body being over `MAX_AUTO_INJECT_GUIDE_BYTES`), while
    /// the call's shape is declared by a `librarian.md` section. Before the
    /// fallthrough only the first source was ever consulted, so once
    /// `tracker-conventions` was spent such calls delivered **nothing at all**
    /// and their sections were unreachable for the rest of the session.
    ///
    /// **Spent means every section it has for THIS shape, not the topic.** With
    /// section grain `get` on a tracker is served `tracker-conventions` § Resume and
    /// § Querying the first time, so the fallthrough is reached on the SECOND `get`,
    /// which is why half 2 calls it twice.
    ///
    /// That is not a hypothetical: two tests above route around it explicitly,
    /// putting their fixtures under `docs/specs/` with the comment *"a
    /// docs/trackers/ path here would route to `tracker-conventions` ... and
    /// starve both calls of a section-grain hint"*. This test walks into it on
    /// purpose.
    ///
    /// Both halves are asserted together because each is monotone in a
    /// direction the other is blind to. Dropping the fallthrough leaves half 1
    /// passing; letting declarations WIN instead of falling through leaves half
    /// 2 passing while reverting `32736ca0` — the fix that routes tracker work
    /// to the only guide teaching `**Valid:**` and the entry-validity checks.
    ///
    /// Mutations that must kill this:
    /// - `candidates` truncated to `vec![content_topic]` → half 2 dies.
    /// - declaring topic pushed FIRST instead of appended → half 1 dies.
    #[tokio::test]
    async fn a_declared_section_still_arrives_once_the_content_topic_is_spent() {
        let (_dir, server) = make_server().await;

        // 1 — a create under docs/trackers/ must still route to the tracker guide
        //     first. What arrives is a SECTION of it (the topic is 59 KB, over the
        //     auto-inject bound the harness may save to disk unread), but the
        //     result-based topic still goes first and still claims the call. This is
        //     the behaviour `32736ca0` bought and
        //     `an_artifact_call_naming_a_tracker_path_delivers_the_tracker_guide`
        //     protects; the fallthrough must not cost it.
        let created = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/trackers/fallthrough-probe.md",
                "kind": "tracker",
                "title": "fallthrough probe",
                "body": "probe body"
            }),
        )
        .await;
        assert!(
            guide_blocks(&created)
                .join("")
                .contains("Trackers are living state"),
            "the result-based topic must still go first and still claim the call, with its \
             § Tracker artifacts BODY (not a marker, which an empty section would satisfy), \
             got: {}",
            guide_blocks(&created)
                .join("")
                .chars()
                .take(300)
                .collect::<String>()
        );
        let id = serde_json::from_str::<Value>(&created[0].as_text().unwrap().text)
            .expect("primary block is JSON")["id"]
            .as_str()
            .expect("create returns an id")
            .to_string();

        // 2 — a `get` on that same tracker. The first one is claimed by the
        //     result-based topic, which has sections for `get` on a tracker that
        //     `create` did not spend. The SECOND finds them spent, so this call used
        //     to deliver nothing. `artifact.get` is declared by librarian.md §
        //     Artifact Model, which should now arrive.
        let first_get = call_tool(&server, "doc", json!({"action": "get", "id": id})).await;
        assert!(
            guide_blocks(&first_get)
                .join("")
                .contains("A tracker that accumulates review passes by *appending*"),
            "the first `get` of a tracker is claimed by tracker-conventions § Resume, got: {}",
            guide_blocks(&first_get)
                .join("")
                .chars()
                .take(300)
                .collect::<String>()
        );
        let out = call_tool(&server, "doc", json!({"action": "get", "id": id})).await;
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("Every artifact is a markdown file with YAML frontmatter"),
            "the declared section's BODY must arrive once the content topic is \
             spent — asserting body text, not the `§ Artifact Model` marker, which \
             an empty section would satisfy. got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );
        assert!(
            !content_carries_guide_body(&out, "tracker-conventions")
                && !guide.contains("get_guide(\"tracker-conventions\")"),
            "one topic per call — the spent pointer must not ride along again"
        );
    }
    /// Every write the guide has sections for, and that can be routed safely, reaches its
    /// section from a REAL `doc` call, and names the file the write landed on.
    ///
    /// The declaration half is `guide_index::tests::tracker_write_shapes_ship_their_sections_and_only_theirs`
    /// (`match_sections` on a hand-built result); this is the half that table cannot see —
    /// whether the result a call really returns names the path the router reads. Until
    /// 2026-10-17 it did not: `append_entry`, `update_entry`, `augment` and `link` answered
    /// `{id, ...}` or the bare `"ok"`, so a `path~` declaration for them could never be chosen.
    ///
    /// Each step asserts text unique to the section it expects (a section is spent once per
    /// session, so a step proves its OWN section arrived). After the first call of a shape the
    /// topic is spent for it, and the NEXT call falls through to the librarian's section for
    /// the same shape: the second `append_entry` pins that fallthrough (it works because
    /// `topic_declaring` finds the librarian's unqualified declaration; see
    /// `the_fallback_for_every_routed_write_is_the_librarians_declaration`).
    ///
    /// The delivered bytes of the first `append_entry` are measured here too: 16,344 B before
    /// the sections that do not inform it were moved off, 12,928 B after (12,936 B re-measured
    /// 2026-10-18), bounded by `MAX_AUTO_INJECT_GUIDE_BYTES` (wrapper included).
    ///
    /// Mutations that must kill this: `write_target_id` returning `None` for an action (that
    /// step dies); `name_the_target` not resolving.
    #[tokio::test]
    async fn a_write_to_a_tracker_or_bug_file_is_routed_to_its_section() {
        let (_dir, server) = make_server().await;
        let primary = |out: &[rmcp::model::Content]| -> Value {
            serde_json::from_str(&out[0].as_text().expect("primary block is text").text)
                .expect("primary block is JSON")
        };
        let tracker = create_tracker(&server, "docs/trackers/write-routing-probe.md").await;

        // append_entry -> the entry law, from tracker-conventions and not the librarian.
        let out = call_tool(
            &server,
            "doc",
            json!({"action": "append_entry", "id": tracker, "id_prefix": "T"}),
        )
        .await;
        let named = primary(&out)["abs_path"].as_str().unwrap_or("").to_string();
        assert!(
            named.contains("docs/trackers/write-routing-probe.md"),
            "append_entry must name the tracker it wrote, got {:?}",
            primary(&out)
        );
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("**Never suffix an id.**"),
            "append_entry on a tracker must ship \u{a7} Entry ids, got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );
        assert!(
            content_carries_guide_body(&out, "tracker-conventions"),
            "and from tracker-conventions, not the librarian"
        );
        assert!(
            !guide.contains("Cite by **bare token**"),
            "the entry law must not drag \u{a7} Citing an entry (an update_entry section) with it"
        );
        assert!(
            !guide.contains("The ladder is **live body"),
            "\u{a7} Compaction informs body edits, not append_entry"
        );
        let delivered: usize = guide_blocks(&out).iter().map(String::len).sum();
        assert!(
            delivered <= crate::tools::guide_emit::MAX_AUTO_INJECT_GUIDE_BYTES,
            "the first append_entry delivers {delivered} B, over the auto-inject bound"
        );
        assert!(
            delivered <= crate::prompts::guide_index::WRITE_CEILING_APPEND_ENTRY,
            "the first append_entry delivers {delivered} B; measured 12,928 B on 2026-10-17, 12,936 B on 2026-10-18"
        );

        // The second append_entry: tracker-conventions is spent for this shape, so the
        // librarian's section for the same shape arrives (the fallthrough).
        let out = call_tool(
            &server,
            "doc",
            json!({"action": "append_entry", "id": tracker, "id_prefix": "T"}),
        )
        .await;
        assert!(
            guide_blocks(&out)
                .join("")
                .contains("don't hand-maintain the table")
                && !content_carries_guide_body(&out, "tracker-conventions"),
            "the second append_entry falls through to librarian \u{a7} Reach for augmentation, got: {}",
            render_content(&out)
        );

        // augment -> the sidecar sections. It answered the bare "ok"; it now answers an object
        // naming the tracker (ADR 2026-08-31, as every other write does).
        let out = call_tool(
            &server,
            "doc",
            json!({
                "action": "augment",
                "id": tracker,
                "augment": {"prompt": "probe", "entry_collection": "tasks", "params": {"tasks": []}}
            }),
        )
        .await;
        assert_eq!(primary(&out)["status"], "ok", "got {:?}", primary(&out));
        assert!(
            primary(&out)["abs_path"]
                .as_str()
                .unwrap_or("")
                .contains("docs/trackers/write-routing-probe.md"),
            "augment must name the tracker it wrote, got {:?}",
            primary(&out)
        );
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("If an artifact is meant to carry an augmentation"),
            "augment on a tracker must ship \u{a7} Declaring an augmentation, got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );
        // The FIRST augment of a tracker is claimed by tracker-conventions, so the librarian's
        // § Augmentation Lifecycle (the only other place `merge=true` replacing a params array
        // is explained) arrives on the SECOND. The warning therefore has to be in the section
        // this call does ship, or routing has delayed an anti-wipe warning: asserted here, and
        // sized by `WRITE_CEILING_AUGMENT`.
        assert!(
            guide.contains("**Before you augment:")
                && guide.contains("replaces the WHOLE collection"),
            "the first augment of a tracker must carry the merge=true wipe warning, got {} B: {}",
            guide.len(),
            guide.chars().take(400).collect::<String>()
        );
        let augment_delivered: usize = guide_blocks(&out).iter().map(String::len).sum();
        assert!(
            augment_delivered <= crate::prompts::guide_index::WRITE_CEILING_AUGMENT,
            "the first augment delivers {augment_delivered} B, over its measured ceiling"
        );

        // update_entry -> citing. The entry law was spent by the first append_entry, so what is
        // left to ship on this call is the section only update_entry carries.
        let out = call_tool(
            &server,
            "doc",
            json!({
                "action": "append_entry",
                "id": tracker,
                "entry_collection": "tasks",
                "id_prefix": "T",
                "entry": {"title": "probe task", "status": "open"},
                "title": "probe task",
                "body": "the probe entry",
                "anchor_heading": "## Template for new entries"
            }),
        )
        .await;
        let entry_id = primary(&out)["id"].as_str().unwrap_or("T-1").to_string();
        let out = call_tool(
            &server,
            "doc",
            json!({
                "action": "update_entry",
                "id": tracker,
                "entry_collection": "tasks",
                "entry_id": entry_id,
                "fields": {"status": "done"}
            }),
        )
        .await;
        assert!(
            primary(&out)["abs_path"]
                .as_str()
                .unwrap_or("")
                .contains("docs/trackers/"),
            "update_entry must name the tracker it wrote, got {:?}",
            primary(&out)
        );
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("Cite by **bare token**"),
            "update_entry on a tracker must ship \u{a7} Citing an entry, got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );

        // link -> cross-linking, and the path named is the SOURCE the link was written on.
        let other = primary(
            &call_tool(
                &server,
                "doc",
                json!({
                    "action": "create",
                    "rel_path": "docs/specs/write-routing-link-target.md",
                    "kind": "spec",
                    "title": "link target",
                    "body": "link target body"
                }),
            )
            .await,
        )["id"]
            .as_str()
            .expect("create id")
            .to_string();
        let out = call_tool(
            &server,
            "doc",
            json!({"action": "link", "src_id": tracker, "dst_id": other, "rel": "implements"}),
        )
        .await;
        assert!(
            primary(&out)["abs_path"]
                .as_str()
                .unwrap_or("")
                .contains("docs/trackers/write-routing-probe.md"),
            "link must name the artifact it wrote on, got {:?}",
            primary(&out)
        );
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("**Cite by ID in prose.**"),
            "link from a tracker must ship \u{a7} Cross-linking, got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );

        // Control: the same link written FROM a spec names the spec and is not claimed.
        let out = call_tool(
            &server,
            "doc",
            json!({"action": "link", "src_id": other, "dst_id": tracker, "rel": "implements"}),
        )
        .await;
        assert!(
            primary(&out)["abs_path"]
                .as_str()
                .unwrap_or("")
                .contains("docs/specs/"),
            "a link from a spec names the spec, got {:?}",
            primary(&out)
        );
        assert!(!content_carries_guide_body(&out, "tracker-conventions"));
    }

    /// Every routed write has the LIBRARIAN's unqualified declaration as the fallthrough topic.
    ///
    /// `emit_guide_sections` tries the result's topic first and, when that ships nothing (spent),
    /// the topic `GuideIndex::topic_declaring` names for the call's selector. That function takes
    /// the FIRST declaring topic in `BTreeMap` order, so "the fallback is the librarian" holds
    /// because `librarian` sorts before `tracker-conventions` and no other topic declares these
    /// shapes unqualified — an accident of two names. Renaming either topic would flip it and
    /// nothing else would notice. Pinned per shape, for the anti-wipe shape too (`doc.update`).
    #[test]
    fn the_fallback_for_every_routed_write_is_the_librarians_declaration() {
        use crate::prompts::guide_index::GUIDE_INDEX;
        for sel in [
            "doc.update",
            "doc.append_entry",
            "doc.update_entry",
            "doc.augment",
            "doc.link",
        ] {
            assert_eq!(
                GUIDE_INDEX.topic_declaring(Some(sel), &Value::Null),
                Some("librarian"),
                "the fallthrough topic for `{sel}` is no longer librarian: a result-less call \
                 would now be served another topic's section"
            );
        }
        assert!(
            "librarian" < "tracker-conventions",
            "topic_declaring resolves by BTreeMap order; the librarian must sort first"
        );
    }

    /// A status-changing `update` keeps routing to the librarian, so its anti-wipe sections
    /// arrive on the FIRST update, in either spelling of the status.
    ///
    /// The first cut named such an update's result and sent it to tracker-conventions. The
    /// engine ships one topic per call and stops at the first that ships something, so the
    /// sequence bug close -> tracker archive -> body edit delivered § Choosing a mode and
    /// § The shrink guard only after the THIRD call had run (measured). Here the sequence is
    /// driven end to end, and each call is asserted on its own: the warning is in the first
    /// update's delivery, and no update is claimed by tracker-conventions.
    /// docs/trackers/ledgers/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md
    #[tokio::test]
    async fn a_status_update_keeps_the_librarians_anti_wipe_sections_first() {
        let (_dir, server) = make_server().await;
        let primary = |out: &[rmcp::model::Content]| -> Value {
            serde_json::from_str(&out[0].as_text().expect("primary block is text").text)
                .expect("primary block is JSON")
        };
        let bug = |slug: &'static str| {
            let server = &server;
            async move {
                primary_id(
                    &call_tool(
                        server,
                        "doc",
                        json!({
                            "action": "create",
                            "rel_path": format!("docs/issues/2026-10-17-{slug}.md"),
                            "kind": "bug",
                            "title": slug,
                            "body": "probe body"
                        }),
                    )
                    .await,
                )
            }
        };
        fn primary_id(out: &[rmcp::model::Content]) -> String {
            serde_json::from_str::<Value>(&out[0].as_text().unwrap().text).unwrap()["id"]
                .as_str()
                .expect("create id")
                .to_string()
        }
        let bug_a = bug("status-seq-a").await;
        let bug_b = bug("status-seq-b").await;
        let tracker = create_tracker(&server, "docs/trackers/status-seq-tracker.md").await;

        // 1. bug close, status in the patch.
        let out = call_tool(
            &server,
            "doc",
            json!({
                "action": "update", "id": bug_a,
                "patch": {"status": "fixed",
                          "extra": {"no_fix_commit": "probe fixture; nothing was committed"}}
            }),
        )
        .await;
        assert!(
            primary(&out).get("abs_path").is_none(),
            "a status update names no path: {:?}",
            primary(&out)
        );
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("Avoid this anti-pattern")
                && !content_carries_guide_body(&out, "tracker-conventions"),
            "the FIRST update, a status change, ships the librarian's anti-wipe section, got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );

        // 2. tracker archive, status in the patch; 3. a body edit. Neither is claimed.
        for patch in [json!({"status": "archived"}), json!({"title": "renamed"})] {
            let out = call_tool(
                &server,
                "doc",
                json!({"action": "update", "id": tracker, "patch": patch}),
            )
            .await;
            assert!(
                primary(&out).get("abs_path").is_none(),
                "{:?}",
                primary(&out)
            );
            assert!(
                !content_carries_guide_body(&out, "tracker-conventions"),
                "an update must not be claimed by tracker-conventions ({patch})"
            );
        }

        // The other spelling, `doc(update, id, status=...)`: the top-level shortcut.
        let out = call_tool(
            &server,
            "doc",
            json!({"action": "update", "id": bug_b, "status": "investigating"}),
        )
        .await;
        assert!(
            primary(&out).get("abs_path").is_none()
                && !content_carries_guide_body(&out, "tracker-conventions"),
            "the top-level `status` spelling is not named or claimed either: {}",
            render_content(&out)
        );
    }

    /// `make_server`, minus the injected session identity: the `Anonymous` tier, where the
    /// guide ledger belongs to no conversation and the destructive first-use gate stands down.
    async fn make_anonymous_server() -> (tempfile::TempDir, CodeScoutServer) {
        let dir = tempfile::Builder::new().prefix(".tmp").tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let ws_path = dir.path().join("librarian-workspace.toml");
        std::fs::write(&ws_path, "").unwrap();
        let env = ServerEnv {
            librarian: crate::librarian::LibrarianEnv {
                workspace: Some(ws_path),
                db: Some(dir.path().join("librarian.db")),
                ..Default::default()
            },
            ..test_env(dir.path())
        };
        let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
            .await
            .unwrap();
        let lsp = LspManager::new_arc();
        let server = CodeScoutServer::from_parts_with_env(agent, lsp, false, env).await;
        (dir, server)
    }

    /// Anonymous tier (no session identity): the destructive gate holds nothing, so a forced
    /// status update RUNS unheld, and what it ships after must still be the librarian's.
    ///
    /// Measured on the first cut: a forced status update ran unheld and shipped 9,048 B of
    /// tracker-conventions; the next call, a forced wholesale `patch.body`, ran without the
    /// warning, which arrived only after it. Before that change the first forced status update
    /// in this tier got the librarian's sections after it ran. This pins that behaviour.
    #[tokio::test]
    async fn the_anonymous_tier_still_gets_the_anti_wipe_sections_after_a_forced_status_update() {
        let (_dir, server) = make_anonymous_server().await;
        let ctx = shared_ctx(&server);
        let created = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/issues/2026-10-17-anon-tier-probe.md",
                "kind": "bug",
                "title": "anon tier probe",
                "body": "probe body"
            }),
        )
        .await;
        let id = serde_json::from_str::<Value>(&created[0].as_text().unwrap().text).unwrap()["id"]
            .as_str()
            .expect("create id")
            .to_string();
        assert!(
            ctx.guide_hints_emitted.lock().key().is_none(),
            "premise: this ledger belongs to no conversation, so the gate stands down"
        );
        let out = call_tool(
            &server,
            "doc",
            json!({
                "action": "update", "id": id, "force": true,
                "patch": {"status": "wontfix",
                          "extra": {"no_fix_commit": "probe fixture; nothing was committed"}}
            }),
        )
        .await;
        let first = out[0].as_text().unwrap().text.clone();
        assert!(
            !first.contains("\"executed\":false"),
            "premise: the anonymous tier is never held, got {first}"
        );
        assert!(
            !first.contains("abs_path"),
            "a status update names no path in the anonymous tier either: {first}"
        );
        let guide = guide_blocks(&out).join("");
        assert!(
            guide.contains("Avoid this anti-pattern")
                && !content_carries_guide_body(&out, "tracker-conventions"),
            "the call that ran unheld must ship the librarian's anti-wipe section with its \
             result, got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );
    }

    /// Guide-ordering decision B is untouched: a FORCED update is destructive, so the first one
    /// of a session is HELD and what is served before it runs is exactly the librarian's
    /// § Choosing a mode and § The shrink guard, the anti-wipe sections a result-less call
    /// selects. The identical re-issue runs and ships nothing from tracker-conventions.
    /// A fresh session: the gate holds only a section it has not served yet.
    #[tokio::test]
    async fn a_forced_status_update_is_held_behind_the_anti_wipe_sections_and_then_runs() {
        let (_dir, server) = make_server().await;
        let primary_text = |out: &[rmcp::model::Content]| -> String {
            out[0]
                .as_text()
                .expect("primary block is text")
                .text
                .clone()
        };
        let bug = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/issues/2026-10-17-forced-update-probe.md",
                "kind": "bug",
                "title": "forced update probe",
                "body": "probe body"
            }),
        )
        .await;
        let bug_id = serde_json::from_str::<Value>(&primary_text(&bug)).expect("primary is JSON")
            ["id"]
            .as_str()
            .expect("create id")
            .to_string();
        let forced = json!({
            "action": "update", "id": bug_id, "force": true,
            "patch": {"status": "wontfix",
                      "extra": {"no_fix_commit": "probe fixture; nothing was committed"}}
        });
        let held = call_tool(&server, "doc", forced.clone()).await;
        assert!(
            primary_text(&held).contains("\"executed\":false"),
            "the first forced update is held, got: {}",
            render_content(&held)
        );
        let before = guide_blocks(&held).join("");
        assert!(
            before.contains("\u{a7} Choosing a mode") && before.contains("\u{a7} The shrink guard"),
            "the held call is served exactly the librarian's anti-wipe sections, got: {}",
            before.chars().take(400).collect::<String>()
        );
        assert!(
            !content_carries_guide_body(&held, "tracker-conventions"),
            "and nothing from tracker-conventions before the update runs"
        );
        let ran = call_tool(&server, "doc", forced).await;
        assert!(
            !primary_text(&ran).contains("\"executed\":false"),
            "premise: the re-issued update ran, got: {}",
            render_content(&ran)
        );
        assert!(
            !content_carries_guide_body(&ran, "tracker-conventions"),
            "a status update is not claimed by tracker-conventions after it runs either"
        );
    }

    /// The first call of each shape that routes to `tracker-conventions` ships a
    /// section of it, with the section's BODY, and never the pointer the whole-topic
    /// path sent while the guide was over the auto-inject bound.
    ///
    /// This is the residual of the parent bug
    /// (`docs/issues/archive/2026-08-31-a-served-section-can-be-unreachable-via-topic-routing.md`):
    /// a session's first tracker-path call used to ship the whole guide, then a pointer.
    /// Driven through real `doc` calls, because what routes to the topic is the
    /// RESULT's content and a `match_sections` probe bypasses exactly that gate.
    ///
    /// Each step asserts body text unique to the section it expects, and the three
    /// steps are chosen so every one finds the previous steps' sections spent — so a
    /// step that passes proves its OWN section arrived, not a repeat:
    ///   1. `create` under `docs/trackers/` → Tracker artifacts, Declaring a ledger, Make the
    ///      tracker guarded
    ///   2. `get` of that tracker            → A `## Resume` states its own currency, Querying
    ///   3. `find` of trackers               → nothing new (Querying was spent by the get)
    ///
    /// A bug file's create, get and find are not among the shapes: its procedure is the
    /// repo's bug template, so those calls route to `librarian`
    /// (`a_bug_file_is_not_routed_to_tracker_conventions` below).
    #[tokio::test]
    async fn the_first_call_of_each_routed_shape_ships_a_tracker_conventions_section() {
        let (_dir, server) = make_server().await;
        let pointer = "NOT auto-injected";

        let created = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/trackers/section-grain-probe.md",
                "kind": "tracker",
                "title": "section grain probe",
                "body": "probe body"
            }),
        )
        .await;
        let guide = guide_blocks(&created).join("");
        for want in [
            "Trackers are living state",
            "A **ledger** owns an id namespace",
            "**Declare `entry_prefix`.**",
        ] {
            assert!(
                guide.contains(want),
                "create under docs/trackers/ must ship `{want}`, got {} B: {}",
                guide.len(),
                guide.chars().take(300).collect::<String>()
            );
        }
        assert!(!guide.contains(pointer), "a section set is not a pointer");
        assert!(
            !guide.contains("Never suffix an id"),
            "the whole guide must not ship on a create"
        );
        let id = serde_json::from_str::<Value>(&created[0].as_text().unwrap().text)
            .expect("primary block is JSON")["id"]
            .as_str()
            .expect("create returns an id")
            .to_string();

        let got = call_tool(&server, "doc", json!({"action": "get", "id": id})).await;
        let guide = guide_blocks(&got).join("");
        for want in [
            "A tracker that accumulates review passes by *appending*",
            "The canonical",
        ] {
            assert!(
                guide.contains(want),
                "get of a tracker must ship `{want}`, got {} B: {}",
                guide.len(),
                guide.chars().take(300).collect::<String>()
            );
        }
        assert!(
            !guide.contains("Trackers are living state"),
            "\u{a7} Tracker artifacts was spent by the create and must not ship again"
        );

        // `get` of a tracker served § Querying too (it declares both `doc.get` and `doc.find`
        // on a tracker), so the `find` finds it spent and ships it no more.
        let found = call_tool(&server, "doc", json!({"action": "find", "kind": "tracker"})).await;
        let guide = guide_blocks(&found).join("");
        assert!(
            !guide.contains("The canonical"),
            "\u{a7} Querying was spent by the get and must not ship again"
        );
        assert!(!guide.contains(pointer));
    }
    /// Archiving through `doc(action="move")` ships the `tracker-conventions` sections that
    /// describe that flow, for a tracker. A bug file's move ships none of them: its procedure
    /// is the repo's bug template, which points at the guide for the sweep.
    ///
    /// `move` answers `old_abs_path`/`new_abs_path` and no `abs_path`, so before the router
    /// scanned those keys the call routed to `librarian` and these sections -- stage both
    /// halves, re-point the citations -- were declared nowhere and reached nobody.
    /// Driven through real `doc` calls because what routes is the RESULT's content, which a
    /// `match_sections` probe bypasses.
    ///
    /// Two deliveries are asserted separately, because they come from different topics at
    /// different times: the FIRST destructive `doc.move` of a session is held BEFORE it runs
    /// and served `librarian` § Archiving / Moving Trackers (input-derivable, so the gate
    /// cannot see the result); the identical re-issue executes and ships the
    /// `tracker-conventions` sections the result's paths select. Each tracker case gets a
    /// fresh server, since sections already spent in a session are not served again.
    /// docs/trackers/ledgers/bugs/2026-11-22-tracker-conventions-sections-that-a-write-needs-are-declared.md
    #[tokio::test]
    async fn moving_a_tracker_ships_the_archive_sections_and_a_bug_file_ships_none() {
        /// `(guide text served with the hold, guide text served after the executed move,
        /// text of the create call's guide)`.
        async fn create_then_move(kind: &str, from: &str, to: &str) -> (String, String, String) {
            let (_dir, server) = make_server().await;
            let created = call_tool(
                &server,
                "doc",
                json!({
                    "action": "create",
                    "rel_path": from,
                    "kind": kind,
                    "title": "archive section probe",
                    "body": "probe body"
                }),
            )
            .await;
            let id = serde_json::from_str::<Value>(&created[0].as_text().unwrap().text)
                .expect("primary block is JSON")["id"]
                .as_str()
                .expect("create returns an id")
                .to_string();
            let move_call = json!({"action": "move", "id": id, "new_rel_path": to});

            let held = call_tool(&server, "doc", move_call.clone()).await;
            let first: Value = serde_json::from_str(&held[0].as_text().unwrap().text)
                .expect("primary block is JSON");
            assert_eq!(
                first.get("executed"),
                Some(&json!(false)),
                "the first destructive doc.move of a session must be held, got {first}"
            );

            let moved = call_tool(&server, "doc", move_call).await;
            let primary: Value = serde_json::from_str(&moved[0].as_text().unwrap().text)
                .expect("primary block is JSON");
            assert!(
                primary.get("new_abs_path").is_some(),
                "the re-issued move must have executed, got {primary}"
            );
            (
                guide_blocks(&held).join(""),
                guide_blocks(&moved).join(""),
                guide_blocks(&created).join(""),
            )
        }

        fn assert_ships(guide: &str, what: &str, wants: &[&str]) {
            for want in wants {
                assert!(
                    guide.contains(want),
                    "{what} must ship `{want}`, got {} B: {}",
                    guide.len(),
                    guide.chars().take(300).collect::<String>()
                );
            }
            assert!(
                !guide.contains("NOT auto-injected"),
                "{what}: a section set is not a pointer"
            );
            assert!(
                !guide.contains("Never suffix an id"),
                "{what}: the whole guide must not ship"
            );
        }

        // The hold serves `librarian`, never a tracker-conventions section.
        let librarian_hold = "**Stage both halves: `git add -- <old> <new>`";
        let tracker_stage = "**And stage BOTH halves of the move together";

        let (held, after, created) = create_then_move(
            "bug",
            "docs/issues/2026-10-16-archive-probe.md",
            "docs/issues/archive/2026-10-16-archive-probe.md",
        )
        .await;
        assert_ships(&held, "the hold of a bug move", &[librarian_hold]);
        // A bug file's procedure is the repo's bug template: neither its create nor its move
        // routes to `tracker-conventions`, so no section of it ships on any of the three calls.
        for (what, text) in [
            ("create", &created),
            ("hold", &held),
            ("executed move", &after),
        ] {
            for marker in [tracker_stage, "Trackers are living state"] {
                assert!(
                    !text.contains(marker),
                    "a bug file's {what} must not ship `{marker}`"
                );
            }
        }

        let (held, after, _) = create_then_move(
            "tracker",
            "docs/trackers/archive-probe.md",
            "docs/trackers/archive/archive-probe.md",
        )
        .await;
        assert_ships(&held, "the hold of a tracker move", &[librarian_hold]);
        assert_ships(
            &after,
            "the executed move of a tracker",
            &[
                // one distinctive sentence per section, in document order
                "Archive through the catalog",
                tracker_stage,
                "**Then re-point the citations, in the same commit as the move",
                "**Verifying the sweep afterward needs a different pattern",
                "sees BOTH forms, and tells you which is",
                "Be precise about *why* a green run proves nothing here",
            ],
        );
        assert!(
            !after.contains(librarian_hold),
            "the librarian section was spent at the hold and must not repeat"
        );
        // Its lead instruction is `doc.update`, the call that needs it; it stays pull-only.
        assert!(
            !after.contains("preferred path is in-place archival"),
            "\u{a7} Archiving a tracker is waived and must not ship after a move"
        );
    }
    /// A bug file's create, get and find ship nothing from `tracker-conventions`. The guide holds
    /// the mechanics every repo shares; a bug file's procedure is the repo's bug template, so
    /// these calls route to `librarian`. Driven through real `doc` calls, because what routes is
    /// the RESULT's content, which a `match_sections` probe bypasses.
    #[tokio::test]
    async fn a_bug_file_is_not_routed_to_tracker_conventions() {
        let (_dir, server) = make_server().await;
        let created = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/issues/2026-11-11-not-routed-probe.md",
                "kind": "bug",
                "title": "not routed probe",
                "body": "probe body"
            }),
        )
        .await;
        let id = serde_json::from_str::<Value>(&created[0].as_text().unwrap().text)
            .expect("primary block is JSON")["id"]
            .as_str()
            .expect("create returns an id")
            .to_string();
        let got = call_tool(&server, "doc", json!({"action": "get", "id": id})).await;
        let found = call_tool(&server, "doc", json!({"action": "find", "kind": "bug"})).await;
        for (what, blocks) in [("create", &created), ("get", &got), ("find", &found)] {
            let guide = guide_blocks(blocks).join("");
            for marker in [
                "Trackers are living state",
                "A **ledger** owns an id namespace",
                "The canonical",
            ] {
                assert!(
                    !guide.contains(marker),
                    "a bug file's {what} must not ship tracker-conventions text `{marker}`, got {} B: {}",
                    guide.len(),
                    guide.chars().take(300).collect::<String>()
                );
            }
        }
    }

    /// The WORST-CASE `doc.move` delivery has its own byte budget, separate from the p50
    /// session's.
    ///
    /// Archiving a tracker is the largest real draw of any single `doc` call: the hold
    /// serves `librarian` § Archiving / Moving Trackers before the move runs, and the
    /// re-issue then ships six `tracker-conventions` sections selected by the result's
    /// paths. (A bug file's move ships none of them: see
    /// `moving_a_tracker_ships_the_archive_sections_and_a_bug_file_ships_none`.) The p50
    /// fixture cannot carry it: its `move` goes `docs/specs/` to
    /// `docs/specs/`, which names no tracked path, and a p50 session does not archive trackers,
    /// so folding a rare worst case into it would either raise its derived ceiling (a spec
    /// amendment, and these budgets only move down) or hide a regression in the common
    /// case behind the slack the rare one needs. Two populations, two ceilings.
    ///
    /// Counts every block after the primary on BOTH `move` calls (the hold and the
    /// executed re-issue), in an identified session, which is the one that pays both. The
    /// create that makes the target file is not counted: its sections are another shape's
    /// and are disjoint from these (the move test above asserts they do not repeat).
    ///
    /// Same discipline as the p50 ceiling: the number is MEASURED, set a fixed margin
    /// above, and raising it is a decision, not a fix; when it fires, shrink or split a
    /// section. The fixture root must not reach the counted bytes (asserted), so the total
    /// is a property of the guides and not of this machine's temp path.
    /// docs/issues/2026-10-17-p50-emission-budget-fixture-never-archives-a-bug-file-so-the-largest-doc-move-delivery-is-unbudgeted.md
    #[tokio::test]
    async fn a_tracker_archive_move_stays_under_its_own_emission_byte_ceiling() {
        // MEASURED 2026-10-17: 13,758 B (hold 2,271 B + executed 11,487 B), read from this
        // test's own failure message at ceiling 0, plus the same 128 B margin the p50
        // ceiling carries over its measurement. Not derived from section sizes: the six
        // sections sum to about 9.6 KB and the rest is block wrappers and the librarian
        // hold, which is why it is read off a run. Never raise it to fit.
        //
        // RE-MEASURED 2026-10-18 (throwaway `eprintln!`): 13,783 B (hold 2,290 B + executed
        // 11,493 B), margin 103 B against the 13,886 B ceiling below. 25 B over the figure
        // above: 18 B drifted before the block-seam fix, 7 B from it (`trailing_block`;
        // with the prefix reverted the same run read 13,776 B = hold 2,289 + executed
        // 11,487). The ceiling is unchanged.
        // RE-MEASURED 2026-11-11, after the bug-file sections left `tracker-conventions` and a
        // bug file's move stopped routing to it. The test now archives a TRACKER, the move that
        // still ships the six sweep sections: 7,060 B (hold 2,336 B + executed 4,724 B), read
        // from this test's own failure message at ceiling 0, plus the same 128 B margin. Down
        // from 13,886 B: the sections are shorter and a bug file's move ships none of them.
        const CEILING: usize = 7_188;

        let (dir, server) = make_server().await;
        let created = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/trackers/2026-10-17-budget-probe.md",
                "kind": "tracker",
                "title": "archive budget probe",
                "body": "probe body"
            }),
        )
        .await;
        let id = serde_json::from_str::<Value>(&created[0].as_text().unwrap().text)
            .expect("primary block is JSON")["id"]
            .as_str()
            .expect("create returns an id")
            .to_string();
        let move_call = json!({
            "action": "move", "id": id,
            "new_rel_path": "docs/trackers/archive/2026-10-17-budget-probe.md"
        });

        let held = call_tool(&server, "doc", move_call.clone()).await;
        let first: Value =
            serde_json::from_str(&held[0].as_text().unwrap().text).expect("primary is JSON");
        assert_eq!(
            first.get("executed"),
            Some(&json!(false)),
            "premise: the first destructive doc.move is held, got {first}"
        );
        let moved = call_tool_checked(&server, "doc", move_call, "move").await;

        let (held_blocks, moved_blocks) = (guide_blocks(&held), guide_blocks(&moved));
        let (held_bytes, moved_bytes): (usize, usize) = (
            held_blocks.iter().map(String::len).sum(),
            moved_blocks.iter().map(String::len).sum(),
        );
        let total = held_bytes + moved_bytes;

        let root = dir.path().to_string_lossy().into_owned();
        for b in held_blocks.iter().chain(&moved_blocks) {
            assert!(
                !b.contains(&root),
                "a counted block carries the fixture root, so the total would measure this \
                 machine's temp path: {}",
                b.chars().take(200).collect::<String>()
            );
        }
        // Non-vacuity, in the payload: a vanished section lowers the total, so a byte
        // count alone moves the safe way when content disappears.
        let all = held_blocks
            .iter()
            .chain(&moved_blocks)
            .cloned()
            .collect::<String>();
        for want in [
            "**Stage both halves: `git add -- <old> <new>`",
            "**And stage BOTH halves of the move together",
            "**Then re-point the citations, in the same commit as the move",
            "**Verifying the sweep afterward needs a different pattern",
            "sees BOTH forms, and tells you which is",
            "Be precise about *why* a green run proves nothing here",
        ] {
            assert!(all.contains(want), "the worst case must ship `{want}`");
        }

        assert!(
            total <= CEILING,
            "a tracker-archive move emitted {total} B after the primary (hold {held_bytes} B + \
             executed {moved_bytes} B), ceiling {CEILING} B, margin {} B. Raising CEILING is \
             a decision, not a fix: shrink or split a `doc.move` section in \
             tracker-conventions or librarian, or narrow a `serves:` declaration.",
            CEILING.saturating_sub(total)
        );
    }

    /// A real `doc(action="list_stale")` against an augmented tracker is served the
    /// librarian refresh-cycle section, not the `tracker-conventions` preamble.
    ///
    /// The result's `items[].abs_path` names a `docs/trackers/` file, which used to route
    /// the call to `tracker-conventions`; no section there declares `doc.list_stale`, so the
    /// caller got the preamble and the next-action text (gather, synthesize, update with
    /// `commit_refresh=true`) stayed unserved on that call. Driven through real `doc` calls
    /// because what routes is the RESULT's content. The tracker is created WITH its
    /// augmentation so no earlier call has already spent `librarian` § Augmentation
    /// Lifecycle (which `doc.augment` also declares).
    /// docs/issues/2026-10-17-doc-list-stale-on-an-augmented-tracker-routes-to-tracker-conventions-and-gets-only-the-preamble.md
    #[tokio::test]
    async fn list_stale_on_an_augmented_tracker_ships_the_refresh_cycle_not_a_preamble() {
        let (_dir, server) = make_server().await;
        let created = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/trackers/stale-probe.md",
                "kind": "tracker",
                "title": "stale probe",
                "body": "probe body",
                "augment": {"prompt": "keep the probe"}
            }),
        )
        .await;
        let id = serde_json::from_str::<Value>(&created[0].as_text().unwrap().text)
            .expect("primary block is JSON")["id"]
            .as_str()
            .expect("create returns an id")
            .to_string();

        let listed = call_tool(
            &server,
            "doc",
            json!({"action": "list_stale", "threshold_hours": 0}),
        )
        .await;
        let primary: Value =
            serde_json::from_str(&listed[0].as_text().unwrap().text).expect("primary is JSON");
        let items = primary["items"]
            .as_array()
            .expect("list_stale returns items");
        assert!(
            items.iter().any(|i| i["id"] == json!(id)
                && i["abs_path"]
                    .as_str()
                    .is_some_and(|p| p.replace('\\', "/").contains("docs/trackers/"))),
            "premise: the result names the augmented tracker under docs/trackers/, got {primary}"
        );

        let guide = guide_blocks(&listed).join("");
        assert!(
            guide.contains("**Refresh cycle** (run by the agent, not automatic)"),
            "list_stale must ship the refresh cycle, got {} B: {}",
            guide.len(),
            guide.chars().take(300).collect::<String>()
        );
        assert!(
            !guide.contains("no section declares this call's shape"),
            "list_stale must not be served a tracker-conventions preamble"
        );

        let again = call_tool(
            &server,
            "doc",
            json!({"action": "list_stale", "threshold_hours": 0}),
        )
        .await;
        assert!(
            guide_blocks(&again).is_empty(),
            "the spent section must not ship again, got {:?}",
            guide_blocks(&again)
                .join("")
                .chars()
                .take(200)
                .collect::<String>()
        );
    }

    /// A guide too large to auto-inject is delivered by SECTION, never whole, and the
    /// bare topic is stamped only by a deliberate explicit fetch.
    ///
    /// The harness may save an oversized tool result to disk and show the model
    /// only a ~2 KB preview of block 0; the guide is always a later block, so a
    /// 59 KB `tracker-conventions` shipped whole could be marked delivered while
    /// the model never saw a byte of it
    /// (`docs/issues/archive/2026-09-24-a-guide-in-a-result-the-harness-saves-to-disk-is-marked-delivered-unread.md`).
    /// Until `tracker-conventions` declared `serves:` sections this was the pointer
    /// path end to end; that path now has no live guide to run on and is pinned by
    /// `guide_emit::tests::an_oversize_whole_topic_guide_ships_a_pointer_and_does_not_stamp_the_topic`
    /// with a small bound.
    ///
    /// Asserted on the LEDGER as well as the blocks: a response-shape check alone
    /// is satisfied by a block that is stamped and then dropped by the client.
    /// The explicit fetch is asserted too: `get_guide` must still return the full
    /// body, and stamping on that deliberate read is what retires the topic.
    ///
    /// Positive twin (a small whole-topic guide still ships whole and stamps):
    /// `guide_emit::tests::a_non_declaring_topic_ships_whole_and_stamps_the_bare_topic`.
    #[tokio::test]
    async fn an_oversize_guide_ships_sections_not_its_body_and_only_an_explicit_fetch_stamps_the_topic(
    ) {
        let (_dir, server) = make_server().await;
        let ledger = server.live_ledger();

        let created = call_tool(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/trackers/oversize-pointer-probe.md",
                "kind": "tracker",
                "title": "oversize pointer probe",
                "body": "probe body"
            }),
        )
        .await;

        // The corpus has no oversize NON-declaring topic left, so the pointer path
        // itself is pinned in `guide_emit::tests`, driven with a small bound. What
        // this asserts is the half only a live server can: the 59 KB guide is not
        // shipped whole, and shipping its sections does not stamp the bare topic.
        let guide = guide_blocks(&created).join("");
        assert!(
            guide.len() < crate::tools::guide_emit::MAX_AUTO_INJECT_GUIDE_BYTES,
            "a section set must stay under the auto-inject bound, got {} B",
            guide.len()
        );
        assert!(
            !guide.contains("Never suffix an id"),
            "a create must not ship the guide's whole body (§ Entry ids is in it)"
        );
        let hint = extract_hint(&created).unwrap_or_default();
        assert!(
            hint.contains("Section(s) of 'tracker-conventions'")
                && !hint.contains("do not re-call"),
            "the _guide_hint must say a slice shipped, not the full guide, got: {hint}"
        );
        assert!(
            !ledger.lock().contains("tracker-conventions"),
            "a section delivery must not stamp the BARE topic — that stamp means the model \
             has the whole guide and is what suppresses the rest of it for the session"
        );
        assert!(
            ledger
                .lock()
                .contains("tracker-conventions#Tracker artifacts (docs/trackers/)"),
            "each delivered section is stamped under its own key"
        );

        // An explicit fetch returns the whole body, and that deliberate read is what
        // stamps the topic.
        let fetched = call_tool(
            &server,
            "get_guide",
            json!({"topic": "tracker-conventions"}),
        )
        .await;
        let fetched_len: usize = fetched
            .iter()
            .filter_map(|c| c.as_text())
            .map(|t| t.text.len())
            .sum();
        assert!(
            fetched_len > crate::tools::guide_emit::MAX_AUTO_INJECT_GUIDE_BYTES,
            "an explicit get_guide must still return the full body, got {fetched_len} B"
        );
        assert!(ledger.lock().contains("tracker-conventions"));
    }

    /// A call that delivers nothing must not refresh the stamps it did not use.
    ///
    /// `GuideLedger::insert` refreshes and persists on a repeat — deliberately,
    /// since the stamp means "last delivered" and that is what `expire_idle`
    /// reads. `guide_blocks_for` used it as its already-sent *test*, so an
    /// all-sections-already-sent call inserted once per matched section (the
    /// `if` gated only the `push`) and returned empty. The bill lands in a
    /// different place per tier, and neither tier pays both:
    ///
    /// - identified (`GuideLedger::load`, `path: Some`, `idle_ttl: None`) — a
    ///   staged write + rename per nothing-delivered call; the stamp itself is
    ///   never read for expiry, since `tick()` no-ops without a TTL.
    /// - anonymous (`path: None`, `idle_ttl: Some`) — `persist` returns early,
    ///   but the refresh defers re-arm, and re-arm is the only thing standing
    ///   between a second conversation on one process and permanent starvation.
    ///
    /// This asserts the tier-independent half: the stamp does not move. It is
    /// the observable both harms derive from, and it needs no TTL plumbing.
    ///
    /// Mutation that must kill this: restore `if emitted.insert(key)` as the
    /// loop's already-sent test in `guide_blocks_for`.
    #[tokio::test]
    async fn a_call_that_delivers_nothing_does_not_refresh_the_stamp() {
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);

        let first =
            guide_blocks(&call_tool(&server, "doc", json!({"action": "find"})).await).join("");
        assert!(
            !first.is_empty(),
            "setup: the first call must deliver a section for there to be a stamp to refresh"
        );

        // Age the librarian section stamps by an hour. Only those: `call_tool`
        // warms the opener slot, so an unfiltered sweep would also catch keys
        // this test is not about.
        let tracked: Vec<String> = {
            let mut led = ctx.guide_hints_emitted.lock();
            let keys: Vec<String> = led
                .stamps_for_test()
                .into_iter()
                .map(|(k, _)| k)
                .filter(|k| k.starts_with("librarian#"))
                .collect();
            assert!(
                !keys.is_empty(),
                "setup: expected at least one librarian section stamp, got none"
            );
            for k in &keys {
                led.backdate_for_test(k, chrono::Duration::hours(1));
            }
            keys
        };

        let again =
            guide_blocks(&call_tool(&server, "doc", json!({"action": "find"})).await).join("");
        assert!(
            again.is_empty(),
            "setup: the repeat shape must deliver nothing, got {} B",
            again.len()
        );

        let led = ctx.guide_hints_emitted.lock();
        let stamps: std::collections::BTreeMap<String, _> =
            led.stamps_for_test().into_iter().collect();
        let now = chrono::Utc::now();
        for key in &tracked {
            let at = stamps
                .get(key)
                .unwrap_or_else(|| panic!("`{key}` vanished from the ledger"));
            assert!(
                now - *at > chrono::Duration::minutes(30),
                "`{key}` was refreshed by a call that delivered nothing. The stamp means \
                 \"last delivered\"; moving it on silence defers an anonymous-tier re-arm \
                 and rewrites the ledger file for zero bytes shipped."
            );
        }
    }

    #[tokio::test]
    async fn an_unmatched_shape_receives_the_preamble_not_the_whole_topic() {
        let (_dir, server) = make_server().await;
        // `state_at` is a real, low-volume action that genuinely succeeds
        // against a real artifact id; Task 6 declares nothing for it (only
        // `graft` and `state_at` are undeclared actions on `artifact`, and
        // `graft` additionally needs a SECOND real artifact to succeed —
        // `state_at` only needs one, plus a bare timestamp, since a missing
        // `commit`/`timestamp` short-circuits before the guide logic runs).
        let id = create_tracker(&server, "docs/trackers/fixture-c.md").await;
        let out = call_tool(
            &server,
            "doc",
            json!({"action": "state_at", "artifact_id": id, "timestamp": 1_700_000_000_000i64}),
        )
        .await;
        let guide = guide_blocks(&out).join("");
        let entry = crate::prompts::guide_index::GUIDE_INDEX
            .topic("librarian")
            .unwrap();
        assert!(guide.contains(entry.preamble.trim()));
        assert!(
            guide.len() < 2000,
            "preamble fallback must be small, got {} B",
            guide.len()
        );
        // The one guard that actually catches deleting the pointer line
        // (`types.rs`'s preamble-fallback block): a bare `contains("get_guide")`
        // is vacuous here, because `librarian.md`'s own preamble text embeds
        // `see get_guide("tracker-conventions")` (lines 5-6) and is included
        // verbatim in the fallback block regardless of whether the pointer
        // line below it survives. Assert the emitted pointer sentence itself.
        assert!(
            guide.contains("Call `get_guide(\"librarian\")` for the full topic"),
            "fallback must point at the full topic with the actual emitted \
             pointer sentence, got: {}",
            guide.chars().take(600).collect::<String>()
        );
        // GuideDeliveryShape::Preamble must NOT reuse the old Whole-shape hint
        // string ("do not re-call get_guide") — that sentence is actively
        // backwards for the preamble fallback, whose entire point is that the
        // caller SHOULD re-call get_guide(topic) to get the rest.
        let hint = extract_hint(&out).unwrap_or_default();
        assert!(
            !hint.contains("do not re-call"),
            "preamble-shape hint must not tell the caller to skip get_guide, got: {hint}"
        );
    }

    #[tokio::test]
    async fn a_non_declaring_topic_is_byte_identical_to_today() {
        let (_dir, server) = make_server().await;
        // `symbols` routes to `symbol-navigation`, which has no declarations in
        // Phase 1. `path="."` (not `"src"`, which `make_server`'s fixture
        // tempdir does not contain) — any existing directory is enough for
        // the call to succeed, which is all this path needs.
        let out = call_tool(&server, "symbols", json!({"path": "."})).await;
        let guide = guide_blocks(&out);
        // `guide_blocks` is "everything after block 0" — for a fresh/unonboarded
        // tempdir, `symbols` also appends unrelated hint blocks (a
        // paths-are-relative-to notice, a project-status summary) that have
        // nothing to do with the guide-delivery system this test covers. Isolate
        // the one auto-injected guide block by its marker comment instead of
        // asserting on the raw trailing-block count, which those unrelated
        // blocks would otherwise inflate.
        let guide_shaped: Vec<&String> = guide
            .iter()
            .filter(|b| b.contains("<!-- auto-injected get_guide("))
            .collect();
        assert_eq!(
            guide_shaped.len(),
            1,
            "a non-declaring topic must ship exactly one whole-topic guide block, got {}: {:?}",
            guide_shaped.len(),
            guide
        );
        // Assert full equality against the exact wrapper `guide_block` builds
        // (`types.rs`), not a `contains()` check — `contains` passes even if
        // the wrapper text were RE-DERIVED with a one-character difference
        // from the pre-Task-8 original (the failure mode Task 8 review's
        // hazard 2 exists to catch: this branch must be a pass-through to the
        // original wrapper, never a re-implementation of it). This is the
        // sole guard on the Phase 1 containment property.
        let body = crate::prompts::topic_body("symbol-navigation").unwrap();
        // The leading "\n" is the one deliberate difference from the pre-Task-8 wrapper: it
        // puts the marker on a line of its own when a client lays the blocks end to end
        // (`trailing_block`). Everything after it is still pinned byte for byte.
        // docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
        let expected = format!(
            "\n<!-- auto-injected get_guide('symbol-navigation') — first call this session \
         that triggers the topic. Do NOT re-call get_guide for this topic. -->\n\
         \n\
         {body}\n\
         \n\
         <!-- end auto-injected get_guide('symbol-navigation') -->"
        );
        assert_eq!(*guide_shaped[0], expected);
    }

    /// docs/issues/2026-10-17-injected-guide-block-is-joined-to-the-tool-text-with-no-newline.md
    ///
    /// A client that lays a reply's content blocks end to end (Claude Code and the `mcp`
    /// CLI both do) glues an appended block onto the tool's last line unless the block
    /// itself begins with a newline. A line-oriented reader that cuts the guide at its
    /// marker then loses that last line. Measured on the wire before the fix:
    /// `      }<!-- auto-injected get_guide('project-activation-bootstrap') ...`.
    ///
    /// One response per primary shape the injection rides behind. `all_text` joins with
    /// "\n" and would hide the defect, which is why the check reads the blocks themselves.
    #[tokio::test]
    async fn an_injected_block_never_starts_mid_line_whatever_shape_the_primary_has() {
        use crate::tools::guide_emit::seam_defects;

        // Compact text primary, whole-topic guide (`symbols` routes to `symbol-navigation`),
        // plus the server's own appended banner and status blocks on a first call.
        let (_dir, server) = make_server().await;
        let text = call_tool(&server, "symbols", json!({"path": "."})).await;
        assert!(
            content_carries_guide_body(&text, "symbol-navigation"),
            "premise: a guide block rides this response"
        );
        assert!(
            seam_defects(&text).is_empty(),
            "text primary: {:?}",
            seam_defects(&text)
        );

        // JSON primary, section-grain guide.
        let (_dir, server) = make_server().await;
        let json_primary =
            call_tool(&server, "doc", json!({"action": "find", "kind": "tracker"})).await;
        assert!(
            content_carries_guide_body(&json_primary, "librarian"),
            "premise: a guide section rides this response"
        );
        assert!(
            seam_defects(&json_primary).is_empty(),
            "JSON primary: {:?}",
            seam_defects(&json_primary)
        );

        // Buffered primary (`@cmd_*` envelope), progressive-disclosure guide.
        let (_dir, server) = make_server().await;
        let ctx = shared_ctx(&server);
        warm_ledger(&ctx);
        let buffered = tool_by_name(&server, "run_command")
            .call_content(json!({"command": "yes filler | head -2000"}), &ctx)
            .await
            .unwrap();
        assert!(
            content_carries_guide_body(&buffered, "progressive-disclosure"),
            "premise: the overflow guide rides this response; got: {}",
            render_content(&buffered)
        );
        assert!(
            seam_defects(&buffered).is_empty(),
            "buffered primary: {:?}",
            seam_defects(&buffered)
        );
    }

    #[tokio::test]
    async fn a_p50_session_stays_under_the_committed_emission_byte_ceiling() {
        // The p50 session issues 6 distinct artifact/librarian shapes (measured over
        // 105 main sessions). Today that draws the whole 20,545 B librarian guide on
        // the first call and nothing after. Section grain must land well under it.
        //
        // This ceiling is the mechanism that keeps the win from eroding: guides grow.
        // `tracker-conventions` gained bytes mid-study, and `iron-laws-detail` gained
        // 769 B (5d3f8ebe) during the half hour the spec was being written.
        //
        // One budget over every block this call's `Content` array carries after
        // the primary — not a guide budget. Widened 2026-09-02 from a filter that
        // matched only `<!-- auto-injected get_guide(`, which is why the old name
        // ("...guide_byte_ceiling") undercounted and has been retired along with it.
        //
        // DERIVED, not chosen: measured at 12,116 B on 2026-09-02 by summing every
        // block after the primary across the p50 session's six shapes (see
        // `shape_total` below) — up from the guide-only 11,872 B this replaces.
        // Set to that figure plus 128 B — the same margin this gate has operated
        // with since the ceiling it replaces (12,000 against an 11,872 B guide-only
        // measurement) — rather than the ~10% originally proposed, which would have
        // made this gate ~9.25x looser on the only axis it has ever caught anything
        // on. Raising this ceiling is a spec amendment, not a fix: when it fires,
        // the remedy is compressing a guide section that no longer fits, not
        // widening the number to match it. Precedent, not hypothetical: a verbose
        // draft once failed this test at 12,308 B against a 12,000 B ceiling with
        // margin 0, and the section was compressed by -70 B rather than the ceiling
        // raised — `docs/issues/archive/2026-08-28-capped-get-body-round-trips-into-truncating-write.md`.
        // Under a 13,300 ceiling that same draft would have passed silently.
        //
        // RE-MEASURED 2026-10-18: total 12,235 B, margin 9 B against this 12,244 B ceiling
        // (read from a throwaway `eprintln!` of `total`, not from a failure message). That
        // is 119 B over the 12,116 B derivation above: 112 B of drift before the
        // block-seam fix, and 7 B from it (every appended block now opens with `\n`,
        // `trailing_block`; with that prefix reverted the same run read 12,228 B, margin
        // 16 B). The ceiling is NOT raised. 9 B is a thin margin: the next added line in a
        // guide section reds this test, and the remedy is the one above, to compress a
        // section, never to widen the number.
        //
        // POPULATION — what the 244 B of widening is, and is not, stated here
        // because a bound whose scope lives elsewhere gets read as covering
        // everything:
        //   * It is NOT operator-rule bytes. No shape this fixture issues
        //     (artifact create/get/update/append_entry/find/move) matches any
        //     `serves:` declaration in `docs/trackers/operator-rules.md`, so
        //     `operator-rules` measures zero here — a corpus fact, not a filter
        //     miss (Step 1 confirmed the marker filter this replaced was the
        //     only budget-style one). The widened sum is now *capable* of
        //     seeing operator-rule bytes when a shape does trigger one; this
        //     fixture just doesn't exercise that path. A fixture change to
        //     cover it is a finding, not folded in here.
        //   * It is NOT the session opener (engine 7), which contributes zero
        //     on every shape regardless of widening: `call_tool_checked` routes
        //     through `warm_ledger`, which stamps `SESSION_OPENING_GUIDE` into
        //     the ledger before every call, so `emit_session_opener` always
        //     finds its key already set. So after this change the total still
        //     covers only two of the three wired engines, `guide-sections` and
        //     (structurally) `operator-rules` — never write "every managed
        //     emitter" of this ceiling without that caveat.
        //   * 12,116 B IS A FLOOR of what "emission ceiling" claims, not a
        //     total — the fixture's warmed ledger is what makes the opener
        //     decline above. `session-opener` and `guide-sections` share
        //     `Corpus::CompiledGuides`, and `run_post_in` enforces corpus
        //     exclusivity (`continue`s on an already-claimed corpus before
        //     calling `emit`), so on a real, unwarmed first call the opener
        //     claims and DISPLACES `guide-sections`' first-call bytes rather
        //     than adding to them. The reviewer's conservation model — not a
        //     measurement taken here, no real session has been run — puts a
        //     real p50 session at roughly 15,351 B: the opener's
        //     `project-activation-bootstrap` guide (~3,235 B wrapped) replaces
        //     `create`'s first-call section, and `librarian.md:11`'s
        //     `serves: artifact.get, artifact.create` means the next `get`
        //     call then draws that same 2,785 B intact, so the model
        //     conserves rather than estimates. ~15,351 B is roughly 2,051 B
        //     above this 12,244 B ceiling. Re-deriving CEILING against an
        //     unwarmed session is a spec amendment, not something this
        //     comment does.
        //   * Even that estimate under-counts: `guide_blocks` is `skip(1)`,
        //     so guidance injected INSIDE the primary block is invisible to
        //     this whole budget. `_guide_hint` adds ~920 B across this
        //     fixture's six calls (161 B of text, 184 B pretty-printed as a
        //     JSON field, on 5 of 6 calls); `_workspace_notice` is 0 B here
        //     (a bare tempdir has no linked worktrees) but ~600 B/call in a
        //     real repo with worktrees and no explicit activation.
        //   * It IS `post_process`'s once-per-activation onboarding hints — the
        //     `[codescout] paths are relative to …` banner and the
        //     `## Project Status (details)` block, 244 B in this fixture, both
        //     appended to the first successful call. `post_process` predates
        //     the six-engine family and is not one of its emitters; counting
        //     every block after the primary picks its bytes up incidentally,
        //     which is real (a p50 session's first call does receive them) but
        //     not what "managed emitter" means below.
        //   * `craft-skills` (engine 6) is `Mode::Unmanaged`. Skill bodies reach
        //     the same context window through the harness, never through an MCP
        //     response, so no assertion on `Content` blocks can see a byte of
        //     them.
        //   * The PRE phase does not exist yet (Rollout 2b). When it does, its
        //     blocks arrive through this same return value and are counted
        //     automatically — no change needed here, which is the point of
        //     counting blocks rather than markers.
        const CEILING: usize = 12_244;

        // A fixed stand-in for the fixture's absolute root inside the counted bytes.
        // Its LENGTH is load-bearing, not its spelling: it is what makes the total a
        // property of the guides instead of the machine. Chosen at 15 bytes to match a
        // typical Linux `/tmp/.tmpXXXXXX` root, so CEILING keeps the calibration it was
        // derived with rather than being silently loosened by a shorter token.
        const FIXTURE_ROOT_TOKEN: &str = "/tmp/.tmpROOT00";

        // The prefix, as its own constant, because it is what the assertion after the
        // measurement keys on. It contains NO path separator, so it survives every
        // rendering of the root — native, POSIX, canonicalised, short-name or long — and
        // is therefore the one string whose absence proves the substitution reached ALL
        // of them, including a rendering nobody enumerated.
        const FIXTURE_ROOT_PREFIX: &str = "emulates-macos-var-folders-tmpdir-geometry-bug-547725aa";

        // A DELIBERATELY LONG ROOT, and its length is the whole point of the call.
        // The budget below counts a block carrying this path verbatim, so under the
        // default short `/tmp/.tmpXXXXXX` root the normalisation could be deleted and
        // every Linux lane would stay green — which is exactly how this shipped. At 55
        // characters the prefix reproduces macOS's `/var/folders/…/T` geometry on every
        // platform: deleting the `replace` below was MEASURED at 12274 B against a
        // 12244 ceiling — within 1 B of the real macOS failure (12275, CI 34222332438)
        // — and reds anywhere. THAT is what makes `total <= CEILING` the regression test
        // for this defect rather than a second aggregate over it.
        //
        // Both numbers above are measurements. The first draft of this comment carried
        // a PREDICTION (~12282 B, "63 characters") in the same voice, computed before
        // the mutation was run and never reconciled with it afterwards — 8 B and 8
        // characters wrong, in a comment whose whole job is to justify the fixture.
        let (dir, server) = make_server_with_root_prefix(FIXTURE_ROOT_PREFIX).await;

        // The fixture's own root, in EVERY rendering the banner might carry. Getting this
        // wrong is not hypothetical: the first version of this fix took only
        // `to_string_lossy()` — the NATIVE form — and `post_process` emits
        // `to_forward_slash(&root)` (`src/server.rs:833`). On Linux those are identical,
        // so it passed; on Windows they differ, the substitution matched nothing, and the
        // long fixture root below made the overshoot WORSE — 12262 → 12313 B on
        // `windows-latest / default`, 12257 → 12308 on the wine lane, in the very commit
        // that fixed the same class of blindness for macOS. Measured, CI 34235396900.
        //
        // Canonicalised too, because `canonicalize` resolves macOS's `/var` → `/private/var`
        // and Windows short-name → long-name, and the sibling tests at `:6097`/`:6155`
        // already pair it with `to_forward_slash` for exactly that reason.
        //
        // Longest first: a shorter rendering that is a prefix of a longer one would
        // otherwise consume its head and leave a tail behind.
        let mut roots = vec![
            dir.path().to_string_lossy().into_owned(),
            to_forward_slash(dir.path()),
        ];
        if let Ok(c) = std::fs::canonicalize(dir.path()) {
            roots.push(c.to_string_lossy().into_owned());
            roots.push(to_forward_slash(&c));
        }
        roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
        roots.dedup();
        let mut root_seen_raw = false;
        let mut surviving: Vec<String> = Vec::new();

        // A placeholder id="x" for every shape (the brief's literal sketch) does NOT
        // measure a real session: `call_content` only runs guide injection on the
        // underlying tool call's SUCCESS path (see `create_tracker`'s doc comment
        // above), and `get`/`update`/`append_entry`/`move` against a nonexistent id
        // all fail before that point — verified empirically, only `find` delivered
        // any bytes with the placeholder. A p50 session issuing these five mutating
        // shapes has necessarily just created (this session) or already has (a prior
        // session) a real artifact to target, so build one via a genuinely-succeeding
        // `create` call and thread its id through `get`/`update`/`append_entry`, with
        // `move` last since it re-keys the id. `find` needs no fixture.
        //
        // Every call below goes through `call_tool_checked`, not the plain
        // `call_tool` used elsewhere in this module: guide injection only fires on
        // `call_content`'s success path, so a silently-failed call reports 0 B —
        // character-identical to legitimate cross-call dedup. Without asserting
        // success per call, a broken `id` thread would silently zero out several
        // shapes and understate the real total.
        let mut total = 0usize;
        let mut shape_total = |out: &[rmcp::model::Content]| -> usize {
            // Every block after the primary, not only the ones carrying the
            // guide marker. `guide_blocks` is already `skip(1)`, so this counts
            // whatever the call actually appended — guide sections here, and
            // (structurally, though unexercised by this fixture) operator
            // rules and post_process's onboarding hints. Filtering by marker
            // is what made this a guide budget rather than a budget. Full
            // population note is on `CEILING`, the read surface for it.
            // ENVIRONMENT TERM, REMOVED HERE AND NOWHERE ELSE. The fixture root is
            // substituted for a fixed token before the bytes are counted, because it
            // reached the total at exactly 1 B per character of `tempdir()` path —
            // measured 2026-09-08 at TMPDIR lengths 40/60/80 → 12259/12279/12299 B, a
            // slope of exactly 1.0, so the root appears once. That made the same commit
            // green on Linux (`/tmp`, total 12223 B, margin 21 B) and RED on macOS
            // (`/var/folders/xy/<43-char hash>/T`, total 12275 B) with byte-identical
            // guide content — CI run 34222332438, where `ubuntu-latest / default` passed
            // and `macos-latest / default` failed on this line.
            //
            // THE BANNER STAYS IN THE POPULATION. Counting every block after the primary
            // was a deliberate widening (see CEILING) and is not being reverted; only the
            // part that varies by machine is taken out. CEILING itself is UNCHANGED at
            // 12244 — this is a re-derivation of the MEASUREMENT, not the spec amendment
            // the failure message rightly refuses.
            //
            // `docs/issues/2026-09-08-the-emission-byte-ceiling-measures-the-fixtures-tempdir-path-length.md`
            let blocks = guide_blocks(out);
            let bytes: usize = blocks
                .iter()
                .map(|b| {
                    let (s, hit) = strip_fixture_roots(b, &roots, FIXTURE_ROOT_TOKEN);
                    root_seen_raw |= hit;
                    // ANY rendering that escaped still carries the prefix, which has no
                    // separator in it and so cannot be spelled differently. Recorded
                    // rather than asserted here so the failure names the block.
                    if s.contains(FIXTURE_ROOT_PREFIX) {
                        surviving.push(s.clone());
                    }
                    s.len()
                })
                .sum();
            total += bytes;
            // THE DISCRIMINATOR IS IN THE PAYLOAD, and no byte count at any grain can
            // substitute for it. `total > 0` sums six addends so it fails only if ALL are
            // zero; a per-shape `bytes > 0` fails too, because a shape whose section is
            // gone still receives a 491 B `preamble` fallback — measured, not reasoned.
            // And a vanished section makes `total <= CEILING` MORE comfortable, so both
            // aggregate assertions move the safe way when content disappears.
            //
            // The injector announces the condition itself. Assert on that.
            for b in guide_blocks(out) {
                assert!(
                    !b.contains("no section declares this call's shape"),
                    "a call received the no-section-matched preamble: its `serves:` \
                     declaration no longer matches, or its section was renamed. \
                     Neither `total > 0` nor a per-shape byte floor can catch this."
                );
            }
            bytes
        };

        let create_out = call_tool_checked(
            &server,
            "doc",
            json!({
                "action": "create",
                "rel_path": "docs/specs/p50-fixture.md",
                "kind": "tracker",
                "title": "p50 ceiling fixture",
                "body": "fixture body",
                "extra": {"entry_prefix": "T"}
            }),
            "create",
        )
        .await;
        shape_total(&create_out);
        let primary = create_out[0].as_text().expect("primary block is text");
        let v: Value = serde_json::from_str(&primary.text).expect("primary block is JSON");
        let id = v["id"]
            .as_str()
            .expect("create response carries an id")
            .to_string();

        // `get` is the ONE shape expected to report 0 B here — not because the call
        // failed (checked below, same as every other shape) but because `create`'s
        // `Artifact Model` match already delivered the section `get` would draw, and
        // the guide ledger dedups within a session. Any OTHER shape reporting 0 B is
        // suspicious, not normal.
        shape_total(
            &call_tool_checked(&server, "doc", json!({"action": "get", "id": id}), "get").await,
        );
        shape_total(
            &call_tool_checked(
                &server,
                "doc",
                json!({"action": "update", "id": id, "patch": {"status": "active"}}),
                "update",
            )
            .await,
        );
        shape_total(
            &call_tool_checked(
                &server,
                "doc",
                json!({"action": "append_entry", "id": id, "id_prefix": "T"}),
                "append_entry",
            )
            .await,
        );
        shape_total(&call_tool_checked(&server, "doc", json!({"action": "find"}), "find").await);
        shape_total(
                &call_tool_checked(
                    &server,
                    "doc",
                    json!({"action": "move", "id": id, "new_rel_path": "docs/specs/p50-fixture-moved.md"}),
                    "move",
                )
                .await,
            );

        let whole = crate::prompts::topic_body("librarian").unwrap().len();
        assert!(
            total <= CEILING,
            "p50 session emitted {total} B after the primary (whole librarian topic is \
             {whole} B, ceiling {CEILING} B, margin {} B). Raising CEILING is a spec \
             amendment, not a fix — it is not the remedy for this failure. CHECK FIRST \
             that the fixture root is still normalised out of the count: this budget \
             counts a block carrying the project root verbatim, at 1 B per character \
             of path, so a broken normalisation reds here while naming a guide that \
             never grew — that is how this fired on macOS and not Linux, see \
             `docs/issues/2026-09-08-the-emission-byte-ceiling-measures-the-fixtures-tempdir-path-length.md`. \
             Otherwise the standing \
             remedy is decomposing § Body Editing Surfaces in the librarian guide, \
             already recorded in \
             `docs/superpowers/plans/2026-08-27-get-guide-section-grain.md` § Out of \
             scope for Phase 1. If that is not what happened here, check whether a \
             section grew past its own per-section cap (a separate gate/test) or a \
             `serves:` declaration is broader than intended.",
            CEILING.saturating_sub(total)
        );
        assert!(total > 0, "the session must still receive guidance");

        // THE ASSERTION THE BOOLEAN ABOVE CANNOT MAKE, and the reason this fix needed a
        // second attempt. `root_seen_raw` is an EXISTENCE check: it fires on the first
        // block that contained a root and is thereafter satisfied forever, so it is
        // monotone under UNDER-replacement — a block whose root is rendered in a form
        // the loop did not enumerate is silently not substituted, while some earlier
        // block keeps the flag true. That is exactly what shipped: the first version
        // replaced only `to_string_lossy()`, `post_process` emits `to_forward_slash`
        // (`:833`), the two agree on Linux and differ on Windows, and the 55-char
        // fixture root turned an invisible miss into +51 B — 12262 → 12313 on
        // `windows-latest / default` (CI 34235396900), in the commit fixing this class
        // for macOS.
        //
        // This assertion is separator-BLIND by construction: `FIXTURE_ROOT_PREFIX` is a
        // single filename component, so every rendering of the root contains it and no
        // rendering can spell it differently. It therefore catches a form nobody
        // enumerated, which a count of enumerated-forms-replaced still could not.
        assert!(
            surviving.is_empty(),
            "{} counted block(s) still carry the fixture root after normalisation — some \
             rendering escaped the substitution, so the budget is once again partly a \
             measurement of this machine's temp path. First offender:\n{}",
            surviving.len(),
            surviving
                .first()
                .map(|s| s.chars().take(400).collect::<String>())
                .unwrap_or_default()
        );

        // CONTROL, and NOT symmetry with the ceiling assertion — it is the only thing
        // standing between the normalisation and vacuity. Substituting a root out of
        // blocks that never contained one is trivially satisfied, so a build where
        // `post_process`'s banner stops being emitted, or stops being counted, would
        // sail through both aggregates above while silently dropping the very bytes
        // CEILING exists to budget — the same disappearing-content weakness CEILING's
        // own comment documents, arriving through the fix for a different bug.
        assert!(
            root_seen_raw,
            "control: the fixture root must appear in the RAW counted blocks. If it does \
             not, `post_process`'s `[codescout] paths are relative to <root>` banner has \
             stopped being emitted or stopped being counted, and the normalisation is \
             guarding nothing."
        );
    }
    /// The session-opener branch (`engines::emitters::emit_session_opener`) inserts the
    /// bare `SESSION_OPENING_GUIDE` ledger key and reports `GuideDeliveryShape::Whole`
    /// (`Short` for a subagent's pointer body), never a section shape, on the assumption
    /// — stated only as a
    /// comment — that this topic never declares `##`/`###` sections in
    /// Phase 1. `guide_blocks_for` keys everything else at `topic#heading`;
    /// the two never collide TODAY only because that assumption holds. The
    /// day this topic gains a `serves:` declaration (a real Phase 3 plan),
    /// the opener would deliver the whole topic under the bare key AND
    /// `guide_blocks_for` would separately deliver its sections under
    /// `topic#heading` keys — double delivery, silently, because the two
    /// paths never meet on a shared key. Turn the comment into a gate so
    /// that day fails loudly here instead of shipping the double-delivery.
    #[test]
    fn session_opening_guide_never_declares_sections() {
        assert!(
            !crate::prompts::guide_index::GUIDE_INDEX
                .declares(crate::prompts::SESSION_OPENING_GUIDE),
            "SESSION_OPENING_GUIDE ('{}') now declares sections, but the opener branch \
             in `engines::emitters::emit_session_opener` still keys it as a bare topic and reports \
             Whole or Short unconditionally — it will double-deliver \
             against `guide_blocks_for`'s `topic#heading` keys. Update the opener \
             branch to route through `guide_blocks_for` (or an equivalent \
             section-aware path) before removing this assertion.",
            crate::prompts::SESSION_OPENING_GUIDE
        );
    }
}

// ── ResilientStdin ────────────────────────────────────────────────────

/// Gated `#[cfg(test)]` — the mock below has no non-test user, and until
/// 2026-09-09 it sat at file scope with an `#[allow(dead_code)]` silencing the
/// warning that said so.
#[cfg(test)]
#[path = "server/config_reload_tests.rs"]
mod config_reload_tests;

#[cfg(test)]
#[path = "server/protected_config_write_tests.rs"]
mod protected_config_write_tests;

#[cfg(test)]
#[path = "server/read_only_ack_tests.rs"]
mod read_only_ack_tests;

#[cfg(test)]
#[path = "server/worktree_ack_tests.rs"]
mod worktree_ack_tests;

#[cfg(test)]
#[path = "server/overwrite_ack_tests.rs"]
mod overwrite_ack_tests;

#[cfg(test)]
#[path = "server/exit_rows_tests.rs"]
mod exit_rows_tests;

#[cfg(test)]
#[path = "server/schema_reads_tests.rs"]
mod schema_reads_tests;

#[cfg(test)]
mod resilient_stdin_tests {
    use super::*;

    /// A mock reader that returns WouldBlock on the first poll, then data.
    struct WouldBlockThenData {
        returned_eagain: bool,
    }

    impl tokio::io::AsyncRead for WouldBlockThenData {
        fn poll_read(
            mut self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
            buf: &mut tokio::io::ReadBuf<'_>,
        ) -> std::task::Poll<std::io::Result<()>> {
            if !self.returned_eagain {
                self.returned_eagain = true;
                std::task::Poll::Ready(Err(std::io::Error::new(
                    std::io::ErrorKind::WouldBlock,
                    "EAGAIN",
                )))
            } else {
                buf.put_slice(b"hello");
                std::task::Poll::Ready(Ok(()))
            }
        }
    }

    /// Verifies that WouldBlock from the inner reader is converted to Pending,
    /// not surfaced as an error that would kill the rmcp service loop.
    ///
    /// Polls the PRODUCTION `ResilientStdin` (BUG-047) — which is the whole
    /// reason that type is generic over its reader. Until 2026-09-09 this test
    /// declared a local `ResilientReader<R>` mirroring the same state machine
    /// and asserted about the copy, so deleting the backoff arm from the
    /// shipped type left it green.
    ///
    /// LOAD-BEARING: `ResilientStdin::new` here, not a mirror. The acceptance
    /// criterion for this test is that removing the `WouldBlock` arm from
    /// `ResilientStdin::poll_read` makes it FAIL — observed 2026-09-09. A
    /// re-introduced local copy passes that mutation and tests nothing.
    #[tokio::test]
    async fn resilient_stdin_absorbs_would_block() {
        use tokio::io::AsyncReadExt;

        let mut reader = ResilientStdin::new(WouldBlockThenData {
            returned_eagain: false,
        });
        let mut buf = [0u8; 16];
        // Would surface WouldBlock as an error without the wrapper.
        // With the backoff pattern, the first EAGAIN arms a sleep, the timer
        // reactor fires, the task resumes, and the second poll returns data.
        let n = reader.read(&mut buf).await.expect("should not error");
        assert_eq!(&buf[..n], b"hello");
    }
}
