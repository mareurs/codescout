//! `format_compact` helpers for symbol-tool results.
//!
//! Each tool's `format_compact()` impl delegates to one of these functions.
//! Pure functions over `serde_json::Value` — no state, no I/O.

use serde_json::Value;

use crate::tools::format::{format_line_range, insert_below_header, overflow_head};

pub(super) fn format_goto_definition(val: &Value) -> String {
    let defs = match val["definitions"].as_array() {
        Some(arr) => arr,
        None => return String::new(),
    };

    if defs.is_empty() {
        // Empty defs is a successful "no definition" result. Surface the hint
        // attached by the tool (if any) instead of swallowing it silently.
        return val
            .get("hint")
            .and_then(Value::as_str)
            .map(|h| h.to_string())
            .unwrap_or_default();
    }

    if defs.len() == 1 {
        let d = &defs[0];
        let file = d["file"].as_str().unwrap_or("?");
        let line = d["line"].as_u64().unwrap_or(0);
        let context = d["context"].as_str().unwrap_or("");
        let source = d["source"].as_str().unwrap_or("project");

        let mut out = if source != "project" {
            format!("{}:{} ({})", file, line, source)
        } else {
            format!("{}:{}", file, line)
        };

        if !context.is_empty() {
            out.push_str("\n\n  ");
            out.push_str(context);
        }
        return out;
    }

    let mut out = format!("{} definitions\n", defs.len());
    for d in defs {
        let file = d["file"].as_str().unwrap_or("?");
        let line = d["line"].as_u64().unwrap_or(0);
        let context = d["context"].as_str().unwrap_or("");
        let source = d["source"].as_str().unwrap_or("project");

        out.push_str("\n  ");
        out.push_str(&format!("{}:{}", file, line));
        if source != "project" {
            out.push_str(&format!(" ({})", source));
        }
        if !context.is_empty() {
            out.push_str(&format!("   {}", context));
        }
    }
    out
}

pub(super) fn format_hover(val: &Value) -> String {
    let content = match val["content"].as_str() {
        Some(s) => s,
        None => {
            // No hover content. Surface a hint+location if the tool attached one
            // (the empty-result path now returns Ok with hint instead of erroring).
            let location = val["location"].as_str().unwrap_or("");
            let hint = val["hint"].as_str().unwrap_or("");
            return match (location.is_empty(), hint.is_empty()) {
                (true, true) => String::new(),
                (false, true) => location.to_string(),
                (true, false) => hint.to_string(),
                (false, false) => format!("{}\n  ({})", location, hint),
            };
        }
    };
    let location = val["location"].as_str().unwrap_or("");

    let mut out = String::new();
    if !location.is_empty() {
        out.push_str(location);
        out.push_str("\n\n");
    }

    let mut first_content_line = true;
    for line in content.lines() {
        // Drop the delimiter, keep what it wraps. An LSP hover's fenced region is
        // the symbol's SIGNATURE, not an example — skipping fenced content would
        // discard the most useful part of the hover. Hence a plain delimiter strip
        // and no fence-state tracking. Pinned by `hover_with_code_fence`.
        if line.trim().starts_with("```") {
            continue;
        }
        if !first_content_line {
            out.push('\n');
        }
        out.push_str("  ");
        out.push_str(line);
        first_content_line = false;
    }
    out
}

pub fn format_search_symbols(val: &Value) -> String {
    use crate::tools::file_group::{group_by_file_ranked, render_grouped};

    let symbols = match val["symbols"].as_array() {
        Some(arr) => arr,
        None => return String::new(),
    };

    let total = val["total"].as_u64().unwrap_or(symbols.len() as u64) as usize;

    // Bound before the early return, because the zero branch is exactly where this
    // warning earns its keep. `references.rs` already paid for learning that (its
    // BUG 2026-05-21 comment: surface the warning in both the zero and normal
    // branches) — a warning that renders only when there are results explains
    // nothing about the answer that needed explaining.
    let warning = val.get("completeness_warning").and_then(|v| v.as_str());

    if symbols.is_empty() {
        let mut out = "0 matches".to_string();
        // A zero that is true for the path, with the name found elsewhere in the project.
        if let Some(files) = val["found_elsewhere"]["files"].as_array() {
            // The search stopped early: each count is a floor, and a file can be missing.
            let floor = val["found_elsewhere"]["total_is_lower_bound"] == true;
            let plus = if floor { "+" } else { "" };
            let list = files
                .iter()
                .filter_map(|f| {
                    Some(format!(
                        "{} ({}{plus})",
                        f["file"].as_str()?,
                        f["count"].as_u64()?
                    ))
                })
                .collect::<Vec<_>>()
                .join(", ");
            let more = val["found_elsewhere"]["files_omitted"]
                .as_u64()
                .unwrap_or(0);
            let more = match (more, floor) {
                (0, false) => String::new(),
                (0, true) => " and maybe others".to_string(),
                (n, _) => format!(" and {n}{plus} more"),
            };
            out.push_str(&format!(
                "\n\nnote: nothing under this path, but the name matches in {list}{more}. \
                 Search without `path` to see them."
            ));
        }
        if let Some(w) = warning {
            out.push_str("\n\nwarning: ");
            out.push_str(w);
        }
        return out;
    }

    // The symbols search JSON may hoist `file` to the top level (Fix C
    // single-file path). Restore it per-symbol before grouping so the
    // renderer has uniform shape.
    let top_file = val.get("file").and_then(|v| v.as_str());
    let normalized: Vec<Value> = symbols
        .iter()
        .map(|s| {
            let mut s = s.clone();
            if s.get("file").is_none() {
                if let Some(f) = top_file {
                    if let Some(obj) = s.as_object_mut() {
                        obj.insert("file".to_string(), Value::String(f.to_string()));
                    }
                }
            }
            s
        })
        .collect();

    // RANKED, not size-ordered: `normalized` preserves the relevance order
    // `finalize_search_results` established (exact name matches first), and
    // `group_by_file`'s count-desc ordering discarded it at the last step — a file
    // with two incidental hits outranked a file with one exact hit, so the ranking
    // was invisible in exactly the view an agent reads. See `group_by_file_ranked`.
    let groups = group_by_file_ranked(&normalized);
    // The header's file count must match `total`'s SCOPE — the full match set, not the
    // served page. `groups.len()` only ever counts distinct files among `val["symbols"]`
    // (the page), so it silently narrows once anything pages. `files_count`, when the
    // producer sends it, is computed over the full pre-truncation match set
    // (`finalize_search_results`, `src/tools/symbol/symbols.rs`) and wins — the same
    // explicit-field-first pattern `grep.rs`'s `format_grep` already uses for the same
    // pairing (`files_count` there too, not `files_arr.len()`).
    // docs/issues/archive/2026-09-11-symbols-search-header-pairs-a-result-scoped-total-with-a-page-scoped-file-count.md
    let files = val["files_count"]
        .as_u64()
        .map(|n| n as usize)
        .unwrap_or(groups.len());
    // A walk that stopped at the pool cap counted a part: the same marker as `format_grep`'s.
    let total_is_floor = val["overflow"]["total_is_lower_bound"] == true;
    let noun = match (total, total_is_floor) {
        (_, true) => "matches (capped)",
        (1, false) => "match",
        (_, false) => "matches",
    };

    let render_item = |item: &Value| -> String {
        let kind = item["kind"].as_str().unwrap_or("?");
        let start = item["start_line"].as_u64().unwrap_or(0);
        let end = item["end_line"].as_u64().unwrap_or(0);
        let range = if end > start {
            format!("{start}-{end}")
        } else {
            format!("{start}")
        };
        let name_path = item["symbol"]
            .as_str()
            .or_else(|| item["name"].as_str())
            .unwrap_or("?");
        let mut row = format!("  {kind}  {range}  {name_path}");
        // Docstring (search-mode include_docs) rendered as comment lines so it
        // is visually distinct from an inlined code body.
        if let Some(docs) = item["docs"].as_str() {
            for line in docs.lines() {
                row.push_str("\n      // ");
                row.push_str(line);
            }
        }
        if let Some(body) = item["body"].as_str() {
            // Inline the body unconditionally. The buffered path
            // (`call_content` > 10 KB JSON) applies `truncate_compact` to this
            // summary with a `… (truncated)` marker and emits a
            // `read_file("@tool_xxx", json_path=...)` hint for full retrieval,
            // so large bodies are still reachable. The inline path
            // (`OutputForm::Text`, ≤ 10 KB JSON) returns this text verbatim
            // with no `@tool_*` ref — eliding here strands the agent.
            // See docs/issues/archive/2026-05-18-symbols-body-hint-unreachable.md.
            for line in body.lines() {
                row.push_str("\n      ");
                row.push_str(line);
            }
        }
        // Direct members of a large container (focus_single_symbol) — the
        // navigable shape in lieu of dumping the full type body.
        if let Some(children) = item["children"].as_array() {
            for child in children {
                let ck = child["kind"].as_str().unwrap_or("?");
                let cs = child["start_line"].as_u64().unwrap_or(0);
                let ce = child["end_line"].as_u64().unwrap_or(0);
                let crange = if ce > cs {
                    format!("{cs}-{ce}")
                } else {
                    format!("{cs}")
                };
                let cname = child["symbol"]
                    .as_str()
                    .or_else(|| child["name"].as_str())
                    .unwrap_or("?");
                row.push_str(&format!("\n      {ck}  {crange}  {cname}"));
                if let Some(sig) = child["signature"].as_str() {
                    row.push_str("  ");
                    row.push_str(sig);
                }
            }
        }
        if let Some(hint) = item["members_hint"].as_str() {
            row.push_str("\n      -> ");
            row.push_str(hint);
        }
        row
    };

    let out = render_grouped(&groups, total, files, noun, render_item);

    // Below the header, above the rows: the compact summary is cut from its tail, so both
    // of these were the first casualties on any result long enough to overflow — the
    // exact results that need them. See `format::overflow_head`.
    let mut head_extra = overflow_head(val);
    // `by_file_overflow` (BY_FILE_CAP = 15, `build_by_file` in symbols.rs) is computed and
    // JSON-embedded at `$.overflow.by_file_overflow`, but no text renderer read it back —
    // the hint line above is built from a capped top-15 file breakdown and nothing said
    // so. Scoped to this renderer, not the shared `format_overflow`/`overflow_head`: no
    // other caller of those sets this key, and "file breakdown" is a symbols-specific
    // concept those helpers should not need to know about.
    // docs/issues/archive/2026-09-03-symbols-by-file-overflow-is-an-unrecorded-ic-13-member.md
    if let Some(n) = val["overflow"]["by_file_overflow"]
        .as_u64()
        .filter(|&n| n > 0)
    {
        let plus = if total_is_floor { "+" } else { "" };
        head_extra.push_str(&format!(
            "  … file breakdown capped at 15 — {n}{plus} more file(s) with matches not counted in the hint above\n"
        ));
    }
    if let Some(w) = warning {
        head_extra.push_str(&format!("warning: {w}\n"));
    }

    insert_below_header(out, &head_extra)
}

/// The lines below the header of a directory or glob overview: that a part of it was not read,
/// then its overflow.
fn overview_head(val: &Value) -> String {
    let warning = val["completeness_warning"]
        .as_str()
        .map(|w| format!("warning: {w}\n"))
        .unwrap_or_default();
    warning + &overflow_head(val)
}

pub(super) fn format_overview_symbols(val: &Value) -> String {
    // File mode
    if let Some(file) = val["file"].as_str() {
        let symbols = match val["symbols"].as_array() {
            Some(arr) => arr,
            None => return String::new(),
        };
        let count = symbols.len();
        let sym_word = if count == 1 { "symbol" } else { "symbols" };
        let mut out = format!("{file} — {count} {sym_word}\n");
        format_symbol_tree(&mut out, symbols, 2);

        let mut head_extra = overflow_head(val);
        // The warming marker matters most on the biggest files — the ones whose symbol
        // tree overflows the summary budget — so tail placement hid it exactly when a
        // reader most needed to know the detail was tree-sitter-grade, not LSP-grade.
        if val["lsp"].as_str() == Some("warming") {
            let hint = val["hint"]
                .as_str()
                .unwrap_or("served from tree-sitter — re-run shortly for LSP-grade detail");
            head_extra.push_str(&format!("[lsp warming] {hint}\n"));
        }
        if let Some(note) = val["uses_note"].as_str() {
            head_extra.push_str(&format!("[uses] {note}\n"));
        }
        return insert_below_header(out, &head_extra);
    }

    // class_overview / directory_map mode
    if let Some(mode) = val["mode"].as_str() {
        let dir = val["directory"].as_str().unwrap_or(".");
        let total = val["total_files"].as_u64().unwrap_or(0);
        let empty: Vec<Value> = vec![];
        let subdirs = val["subdirectories"].as_array().unwrap_or(&empty);

        let mut out = format!("{dir} — {total} files\n");

        for subdir in subdirs {
            let path = subdir["path"].as_str().unwrap_or("?");
            let count = subdir["file_count"].as_u64().unwrap_or(0);
            out.push_str(&format!("\n  {path} ({count} files)"));
            if mode == "class_overview" {
                let empty_arr: Vec<Value> = vec![];
                let classes = subdir["classes"].as_array().unwrap_or(&empty_arr);
                if !classes.is_empty() {
                    let names: Vec<&str> = classes.iter().filter_map(|v| v.as_str()).collect();
                    out.push_str(&format!("\n    {}", names.join(", ")));
                }
            }
        }

        let mut head_extra = overview_head(val);
        if let Some(hint) = val["hint"].as_str() {
            head_extra.push_str(&format!("{hint}\n"));
        }

        return insert_below_header(out, &head_extra);
    }

    // Directory or pattern mode
    let dir = val["directory"]
        .as_str()
        .or_else(|| val["pattern"].as_str())
        .unwrap_or(".");
    let files = match val["files"].as_array() {
        Some(arr) => arr,
        None => return String::new(),
    };

    if files.is_empty() {
        return insert_below_header(format!("{dir} — 0 symbols"), &overview_head(val));
    }

    let mut out = format!("{dir}\n");

    for file_entry in files {
        let file = file_entry["file"].as_str().unwrap_or("?");
        let symbols = match file_entry["symbols"].as_array() {
            Some(arr) => arr,
            None => continue,
        };
        let count = symbols.len();
        let sym_word = if count == 1 { "symbol" } else { "symbols" };
        let warming_suffix = if file_entry["lsp"].as_str() == Some("warming") {
            " (lsp warming)"
        } else {
            ""
        };
        out.push_str(&format!(
            "\n  {file} — {count} {sym_word}{warming_suffix}\n"
        ));
        format_symbol_tree(&mut out, symbols, 4);
    }

    insert_below_header(out, &overview_head(val))
}

/// What a symbol row carries beyond its name and range, printed under the row: the rest of its
/// docstring (the first line is the row's own `// summary`) and its body. A
/// single-file overview is `symbols(path, include_body=true, include_docs=true)`'s only
/// rendering on the inline path, so a flag the caller set must show up here.
fn push_symbol_extras(out: &mut String, sym: &Value, indent: usize, with_body: bool) {
    let pad = " ".repeat(indent);
    if let Some(docs) = sym["docs"].as_str() {
        let mut lines = docs.lines().skip_while(|l| l.trim().is_empty());
        lines.next(); // the summary, already on the row
        for line in lines.filter(|l| !l.trim().is_empty()) {
            out.push('\n');
            out.push_str(&pad);
            out.push_str("// ");
            out.push_str(line.trim());
        }
    }
    if let Some(body) = sym["body"].as_str().filter(|_| with_body) {
        for line in body.lines() {
            out.push('\n');
            out.push_str(&pad);
            out.push_str(line);
        }
    }
}

/// The `uses=` label of an overview row: the number, or `?` when the count is missing (the JSON
/// carries `null`). A row without the field (a module, an `impl` block, a search hit, an overview
/// with `with_uses=false`) has no label.
fn uses_label(sym: &Value) -> Option<String> {
    match sym.get("uses")? {
        Value::Null => Some("uses=?".to_string()),
        n => Some(format!("uses={n}")),
    }
}

fn format_symbol_tree(out: &mut String, symbols: &[Value], indent: usize) {
    let max_kind_len = symbols
        .iter()
        .map(|s| s["kind"].as_str().unwrap_or("").len())
        .max()
        .unwrap_or(0);
    let max_name_len = symbols
        .iter()
        .map(|s| {
            s["symbol"]
                .as_str()
                .or_else(|| s["name"].as_str())
                .unwrap_or("")
                .len()
        })
        .max()
        .unwrap_or(0);

    let pad = " ".repeat(indent);

    // First non-empty line of a docstring — overview shows a one-line summary
    // per symbol; the rest of the text follows under the row (`push_symbol_extras`).
    let doc_summary = |v: &Value| -> Option<String> {
        v["docs"]
            .as_str()
            .and_then(|d| d.lines().find(|l| !l.trim().is_empty()))
            .map(|l| l.trim().to_string())
    };

    for sym in symbols {
        let kind = sym["kind"].as_str().unwrap_or("?");
        let name = sym["symbol"]
            .as_str()
            .or_else(|| sym["name"].as_str())
            .unwrap_or("?");
        let start = sym["start_line"].as_u64().unwrap_or(0);
        let end = sym["end_line"].as_u64().unwrap_or(0);
        let line_range = format_line_range(start, end);

        let kind_pad = max_kind_len - kind.len();
        let name_pad = max_name_len.saturating_sub(name.len());
        out.push('\n');
        out.push_str(&pad);
        out.push_str(kind);
        for _ in 0..kind_pad {
            out.push(' ');
        }
        out.push_str("   ");
        out.push_str(name);
        for _ in 0..name_pad {
            out.push(' ');
        }
        out.push_str("  ");
        out.push_str(&line_range);
        if let Some(uses) = uses_label(sym) {
            out.push_str("  ");
            out.push_str(&uses);
        }
        if let Some(sig) = sym["signature"].as_str() {
            out.push_str("  ");
            out.push_str(sig);
        }
        if let Some(doc) = doc_summary(sym) {
            out.push_str("  // ");
            out.push_str(&doc);
        }
        push_symbol_extras(out, sym, indent + 4, true);

        if let Some(children) = sym["children"].as_array() {
            let child_indent = indent + 5;
            let child_pad = " ".repeat(child_indent);
            let max_child_name = children
                .iter()
                .map(|c| c["name"].as_str().unwrap_or("").len())
                .max()
                .unwrap_or(0);

            for child in children {
                let child_kind = child["kind"].as_str().unwrap_or("?");
                let child_name = child["name"].as_str().unwrap_or("?");
                let cs = child["start_line"].as_u64().unwrap_or(0);
                let ce = child["end_line"].as_u64().unwrap_or(0);
                let child_lr = format_line_range(cs, ce);
                let child_name_pad = max_child_name.saturating_sub(child_name.len());

                out.push('\n');
                out.push_str(&child_pad);

                if child_kind == "EnumMember" || child_kind == "Field" {
                    out.push_str(child_name);
                    for _ in 0..child_name_pad {
                        out.push(' ');
                    }
                } else {
                    out.push_str(child_kind);
                    out.push_str("  ");
                    out.push_str(child_name);
                    for _ in 0..child_name_pad {
                        out.push(' ');
                    }
                }
                out.push_str("  ");
                out.push_str(&child_lr);
                if let Some(sig) = child["signature"].as_str() {
                    out.push_str("  ");
                    out.push_str(sig);
                }
                if let Some(doc) = doc_summary(child) {
                    out.push_str("  // ");
                    out.push_str(&doc);
                }
                // A container's own body already contains its members' bodies.
                push_symbol_extras(out, child, child_indent + 4, sym["body"].is_null());
            }
        }
    }
}

pub(super) fn format_replace_symbol(result: &Value) -> String {
    let lines = result["replaced_lines"].as_str().unwrap_or("?");
    format!("replaced · L{lines}")
}

pub(super) fn format_remove_symbol(result: &Value) -> String {
    let lines = result["removed_lines"].as_str().unwrap_or("?");
    let count = result["line_count"].as_u64().unwrap_or(0);
    format!("removed · L{lines} ({count} lines)")
}

pub(super) fn format_insert_code(result: &Value) -> String {
    let line = result["inserted_at_line"].as_u64().unwrap_or(0);
    let pos = result["position"].as_str().unwrap_or("after");
    format!("inserted {pos} L{line}")
}

pub(super) fn format_rename_symbol(result: &Value) -> String {
    let total_edits = result["total_edits"].as_u64().unwrap_or(0);
    let textual = result["textual_match_count"].as_u64().unwrap_or(0);
    let new_name = result["new_name"].as_str().unwrap_or("?");
    let files = result["files_changed"].as_u64().unwrap_or(0);

    // `total_edits` and `textual_match_count` are opposites, not addends: the first counts
    // occurrences this rename REWROTE, the second counts occurrences it did NOT — the sweep
    // excludes every file the LSP edited. Summing them into one "sites" figure reported an
    // under-reach as a larger success: a rename that changed 2 sites and left 45 behind
    // rendered as `47 sites`. That is the number an agent sees, since this is the compact
    // surface. See docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md.
    let head = if files > 1 {
        format!("→ {new_name} · {total_edits} sites · {files} files")
    } else {
        format!("→ {new_name} · {total_edits} sites")
    };

    if result["status"].as_str() == Some("incomplete") {
        let n = result["uncovered_source_files"]
            .as_array()
            .map(|a| a.len())
            .unwrap_or(0);
        return format!(
            "{head}\n\nINCOMPLETE — {n} other source file(s) still name the old symbol and were \
             not renamed. See `completeness_warning` / `uncovered_source_files`."
        );
    }
    if textual > 0 {
        return format!("{head} · {textual} unrenamed textual match(es)");
    }
    head
}

#[cfg(test)]
mod tests {
    use super::format_overview_symbols;

    #[test]
    fn format_overview_symbols_class_overview_mode() {
        let val = serde_json::json!({
            "directory": "src/main/kotlin",
            "mode": "class_overview",
            "subdirectories": [
                { "path": "src/main/kotlin/api",    "file_count": 12, "classes": ["CourseController", "PlannerApi"] },
                { "path": "src/main/kotlin/domain", "file_count": 8,  "classes": ["Course", "Student"] }
            ],
            "total_files": 45,
            "hint": "Found 45 files — drill down with symbols('<subdir>')."
        });
        let result = format_overview_symbols(&val);
        assert!(result.contains("src/main/kotlin"));
        assert!(result.contains("45 files"));
        assert!(result.contains("api"));
        assert!(result.contains("12"));
        assert!(result.contains("CourseController"));
        assert!(result.contains("domain"));
        assert!(result.contains("Course"));
        assert!(result.contains("drill down"), "hint shown");
    }

    #[test]
    fn format_overview_symbols_directory_map_mode() {
        let val = serde_json::json!({
            "directory": "ktor-server/src",
            "mode": "directory_map",
            "subdirectories": [
                { "path": "ktor-server/src/main", "file_count": 80 },
                { "path": "ktor-server/src/test", "file_count": 40 }
            ],
            "total_files": 120,
            "hint": "Found 120 files — too large for symbol overview."
        });
        let result = format_overview_symbols(&val);
        assert!(result.contains("ktor-server/src"));
        assert!(result.contains("120 files"));
        assert!(result.contains("src/main"));
        assert!(result.contains("80"));
        assert!(result.contains("too large"));
    }

    #[test]
    fn format_overview_symbols_directory_map_with_overflow() {
        let subdirs: Vec<serde_json::Value> = (0..15)
            .map(|i| serde_json::json!({ "path": format!("sub/{i}"), "file_count": 10 }))
            .collect();
        let val = serde_json::json!({
            "directory": "big",
            "mode": "directory_map",
            "subdirectories": subdirs,
            "total_files": 300,
            "overflow": { "shown": 15, "total": 23, "hint": "Showing 15 of 23 directories (largest first)." },
            "hint": "Found 300 files."
        });
        let result = format_overview_symbols(&val);
        assert!(result.contains("Showing 15 of 23"));
    }

    #[test]
    fn format_overview_symbols_file_mode_warming_marker() {
        let val = serde_json::json!({
            "file": "src/legacy.c",
            "symbols": [{ "name": "main", "kind": "function" }],
            "lsp": "warming",
            "hint": "Language server is starting; symbols served from tree-sitter. Re-run shortly for LSP-grade detail."
        });
        let result = format_overview_symbols(&val);
        assert!(
            result.contains("[lsp warming]"),
            "marker line missing: {result}"
        );
        assert!(
            result.contains("Re-run shortly for LSP-grade detail"),
            "hint text missing: {result}"
        );
    }

    #[test]
    fn format_overview_symbols_pattern_mode_warming_marker() {
        let val = serde_json::json!({
            "pattern": "src/**/*.c",
            "files": [
                {
                    "file": "src/legacy.c",
                    "symbols": [],
                    "lsp": "warming"
                },
                {
                    "file": "src/other.rs",
                    "symbols": [{ "name": "run", "kind": "function" }]
                }
            ]
        });
        let result = format_overview_symbols(&val);
        assert!(
            result.contains("src/legacy.c — 0 symbols (lsp warming)"),
            "warming suffix missing: {result}"
        );
        assert!(
            !result.contains("src/other.rs — 1 symbol (lsp warming)"),
            "non-warming file should not get the suffix: {result}"
        );
    }
}
