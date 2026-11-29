use anyhow::Result;
use serde_json::Value;
use std::sync::Arc;

use crate::librarian::catalog::Catalog;
use crate::librarian::classify::CompiledRule;
use crate::librarian::lifecycle::layout::{place, Placement, PlacementError};
#[cfg(test)]
use crate::librarian::workspace::Root;
use crate::librarian::workspace::WorkspaceConfig;

pub mod find;
pub mod get;
pub mod graph;
pub mod schema_labels;
pub mod scope;

/// Statuses hidden by default from `find` and `context` listings.
///
/// Single source of truth shared by `find.rs` and `context.rs` so the two
/// surfaces cannot drift — they did once: `retired` was added to `find` but
/// not `context` (see
/// docs/issues/archive/2026-05-25-hidden-statuses-context-missing-retired.md).
///
/// - `archived` / `superseded`: terminal; the file is physically moved to an
///   `archive/` path.
/// - `retired`: terminal but kept in place (MRV in-place redirect — the file
///   stays at its original path so incoming links still resolve, and its body
///   forwards to the canonical successor).
pub(crate) const HIDDEN_STATUSES: &[&str] = &["archived", "superseded", "retired"];

/// A recoverable tool error: the LLM gave bad input and can self-correct.
///
/// When a tool returns this error type, the MCP server serialises it as
/// `isError: false` with a JSON body containing `"error"` and an optional
/// `"hint"`. This prevents Claude Code from aborting sibling parallel tool
/// calls (which it does when it sees `isError: true`).
///
/// Use this for **expected, input-driven failures**: unknown event kind,
/// missing required payload field, intent already resolved, target event
/// not found, etc.
///
/// Keep returning plain `anyhow` errors (→ `isError: true`) for genuine
/// bugs: panics, security violations, IO/database failures.
#[derive(Debug)]
pub struct LibrarianRecoverableError {
    pub message: String,
    pub hint: Option<String>,
    /// The class of a refusal that a caller must tell apart from its siblings, set by the code
    /// that builds it. A caller matches this, never the words of `message`.
    pub kind: Option<RefusalKind>,
}

/// The refusals of a hex id that a door recognises by class ([`LibrarianRecoverableError::kind`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalKind {
    /// The id names no document of this checkout's derived index, and the document may be held by
    /// another checkout: the remedy is to repeat the call there (`doc_ref::hex_not_held_where_instead`).
    HexNotHeld,
    /// The id names no document of this checkout's derived index, and no other checkout is the
    /// remedy (a file the index skips, or one it does not hold).
    HexNotInIndex,
}

impl std::fmt::Display for LibrarianRecoverableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)?;
        if let Some(h) = &self.hint {
            write!(f, " (hint: {h})")?;
        }
        Ok(())
    }
}

impl std::error::Error for LibrarianRecoverableError {}

impl LibrarianRecoverableError {
    /// Construct a recoverable error wrapped in `anyhow::Error` so it can
    /// flow through `Result<_, anyhow::Error>` tool calls via `?`.
    ///
    /// Returns `anyhow::Error` rather than `Self` so call sites read like
    /// the `anyhow!(...)` macro they replace.
    #[allow(clippy::new_ret_no_self)]
    pub fn new(msg: impl Into<String>) -> anyhow::Error {
        anyhow::Error::new(Self {
            message: msg.into(),
            hint: None,
            kind: None,
        })
    }

    pub fn with_hint(msg: impl Into<String>, hint: impl Into<String>) -> anyhow::Error {
        anyhow::Error::new(Self {
            message: msg.into(),
            hint: Some(hint.into()),
            kind: None,
        })
    }

    /// This refusal, classed as `kind`.
    pub fn with_kind(self, kind: RefusalKind) -> Self {
        Self {
            kind: Some(kind),
            ..self
        }
    }
}

pub struct ToolContext {
    pub catalog: Arc<parking_lot::Mutex<Catalog>>,
    pub workspace: Arc<WorkspaceConfig>,
    pub rules: Arc<Vec<CompiledRule>>,
    pub embedding: Option<Arc<crate::librarian::embedding::EmbeddingService>>,
    /// Artifact vector backend — Qdrant (default) or the sqlite-vec escape
    /// hatch. `None` when no backend could be constructed (e.g. the configured
    /// Qdrant is unreachable); artifact semantic search is then unavailable.
    pub artifact_store: Option<Arc<dyn crate::librarian::artifact_store::ArtifactVectorStore>>,
    /// The vector stores of the checkouts' derived indexes (E5a-R5): `Some` exactly when
    /// `artifact_store` is. The backend of each checkout is resolved at `for_checkout`, and
    /// nothing is opened or connected before a store's first operation.
    pub derived_vectors: Option<Arc<dyn crate::librarian::derived_vectors::DerivedVectorsFactory>>,
    /// Resolved at server startup from the process cwd. `None` when the cwd
    /// lies outside every configured workspace root; tools then fall back to
    /// workspace-wide scope and surface a hint in their response.
    pub current_project: Option<Arc<crate::librarian::current_project::CurrentProject>>,
    /// The same shared LSP manager instance the core MCP `ToolContext` uses —
    /// threaded in at construction (`build_tool_context`), never a second
    /// independent instance. See
    /// docs/issues/archive/2026-07-05-audit-doc-refs-lsp-stubbed-off.md for why this
    /// field exists and why reuse (not duplication) is load-bearing.
    pub lsp: Arc<dyn crate::lsp::LspProvider>,
    /// What the temp-write guard treats as "the OS temp dir", plus the opt-out —
    /// resolved from the environment once, here, and never re-read inside the
    /// decision.
    ///
    /// A field rather than an ambient read because the guard's premise is
    /// otherwise inherited from the machine: a test could not construct an
    /// "outside-temp" catalog without a writable directory outside
    /// `std::env::temp_dir()`, and no such directory is guaranteed to exist.
    /// Deriving one from `current_dir()` inverts silently when the cwd is itself
    /// under temp. See
    /// `docs/issues/archive/2026-08-30-temp-guard-tests-fail-from-a-tmp-checkout.md`.
    pub temp_guard: crate::librarian::tools::temp_write_guard::TempGuardEnv,
    /// The caller's MCP progress reporter, carried across the adapter boundary by
    /// `LibrarianAdapter::derive_ctx`.
    ///
    /// `None` when the client sent no `_meta.progressToken`, and then every `report()`
    /// is a no-op — which is required rather than merely tolerated: emitting progress a
    /// client never requested is an unsolicited notification that crashed Claude Code
    /// 2.x. Never synthesize a token.
    /// `docs/issues/archive/2026-06-14-progress-notifications-unsolicited-token.md`
    ///
    /// The field exists because a librarian action can run for many minutes. Without it
    /// a large `reindex(reembed=true)` emitted nothing at all, the client's idle timeout
    /// aborted the call, and the server carried on regardless — the caller paying for
    /// work whose result it then discarded. `ProgressReporter`'s own doc says *"Tools
    /// call `ctx.progress.as_ref()`"*, which was true of core tools and impossible here
    /// until this field existed.
    pub progress: Option<Arc<crate::tools::progress::ProgressReporter>>,
    /// Whether a read may come from the checkout's derived index (E4a-R4). Chosen by
    /// construction, never by a fallback after a failure: `Checkout` in every production
    /// context, the MCP server's and the CLI's (E4c1-R7), `Absent` by default in tests.
    /// [`derived_checkout`] says whether a call reads the derived index.
    pub derived: DerivedSource,
    /// The `tool_timeout_secs` of the project this call resolves to (`config/project.rs`), the
    /// server's own bound on the call: a fan-out over the member checkouts of a wider scope waits
    /// half of it (E4b2-R10, `derived::fanout::fanout_budget`). The adapter sets it per call from
    /// the project the server reads its timeout from; the default where none resolves.
    pub tool_timeout_secs: u64,
    /// The `security.write_lock_timeout_secs` of the project this call resolves to: how long a
    /// `doc` write on an opted-in checkout waits for the checkout write lock (E6b-R27), the wait of
    /// the route's own project lock, so the librarian never reads a lock root itself. The MCP
    /// adapter sets it per call (`derive_ctx`), the CLI where it builds its context
    /// (`cli::open_ctx_with`); the default where none resolves.
    pub write_lock_timeout_secs: u64,
}

/// Where a librarian read may come from, fixed when the [`ToolContext`] is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DerivedSource {
    /// The current project's checkout, when its repository has opted in ([`derived_checkout`]).
    Checkout,
    /// The old catalog only.
    Absent,
}

/// The current project, when a read of `ctx` comes from its checkout's derived index: `ctx` was
/// built with [`DerivedSource::Checkout`], there is a current project, its `git_root` opens as a
/// git repository, and the root `.gitignore` committed at `HEAD` has a line equal to
/// [`IGNORE_LINE`] once its trailing whitespace is trimmed (E4a-R4, E4a-R17). Otherwise `None`
/// (a context that does not read derived, no project, or a checkout that has not opted in): a
/// repository that has not committed the line (no cutover has run there) has not opted in, and
/// neither has one with an unborn `HEAD`, no `.gitignore` at `HEAD`, or one that is not UTF-8. A
/// `git_root` with no repository at it (git2's `NotFound`; the repository is not searched for
/// upward) is no checkout. A read tells a checkout that has not opted in from the other two
/// through [`derived_checkout_for_read`], which refuses it.
///
/// The opt-in is the committed line, not what git ignores: libgit2's ignore rules also read the
/// repository's `info/exclude` and the machine's global excludes, so two clones at one commit
/// could disagree on which store answers. The checkout guard in `open_fresh` still refuses a
/// catalog path that git does not ignore.
///
/// A repository that git cannot open, or whose `HEAD` or committed `.gitignore` git cannot read,
/// for any other reason is a recoverable refusal that names no absolute path, never a switch to
/// the old catalog. Takes no catalog
/// lock. The opt-in itself is [`opted_in`], which the members of a wider scope share (E4b2-R9).
///
/// [`IGNORE_LINE`]: crate::librarian::derived::guard::IGNORE_LINE
/// [`opted_in`]: crate::librarian::derived::guard::opted_in
pub(crate) fn derived_checkout(
    ctx: &ToolContext,
) -> Result<Option<&crate::librarian::current_project::CurrentProject>> {
    if ctx.derived != DerivedSource::Checkout {
        return Ok(None);
    }
    let Some(project) = ctx.current_project.as_deref() else {
        return Ok(None);
    };
    Ok(crate::librarian::derived::guard::opted_in(&project.git_root)?.then_some(project))
}

/// The old-catalog row of a tracker `id`, found by `find` as `item`, as the id the scan reads and
/// writes: the scan that calls this (`audit_doc_refs`) reads and writes the
/// tracker's augmentation, which lives in the old catalog.
///
/// `id` when the old catalog holds its row. Otherwise, on a checkout whose old-catalog rows are
/// not kept (`row_upkeep::old_rows_maintained`, E6b-R25), the row is made with
/// `old_row::ensure_old_row` for the item's own `rel_path` (a derived item's, below the session's
/// git root: in a monorepo subproject `sub/docs/trackers/…`, never the root project's file),
/// `fallback` (the path the `find` matched) only for an item that names none, and its id returned;
/// on a checkout that keeps rows the document is one no reindex has recorded yet, and the remedy
/// is `reindex` (E4a-R10). The catalog lock is held for one lookup and for the row's making only,
/// never across an `.await`, a file read or a git call.
pub(crate) fn tracker_row(
    ctx: &ToolContext,
    id: &str,
    item: &Value,
    fallback: &str,
) -> Result<String> {
    let has_row = crate::librarian::catalog::artifact::get(&ctx.catalog.lock(), id)?.is_some();
    if has_row {
        return Ok(id.to_string());
    }
    let rel_path = item
        .get("rel_path")
        .and_then(Value::as_str)
        .filter(|rel| !rel.is_empty())
        .unwrap_or(fallback);
    if let Some(project) = ctx.current_project.as_deref() {
        if !row_upkeep::old_rows_maintained(ctx, &project.git_root) {
            let facts = old_row::OldRowFacts::read(
                ctx,
                &project.git_root.join(rel_path),
                rel_path,
                "repo",
            )?;
            let mut cat = ctx.catalog.lock();
            return Ok(old_row::ensure_old_row(&mut cat, ctx, &facts)?.id);
        }
    }
    Err(LibrarianRecoverableError::new(format!(
        "{rel_path} is a document of this checkout, but the catalog this scan writes has no row \
         for it yet; run librarian(action=\"reindex\"), then retry"
    )))
}

#[cfg(test)]
pub(crate) struct TestToolContextBuilder {
    catalog: Catalog,
    roots: Vec<Root>,
    rules: Vec<CompiledRule>,
    umbrellas: Vec<crate::librarian::workspace::Umbrella>,
    embedding: Option<Arc<crate::librarian::embedding::EmbeddingService>>,
    artifact_store: Option<Arc<dyn crate::librarian::artifact_store::ArtifactVectorStore>>,
    derived_vectors: Option<Arc<dyn crate::librarian::derived_vectors::DerivedVectorsFactory>>,
    current_project: Option<Arc<crate::librarian::current_project::CurrentProject>>,
    /// `None` means "inherit the machine's", which is right for the ~100 tests that
    /// do not care. The temp-guard wiring tests set it, because inheriting is
    /// exactly what made them fail from a cwd under `/tmp`.
    temp_guard: Option<crate::librarian::tools::temp_write_guard::TempGuardEnv>,
    derived: DerivedSource,
    tool_timeout_secs: u64,
    write_lock_timeout_secs: u64,
}

#[cfg(test)]
impl TestToolContextBuilder {
    pub(crate) fn new(catalog: Catalog) -> Self {
        Self {
            catalog,
            roots: vec![],
            rules: vec![],
            umbrellas: vec![],
            embedding: None,
            artifact_store: None,
            derived_vectors: None,
            current_project: None,
            temp_guard: None,
            derived: DerivedSource::Absent,
            tool_timeout_secs: crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
            write_lock_timeout_secs: crate::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        }
    }

    /// State what counts as "temp" for the write guard instead of inheriting it.
    ///
    /// Needed by any test that must produce a REFUSAL, because a refusal requires a
    /// catalog the guard classifies as outside-temp — and there is no directory
    /// guaranteed to be outside `std::env::temp_dir()` on disk. Injecting a synthetic
    /// temp root makes "inside" and "outside" properties of the fixture rather than of
    /// the machine the suite happens to run on.
    pub(crate) fn with_temp_guard(
        mut self,
        temp_guard: crate::librarian::tools::temp_write_guard::TempGuardEnv,
    ) -> Self {
        self.temp_guard = Some(temp_guard);
        self
    }

    pub(crate) fn with_root(mut self, root: Root) -> Self {
        self.roots.push(root);
        self
    }

    pub(crate) fn with_rules(mut self, rules: Vec<CompiledRule>) -> Self {
        self.rules = rules;
        self
    }

    pub(crate) fn with_umbrellas(
        mut self,
        umbrellas: Vec<crate::librarian::workspace::Umbrella>,
    ) -> Self {
        self.umbrellas = umbrellas;
        self
    }

    pub(crate) fn with_current_project(
        mut self,
        current_project: Arc<crate::librarian::current_project::CurrentProject>,
    ) -> Self {
        self.current_project = Some(current_project);
        self
    }

    /// Build the context with [`DerivedSource::Checkout`], as the MCP server builds it. A test that
    /// sets this reads the current project's derived index, so its project must be a temp directory
    /// that is its own git repository: anything else can index whatever repository lies above it.
    pub(crate) fn with_derived_reads(mut self) -> Self {
        self.derived = DerivedSource::Checkout;
        self
    }

    /// Run the test as a checkout that reads its derived index and keeps its old-catalog rows: every
    /// root and the session's git root (the ones already set, so call this after them) becomes a git
    /// checkout that has opted in (`opt_in_in_place`), in an umbrella whose other member has no git
    /// repository (`rows_kept_umbrella`, so `old_rows_maintained` holds), and the context reads
    /// derived. For a test of the old catalog's writers, which a checkout whose rows are not kept
    /// does not run.
    pub(crate) fn with_kept_checkouts(mut self) -> Self {
        let mut checkouts: Vec<std::path::PathBuf> =
            self.roots.iter().map(|r| r.path.clone()).collect();
        if let Some(cp) = &self.current_project {
            checkouts.push(cp.git_root.clone());
        }
        checkouts.sort();
        checkouts.dedup();
        for root in checkouts {
            testfixture::opt_in_in_place(&root);
            self.umbrellas
                .extend(testfixture::rows_kept_umbrella(&root));
        }
        self.derived = DerivedSource::Checkout;
        self
    }

    /// The project's `tool_timeout_secs` instead of the default: a fan-out waits half of it.
    pub(crate) fn with_tool_timeout_secs(mut self, secs: u64) -> Self {
        self.tool_timeout_secs = secs;
        self
    }

    /// The project's `security.write_lock_timeout_secs` instead of the default: a `doc` write on an
    /// opted-in checkout waits that long for the checkout lock.
    pub(crate) fn with_write_lock_timeout_secs(mut self, secs: u64) -> Self {
        self.write_lock_timeout_secs = secs;
        self
    }

    /// The fields existed from the start; only these setters were missing, which is
    /// why `reindex`'s embedding paths had no coverage at this layer — its own test
    /// says so: *"`TestToolContextBuilder` has no `with_embedding` setter today"*.
    /// That gap is what let a bare `?` on the embed call sit in a target loop
    /// unnoticed
    /// (`docs/issues/archive/2026-08-26-catalog-reindex-fails-closed-on-embedding-error.md`).
    ///
    /// Both are needed together: the embed block is gated on
    /// `if let (Some(svc), Some(store))`, so setting one alone silently skips it —
    /// a test that set only the embedder would pass while exercising nothing.
    pub(crate) fn with_embedding(
        mut self,
        embedding: Arc<crate::librarian::embedding::EmbeddingService>,
    ) -> Self {
        self.embedding = Some(embedding);
        self
    }

    pub(crate) fn with_artifact_store(
        mut self,
        store: Arc<dyn crate::librarian::artifact_store::ArtifactVectorStore>,
    ) -> Self {
        self.artifact_store = Some(store);
        self
    }
    /// The derived-vector factory, set apart from `with_artifact_store`: a test that wants one
    /// need not build the other.
    pub(crate) fn with_derived_vectors(
        mut self,
        factory: Arc<dyn crate::librarian::derived_vectors::DerivedVectorsFactory>,
    ) -> Self {
        self.derived_vectors = Some(factory);
        self
    }

    pub(crate) fn build(self) -> ToolContext {
        ToolContext {
            lsp: crate::lsp::MockLspProvider::with_client(crate::lsp::MockLspClient::default()),
            catalog: Arc::new(parking_lot::Mutex::new(self.catalog)),
            workspace: Arc::new(WorkspaceConfig {
                roots: self.roots,
                ignore: vec![],
                rules: vec![],
                umbrellas: self.umbrellas,
            }),
            rules: Arc::new(self.rules),
            embedding: self.embedding,
            artifact_store: self.artifact_store,
            derived_vectors: self.derived_vectors,
            current_project: self.current_project,
            temp_guard: self
                .temp_guard
                .unwrap_or_else(crate::librarian::tools::temp_write_guard::TempGuardEnv::from_env),
            // Tests that want to observe progress build the reporter themselves with
            // `ProgressReporter::with_sink` and set this field; the ~100 that do not
            // care get the production shape for a client that sent no token.
            progress: None,
            derived: self.derived,
            tool_timeout_secs: self.tool_timeout_secs,
            write_lock_timeout_secs: self.write_lock_timeout_secs,
        }
    }
}

/// Candidate "managed roots" an artifact may legitimately live under: the
/// legacy workspace `[[roots]]` entries plus the active project's git root
/// and project root.
///
/// Under the `[[project]]` workspace model the active project is resolved
/// into `current_project` and is usually ABSENT from the legacy `roots`
/// registry. A guard that consults only `workspace.roots` therefore rejects
/// every delete/move performed in such a project — see
/// `docs/issues/archive/2026-06-03-artifact-delete-refuses-in-workspace-artifact.md`.
///
/// The active `current_project` (its `git_root`, then `abs_path`) is listed
/// FIRST — ahead of the legacy `workspace.roots` — so `containing_root`'s
/// first-match prefers the active project over an ancestor `[[roots]]` entry
/// that also contains the artifact (1a5acfc0). `git_root` precedes `abs_path`
/// so a repo-root-relative path (e.g. `mv`) resolves against the repo root,
/// not a project subdirectory.
pub(crate) fn managed_roots(ctx: &ToolContext) -> Vec<std::path::PathBuf> {
    let mut roots: Vec<std::path::PathBuf> = Vec::new();
    // Active project FIRST (git_root before abs_path), ahead of the legacy
    // `workspace.roots`: when a project is nested under an ancestor `[[roots]]`
    // entry, `containing_root`'s first-match must prefer the active project, not
    // the ancestor — else mv/delete join a repo-root-relative path onto the
    // ancestor and silently escape the project (1a5acfc0).
    if let Some(cp) = ctx.current_project.as_deref() {
        for candidate in [&cp.git_root, &cp.abs_path] {
            if !roots.iter().any(|r| r == candidate) {
                roots.push(candidate.clone());
            }
        }
    }
    for r in &ctx.workspace.roots {
        if !roots.iter().any(|x| x == &r.path) {
            roots.push(r.path.clone());
        }
    }
    roots
}
/// Whether the document at `full` is a lifecycle entry (`layout::place` gives `Role::Entry`),
/// read the way `doc(action="update")` reads it. An entry's status, title and tags are written
/// by the lifecycle write path only, which also records them in the entry's `log`; the other
/// writers of those fields ask this and refuse for an entry before any write.
pub(crate) fn places_as_entry(ctx: &ToolContext, full: &std::path::Path) -> Result<bool> {
    Ok(match root_and_rel_path(&managed_roots(ctx), full)? {
        Some((_, rel)) => matches!(
            place(&rel),
            Some(Ok(p)) if p.role == crate::librarian::lifecycle::layout::Role::Entry
        ),
        None => false,
    })
}

/// The refusal for a writer other than `doc(action="update")` that is pointed at an entry's
/// status, in the `<what is wrong>; <remedy>` shape.
pub(crate) fn entry_status_refusal(remedy: &str) -> anyhow::Error {
    LibrarianRecoverableError::new(format!(
        "an entry's status is written by doc(action=\"update\"), which also records it in the \
         entry log; {remedy}"
    ))
}

/// Arm `cat`'s write roots with the caller's managed roots. Call it right after taking the catalog
/// lock in any tool that reaches a catalog-level writer (the sidecar write-through): those have
/// no `ToolContext`, and the write door judges "outside" against the SAME roots `doc(move)` and `doc(delete)` use.
///
/// Returns a guard that removes this arm when dropped; bind it (`let _armed = ...`) so it lives
/// exactly as long as the call. Declared after the catalog lock guard it drops first, so nothing
/// sees the roots after the call, whether it returned or failed: an unarmed writer falls back to
/// the repositories the spelling names instead of inheriting another call's roots. The lock is
/// held for the guard's whole life in every tool but one: `doc(augment)` releases it between its
/// preflight and its write-through, and arms again under the lock it re-takes (each arm is its
/// own guard, scoped to its own lock hold).
#[must_use = "bind the guard for the whole call: dropping it clears the roots"]
pub(crate) fn arm_write_roots(
    ctx: &ToolContext,
    cat: &Catalog,
) -> crate::librarian::catalog::WriteRootsArm {
    cat.set_write_roots(managed_roots(ctx))
}

/// A path reduced to a form that can be compared across the two spellings
/// Windows hands us for the same location.
///
/// The catalog stores `abs_path` forward-slash-normalized and verbatim-prefixed
/// (`//?/C:/Users/...`) — `doctor`'s `check_backslash` actively enforces the
/// forward slashes. `current_project`, canonicalized at the adapter boundary,
/// holds the native spelling (`\\?\C:\Users\...`). Rust's Windows prefix parser
/// only recognizes the backslash form, so the first path has no prefix
/// component at all while the second parses as `VerbatimDisk('C')` — and
/// `Path::starts_with`, which compares components, can never match them.
/// See `docs/issues/archive/2026-08-07-artifact-move-cannot-resolve-source-in-subroot-workspace.md`.
///
/// On Unix `\` is a legal filename byte, so only the trailing separator is
/// trimmed there — rewriting separators would corrupt real names.
// One `let` per platform, then the value: a tail block cannot carry a `cfg`.
#[allow(clippy::let_and_return)]
fn comparable_path(path: &std::path::Path) -> Vec<u8> {
    #[cfg(windows)]
    let out = windows_comparable_bytes(path);
    // On Unix the comparison is over the RAW bytes: a lossy UTF-8 conversion maps every invalid
    // byte to U+FFFD, so the roots `n\xff` and `n\xfe` compared equal and one "contained" the
    // other's rows.
    #[cfg(not(windows))]
    let out = {
        use std::os::unix::ffi::OsStrExt;
        trim_trailing_separators(path.as_os_str().as_bytes().to_vec())
    };
    out
}

/// What [`comparable_path`] runs on Windows, as a plain function so a test on any host checks the
/// Windows spellings through the code production runs (E4d Task 3c): [`windows_comparable`] over
/// the lossy string, trailing separators trimmed.
#[cfg(any(windows, test))]
fn windows_comparable_bytes(path: &std::path::Path) -> Vec<u8> {
    trim_trailing_separators(windows_comparable(&path.to_string_lossy()).into_bytes())
}

/// `bytes` with its trailing `/` removed, so `C:/proj/` and `C:/proj` compare equal.
fn trim_trailing_separators(mut bytes: Vec<u8>) -> Vec<u8> {
    while bytes.last() == Some(&b'/') {
        bytes.pop();
    }
    bytes
}

/// The Windows half of [`comparable_path`], on a string: `\` becomes `/` and a leading `//?/`
/// goes. A plain function so the rule can be tested on any host; [`rel_path_below`] reads a
/// catalogued path below its root with it.
fn windows_comparable(raw: &str) -> String {
    let slashed = raw.replace('\\', "/");
    slashed.strip_prefix("//?/").unwrap_or(&slashed).to_string()
}

/// The first managed root that contains `abs_path`, if any.
///
/// Paths are compared lexically: stored `abs_path` values are
/// canonical-absolute (upsert canonicalizes on write) and `current_project`
/// is canonicalized at the adapter boundary (`adapter.rs`), so a lexical
/// comparison is sound. We deliberately do NOT `canonicalize()` `abs_path` at
/// call time — `delete` tolerates an already-removed file and
/// `std::fs::canonicalize` errors on a missing path.
///
/// The comparison runs over [`comparable_path`] rather than `Path::starts_with`
/// because the two sides arrive spelled differently on Windows. The explicit
/// separator check afterwards preserves the component-boundary guarantee
/// `Path::starts_with` gave for free: `/proj/sub` must not be treated as
/// contained by `/proj/subterfuge`. That boundary is security-relevant — this
/// is the guard `delete` and `move` use to refuse paths outside every managed
/// root.
pub(crate) fn containing_root<'a>(
    roots: &'a [std::path::PathBuf],
    abs_path: &std::path::Path,
) -> Option<&'a std::path::PathBuf> {
    let target = comparable_path(abs_path);
    roots.iter().find(|root| {
        let root = comparable_path(root);
        target == root || (target.starts_with(&root) && target.get(root.len()) == Some(&b'/'))
    })
}

/// The root `full` is read against, and `full` below it as a `/` path: the first of `roots`
/// that contains it, matched by `containing_root`, so the catalog's Windows spelling
/// (`//?/C:/…`) is found below a root spelled `\\?\C:\…`. `managed_roots` lists the session's
/// git root first, so a worktree session reads its own checkout. When the path below that root
/// places as nothing but the file sits in a lifecycle tree, the root is narrowed to the nearest
/// repository that holds the file (`util::door_root` within that one root): a nested worktree
/// checkout (`<main>/.worktrees/x/docs/boxes/…`) is read as its own checkout. `Ok(None)`: the
/// generic path runs. A file in a lifecycle tree that no root gives a path for is refused, never
/// `Ok(None)`.
fn root_and_rel_path(
    roots: &[std::path::PathBuf],
    full: &std::path::Path,
) -> Result<Option<(std::path::PathBuf, String)>> {
    let below = |root: &std::path::Path| match (root.to_str(), full.to_str()) {
        (Some(r), Some(f)) => rel_path_below(r, f, cfg!(windows)),
        _ => None,
    };
    if let Some(root) = containing_root(roots, full) {
        if let Some(rel) = below(root) {
            if place(&rel).is_none() && unrooted_placement(full).is_some() {
                let inner = crate::librarian::util::door_root(std::slice::from_ref(root), full);
                if let Some((inner, inner_rel)) = inner.and_then(|i| below(&i).map(|r| (i, r))) {
                    if place(&inner_rel).is_some() {
                        return Ok(Some((inner, inner_rel)));
                    }
                }
            }
            return Ok(Some((root.clone(), rel)));
        }
    }
    // No root gives a path to place. A file that sits in a lifecycle tree is refused rather than
    // updated on the generic path, which would skip every lifecycle check in silence.
    if unrooted_placement(full).is_some() {
        return Err(LibrarianRecoverableError::new(format!(
            "{} is a lifecycle tracker file that no managed root of this session holds at a \
             UTF-8 path, so its collection cannot be loaded; use a session whose project holds \
             the file",
            full.display()
        )));
    }
    Ok(None)
}

/// What `layout::place` makes of `full`, a path no root gives a repo-relative form of, read from
/// its first `docs/boxes/` segment that places; `None` when no such segment places (the file
/// is in no lifecycle tree).
fn unrooted_placement(full: &std::path::Path) -> Option<Result<Placement, PlacementError>> {
    let lossy = full.to_string_lossy();
    let spelled = if cfg!(windows) {
        windows_comparable(&lossy)
    } else {
        lossy.into_owned()
    };
    let boxes = format!("{}/", crate::librarian::lifecycle::layout::BOXES_DIR);
    spelled
        .match_indices(boxes.as_str())
        .filter(|(i, _)| *i == 0 || spelled[..*i].ends_with('/'))
        .find_map(|(i, _)| place(&spelled[i..]))
}

/// `full` below `root`, both as spelled, as a repo-relative path; `None` when `root` does not
/// contain it (a component boundary, not a string prefix) or is `full` itself. `windows`: read
/// both as `comparable_path` does on Windows (`\` is `/`, a leading `//?/` goes); else the bytes
/// are compared as they are, as `comparable_path` does on Unix.
fn rel_path_below(root: &str, full: &str, windows: bool) -> Option<String> {
    let spell = |s: &str| {
        if windows {
            windows_comparable(s)
        } else {
            s.to_string()
        }
    };
    let (root, full) = (spell(root), spell(full));
    let rel = full
        .strip_prefix(root.trim_end_matches('/'))?
        .strip_prefix('/')?;
    (!rel.is_empty()).then(|| rel.to_string())
}

/// Where the document at `full` sits, as a write result names it: the root that holds it and its
/// path below that root (`/`-separated; E4c1-R4). The root is the first of `managed_roots` that
/// holds the file: the session's git root, then its project path, then the workspace roots, so
/// in an ordinary session `rel_path` is git-root-relative. Read as every other write reads it
/// (`root_and_rel_path`). `None` when no managed root holds the path or its spelling is not
/// UTF-8 (the answer is advisory: a write that has already happened is never refused for it).
pub(crate) fn written_location(
    ctx: &ToolContext,
    full: &std::path::Path,
) -> Option<(std::path::PathBuf, String)> {
    root_and_rel_path(&managed_roots(ctx), full).ok().flatten()
}

/// The key of the document at `rel_path` below the git root `root`, `None` when its file name
/// gives none or the repository's key-space file puts it outside the key space (the scanner
/// skips such a file, so no read could answer with a key). The grammar is
/// `identity::key::key_of`'s alone. An unreadable key-space file leaves the key out: this
/// answer follows a write that has happened and cannot refuse it.
pub(crate) fn key_below(root: &std::path::Path, rel_path: &str) -> Option<String> {
    use crate::librarian::identity::{key::key_of, key_space};
    let space = key_space::load(root).ok()?;
    if space.is_outside(rel_path) {
        return None;
    }
    key_of(rel_path).ok().map(|k| k.as_str().to_owned())
}

/// The project a `doc` write of `ctx` changes (E7c-1, R1): [`derived_checkout`] when it is `Some`,
/// and otherwise a recoverable refusal, returned before the write changes anything. A call with
/// no project is refused with its own text; a checkout that has not opted in is told the line to
/// commit; an opt-in that git cannot read ([`derived_checkout`]'s own error) passes through
/// unchanged. Takes no catalog lock.
///
/// The condition is the one a read uses, so a read and a write never disagree about the checkout.
pub(crate) fn derived_checkout_for_write(
    ctx: &ToolContext,
) -> Result<&crate::librarian::current_project::CurrentProject> {
    if let Some(project) = derived_checkout(ctx)? {
        return Ok(project);
    }
    Err(LibrarianRecoverableError::new(
        if ctx.current_project.is_none() {
            no_project_refusal("write")
        } else {
            not_opted_in_refusal(
                project_has_no_repository(ctx),
                "`doc` writes go to its files and its derived index",
            )
        },
    ))
}

/// The refusal of a `doc` call (`what`: "write" or "read") of a context with no current project:
/// the one text the write door ([`derived_checkout_for_write`]) and the read door
/// ([`refuse_no_project`]) share. One line, no absolute path, ending with what to do.
fn no_project_refusal(what: &str) -> String {
    format!(
        "no project is active, so there is no checkout for this `doc` {what}; run it in a project \
         (activate one, or pass `workspace=<repository>`; {CLI_PROJECT_REMEDY}), then repeat the call"
    )
}

/// What a CLI call does to name its project: `codescout call` and the `codescout doc` verbs take
/// `--project <dir>` (`CommonOpts`), and `workspace=` is the MCP pin the CLI refuses. The one phrase
/// of every refusal that tells an agent how to name a project.
pub(crate) const CLI_PROJECT_REMEDY: &str =
    "from the CLI, run inside the project, or pass --project <root>";

/// The refusal of a read of a context that reads derived and has no current project; `Ok(())`
/// for every other context. Takes no catalog lock. A verb that resolves a scope before it calls
/// [`derived_checkout_for_read`] calls this first, so no scope (`all`, or a `project`/`repo` that
/// `resolve_scope` widens to `all`) reads the old catalog or a wider set with no project.
pub(crate) fn refuse_no_project(ctx: &ToolContext) -> Result<()> {
    if ctx.derived == DerivedSource::Checkout && ctx.current_project.is_none() {
        return Err(LibrarianRecoverableError::new(no_project_refusal("read")));
    }
    Ok(())
}

/// The project a librarian read of `ctx` takes its answer from, and the one place a read learns
/// that its checkout has not opted in:
///
/// - `Ok(Some(project))`: the context reads derived and the checkout has opted in
///   ([`derived_checkout`]).
/// - `Ok(None)`: the context does not read the derived index (`DerivedSource::Absent`, a test's);
///   the caller keeps its own handling.
/// - `Err`: the context reads derived and there is no current project ([`refuse_no_project`]), or
///   a project exists and its checkout has not opted in; a recoverable refusal that names no
///   absolute path (the line to commit, for the opt-in), returned before the call reads the old
///   catalog. A git error while reading the opt-in is [`derived_checkout`]'s own
///   refusal, unchanged.
///
/// Its refusal and [`derived_checkout_for_write`]'s share one text ([`not_opted_in_refusal`]).
pub(crate) fn derived_checkout_for_read(
    ctx: &ToolContext,
) -> Result<Option<&crate::librarian::current_project::CurrentProject>> {
    refuse_no_project(ctx)?;
    if let Some(project) = derived_checkout(ctx)? {
        return Ok(Some(project));
    }
    if ctx.derived == DerivedSource::Checkout {
        return Err(read_refusal(ctx));
    }
    Ok(None)
}

/// [`derived_checkout_for_read`] for a point reader (`get`, `graph`, `state_at`, `event_list`,
/// `workspace_state_at`): the project it reads, with `Ok(None)` (a context that does not read the
/// derived index, a test's) refused in one recoverable line, since no point reader has an
/// old-catalog arm to fall back on. Transitional: it goes with `DerivedSource::Absent`, when
/// `Ok(None)` cannot occur. `find` and `context` refuse a [`DerivedScope::Absent`] with the same
/// line.
pub(crate) fn require_derived_read(
    ctx: &ToolContext,
) -> Result<&crate::librarian::current_project::CurrentProject> {
    derived_checkout_for_read(ctx)?.ok_or_else(no_derived_read_refusal)
}

/// The refusal of a read of a context that does not read the derived index. One line, no path,
/// ending with what to do. Transitional, like [`require_derived_read`].
fn no_derived_read_refusal() -> anyhow::Error {
    LibrarianRecoverableError::new(
        "this context does not read the derived index, and a read has no other source; run it in \
         a project checkout",
    )
}

/// What a read at one scope takes its answer from ([`derived_scope_for_read`]).
pub(crate) enum DerivedScope<'a> {
    /// The session's checkout, which has opted in (scope `project` or `repo`).
    Checkout(&'a crate::librarian::current_project::CurrentProject),
    /// The member checkouts that have opted in (scope `umbrella` or `all`), with the members that
    /// have not and the members with no git repository named in the set.
    Members(scope::Members),
    /// The context does not read the derived index (`DerivedSource::Absent`, a test's), or there is
    /// no project to take members from; the caller keeps its own handling.
    Absent,
}

/// The one scope check of a librarian read: [`DerivedScope::Checkout`] at `project` and `repo`
/// (what [`derived_checkout_for_read`] gives, its refusals unchanged), [`DerivedScope::Members`] at
/// `umbrella` and `all` (refused with [`umbrella_refusal`] when no member has opted in),
/// [`DerivedScope::Absent`] when the context does not read derived.
///
/// `policy` says what `all` is: with [`scope::UmbrellaPolicy::Literal`] the session's own checkout,
/// the members of its umbrella and every `[[roots]]` entry (opt-in read as an umbrella's members
/// are), with [`scope::UmbrellaPolicy::Require`] the umbrella
/// ([`scope::derived_members`]; `resolve_scope` has already turned an `all` that has one into
/// `umbrella`).
pub(crate) fn derived_scope_for_read<'a>(
    ctx: &'a ToolContext,
    scope: scope::Scope,
    policy: scope::UmbrellaPolicy,
) -> Result<DerivedScope<'a>> {
    let (members, name) = match scope {
        scope::Scope::Project | scope::Scope::Repo => {
            return Ok(match derived_checkout_for_read(ctx)? {
                Some(project) => DerivedScope::Checkout(project),
                None => DerivedScope::Absent,
            });
        }
        scope::Scope::Umbrella => (scope::derived_members(ctx, scope)?, "umbrella"),
        scope::Scope::All => (
            match policy {
                scope::UmbrellaPolicy::Literal => scope::derived_literal_all_members(ctx)?,
                scope::UmbrellaPolicy::Require => scope::derived_members(ctx, scope)?,
            },
            "all",
        ),
    };
    match members {
        None => Ok(DerivedScope::Absent),
        Some(members) if members.checkouts.is_empty() => Err(umbrella_refusal(name, &members)),
        Some(members) => Ok(DerivedScope::Members(members)),
    }
}

/// The refusal of a read that has no checkout to read: the one text of a read of a checkout that
/// has not opted in ([`derived_checkout_for_read`]). A project that is not a git repository is
/// named so and told [`no_git_remedy`]. An umbrella read none of whose members has opted in has
/// its own text, [`umbrella_refusal`].
pub(crate) fn read_refusal(ctx: &ToolContext) -> anyhow::Error {
    LibrarianRecoverableError::new(not_opted_in_refusal(
        project_has_no_repository(ctx),
        "`doc` reads come from its derived index",
    ))
}

/// The session's checkout when the context reads derived and it has not opted in (the case
/// [`derived_checkout_for_read`] refuses): its name ([`checkout_name`]) and whether it has no git
/// repository, for the verbs that report the state instead of refusing (`doctor`, `status`).
/// `None` in every other case, a git error included (that is [`derived_checkout`]'s own refusal).
///
/// [`checkout_name`]: crate::librarian::derived::fanout::checkout_name
pub(crate) fn unopted_session(ctx: &ToolContext) -> Option<(String, bool)> {
    if !matches!(derived_checkout(ctx), Ok(None)) || ctx.derived != DerivedSource::Checkout {
        return None;
    }
    let project = ctx.current_project.as_deref()?;
    Some((
        crate::librarian::derived::fanout::checkout_name(&project.git_root),
        project_has_no_repository(ctx),
    ))
}

/// The refusal of an umbrella read none of whose members has opted in (`members.checkouts` is
/// empty): what (no member of the `scope` has opted in), why (reads come from the derived index),
/// where instead (commit the line in the root `.gitignore` of each member that is a git
/// repository), and the members by [`scope::Members::not_opted_in`] name, never by path. The same
/// members and names `mark_skipped_members` reports on a page.
pub(crate) fn umbrella_refusal(scope: &str, members: &scope::Members) -> anyhow::Error {
    if members.not_opted_in.is_empty() {
        return LibrarianRecoverableError::new(format!(
            "the `{scope}` scope has no member checkout, so `doc` reads have no derived index to \
             come from"
        ));
    }
    LibrarianRecoverableError::new(members_refusal(
        scope,
        "`doc` reads come from it",
        &members.not_opted_in,
        &members.no_git,
    ))
}

/// The refusal of a verb whose scope holds no member that has opted in: what (no member of the
/// `scope` has opted in), why (`goes`, what the verb does with the derived index), where instead
/// ([`members_remedy`], left out when no listed member is a git repository), and the members by
/// name ([`members_listed`]), never by path.
pub(crate) fn members_refusal(
    scope: &str,
    goes: &str,
    not_opted_in: &[String],
    no_git: &[String],
) -> String {
    let listed = members_listed(not_opted_in, no_git);
    format!(
        "no member of the `{scope}` scope has opted in to the derived index, and {goes}; {}, then \
         repeat the call: {listed}",
        members_where_instead(not_opted_in, no_git)
    )
}

/// The members that have not opted in, by name; one that is not a git repository says so, with no
/// advice of its own ([`no_git_remedy`] comes once, after the list).
pub(crate) fn members_listed(not_opted_in: &[String], no_git: &[String]) -> String {
    not_opted_in
        .iter()
        .map(|name| {
            if no_git.contains(name) {
                format!("`{name}` (not a git repository)")
            } else {
                format!("`{name}`")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Where instead for several members that have not opted in: the line to commit in the root
/// `.gitignore` of each one that is a git repository ([`members_remedy`], when one is), and, once,
/// what to do about a directory that is not one ([`no_git_remedy`], when one is listed).
fn members_where_instead(not_opted_in: &[String], no_git: &[String]) -> String {
    let mut parts = Vec::new();
    if not_opted_in.iter().any(|name| !no_git.contains(name)) {
        parts.push(members_remedy());
    }
    if not_opted_in.iter().any(|name| no_git.contains(name)) {
        parts.push(no_git_remedy());
    }
    parts.join("; ")
}

/// Where instead for a directory that is not a git repository: it cannot opt in, and the code
/// cannot tell a project from a parent of repositories, so one clause covers both.
pub(crate) fn no_git_remedy() -> String {
    format!(
        "run the call in a git repository (`workspace=<repository>`; {CLI_PROJECT_REMEDY}), or run \
         `git init` in a directory that is one project"
    )
}

/// Where instead for several members that have not opted in: the line to commit in the root
/// `.gitignore` of each one that is a git repository.
pub(crate) fn members_remedy() -> String {
    let line = crate::librarian::derived::guard::IGNORE_LINE;
    format!(
        "commit the line `{line}` in the root `.gitignore` of each member that is a git repository"
    )
}

/// The one line a report (`doctor`, `status`) and a page (`hints.not_opted_in_hint`) give for the
/// members that have not opted in: their names, then where instead ([`opt_in_remedy`] for one git
/// member, [`members_where_instead`] otherwise). Empty `not_opted_in` has no line.
pub(crate) fn not_opted_in_line(not_opted_in: &[String], no_git: &[String]) -> Option<String> {
    if not_opted_in.is_empty() {
        return None;
    }
    let listed = members_listed(not_opted_in, no_git);
    let where_instead = match (not_opted_in.len(), no_git.is_empty()) {
        (1, true) => opt_in_remedy(),
        _ => members_where_instead(not_opted_in, no_git),
    };
    Some(format!(
        "not opted in to the derived index: {listed}; {where_instead}"
    ))
}

/// What, why and where instead of a checkout that has not opted in: `goes` says why the verb needs
/// the derived index (the write twin's and the read twin's text differ only here). A directory
/// that is not a git repository (`no_repository`) is named so and told [`no_git_remedy`].
fn not_opted_in_refusal(no_repository: bool, goes: &str) -> String {
    if no_repository {
        format!(
            "this directory is not a git repository, so it has not opted in to the derived index, \
             and {goes}; {}, then repeat the call",
            no_git_remedy()
        )
    } else {
        format!(
            "this checkout has not opted in to the derived index, and {goes}; {}, then repeat the \
             call",
            opt_in_remedy()
        )
    }
}

/// Where instead for one git checkout that has not opted in: the line to commit in its root
/// `.gitignore` (the opt-in reads the root file at `HEAD` only).
pub(crate) fn opt_in_remedy() -> String {
    let line = crate::librarian::derived::guard::IGNORE_LINE;
    format!("commit the line `{line}` in its root `.gitignore`")
}

/// Why a reindex target is left out: it has not opted in; a git checkout is told the line to
/// commit ([`opt_in_remedy`]), a directory that is not a git repository [`no_git_remedy`].
pub(crate) fn unopted_reason(no_repository: bool) -> String {
    if no_repository {
        format!(
            "is not a git repository, so it has not opted in to the derived index; {}",
            no_git_remedy()
        )
    } else {
        format!("has not opted in to the derived index; {}", opt_in_remedy())
    }
}

/// Whether the current project's git root holds no git repository (git2's `NotFound`, the same
/// reading `opted_in` makes). False with no project or for any other git outcome.
fn project_has_no_repository(ctx: &ToolContext) -> bool {
    ctx.current_project.as_deref().is_some_and(|project| {
        matches!(
            git2::Repository::open(&project.git_root),
            Err(e) if e.code() == git2::ErrorCode::NotFound
        )
    })
}

/// The names a write result shows on the derived path of `project` for the document it wrote at
/// `full` (E4c2-R3, R6): its `rel_path` below the first managed root that holds it
/// ([`written_location`]), the key the scanner gives it ([`key_below`]), and whether the result
/// keeps `id`. It does when the key is null (a); when the file lies outside the session's git root,
/// so it belongs to another repository (c); and otherwise by one listing of the key's holders over
/// `project.git_root` ([`key_holders_in_checkout`], never the project folder, which git refuses to
/// list from). The result drops `id` only when the written file, by its path below the git root,
/// is the one holder: another holder (b), a listing that fails, or a listing the written file is
/// not in (git ignores it, or it lies in a nested repository, so no read finds it by its key and
/// the key names another document or none) keeps it (d).
///
/// `key_is_unique`: the caller has already refused every other listed holder of the key (the
/// lifecycle entry and collection creates, `check_key`; a parallel create can pass the same check,
/// docs/issues/2026-11-14-lifecycle-create-checks-key-uniqueness-then-writes-so-parallel-creates-can-share-a-key.md),
/// so nothing is listed; the one question
/// left, whether git lists the new file at all, is asked of the ignore rules in process
/// ([`git_ignores`]), and an ignored file keeps `id`. `None` when no managed root holds `full`; the
/// result then keeps its old names.
///
/// [`key_holders_in_checkout`]: crate::librarian::lifecycle::scan::key_holders_in_checkout
pub(crate) fn written_names(
    ctx: &ToolContext,
    project: &crate::librarian::current_project::CurrentProject,
    full: &std::path::Path,
    key_is_unique: bool,
) -> Option<derived_read::DocNames> {
    use crate::librarian::identity::key::{components, Key};
    use crate::librarian::lifecycle::scan::key_holders_in_checkout;
    let (root, rel_path) = written_location(ctx, full)?;
    let key = key_below(&root, &rel_path);
    let names =
        derived_read::DocNames::new(rel_path, key).foreign(!full.starts_with(&project.git_root));
    if names.needs_id {
        return Some(names);
    }
    let Some(key) = names.key.as_deref().and_then(|k| Key::parse(k).ok()) else {
        return Some(names.unsure());
    };
    // The path git lists the written file under: relative to the git root, `/`-separated. The
    // managed-root-relative `rel_path` is not it when a workspace root sits below the git root.
    let Some(own) = full
        .strip_prefix(&project.git_root)
        .ok()
        .and_then(std::path::Path::to_str)
        .map(|rel| components(rel).join("/"))
    else {
        return Some(names.unsure());
    };
    if key_is_unique {
        return Some(match git_ignores(&project.git_root, &own) {
            Some(false) => names,
            _ => names.unsure(),
        });
    }
    Some(match key_holders_in_checkout(&project.git_root, &key) {
        Ok(holders) if holders.contains(&own) => names.shared(holders.len()),
        Ok(_) => names.unsure(),
        Err(e) => {
            tracing::warn!(
                "a write result keeps `id`: the holders of the key `{key}` cannot be listed: {e:#}"
            );
            names.unsure()
        }
    })
}

/// Whether the repository at `git_root` ignores the untracked file at `rel_path` (below the git
/// root, `/`-separated), by libgit2's ignore rules: the `.gitignore` files, `info/exclude` and the
/// configured excludes file, as `git ls-files --exclude-standard` reads them. In process: no git
/// child and no listing. `None` when the repository cannot be opened or the rules cannot be read,
/// with the error logged. For a file a write has just created (so untracked), "not ignored" is
/// "git lists it", except inside a nested repository, which git does not descend into and this
/// does not see (docs/issues/2026-11-20-a-lifecycle-create-in-a-nested-repository-drops-id-so-its-key-addresses-nothing.md).
fn git_ignores(git_root: &std::path::Path, rel_path: &str) -> Option<bool> {
    let ignored = git2::Repository::open(git_root)
        .and_then(|repo| repo.is_path_ignored(std::path::Path::new(rel_path)));
    match ignored {
        Ok(ignored) => Some(ignored),
        Err(e) => {
            tracing::warn!(
                "a write result keeps `id`: the ignore rules for `{rel_path}` cannot be read: {e}"
            );
            None
        }
    }
}

/// The actions a tool's callable schema accepts: its `action` enum (the full callable list,
/// not the shorter list the MCP surface advertises).
///
/// The enum is the one list of valid actions that a test already holds against each tool's
/// dispatch arms (`every_advertised_action_reaches_a_dispatch_arm`), so the unknown-action check
/// and the text of its answer read it rather than keep a typed-out copy. The list is empty only
/// if the schema's shape moved; [`action_is_unknown`] then calls every action known, which is the
/// side on which a write stays guarded.
pub(crate) fn schema_actions(schema: &serde_json::Value) -> Vec<String> {
    schema["properties"]["action"]["enum"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// True when `action` is not one of the `known` actions. An unknown action is refused by the
/// handler before any dispatch arm runs ([`unknown_action_error`]), so it cannot write; the
/// adapter's `is_write` says so, and a read-only activation then names the action instead of
/// answering "File writes are disabled".
///
/// An arm that is not in the schema enum is therefore unreachable, not unguarded: adding a
/// mutating action means adding it to the enum, and the write guard then applies to it.
/// docs/issues/archive/2026-11-08-unknown-doc-action-is-refused-as-a-read-only-write.md
pub(crate) fn action_is_unknown(known: &[String], action: &str) -> bool {
    !known.is_empty() && !known.iter().any(|a| a == action)
}

/// The answer to an action a tool does not accept. The list is the schema enum's, so it
/// cannot drift from what the schema says.
pub(crate) fn unknown_action_error(action: &str, known: &[String]) -> anyhow::Error {
    LibrarianRecoverableError::new(format!(
        "unknown action '{action}' — expected one of: {}",
        known.join(", ")
    ))
}

/// The answer to a call that names no action.
pub(crate) fn action_required_error(known: &[String]) -> anyhow::Error {
    LibrarianRecoverableError::new(format!("action required — one of: {}", known.join(", ")))
}

/// Route a `serde_json::from_value` failure for a `doc` sub-action's `Args`.
///
/// **Why this is a shared branch and not `RecoverableError::with_hint(…)` at each site.**
/// `event_create::Args`, `event_create::SourceArg` and `augment::Args` carry
/// `#[serde(deny_unknown_fields)]`, so a caller TYPO now reaches the same `map_err` arm a
/// missing required field does. Those sites' messages were written for the missing-field case
/// — `"requires 'id', 'event.kind' and 'event.payload'"` — and on a typo that sends the reader
/// to audit three keys that are all correct, while the real answer sits in the tail where
/// serde put it.
///
/// That is `CLAUDE.md` § *Testing Discipline*'s remedy-text failure exactly: the predicate is
/// right, the refusal arrives at the right party, and the next action it produces is useless.
/// Measured at the live tool surface 2026-09-12, immediately after `deny_unknown_fields`
/// landed and made this arm reachable at all.
///
/// Shared rather than copied into both call sites because a remedy text duplicated across
/// sites is `observer-blindness:OB-20`'s fifth shape — the copies drift and only one gets
/// fixed.
///
/// **Four cases, told apart by serde's own text.** `unknown field` gets the accepted-set
/// message. `missing field` keeps the `requires …` lead, which lists the action's own
/// required parameters: serde reports a missing field of a NESTED object the same way
/// (`missing field \`prompt\`` inside `create`'s `augment`), so there the lead still names the
/// action's own parameters and only the tail names the real field. `duplicate field` (a key
/// given twice, or under an alias such as `id` and `artifact_id`) says so in its hint.
/// Everything else (`invalid type`, `invalid value`, an unknown variant) is a value that
/// arrived and was refused: it keeps the tool and action as its lead, drops `requires`, and
/// the hint says a parameter has the wrong type or value. A wrongly typed optional parameter
/// used to be refused as `requires 'id'` with a valid `id` in the call.
/// docs/issues/2026-11-20-a-wrongly-typed-doc-parameter-is-refused-under-a-message-that-says-the-action-requires-id.md
///
/// The lead of the last two cases is the text of `required_message` before ` requires `, which
/// is `doc(action="x")` or `librarian(action="x")` at every call site; `action` is the
/// fallback for a `required_message` that does not follow that shape. serde's text does not
/// name the parameter, so the hint cannot either.
///
/// **The type is `crate::tools::RecoverableError`, the HOST one, and this module imports
/// neither** — so it is spelled in full here on purpose. The librarian's own
/// `LibrarianRecoverableError` (line 45) is a different type with a different shape
/// (`{message, hint}` against `{message, guidance, extra}`), and `adapter.rs`'s
/// `bridge_recoverable_error` converts it at the boundary. Both therefore reach the wire
/// correctly, so the choice between them is invisible at runtime and visible only to a test
/// that downcasts — which `every_required_param_failure_names_its_action_and_routes` does.
/// Build the host type here; the two call sites this replaces both did.
pub(crate) fn deser_error(
    e: serde_json::Error,
    action: &str,
    required_message: &str,
    required_hint: &str,
) -> anyhow::Error {
    let msg = e.to_string();
    let lead = || {
        required_message.split_once(" requires ").map_or_else(
            || format!("doc(action=\"{action}\")"),
            |(l, _)| l.to_string(),
        )
    };
    if msg.starts_with("unknown field") {
        crate::tools::RecoverableError::with_hint(
            format!("doc(action=\"{action}\"): {msg}"),
            "this object declares additionalProperties:false, so an unrecognised key is \
             refused rather than silently dropped. The accepted set named above belongs to \
             the object the bad key sits IN — for a key inside `event.source` those are \
             source's own fields (uri/kind/payload), not the event's.",
        )
        .into()
    } else if msg.starts_with("missing field") {
        crate::tools::RecoverableError::with_hint(
            format!("{required_message}: {msg}"),
            required_hint,
        )
        .into()
    } else if msg.starts_with("duplicate field") {
        crate::tools::RecoverableError::with_hint(
            format!("{}: {msg}", lead()),
            format!(
                "A parameter was given twice, or under two names (an alias counts as the same \
                 parameter). Send it once. {required_hint}"
            ),
        )
        .into()
    } else {
        crate::tools::RecoverableError::with_hint(
            format!("{}: {msg}", lead()),
            format!(
                "A parameter has the wrong type or value: the message gives the value and what \
                 was expected. {required_hint}"
            ),
        )
        .into()
    }
}

#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    /// Cap on `description()` length in **characters**. Mirrors
    /// `crate::tools::core::types::Tool::description_cap` — see that trait
    /// method for the full contract. Forwarded to the outer `Tool` impl by
    /// `LibrarianAdapter::description_cap` in `src/librarian/adapter.rs`.
    fn description_cap(&self) -> usize {
        300
    }
    fn input_schema(&self) -> Value;
    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value>;
}

pub mod create;
// Not a registered `Tool`: the entry mode of `create` (`collection` = a lifecycle collection's key),
// called from `create::call`.
pub(crate) mod create_lifecycle;
// Not a registered `Tool`: `update` on a lifecycle entry, called from `update::call`.
pub(crate) mod lifecycle_update;
// Not a registered `Tool`: the one writer of an entry's `anchors`, called by the command-line door
// (`cli::boxes::door::LibrarianDoor::set_anchors`).
pub(crate) mod lifecycle_anchors;
// Not a registered `Tool`: the entry table of `get` on a lifecycle collection readme, called from
// `get::call`.
pub(crate) mod get_table;
// Not a registered `Tool`: the subject of `get` over the checkout's derived index, called from
// `get::call`.
pub(crate) mod get_derived;
// Not a registered `Tool`: the subject of a derived read that takes a document key (`event_list`,
// `graph`, `state_at`), called from those tools; `reference_of` is also read by the consumers
// outside `librarian` that name a document from a result (`memory`'s boxes, the CLI's renderers).
pub(crate) mod derived_read;
// Not a registered `Tool`: the page of a structured `find` at scope `project` over the checkout's
// derived index, called from `find::call`.
pub(crate) mod find_derived;
// Not a registered `Tool`: the page of a semantic `find` at scope `project` or `repo` over the
// checkout's derived index and its vector store (E5a-R6), called from `find::call`.
pub(crate) mod find_semantic_derived;
pub mod update;

pub mod link;
// Not a registered `Tool`: the derived arm of `link` (E6b Task 11): both ends resolved over the
// index, the files written first, then each end given its row on demand.
pub(crate) mod link_derived;

pub mod append_entry;
// Not a registered `Tool`: the derived arm of `append_entry` (E6b Task 9): the ledger and its cites
// resolved over the index, the id allocated from the file.
pub(crate) mod append_entry_derived;
pub mod delete;
pub mod mv;
pub mod rekey_prefix;
pub mod update_entry;

pub mod event_create;
// Not a registered `Tool`: the derived arm of `event_create` (E6b Task 10): every ref resolved over
// the index, each foreign-key end given its row on demand.
pub(crate) mod event_create_derived;
pub mod state_at;
pub mod workspace_state_at;

pub mod timeline;

pub mod reindex;
/// The derived phase of `reindex`: the checkout's derived chunks into its vector store.
pub mod reindex_derived;
/// Reader for the progress `reindex` publishes. Ships with it, never after it —
/// a published counter nothing can read is the "alarm nothing reaches" defect.
pub mod status;

pub mod context;

pub mod audit_doc_refs;
pub mod audit_log;
pub mod legibility_scan;
pub mod link_scan;

pub mod doctor;

pub mod constitution_check;

pub mod augment;
mod params_refusal;
pub mod schema_validate;
pub mod tracker_design;

pub mod artifact;
// Not a registered `Tool`: `call` of `artifact` turns a key in `id`/`src_id`/`dst_id` into an id
// before any verb runs. Only the MCP `doc` tool calls it; the CLI's `doc` command (src/cli/doc.rs)
// calls the verbs directly, and E4 wires it there.
pub(crate) mod doc_ref;
pub mod librarian;

// Not a registered `Tool`: the read side of the worktree overlay (shadow rows an earlier session
// left in a catalog), consumed by `find`, `get`, `context`, `link_scan` and `workspace_state_at`.
pub(crate) mod worktree;

// Not a registered `Tool`: the write-key resolver of the derived write arm (E6a-R2, R3), called by
// each verb that writes once `derived_checkout_for_write` has passed.
pub(crate) mod write_target;
// Not a registered `Tool`: the old-catalog row of a document a derived write touches: refreshed
// in step with the file (E6a-R4), or made on demand for typed state (E6b-R19).
pub(crate) mod old_row;
// Not a registered `Tool`: whether a checkout's old-catalog rows are still kept (E6b-R18).
pub(crate) mod row_upkeep;

// Not a registered `Tool` — an internal prevention guard (refuse
// temp-workspace writes into the real catalog) consumed by `create`/`reindex`.
pub(crate) mod temp_write_guard;
/// Re-exported because `ToolContext::temp_guard` is a public field of a public
/// struct, so any out-of-crate test constructing a context must be able to name
/// its type. The module itself stays crate-private — the guard function is not
/// public API, only the resolved inputs are.
pub use temp_write_guard::TempGuardEnv;

pub fn all_tools() -> Vec<Arc<dyn Tool>> {
    vec![Arc::new(artifact::Artifact), Arc::new(librarian::Librarian)]
}

/// A catalogued path that is a symbolic link is never written through (see the module doc).
#[cfg(test)]
mod link_write_tests;

/// The parent-directory forms of the same rule (see the module doc).
#[cfg(test)]
mod link_dir_tests;

/// The read door's layout table (see the module doc).
#[cfg(test)]
mod read_door_tests;

/// Git fixtures (a repository with one commit, one with a linked worktree) shared by tool tests.
#[cfg(test)]
pub(crate) mod testfixture;

/// Entry mode of `create` (see `create_lifecycle`).
#[cfg(test)]
mod create_lifecycle_tests;

/// `create` results and the routed writes name the document by location (E4c-1 Task 2).
#[cfg(test)]
mod create_rel_path_tests;
#[cfg(test)]
mod readme_extra_key_tests;
/// On the derived path the write results name a document by key, keeping `id` only where the key
/// cannot address it (E4c-2 Task 5).
#[cfg(test)]
mod write_result_derived_tests;

/// The G6 sweep: no derived-path output names a document by a 16-hex id or an absolute path
/// outside its allowlist (E4c-2 Task 7).
#[cfg(test)]
mod g6_sweep_tests;

/// `update` on a lifecycle entry (see `lifecycle_update`).
#[cfg(test)]
mod lifecycle_update_tests;

/// The write guard: a write needs an opted-in checkout and is refused with the line to commit.
#[cfg(test)]
mod write_guard_tests;

/// The read gate: a read needs an opted-in checkout and is refused with the line to commit.
#[cfg(test)]
mod read_gate_tests;

/// The derived arm of `doc(update)`: the file, the row at its path, the worktree, `field_patch`.
#[cfg(test)]
mod update_derived_tests;

/// The derived arm of `doc(delete)`: the file, the row at its own path, the worktree, the vectors.
#[cfg(test)]
mod delete_derived_tests;

/// `doc(augment)` on the write guard: the augmentation of the row at the document's path.
#[cfg(test)]
mod augment_derived_tests;

/// The derived arm of `doc(create)`: the file first, then its row through `ensure_old_row`.
#[cfg(test)]
mod create_derived_tests;

/// `reindex` and the row-upkeep rule: a checkout whose rows are not kept skips the old phase.
#[cfg(test)]
mod reindex_upkeep_tests;

/// Every write of augmentation params is refused before any write (E7b-2).
#[cfg(test)]
mod params_refusal_tests;

/// The derived arm of `doc(append_entry)`: the id allocated from the ledger's file.
#[cfg(test)]
mod append_entry_derived_tests;

/// The derived arm of `doc(event_create)`: every ref over the index, a row for each foreign-key end.
#[cfg(test)]
mod event_create_derived_tests;

/// The derived arm of `doc(link)`: both ends over the index, the files first, then their rows.
#[cfg(test)]
mod link_derived_tests;

/// `doc(rekey_prefix)` as a file rewrite of the ledger and its declared sidecar.
#[cfg(test)]
mod rekey_prefix_derived_tests;

/// `doc(move)` as a file rename behind the write guard: no old-catalog row, no id, no graft.
#[cfg(test)]
mod mv_derived_tests;

/// `get` on a lifecycle collection readme: the entry table (see `get_table`).
#[cfg(test)]
mod get_table_tests;

#[cfg(test)]
mod containing_root_tests {
    use super::containing_root;
    use std::path::PathBuf;

    /// Regression: on Windows the catalog and `current_project` spell the same
    /// location differently, and `Path::starts_with` cannot bridge them. This
    /// left `doc(move)` reporting `no managed root contains <path>` for a
    /// file `create` had just written and `find` returned happily.
    ///
    /// `doctor` stayed green throughout — it enforces the forward-slash form
    /// that causes the mismatch, so it could not have caught this.
    #[cfg(windows)]
    #[test]
    fn matches_catalog_forward_slash_form_against_native_verbatim_root() {
        // Exactly as stored by the catalog (verified against catalog.db).
        let stored =
            PathBuf::from("//?/C:/Users/dev/work/codescout/docs/issues/2026-08-07-example.md");
        // Exactly as `current_project` holds it after canonicalization.
        let roots = vec![PathBuf::from(r"\\?\C:\Users\dev\work\codescout")];

        assert_eq!(
            containing_root(&roots, &stored),
            Some(&roots[0]),
            "catalog's //?/C:/... must resolve under current_project's \\\\?\\C:\\..."
        );
    }

    #[cfg(windows)]
    #[test]
    fn matches_when_only_one_side_is_verbatim() {
        let stored = PathBuf::from("//?/C:/Users/dev/work/codescout/docs/a.md");
        let roots = vec![PathBuf::from(r"C:\Users\dev\work\codescout")];
        assert_eq!(containing_root(&roots, &stored), Some(&roots[0]));
    }

    /// The component boundary is security-relevant: `containing_root` is the
    /// guard `delete`/`move` use to refuse paths outside every managed root, so
    /// a plain string `starts_with` would let a sibling directory escape it.
    #[test]
    fn does_not_match_a_sibling_sharing_a_name_prefix() {
        #[cfg(windows)]
        let (stored, root) = (
            PathBuf::from("//?/C:/work/subterfuge/docs/a.md"),
            PathBuf::from(r"\\?\C:\work\sub"),
        );
        #[cfg(not(windows))]
        let (stored, root) = (
            PathBuf::from("/work/subterfuge/docs/a.md"),
            PathBuf::from("/work/sub"),
        );

        assert_eq!(containing_root(&[root], &stored), None);
    }

    #[test]
    fn matches_the_root_itself() {
        #[cfg(windows)]
        let (stored, root) = (
            PathBuf::from("//?/C:/work/proj"),
            PathBuf::from(r"\\?\C:\work\proj"),
        );
        #[cfg(not(windows))]
        let (stored, root) = (PathBuf::from("/work/proj"), PathBuf::from("/work/proj"));

        assert_eq!(
            containing_root(std::slice::from_ref(&root), &stored),
            Some(&root)
        );
    }

    #[test]
    fn returns_none_when_no_root_contains_the_path() {
        #[cfg(windows)]
        let (stored, root) = (
            PathBuf::from("//?/C:/elsewhere/a.md"),
            PathBuf::from(r"\\?\C:\work\proj"),
        );
        #[cfg(not(windows))]
        let (stored, root) = (
            PathBuf::from("/elsewhere/a.md"),
            PathBuf::from("/work/proj"),
        );

        assert_eq!(containing_root(&[root], &stored), None);
    }

    /// First-match ordering is load-bearing: `managed_roots` lists the active
    /// project ahead of the legacy `[[roots]]` ancestor so a nested project
    /// wins (1a5acfc0). Normalizing the comparison must not disturb it.
    #[test]
    fn prefers_the_first_matching_root() {
        #[cfg(windows)]
        let (stored, nested, ancestor) = (
            PathBuf::from("//?/C:/home/work/proj/docs/a.md"),
            PathBuf::from(r"\\?\C:\home\work\proj"),
            PathBuf::from(r"\\?\C:\home"),
        );
        #[cfg(not(windows))]
        let (stored, nested, ancestor) = (
            PathBuf::from("/home/work/proj/docs/a.md"),
            PathBuf::from("/home/work/proj"),
            PathBuf::from("/home"),
        );

        let roots = vec![nested.clone(), ancestor];
        assert_eq!(containing_root(&roots, &stored), Some(&nested));
    }
}

#[cfg(test)]
mod required_param_routing_tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::tools::RecoverableError;
    use serde_json::json;

    /// docs/issues/archive/2026-08-27-required-param-failures-neither-correct-nor-suggest.md
    ///
    /// A required-parameter failure must either repair the call and say so, or
    /// refuse WITH A ROUTE — never answer with a bare serde field name. Measured
    /// 2026-08-27 by probing the live surface: 9 of 17 librarian entry points
    /// answered `missing field \`x\``, which names neither the tool, nor the
    /// action, nor a corrected call. The other 8 already routed, so the pattern
    /// asserted here is the repo's own, not an invention.
    ///
    /// Table-driven on purpose: the defect is a CLASS, and a per-site test would
    /// let the next entry point be added bare without failing anything.
    #[tokio::test]
    async fn every_required_param_failure_names_its_action_and_routes() {
        let c = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();

        let cases: Vec<(&str, anyhow::Error)> = vec![
            (
                "append_entry",
                append_entry::call(&c, json!({"id": "0000000000000000"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "rekey_prefix",
                rekey_prefix::call(&c, json!({"id": "0000000000000000"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "link",
                link::call(&c, json!({"src_id": "0000000000000000"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "create",
                create::call(&c, json!({"rel_path": "docs/x.md"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "event_create",
                event_create::call(&c, json!({"artifact_id": "0000000000000000"}))
                    .await
                    .unwrap_err(),
            ),
            ("graph", graph::call(&c, json!({})).await.unwrap_err()),
            ("get", get::call(&c, json!({})).await.unwrap_err()),
            ("timeline", timeline::call(&c, json!({})).await.unwrap_err()),
            // Residual 8 of the 2026-08-27 parent: they named an action but offered no
            // corrected call, and four of them built the LIBRARIAN's error type.
            // docs/issues/archive/2026-09-24-residual-required-param-corrected-call-hints.md
            ("update", update::call(&c, json!({})).await.unwrap_err()),
            ("move", mv::call(&c, json!({})).await.unwrap_err()),
            ("delete", delete::call(&c, json!({})).await.unwrap_err()),
            ("state_at", state_at::call(&c, json!({})).await.unwrap_err()),
        ];

        for (name, e) in cases {
            let r = e.downcast_ref::<RecoverableError>().unwrap_or_else(|| {
                panic!(
                    "{name}: a required-param miss must arrive as `crate::tools::RecoverableError` \
                     (this module imports that one, shadowing `super::*`). TWO causes produce this \
                     panic and the message used to name only the first:\n  \
                     (a) a bare serde error escaped un-wrapped, or\n  \
                     (b) the site built `crate::librarian::tools::RecoverableError` instead — the \
                     OTHER type of the same name, defined at the top of this file. Both reach the \
                     wire correctly via adapter.rs's `bridge_recoverable_error`, so (b) is \
                     invisible outside this assertion and is the likelier cause when the text \
                     below already looks right.\n  got: {e}"
                )
            });
            let msg = r.to_string();
            assert!(
                msg.contains("requires"),
                "{name}: the refusal must name what wanted the field; got: {msg}"
            );
            assert!(
                msg.contains("doc(") || msg.contains("librarian("),
                "{name}: the refusal must name the TOOL and action, since `missing field \
                 \\`x\\`` names neither; got: {msg}"
            );
            // The table's first column is the MODULE name, which is the action name for the
            // sites below but not for all of the older ones. For these,
            // a tool prefix alone is satisfied by ANY action's text, so require THEIR OWN.
            // These are `doc` actions.
            if ["update", "move", "delete", "state_at"].contains(&name) {
                assert!(
                    msg.contains(&format!("(action=\"{name}\")")),
                    "{name}: the refusal must name THIS action; got: {msg}"
                );
            }
            let hint = r.hint().unwrap_or_default();
            assert!(
                hint.contains("e.g.") || hint.contains("doc("),
                "{name}: the refusal must carry a concrete corrected call, not a \
                 restatement of the field name; got hint: {hint}"
            );
        }
    }

    /// docs/issues/2026-11-20-a-wrongly-typed-doc-parameter-is-refused-under-a-message-that-says-the-action-requires-id.md
    ///
    /// A wrongly typed argument must not be refused as a missing one. With a valid `id` in the
    /// call, `requires 'id'` sends the reader to audit a parameter that is correct, while the real
    /// answer sits in serde's own text behind it. One row per entry point that parses `Args`:
    /// its required parameters well typed, and ONE other value of the wrong type. The sibling
    /// test above keeps the other direction: a missing parameter still gets the `requires` lead.
    ///
    /// Table-driven on purpose: the defect is a CLASS (the lead was written once per site, and
    /// only the sites that went through `deser_error` could ever tell the two cases apart).
    #[tokio::test]
    async fn a_wrongly_typed_argument_is_not_refused_as_a_missing_one() {
        let c = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        const ID: &str = "0000000000000000";

        // (the action's name as the caller writes it, the refusal)
        let cases: Vec<(&str, anyhow::Error)> = vec![
            (
                "get",
                get::call(&c, json!({"id": ID, "include_links": "true"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "graph",
                graph::call(&c, json!({"id": ID, "depth": "2"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "link",
                link::call(&c, json!({"src_id": ID, "dst_id": ID, "rel": 5}))
                    .await
                    .unwrap_err(),
            ),
            (
                "rekey_prefix",
                rekey_prefix::call(
                    &c,
                    json!({"id": ID, "from": "T", "to": "SRI", "force": "true"}),
                )
                .await
                .unwrap_err(),
            ),
            (
                "state_at",
                state_at::call(&c, json!({"id": ID, "timestamp": "5"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "event_list",
                timeline::call(&c, json!({"artifact_id": ID, "since": "5"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "append_entry",
                append_entry::call(&c, json!({"id": ID, "id_prefix": 5}))
                    .await
                    .unwrap_err(),
            ),
            (
                "create",
                create::call(
                    &c,
                    json!({"rel_path": "docs/x.md", "kind": "plan", "title": "t", "body": 5}),
                )
                .await
                .unwrap_err(),
            ),
            (
                "delete",
                delete::call(&c, json!({"id": ID, "force": "true"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "move",
                mv::call(&c, json!({"id": ID, "new_rel_path": 5}))
                    .await
                    .unwrap_err(),
            ),
            (
                "update",
                update::call(&c, json!({"id": 5})).await.unwrap_err(),
            ),
        ];
        assert_eq!(cases.len(), 11, "anti-vacuity: every row was built");

        for (action, e) in cases {
            let r = e.downcast_ref::<RecoverableError>().unwrap_or_else(|| {
                panic!(
                    "{action}: a refusal must arrive as `crate::tools::RecoverableError`; got: {e}"
                )
            });
            let msg = r.to_string();
            assert!(
                !msg.contains("requires"),
                "{action}: a wrong type is not a missing parameter; got: {msg}"
            );
            assert!(
                msg.contains("invalid type"),
                "{action}: the refusal must carry serde's own account of the value; got: {msg}"
            );
            assert!(
                msg.contains(&format!("(action=\"{action}\")")),
                "{action}: the refusal must name THIS action; got: {msg}"
            );
            let hint = r.hint().unwrap_or_default();
            assert!(
                hint.contains("wrong type"),
                "{action}: the hint must say a parameter has the wrong type; got: {hint}"
            );
            assert!(
                hint.contains("e.g.") || hint.contains("doc("),
                "{action}: the hint must keep its corrected call; got: {hint}"
            );
        }
    }

    /// A serde refusal of `create` shows the corrected call of the mode the caller was in: a plain
    /// create, an entry create (`collection`), or a collection create (`kind` `"collection"`). The
    /// hint used to be the plain-create example for all three.
    /// docs/boxes/runtime/residuals/2026-11-20-a-non-string-id-on-augment-and-event-create-and-create-s.md
    #[tokio::test]
    async fn a_wrongly_typed_create_shows_the_example_of_its_own_mode() {
        let c = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        // A text only that mode's example carries.
        const PLAIN: &str = "docs/plans/my-plan.md";
        const ENTRY: &str = "collection=\"<box>/<collection>\"";
        const COLLECTION: &str = "docs/boxes/<box>/<collection>/readme.md";
        let markers = [PLAIN, ENTRY, COLLECTION];

        let cases = [
            (
                json!({"rel_path": "docs/x.md", "kind": "plan", "title": "t", "body": 5}),
                PLAIN,
            ),
            (
                json!({"collection": 5, "kind": "note", "title": "t"}),
                ENTRY,
            ),
            (
                json!({"kind": "collection", "rel_path": "docs/boxes/k/k/readme.md", "title": 5}),
                COLLECTION,
            ),
        ];
        for (args, own) in cases {
            let e = create::call(&c, args.clone()).await.unwrap_err();
            let r = e
                .downcast_ref::<RecoverableError>()
                .unwrap_or_else(|| panic!("{args}: not the host RecoverableError: {e}"));
            assert!(r.to_string().contains("invalid type"), "{args}: {r}");
            let hint = r.hint().unwrap_or_default();
            for marker in markers {
                assert_eq!(
                    hint.contains(marker),
                    marker == own,
                    "{args}: the hint must carry the example of its own mode only; got: {hint}"
                );
            }
        }
    }

    /// `deser_error` is the one place serde's refusals are told apart. Tested here on serde's own
    /// errors, not through an action, so that a branch no action can reach (the lead fallback for
    /// a `required_message` without ` requires `) and the serde texts no row of the table above
    /// produces (`invalid value`, `unknown variant`, `duplicate field`) are still covered.
    #[test]
    fn deser_error_tells_serde_refusals_apart() {
        #[derive(serde::Deserialize, Debug)]
        #[serde(rename_all = "lowercase")]
        #[allow(dead_code)]
        enum Mode {
            Fast,
        }
        #[derive(serde::Deserialize, Debug)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Probe {
            id: String,
            #[serde(default, alias = "also_n")]
            n: Option<i64>,
            #[serde(default)]
            small: Option<u8>,
            #[serde(default)]
            mode: Option<Mode>,
        }
        const REQUIRED: &str = "doc(action=\"probe\") requires 'id'";
        const HINT: &str = "e.g. doc(action=\"probe\", id=\"<key>\").";
        let refuse = |args: serde_json::Value, required: &str| -> RecoverableError {
            let e = serde_json::from_value::<Probe>(args).unwrap_err();
            deser_error(e, "probe", required, HINT)
                .downcast::<RecoverableError>()
                .expect("the host RecoverableError")
        };

        // A missing field keeps the `requires` lead and the caller's own hint.
        let r = refuse(json!({"n": 1}), REQUIRED);
        assert!(r
            .to_string()
            .starts_with(&format!("{REQUIRED}: missing field")));
        assert_eq!(r.hint(), Some(HINT));

        // An unknown field keeps its accepted-set message.
        let r = refuse(json!({"id": "x", "zzz": 1}), REQUIRED);
        assert!(r
            .to_string()
            .starts_with("doc(action=\"probe\"): unknown field"));
        assert!(r
            .hint()
            .unwrap_or_default()
            .contains("additionalProperties:false"));

        // Every other refusal drops `requires`, keeps the action as its lead, and says wrong type.
        for (args, serde_text) in [
            (json!({"id": 5}), "invalid type"),
            (json!({"id": "x", "n": "five"}), "invalid type"),
            (json!({"id": "x", "small": 300}), "invalid value"),
            (json!({"id": "x", "mode": "slow"}), "unknown variant"),
        ] {
            let r = refuse(args.clone(), REQUIRED);
            let msg = r.to_string();
            assert!(
                msg.starts_with(&format!("doc(action=\"probe\"): {serde_text}")),
                "{args}: {msg}"
            );
            assert!(!msg.contains("requires"), "{args}: {msg}");
            let hint = r.hint().unwrap_or_default();
            assert!(hint.contains("wrong type or value"), "{args}: {hint}");
            assert!(
                hint.ends_with(HINT),
                "the caller's own hint is kept: {hint}"
            );
        }

        // A key given under two names is a duplicate, and says so instead of "wrong type".
        let r = refuse(json!({"id": "x", "n": 1, "also_n": 2}), REQUIRED);
        assert!(r
            .to_string()
            .starts_with("doc(action=\"probe\"): duplicate field"));
        let hint = r.hint().unwrap_or_default();
        assert!(hint.contains("given twice"), "{hint}");
        assert!(!hint.contains("wrong type"), "{hint}");

        // A `required_message` without ` requires ` falls back to `doc(action="<action>")`.
        let r = refuse(json!({"id": 5}), "probe needs an id");
        assert!(r
            .to_string()
            .starts_with("doc(action=\"probe\"): invalid type"));
    }
    /// E4c2-R9: every corrected call a refusal shows for an action that takes a document shows a
    /// key, `id="<key>"` (`src_id`/`dst_id` for `link`), never `<16-hex>`, and says that `find`
    /// gives the key where it sends the caller there. One row per hint text: the deserialisation
    /// hints, the second `state_at` hint, and the two flatteners of `artifact.rs`.
    #[tokio::test]
    async fn deser_hints_show_a_key_example() {
        use crate::librarian::tools::artifact::Artifact;
        let c = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        const ID: &str = "0000000000000000";
        let hint_of = |name: &str, e: anyhow::Error| -> String {
            if let Some(r) = e.downcast_ref::<RecoverableError>() {
                return r.hint().unwrap_or_default().to_string();
            }
            match e.downcast_ref::<LibrarianRecoverableError>() {
                Some(r) => r.hint.clone().unwrap_or_default(),
                None => panic!("{name}: not a recoverable refusal: {e:#}"),
            }
        };

        // (the action, the field its example fills, the refusal)
        let cases: Vec<(&str, &[&str], anyhow::Error)> = vec![
            ("get", &["id"], get::call(&c, json!({})).await.unwrap_err()),
            (
                "graph",
                &["id"],
                graph::call(&c, json!({})).await.unwrap_err(),
            ),
            (
                "state_at",
                &["id"],
                state_at::call(&c, json!({})).await.unwrap_err(),
            ),
            (
                "state_at",
                &["id"],
                state_at::call(&c, json!({"id": ID})).await.unwrap_err(),
            ),
            (
                "event_list",
                &["id"],
                timeline::call(&c, json!({})).await.unwrap_err(),
            ),
            (
                "append_entry",
                &["id"],
                append_entry::call(&c, json!({"id": ID})).await.unwrap_err(),
            ),
            (
                "augment",
                &["id"],
                augment::call(&c, json!({})).await.unwrap_err(),
            ),
            (
                "delete",
                &["id"],
                delete::call(&c, json!({})).await.unwrap_err(),
            ),
            (
                "event_create",
                &["id"],
                event_create::call(&c, json!({"artifact_id": ID}))
                    .await
                    .unwrap_err(),
            ),
            (
                "link",
                &["src_id", "dst_id"],
                link::call(&c, json!({"src_id": ID})).await.unwrap_err(),
            ),
            ("move", &["id"], mv::call(&c, json!({})).await.unwrap_err()),
            (
                "rekey_prefix",
                &["id"],
                rekey_prefix::call(&c, json!({"id": ID})).await.unwrap_err(),
            ),
            (
                "update",
                &["id"],
                update::call(&c, json!({})).await.unwrap_err(),
            ),
            (
                "event_create",
                &["id"],
                Artifact
                    .call(&c, json!({"action": "event_create"}))
                    .await
                    .unwrap_err(),
            ),
            (
                "augment",
                &["id"],
                Artifact
                    .call(&c, json!({"action": "augment"}))
                    .await
                    .unwrap_err(),
            ),
        ];
        assert_eq!(cases.len(), 15, "anti-vacuity: every row was built");

        for (action, fields, e) in cases {
            let hint = hint_of(action, e);
            assert!(
                hint.contains(&format!("doc(action=\"{action}\"")),
                "{action}: the example is this action's: {hint}"
            );
            for field in fields {
                assert!(
                    hint.contains(&format!("{field}=\"<key>\"")),
                    "{action}: the example fills {field} with a key: {hint}"
                );
            }
            assert!(!hint.contains("<16-hex>"), "{action}: {hint}");
            assert!(
                !hint.to_lowercase().contains("get an id"),
                "{action}: {hint}"
            );
            if hint.contains("doc(action=\"find\"") {
                assert!(
                    hint.contains("key from doc(action=\"find\""),
                    "{action}: find is named as the source of the key: {hint}"
                );
            }
        }
    }

    /// The case that gave `deser_error` its `duplicate field` branch, through a real action:
    /// `state_at` reads `artifact_id` and accepts `id` as an alias, so a call that carries both
    /// names the same parameter twice. The refusal says so, names the action, and does not claim
    /// that a parameter is missing or has the wrong type.
    #[tokio::test]
    async fn a_parameter_given_under_two_names_is_refused_as_a_duplicate() {
        let c = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        let e = state_at::call(
            &c,
            json!({"id": "0000000000000000", "artifact_id": "0000000000000000", "commit": "abc"}),
        )
        .await
        .unwrap_err();
        let r = e
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("a refusal must arrive as the host RecoverableError: {e}"));
        let msg = r.to_string();
        assert!(msg.contains("duplicate field"), "{msg}");
        assert!(msg.contains("(action=\"state_at\")"), "{msg}");
        assert!(!msg.contains("requires"), "{msg}");
        assert!(
            r.hint().unwrap_or_default().contains("given twice"),
            "{msg}"
        );
    }
}
