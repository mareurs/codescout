//! Path-only-no-name overview path (formerly `list_symbols`).
//!
//! Implements the file/directory/glob symbol-tree overview that `symbols` falls
//! back to when no name search (`name`/`query`/`symbol`/`name_path`) is provided.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::ast;
use crate::error::RecoverableError;
use crate::tools::blocking::{next_entry, run_blocking_until_dropped};
use crate::tools::output::{OutputGuard, OverflowInfo};
use crate::tools::{optional_bool_param, optional_u64_param, parse_bool_param, ToolContext};
use crate::usage::completeness_cause::Cause;
use crate::util::fs::{display_path, relative_display_path};

use crate::fs::{
    format_library_path, get_path_param, is_glob, resolve_glob_for, resolve_library_roots,
    resolve_read_path_for, retry_on_mux_disconnect, LspTimer,
};
use crate::symbol::query::{filter_variable_symbols, symbol_to_json};

/// Directory/glob scans can produce huge output (each file has many symbols).
/// Cap exploring-mode file count lower than the global OutputGuard default (200).
// cap-class: RESULT_CAP symbols.overview_files — probed
pub(super) const LIST_SYMBOLS_MAX_FILES: usize = 50;
/// Hard cap on top-level symbols (fallback when flat count is within budget).
// cap-class: RESULT_CAP symbols.overview_single_file — probed
pub(super) const LIST_SYMBOLS_SINGLE_FILE_CAP: usize = 100;
/// Cap on *total* symbol entries including depth-1 children.
/// A single `impl` block with 10 methods counts as 11 flat entries, so the
/// flat budget prevents depth-1 output from ballooning even on rich files.
// cap-class: RESULT_CAP symbols.overview_single_file_flat — probed
pub(super) const LIST_SYMBOLS_SINGLE_FILE_FLAT_CAP: usize = 150;

/// File count below which directory mode returns full symbols (recursive walk).
pub(super) const LIST_SYMBOLS_RECURSE_SMALL: usize = 30;
/// File count below which directory mode returns AST class names per subdir.
pub(super) const LIST_SYMBOLS_RECURSE_MEDIUM: usize = 80;
/// Max immediate subdirectories shown in directory_map mode.
// cap-class: RESULT_CAP symbols.overview_subdirs — probed
pub(super) const LIST_SYMBOLS_MAX_SUBDIRS: usize = 15;

/// Count top-level symbols plus their direct children (depth-1 children).
pub(super) fn flat_symbol_count(symbols: &[Value]) -> usize {
    symbols
        .iter()
        .map(|s| 1 + s["children"].as_array().map(|c| c.len()).unwrap_or(0))
        .sum()
}

/// Whether the source file `path` can be opened. An overview counts one that cannot be with the
/// entries that its walk could not read: a language server or a parser gives no reason for it.
fn can_read(path: &Path) -> bool {
    std::fs::File::open(path)
        .inspect_err(|e| {
            tracing::warn!(file = %path.display(), error = %e, "symbols overview: file unreadable");
        })
        .is_ok()
}

/// The walks behind one overview: the token that stops them, and the entries they could not read.
pub(super) struct Walks<'a> {
    stop: &'a CancellationToken,
    /// A set, because the steps of one overview read some directories more than once.
    unread: RefCell<BTreeSet<PathBuf>>,
}

impl<'a> Walks<'a> {
    pub(super) fn new(stop: &'a CancellationToken) -> Self {
        Self {
            stop,
            unread: RefCell::default(),
        }
    }

    /// The entries of `walker` that can be read, until its end or until `stop` is cancelled. A walk
    /// that begins after that reads nothing. An entry that cannot be read is logged and kept in
    /// `unread`.
    fn entries(&self, mut walker: ignore::Walk) -> impl Iterator<Item = ignore::DirEntry> + '_ {
        std::iter::from_fn(move || {
            if self.stop.is_cancelled() {
                return None;
            }
            next_entry(&mut walker, self.stop)
        })
        .filter_map(|entry| {
            entry
                .inspect_err(|e| {
                    tracing::warn!(error = %e, "symbols overview: walk entry unreadable");
                    let path = match e {
                        ignore::Error::WithPath { path, .. } => path.clone(),
                        e => PathBuf::from(e.to_string()),
                    };
                    self.unread.borrow_mut().insert(path);
                })
                .ok()
        })
    }

    /// The entries that the walks so far could not read.
    pub(super) fn into_unread(self) -> BTreeSet<PathBuf> {
        self.unread.into_inner()
    }
}

/// Make the overview `result` say that `unread` entries could not be read, and record the cause. Nothing when they read everything. Call it on the task of the tool call, not in a
/// blocking closure: the cause goes to a task-local.
fn warn_of_unread(result: &mut Value, unread: usize) {
    if unread == 0 {
        return;
    }
    crate::usage::completeness_cause::record(Cause::WalkIncomplete);
    result["completeness_warning"] = json!(format!(
        "could not read {unread} entr{}, so this overview may miss files: check for unreadable \
         directories and files.",
        if unread == 1 { "y" } else { "ies" },
    ));
}

/// Collapse single-child pass-through directories to find the first meaningful
/// branch point. A pass-through dir has zero direct source files and exactly one
/// immediate subdirectory. Stops when multiple children, direct files present,
/// or max depth (10) reached, and where it is when `walks` is cancelled.
pub(super) fn find_split_point(dir: &Path, walks: &Walks) -> PathBuf {
    fn is_code_file(path: &Path) -> bool {
        matches!(
            ast::detect_language(path),
            Some(lang) if lang != "markdown"
        )
    }

    fn inner(dir: &Path, depth: usize, walks: &Walks) -> PathBuf {
        if depth > 10 {
            return dir.to_path_buf();
        }
        let walk = || {
            let walker = ignore::WalkBuilder::new(dir)
                .max_depth(Some(1))
                .hidden(true)
                .git_ignore(true)
                .build();
            walks.entries(walker)
        };
        let direct_files = walk()
            .filter(|e| {
                e.file_type().map(|t| t.is_file()).unwrap_or(false) && is_code_file(e.path())
            })
            .count();

        if direct_files > 0 {
            return dir.to_path_buf();
        }

        let subdirs: Vec<PathBuf> = walk()
            .filter(|e| e.depth() == 1 && e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path().to_path_buf())
            .collect();

        if subdirs.len() == 1 {
            inner(&subdirs[0], depth + 1, walks)
        } else {
            dir.to_path_buf()
        }
    }
    inner(dir, 0, walks)
}

/// Count source files in `dir` recursively, grouped by immediate subdirectory
/// of the meaningful split point (see `find_split_point`).
/// Returns `(total, Vec<(display_path, count)>)` sorted descending by count.
/// Files directly in the split point contribute to total but not to subdirs.
/// Counts no further once `walks` is cancelled.
pub(super) fn count_files_by_subdir(
    project_root: &Path,
    dir: &Path,
    walks: &Walks,
) -> (usize, Vec<(String, usize)>) {
    let split = find_split_point(dir, walks);

    let walker = ignore::WalkBuilder::new(&split)
        .max_depth(None)
        .hidden(true)
        .git_ignore(true)
        .build();

    let mut total = 0usize;
    let mut subdir_counts: std::collections::HashMap<PathBuf, usize> =
        std::collections::HashMap::new();

    for entry in walks.entries(walker) {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        match ast::detect_language(entry.path()) {
            Some(lang) if lang != "markdown" => {}
            _ => continue,
        }
        total += 1;
        let abs = entry.path().to_path_buf();
        if let Ok(rel) = abs.strip_prefix(&split) {
            let components: Vec<_> = rel.components().collect();
            if components.len() > 1 {
                let first = split.join(components[0].as_os_str());
                *subdir_counts.entry(first).or_insert(0) += 1;
            }
        }
    }

    let mut subdirs: Vec<(String, usize)> = subdir_counts
        .into_iter()
        .map(|(abs_path, count)| {
            let display = relative_display_path(&abs_path, project_root);
            (display, count)
        })
        .collect();
    subdirs.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));

    (total, subdirs)
}

/// Extract top-level class-like symbol names from source files directly in `dir`
/// (depth 1, no recursion). Uses tree-sitter AST only — no LSP.
/// Kinds included: Class, Struct, Interface, Enum, Object.
/// Returns sorted, deduplicated names. Takes no other file once `walks` is cancelled; the parse of
/// one file is not interrupted.
pub(super) fn ast_class_names_for_dir(dir: &Path, walks: &Walks) -> Vec<String> {
    use crate::symbol_model::SymbolKind;

    let walker = ignore::WalkBuilder::new(dir)
        .max_depth(Some(1))
        .hidden(true)
        .git_ignore(true)
        .build();

    let mut names: std::collections::HashSet<String> = std::collections::HashSet::new();

    for entry in walks.entries(walker) {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        if ast::detect_language(entry.path()).is_none() {
            continue;
        }
        if !can_read(entry.path()) {
            walks.unread.borrow_mut().insert(entry.into_path());
            continue;
        }
        if let Ok(symbols) = ast::extract_symbols(entry.path()) {
            for sym in &symbols {
                match sym.kind {
                    SymbolKind::Class
                    | SymbolKind::Struct
                    | SymbolKind::Interface
                    | SymbolKind::Enum
                    | SymbolKind::Object => {
                        names.insert(sym.name.clone());
                    }
                    _ => {}
                }
            }
        }
    }

    let mut result: Vec<String> = names.into_iter().collect();
    result.sort();
    result
}

/// The rows of a class overview: each subdirectory with its file count and the class names of the
/// files directly in it, and the entries that could not be read. The files are read and parsed off
/// the async worker.
pub(super) async fn class_overview_rows(
    root: PathBuf,
    subdir_counts: Vec<(String, usize)>,
) -> anyhow::Result<(Vec<Value>, BTreeSet<PathBuf>)> {
    run_blocking_until_dropped(move |stop| {
        let walks = Walks::new(stop);
        let rows = subdir_counts
            .iter()
            .map(|(path, count)| {
                json!({
                    "path": path,
                    "file_count": count,
                    "classes": ast_class_names_for_dir(&root.join(path), &walks),
                })
            })
            .collect();
        (rows, walks.into_unread())
    })
    .await
}

/// The source files below `dir` (none without a `dir`) and below each library root, with the path
/// that the overview shows for each.
pub(super) fn overview_files(
    root: &Path,
    dir: Option<&Path>,
    lib_roots: &[(String, PathBuf)],
    walks: &Walks,
) -> Vec<(String, PathBuf)> {
    let source_files = |top: &Path, git_ignore: bool| {
        let walker = ignore::WalkBuilder::new(top)
            .max_depth(None)
            .hidden(true)
            .git_ignore(git_ignore)
            .build();
        walks
            .entries(walker)
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .map(ignore::DirEntry::into_path)
            .filter(|path| ast::detect_language(path).is_some())
    };
    let mut files = vec![];
    if let Some(dir) = dir {
        files.extend(source_files(dir, true).map(|abs| (relative_display_path(&abs, root), abs)));
    }
    for (lib_name, lib_root) in lib_roots {
        files.extend(
            source_files(lib_root, false)
                .map(|abs| (format_library_path(lib_name, lib_root, &abs), abs)),
        );
    }
    files
}

/// The start of an overflow hint's last sentence: it points at `depth=0` first, unless the
/// overview already stops at the top level (the default of a single file).
fn top_level_tip(depth: usize) -> &'static str {
    if depth == 0 {
        "Use "
    } else {
        "Use depth=0 for a top-level-only overview, or "
    }
}

/// Path-only-no-name overview entry point (formerly `ListSymbols::call`).
///
/// Invoked by `Symbols::call` when the input has no `name`/`symbol` (the two
/// canonical name-ish params; `query`/`name_path` are aliases `call_content`
/// has already rewritten by then).
/// Response shape matches the legacy `list_symbols` output.
pub(super) async fn list_overview(input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
    let rel_path = get_path_param(&input, false)?.unwrap_or(".");
    let depth = optional_u64_param(&input, "depth").unwrap_or(1) as usize;
    let guard = OutputGuard::from_input(&input);
    let include_docs = parse_bool_param(&input["include_docs"]);
    let scope_raw = input["scope"].as_str();
    let scope = crate::library::scope::Scope::parse(scope_raw).map_err(|raw| {
        RecoverableError::with_hint(
            format!("unrecognized scope '{raw}'"),
            crate::library::scope::SCOPE_ACCEPTED_HINT,
        )
    })?;

    // Helper: collect docstrings for a file path as a JSON array
    let collect_docstrings = |path: &std::path::Path| -> Vec<Value> {
        crate::ast::extract_docstrings(path)
            .unwrap_or_default()
            .iter()
            .map(|d| {
                json!({
                    "symbol_name": d.symbol_name,
                    "content": d.content,
                    "start_line": d.start_line + 1,
                    "end_line": d.end_line + 1,
                })
            })
            .collect()
    };

    // If the path contains glob metacharacters, expand and aggregate
    if is_glob(rel_path) {
        let crate::fs::GlobFiles {
            files, mut unread, ..
        } = resolve_glob_for(&ctx.agent, ctx.workspace_override.as_deref(), rel_path).await?;
        let mut guard = guard;
        guard.max_files = guard.max_files.min(LIST_SYMBOLS_MAX_FILES);
        let (files, file_overflow) =
            guard.cap_files(files, "Narrow with a more specific glob or file path");
        let root = ctx
            .agent
            .require_project_root_for(ctx.workspace_override.as_deref())
            .await?;
        let include_body_explicit = optional_bool_param(&input, "include_body");
        let include_body = include_body_explicit.unwrap_or_else(|| guard.should_include_body());
        let worktrees = crate::util::path_security::list_git_worktrees(&root);
        let mut result = vec![];
        for file_path in &files {
            let Some(lang) = ast::detect_language(file_path) else {
                continue;
            };
            if !can_read(file_path) {
                unread += 1;
                continue;
            }
            let language_id = crate::lsp::servers::lsp_language_id(lang);
            let mux_override = ctx
                .agent
                .lsp_mux_override(ctx.workspace_override.as_deref(), lang)
                .await;
            let file_root =
                crate::util::path_security::lsp_root_for_path(&root, file_path, &worktrees);
            let budget_client = crate::lsp::client_within_budget(
                ctx.lsp.clone(),
                lang,
                &file_root,
                mux_override,
                crate::lsp::LSP_FIRST_CALL_BUDGET,
            )
            .await;
            // A failed lookup (a server that never answered, a dropped connection) is
            // treated like a budget miss: serve tree-sitter and mark the entry, rather than
            // `if let Ok`-ing the file out of `files` with no trace.
            let lsp_symbols = match budget_client {
                Some(client) => {
                    let timer = LspTimer::start();
                    match client.document_symbols(file_path, language_id).await {
                        Ok(symbols) => {
                            timer.record(&*ctx.lsp, lang, &file_root).await;
                            Some(symbols)
                        }
                        Err(e) => {
                            tracing::debug!(file = %file_path.display(), error = %e, "glob overview: document_symbols failed; serving tree-sitter");
                            None
                        }
                    }
                }
                None => None,
            };
            if let Some(symbols) = lsp_symbols {
                let rel = file_path.strip_prefix(&root).unwrap_or(file_path);
                let source = if include_body {
                    std::fs::read_to_string(file_path).ok()
                } else {
                    None
                };
                let json_symbols: Vec<Value> = symbols
                    .iter()
                    .map(|s| symbol_to_json(s, include_body, source.as_deref(), depth, false))
                    .collect();
                let json_symbols = if lang == "bash" {
                    filter_variable_symbols(json_symbols)
                } else {
                    json_symbols
                };
                let mut entry = json!({
                    "file": display_path(rel),
                    "symbols": json_symbols,
                });
                if include_docs {
                    entry["docstrings"] = json!(collect_docstrings(file_path));
                }
                result.push(entry);
            } else if let Ok(symbols) = crate::ast::extract_symbols(file_path) {
                // LSP still warming: serve tree-sitter so the overview is not
                // blocked or silently missing files; mark the entry.
                let rel = file_path.strip_prefix(&root).unwrap_or(file_path);
                let source = if include_body {
                    std::fs::read_to_string(file_path).ok()
                } else {
                    None
                };
                let json_symbols: Vec<Value> = symbols
                    .iter()
                    .map(|s| symbol_to_json(s, include_body, source.as_deref(), depth, false))
                    .collect();
                let json_symbols = if lang == "bash" {
                    filter_variable_symbols(json_symbols)
                } else {
                    json_symbols
                };
                let mut entry = json!({
                    "file": display_path(rel),
                    "symbols": json_symbols,
                    "lsp": "warming",
                    "hint": "Language server is starting; symbols served from tree-sitter. \
                             Re-run shortly for LSP-grade detail.",
                });
                if include_docs {
                    entry["docstrings"] = json!(collect_docstrings(file_path));
                }
                result.push(entry);
            } else {
                // No grammar to fall back on: keep the file visible with an empty,
                // warming-marked entry instead of silently dropping it.
                let rel = file_path.strip_prefix(&root).unwrap_or(file_path);
                result.push(json!({
                    "file": display_path(rel),
                    "symbols": [],
                    "lsp": "warming",
                    "hint": format!(
                        "language server for {lang} is still starting; no tree-sitter \
                         fallback for this language — retry shortly"
                    ),
                }));
            }
        }
        let mut result_json = json!({ "pattern": rel_path, "files": result });
        if let Some(ov) = file_overflow {
            result_json["overflow"] = OutputGuard::overflow_json(&ov);
        }
        warn_of_unread(&mut result_json, unread);
        return Ok(result_json);
    }

    let full_path =
        resolve_read_path_for(&ctx.agent, ctx.workspace_override.as_deref(), rel_path).await?;

    if full_path.is_file() {
        // One file lists its top-level symbols by default; `depth=1` adds the children. The
        // directory and glob overviews keep `depth` 1. Measured by a peer session on 2026-11-30:
        // the default with children stopped at "showing 32 of 45", and agents re-read it with
        // `depth=0` (36 to 67% fewer input tokens when depth 0 was the default).
        let depth = optional_u64_param(&input, "depth").map_or(0, |d| d as usize);
        let raw_lang = super::source_language_of(&full_path, rel_path)?;
        let root = ctx
            .agent
            .require_project_root_for(ctx.workspace_override.as_deref())
            .await?;
        let mux_override = ctx
            .agent
            .lsp_mux_override(ctx.workspace_override.as_deref(), raw_lang)
            .await;
        let lang = crate::lsp::servers::lsp_language_id(raw_lang).to_string();
        // A file inside a linked worktree needs a server rooted at that worktree.
        let lsp_root = crate::util::path_security::lsp_root_for(&root, &full_path);
        let mut lsp_warming = false;
        // The client the `uses` pass asks, kept because the retry below consumes its own.
        let mut uses_client: Option<std::sync::Arc<dyn crate::lsp::ops::LspClientOps>> = None;
        let symbols = match crate::lsp::client_within_budget(
            ctx.lsp.clone(),
            raw_lang,
            &lsp_root,
            mux_override,
            crate::lsp::LSP_FIRST_CALL_BUDGET,
        )
        .await
        {
            Some(client) => {
                uses_client = Some(client.clone());
                let timer = LspTimer::start();
                // I-4: single-retry on transient LSP-mux disconnect (covers Kotlin LSP
                // eviction churn). Closure is idempotent — document_symbols is a pure
                // read of the LSP-side index.
                let looked_up = retry_on_mux_disconnect(
                    &ctx.agent,
                    &*ctx.lsp,
                    &full_path,
                    ctx.workspace_override.as_deref(),
                    client,
                    lang.clone(),
                    |c, l| {
                        let p = full_path.clone();
                        async move { c.document_symbols(&p, &l).await }
                    },
                )
                .await;
                match looked_up {
                    Ok(symbols) => {
                        timer.record(&*ctx.lsp, raw_lang, &lsp_root).await;
                        symbols
                    }
                    // A failed lookup degrades like a budget miss when there is a grammar
                    // to degrade to. Since `document_symbols` reports a persistent `null`
                    // as an error rather than `Ok(vec![])`, this is the path that used to
                    // reach the BUG-054 fallback below; without it the `?` failed the call.
                    Err(e) if ast::get_ts_language(raw_lang).is_some() => {
                        tracing::debug!(file = %full_path.display(), error = %e, "overview: document_symbols failed; serving tree-sitter");
                        lsp_warming = true;
                        ast::extract_symbols(&full_path)?
                    }
                    Err(e) => return Err(e),
                }
            }
            None => {
                if ast::get_ts_language(raw_lang).is_none() {
                    // No grammar to degrade to. A language with no server configured (markdown)
                    // has nothing starting, so a retry cannot help: name the tools that do read
                    // the file. The test pins `has_lsp_config("markdown")` to false.
                    if !crate::lsp::servers::has_lsp_config(raw_lang) {
                        return Err(RecoverableError::with_hint(
                            format!(
                                "no language server and no tree-sitter grammar for '{raw_lang}': \
                                 symbols cannot list this file"
                            ),
                            "Use read_file(path) to read the file, or grep to search its text.",
                        )
                        .into());
                    }
                    // LSP-configured language with no tree-sitter fallback (c/cpp/csharp/ruby):
                    // a budget miss is a normal, retryable condition — never a hard error.
                    return Err(RecoverableError::with_hint(
                        format!(
                            "language server for '{raw_lang}' is still starting and there is no \
                             tree-sitter fallback for this language"
                        ),
                        "Retry shortly — the server keeps warming in the background.",
                    )
                    .into());
                }
                // LSP cold / not configured: serve tree-sitter now; the detached
                // warm-up (if a server exists) makes the next call LSP-grade.
                lsp_warming = true;
                ast::extract_symbols(&full_path)?
            }
        };
        // BUG-054 mitigation: rust-analyzer (and similar LSPs) return Ok(vec![])
        // during cold-start indexing instead of -32800 RequestCancelled,
        // bypassing the cold-start retry budget in `LspClient`. When LSP returns
        // no symbols for a non-empty source file we have a tree-sitter parser
        // for, fall over to AST extraction so the agent gets a usable result
        // instead of a silent empty array.
        // Symbols the server answered, as opposed to a tree-sitter stand-in: only those have a
        // server that has resolved them, so only those can be counted against it.
        let lsp_symbols_empty = symbols.is_empty();
        let symbols = if symbols.is_empty() && ast::get_ts_language(raw_lang).is_some() {
            let has_source = std::fs::read_to_string(&full_path)
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false);
            if has_source {
                ast::extract_symbols(&full_path).unwrap_or(symbols)
            } else {
                symbols
            }
        } else {
            symbols
        };
        let include_body_explicit = optional_bool_param(&input, "include_body");
        let include_body = include_body_explicit.unwrap_or_else(|| guard.should_include_body());
        let source = if include_body {
            std::fs::read_to_string(&full_path).ok()
        } else {
            None
        };
        let json_symbols: Vec<Value> = symbols
            .iter()
            .map(|s| symbol_to_json(s, include_body, source.as_deref(), depth, false))
            .collect();
        let mut json_symbols = if raw_lang == "bash" {
            filter_variable_symbols(json_symbols)
        } else {
            json_symbols
        };
        // Attach each symbol's own docstring inline (in addition to the flat
        // file-level `docstrings` array below) so a single-file overview surfaces
        // docs per-symbol.
        if include_docs {
            attach_docs_from_array(&mut json_symbols, &collect_docstrings(&full_path));
        }
        // How many places use each top-level symbol, counted within a time budget
        // (`overview_uses`). `with_uses=false` skips the pass; a tree-sitter overview has no
        // resolved server to ask; a filtered row list no longer lines up with the symbols.
        let with_uses = optional_bool_param(&input, "with_uses").unwrap_or(true);
        let uses_note = match uses_client {
            Some(client)
                if with_uses
                    && !lsp_warming
                    && !lsp_symbols_empty
                    && json_symbols.len() == symbols.len() =>
            {
                let pass = super::overview_uses::count_uses(
                    client,
                    &full_path,
                    &lang,
                    &symbols,
                    super::overview_uses::USES_BUDGET,
                )
                .await;
                super::overview_uses::attach_uses(&mut json_symbols, &pass)
            }
            _ => None,
        };

        // Cap single-file results to prevent large files blowing the context window.
        let total = json_symbols.len();
        let flat_total = flat_symbol_count(&json_symbols);
        let (json_symbols, overflow) = if flat_total > LIST_SYMBOLS_SINGLE_FILE_FLAT_CAP {
            let mut budget = LIST_SYMBOLS_SINGLE_FILE_FLAT_CAP;
            let mut capped: Vec<Value> = Vec::new();
            for sym in json_symbols {
                let cost = 1 + sym["children"].as_array().map(|c| c.len()).unwrap_or(0);
                if cost <= budget {
                    budget -= cost;
                    capped.push(sym);
                } else {
                    break;
                }
            }
            let shown = capped.len();
            let hint = format!(
                "File has {total} top-level symbols ({flat_total} total including children). \
                 {}symbols(name='...', include_body=true) for a specific symbol.",
                top_level_tip(depth)
            );
            let ov = OverflowInfo {
                shown,
                total,
                hint,
                next_offset: None,
                by_file: None,
                by_file_overflow: 0,
            };
            (capped, Some(ov))
        } else {
            let mut file_guard = guard;
            file_guard.max_results = LIST_SYMBOLS_SINGLE_FILE_CAP;
            let hint = format!(
                "File has {total} symbols. {}symbols(name='ClassName/methodName', \
                 include_body=true) for a specific symbol.",
                top_level_tip(depth)
            );
            file_guard.cap_items(json_symbols, &hint)
        };
        if let Some(ov) = overflow {
            let total = ov.total;
            let mut result = json!({ "file": relative_display_path(&full_path, &root), "symbols": json_symbols, "total": total });
            result["overflow"] = OutputGuard::overflow_json(&ov);
            if let Some(note) = &uses_note {
                result["uses_note"] = json!(note);
            }
            if include_docs {
                result["docstrings"] = json!(collect_docstrings(&full_path));
            }
            if lsp_warming {
                result["lsp"] = json!("warming");
                result["hint"] = json!(
                    "Language server is starting; symbols served from tree-sitter. \
                     Re-run shortly for LSP-grade detail."
                );
            }
            return Ok(result);
        }
        // F8: normalize against the resolved (pinned) root — never echo the raw
        // caller input. Sibling branches already do this; the single-file branch
        // leaked `./`-prefixed and absolute paths verbatim.
        let mut result =
            json!({ "file": relative_display_path(&full_path, &root), "symbols": json_symbols });
        if let Some(note) = &uses_note {
            result["uses_note"] = json!(note);
        }
        if include_docs {
            result["docstrings"] = json!(collect_docstrings(&full_path));
        }
        if lsp_warming {
            result["lsp"] = json!("warming");
            result["hint"] = json!(
                "Language server is starting; symbols served from tree-sitter. \
                 Re-run shortly for LSP-grade detail."
            );
        }
        Ok(result)
    } else if full_path.is_dir() {
        let root = ctx
            .agent
            .require_project_root_for(ctx.workspace_override.as_deref())
            .await?;
        let force_symbols = input["force_mode"].as_str() == Some("symbols");
        let ((total_files, subdir_counts), mut unread) = {
            let (root, dir) = (root.clone(), full_path.clone());
            run_blocking_until_dropped(move |stop| {
                let walks = Walks::new(stop);
                let counts = count_files_by_subdir(&root, &dir, &walks);
                (counts, walks.into_unread())
            })
            .await?
        };

        let use_symbol_mode = force_symbols
            || total_files == 0
            || total_files <= LIST_SYMBOLS_RECURSE_SMALL
            || subdir_counts.is_empty();

        if use_symbol_mode {
            let lib_roots =
                resolve_library_roots(&scope, &ctx.agent, ctx.workspace_override.as_deref())
                    .await?;
            // The listing walks again, so what the count could not read is no part of this answer:
            // `scope` may even leave the project out.
            let (dir_files, unread) = {
                let root = root.clone();
                let dir = scope.includes_project().then_some(full_path);
                run_blocking_until_dropped(move |stop| {
                    let walks = Walks::new(stop);
                    let files = overview_files(&root, dir.as_deref(), &lib_roots, &walks);
                    (files, walks.into_unread())
                })
                .await?
            };

            let mut guard = guard;
            guard.max_files = guard.max_files.min(LIST_SYMBOLS_MAX_FILES);
            let (dir_files, file_overflow) =
                guard.cap_files(dir_files, "Narrow with a more specific glob or file path");
            let include_body_explicit = optional_bool_param(&input, "include_body");
            let include_body = include_body_explicit.unwrap_or_else(|| guard.should_include_body());

            let mut result = vec![];
            let mut unread = unread.len();
            // Read once: the loop below asks for a server per file.
            let worktrees = crate::util::path_security::list_git_worktrees(&root);
            for (display_path, abs_path) in &dir_files {
                let Some(lang) = ast::detect_language(abs_path) else {
                    continue;
                };
                if !can_read(abs_path) {
                    unread += 1;
                    continue;
                }
                let language_id = crate::lsp::servers::lsp_language_id(lang);

                let mux_override = ctx
                    .agent
                    .lsp_mux_override(ctx.workspace_override.as_deref(), lang)
                    .await;
                // A file inside a linked worktree needs a server rooted at that worktree.
                let file_root =
                    crate::util::path_security::lsp_root_for_path(&root, abs_path, &worktrees);
                let mut symbols = if let Ok(client) =
                    ctx.lsp.get_or_start(lang, &file_root, mux_override).await
                {
                    let timer = LspTimer::start();
                    let syms = client
                        .document_symbols(abs_path, language_id)
                        .await
                        .unwrap_or_default();
                    if !syms.is_empty() {
                        timer.record(&*ctx.lsp, lang, &file_root).await;
                    }
                    syms
                } else {
                    vec![]
                };

                if symbols.is_empty() {
                    symbols = crate::ast::extract_symbols(abs_path).unwrap_or_default();
                }

                if symbols.is_empty() {
                    continue;
                }

                let source = if include_body {
                    std::fs::read_to_string(abs_path).ok()
                } else {
                    None
                };
                let json_symbols: Vec<Value> = symbols
                    .iter()
                    .map(|s| {
                        symbol_to_json(
                            s,
                            include_body,
                            source.as_deref(),
                            depth.saturating_sub(1),
                            false,
                        )
                    })
                    .collect();
                let mut entry = json!({
                    "file": display_path,
                    "symbols": json_symbols,
                });
                if include_docs {
                    entry["docstrings"] = json!(collect_docstrings(abs_path));
                }
                result.push(entry);
            }
            let mut result_json = json!({ "directory": rel_path, "files": result });
            if let Some(ov) = file_overflow {
                result_json["overflow"] = OutputGuard::overflow_json(&ov);
            }
            warn_of_unread(&mut result_json, unread);
            return Ok(result_json);
        }

        // A glob matches below the project root only, so no scan is offered for a directory outside
        // it, and the call names the resolved directory: `src/../src` as a glob matches nothing.
        let full_tree = full_path
            .strip_prefix(&root)
            .ok()
            .map(|dir| full_tree_call(&display_path(dir)));

        // class_overview mode: 31–80 files, has subdirs
        if total_files <= LIST_SYMBOLS_RECURSE_MEDIUM {
            let directories = subdir_counts.len();
            let (subdirs_json, unread_by_rows) = class_overview_rows(root, subdir_counts).await?;
            // The rows open the files, which the count does not.
            unread.extend(unread_by_rows);
            let scan = full_tree
                .map(|call| format!(", or {call} to scan the full tree"))
                .unwrap_or_default();
            let hint = format!(
                "Found {total_files} files across {} directories — showing top-level classes (AST). \
                 Drill down with symbols(path=\"<subdir>\") for full symbols{scan}.",
                directories
            );
            let mut result = json!({
                "directory": rel_path,
                "mode": "class_overview",
                "subdirectories": subdirs_json,
                "total_files": total_files,
                "hint": hint,
            });
            warn_of_unread(&mut result, unread.len());
            return Ok(result);
        }

        // directory_map mode: > 80 files
        let shown_subdirs: Vec<Value> = subdir_counts
            .iter()
            .take(LIST_SYMBOLS_MAX_SUBDIRS)
            .map(|(path, count)| json!({ "path": path, "file_count": count }))
            .collect();

        let overflow = if subdir_counts.len() > LIST_SYMBOLS_MAX_SUBDIRS {
            Some(json!({
                "shown": LIST_SYMBOLS_MAX_SUBDIRS,
                "total": subdir_counts.len(),
                "hint": format!(
                    "Showing {} of {} directories (largest first).",
                    LIST_SYMBOLS_MAX_SUBDIRS,
                    subdir_counts.len()
                ),
            }))
        } else {
            None
        };

        let scan = full_tree
            .map(|call| format!(" or use {call} to scan the full tree with file cap"))
            .unwrap_or_default();
        let hint = format!(
            "Found {total_files} files across {} directories — too large for symbol overview. \
             Drill down with symbols(path=\"<subdir>\"){scan}.",
            subdir_counts.len()
        );

        let mut result = json!({
            "directory": rel_path,
            "mode": "directory_map",
            "subdirectories": shown_subdirs,
            "total_files": total_files,
            "hint": hint,
        });
        if let Some(ov) = overflow {
            result["overflow"] = ov;
        }
        warn_of_unread(&mut result, unread.len());
        Ok(result)
    } else {
        Err(RecoverableError::with_hint(
            format!(
                "path is neither file nor directory: {}",
                full_path.display()
            ),
            "Verify the path exists with tree.",
        )
        .into())
    }
}

/// `symbols(path=<rel_path>/**/*)`, the call a directory-overview hint offers to scan the whole
/// tree. The symbols tool takes the glob in its named `path` argument, and the call is text a
/// caller copies and runs, so the glob is written as a JSON string literal
/// ([`crate::util::text::json_quote`]) like every other route. The single-quoted positional form
/// this replaces was not a call that parses, and a `'` in the directory's name ended it early.
/// A `*`, `?` or `[` in the name is still a glob character: quoting cannot change that.
/// An empty path means the project root, and `/**/*` would not.
pub(super) fn full_tree_call(rel_path: &str) -> String {
    let rel_path = if rel_path.is_empty() { "." } else { rel_path };
    format!(
        "symbols(path={})",
        crate::util::text::json_quote(&format!("{rel_path}/**/*"))
    )
}

/// Attach each symbol's own docstring (matched by `symbol_name`) as a `docs`
/// field, recursing into children. Surfaces docs per-symbol in overview rather
/// than only as the flat file-level `docstrings` array.
pub(crate) fn attach_docs_from_array(symbols: &mut [Value], docstrings: &[Value]) {
    for sym in symbols.iter_mut() {
        let Some(obj) = sym.as_object_mut() else {
            continue;
        };
        if let Some(name) = obj.get("name").and_then(|v| v.as_str()).map(str::to_string) {
            if let Some(content) = docstrings
                .iter()
                .find(|d| d["symbol_name"].as_str() == Some(name.as_str()))
                .and_then(|d| d["content"].as_str())
            {
                obj.insert("docs".to_string(), json!(content));
            }
        }
        if let Some(children) = obj.get_mut("children").and_then(|c| c.as_array_mut()) {
            attach_docs_from_array(children, docstrings);
        }
    }
}
