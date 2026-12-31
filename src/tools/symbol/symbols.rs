//! `symbols` — symbol navigation by name search and/or file/dir overview.
//!
//! Path-only-no-name → file/dir overview (formerly `list_symbols`).
//! Name search → matching symbols (formerly `find_symbol`).
//! Both → scoped name search.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use crate::ast;
use crate::error::RecoverableError;
use crate::symbol_model::{SymbolInfo, SymbolKind};
use crate::tools::output::{OutputGuard, OutputMode};
use crate::tools::{
    is_regex_like, optional_bool_param, optional_u64_param, OutputForm, Tool, ToolContext,
};
use crate::usage::completeness_cause::Cause;

use super::display::{format_overview_symbols, format_search_symbols};
use super::list_overview::list_overview;
use crate::fs::{
    format_library_path, get_path_param, is_glob, resolve_glob_for, resolve_library_roots,
    GlobFiles, LspTimer,
};
use crate::symbol::query::{
    collect_matching, find_matching_symbol, matches_kind_filter, symbol_name_matches,
    symbol_to_json, validate_symbol_range,
};

pub struct Symbols;

/// When `workspace/symbol` returns a degenerate range, attempt to resolve the
/// correct range by querying `textDocument/documentSymbol` for the symbol's file.
/// Returns the corrected SymbolInfo if found, None otherwise.
pub(super) async fn resolve_range_via_document_symbols(
    sym: &SymbolInfo,
    ctx: &ToolContext,
) -> Option<SymbolInfo> {
    let lang = crate::ast::detect_language(&sym.file)?;
    let language_id = crate::lsp::servers::lsp_language_id(lang);
    let root = ctx
        .agent
        .require_project_root_for(ctx.workspace_override.as_deref())
        .await
        .ok()?;
    let mux_override = ctx
        .agent
        .lsp_mux_override(ctx.workspace_override.as_deref(), lang)
        .await;
    // A symbol inside a linked worktree needs a server rooted at that worktree.
    let root = crate::util::path_security::lsp_root_for(&root, &sym.file);
    let client = ctx.lsp.get_or_start(lang, &root, mux_override).await.ok()?;
    let doc_symbols = client.document_symbols(&sym.file, language_id).await.ok()?;
    find_matching_symbol(&doc_symbols, &sym.name, sym.start_line)
}

// cap-class: RESULT_CAP symbols.find_results — probed
const FIND_SYMBOL_MAX_RESULTS: usize = 50;
// cap-class: RESULT_CAP symbols.by_file — probed
const BY_FILE_CAP: usize = 15;
/// Wall-clock ceiling for one path-restricted search (`symbols` with `path` and `name`), in
/// milliseconds. That branch sends one `documentSymbol` per file and had no bound, so a directory
/// search ran 104.6 s and 61.9 s (usage.db, edproj-backend, 2026-11-03 and 2026-11-07);
/// 13 of 4,259 `symbols` calls in the week to 2026-11-08 took over 10 s. The 20 s default mirrors
/// `grep`'s walk budget and is a candidate, not derived from a measurement of path-search cost: a
/// caller who needs more passes `time_budget_ms`. The clock starts once the first source file has
/// been searched, so a cold server's first answer is not charged to it.
// cap-class: RESULT_CAP symbols.restricted_search_budget — probed
const DEFAULT_RESTRICTED_SEARCH_BUDGET_MS: u64 = 20_000;

#[cfg(test)]
thread_local! {
    /// Test-only override of the budget of the per-file pass in a project-wide search, in
    /// milliseconds. Sound because `#[tokio::test]` polls that search on one thread.
    pub(super) static PER_FILE_PASS_BUDGET_MS: std::cell::Cell<Option<u64>> =
        const { std::cell::Cell::new(None) };
}

/// The budget of the per-file pass in a project-wide search.
fn per_file_pass_budget() -> std::time::Duration {
    #[cfg(test)]
    if let Some(ms) = PER_FILE_PASS_BUDGET_MS.get() {
        return std::time::Duration::from_millis(ms);
    }
    std::time::Duration::from_millis(DEFAULT_RESTRICTED_SEARCH_BUDGET_MS)
}

/// Build a per-file distribution from a list of symbol JSON objects.
/// Returns (entries sorted by count desc, number of files omitted by cap).
pub(super) fn build_by_file(matches: &[Value]) -> (Vec<(String, usize)>, usize) {
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for m in matches {
        if let Some(file) = m["file"].as_str() {
            *counts.entry(file.to_string()).or_default() += 1;
        }
    }
    let mut sorted: Vec<(String, usize)> = counts.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let overflow = sorted.len().saturating_sub(BY_FILE_CAP);
    sorted.truncate(BY_FILE_CAP);
    (sorted, overflow)
}

/// Build the actionable overflow hint for symbols search. Uses the top file from by_file
/// as the concrete example path so the hint is copy-paste ready.
pub(super) fn make_search_symbols_hint(shown: usize, by_file: &[(String, usize)]) -> String {
    let top_file = by_file
        .first()
        .map(|(f, _)| f.as_str())
        .unwrap_or("path/to/file.rs");
    // A real file's path, written as the JSON string literal a caller pastes: a `"` or `\` in the
    // name would otherwise end the literal early or start an escape.
    let top_file = crate::util::text::json_quote(top_file);
    format!(
        "Showing {shown} of total. To narrow down:\n\
         \u{2022} paginate:       add offset={shown}, limit=50\n\
         \u{2022} filter by file: add path={top_file}\n\
         \u{2022} filter by kind: add kind=\"function\" (also: class, struct, interface, type, enum, module, constant)"
    )
}

#[async_trait::async_trait]
impl Tool for Symbols {
    fn name(&self) -> &str {
        "symbols"
    }

    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::read_only_closed()
    }

    fn relevant_guide_topic(&self, result: &Value) -> Option<&str> {
        // Two guides, one slot, chosen by what this result is.
        //
        // On an overflowing result the buffer mechanics matter more than navigation, so
        // `progressive-disclosure` still wins. On a result that fits, that topic is
        // wasted: `call_content` gates it on overflow having actually happened, so
        // returning it there delivers *nothing at all*. `symbol-navigation` was authored
        // and never wired (BL-25), and this is the slot it costs nothing to occupy.
        //
        // `progressive-disclosure` keeps five other triggers (grep, tree, read_file,
        // run_command, search_by_description), so a session still receives it.
        //
        // See `docs/issues/archive/2026-08-16-cap-evicted-guidance-lands-in-guides-nothing-triggers.md`.
        if result.get("overflow").is_some() || result.get("output_id").is_some() {
            Some("progressive-disclosure")
        } else {
            Some("symbol-navigation")
        }
    }

    fn description(&self) -> &str {
        "Symbol navigation. Path only \u{2192} file/dir overview. name \u{2192} search across project. Both \u{2192} scoped search."
    }

    fn long_docs(&self) -> Option<&str> {
        Some(
            "## When to use\n\
             \n\
             - Browse a file/directory \u{2192} pass only `path` (overview mode, formerly `list_symbols`).\n\
             - Know the name \u{2192} pass `name`. The match mode comes from the VALUE: plain text is a substring search, a value containing `/` is an exact name-path lookup.\n\
             - Pinpoint an exactly-named top-level symbol \u{2192} pass `name` plus `exact=true`.\n\
             - Know the concept \u{2192} use `search_by_description` first, then drill into symbols.\n\
             \n\
             ## Key parameters\n\
             \n\
             - `name`: the symbol to find (e.g. `\"handle\"` finds `handle_request`, `handle_error`; `\"MyStruct/my_method\"` is an exact name-path). Exact name matches are listed ahead of substring matches.\n\
             - `exact`: override what `name`'s shape implies. `true` \u{2014} exact lookup on a bare name; `false` \u{2014} substring search on a value that contains `/`.\n\
             - `kind`: filter to `function`, `struct`, `interface`, `enum`, `module`, `constant`, `type`, `class`.\n\
             - `include_body=true`: returns full source of each match. Even without it, a search resolving to exactly ONE symbol auto-shows its code (a leaf's body, or a large container's direct-member shape).\n\
             - `path`: file, directory, or glob. Without a name argument, returns an overview of that path.\n\
             - `depth`: children depth (overview default 1, search default 0).\n\
             - `time_budget_ms`: wall-clock budget of a `path` + `name` search (default 20000). When it is spent the search stops and the response says how many files it covered; narrow `path` or raise it.\n\
             - `include_docs=true`: attach each symbol's own docstring (works in both overview and search modes).\n\
             \n\
             ## Output and pagination\n\
             \n\
             Search mode returns up to 50 results with a `by_file` distribution map.\n\
             Overview mode returns a file-by-file or directory map response.\n\
             Use `detail_level=\"full\"` + `offset`/`limit` to page through large result sets.\n\
             \n\
             ## Gotchas\n\
             \n\
             - Regex patterns are rejected \u{2014} use plain substrings. Use `grep` for text search.\n\
             - LSP must be running for body extraction; tree-sitter fallback gives signatures only.",
        )
    }
    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Symbol to find. Plain text is a substring match, exact names first; a value containing '/' is an exact name-path ('MyStruct/my_method')." },
                "exact": { "type": "boolean", "description": "Override the match mode of `name`: true = exact on a bare name; false = substring on a value with '/'." },
                "path": { "type": "string", "description": "File, directory, or glob. Without a name argument, returns an overview of that path. With a name, a search takes under 0.1 s on a file, under 1 s on a directory, 3 to 5 s with no path (medians); give the narrowest path you know." },
                "kind": {
                    "type": "string",
                    "description": "Filter by kind (interface = Rust traits).",
                    "enum": ["function", "class", "struct", "interface", "type", "enum", "module", "constant"]
                },
                "include_body": { "type": "boolean", "default": false, "description": "Include full source body for each matched symbol." },
                "depth": { "type": "integer", "description": "Children depth (default 0, the top level only; a directory overview 1)." },
                "include_docs": { "type": "boolean", "default": false, "description": "Attach each symbol's own docstring (overview and search modes)." },
                "with_uses": { "type": "boolean", "default": true, "description": "Single-file overview: add `uses`, the number of places that use each top-level symbol (`uses=?`: unknown). false skips the count." },
                "detail_level": { "type": "string", "description": "'full' for bodies (default: compact)" },
                "offset": { "type": "integer", "description": "Pagination offset" },
                "limit": { "type": "integer", "description": "Max results (default 50)" }
            }
        })
    }

    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        // `query`, `symbol` and `name_path` were advertised schema properties
        // until the name surface collapsed to ONE. They remain accepted, but as
        // ALIASES: `call_content` rewrites them via `normalize_params` before
        // `call()` runs, so the only name-ish key `call()` can observe is `name`.
        //
        // `symbol` joining them is what removed the last place where a KEY's
        // identity selected a matching ALGORITHM — the shape fixed for
        // `is_name_path` at `8b396343`. The mode now comes from the VALUE
        // (`/` present) with `exact` as the explicit override; see `call()`.
        //
        // Declaration order is the precedence order when a caller sends several:
        // the first to claim `name` wins and the rest are reported superseded.
        &[("query", "name"), ("symbol", "name"), ("name_path", "name")]
    }

    /// Rarely sent (no call from 2026-12-14 to 2026-12-27), so the schema does not carry them. The
    /// message of a search that ran out of time names `time_budget_ms`.
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["force_mode", "time_budget_ms"]
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        // Path-only-no-name overview path (formerly list_symbols).
        // Dispatch to overview when no name argument was provided. Only ONE
        // name-ish key can reach `call()`: `query`/`symbol`/`name_path` are
        // declared aliases (`param_aliases` above) that `call_content` has
        // already rewritten to `name`.
        let Some(pattern) = input["name"].as_str() else {
            return list_overview(input, ctx).await;
        };

        // The matching MODE comes from the VALUE, never from which key carried
        // it. A name-path is spelled with `/`; anything else is a substring
        // search. `exact` is the explicit override, and it is owed rather than
        // optional — the inference alone makes two inputs unrepresentable, and
        // this parameter covers BOTH directions:
        //
        //   * `exact=true`  — an exact lookup on a bare top-level name
        //                     (`symbols(name="Tool", exact=true)`), which the
        //                     inference would otherwise read as a substring.
        //   * `exact=false` — a substring search for a value that contains `/`
        //                     (a Kotlin backticked name, a path-like symbol),
        //                     which the inference would otherwise read as an
        //                     exact name-path.
        //
        // So there is no input the collapse makes unreachable, and nothing to
        // document as a cost at the refusal site.
        //
        // The superseded form read the mode off key PRESENCE while the pattern
        // came from a separate precedence chain, so a key that LOST that race
        // still flipped the mode: `symbols(query="Tool|Doc", symbol="x")`
        // suppressed the regex refusal and returned 0 matches, and
        // `symbols(name="X", kind="function", name_path="zzz")` silently dropped
        // `kind`. Both were plausible answers, not errors.
        // docs/issues/archive/2026-09-11-the-symbols-no-name-refusal-is-unreachable.md
        let is_name_path =
            optional_bool_param(&input, "exact").unwrap_or_else(|| pattern.contains('/'));
        // A zero `limit` returns nothing, and "0 matches" reads as "no such symbol".
        // Albert's finding A-015.
        crate::tools::refuse_zero_bound(&input, "limit")?;
        let mut guard = OutputGuard::from_input(&input);
        // Search uses a tighter exploring cap than the default 200.
        // Skip the clobber when caller passed an explicit limit — from_input already
        // honors it (max_results = limit), and overwriting here would discard it.
        if matches!(guard.mode, OutputMode::Exploring) && input.get("limit").is_none() {
            guard.max_results = FIND_SYMBOL_MAX_RESULTS;
        }
        // Search-pool ceiling decoupled from output cap: a small user-supplied
        // `limit` must not throttle the search itself, or the `by_file` total
        // and "showing N of M" hint misreport. Floor at FIND_SYMBOL_MAX_RESULTS
        // (50), grow if caller explicitly asked for more.
        let search_pool_cap = guard.max_results.max(FIND_SYMBOL_MAX_RESULTS);

        // Reject regex-like patterns early — symbols(name=...) does substring matching,
        // not regex. Point the LLM to grep instead.
        if !is_name_path && is_regex_like(pattern) {
            let trigger = if pattern.contains('|') {
                "'|'"
            } else if pattern.contains(".*") || pattern.contains(".+") {
                "'.*'"
            } else if pattern.starts_with('^') || pattern.ends_with('$') {
                "'^'/'$'"
            } else {
                "regex syntax"
            };
            return Err(RecoverableError::with_hint(
                format!(
                    "pattern looks like a regex (found {trigger}) — \
                     symbols searches symbol names, not text"
                ),
                "Use grep(pattern=\"...\") for regex text search, \
                 or make separate symbols calls for each symbol name",
            )
            .into());
        }

        // `kind` applies in BOTH modes. It used to be discarded whenever the
        // exact-name-path mode was active, which made a key-presence mode flip a
        // SILENT filter drop; a name-path already pins the symbol, so the filter is
        // redundant there rather than wrong, and applying it removes both the
        // special case and the silent discard.
        let kind_filter: Option<&str> = input["kind"].as_str();
        // An unknown kind matched everything, so the caller got the unfiltered result under
        // their own filter. Refuse it and list what works. Albert's finding A-015.
        if let Some(k) = kind_filter {
            if !crate::symbol::query::KIND_FILTERS.contains(&k) {
                return Err(RecoverableError::with_hint(
                    format!("unrecognized kind '{k}'"),
                    format!(
                        "kind is one of: {}. Omit kind to search every kind.",
                        crate::symbol::query::KIND_FILTERS.join(", ")
                    ),
                )
                .into());
            }
        }

        let include_body_explicit = optional_bool_param(&input, "include_body");
        let include_body = include_body_explicit.unwrap_or_else(|| guard.should_include_body());
        let depth = optional_u64_param(&input, "depth").unwrap_or(0) as usize;
        let scope_raw = input["scope"].as_str();
        let scope = crate::library::scope::Scope::parse(scope_raw).map_err(|raw| {
            RecoverableError::with_hint(
                format!("unrecognized scope '{raw}'"),
                crate::library::scope::SCOPE_ACCEPTED_HINT,
            )
        })?;

        let root = ctx
            .agent
            .require_project_root_for(ctx.workspace_override.as_deref())
            .await?;
        let pattern_lower = pattern.to_lowercase();
        // Build the name predicate once: exact matching for name_path lookups,
        // case-insensitive substring matching for pattern searches.
        // Shared, not borrowed: the project search moves it onto a blocking thread (`NameMatch`).
        let name_ok: NameMatch = if is_name_path {
            let p = pattern.to_owned();
            Arc::new(move |sym: &SymbolInfo| symbol_name_matches(sym, &p))
        } else {
            let p = pattern_lower.clone();
            // Only consult name_path when the pattern itself looks hierarchical
            // (contains '/'). Otherwise plain substring against name_path bleeds
            // into every descendant of any matched container (e.g. "foo" matches
            // every parameter of a function `foo` via name_path "foo/<param>").
            let consult_name_path = p.contains('/');
            Arc::new(move |sym: &SymbolInfo| {
                sym.name.to_lowercase().contains(&p)
                    || (consult_name_path && sym.name_path.to_lowercase().contains(&p))
            })
        };

        // Fill `matches` via the applicable search strategy: a path/glob restricts
        // to per-file document_symbols (A); otherwise project-scope workspace/symbol
        // (B) and any in-scope library roots (C).
        let mut matches = vec![];
        // `None` until the project walk actually runs: the path/glob branch below
        // never builds it, and a default-constructed audit there would report
        // "0 source files accepted" for a perfectly trustworthy zero.
        let mut audit: Option<WalkAudit> = None;
        // Branch A's counterpart to `audit`: the files it could not read symbols from.
        let mut unread_by_lsp: Vec<Unread> = Vec::new();
        // Branch A's counterpart to the walk errors of `audit`.
        let mut unread_by_walk: Option<String> = None;
        // The cut notice of the search, when its wall-clock budget ran out.
        let mut search_cut: Option<String> = None;
        // Whether this search was confined to a path or glob: only then can a zero be a true
        // answer about the path and a wrong guess about where the name lives.
        let mut path_restricted = false;
        let mut library_pool_cut = false;
        if let Some(rel) = get_path_param(&input, false)? {
            path_restricted = true;
            let budget = std::time::Duration::from_millis(
                optional_u64_param(&input, "time_budget_ms")
                    .unwrap_or(DEFAULT_RESTRICTED_SEARCH_BUDGET_MS),
            );
            let outcome = search_files_restricted(
                rel,
                ctx,
                &root,
                name_ok.as_ref(),
                name_prefilter_needle(&pattern_lower),
                include_body,
                depth,
                kind_filter,
                budget,
                &mut matches,
            )
            .await?;
            unread_by_lsp = outcome.unread;
            unread_by_walk = outcome.unread_by_walk;
            search_cut = outcome.cut;
        } else {
            if scope.includes_project() {
                let mut project_audit = WalkAudit::default();
                search_project_symbols(
                    ctx,
                    &root,
                    &pattern_lower,
                    &name_ok,
                    kind_filter,
                    &scope,
                    include_body,
                    depth,
                    search_pool_cap,
                    &mut matches,
                    &mut project_audit,
                )
                .await?;
                audit = Some(project_audit);
            }
            library_pool_cut = search_library_symbols(
                ctx,
                &root,
                &name_ok,
                kind_filter,
                &scope,
                include_body,
                depth,
                search_pool_cap,
                &mut matches,
            )
            .await?;
        }

        let mut result = finalize_search_results(
            matches,
            &guard,
            &root,
            include_body,
            include_body_explicit,
            &input,
            pattern,
            library_pool_cut || audit.as_ref().is_some_and(WalkAudit::count_is_floor),
        );
        // A zero that cannot be trusted has to say so in the RESPONSE, not only in
        // `tracing`. The harm in the originating bug was never the retry — it was an
        // agent concluding "this symbol does not exist" from an answer that actually
        // meant "the walk never saw the file". A search cut by its budget says so with or
        // without matches: a partial result that reads as complete is the same failure.
        if result["total"].as_u64() != Some(0) && audit.as_ref().is_some_and(|a| a.cut) {
            search_cut = Some(PER_FILE_PASS_CUT.to_string());
        }
        let walk_warning = if result["total"].as_u64() == Some(0) {
            audit
                .as_ref()
                .and_then(|a| a.completeness_warning(&root))
                .or(unread_by_walk)
        } else {
            None
        };
        let zero_warning = if result["total"].as_u64() == Some(0) {
            match (&walk_warning, unread_files_warning(&unread_by_lsp, &root)) {
                (Some(walk), Some(files)) => Some(format!("{walk} Also, {files}")),
                (walk, files) => walk.clone().or(files),
            }
        } else {
            None
        };
        // The cause goes to `usage.db` beside the text: the delivered text of this tool is
        // compact, so the recorder cannot read the warning's key. When a zero and a cut search
        // both warn, the zero's cause wins: it is the one a reader can act on.
        let cause = if walk_warning.is_some() {
            Some(Cause::WalkIncomplete)
        } else if zero_warning.is_some() {
            unread_cause(&unread_by_lsp)
        } else if search_cut.is_some() {
            Some(Cause::SearchCut)
        } else {
            None
        };
        if let Some(c) = cause {
            crate::usage::completeness_cause::record(c);
        }
        let warning = match (search_cut, zero_warning) {
            (Some(cut), Some(zero)) => Some(format!("{cut} {zero}")),
            (Some(cut), None) => Some(cut),
            (None, zero) => zero,
        };
        // A zero that is TRUE for the path still reads as "no such symbol". When the files were all
        // read and none holds the name, say where it does live: 75 of 229 bare zeros mined from
        // `usage.db` were followed within 180 s by a call that found the same name elsewhere. It is
        // a pointer, never a completeness warning: nothing here went unread.
        if result["total"].as_u64() == Some(0)
            && path_restricted
            && warning.is_none()
            && scope.includes_project()
        {
            if let Some(found) = found_elsewhere(
                ctx,
                &root,
                &pattern_lower,
                &name_ok,
                kind_filter,
                &scope,
                search_pool_cap,
                FOUND_ELSEWHERE_TIMEOUT,
            )
            .await
            {
                result["found_elsewhere"] = found;
            }
        }
        if let Some(w) = warning {
            result["completeness_warning"] = json!(w);
        }
        Ok(result)
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        // Overview-mode responses use `directory` or `pattern` keys, or have a
        // `files` array. A SINGLE-FILE overview has none of those: it is
        // `{ file, symbols, … }`, and tells itself from a search by carrying no
        // `files_count` — a search always sets it (`finalize_search_results`), and also
        // hoists `file` to the top level when every match shares one, so `file` alone
        // cannot mean "overview". Routed to the search renderer, a single-file overview
        // lost its `lsp: warming` marker: tree-sitter output from a cold language server
        // read as a complete LSP answer.
        // docs/issues/2026-10-17-symbols-overview-of-a-kotlin-file-omits-members-and-top-level-functions.md
        let is_overview = result.get("directory").is_some()
            || result.get("pattern").is_some()
            || result.get("files").is_some()
            || (result.get("file").is_some() && result.get("files_count").is_none());
        if is_overview {
            Some(format_overview_symbols(result))
        } else {
            Some(format_search_symbols(result))
        }
    }

    fn output_form(&self) -> OutputForm {
        OutputForm::Text
    }

    fn json_path_hint(&self, val: &Value) -> String {
        // Point at a body whenever one is present, in either response shape. The
        // compact summary is line-oriented and cannot show a body at any size, so
        // this hint is the only signal in the envelope that `include_body=true` was
        // honored. Checking only the search-mode shape made a directory overview
        // with bodies look identical to one without — a body-less preview read as a
        // body-less result, and this was twice mistaken for the flag being dropped.
        let search_body = val["symbols"]
            .as_array()
            .and_then(|a| a.first())
            .map(|s| s["body"].is_string())
            .unwrap_or(false);
        if search_body {
            return "$.symbols[0].body".to_string();
        }
        if let Some(files) = val["files"].as_array() {
            // Overview mode nests one level deeper, and an early file may legitimately
            // have no symbols at all, so scan rather than checking only the first.
            let with_body = files.iter().position(|f| {
                f["symbols"]
                    .as_array()
                    .and_then(|a| a.first())
                    .map(|s| s["body"].is_string())
                    .unwrap_or(false)
            });
            if let Some(i) = with_body {
                return format!("$.files[{i}].symbols[0].body");
            }
            return "$.files".to_string();
        }
        if val["symbols"].is_array() {
            return "$.symbols".to_string();
        }
        if val["subdirectories"].is_array() {
            return "$.subdirectories".to_string();
        }
        "$".to_string()
    }
}

/// A file the language server gave no symbols for, with the reason.
struct Unread {
    path: PathBuf,
    reason: String,
    /// No server is configured for the file's language, so waiting cannot change the answer. A
    /// start failure or a null answer may clear on a later call; this cannot.
    permanent: bool,
}

/// What a path-restricted search did not cover: the files the language server gave no symbols
/// for, each with the reason, the entries that the walk of a directory could not read, and the
/// notice of a search cut by its wall-clock budget.
struct RestrictedSearch {
    unread: Vec<Unread>,
    /// The warning for a zero when a part of the directory could not be read.
    unread_by_walk: Option<String>,
    /// `Some` once the budget ran out: names how many files were searched and that a missing
    /// match proves nothing about the rest.
    cut: Option<String>,
}

/// Restricted search (branch A of `Symbols::call`): a `path`/glob was supplied,
/// so run `textDocument/documentSymbol` per file and collect the matches. A file
/// whose text lacks `name_needle` is not sent to the server.
///
/// Returns what it could NOT read: files, each with the reason, and entries of the
/// directory walk. A file the language server did not answer for is not a file
/// without the symbol, so without this list a cold server's
/// non-answer reached the caller as a bare `0 matches` indistinguishable from a
/// real absence (`docs/issues/archive/2026-07-18-symbols-overview-include-body-ignored-and-search-flake.md`,
/// Bug B).
#[allow(clippy::too_many_arguments)]
async fn search_files_restricted(
    rel: &str,
    ctx: &ToolContext,
    root: &std::path::Path,
    name_ok: &(dyn Fn(&SymbolInfo) -> bool + Send + Sync),
    name_needle: Option<&str>,
    include_body: bool,
    depth: usize,
    kind_filter: Option<&str>,
    budget: std::time::Duration,
    matches: &mut Vec<Value>,
) -> anyhow::Result<RestrictedSearch> {
    // Restricted search: per-file textDocument/documentSymbol
    let GlobFiles {
        files,
        base: walked,
        unread: errors,
    } = if is_glob(rel) {
        resolve_glob_for(&ctx.agent, ctx.workspace_override.as_deref(), rel).await?
    } else {
        // The same resolution as the overview mode: a path that does not exist is refused here,
        // with what sits next to it, instead of reaching `documentSymbol` on a file that was never
        // there and coming back as a `0 matches` that advises a retry.
        let full =
            crate::fs::resolve_read_path_for(&ctx.agent, ctx.workspace_override.as_deref(), rel)
                .await?;
        if full.is_dir() {
            let dir = full.clone();
            let (files, errors) = run_blocking_until_dropped(move |stop| {
                let walk = walk_source_files(&full, stop);
                // Sorted, so a search cut by its budget covers the same files each time.
                (files_needing_fallback(&walk.files), walk.errors)
            })
            .await?;
            GlobFiles {
                files,
                base: dir,
                unread: errors,
            }
        } else {
            GlobFiles {
                files: vec![full.clone()],
                base: full,
                unread: 0,
            }
        }
    };
    // Only for read errors: a directory with no source file is a true zero for its path.
    let unread_by_walk = if errors > 0 {
        let audit = WalkAudit {
            errors,
            // A glob also matches files that are not source.
            accepted: files
                .iter()
                .filter(|f| ast::detect_language(f).is_some())
                .count(),
            ..Default::default()
        };
        audit.completeness_warning(&walked)
    } else {
        None
    };

    let search = search_files(
        &files,
        ctx,
        root,
        name_ok,
        name_needle,
        include_body,
        depth,
        kind_filter,
        budget,
        matches,
    )
    .await;
    Ok(RestrictedSearch {
        unread_by_walk,
        ..search
    })
}

/// The per-file half of a search: ask `textDocument/documentSymbol` for each of `files` and
/// collect the matches, skipping a file whose text lacks `name_needle`. Returns the files whose
/// symbols could not be read and the notice of a search cut by `budget`. The path-restricted
/// branch calls it on the files under its path; the project-wide branch calls it on the files of
/// a language that `workspace/symbol` did not cover and tree-sitter cannot extract.
#[allow(clippy::too_many_arguments)]
async fn search_files(
    files: &[PathBuf],
    ctx: &ToolContext,
    root: &std::path::Path,
    name_ok: &(dyn Fn(&SymbolInfo) -> bool + Send + Sync),
    name_needle: Option<&str>,
    include_body: bool,
    depth: usize,
    kind_filter: Option<&str>,
    budget: std::time::Duration,
    matches: &mut Vec<Value>,
) -> RestrictedSearch {
    let mut unread = Vec::new();
    // The budget's clock starts once the FIRST source file has been searched, so a cold server's
    // first answer (a Gradle import can take a minute) is never charged to it, and a budget of 0
    // searches exactly one file.
    let mut searched = 0usize;
    // Files ruled out by their text: they count as searched in the cut notice, but they never
    // start the clock, which waits for the first file the server is asked about.
    let mut ruled_out = 0usize;
    let mut clock: Option<std::time::Instant> = None;
    let mut cut: Option<String> = None;
    // A language whose server failed to start is not asked again inside this call: this loop runs
    // once per file, so every retry was a full failed start (about 1.8 s for Kotlin). The rest of
    // that language's files are still listed as unread, with the same reason.
    let mut failed_start: std::collections::HashMap<&'static str, (String, bool)> =
        std::collections::HashMap::new();
    // Read once: the loop below asks for a server per file.
    let worktrees = crate::util::path_security::list_git_worktrees(root);
    for file_path in files {
        let Some(lang) = ast::detect_language(file_path) else {
            continue;
        };
        // A file whose text lacks the searched name cannot hold a match (`name_prefilter_needle`),
        // so the server is not asked for it; the project-wide branch skips it the same way. A file
        // that cannot be read as text goes to the server as before. The read is awaited: a run of
        // files ruled out here has no other `.await`, so a caller's timeout could not stop it.
        let text = match name_needle {
            Some(n) => match tokio::fs::read_to_string(file_path).await {
                Ok(text) if !text.to_lowercase().contains(n) => {
                    ruled_out += 1;
                    continue;
                }
                read => read.ok(),
            },
            None => None,
        };
        if searched > 0 {
            let started = *clock.get_or_insert_with(std::time::Instant::now);
            if started.elapsed() >= budget {
                let total = files
                    .iter()
                    .filter(|f| ast::detect_language(f).is_some())
                    .count();
                let done = searched + ruled_out;
                cut = Some(format!(
                    "search cut: the {} ms wall-clock budget ran out after {done} of {total} \
                     source files; the remaining {} were not searched. Results cover only the part \
                     already searched; a missing match proves nothing about the rest. Narrow \
                     `path` or raise `time_budget_ms`.",
                    budget.as_millis(),
                    total - done,
                ));
                break;
            }
        }
        searched += 1;
        if let Some((reason, permanent)) = failed_start.get(lang) {
            unread.push(Unread {
                path: file_path.clone(),
                reason: reason.clone(),
                permanent: *permanent,
            });
            continue;
        }
        let language_id = crate::lsp::servers::lsp_language_id(lang);
        let mux_override = ctx
            .agent
            .lsp_mux_override(ctx.workspace_override.as_deref(), lang)
            .await;
        // A file inside a linked worktree needs a server rooted at that worktree.
        let file_root = crate::util::path_security::lsp_root_for_path(root, file_path, &worktrees);
        let client = match ctx.lsp.get_or_start(lang, &file_root, mux_override).await {
            Ok(client) => client,
            Err(e) => {
                let reason = format!("{e:#}");
                let permanent = e
                    .downcast_ref::<crate::lsp::manager::NoServerConfigured>()
                    .is_some();
                failed_start.insert(lang, (reason.clone(), permanent));
                unread.push(Unread {
                    path: file_path.clone(),
                    reason,
                    permanent,
                });
                continue;
            }
        };
        let timer = LspTimer::start();
        let symbols = match client.document_symbols(file_path, language_id).await {
            Ok(symbols) => symbols,
            Err(e) => {
                unread.push(Unread {
                    path: file_path.clone(),
                    reason: format!("{e:#}"),
                    permanent: false,
                });
                continue;
            }
        };
        timer.record(&*ctx.lsp, lang, &file_root).await;
        let source = if include_body {
            text.or_else(|| std::fs::read_to_string(file_path).ok())
        } else {
            None
        };
        collect_matching(
            &symbols,
            name_ok,
            include_body,
            source.as_deref(),
            depth,
            true,
            matches,
            kind_filter,
        );
    }
    RestrictedSearch {
        unread,
        unread_by_walk: None,
        cut,
    }
}

/// How long the best-effort "where does the name live" search may run after a path-restricted
/// zero. A cold server or a large tree must not turn a quick zero into a slow one.
// cap-class: NOT_A_CAP — bound on a best-effort pointer's time; running out only drops the pointer, never an answer
const FOUND_ELSEWHERE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Where the name lives, for a zero under a path: a project-wide search with the same predicate,
/// bounded by `limit` ([`FOUND_ELSEWHERE_TIMEOUT`]). `None` when nothing matches, when the search
/// fails, or when it runs out of time: the pointer is a courtesy and a failure leaves the bare zero
/// as it was. The timeout drops the search, which stops its blocking phases too
/// ([`run_blocking_until_dropped`]).
#[allow(clippy::too_many_arguments)]
async fn found_elsewhere(
    ctx: &ToolContext,
    root: &std::path::Path,
    pattern_lower: &str,
    name_ok: &NameMatch,
    kind_filter: Option<&str>,
    scope: &crate::library::scope::Scope,
    search_pool_cap: usize,
    limit: std::time::Duration,
) -> Option<Value> {
    let mut matches: Vec<Value> = Vec::new();
    let mut audit = WalkAudit::default();
    let search = search_project_symbols(
        ctx,
        root,
        pattern_lower,
        name_ok,
        kind_filter,
        scope,
        false,
        0,
        search_pool_cap,
        &mut matches,
        &mut audit,
    );
    tokio::time::timeout(limit, search).await.ok()?.ok()?;
    if matches.is_empty() {
        return None;
    }
    let (files, omitted) = build_by_file(&matches);
    Some(json!({
        "files": files
            .iter()
            .map(|(file, count)| json!({ "file": file, "count": count }))
            .collect::<Vec<_>>(),
        "files_omitted": omitted,
        "total_is_lower_bound": audit.count_is_floor(),
    }))
}

/// The cause of an unread-files warning, for `usage.db`. Mirrors the advice in
/// [`unread_files_warning`]: a retry may help when any file failed for a reason that can clear,
/// so one such file makes the cause `ServerFailed`; only an all-permanent set is `NoServer`.
fn unread_cause(unread: &[Unread]) -> Option<Cause> {
    if unread.is_empty() {
        None
    } else if unread.iter().all(|u| u.permanent) {
        Some(Cause::NoServer)
    } else {
        Some(Cause::ServerFailed)
    }
}

/// The warning a zero from branch A carries when some files went unread. `None`
/// when every file was answered: an answered, empty lookup is a real absence, and
/// warning on it would train the reader to skip the warning that matters.
fn unread_files_warning(unread: &[Unread], root: &std::path::Path) -> Option<String> {
    // Show a file a retry can still help with, when there is one: it is the actionable one.
    let shown_entry = unread.iter().find(|u| !u.permanent).or(unread.first())?;
    let shown = shown_entry
        .path
        .strip_prefix(root)
        .unwrap_or(&shown_entry.path)
        .display();
    let more = match unread.len() - 1 {
        0 => String::new(),
        n => format!(" (and {n} more file{})", if n == 1 { "" } else { "s" }),
    };
    let reason = &shown_entry.reason;
    // A retry helps only when some file failed for a reason that can clear.
    let advice = if unread.iter().all(|u| u.permanent) {
        "No language server reads these files: use grep to search their text, or read_file to \
         read them."
    } else {
        "Retry shortly, or read the file directly."
    };
    Some(format!(
        "the language server gave no symbols for {shown}{more}: {reason} — so this 0 is not \
         evidence the symbol is absent. {advice}"
    ))
}

/// What the project walk could not see.
///
/// A `symbols` search that returns zero is indistinguishable from "the symbol does
/// not exist" unless the walk reports how much of the tree it actually read. Both
/// search paths depend on this one walk — LSP results are filtered through
/// `accepted_files` by the `in_walk` predicate, and the tree-sitter fallback
/// re-walks the same root — so a partial walk silently zeroes both at once. That is
/// the shape of the flake in
/// `docs/issues/archive/2026-07-18-symbols-overview-include-body-ignored-and-search-flake.md`:
/// observed inside a parallel batch, recovered on a solo retry.
#[derive(Default)]
struct WalkAudit {
    /// Directory entries the walk could not read. `ignore::Walk` yields
    /// `Result<DirEntry, _>`, and the `.flatten()` this replaced dropped every
    /// error, so an fd-exhausted or permission-denied walk was indistinguishable
    /// from a complete one.
    errors: usize,
    /// Source files the walk accepted. Zero here is the strongest signal available
    /// that `root` is not the tree the caller meant.
    accepted: usize,
    /// Files of a language that `workspace/symbol` did not cover and tree-sitter cannot extract,
    /// whose language server gave no `documentSymbol` answer.
    unread_by_lsp: usize,
    /// The per-file pass over those languages ran out of its time budget.
    cut: bool,
    /// The tree-sitter pass stopped at the pool cap with files left, so the count of the matches
    /// is a floor. It says nothing about a zero.
    pool_cut: bool,
}

/// The notice of a project-wide search with matches whose per-file pass was cut
/// ([`WalkAudit::cut`]). A zero gets [`WalkAudit::completeness_warning`] instead.
const PER_FILE_PASS_CUT: &str =
    "the per-file pass over the languages that `workspace/symbol` does \
     not cover ran out of its time budget, so there can be more matches in files of those \
     languages. Search them with a `path`.";

impl WalkAudit {
    /// Whether the search left files unread, so that the count of its matches is a floor.
    fn count_is_floor(&self) -> bool {
        self.pool_cut || self.cut
    }

    /// The warning to attach to a zero-match search, or `None` when the zero is
    /// trustworthy.
    ///
    /// The `None` is the load-bearing half. A clean walk over a populated tree
    /// makes "no such symbol" a real answer, and warning on every zero would train
    /// the reader to ignore the warning in the case that matters.
    fn completeness_warning(&self, root: &std::path::Path) -> Option<String> {
        if self.errors > 0 {
            return Some(format!(
                "the directory walk under {} could not read {} entr{}, and found {} source \
                 file(s) — this zero may be a false negative rather than an absent symbol. \
                 Re-run; if it persists, check for file-descriptor exhaustion (many concurrent \
                 searches) or unreadable directories.",
                root.display(),
                self.errors,
                if self.errors == 1 { "y" } else { "ies" },
                self.accepted,
            ));
        }
        if self.accepted == 0 {
            return Some(format!(
                "the walk under {} accepted 0 source files, so both the LSP filter and the \
                 tree-sitter fallback had nothing to search — this zero says nothing about the \
                 symbol. Confirm the active project with workspace(action=\"status\").",
                root.display(),
            ));
        }
        if self.unread_by_lsp > 0 || self.cut {
            return Some(format!(
                "{} source file(s) of a language that `workspace/symbol` does not cover gave no \
                 symbols, because their language server did not answer{} — this zero may be a \
                 false negative for those files. Search them with a `path` to see each reason.",
                self.unread_by_lsp,
                if self.cut {
                    ", and the per-file pass ran out of its time budget"
                } else {
                    ""
                },
            ));
        }
        None
    }
}

/// Map one language's `workspace/symbol` attempt onto whether that language is COVERED.
///
/// `None` means the server did not answer — failed to start, errored, or blew the budget
/// — so every file of that language needs the tree-sitter pass. `Some` means the server
/// answered, and an empty vec inside it is a REAL ANSWER: indexed fine, no match for this
/// pattern.
///
/// Extracted from the spawn block for one reason: the collapse is three inputs into two
/// outputs, and that is a per-site claim about a mapping rather than something to reason
/// about. The arm that must not move is `Ok(Ok(vec![]))`. Map a genuine empty answer to
/// `None` and every query with no hit in some language tree-sitters that whole language —
/// the cost failure that disqualified the per-file union in this bug's § Fix, arriving one
/// axis over.
///
/// What this replaced was `Ok(r) => r, Err(_) => Ok(Vec::new())`: a timeout rendered as a
/// successful empty answer, byte-identical to the legitimate one. The distinction was
/// destroyed at the point it was created, so no care downstream could recover it — which
/// is why the fix has to be here and not in the caller.
fn lang_outcome(
    attempt: Result<
        anyhow::Result<Vec<crate::symbol_model::SymbolInfo>>,
        tokio::time::error::Elapsed,
    >,
    lang: &str,
    budget: std::time::Duration,
) -> Option<Vec<crate::symbol_model::SymbolInfo>> {
    match attempt {
        Ok(Ok(symbols)) => Some(symbols),
        Ok(Err(e)) => {
            tracing::warn!(
                language = lang,
                error = %e,
                "workspace/symbol failed; this language falls back to tree-sitter"
            );
            None
        }
        Err(_) => {
            tracing::warn!(
                language = lang,
                budget_ms = budget.as_millis() as u64,
                "workspace/symbol per-language budget exceeded; \
                 falling back to tree-sitter for this language"
            );
            None
        }
    }
}

/// All accepted files, sorted for deterministic fallback order.
///
/// Used to be a coverage decision — which files the LSP does not build
/// (`nested_roots`) or never answered for at all (`uncovered_langs`) — but that
/// judged an LSP-covered file exempt from the tree-sitter pass even when the LSP's
/// own answer for THIS query silently omitted a real match inside it. Measured:
/// `frontmatter.rs` sits in the LSP's own workspace and rust-analyzer answers
/// `workspace/symbol("parse")` with no error, yet the file's own `parse()` function
/// is absent from that answer while its other symbols are not
/// (docs/issues/2026-09-12-the-tree-sitter-fallback-is-all-or-nothing-so-a-warm-lsp-returns-fewer-symbols.md).
/// No structural signal predicts which query will trigger that, so coverage can no
/// longer be decided per file — every accepted file is a candidate, and
/// `merge_deduped` is what keeps a file the LSP already answered correctly from
/// producing a duplicate.
///
/// **Sorted, and that is not cosmetic.** The caller stops at `search_pool_cap`, so
/// iteration order decides which matches survive truncation, and `accepted` is a
/// `HashSet` whose order varies between runs. Returning it unsorted would make a
/// capped search answer the same query differently each time.
fn files_needing_fallback(accepted: &std::collections::HashSet<PathBuf>) -> Vec<PathBuf> {
    let mut gap: Vec<PathBuf> = accepted.iter().cloned().collect();
    gap.sort();
    gap
}

/// The (file, symbol name-path, start_line) triple that identifies a pushed match
/// for dedup purposes. `None` when a required field is missing or the wrong JSON
/// type — deliberately permissive at the call site (an unkeyable match is pushed
/// rather than silently dropped, since losing a real result is worse than an
/// occasional duplicate).
fn dedup_key(v: &Value) -> Option<(String, String, i64)> {
    Some((
        v.get("file")?.as_str()?.to_string(),
        v.get("symbol")?.as_str()?.to_string(),
        v.get("start_line")?.as_i64()?,
    ))
}

/// Append tree-sitter's `candidates` to `out`, dropping any whose `dedup_key`
/// already appears in `pushed_keys` — set by the LSP loop for its own pushes, and
/// grown here so a second candidate file cannot duplicate the first's. A candidate
/// with no extractable key is pushed unconditionally: see `dedup_key`.
fn merge_deduped(
    candidates: Vec<Value>,
    pushed_keys: &mut std::collections::HashSet<(String, String, i64)>,
    out: &mut Vec<Value>,
) {
    for v in candidates {
        let should_push = match dedup_key(&v) {
            Some(k) => pushed_keys.insert(k),
            None => true,
        };
        if should_push {
            out.push(v);
        }
    }
}

/// How long a language's `workspace/symbol` leg waits once it has been seen to time out.
///
/// The tree-sitter pass covers every accepted file whatever the LSP does, so the LSP leg
/// only ever ADDS matches the tree-sitter pass could not name. A server that blew the full
/// `PER_LANG_BUDGET` a minute ago is not worth another 8 s: the usage.db shows 214 of 222
/// project-wide `symbols(name)` calls waiting the whole budget, and all 33 logged
/// `workspace/symbol` answers on this repo were `[]`.
// cap-class: RESULT_CAP symbols.short_lang_budget — probed
const SHORT_LANG_BUDGET: std::time::Duration = std::time::Duration::from_millis(1500);

/// How long after a full-budget timeout the short budget applies, before one full-budget
/// call probes the server again.
const LANG_TIMEOUT_MEMORY: std::time::Duration = std::time::Duration::from_secs(300);

/// How long a language whose server failed to START is left alone by the project-wide leg.
///
/// The LSP circuit-breaker opens only after 5 failures inside 60 s, so a start that fails
/// every minute or so never trips it: kotlin and java (fixture-only on this repo) failed
/// 10 and 74 times in a week, each failure costing a start attempt on every project-wide
/// call. The tree-sitter pass covers the language's files meanwhile, so skipping the LSP
/// leg loses only matches the tree-sitter pass could not name.
// cap-class: NOT_A_CAP — a retry cooldown after a failed server start; the skipped language is still searched by the tree-sitter pass
const LANG_START_FAILURE_COOLDOWN: std::time::Duration = std::time::Duration::from_secs(600);

/// Per (language, workspace root) memory of the last time `workspace/symbol` used up the
/// FULL budget, and of the last time the server failed to start. Pure over an injected
/// `now` so the policy is testable without a clock.
#[derive(Default)]
struct LspLegHealth {
    last_full_timeout: std::collections::HashMap<String, std::time::Instant>,
    last_start_failure: std::collections::HashMap<String, std::time::Instant>,
}

impl LspLegHealth {
    /// The budget the next call for `key` should use: short inside the memory window,
    /// `full` otherwise.
    fn budget(
        &self,
        key: &str,
        now: std::time::Instant,
        full: std::time::Duration,
    ) -> std::time::Duration {
        match self.last_full_timeout.get(key) {
            Some(at) if now.saturating_duration_since(*at) < LANG_TIMEOUT_MEMORY => {
                SHORT_LANG_BUDGET.min(full)
            }
            _ => full,
        }
    }

    /// A timeout counts only when it used the FULL budget. A short-budget timeout must not
    /// refresh the window, or a server that needs 3 s would be starved of its full budget
    /// forever and the LSP leg would never contribute again.
    fn note_timeout(&mut self, key: &str, used_full_budget: bool, now: std::time::Instant) {
        if used_full_budget {
            self.last_full_timeout.insert(key.to_owned(), now);
        }
    }

    /// An answer, even an empty one, proves the server is serving: forget the timeout and
    /// any start failure.
    fn note_answer(&mut self, key: &str) {
        self.last_full_timeout.remove(key);
        self.last_start_failure.remove(key);
    }

    /// The server for `key` failed to start. A failure inside the cooldown does not
    /// refresh it, so the window is measured from the failure that opened it.
    fn note_start_failure(&mut self, key: &str, now: std::time::Instant) {
        if !self.in_start_cooldown(key, now) {
            self.last_start_failure.insert(key.to_owned(), now);
        }
    }

    /// True while `key` must not be started again by the project-wide leg.
    fn in_start_cooldown(&self, key: &str, now: std::time::Instant) -> bool {
        self.last_start_failure
            .get(key)
            .is_some_and(|at| now.saturating_duration_since(*at) < LANG_START_FAILURE_COOLDOWN)
    }
}

static LSP_LEG_HEALTH: std::sync::LazyLock<std::sync::Mutex<LspLegHealth>> =
    std::sync::LazyLock::new(Default::default);

fn leg_key(lang: &str, root: &std::path::Path) -> String {
    format!("{lang}\0{}", root.display())
}

/// The text a symbol's name must be found in, for a file to be worth parsing.
///
/// Every tree-sitter extractor takes a symbol's name from the source text (the one
/// synthesized name, Kotlin's `Companion`, always comes with the literal `companion`
/// keyword), so a file whose lowercased text lacks the last segment of the lowercased
/// pattern cannot hold a match. Only a segment of identifier characters and hyphens qualifies:
/// a pattern with spaces or other punctuation (`impl Foo for Bar`) can match a name the text
/// spells differently, so it gets no prefilter and parses every file as before. A hyphen is
/// literal in the names that hold one (a CSS selector `.card-grid`, an HTML `div#card-project`),
/// and no extractor makes a name with one.
///
/// The path-restricted branch applies the same test before it asks a language server for a file's
/// symbols. There the names come from the server, not from a tree-sitter extractor; that they hold
/// the last identifier segment in the text is assumed from the same reasoning (rust-analyzer's
/// `impl Trait for Type` holds both names), not checked server by server.
fn name_prefilter_needle(pattern_lower: &str) -> Option<&str> {
    let last = pattern_lower.rsplit('/').next().unwrap_or("");
    let identifier_shaped = !last.is_empty()
        && last
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-');
    identifier_shaped.then_some(last)
}

/// Whether a path (relative to the project root) lies under a `tests/fixtures` directory, at any
/// depth. The same rule as the language detection of onboarding: a fixture does not make its
/// language a language of the project.
fn in_tests_fixtures(rel: &std::path::Path) -> bool {
    let parts: Vec<_> = rel.components().collect();
    parts.windows(2).any(|w| {
        w[0].as_os_str() == std::ffi::OsStr::new("tests")
            && w[1].as_os_str() == std::ffi::OsStr::new("fixtures")
    })
}

// Here and not at the top: `tests/result_caps.rs` pins a line number above this one.
use crate::tools::blocking::{next_entry, run_blocking_until_dropped};

/// The name predicate of a search, shared so a blocking phase can own it.
type NameMatch = Arc<dyn Fn(&SymbolInfo) -> bool + Send + Sync>;

/// `file` as a walk of `root` spells it, `None` when it is not under `root`. On Windows the
/// canonical root is `\\?\C:\…` while a language server's `file://` path is `C:\…`: unequal, so no
/// match of a server was under the root, and one would not be a duplicate of the parser's.
fn as_walked(file: &std::path::Path, root: &std::path::Path) -> Option<PathBuf> {
    use crate::util::fs::strip_verbatim;
    let file = strip_verbatim(file);
    let below = file.strip_prefix(strip_verbatim(root)).ok()?;
    Some(root.join(below))
}

/// What a source walk found.
#[derive(Default)]
struct SourceWalk {
    /// The source files that the walk accepted.
    files: std::collections::HashSet<PathBuf>,
    languages: std::collections::HashSet<&'static str>,
    /// The languages with a file outside `tests/fixtures`: see `in_tests_fixtures`.
    own_languages: std::collections::HashSet<&'static str>,
    /// Walk entries that could not be read.
    errors: usize,
}

/// Walk `root` for source files, until its end or until `stop` is cancelled ([`next_entry`]).
fn walk_source_files(root: &std::path::Path, stop: &CancellationToken) -> SourceWalk {
    let mut walk = SourceWalk::default();
    let mut walker = ignore::WalkBuilder::new(root)
        .hidden(true)
        .git_ignore(true)
        .build();
    while let Some(entry) = next_entry(&mut walker, stop) {
        // Counted, not dropped. For the project search, `.flatten()` here made a partial walk look
        // identical to a complete one, and every LSP match is gated on
        // the accepted files, so a truncated walk zeroes the whole search.
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                walk.errors += 1;
                tracing::warn!(error = %e, "symbols: walk entry unreadable");
                continue;
            }
        };
        if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            let path = entry.into_path();
            if let Some(lang) = ast::detect_language(&path) {
                walk.languages.insert(lang);
                if !in_tests_fixtures(path.strip_prefix(root).unwrap_or(&path)) {
                    walk.own_languages.insert(lang);
                }
                walk.files.insert(path);
            }
        }
    }
    walk
}

/// The tree-sitter pass of a project search, over every accepted file.
struct TreeSitterPass {
    /// Sorted (`files_needing_fallback`): the pool cap makes the order decide what survives.
    files: Vec<PathBuf>,
    /// `name_prefilter_needle` of the pattern.
    needle: Option<String>,
    name_ok: NameMatch,
    kind_filter: Option<String>,
    include_body: bool,
    depth: usize,
    search_pool_cap: usize,
}

impl TreeSitterPass {
    /// Add to `matches` what the files hold and `pushed_keys` does not name yet. It stops at the
    /// next file once `stop` is cancelled; the parse of one file is not interrupted.
    /// `true` when the pool cap left files unread.
    fn run(
        &self,
        pushed_keys: &mut std::collections::HashSet<(String, String, i64)>,
        matches: &mut Vec<Value>,
        stop: &CancellationToken,
    ) -> bool {
        for (i, path) in self.files.iter().enumerate() {
            if stop.is_cancelled() {
                break;
            }
            let Ok(text) = std::fs::read_to_string(path) else {
                continue;
            };
            if self
                .needle
                .as_deref()
                .is_some_and(|n| !text.to_lowercase().contains(n))
            {
                continue;
            }
            if let Ok(symbols) = crate::ast::extract_symbols_from_text(&text, path) {
                let source = self.include_body.then_some(text.as_str());
                let mut candidates = Vec::new();
                collect_matching(
                    &symbols,
                    self.name_ok.as_ref(),
                    self.include_body,
                    source,
                    self.depth,
                    true,
                    &mut candidates,
                    self.kind_filter.as_deref(),
                );
                merge_deduped(candidates, pushed_keys, matches);
            }
            // Early cap to avoid scanning entire huge projects.
            // Uses the decoupled search-pool ceiling, not guard.max_results,
            // so a small user-supplied limit doesn't shrink the pool.
            if matches.len() > self.search_pool_cap {
                return i + 1 < self.files.len();
            }
        }
        false
    }
}

/// Project-scope search (branch B of `Symbols::call`): one `workspace/symbol`
/// request per language (per-language timeout), then a tree-sitter pass over every
/// accepted file that merges in anything the LSP's own answer omitted.
///
/// It has no time limit of its own. The walk and the tree-sitter pass run on a blocking thread
/// ([`run_blocking_until_dropped`]), so a caller bounds the whole search by dropping it.
#[allow(clippy::too_many_arguments)]
async fn search_project_symbols(
    ctx: &ToolContext,
    root: &std::path::Path,
    pattern_lower: &str,
    name_ok: &NameMatch,
    kind_filter: Option<&str>,
    scope: &crate::library::scope::Scope,
    include_body: bool,
    depth: usize,
    search_pool_cap: usize,
    matches: &mut Vec<Value>,
    audit: &mut WalkAudit,
) -> anyhow::Result<()> {
    // Fast path: workspace/symbol — one LSP request per language instead of
    // one textDocument/documentSymbol request per file.
    let SourceWalk {
        files: accepted_files,
        languages,
        own_languages,
        errors,
    } = {
        let root = root.to_path_buf();
        run_blocking_until_dropped(move |stop| walk_source_files(&root, stop)).await?
    };
    audit.errors += errors;
    audit.accepted = accepted_files.len();

    // Concurrently start/query all LSP servers so different languages
    // (e.g. Kotlin JVM startup) don't block each other.
    //
    // Per-language hard timeout: a pathological LSP state (silent
    // workspace/symbol on a still-indexing server, init retry loop
    // on a server that keeps crashing) must not hang the whole
    // tool call past the MCP 60 s ceiling. On timeout we yield an
    // empty result for that language; the tree-sitter pass below covers every
    // accepted file regardless, so a language whose server never answers is
    // covered the same way as one that answers but omits a match.
    // cap-class: RESULT_CAP symbols.per_lang_budget — probed
    const PER_LANG_BUDGET: std::time::Duration = std::time::Duration::from_secs(8);
    // (file, symbol name-path, start_line) keys already pushed to `matches`. Grown by
    // the LSP loop below and consulted by `merge_deduped` so the tree-sitter pass
    // that follows cannot duplicate a symbol the LSP already found.
    let mut pushed_keys = std::collections::HashSet::<(String, String, i64)>::new();
    let mut join_set = tokio::task::JoinSet::new();
    // The languages whose `workspace/symbol` answered; see the per-file pass below.
    let mut answered = std::collections::HashSet::<&str>::new();
    for lang in languages {
        // A language found only under `tests/fixtures` is not a language of the project: its
        // server costs a start and a wait per search for files that tree-sitter reads anyway.
        // A project made only of fixtures keeps every leg. A language that tree-sitter cannot
        // extract keeps its leg too, because nothing else would read its files.
        if !own_languages.is_empty()
            && !own_languages.contains(lang)
            && crate::ast::parser::supports_symbol_extraction(lang)
        {
            tracing::debug!(
                language = lang,
                "workspace/symbol skipped: the language is found only under tests/fixtures; \
                 tree-sitter reads its files"
            );
            continue;
        }
        let lsp = ctx.lsp.clone();
        let root = root.to_path_buf();
        let pattern = pattern_lower.to_owned();
        let key = leg_key(lang, &root);
        // A server that failed to start recently is not started again by every
        // project-wide call: the tree-sitter pass below covers its files either way.
        if LSP_LEG_HEALTH
            .lock()
            .is_ok_and(|h| h.in_start_cooldown(&key, std::time::Instant::now()))
        {
            tracing::debug!(
                language = lang,
                "workspace/symbol skipped: the server failed to start recently; \
                 this language falls back to tree-sitter"
            );
            continue;
        }
        let mux_override = ctx
            .agent
            .lsp_mux_override(ctx.workspace_override.as_deref(), lang)
            .await;
        // A server that lacks `workspace/symbol` is not asked the method: its language stays out of
        // `answered`, so the per-file `documentSymbol` pass below reads its files. Its server is
        // started HERE, next to the legs, so that the start overlaps theirs instead of following
        // them: a cold first call paid the `css` and `html` starts one after the other.
        if crate::lsp::servers::lacks_workspace_symbol(lang) {
            join_set.spawn(async move {
                let _ = lsp.get_or_start(lang, &root, mux_override).await;
                (lang, None)
            });
            continue;
        }
        // A server seen to burn the whole budget recently gets a short one: the
        // tree-sitter pass below covers its files either way.
        let budget = LSP_LEG_HEALTH
            .lock()
            .map(|h| h.budget(&key, std::time::Instant::now(), PER_LANG_BUDGET))
            .unwrap_or(PER_LANG_BUDGET);
        join_set.spawn(async move {
            let leg_started = std::time::Instant::now();
            // The mapping lives in `lang_outcome` so its three-into-two collapse is
            // testable; what remains HERE is wiring that only a live LSP reaches.
            let attempt = tokio::time::timeout(budget, async {
                match lsp.get_or_start(lang, &root, mux_override).await {
                    Err(e) => (true, Err(e)),
                    Ok(client) => (false, client.workspace_symbols(&pattern).await),
                }
            })
            .await;
            let start_failed = matches!(&attempt, Ok((true, _)));
            let attempt = attempt.map(|(_, outcome)| outcome);
            // One line per leg, naming its server's language: the `lsp response` line of the
            // client does not, so a slow leg could not be told from the others.
            tracing::debug!(
                language = lang,
                elapsed_ms = leg_started.elapsed().as_millis() as u64,
                budget_ms = budget.as_millis() as u64,
                outcome = match &attempt {
                    Err(_) => "timeout",
                    Ok(Err(_)) if start_failed => "start failed",
                    Ok(Err(_)) => "error",
                    Ok(Ok(_)) => "answered",
                },
                "workspace/symbol leg"
            );
            if let Ok(mut health) = LSP_LEG_HEALTH.lock() {
                match &attempt {
                    Err(_) => health.note_timeout(
                        &key,
                        budget == PER_LANG_BUDGET,
                        std::time::Instant::now(),
                    ),
                    Ok(Ok(_)) => health.note_answer(&key),
                    // A start failure opens the start cooldown. An LSP error AFTER a
                    // successful start says nothing about how long this server takes to
                    // answer; leave the memory as it was.
                    Ok(Err(_)) if start_failed => {
                        health.note_start_failure(&key, std::time::Instant::now())
                    }
                    Ok(Err(_)) => {}
                }
            }
            (lang, lang_outcome(attempt, lang, budget))
        });
    }
    while let Some(task_result) = join_set.join_next().await {
        // NOT REACHED BY ANY UNIT TEST — covered only by a live-LSP probe.
        //
        // `lang_outcome` is tested directly on all three arms, but the join between
        // it and this loop runs only inside this async loop behind a real server.
        // A `JoinError` (the task itself panicked) loses the language with it too —
        // pre-existing and unchanged, the old code swallowed both the same way.
        let Ok((lang, outcome)) = task_result else {
            continue;
        };
        let Some(symbols) = outcome else {
            continue;
        };
        answered.insert(lang);
        for mut sym in symbols {
            // LSP servers may use fuzzy/prefix matching — re-filter with the
            // CALLER'S predicate. This used to be a hand-rolled copy of the
            // substring branch only ("Mirror the predicate above"), so the
            // exact-name-path mode never reached this path: verified live before
            // the fix, `symbols(symbol="Tool")` returned `fetch_tools`,
            // `MECHANISM_TOOLS` and seven more substring hits from a mode
            // documented as an EXACT name-path lookup. Calling `name_ok` leaves
            // the substring branch byte-identical (its two clauses were the same
            // two, with `consult_name_path == pattern_lower.contains('/')`) and
            // makes exact mode exact here as it already was on the path-restricted
            // and tree-sitter branches. One predicate, one site to mutate.
            let name_matches = name_ok(&sym);
            let kind_ok = kind_filter.is_none_or(|f| matches_kind_filter(&sym.kind, f));
            // When scope is strictly Project (not All), filter out matches
            // from stdlib/dependency crates whose path lies outside the root.
            let walked = as_walked(&sym.file, root);
            let in_root = *scope != crate::library::scope::Scope::Project || walked.is_some();
            if let Some(file) = walked {
                sym.file = file;
            }
            // LSP workspace_symbol doesn't honour .gitignore (e.g. pyright
            // indexes target/build/ Python files); reuse the walker's
            // accepted-files set as the source of truth for what's
            // visible to the agent under Project scope.
            let in_walk = *scope != crate::library::scope::Scope::Project
                || accepted_files.contains(&sym.file);
            if name_matches && kind_ok && in_root && in_walk {
                // When include_body is requested, validate the range. If
                // workspace/symbol returned a degenerate range, fall back to
                // document_symbols for the file to get the correct range.
                let sym = if include_body {
                    match validate_symbol_range(&sym) {
                        Ok(()) => sym,
                        Err(validation_err) => {
                            match resolve_range_via_document_symbols(&sym, ctx).await {
                                Some(resolved) => resolved,
                                None => {
                                    // document_symbols fallback failed too — propagate
                                    // the original validation error captured above.
                                    return Err(validation_err);
                                }
                            }
                        }
                    }
                } else {
                    sym
                };
                let source = if include_body {
                    std::fs::read_to_string(&sym.file).ok()
                } else {
                    None
                };
                let v = symbol_to_json(&sym, include_body, source.as_deref(), depth, true);
                // Recorded so the tree-sitter pass below never re-adds this exact
                // symbol — see `merge_deduped`. NOT REACHED BY ANY UNIT TEST: this insert
                // only runs behind a real LSP response inside the async loop above: a
                // mutation removing it is invisible to `fallback_gap_tests`, which tests
                // `merge_deduped` directly with a hand-built `pushed_keys`, never this
                // call site that populates it. Only a live-LSP probe (§ Reproduction probe
                // B in the tracking bug) exercises the join between the two.
                if let Some(k) = dedup_key(&v) {
                    pushed_keys.insert(k);
                }
                matches.push(v);
            }
        }
    }

    // A language whose server did not answer `workspace/symbol` (the HTML and CSS servers answer
    // `-32601`, method not found) and that tree-sitter cannot extract was covered by nothing: a
    // project-wide search answered `0 matches` for a CSS selector that a path search found. Its
    // files are asked with `documentSymbol`, each only when its text holds the name.
    let uncovered: Vec<PathBuf> = files_needing_fallback(&accepted_files)
        .into_iter()
        .filter(|path| {
            ast::detect_language(path).is_some_and(|lang| {
                !answered.contains(lang) && !crate::ast::parser::supports_symbol_extraction(lang)
            })
        })
        .collect();
    if !uncovered.is_empty() {
        let mut found = Vec::new();
        let outcome = search_files(
            &uncovered,
            ctx,
            root,
            name_ok.as_ref(),
            name_prefilter_needle(pattern_lower),
            include_body,
            depth,
            kind_filter,
            per_file_pass_budget(),
            &mut found,
        )
        .await;
        merge_deduped(found, &mut pushed_keys, matches);
        audit.unread_by_lsp += outcome.unread.len();
        audit.cut = outcome.cut.is_some();
    }

    // Tree-sitter pass over every accepted file, merged against what the LSP
    // already found. This used to run only when the LSP produced nothing at all
    // (`matches.is_empty()`), then only over files a structural coverage guess
    // exempted the LSP from — both made a warm LSP return strictly fewer symbols
    // than a cold one, because `workspace/symbol` can silently omit a real match
    // inside a file it otherwise answers for correctly. See `files_needing_fallback`
    // and `merge_deduped`.
    //
    // It no longer re-walks the tree. `accepted_files` was built above with the same
    // `WalkBuilder` settings and the same `detect_language` test, so a second walk
    // would be a byte-identical population computed twice.
    // A file whose text lacks the searched name cannot hold a match, so it is not parsed;
    // the text read for that test is also what the parser and `include_body` consume.
    let pass = TreeSitterPass {
        files: files_needing_fallback(&accepted_files),
        needle: name_prefilter_needle(pattern_lower).map(str::to_owned),
        name_ok: Arc::clone(name_ok),
        kind_filter: kind_filter.map(str::to_owned),
        include_body,
        depth,
        search_pool_cap,
    };
    let mut found = std::mem::take(matches);
    (*matches, audit.pool_cut) = run_blocking_until_dropped(move |stop| {
        let pool_cut = pass.run(&mut pushed_keys, &mut found, stop);
        (found, pool_cut)
    })
    .await?;
    Ok(())
}

/// A library file that tree-sitter gave no symbols for: the language server is asked for them.
struct Unparsed {
    path: PathBuf,
    lang: &'static str,
    /// `None` when the file could not be read as text.
    text: Option<String>,
}

/// The scan of one library root. It runs on a blocking thread and comes back with each file that
/// needs the language server, so the walk stays lazy and ends at the pool cap.
struct LibraryScan {
    walker: ignore::Walk,
    lib_name: String,
    lib_root: PathBuf,
    name_ok: NameMatch,
    kind_filter: Option<String>,
    include_body: bool,
    depth: usize,
    search_pool_cap: usize,
    matches: Vec<Value>,
}

impl LibraryScan {
    /// Collect matches up to the next file that needs the language server. `None` when the scan
    /// is over: the library ended, the pool is full or `stop` is cancelled.
    fn next_unparsed(&mut self, stop: &CancellationToken) -> Option<Unparsed> {
        while let Some(entry) = next_entry(&mut self.walker, stop) {
            let Ok(entry) = entry else { continue };
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            let path = entry.into_path();
            let Some(lang) = ast::detect_language(&path) else {
                continue;
            };
            // Tree-sitter first for library files: it's fast and avoids blocking
            // on slow LSP startup (e.g. JVM-based Kotlin LSP). Only fall back to
            // LSP document_symbols if tree-sitter returns nothing.
            let text = std::fs::read_to_string(&path).ok();
            let symbols = text
                .as_deref()
                .and_then(|t| crate::ast::extract_symbols_from_text(t, &path).ok())
                .unwrap_or_default();
            if symbols.is_empty() {
                return Some(Unparsed { path, lang, text });
            }
            self.collect(&path, &symbols, text.as_deref());
            if self.pool_is_full() {
                return None;
            }
        }
        None
    }

    /// Collect matching symbols, rewriting file paths to lib: prefix.
    fn collect(&mut self, path: &std::path::Path, symbols: &[SymbolInfo], text: Option<&str>) {
        let source = text.filter(|_| self.include_body);
        for sym in symbols {
            let kind_ok = self
                .kind_filter
                .as_deref()
                .is_none_or(|f| matches_kind_filter(&sym.kind, f));
            if !(self.name_ok)(sym) || !kind_ok {
                continue;
            }
            let mut json_val = symbol_to_json(sym, self.include_body, source, self.depth, true);
            if let Some(obj) = json_val.as_object_mut() {
                obj.insert(
                    "file".to_string(),
                    json!(format_library_path(&self.lib_name, &self.lib_root, path)),
                );
            }
            self.matches.push(json_val);
        }
    }

    fn pool_is_full(&self) -> bool {
        self.matches.len() > self.search_pool_cap * 2
    }
}

/// Library-scope search (branch C of `Symbols::call`): walk each resolved
/// library root (tree-sitter first, LSP `document_symbols` fallback),
/// rewriting matched paths to the `lib:` prefix. `true` when a walk stopped at the
/// pool cap, so the count of the matches is a floor.
#[allow(clippy::too_many_arguments)]
async fn search_library_symbols(
    ctx: &ToolContext,
    root: &std::path::Path,
    name_ok: &NameMatch,
    kind_filter: Option<&str>,
    scope: &crate::library::scope::Scope,
    include_body: bool,
    depth: usize,
    search_pool_cap: usize,
    matches: &mut Vec<Value>,
) -> anyhow::Result<bool> {
    let mut pool_cut = false;
    // Search library directories when scope includes them
    let lib_roots =
        resolve_library_roots(scope, &ctx.agent, ctx.workspace_override.as_deref()).await?;
    for (lib_name, lib_root) in lib_roots {
        if !lib_root.exists() {
            continue;
        }
        let mut scan = LibraryScan {
            // Library directories are external — don't apply the project's
            // .gitignore (e.g. .venv/ would hide pip-installed packages).
            walker: ignore::WalkBuilder::new(&lib_root)
                .hidden(true)
                .git_ignore(false)
                .build(),
            lib_name,
            lib_root,
            name_ok: Arc::clone(name_ok),
            kind_filter: kind_filter.map(str::to_owned),
            include_body,
            depth,
            search_pool_cap,
            matches: std::mem::take(matches),
        };
        loop {
            let unparsed;
            (scan, unparsed) = run_blocking_until_dropped(move |stop| {
                let unparsed = scan.next_unparsed(stop);
                (scan, unparsed)
            })
            .await?;
            let Some(Unparsed { path, lang, text }) = unparsed else {
                break;
            };
            // INVARIANT: Always use project root as workspace_root, not the
            // library root. LspManager caches one client per language; passing
            // a different root kills and restarts the server.
            let mux_override = ctx
                .agent
                .lsp_mux_override(ctx.workspace_override.as_deref(), lang)
                .await;
            if let Ok(client) = ctx.lsp.get_or_start(lang, root, mux_override).await {
                let language_id = crate::lsp::servers::lsp_language_id(lang);
                let symbols = client
                    .document_symbols(&path, language_id)
                    .await
                    .unwrap_or_default();
                scan.collect(&path, &symbols, text.as_deref());
            }
            if scan.pool_is_full() {
                break;
            }
        }
        pool_cut |= scan.pool_is_full();
        *matches = scan.matches;
    }
    Ok(pool_cut)
}

/// Relevance tier for one match's `name` against the caller's pattern. Lower
/// leads. Three tiers, not two, because the substring predicate is
/// case-INSENSITIVE (`pattern_lower` in `call()`), so `tool` is a legitimate
/// hit for `Tool` and belongs above `fetch_tools` but below `Tool` itself.
///
/// Deliberately reads `name`, not `symbol`/`name_path`: an exact name-path
/// lookup already pins its target, so every one of its matches lands in the
/// same tier and the sort is a stable no-op there. The tier that discriminates
/// is the substring one, which is the mode the `symbol` -> `name` collapse
/// routes former exact callers into.
fn relevance_rank(name: &str, pattern: &str) -> u8 {
    if name == pattern {
        0
    } else if name.eq_ignore_ascii_case(pattern) {
        1
    } else {
        2
    }
}

/// Post-process the collected matches into the final result JSON: rank exact
/// name matches first, build the `by_file` distribution before truncation,
/// apply the output-guard cap, strip bodies past `BODY_CAP`, focus/auto-inline
/// small bodies, attach docstrings, and hoist a shared file when every match
/// shares one. `count_is_floor`: a walk stopped at the pool cap or its time budget.
#[allow(clippy::too_many_arguments)]
fn finalize_search_results(
    mut matches: Vec<Value>,
    guard: &OutputGuard,
    root: &std::path::Path,
    include_body: bool,
    include_body_explicit: Option<bool>,
    input: &Value,
    pattern: &str,
    count_is_floor: bool,
) -> Value {
    // Exact name matches lead. This is what keeps the `symbol` -> `name`
    // collapse near-lossless: `symbols(symbol="Tool")` used to be an exact
    // lookup, and after the collapse that value has no `/`, so it is a
    // substring search that also returns `fetch_tools`, `MECHANISM_TOOLS` and
    // friends. Ranking puts the hits the caller actually asked for back on top.
    //
    // MUST run before `guard.cap_items` below, and that ordering is the whole
    // point rather than tidiness: the cap TRUNCATES, so an unranked exact match
    // sitting past the cap is EVICTED from the response entirely. It also has
    // to precede the `BODY_CAP` strip, or the bodies go to whichever matches
    // the walk happened to reach first.
    //
    // `sort_by_key` is STABLE, so every match outside tier 0/1 keeps its scan
    // position and this is a reorder, never a filter.
    matches.sort_by_key(|m| relevance_rank(m["name"].as_str().unwrap_or_default(), pattern));
    // Build by_file distribution from the full result set BEFORE truncation.
    let (by_file_entries, by_file_overflow_count) = build_by_file(&matches);
    // The true distinct-file count over the FULL match set — `by_file_entries` is
    // capped at BY_FILE_CAP (15) for display, so its length alone undercounts once a
    // result spans more files than that. `by_file_overflow_count` is exactly how many
    // were cut off, so the sum is the real total regardless of either cap.
    // `format_search_symbols` (`src/tools/symbol/display.rs`) reads this instead of
    // recomputing a count from the served page, which is a DIFFERENT, narrower scope.
    // docs/issues/archive/2026-09-11-symbols-search-header-pairs-a-result-scoped-total-with-a-page-scoped-file-count.md
    let files_count = by_file_entries.len() + by_file_overflow_count;
    let hint = if matches.len() > guard.max_results {
        make_search_symbols_hint(guard.max_results, &by_file_entries)
    } else {
        String::from("Restrict with a file path or glob pattern")
    };
    let (mut matches, mut overflow) = guard.cap_items(matches, &hint);
    // Patch by_file into the overflow object (RF6 resolution: mutate after cap_items).
    if let Some(ref mut ov) = overflow {
        if !by_file_entries.is_empty() {
            ov.by_file = Some(by_file_entries);
            ov.by_file_overflow = by_file_overflow_count;
            // Rewrite hint with the real `shown` value now we know it.
            ov.hint = make_search_symbols_hint(ov.shown, ov.by_file.as_deref().unwrap_or(&[]));
        }
    }

    // When include_body is on and there are many results, strip bodies
    // beyond a threshold to avoid blowing the context window.
    // cap-class: RESULT_CAP symbols.body_cap — probed
    const BODY_CAP: usize = 5;
    if include_body && matches.len() > BODY_CAP {
        for item in &mut matches[BODY_CAP..] {
            if let Some(obj) = item.as_object_mut() {
                obj.remove("body");
                obj.insert(
                    "body_omitted".to_string(),
                    json!("use symbols with name for full body"),
                );
            }
        }
    }

    let include_docs = optional_bool_param(input, "include_docs").unwrap_or(false);
    if include_body_explicit.is_none() && !include_body {
        // A search that resolves to exactly one symbol is a "focus" request:
        // show that symbol's code (leaf body, or a large container's member
        // shape) rather than a bare locator. Multi-match keeps the
        // conservative small-bodies inlining.
        if matches.len() == 1 {
            focus_single_symbol(&mut matches, root);
        } else {
            auto_inline_small_bodies(&mut matches, root);
        }
    }
    name_methods_outside_the_body(&mut matches, pattern, root);
    // Honor include_docs in search mode too (previously consumed only by the
    // overview path). Attaches each symbol's own docstring as a `docs` field.
    if include_docs {
        attach_docstrings(&mut matches, root);
    }

    // Per-file presentation: when every match shares the same `file`,
    // hoist it to the top level and strip the per-symbol field. Cuts
    // redundant repetition when the caller scoped to one file.
    let shared_file: Option<String> = matches
        .first()
        .and_then(|m| m.get("file").and_then(|v| v.as_str()).map(str::to_string))
        .filter(|first| {
            matches
                .iter()
                .all(|m| m.get("file").and_then(|v| v.as_str()) == Some(first.as_str()))
        });
    if shared_file.is_some() {
        for item in matches.iter_mut() {
            if let Some(obj) = item.as_object_mut() {
                obj.remove("file");
            }
        }
    }

    let total = overflow.as_ref().map_or(matches.len(), |o| o.total);
    let mut result = json!({ "symbols": matches, "total": total, "files_count": files_count });
    if let Some(file) = shared_file {
        result["file"] = json!(file);
    }
    if let Some(ov) = overflow {
        result["overflow"] = OutputGuard::overflow_json(&ov);
        if count_is_floor {
            result["overflow"]["total_is_lower_bound"] = json!(true);
        }
    }
    result
}

/// Hydrate bodies for small result sets when the caller didn't pass `include_body`.
///
/// Symmetric inverse of the `BODY_CAP=5` strip-on-overflow path: saves a second
/// MCP round-trip on the dominant `name=Foo` lookup against a single small symbol.
/// Conservative thresholds — match cap 2, total LOC 40 — keep us from bloating
/// responses where the agent didn't ask for bodies.
///
/// Slice is [start_line..end_line] (1-indexed → 0-indexed). We skip the
/// attr/doc-comment backward-scan in `editing_start_line`, so a Rust `#[...]`
/// or Python `@decorator` above the declaration won't be included. Callers who
/// need canonical attr-aware bodies can still pass `include_body=true`.
pub(crate) fn auto_inline_small_bodies(matches: &mut [Value], root: &std::path::Path) {
    // cap-class: NOT_A_CAP — gate on an opt-in convenience (auto-inlining small bodies); above it the response is what an unenhanced call returns, and no requested content is removed
    const AUTO_INLINE_MAX_MATCHES: usize = 2;
    // cap-class: NOT_A_CAP — gate on an opt-in convenience (auto-inlining small bodies); above it the response is what an unenhanced call returns, and no requested content is removed
    const AUTO_INLINE_MAX_LINES: u64 = 40;

    if matches.is_empty() || matches.len() > AUTO_INLINE_MAX_MATCHES {
        return;
    }

    let total_lines: u64 = matches
        .iter()
        .map(|m| {
            let start = m.get("start_line").and_then(|v| v.as_u64()).unwrap_or(0);
            let end = m.get("end_line").and_then(|v| v.as_u64()).unwrap_or(0);
            if end >= start && start > 0 {
                end - start + 1
            } else {
                u64::MAX
            }
        })
        .sum();
    if total_lines > AUTO_INLINE_MAX_LINES {
        return;
    }

    let mut file_cache: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for item in matches.iter_mut() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        if obj.contains_key("body") {
            continue;
        }
        let Some(file) = obj.get("file").and_then(|v| v.as_str()).map(str::to_string) else {
            continue;
        };
        if file.starts_with("lib:") {
            continue;
        }
        let start = obj.get("start_line").and_then(|v| v.as_u64()).unwrap_or(0);
        let end = obj.get("end_line").and_then(|v| v.as_u64()).unwrap_or(0);
        if start == 0 || end < start {
            continue;
        }
        let src = match file_cache.get(&file) {
            Some(s) => s.clone(),
            None => {
                let abs = if std::path::Path::new(&file).is_absolute() {
                    std::path::PathBuf::from(&file)
                } else {
                    root.join(&file)
                };
                let Ok(content) = std::fs::read_to_string(&abs) else {
                    continue;
                };
                file_cache.insert(file.clone(), content.clone());
                content
            }
        };
        let lines: Vec<&str> = src.lines().collect();
        let s = (start as usize).saturating_sub(1);
        let e = (end as usize).min(lines.len());
        if s >= lines.len() || e <= s {
            continue;
        }
        let body = lines[s..e].join("\n");
        obj.insert("body".to_string(), json!(body));
    }
}

/// When a search resolves to exactly one symbol, show its code rather than a bare
/// locator. A leaf (function/method/property/…) gets its full body inlined
/// (progressive disclosure buffers an oversized body to an `@ref`). A container
/// (class/struct/object/enum/interface/module) gets its body if small, otherwise
/// its direct-member signatures (`children`) plus a drill-in hint — the member
/// shape is far more useful than dumping a 500-line type body.
///
/// Runs only when the caller did not pass `include_body` (which already inlines).
pub(crate) fn focus_single_symbol(matches: &mut [Value], root: &std::path::Path) {
    const CONTAINER_KINDS: &[&str] = &[
        "Class",
        "Struct",
        "Object",
        "Enum",
        "Interface",
        "Module",
        "Namespace",
        "Package",
    ];
    // Above this many lines, a container shows members instead of its full body.
    // cap-class: RESULT_CAP symbols.container_inline_lines — probed
    const CONTAINER_INLINE_MAX_LINES: u64 = 80;

    let Some(item) = matches.first_mut() else {
        return;
    };
    let Some(obj) = item.as_object_mut() else {
        return;
    };
    if obj.contains_key("body") || obj.contains_key("children") {
        return;
    }
    let Some(file) = obj.get("file").and_then(|v| v.as_str()).map(str::to_string) else {
        return;
    };
    if file.starts_with("lib:") {
        return;
    }
    let kind = obj
        .get("kind")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let start = obj.get("start_line").and_then(|v| v.as_u64()).unwrap_or(0);
    let end = obj.get("end_line").and_then(|v| v.as_u64()).unwrap_or(0);
    if start == 0 || end < start {
        return;
    }
    let abs = if std::path::Path::new(&file).is_absolute() {
        std::path::PathBuf::from(&file)
    } else {
        root.join(&file)
    };
    let line_span_source_end = end;
    // rust-analyzer's `workspace/symbol` answers with a range covering the declaration's
    // NAME line only, so a symbol whose signature WRAPS arrives as `end == start`. The leaf
    // branch below then slices exactly one line and stores it as `body` — rendering
    // `pub fn wrapped(` with arity 0, no return type, and nothing marking it partial,
    // because no code on this path knows it cut anything. Recover the true span from the
    // AST, which reports full ranges.
    //
    // Guarded three ways so this corrects a degenerate range without ever inventing one:
    // the AST span must CONTAIN the reported line (a same-named symbol elsewhere in the
    // file is rejected), and it must be genuinely multi-line. A real one-line function also
    // arrives as `end == start` and its AST span is also one line, so it falls through to
    // the original values rather than expanding into whatever follows it.
    //
    // Only reachable WITH a language server: the AST fallback path already reports true
    // ranges, so a cold probe sees correct output and this code never runs.
    // docs/issues/archive/2026-09-02-symbols-renders-a-wrapped-signature-truncated-at-the-paren.md
    let (start, end) = if end == start {
        crate::ast::extract_symbols(&abs)
            .ok()
            .and_then(|syms| {
                // `SymbolInfo` line fields are 0-indexed; these are 1-indexed.
                find_symbol_recursive(&syms, &name)
                    .map(|f| (f.start_line as u64 + 1, f.end_line as u64 + 1))
            })
            .filter(|&(s, e)| s <= start && e >= line_span_source_end && e > s)
            .unwrap_or((start, end))
    } else {
        (start, end)
    };
    let line_span = end - start + 1;
    let is_container = CONTAINER_KINDS.contains(&kind.as_str());

    if is_container && line_span > CONTAINER_INLINE_MAX_LINES {
        // Large container: attach direct members as the navigable shape.
        if let Ok(syms) = crate::ast::extract_symbols(&abs) {
            if let Some(found) = find_symbol_recursive(&syms, &name) {
                if !found.children.is_empty() {
                    let members: Vec<Value> = found
                        .children
                        .iter()
                        .map(|c| symbol_to_json(c, false, None, 0, false))
                        .collect();
                    let n = members.len();
                    obj.insert("children".to_string(), json!(members));
                    obj.insert(
                        "members_hint".to_string(),
                        json!(format!(
                            "{n} direct members ({line_span}-line {}). \
                             symbols(name=\"{name}/<member>\", include_body=true) for a member body, \
                             or include_body=true for the full source.",
                            kind.to_lowercase()
                        )),
                    );
                    return;
                }
            }
        }
        // No members extractable — leave a hint rather than dumping the body.
        obj.insert(
            "members_hint".to_string(),
            json!(format!(
                "{line_span}-line {} — pass include_body=true for the full source.",
                kind.to_lowercase()
            )),
        );
        return;
    }

    // Leaf (any size) or a small container: inline the full body.
    if let Ok(src) = std::fs::read_to_string(&abs) {
        let lines: Vec<&str> = src.lines().collect();
        let s = (start as usize).saturating_sub(1);
        let e = (end as usize).min(lines.len());
        if s < lines.len() && e > s {
            obj.insert("body".to_string(), json!(lines[s..e].join("\n")));
        }
    }
}

/// On a match that IS the type `pattern` names, say which methods it has outside its own body, on
/// which lines, and the call that reads one.
///
/// A Rust type keeps its methods in `impl` blocks, so its body does not hold them, and a match says
/// nothing about them: agents then read the file by line ranges (friction
/// `2026-12-30-symbols-on-a-type-name-returns-the-struct-body-and-does-not`). Only the methods in
/// the file of the type are known here. A class that holds its methods gets no line: its body or
/// its `children` show them. The call names the file: without it the search takes seconds, and a
/// type of the same name elsewhere answers too.
fn name_methods_outside_the_body(matches: &mut [Value], pattern: &str, root: &std::path::Path) {
    let wanted = pattern.rsplit('/').next().unwrap_or(pattern);
    for item in matches.iter_mut() {
        let is_type = matches!(item["kind"].as_str(), Some("Struct" | "Enum" | "Class"));
        let (Some(name), Some(file), Some(start), Some(end)) = (
            item["name"].as_str(),
            item["file"].as_str(),
            item["start_line"].as_u64(),
            item["end_line"].as_u64(),
        ) else {
            continue;
        };
        if !is_type || name != wanted {
            continue;
        }
        // `join` keeps an absolute path as it is.
        let Ok(syms) = crate::ast::extract_symbols(&root.join(file)) else {
            continue;
        };
        let Some((methods, owner)) = methods_outside_the_body(&syms, name, start, end) else {
            continue;
        };
        let path = std::path::Path::new(file);
        let path = path.strip_prefix(root).unwrap_or(path).display();
        let mut hint = format!(
            "methods in this file: {methods}; \
             symbols(name=\"{owner}/<method>\", path=\"{path}\", include_body=true)"
        );
        if let Some(members) = item["members_hint"].as_str() {
            hint = format!("{members} {hint}");
        }
        item["members_hint"] = json!(hint);
    }
}

/// The methods that `syms` has for the type `name`, declared on the 1-based lines `start..=end`,
/// outside its declaration, as `name first-last, …`, and their owner for the call that reads one.
/// The lines tell two types of one name apart.
///
/// The owner is written as its `impl` writes it (`Gen<T>`): that form matches the path of the
/// parser and of a language server, and `Gen/get` matches only the second.
fn methods_outside_the_body(
    syms: &[SymbolInfo],
    name: &str,
    start: u64,
    end: u64,
) -> Option<(String, String)> {
    let mut all: Vec<&SymbolInfo> = Vec::new();
    let mut open: Vec<&SymbolInfo> = syms.iter().rev().collect();
    while let Some(sym) = open.pop() {
        all.push(sym);
        open.extend(sym.children.iter().rev());
    }
    let lines = |s: &SymbolInfo| (u64::from(s.start_line) + 1, u64::from(s.end_line) + 1);
    let ty = all.iter().find(|s| {
        let (first, last) = lines(s);
        s.name == name && first <= end && last >= start
    })?;
    let mut call_owner: Option<String> = None;
    let mut methods: Vec<String> = Vec::new();
    for sym in &all {
        let owner = sym
            .name_path
            .strip_suffix(&sym.name)
            .and_then(|p| p.strip_suffix('/'))
            .map(crate::symbol::query::collapse_type_whitespace)
            .filter(|p| {
                // `impl inner::Foo` beside `mod inner` is an impl of `inner/Foo`.
                let bare = p.split('<').next().unwrap_or(p).trim();
                bare.replace("::", "/") == ty.name_path
            });
        let (Some(owner), SymbolKind::Method | SymbolKind::Function) = (owner, &sym.kind) else {
            continue;
        };
        if (ty.start_line..=ty.end_line).contains(&sym.start_line) {
            continue;
        }
        // An `impl Gen<u32>` beside `impl<T> Gen<T>`: its methods need their own owner.
        let qualified;
        let label = if *call_owner.get_or_insert_with(|| owner.clone()) == owner {
            sym.name.as_str()
        } else {
            qualified = format!("{owner}/{}", sym.name);
            &qualified
        };
        methods.push(match lines(sym) {
            (first, last) if first == last => format!("{label} {first}"),
            (first, last) => format!("{label} {first}-{last}"),
        });
    }
    Some((methods.join(", "), call_owner?))
}

/// Find a symbol by name anywhere in an extracted symbol tree (DFS, first match).
fn find_symbol_recursive<'a>(
    syms: &'a [crate::symbol_model::SymbolInfo],
    name: &str,
) -> Option<&'a crate::symbol_model::SymbolInfo> {
    for s in syms {
        if s.name == name {
            return Some(s);
        }
        if let Some(found) = find_symbol_recursive(&s.children, name) {
            return Some(found);
        }
    }
    None
}

/// Attach each match's own docstring as a `docs` field (search-mode `include_docs`).
/// Associates a docstring to a symbol by `symbol_name`, falling back to a docstring
/// whose last line immediately precedes the symbol declaration (≤3-line gap, to
/// tolerate blank lines / annotations between doc and decl).
pub(crate) fn attach_docstrings(matches: &mut [Value], root: &std::path::Path) {
    // Cache parsed docstrings per file as (symbol_name, end_line_0indexed, content).
    let mut cache: std::collections::HashMap<String, Vec<(Option<String>, u64, String)>> =
        std::collections::HashMap::new();
    for item in matches.iter_mut() {
        let Some(obj) = item.as_object_mut() else {
            continue;
        };
        if obj.contains_key("docs") {
            continue;
        }
        let Some(file) = obj.get("file").and_then(|v| v.as_str()).map(str::to_string) else {
            continue;
        };
        if file.starts_with("lib:") {
            continue;
        }
        let name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let start = obj.get("start_line").and_then(|v| v.as_u64()).unwrap_or(0);
        let docs = cache.entry(file.clone()).or_insert_with(|| {
            let abs = if std::path::Path::new(&file).is_absolute() {
                std::path::PathBuf::from(&file)
            } else {
                root.join(&file)
            };
            crate::ast::extract_docstrings(&abs)
                .unwrap_or_default()
                .into_iter()
                .map(|d| (d.symbol_name, d.end_line as u64, d.content))
                .collect()
        });
        let doc = docs
            .iter()
            .find(|(sn, _, _)| sn.as_deref() == Some(name.as_str()))
            .or_else(|| {
                docs.iter().find(|(_, end_0, _)| {
                    let doc_end_1 = end_0 + 1; // 0-indexed → 1-indexed
                    start > 0 && doc_end_1 < start && start - doc_end_1 <= 3
                })
            });
        if let Some((_, _, content)) = doc {
            let content = content.clone();
            obj.insert("docs".to_string(), json!(content));
        }
    }
}

#[cfg(test)]
mod walk_audit_tests {
    #[cfg(unix)]
    use super::super::tests::path_scoped_ctx;
    use super::*;
    #[cfg(unix)]
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use std::path::Path;

    /// Opens the directory again when the test panics too, so the temp dir can go.
    #[cfg(unix)]
    struct Reopen(PathBuf);

    #[cfg(unix)]
    impl Drop for Reopen {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let open = std::fs::Permissions::from_mode(0o755);
            let _ = std::fs::set_permissions(&self.0, open);
        }
    }

    /// Make `dir` unreadable until the guard goes.
    #[cfg(unix)]
    fn close(dir: PathBuf) -> Reopen {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        Reopen(dir)
    }

    /// Search `alpha` under `path`: the answer, and the cause that the call recorded.
    #[cfg(unix)]
    async fn search_alpha(ctx: &ToolContext, path: &str) -> (anyhow::Result<Value>, Option<Cause>) {
        use crate::usage::completeness_cause::CAUSE_SINK;
        CAUSE_SINK
            .scope(std::cell::RefCell::new(None), async move {
                let got = Symbols
                    .call(json!({ "name": "alpha", "path": path }), ctx)
                    .await;
                (got, CAUSE_SINK.with(|s| *s.borrow()))
            })
            .await
    }

    /// A glob search is quiet while the walk read all that the glob can match, and says so when it
    /// did not. The walk starts at the project root, so what it could not read elsewhere is no
    /// reason to doubt the zero.
    // mutation: in `resolve_glob_for`, drop the count of read errors, count them all, or skip the
    // note and the cause when no file matched; in `search_files_restricted`, count each file, or
    // build the warning without a read error.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_glob_search_says_that_a_part_of_its_directory_was_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let outer = std::fs::canonicalize(dir.path()).unwrap();
        let root = outer.join("project");
        let locked = root.join("src/locked");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::create_dir_all(locked.join("deep")).unwrap();
        std::fs::create_dir_all(root.join("open")).unwrap();
        std::fs::write(root.join("other.rs"), "fn alpha() {}\n").unwrap();
        std::fs::write(root.join("src/a.rs"), "fn beta() {}\n").unwrap();
        std::fs::write(root.join("src/a.bin"), "beta\n").unwrap();
        std::fs::write(root.join("open/a.rs"), "fn beta() {}\n").unwrap();
        // The walker reports a malformed pattern above its root as an error, and walks everything.
        std::fs::write(outer.join(".ignore"), "foo{\n").unwrap();
        let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(MockLspClient::new())).await;

        // The control: a readable tree gives a true zero, which points elsewhere.
        let (got, cause) = search_alpha(&ctx, "src/**/*.rs").await;
        let got = got.unwrap();
        assert!(got.get("completeness_warning").is_none(), "{got}");
        assert!(got.get("found_elsewhere").is_some(), "{got}");
        assert_eq!(cause, None);
        // A glob that matches no source file: the zero is true for its files.
        let (got, cause) = search_alpha(&ctx, "src/*.bin").await;
        let got = got.unwrap();
        assert!(got.get("completeness_warning").is_none(), "{got}");
        assert_eq!(cause, None);
        let (none, cause) = search_alpha(&ctx, "src/**/*.kt").await;
        let none = format!("{:?}", none.unwrap_err());
        assert!(!none.contains("could not read"), "{none}");
        assert_eq!(cause, None);

        let _reopen = close(locked.clone());
        if std::fs::read_dir(&locked).is_ok() {
            eprintln!("mode 000 does not bind this process; skipping");
            return;
        }
        // `a.bin` matches the second glob, and it is no source file.
        for (glob, walked, found) in [
            ("src/**/*.rs", root.join("src"), 1),
            ("src/**/a.*", root.join("src"), 1),
            ("**/a.rs", root.clone(), 2),
        ] {
            let (got, cause) = search_alpha(&ctx, glob).await;
            let got = got.unwrap();
            let w = got["completeness_warning"].as_str().unwrap_or_default();
            let named = format!(
                "under {} could not read 1 entry, and found {found} source file(s)",
                walked.display()
            );
            assert!(w.contains(&named), "{glob}: {got}");
            assert!(got.get("found_elsewhere").is_none(), "{glob}: {got}");
            assert_eq!(cause, Some(Cause::WalkIncomplete), "{glob}");
        }

        // The unread directory lies outside this glob.
        let (got, cause) = search_alpha(&ctx, "open/**/*.rs").await;
        let got = got.unwrap();
        assert!(got.get("completeness_warning").is_none(), "{got}");
        assert_eq!(cause, None);

        // No file matched: the refusal says why that proves nothing, also when the directory of
        // the glob lies below the unread one.
        for glob in ["src/**/*.kt", "src/locked/deep/*.rs"] {
            let (got, cause) = search_alpha(&ctx, glob).await;
            let err = got.unwrap_err();
            let hint = err
                .downcast_ref::<RecoverableError>()
                .and_then(|e| e.hint())
                .unwrap_or_default();
            let walked = root.join(glob).parent().unwrap().display().to_string();
            let named = format!("under {} could not", walked.trim_end_matches("/**"));
            assert!(hint.contains(&named), "{glob}: {hint}");
            assert!(hint.contains("read 1 entry"), "{glob}: {hint}");
            assert!(hint.contains("tree"), "{glob}: the advice stays: {hint}");
            assert_eq!(cause, Some(Cause::WalkIncomplete), "{glob}");
        }
    }

    /// A name that lives only below an unreadable directory gave a bare zero, and the search then
    /// pointed elsewhere as if the whole path was read.
    // mutation: drop `unread_by_walk` in `search_files_restricted`, or name the project root.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_directory_search_says_that_a_part_of_the_directory_was_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let locked = root.join("src/locked");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(root.join("other.rs"), "fn alpha() {}\n").unwrap();
        std::fs::write(root.join("src/a.rs"), "fn beta() {}\n").unwrap();
        // Holds the name, and its server fails: asked only when the path includes it.
        let failing = root.join("both/b.rs");
        std::fs::create_dir_all(root.join("both/locked")).unwrap();
        std::fs::write(&failing, "fn alpha() {}\n").unwrap();
        // A malformed pattern above the walked directory is not an unread entry of it.
        std::fs::write(root.join(".ignore"), "foo{\n").unwrap();
        let mock = MockLspClient::new().with_symbols_error(&failing, "server down");
        let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(mock)).await;
        let search = |path: &'static str| {
            let ctx = &ctx;
            async move {
                let (got, cause) = search_alpha(ctx, path).await;
                (got.unwrap(), cause)
            }
        };

        // The control: the same zero over a readable directory is true, and it points elsewhere.
        let (got, cause) = search("src").await;
        assert!(got.get("completeness_warning").is_none(), "{got}");
        assert!(got.get("found_elsewhere").is_some(), "{got}");
        assert_eq!(cause, None);

        let _reopen = [close(locked.clone()), close(root.join("both/locked"))];
        if std::fs::read_dir(&locked).is_ok() {
            eprintln!("mode 000 does not bind this process; skipping");
            return;
        }
        let (got, cause) = search("src").await;
        let w = got["completeness_warning"].as_str().unwrap_or_default();
        let named = format!("{} could not read 1 entry", root.join("src").display());
        assert!(w.contains(&named), "{got}");
        assert!(got.get("found_elsewhere").is_none(), "{got}");
        assert_eq!(cause, Some(Cause::WalkIncomplete));

        // A failed server is a second reason, with its own remedy: neither hides the other.
        let (got, _) = search("both").await;
        let w = got["completeness_warning"].as_str().unwrap_or_default();
        assert!(w.contains("could not read 1 entry"), "{got}");
        assert!(w.contains("server down"), "{got}");
    }

    /// The negative case is the one that keeps the warning meaningful: a complete
    /// walk over a tree that has sources makes "no such symbol" a real answer. If
    /// every zero carried a warning, the warning would be noise and the reader
    /// would learn to skip the one that matters.
    #[test]
    fn a_clean_walk_over_a_populated_tree_produces_no_warning() {
        let audit = WalkAudit {
            errors: 0,
            accepted: 42,
            ..Default::default()
        };
        assert_eq!(audit.completeness_warning(Path::new("/repo")), None);
        // A file of a language no server covered is not a clean zero.
        let unread = WalkAudit {
            errors: 0,
            accepted: 42,
            unread_by_lsp: 2,
            ..Default::default()
        };
        let w = unread
            .completeness_warning(Path::new("/repo"))
            .expect("files whose server gave no symbols make a zero untrustworthy");
        assert!(w.contains("2 source file(s)"), "{w}");
    }

    /// An unreadable entry means the answer is drawn from part of the tree. The
    /// message has to name that, name the root, and say the zero may be false —
    /// `tracing` alone cannot reach the agent reading the response.
    #[test]
    fn an_unreadable_entry_makes_the_zero_suspect_and_names_the_root() {
        let audit = WalkAudit {
            errors: 3,
            accepted: 10,
            ..Default::default()
        };
        let w = audit
            .completeness_warning(Path::new("/repo"))
            .expect("a truncated walk must warn");
        assert!(w.contains("/repo"), "must name the root: {w}");
        assert!(w.contains('3'), "must name the entry count: {w}");
        assert!(
            w.contains("false negative"),
            "must say the zero may be false: {w}"
        );
        // Singular/plural is worth pinning: this string is read by an agent
        // deciding whether to trust a zero, and "1 entries" undermines that.
        let one = WalkAudit {
            errors: 1,
            accepted: 10,
            ..Default::default()
        };
        let w1 = one.completeness_warning(Path::new("/repo")).unwrap();
        assert!(w1.contains("1 entry"), "singular form: {w1}");
    }

    /// Zero accepted source files is the signature of searching the wrong tree —
    /// the root-race hypothesis in the originating bug. Both search paths key off
    /// this same walk, so there is nothing left that could have matched.
    #[test]
    fn zero_accepted_files_points_at_the_root_rather_than_the_symbol() {
        let audit = WalkAudit {
            errors: 0,
            accepted: 0,
            ..Default::default()
        };
        let w = audit
            .completeness_warning(Path::new("/wrong/tree"))
            .expect("an empty walk must warn");
        assert!(w.contains("/wrong/tree"), "must name the root: {w}");
        assert!(
            w.contains("0 source files"),
            "must say the walk found nothing to search: {w}"
        );
        assert!(
            w.contains("workspace"),
            "must point at how to check the active project: {w}"
        );
    }

    /// Errors take precedence: a walk that both failed and accepted nothing is
    /// better explained by the failure than by a wrong root, and reporting the
    /// wrong-root message there would send the reader to check activation when the
    /// real cause is on the filesystem.
    #[test]
    fn a_failed_and_empty_walk_reports_the_failure_not_the_root() {
        let audit = WalkAudit {
            errors: 2,
            accepted: 0,
            ..Default::default()
        };
        let w = audit.completeness_warning(Path::new("/repo")).unwrap();
        assert!(w.contains("false negative"), "{w}");
        assert!(
            !w.contains("0 source files"),
            "must not also claim the root is wrong: {w}"
        );
    }
}

#[cfg(test)]
mod fallback_gap_tests {
    use super::{dedup_key, files_needing_fallback, merge_deduped};
    use serde_json::json;
    use std::collections::HashSet;
    use std::path::PathBuf;

    fn set(paths: &[&str]) -> HashSet<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    /// The fallback no longer decides coverage per file — every accepted file is a
    /// candidate, full stop. `merge_deduped` is what keeps this from duplicating an
    /// LSP hit; this test is only about the candidate SET, so it must return
    /// everything regardless of nesting, language coverage, or LSP activity — all of
    /// which used to be separate inputs here and are gone.
    #[test]
    fn every_accepted_file_is_a_candidate() {
        let accepted = set(&["src/a.rs", "fixtures/x/c.rs", "scripts/t.py"]);
        let got = files_needing_fallback(&accepted);
        assert_eq!(got.len(), accepted.len());
    }

    /// The caller truncates at `search_pool_cap`, so iteration order decides which
    /// symbols survive. `accepted` is a `HashSet`, whose order varies between runs, so
    /// an unsorted return makes one query answer differently on successive calls.
    ///
    /// Asserted against a SORTED expectation built independently, not against
    /// `got.is_sorted()` — the latter is satisfied by a one-element result and by a
    /// HashSet that happened to iterate in order this run.
    #[test]
    fn the_candidate_list_is_sorted_so_a_capped_search_is_deterministic() {
        let accepted = set(&["z/9.rs", "a/1.rs", "m/5.rs", "b/2.rs"]);
        let got = files_needing_fallback(&accepted);
        let mut want: Vec<PathBuf> = accepted.iter().cloned().collect();
        want.sort();
        assert_eq!(got, want);
        assert_eq!(got.first(), Some(&PathBuf::from("a/1.rs")));
        assert_eq!(got.last(), Some(&PathBuf::from("z/9.rs")));
    }

    #[test]
    fn empty_accepted_set_yields_empty_candidates() {
        assert!(files_needing_fallback(&HashSet::new()).is_empty());
    }

    #[test]
    fn dedup_key_extracts_file_symbol_and_start_line() {
        let v = json!({"file": "src/a.rs", "symbol": "foo", "start_line": 3, "kind": "Function"});
        assert_eq!(
            dedup_key(&v),
            Some(("src/a.rs".to_string(), "foo".to_string(), 3))
        );
    }

    /// A value missing any one of the three fields cannot be keyed — the call site
    /// treats that as "push it, don't drop it", so the key itself must not silently
    /// substitute a placeholder that would collide with a real key.
    #[test]
    fn dedup_key_is_none_when_a_field_is_missing() {
        let v = json!({"file": "src/a.rs", "symbol": "foo"});
        assert_eq!(dedup_key(&v), None);
    }

    /// The core correctness guard this bug is about: a tree-sitter candidate that
    /// matches something the LSP already pushed must not be added again — the
    /// mechanism `nested_roots`-based file skipping used to provide, now done at
    /// symbol grain instead of file grain.
    #[test]
    fn a_candidate_already_pushed_by_the_lsp_is_dropped() {
        let mut pushed_keys = HashSet::new();
        pushed_keys.insert(("src/a.rs".to_string(), "foo".to_string(), 3i64));
        let mut out = Vec::new();
        let candidates = vec![
            json!({"file": "src/a.rs", "symbol": "foo", "start_line": 3}),
            json!({"file": "src/a.rs", "symbol": "bar", "start_line": 9}),
        ];
        merge_deduped(candidates, &mut pushed_keys, &mut out);
        assert_eq!(
            out.len(),
            1,
            "the duplicate of the LSP's own hit must not survive"
        );
        assert_eq!(out[0]["symbol"], "bar");
    }

    /// Two tree-sitter candidates sharing a key (e.g. the same nested-root file
    /// reachable through two accepted-file entries) must not double-push either —
    /// `pushed_keys` has to grow as `merge_deduped` runs, not only start from the
    /// LSP's contribution.
    #[test]
    fn merge_deduped_also_catches_duplicates_within_its_own_candidates() {
        let mut pushed_keys = HashSet::new();
        let mut out = Vec::new();
        let candidates = vec![
            json!({"file": "src/a.rs", "symbol": "foo", "start_line": 3}),
            json!({"file": "src/a.rs", "symbol": "foo", "start_line": 3}),
        ];
        merge_deduped(candidates, &mut pushed_keys, &mut out);
        assert_eq!(out.len(), 1);
    }

    /// A keyless candidate is pushed regardless — losing a real result to a failed
    /// key extraction would be worse than an occasional duplicate.
    #[test]
    fn a_candidate_with_no_extractable_key_is_pushed_unconditionally() {
        let mut pushed_keys = HashSet::new();
        let mut out = Vec::new();
        let candidates = vec![json!({"file": "src/a.rs"}), json!({"file": "src/a.rs"})];
        merge_deduped(candidates, &mut pushed_keys, &mut out);
        assert_eq!(
            out.len(),
            2,
            "an unkeyable value is never dropped for looking like a duplicate"
        );
    }
}

/// The three-into-two collapse in `lang_outcome`, asserted per ARM.
///
/// Requested by `f3c594ce` against my "I believe it's contained" — which is the thing I
/// had refused from them an hour earlier, so it is here rather than in a message.
#[cfg(test)]
mod lang_outcome_tests {
    use super::lang_outcome;
    use std::time::Duration;

    /// A genuine `Elapsed`, obtained by letting a real timeout expire. The type is opaque
    /// and cannot be constructed, and substituting a stand-in would make this a test of
    /// my own re-implementation rather than of the mapping that ships.
    async fn real_elapsed() -> tokio::time::error::Elapsed {
        tokio::time::timeout(Duration::from_millis(1), async {
            tokio::time::sleep(Duration::from_secs(30)).await;
        })
        .await
        .expect_err("a 1ms budget over a 30s sleep must elapse")
    }

    /// The arm that must NOT move. An empty answer from a live server is a real answer —
    /// indexed, no match — and mapping it to `None` would tree-sitter that language's
    /// whole corpus on every query with no hit in it.
    #[tokio::test]
    async fn an_empty_but_successful_answer_leaves_the_language_covered() {
        let got = lang_outcome(Ok(Ok(Vec::new())), "rust", Duration::from_secs(8));
        assert!(
            got.is_some(),
            "an indexed server with no match is COVERED; None here is the cost failure \
             that disqualified the per-file union"
        );
        assert!(
            got.expect("covered").is_empty(),
            "and it carries no symbols"
        );
    }

    #[tokio::test]
    async fn an_errored_server_leaves_the_language_uncovered() {
        let got = lang_outcome(
            Ok(Err(anyhow::anyhow!("spawn failed: no such binary"))),
            "kotlin",
            Duration::from_secs(8),
        );
        assert!(
            got.is_none(),
            "a server that could not answer is not covering its files"
        );
    }

    /// The arm the old code destroyed: it returned `Ok(Vec::new())` here, making a
    /// timeout byte-identical to the case above it. This assertion and
    /// `an_empty_but_successful_answer_leaves_the_language_covered` must disagree, and
    /// under the old mapping they could not.
    #[tokio::test]
    async fn a_timed_out_server_leaves_the_language_uncovered() {
        let got = lang_outcome(Err(real_elapsed().await), "rust", Duration::from_secs(8));
        assert!(
            got.is_none(),
            "a budget-exceeded language must be uncovered, not silently empty"
        );
    }

    /// The pair above, stated as the one property that matters, so a reader does not have
    /// to infer it from three separate tests: same empty result set, opposite verdict.
    #[tokio::test]
    async fn the_timeout_and_the_empty_answer_are_distinguishable() {
        let timed_out = lang_outcome(Err(real_elapsed().await), "rust", Duration::from_secs(8));
        let answered_empty = lang_outcome(Ok(Ok(Vec::new())), "rust", Duration::from_secs(8));
        assert_ne!(
            timed_out.is_some(),
            answered_empty.is_some(),
            "these two produced the same empty symbol list and MUST NOT be the same value"
        );
    }
}

/// The adaptive per-language budget and the text prefilter of `search_project_symbols`.
#[cfg(test)]
mod project_search_cost_tests {
    use super::{
        name_prefilter_needle, LspLegHealth, LANG_START_FAILURE_COOLDOWN, LANG_TIMEOUT_MEMORY,
        SHORT_LANG_BUDGET,
    };
    use std::time::{Duration, Instant};

    const FULL: Duration = Duration::from_secs(8);

    #[test]
    fn a_language_never_seen_to_time_out_gets_the_full_budget() {
        let h = LspLegHealth::default();
        assert_eq!(h.budget("rust", Instant::now(), FULL), FULL);
    }

    #[test]
    fn a_full_budget_timeout_shortens_the_next_budget_until_the_memory_expires() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_timeout("rust", true, t0);
        assert_eq!(
            h.budget("rust", t0 + Duration::from_secs(1), FULL),
            SHORT_LANG_BUDGET
        );
        assert_eq!(
            h.budget("rust", t0 + LANG_TIMEOUT_MEMORY, FULL),
            FULL,
            "after the memory window one full-budget call must probe the server again"
        );
        assert_eq!(
            h.budget("kotlin", t0, FULL),
            FULL,
            "another language is unaffected"
        );
    }

    /// Without this, a server that needs 3 s would time out at 1.5 s, refresh the window,
    /// and never be given its full budget again.
    #[test]
    fn a_short_budget_timeout_does_not_refresh_the_window() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_timeout("rust", true, t0);
        h.note_timeout("rust", false, t0 + Duration::from_secs(200));
        assert_eq!(
            h.budget("rust", t0 + LANG_TIMEOUT_MEMORY, FULL),
            FULL,
            "the window still ends 300 s after the FULL-budget timeout"
        );
    }

    #[test]
    fn an_answer_restores_the_full_budget() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_timeout("rust", true, t0);
        h.note_answer("rust");
        assert_eq!(h.budget("rust", t0, FULL), FULL);
    }
    #[test]
    fn a_language_that_never_failed_to_start_is_not_in_the_cooldown() {
        let h = LspLegHealth::default();
        assert!(!h.in_start_cooldown("kotlin", Instant::now()));
    }

    #[test]
    fn a_start_failure_opens_a_cooldown_that_outlasts_the_sixty_second_breaker_window() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_start_failure("kotlin", t0);
        // The breaker forgets a failure after 60 s; the cooldown must still hold there.
        assert!(h.in_start_cooldown("kotlin", t0 + Duration::from_secs(90)));
        let just_before = t0 + LANG_START_FAILURE_COOLDOWN - Duration::from_secs(1);
        assert!(h.in_start_cooldown("kotlin", just_before));
        assert!(!h.in_start_cooldown("kotlin", t0 + LANG_START_FAILURE_COOLDOWN));
    }

    #[test]
    fn a_start_failure_inside_the_cooldown_does_not_extend_it() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_start_failure("kotlin", t0);
        h.note_start_failure("kotlin", t0 + Duration::from_secs(400));
        assert!(!h.in_start_cooldown("kotlin", t0 + LANG_START_FAILURE_COOLDOWN));
    }

    #[test]
    fn the_cooldown_is_per_key() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_start_failure("kotlin", t0);
        assert!(!h.in_start_cooldown("java", t0));
    }

    #[test]
    fn an_answer_ends_the_start_cooldown() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_start_failure("kotlin", t0);
        h.note_answer("kotlin");
        assert!(!h.in_start_cooldown("kotlin", t0));
    }

    #[test]
    fn the_short_budget_never_exceeds_a_caller_budget_smaller_than_itself() {
        let mut h = LspLegHealth::default();
        let t0 = Instant::now();
        h.note_timeout("rust", true, t0);
        let tiny = Duration::from_millis(200);
        assert_eq!(h.budget("rust", t0, tiny), tiny);
    }

    #[test]
    fn only_an_identifier_shaped_last_segment_becomes_a_needle() {
        assert_eq!(
            name_prefilter_needle("parse_bool_param"),
            Some("parse_bool_param")
        );
        assert_eq!(name_prefilter_needle("container/member"), Some("member"));
        assert_eq!(
            name_prefilter_needle(""),
            None,
            "an empty pattern matches everything"
        );
        assert_eq!(name_prefilter_needle("a/"), None, "an empty last segment");
        assert_eq!(
            name_prefilter_needle("impl foo for bar"),
            None,
            "a spaced pattern can match a name the text spells differently"
        );
        assert_eq!(name_prefilter_needle("op<t>"), None);
        assert_eq!(
            name_prefilter_needle("größe"),
            None,
            "non-ASCII is left to the parser"
        );
        assert_eq!(
            name_prefilter_needle("card-grid"),
            Some("card-grid"),
            "a hyphen is literal in the CSS and HTML names that hold one"
        );
    }

    /// The one extractor-synthesized name. If a needle derived from it were absent from the
    /// text, the prefilter would drop a symbol the unfiltered pass finds.
    #[test]
    fn the_synthesized_kotlin_companion_name_still_appears_in_the_lowercased_text() {
        let src = "class Foo {\n    companion object {\n        fun make() = 1\n    }\n}\n";
        let path = std::path::Path::new("Foo.kt");
        let symbols = crate::ast::extract_symbols_from_text(src, path).expect("kotlin parses");
        let mut names = Vec::new();
        fn walk(s: &[crate::symbol_model::SymbolInfo], out: &mut Vec<String>) {
            for x in s {
                out.push(x.name.to_lowercase());
                walk(&x.children, out);
            }
        }
        walk(&symbols, &mut names);
        assert!(
            names.iter().any(|n| n == "companion"),
            "fixture must exercise the synthesized name; got {names:?}"
        );
        assert!(src
            .to_lowercase()
            .contains(name_prefilter_needle("companion").unwrap()));
    }
}

/// The phases of a project search that have no `.await` of their own: they run off the async
/// worker, and they stop when the search is dropped. No test here waits on a clock.
/// docs/boxes/quality/frictions/2026-12-30-symbols-the-5-s-limit-of-the-pointer-search-after-a-zero.md
#[cfg(test)]
mod blocking_phase_tests {
    use super::super::tests::path_scoped_ctx;
    use super::*;
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use std::collections::{BTreeSet, HashSet};
    use std::sync::{mpsc, Mutex};
    use std::time::Duration;

    const FILES: usize = 5;
    /// Long enough that only a hang reaches it, so a broken build fails instead of hanging.
    const HANG: Duration = Duration::from_secs(20);

    /// A project of `FILES` Rust files, each with one function `alpha`.
    fn project() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        for i in 0..FILES {
            std::fs::write(root.join(format!("f{i}.rs")), "fn alpha() {}\n").unwrap();
        }
        (dir, root)
    }

    async fn ctx(root: &std::path::Path) -> ToolContext {
        path_scoped_ctx(root, MockLspProvider::with_client(MockLspClient::new())).await
    }

    async fn pointer(
        ctx: &ToolContext,
        root: &std::path::Path,
        name_ok: &NameMatch,
        limit: Duration,
    ) -> Option<Value> {
        let scope = crate::library::scope::Scope::Project;
        found_elsewhere(ctx, root, "alpha", name_ok, None, &scope, 50, limit).await
    }

    /// A predicate that stops the tree-sitter pass inside its first file until it is released.
    struct Held {
        name_ok: NameMatch,
        /// Woken when the pass is inside its first file.
        entered: Arc<tokio::sync::Notify>,
        release: mpsc::Sender<()>,
        /// The files whose symbols the predicate saw.
        seen: Arc<Mutex<BTreeSet<PathBuf>>>,
        /// Disconnected once every clone of the predicate is gone, so once the pass has ended.
        ended: mpsc::Receiver<()>,
    }

    fn held() -> Held {
        let entered = Arc::new(tokio::sync::Notify::new());
        let (release, released) = mpsc::channel::<()>();
        let (alive, ended) = mpsc::channel::<()>();
        let seen = Arc::new(Mutex::new(BTreeSet::new()));
        let (enter, files, released) = (entered.clone(), seen.clone(), Mutex::new(released));
        let alive = Mutex::new(alive);
        let name_ok: NameMatch = Arc::new(move |sym: &SymbolInfo| {
            let _alive = &alive;
            let first = {
                let mut files = files.lock().unwrap();
                files.insert(sym.file.clone()) && files.len() == 1
            };
            if first {
                enter.notify_one();
                let _ = released.lock().unwrap().recv_timeout(HANG);
            }
            true
        });
        Held {
            name_ok,
            entered,
            release,
            seen,
            ended,
        }
    }

    // mutation: drop the `is_cancelled` look of `next_entry`.
    #[test]
    fn the_project_walk_stops_when_its_token_is_cancelled() {
        let (_dir, root) = project();
        let stop = CancellationToken::new();
        assert_eq!(walk_source_files(&root, &stop).files.len(), FILES);
        stop.cancel();
        assert_eq!(walk_source_files(&root, &stop).files.len(), 0);
    }

    // mutation: drop the `is_cancelled` look of `TreeSitterPass::run`.
    #[test]
    fn the_tree_sitter_pass_stops_at_the_next_file_when_its_token_is_cancelled() {
        let (_dir, root) = project();
        let run = |cancel_in_first_file: bool| {
            let stop = CancellationToken::new();
            let inner = stop.clone();
            let pass = TreeSitterPass {
                files: files_needing_fallback(&walk_source_files(&root, &stop).files),
                needle: Some("alpha".to_string()),
                name_ok: Arc::new(move |_: &SymbolInfo| {
                    if cancel_in_first_file {
                        inner.cancel();
                    }
                    true
                }),
                kind_filter: None,
                include_body: false,
                depth: 0,
                search_pool_cap: 50,
            };
            let mut matches = Vec::new();
            pass.run(&mut HashSet::new(), &mut matches, &stop);
            matches.len()
        };
        assert_eq!(run(false), FILES);
        assert_eq!(run(true), 1, "the file in hand ends, the rest is not read");
    }

    /// The pass is held inside its first file, so only the time limit can end the call. A limit that
    /// ran out before the pass began proves nothing, so it doubles until one ran out inside it.
    // mutation: run `work` inline in `run_blocking_until_dropped`.
    #[tokio::test]
    async fn the_time_limit_ends_the_pointer_search_while_a_file_is_being_parsed() {
        let (_dir, root) = project();
        let ctx = ctx(&root).await;
        let mut limit = Duration::from_millis(1);
        loop {
            let held = held();
            let got = pointer(&ctx, &root, &held.name_ok, limit).await;
            let in_a_file = !held.seen.lock().unwrap().is_empty();
            let _ = held.release.send(());
            assert!(got.is_none(), "{got:?}");
            if in_a_file {
                break;
            }
            limit *= 2;
        }

        // The control: the same search with time to finish does name the files.
        let all: NameMatch = Arc::new(|_: &SymbolInfo| true);
        let got = pointer(&ctx, &root, &all, HANG).await.expect("a pointer");
        assert_eq!(got["files"].as_array().unwrap().len(), FILES, "{got}");
    }

    /// The timeout drops the search. The parse in hand ends, and no other file is read.
    // mutation: no drop guard in `run_blocking_until_dropped`.
    #[tokio::test]
    async fn a_dropped_search_stops_the_blocking_pass_it_left_behind() {
        let (_dir, root) = project();
        let ctx = ctx(&root).await;
        let Held {
            name_ok,
            entered,
            release,
            seen,
            ended,
        } = held();

        // One runtime thread: that this arm runs while the pass is held shows that the pass does
        // not hold the async worker.
        tokio::select! {
            got = pointer(&ctx, &root, &name_ok, HANG * 10) => panic!("the pass is held: {got:?}"),
            _ = entered.notified() => {}
        }

        drop(name_ok);
        release.send(()).unwrap();
        assert_eq!(
            ended.recv_timeout(HANG),
            Err(mpsc::RecvTimeoutError::Disconnected),
            "the pass must end"
        );
        assert_eq!(seen.lock().unwrap().len(), 1, "of {FILES} files");
    }

    /// The files of a language that only a server reads are ruled out by their text one by one. A
    /// run of them had no `.await`, so no timeout could stop it. More files than the 128 steps
    /// that tokio lets a task take without a yield, so the first poll cannot finish the run.
    // mutation: read the text with `std::fs::read_to_string` in `search_files`.
    #[tokio::test]
    async fn a_run_of_files_ruled_out_by_their_text_can_be_interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let files: Vec<PathBuf> = (0..200)
            .map(|i| {
                let file = root.join(format!("f{i}.css"));
                std::fs::write(&file, ".beta {}\n").unwrap();
                file
            })
            .collect();
        let ctx = ctx(&root).await;
        let any = |_: &SymbolInfo| true;
        let mut matches = Vec::new();

        let search = search_files(
            &files,
            &ctx,
            &root,
            &any,
            Some("alpha"),
            false,
            0,
            None,
            HANG,
            &mut matches,
        );

        tokio::select! {
            biased;
            _ = search => panic!("the run finished in one poll"),
            _ = std::future::ready(()) => {}
        }
    }

    /// Each walk of a `symbols` call runs off the async worker and ends when the call is dropped.
    // mutation: walk with a token of its own, or without `run_blocking_until_dropped`, in
    // `search_project_symbols`, `search_files_restricted`, `search_library_symbols`,
    // `resolve_glob_for` or `list_overview`.
    #[test]
    fn a_dropped_search_stops_its_walk() {
        for (input, walks_library) in [
            (json!({ "name": "alpha" }), false),
            (json!({ "name": "alpha", "path": "src" }), false),
            (json!({ "name": "alpha", "scope": "libraries" }), true),
            (json!({ "name": "alpha", "path": "src/**/*.rs" }), false),
            (json!({ "path": "src/**/*.rs" }), false),
            (json!({ "path": "src" }), false),
            (json!({ "path": "src", "scope": "libraries" }), true),
        ] {
            let (_dir, root) = project();
            let (_lib_dir, lib_root) = project();
            std::fs::create_dir(root.join("src")).unwrap();
            // The server finds the name: after a zero, the pointer search walks too, and its walk
            // would be held in place of one that cannot stop.
            let mut mock = MockLspClient::new();
            for i in 0..FILES {
                let file = root.join(format!("src/g{i}.rs"));
                std::fs::write(&file, "fn alpha() {}\n").unwrap();
                mock = mock.with_symbols(file.clone(), alpha_in(&file));
            }
            let walked = if walks_library { &lib_root } else { &root };
            let entries = crate::tools::blocking::held_walk::entries_after_a_drop(walked, async {
                let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(mock)).await;
                register_library(&ctx, &lib_root).await;
                Symbols.call(input.clone(), &ctx).await
            });
            assert_eq!(entries, 1, "{input}: the walk went on after the drop");
        }
    }

    // mutation: list the project whatever the scope is, in `list_overview`.
    #[tokio::test]
    async fn a_directory_overview_of_the_libraries_lists_no_project_file() {
        let (_dir, root) = project();
        let (_lib_dir, lib_root) = project();
        let ctx = ctx(&root).await;
        register_library(&ctx, &lib_root).await;
        let input = json!({ "path": ".", "scope": "libraries" });
        let got = Symbols.call(input, &ctx).await.unwrap();
        let files: Vec<&str> = got["files"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["file"].as_str().unwrap())
            .collect();
        assert_eq!(files.len(), FILES, "{got}");
        assert!(files.iter().all(|f| f.starts_with("lib:lib/")), "{got}");
    }

    async fn register_library(ctx: &ToolContext, lib_root: &std::path::Path) {
        let mut inner = ctx.agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "lib".to_string(),
            lib_root.to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
    }

    async fn library_search(ctx: &ToolContext, root: &std::path::Path, cap: usize) -> Vec<Value> {
        let name_ok: NameMatch = Arc::new(|s: &SymbolInfo| s.name == "alpha");
        let scope = crate::library::scope::Scope::Libraries;
        let mut matches = Vec::new();
        search_library_symbols(
            ctx,
            root,
            &name_ok,
            None,
            &scope,
            true,
            0,
            cap,
            &mut matches,
        )
        .await
        .unwrap();
        matches
    }

    /// The scan leaves the blocking thread at each file that needs the language server and goes on
    /// after it, so files of both kinds are found, whatever order the walk has.
    // mutation: end the loop of `search_library_symbols` after the first file of the server, or
    // drop its `scan.collect`.
    #[tokio::test]
    async fn a_library_search_goes_on_after_a_file_that_needs_the_language_server() {
        let (_dir, root) = project();
        let (_lib_dir, lib_root) = project();
        let mut mock = MockLspClient::new();
        for i in 0..FILES {
            let css = lib_root.join(format!("s{i}.css"));
            std::fs::write(&css, "alpha {}\n").unwrap();
            mock = mock.with_symbols(css.clone(), alpha_in(&css));
        }
        let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(mock)).await;
        register_library(&ctx, &lib_root).await;

        let found = library_search(&ctx, &root, 50).await;
        let got: BTreeSet<(&str, &str)> = found
            .iter()
            .map(|m| (m["file"].as_str().unwrap(), m["body"].as_str().unwrap()))
            .collect();
        let want: Vec<(String, &str)> = (0..FILES)
            .flat_map(|i| {
                [
                    (format!("lib:lib/f{i}.rs"), "fn alpha() {}"),
                    (format!("lib:lib/s{i}.css"), "alpha {}"),
                ]
            })
            .collect();
        let want: BTreeSet<(&str, &str)> = want.iter().map(|(f, b)| (f.as_str(), *b)).collect();
        assert_eq!(got, want);
        assert_eq!(found.len(), 2 * FILES, "no file is searched twice");
    }

    /// The scan ends once the pool holds more than twice the cap. The two kinds of file are counted
    /// at two places, so each has a library of its own.
    // mutation: drop either look at `pool_is_full`.
    #[tokio::test]
    async fn a_library_search_ends_when_the_pool_is_full() {
        let (_dir, root) = project();
        for ext in ["rs", "css"] {
            let lib_dir = tempfile::tempdir().unwrap();
            let lib_root = std::fs::canonicalize(lib_dir.path()).unwrap();
            let mut mock = MockLspClient::new();
            for i in 0..FILES {
                let file = lib_root.join(format!("f{i}.{ext}"));
                std::fs::write(&file, "fn alpha() {}\n").unwrap();
                mock = mock.with_symbols(file.clone(), alpha_in(&file));
            }
            let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(mock)).await;
            register_library(&ctx, &lib_root).await;
            assert_eq!(library_search(&ctx, &root, 1).await.len(), 3, "{ext}");
        }
    }

    /// The files come out of a hash set, so without a sort the one file that a spent budget still
    /// searches is a chance pick, a new one each time: 1 in 5 per round.
    // mutation: collect the files of the walk without a sort in `search_files_restricted`.
    #[tokio::test]
    async fn a_directory_search_takes_its_files_in_sorted_order() {
        let (_dir, root) = project();
        let mut mock = MockLspClient::new();
        for i in 0..FILES {
            let file = root.join(format!("f{i}.rs"));
            mock = mock.with_symbols(file.clone(), alpha_in(&file));
        }
        let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(mock)).await;
        for _ in 0..20 {
            let mut matches = Vec::new();
            let outcome = search_files_restricted(
                root.to_str().unwrap(),
                &ctx,
                &root,
                &|_: &SymbolInfo| true,
                None,
                false,
                0,
                None,
                Duration::ZERO,
                &mut matches,
            )
            .await
            .unwrap();
            assert!(outcome.cut.is_some());
            assert_eq!(matches.len(), 1);
            let file = matches[0]["file"].as_str().unwrap();
            assert!(file.ends_with("f0.rs"), "{file}");
        }
    }

    /// What a language server answers for a `file` that holds one function `alpha`.
    fn alpha_in(file: &std::path::Path) -> Vec<SymbolInfo> {
        let mut syms =
            crate::ast::extract_symbols_from_text("fn alpha() {}", "x.rs".as_ref()).unwrap();
        syms[0].file = file.to_path_buf();
        syms
    }

    // mutation: turn a panic of `work` into an `Err`, which `found_elsewhere` would swallow.
    #[tokio::test]
    async fn a_panic_in_a_blocking_phase_reaches_the_caller() {
        let task = tokio::spawn(run_blocking_until_dropped(|_| panic!("in the phase")));
        let err: tokio::task::JoinError = match task.await {
            Err(e) => e,
            Ok(done) => {
                let _: anyhow::Result<()> = done;
                panic!("the panic was swallowed")
            }
        };
        assert!(err.is_panic());
    }
}

#[cfg(test)]
mod methods_elsewhere_tests {
    use super::super::tests::path_scoped_ctx;
    use super::*;
    use crate::lsp::mock::{MockLspClient, MockLspProvider};

    const SOURCE: &str = "\
pub struct Foo {
    x: u32,
}

pub struct Plain {
    y: u32,
}

impl Foo {
    pub const SIZE: u32 = 3;
    pub fn new() -> Self {
        Self { x: 1 }
    }
    fn embed(&self) -> u32 {
        self.x
    }
}

impl Drop for Foo {
    fn drop(&mut self) {}
}

pub struct Gen<T>(
    T,
);

impl<T> Gen<T> {
    fn get(&self) {}
}
impl Gen<u32> {
    fn sum(&self) {}
}

mod inner {
    pub struct Foo {
        z: u32,
    }
    impl Foo {
        fn other(&self) {}
    }
}

impl inner::Foo {
    fn more(&self) {}
}
";

    /// Each match of `name` in `SOURCE` as (symbol, members_hint), and the text an agent reads.
    async fn search(input: Value) -> (Vec<(String, Option<String>)>, String) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let file = root.join("a.rs");
        std::fs::write(&file, SOURCE).unwrap();
        let symbols = crate::ast::extract_symbols(&file).unwrap();
        let client = MockLspClient::new().with_symbols(&file, symbols);
        let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(client)).await;
        let got = Symbols.call(input, &ctx).await.unwrap();
        let rows = got["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| {
                (
                    m["symbol"].as_str().or(m["name"].as_str()).unwrap().into(),
                    m["members_hint"].as_str().map(str::to_string),
                )
            })
            .collect();
        (rows, Symbols.format_compact(&got).unwrap())
    }

    /// A Rust type holds no methods, so its body alone does not answer "what does it do". The
    /// answer names them with their lines, and the call that gives one.
    #[tokio::test]
    async fn a_type_names_its_methods_and_the_call_for_one() {
        for body in [json!(true), Value::Null] {
            let mut input = json!({ "name": "Foo", "path": "a.rs" });
            if !body.is_null() {
                input["include_body"] = body.clone();
            }
            let (rows, text) = search(input).await;
            let hint = |symbol: &str| {
                rows.iter()
                    .find(|(s, _)| s == symbol)
                    .and_then(|(_, h)| h.clone())
                    .unwrap_or_else(|| panic!("no hint on {symbol}: {rows:?}"))
            };
            let outer = hint("Foo");
            assert_eq!(
                outer,
                "methods in this file: new 11-13, embed 14-16, drop 20; \
                 symbols(name=\"Foo/<method>\", path=\"a.rs\", include_body=true)"
            );
            assert!(
                hint("inner/Foo")
                    .starts_with("methods in this file: other 39, inner::Foo/more 44; symbols(name=\"inner/Foo/<method>\""),
                "{rows:?}"
            );
            assert!(text.contains(&outer), "{text}");
        }
        // The named call works as written.
        let (_, text) =
            search(json!({ "name": "Foo/embed", "path": "a.rs", "include_body": true })).await;
        assert!(text.contains("self.x"), "{text}");
    }

    /// The calls work against the paths of the parser and against those of a language server.
    #[tokio::test]
    async fn a_generic_type_names_its_methods_and_calls_that_work() {
        let (rows, _) =
            search(json!({ "name": "Gen", "path": "a.rs", "include_body": true })).await;
        assert_eq!(
            rows[0].1.as_deref().unwrap(),
            "methods in this file: get 28, Gen<u32>/sum 31; \
             symbols(name=\"Gen<T>/<method>\", path=\"a.rs\", include_body=true)"
        );
        for (call, server_path, body) in [
            ("Gen<T>/get", "impl<T> Gen<T>/get", "fn get(&self)"),
            ("Gen<u32>/sum", "impl Gen<u32>/sum", "fn sum(&self)"),
        ] {
            let input = json!({ "name": call, "path": "a.rs", "include_body": true });
            let (_, text) = search(input).await;
            assert!(text.contains(body), "{text}");

            let mut sym = crate::ast::extract_symbols_from_text("fn x() {}", "a.rs".as_ref())
                .unwrap()
                .remove(0);
            sym.name_path = server_path.into();
            assert!(
                crate::symbol::query::symbol_name_matches(&sym, call),
                "{call}"
            );
        }
    }

    /// An enum too long to inline shows its variants; the line about its methods joins that hint.
    /// A Java enum holds its methods, so its body answers and there is no line.
    #[test]
    fn a_long_enum_keeps_its_hint_and_a_type_that_holds_its_methods_gets_no_line() {
        let dir = tempfile::tempdir().unwrap();
        let variants: String = (0..90).map(|i| format!("    V{i},\n")).collect();
        let rust = format!("enum Big {{\n{variants}}}\nimpl Big {{\n    fn go(&self) {{}}\n}}\n");
        std::fs::write(dir.path().join("big.rs"), rust).unwrap();
        let java = "enum Held {\n    A;\n    void go() {}\n}\n";
        std::fs::write(dir.path().join("Held.java"), java).unwrap();
        let line = |file: &str, name: &str, end: u64| {
            let mut found = vec![json!({
                "name": name, "symbol": name, "kind": "Enum",
                "file": file, "start_line": 1, "end_line": end,
            })];
            focus_single_symbol(&mut found, dir.path());
            name_methods_outside_the_body(&mut found, name, dir.path());
            found[0]["members_hint"].as_str().map(str::to_string)
        };
        let big = line("big.rs", "Big", 92).unwrap();
        assert!(big.contains("90 direct members"), "{big}");
        assert!(big.contains("methods in this file: go 94; "), "{big}");
        let held = crate::ast::extract_symbols(&dir.path().join("Held.java")).unwrap();
        assert!(
            !held[0].children.is_empty(),
            "the parser sees the method: {held:?}"
        );
        assert_eq!(line("Held.java", "Held", 4), None);
    }

    /// gopls gives a named type that is not a struct the kind `Class`; its methods stand outside.
    #[test]
    fn a_go_type_that_is_not_a_struct_names_its_methods() {
        let dir = tempfile::tempdir().unwrap();
        let go =
            "package a\n\ntype Level int\n\nfunc (l Level) Name() string {\n\treturn \"\"\n}\n";
        std::fs::write(dir.path().join("a.go"), go).unwrap();
        let mut found = vec![json!({
            "name": "Level", "symbol": "Level", "kind": "Class",
            "file": "a.go", "start_line": 3, "end_line": 3,
        })];
        name_methods_outside_the_body(&mut found, "Level", dir.path());
        let hint = found[0]["members_hint"].as_str().unwrap();
        assert!(
            hint.starts_with("methods in this file: Name 5-7; "),
            "{hint}"
        );
    }

    /// Nothing to add: a type with no methods, a method, and a name that only contains the query.
    #[tokio::test]
    async fn no_methods_line_where_it_does_not_answer_the_query() {
        for name in ["Plain", "embed", "Fo"] {
            let (rows, _) = search(json!({ "name": name, "path": "a.rs" })).await;
            assert!(!rows.is_empty(), "{name}");
            assert!(rows.iter().all(|(_, h)| h.is_none()), "{name}: {rows:?}");
        }
    }

    /// Regression for quality/bugs/2026-12-30-symbols-an-impl-header-over-several-lines-puts-raw-newlines:
    /// a multi-line `impl<A, B> Multi<\n A,\n B,\n>` header collapses its whitespace onto one line,
    /// and the named calls find each method against both the AST and a language server.
    #[tokio::test]
    async fn a_multiline_impl_header_keeps_its_methods_line_on_one_line_and_its_calls_work() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let file = root.join("multi.rs");
        let src = "\
pub struct Multi<A, B>(A, B);

impl<
    A,
    B,
>
    Multi<
        A,
        B,
    >
{
    fn build(&self) -> u32 {
        1
    }
}

impl Multi<
    u32,
    u32,
> {
    fn sum(&self) -> u32 {
        2
    }
}
";
        std::fs::write(&file, src).unwrap();
        let symbols = crate::ast::extract_symbols(&file).unwrap();
        let client = MockLspClient::new().with_symbols(&file, symbols);
        let ctx = path_scoped_ctx(&root, MockLspProvider::with_client(client)).await;

        let got = Symbols
            .call(
                json!({ "name": "Multi", "path": "multi.rs", "include_body": true }),
                &ctx,
            )
            .await
            .unwrap();
        let hint = got["symbols"][0]["members_hint"].as_str().unwrap();
        assert!(!hint.contains('\n'), "raw newline in hint: {hint:?}");
        assert_eq!(
            hint,
            "methods in this file: build 12-14, Multi<u32, u32>/sum 21-23; \
             symbols(name=\"Multi<A, B>/<method>\", path=\"multi.rs\", include_body=true)"
        );

        for (call, server_path, body) in [
            (
                "Multi<A, B>/build",
                "impl<A, B> Multi<A, B>/build",
                "fn build(&self)",
            ),
            (
                "Multi<u32, u32>/sum",
                "impl Multi<u32, u32>/sum",
                "fn sum(&self)",
            ),
        ] {
            let method = Symbols
                .call(
                    json!({ "name": call, "path": "multi.rs", "include_body": true }),
                    &ctx,
                )
                .await
                .unwrap();
            let text = Symbols.format_compact(&method).unwrap();
            assert!(text.contains(body), "{call}: {text}");

            let mut sym = crate::ast::extract_symbols_from_text("fn x() {}", "multi.rs".as_ref())
                .unwrap()
                .remove(0);
            sym.name_path = server_path.into();
            assert!(
                crate::symbol::query::symbol_name_matches(&sym, call),
                "{call} vs {server_path}"
            );
        }
    }
}
