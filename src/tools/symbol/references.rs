//! `references` — find all usages of a symbol.

use serde_json::{json, Value};

use crate::tools::output::OutputGuard;
use crate::tools::{require_str_param, OutputForm, Tool, ToolContext};

use crate::fs::{
    classify_reference_path, get_lsp_client, path_in_excluded_dir, require_path_param,
    resolve_library_roots, resolve_read_path_for, retry_on_mux_disconnect, uri_to_path, LspTimer,
};
use crate::symbol::query::find_unique_symbol_by_name_path;
use crate::usage::completeness_cause::Cause;

pub struct References;

/// Completeness cross-check for `references` results.
///
/// Call sites (from `callHierarchy/incomingCalls`) are a strict subset of all
/// references, so if call-hierarchy finds MORE call sites than
/// `textDocument/references` returned references, references is provably
/// incomplete — a known rust-analyzer quirk for some symbol shapes (e.g.
/// `pub(super)` free fns referenced from a sibling `#[cfg(test)]` module).
/// See `docs/issues/archive/2026-05-21-references-undercounts-vs-call-graph.md`.
pub(crate) fn references_completeness_hint(refs_total: usize, call_sites: usize) -> Option<String> {
    if call_sites > refs_total {
        Some(format!(
            "references found {refs_total}, but call-hierarchy found {call_sites} call sites — \
             rust-analyzer's textDocument/references is incomplete for this symbol. \
             Use grep(pattern, whole_word=true) for the call sites."
        ))
    } else {
        None
    }
}
/// True if `needle` occurs in `haystack` bounded by non-identifier characters
/// on both sides, so `foo` matches `foo(` but not `foobar` or `barfoo`.
pub(crate) fn contains_word(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let bytes = haystack.as_bytes();
    let nlen = needle.len();
    let mut from = 0;
    while let Some(rel) = haystack[from..].find(needle) {
        let i = from + rel;
        let before_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
        let after = i + nlen;
        let after_ok = after >= bytes.len() || !is_ident_byte(bytes[after]);
        if before_ok && after_ok {
            return true;
        }
        from = i + nlen;
    }
    false
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Byte offset → LSP column. LSP positions are UTF-16 code units, so a byte
/// offset is only the same number when everything before it on the line is
/// ASCII. Converting unconditionally costs nothing and stops a non-ASCII line
/// from silently shifting the probe onto the wrong token.
fn utf16_col(line: &str, byte_idx: usize) -> u32 {
    line[..byte_idx].encode_utf16().count() as u32
}

/// Word-boundary occurrences of `ident` in `text`, as 0-based `(line, col)` LSP
/// positions, in source order.
///
/// The positional companion to [`contains_word`], which answers the same
/// question without saying where. Used to recover a position for a name the
/// language server never emits as a document symbol — see the fallback in
/// `References::call`.
pub(crate) fn ident_positions(text: &str, ident: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    if ident.is_empty() {
        return out;
    }
    let nlen = ident.len();
    for (lineno, line) in text.lines().enumerate() {
        let bytes = line.as_bytes();
        let mut from = 0;
        while let Some(rel) = line[from..].find(ident) {
            let i = from + rel;
            let before_ok = i == 0 || !is_ident_byte(bytes[i - 1]);
            let after = i + nlen;
            let after_ok = after >= bytes.len() || !is_ident_byte(bytes[after]);
            if before_ok && after_ok {
                out.push((lineno as u32, utf16_col(line, i)));
            }
            from = i + nlen;
        }
    }
    out
}

/// Recover a position for a name that resolves to no document symbol.
///
/// An import alias — `from m import f as g`, `pub use m::f as g` — binds a name
/// the language server does not emit as a document symbol, so name lookup
/// cannot reach it. The SAME position answers `textDocument/definition` and
/// `textDocument/references` perfectly well, which is why `symbol_at` resolves
/// an alias that `references` reported as "symbol not found". Measured
/// 2026-08-25 on a Python fixture: `symbol_at(__init__.py, line=1, col=48)`
/// returned both the definition and `(function) def apply_duty() -> float`,
/// while `references(symbol="apply_duty", path="src/intl/__init__.py")` errored
/// — and the error's recommended recovery, `symbols(path)`, listed only
/// `__all__`, never the alias. See
/// `docs/issues/archive/2026-08-25-references-dead-ends-at-renaming-re-export.md`.
///
/// Two guards keep this from papering over a different problem:
///
/// - It runs only when the name matched **no** symbol. An *ambiguous* name must
///   stay an error — picking a textual occurrence there would silently choose
///   one of several real candidates.
/// - Every candidate occurrence is validated with `goto_definition` before it is
///   used. An occurrence inside a comment or a string literal resolves to
///   nothing, and answering from one would turn a loud error into a quiet,
///   well-formed, wrong reference list — which is the failure this tool exists
///   to prevent, not to commit.
async fn resolve_binding_by_position(
    client: &dyn crate::lsp::LspClientOps,
    path: &std::path::Path,
    lang: &str,
    name: &str,
    text: &str,
    symbols: &[crate::symbol_model::SymbolInfo],
) -> Option<(u32, u32)> {
    // A name_path with '/' addresses a nested symbol; there is no single
    // identifier to probe for.
    if name.contains('/') {
        return None;
    }
    if !crate::symbol::query::collect_matching_symbols(symbols, name).is_empty() {
        return None;
    }
    // cap-class: RESULT_CAP references.probe_positions — probed
    const MAX_PROBES: usize = 8;
    for (line, col) in ident_positions(text, name).into_iter().take(MAX_PROBES) {
        if matches!(
            client.goto_definition(path, line, col, lang).await,
            Ok(d) if !d.is_empty()
        ) {
            return Some((line, col));
        }
    }
    None
}

/// LSP-independent corroboration for a zero-external-callers `references` result
/// (BUG 2026-06-09 references-false-zero-stale-graph). After an incremental
/// reindex the LSP reference graph can lag the on-disk text, so
/// `textDocument/references` returns only the definition for a symbol that has
/// callers — the signal an agent uses to delete supposedly-dead code. The
/// LSP/chunk indices share that staleness; raw source text does not. Walks the
/// project for same-language source files
/// and returns up to a few files OTHER than `def_file` where `ident` appears as
/// a whole word. A non-empty result proves the empty LSP set is incomplete.
///
/// An EMPTY result proves nothing unless the walk finished: see
/// [`CorroborationScan::coverage`] and [`corroboration_incomplete_warning`]
/// (BUG 2026-10-16 references-corroboration-scan-cap-yields-a-false-zero, and
/// 2026-10-17 scan-walks-skip-unreadable-files-and-report-a-clean-miss).
pub(crate) fn corroborate_zero_references(
    root: &std::path::Path,
    def_file: &std::path::Path,
    ident: &str,
    lang: &str,
) -> CorroborationScan {
    // cap-class: RESULT_CAP references.corroborate_files_scan — probed
    const MAX_FILES_SCAN: usize = 5_000;
    corroborate_with_cap(root, def_file, ident, lang, MAX_FILES_SCAN)
}

/// What a corroboration walk found, and what it covered.
#[derive(Debug)]
pub(crate) struct CorroborationScan {
    /// Files other than the definition file naming the identifier (at most a few).
    pub hits: Vec<std::path::PathBuf>,
    /// What the walk looked at. An empty `hits` proves an absence only when this
    /// [`is_complete`](crate::tools::symbol::scan_budget::ScanCoverage::is_complete): the
    /// file cap stopped it, a candidate file could not be read, or a directory could not be
    /// entered, and in each case "not found" is "not reached". (A walk that stopped on its
    /// hit cap has non-empty `hits`, which prove the point by themselves.)
    pub coverage: crate::tools::symbol::scan_budget::ScanCoverage,
}

/// [`corroborate_zero_references`] with the file cap as a parameter, so the boundary is
/// testable without generating thousands of files.
///
/// The population is the files of `lang`'s language FAMILY (`ast::language_family`: the
/// TypeScript/TSX/JavaScript/JSX languages are one), because a symbol defined in a `.ts`
/// file is routinely used only from `.tsx` files; a `.js` that `tsc` compiled from a `.ts`
/// sibling is not a candidate (`scan_budget::is_compiled_twin`), since it carries the very
/// identifier it was compiled from and would corroborate every symbol with its own build
/// output. `lang` must be an AST language name (`ast::detect_language`'s vocabulary), not
/// an LSP languageId. A text scan needs no parser, so there is no pre-flight refusal here.
pub(crate) fn corroborate_with_cap(
    root: &std::path::Path,
    def_file: &std::path::Path,
    ident: &str,
    lang: &str,
    max_files: usize,
) -> CorroborationScan {
    use crate::tools::symbol::scan_budget::{is_compiled_twin, scan_walk, ScanBudget};
    // cap-class: RESULT_CAP references.corroborate_hits — probed
    const MAX_HITS: usize = 5;
    let mut hits: Vec<std::path::PathBuf> = Vec::new();
    let mut budget = ScanBudget::new(max_files);
    let family = crate::ast::language_family(lang);
    let in_family = |p: &std::path::Path| {
        crate::ast::detect_language(p)
            .is_some_and(|file_lang| crate::ast::language_family(file_lang) == family)
    };
    for item in scan_walk(root) {
        let Some(entry) = budget.entry(item) else {
            continue;
        };
        if hits.len() >= MAX_HITS {
            break;
        }
        let path = entry.path();
        if entry.file_type().is_some_and(|t| t.is_symlink()) {
            // Not followed, like the repo's other walkers; counted when it leads outside.
            budget.note_symlink(path, root, in_family);
            continue;
        }
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        if path == def_file || !in_family(path) || is_compiled_twin(path) {
            continue;
        }
        if !budget.admit() {
            break;
        }
        let Ok(src) = std::fs::read_to_string(path) else {
            // Admitted but not read: a file nobody looked at, which a bare zero must not hide.
            budget.record_unexamined();
            continue;
        };
        if contains_word(&src, ident) {
            hits.push(path.to_path_buf());
        }
    }
    CorroborationScan {
        hits,
        coverage: budget.coverage(),
    }
}

/// The `completeness_warning` for a zero-reference result whose corroboration walk
/// found nothing but did not cover everything. `None` when the walk was exhaustive: that
/// zero is trustworthy and stays bare (ADR 2026-08-27 clause 2).
///
/// States what is proven — the walk stopped at a cap, or could not read N files, or could
/// not enter N paths — not why the LSP answered zero, and not why a given file failed.
pub(crate) fn corroboration_incomplete_warning(
    ident: &str,
    scan: &CorroborationScan,
) -> Option<String> {
    if !scan.hits.is_empty() {
        return None;
    }
    let gap = scan.coverage.describe()?;
    Some(format!(
        "LSP returned 0 references outside the definition file, and the text-scan cross-check for `{ident}` {gap} — so this zero is unconfirmed, not a proven absence. Corroborate with grep(pattern, whole_word=true) before treating this symbol as unused."
    ))
}

/// How long the first `references` call on a cold client waits for the server to settle.
///
/// Why 45 s and not 60 s: the server wraps every tool call, `references` included, in
/// `tool_timeout_secs` (default 60 s, `src/config/project.rs`; only `index`, `index_library`,
/// `run_command` and the librarian reindex skip it, `tool_skips_server_timeout` in
/// `src/server.rs`). The wait is paid INSIDE that call, so it must leave room for the rest of it:
/// the call-hierarchy cross-check ([`CALL_HIERARCHY_BOUND`]) and building the answer. The same
/// reasoning sized `MUX_PEER_STARTUP_WAIT` (30 s, `src/lsp/manager.rs`). A test pins
/// `FIRST_CALL_SETTLE_WAIT + CALL_HIERARCHY_BOUND + TOOL_TIMEOUT_MARGIN` within the default tool
/// timeout.
// cap-class: NOT_A_CAP — bound on how long a cold call waits for the server to warm; it picks when the partial answer is returned, never what an answer contains
pub(crate) const FIRST_CALL_SETTLE_WAIT: std::time::Duration = std::time::Duration::from_secs(45);
/// Bound on the best-effort call-hierarchy completeness cross-check (both warm and waited calls):
/// on common Rust identifiers (e.g. `record`, measured at 23.5 s on a warm rust-analyzer) or a
/// cold server retrying `-32800`, `callHierarchy/incomingCalls` can re-scan the workspace and
/// double tool latency, while normal symbols complete in 1–70 ms. Bounding unconditionally at 5 s
/// preserves defense-in-depth on fast symbols and lets `InFlightRequest` send `$/cancelRequest`
/// on slow ones. When a settle wait hit its deadline the cross-check is skipped instead.
// cap-class: NOT_A_CAP — bound on a best-effort cross-check's time; skipping it only drops an extra warning
pub(crate) const CALL_HIERARCHY_BOUND: std::time::Duration = std::time::Duration::from_secs(5);
/// Margin kept free of the server's tool timeout, for answering after the last LSP request.
// cap-class: NOT_A_CAP — safety margin under the server's tool timeout; never part of a result
pub(crate) const TOOL_TIMEOUT_MARGIN: std::time::Duration = std::time::Duration::from_secs(5);
/// Pause between two settle attempts. Each attempt already re-asks an empty answer inside the
/// client, so this only spaces whole attempts.
pub(crate) const SETTLE_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

/// What the text scan and the server's answer say about whether the reference index is ready.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Settle {
    /// Nothing suggests the server is still warming.
    Settled,
    /// No locations at all, before any filtering: not even the declaration the request asks for.
    NoLocations,
    /// No location outside the definition file. The scan (computed once per call, see
    /// [`AttemptEnv::scan`]) decides: hits mean the server missed uses (warming); none mean a
    /// real zero, or an incomplete scan (NOT a warming signal).
    ExternalZero,
}

/// One run of the symbol-then-references flow, filtered, with its [`Settle`] verdict.
struct Attempt {
    line: u32,
    col: u32,
    refs: Vec<lsp_types::Location>,
    excluded: usize,
    settle: Settle,
    /// Whether this attempt looks like a server that is still warming: `NoLocations`, or
    /// `ExternalZero` with a corroborating whole-word hit in another file.
    unsettled: bool,
}

/// Everything [`evaluate_attempt`] needs besides the raw answer.
struct AttemptEnv<'a> {
    root: &'a std::path::Path,
    lib_roots: &'a [(String, std::path::PathBuf)],
    scope: &'a crate::library::scope::Scope,
    full_path: &'a std::path::Path,
    ident: &'a str,
    lang: &'a str,
    /// The corroboration scan, run on first need and then reused: it reads the on-disk text,
    /// which does not change while the call waits, so re-running it per attempt buys nothing.
    scan: std::sync::OnceLock<CorroborationScan>,
}

impl AttemptEnv<'_> {
    fn scan(&self) -> &CorroborationScan {
        self.scan.get_or_init(|| {
            // The tree that holds the file: for a file in a linked worktree that is the worktree.
            // A walk of the project would offer the main checkout's copy of this very file as
            // "another" file, and would never reach the worktree's own files (`.worktrees` is hidden).
            let scan_root = crate::util::path_security::lsp_root_for(self.root, self.full_path);
            corroborate_zero_references(&scan_root, self.full_path, self.ident, self.lang)
        })
    }
}

/// Filter a raw answer (build directories, then scope) and decide whether it looks settled.
fn evaluate_attempt(
    env: &AttemptEnv<'_>,
    line: u32,
    col: u32,
    raw: Vec<lsp_types::Location>,
    client: &dyn crate::lsp::LspClientOps,
    pending: bool,
) -> Attempt {
    use crate::library::scope::Scope;
    let total_raw = raw.len();
    let refs: Vec<_> = raw
        .into_iter()
        .filter(|loc| {
            uri_to_path(loc.uri.as_str())
                .map(|p| !path_in_excluded_dir(&p))
                .unwrap_or(true)
        })
        .collect();
    let excluded = total_raw - refs.len();
    let refs: Vec<_> = refs
        .into_iter()
        .filter(|loc| {
            let Some(path) = uri_to_path(loc.uri.as_str()) else {
                return true; // keep references we can't resolve
            };
            let (classification, _) = classify_reference_path(&path, env.root, env.lib_roots);
            match env.scope {
                Scope::Project => classification == "project",
                Scope::Libraries => classification.starts_with("lib:"),
                Scope::All => true,
                Scope::Library(name) => classification == format!("lib:{}", name),
            }
        })
        .collect();
    // `full_path` is canonical (`\\?\C:\…` on Windows) while a location's path
    // comes from a URI (`C:\…`), so compare against the marker-free spelling;
    // unequal spellings counted the declaration as an outside reference
    // (fed1c5731a623c30).
    let full_path_plain = crate::util::fs::strip_verbatim(env.full_path);
    let external_refs = refs
        .iter()
        .filter(|loc| {
            uri_to_path(loc.uri.as_str())
                .map(|p| p.as_path() != &*full_path_plain)
                .unwrap_or(false)
        })
        .count();
    // No locations AT ALL, before any filtering, contradicts the request itself:
    // `LspClient::references` sends `includeDeclaration: true`, so a server that has
    // resolved the symbol returns at least its declaration. A cold rust-analyzer
    // answers `[]` or `null` for exactly this (measured 2026-09-24: `[]` at 0.02 s,
    // `null` at each crate-graph swap, correct from 10.5 s). This needs no text
    // scan, which is what makes it reach a FILE-LOCAL symbol, where the scan has no
    // other file to find it in
    // (docs/issues/archive/2026-09-24-references-silent-false-zero-for-file-local-symbols-while-warming.md).
    let settle = if total_raw == 0 {
        Settle::NoLocations
    } else if external_refs == 0 {
        // Zero-external-callers corroboration (BUG 2026-06-09 references-false-zero-stale-graph):
        // after an incremental reindex the LSP reference graph can lag the on-disk text and return
        // only the definition, and an agent reads a 0-callers result as dead code and deletes it.
        // Corroborate with an LSP-independent text scan.
        Settle::ExternalZero
    } else {
        Settle::Settled
    };
    // Only a call that may still wait needs the verdict, so a warm call (or a later call on the
    // client) never runs the scan here: it runs it, once, only if it must name the gap in a warning.
    //
    // `ExternalZero` (no location outside the definition file, a text scan that finds the symbol
    // elsewhere) is provisional only while the client is inside its cold-start window
    // (`cold_start_window_open`), and then for EVERY server: none of them says when it is done
    // indexing (only rust-analyzer is even asked for `$/progress`). Past the window the same answer
    // is final, so a used file-local `helper` named in another file returns at once with the plain
    // warning. `NoLocations` contradicts the request itself and waits regardless of the window.
    //
    // Window anchor (`LspClient::in_cold_start_window`): a spawned stdio client starts it when
    // `initialize` returns; a mux socket client anchors to the server's real init age (`init_age_ms`)
    // reported by the mux on connect, falling back to connect time only for older mux processes
    // that omit `init_age_ms`. Remaining limit: a server still importing after 5 minutes
    // (e.g. kotlin-lsp) or re-indexing later finds the window closed and returns the plain warning
    // at once.
    let unsettled = pending
        && match settle {
            Settle::Settled => false,
            Settle::NoLocations => true,
            Settle::ExternalZero => client.cold_start_window_open() && !env.scan().hits.is_empty(),
        };
    Attempt {
        line,
        col,
        refs,
        excluded,
        settle,
        unsettled,
    }
}

/// Whether a failed settle attempt looks like a warming or reconnecting server (a cancelled or
/// content-modified request, a dropped mux) and is worth another try within the deadline.
fn is_transient_attempt_error(e: &anyhow::Error) -> bool {
    crate::lsp::client::is_retryable_lsp_error(e) || crate::fs::is_mux_disconnect(e)
}

/// The error `LspClient::request_with_timeout` returns when the server did not answer in time.
pub(super) fn is_server_timeout(e: &anyhow::Error) -> bool {
    e.to_string().contains("LSP request timed out after")
}

/// A first-attempt server timeout as a `RecoverableError` that keeps its message and names the
/// fallback: the server is still starting (`cold`) or busy, and grep answers meanwhile.
pub(super) fn timeout_with_fallback(e: &anyhow::Error, ident: &str, cold: bool) -> anyhow::Error {
    let state = if cold {
        "The server is still starting or indexing"
    } else {
        "The server is busy"
    };
    // `Display` of the client's own `RecoverableError` appends its generic hint; keep only the
    // failure text, so the agent reads one hint.
    let message = e
        .downcast_ref::<crate::error::RecoverableError>()
        .map(|r| r.message.clone())
        .unwrap_or_else(|| e.to_string());
    crate::error::RecoverableError::with_hint(
        message,
        format!("{state}. Meanwhile use grep(pattern=\"{ident}\", whole_word=true), then retry."),
    )
    .into()
}

/// The `completeness_warning` that the server's answer and the text scan call for, with the
/// cause `usage.db` records beside it, or `None` when they raise none. With `waited_secs` set,
/// the call has already waited that long for the server and the warming texts say so instead of
/// telling the caller to re-run.
fn signal_warning(
    settle: Settle,
    env: &AttemptEnv<'_>,
    root: &std::path::Path,
    waited_secs: Option<f32>,
) -> Option<(String, Cause)> {
    const CORROBORATE: &str =
        "corroborate with grep(pattern, whole_word=true) before treating this symbol as unused.";
    let tail = |rerun: &str| {
        match waited_secs {
        None => format!(" {rerun}, or {CORROBORATE}"),
        Some(secs) => format!(
            " This call already waited {secs:.1} s for the language server to settle, so an immediate re-run is unlikely to help; {CORROBORATE}"
        ),
    }
    };
    match settle {
        Settle::Settled => None,
        Settle::NoLocations => Some((format!(
            "LSP returned no locations at all — not even the symbol's own declaration, which this request asks it to include — so the reference index is not ready yet (a cold or reloading language server answers this way).{}",
            tail("Re-run shortly")
        ), Cause::IndexCold)),
        Settle::ExternalZero => {
            let scan = env.scan();
            let others = &scan.hits;
            if !others.is_empty() {
                let sample = others
                    .iter()
                    .take(3)
                    .map(|p| crate::util::fs::relative_display_path(p, root))
                    .collect::<Vec<_>>()
                    .join(", ");
                let ident = env.ident;
                Some((format!(
                    "LSP returned 0 references outside the definition file, but `{ident}` appears as a whole word in {n}+ other source file(s) (e.g. {sample}) — the text scan cannot tell a call site from a same-named local, field or comment, so either the reference index is not complete yet or those hits are not uses.{tail}",
                    n = others.len(),
                    tail = tail("Re-run")
                ), Cause::LspSparse))
            } else {
                // The walk did not cover the project (file cap, an unreadable candidate,
                // an unenterable directory): an empty hit list is "not reached", not
                // "not present" (BUG 2026-10-16
                // references-corroboration-scan-cap-yields-a-false-zero).
                corroboration_incomplete_warning(env.ident, scan)
                    .map(|w| (w, Cause::ScanIncomplete))
            }
        }
    }
}

/// Marks the warm-up flag of the client the latest attempt ran on when it is dropped. See the use
/// in `call_with_settle`: it makes a cancelled or timed-out first call still spend the client's one
/// wait, so a later call does not wait (and get cut) again.
struct SpendWait<'a> {
    used: &'a std::sync::Mutex<(std::sync::Arc<dyn crate::lsp::LspClientOps>, String)>,
}

impl Drop for SpendWait<'_> {
    fn drop(&mut self) {
        let client = self
            .used
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .0
            .clone();
        client.mark_references_warmup_done();
    }
}

impl References {
    /// `call` with the first-call settle wait parameterised, so a test can use milliseconds.
    ///
    /// On the FIRST `references` call served by a client (`references_warmup_done` unset), an
    /// attempt that looks unsettled (`Attempt::unsettled`) is re-run every `interval` until one
    /// does not, or until `deadline` has elapsed since the call began. Unsettled means: the server
    /// answered no location at all, or only the definition file while the client is inside its
    /// cold-start window (`cold_start_window_open`) and the project text names the symbol
    /// elsewhere. The client is then marked
    /// done, so a later call never waits. The wait lives here and not in `LspClient::references`,
    /// which already re-asks an empty answer for its own budget: a second loop around it
    /// multiplies the wait (docs/issues/archive/2026-11-07-first-references-call-after-start-...md).
    ///
    /// The whole call, wait included, runs under the server's `tool_timeout_secs` (60 s by
    /// default), which is why [`FIRST_CALL_SETTLE_WAIT`] is 45 s and the work after the wait is
    /// bounded or skipped.
    pub(crate) async fn call_with_settle(
        &self,
        input: Value,
        ctx: &ToolContext,
        deadline: std::time::Duration,
        interval: std::time::Duration,
    ) -> anyhow::Result<Value> {
        let started = tokio::time::Instant::now();
        let name_path = require_str_param(&input, "symbol")?;
        let rel_path = require_path_param(&input)?;
        super::references_page::refuse_detail_level(&input)?;
        let offset = super::references_page::resolve_offset(&input)?;
        let scope_raw = input["scope"].as_str();
        let scope = crate::library::scope::Scope::parse(scope_raw).map_err(|raw| {
            crate::error::RecoverableError::with_hint(
                format!("unrecognized scope '{raw}'"),
                crate::library::scope::SCOPE_ACCEPTED_HINT,
            )
        })?;

        let full_path =
            resolve_read_path_for(&ctx.agent, ctx.workspace_override.as_deref(), rel_path).await?;
        if let Some(locked) = crate::tools::invocation_context::locked_project_root() {
            if !crate::tools::invocation_context::path_allowed_in_locked_root(&locked, &full_path) {
                return Err(crate::error::RecoverableError::with_hint(
                    format!(
                        "server started with --locked-project ({}); path `{rel_path}` is outside the locked project or hidden/gitignored",
                        locked.display()
                    ),
                    "Query only non-hidden, non-gitignored files inside the locked project root.",
                )
                .into());
            }
        }
        let raw_lang = super::source_language_of(&full_path, rel_path)?;
        let root = ctx
            .agent
            .require_project_root_for(ctx.workspace_override.as_deref())
            .await?;
        let (client, lang) = get_lsp_client(
            &ctx.agent,
            &*ctx.lsp,
            &full_path,
            ctx.workspace_override.as_deref(),
        )
        .await?;
        // What the server will let this call run: its tool timeout, less a margin. Every wait
        // after the first attempt is bounded by it.
        let tool_timeout = ctx.tool_timeout().await;
        let tool_budget = tool_timeout.saturating_sub(TOOL_TIMEOUT_MARGIN);
        // The settle wait is bounded by the configured tool timeout too, not only by its own
        // constant: the server cuts the call at `tool_timeout_secs` (src/server.rs), the done flag
        // would never be marked, and every later call would wait and be cut again. What is left
        // after the cross-check's bound is all the loop may spend. A budget at or under that bound
        // (a configured timeout of 10 s or less) gives a zero deadline: the first answer is
        // returned with today's warning, the wait is spent, nothing sleeps. A timeout at or under
        // `TOOL_TIMEOUT_MARGIN` leaves no budget at all, so even a warm call skips the cross-check.
        let deadline = deadline.min(tool_budget.saturating_sub(CALL_HIERARCHY_BOUND));

        // Resolve all library roots for classification (Scope::All to get every lib).
        let lib_roots = resolve_library_roots(
            &crate::library::scope::Scope::All,
            &ctx.agent,
            ctx.workspace_override.as_deref(),
        )
        .await?;
        let ident = name_path.rsplit('/').next().unwrap_or(name_path);
        let env = AttemptEnv {
            root: &root,
            lib_roots: &lib_roots,
            scope: &scope,
            full_path: &full_path,
            ident,
            lang: raw_lang,
            scan: std::sync::OnceLock::new(),
        };

        // Find the symbol's position by walking document symbols, then resolve
        // references. I-4: wrap the whole symbol-then-references flow in a
        // single mux-disconnect retry — both calls are idempotent reads.
        let timer = LspTimer::start();
        // Read once for the alias fallback below — the closure may run twice.
        let file_text = tokio::fs::read_to_string(&full_path)
            .await
            .unwrap_or_default();
        // The client (and its language id) the latest attempt actually ran on:
        // `retry_on_mux_disconnect` swaps in a fresh client after a disconnect. The warm-up flag
        // belongs to THAT client, and the next attempt must start on it, not on the dead original.
        let used = std::sync::Mutex::new((client.clone(), lang.clone()));
        let used_now = || used.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let run_flow = || {
            let (start_client, start_lang) = used_now();
            retry_on_mux_disconnect(
                &ctx.agent,
                &*ctx.lsp,
                &full_path,
                ctx.workspace_override.as_deref(),
                start_client,
                start_lang,
                |c, l| {
                    *used.lock().unwrap_or_else(|e| e.into_inner()) = (c.clone(), l.clone());
                    let p = full_path.clone();
                    let np = name_path.to_string();
                    let text = file_text.clone();
                    async move {
                        let symbols = c.document_symbols(&p, &l).await?;
                        let (line, col) = match find_unique_symbol_by_name_path(&symbols, &np) {
                            Ok(s) => (s.start_line, s.start_col),
                            Err(name_err) => {
                                resolve_binding_by_position(&*c, &p, &l, &np, &text, &symbols)
                                    .await
                                    .ok_or(name_err)?
                            }
                        };
                        let refs = c.references(&p, line, col, &l).await?;
                        anyhow::Ok((line, col, refs))
                    }
                },
            )
        };

        // Only a client that has not yet spent its wait can make this call wait.
        let pending = !client.references_warmup_done();
        let (line, col, raw) = match run_flow().await {
            Ok(flow) => flow,
            Err(e) if is_server_timeout(&e) => {
                return Err(timeout_with_fallback(
                    &e,
                    ident,
                    used_now().0.cold_start_window_open(),
                ));
            }
            Err(e) => return Err(e),
        };
        timer.record(&*ctx.lsp, raw_lang, &root).await;
        let mut cur = evaluate_attempt(&env, line, col, raw, &*used_now().0, pending);

        // The first call served by this client waits for the server to settle. The wait is per
        // client until a first call FINISHES: concurrent first calls each see `pending` and each
        // wait, up to the deadline from their own start (one waits for nothing but is not wrong).
        let mut waited = false;
        let mut waited_out = false;
        if pending {
            // Spends the client's wait when this block ends, normally or because the call future
            // is dropped mid-wait (a server timeout, a client cancel): otherwise every later call
            // would wait and be cut again. It marks the client of the latest attempt, and holds no
            // lock across an await.
            let _spend = SpendWait { used: &used };
            while cur.unsettled {
                let remaining = deadline.saturating_sub(started.elapsed());
                if remaining.is_zero() {
                    // "Waited out" is only true if this call re-asked: a first attempt that alone
                    // used the whole deadline waited inside the client, not here.
                    waited_out = waited;
                    break;
                }
                tokio::time::sleep(interval.min(remaining)).await;
                let remaining = deadline.saturating_sub(started.elapsed());
                if remaining.is_zero() {
                    waited_out = waited;
                    break;
                }
                waited = true;
                match tokio::time::timeout(remaining, run_flow()).await {
                    Ok(Ok((line, col, raw))) => {
                        let next = evaluate_attempt(&env, line, col, raw, &*used_now().0, pending);
                        // An empty answer after a non-empty one is a server mid-reload, not a
                        // better answer: keep the partial one in hand and ask again.
                        let regressed = matches!(next.settle, Settle::NoLocations)
                            && !matches!(cur.settle, Settle::NoLocations);
                        if !regressed {
                            cur = next;
                        }
                    }
                    // A transient error (a cancelled request, a dropped mux) is what a warming
                    // server produces: try again, the deadline still bounds the loop.
                    Ok(Err(e)) if is_transient_attempt_error(&e) => continue,
                    // A deterministic error (symbol not found) must not turn the partial answer
                    // we already hold into a failure: keep it, as the call did before the wait.
                    Ok(Err(_)) => break,
                    Err(_) => {
                        waited_out = true;
                        break;
                    }
                }
            }
        }
        let waited_for = started.elapsed();
        let Attempt {
            line: sym_line,
            col: sym_col,
            refs,
            excluded,
            settle,
            unsettled,
        } = cur;
        let (client, lang) = used_now();

        let locked_root = crate::tools::invocation_context::locked_project_root();
        let locations: Vec<Value> = refs
            .iter()
            .filter(|loc| {
                let Some(ref locked) = locked_root else {
                    return true;
                };
                uri_to_path(loc.uri.as_str()).is_some_and(|p| {
                    crate::tools::invocation_context::path_allowed_in_locked_root(locked, &p)
                })
            })
            .map(|loc| {
                let file = uri_to_path(loc.uri.as_str())
                    .map(|p| {
                        let (_, display) = classify_reference_path(&p, &root, &lib_roots);
                        display
                    })
                    .unwrap_or_else(|| loc.uri.as_str().to_string());

                // Read context lines around the reference
                let context = uri_to_path(loc.uri.as_str())
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .map(|src| {
                        let lines: Vec<&str> = src.lines().collect();
                        let line = loc.range.start.line as usize;
                        lines.get(line).unwrap_or(&"").to_string()
                    })
                    .unwrap_or_default();

                json!({
                    "file": file,
                    "line": loc.range.start.line + 1,
                    "column": loc.range.start.character,
                    "context": context,
                })
            })
            .collect();

        let guard = OutputGuard::from_input(&input);
        let budget = guard.max_results;

        use crate::tools::file_group::{group_by_file, groups_to_json};
        let page = crate::tools::file_page::page_grouped(locations, offset, budget);
        let (visible, total, files) = (page.visible, page.total, page.files);
        // An offset past the last result would answer "0 references" for a symbol that has some.
        if total > 0 && offset >= total {
            return Err(crate::error::RecoverableError::with_hint(
                format!("offset {offset} is past the last reference ({total} found)"),
                format!("Use an offset from 0 to {}.", total - 1),
            )
            .into());
        }
        let groups = group_by_file(&visible);
        let mut file_groups = groups_to_json(&groups);
        super::references_page::stamp_file_totals(&mut file_groups, &page.file_totals);

        let mut result = json!({
            "file_groups": file_groups,
            "total": total,
            "files": files,
        });
        if excluded > 0 {
            result["excluded_from_build_dirs"] = json!(excluded);
        }
        if let Some(overflow) = super::references_page::page_overflow(visible.len(), total, offset)
        {
            result["overflow"] = overflow;
        }

        // Completeness cross-check (BUG 2026-05-21): rust-analyzer's
        // textDocument/references can silently undercount for some symbol shapes.
        // callHierarchy/incomingCalls does not share the gap, and call sites are a
        // strict subset of references — so more call sites than references found is
        // proof of an incomplete reference set. Fast on unique identifiers (1–70 ms),
        // but on common Rust identifiers (e.g. `record`, measured at 23.5 s on a warm
        // server) or a cold server retrying -32800 it can re-scan the whole workspace.
        //
        // Always bounded by `CALL_HIERARCHY_BOUND.min(budget_left)` (5 s max): keeps
        // full defense-in-depth on fast symbols while cancelling slow cross-checks via
        // `$/cancelRequest` instead of doubling latency. Skipped once a settle wait
        // hit its deadline.
        let budget_left = tool_budget.saturating_sub(started.elapsed());
        if !waited_out && !budget_left.is_zero() {
            let cross_check = async {
                if let Ok(Some(item)) = client
                    .prepare_call_hierarchy(&full_path, sym_line, sym_col, &lang)
                    .await
                {
                    if let Ok(incoming) = client.incoming_calls(&item, &lang).await {
                        let call_sites: usize =
                            incoming.iter().map(|c| c.from_ranges.len().max(1)).sum();
                        if let Some(hint) = references_completeness_hint(total, call_sites) {
                            result["completeness_warning"] = json!(hint);
                            crate::usage::completeness_cause::record(Cause::CallSitesExceedRefs);
                        }
                    }
                }
            };
            let bound = CALL_HIERARCHY_BOUND.min(budget_left);
            let _ = tokio::time::timeout(bound, cross_check).await;
        }

        // The signals behind `settle` (see `evaluate_attempt`) become the caller's warning when
        // the call-hierarchy cross-check above has not already set one. When the wait ran out,
        // the warning says so instead of telling the caller to re-run.
        if result.get("completeness_warning").is_none() {
            let waited_secs = (waited_out && unsettled).then_some(waited_for.as_secs_f32());
            if let Some((w, cause)) = signal_warning(settle, &env, &root, waited_secs) {
                result["completeness_warning"] = json!(w);
                crate::usage::completeness_cause::record(cause);
            }
        }

        Ok(result)
    }
}

#[async_trait::async_trait]
impl Tool for References {
    fn name(&self) -> &str {
        "references"
    }

    /// `detail_level` is refused by name, with the one output shape the tool has, so the
    /// generic note would only repeat the refusal.
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["detail_level"]
    }

    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::read_only_closed()
    }

    fn description(&self) -> &str {
        "Find all usages of a symbol. Requires symbol and path."
    }

    fn relevant_guide_topic(&self, result: &Value) -> Option<&str> {
        // Same split as `symbols`: overflow → the buffer guide, otherwise the navigation
        // guide, which `call_content` would have dropped anyway on a result that fits.
        // See `Symbols::relevant_guide_topic` for the full rationale and BL-25.
        if result.get("overflow").is_some() || result.get("output_id").is_some() {
            Some("progressive-disclosure")
        } else {
            Some("symbol-navigation")
        }
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "required": ["symbol"],
            // NO top-level anyOf/oneOf/allOf — the Anthropic Messages API rejects them
            // and Claude Code drops the whole tool client-side. The path alternation is
            // enforced in call() below, not here. See
            // no_tool_schema_declares_a_top_level_combinator (src/server.rs).
            "properties": {
                "symbol": { "type": "string", "description": "Symbol identifier (e.g. 'MyStruct/my_method')" },
                "path": { "type": "string", "description": "File containing the symbol" },
                "offset": { "type": "integer", "description": "Skip N results; overflow.next_offset says where to go on" },
                "limit": { "type": "integer", "description": "Max results (default 200)" }
            }
        })
    }

    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        crate::fs::PATH_PARAM_ALIAS_MAP
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        self.call_with_settle(input, ctx, FIRST_CALL_SETTLE_WAIT, SETTLE_POLL_INTERVAL)
            .await
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        use crate::tools::file_group::{groups_from_json, render_grouped};

        // BUG 2026-05-21: surface the completeness warning (if the call-hierarchy
        // cross-check found more call sites than references did) in both the
        // zero-refs and the normal branch.
        let warning = result.get("completeness_warning").and_then(|v| v.as_str());
        // PREFIXED, not appended: when this text is the summary of a buffered result,
        // `truncate_compact` cuts at the last newline within its byte budget, so a line
        // added last is the line a large result loses. The workspace notice is prefixed
        // for the same reason (`Tool::call_content`).
        let append_warning = |out: String| -> String {
            match warning {
                Some(w) => format!("warning: {w}\n\n{out}"),
                None => out,
            }
        };

        let file_groups_arr = result["file_groups"].as_array()?;
        if file_groups_arr.is_empty() {
            return Some(append_warning("0 references".to_string()));
        }

        let groups = groups_from_json(file_groups_arr);
        let total = result["total"].as_u64().unwrap_or(0) as usize;
        let files = result["files"].as_u64().unwrap_or(groups.len() as u64) as usize;
        let noun = if total == 1 {
            "reference"
        } else {
            "references"
        };

        let render_item = |item: &Value| -> String {
            let line = item["line"].as_u64().unwrap_or(0);
            let context = item["context"].as_str().unwrap_or("").trim();
            format!("  {line:>5}  {context}")
        };

        // The overflow line goes under the count line, and the warning above both: a line added
        // last is the line `truncate_compact` cuts first on a result big enough to need it.
        let body = render_grouped(&groups, total, files, noun, render_item);
        let body = crate::tools::format::insert_below_header(
            body,
            &crate::tools::format::overflow_head(result),
        );
        Some(append_warning(body))
    }

    fn output_form(&self) -> OutputForm {
        OutputForm::Text
    }

    fn availability(&self, _caps: &crate::tools::ToolCapabilities) -> crate::tools::Availability {
        crate::tools::Availability::RequiresLsp
    }
}
