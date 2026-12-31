//! `grep` tool and related format helpers.

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use anyhow::Result;
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;

use super::format::{insert_below_header, overflow_head};
use super::{optional_bool_param, optional_u64_param, OutputForm, Tool, ToolContext};
use crate::error::RecoverableError;
use crate::tools::blocking::{next_entry, run_blocking_until_dropped};
use crate::usage::completeness_cause::Cause;
use crate::util::fs::display_path;

// ── grep ───────────────────────────────────────────────────────

/// Wall-clock ceiling for one filesystem walk, in milliseconds. A search rooted at a
/// parent of many repositories ran 386 s and one rooted at `$HOME` 135 s, because
/// nothing bounded the walk by time (docs/issues/2026-10-30-grep-has-no-wall-clock-budget-
/// so-a-search-rooted-above-the-project-ran-for-6-minutes.md). Every other call in the
/// usage sample finished in under 7 s.
// cap-class: RESULT_CAP grep.walk_budget — probed
const DEFAULT_WALK_BUDGET_MS: u64 = 20_000;

/// The walk's clock. `expired` is polled once per walk entry; when it fires the walk
/// stops and `cut_notice` names where and why, so a partial result never reads as a
/// complete one (docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md).
struct WalkClock {
    start: std::time::Instant,
    budget: std::time::Duration,
    cut_notice: Option<String>,
}

impl WalkClock {
    fn new(budget_ms: u64) -> Self {
        Self {
            start: std::time::Instant::now(),
            budget: std::time::Duration::from_millis(budget_ms),
            cut_notice: None,
        }
    }

    /// True once the budget is spent. Records the notice on the first expiry.
    fn expired(
        &mut self,
        at: &std::path::Path,
        files_read: usize,
        search_path: &std::path::Path,
    ) -> bool {
        if self.cut_notice.is_some() {
            return true;
        }
        if self.start.elapsed() < self.budget {
            return false;
        }
        self.cut_notice = Some(format!(
            "walk cut: the {} ms wall-clock budget ran out after {} files were read, while \
             walking {} under {}. Results cover only the part already walked; a missing match \
             proves nothing about the rest. Narrow `path` or `glob` (skip build and dependency \
             directories), or raise `time_budget_ms`.",
            self.budget.as_millis(),
            files_read,
            display_path(at),
            display_path(search_path),
        ));
        true
    }
}

/// How many leading bytes decide "looks binary": a NUL inside this window marks the file binary,
/// a NUL at this offset or later does not. A contract, not a tuning knob — see
/// `binary_sniff_window_is_exactly_the_first_8192_bytes`.
const BINARY_SNIFF_BYTES: usize = 8192;

/// The largest file `grep` reads, in bytes. A text file was read whole with no bound, so one
/// huge log held its whole size in memory and spent its whole read time past the walk's
/// wall-clock check, which fires once per file (docs/issues/archive/2026-11-09-grep-time-budget-is-
/// polled-per-file-so-one-large-text-file-overruns-it.md). A file over this is not searched:
/// it is counted in `skipped_large` and the rendered text names the count, so a missing match
/// is never read as "searched and absent". The value is a judgment, not a measurement: it is
/// far above any source file, and a read of it takes about 0.1 s (600 MB measured at 0.5 s).
// cap-class: RESULT_CAP grep.max_file_bytes — probed
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// What reading one candidate file produced.
#[derive(Debug, PartialEq, Eq)]
enum FileRead {
    /// The whole file, which looked like text and was within `MAX_FILE_BYTES`.
    Text(Vec<u8>),
    /// A NUL inside the sniff window: the caller counts it in `skipped_binary`.
    Binary,
    /// Over `MAX_FILE_BYTES`: the caller counts it in `skipped_large`.
    TooLarge,
}

/// Read a whole file unless it looks binary or is over `max_bytes`. The sniff comes first, so a
/// large binary still counts as binary and costs one window. `declared_len` is the length the
/// file system reports; the read is bounded by `max_bytes` too, because a growing file or a
/// `/proc` entry can report less than it holds.
fn read_unless_binary<R: std::io::Read>(
    mut r: R,
    declared_len: Option<u64>,
    max_bytes: u64,
) -> std::io::Result<FileRead> {
    use std::io::Read as _;
    // Sniff first: a binary file then costs one window, not its whole size.
    let mut bytes = Vec::new();
    (&mut r)
        .take(BINARY_SNIFF_BYTES as u64)
        .read_to_end(&mut bytes)?;
    if bytes.contains(&0) {
        return Ok(FileRead::Binary);
    }
    if declared_len.is_some_and(|n| n > max_bytes) {
        return Ok(FileRead::TooLarge);
    }
    // One byte past the cap is enough to know the file is over it, and it bounds the memory.
    let room = (max_bytes + 1).saturating_sub(bytes.len() as u64);
    r.take(room).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max_bytes {
        return Ok(FileRead::TooLarge);
    }
    Ok(FileRead::Text(bytes))
}

fn read_path_unless_binary(path: &std::path::Path) -> std::io::Result<FileRead> {
    let file = std::fs::File::open(path)?;
    let declared_len = file.metadata().ok().map(|m| m.len());
    read_unless_binary(file, declared_len, MAX_FILE_BYTES)
}

pub struct Grep;

#[async_trait::async_trait]
impl Tool for Grep {
    fn name(&self) -> &str {
        "grep"
    }

    /// `output_mode` is answered by name in `refuse_native_keys_that_change_the_result`, so the
    /// generic "not applied" note would contradict it ("understood as mode=\"files\"").
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["output_mode"]
    }

    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::read_only_closed()
    }

    fn description(&self) -> &str {
        "Regex search across files. Source hits carry their enclosing symbol. With [concept_search] enabled, a concept-shaped pattern also gets search_by_description hits in a second block."
    }

    fn concept_event(
        &self,
        input: &Value,
        root: Option<&std::path::Path>,
    ) -> Option<crate::concept_search::Pending> {
        crate::concept_search::pending_from_grep_input(input, root)
    }

    fn relevant_guide_topic(&self, _result: &Value) -> Option<&str> {
        Some("progressive-disclosure")
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            // No `required` array: `pattern` is MANDATORY but is the canonical of two
            // declared aliases (`query`, `regex` — see param_aliases() below), and a
            // validating client checks `input_schema` BEFORE the server runs
            // `normalize_params`. Naming it here would reject `grep(query="foo")`
            // client-side — the exact call the aliases exist to repair. The obligation
            // moved into `pattern`'s own description, and it is still ENFORCED at
            // runtime by `require_str_param_or` in call(). Pinned registry-wide by
            // `no_declared_alias_canonicalises_to_a_required_param` (src/server.rs).
            "properties": {
                "pattern": { "type": "string", "description": "REQUIRED. Regex pattern" },
                "path": { "type": "string", "description": "File or directory (default: project root)" },
                "limit": { "type": "integer", "default": 50, "description": "Max matching lines" },
                "context_lines": { "type": "integer", "default": 0, "description": "Context lines before/after each match (max 20). Adjacent matches merge." },
                "ignore_case": { "type": "boolean", "default": false, "description": "Case-insensitive match" },
                "whole_word": { "type": "boolean", "default": false, "description": "Match whole words only (\\b boundaries)" },
                "glob": { "type": ["string", "array"], "description": "Restrict to files matching glob(s), e.g. \"*.rs\" or [\"src/**\", \"*.md\"]" },
                "include_hidden": { "type": "boolean", "default": false, "description": "Also search hidden files/dirs (dotfiles, .github/)" },
                "mode": { "type": "string", "enum": ["lines", "files"], "default": "lines", "description": "\"files\" (= native output_mode count/files_with_matches): ranked files + counts, no lines" },
                "time_budget_ms": { "type": "integer", "description": "Walk wall-clock ms (default 20000)" }
            }
        })
    }

    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        // `query`/`regex` join the path family: agents reach for either name when
        // they mean `pattern` (grep/ripgrep muscle memory). This was previously a
        // SILENT repair inside `call()` via `require_str_param_or` — no
        // `corrections` note, so a caller who typed `regex=` never learned the
        // canonical name. Declaring it here runs it through the same dispatch-level
        // `normalize_params` as the path aliases, which DOES announce it.
        //
        // LOAD-BEARING, and NOT `crate::fs::PATH_PARAM_ALIAS_MAP`: the pairs after
        // the three path names are exactly the ones that constant does not carry. The
        // `require_str_param_or` fallback in `call()` below stays — direct-`call()`
        // tests bypass `call_content`'s normalization boundary entirely, so it is
        // their only resolver for `query`/`regex`.
        &[
            ("file_path", "path"),
            ("relative_path", "path"),
            ("file", "path"),
            ("query", "pattern"),
            ("regex", "pattern"),
            // Claude Code's native Grep spells these differently. Dropped silently,
            // `-i` ran the search case-sensitive and a context flag returned bare
            // lines (2026-10-24 sweep; archived bug 2026-10-24-grep-silently-drops-native-grep-parameters).
            // `-A`/`-B` map to the same key: `context_lines` is symmetric, so the
            // result is a superset of what was asked for, never fewer lines.
            ("-i", "ignore_case"),
            ("-C", "context_lines"),
            ("-A", "context_lines"),
            ("-B", "context_lines"),
            ("context", "context_lines"),
        ]
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
        // Second layer: redundant for direct MCP calls now that `param_aliases()`
        // above normalizes `query`/`regex` before this runs, but direct-`call()`
        // tests bypass that boundary — see the comment on `param_aliases()`.
        let pattern = super::require_str_param_or(&input, "pattern", &["query", "regex"])?;
        // Lines are matched one at a time, so a pattern that holds a newline can never
        // match. It used to answer a bare "0 matches". Albert's finding A-015.
        if pattern.contains('\n') {
            return Err(RecoverableError::with_hint(
                "the pattern holds a newline, and grep matches one line at a time",
                "A pattern with a newline can never match. Search for one line of the \
                 text, or for its first and last lines in two calls. To read a range of \
                 lines, use read_file(path, start_line, end_line).",
            )
            .into());
        }
        let raw_path = strip_buffer_ref_quotes(
            input["path"]
                .as_str()
                .or_else(|| {
                    crate::fs::PATH_PARAM_ALIASES
                        .iter()
                        .find_map(|a| input.get(*a).and_then(|v| v.as_str()))
                })
                .unwrap_or("."),
        );

        // Buffer ref (@tool_*, @cmd_*, @file_*): search the cached content
        // instead of treating the ref as a filesystem path. A buffer has no per-file shape.
        refuse_native_keys_that_change_the_result(&input, !raw_path.starts_with('@'))?;
        if raw_path.starts_with('@') {
            let mut input = input.clone();
            input["path"] = serde_json::json!(raw_path);
            return grep_in_buffer(&input, ctx).await;
        }

        let project_root = ctx
            .agent
            .project_root_for(ctx.workspace_override.as_deref())
            .await;
        let security = ctx
            .agent
            .security_config_for(ctx.workspace_override.as_deref())
            .await;
        let search_path = crate::util::path_security::validate_read_path(
            raw_path,
            project_root.as_deref(),
            &security,
        )?;
        refuse_missing_path(raw_path, &search_path, ctx).await?;
        let max = requested_limit(&input);
        let context_lines = optional_u64_param(&input, "context_lines")
            .unwrap_or(0)
            .min(20) as usize;
        // Simple mode oversamples so `cap_grouped` has something to choose from; context
        // mode returns blocks flat and must stop at what was asked for. BL-31.
        let collect_limit = if context_lines == 0 {
            max.saturating_mul(COLLECTION_OVERSAMPLE)
        } else {
            max
        };
        // `optional_bool_param` also accepts the string "true"/"false": 31 of the 82
        // `-i` calls in the 2026-10-24 sweep sent a string, which `as_bool` rejects.
        let ignore_case = optional_bool_param(&input, "ignore_case").unwrap_or(false);
        let whole_word = optional_bool_param(&input, "whole_word").unwrap_or(false);
        let include_hidden = optional_bool_param(&input, "include_hidden").unwrap_or(false);
        let (files_mode, output_mode_note) = resolve_output_mode(&input);
        let globs = parse_globs(&input);
        // An absolute glob outside the search root can never match a candidate this walk
        // yields, so without this the call returns a confident `0 matches` about a file it
        // never opened. See unsatisfiable_absolute_glob.
        if let Some(g) = unsatisfiable_absolute_glob(&globs, &search_path) {
            return Err(RecoverableError::with_hint(
                format!(
                    "glob '{}' is an absolute path outside the search root '{}', so it cannot \
                     match anything — glob patterns are filtered against a walk rooted there, \
                     and every candidate starts with that root",
                    g,
                    search_path.display()
                ),
                "To search that file, pass it as path=<absolute path> — `path` resolves the \
                 target directly instead of filtering a walk, and works across repos. For \
                 sustained work in another repo, workspace(action=\"activate\", path=…) first.",
            )
            .into());
        }
        let (re, is_literal_fallback) = build_grep_regex(pattern, ignore_case, whole_word)?;
        let mut wb = ignore::WalkBuilder::new(&search_path);
        wb.hidden(!include_hidden).git_ignore(true);
        if !globs.is_empty() {
            let mut ob = ignore::overrides::OverrideBuilder::new(&search_path);
            for g in &globs {
                ob.add(g).map_err(|e| {
                    RecoverableError::with_hint(
                        format!("invalid glob '{g}': {e}"),
                        "globs use gitignore syntax, e.g. \"*.rs\" or \"**/*.md\"",
                    )
                })?;
            }
            wb.overrides(ob.build().map_err(|e| {
                RecoverableError::with_hint(
                    format!("invalid glob set: {e}"),
                    "check the glob patterns",
                )
            })?);
        }
        let walk = FileWalk {
            builder: wb,
            search_path: search_path.clone(),
            budget_ms: optional_u64_param(&input, "time_budget_ms")
                .unwrap_or(DEFAULT_WALK_BUDGET_MS),
        };
        if files_mode {
            let (counts, report) =
                run_blocking_until_dropped(move |stop| count_matches(&walk, &re, stop)).await?;
            let WalkReport {
                audit,
                skipped_binary,
                skipped_large,
                cut_notice,
            } = report;
            let total: usize = counts.values().sum();
            let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
            ranked.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
            let files: Vec<Value> = ranked
                .iter()
                .map(|(f, c)| json!({ "file": f, "count": c }))
                .collect();
            let mut r = json!({ "files": files, "total": total, "files_count": ranked.len() });
            if skipped_binary > 0 {
                r["skipped_binary"] = json!(skipped_binary);
            }
            if skipped_large > 0 {
                r["skipped_large"] = json!(skipped_large);
            }
            if let Some(cut) = &cut_notice {
                r["walk_cut"] = json!(cut);
            }
            if total == 0 {
                if let Some((w, cause)) =
                    audit.completeness_warning(&search_path, include_hidden, &globs, skipped_binary)
                {
                    r["completeness_warning"] = json!(w);
                    crate::usage::completeness_cause::record(cause);
                }
            } else if let Some(note) =
                hidden_note::hidden_skip_note(&search_path, include_hidden, &globs)
            {
                r["hidden_skipped"] = json!(note);
            }
            if let Some(n) = &output_mode_note {
                r["output_mode_note"] = json!(n);
            }
            return Ok(r);
        }
        let Collected {
            matches,
            total_match_count,
            hit_cap,
            byte_capped,
            report,
        } = run_blocking_until_dropped(move |stop| {
            let mut found = collect_matches(&walk, &re, context_lines, max, collect_limit, stop);
            // Index-aware hits: attach enclosing symbol when the result set is
            // small (no overflow) and the file is a known source language.
            if context_lines == 0 && !found.hit_cap {
                attach_symbols(&mut found.matches, stop);
            }
            found
        })
        .await?;
        let WalkReport {
            audit,
            skipped_binary,
            skipped_large,
            cut_notice,
        } = report;

        // In context mode, matches contains merged blocks — fewer than total_match_count
        // (which counts individual matching lines). Report blocks so `total` == `matches.len()`.
        let shown_count = if context_lines > 0 {
            matches.len()
        } else {
            total_match_count
        };

        // Build grouped output (simple mode) or keep flat (context mode).
        let mut result = if context_lines == 0 {
            use crate::tools::file_group::{cap_grouped, group_by_file, groups_to_json};
            // Named for what it is: a cap on the NUMBER of matches. It was called
            // `budget`, which reads as a size bound and is how a `limit: 40` search
            // came to emit 4.4M tokens.
            //
            // This budget is `max`, while collection ran to `collect_limit` — the two
            // are deliberately DIFFERENT now. While they were equal, `cap_grouped`
            // early-returned on `budget >= total` every single time and its
            // file-diversity round-robin was unreachable from grep. BL-31.
            let max_matches = max;
            // Rank the narrowing candidates on the PRE-cap tally, and keep owned
            // copies so the borrow ends before `cap_grouped` takes `matches`.
            //
            // These used to be read off `group_by_file(&visible)` — the post-cap set —
            // which counts what SURVIVED the diversity round-robin rather than what
            // matched. The cap flattens nearly every file to the same small number, so
            // the sort tied almost everything and fell back to path order: one real
            // search offered three files "(3 matches)" each while holding 11, 5 and 18,
            // and never named the file holding 20. Every figure in the hint was wrong
            // and so was the selection.
            // docs/issues/archive/2026-08-17-grep-narrowing-hint-ranks-by-capped-display-count.md
            let precap_groups = group_by_file(&matches);
            let precap_top: Vec<(String, usize)> = precap_groups
                .iter()
                .take(3)
                .map(|g| (g.file.to_string(), g.items.len()))
                .collect();
            let file_totals: std::collections::BTreeMap<String, usize> = precap_groups
                .iter()
                .map(|g| (g.file.to_string(), g.items.len()))
                .collect();
            drop(precap_groups);
            let (visible, total, files) = cap_grouped(matches, max_matches);
            let truncated = hit_cap || total > visible.len();
            let groups = group_by_file(&visible);
            let mut file_groups = groups_to_json(&groups);
            // A per-file count is exact only when collection finished. After an early stop
            // it is a floor, and `(7 of 49)` would print a denominator nobody counted.
            if !hit_cap {
                crate::tools::symbol::references_page::stamp_file_totals(
                    &mut file_groups,
                    &file_totals,
                );
            }
            let mut r = json!({
                "file_groups": file_groups,
                "total": total,
                "files": files,
            });
            if truncated {
                // Pattern 1 (PROGRESSIVE_DISCOVERABILITY.md): concrete + copy-paste-ready.
                // `groups` is already sorted by count desc by group_by_file.
                // A `+` when collection itself stopped early: the pre-cap tally is
                // then a floor for that file too, and a bare number would re-import
                // the same false precision one level down.
                let top: Vec<String> = precap_top
                    .iter()
                    .map(|(file, n)| {
                        let plus = if hit_cap { "+" } else { "" };
                        path_candidate(file, &format!("{n}{plus} matches"))
                    })
                    .collect();
                let narrow = if top.is_empty() {
                    "narrow with a more specific pattern or add path=<file>".to_string()
                } else {
                    format!("narrow with one of: {}", top.join(", "))
                };
                // `max` is BOTH the walk's break threshold (`:81`) and cap_grouped's
                // budget (`:339`), so a collection cap always lands on
                // `visible.len() == total`. Printing "N of N" there emits the exact
                // string a COMPLETE result prints: the reader cannot tell a capped
                // sample from an exhaustive one, and a capped sample that happens to be
                // homogeneous reads as a finding. Never print a denominator the walk
                // never counted.
                // BL-2 / docs/issues/archive/2026-08-15-grep-showing-n-of-n-when-collection-hit-cap.md
                let hint = if hit_cap {
                    let (stopped_at, more) = if byte_capped {
                        (
                            "the output byte budget".to_string(),
                            "raising limit will not help — shorten the matched lines or",
                        )
                    } else {
                        // Name the real threshold. Collection walks to `collect_limit`,
                        // not to `limit`, so "stopped at limit=4" would be false after
                        // BL-31 — though "raise limit" stays the right advice, since
                        // `collect_limit` scales with it.
                        (
                            format!("the candidate cap ({collect_limit}) for limit={max}"),
                            "raise limit, or",
                        )
                    };
                    format!(
                        "Collection stopped at {stopped_at}, so the true total is unknown — \
                         {} matches across {} files is a floor, not a count. \
                         To see more, {more} {narrow}. \
                         Or mode=\"files\" for a per-file count summary.",
                        visible.len(),
                        files
                    )
                } else {
                    // Reachable since BL-31 decoupled the two thresholds: collection
                    // ran to `collect_limit` without stopping early, so every match was
                    // counted and `total` is exact. Printing the denominator here is
                    // honest — which is precisely the condition BL-2 required, not a
                    // relaxation of it.
                    format!(
                        "Showing {} of {} matches across {} files. \
                         To trim, {narrow}. \
                         Or mode=\"files\" for a per-file count summary.",
                        visible.len(),
                        total,
                        files
                    )
                };
                let mut overflow = json!({
                    "shown": visible.len(),
                    "total": total,
                    "hint": hint,
                });
                if hit_cap {
                    // `total` is what the walk collected before stopping, not what
                    // exists. Machine readers need that distinction as much as prose
                    // readers do — `shown == total` alone cannot carry it.
                    overflow["total_is_lower_bound"] = json!(true);
                }
                if byte_capped {
                    // Say WHICH cap fired: "40 of 900 matches" and "stopped at 60KB"
                    // call for different next moves.
                    overflow["reason"] = json!("byte budget");
                    overflow["truncated_bytes"] = json!(true);
                }
                r["overflow"] = overflow;
            }
            r
        } else {
            // Context mode: keep flat matches[], preserve legacy shape for format_grep
            let mut r =
                json!({ "matches": matches, "total": shown_count, "context_lines": context_lines });
            if hit_cap {
                // Derive top files from the flat matches we collected.
                let mut counts: BTreeMap<String, usize> = BTreeMap::new();
                for m in &matches {
                    if let Some(f) = m.get("file").and_then(|v| v.as_str()) {
                        *counts.entry(f.to_string()).or_default() += 1;
                    }
                }
                let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
                ranked.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
                let top: Vec<String> = ranked
                    .iter()
                    .take(3)
                    // `+`: collection stopped early, so the tally is a floor (see simple mode).
                    .map(|(f, n)| path_candidate(f, &format!("{n}+ matches")))
                    .collect();
                let hint = if top.is_empty() {
                    format!(
                        "Showing first {shown_count} matches (cap hit). \
                         Narrow with a more specific pattern or path=<file>."
                    )
                } else {
                    format!(
                        "Showing first {shown_count} matches (cap hit). \
                         Narrow with one of: {} — or use a more specific pattern.",
                        top.join(", ")
                    )
                };
                r["overflow"] = json!({
                    "shown": shown_count,
                    "hint": hint,
                    // Context mode's walk breaks as soon as `total_match_count` reaches
                    // `max` — it never oversamples the way the non-context branch does,
                    // because that oversample only ever feeds `cap_grouped`'s
                    // display-capped file-diversity round-robin (BL-31); context mode has
                    // no equivalent display cap, so widening the walk here would inflate
                    // the RETURNED `matches[]` by the same factor, not just the count.
                    // So `shown_count` is always a floor once `hit_cap` is true — flag
                    // it, matching the non-context branch's own `total_is_lower_bound`.
                    // docs/issues/archive/2026-09-07-grep-context-mode-total-is-the-shown-count-and-the-floor-flag-misses-this-site.md
                    "total_is_lower_bound": true,
                });
            }
            r
        };

        if is_literal_fallback {
            result["mode"] = json!("literal_fallback");
            result["reason"] = json!("pattern was not valid regex — searched as literal text");
        }
        if total_match_count == 0 && crate::util::path_security::is_identifier_pattern(pattern) {
            let name = pattern.split('|').next().unwrap_or(pattern);
            result["suggestion"] = json!(format!(
                "Pattern looks like a symbol name. Consider: \
                 symbols(name='{name}') for declarations, \
                 references(symbol='{name}') for callers."
            ));
        }
        if skipped_binary > 0 {
            result["skipped_binary"] = json!(skipped_binary);
        }
        if skipped_large > 0 {
            result["skipped_large"] = json!(skipped_large);
        }
        if let Some(cut) = &cut_notice {
            result["walk_cut"] = json!(cut);
        }
        if total_match_count == 0 {
            if let Some((w, cause)) =
                audit.completeness_warning(&search_path, include_hidden, &globs, skipped_binary)
            {
                result["completeness_warning"] = json!(w);
                crate::usage::completeness_cause::record(cause);
            }
        } else if let Some(note) =
            hidden_note::hidden_skip_note(&search_path, include_hidden, &globs)
        {
            result["hidden_skipped"] = json!(note);
        }
        if let Some(n) = &output_mode_note {
            result["output_mode_note"] = json!(n);
        }
        Ok(result)
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        Some(format_grep(result))
    }

    fn output_form(&self) -> OutputForm {
        OutputForm::Text
    }
}

// ── format helpers ──────────────────────────────────────────────────────

/// One narrowing candidate of an overflow hint: `path="<file>" (<tally>)`.
///
/// The hint is text a caller copies and runs, and `file` is a real file's path, so it is written as
/// a JSON string literal ([`crate::util::text::json_quote`]): a `"` or `\` in the name would
/// otherwise end the literal early or start an escape, and the candidate would not parse as the
/// argument it claims to be.
pub(crate) fn path_candidate(file: &str, tally: &str) -> String {
    format!("path={} ({tally})", crate::util::text::json_quote(file))
}

/// Whether the OS says that nothing is at `path`: it is not found, a parent is a file, or the name
/// is one that no file can have (too long, or a `*` on Windows). Not `!path.exists()`, which is
/// also true for a path that cannot be examined (a parent without search permission): there the
/// walk runs and its warning names the unreadable entry.
fn is_missing(path: &std::path::Path) -> bool {
    use std::io::ErrorKind;
    std::fs::metadata(path).is_err_and(|e| {
        matches!(
            e.kind(),
            ErrorKind::NotFound | ErrorKind::NotADirectory | ErrorKind::InvalidFilename
        )
    })
}

/// Refuse a search root that does not exist, with the error and the neighbour hint of `symbols`
/// ([`crate::fs::resolve_read_path_for`]). The walk reported it as one unreadable entry, so a
/// misspelled `path` read as an absent pattern.
///
/// `search_path` is `raw_path` resolved. `path` takes no glob, so a missing one that looks like a
/// glob is also told where a glob goes.
async fn refuse_missing_path(
    raw_path: &str,
    search_path: &std::path::Path,
    ctx: &ToolContext,
) -> Result<()> {
    if !is_missing(search_path) {
        return Ok(());
    }
    let Err(err) = crate::fs::resolve_read_path_for(
        &ctx.agent,
        ctx.workspace_override.as_deref(),
        &search_path.to_string_lossy(),
    )
    .await
    else {
        return Ok(());
    };
    match err.downcast::<RecoverableError>() {
        Ok(rec) if crate::fs::is_glob(raw_path) => Err(RecoverableError::with_hint(
            rec.message.clone(),
            format!(
                "`path` takes no glob. If this is one, pass its directory as `path` and the \
                 pattern as `glob`. {}",
                rec.hint().unwrap_or_default()
            ),
        )
        .into()),
        Ok(rec) => Err(rec.into()),
        Err(other) => Err(other),
    }
}

/// How many matching lines this call returns.
///
/// `limit` is `grep`'s own parameter and wins. Without it, a positive `head_limit` — the native
/// `Grep` spelling, passed in 816 calls on this machine — caps
/// the result the same way. Dropping it was not harmless: `head_limit: 12` got up to 50 lines and
/// `head_limit: 80` got 50 where more were asked for. `head_limit: 0` means "no cap" natively, which
/// `grep` cannot give (the cap is what keeps a result inside the output budget), so it keeps the
/// default.
fn requested_limit(input: &Value) -> usize {
    if let Some(limit) = optional_u64_param(input, "limit") {
        return limit as usize;
    }
    // `max_results` is the name an agent guesses for the cap (it is the name of the field inside
    // `OutputGuard`); it means the same as `head_limit`.
    ["head_limit", "max_results"]
        .iter()
        .filter_map(|key| optional_u64_param(input, key))
        .find(|&n| n > 0)
        .map_or(50, |n| n as usize)
}

/// Refuse the native-Grep keys that `grep` cannot honour AND that change the answer.
///
/// An undeclared key used to be dropped without a word. Most of those drops are
/// harmless (`-n` and `-o` return a slightly longer list; `output_mode: "content"` IS the
/// default shape; `head_limit` is honoured by `requested_limit`), so refusing every unknown
/// key would break the common call. These are different: the caller asked for a
/// result `grep` does not produce, and got a confident answer about something else.
///
/// - `multiline: true` — `grep` matches one line at a time, so a pattern that spans
///   lines returned `0 matches` for text that is in the file.
/// - `output_mode` that names no shape `grep` has. `files_with_matches`, `files` and `count`
///   are `mode="files"` ([`resolve_output_mode`]) wherever a walk can produce it
///   (`per_file_shape`); a buffer search cannot.
fn refuse_native_keys_that_change_the_result(input: &Value, per_file_shape: bool) -> Result<()> {
    if optional_bool_param(input, "multiline") == Some(true) {
        return Err(RecoverableError::with_hint(
            "'multiline' is not supported — grep matches one line at a time, so a pattern \
             that spans lines would report 0 matches for text that is in the file",
            "Search for one distinctive line of the block, then read_file the range around \
             it. Nothing was searched.",
        )
        .into());
    }
    if let Some(shape) = input.get("output_mode").and_then(|v| v.as_str()) {
        let known = matches!(shape, "content" | "lines")
            || (per_file_shape && PER_FILE_OUTPUT_MODES.contains(&shape));
        if !known {
            return Err(RecoverableError::with_hint(
                format!("'output_mode' is not a parameter of grep — '{shape}' was not applied"),
                "grep's own spelling is mode=\"files\" (ranked files + per-file counts, no \
                 line content); the default mode=\"lines\" returns the matching lines. \
                 Nothing was searched.",
            )
            .into());
        }
    }
    Ok(())
}

/// The native `output_mode` values that ask for a per-file shape.
const PER_FILE_OUTPUT_MODES: [&str; 3] = ["files_with_matches", "files", "count"];

/// Whether this call is the per-file shape, and the one line saying what was understood.
///
/// `mode` is grep's own spelling and wins when it names a shape grep has (`lines`, `files`);
/// any other value names no shape, so it does not outrank a per-file `output_mode`. Without
/// a winning `mode`, a per-file `output_mode` means `mode="files"` — 64 calls since
/// 2026-11-13 meant exactly that and were refused.
fn resolve_output_mode(input: &Value) -> (bool, Option<String>) {
    let mode = input
        .get("mode")
        .and_then(|v| v.as_str())
        .filter(|m| matches!(*m, "lines" | "files"));
    let native = input
        .get("output_mode")
        .and_then(|v| v.as_str())
        .filter(|s| PER_FILE_OUTPUT_MODES.contains(s));
    match (mode, native) {
        (None, Some(native)) => (
            true,
            Some(format!(
                "output_mode=\"{native}\" is not a parameter of grep — understood as \
                 mode=\"files\" (ranked files + counts, no lines)."
            )),
        ),
        (Some(mode), Some(native)) if mode != "files" => (
            false,
            Some(format!(
                "output_mode=\"{native}\" is not a parameter of grep — ignored, mode=\"{mode}\" \
                 was given."
            )),
        ),
        (mode, _) => (mode == Some("files"), None),
    }
}

pub(super) fn format_grep(val: &Value) -> String {
    let total = val["total"].as_u64().unwrap_or(0) as usize;
    // Bound BEFORE the zero-match early return. A completeness warning exists precisely for the
    // zero case, so appending it further down would leave it invisible exactly where it is the
    // whole point — references.rs paid for that lesson under its BUG 2026-05-21.
    let warning = val.get("completeness_warning").and_then(|v| v.as_str());
    // A buffer that holds only a prefix: the same placement, for the same reason — a zero over a
    // cut buffer is exactly the result that must carry it.
    let mut cut_notices: Vec<&str> = val
        .get("buffer_truncated")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|n| n.as_str()).collect())
        .unwrap_or_default();
    // A walk cut by its wall-clock budget: same placement, same reason — a zero from a walk
    // that did not finish must not read as a zero about the whole tree.
    if let Some(cut) = val.get("walk_cut").and_then(|v| v.as_str()) {
        cut_notices.push(cut);
    }
    // Files over `MAX_FILE_BYTES` were not searched: same placement, same reason — a zero must
    // not read as "searched and absent" for a file that was never opened past its length.
    let large_notice = val
        .get("skipped_large")
        .and_then(|v| v.as_u64())
        .filter(|n| *n > 0)
        .map(|n| {
            format!(
                "{n} file(s) over {} MiB were not searched; a missing match proves nothing about them. To search one, run `rg` on it through `run_command`, which streams the file.",
                MAX_FILE_BYTES / (1024 * 1024)
            )
        });
    if let Some(note) = large_notice.as_deref() {
        cut_notices.push(note);
    }
    // What was understood of a native `output_mode`: same placement, so a zero keeps it.
    if let Some(note) = val.get("output_mode_note").and_then(|v| v.as_str()) {
        cut_notices.push(note);
    }

    if total == 0 {
        let mut out = "0 matches".to_string();
        if let Some(w) = warning {
            out.push_str("\n\nwarning: ");
            out.push_str(w);
        }
        for notice in &cut_notices {
            out.push_str("\n\n");
            out.push_str(notice);
        }
        return out;
    }

    let mut out = String::new();

    if val.get("mode").and_then(|m| m.as_str()) == Some("literal_fallback") {
        // The JSON carries the reason; the one-line render used to drop it, so the caller saw
        // a bare "[literal fallback]" and could not tell that its regex was invalid.
        // Albert's finding A-015.
        out.push_str("[literal fallback] (pattern was not valid regex; searched as literal text) ");
    }

    // Dispatch: file_groups[] → simple mode (new shape).
    //           matches[]    → context mode (legacy shape with start_line items).
    //           files[]      → files mode (per-file ranked counts).
    if let Some(groups) = val["file_groups"].as_array() {
        let files = val["files"].as_u64().unwrap_or(0) as usize;
        // Set only when the walk stopped early, so `total` is a lower bound.
        let total_is_floor = val
            .get("overflow")
            .and_then(|o| o.get("total_is_lower_bound"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        format_search_simple_mode(&mut out, groups, total, files, total_is_floor);
    } else if let Some(flat) = val["matches"].as_array() {
        // Same flag, same reasoning as the `file_groups` branch above: when the
        // walk broke early, `total` (== shown block count here) is a floor, not a
        // fact, and the header is what a reader anchors on — see this function's
        // own comment on `head_extra` placement, and BL-2's original reasoning.
        // Both context-mode construction sites (`grep.rs`'s filesystem walk and
        // `grep_in_buffer`) now set this; this branch previously never read it,
        // so setting it there alone would have changed nothing here.
        let total_is_floor = val
            .get("overflow")
            .and_then(|o| o.get("total_is_lower_bound"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let match_word = match (total, total_is_floor) {
            (_, true) => "matches (capped)",
            (1, false) => "match",
            (_, false) => "matches",
        };
        // `total` counts blocks here, but each file line below counts matching lines. The
        // header takes the file line's unit and names the blocks when the two differ.
        // (FR 2026-11-21: `9 matches` over a file line `(20)`.)
        let match_line_count: usize = flat
            .iter()
            .filter_map(|m| m["match_lines"].as_array())
            .map(Vec::len)
            .sum();
        if match_line_count > 0 && match_line_count != total {
            // More matching lines than blocks, so the line count is at least 2: plural.
            let word = if match_word == "match" {
                "matches"
            } else {
                match_word
            };
            let blocks = if total == 1 { "block" } else { "blocks" };
            out.push_str(&format!("{match_line_count} {word} in {total} {blocks}\n"));
        } else {
            out.push_str(&format!("{total} {match_word}\n"));
        }
        format_search_context_mode(&mut out, flat);
    } else if let Some(files_arr) = val["files"].as_array() {
        let files_count = val["files_count"]
            .as_u64()
            .unwrap_or(files_arr.len() as u64);
        out.push_str(&format!("{total} matches in {files_count} files\n"));
        for f in files_arr {
            let file = f["file"].as_str().unwrap_or("");
            let count = f["count"].as_u64().unwrap_or(0);
            out.push_str(&format!("  {count:>5}  {file}\n"));
        }
        if let Some(sb) = val["skipped_binary"].as_u64() {
            if sb > 0 {
                out.push_str(&format!("  ({sb} binary file(s) skipped)\n"));
            }
        }
    }

    // Overflow and the completeness warning go immediately BELOW the count header, not at
    // the tail. The compact summary is cut from the tail (`truncate_compact`), so a note
    // appended after a long row list is dropped on exactly the results big enough to need
    // it. The header keeps first place because it carries the `capped` marker a reader
    // anchors on — see `format::insert_below_header`. Same lesson as the
    // bound-before-the-early-return care taken for `warning` above, other end of the
    // function.
    let mut head_extra = overflow_head(val);
    if let Some(w) = warning {
        head_extra.push_str(&format!("warning: {w}\n"));
    }
    // Set only on a result with matches (see `grep_hidden_note.rs`): the non-zero half of the
    // warning above, so it takes the same place below the header for the same reason.
    if let Some(h) = val.get("hidden_skipped").and_then(|v| v.as_str()) {
        head_extra.push_str(&format!("{h}\n"));
    }
    for notice in &cut_notices {
        head_extra.push_str(&format!("{notice}\n"));
    }
    insert_below_header(out, &head_extra)
}

fn format_search_simple_mode(
    out: &mut String,
    file_groups: &[Value],
    total: usize,
    files: usize,
    total_is_floor: bool,
) {
    use crate::tools::file_group::{groups_from_json, render_grouped};

    let groups = groups_from_json(file_groups);
    // The header is the line a reader anchors on, and it is read before the overflow
    // hint two lines below. When collection stopped early `total` is a floor, so a
    // bare "N matches in M files" states as fact something the walk never
    // established — the qualifier has to travel with the number.
    let noun = match (total, total_is_floor) {
        (_, true) => "matches (capped)",
        (1, false) => "match",
        (_, false) => "matches",
    };

    let render_item = |item: &Value| -> String {
        let line = item["line"].as_u64().unwrap_or(0);
        let content = item["content"].as_str().unwrap_or("").trim();
        match item["symbol"].as_str() {
            Some(sym) => format!("  {line:>5}: {content}  [{sym}]"),
            None => format!("  {line:>5}: {content}"),
        }
    };

    out.push_str(&render_grouped(&groups, total, files, noun, render_item));
}

fn format_search_context_mode(out: &mut String, matches: &[Value]) {
    use std::collections::HashMap;

    // Precompute per-file match totals so the header can show `file (N)`,
    // matching the simple-mode format for at-a-glance density.
    let mut per_file_total: HashMap<&str, u64> = HashMap::new();
    for m in matches {
        let file = m["file"].as_str().unwrap_or("?");
        let n = m["match_lines"]
            .as_array()
            .map(|a| a.len() as u64)
            .unwrap_or(0);
        *per_file_total.entry(file).or_insert(0) += n;
    }

    let mut current_file: Option<&str> = None;

    for m in matches {
        let file = m["file"].as_str().unwrap_or("?");
        let start_line = m["start_line"].as_u64().unwrap_or(1);
        let content = m["content"].as_str().unwrap_or("");
        let match_lines: std::collections::HashSet<u64> = m["match_lines"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_u64()).collect())
            .unwrap_or_default();

        let same_file = current_file == Some(file);
        if !same_file {
            let count = per_file_total.get(file).copied().unwrap_or(0);
            out.push_str("\n  ");
            out.push_str(file);
            out.push_str(&format!(" ({count})\n"));
            current_file = Some(file);
        } else {
            // Separator between non-overlapping blocks in the same file —
            // ripgrep uses `--` for the same purpose.
            out.push_str("  --\n");
        }

        for (i, line) in content.lines().enumerate() {
            let line_num = start_line + i as u64;
            // Ripgrep convention: `N:` for match line, `N-` for context.
            let sep = if match_lines.contains(&line_num) {
                ':'
            } else {
                '-'
            };
            out.push_str(&format!("  {line_num:>5}{sep} {line}\n"));
        }
    }

    if out.ends_with('\n') {
        out.pop();
    }
}

/// Hint for a regex that failed to compile. The `regex` crate has no
/// look-around, and its error text says so; escaping would not help then.
fn invalid_regex_hint(err: &regex::Error) -> &'static str {
    if err.to_string().contains("look-around") {
        "the regex engine has no look-around (?!…) (?<!…) (?=…) (?<=…) — \
         use two greps, or rewrite the pattern without it"
    } else {
        "patterns are full regex syntax — escape metacharacters like \\( \\. \\[ for literals"
    }
}

/// Build a search regex. Resolves the body (raw regex, or escaped literal when
/// the pattern isn't valid regex and didn't intend to be), then applies
/// whole-word wrapping and case-insensitivity. Returns (regex, is_literal_fallback).
fn build_grep_regex(
    pattern: &str,
    ignore_case: bool,
    whole_word: bool,
) -> Result<(regex::Regex, bool)> {
    let compile = |p: &str| {
        regex::RegexBuilder::new(p)
            .case_insensitive(ignore_case)
            .size_limit(1 << 20)
            .dfa_size_limit(1 << 20)
            .build()
    };
    let (body, is_literal) = match compile(pattern) {
        Ok(_) => (pattern.to_string(), false),
        Err(e) => {
            if super::is_regex_like(pattern) {
                return Err(RecoverableError::with_hint(
                    format!("invalid regex: {e}"),
                    invalid_regex_hint(&e),
                )
                .into());
            }
            (regex::escape(pattern), true)
        }
    };
    let effective = if whole_word {
        format!(r"\b(?:{body})\b")
    } else {
        body
    };
    let re = compile(&effective).map_err(|e| {
        RecoverableError::with_hint(
            format!("invalid pattern after processing: {e}"),
            "with whole_word=true the term is wrapped in \\b(?:…)\\b word boundaries",
        )
    })?;
    Ok((re, is_literal))
}

/// Innermost symbol whose (full) line range contains `line0` (0-indexed).
/// Recurses into children; returns the fully-qualified `name_path`.
fn enclosing_symbol(symbols: &[crate::symbol_model::SymbolInfo], line0: u32) -> Option<String> {
    for s in symbols {
        let start = s.range_start_line.unwrap_or(s.start_line);
        if line0 >= start && line0 <= s.end_line {
            return enclosing_symbol(&s.children, line0).or_else(|| Some(s.name_path.clone()));
        }
    }
    None
}

/// Byte ceiling for a single emitted match (one line, or one merged context block).
///
/// `limit` bounds the NUMBER of matches, which is only a proxy for output size —
/// and the proxy collapses on generated single-line files. Measured 2026-08-16: a
/// real call with `limit: 40` over a `*.json` glob buffered 4,427,639 tokens,
/// because a minified JSON file is one line and forty of them is megabytes.
/// `grep` is fourth by overflow *count* and first by overflow *tokens* by 5.7x.
/// See docs/issues/archive/2026-08-16-grep-limit-bounds-lines-not-bytes.md
// cap-class: RESULT_CAP grep.match_bytes — probed
const MAX_MATCH_BYTES: usize = 2_000;

/// Ceiling on the summed size of all emitted matches. Backstop for the case the
/// per-match clamp cannot reach: many matches, each individually reasonable.
// cap-class: RESULT_CAP grep.total_bytes — probed
const MAX_TOTAL_MATCH_BYTES: usize = 60_000;

/// How many candidate matches simple-mode collection gathers per unit of `limit`
/// before [`cap_grouped`] trims back down to `limit`.
///
/// Collection used to stop at exactly `limit`, which made `cap_grouped`'s
/// file-diversity round-robin **unreachable**: it early-returns when
/// `budget >= total`, and `total` could never exceed the budget. So the capped result
/// was simply the first `limit` matches in filesystem walk order, and the overflow
/// hint's "narrow with one of" list named whichever files the walker happened to reach
/// first rather than the ones with the most matches — measured live, every suggested
/// file held exactly one match, which cannot reduce an already-capped result. BL-31.
///
/// Oversampling changes how many candidates the trimmer chooses *from*; it does not
/// change how many are returned. `MAX_TOTAL_MATCH_BYTES` is deliberately unchanged and
/// remains the authoritative payload bound — a `limit: 40` search once emitted 4.4M
/// tokens, and that was fixed by bounding **bytes**, not by bounding the count. On a
/// heavy corpus the byte budget still stops the walk first.
///
/// Applies to simple mode only. Context mode returns its merged blocks flat, without
/// `cap_grouped`, so oversampling there would return more blocks than were asked for.
const COLLECTION_OVERSAMPLE: usize = 4;

/// Clamp one emitted match to `MAX_MATCH_BYTES`, marking the cut.
///
/// The marker is not decoration. A silently truncated result reads as complete —
/// the same defect class as the buffered-summary bug — so a caller who needs the
/// rest has to be able to see that there is a rest.
fn clamp_match(s: &str) -> String {
    if s.len() <= MAX_MATCH_BYTES {
        return s.to_string();
    }
    // Never split a UTF-8 code point; walk back to the nearest boundary.
    let mut cut = MAX_MATCH_BYTES;
    while cut > 0 && !s.is_char_boundary(cut) {
        cut -= 1;
    }
    format!(
        "{}… [truncated: {} of {} bytes shown]",
        &s[..cut],
        cut,
        s.len()
    )
}

/// Collect `glob` param values (single string or array of strings).
fn parse_globs(input: &Value) -> Vec<String> {
    match input.get("glob") {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

/// The absolute glob that cannot match anything this walk will yield, if there is one.
///
/// `ignore::overrides::OverrideBuilder` matches its patterns against candidates produced
/// by a walk rooted at `search_path`, so an absolute pattern outside that root is
/// **unsatisfiable by construction** — every candidate carries the root as a prefix. The
/// walk then completes normally and reports `0 matches`, which reads as "the pattern is
/// absent" when it means "the target was never visited". A false negative that looks like
/// a finding is worse than an error, because nothing prompts the caller to look again.
///
/// Measured 2026-08-18: a sibling repo's file searched with `glob=<abs path>` returned 0,
/// while the same file and the same pattern searched with `path=<abs path>` returned its
/// 8 matches — `path` resolves the target directly and so escapes the root. The zero also
/// carried the hidden-paths completeness warning, whose suggested remedy
/// (`include_hidden=true`) could not have helped here; naming an unchecked cause ends the
/// search for the real one.
///
/// Negations (`!…`) and relative patterns are not absolute paths and are left alone. An
/// absolute glob *inside* the root is fine — `/…/codescout/src/**/*.rs` shares the prefix,
/// so the walk can yield candidates that match it.
///
/// `docs/issues/archive/2026-08-18-grep-absolute-glob-outside-project-returns-silent-zero.md`.
fn unsatisfiable_absolute_glob(globs: &[String], search_path: &std::path::Path) -> Option<String> {
    globs
        .iter()
        .find(|g| {
            let p = std::path::Path::new(g.as_str());
            if !p.is_absolute() {
                return false;
            }
            // The glob's literal prefix, up to its first wildcard component. A Windows glob and
            // the walk root can spell one directory differently (`\\?\C:\Users\runneradmin` against
            // `C:\Users\RUNNER~1`), so both are compared in their long, marker-free form.
            let literal: std::path::PathBuf = p
                .components()
                .take_while(|c| {
                    !c.as_os_str()
                        .to_string_lossy()
                        .contains(['*', '?', '[', '{'])
                })
                .collect();
            !crate::util::long_path::comparable(&literal)
                .starts_with(crate::util::long_path::comparable(search_path))
        })
        .cloned()
}

/// The file walk of one `grep` call. It owns all it needs, so it can run on a blocking thread.
struct FileWalk {
    builder: ignore::WalkBuilder,
    search_path: std::path::PathBuf,
    budget_ms: u64,
}

/// What a walk covered: the counts and the notice that the answer states beside its matches.
struct WalkReport {
    audit: WalkAudit,
    skipped_binary: usize,
    skipped_large: usize,
    cut_notice: Option<String>,
}

impl FileWalk {
    /// Read each admitted file and give its text to `visit`, until `visit` breaks, the budget is
    /// spent or `stop` is cancelled. The read and the visit of one file are not interrupted.
    fn run(
        &self,
        stop: &CancellationToken,
        mut visit: impl FnMut(&std::path::Path, &str) -> ControlFlow<()>,
    ) -> WalkReport {
        let mut audit = WalkAudit::default();
        let mut skipped_binary = 0usize;
        let mut skipped_large = 0usize;
        // Made here, not by the caller, so a wait for a free thread is not charged to the walk.
        let mut clock = WalkClock::new(self.budget_ms);
        let mut walker = self.builder.build();
        while let Some(entry) = next_entry(&mut walker, stop) {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    audit.errors += 1;
                    tracing::warn!(error = %e, "grep: walk entry unreadable");
                    continue;
                }
            };
            if clock.expired(entry.path(), audit.accepted, &self.search_path) {
                break;
            }
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                continue;
            }
            // Counted here, before the read: this is the point the override has
            // admitted the file, which is what a starved glob is the absence of.
            audit.accepted += 1;
            let bytes = match read_path_unless_binary(entry.path()) {
                Ok(FileRead::Text(b)) => b,
                Ok(FileRead::Binary) => {
                    skipped_binary += 1; // looks binary (NUL byte) — skip
                    continue;
                }
                Ok(FileRead::TooLarge) => {
                    skipped_large += 1; // over MAX_FILE_BYTES — skip, and say so
                    continue;
                }
                Err(_) => {
                    audit.errors += 1;
                    continue;
                }
            };
            if visit(entry.path(), &String::from_utf8_lossy(&bytes)).is_break() {
                break;
            }
        }
        WalkReport {
            audit,
            skipped_binary,
            skipped_large,
            cut_notice: clock.cut_notice,
        }
    }
}

/// `mode="files"`: the number of matching lines per file that has one.
fn count_matches(
    walk: &FileWalk,
    re: &regex::Regex,
    stop: &CancellationToken,
) -> (BTreeMap<String, usize>, WalkReport) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let report = walk.run(stop, |path, text| {
        let n = text.lines().filter(|l| re.is_match(l)).count();
        if n > 0 {
            *counts.entry(display_path(path)).or_default() += n;
        }
        ControlFlow::Continue(())
    });
    (counts, report)
}

/// The matches of `mode="lines"`, before the display cap.
struct Collected {
    /// One entry per matching line, or per merged block in context mode.
    matches: Vec<Value>,
    /// Matching lines, in context mode too.
    total_match_count: usize,
    /// Collection stopped early, so the counts are a floor.
    hit_cap: bool,
    /// The cap that stopped it was `MAX_TOTAL_MATCH_BYTES`.
    byte_capped: bool,
    report: WalkReport,
}

/// `mode="lines"`: collect up to `collect_limit` matching lines, or, with `context_lines`, the
/// merged blocks around up to `max` of them.
fn collect_matches(
    walk: &FileWalk,
    re: &regex::Regex,
    context_lines: usize,
    max: usize,
    collect_limit: usize,
    stop: &CancellationToken,
) -> Collected {
    let mut matches: Vec<Value> = vec![];
    let mut total_match_count = 0usize;
    let mut hit_cap = false;
    // Output size is bounded independently of `max`, which counts matches, not
    // bytes. See MAX_MATCH_BYTES for why the two diverge catastrophically on
    // generated single-line files.
    let mut emitted_bytes = 0usize;
    let mut byte_capped = false;

    let report = walk.run(stop, |path, text| {
        if context_lines == 0 {
            // Original behaviour: one entry per matching line
            for (i, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    total_match_count += 1;
                    let content = clamp_match(line);
                    emitted_bytes += content.len();
                    matches.push(json!({
                        "file": display_path(path),
                        "line": i + 1,
                        "content": content
                    }));
                    if matches.len() >= collect_limit || emitted_bytes >= MAX_TOTAL_MATCH_BYTES {
                        hit_cap = true;
                        byte_capped |= emitted_bytes >= MAX_TOTAL_MATCH_BYTES;
                        return ControlFlow::Break(());
                    }
                }
            }
            return ControlFlow::Continue(());
        }
        // Context mode: merge overlapping windows into blocks
        let file_lines: Vec<&str> = text.lines().collect();
        let n = file_lines.len();
        // (block_start_idx, match_indices, block_end_idx) — all 0-indexed
        let mut current: Option<(usize, Vec<usize>, usize)> = None;

        for (i, line) in file_lines.iter().enumerate() {
            if !re.is_match(line) {
                continue;
            }
            total_match_count += 1;
            let ctx_start = i.saturating_sub(context_lines);
            let ctx_end = (i + context_lines).min(n.saturating_sub(1));

            match current.take() {
                None => {
                    current = Some((ctx_start, vec![i], ctx_end));
                }
                Some((blk_start, mut blk_matches, blk_end)) => {
                    if ctx_start <= blk_end + 1 {
                        // Overlapping or adjacent: extend block, append match
                        blk_matches.push(i);
                        current = Some((blk_start, blk_matches, ctx_end.max(blk_end)));
                    } else {
                        // Non-overlapping: emit finished block, start new one
                        let content = file_lines[blk_start..=blk_end].join("\n");
                        let match_lines: Vec<u64> =
                            blk_matches.iter().map(|&m| (m + 1) as u64).collect();
                        let content = clamp_match(&content);
                        emitted_bytes += content.len();
                        matches.push(json!({
                            "file": display_path(path),
                            "match_lines": match_lines,
                            "start_line": blk_start + 1,
                            "content": content,
                        }));
                        current = Some((ctx_start, vec![i], ctx_end));
                    }
                }
            }

            if total_match_count >= max || emitted_bytes >= MAX_TOTAL_MATCH_BYTES {
                hit_cap = true;
                byte_capped |= emitted_bytes >= MAX_TOTAL_MATCH_BYTES;
                break;
            }
        }

        // Emit the last in-flight block
        if let Some((blk_start, blk_matches, blk_end)) = current {
            let content = file_lines[blk_start..=blk_end].join("\n");
            let match_lines: Vec<u64> = blk_matches.iter().map(|&m| (m + 1) as u64).collect();
            let content = clamp_match(&content);
            emitted_bytes += content.len();
            matches.push(json!({
                "file": display_path(path),
                "match_lines": match_lines,
                "start_line": blk_start + 1,
                "content": content,
            }));
        }

        if total_match_count >= max || emitted_bytes >= MAX_TOTAL_MATCH_BYTES {
            hit_cap = true;
            byte_capped |= emitted_bytes >= MAX_TOTAL_MATCH_BYTES;
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });
    Collected {
        matches,
        total_match_count,
        hit_cap,
        byte_capped,
        report,
    }
}

/// Add the enclosing symbol to each line match in a source file. It parses each such file once,
/// and stops at the next match once `stop` is cancelled.
fn attach_symbols(matches: &mut [Value], stop: &CancellationToken) {
    use std::collections::HashMap;
    use std::path::PathBuf;
    let mut cache: HashMap<PathBuf, Vec<crate::symbol_model::SymbolInfo>> = HashMap::new();
    for m in matches.iter_mut() {
        if stop.is_cancelled() {
            break;
        }
        let (Some(file), Some(line)) = (
            m.get("file").and_then(|v| v.as_str()).map(PathBuf::from),
            m.get("line").and_then(|v| v.as_u64()),
        ) else {
            continue;
        };
        let Some(lang) = crate::ast::detect_language(&file) else {
            continue;
        };
        let syms = cache.entry(file.clone()).or_insert_with(|| {
            std::fs::read_to_string(&file)
                .ok()
                .and_then(|src| {
                    crate::ast::parser::extract_symbols_from_source(&src, Some(lang), &file).ok()
                })
                .unwrap_or_default()
        });
        // grep lines are 1-indexed; SymbolInfo lines are 0-indexed.
        if let Some(sym) = enclosing_symbol(syms, (line as u32).saturating_sub(1)) {
            m["symbol"] = json!(sym);
        }
    }
}

/// Grep against a buffer ref (`@tool_*`, `@cmd_*`, `@file_*`).
///
/// `@tool_*` content is JSON; it is pretty-printed before search so
/// identifier-shaped strings sit on dedicated lines and become matchable.
async fn grep_in_buffer(input: &Value, ctx: &ToolContext) -> Result<Value> {
    let pattern = super::require_str_param_or(input, "pattern", &["query", "regex"])?;
    let raw_path = input["path"].as_str().unwrap_or_default();
    let max = requested_limit(input);
    let context_lines = optional_u64_param(input, "context_lines")
        .unwrap_or(0)
        .min(20) as usize;
    // Same decoupling as the filesystem path: simple mode oversamples so `cap_grouped`
    // has candidates to choose from, context mode returns blocks flat. BL-31 — this
    // function carries the identical collect-at-`max`, cap-at-`max` shape and the bug
    // report named only its sibling.
    let collect_limit = if context_lines == 0 {
        max.saturating_mul(COLLECTION_OVERSAMPLE)
    } else {
        max
    };
    let ignore_case = input
        .get("ignore_case")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let whole_word = input
        .get("whole_word")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let raw = ctx
        .output_buffer
        .get_stream_or_job_log(raw_path)?
        .ok_or_else(|| {
            RecoverableError::with_hint(
                format!("buffer reference not found: '{raw_path}'"),
                ctx.output_buffer.gone_hint(raw_path),
            )
        })?;

    // ONE derivation, shared with `read_file`. These two drifted by exactly this
    // `.replace()` once already; never re-inline it. See the function's doc comment for
    // why the result must not be re-parsed.
    let text = crate::tools::output_buffer::line_addressable_text(raw_path, raw);

    let (re, is_literal_fallback) = build_grep_regex(pattern, ignore_case, whole_word)?;

    let mut matches: Vec<Value> = vec![];
    let mut total_match_count = 0usize;
    let mut hit_cap = false;
    // The buffer path carries the same line-count-is-not-a-size-bound defect as
    // the filesystem path above and needs the same clamp — a buffered command's
    // output can be one enormous line just as easily as a minified file can.
    let mut emitted_bytes = 0usize;
    // Mirrors the filesystem path: which cap fired decides whether raising `limit`
    // is even the right advice.
    let mut byte_capped = false;

    if context_lines == 0 {
        for (i, line) in text.lines().enumerate() {
            if re.is_match(line) {
                total_match_count += 1;
                let content = clamp_match(line);
                emitted_bytes += content.len();
                matches.push(json!({
                    "file": raw_path,
                    "line": i + 1,
                    "content": content,
                }));
                if matches.len() >= collect_limit || emitted_bytes >= MAX_TOTAL_MATCH_BYTES {
                    hit_cap = true;
                    byte_capped |= emitted_bytes >= MAX_TOTAL_MATCH_BYTES;
                    break;
                }
            }
        }
    } else {
        let file_lines: Vec<&str> = text.lines().collect();
        let n = file_lines.len();
        let mut current: Option<(usize, Vec<usize>, usize)> = None;

        for (i, line) in file_lines.iter().enumerate() {
            if !re.is_match(line) {
                continue;
            }
            total_match_count += 1;
            let ctx_start = i.saturating_sub(context_lines);
            let ctx_end = (i + context_lines).min(n.saturating_sub(1));

            match current.take() {
                None => current = Some((ctx_start, vec![i], ctx_end)),
                Some((blk_start, mut blk_matches, blk_end)) => {
                    if ctx_start <= blk_end + 1 {
                        blk_matches.push(i);
                        current = Some((blk_start, blk_matches, ctx_end.max(blk_end)));
                    } else {
                        let content = file_lines[blk_start..=blk_end].join("\n");
                        let match_lines: Vec<u64> =
                            blk_matches.iter().map(|&m| (m + 1) as u64).collect();
                        let content = clamp_match(&content);
                        emitted_bytes += content.len();
                        matches.push(json!({
                            "file": raw_path,
                            "match_lines": match_lines,
                            "start_line": blk_start + 1,
                            "content": content,
                        }));
                        current = Some((ctx_start, vec![i], ctx_end));
                    }
                }
            }

            if total_match_count >= max || emitted_bytes >= MAX_TOTAL_MATCH_BYTES {
                hit_cap = true;
                byte_capped |= emitted_bytes >= MAX_TOTAL_MATCH_BYTES;
                break;
            }
        }

        if let Some((blk_start, blk_matches, blk_end)) = current {
            let content = file_lines[blk_start..=blk_end].join("\n");
            let match_lines: Vec<u64> = blk_matches.iter().map(|&m| (m + 1) as u64).collect();
            // No accumulation here: this is the final block emitted and nothing
            // reads the running total afterwards. The per-match clamp still applies,
            // which is the part that bounds the payload.
            let content = clamp_match(&content);
            matches.push(json!({
                "file": raw_path,
                "match_lines": match_lines,
                "start_line": blk_start + 1,
                "content": content,
            }));
        }
    }

    let shown_count = if context_lines > 0 {
        matches.len()
    } else {
        total_match_count
    };

    let mut result = if context_lines == 0 {
        use crate::tools::file_group::{cap_grouped, group_by_file, groups_to_json};
        let (visible, total, files) = cap_grouped(matches, max);
        let truncated = hit_cap || total > visible.len();
        let groups = group_by_file(&visible);
        let file_groups = groups_to_json(&groups);
        let mut r = json!({
            "file_groups": file_groups,
            "total": total,
            "files": files,
        });
        if truncated {
            // Same rule as the filesystem path: after a collection cap, `total` is
            // what we managed to collect, not what exists. Publishing it beside an
            // equal `shown` with nothing marking it a floor reads as complete.
            // BL-2 / docs/issues/archive/2026-08-15-grep-showing-n-of-n-when-collection-hit-cap.md
            let mut overflow = json!({
                "shown": visible.len(),
                "total": total,
            });
            if hit_cap {
                let stopped_at = if byte_capped {
                    "the output byte budget".to_string()
                } else {
                    format!("limit={max}")
                };
                overflow["hint"] = json!(format!(
                    "Collection stopped at {stopped_at}, so the true total is unknown — \
                     {} matches is a floor, not a count. Raise limit or narrow the pattern.",
                    visible.len()
                ));
                overflow["total_is_lower_bound"] = json!(true);
                if byte_capped {
                    overflow["reason"] = json!("byte budget");
                    overflow["truncated_bytes"] = json!(true);
                }
            } else {
                overflow["hint"] = json!("Many matches. Narrow the pattern.");
            }
            r["overflow"] = overflow;
        }
        r
    } else {
        let mut r = json!({
            "matches": matches,
            "total": shown_count,
            "context_lines": context_lines,
        });
        if hit_cap {
            r["overflow"] = json!({
                "shown": shown_count,
                "hint": format!(
                    "Showing first {shown_count} matches (cap hit). Narrow the pattern."
                ),
                // Same gap, same fix, as the filesystem-walk context-mode site above —
                // this is the SECOND of two context-mode construction sites the parent
                // bug's own root-cause table (`860023f8bf00006c`) counted as one: it
                // enumerated three sites total (non-context, this buffer path's
                // non-context branch, and the filesystem-walk context mode), and this
                // buffer-mode CONTEXT branch is a fourth, unnamed there. Found by
                // re-reading the code rather than trusting the table's count.
                // docs/issues/archive/2026-09-07-grep-context-mode-total-is-the-shown-count-and-the-floor-flag-misses-this-site.md
                "total_is_lower_bound": true,
            });
        }
        r
    };

    if is_literal_fallback {
        result["mode"] = json!("literal_fallback");
        result["reason"] = json!("pattern was not valid regex — searched as literal text");
    }
    if total_match_count == 0 && crate::util::path_security::is_identifier_pattern(pattern) {
        let name = pattern.split('|').next().unwrap_or(pattern);
        result["suggestion"] = json!(format!(
            "Pattern looks like a symbol name. Consider: \
             symbols(name='{name}') for declarations, \
             references(symbol='{name}') for direct callers."
        ));
    }
    // A handle that holds only a prefix says so here too: a search that finds nothing in it has
    // not shown the tail lacks the pattern (review probe RPG: `^299999$` on a cut
    // `seq 1 300000` returned 0 with no notice). The stream is the one `raw_path` names.
    if let Some(notice) = ctx.output_buffer.truncation_notice(raw_path) {
        result["buffer_truncated"] = json!([notice]);
    }
    Ok(result)
}

/// Strip surrounding quotes/backticks from @ref paths the same way read_file
/// does. Lets buffer-ref greps survive LLM quoting habits.
fn strip_buffer_ref_quotes(path: &str) -> &str {
    for q in ['"', '\'', '`'] {
        if let Some(inner) = path.strip_circumfix(q, q) {
            if inner.starts_with("@file_")
                || inner.starts_with("@cmd_")
                || inner.starts_with("@tool_")
                || inner.starts_with("@bg_")
                || inner.starts_with("@ack_")
            {
                return inner;
            }
        }
    }
    path
}
/// What the walk declined to look at, so a zero-match result can say whether it can be
/// trusted. Two things are invisible to a caller otherwise: `ignore::Walk` yields
/// `Result<DirEntry, _>`, so a walk truncated by a permission error or descriptor exhaustion
/// reads as a complete one; and the crate reports nothing about entries its own `hidden`
/// filter pruned, so `0 matches` means the same thing whether the pattern is absent or its
/// only copies live under a dot-prefixed path. Sibling of `WalkAudit` in
/// `src/tools/symbol/symbols.rs`, added for the same class of false negative.
#[derive(Default)]
struct WalkAudit {
    /// Walk entries and file reads that failed. Counted rather than dropped.
    errors: usize,
    /// Files the walk yielded and the override admitted. Zero while a glob is set means
    /// no file was ever opened, so the zero describes the file filter and not the
    /// pattern. Mirrors `accepted` on the `WalkAudit` in `src/tools/symbol/symbols.rs`,
    /// which carries it for the same class of false negative.
    accepted: usize,
}

impl WalkAudit {
    /// Dot-prefixed entries directly under `root`, which `hidden(true)` pruned.
    ///
    /// Only the search root is inspected — one `read_dir`, no recursion — so the warning
    /// wording claims nothing about deeper hidden directories. Naming the entries matters more
    /// than counting them: a reader can judge from `.github/` whether the skip is relevant to
    /// their query, which a bare count never tells them.
    ///
    /// `.git` and `.codescout` are excluded deliberately — see the comment on `uninformative`
    /// below. Both exist by construction in every project codescout touches, so naming them
    /// would make the warning fire on every zero-match everywhere, training readers to skip it
    /// in the cases that do matter.
    fn hidden_at_root(root: &std::path::Path) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new(); // not a directory, or unreadable — nothing to claim
        };
        // Machine-managed metadata directories, present by construction in every project
        // codescout touches. Their presence carries no information, so naming them would make
        // the warning fire on essentially every zero-match — the failure mode that stops
        // warnings from being read. Content inside them is reachable via include_hidden=true
        // (or, for memories, the `memory` tool) when that is genuinely what was wanted.
        let uninformative = [".git", ".codescout"];
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') || uninformative.contains(&name.as_str()) {
                    return None;
                }
                let dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                Some(if dir { format!("{name}/") } else { name })
            })
            .collect();
        // Directories before files, alphabetical within each group. A pruned directory hides an
        // unbounded subtree; a pruned dotfile hides exactly one file — so directories carry far
        // more information per character of a truncated list. Pure alphabetical ordering put
        // `.github/` 12th of 16 in this repo, behind five `.env*` files, which cut the one entry
        // the warning existed to surface.
        names.sort_by(|a, b| {
            let (a_dir, b_dir) = (a.ends_with('/'), b.ends_with('/'));
            b_dir.cmp(&a_dir).then_with(|| a.cmp(b))
        });
        names
    }

    /// Whether `.gitignore` rules are actually in force for a walk rooted at `root`.
    ///
    /// `WalkBuilder::require_git` defaults to true, so the `ignore` crate applies gitignore
    /// rules only inside a git worktree. Gating on the same condition keeps the clause off
    /// searches of unversioned directories, where it would be true only vacuously.
    /// `a_gitignore_outside_a_git_repo_is_not_applied` pins that default rather than trusting
    /// it, since the whole gate rests on it.
    ///
    /// Deliberately does NOT look for `.gitignore` files or count excluded paths. Naming a
    /// population asserts that population is non-empty, and that is the assertion which fails
    /// green — so the clause claims a mechanism, and a mechanism needs only this.
    fn git_ignore_in_effect(root: &std::path::Path) -> bool {
        Self::nearest_vcs_marker_dir(root).is_some()
    }

    /// The nearest ancestor of `root` (or `root` itself) that makes the `ignore` crate apply
    /// gitignore rules: one holding a `.git` (directory or worktree link file) or a `.jj`.
    ///
    /// `ignore` 0.4.25 checks both names — `add_parents` and `add_child_path` in its `dir.rs`
    /// — so a check of `.git` alone calls a `.jj` workspace unversioned while its walk applies
    /// the rules (`a_jj_workspace_applies_gitignore_so_the_widened_zero_names_it`).
    fn nearest_vcs_marker_dir(root: &std::path::Path) -> Option<std::path::PathBuf> {
        root.ancestors()
            .find(|a| a.join(".git").exists() || a.join(".jj").exists())
            .map(std::path::Path::to_path_buf)
    }

    /// Whether any admitting glob could land on, or under, a dot-prefixed entry at the walk
    /// root — the only entries `hidden_at_root` names and the only ones the hidden clause's
    /// remedy is offered for.
    ///
    /// Globs are matched against paths relative to the walk root with gitignore semantics, so
    /// reachability is decided by the glob's first path segment:
    ///
    /// - **no slash** (a trailing one does not count): the pattern floats and matches at any
    ///   depth, under a dot directory as readily as anywhere — reachable;
    /// - **a slash**: the pattern is anchored, and its first segment must match the root entry
    ///   itself. A first segment that opens with a literal non-dot character (`docs`, `src*`)
    ///   cannot match a dot-prefixed name; one that opens with `.`, a wildcard, a class, a
    ///   brace group or an escape might — reachable, deliberately over-approximated.
    ///
    /// Two inputs are never narrowed on. An **absolute** glob (inside the root, or it would
    /// have been refused) carries the root's own path as its leading segments, so the part
    /// that decides reachability comes later and this test cannot see it. A **negation**
    /// excludes and never admits, so a list with no admitting glob is as wide as no glob. In
    /// both, and for an empty list, the answer is `true`: the over-approximation keeps the
    /// warning, which is the status quo, rather than dropping a remedy that might be real.
    ///
    /// What this does not claim: that nothing hidden is pruned. `src/*.rs` can still miss
    /// `src/.x.rs` and `src/**/*.rs` can still miss `src/.gen/`; the clause never named
    /// those, so dropping it removes a cause that was asserted without being checked, not one
    /// that was ruled out. See
    /// `docs/issues/archive/2026-09-24-residual-grep-hidden-paths-warning-checks-its-premise.md`.
    fn globs_can_reach_a_root_dot_entry(globs: &[String]) -> bool {
        let mut admitting = globs.iter().filter(|g| !g.starts_with('!')).peekable();
        if admitting.peek().is_none() {
            return true;
        }
        admitting.any(|g| {
            // A leading `/` is absolute to `Path` too, which is the safe direction here.
            if std::path::Path::new(g.as_str()).is_absolute() {
                return true;
            }
            match g.trim_end_matches('/').split_once('/') {
                None => true, // floats
                Some((first, _)) => first.starts_with(['.', '*', '?', '[', '{', '\\']),
            }
        })
    }

    /// The warning for a zero-match result, or `None` when the zero can be trusted.
    ///
    /// `None` is load-bearing: a clean walk over a tree with no hidden entries must return a
    /// bare zero, or the warning becomes noise attached to every empty result and stops being
    /// read at all.
    ///
    /// `globs` is taken because a zero also arises when the override admitted no file at all
    /// (see `accepted`). That cause is named first and on its own terms: the note on
    /// `unsatisfiable_absolute_glob` records a zero that carried the hidden-paths warning
    /// whose remedy could not have helped, and naming an unchecked cause ends the search for
    /// the real one. The clause claims only what the counter proves — that nothing under this
    /// root passed the filter — and offers the anchoring mismatch as the thing to check,
    /// since an empty tree produces the same count.
    ///
    /// The hidden clause additionally needs a glob that could land under a root dot entry
    /// (`globs_can_reach_a_root_dot_entry`). A glob anchored under a visible first segment
    /// cannot, so naming `.github/` beside `docs/issues/*.md` blamed a directory the query
    /// could never have touched — measured on 37 glob-starved zeros, most of them of that
    /// shape.
    ///
    /// The gitignore clause is the one condition keyed on an argument rather than a counter.
    /// `include_hidden` lifts the dotfile filter and nothing else, so acting on the hidden
    /// clause suppresses it while leaving a second, independent exclusion standing — which is
    /// how a widened search came to be strictly less informative than the narrow one it
    /// replaced. The clause names the mechanism and never a path: a root-level list of
    /// gitignored entries would be symmetric with `hidden_at_root` in shape only, because a
    /// nested `.gitignore` prunes a subtree whose own root is not ignored. On this repo that
    /// list is six entries, none of them the one that caused the reported zero — an unchecked
    /// cause, which the paragraph above exists to forbid. See `R-121`.
    fn completeness_warning(
        &self,
        root: &std::path::Path,
        include_hidden: bool,
        globs: &[String],
        skipped_binary: usize,
    ) -> Option<(String, Cause)> {
        // The hidden clause names root entries and offers `include_hidden` as the way into
        // them. That is a claim about THIS query only when a glob could land under one — see
        // `globs_can_reach_a_root_dot_entry`.
        let hidden = if include_hidden || !Self::globs_can_reach_a_root_dot_entry(globs) {
            Vec::new()
        } else {
            Self::hidden_at_root(root)
        };
        // Only a glob can starve the walk this way. With no glob set, zero accepted files
        // means an empty tree, which the error and hidden clauses already account for.
        let starved = !globs.is_empty() && self.accepted == 0;
        // Fires exactly when the caller has lifted the filter they were told about. That is
        // what keeps a bare `None` meaningful on the default path: an ordinary zero is
        // unchanged, and only a deliberately widened search that still found nothing is told
        // a second filter is still standing.
        let unlifted_gitignore = include_hidden && Self::git_ignore_in_effect(root);
        // Every file the filter admitted was skipped as binary, so nothing was read. The
        // count proves it; a tree that holds some images next to readable text does not
        // qualify, so an ordinary zero stays bare.
        let nothing_read = skipped_binary > 0 && skipped_binary == self.accepted;
        if self.errors == 0 && hidden.is_empty() && !starved && !unlifted_gitignore && !nothing_read
        {
            return None;
        }

        let mut msg = String::from("this zero describes what was searched, not the pattern.");
        // One cause per call, though the text may name several clauses: the first that applies,
        // in the order of how directly it explains a zero. A glob that opened no file explains
        // it outright; a walk error or a hidden path only limits what was seen.
        let cause = if starved {
            Cause::GlobStarved
        } else if nothing_read {
            Cause::BinaryOnly
        } else if self.errors > 0 {
            Cause::WalkIncomplete
        } else if !hidden.is_empty() {
            Cause::HiddenSkipped
        } else {
            Cause::Gitignored
        };
        if nothing_read {
            msg.push_str(&format!(
                " Every file searched ({skipped_binary}) has a NUL byte in its first {BINARY_SNIFF_BYTES} bytes \
                 and was skipped as binary, so none was read; a missing match proves nothing \
                 about them. If one is text (UTF-16, a stray NUL), search it with `rg -a` through \
                 `run_command`."
            ));
        }
        if starved {
            msg.push_str(&format!(
                " No file under '{}' passed the glob filter ({}), so none was opened — this \
                         zero is about the file filter, not the pattern. Globs are matched against a \
                         walk rooted there, so they resolve relative to THAT root and not the project \
                         root: when `path` narrows the search, a project-root-relative glob such as \
                         `src/foo.rs` cannot match. Drop the leading segments `path` already supplies, \
                         or omit `path` and let the glob carry the whole route.",
                root.display(),
                globs.join(", ")
            ));
        }
        if self.errors > 0 {
            msg.push_str(&format!(
                " The walk could not read {} entr{} — re-run, and if it persists check for \
                         unreadable directories or file-descriptor exhaustion from many concurrent \
                         searches.",
                self.errors,
                if self.errors == 1 { "y" } else { "ies" }
            ));
        }
        if !hidden.is_empty() {
            let shown: Vec<&str> = hidden.iter().take(8).map(String::as_str).collect();
            let more = hidden.len() - shown.len();
            msg.push_str(&format!(
                " Hidden paths were not searched, including {}{} at the search root. Pass \
                         include_hidden=true to search them — a glob cannot re-admit them, because \
                         overrides are applied inside a walk that has already pruned the parent \
                         directory. `.git` and `.codescout` are excluded from this list.",
                shown.join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        if unlifted_gitignore {
            msg.push_str(
                " include_hidden=true lifts the dotfile filter only. Gitignore rules are a \
                         second and independent exclusion that no grep argument lifts, and they apply \
                         at every depth — a nested .gitignore prunes its own subtree, so a match can \
                         sit under a path that is not itself ignored. Reach one with a shell `grep`, \
                         or `git grep --no-index`.",
            );
        }
        Some((msg, cause))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Agent;
    use crate::lsp::LspManager;
    use crate::tools::ToolContext;
    use tempfile::tempdir;

    async fn test_ctx() -> ToolContext {
        ToolContext {
            agent: Agent::new(None).await.unwrap(),
            lsp: LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
                crate::tools::guide_ledger::GuideLedger::mid_session(),
            )),
            workspace_override: None,
        }
    }
    /// The nearest directory at or above `dir` that holds a `.git` (a directory, or the file a linked
    /// worktree leaves), if there is one.
    fn ambient_git_above(dir: &std::path::Path) -> Option<std::path::PathBuf> {
        WalkAudit::nearest_vcs_marker_dir(dir)
    }

    /// A tempdir for a test whose premise is that no `.git` sits above it.
    ///
    /// The `ignore` crate applies `.gitignore` rules only inside a git worktree, so a test that
    /// pins the outside-a-worktree behaviour fails, with `left: 0 right: 1`, when any ancestor of
    /// the tempdir holds a `.git` — whatever put it there. Measured 2026-10-16: a throwaway repo
    /// above `TMPDIR` reproduces the recorded failure exactly. The failure used to say nothing about
    /// that cause. This one names the ancestor, so the next occurrence reads as an environment fault
    /// and not as a regression in whatever diff is under test.
    fn tempdir_with_no_git_above() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        if let Some(found) = ambient_git_above(dir.path()) {
            panic!(
                "this test needs a directory with no `.git` or `.jj` above it, but `{}` holds one (the tempdir is `{}`). \
             Another process may have put it there; see docs/issues/archive/2026-09-24-grep-outside-git-repo-tests-flaked-once-in-the-default-lane.md",
                found.display(),
                dir.path().display()
            );
        }
        dir
    }

    async fn rooted_ctx(root: &std::path::Path) -> ToolContext {
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        ToolContext {
            agent: Agent::new(Some(root.to_path_buf())).await.unwrap(),
            lsp: LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(
                crate::tools::guide_ledger::GuideLedger::mid_session(),
            )),
            workspace_override: None,
        }
    }

    #[tokio::test]
    async fn suggestion_only_when_zero_matches() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("code.rs"), "fn my_symbol() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let tool = Grep;

        let hit = tool
            .call(
                json!({ "pattern": "my_symbol", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert!(
            hit.get("suggestion").is_none(),
            "no suggestion when there are matches"
        );

        let miss = tool
            .call(
                json!({ "pattern": "no_such_symbol_xyz", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert!(
            miss.get("suggestion").is_some(),
            "suggestion expected on zero matches for an identifier"
        );
    }

    /// `BINARY_SNIFF_BYTES` is a contract: a NUL inside the first 8192 bytes marks the file binary,
    /// a NUL at byte 8192 or later does not. Pins both sides of the edge so a change to how the
    /// file is read cannot move it.
    #[tokio::test]
    async fn binary_sniff_window_is_exactly_the_first_8192_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let mut inside = b"TARGET\n".to_vec();
        inside.resize(8191, b'a');
        inside.push(0); // index 8191: the last byte of the window
        std::fs::write(dir.path().join("inside.bin"), &inside).unwrap();
        let mut outside = b"TARGET\n".to_vec();
        outside.resize(8192, b'a');
        outside.push(0); // index 8192: the first byte past the window
        std::fs::write(dir.path().join("outside.dat"), &outside).unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["total"].as_u64().unwrap(),
            1,
            "only outside.dat is text: {r}"
        );
        assert_eq!(
            r["skipped_binary"].as_u64().unwrap(),
            1,
            "inside.bin is binary: {r}"
        );
    }

    /// Serves zeros and counts what was asked of it: stands in for a multi-GB binary without
    /// touching the disk.
    struct CountingZeros {
        left: usize,
        served: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl std::io::Read for CountingZeros {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let n = buf.len().min(self.left);
            buf[..n].fill(0);
            self.left -= n;
            self.served.set(self.served.get() + n);
            Ok(n)
        }
    }

    #[test]
    fn a_file_that_opens_with_a_nul_is_not_read_past_the_sniff_window() {
        let served = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let reader = CountingZeros {
            left: 64 * 1024 * 1024,
            served: served.clone(),
        };
        let out = read_unless_binary(reader, None, MAX_FILE_BYTES).unwrap();
        assert_eq!(out, FileRead::Binary, "a leading NUL is binary");
        assert!(
            served.get() <= BINARY_SNIFF_BYTES,
            "a binary file must cost at most the sniff window, but {} bytes were read",
            served.get()
        );
    }

    #[test]
    fn a_text_file_within_the_cap_is_returned_whole() {
        let mut text = vec![b'x'; 100_000];
        text[50_000] = b'\n';
        for len in [0usize, 1, 8191, 8192, 8193, 100_000] {
            let out = read_unless_binary(&text[..len], Some(len as u64), MAX_FILE_BYTES).unwrap();
            assert_eq!(out, FileRead::Text(text[..len].to_vec()), "len {len}");
        }
    }
    /// An endless run of text bytes that counts what it served: the stand-in for a huge log whose
    /// length the file system under-reports, or that grows while it is read.
    struct CountingText {
        served: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl std::io::Read for CountingText {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            buf.fill(b'x');
            self.served.set(self.served.get() + buf.len());
            Ok(buf.len())
        }
    }

    #[test]
    fn a_text_stream_past_the_cap_is_too_large_and_never_held_past_it() {
        let served = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let reader = CountingText {
            served: served.clone(),
        };
        let cap = 50_000u64;
        let out = read_unless_binary(reader, None, cap).unwrap();
        assert_eq!(out, FileRead::TooLarge);
        assert!(
            served.get() as u64 <= cap + 1,
            "reading must stop one byte past the cap, but {} bytes were read",
            served.get()
        );
    }

    #[test]
    fn a_declared_length_past_the_cap_costs_one_sniff_window() {
        let served = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let reader = CountingText {
            served: served.clone(),
        };
        let out = read_unless_binary(reader, Some(MAX_FILE_BYTES + 1), MAX_FILE_BYTES).unwrap();
        assert_eq!(out, FileRead::TooLarge);
        assert!(
            served.get() <= BINARY_SNIFF_BYTES,
            "a file declared too large must cost at most the sniff window, but {} bytes were read",
            served.get()
        );
    }

    #[test]
    fn a_large_binary_is_binary_not_too_large() {
        let served = std::rc::Rc::new(std::cell::Cell::new(0usize));
        let reader = CountingZeros {
            left: 64 * 1024 * 1024,
            served: served.clone(),
        };
        let out = read_unless_binary(reader, Some(u64::MAX), MAX_FILE_BYTES).unwrap();
        assert_eq!(
            out,
            FileRead::Binary,
            "the sniff decides binary before size is considered, so skipped_binary stays honest"
        );
    }

    #[test]
    fn the_cap_is_inclusive_a_file_of_exactly_the_cap_is_read() {
        let text = vec![b'x'; 1_000];
        assert_eq!(
            read_unless_binary(&text[..], Some(1_000), 1_000).unwrap(),
            FileRead::Text(text.clone())
        );
        assert_eq!(
            read_unless_binary(&text[..], Some(1_000), 999).unwrap(),
            FileRead::TooLarge
        );
        assert_eq!(
            read_unless_binary(&text[..], None, 999).unwrap(),
            FileRead::TooLarge,
            "an unreported length is bounded by the read itself"
        );
    }

    #[tokio::test]
    async fn searches_non_utf8_and_skips_binary() {
        let dir = tempfile::tempdir().unwrap();
        // latin-1 é (0xE9) around an ASCII target
        std::fs::write(
            dir.path().join("latin.txt"),
            [
                b'c', b'a', b'f', 0xE9, b' ', b'T', b'A', b'R', b'G', b'E', b'T', b'\n',
            ],
        )
        .unwrap();
        // binary file with a NUL byte
        std::fs::write(
            dir.path().join("blob.bin"),
            [b'T', b'A', b'R', b'G', b'E', b'T', 0x00, 0x01],
        )
        .unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let tool = Grep;

        let r = tool
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["total"].as_u64().unwrap(),
            1,
            "latin-1 file matched, binary file skipped"
        );
        assert_eq!(r["skipped_binary"].as_u64().unwrap(), 1);
    }

    #[tokio::test]
    async fn grep_returns_grouped_shape_simple_mode() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "fn foo() {}\nfn foo_bar() {}\n").unwrap();
        std::fs::write(dir.path().join("b.rs"), "fn foo_baz() {}\n").unwrap();

        let ctx = test_ctx().await;
        let tool = Grep;
        let result = tool
            .call(
                json!({ "pattern": "foo", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();

        let groups = result["file_groups"].as_array().unwrap();
        assert!(!groups.is_empty(), "file_groups must be non-empty");
        for group in groups {
            assert!(group.get("file").is_some(), "group must have file");
            let items = group["items"].as_array().unwrap();
            for item in items {
                assert!(
                    item.get("file").is_none(),
                    "per-item file should be stripped, got: {item}"
                );
                assert!(item.get("line").is_some(), "item must have line");
                assert!(item.get("content").is_some(), "item must have content");
            }
        }
        assert!(
            result["total"].as_u64().unwrap() >= 3,
            "total must be >= 3, got {}",
            result["total"]
        );
        assert!(
            result["files"].as_u64().unwrap() >= 2,
            "files must be >= 2, got {}",
            result["files"]
        );
    }

    /// The predicate, in isolation. Each case is a decision the walk's semantics force:
    /// absolute-outside cannot match, absolute-inside can, relative is the normal case,
    /// and a negation is not an absolute path whatever it negates.
    #[test]
    fn unsatisfiable_absolute_glob_flags_only_absolute_paths_outside_the_root() {
        // "Absolute" is platform-defined, and this test is entirely about that predicate.
        // `/home/u/proj` carries no drive letter, so on Windows it is RELATIVE: every case
        // degraded to `None`, which failed the two `Some` assertions and — worse — made the
        // three `None` assertions pass VACUOUSLY, asserting nothing at all. Drive-prefix the
        // literals so both halves are live on both platforms.
        //
        // Forward slashes are kept on Windows deliberately: Rust accepts `/` as a separator
        // there, `Path::starts_with` compares by component either way, and a backslash inside
        // a GLOB is an escape, not a separator. Same treatment `containing_root_tests` in
        // `src/librarian/tools/mod.rs` gives the same problem.
        #[cfg(windows)]
        const P: &str = "C:";
        #[cfg(not(windows))]
        const P: &str = "";

        let root = format!("{P}/home/u/proj");
        let root = std::path::Path::new(&root);
        let outside = format!("{P}/home/u/other/x.rs");
        let inside = format!("{P}/home/u/proj/src/**/*.rs");
        let elsewhere = format!("{P}/elsewhere/y.rs");

        assert_eq!(
            unsatisfiable_absolute_glob(std::slice::from_ref(&outside), root).as_deref(),
            Some(outside.as_str())
        );
        assert_eq!(
            unsatisfiable_absolute_glob(&[inside], root),
            None,
            "an absolute glob INSIDE the root shares the prefix every candidate carries"
        );
        assert_eq!(
            unsatisfiable_absolute_glob(&["*.rs".to_string(), "src/**".to_string()], root),
            None,
            "relative globs are the normal case and are matched against the root"
        );
        assert_eq!(
            unsatisfiable_absolute_glob(&[format!("!{outside}")], root),
            None,
            "a negation is not an absolute path"
        );
        assert_eq!(
            unsatisfiable_absolute_glob(&["*.rs".to_string(), elsewhere.clone()], root).as_deref(),
            Some(elsewhere.as_str()),
            "the offending glob is named even when it is not first"
        );
    }

    /// End-to-end, with the bug's own control attached.
    ///
    /// `glob` is filtered against a walk rooted at the search path, so an absolute glob
    /// outside that root matched nothing and the call answered a confident `0 matches`
    /// about a file it never opened — a false negative that reads as a finding.
    /// `docs/issues/archive/2026-08-18-grep-absolute-glob-outside-project-returns-silent-zero.md`
    #[tokio::test]
    async fn grep_rejects_an_absolute_glob_outside_the_search_root() {
        use serde_json::json;
        let root = tempdir().unwrap();
        std::fs::write(root.path().join("a.rs"), "fn foo() {}\n").unwrap();
        let outside = tempdir().unwrap();
        let target = outside.path().join("lib.mjs");
        std::fs::write(&target, "export function readInput() {}\n").unwrap();

        let ctx = test_ctx().await;

        let err = Grep
            .call(
                json!({
                    "pattern": "export function readInput",
                    "path": root.path().to_str().unwrap(),
                    "glob": target.to_str().unwrap(),
                }),
                &ctx,
            )
            .await
            .expect_err("an unsatisfiable absolute glob must error, not report a zero");
        let msg = err.to_string();
        assert!(
            msg.contains("cannot match"),
            "must say why it is empty: {msg}"
        );
        assert!(
            msg.contains("path="),
            "must name the remedy that actually works: {msg}"
        );

        // The control, taken from the bug's own Reproduction step 2: the same file and the
        // same pattern via `path` still match. Without it this test would pass just as well
        // if the fix had broken cross-repo reads altogether.
        let ok = Grep
            .call(
                json!({
                    "pattern": "export function readInput",
                    "path": target.to_str().unwrap(),
                }),
                &ctx,
            )
            .await
            .expect("path= resolves the target directly and must still work");
        assert!(
            ok["total"].as_u64().unwrap_or(0) >= 1,
            "control must still match: {ok}"
        );
    }

    #[tokio::test]
    async fn grep_call_content_returns_ripgrep_style_text_not_json() {
        // Regression: small grep results used to serialize as pretty JSON via the
        // default Tool::call_content path. Now Grep declares OutputForm::Text, so
        // even sub-threshold results come through as the compact ripgrep-style
        // form ("file\n  N: content"), saving ~60% tokens on bulk locator output.
        use serde_json::json;
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "fn foo() {}\nfn foo_bar() {}\n").unwrap();

        let ctx = test_ctx().await;
        let tool = Grep;
        let content = tool
            .call_content(
                json!({ "pattern": "foo", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();

        assert_eq!(content.len(), 1, "expected exactly 1 content block");
        let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
        assert!(
            !text.trim_start().starts_with('{'),
            "small grep output must NOT be JSON, got: {text}"
        );
        assert!(
            text.contains("a.rs"),
            "text must reference matched file, got: {text}"
        );
        assert!(
            text.contains(": fn foo"),
            "text must use ripgrep-style `N: content` lines, got: {text}"
        );
    }

    #[tokio::test]
    async fn grep_buffer_ref_matches_content_in_tool_buffer() {
        // Probe bug 2026-05-09-grep-buffer-false-negatives.
        // Seed an @tool_* buffer with a known identifier, then assert grep finds it.
        use serde_json::json;
        let ctx = test_ctx().await;
        let raw = r#"{"symbols":[{"name":"foo_bar_baz","kind":"fn"}]}"#;
        let buf_id = ctx.output_buffer.store_tool("symbols", raw.to_string());

        let tool = Grep;
        let result = tool
            .call(json!({ "pattern": "foo_bar_baz", "path": buf_id }), &ctx)
            .await
            .unwrap();

        let total = result.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
        assert!(
            total > 0,
            "grep should find 'foo_bar_baz' in @tool_* buffer content, got total={total}: {result}"
        );
    }

    #[tokio::test]
    async fn grep_buffer_ref_matches_multiline_string_value() {
        // Bug 2026-07-01-grep-buffer-multiline-string-value-collapses.
        // A multi-line JSON string value (e.g. an artifact `body`) must be
        // grep-able line-by-line, not collapsed into one physical line by
        // to_string_pretty (which leaves embedded `\n` escaped).
        use serde_json::json;
        let ctx = test_ctx().await;
        let body: String = (1..=10)
            .map(|n| format!("## F-{n} — entry {n}\n"))
            .collect();
        let raw = json!({ "id": "abc", "title": "session-log", "body": body }).to_string();
        let buf_id = ctx.output_buffer.store_tool("artifact", raw);

        let tool = Grep;
        let result = tool
            .call(json!({ "pattern": "## F-", "path": buf_id }), &ctx)
            .await
            .unwrap();

        let total = result.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
        assert!(
            total >= 10,
            "grep should match each heading line in a multi-line string value, got total={total}: {result}"
        );
    }

    #[tokio::test]
    async fn grep_overflow_hint_names_top_files() {
        // I-5: when grep overflows, the hint must be concrete and copy-paste-ready —
        // it should cite the top file paths by match count so the LLM can narrow.
        use serde_json::json;
        let dir = tempdir().unwrap();
        // Create three files; one dominates by match count.
        let many: String = (0..40).map(|i| format!("fn target_{i}() {{}}\n")).collect();
        std::fs::write(dir.path().join("hot.rs"), many).unwrap();
        std::fs::write(
            dir.path().join("warm.rs"),
            "fn target_a() {}\nfn target_b() {}\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("cold.rs"), "fn target_c() {}\n").unwrap();

        let ctx = test_ctx().await;
        let tool = Grep;
        // limit=5 forces overflow against the 43 total matches.
        let result = tool
            .call(
                json!({ "pattern": "target", "path": dir.path().to_str().unwrap(), "limit": 5 }),
                &ctx,
            )
            .await
            .unwrap();

        let overflow = result
            .get("overflow")
            .expect("limit=5 against 43 matches must overflow");
        let hint = overflow["hint"]
            .as_str()
            .expect("overflow.hint must be a string");
        assert!(
            hint.contains("path="),
            "hint must include a concrete `path=\"...\"` suggestion, got: {hint}"
        );
        assert!(
            hint.contains("hot.rs"),
            "hint must cite the highest-match file, got: {hint}"
        );
        assert!(
            hint.contains("matches"),
            "hint must include match counts so the model can pick, got: {hint}"
        );
    }

    /// The narrowing hint must report and rank on the **pre-cap** per-file tally.
    ///
    /// `grep_overflow_hint_names_top_files` above has a skewed fixture but only
    /// asserts the hint *mentions* the hot file — never the number — so it stayed
    /// green while every count in the hint was wrong. The counts came off
    /// `group_by_file(&visible)`, i.e. what survived the diversity round-robin,
    /// which flattens files to a handful each; the sort then tied nearly
    /// everything and fell back to `group_by_file`'s path-ascending tiebreak.
    ///
    /// `aaa_decoy.rs` is the discriminator: alphabetically first, but with far
    /// fewer real matches. Ranking on capped counts puts it first; ranking on the
    /// true tally puts `hot.rs` first. A fixture without such a decoy cannot tell
    /// the two implementations apart.
    /// docs/issues/archive/2026-08-17-grep-narrowing-hint-ranks-by-capped-display-count.md
    #[tokio::test]
    async fn grep_overflow_hint_counts_and_ranks_before_the_cap() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        let many: String = (0..40).map(|i| format!("fn target_{i}() {{}}\n")).collect();
        std::fs::write(dir.path().join("hot.rs"), many).unwrap();
        // Sorts first by path, holds far fewer matches.
        std::fs::write(
            dir.path().join("aaa_decoy.rs"),
            "fn target_x() {}\nfn target_y() {}\nfn target_z() {}\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("mid.rs"), "fn target_m() {}\n").unwrap();

        let ctx = test_ctx().await;
        // limit=15 caps the DISPLAY (15 of 44) without capping collection — the
        // candidate cap is a multiple of `limit`, so a smaller limit truncates the
        // walk too and every tally becomes a floor (`40` would read `16+`). This
        // isolates the display cap, which is the thing under test.
        let result = Grep
            .call(
                json!({ "pattern": "target", "path": dir.path().to_str().unwrap(), "limit": 15 }),
                &ctx,
            )
            .await
            .unwrap();

        let hint = result["overflow"]["hint"]
            .as_str()
            .expect("limit=15 against 44 matches must overflow with a hint");

        // Exactly 40, with no `+`: collection was complete, so the tally is a
        // count rather than a floor. Ranking on the post-cap set would report a
        // single-digit number here.
        assert!(
            hint.contains("hot.rs\" (40 matches)"),
            "hint must report hot.rs's TRUE match count (40), not the post-cap \
                 display count; got: {hint}"
        );

        // And the ranking must be by that tally, not by the capped tie. Paths in
        // the hint are absolute, so compare on the tail.
        let first_candidate = hint
            .split("path=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .expect("hint must offer at least one path=");
        assert!(
            first_candidate.ends_with("hot.rs"),
            "the highest-match file must be offered FIRST; ranking on capped \
                 counts ties every file and falls back to path order, which would \
                 put aaa_decoy.rs here. got first candidate: {first_candidate}"
        );
    }

    #[tokio::test]
    /// BL-2 / `docs/issues/archive/2026-08-15-grep-showing-n-of-n-when-collection-hit-cap.md`.
    ///
    /// When the walk stops early the total is a floor, and the hint must never print a
    /// denominator it did not count — "Showing N of N matches" is byte-identical to what
    /// a genuinely complete result prints, so a reader cannot tell a capped sample from
    /// an exhaustive one.
    ///
    /// The defect IS that identity, so a test inspecting only the capped string would
    /// have passed against the buggy output. Both rows are load-bearing: the `complete`
    /// row pins what "nothing was hidden" looks like, and was green before the fix.
    ///
    /// **Fixture widened for BL-31.** It used to be 3 files x 3 matches with `limit=4`,
    /// which capped because collection stopped at `limit`. Collection now runs to
    /// `limit * COLLECTION_OVERSAMPLE`, so that corpus is counted in full and "Showing 4
    /// of 9" became *honest* — the denominator is real. The corpus is now large enough
    /// to exhaust the candidate cap, which is what this test is actually about. Widening
    /// it rather than relaxing the assertion keeps BL-2's invariant exactly as strict.
    async fn grep_capped_collection_never_renders_as_a_complete_result() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        // 8 files x 3 matches = 24. limit=4 gathers 4*4=16 candidates and stops there,
        // so the true total is genuinely unknown.
        for name in [
            "a.rs", "b.rs", "c.rs", "d.rs", "e.rs", "f.rs", "g.rs", "h.rs",
        ] {
            std::fs::write(
                dir.path().join(name),
                "fn target_1() {}\nfn target_2() {}\nfn target_3() {}\n",
            )
            .unwrap();
        }

        let ctx = test_ctx().await;
        let tool = Grep;
        let path = dir.path().to_str().unwrap();

        let capped = tool
            .call(
                json!({ "pattern": "target", "path": path, "limit": 4 }),
                &ctx,
            )
            .await
            .unwrap();
        let complete = tool
            .call(
                json!({ "pattern": "target", "path": path, "limit": 50 }),
                &ctx,
            )
            .await
            .unwrap();

        // --- control row: a complete result hides nothing and says so by omission.
        assert!(
            complete.get("overflow").is_none(),
            "limit=50 over 24 matches must not overflow, got: {complete}"
        );
        assert_eq!(complete["total"].as_u64(), Some(24));

        // --- the row under test.
        let overflow = capped
            .get("overflow")
            .expect("limit=4 over 24 matches must overflow");
        assert_eq!(
            overflow
                .get("total_is_lower_bound")
                .and_then(|v| v.as_bool()),
            Some(true),
            "a collection-capped result must mark its total as a floor, got: {overflow}"
        );

        let hint = overflow["hint"]
            .as_str()
            .expect("overflow.hint is a string");
        assert!(
            !hint.contains("of 4 matches"),
            "the hint must not print a denominator it never counted — that is the \
             exact string a complete result prints. Got: {hint}"
        );
        assert!(
            hint.contains("true total is unknown"),
            "the hint must say the total is unknown, got: {hint}"
        );

        // --- the cross-row assertion: the two renderings must not be confusable,
        // on the header line a reader anchors on before reaching the hint.
        let capped_text = tool.format_compact(&capped).unwrap();
        let complete_text = tool.format_compact(&complete).unwrap();
        assert!(
            !complete_text.contains("capped"),
            "a complete result must carry no incompleteness marker, got:\n{complete_text}"
        );
        let header = capped_text.lines().next().unwrap_or_default();
        assert!(
            header.contains("capped"),
            "the capped result's FIRST line must not read as a plain count — that is \
             the line a reader anchors on. Got: {header}"
        );
    }

    /// BL-31 / `docs/issues/archive/2026-08-16-grep-file-diversity-round-robin-never-runs.md`.
    ///
    /// `cap_grouped` exists to preserve file diversity when a result is trimmed, but
    /// grep bound `max` as BOTH the collection break threshold and the cap budget — so
    /// `cap_grouped` was always handed a vector no larger than its budget, took its
    /// `budget >= total` early return, and its round-robin never ran. The capped result
    /// was the first `limit` matches in walk order.
    ///
    /// This asserts at the **caller** level, which is the whole point: `cap_grouped`'s
    /// own unit tests exercise the round-robin directly with `budget < total` and were
    /// green throughout. Nothing tested that a caller ever reached it.
    #[tokio::test]
    async fn grep_capped_result_spans_files_by_diversity_not_walk_order() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        // 3 files x 3 matches = 9, well inside the candidate cap (4*4=16), so every
        // match is counted and the trim is a genuine choice rather than a truncation.
        for name in ["a.rs", "b.rs", "c.rs"] {
            std::fs::write(
                dir.path().join(name),
                "fn target_1() {}\nfn target_2() {}\nfn target_3() {}\n",
            )
            .unwrap();
        }

        let ctx = test_ctx().await;
        let res = Grep
            .call(
                json!({ "pattern": "target", "path": dir.path().to_str().unwrap(), "limit": 4 }),
                &ctx,
            )
            .await
            .unwrap();

        let groups = res["file_groups"]
            .as_array()
            .expect("simple mode returns file_groups");
        assert_eq!(
            groups.len(),
            3,
            "a 4-match budget over 3 equally-hot files must span ALL THREE (2/1/1), not \
             spend 3 of 4 on whichever file the walker reached first. Got: {res}"
        );

        let shown: usize = groups
            .iter()
            .map(|g| g["items"].as_array().map_or(0, |m| m.len()))
            .sum();
        assert_eq!(shown, 4, "the budget itself is unchanged, got: {res}");
        let per_file: Vec<usize> = groups
            .iter()
            .map(|g| g["items"].as_array().map_or(0, |m| m.len()))
            .collect();
        assert_eq!(
            per_file,
            vec![2, 1, 1],
            "round-robin gives every file one before any file gets a second, got: {res}"
        );

        // Every match was counted, so the denominator is real — this is the branch BL-2
        // had to keep "correct but unreachable" while the two thresholds were the same
        // number. Fixing diversity brought it back to life.
        assert_eq!(res["total"].as_u64(), Some(9));
        let hint = res["overflow"]["hint"]
            .as_str()
            .expect("a trimmed result overflows");
        assert!(
            hint.contains("Showing 4 of 9"),
            "when collection completed, printing the true denominator is honest — BL-2 \
             forbade printing one that was never counted, not printing one at all. \
             Got: {hint}"
        );
        assert!(
            res["overflow"].get("total_is_lower_bound").is_none(),
            "nothing was cut off, so the total is exact and must not be flagged a floor"
        );
    }

    /// The buffer twin. `grep_in_buffer` carries its own copy of the
    /// collect-then-`cap_grouped` sequence (`:846`), so a fix applied only to the
    /// filesystem path leaves `@cmd_*` / `@tool_*` searches still publishing a
    /// `total` equal to `shown` with nothing marking it as a floor.
    #[tokio::test]
    async fn grep_buffer_capped_collection_marks_the_total_as_a_floor() {
        use serde_json::json;
        let ctx = test_ctx().await;
        let body: String = (0..20).map(|i| format!("target_{i}\n")).collect();
        let raw = json!({ "id": "abc", "body": body }).to_string();
        let buf_id = ctx.output_buffer.store_tool("artifact", raw);

        let tool = Grep;
        let result = tool
            .call(
                json!({ "pattern": "target_", "path": buf_id, "limit": 5 }),
                &ctx,
            )
            .await
            .unwrap();

        let overflow = result
            .get("overflow")
            .expect("limit=5 over 20 buffer matches must overflow");
        assert_eq!(
            overflow
                .get("total_is_lower_bound")
                .and_then(|v| v.as_bool()),
            Some(true),
            "the buffer path must mark a collection-capped total as a floor, got: {overflow}"
        );
        let hint = overflow["hint"]
            .as_str()
            .expect("overflow.hint is a string");
        assert!(
            hint.contains("true total is unknown"),
            "the buffer hint must say the total is unknown, got: {hint}"
        );
    }
    /// How many matching lines a simple-mode result carries.
    fn shown_lines(res: &serde_json::Value) -> usize {
        res["file_groups"]
            .as_array()
            .expect("simple mode returns file_groups")
            .iter()
            .map(|g| g["items"].as_array().map_or(0, |m| m.len()))
            .sum()
    }

    /// The native `Grep` spelling of the cap is honoured, not dropped. It was dropped on the
    /// reasoning that the answer is then "a superset", which is false in both directions:
    /// `head_limit: 4` got the default 50 lines, and `head_limit: 60` got 50 where 60 were asked for.
    #[tokio::test]
    async fn head_limit_caps_the_result_when_limit_is_absent() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        let many: String = (0..60).map(|i| format!("target_{i}\n")).collect();
        std::fs::write(dir.path().join("hot.txt"), many).unwrap();
        let path = dir.path().to_str().unwrap();
        let ctx = test_ctx().await;

        // Below the default: the cap is what was asked for, not 50.
        let small = Grep
            .call(
                json!({"pattern": "target_", "path": path, "head_limit": 4}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            shown_lines(&small),
            4,
            "head_limit 4 must cap at 4, got: {small}"
        );

        // Above the default: the cap is what was asked for, not 50.
        let large = Grep
            .call(
                json!({"pattern": "target_", "path": path, "head_limit": 60}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            shown_lines(&large),
            60,
            "head_limit 60 over 60 matches must return all 60, got: {large}"
        );

        // The control that matters: `0` is "no cap" natively and grep cannot give that, so it
        // must NOT become a cap of zero. It keeps the default.
        let zero = Grep
            .call(
                json!({"pattern": "target_", "path": path, "head_limit": 0}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            shown_lines(&zero),
            50,
            "head_limit 0 must keep the default cap, not return nothing, got: {zero}"
        );

        // grep's own parameter wins when both are present.
        let both = Grep
            .call(
                json!({"pattern": "target_", "path": path, "limit": 7, "head_limit": 30}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            shown_lines(&both),
            7,
            "limit wins over head_limit, got: {both}"
        );
    }

    /// `max_results` is what an agent guesses for the cap. It was dropped without a word, so
    /// `max_results: 4` returned the default 50 lines.
    #[tokio::test]
    async fn max_results_caps_the_result_like_head_limit() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        let many: String = (0..60).map(|i| format!("target_{i}\n")).collect();
        std::fs::write(dir.path().join("hot.txt"), many).unwrap();
        let path = dir.path().to_str().unwrap();
        let ctx = test_ctx().await;

        let small = Grep
            .call(
                json!({"pattern": "target_", "path": path, "max_results": 4}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            shown_lines(&small),
            4,
            "max_results 4 must cap at 4: {small}"
        );

        let both = Grep
            .call(
                json!({"pattern": "target_", "path": path, "limit": 7, "max_results": 30}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(shown_lines(&both), 7, "limit wins over max_results: {both}");
    }

    /// The buffer path reads the cap through the same helper.
    #[tokio::test]
    async fn head_limit_caps_a_buffer_search_too() {
        use serde_json::json;
        let ctx = test_ctx().await;
        let body: String = (0..20).map(|i| format!("target_{i}\n")).collect();
        let raw = json!({ "id": "abc", "body": body }).to_string();
        let buf_id = ctx.output_buffer.store_tool("artifact", raw);

        let res = Grep
            .call(
                json!({"pattern": "target_", "path": buf_id, "head_limit": 3}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            shown_lines(&res),
            3,
            "head_limit 3 must cap a buffer search, got: {res}"
        );
    }

    /// The CONTEXT-mode twin of `grep_capped_result_spans_files_by_diversity_not_walk_order`'s
    /// control/row pair above. Context mode has its own overflow-construction site
    /// (`context_lines > 0` in `Grep::call`) which historically set `shown` and `hint`
    /// but never `total_is_lower_bound` — so a capped context-mode result and a
    /// complete one were indistinguishable at the one field every other branch relies
    /// on. `docs/issues/archive/2026-09-07-grep-context-mode-total-is-the-shown-count-and-the-floor-flag-misses-this-site.md`.
    #[tokio::test]
    async fn grep_context_mode_capped_collection_marks_the_total_as_a_floor() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        // 3 files x 3 matches = 9 matching lines, well past a limit of 4.
        for name in ["a.rs", "b.rs", "c.rs"] {
            std::fs::write(
                dir.path().join(name),
                "fn target_1() {}\nfn target_2() {}\nfn target_3() {}\n",
            )
            .unwrap();
        }
        let ctx = test_ctx().await;
        let tool = Grep;
        let path = dir.path().to_str().unwrap();

        let capped = tool
            .call(
                json!({ "pattern": "target", "path": path, "limit": 4, "context_lines": 1 }),
                &ctx,
            )
            .await
            .unwrap();
        let complete = tool
            .call(
                json!({ "pattern": "target", "path": path, "limit": 50, "context_lines": 1 }),
                &ctx,
            )
            .await
            .unwrap();

        // --- control row: a complete result hides nothing and says so by omission.
        assert!(
            complete.get("overflow").is_none(),
            "limit=50 over 9 matches must not overflow, got: {complete}"
        );

        // --- the row under test.
        let overflow = capped
            .get("overflow")
            .expect("limit=4 over 9 context-mode matches must overflow");
        assert_eq!(
            overflow
                .get("total_is_lower_bound")
                .and_then(|v| v.as_bool()),
            Some(true),
            "a collection-capped CONTEXT-mode result must mark its total as a floor, \
             got: {overflow}"
        );
        // The per-file tally of the hint comes from the same cut collection.
        let hint = overflow["hint"].as_str().unwrap();
        assert!(
            hint.contains("+ matches)") && !hint.contains("(1 matches)"),
            "a per-file tally of a cut collection must carry a `+`, got: {hint}"
        );

        // --- the cross-row assertion, on the header line a reader anchors on —
        // same shape as the non-context control/row pair, now covering the branch
        // that previously never set the flag `format_grep` reads to render it.
        let capped_text = tool.format_compact(&capped).unwrap();
        let complete_text = tool.format_compact(&complete).unwrap();
        assert!(
            !complete_text.contains("capped"),
            "a complete context-mode result must carry no incompleteness marker, got:\n{complete_text}"
        );
        let header = capped_text.lines().next().unwrap_or_default();
        assert!(
            header.contains("capped"),
            "the capped context-mode result's FIRST line must not read as a plain \
             count — that is the line a reader anchors on. Got: {header}"
        );
    }

    /// Buffer-path twin of the test above — `grep_in_buffer` carries its own
    /// context-mode overflow-construction site (separate from its non-context one,
    /// which `grep_buffer_capped_collection_marks_the_total_as_a_floor` already
    /// covers), and it had the identical gap: a bug filed against the filesystem
    /// path's context mode (`860023f8bf00006c`) enumerated three construction sites
    /// and missed this fourth one, which shares the defect exactly.
    #[tokio::test]
    async fn grep_buffer_context_mode_capped_collection_marks_the_total_as_a_floor() {
        use serde_json::json;
        let ctx = test_ctx().await;
        let body: String = (0..20).map(|i| format!("target_{i}\n")).collect();
        let raw = json!({ "id": "abc", "body": body }).to_string();
        let buf_id = ctx.output_buffer.store_tool("artifact", raw);

        let tool = Grep;
        let result = tool
            .call(
                json!({ "pattern": "target_", "path": buf_id, "limit": 5, "context_lines": 1 }),
                &ctx,
            )
            .await
            .unwrap();

        let overflow = result
            .get("overflow")
            .expect("limit=5 over 20 buffer context-mode matches must overflow");
        assert_eq!(
            overflow
                .get("total_is_lower_bound")
                .and_then(|v| v.as_bool()),
            Some(true),
            "the buffer path's context mode must mark a collection-capped total as a \
             floor, got: {overflow}"
        );

        let text = tool.format_compact(&result).unwrap();
        let header = text.lines().next().unwrap_or_default();
        assert!(
            header.contains("capped"),
            "the buffer context-mode header must carry the floor marker, got: {header}"
        );
    }

    /// `limit` counts matching LINES, which is only a proxy for output size — and
    /// the proxy collapses on generated single-line files. Measured 2026-08-16: one
    /// real call with `limit: 40` over a `*.json` glob buffered 4,427,639 tokens,
    /// and `grep` accounts for 68% of all buffered tokens in the corpus on a mere
    /// 3.0% overflow rate. The rate is low; the blast radius per incident is not.
    ///
    /// Mutation caught: removing the byte budget restores unbounded output under a
    /// limit the caller set correctly.
    #[tokio::test]
    async fn grep_bounds_output_bytes_not_only_matching_lines() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        // Minified-JSON shape: the whole file is one enormous line.
        let huge = format!("{{\"needle\":\"{}\"}}", "x".repeat(200_000));
        for i in 0..5 {
            std::fs::write(dir.path().join(format!("min{i}.json")), &huge).unwrap();
        }

        let ctx = test_ctx().await;
        let result = Grep
            .call(
                json!({ "pattern": "needle", "path": dir.path().to_str().unwrap(), "limit": 40 }),
                &ctx,
            )
            .await
            .unwrap();

        let payload = serde_json::to_string(&result).unwrap();
        assert!(
            payload.len() < 64_000,
            "grep output must be bounded by BYTES, not only by matching-line count; \
             limit=40 over five 200KB single-line files produced {} bytes",
            payload.len()
        );
    }

    /// A silently cut result reads as complete — the same defect class as the
    /// buffered-summary bug. If a line is clamped, the payload must say so.
    #[tokio::test]
    async fn grep_marks_a_clamped_line_instead_of_silently_cutting() {
        use serde_json::json;
        let dir = tempdir().unwrap();
        std::fs::write(
            dir.path().join("min.json"),
            format!("{{\"needle\":\"{}\"}}", "x".repeat(50_000)),
        )
        .unwrap();

        let ctx = test_ctx().await;
        let result = Grep
            .call(
                json!({ "pattern": "needle", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();

        let payload = serde_json::to_string(&result).unwrap();
        assert!(
            payload.contains("truncated"),
            "a clamped line must SAY it was clamped, got: {}",
            &payload[..payload.len().min(400)]
        );
    }

    /// The compile error for `pattern`. Taking the pattern as a parameter keeps
    /// clippy's `invalid_regex` lint, which reads literals, from rejecting the
    /// deliberately invalid patterns below.
    fn compile_error(pattern: &str) -> regex::Error {
        regex::Regex::new(pattern).unwrap_err()
    }

    #[test]
    fn invalid_regex_hint_names_look_around_not_escaping() {
        let hint = invalid_regex_hint(&compile_error("a(?!b)"));
        assert!(hint.contains("look-around"), "got: {hint}");
        assert!(!hint.contains("escape"), "got: {hint}");
    }

    #[test]
    fn invalid_regex_hint_keeps_escape_advice_for_other_errors() {
        assert!(invalid_regex_hint(&compile_error("a(b")).contains("escape"));
    }

    #[test]
    fn build_grep_regex_ignore_case_matches_mixed_case() {
        let (re, _) = build_grep_regex("foo", true, false).unwrap();
        assert!(re.is_match("FOO"));
        assert!(re.is_match("foo"));
        let (cs, _) = build_grep_regex("foo", false, false).unwrap();
        assert!(!cs.is_match("FOO"), "default must stay case-sensitive");
    }

    #[test]
    fn build_grep_regex_whole_word_excludes_substring() {
        let (re, _) = build_grep_regex("cat", false, true).unwrap();
        assert!(re.is_match("a cat sat"));
        assert!(
            !re.is_match("category"),
            "whole_word must not match substrings"
        );
    }

    #[tokio::test]
    async fn ignore_case_flag_from_input() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "Hello WORLD\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "world", "path": dir.path().to_str().unwrap(), "ignore_case": true }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 1);
    }

    #[tokio::test]
    async fn glob_filters_by_extension() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("keep.rs"), "TARGET\n").unwrap();
        std::fs::write(dir.path().join("skip.txt"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap(), "glob": "*.rs" }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 1, "only the .rs file matches");
    }

    /// The dispatch boundary rewrites aliases before `call()` runs (`call_content`
    /// → `normalize_params`). A direct `Grep.call` skips it, so these tests run the
    /// same two steps in the same order.
    async fn call_as_dispatched(mut input: Value, ctx: &ToolContext) -> Result<Value> {
        crate::tools::core::param_alias::normalize_params(&mut input, Grep.param_aliases());
        Grep.call(input, ctx).await
    }

    #[tokio::test]
    async fn grep_dash_i_is_honoured_as_ignore_case() {
        // Claude Code's native Grep spells it `-i`. Before the alias it was dropped
        // silently and the search ran case-sensitive, so a mixed-case hit vanished
        // with no sign that the flag was lost (2026-10-24 sweep: 82 calls).
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "Hello WORLD\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = call_as_dispatched(
            json!({ "pattern": "world", "path": dir.path().to_str().unwrap(), "-i": true }),
            &ctx,
        )
        .await
        .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 1, "-i must mean ignore_case");
    }

    #[tokio::test]
    async fn grep_string_encoded_ignore_case_is_honoured() {
        // 31 of the 82 `-i` calls sent the string "true", which `as_bool` rejects.
        // Every other boolean parameter in this crate reads through
        // `optional_bool_param`, which accepts it.
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "Hello WORLD\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "world", "path": dir.path().to_str().unwrap(), "ignore_case": "true" }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 1, "\"true\" must mean true");
    }

    #[tokio::test]
    async fn grep_native_context_spellings_become_context_lines() {
        // `-C`, `-A`, `-B` and `context` are the native Grep names for context_lines.
        // `-A`/`-B` map to the same key: the result is a superset of what was asked
        // for, never fewer lines.
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "before\nNEEDLE\nafter\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        for key in ["-C", "-A", "-B", "context"] {
            let r = call_as_dispatched(
                json!({ "pattern": "NEEDLE", "path": dir.path().to_str().unwrap(), key: 1 }),
                &ctx,
            )
            .await
            .unwrap();
            let s = r.to_string();
            assert!(
                s.contains("before") && s.contains("after"),
                "{key}: 1 must return the neighbouring lines: {s}"
            );
        }
    }

    #[tokio::test]
    async fn grep_refuses_multiline_instead_of_searching_line_by_line() {
        // grep matches one line at a time. `multiline: true` used to be dropped, so
        // a pattern spanning two lines returned a confident `0 matches`.
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "one\ntwo\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let err = Grep
            .call(
                json!({ "pattern": "one\\ntwo", "path": dir.path().to_str().unwrap(), "multiline": true }),
                &ctx,
            )
            .await
            .expect_err("multiline cannot be honoured, so it must be refused");
        let rec = err
            .downcast_ref::<RecoverableError>()
            .expect("a refusal the caller can act on");
        assert!(rec.message.contains("multiline"), "names the key: {rec:?}");

        // An explicit false asks for nothing, so it is not refused.
        Grep.call(
            json!({ "pattern": "one", "path": dir.path().to_str().unwrap(), "multiline": false }),
            &ctx,
        )
        .await
        .expect("multiline:false is the behaviour grep already has");
    }

    #[tokio::test]
    async fn grep_output_mode_content_is_the_default_and_the_per_file_shapes_mean_mode_files() {
        // 4,396 of 4,693 `output_mode` uses in the sweep were "content" — the default,
        // so ignoring it is correct. `files_with_matches`, `files` and `count` ask for
        // the per-file shape, which is `mode="files"`: grep does that and says so.
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "NEEDLE\nNEEDLE\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        for ok in ["content", "lines"] {
            Grep.call(
                json!({ "pattern": "NEEDLE", "path": dir.path().to_str().unwrap(), "output_mode": ok }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("output_mode={ok} is the default shape: {e}"));
        }
        for files in ["files_with_matches", "files", "count"] {
            let r = Grep
                .call(
                    json!({ "pattern": "NEEDLE", "path": dir.path().to_str().unwrap(), "output_mode": files }),
                    &ctx,
                )
                .await
                .unwrap_or_else(|e| panic!("output_mode={files} means mode=\"files\": {e}"));
            assert_eq!(
                r["files_count"].as_u64(),
                Some(1),
                "{files}: the files shape: {r}"
            );
            assert!(
                r.get("file_groups").is_none(),
                "{files}: no line content: {r}"
            );
            let text = format_grep(&r);
            assert!(
                text.contains("output_mode") && text.contains("mode=\"files\""),
                "{files}: says what it understood: {text}"
            );
        }
        // An explicit `mode` is the caller's own spelling and wins; the note names the key.
        let r = Grep
            .call(
                json!({ "pattern": "NEEDLE", "path": dir.path().to_str().unwrap(), "mode": "lines", "output_mode": "count" }),
                &ctx,
            )
            .await
            .unwrap();
        assert!(r.get("file_groups").is_some(), "explicit mode wins: {r}");
        assert!(
            format_grep(&r).contains("output_mode"),
            "the ignored key is named"
        );
        // A value that names no known shape is still refused.
        let err = Grep
            .call(
                json!({ "pattern": "NEEDLE", "path": dir.path().to_str().unwrap(), "output_mode": "json" }),
                &ctx,
            )
            .await
            .expect_err("an unknown output shape cannot be guessed");
        let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
        let text = format!("{rec:?}");
        assert!(
            text.contains("output_mode") && text.contains("mode"),
            "names the key and the working spelling: {text}"
        );
    }

    #[tokio::test]
    async fn a_per_file_output_mode_is_still_refused_on_a_buffer_search() {
        // `grep_in_buffer` has no per-file shape and ignores `output_mode`, so accepting
        // it there would return matching lines under a count request, with no note.
        let ctx = test_ctx().await;
        let buf_id = ctx
            .output_buffer
            .store_tool("symbols", "NEEDLE one\nNEEDLE two\n".to_string());
        let err = Grep
            .call(
                json!({ "pattern": "NEEDLE", "path": buf_id, "output_mode": "count" }),
                &ctx,
            )
            .await
            .expect_err("a buffer has no per-file shape, so the key must be refused");
        let rec = err.downcast_ref::<RecoverableError>().expect("recoverable");
        let text = format!("{rec:?}");
        assert!(
            text.contains("output_mode") && text.contains("files"),
            "names the key and the working spelling: {text}"
        );
    }

    #[tokio::test]
    async fn the_output_mode_note_survives_a_files_search_with_no_match() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "NEEDLE\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "ABSENT_PATTERN", "path": dir.path().to_str().unwrap(), "output_mode": "count" }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap_or(0), 0, "no match: {r}");
        assert!(
            format_grep(&r).contains("output_mode"),
            "a zero-match result keeps the note: {}",
            format_grep(&r)
        );
    }

    #[tokio::test]
    async fn an_invalid_mode_value_does_not_win_over_a_per_file_output_mode() {
        // `mode="count"` names no shape of grep, so it is not "the caller's own spelling":
        // output_mode="files" is understood as mode="files", not ignored in favour of it.
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "NEEDLE\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "NEEDLE", "path": dir.path().to_str().unwrap(), "mode": "count", "output_mode": "files" }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["files_count"].as_u64(), Some(1), "files shape: {r}");
        assert!(
            !format_grep(&r).contains("ignored"),
            "the note must not present mode=\"count\" as a valid choice: {}",
            format_grep(&r)
        );
    }

    #[tokio::test]
    async fn grep_accepts_file_path_alias_for_scope() {
        // file_path must actually scope the search — not silently fall back to
        // "." (project root). Decoy at root + hit in sub/ discriminates the two.
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("hit.rs"), "NEEDLE\n").unwrap();
        std::fs::write(dir.path().join("decoy.rs"), "NEEDLE\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let r = Grep
            .call(
                json!({ "pattern": "NEEDLE", "file_path": sub.to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        let s = r.to_string();
        assert!(s.contains("hit.rs"), "should find the in-scope match: {s}");
        assert!(
            !s.contains("decoy.rs"),
            "file_path must scope to sub/, not fall back to project root: {s}"
        );
    }

    #[tokio::test]
    async fn include_hidden_searches_dotfiles() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(".env"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let off = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            off["total"].as_u64().unwrap(),
            0,
            "hidden skipped by default"
        );
        let on = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap(), "include_hidden": true }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(on["total"].as_u64().unwrap(), 1);
    }

    #[tokio::test]
    async fn a_gitignore_outside_a_git_repo_is_not_applied() {
        // Pins `WalkBuilder::require_git`'s default, which is the whole premise of the gate on
        // the gitignore clause: if gitignore rules applied outside a worktree too, gating the
        // clause on finding a `.git` would silence it exactly where it was needed. A premise a
        // fix rests on earns a test that fails when the dependency changes it.
        let dir = tempdir_with_no_git_above();
        std::fs::write(dir.path().join(".gitignore"), "secret.txt\n").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["total"].as_u64().unwrap(),
            1,
            "no .git here, so the .gitignore must not be honoured: {r}"
        );
    }
    #[test]
    fn an_ancestor_git_is_named_whether_it_is_a_directory_or_a_worktree_link_file() {
        // The helper is what turns an unexplained `left: 0 right: 1` into a named cause, so it must
        // see both forms of `.git`: the directory of a clone and the one-line file a linked worktree
        // leaves. It must also stop at the NEAREST one.
        let outer = tempfile::tempdir().unwrap();
        let inner = outer.path().join("a").join("b");
        std::fs::create_dir_all(&inner).unwrap();

        std::fs::create_dir(outer.path().join(".git")).unwrap();
        assert_eq!(
            ambient_git_above(&inner).as_deref(),
            Some(outer.path()),
            "a `.git` directory two levels up must be found"
        );

        std::fs::remove_dir(outer.path().join(".git")).unwrap();
        std::fs::write(outer.path().join("a").join(".git"), "gitdir: /elsewhere\n").unwrap();
        assert_eq!(
            ambient_git_above(&inner).as_deref(),
            Some(outer.path().join("a").as_path()),
            "a `.git` file one level up must be found, and found before any farther one"
        );
    }
    #[test]
    fn an_ancestor_jj_marker_is_named_like_a_git_one() {
        // `ignore` 0.4.25 (`dir.rs`, `add_parents` and `add_child_path`) treats a `.jj` directory
        // exactly like a `.git`: it turns gitignore rules on. So a `.jj` above the tempdir
        // reproduces `left: 0 right: 1` too, and a helper that only looked for `.git` would let it
        // fail unexplained.
        let outer = tempfile::tempdir().unwrap();
        let inner = outer.path().join("a");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir(outer.path().join(".jj")).unwrap();
        assert_eq!(
            ambient_git_above(&inner).as_deref(),
            Some(outer.path()),
            "a `.jj` directory above must be found"
        );
    }

    #[tokio::test]
    async fn a_jj_workspace_applies_gitignore_so_the_widened_zero_names_it() {
        // Same gate as `a_gitignore_outside_a_git_repo_is_not_applied`, other side: `ignore`
        // applies `.gitignore` rules inside a `.jj` workspace (no `.git` at all), so the clause
        // that says a second filter is standing must fire there too.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".jj")).unwrap();
        std::fs::write(dir.path().join(".gitignore"), "secret.txt\n").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap(), "include_hidden": true }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["total"].as_u64().unwrap(),
            0,
            "premise: gitignore is applied in a .jj workspace: {r}"
        );
        let warning = r["completeness_warning"].as_str().unwrap_or("");
        assert!(
            warning.contains("Gitignore rules"),
            "the zero is caused by a gitignore rule and the warning must say so: {r}"
        );
    }

    #[tokio::test]
    async fn widening_past_hidden_names_the_gitignore_filter_it_cannot_lift() {
        // The reported defect. The hidden clause names `.scratch/` and prescribes
        // include_hidden=true; passing it does reach the directory, but a NESTED .gitignore
        // prunes the contents, and the resulting zero used to be bare — so acting on the
        // warning made the caller strictly less informed.
        //
        // `.scratch/` is deliberately NOT itself ignored, only its subtree is. That is what
        // makes a root-level list of gitignored entries useless here, and why the clause names
        // the mechanism instead of a path. See R-121.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let scratch = dir.path().join(".scratch");
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::write(scratch.join(".gitignore"), "*\n").unwrap();
        std::fs::write(scratch.join("ledger.md"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let narrow = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(narrow["total"].as_u64().unwrap(), 0, "hidden by default");
        let narrow_w = narrow["completeness_warning"].as_str().unwrap();
        assert!(
            narrow_w.contains(".scratch/"),
            "the hidden clause should still name the directory: {narrow_w}"
        );

        let widened = Grep
            .call(
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap(), "include_hidden": true }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            widened["total"].as_u64().unwrap(),
            0,
            "the nested .gitignore still prunes it"
        );
        let widened_w = widened["completeness_warning"]
            .as_str()
            .expect("a widened search that still found nothing must not go bare");
        assert!(
            widened_w.contains("Gitignore rules"),
            "must name the filter include_hidden did not lift: {widened_w}"
        );
    }

    #[tokio::test]
    async fn a_trustworthy_zero_stays_bare_inside_a_git_repo() {
        // The default path stays byte-identical to before the gitignore clause existed: a
        // clean walk with nothing hidden returns a bare zero even inside a worktree. `None`
        // is what stops the warning becoming noise attached to every empty result, and a
        // condition that fired on every zero would have spent it.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(dir.path().join("code.rs"), "fn present() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        // Bootstrapping the agent inside a worktree registers `.codescout/private-memories/`
        // via `MemoryStore::ensure_gitignored`, which writes a `.gitignore` at the root. That
        // is a hidden file, so the hidden clause fires on it — correctly, and for a reason
        // that has nothing to do with what this test is pinning. Clear it to get the clean
        // tree the assertion is about. Tolerant of absence: if the bootstrap stops writing
        // it, this test should keep testing its own subject rather than start failing.
        let _ = std::fs::remove_file(dir.path().join(".gitignore"));
        let r = Grep
            .call(
                json!({ "pattern": "absent_xyz", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 0);
        assert!(
            r.get("completeness_warning").is_none(),
            "nothing hidden and nothing widened — this zero must stay bare: {r}"
        );
    }

    #[tokio::test]
    async fn widening_outside_a_git_repo_stays_bare() {
        // The other half of the gate. Outside a worktree the `ignore` crate applies no
        // gitignore rules at all, so claiming a filter stood in the way would be true only
        // vacuously — the shape that trains readers to skip warnings.
        let dir = tempdir_with_no_git_above();
        std::fs::write(dir.path().join("code.rs"), "fn present() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "absent_xyz", "path": dir.path().to_str().unwrap(), "include_hidden": true }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 0);
        assert!(
            r.get("completeness_warning").is_none(),
            "no git worktree, so no gitignore filter to warn about: {r}"
        );
    }

    #[tokio::test]
    async fn mode_files_returns_ranked_counts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("many.rs"), "X\nX\nX\n").unwrap();
        std::fs::write(dir.path().join("one.rs"), "X\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "X", "path": dir.path().to_str().unwrap(), "mode": "files" }),
                &ctx,
            )
            .await
            .unwrap();
        assert!(
            r.get("file_groups").is_none(),
            "files mode has no per-line groups"
        );
        let files = r["files"].as_array().unwrap();
        assert_eq!(
            files[0]["count"].as_u64().unwrap(),
            3,
            "ranked by count desc"
        );
        assert_eq!(r["total"].as_u64().unwrap(), 4);
        assert_eq!(r["files_count"].as_u64().unwrap(), 2);
    }

    #[test]
    fn enclosing_symbol_returns_innermost_name_path() {
        use crate::symbol_model::{SymbolInfo, SymbolKind};
        fn sym(name_path: &str, start: u32, end: u32, children: Vec<SymbolInfo>) -> SymbolInfo {
            SymbolInfo {
                name: name_path.rsplit('/').next().unwrap().to_string(),
                name_path: name_path.to_string(),
                kind: SymbolKind::Function,
                file: std::path::PathBuf::from("x.rs"),
                start_line: start,
                end_line: end,
                range_start_line: None,
                start_col: 0,
                children,
                detail: None,
            }
        }
        // impl Foo (10..30) { fn bar (15..25) { ... } }
        let syms = vec![sym(
            "impl Foo",
            10,
            30,
            vec![sym("impl Foo/bar", 15, 25, vec![])],
        )];
        assert_eq!(
            enclosing_symbol(&syms, 20),
            Some("impl Foo/bar".to_string()),
            "innermost wins"
        );
        assert_eq!(
            enclosing_symbol(&syms, 12),
            Some("impl Foo".to_string()),
            "outer when not in child"
        );
        assert_eq!(enclosing_symbol(&syms, 99), None, "outside all symbols");
    }

    #[tokio::test]
    async fn grep_attaches_enclosing_symbol_when_small() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("code.rs"),
            "fn alpha() {\n    let needle = 1;\n}\n",
        )
        .unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "needle", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        let item = &r["file_groups"][0]["items"][0];
        assert_eq!(item["symbol"].as_str().unwrap(), "alpha");
    }

    #[tokio::test]
    async fn grep_no_symbol_for_markdown() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("doc.md"), "# Title\nneedle here\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "needle", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert!(r["file_groups"][0]["items"][0].get("symbol").is_none());
    }

    #[tokio::test]
    async fn mode_files_renders_in_compact_output() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("many.rs"), "X\nX\nX\n").unwrap();
        std::fs::write(dir.path().join("one.rs"), "X\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "X", "path": dir.path().to_str().unwrap(), "mode": "files" }),
                &ctx,
            )
            .await
            .unwrap();
        let text = format_grep(&r);
        assert!(
            !text.is_empty() && text != "0 matches",
            "files-mode output must not be empty, got: {text:?}"
        );
        assert!(
            text.contains("matches in") && text.contains("files"),
            "expected a 'N matches in M files' header, got: {text}"
        );
        assert!(
            text.contains("many.rs") && text.contains("one.rs"),
            "expected both files listed with counts, got: {text}"
        );
    }

    #[tokio::test]
    async fn compact_output_includes_enclosing_symbol() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("code.rs"),
            "fn alpha() {\n    let needle = 1;\n}\n",
        )
        .unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({ "pattern": "needle", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        let text = format_grep(&r);
        assert!(
            text.contains("[alpha]"),
            "expected enclosing symbol annotation in compact output, got: {text}"
        );
    }

    #[tokio::test]
    async fn buffer_suggestion_absent_when_matches_exist() {
        let ctx = test_ctx().await;
        let buf_id = ctx
            .output_buffer
            .store_tool("probe", "{\"my_symbol\": \"value here\"}".to_string());
        let r = Grep
            .call(json!({ "pattern": "my_symbol", "path": buf_id }), &ctx)
            .await
            .unwrap();
        assert!(
            r.get("suggestion").is_none(),
            "no suggestion expected when matches exist, got: {r:?}"
        );
    }

    /// A `.err` handle must answer from STDERR, and the stdout control is what makes that a
    /// measurement rather than a coincidence.
    ///
    /// Asserts on `total`, not on a substring of the rendered response. The first draft used
    /// `format!("{r:?}").contains(...)` and failed against correct code: grep's `suggestion`
    /// field ECHOES THE PATTERN back ("Consider: symbols(name='STDOUT_ONLY_TOKEN')"), so the
    /// blob contains the token on a zero-match response. The discriminator was already in the
    /// output, unused, while the test reached for a proxy for it.
    ///
    /// BUG docs/issues/archive/2026-09-14-read-file-and-grep-accept-a-err-handle-and-silently-answer-from-stdout.md
    #[tokio::test]
    async fn grep_on_an_err_handle_searches_stderr_not_stdout() {
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store(
            "failing".to_string(),
            "STDOUT_ONLY_TOKEN\n".to_string(),
            "STDERR_ONLY_TOKEN\n".to_string(),
            1,
        );
        let err_handle = format!("{buf_id}.err");

        let hit = Grep
            .call(
                json!({ "pattern": "STDERR_ONLY_TOKEN", "path": err_handle.clone() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            hit["total"], 1,
            "a .err handle must search stderr; got {hit:?}"
        );

        // The direction that actually failed: stdout must NOT be reachable through .err.
        // Without this the fix is indistinguishable from concatenating both streams, which
        // would satisfy the assertion above and still mislead every caller.
        let miss = Grep
            .call(
                json!({ "pattern": "STDOUT_ONLY_TOKEN", "path": err_handle }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            miss["total"], 0,
            "stdout must not be reachable through a .err handle; got {miss:?}"
        );

        // And the bare handle still answers from stdout — the contract this fix must not move.
        let bare = Grep
            .call(
                json!({ "pattern": "STDOUT_ONLY_TOKEN", "path": buf_id }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            bare["total"], 1,
            "a bare handle must still answer from stdout; got {bare:?}"
        );
    }

    #[tokio::test]
    async fn glob_and_ignore_case_compose() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("keep.rs"), "TaRgEt\n").unwrap();
        std::fs::write(dir.path().join("skip.txt"), "TaRgEt\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let r = Grep
            .call(
                json!({
                    "pattern": "target",
                    "path": dir.path().to_str().unwrap(),
                    "glob": "*.rs",
                    "ignore_case": true,
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 1, "result: {r:?}");
    }

    /// 2026-07-18: existing glob tests only cover wildcard patterns (`"*.rs"`).
    /// Regression coverage for a literal, wildcard-free `glob` value matched
    /// against a multi-segment relative path — the originally reported bug
    /// (a false negative here) was not reproducible on retest, but this gap
    /// in coverage was real and worth closing.
    #[tokio::test]
    async fn glob_matches_literal_multi_segment_path() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub").join("dir");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("file.rs"), "TARGET\n").unwrap();
        std::fs::write(dir.path().join("file.rs"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let r = Grep
            .call(
                json!({
                    "pattern": "TARGET",
                    "path": dir.path().to_str().unwrap(),
                    "glob": "sub/dir/file.rs",
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["total"].as_u64().unwrap(),
            1,
            "literal multi-segment glob must match the nested file only: {r:?}"
        );
        let s = r.to_string();
        assert!(
            s.contains("sub") && s.contains("dir") && s.contains("file.rs"),
            "result must reference the nested file: {s}"
        );
    }

    /// Same as above but with the array form of `glob`, and asserting the
    /// root-level decoy file (outside the literal path) is excluded.
    #[tokio::test]
    async fn glob_array_matches_literal_multi_segment_path_only() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub").join("dir");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("file.rs"), "TARGET\n").unwrap();
        std::fs::write(dir.path().join("other.rs"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let r = Grep
            .call(
                json!({
                    "pattern": "TARGET",
                    "path": dir.path().to_str().unwrap(),
                    "glob": ["sub/dir/file.rs"],
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["total"].as_u64().unwrap(),
            1,
            "array-form literal glob must match only the nested file: {r:?}"
        );
        let s = r.to_string();
        assert!(
            !s.contains("other.rs"),
            "file outside the literal glob must never be included: {s}"
        );
    }

    /// A glob that admits no file at all returns a bare zero, which reads as "the
    /// pattern is absent" when it means "no file was ever opened".
    ///
    /// This is the RELATIVE form of the hole `unsatisfiable_absolute_glob` guards:
    /// overrides are matched against a walk rooted at the resolved `search_path`,
    /// which `path` sets — so a glob written relative to the PROJECT root (the form
    /// this tool's own `glob` doc example uses, `["src/**", "*.md"]`) is
    /// unsatisfiable the moment `path` narrows the root, and nothing says so.
    /// Confirmed live 2026-08-27 against this repo: `glob="src/tools/grep.rs"`
    /// returns 1 match bare and 0 with `path="src"`, same pattern, same file.
    ///
    /// See `docs/issues/archive/2026-07-18-grep-glob-literal-path-false-negative-unconfirmed.md`.
    #[tokio::test]
    async fn glob_that_admits_no_file_names_the_glob_instead_of_a_bare_zero() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub").join("dir");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("file.rs"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        // Control: the file is findable, so a zero below is about the filter.
        let ok = Grep
            .call(
                json!({
                    "pattern": "TARGET",
                    "path": sub.to_str().unwrap(),
                    "glob": "file.rs",
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            ok["total"].as_u64().unwrap(),
            1,
            "control: a root-relative glob under this path matches: {ok:?}"
        );

        // Same file, same pattern — glob written relative to the project root
        // while `path` roots the walk at `sub/dir`. Admits nothing.
        let r = Grep
            .call(
                json!({
                    "pattern": "TARGET",
                    "path": sub.to_str().unwrap(),
                    "glob": "sub/dir/file.rs",
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["total"].as_u64().unwrap(),
            0,
            "precondition: the glob admits nothing: {r:?}"
        );
        let w = r["completeness_warning"].as_str().unwrap_or_default();
        assert!(
            w.contains("passed the glob filter"),
            "a zero from a glob that opened no file must name the glob as the cause — \
                 otherwise it reads as a finding: {r:?}"
        );
    }

    /// `None` is load-bearing (see `completeness_warning`): a glob that DOES admit
    /// files and simply finds nothing must not be blamed for the zero, or the clause
    /// attaches to every empty result and stops being read.
    ///
    /// Asserted on the glob clause specifically rather than on the absence of any
    /// warning: `rooted_ctx` writes a `.gitignore` at the root, so the pre-existing
    /// hidden-paths clause fires here and is correct to. That clause also contains the
    /// word "glob" ("a glob cannot re-admit them"), which is why this test and its
    /// sibling both match the full phrase rather than the bare word.
    #[tokio::test]
    async fn a_glob_that_admits_files_but_finds_nothing_stays_a_bare_zero() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("file.rs"), "SOMETHING ELSE\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let r = Grep
            .call(
                json!({
                    "pattern": "TARGET",
                    "path": dir.path().to_str().unwrap(),
                    "glob": "*.rs",
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["total"].as_u64().unwrap(), 0);
        assert!(
            !r["completeness_warning"]
                .as_str()
                .unwrap_or_default()
                .contains("passed the glob filter"),
            "the glob admitted a file and the pattern was genuinely absent — this zero \
                 must not blame the glob for it: {r:?}"
        );
    }

    #[tokio::test]
    async fn zero_match_over_a_tree_with_a_hidden_dir_says_it_was_not_searched() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
        std::fs::write(
            dir.path().join(".github/workflows/ci.yml"),
            "run: cargo test -- --skip TARGET_NAME\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("visible.rs"), "fn main() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({ "pattern": "TARGET_NAME", "path": dir.path().to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        let w = res["completeness_warning"].as_str().expect(
            "a zero over a tree with a pruned hidden dir must say the dir was not searched",
        );
        assert!(w.contains(".github/"), "must name the pruned entry: {w}");
        assert!(w.contains("include_hidden"), "must name the remedy: {w}");
    }
    /// Fixture for the hidden-remedy premise tests: a visible `src/a.rs` that does not hold
    /// the pattern, and a pruned `.github/ci.yml` that does. Searched from the tree root, so
    /// `hidden_at_root` names `.github/`.
    async fn hidden_dir_holds_the_pattern() -> (tempfile::TempDir, ToolContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".github")).unwrap();
        std::fs::write(dir.path().join(".github/ci.yml"), "TARGET_NAME\n").unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/a.rs"), "fn main() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        (dir, ctx)
    }

    /// The warning for a zero-match search of the fixture under `glob`, or `""` when none.
    async fn zero_warning_under_glob(
        dir: &std::path::Path,
        ctx: &ToolContext,
        glob: Value,
    ) -> String {
        let res = Grep
            .call(
                json!({
                    "pattern": "TARGET_NAME",
                    "path": dir.to_str().unwrap(),
                    "glob": glob,
                }),
                ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0, "precondition: {res}");
        res["completeness_warning"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }

    /// The hidden-paths clause asserts a remedy (`include_hidden=true`) and names root
    /// entries as the thing a pattern could be hiding in. That is only a claim about this
    /// query when a glob could reach those entries. A glob anchored under a visible first
    /// segment (`docs/x.md`, `src/*.rs`) cannot match anything under a root-level dot entry
    /// — and `include_hidden` does not change that — so naming `.github/` beside it blames a
    /// directory the query could not have touched, and ends the search for the real cause.
    ///
    /// Measured on this project's `usage.db` (2026-10-05): 37 of the 242 grep zeros that
    /// carried the hidden clause were glob-starved, and 23 of those 37 used only globs
    /// anchored under a visible first segment (`docs/issues/*.md`, `src/**/*.rs`,
    /// `tests/cap_probe.rs`, ...). The other 14 were dot-anchored (`.github/workflows/*.yml`),
    /// floating (`*.mjs`) or a buffer ref, and keep the clause.
    #[tokio::test]
    async fn a_glob_anchored_under_a_visible_dir_does_not_name_the_hidden_remedy() {
        let (dir, ctx) = hidden_dir_holds_the_pattern().await;

        // Starved: nothing under `src/` is named `nope.rs`, so no file was opened.
        let starved = zero_warning_under_glob(dir.path(), &ctx, json!("src/nope.rs")).await;
        assert!(
            starved.contains("passed the glob filter"),
            "precondition: this zero is glob-starved and must say so: {starved}"
        );
        assert!(
            !starved.contains("include_hidden") && !starved.contains(".github/"),
            "no glob here can reach `.github/`, so the hidden remedy is an unchecked cause: \
             {starved}"
        );

        // Not starved: the glob admits `src/a.rs` and the pattern is absent from it. Same
        // premise failure, and the zero is otherwise trustworthy — a bare zero.
        let admitted = zero_warning_under_glob(dir.path(), &ctx, json!("src/*.rs")).await;
        assert!(
            !admitted.contains("include_hidden") && !admitted.contains(".github/"),
            "an anchored glob that admits files cannot reach `.github/` either: {admitted}"
        );

        // Array form goes through the same predicate: every glob is anchored under `src/`.
        let array =
            zero_warning_under_glob(dir.path(), &ctx, json!(["src/nope.rs", "src/b/*.rs"])).await;
        assert!(
            !array.contains("include_hidden"),
            "every glob in the array is anchored under a visible dir: {array}"
        );
    }

    /// Positive twin of the test above: each of these globs CAN reach a root dot entry, so
    /// narrowing on them would hide a remedy that is real. A narrowing that fired on every
    /// glob would pass the test above and fail here.
    #[tokio::test]
    async fn a_glob_that_can_reach_a_hidden_root_entry_still_names_the_remedy() {
        let (dir, ctx) = hidden_dir_holds_the_pattern().await;
        let abs_inside = format!("{}/.github/ci.yml", dir.path().display());
        for glob in [
            // dot-anchored: the pattern's own target is the pruned directory
            json!(".github/*.yml"),
            // floating: a basename glob matches at any depth, including under `.github/`
            json!("*.yml"),
            // wildcard-leading first segment
            json!("**/ci.yml"),
            // one reaching glob among anchored ones is enough
            json!(["src/nope.rs", ".github/ci.yml"]),
            // absolute and INSIDE the root: its first segment is the root's own path, and
            // the part that decides reachability comes after it
            json!(abs_inside),
        ] {
            let w = zero_warning_under_glob(dir.path(), &ctx, glob.clone()).await;
            assert!(
                w.contains("include_hidden") && w.contains(".github/"),
                "glob {glob} can reach `.github/`, so the zero must still name it: {w}"
            );
        }
    }

    /// A negation excludes; it never admits, so it is not a reason to think hidden entries
    /// are out of reach. With only negations the walk is as wide as with no glob at all.
    #[tokio::test]
    async fn a_negation_only_glob_keeps_the_hidden_remedy() {
        let (dir, ctx) = hidden_dir_holds_the_pattern().await;
        let w = zero_warning_under_glob(dir.path(), &ctx, json!("!src/skip.rs")).await;
        assert!(
            w.contains("include_hidden") && w.contains(".github/"),
            "a negation admits nothing and narrows nothing: {w}"
        );
    }

    #[tokio::test]
    async fn zero_match_over_a_clean_tree_returns_a_bare_zero() {
        // Searches a subdirectory so the project root's `.codescout/` (created by rooted_ctx)
        // is out of scope. This pins the None branch: without it the warning would ride along
        // on every empty result and stop being read in the cases that matter.
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.rs"), "fn main() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({ "pattern": "ABSENT_PATTERN", "path": sub.to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        assert!(
            res.get("completeness_warning").is_none(),
            "a walk with nothing pruned must leave the zero bare: {res}"
        );
    }

    /// A zero where every admitted file was skipped as binary read nothing, so it is not a
    /// finding about the pattern (a UTF-16 text file holds NUL bytes). Named by the counter.
    #[tokio::test]
    async fn a_zero_where_every_file_was_skipped_as_binary_says_nothing_was_read() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            sub.join("blob.txt"),
            [b'T', b'A', b'R', 0x00, b'G', b'E', b'T'],
        )
        .unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({ "pattern": "TAR", "path": sub.to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        let w = res["completeness_warning"].as_str().unwrap_or_default();
        assert!(w.contains("skipped as binary"), "{res}");
        assert!(
            format_grep(&res).contains("skipped as binary"),
            "the rendered zero must carry the note"
        );
    }

    /// The other half: a binary file beside a readable text file does not taint the zero, or the
    /// note would ride on every zero over a tree that holds an image.
    #[tokio::test]
    async fn a_zero_beside_a_skipped_binary_file_stays_bare() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("blob.bin"), [0x00, 0x01]).unwrap();
        std::fs::write(sub.join("a.rs"), "fn main() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({ "pattern": "ABSENT_PATTERN", "path": sub.to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        assert!(res.get("completeness_warning").is_none(), "{res}");
    }

    #[tokio::test]
    async fn metadata_dirs_alone_do_not_trigger_the_warning() {
        // `.git` and `.codescout` exist by construction in every project codescout touches, so
        // if they counted, every zero-match everywhere would carry a warning.
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir_all(sub.join(".git")).unwrap();
        std::fs::create_dir_all(sub.join(".codescout")).unwrap();
        std::fs::write(sub.join("a.rs"), "fn main() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({ "pattern": "ABSENT_PATTERN", "path": sub.to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        assert!(
            res.get("completeness_warning").is_none(),
            "machine-managed metadata dirs must not trigger the warning: {res}"
        );
    }

    #[tokio::test]
    async fn include_hidden_suppresses_the_warning_even_on_a_zero() {
        // Narrowed 2026-08-27, and the name is kept because an archived bug file cites it.
        // `include_hidden=true` no longer suppresses the warning unconditionally: inside a
        // git worktree it now draws the gitignore clause, since that filter is independent of
        // the dotfile one and the flag never lifted it. What this fixture pins is the other
        // side of that gate — no `.git` here, so the `ignore` crate applies no gitignore rules
        // (`require_git` defaults to true), nothing was pruned, and the zero is trustworthy.
        // The worktree case is `widening_past_hidden_names_the_gitignore_filter_it_cannot_lift`.
        let dir = tempdir_with_no_git_above();
        std::fs::create_dir_all(dir.path().join(".github")).unwrap();
        std::fs::write(dir.path().join(".github/ci.yml"), "nothing here\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({
                    "pattern": "ABSENT_PATTERN",
                    "path": dir.path().to_str().unwrap(),
                    "include_hidden": true
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        assert!(
            res.get("completeness_warning").is_none(),
            "nothing was pruned, so this zero is trustworthy: {res}"
        );
    }

    /// One `grep` call inside a cause-sink scope; returns the cause it recorded.
    async fn grep_cause(
        ctx: &ToolContext,
        input: serde_json::Value,
    ) -> Option<crate::usage::completeness_cause::Cause> {
        use crate::usage::completeness_cause::CAUSE_SINK;
        CAUSE_SINK
            .scope(std::cell::RefCell::new(None), async {
                let _ = Grep.call(input, ctx).await.unwrap();
                CAUSE_SINK.with(|s| *s.borrow())
            })
            .await
    }

    /// `usage.db` could not split warned `grep` zeros by cause: the warning is compact text. Each
    /// clause of the zero warning records its own cause, and a clean zero records none.
    #[tokio::test]
    async fn a_warned_grep_zero_records_the_cause_of_its_warning() {
        use crate::usage::completeness_cause::Cause;

        // Hidden paths: both the lines branch and the files branch carry the warning.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".github")).unwrap();
        std::fs::write(dir.path().join(".github/ci.yml"), "TARGET_NAME\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let root = dir.path().to_str().unwrap();
        for mode in ["lines", "files"] {
            assert_eq!(
                grep_cause(
                    &ctx,
                    json!({ "pattern": "TARGET_NAME", "path": root, "mode": mode })
                )
                .await,
                Some(Cause::HiddenSkipped),
                "mode {mode}"
            );
        }

        // A glob that admits nothing under the walk root.
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub").join("dir");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("file.rs"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        assert_eq!(
            grep_cause(
                &ctx,
                json!({ "pattern": "TARGET", "path": sub.to_str().unwrap(), "glob": "sub/dir/file.rs" })
            )
            .await,
            Some(Cause::GlobStarved)
        );

        // Every admitted file is binary.
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("blob.txt"), [b'T', b'A', b'R', 0x00, b'G']).unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        assert_eq!(
            grep_cause(
                &ctx,
                json!({ "pattern": "TAR", "path": src.to_str().unwrap() })
            )
            .await,
            Some(Cause::BinaryOnly)
        );

        // `include_hidden` lifted the dotfile filter; gitignore still stands.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(".jj")).unwrap();
        std::fs::write(dir.path().join(".gitignore"), "secret.txt\n").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "TARGET\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        assert_eq!(
            grep_cause(
                &ctx,
                json!({ "pattern": "TARGET", "path": dir.path().to_str().unwrap(), "include_hidden": true })
            )
            .await,
            Some(Cause::Gitignored)
        );

        // The guard: a clean zero carries no warning and no cause. The search roots at a subdirectory,
        // as `metadata_dirs_alone_do_not_trigger_the_warning` does: `rooted_ctx` leaves a dotfile at
        // the PROJECT root, which the hidden clause would name.
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.txt"), "hello\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        assert_eq!(
            grep_cause(
                &ctx,
                json!({ "pattern": "absent_needle", "path": sub.to_str().unwrap() })
            )
            .await,
            None
        );
    }

    #[tokio::test]
    async fn files_mode_zero_match_carries_the_completeness_warning() {
        // mode="files" returns from its own branch, so it needs the warning wired separately —
        // the shape of bug that hides in an early return.
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".github")).unwrap();
        std::fs::write(dir.path().join(".github/ci.yml"), "TARGET_NAME\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({
                    "pattern": "TARGET_NAME",
                    "path": dir.path().to_str().unwrap(),
                    "mode": "files"
                }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        assert!(
            res["completeness_warning"]
                .as_str()
                .unwrap_or_default()
                .contains(".github/"),
            "files mode returns early and needs its own warning: {res}"
        );
    }

    #[test]
    fn format_grep_surfaces_the_completeness_warning_on_zero_matches() {
        let out = format_grep(&json!({
            "total": 0,
            "completeness_warning": "Hidden paths were not searched, including .github/ at the search root."
        }));
        assert!(out.starts_with("0 matches"), "{out}");
        assert!(
            out.contains(".github/"),
            "the warning must survive the zero-match early return: {out}"
        );
    }

    #[test]
    fn format_grep_leaves_a_trustworthy_zero_bare() {
        let out = format_grep(&json!({ "total": 0 }));
        assert_eq!(out, "0 matches");
    }
    /// FR 2026-11-21 (`grep` with `context_lines` says `9 matches` for 20 matching lines): in
    /// context mode `total` counts blocks, while each file line counts matching lines. The header
    /// must use the file line's unit and name the block count when the two differ.
    #[test]
    fn format_grep_context_header_counts_matching_lines_not_blocks() {
        let out = format_grep(&json!({
            "total": 2,
            "context_lines": 1,
            "matches": [
                { "file": "a.rs", "match_lines": [2, 3, 4], "start_line": 1, "content": "x\nm\nm\nm\nx" },
                { "file": "a.rs", "match_lines": [10], "start_line": 9, "content": "x\nm\nx" },
            ],
        }));
        assert!(
            out.starts_with("4 matches in 2 blocks\n"),
            "header must count the 4 matching lines and name the 2 blocks: {out}"
        );
        assert!(out.contains("a.rs (4)"), "{out}");
    }

    /// When every block holds one matching line the two units agree, so the header stays bare.
    #[test]
    fn format_grep_context_header_stays_bare_when_blocks_equal_matches() {
        let out = format_grep(&json!({
            "total": 2,
            "context_lines": 1,
            "matches": [
                { "file": "a.rs", "match_lines": [2], "start_line": 1, "content": "x\nm\nx" },
                { "file": "a.rs", "match_lines": [10], "start_line": 9, "content": "x\nm\nx" },
            ],
        }));
        assert!(out.starts_with("2 matches\n"), "{out}");
    }

    #[tokio::test]
    async fn a_pruned_directory_survives_truncation_of_the_hidden_list() {
        // Regression for a live-tree failure the earlier tests could not see: each of them had
        // exactly one hidden entry, so the truncation path never ran. The real repo has 16, and
        // pure alphabetical ordering put `.github/` 12th — behind five `.env*` files — cutting
        // the one entry the warning existed to surface. Directories sort first now, because a
        // pruned directory hides an unbounded subtree and a pruned dotfile hides one file.
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("src");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("a.rs"), "fn main() {}\n").unwrap();
        // Nine dotfiles that all sort before the directory alphabetically.
        for i in 0..9 {
            std::fs::write(sub.join(format!(".aaa{i}")), "x\n").unwrap();
        }
        std::fs::create_dir_all(sub.join(".zeta")).unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({ "pattern": "ABSENT_PATTERN", "path": sub.to_str().unwrap() }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(res["total"].as_u64().unwrap(), 0);
        let w = res["completeness_warning"].as_str().unwrap();
        assert!(
            w.contains(".zeta/"),
            "the pruned directory must survive truncation: {w}"
        );
        assert!(
            w.contains("and 2 more"),
            "10 entries with a cap of 8 must report the remainder: {w}"
        );
    }

    /// The refusal `grep` gives for `path`, in both output modes, with its hint.
    async fn missing_path_refusal(ctx: &ToolContext, path: &str) -> (String, String) {
        let mut said = None;
        for mode in ["lines", "files"] {
            let err = Grep
                .call(
                    json!({ "pattern": "zzzq", "path": path, "mode": mode }),
                    ctx,
                )
                .await
                .expect_err("a missing path must be refused, not answered as 0 matches");
            let rec = err
                .downcast_ref::<RecoverableError>()
                .unwrap_or_else(|| panic!("the caller can correct a path: {err:#}"));
            let this = (rec.message.clone(), rec.hint().unwrap_or("").to_string());
            if let Some(before) = said.replace(this.clone()) {
                assert_eq!(before, this, "both modes give one refusal");
            }
        }
        said.unwrap()
    }

    /// `grep(path="src/ledger.ts")` with no such file answered `0 matches` and advised a check
    /// for unreadable directories. It now gives the refusal of `symbols`, neighbour included.
    /// docs/boxes/quality/frictions/2026-12-30-grep-on-a-path-that-does-not-exist-answers-0-matches-and.md
    // mutation: skip `refuse_missing_path`.
    #[tokio::test]
    async fn a_missing_file_is_refused_and_names_its_neighbour() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/ledger")).unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let (message, hint) = missing_path_refusal(&ctx, "src/ledger.ts").await;

        assert!(message.contains("path not found"), "{message}");
        assert!(
            message.replace('\\', "/").contains("src/ledger.ts"),
            "{message}"
        );
        assert!(hint.contains("Nearest existing directory"), "{hint}");
        assert!(hint.contains("ledger/"), "{hint}");
        assert!(!hint.contains("file-descriptor"), "{hint}");
        assert!(!hint.contains("`glob`"), "no glob was passed: {hint}");
    }

    #[tokio::test]
    async fn a_missing_nested_path_names_the_nearest_existing_ancestor() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let src = std::fs::canonicalize(dir.path()).unwrap().join("src");

        let (message, hint) = missing_path_refusal(&ctx, "src/no_such_dir/sub/file.rs").await;

        assert!(message.contains("path not found"), "{message}");
        assert!(
            hint.contains(&format!("Nearest existing directory: {}.", src.display())),
            "{hint}"
        );
    }

    /// The OS answers "not a directory", not "not found", for a path below a file.
    // mutation: drop `ErrorKind::NotADirectory` from `is_missing`.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_path_below_a_file_is_missing_too() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/a.rs"), "fn a() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let (message, hint) = missing_path_refusal(&ctx, "src/a.rs/inner").await;

        assert!(message.contains("path not found"), "{message}");
        assert!(hint.contains("Nearest existing directory"), "{hint}");
    }

    /// No file can have this name, and the OS says so with its own error kind. On Windows a glob in
    /// `path` gets the same kind.
    // mutation: drop `ErrorKind::InvalidFilename` from `is_missing`.
    #[tokio::test]
    async fn a_path_that_no_file_can_have_is_missing_too() {
        let dir = tempdir().unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let (message, hint) = missing_path_refusal(&ctx, &"a".repeat(300)).await;

        assert!(message.contains("path not found"), "{message}");
        assert!(hint.contains("Nearest existing directory"), "{hint}");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_dangling_symlink_is_refused_and_a_live_one_is_searched() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("real.txt"), "zzzq\n").unwrap();
        std::os::unix::fs::symlink(dir.path().join("gone.txt"), dir.path().join("dangling"))
            .unwrap();
        std::os::unix::fs::symlink(dir.path().join("real.txt"), dir.path().join("live")).unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let (message, _) = missing_path_refusal(&ctx, "dangling").await;
        assert!(message.contains("path not found"), "{message}");

        let live = Grep
            .call(json!({ "pattern": "zzzq", "path": "live" }), &ctx)
            .await
            .unwrap();
        assert_eq!(live["total"].as_u64(), Some(1), "{live}");
    }

    /// `path` takes no glob, so a glob there names nothing. The refusal says where a glob goes.
    // mutation: drop the glob sentence of `refuse_missing_path`.
    #[tokio::test]
    async fn a_glob_in_path_is_refused_and_sent_to_the_glob_parameter() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src/[id]")).unwrap();
        std::fs::write(dir.path().join("src/a.rs"), "zzzq\n").unwrap();
        std::fs::write(dir.path().join("src/[id]/page.ts"), "zzzq\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let (message, hint) = missing_path_refusal(&ctx, "src/*.rs").await;
        assert!(message.contains("path not found"), "{message}");
        assert!(hint.contains("`glob`"), "{hint}");

        // A directory whose real name holds glob characters is still a path.
        let literal = Grep
            .call(json!({ "pattern": "zzzq", "path": "src/[id]" }), &ctx)
            .await
            .unwrap();
        assert_eq!(literal["total"].as_u64(), Some(1), "{literal}");
    }

    /// The path is resolved against the `workspace` pin, and the refusal names the pinned tree.
    // mutation: resolve the refusal against the active project.
    #[tokio::test]
    async fn a_missing_path_under_a_workspace_pin_names_the_pinned_tree() {
        let active = tempdir().unwrap();
        let pinned = tempdir().unwrap();
        std::fs::create_dir_all(active.path().join("src")).unwrap();
        std::fs::write(active.path().join("src/only_active.rs"), "zzzq\n").unwrap();
        std::fs::create_dir_all(pinned.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(pinned.path().join("src")).unwrap();
        let mut ctx = rooted_ctx(active.path()).await;
        let pin = std::fs::canonicalize(pinned.path()).unwrap();
        ctx.workspace_override = Some(pin.clone());

        let (_, hint) = missing_path_refusal(&ctx, "src/only_active.rs").await;

        assert!(
            hint.contains(&pin.join("src").display().to_string()),
            "{hint}"
        );
    }

    /// The over-match guard: a file that exists and holds no match is a trustworthy zero.
    #[tokio::test]
    async fn an_existing_file_with_no_match_is_a_bare_zero() {
        let dir = tempdir().unwrap();
        std::fs::write(dir.path().join("a.rs"), "fn a() {}\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let r = Grep
            .call(json!({ "pattern": "zzzq", "path": "a.rs" }), &ctx)
            .await
            .unwrap();

        assert_eq!(r["total"].as_u64(), Some(0), "{r}");
        assert!(r.get("completeness_warning").is_none(), "{r}");
    }

    /// A path that cannot be examined is not known to be missing, so the walk still runs and its
    /// warning still says that something was unreadable.
    // mutation: decide with `Path::exists`, which answers false for a permission error.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_path_below_an_unreadable_directory_is_not_called_missing() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let locked = dir.path().join("locked");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("a.rs"), "zzzq\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&locked).is_ok() {
            // Root reads every directory, so the premise cannot hold.
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }

        let r = Grep
            .call(json!({ "pattern": "zzzq", "path": "locked/a.rs" }), &ctx)
            .await;
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

        let r = r.expect("not proven missing, so not refused");
        let w = r["completeness_warning"].as_str().unwrap_or_default();
        assert!(w.contains("could not read 1 entry"), "{r}");
    }

    /// The walk is complete, so its zero must not say that an entry could not be read.
    // mutation: drop the `is_io` arm of `next_entry`.
    #[tokio::test]
    async fn a_bad_pattern_in_an_ignore_file_above_the_root_is_not_an_unread_entry() {
        let dir = tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join(".ignore"), "foo{\n").unwrap();
        std::fs::write(dir.path().join("src/a.txt"), "text\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        for mode in ["lines", "files"] {
            let input = json!({ "pattern": "zzzq", "path": "src", "mode": mode });
            let r = Grep.call(input, &ctx).await.unwrap();
            assert_eq!(r["total"].as_u64(), Some(0), "{r}");
            assert!(r.get("completeness_warning").is_none(), "{r}");
        }
    }

    /// A buffer handle is not a filesystem path: an unknown one keeps the error of the buffer.
    #[tokio::test]
    async fn an_unknown_buffer_handle_keeps_the_error_of_the_buffer() {
        let dir = tempdir().unwrap();
        let ctx = rooted_ctx(dir.path()).await;

        let err = Grep
            .call(json!({ "pattern": "zzzq", "path": "@cmd_missing" }), &ctx)
            .await
            .expect_err("an unknown handle is refused");

        let said = format!("{err:#}");
        assert!(said.contains("@cmd_missing"), "{said}");
        assert!(!said.contains("path not found"), "{said}");
        assert!(!said.contains("Nearest existing directory"), "{said}");
    }

    /// A walk that outlives its wall-clock budget must stop and SAY so, in both modes: a
    /// partial result that reads as a complete one is the failure. A zero budget is the
    /// deterministic stand-in for a slow tree. Bug 731747939c0bb764.
    #[tokio::test]
    async fn a_spent_walk_budget_cuts_the_walk_and_names_it_in_both_modes() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..5 {
            std::fs::write(dir.path().join(format!("f{i}.txt")), "NEEDLE\n").unwrap();
        }
        let ctx = rooted_ctx(dir.path()).await;
        for mode in ["lines", "files"] {
            let res = Grep
                .call(
                    json!({
                        "pattern": "NEEDLE",
                        "path": dir.path().to_str().unwrap(),
                        "mode": mode,
                        "time_budget_ms": 0
                    }),
                    &ctx,
                )
                .await
                .unwrap();
            let cut = res["walk_cut"].as_str().unwrap_or_default();
            assert!(
                cut.contains("wall-clock budget"),
                "{mode}: a cut walk must carry a walk_cut notice: {res}"
            );
            assert!(
                format_grep(&res).contains("walk cut"),
                "{mode}: the rendered text must show the cut, even over a zero: {}",
                format_grep(&res)
            );
        }
    }
    /// A text file over `MAX_FILE_BYTES` is not read, and the result must SAY so in both modes: a
    /// zero or a short list that reads as "searched everything" is the failure. The file is
    /// sparse, so the test writes a few KiB, not 64 MiB; its leading text carries the pattern, so
    /// a search that did open it would match and list it. Bug 059a403c12e5283e.
    #[tokio::test]
    async fn a_file_over_the_cap_is_skipped_and_named_in_both_modes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("small.txt"), "NEEDLE\n").unwrap();
        let big = std::fs::File::create(dir.path().join("big.log")).unwrap();
        {
            use std::io::Write as _;
            let mut w = &big;
            let mut head = b"NEEDLE\n".to_vec();
            head.resize(9_000, b'x');
            w.write_all(&head).unwrap();
        }
        big.set_len(MAX_FILE_BYTES + 1).unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        for mode in ["lines", "files"] {
            let res = Grep
                .call(
                    json!({
                        "pattern": "NEEDLE",
                        "path": dir.path().to_str().unwrap(),
                        "mode": mode
                    }),
                    &ctx,
                )
                .await
                .unwrap();
            assert_eq!(
                res["skipped_large"].as_u64(),
                Some(1),
                "{mode}: the over-cap file must be counted: {res}"
            );
            let text = format_grep(&res);
            assert!(
                text.contains("not searched"),
                "{mode}: the rendered text must name the files it did not search: {text}"
            );
            assert!(
                text.contains("small.txt"),
                "{mode}: the file within the cap must still be searched: {text}"
            );
            assert!(
                !text.contains("big.log"),
                "{mode}: the over-cap file must not have been read: {text}"
            );
        }
    }

    /// A tree with no file over the cap carries no `skipped_large` key at all.
    #[tokio::test]
    async fn a_search_with_no_file_over_the_cap_reports_no_skipped_large() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("f.txt"), "NEEDLE\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        let res = Grep
            .call(
                json!({"pattern": "NEEDLE", "path": dir.path().to_str().unwrap()}),
                &ctx,
            )
            .await
            .unwrap();
        assert!(res.get("skipped_large").is_none(), "{res}");
        assert!(!format_grep(&res).contains("not searched"));
    }

    /// The default budget must not cut an ordinary search: no `walk_cut` key at all.
    #[tokio::test]
    async fn an_ordinary_search_carries_no_walk_cut() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "NEEDLE\n").unwrap();
        let ctx = rooted_ctx(dir.path()).await;
        for mode in ["lines", "files"] {
            let res = Grep
                .call(
                    json!({ "pattern": "NEEDLE", "path": dir.path().to_str().unwrap(), "mode": mode }),
                    &ctx,
                )
                .await
                .unwrap();
            assert!(res.get("walk_cut").is_none(), "{mode}: {res}");
            assert_eq!(res["total"].as_u64().unwrap(), 1, "{mode}: {res}");
        }
    }

    /// A timeout or a cancelled call drops the future. The walk must not hold the async worker
    /// until then, and must end soon after.
    // mutation: walk with a token of its own, or without `run_blocking_until_dropped`, in either
    // mode of `Grep::call`.
    #[test]
    fn a_dropped_grep_stops_its_walk_in_both_modes() {
        for mode in ["lines", "files"] {
            let dir = tempdir().unwrap();
            let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
            std::fs::create_dir(&src).unwrap();
            for i in 0..5 {
                std::fs::write(src.join(format!("f{i}.txt")), "NEEDLE\n").unwrap();
            }
            let entries = crate::tools::blocking::held_walk::entries_after_a_drop(&src, async {
                let ctx = rooted_ctx(dir.path()).await;
                let input = json!({ "pattern": "NEEDLE", "path": src, "mode": mode });
                Grep.call(input, &ctx).await
            });
            assert_eq!(entries, 1, "{mode}: the walk went on after the drop");
        }
    }

    // mutation: drop the `is_cancelled` look of `attach_symbols`.
    #[test]
    fn the_symbols_of_the_matches_are_not_looked_up_once_the_call_is_dropped() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("a.rs");
        std::fs::write(&file, "fn alpha() {}\n").unwrap();
        let stop = CancellationToken::new();
        let symbol_of = |stop: &CancellationToken| {
            let mut matches = [json!({ "file": file, "line": 1 })];
            attach_symbols(&mut matches, stop);
            matches[0].get("symbol").cloned()
        };
        assert_eq!(symbol_of(&stop), Some(json!("alpha")));
        stop.cancel();
        assert_eq!(symbol_of(&stop), None);
    }
}

#[cfg(test)]
#[path = "grep_route_path_tests.rs"]
mod route_path_tests;

#[cfg(test)]
#[path = "grep_hidden_note_tests.rs"]
mod hidden_note_tests;

#[cfg(test)]
#[path = "grep_concept_tests.rs"]
mod concept_tests;

#[cfg(test)]
#[path = "grep_file_totals_tests.rs"]
mod file_totals_tests;

#[path = "grep_hidden_note.rs"]
mod hidden_note;
