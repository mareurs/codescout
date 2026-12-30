//! `read_file` tool and read helpers.

use anyhow::Result;
use serde_json::{json, Value};

use super::format::{insert_below_header, overflow_head};
use super::{normalize_line_nav_aliases, optional_u64_param, OutputForm, Tool, ToolContext};
use crate::error::RecoverableError;
use crate::util::text::extract_lines;

pub struct ReadFile;

#[async_trait::async_trait]
impl Tool for ReadFile {
    fn name(&self) -> &str {
        "read_file"
    }

    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::read_only_closed()
    }

    fn description(&self) -> &str {
        "Read a file. Large output → @file_* buffer. Markdown: heading map by default; \
     heading=/headings= for a section, force=true for raw lines. Format-aware: \
     json_path (JSON), toml_key (TOML/YAML). Source: a line range returns exactly \
     the lines asked."
    }

    fn relevant_guide_topic(&self, _result: &Value) -> Option<&str> {
        Some("progressive-disclosure")
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            // NO top-level anyOf/oneOf/allOf — the Anthropic Messages API rejects them
            // and Claude Code drops the whole tool client-side. The path alternation is
            // enforced in call() below, not here. See
            // no_tool_schema_declares_a_top_level_combinator (src/server.rs).
            "properties": {
                "path": { "type": "string", "description": "File path relative to project root" },
                "start_line": { "type": "integer", "description": "First line (1-indexed). Without end_line: a 50-line window." },
                "end_line": { "type": "integer", "description": "Last line (1-indexed, inclusive). Alone: lines 1..end_line." },
                "heading": { "type": "string", "description": "Markdown only: return one section by heading (e.g. \"## Auth\")." },
                "headings": { "type": "array", "items": { "type": "string" }, "description": "Markdown only: return several sections. Mutually exclusive with heading." },
                "json_path": { "type": "string", "description": "JSON subtree by path (e.g. \"$.dependencies\")." },
                "toml_key": { "type": "string", "description": "TOML table or YAML section by key (e.g. \"dependencies\")." },
                "force": { "type": "boolean", "description": "Markdown only: raw lines instead of routing by heading. A large whole-file read is still summarised." }
            }
        })
    }

    /// The native `Read` spelling of a line range. `start_line`/`end_line` is the one method
    /// the schema names; `normalize_line_nav_aliases` still reads these two.
    fn accepted_undeclared_params(&self) -> &'static [&'static str] {
        &["offset", "limit"]
    }

    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        // `output_id`/`file_id` join the path family: `path` already accepts
        // `@tool_*`/`@cmd_*`/`@file_*` handles via `strip_buffer_ref_quotes`, so these
        // were renames of `path`, never a separate capability.
        //
        // LOAD-BEARING, and the detail is that this is NOT
        // `crate::fs::PATH_PARAM_ALIAS_MAP`: the last two pairs are exactly the two
        // that constant does not carry. Replacing this array with the shared map to
        // "tidy for consistency" breaks two things and NEITHER REDS.
        //   `read_file(output_id=…, heading=…)` starts refusing with "missing required
        //   parameter 'path'" — the `call()` fallback below resolves the alias into a
        //   LOCAL and never writes `input["path"]`, so `markdown::read` re-resolves
        //   from `path` + `PATH_PARAM_ALIASES` only and finds nothing.
        //   `read_file(output_id="@tool_x")` silently loses its `corrections` advisory
        //   while still succeeding.
        // `output_id` is the highest-traffic alias in the corpus, so "nobody sends it"
        // is measurably false. `path_aliases_and_alias_map_agree` (`src/fs/mod.rs`) pins
        // the other two copies of this set against each other and cannot see this one.
        &[
            ("file_path", "path"),
            ("relative_path", "path"),
            ("file", "path"),
            ("output_id", "path"),
            ("file_id", "path"),
        ]
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> Result<Value> {
        // Native-`Read` compatibility: callers habitually pass offset/limit (a 1-indexed
        // start line + a line count, the built-in Read signature). Normalize to
        // start_line/end_line up front — before the buffer fork — so both the buffer and
        // real-file paths honor them through the same line-range logic instead of
        // silently returning the file head.
        let mut input = input;
        normalize_line_nav_aliases(&mut input);

        // Second layer, and redundant only for THREE of the five pairs.
        // `Tool::call_content` normalizes everything in `param_aliases()` onto `path`
        // before `call()` ever runs, so a caller reaching this fallback arrived via a
        // direct `call()` in a test that bypasses that boundary — true of `file_path`,
        // `relative_path` and `file`, which `PATH_PARAM_ALIASES` also carries. It is
        // FALSE for `output_id`/`file_id`: this chain is their only other resolver, so
        // if `param_aliases()` above is ever narrowed to the shared map, the failure is
        // silent here rather than loud. Kept because those direct-`call()` tests exist.
        let raw_path = input["path"]
            .as_str()
            .or_else(|| {
                crate::fs::PATH_PARAM_ALIASES
                    .iter()
                    .find_map(|a| input.get(*a).and_then(|v| v.as_str()))
            })
            // Buffer reads: agents habitually pass the returned handle back under
            // the key the tool emitted it as (output_id) rather than as path.
            .or_else(|| input["output_id"].as_str())
            .or_else(|| input["file_id"].as_str())
            .ok_or_else(|| {
                RecoverableError::with_hint(
                    "missing required parameter 'path'",
                    "read_file(path=\"src/x.rs\") — or read a buffer: read_file(path=\"@tool_abc\").",
                )
            })?;
        let path = strip_buffer_ref_quotes(raw_path);

        // Markdown: heading-addressed reads live in `markdown::read`, which `read_markdown`
        // used to wrap. Route there when the caller asked for headings, or the target is a
        // markdown file or a buffer that came from one — unless `force=true`, which keeps
        // its meaning of "raw line range, skip the smart path", or a format selector is
        // present, which falls through to the typed-format error below rather than being
        // silently ignored. `offset`/`limit` were already normalised above, so the markdown
        // path sees `start_line`/`end_line`.
        let wants_headings = input.get("heading").is_some() || input.get("headings").is_some();
        let wants_format = input.get("json_path").is_some() || input.get("toml_key").is_some();
        let force = input["force"].as_bool().unwrap_or(false);
        if wants_headings
            || (!force && !wants_format && crate::tools::markdown::is_markdown_target(path, ctx))
        {
            return crate::tools::markdown::read(input, ctx).await;
        }

        // Buffer refs bypass the filesystem entirely.
        if path.starts_with("@file_")
            || path.starts_with("@cmd_")
            || path.starts_with("@tool_")
            || path.starts_with("@bg_")
        {
            // `read_from_buffer` attaches `buffer_truncated` itself, to every return shape,
            // before it measures the response: attached here, after sizing, it pushed a
            // response at the limit over it.
            return read_from_buffer(path, &input, ctx);
        }

        let project_root = ctx
            .agent
            .project_root_for(ctx.workspace_override.as_deref())
            .await;
        let security = ctx
            .agent
            .security_config_for(ctx.workspace_override.as_deref())
            .await;
        let resolved = crate::util::path_security::validate_read_path(
            path,
            project_root.as_deref(),
            &security,
        )?;

        let start_line = optional_u64_param(&input, "start_line");
        let end_line = optional_u64_param(&input, "end_line");
        validate_read_nav_params(&input, start_line, end_line)?;
        // start_line alone defaults end_line to a 50-line window (read_with_line_range
        // clamps past-EOF cases, so saturating_add is safe).
        let end_line = match (start_line, end_line) {
            (Some(s), None) => Some(default_range_end(s)),
            (_, e) => e,
        };

        let source_tag = compute_source_tag(&resolved, ctx).await;

        if resolved.is_dir() {
            return Err(RecoverableError::with_hint(
                format!("'{}' is a directory, not a file", path),
                "Use tree to browse directory contents, or provide a specific file path",
            )
            .into());
        }

        // The file's mtime BEFORE its text is read: a handle stored from this text is stamped
        // with it, so a reader that read an older version cannot overwrite a newer reader's
        // store (`OutputBuffer::store_file_read`).
        let read_mtime = crate::tools::output_buffer::file_mtime_ms(&resolved);
        #[cfg(test)]
        read_hook::fire_before_read(&resolved);
        let text = read_file_text(path, &resolved)?;
        #[cfg(test)]
        read_hook::fire(&resolved);

        // Guard at the shared read, not at the markdown route: `force=true` and
        // `json_path`/`toml_key` both fall through to this raw path *specifically to
        // skip* the markdown dispatch above, and `markdown::read`'s own guard call
        // (read_markdown.rs) never runs for them. A guard that only fires on one of
        // two paths to the same bytes is the shape that produced
        // docs/issues/archive/2026-08-16-edit-file-replace-all-bypasses-the-librarian-guard.md
        // for writes; this is that defect's read twin; `force=true` on a
        // librarian-managed ledger returned its frontmatter with no warning.
        crate::util::librarian_guard::guard_not_librarian_managed(
            path,
            &text,
            crate::util::librarian_guard::Access::Read,
        )?;

        // `start_line`/`end_line` beside a navigation parameter slice the extracted VALUE's own
        // lines, by the same rules a buffer read applies (`requested_line_range`). The value is
        // paged on this path and no handle is stored for it (`value_of_a_file`).
        if let Some(jp) = input["json_path"].as_str() {
            let range = requested_line_range(&input, start_line, end_line)?;
            return read_json_path_nav(path, &text, &resolved, jp, range);
        }
        if let Some(tk) = input["toml_key"].as_str() {
            let range = requested_line_range(&input, start_line, end_line)?;
            return read_toml_yaml_key(path, &text, &resolved, tk, range);
        }

        let force = input["force"].as_bool().unwrap_or(false);

        if let (Some(start), Some(end)) = (start_line, end_line) {
            return read_with_line_range(
                path,
                &text,
                &resolved,
                read_mtime,
                start,
                end,
                &source_tag,
                ctx,
                force,
            );
        }
        read_full_file(path, &text, &resolved, read_mtime, &input, &source_tag, ctx)
    }

    fn output_form(&self) -> OutputForm {
        OutputForm::Text
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        if result.get("format").and_then(|f| f.as_str()) == Some("markdown") {
            return crate::tools::markdown::format_read(result);
        }
        Some(format_read_file(result))
    }
    fn json_path_hint(&self, val: &Value) -> String {
        // Buffered read results carry the payload under `content` (line ranges,
        // toml_key/json_path extractions, heading reads). Point agents there. A payload
        // WITHOUT a `content` string falls to the shared default, which names its largest
        // array. A whole-file outline no longer takes this branch: `read_full_file` bounds
        // it to the inline limit (`fit_envelope`), so it is never buffered a second time.
        // What reaches it today is the `headings` list a missed-heading read answers with
        // (`{ok: false, error, headings, hint}`), pinned by
        // `an_overflowing_missed_heading_list_hints_a_route_that_returns_data`.
        // The constant `$.field` it replaced exists in no read_file payload.
        if val["content"].is_string() {
            "$.content".to_string()
        } else {
            crate::tools::default_json_path_hint(val)
        }
    }
}

/// Strip surrounding quotes from buffer ref paths.
///
/// LLMs often wrap @ref paths in extra quoting — double quotes (`"@tool_abc"`),
/// single quotes (`'@tool_abc'`), or markdown-style backticks (`` `@tool_abc` ``).
/// Stripping any matched pair here lets the ref resolve correctly.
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

/// Whether `read_file` accepts `nav` (`json_path` or `toml_key`) for the file at `source`: the type
/// rule the two value arms apply, so a route a refusal names for a file is one the file accepts. A
/// `.lock` file takes `toml_key` because the arm coerces it to TOML.
fn file_accepts_value_nav(source: &str, nav: &str) -> bool {
    use crate::tools::file_summary::{detect_file_type, FileSummaryType};
    let kind = detect_file_type(source);
    match nav {
        "json_path" => kind == FileSummaryType::Json,
        "toml_key" => {
            matches!(kind, FileSummaryType::Toml | FileSummaryType::Yaml)
                || source.to_lowercase().ends_with(".lock")
        }
        _ => false,
    }
}

/// Read from an output buffer ref (`@file_*`, `@cmd_*`, `@tool_*`).
///
/// Every response names the ref it was asked to read, and no other: a read of a buffer never
/// mints a handle. One handle holds the whole buffer, and every view of it is that handle plus a
/// line range, or, on a `@tool_*` ref, a `json_path` plus a line range of the extracted value
/// (ADR 2026-10-05 carries the one-handle rule this extends). Oversized content is paged through
/// `shown_lines` / `next`, both stated in the line numbers the caller addresses: the ref's own,
/// or the extracted value's under `json_path`, whose `next` repeats that `json_path`. Each page is
/// sized as the response it returns, so `call_content` never re-wraps it in a `@tool_*` envelope.
fn read_from_buffer(path: &str, input: &Value, ctx: &ToolContext) -> Result<Value> {
    let raw = ctx
        .output_buffer
        .get_stream_or_job_log(path)?
        .ok_or_else(|| {
            RecoverableError::with_hint(
                format!("buffer reference not found: '{}'", path),
                ctx.output_buffer.gone_hint(path),
            )
        })?;

    // A handle whose buffer holds only a prefix says so at EVERY read (the same contract as
    // run_command's `buffer_truncated`). It is part of every response below, so it is attached
    // BEFORE each one is measured: added afterwards, it pushed a response sized to the limit
    // over it, and `call_content` buffered that under a second handle.
    let notice = ctx.output_buffer.truncation_notice(path);
    let noted = |mut v: Value| -> Value {
        if let Some(n) = &notice {
            v["buffer_truncated"] = json!([n]);
        }
        v
    };

    // Navigation params this buffer ref cannot honor must fail loudly, not be
    // silently ignored (which masks caller misuse). `toml_key` is never valid
    // on a buffer (buffers are not TOML files); `json_path` is only meaningful
    // for @tool_* JSON refs — @cmd_*/@file_* buffers are raw text. A `@file_*` ref that
    // holds a REAL file (it has a `source_path`) is named back to that file, where both
    // parameters work: the route its hint gives is the file's path, not the ref.
    let real_file_route = |nav: &str| -> Option<String> {
        if !path.starts_with("@file_") {
            return None;
        }
        let source = ctx.output_buffer.get(path)?.source_path?;
        let value = input[nav].as_str()?;
        // Only a route the file's type accepts: `toml_key` on a `.json` file is refused on the path.
        if !file_accepts_value_nav(&source.to_string_lossy(), nav) {
            return None;
        }
        let source = crate::util::fs::strip_verbatim(&source)
            .display()
            .to_string();
        Some(if value.len() <= INPUT_ECHO_CLIP {
            let literal = serde_json::to_string(value).unwrap_or_else(|_| format!("\"{value}\""));
            // The file's path sits inside a JSON string in the call, as the key beside it does.
            let source_literal = crate::util::text::json_quote(&source);
            format!(
                "{path} holds the real file {source}. Read the value on the file's path: \
                 read_file({source_literal}, {nav}={literal})."
            )
        } else {
            format!(
                "{path} holds the real file {source}. Call read_file on {source} with the \
                 {nav} you passed."
            )
        })
    };
    if input["toml_key"].as_str().is_some() {
        return Err(RecoverableError::with_hint(
            format!("toml_key is not supported on buffer refs (got '{path}')"),
            real_file_route("toml_key").unwrap_or_else(|| {
                "Buffer refs are not TOML files. Slice with start_line/end_line, or grep the ref, e.g. run_command(\"grep pattern @ref\").".to_string()
            }),
        )
        .into());
    }
    if input["json_path"].as_str().is_some() && !path.starts_with("@tool_") {
        return Err(RecoverableError::with_hint(
            format!("json_path is only supported on @tool_* refs, not '{path}'"),
            real_file_route("json_path").unwrap_or_else(|| {
                "@cmd_*/@file_* buffers are raw text. Slice with start_line/end_line, or grep the ref.".to_string()
            }),
        )
        .into());
    }

    let range = requested_line_range(
        input,
        optional_u64_param(input, "start_line"),
        optional_u64_param(input, "end_line"),
    )?;

    // json_path navigation is only meaningful for @tool_* (always JSON), and it RE-PARSES
    // the text it is handed — so it reads the pretty-printed form UN-expanded, and must run
    // before `line_addressable_text` below. See that function's doc comment.
    if path.starts_with("@tool_") {
        if let Some(jp) = input["json_path"].as_str() {
            // A result larger than one handle may hold is kept as its lines, not JSON, and may be
            // cut (`OutputBuffer::store_tool`). Parsing that text failed with "Ensure the file
            // contains valid JSON", which names no route (review probe RPT).
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                return Err(RecoverableError::with_hint(
                    format!(
                        "json_path cannot read '{path}': it does not hold JSON. A result larger \
                         than the pool lets one handle hold is kept as its lines, and may be cut."
                    ),
                    format!(
                        "Read it by line range, read_file(\"{path}\", start_line=N, end_line=M), \
                         or search it, run_command(\"grep PATTERN {path}\").{}",
                        notice.as_ref().map(|n| format!(" {n}")).unwrap_or_default()
                    ),
                )
                .into());
            };
            let text: String = serde_json::to_string_pretty(&value).unwrap_or_else(|_| raw.clone());
            // A pure function of the stored text and `jp`: the same value is numbered the same
            // way on every read, which is what lets a `next` resume where the last page ended.
            let (content, type_name, count) =
                crate::tools::file_summary::extract_json_path(&text, jp)?;
            let echo = clip_input_echo(jp, "json_path");
            // Decided on the response it would return, `count` included. The value's raw bytes
            // understate that response by its escaping and its other keys, and a response over
            // the limit is buffered again by `call_content` under a second handle. The raw
            // pre-check only skips building a candidate that cannot fit: escaping never
            // shrinks a string, so raw bytes over the limit mean the response is too.
            if range.is_none() && !crate::tools::body_alone_overflows(&content) {
                let mut inline = json!({
                    "content": &content,
                    "path": &echo,
                    "value_type": &type_name,
                    "format": "json",
                });
                if let Some(c) = count {
                    inline["count"] = json!(c);
                }
                let inline = noted(inline);
                if crate::tools::response_fits(&inline) {
                    return Ok(inline);
                }
            }
            let mut keys = json!({
                "path": &echo,
                "value_type": type_name,
                "format": "json",
            });
            if let Some(c) = count {
                keys["count"] = json!(c);
            }
            // The extracted value is addressed through THIS handle: a page of it resumes with
            // the same `json_path` and the value's own line numbers.
            let cont = ValueContinuation::new(path, "json_path", jp);
            return Ok(page_of_text(
                &content,
                &keys,
                &[],
                range,
                &|s, e| cont.route(s, e),
                Some(&|s, e| cont.prose(s, e)),
                &json_path_line_hint(path),
                &noted,
            ));
        }
    }

    // A clamped line on a `@tool_*` ref is offered a field route only to a field that IS on
    // this payload: a `json_path` named for some other tool's shape fails when followed.
    let hint = if path.starts_with("@tool_") {
        line_hint(path, largest_field_path(&raw).as_deref())
    } else {
        over_budget_line_hint(path)
    };

    // ONE derivation, shared with `grep`. Never inline this — see its doc comment.
    let text = crate::tools::output_buffer::line_addressable_text(path, raw);

    // Full buffer: paginate if the RESPONSE is over the inline limit. Never re-buffer.
    if range.is_none() && !crate::tools::body_alone_overflows(&text) {
        let inline = noted(json!({ "content": &text, "total_lines": text.lines().count() }));
        if crate::tools::response_fits(&inline) {
            return Ok(inline);
        }
    }
    let route = |s: usize, e: usize| format!("read_file(\"{path}\", start_line={s}, end_line={e})");
    Ok(page_of_text(
        &text,
        &json!({}),
        &[],
        range,
        &route,
        None,
        &hint,
        &noted,
    ))
}

/// The response of a paged read over `text`, the line space the caller addresses: a buffer ref's
/// own line-addressable text, a value a `json_path` extracted from a `@tool_*` ref, or a value a
/// `json_path` or `toml_key` extracted from a real file ([`value_of_a_file`]).
///
/// With a `range`, the lines `s..=e` inline when that response fits, else the first page of
/// them. Without one, the first page of the whole `text`: the caller has already tried the
/// inline response, whose shape differs per kind (a `json_path` read carries no `total_lines`).
/// Every return shape is `keys` plus the page fields, and `noted` is applied to the response as
/// measured, so nothing is added after the size is decided.
///
/// No handle is minted here, and none is needed to keep the page in bounds: it is sized with
/// [`crate::tools::response_room`] against the widest skeleton every key can take, so
/// `call_content` leaves it alone. The slice arm used to store its lines under a fresh `@file_*`
/// handle "so `call_content()` will not re-wrap" it (BUG-026, archived 2026-03-15); that store
/// never made the response smaller, because the page carried the same lines beside the handle.
/// `next` resumes in the caller's own frame through `route`, so a chain of pages names one
/// handle (or one path) from first page to last, and following `next` until there is none
/// reaches the last line asked for. Given `prose`, a route that would leave the page less than
/// [`JSON_PATH_ROUTE_ROOM_FLOOR`] of room is replaced by `prose`, the same continuation in words.
///
/// `droppable` keys of `keys` have no length of their own (a `toml_key` read's `siblings` and
/// `breadcrumb`). They ride in the skeleton and are dropped, each marked `<key>_omitted`, by the
/// rule [`page_beside_coverage`] applies to `coverage`, judged for the keys TOGETHER and always
/// in the order given: the fewest that bring the skeleton within the limit, then the fewest more
/// that show the page's first line whole, when some number of them does.
#[allow(clippy::too_many_arguments)]
fn page_of_text(
    text: &str,
    keys: &Value,
    droppable: &[&str],
    range: Option<(usize, usize)>,
    route: &dyn Fn(usize, usize) -> String,
    prose: Option<&dyn Fn(usize, usize) -> String>,
    clamp_hint: &str,
    noted: &dyn Fn(Value) -> Value,
) -> Value {
    let total_lines = text.lines().count();
    let with_keys = |mut v: Value, keys: &Value| -> Value {
        if let (Some(obj), Some(extra)) = (v.as_object_mut(), keys.as_object()) {
            for (k, val) in extra {
                obj.insert(k.clone(), val.clone());
            }
        }
        v
    };

    // The lines this read pages, the span `shown_lines` can name at its widest, and the widest
    // `next` the page can carry. A whole read that stops short has `lines_shown < total_lines`,
    // so its `next` resumes at most at `total_lines` and ends there. A range's `shown_lines`
    // ends at most at `e` and its `next` resumes at most at `e + 1`. Both are the caller's line
    // numbers, not the slice's own 1-based frame: a `next` in that frame is off by `s - 1` and
    // sends the caller back over lines it has already seen.
    let (body, s, e, widest_next) = match range {
        None => (
            std::borrow::Cow::Borrowed(text),
            1,
            total_lines,
            (total_lines, total_lines),
        ),
        Some((s, e)) => {
            let content = extract_lines(text, s, e);
            // The inline arm is chosen on the response it returns, not on the slice's raw
            // bytes: one line of 2,000 `\x01` is 2,000 raw bytes and 12,039 serialized, and was
            // returned here for `call_content` to buffer under `@tool_*`. The raw pre-check only
            // skips a candidate that cannot fit (escaping never shrinks a string).
            if !crate::tools::body_alone_overflows(&content) {
                let inline = noted(with_keys(
                    json!({ "content": &content, "total_lines": total_lines }),
                    keys,
                ));
                if crate::tools::response_fits(&inline) {
                    return inline;
                }
            }
            (
                std::borrow::Cow::Owned(content),
                s,
                e,
                (e.saturating_add(1), e),
            )
        }
    };

    // The page's widest skeleton over `keys`, priced with the continuation it will carry.
    let price = |keys: &Value| {
        let skeleton = |next: String| {
            noted(with_keys(
                json!({
                    "content": "",
                    "total_lines": total_lines,
                    "shown_lines": [s, e],
                    "complete": false,
                    "line_truncated": true,
                    "hint": clamp_hint,
                    "next": next,
                }),
                keys,
            ))
        };
        price_continuation(&skeleton, route, prose, widest_next.0, widest_next.1)
    };

    // The droppable keys this page carries, in the order they go, and `keys` with the first `n`
    // of them dropped and marked. Dropped as a PREFIX of that order: the fewest that bring the
    // skeleton within the limit, then, if the first line is still cut, the fewest more that show
    // it whole (none, if no prefix does). Judged one key at a time, two keys that only together
    // cost the first line were both kept and the line cut.
    // An empty list (a lone key's `siblings: []`) saves nothing when dropped and would be marked
    // `<key>_omitted` with nothing omitted, so it is not one of them.
    let present: Vec<&str> = droppable
        .iter()
        .copied()
        .filter(|k| {
            keys.get(*k)
                .is_some_and(|v| !v.as_array().is_some_and(Vec::is_empty))
        })
        .collect();
    let without = |n: usize| -> Value {
        let mut lean = keys.clone();
        if let Some(obj) = lean.as_object_mut() {
            for key in &present[..n] {
                obj.remove(*key);
                obj.insert(format!("{key}_omitted"), json!(true));
            }
        }
        lean
    };
    let cuts_first_line =
        |k: &Value| buffer_page(&body, crate::tools::response_room(&price(k).0)).3;
    let mut n = 0;
    while n < present.len() && !crate::tools::response_fits(&price(&without(n)).0) {
        n += 1;
    }
    if n < present.len() && cuts_first_line(&without(n)) {
        if let Some(m) = (n + 1..=present.len()).find(|&m| !cuts_first_line(&without(m))) {
            n = m;
        }
    }
    let keys = without(n);
    let (widest, continuation) = price(&keys);
    let (chunk, lines_shown, complete, line_truncated) =
        buffer_page(&body, crate::tools::response_room(&widest));
    let shown_end = s + lines_shown.saturating_sub(1);
    let mut result = with_keys(
        json!({
            "content": chunk,
            "total_lines": total_lines,
            "shown_lines": [s, shown_end],
            "complete": complete,
        }),
        &keys,
    );
    if line_truncated {
        // Deliberately does NOT set `next` on that account: the only range that would advance
        // past this line is the same one that produced it, so a `next` here rebuilds the retry
        // loop the valve exists to break. The hint routes to an addressing mode that can reach
        // the value.
        result["line_truncated"] = json!(true);
        result["hint"] = json!(clamp_hint);
    }
    if !complete {
        // `complete == false` means the budget stopped us short of `e`, and the safety valve
        // in `extract_lines_with_cost` always yields at least one line, so this strictly
        // advances and terminates. Unranged, `e` is the END of the text, not one page-sized
        // window: a window that fits comes back inline, and an inline answer carries no
        // `next`, so a caller who follows `next` alone stopped there, short of the last line
        // (measured: 3,046 of 20,000 short lines). A range to the end is paged like any range,
        // whose `next` always resumes to its `e`, so the chain reaches `total_lines`.
        result["next"] = json!(continuation(shown_end + 1, e));
    }
    noted(result)
}

/// The least room, in serialized bytes, a page of a `json_path` value must keep for its lines
/// for its `next` to quote the caller's path whole.
///
/// The route is part of the page's widest skeleton, so a path of K bytes costs the page K bytes
/// of room on every call. 2,000 B is about 40 lines of 50 B, which keeps a value read in a few
/// dozen calls; with the rest of the page's keys that admits paths up to about 7 KB, measured by
/// the cited test's sweep. A longer path would leave less than that, and at about 9 KB none: the
/// page then overflows the limit and `call_content` buffers it under a second handle. Past the
/// floor `next` says the same thing in prose, with the caller's own path implied and the line
/// numbers given, which costs no room in proportion to the path.
// cap-class: NOT_A_CAP — a floor that only chooses the WORDING of a page's `next` (a literal route or the same continuation in prose); both reach the last line of the value (`a_json_path_next_is_a_whole_route_or_plain_prose` asserts `last == total` on every path length), so no row of the result is withheld; classified 2026-10-16 after it was a `RESULT_CAP` row certified `Probed`+`Killed`
const JSON_PATH_ROUTE_ROOM_FLOOR: usize = 2_000;

/// The continuation a page's `next` is phrased in, and the page's widest skeleton priced with
/// it at `next(s, e)`, the widest values it can take.
///
/// `route` when it leaves the page at least [`JSON_PATH_ROUTE_ROOM_FLOOR`] of room, or when no
/// `prose` alternative is given; `prose` otherwise.
fn price_continuation<'a>(
    skeleton: &dyn Fn(String) -> Value,
    route: &'a dyn Fn(usize, usize) -> String,
    prose: Option<&'a dyn Fn(usize, usize) -> String>,
    s: usize,
    e: usize,
) -> (Value, &'a dyn Fn(usize, usize) -> String) {
    let widest = skeleton(route(s, e));
    match prose {
        Some(prose) if crate::tools::response_room(&widest) < JSON_PATH_ROUTE_ROOM_FLOOR => {
            (skeleton(prose(s, e)), prose)
        }
        _ => (widest, route),
    }
}

/// The field a clamped line of a `@tool_*` payload most likely sits in, as a `json_path` that
/// resolves on THIS payload: its largest top-level field (`$.stdout` on a `run_command`
/// envelope, `$.symbols` on a `symbols` result). `None` when the payload is not a JSON object,
/// or its largest key is not a plain identifier: a path the hint would have to quote with
/// brackets is left to the `grep -o` route, which always works.
fn largest_field_path(raw: &str) -> Option<String> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let (key, _) = v
        .as_object()?
        .iter()
        .max_by_key(|(_, val)| val.to_string().len())?;
    let mut chars = key.chars();
    let plain = chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    plain
        .then(|| format!("$.{key}"))
        .filter(|jp| jp.len() <= INPUT_ECHO_CLIP)
}

/// The advisory a clamped line carries on a page of a `json_path` value of a `@tool_*` ref.
///
/// [`line_hint`] tells a `@tool_*` reader to address the field instead of the line,
/// which this caller has already done: the line is wide inside the field. What remains is to
/// print the part of the line that matters. `grep -o` on the ref does that; it reads the ref as
/// pretty JSON, so it searches the whole buffer (not only this value) with the value's quotes,
/// backslashes and newlines still escaped.
fn json_path_line_hint(path: &str) -> String {
    value_line_hint(path, &format!("the whole {path} buffer as JSON text"))
}

/// The advisory a clamped line carries on a page of a value read from `target` (a `@tool_*`
/// ref or a real file), with `searched` saying what a `grep -o` of `target` searches: all of
/// it, as stored or as written, never only this value.
fn value_line_hint(target: &str, searched: &str) -> String {
    const WIDE: &str =
        "A single line of this value is wider than the inline budget, so it is shown truncated.";
    match grep_o_route(target) {
        Some(route) => format!(
            "{WIDE} {route} prints just the matching part; it searches {searched}, not only this \
             value."
        ),
        // A name with a line break in it cannot be one shell word on one line: no route, not a
        // broken one.
        None => format!(
            "{WIDE} No shell route is offered for it: the name of {target:?} cannot be written \
             in a one-line command."
        ),
    }
}

/// `run_command("grep -o 'PATTERN[^,]*' <target>")`, the route that prints only the part of a wide
/// line that matters, with `target` (a buffer ref or a real file's path) written as ONE shell word
/// and the whole command as a JSON string, as a caller reads and pastes it. A path with a space, a
/// quote, `$` or a backslash in it is therefore one argument that names the file. `None` when the
/// name holds a line break, which no one-line command can carry
/// ([`crate::util::text::shell_quote`]): the caller then names no route. A name that starts with
/// `-` gets a `./`, or `grep` reads it as an option. A buffer ref is already one plain word, so
/// its route is the one it always was.
fn grep_o_route(target: &str) -> Option<String> {
    let word = crate::util::text::shell_quote(target)?;
    let word = if target.starts_with('-') {
        format!("./{word}")
    } else {
        word
    };
    let word = hide_handle_tokens(target, word);
    let command = format!("grep -o 'PATTERN[^,]*' {word}");
    Some(format!(
        "run_command({})",
        crate::util::text::json_quote(&command)
    ))
}

/// `word` (a shell word for the name `target`) with every handle-shaped token in it broken by an
/// empty `''` between the `@` and the kind, unless `target` IS a handle.
///
/// `run_command` swaps `@cmd_xxxxxxxx` (and `@file_`, `@tool_`, `@bg_`, plus an optional `.err`)
/// for the buffer's content BEFORE the shell parses the command, so no quoting hides a token that
/// sits inside a file name: `'x @cmd_deadbeef y.json'` is refused or rewritten before `sh` sees
/// it. `@''cmd_deadbeef` is the same word to the shell (the `''` is empty) and no token to the
/// resolver. `@ack_` is listed too, as the resolver's own comment says it is a legal file name.
///
/// The pattern is a copy of `REF_RE` in `OutputBuffer::resolve_refs` (`src/tools/output_buffer.rs`)
/// widened by `ack`; that file is not edited here, so a change to the handle shape there must be
/// repeated in this pattern. A `target` that is wholly a handle is the one case the resolver is
/// meant to see, and is left alone.
fn hide_handle_tokens(target: &str, word: String) -> String {
    static TOKEN: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let token = TOKEN.get_or_init(|| {
        regex::Regex::new(r"@((?:cmd|file|tool|bg|ack)_[0-9a-f]{8})").expect("valid regex")
    });
    let is_handle = token.find(target).is_some_and(|m| {
        m.start() == 0 && m.end() == target.strip_suffix(".err").unwrap_or(target).len()
    });
    if is_handle {
        return word;
    }
    token.replace_all(&word, "@''$1").into_owned()
}

/// How a page of a value extracted by `nav` (`json_path` or `toml_key`) continues: on the same
/// `target` (the `@tool_*` ref it was read from, or the real file's path as the caller gave it),
/// with the same `nav` value and the value's own line numbers.
///
/// [`ValueContinuation::route`] quotes the caller's `nav` value WHOLE, as a JSON string literal
/// so a bracketed key's quotes and backslashes survive, and runs as written. The `target` is
/// quoted the same way: a real file's path with a `"`, a `\` or a line break in it would end the
/// string early or break the call. [`ValueContinuation::prose`] says the same in words with the
/// numbers and no value at all, for a value too long to quote while the page keeps
/// [`JSON_PATH_ROUTE_ROOM_FLOOR`] of room (the choice is [`price_continuation`]'s). Neither ever
/// carries a placeholder: a copied placeholder fails (`path segment '<your json_path: …' not
/// found`). The prose is words, not a call, so it names the target as it is.
struct ValueContinuation<'a> {
    target: &'a str,
    nav: &'static str,
    /// `target` as a JSON string literal, quotes included.
    target_literal: String,
    literal: String,
}

impl<'a> ValueContinuation<'a> {
    fn new(target: &'a str, nav: &'static str, value: &str) -> Self {
        Self {
            target,
            nav,
            target_literal: crate::util::text::json_quote(target),
            literal: crate::util::text::json_quote(value),
        }
    }

    fn route(&self, s: usize, e: usize) -> String {
        format!(
            "read_file({}, {}={}, start_line={s}, end_line={e})",
            self.target_literal, self.nav, self.literal
        )
    }

    fn prose(&self, s: usize, e: usize) -> String {
        format!(
            "call read_file on {} again with the {} you passed and start_line={s}, end_line={e}",
            self.target, self.nav
        )
    }
}

/// Inclusive end of the default 50-line window from a 1-indexed start.
pub(super) fn default_range_end(start: u64) -> u64 {
    start.saturating_add(49)
}

/// The line range a read of a buffer ref or of a `json_path`/`toml_key` value asked for, by the
/// real-file rules: `end_line` beside a `start_line` that reads as absent is refused with the
/// words `validate_read_nav_params` uses (not answered with the whole text as if it had not been
/// passed), `start_line` alone is a 50-line window, and a range that starts at 0 or ends before
/// it starts is refused. `ReadFile::call` has already rewritten an `end_line` with no
/// `start_line` key to start at line 1 (`normalize_line_nav_aliases`), so an end with no start
/// reaches this function only when `start_line` is present and is not a non-negative integer:
/// it reads as absent here exactly as it does on a real file, so `start_line=-1` with an end is
/// refused by the same check. `None` when no range was passed.
fn requested_line_range(
    input: &Value,
    start: Option<u64>,
    end: Option<u64>,
) -> Result<Option<(usize, usize)>> {
    if start.is_none() && end.is_some() {
        return Err(end_without_start(input).into());
    }
    let end = match (start, end) {
        (Some(s), None) => Some(default_range_end(s)),
        (_, e) => e,
    };
    match (start, end) {
        (Some(s), Some(e)) => {
            if s == 0 || e < s {
                return Err(RecoverableError::with_hint(
                    format!(
                        "invalid line range: start_line={} end_line={} \
                         (start_line must be >= 1 and end_line >= start_line)",
                        s, e
                    ),
                    "Lines are 1-indexed. Example: start_line=1, end_line=50",
                )
                .into());
            }
            Ok(Some((s as usize, e as usize)))
        }
        _ => Ok(None),
    }
}

/// Cut a chunk down when a SINGLE line is wider than the room its page has for it.
///
/// The safety valve in `extract_lines_with_cost` deliberately emits at least one
/// line even when that line exceeds the budget — without it, a caller re-requests
/// the same range forever and never advances. The cost is that
/// [`read_from_buffer`] then returns a chunk larger than the threshold it is
/// measured against, `call_content` re-wraps the response in a `@tool_*`
/// envelope, and the caller gets an envelope instead of content: exactly what
/// that function's doc comment promises never happens.
///
/// The valve exists to guarantee *progress*, not completeness — so keep the
/// progress and drop the excess bytes. Returns `(chunk, true)` when it cut.
///
/// `room` is in SERIALIZED bytes, the unit the response is judged in, and so is the
/// cut. This used to test the line's raw bytes and keep half the budget raw: a line of
/// 2,000 `\x01` (12,000 B escaped) was never cut, and a cut line of them kept 4,500 raw
/// bytes, 27,000 escaped. The kept prefix is never empty for a non-empty line: at least
/// its first character survives, even in a room too small for it.
///
/// Measured 2026-08-29: a `run_command` envelope pretty-prints to four lines, of
/// which the third is the entire stdout as one JSON-escaped string 9998 bytes
/// wide. Line-slicing could never address it. See
/// `docs/issues/archive/2026-08-28-tool-buffer-grep-returns-envelope-not-stdout.md`.
fn clamp_over_budget_line(chunk: String, room: usize) -> (String, bool) {
    use crate::util::text::{clip_head_escaped, json_escaped_len};
    if json_escaped_len(&chunk) <= room {
        return (chunk, false);
    }
    let kept = clip_head_escaped(
        &chunk,
        room.saturating_sub(json_escaped_len(OVER_BUDGET_MARKER)),
    );
    let keep = match kept.len() {
        0 => chunk.chars().next().map_or(0, char::len_utf8),
        n => n,
    };
    let mut out = chunk;
    out.truncate(keep);
    out.push_str(OVER_BUDGET_MARKER);
    (out, true)
}

/// Appended to a line [`clamp_over_budget_line`] cut.
// cap-class: NOT_A_CAP — the text a cut line ends with; the cut's bound is the page's room.
const OVER_BUDGET_MARKER: &str = "\n…[truncated: this line is wider than the inline budget]";

/// One page of `body`, from its first line, whose content fits `room` serialized bytes.
/// Returns `(chunk, lines_shown, complete, line_truncated)`.
pub(super) fn buffer_page(body: &str, room: usize) -> (String, usize, bool, bool) {
    let (chunk, lines_shown, complete) =
        crate::util::text::extract_lines_to_json_budget(body, 1, usize::MAX, room);
    // The valve yields one line even when that line alone busts the room.
    let (chunk, line_truncated) = clamp_over_budget_line(chunk, room);
    (chunk, lines_shown, complete, line_truncated)
}
/// One page of a buffered range read that may carry `coverage` beside it, and whether it does.
///
/// `coverage` names every unread heading of a markdown file and has no length of its own. It
/// rides in the skeleton and is dropped (the response then marks `coverage_omitted`) in two
/// cases only: when the skeleton with it is over the limit by itself, so no page fits beside it,
/// or when it would cost the page its first line whole and the line shows whole without it. A
/// line cut either way keeps `coverage`: dropping it would buy bytes of a line the caller must
/// `grep -o` for anyway. Shared by [`read_with_line_range`] and the markdown range arm, so the
/// two arms that serve a markdown range decide alike. `skeleton` is the page with `content`
/// empty and every other key at its widest; `finish` adds what the caller's response adds to
/// every return shape (`format`, `source`), so the room is measured on what is returned.
pub(crate) fn page_beside_coverage(
    content: &str,
    skeleton: &Value,
    coverage: Option<&Value>,
    finish: impl Fn(Value) -> Value,
) -> ((String, usize, bool, bool), bool) {
    let with_cov = {
        let mut v = skeleton.clone();
        if let Some(c) = coverage {
            v["coverage"] = c.clone();
        }
        finish(v)
    };
    let mut page = buffer_page(content, crate::tools::response_room(&with_cov));
    let mut keep = coverage.is_some();
    if keep {
        let over_alone = !crate::tools::response_fits(&with_cov);
        if over_alone || page.3 {
            let mut without = skeleton.clone();
            without["coverage_omitted"] = json!(true);
            let alt = buffer_page(content, crate::tools::response_room(&finish(without)));
            if over_alone || !alt.3 {
                page = alt;
                keep = false;
            }
        }
    }
    (page, keep)
}

/// The advisory attached whenever [`clamp_over_budget_line`] cuts, when the payload behind the
/// ref is not known: a `@cmd_*` / `@file_*` ref, or a `@tool_*` ref read without looking.
///
/// Kept separate from the cut so the wording is testable without a `ToolContext`, and so every
/// call site phrases it identically. A `@tool_*` read in `read_from_buffer` passes the field it
/// found on that payload to [`line_hint`] instead, so the field route it names resolves there.
pub(super) fn over_budget_line_hint(path: &str) -> String {
    line_hint(path, None)
}

/// [`over_budget_line_hint`] with the `json_path` of a field that resolves on the payload behind
/// `path`, when the caller knows one ([`largest_field_path`]).
///
/// A field route is offered only with such a path. This hint used to name
/// `json_path="$.stdout"` on every `@tool_*` ref "for a run_command envelope", and on any other
/// tool's ref following it failed (`path segment 'stdout' not found`). With no field known, the
/// `grep -o` route is the one it names, and that works on every kind.
fn line_hint(path: &str, field: Option<&str>) -> String {
    // `grep -o` prints only the part of the line that matched. Plain `grep` returns the whole
    // line, which is the thing that was too wide; `[^,]*` ends the match at the next comma,
    // which bounds a hit inside JSON or CSV. The `PATTERN` placeholder is the caller's to fill.
    // Built by the one builder every `grep -o` route shares, so a name that is not a plain word
    // is quoted there, and a name no one-line command can carry yields no route.
    let grep = grep_o_route(path);
    if path.starts_with("@tool_") {
        let field_route = match field {
            Some(jp) => format!(
                " — address the field instead of the line: read_file({}, \
                 json_path={}) reads this payload's largest field",
                crate::util::text::json_quote(path),
                crate::util::text::json_quote(jp)
            ),
            None => String::new(),
        };
        let route = grep.map_or_else(String::new, |g| {
            format!(" {g} prints just the matching part of the line.")
        });
        format!(
            "A single line here is wider than the inline budget, so it is shown truncated. \
             On a @tool_* ref that is usually a JSON-escaped payload on one line{field_route}.{route}"
        )
    } else {
        // Every caller passes a buffer ref: `read_from_buffer` the ref it was asked to read,
        // and `read_with_line_range` and the markdown range arm (`read_markdown_line_range`)
        // the file's one `@file_*` handle. So this is a `@cmd_*` /
        // `@file_*` ref, and `json_path` is refused on those ("only supported on @tool_*
        // refs"). The branch used to advise it anyway.
        let route = grep.map_or_else(String::new, |g| {
            format!(
                " Print just the part you need: {g} (replace PATTERN; `[^,]*` ends the match at \
                 the next comma)."
            )
        });
        format!(
            "A single line here is wider than the inline budget, so it is shown truncated. \
             Fields cannot be addressed on this kind of ref.{route}"
        )
    }
}

/// The refusal for an `end_line` that has no readable `start_line`. When the caller sent a
/// `start_line` that has no reading (`"two"`, `-1`), the words name that value: saying that no
/// `start_line` came was false, and sent the caller to add a parameter it had already sent.
fn end_without_start(input: &Value) -> RecoverableError {
    match input.get("start_line").filter(|v| !v.is_null()) {
        Some(given) => RecoverableError::with_hint(
            format!("start_line {given} is not a line number"),
            "Pass start_line as an integer >= 1, e.g. start_line=140, end_line=160.",
        ),
        None => RecoverableError::with_hint(
            "end_line provided without start_line",
            "Pass start_line (end_line defaults to start_line+49), or pass both for an explicit range.",
        ),
    }
}

/// Validate navigation parameter combinations for real-file reads.
///
/// `start_line` alone is allowed — the caller defaults `end_line` to a 50-line
/// window. The validation only rejects mutually-exclusive combinations (`json_path`
/// with `toml_key`) and the (None, Some) shape. `ReadFile::call` no longer produces that shape
/// from an end with no `start_line` key (`normalize_line_nav_aliases` starts it at line 1); it
/// arises only from a `start_line` that is present but not a non-negative integer (`-1`). A
/// range beside `json_path` or `toml_key` is not refused: it slices the
/// extracted VALUE's own lines ([`value_of_a_file`]), as it does beside `json_path` on a
/// `@tool_*` ref. It used to be refused here ("navigation parameters are mutually exclusive
/// with start_line/end_line"), so a value over one page could only be browsed through a
/// second handle.
fn validate_read_nav_params(
    input: &Value,
    start_line: Option<u64>,
    end_line: Option<u64>,
) -> Result<()> {
    if start_line.is_none() && end_line.is_some() {
        return Err(end_without_start(input).into());
    }
    let json_path = input["json_path"].as_str();
    let toml_key = input["toml_key"].as_str();
    if json_path.is_some() && toml_key.is_some() {
        return Err(RecoverableError::with_hint(
            "only one navigation parameter allowed at a time",
            "Use json_path OR toml_key, not both",
        )
        .into());
    }
    Ok(())
}

/// Resolve the library source tag for a file (`"project"` or `"lib:<name>"`),
/// honoring the per-request workspace pin so a pinned read tags against the
/// pinned project's library registry, not the default's.
async fn compute_source_tag(resolved: &std::path::Path, ctx: &ToolContext) -> String {
    let tag = ctx
        .agent
        .with_project_at(ctx.workspace_override.as_deref(), |p| {
            Ok(p.library_registry
                .is_library_path(resolved)
                .map(|lib| format!("lib:{}", lib.name)))
        })
        .await;
    match tag {
        Ok(Some(t)) => t,
        _ => "project".to_string(),
    }
}

/// Hint for a read whose file is missing under the root it was resolved against.
/// Shared with `read_markdown`, whose not-found arm must say the same thing.
/// The remedy is the per-call `workspace=` pin that `get_guide("workspace-state")`
/// prescribes; `workspace(action='status')` only diagnoses.
pub(crate) const FILE_NOT_FOUND_HINT: &str = "Check the path with tree, or use tree with \
     `glob` to locate the file. If the root above is not the project you meant, a subagent \
     sharing this session's process may have changed the active project — call \
     workspace(action='status') to check, or pass workspace=\"<abs root>\" on this call \
     to pin it.";
/// [`FILE_NOT_FOUND_HINT`] followed by what exists next to the missing path, when anything does.
pub(crate) fn not_found_hint(missing: &std::path::Path) -> String {
    match crate::fs::describe_neighbours_of_missing(missing) {
        Some(neighbours) => format!("{FILE_NOT_FOUND_HINT} {neighbours}"),
        None => FILE_NOT_FOUND_HINT.to_string(),
    }
}

const NATIVE_READER_HINT: &str = "View it with your harness's native file reader (e.g. Read).";
/// Image names that Claude Code's `Read` opens, and that the companion's guard lets through to it.
/// Both do the same for `.pdf`.
const VIEWABLE_IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];
/// Image names that `Read` refuses.
const OTHER_IMAGE_EXTENSIONS: &[&str] = &["bmp", "ico", "tiff", "tif", "heic", "heif", "avif"];

/// The error and the hint for a file that is not text, by its extension or its first bytes.
fn not_text(path: &std::path::Path, bytes: &[u8]) -> (&'static str, &'static str) {
    const IMAGE: &str = "image file: codescout's read_file reads text only";
    let named = |extensions: &[&str]| {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
    };
    if named(&["pdf"]) {
        return (
            "PDF file: codescout's read_file reads text only",
            NATIVE_READER_HINT,
        );
    }
    if named(VIEWABLE_IMAGE_EXTENSIONS) {
        return (IMAGE, NATIVE_READER_HINT);
    }
    let image = named(OTHER_IMAGE_EXTENSIONS)
        || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(b"\xff\xd8\xff")
        || bytes.starts_with(b"GIF87a")
        || bytes.starts_with(b"GIF89a")
        || (bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"))
        // `BM` alone is two letters: the reserved field of a bitmap header is zero.
        || (bytes.starts_with(b"BM") && bytes.get(6..10) == Some(&[0; 4]));
    if image {
        return (
            IMAGE,
            "Make a .png copy of it and view that with your harness's native file reader (e.g. Read).",
        );
    }
    (
        "file contains non-UTF-8 data (binary file?)",
        "read_file only works with text files. Use tree to check file types.",
    )
}

/// Read file contents with user-friendly error messages.
fn read_file_text(path: &str, resolved: &std::path::PathBuf) -> Result<String> {
    let bytes = std::fs::read(resolved).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => RecoverableError::with_hint(
            format!(
                "file not found: '{}' (searched {})",
                path,
                resolved.display()
            ),
            not_found_hint(resolved),
        )
        .into(),
        _ => anyhow::anyhow!("failed to read {}: {}", resolved.display(), e),
    })?;
    String::from_utf8(bytes).map_err(|e| {
        let (error, hint) = not_text(resolved, e.as_bytes());
        RecoverableError::with_hint(error, hint).into()
    })
}

/// Test-only: run a callback at one of two points in a read of a real file, so a test can land
/// a write (and a second reader) there:
/// - `fire` / [`after_read_of`]: after the text is read, before the handle is stored. That
///   window is where the stale-write race lives: a reader that read the old text and stores it
///   after a newer reader stored the new text.
/// - `fire_before_read` / [`before_read_of`]: after the read-start mtime is taken, before the
///   text is read. A write there must leave the entry stamped below the file's mtime, so the
///   next read of the handle re-checks it: that is what pins the mtime as taken BEFORE the read.
#[cfg(test)]
pub(crate) mod read_hook {
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    type Hook = Box<dyn FnOnce() + Send>;
    /// `(path, before_read, hook)`.
    static HOOKS: Mutex<Vec<(PathBuf, bool, Hook)>> = Mutex::new(Vec::new());

    fn add(path: &Path, before_read: bool, f: impl FnOnce() + Send + 'static) {
        HOOKS.lock().unwrap_or_else(|e| e.into_inner()).push((
            path.to_path_buf(),
            before_read,
            Box::new(f),
        ));
    }

    fn run(path: &Path, before_read: bool) {
        let hook = {
            let mut hooks = HOOKS.lock().unwrap_or_else(|e| e.into_inner());
            hooks
                .iter()
                .position(|(p, b, _)| p == path && *b == before_read)
                .map(|i| hooks.remove(i).2)
        };
        if let Some(f) = hook {
            f();
        }
    }

    /// Run `f` once, the next time a read of `path` (canonical) has read its text.
    pub(crate) fn after_read_of(path: &Path, f: impl FnOnce() + Send + 'static) {
        add(path, false, f);
    }

    /// Run `f` once, the next time a read of `path` (canonical) has taken its mtime and not yet
    /// read its text.
    pub(crate) fn before_read_of(path: &Path, f: impl FnOnce() + Send + 'static) {
        add(path, true, f);
    }

    /// Called by the real-file read paths between reading the text and storing the handle.
    pub(crate) fn fire(path: &Path) {
        run(path, false);
    }

    /// Called by the real-file read paths between taking the mtime and reading the text.
    pub(crate) fn fire_before_read(path: &Path) {
        run(path, true);
    }
}

/// How much of the caller's own `json_path` or `toml_key` a response echoes back, in each place
/// it is echoed (`path`, a `breadcrumb` entry, the `hint`), in SERIALIZED bytes. The value is
/// the caller's input and has no length of its own: a 6 KB `toml_key` echoed in `breadcrumb` and
/// in the hint of the old `file_id` arm made a 12,287 B response, which `call_content` buffered
/// again under `@tool_*` beside that `file_id`. No route is built from the echo, so a clipped echo
/// loses nothing a caller needs to continue, and the marker says the rest is what they passed.
/// One route does carry the caller's `json_path` or `toml_key`: the `next` of a page of a value
/// extracted from a `@tool_*` ref or a real file ([`ValueContinuation`]). It quotes the key
/// WHOLE, never this echo, and only while that leaves the
/// page [`JSON_PATH_ROUTE_ROOM_FLOOR`] of room; past that, `next` states the continuation in
/// prose with its line numbers and no key at all. The paths that clip here (over 300 B) and
/// the paths whose route moves to prose (about 7 KB) are therefore two different sets: a
/// 3 KB path is clipped in `path` and quoted whole in `next`.
// cap-class: RESULT_CAP read_file.input_echo_bytes — probed
const INPUT_ECHO_CLIP: usize = 300;

/// `value` (the caller's `json_path` or `toml_key`, named by `what`) bounded to
/// [`INPUT_ECHO_CLIP`] escaped bytes by eliding its middle, with a visible marker.
pub(crate) fn clip_input_echo(value: &str, what: &str) -> String {
    crate::util::text::elide_middle_escaped(
        value,
        value.len(),
        INPUT_ECHO_CLIP,
        what,
        "the rest is the value you passed",
    )
}

/// Handle `json_path` navigation for JSON files. `path` is the file as the caller named it, the
/// target every `next` of a paged value names.
fn read_json_path_nav(
    path: &str,
    text: &str,
    resolved: &std::path::Path,
    jp: &str,
    range: Option<(usize, usize)>,
) -> Result<Value> {
    let file_type = crate::tools::file_summary::detect_file_type(&resolved.to_string_lossy());
    if !matches!(file_type, crate::tools::file_summary::FileSummaryType::Json) {
        return Err(RecoverableError::with_hint(
            "json_path parameter is only supported for JSON files",
            "For Markdown files pass heading= or headings=, for TOML/YAML use toml_key",
        )
        .into());
    }
    let (content, type_name, count) = crate::tools::file_summary::extract_json_path(text, jp)?;
    let echo = clip_input_echo(jp, "json_path");
    let mut keys = json!({
        "path": echo,
        "value_type": type_name,
        "format": "json",
    });
    if let Some(c) = count {
        keys["count"] = json!(c);
    }
    Ok(value_of_a_file(
        path,
        content,
        keys,
        &[],
        range,
        "json_path",
        jp,
    ))
}

/// The response of a format-navigation read (`json_path`, `toml_key`) of a REAL file, paged on
/// the file's own `path` (as the caller named it) and minting no handle (ADR 2026-10-08, "Revisit
/// when" item 2): the extracted `content` beside `keys` when that whole response fits the inline
/// limit and no range was asked for, else a page of the value with `total_lines`, `shown_lines`,
/// `complete` and a `next` of `read_file("<path>", <nav>=…, start_line=N, end_line=M)`.
///
/// The line numbers are the VALUE's own, counted from 1. They are not in general the file's
/// (a JSON value is re-serialized and a string value unescaped; a TOML key is a run of the file's
/// lines, but not one that starts at the file's line 1, and its `line_range` says where it came
/// from), so a number of the value is not a line of the file. A range beside
/// `nav` slices those lines, as it does beside `json_path` on a `@tool_*` ref.
///
/// The value is a pure function of the file's bytes and the key, and it is recomputed from the
/// file on EVERY page: nothing is kept between pages. A file that changes between two pages
/// therefore makes the pages mix two versions of the value. Measured: 10 lines inserted at the top
/// of a 600-line value between two pages made page 2 (`start_line=186`) open with the 10 lines
/// page 1 had just ended on, and the only signal is `total_lines` moving (600, then 610). Plain
/// range pages of a real file have the same property. Nothing tracks it.
///
/// It used to be stored as a snapshot under a `@file_*` handle beside the file's own and
/// browsed by line range there: a second handle for one file. Decided on the response it would
/// return, as the `@tool_*` `json_path` arm of [`read_from_buffer`] decides; the raw pre-check
/// only skips a candidate that cannot fit (escaping never shrinks a string). `droppable` keys
/// have no length of their own (`siblings`): a page drops each when it does not fit beside the
/// page ([`page_of_text`]) and marks it `<key>_omitted`.
fn value_of_a_file(
    path: &str,
    content: String,
    keys: Value,
    droppable: &[&str],
    range: Option<(usize, usize)>,
    nav: &'static str,
    nav_value: &str,
) -> Value {
    if range.is_none() && !crate::tools::body_alone_overflows(&content) {
        let mut inline = keys.clone();
        inline["content"] = json!(&content);
        if crate::tools::response_fits(&inline) {
            return inline;
        }
    }
    let cont = ValueContinuation::new(path, nav, nav_value);
    page_of_text(
        &content,
        &keys,
        droppable,
        range,
        &|s, e| cont.route(s, e),
        Some(&|s, e| cont.prose(s, e)),
        &value_line_hint(path, &format!("the whole file {path} as it is written")),
        &|v| v,
    )
}

/// Handle `toml_key` navigation for TOML and YAML files (a YAML key is a TOP-LEVEL key only:
/// `extract_yaml_key` resolves no nested path). `path` is the file as the caller named it, the
/// target every `next` of a paged value names.
fn read_toml_yaml_key(
    path: &str,
    text: &str,
    resolved: &std::path::Path,
    tk: &str,
    range: Option<(usize, usize)>,
) -> Result<Value> {
    let mut file_type = crate::tools::file_summary::detect_file_type(&resolved.to_string_lossy());
    // Cargo.lock (and most `.lock` files) are TOML, but detect_file_type
    // classifies `.lock` as Config. Coerce to TOML so toml_key works; a
    // non-TOML `.lock` (e.g. yarn.lock) surfaces a clear parse error below.
    if resolved.to_string_lossy().to_lowercase().ends_with(".lock") {
        file_type = crate::tools::file_summary::FileSummaryType::Toml;
    }
    let (result, format) = match file_type {
        crate::tools::file_summary::FileSummaryType::Toml => (
            crate::tools::file_summary::extract_toml_key(text, tk)?,
            "toml",
        ),
        crate::tools::file_summary::FileSummaryType::Yaml => (
            crate::tools::file_summary::extract_yaml_key(text, tk)?,
            "yaml",
        ),
        _ => {
            return Err(RecoverableError::with_hint(
                "toml_key parameter is only supported for TOML and YAML files",
                "For Markdown files pass heading= or headings=, for JSON use json_path",
            )
            .into())
        }
    };
    // Each `breadcrumb` entry is clipped like every echo of the key; a key of very many
    // segments makes the list itself long, so a page drops it after `siblings` when it still
    // does not fit beside the page.
    let breadcrumb: Vec<String> = result
        .breadcrumb
        .iter()
        .map(|b| clip_input_echo(b, "toml_key"))
        .collect();
    let keys = json!({
        "line_range": [result.line_range.0, result.line_range.1],
        "breadcrumb": breadcrumb,
        "siblings": result.siblings,
        "format": format,
    });
    Ok(value_of_a_file(
        path,
        result.content,
        keys,
        &["siblings", "breadcrumb"],
        range,
        "toml_key",
        tk,
    ))
}

/// Handle an explicit `start_line`+`end_line` range read from a real file.
#[allow(clippy::too_many_arguments)]
fn read_with_line_range(
    path: &str,
    text: &str,
    resolved: &std::path::PathBuf,
    read_mtime: Option<u64>,
    start: u64,
    end: u64,
    source_tag: &str,
    ctx: &ToolContext,
    force: bool,
) -> Result<Value> {
    if start == 0 || end < start {
        return Err(RecoverableError::with_hint(
            format!(
                "invalid line range: start_line={} end_line={} \
                 (start_line must be >= 1 and end_line >= start_line)",
                start, end
            ),
            "Lines are 1-indexed. Example: start_line=1, end_line=50",
        )
        .into());
    }

    let content = extract_lines(text, start as usize, end as usize);
    let file_total_lines = text.lines().count();

    if content.is_empty() && (start as usize) > file_total_lines {
        return Err(RecoverableError::with_hint(
            format!(
                "line range {}-{} is past end of file ({} lines)",
                start, end, file_total_lines
            ),
            format!(
                "File has {} lines. Use a range within 1..={}.",
                file_total_lines, file_total_lines
            ),
        )
        .into());
    }

    let is_md = path.ends_with(".md") || path.ends_with(".markdown");
    let md_cov = if is_md {
        markdown_coverage(text, resolved, ctx, None, Some(start), Some(end))
    } else {
        None
    };

    // Every response below carries `source` beside the content, and `coverage` or its
    // `coverage_omitted` marker, so both arms are decided and sized with them in.
    let with_source = |mut v: Value| -> Value {
        if source_tag != "project" {
            v["source"] = json!(source_tag);
        }
        v
    };

    // Inline when the RESPONSE fits, not when the slice's raw bytes do: a 12 KB line of
    // ASCII, or 9,990 B of escaped text, went inline here and was buffered by `call_content`
    // under `@tool_*`. The raw pre-check only skips a candidate that cannot fit (escaping
    // never shrinks a string). `coverage` has no length of its own (600 unread headings are
    // about 33 KB), so it goes first, marked `coverage_omitted`, as the markdown range arm
    // drops it: a short range must not be buffered for it.
    if !crate::tools::body_alone_overflows(&content) {
        let mut inline = with_source(json!({ "content": &content }));
        if let Some(c) = &md_cov {
            inline["coverage"] = c.clone();
        }
        if crate::tools::response_fits(&inline) {
            return Ok(inline);
        }
        if md_cov.is_some() {
            let lean = with_source(json!({ "content": &content, "coverage_omitted": true }));
            if crate::tools::response_fits(&lean) {
                return Ok(lean);
            }
        }
    }

    // An over-budget range is served beside the FILE's one handle (R3), never a handle of its
    // own: `store_file` returns the live whole-file handle when the file has one and mints it
    // once otherwise. That handle holds the whole file, so its line N is the file's line N, the
    // frame `shown_lines`, `total_lines` and `next` below are stated in. A handle holding only
    // the range was a second handle for the same file, minted again on every read, in a frame
    // (its line 1 = the file's line `start`) that no number in this response used.
    let file_id = ctx
        .output_buffer
        .store_file_read(&resolved.to_string_lossy(), text, read_mtime);
    // Continue against the file itself, in the same line numbers `shown_lines` reports — a
    // `next` phrased in the slice buffer's own 1-based frame is off by `start - 1` and
    // re-serves seen lines.
    //
    // Carry `force=true` whenever the caller passed it: on a markdown target `force=true` is
    // what routed the read HERE instead of to `markdown::read`, so a `next` without it resumes
    // in a different arm, with a different response shape, from the one serving this read.
    let force_arg = if force { ", force=true" } else { "" };
    let orig_start = start as usize;
    // The path sits inside a JSON string in the call, as `next` is read and pasted: a `"` or a `\`
    // in it, written raw, ends the string early.
    let path_literal = crate::util::text::json_quote(path);
    // The page sized with every other key counted at its widest: `shown_lines` ends at most
    // at `end` and `next` resumes at most at `end + 1`. The over-wide-line hint names the
    // file's handle, where `grep -o` reaches the line. `coverage` is decided beside it by
    // the rule the markdown range arm uses ([`page_beside_coverage`]).
    let widest = json!({
        "content": "",
        "file_id": file_id,
        "total_lines": file_total_lines,
        "shown_lines": [orig_start, end],
        "complete": false,
        "line_truncated": true,
        "hint": over_budget_line_hint(&file_id),
        "next": format!(
            "read_file({path_literal}, start_line={}, end_line={end}{force_arg})",
            end.saturating_add(1)
        ),
    });
    let ((chunk, lines_shown, complete, line_truncated), keep_cov) =
        page_beside_coverage(&content, &widest, md_cov.as_ref(), with_source);
    let orig_end = orig_start + lines_shown.saturating_sub(1);
    let mut result = json!({
        "content": chunk,
        "file_id": file_id,
        "total_lines": file_total_lines,
        "shown_lines": [orig_start, orig_end],
        "complete": complete,
    });
    if line_truncated {
        // No `next` for the line itself: the range that would re-read it is the one that
        // produced it. `next` below resumes AFTER it.
        result["line_truncated"] = json!(true);
        result["hint"] = json!(over_budget_line_hint(&file_id));
    }
    if !complete {
        result["next"] = json!(format!(
            "read_file({path_literal}, start_line={}, end_line={end}{force_arg})",
            orig_end + 1
        ));
    }
    match &md_cov {
        Some(c) if keep_cov => result["coverage"] = c.clone(),
        Some(_) => result["coverage_omitted"] = json!(true),
        None => {}
    }
    Ok(with_source(result))
}

/// The overflow hint for a whole-file read that was summarised instead of returned.
///
/// `forced` is not a formatting flag. It is the answer to a question the caller asked
/// and the tool silently discarded: `force=true` reads a markdown file's raw line range
/// (`read_with_line_range`), and has never bypassed the size budget —
/// `read_full_file` accepted the parameter and dropped it without a word.
///
/// Kept as a drop rather than made to work, deliberately. Progressive disclosure is the
/// project's design principle (`docs/PROGRESSIVE_DISCOVERABILITY.md`), the input schema
/// already scopes `force` to markdown, and Iron Law 1 says the same. So the
/// defect is the SILENCE, not the budget — the same shape, and the same fix, as
/// `docs/issues/archive/2026-08-07-grep-zero-match-silent-about-hidden-skip.md`: make the
/// result self-describing rather than change what the tool does.
///
/// The note is conditional on purpose. One that fired on every oversized read would be
/// boilerplate rather than a signal, and `outline_hint_stays_silent_about_force_when_not_forced`
/// pins that half.
///
/// Pure, so the wording is testable without a ToolContext or a >10 KB fixture on disk.
fn outline_hint(file_id: &str, total_lines: usize, is_source: bool, forced: bool) -> String {
    let mut hint = if is_source {
        format!(
            "Outline only — no file content included. For source, prefer \
             symbols(path) then symbols(name='...', include_body=true). To read \
             lines: read_file(path=\"{file_id}\", start_line=1, end_line={total_lines})."
        )
    } else {
        format!(
            "Outline only — no file content included. Read ranges from the buffer: \
             read_file(path=\"{file_id}\", start_line=1, end_line={total_lines})."
        )
    };
    if forced {
        hint.push_str(
            " force=true had no effect on this read: it selects a markdown file's \
             raw line range, not the size budget, so the file was still summarised.",
        );
    }
    hint
}

/// Handle a full-file read (no range, no navigation param).
///
/// Large files are summarised and buffered. Small files are returned inline,
/// capped at `max_results` lines in exploring mode.
fn read_full_file(
    path: &str,
    text: &str,
    resolved: &std::path::PathBuf,
    read_mtime: Option<u64>,
    input: &Value,
    source_tag: &str,
    ctx: &ToolContext,
) -> Result<Value> {
    use super::output::{OutputGuard, OverflowInfo};

    // `markdown_coverage` MARKS headings as seen, so it runs once, here, for whichever arm
    // returns.
    let md_cov = if path.ends_with(".md") || path.ends_with(".markdown") {
        markdown_coverage(text, resolved, ctx, None, None, None)
    } else {
        None
    };

    // Inline when the RESPONSE fits. This decided on the file's raw bytes, so a one-line file
    // of 10,000 ASCII bytes (10,030 B as a response) went inline and `call_content` buffered
    // it under `@tool_*`. `body_alone_overflows` is NOT only a shortcut here: in exploring mode
    // `full_file_inline` returns the FIRST PAGE of the text, so a file whose raw text alone is
    // over the limit would come back inline as page 1 where the contract is a summary with a
    // handle (`a_source_file_with_many_symbols_is_summarised_inline_with_one_handle` pins it).
    // Elsewhere the same call only skips a candidate that cannot fit.
    if !crate::tools::body_alone_overflows(text) {
        let inline = full_file_inline(path, text, resolved, input, source_tag, md_cov.clone());
        if crate::tools::response_fits(&inline) {
            return Ok(inline);
        }
    }
    {
        let file_id =
            ctx.output_buffer
                .store_file_read(&resolved.to_string_lossy(), text, read_mtime);
        let summary =
            match crate::tools::file_summary::detect_file_type(&resolved.to_string_lossy()) {
                crate::tools::file_summary::FileSummaryType::Source => {
                    crate::tools::file_summary::summarize_source(&resolved.to_string_lossy(), text)
                }
                crate::tools::file_summary::FileSummaryType::Markdown => {
                    crate::tools::file_summary::summarize_markdown(text)
                }
                crate::tools::file_summary::FileSummaryType::Json => {
                    crate::tools::file_summary::summarize_json(text)
                }
                crate::tools::file_summary::FileSummaryType::Yaml => {
                    crate::tools::file_summary::summarize_yaml(text)
                }
                crate::tools::file_summary::FileSummaryType::Toml => {
                    crate::tools::file_summary::summarize_toml(text)
                }
                crate::tools::file_summary::FileSummaryType::Config => {
                    crate::tools::file_summary::summarize_config(text)
                }
                crate::tools::file_summary::FileSummaryType::Generic => {
                    crate::tools::file_summary::summarize_generic_file(text)
                }
            };
        // Computed once above and handed to `finish`, which `fit_envelope` may call several
        // times.
        let coverage = md_cov;
        let is_source = crate::tools::file_summary::detect_file_type(&resolved.to_string_lossy())
            == crate::tools::file_summary::FileSummaryType::Source;
        let force = input["force"].as_bool().unwrap_or(false);

        // The whole response around a summary. This is the construction `read_full_file` always
        // had; it is a closure so `fit_envelope` can MEASURE the real envelope, and cut only if
        // that is over the inline limit, instead of cutting to a guess about what the keys cost.
        //
        // This summary describes a file it does not contain: an outline, zero content lines.
        // It carries `complete: false` and an `overflow` with `shown: 0` (literal, not a
        // placeholder) so a caller cannot take it for a complete read. See
        // `docs/issues/archive/2026-08-15-read-file-buffered-summary-has-no-incompleteness-signal.md`.
        let finish = |mut result: Value, cut_notes: &[String]| -> Value {
            let summarised_lines = result["line_count"]
                .as_u64()
                .unwrap_or_else(|| text.lines().count() as u64)
                as usize;
            result["file_id"] = json!(file_id);
            result["complete"] = json!(false);
            result["overflow"] = OutputGuard::overflow_json(&OverflowInfo {
                shown: 0,
                total: summarised_lines,
                hint: {
                    let mut hint = outline_hint(&file_id, summarised_lines, is_source, force);
                    // Where each cut array's middle can be read, as a ready-to-run call.
                    for note in cut_notes {
                        hint.push(' ');
                        hint.push_str(note);
                    }
                    hint
                },
                next_offset: None,
                by_file: None,
                by_file_overflow: 0,
            });
            if let Some(c) = &coverage {
                result["coverage"] = c.clone();
            }
            result
        };
        Ok(crate::tools::file_summary::fit_envelope(
            summary, &file_id, finish,
        ))
    }
}

/// The inline response of a whole-file read: the first page in exploring mode, else the whole
/// text. [`read_full_file`] returns it only when its serialized form fits the inline limit.
fn full_file_inline(
    path: &str,
    text: &str,
    resolved: &std::path::Path,
    input: &Value,
    source_tag: &str,
    md_cov: Option<Value>,
) -> Value {
    use super::output::{OutputGuard, OutputMode, OverflowInfo};

    let guard = OutputGuard::from_input(input);
    let total_lines = text.lines().count();
    let max_lines = guard.max_results;

    if guard.mode == OutputMode::Exploring && total_lines > max_lines {
        let content = extract_lines(text, 1, max_lines);
        let overflow = OverflowInfo {
            shown: max_lines,
            total: total_lines,
            hint: if crate::tools::file_summary::detect_file_type(path)
                == crate::tools::file_summary::FileSummaryType::Source
            {
                format!(
                    "File has {} lines. For source code, prefer symbols(path) \
                     + symbols(name=..., include_body=true) to read specific functions. \
                     Or use start_line/end_line to read a specific line range.",
                    total_lines
                )
            } else {
                format!(
                    "File has {} lines. Use start_line=N, end_line=M to read a specific range.",
                    total_lines
                )
            },
            next_offset: None,
            by_file: None,
            by_file_overflow: 0,
        };
        let mut result = json!({ "content": content, "total_lines": total_lines });
        if source_tag != "project" {
            result["source"] = json!(source_tag);
        }
        result["overflow"] = OutputGuard::overflow_json(&overflow);
        if let Some(c) = md_cov {
            result["coverage"] = c;
        }
        return result;
    }

    let mut result = json!({ "content": text, "total_lines": total_lines });
    if source_tag != "project" {
        result["source"] = json!(source_tag);
    }
    if crate::tools::file_summary::detect_file_type(&resolved.to_string_lossy())
        == crate::tools::file_summary::FileSummaryType::Source
    {
        result["hint"] = json!(
            "Source file — prefer symbols(path) for overview, \
             symbols(name='...', include_body=true) for specific functions."
        );
    }
    if let Some(c) = md_cov {
        result["coverage"] = c;
    }
    result
}

/// Record which markdown headings were covered by a read operation and return
/// an optional `coverage` JSON value to merge into the response when unread
/// sections remain.
///
/// `heading_query` – the heading param if a single-section read was requested.
/// `start_line` / `end_line` – line-range bounds (1-indexed, inclusive) if a
///   range read was requested; both `None` means the whole file was read.
pub(super) fn markdown_coverage(
    text: &str,
    resolved: &std::path::PathBuf,
    ctx: &ToolContext,
    heading_query: Option<&str>,
    start_line: Option<u64>,
    end_line: Option<u64>,
) -> Option<serde_json::Value> {
    let all_headings = crate::markdown::headings::parse_all_headings(text);
    if all_headings.is_empty() {
        return None;
    }
    let heading_texts: Vec<String> = all_headings.iter().map(|h| h.text.clone()).collect();

    // Determine which headings were "seen" based on the read mode.
    let seen: Vec<String> = if let Some(query) = heading_query {
        // Single heading read — only that section.
        match crate::markdown::headings::resolve_section_range(text, query) {
            Ok(range) => vec![range.heading_text],
            Err(_) => vec![],
        }
    } else if start_line.is_some() || end_line.is_some() {
        // Line-range read — mark headings whose heading line falls within range.
        let s = start_line.unwrap_or(1) as usize;
        let e = end_line.unwrap_or(usize::MAX as u64) as usize;
        all_headings
            .iter()
            .filter(|h| h.line >= s && h.line <= e)
            .map(|h| h.text.clone())
            .collect()
    } else {
        // Full file read — all headings seen.
        heading_texts.clone()
    };

    if !seen.is_empty() {
        if let Ok(mut cov) = ctx.section_coverage.lock() {
            cov.mark_seen(resolved, &seen);
        }
    }

    // Return a coverage hint only when unread sections remain.
    if let Ok(mut cov) = ctx.section_coverage.lock() {
        if let Some(status) = cov.status(resolved, &heading_texts) {
            if !status.unread.is_empty() {
                return Some(serde_json::json!({
                    "read": status.read_count,
                    "total": status.total_count,
                    "unread": status.unread,
                }));
            }
        }
    }
    None
}

pub(super) fn format_read_file(val: &Value) -> String {
    // Applied at the WRAPPER, not inside the body, because the body has five return
    // paths (summary mode, the `shown_lines` slice, the legacy no-content buffered
    // mode, empty content, and whole content) and the notice belongs on all of them.
    // The live probe that caught this hit the `shown_lines` path; a fix threaded
    // through only that one would have been just as invisible on the other four.
    //
    // Head-placed via `insert_below_header` for the reason `overflow_head` documents:
    // the content this notice describes is a PREFIX, so appending the notice after it
    // lets the content push it out of the kept window — reproducing the exact defect
    // the notice reports.
    insert_below_header(
        format_read_file_body(val),
        &format!(
            "{}{}",
            crate::tools::format::truncation_head(val),
            key_read_head(val)
        ),
    )
}

/// Where a TOML or YAML `toml_key` value sits in its file, for the text form (the JSON carries
/// `line_range` and `siblings_omitted`; the text did not, so a reader could not tell that the
/// value's line numbers are not the file's, nor that lines of the span were left out because
/// they belong to other keys). Empty for every other read, and for a value that is the file's
/// own lines from line 1 on. Placed under the header, like the notices above.
///
/// Whether lines were left out is told by FORMAT, not by counting the text against the span. A
/// YAML value is ONE run, from its key to the line before the next key, so it leaves nothing out;
/// but it keeps the blank lines before that next key, and `str::lines` (which the JSON's
/// `total_lines` and the inline count both use) drops a final empty line: a key followed by one
/// blank line is two lines of the file and one to `lines()`, so a count claimed a line "belongs to
/// another key" when it is the value's own. A TOML value is the key's own lines and can leave
/// some out; its text always ends on the last line of an item, never on an empty one, so
/// `lines()` counts it exactly.
fn key_read_head(val: &Value) -> String {
    let Some(format @ ("toml" | "yaml")) = val["format"].as_str() else {
        return String::new();
    };
    let (Some(first), Some(last)) = (val["line_range"][0].as_u64(), val["line_range"][1].as_u64())
    else {
        return String::new();
    };
    let shown_in_value = val["total_lines"].as_u64().unwrap_or_else(|| {
        val["content"]
            .as_str()
            .map_or(0, |c| c.lines().count() as u64)
    });
    let span = last.saturating_sub(first) + 1;
    let mut out = String::new();
    if format == "toml" && span > shown_in_value {
        out.push_str(&format!(
            "  file lines {first}-{last}; {shown_in_value} of them are this value (the other lines of the span belong to other keys)\n"
        ));
    } else if first != 1 {
        out.push_str(&format!("  file lines {first}-{last}\n"));
    }
    if val["siblings_omitted"].as_bool() == Some(true) {
        out.push_str("  sibling sections not listed (too many to show)\n");
    }
    out
}

/// How many lines a page SHOWS: the span its `shown_lines` names, for the `[N of M lines shown]`
/// line every page renderer prints. Counting `content.lines()` counted the marker a cut line
/// ends with (`\n…[truncated: …]`) as a second line, so a page of one clamped line read
/// `[2 of 2 lines shown]` beside `shown_lines: [1, 1]` and a `next` resuming at line 2.
///
/// ONE helper for both renderers, the raw one ([`format_read_file_body`]) and the markdown one
/// (`markdown::format_read`): the markdown copy counted `content.lines()` after the raw one was
/// fixed, and printed `[2 of 6 lines shown]` where the raw one said `[1 of 6` (review M).
pub(crate) fn page_lines_shown(val: &Value) -> usize {
    match (
        val["shown_lines"][0].as_u64(),
        val["shown_lines"][1].as_u64(),
    ) {
        (Some(first), Some(last)) if last >= first => (last - first + 1) as usize,
        _ => val["content"].as_str().unwrap_or("").lines().count(),
    }
}

fn format_read_file_body(val: &Value) -> String {
    // Summary modes have a "type" key
    if let Some(file_type) = val["type"].as_str() {
        return format_read_file_summary(val, file_type);
    }

    // Auto-chunked response: shown_lines present means partial read with content.
    // Line numbers are intentionally NOT prefixed — the caller supplied the range,
    // so per-line numbers are redundant noise (and were slice-relative/wrong here
    // before). See docs/issues/archive/2026-05-21-read-file-slice-relative-line-numbers.md.
    if val.get("shown_lines").and_then(|v| v.as_array()).is_some() {
        let total = val["total_lines"].as_u64().unwrap_or(0);
        let complete = val["complete"].as_bool().unwrap_or(true);
        let content = val["content"].as_str().unwrap_or("");
        let lines_shown = page_lines_shown(val);

        let mut out = format!("{total} lines\n\n");
        out.push_str(content);

        if let Some(file_id) = val["file_id"].as_str() {
            out.push_str(&format!("\n\n  Buffer: {file_id}"));
        }
        // A clamped line carries a hint that names the route off it. This renderer used to drop
        // it, so the caller saw `…[truncated: this line is wider than the inline budget]` and
        // nothing to do about it; the hint existed only in JSON no one reads in the text form.
        if val["line_truncated"].as_bool() == Some(true) {
            if let Some(hint) = val["hint"].as_str() {
                out.push_str(&format!("\n\n  {hint}"));
            }
        }
        if !complete {
            out.push_str(&format!("\n  [{lines_shown} of {total} lines shown]"));
            if let Some(next) = val["next"].as_str() {
                out.push_str(&format!("\n  Next: {next}"));
            }
        }
        return out;
    }

    // Old no-content buffered mode (kept for backward compat)
    if val.get("content").is_none() {
        if let Some(file_id) = val["file_id"].as_str() {
            let total = val["total_lines"].as_u64().unwrap_or(0);
            let mut out = format!("{total} lines\n\n  Buffer: {file_id}");
            if let Some(hint) = val["hint"].as_str() {
                out.push_str(&format!("\n  {hint}"));
            }
            return out;
        }
    }

    // Content mode
    let content = match val["content"].as_str() {
        Some(c) => c,
        None => return String::new(),
    };

    let total_lines = val["total_lines"]
        .as_u64()
        .unwrap_or_else(|| content.lines().count() as u64);

    if content.is_empty() {
        // A zero NAMES ITS SCOPE when the scope is non-empty. `0 lines` alone is worse than
        // uninformative here: the non-empty branch below spends the same two words on the
        // TOTAL, so one phrase would denote two quantities and an empty slice of a 157-line
        // buffer reads as "the content is not there" — the one conclusion that is false.
        // The total was already in the payload and already in the local above.
        // `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`: name the scope when
        // the zero is suspicious, stay silent when it is trustworthy — hence the branch
        // rather than an unconditional suffix.
        let header = if total_lines > 0 {
            format!("0 lines (target has {total_lines}; requested range is past the end)")
        } else {
            "0 lines".to_string()
        };
        return insert_below_header(header, &overflow_head(val));
    }

    // Raw content, no per-line number prefixes (caller-supplied ranges make them
    // redundant; full-file reads can re-derive line numbers trivially).
    let line_word = if total_lines == 1 { "line" } else { "lines" };
    let mut out = format!("{total_lines} {line_word}\n\n");
    out.push_str(content);

    // Below the header, not after the content. This is the sharpest instance of the tail
    // cut on any surface: `content` is a whole file, so an overflow note appended here is
    // dropped essentially always — the reader is told "1505 lines" and shown a prefix,
    // with the sentence saying it is a prefix cut away. See `format::overflow_head`.
    insert_below_header(out, &overflow_head(val))
}

/// The line to print where `bound_summary` cut the middle out of `val[key]`, if `index` is
/// where the gap falls: `    … 1384 symbols omitted (L59-L1442) …`. `None` everywhere else, and
/// for a summary that was not cut.
pub(crate) fn omitted_gap(val: &Value, key: &str, index: usize) -> Option<String> {
    let gap = val.get(format!("{key}_omitted"))?;
    if gap["after"].as_u64()? as usize != index {
        return None;
    }
    let count = gap["count"].as_u64()?;
    let span = match (gap["from_line"].as_u64(), gap["to_line"].as_u64()) {
        (Some(f), Some(t)) => format!(" (L{f}-L{t})"),
        _ => String::new(),
    };
    Some(format!("\n    … {count} {key} omitted{span} …"))
}

fn format_read_file_summary(val: &Value, file_type: &str) -> String {
    let line_count = val["line_count"].as_u64().unwrap_or(0);

    let type_label = match file_type {
        "markdown" => " (Markdown)",
        "json" => " (JSON)",
        "yaml" => " (YAML)",
        "toml" => " (TOML)",
        "config" => " (Config)",
        _ => "",
    };
    let mut out = format!("{line_count} lines{type_label}\n");

    match file_type {
        "source" => {
            if let Some(symbols) = val["symbols"].as_array() {
                if !symbols.is_empty() {
                    out.push_str("\n  Symbols:");

                    // Compute alignment widths
                    let max_kind = symbols
                        .iter()
                        .map(|s| s["kind"].as_str().unwrap_or("").len())
                        .max()
                        .unwrap_or(0);
                    let max_name = symbols
                        .iter()
                        .map(|s| s["name"].as_str().unwrap_or("").len())
                        .max()
                        .unwrap_or(0);

                    for (i, sym) in symbols.iter().enumerate() {
                        if let Some(gap) = omitted_gap(val, "symbols", i) {
                            out.push_str(&gap);
                        }
                        let kind = sym["kind"].as_str().unwrap_or("?");
                        let name = sym["name"].as_str().unwrap_or("?");
                        let line = sym["line"].as_u64().unwrap_or(0);
                        let kind_pad = " ".repeat(max_kind - kind.len());
                        let name_pad = " ".repeat(max_name.saturating_sub(name.len()));
                        out.push_str(&format!(
                            "\n    {kind}{kind_pad}  {name}{name_pad}  L{line}"
                        ));
                    }
                }
            }
        }
        "markdown" => {
            if let Some(headings) = val["headings"].as_array() {
                if !headings.is_empty() {
                    out.push_str("\n  Headings:");
                    for (i, h) in headings.iter().enumerate() {
                        if let Some(gap) = omitted_gap(val, "headings", i) {
                            out.push_str(&gap);
                        }
                        let heading = h["heading"].as_str().unwrap_or("?");
                        let line = h["line"].as_u64().unwrap_or(0);
                        let end_line = h["end_line"].as_u64().unwrap_or(0);
                        let level = h["level"].as_u64().unwrap_or(1) as usize;
                        let indent = "  ".repeat(level.saturating_sub(1));
                        out.push_str(&format!("\n    {indent}{heading}  L{line}-{end_line}"));
                    }
                }
            }
        }
        "json" => {
            if let Some(schema) = val.get("schema") {
                let root_type = schema["root_type"].as_str().unwrap_or("?");
                out.push_str(&format!("\n  Root: {root_type}"));
                if let Some(keys) = schema["keys"].as_array() {
                    for (i, k) in keys.iter().enumerate() {
                        if let Some(gap) = omitted_gap(schema, "keys", i) {
                            out.push_str(&gap);
                        }
                        let path = k["path"].as_str().unwrap_or("?");
                        let typ = k["type"].as_str().unwrap_or("?");
                        let mut desc = format!("\n    {path}: {typ}");
                        if let Some(count) = k["count"].as_u64() {
                            desc.push_str(&format!(" ({count} items)"));
                        }
                        out.push_str(&desc);
                    }
                }
                if let Some(count) = schema["count"].as_u64() {
                    out.push_str(&format!("\n    Count: {count}"));
                    if let Some(elem) = schema["element_type"].as_str() {
                        out.push_str(&format!(" (element type: {elem})"));
                    }
                }
            }
        }
        "toml" => {
            if let Some(sections) = val["sections"].as_array() {
                out.push_str("\n  Sections:");
                for (i, s) in sections.iter().enumerate() {
                    if let Some(gap) = omitted_gap(val, "sections", i) {
                        out.push_str(&gap);
                    }
                    let key = s["key"].as_str().unwrap_or("?");
                    let line = s["line"].as_u64().unwrap_or(0);
                    let end = s["end_line"].as_u64().unwrap_or(0);
                    out.push_str(&format!("\n    {key}  L{line}-{end}"));
                }
            }
            if let Some(keys) = val["keys"].as_array() {
                out.push_str("\n  Keys:");
                for (i, k) in keys.iter().enumerate() {
                    if let Some(gap) = omitted_gap(val, "keys", i) {
                        out.push_str(&gap);
                    }
                    let key = k["key"].as_str().unwrap_or("?");
                    let line = k["line"].as_u64().unwrap_or(0);
                    out.push_str(&format!("\n    {key}  L{line}"));
                }
            }
        }
        "yaml" => {
            if let Some(sections) = val["sections"].as_array() {
                out.push_str("\n  Sections:");
                for (i, s) in sections.iter().enumerate() {
                    if let Some(gap) = omitted_gap(val, "sections", i) {
                        out.push_str(&gap);
                    }
                    let key = s["key"].as_str().unwrap_or("?");
                    let line = s["line"].as_u64().unwrap_or(0);
                    let end = s["end_line"].as_u64().unwrap_or(0);
                    out.push_str(&format!("\n    {key}  L{line}-{end}"));
                }
            }
        }
        // Residual: .xml, .ini, .env, .lock, .cfg (JSON/YAML/TOML have dedicated branches)
        "config" => {
            if let Some(preview) = val["preview"].as_str() {
                out.push_str("\n  Preview:");
                for line in preview.lines() {
                    out.push_str(&format!("\n    {line}"));
                }
            }
        }
        "generic" => {
            if let Some(head) = val["head"].as_str() {
                out.push_str("\n  Head:");
                for line in head.lines() {
                    out.push_str(&format!("\n    {line}"));
                }
            }
            if let Some(tail) = val["tail"].as_str() {
                out.push_str("\n  Tail:");
                for line in tail.lines() {
                    out.push_str(&format!("\n    {line}"));
                }
            }
        }
        _ => {}
    }

    // Incompleteness note, buffer handle and hint go BELOW THE HEADER, not after the
    // outline. All three were tail-placed, and the outline they trailed is unbounded — a
    // 300-symbol file pushes them past the compaction cut, so the one response that most
    // needs to say "this is a summary, here is the handle to get the rest" lost both the
    // statement and the handle. This bug's own fix note called that sequencing out.
    // See `format::overflow_head`.
    let mut head_extra = overflow_head(val);
    if let Some(file_id) = val["file_id"].as_str() {
        head_extra.push_str(&format!("  Buffer: {file_id}\n"));
    }
    if let Some(hint) = val["hint"].as_str() {
        head_extra.push_str(&format!("  {hint}\n"));
    }

    insert_below_header(out, &head_extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::Agent;
    use crate::lsp::LspManager;
    use crate::tools::ToolContext;
    use serde_json::json;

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
    /// Phase 3 regression (regime 3): a read tool pinned to workspace A via
    /// `ToolContext.workspace_override` must read A's files even when the
    /// session default is workspace B. Today `read_file` resolves the default
    /// project, so it reads B — this test is RED until Phase 3 wires the
    /// override into path resolution. The single mutation it catches is
    /// "ignore workspace_override," which IS the regime-3 last-writer-wins bug.
    /// Contract: pinned(A) ⇒ reads A, regardless of default B.
    #[tokio::test]
    async fn read_file_honors_workspace_override_pin() {
        use tempfile::tempdir;

        let dir_a = tempdir().unwrap();
        let dir_b = tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
        std::fs::write(dir_a.path().join("marker.txt"), "ALPHA-CONTENT").unwrap();
        std::fs::write(dir_b.path().join("marker.txt"), "BETA-CONTENT").unwrap();
        let root_a = std::fs::canonicalize(dir_a.path()).unwrap();

        // Default (unpinned) project is B.
        let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
        let mut ctx = test_ctx().await;
        ctx.agent = agent;
        // Pin THIS request to workspace A.
        ctx.workspace_override = Some(root_a);

        let result = ReadFile
            .call(json!({ "path": "marker.txt" }), &ctx)
            .await
            .unwrap();
        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");

        assert!(
            body.contains("ALPHA-CONTENT"),
            "pinned read should resolve workspace A (ALPHA), got: {result}"
        );
        assert!(
            !body.contains("BETA-CONTENT"),
            "pinned read must NOT leak the default workspace B (BETA), got: {result}"
        );
    }

    /// `get_guide("workspace-state")` prescribes a per-call `workspace=` pin for a
    /// caller whose active project moved under it. The not-found hint named only
    /// a diagnostic (`workspace(action='status')`) and never that remedy.
    #[test]
    fn file_not_found_hint_names_the_workspace_pin() {
        let missing = std::path::PathBuf::from("/nonexistent-root/absent.txt");
        let err = read_file_text("absent.txt", &missing).unwrap_err();
        let hint = err
            .downcast_ref::<RecoverableError>()
            .and_then(|e| e.hint())
            .expect("a missing file is a RecoverableError with a hint");
        assert!(
            hint.contains("workspace="),
            "the hint must name the per-call workspace= pin, got: {hint}"
        );
    }

    /// The error and the hint `read_file` answers for a file `name` that holds `bytes`.
    async fn refused_read(name: &str, bytes: &[u8]) -> (String, String) {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(name);
        std::fs::write(&file, bytes).unwrap();
        let err = ReadFile
            .call(json!({ "path": file.to_str().unwrap() }), &test_ctx().await)
            .await
            .expect_err(name);
        let err = err
            .downcast_ref::<RecoverableError>()
            .expect("a file that is not text is a RecoverableError");
        (err.to_string(), err.hint().unwrap_or_default().to_string())
    }

    /// An image is named as one, whether its extension or its first bytes tell. The hint names the
    /// native reader at once only for a name that this reader opens; any other image needs a
    /// `.png` copy first, or the reader refuses it and the agent comes back here.
    #[tokio::test]
    async fn an_image_is_sent_to_the_harness_reader() {
        let viewable = ["a.png", "a.JPG", "a.jpeg", "a.gif", "a.webp"];
        let other = [
            "a.bmp", "a.ico", "a.TIFF", "a.tif", "a.heic", "a.heif", "a.avif",
        ];
        // `\xff` alone is no magic number: these are known by their extension only.
        let by_name = [(&viewable[..], false), (&other[..], true)]
            .into_iter()
            .flat_map(|(names, copy)| {
                names
                    .iter()
                    .map(move |n| (*n, b"\xff\x00".as_slice(), copy))
            });
        let by_bytes = [
            b"\x89PNG\r\n\x1a\n\x00".as_slice(),
            b"\xff\xd8\xff\xe0",
            b"GIF87a\xff",
            b"GIF89a\xff",
            b"RIFF\xff\x00\x00\x00WEBPVP8 ",
            b"BM\xff\x00\x00\x00\x00\x00\x00\x00\x36",
        ]
        .map(|magic| ("screenshot", magic, true));
        for (name, bytes, copy) in by_name.chain(by_bytes) {
            let (error, hint) = refused_read(name, bytes).await;
            assert!(error.contains("image file"), "{name} {bytes:?}: {error}");
            assert!(hint.contains("native file reader (e.g. Read)"), "{hint}");
            assert_eq!(hint.contains(".png copy"), copy, "{name} {bytes:?}: {hint}");
        }
    }

    #[tokio::test]
    async fn a_pdf_is_sent_to_the_harness_reader() {
        for name in ["a.pdf", "a.PDF"] {
            let (error, hint) = refused_read(name, b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n").await;
            assert!(error.contains("PDF file"), "{name}: {error}");
            assert_eq!(hint, NATIVE_READER_HINT, "{name}");
        }
    }

    #[tokio::test]
    async fn another_binary_file_keeps_the_generic_hint() {
        for (name, bytes) in [
            ("a.bin", b"\x7fELF\xff\x00".as_slice()),
            ("noext", b"\xff"),
            // A RIFF that is not WebP, and a `BM` with no bitmap header.
            ("a.wav", b"RIFF\xff\x00\x00\x00WAVEfmt "),
            ("b.bin", b"BM\xff\xff\xff\xff\xff\xff\xff\xff"),
        ] {
            let (error, hint) = refused_read(name, bytes).await;
            assert!(error.contains("non-UTF-8"), "{name}: {error}");
            assert!(hint.contains("tree"), "{name}: {hint}");
            assert!(!hint.contains("harness"), "{name}: {hint}");
        }
    }

    /// Text is read as text whatever its name says: an SVG, and a text file named `.png`.
    #[tokio::test]
    async fn a_utf8_file_with_an_image_name_is_read_as_text() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["logo.svg", "note.png"] {
            let file = dir.path().join(name);
            std::fs::write(&file, "<svg><title>caf\u{e9}</title></svg>\n").unwrap();
            let result = ReadFile
                .call(json!({ "path": file.to_str().unwrap() }), &test_ctx().await)
                .await
                .unwrap();
            assert!(
                result["content"]
                    .as_str()
                    .is_some_and(|c| c.contains("caf\u{e9}")),
                "{name}: {result}"
            );
        }
    }

    /// The SILENT half of the workspace-clobber bug. `Agent::activate` clears the
    /// registry and reassigns `default_workspace_root` for everything sharing the
    /// session's process, so a subagent activating a foreign project leaves the
    /// parent pointed there. The parent's next `read_file` on a file tracked in ITS
    /// project returns "file not found" — true of the tree actually searched, and
    /// indistinguishable from a genuine absence by a caller who never learned the
    /// root moved.
    ///
    /// Measured 2026-08-26 (occurrence 4): `read_file` / `grep` / `symbols` all
    /// returned confident negatives for a 131 KB tracked source file, and
    /// `workspace(action="status")` was the only call that surfaced the real root.
    /// The read-only form of the same clobber already got a diagnosis hint in
    /// `check_tool_access`; this form had none, because nothing named the tree.
    ///
    /// So the message must name the ROOT it searched, not only the relative path it
    /// was handed. `resolved` is already in scope at the failure site and was simply
    /// never used in the text.
    ///
    /// docs/issues/archive/2026-08-26-workspace-read-only-flips-mid-session.md
    #[tokio::test]
    async fn file_not_found_names_the_root_it_searched() {
        use tempfile::tempdir;

        let dir_a = tempdir().unwrap();
        let dir_b = tempdir().unwrap();
        std::fs::create_dir_all(dir_a.path().join(".codescout")).unwrap();
        std::fs::create_dir_all(dir_b.path().join(".codescout")).unwrap();
        // The file exists ONLY in A. B is the root the session is (wrongly) on.
        std::fs::write(dir_a.path().join("marker.txt"), "ALPHA-CONTENT").unwrap();
        let root_b = std::fs::canonicalize(dir_b.path()).unwrap();

        let agent = Agent::new(Some(dir_b.path().to_path_buf())).await.unwrap();
        let mut ctx = test_ctx().await;
        ctx.agent = agent;

        let err = ReadFile
            .call(json!({ "path": "marker.txt" }), &ctx)
            .await
            .expect_err("marker.txt does not exist under B");
        let msg = format!("{err:#}");

        assert!(
            msg.contains("file not found:"),
            "usage classification keys on this exact prefix \
                 (src/usage/db.rs normalize_err_family): {msg}"
        );
        assert!(
            msg.contains(&root_b.display().to_string()),
            "the error must name the ROOT it searched, so a caller can tell \
                 'this file is absent' from 'you are pointed at the wrong tree': {msg}"
        );
    }

    /// Phase 3 regression (regime 3, concurrent form): N tasks share ONE Agent,
    /// each pins a distinct workspace and reads its marker file concurrently on
    /// a multi-thread runtime. Each must read ITS OWN workspace with zero
    /// cross-bleed — proving per-request resolution survives interleaved/parallel
    /// activation, which is exactly the original last-writer-wins-on-the-global-
    /// slot bug. A shared-state regression flips this red.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn read_file_concurrent_pins_no_cross_workspace_bleed() {
        use tempfile::tempdir;

        const N: usize = 5;
        let mut dirs = Vec::new();
        let mut roots = Vec::new();
        for i in 0..N {
            let d = tempdir().unwrap();
            std::fs::create_dir_all(d.path().join(".codescout")).unwrap();
            std::fs::write(d.path().join("marker.txt"), format!("WS-{i}")).unwrap();
            roots.push(std::fs::canonicalize(d.path()).unwrap());
            dirs.push(d); // keep tempdirs alive for the duration
        }

        // Default (unpinned) project is workspace 0; tasks pin 0..N concurrently.
        let agent = Agent::new(Some(dirs[0].path().to_path_buf()))
            .await
            .unwrap();

        let mut handles = Vec::new();
        for (i, root_i) in roots.iter().cloned().enumerate() {
            let agent = agent.clone();
            handles.push(tokio::spawn(async move {
                let mut ctx = test_ctx().await;
                ctx.agent = agent;
                ctx.workspace_override = Some(root_i);
                let result = ReadFile
                    .call(json!({ "path": "marker.txt" }), &ctx)
                    .await
                    .unwrap();
                let body = result
                    .get("content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                (i, body)
            }));
        }

        for h in handles {
            let (i, body) = h.await.unwrap();
            assert!(
                body.contains(&format!("WS-{i}")),
                "task {i} pinned to its own workspace must read WS-{i}, got: {body:?}"
            );
            for j in 0..N {
                if j != i {
                    assert!(
                        !body.contains(&format!("WS-{j}")),
                        "task {i} leaked workspace {j}'s content (regime-3 bleed): {body:?}"
                    );
                }
            }
        }
    }

    #[tokio::test]
    async fn read_file_buffer_midpoint_returns_content() {
        // Probe bug 2026-05-09-read-file-buffer-midpoint-empty.
        // Seed a buffer with 200 plain lines; read midpoint range.
        let lines: Vec<String> = (1..=200).map(|i| format!("line {i}")).collect();
        let content = lines.join("\n");
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", content);

        let tool = ReadFile;
        let result = tool
            .call(
                json!({ "path": buf_id, "start_line": 150, "end_line": 160 }),
                &ctx,
            )
            .await
            .unwrap();

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("line 150") && body.contains("line 160"),
            "buffer midpoint read should include lines 150-160, got: {body:?} from {result}"
        );
    }
    /// A `@tool_*` payload whose JSON carries a multi-line string VALUE — the only shape
    /// where `grep`'s expansion and `read_file`'s raw numbering can diverge. Flatten it and
    /// every test below passes against the UNFIXED code.
    fn multiline_tool_payload() -> String {
        let filler: Vec<String> = (1..=40).map(|i| format!("    let v{i} = {i};")).collect();
        json!({
            "symbols": [{
                "name": "demo",
                "body": format!(
                    "fn demo() {{\n{}\n    MARKER_DEEP_INSIDE\n}}",
                    filler.join("\n")
                ),
            }]
        })
        .to_string()
    }

    /// First `"line"` value anywhere in a grep result, so the assertion does not depend on
    /// whether grep grouped into `file_groups` (context_lines == 0) or returned a flat
    /// `matches` array.
    fn first_line_number(v: &serde_json::Value) -> Option<u64> {
        match v {
            serde_json::Value::Object(m) => m
                .get("line")
                .and_then(|x| x.as_u64())
                .or_else(|| m.values().find_map(first_line_number)),
            serde_json::Value::Array(a) => a.iter().find_map(first_line_number),
            _ => None,
        }
    }

    /// `grep` and `read_file` must address ONE `@tool_*` handle in ONE coordinate space.
    ///
    /// `grep_in_buffer` materializes escaped newlines before matching — the fix for
    /// `docs/issues/archive/2026-07-01-grep-buffer-multiline-string-value-collapses.md`,
    /// and correct for matching — so it numbers the EXPANDED text. `read_from_buffer`
    /// numbered the raw pretty-printed JSON. One handle, two line spaces, and no field said
    /// so: a citation BELOW the raw line count resolved to a different line and SUCCEEDED,
    /// one above it returned `0 lines`. The silent half is the expensive one.
    ///
    /// LOAD-BEARING: the `\n` is inside a JSON string value (see `multiline_tool_payload`).
    /// The flat-buffer control below is INERT for this defect and pinned as such — the two
    /// move together or the pair stops discriminating.
    ///
    /// BUG docs/issues/archive/2026-09-15-grep-and-read-file-number-one-buffer-handle-differently.md
    #[tokio::test]
    async fn grep_and_read_file_number_one_tool_handle_identically() {
        let ctx = test_ctx().await;
        let buf_id = ctx
            .output_buffer
            .store_tool("symbols", multiline_tool_payload());

        let hit = crate::tools::grep::Grep
            .call(
                json!({ "pattern": "MARKER_DEEP_INSIDE", "path": buf_id.clone() }),
                &ctx,
            )
            .await
            .unwrap();
        let cited = first_line_number(&hit)
            .unwrap_or_else(|| panic!("grep reported no line for the marker: {hit}"));

        let back = ReadFile
            .call(
                json!({ "path": buf_id.clone(), "start_line": cited, "end_line": cited }),
                &ctx,
            )
            .await
            .unwrap();
        let body = back.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("MARKER_DEEP_INSIDE"),
            "grep cited line {cited} of {buf_id}; read_file must resolve the SAME line there, \
             got {body:?} from {back}"
        );
    }

    /// CONTROL, and **inert for the coordinate split by construction** — do not credit it
    /// with covering that defect. A `@tool_*` payload with no multi-line string value numbers
    /// identically before and after the fix, so this is green either way. Its job is the
    /// other direction: if it ever reds, the fix broke ordinary flat-buffer addressing.
    #[tokio::test]
    async fn a_flat_tool_buffer_numbers_identically_and_witnesses_nothing() {
        let ctx = test_ctx().await;
        let flat = json!({ "rows": (1..=30).map(|i| json!({ "n": i })).collect::<Vec<_>>() });
        let buf_id = ctx.output_buffer.store_tool("rows", flat.to_string());

        let hit = crate::tools::grep::Grep
            .call(
                json!({ "pattern": "\"n\": 17", "path": buf_id.clone() }),
                &ctx,
            )
            .await
            .unwrap();
        let cited = first_line_number(&hit)
            .unwrap_or_else(|| panic!("grep reported no line on the flat buffer: {hit}"));

        let back = ReadFile
            .call(
                json!({ "path": buf_id.clone(), "start_line": cited, "end_line": cited }),
                &ctx,
            )
            .await
            .unwrap();
        let body = back.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("17"),
            "a flat buffer must round-trip a grep citation, got {body:?} from {back}"
        );
    }
    /// `json_path` must read the UN-EXPANDED text, because it RE-PARSES what it is handed.
    ///
    /// `line_addressable_text` materializes escaped newlines, which puts a bare newline
    /// inside a JSON string literal and makes the text invalid JSON. Sharing one `text`
    /// between the two consumers — the obvious tidy-up, since they now sit a few lines
    /// apart and look like duplicates — silently breaks every `json_path` read on a buffer
    /// holding a multi-line value.
    ///
    /// LOAD-BEARING: `multiline_tool_payload`'s `body` contains `\n`.
    /// `read_file_buffer_json_path_array_element_returns_value` above uses a single-line
    /// body and stays GREEN under that exact mutation — it is not a witness for this and
    /// must not be credited as one.
    #[tokio::test]
    async fn json_path_still_resolves_when_a_sibling_value_is_multi_line() {
        let ctx = test_ctx().await;
        let buf_id = ctx
            .output_buffer
            .store_tool("symbols", multiline_tool_payload());

        let result = ReadFile
            .call(
                json!({ "path": buf_id, "json_path": "$.symbols[0].name" }),
                &ctx,
            )
            .await
            .expect("json_path must not fail on a buffer whose sibling value is multi-line");

        let rendered = format!("{result}");
        assert!(
            rendered.contains("demo"),
            "json_path must resolve the name beside a multi-line body, got {rendered}"
        );
    }
    /// `@cmd_*` / `@file_*` buffers are RAW TEXT and must be served byte-for-byte, even when
    /// their bytes happen to parse as JSON.
    ///
    /// `line_addressable_text`'s handle-kind guard is the only thing preventing otherwise: a
    /// `curl` or `gh api --json` capture is valid JSON, and without the guard it would be
    /// pretty-printed AND newline-expanded — so `read_file` would serve a reformatted
    /// document instead of what the command actually wrote, and the `sed -n 'N,Mp' @cmd_x`
    /// callers that `read_file_err_handle_reads_stderr_not_stdout` protects would address
    /// different lines.
    ///
    /// LOAD-BEARING: the content must be VALID JSON *and* carry an escaped `\n`. Plain text
    /// fails `from_str` and falls through to the same answer, so a non-JSON fixture leaves
    /// the guard untested — which is exactly how it came to survive its first mutation.
    #[tokio::test]
    async fn a_cmd_buffer_that_happens_to_be_json_is_served_raw_not_reformatted() {
        let ctx = test_ctx().await;
        let raw = r#"{"a":"one\ntwo","b":1}"#;
        let buf_id = ctx
            .output_buffer
            .store("curl".to_string(), raw.to_string(), String::new(), 0);

        let result = ReadFile
            .call(json!({ "path": buf_id }), &ctx)
            .await
            .unwrap();
        let content = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert_eq!(
            content, raw,
            "a @cmd_* buffer must be served byte-for-byte, never pretty-printed or expanded"
        );
    }

    /// An out-of-range buffer read must NAME THE SCOPE it examined rather than answer a bare
    /// `0 lines`. On a 157-line buffer that zero is not merely uninformative, it is false in
    /// the reader's units — the non-empty branch spends the same two words on the buffer's
    /// TOTAL, so one phrase denotes two quantities.
    ///
    /// `docs/boxes/knowledge/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`: name the scope when the
    /// zero is suspicious. The total was already in the payload AND already in a local on the
    /// line above the early return.
    #[test]
    fn an_out_of_range_read_names_the_total_instead_of_a_bare_zero() {
        let rendered = format_read_file(&json!({ "content": "", "total_lines": 157 }));
        assert!(
            rendered.contains("157"),
            "an empty slice of a 157-line target must name the 157; got {rendered:?}"
        );
    }

    /// The complement, so the fix above cannot be satisfied by unconditionally printing a
    /// total: a genuinely empty target has no scope worth naming and must stay quiet. Without
    /// this, "always add the number" passes the sibling and makes every empty file noisy.
    #[test]
    fn a_genuinely_empty_target_still_reads_as_a_plain_zero() {
        let rendered = format_read_file(&json!({ "content": "", "total_lines": 0 }));
        assert_eq!(
            rendered.trim(),
            "0 lines",
            "an empty target names no scope; got {rendered:?}"
        );
    }

    /// A `.err` handle must be READ from stderr, with a stdout control both ways.
    ///
    /// The shipped defect served 4001 lines of stdout for a `.err` handle with no error, so
    /// "the stderr token is present" alone would not discriminate — a fix that concatenated
    /// both streams satisfies it and still misleads. Each stream carries a token the other
    /// does not, and the absence is asserted as well as the presence.
    ///
    /// BUG docs/issues/archive/2026-09-14-read-file-and-grep-accept-a-err-handle-and-silently-answer-from-stdout.md
    #[tokio::test]
    async fn read_file_err_handle_reads_stderr_not_stdout() {
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store(
            "failing".to_string(),
            "STDOUT_ONLY_TOKEN\n".to_string(),
            "STDERR_ONLY_TOKEN\n".to_string(),
            1,
        );

        let via_err = ReadFile
            .call(json!({ "path": format!("{buf_id}.err") }), &ctx)
            .await
            .unwrap();
        let err_text = format!("{via_err:?}");
        assert!(
            err_text.contains("STDERR_ONLY_TOKEN"),
            "a .err handle must read stderr; got {err_text}"
        );
        assert!(
            !err_text.contains("STDOUT_ONLY_TOKEN"),
            "stdout must not leak through a .err handle; got {err_text}"
        );

        // The bare handle keeps its existing contract — stdout, and stdout only. Buffer line
        // numbering is stdout-relative for a bare handle and `sed -n 'N,Mp' @cmd_x` callers
        // depend on it, so this fix must not move it.
        let bare = ReadFile
            .call(json!({ "path": buf_id }), &ctx)
            .await
            .unwrap();
        let bare_text = format!("{bare:?}");
        assert!(bare_text.contains("STDOUT_ONLY_TOKEN"));
        assert!(!bare_text.contains("STDERR_ONLY_TOKEN"));
    }

    #[tokio::test]
    async fn read_file_buffer_json_path_array_element_returns_value() {
        // Probe bug 2026-05-09-read-file-json-path-array-elements.
        let content = r#"{"symbols":[{"name":"alpha","body":"fn alpha() {}"},{"name":"beta","body":"fn beta() {}"}],"context":"ok"}"#;
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("symbols", content.to_string());

        let tool = ReadFile;
        let result = tool
            .call(
                json!({ "path": buf_id, "json_path": "$.symbols[0].body" }),
                &ctx,
            )
            .await
            .unwrap();

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("fn alpha"),
            "json_path $.symbols[0].body should return the body string, got: {result}"
        );
    }
    #[tokio::test]
    async fn read_file_toml_key_on_buffer_ref_errors_not_silently_ignored() {
        // Regression: toml_key was silently dropped for every buffer ref —
        // the caller got the whole buffer back instead of an error, masking
        // a misuse. It must fail loudly.
        let ctx = test_ctx().await;
        let buf_id = ctx
            .output_buffer
            .store_tool("cmd", "hello = 1\n".to_string());

        let err = ReadFile
            .call(json!({ "path": buf_id, "toml_key": "hello" }), &ctx)
            .await
            .expect_err("toml_key on a buffer ref must error, not be silently ignored");
        let msg = err.to_string();
        assert!(
            msg.contains("toml_key"),
            "error must name the offending param; got: {msg}"
        );
    }
    #[tokio::test]
    async fn read_file_toml_key_works_on_lock_file() {
        // Cargo.lock is TOML; toml_key must work on it even though `.lock`
        // is classified as Config by detect_file_type.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Cargo.lock");
        std::fs::write(
            &path,
            "version = 3\n\n[[package]]\nname = \"foo\"\nversion = \"1.2.3\"\n",
        )
        .unwrap();
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "toml_key": "version" }),
                &ctx,
            )
            .await
            .expect("toml_key must work on a Cargo.lock (TOML) file");
        assert_eq!(
            value["format"], "toml",
            "expected toml format, got: {value}"
        );
        assert!(
            value.get("content").is_some(),
            "expected content for the key, got: {value}"
        );
    }
    #[tokio::test]
    async fn read_file_json_path_hint_points_at_content() {
        // ReadFile's buffered results carry `content` (not `field`); the
        // json_path hint must point at $.content, not the generic default.
        let with_content = json!({ "content": "hello", "total_lines": 1 });
        assert_eq!(ReadFile.json_path_hint(&with_content), "$.content");
        // Falls back to the generic default when there is no content field.
        let without = json!({ "file_id": "@file_x", "total_lines": 9 });
        assert_eq!(ReadFile.json_path_hint(&without), "$.field");
    }
    /// ReadFile's hint, tested by FOLLOWING it for each buffered payload shape. A `content` string
    /// hints itself (and wins even beside an array); an array of records with no `content`
    /// hints the array. That shape is synthetic here, a pin on the fallback branch alone:
    /// whole-file outlines are bounded inline now, and the live payload that takes this branch
    /// is the missed-heading list, followed end to end by
    /// `an_overflowing_missed_heading_list_hints_a_route_that_returns_data`. A payload with
    /// neither gets the shared default's placeholder, pinned in `core/types.rs`, which is not a
    /// route and has no row here. This replaces a test that compared the hint to a string.
    #[tokio::test]
    async fn read_file_hints_lead_to_the_data_for_each_payload_shape() {
        let ctx = test_ctx().await;
        let outline = json!({
            "file_id": "@file_x",
            "total_lines": 6206,
            "symbols": [{ "name": "sym_alpha" }, { "name": "sym_beta" }, { "name": "sym_gamma" }],
        });
        let content_and_array = json!({
            "content": "the file text, line one",
            "symbols": [{ "name": "not_this" }],
        });

        let jp = ReadFile.json_path_hint(&outline);
        let got = crate::tools::hint_probe::follow_path_on(&outline, &jp, &ctx)
            .await
            .unwrap_or_else(|e| panic!("outline route {jp:?} failed: {e}"));
        assert_eq!(got["value_type"], "array", "{jp:?}: {got}");
        let rendered = got.to_string();
        assert!(
            rendered.contains("sym_alpha") && rendered.contains("sym_gamma"),
            "{jp:?} must return the symbols, first to last: {rendered}"
        );

        let jp = ReadFile.json_path_hint(&content_and_array);
        let got = crate::tools::hint_probe::follow_path_on(&content_and_array, &jp, &ctx)
            .await
            .unwrap_or_else(|e| panic!("content route {jp:?} failed: {e}"));
        assert!(
            got.to_string().contains("the file text, line one")
                && !got.to_string().contains("not_this"),
            "a content string must outrank an array beside it: {jp:?} gave {got}"
        );
    }

    /// REACH and REMEDY through the real `call_content`: a heading that is not in a markdown file
    /// answers `{ok:false, error, headings:[{h,l}..], hint}`, and a file with enough headings made
    /// that list the whole payload. It used to spill under `@tool_*` (the one `read_file` payload
    /// that did so WITHOUT a `content` string, which this test once pinned through
    /// `ReadFile::json_path_hint`). The list is now bounded at the source by `fit_envelope`: its
    /// MIDDLE is cut by the excess, the response stays inline with no handle, and the hint names
    /// the omitted lines as a `read_file` range of the file the caller asked about. That route is
    /// followed here and must come back as data holding a heading from the cut middle.
    #[tokio::test]
    async fn an_overflowing_missed_heading_list_hints_a_route_that_returns_data() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let doc: String = (0..1500)
            .map(|i| format!("## Section number {i:04} with a long title\n\nbody {i}\n\n"))
            .collect();
        std::fs::write(dir.path().join("notes.md"), doc).unwrap();
        let mut ctx = test_ctx().await;
        ctx.agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();

        let input = json!({ "path": "notes.md", "heading": "## no such heading" });
        let content = ReadFile.call_content(input.clone(), &ctx).await.unwrap();
        let text = content[0]
            .as_text()
            .map(|t| t.text.clone())
            .unwrap_or_default();
        assert!(!text.contains("@tool_"), "the list spilled: {text:.300}");
        let result = ReadFile.call(input, &ctx).await.unwrap();
        assert!(
            !crate::tools::exceeds_inline_limit(&result.to_string()),
            "{} B is over the inline limit",
            result.to_string().len()
        );
        for name in ["Section number 0000", "Section number 1499"] {
            assert!(text.contains(name), "both ends of the list survive: {name}");
        }
        let hint = result["hint"].as_str().unwrap();
        assert!(hint.contains("entries omitted"), "{hint}");
        let route =
            regex::Regex::new(r#"read_file\(path="notes\.md", start_line=(\d+), end_line=(\d+)\)"#)
                .unwrap()
                .captures(hint)
                .unwrap_or_else(|| panic!("the hint names no range of the file: {hint}"));
        let followed = ReadFile
            .call(
                json!({
                    "path": "notes.md",
                    "start_line": route[1].parse::<u64>().unwrap(),
                    "end_line": route[2].parse::<u64>().unwrap(),
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("following the hinted route failed: {e}"));
        // The first omitted heading is entry `after` of the list (entry i is `Section number i`).
        let first_cut = result["headings_omitted"]["after"].as_u64().unwrap();
        let first_cut = format!("Section number {first_cut:04}");
        assert!(
            followed["content"].as_str().unwrap().contains(&first_cut),
            "the route must return the cut middle, from {first_cut:?}: {followed:.300}"
        );
    }

    /// D4b, by FOLLOWING every route the hint offers on a real buffer of each ref kind.
    /// `over_budget_line_hint` is only called with a buffer ref as its path. Its non-`@tool_`
    /// branch used to advise `json_path` on `@cmd_*`/`@file_*` refs, which `read_file` refuses;
    /// following that route fails with `json_path is only supported on @tool_* refs`. So this
    /// runs each `json_path` route through `read_file` and each `run_command` route through
    /// `run_command`, and every one must work: a `json_path` offered on a refused kind, or a grep
    /// that cannot find the needle, is a red. A literal `$.<field>` is a template and is filled
    /// with `stdout`, the key of a `run_command` envelope; a literal `$.field` is not filled and
    /// would fail when followed.
    ///
    /// The same discipline covers the page of a `json_path` value: its clamped line carries its
    /// own hint, taken here from what real `json_path` reads return, on a `run_command` envelope
    /// and on another tool's `@tool_*` ref.
    #[tokio::test]
    async fn the_over_budget_hint_never_names_a_route_the_ref_refuses() {
        use crate::tools::hint_probe::{commands_in, json_paths_in};
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let mut ctx = test_ctx().await;
        ctx.agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();

        let wide = format!(
            "{}needle-hit,tail, {}",
            "filler, ".repeat(1_500),
            "filler, ".repeat(1_500)
        );
        let cmd = ctx
            .output_buffer
            .store("wide".into(), wide.clone(), String::new(), 0);
        // A `@file_*` handle in production holds a real file whole (`read_full_file`) or a
        // memory view; a read of another buffer, or of a file's `json_path` value, no longer
        // mints one. This is the
        // whole-file kind, stored under the path of a file that IS there, as `read_full_file`
        // stores it, so `get` neither evicts it nor refreshes it into other text.
        let wide_file = dir.path().join("wide.txt");
        std::fs::write(&wide_file, &wide).unwrap();
        let file = ctx
            .output_buffer
            .store_file(wide_file.to_string_lossy().into_owned(), wide.clone());
        let tool = ctx.output_buffer.store_tool(
            "run_command",
            json!({ "exit_code": 0, "stdout": wide }).to_string(),
        );

        // The json_path page's hint, as a real read of the wide value returns it: from a
        // `run_command` envelope, and from a `@tool_*` ref of another tool, which has no `stdout`
        // key, so a hint that offers `json_path="$.<field>"` (filled with `stdout`) fails there.
        let probe = ctx
            .output_buffer
            .store_tool("probe", json!({ "v": wide }).to_string());
        let mut json_path_hints = Vec::new();
        for (handle, jp) in [(&tool, "$.stdout"), (&probe, "$.v")] {
            let page = ReadFile
                .call(json!({ "path": handle, "json_path": jp }), &ctx)
                .await
                .unwrap();
            assert_eq!(
                page["line_truncated"],
                json!(true),
                "precondition: the json_path read must clamp the wide value: {page:.300}"
            );
            json_path_hints.push((handle.clone(), page["hint"].as_str().unwrap().to_string()));
        }
        // The route a json_path page offers searches the whole handle, so a hit can lie outside
        // the value the page shows; the hint must name that scope, or a match elsewhere in the
        // payload reads as a match in this value.
        for (handle, hint) in &json_path_hints {
            assert!(
                hint.contains("not only this value"),
                "the json_path page hint on {handle} does not name its search's scope: {hint}"
            );
        }
        let [(_, tool_jp_hint), (_, probe_jp_hint)] = <[_; 2]>::try_from(json_path_hints).unwrap();

        // The plain line read's hint on each `@tool_*` ref, as the read returns it. It names a
        // field route only to a field that IS on that payload: `$.stdout` on the envelope, `$.v`
        // on the other tool's ref, which has no `stdout` (the hint used to name `$.stdout` on
        // both, and on that ref following it failed with "Available keys: v").
        let mut plain_hints = Vec::new();
        for (handle, line, field) in [(&tool, 3, "$.stdout"), (&probe, 2, "$.v")] {
            let page = ReadFile
                .call(
                    json!({ "path": handle, "start_line": line, "end_line": line }),
                    &ctx,
                )
                .await
                .unwrap();
            assert_eq!(
                page["line_truncated"],
                json!(true),
                "precondition: line {line} of {handle} must be the wide one: {page:.300}"
            );
            let hint = page["hint"].as_str().unwrap().to_string();
            assert_eq!(
                json_paths_in(&hint, "stdout"),
                [field],
                "the plain read of {handle} must offer the field on that payload: {hint}"
            );
            plain_hints.push(hint);
        }
        let [tool_plain_hint, probe_plain_hint] = <[_; 2]>::try_from(plain_hints).unwrap();

        for (kind, handle, hint) in [
            ("@cmd_", cmd.clone(), over_budget_line_hint(&cmd)),
            ("@file_", file.clone(), over_budget_line_hint(&file)),
            ("@tool_", tool.clone(), over_budget_line_hint(&tool)),
            ("@tool_", tool.clone(), tool_plain_hint),
            ("@tool_", probe.clone(), probe_plain_hint),
            ("@tool_", tool.clone(), tool_jp_hint),
            ("@tool_", probe.clone(), probe_jp_hint),
        ] {
            assert!(
                handle.starts_with(kind),
                "fixture: {handle} is not a {kind} ref"
            );

            for jp in json_paths_in(&hint, "stdout") {
                crate::tools::read_file::ReadFile
                    .call(json!({ "path": handle, "json_path": jp }), &ctx)
                    .await
                    .unwrap_or_else(|e| {
                        panic!(
                            "the hint for {kind} offers json_path {jp:?}, which fails: {e}\n{hint}"
                        )
                    });
            }
            let commands = commands_in(&hint, "needle");
            assert!(
                !commands.is_empty(),
                "the hint for {kind} offers no run_command route: {hint}"
            );
            for command in commands {
                let out = crate::tools::run_command::RunCommand
                    .call(json!({ "command": command }), &ctx)
                    .await
                    .unwrap_or_else(|e| panic!("the {kind} route {command:?} failed: {e}"));
                assert!(
                    out.to_string().contains("needle-hit"),
                    "the {kind} route {command:?} must return the match, got: {out:.300}"
                );
            }
        }
    }

    /// REACH and REMEDY for D4b, through the real `call_content`. The hint was attached to the
    /// result's JSON but `format_read_file_body` never rendered it, so the agent saw only
    /// `…[truncated: this line is wider than the inline budget]` and no route off it. This reads
    /// a wide single line from a `@cmd_*` buffer, takes the `run_command(...)` route out of
    /// what the AGENT sees, and runs it: it must return the part of the line asked for.
    #[tokio::test]
    async fn a_clamped_wide_line_shows_the_agent_a_route_that_returns_the_match() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
        let mut ctx = test_ctx().await;
        ctx.agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();

        // One ~40 KB line with the needle in the MIDDLE, commas on both sides, and a distinct
        // sentinel after it. At the END of the line a greedy `.*` returns the same short match
        // as `[^,]*`, so the route's bound was untested; here `.*` returns the needle AND
        // everything after it, sentinel included, and the output busts the inline budget.
        let line = format!(
            "{}needle-token-4242,AFTER-SENTINEL,{}",
            "filler-record, ".repeat(1_300),
            "filler-record, ".repeat(1_300)
        );
        let id = ctx
            .output_buffer
            .store("wide".into(), line, String::new(), 0);

        let content = ReadFile
            .call_content(json!({ "path": id }), &ctx)
            .await
            .unwrap();
        let text = crate::tools::hint_probe::primary_text(&content);
        assert!(
            text.contains("wider than the inline budget"),
            "precondition: the read must clamp the line: {text:.200}"
        );

        // The route, as the agent reads it: `run_command("<cmd>")` with a PATTERN placeholder.
        let start = text
            .find("run_command(\"")
            .unwrap_or_else(|| panic!("the clamped read shows the agent no route: {text:.400}"))
            + "run_command(\"".len();
        let end = text[start..].find("\")").expect("an unterminated route") + start;
        let command = text[start..end].replace("PATTERN", "needle-token");
        let out = crate::tools::run_command::RunCommand
            .call(json!({ "command": command }), &ctx)
            .await
            .unwrap_or_else(|e| panic!("the shown route {command:?} failed: {e}"));
        let rendered = out.to_string();
        assert!(
            rendered.contains("needle-token-4242"),
            "the shown route {command:?} must return the match, got: {rendered:.300}"
        );
        assert!(
            !rendered.contains("AFTER-SENTINEL"),
            "the route must return only the match, not the rest of the wide line: {rendered:.300}"
        );
    }

    #[tokio::test]
    async fn read_file_json_path_on_non_tool_buffer_ref_errors() {
        // json_path is only meaningful for @tool_* JSON refs; on @cmd_/@file_
        // refs it was silently ignored. It must error instead.
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store(
            "echo hi".to_string(),
            "{\"a\": 1}".to_string(),
            String::new(),
            0,
        );

        let err = ReadFile
            .call(json!({ "path": buf_id, "json_path": "$.a" }), &ctx)
            .await
            .expect_err("json_path on a @cmd_ ref must error, not be silently ignored");
        let msg = err.to_string();
        assert!(
            msg.contains("json_path"),
            "error must name the offending param; got: {msg}"
        );
    }

    #[tokio::test]
    async fn read_file_call_content_returns_line_numbered_text_not_json() {
        // Regression: small read_file results used to serialize as pretty JSON via
        // the default Tool::call_content path because ReadFile did not declare
        // OutputForm::Text. Now both axes reach format_read_file, so sub-threshold
        // reads come through as raw text. Line-number prefixes were removed
        // (docs/issues/archive/2026-05-21-read-file-slice-relative-line-numbers.md), so the
        // content is shown verbatim with no `N| ` prefixes.
        let content = "alpha\nbeta\ngamma".to_string();
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", content);

        let blocks = ReadFile
            .call_content(
                json!({ "path": buf_id, "start_line": 1, "end_line": 3 }),
                &ctx,
            )
            .await
            .unwrap();

        assert_eq!(blocks.len(), 1, "expected exactly 1 content block");
        let text = blocks[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
        assert!(
            text.contains("alpha\nbeta\ngamma"),
            "expected raw text content, got: {text}"
        );
        assert!(
            !text.contains("1| ") && !text.contains("3| "),
            "line-number prefixes must be dropped, got: {text}"
        );
        assert!(
            !text.trim_start().starts_with('{'),
            "read_file output must be text, not JSON, got: {text}"
        );
    }

    /// `read_file(path, force=true)` on an oversized whole file returns an outline and
    /// zero content lines. That is correct — `force` scopes to a line range in both the
    /// input schema and Iron Law 1, and letting it defeat the size budget would defeat
    /// progressive disclosure. What was wrong is that the parameter was accepted and
    /// dropped in silence, so the caller had no way to learn that the thing they asked
    /// for is not a thing this path does.
    ///
    /// Measured 2026-08-17 at `021c130d` before the fix: `read_file("src/librarian/
    /// classify.rs", force=true)` on a 10,559-byte file returned `showing 0 of 378`
    /// with a hint that never mentioned `force`.
    /// `docs/issues/archive/2026-08-15-read-file-force-ignored-on-full-reads.md`.
    #[test]
    fn outline_hint_says_force_did_not_apply_when_forced() {
        let hint = super::outline_hint("@file_abc", 150, false, true);
        assert!(
            hint.contains("force=true"),
            "a discarded force=true must be named in the hint; got: {hint}"
        );
        assert!(
            hint.contains(r#"read_file(path="@file_abc", start_line=1, end_line=150)"#),
            "the hint must give an executable first request; got: {hint}"
        );
    }

    /// The complement, and it is the half that keeps the fix from becoming noise: a
    /// caller who never passed `force` must not be told anything about it. A note that
    /// fires unconditionally is not a signal, it is boilerplate the reader learns to skip.
    #[test]
    fn outline_hint_stays_silent_about_force_when_not_forced() {
        for is_source in [true, false] {
            let hint = super::outline_hint("@file_abc", 200, is_source, false);
            assert!(
                !hint.contains("force"),
                "unforced read mentions force (is_source={is_source}); got: {hint}"
            );
        }
    }

    /// The runtime note only reaches a caller who already spent the call. The schema is
    /// the surface they read BEFORE spending it, so it has to carry the same scope —
    /// "read the raw line range" describes what `force` does and leaves what it does not
    /// do to inference, which is how it came to be read as a general escape hatch.
    #[test]
    fn force_schema_says_what_a_whole_file_read_does() {
        use crate::tools::core::Tool;
        let schema = ReadFile.input_schema();
        let desc = schema["properties"]["force"]["description"]
            .as_str()
            .expect("force is a declared property with a description");
        assert!(
            desc.contains("whole-file"),
            "the force description must state the whole-file behaviour, not only the \
             line-range one; got: {desc}"
        );
    }

    #[tokio::test]
    async fn read_file_buffer_start_line_alone_defaults_50_line_window() {
        // I-6: start_line alone should default end_line to start+49 (50-line window),
        // not be silently ignored (buffer) or rejected (real file).
        let lines: Vec<String> = (1..=200).map(|i| format!("line {i}")).collect();
        let content = lines.join("\n");
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", content);

        let tool = ReadFile;
        let result = tool
            .call(json!({ "path": buf_id, "start_line": 100 }), &ctx)
            .await
            .unwrap();

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("line 100") && body.contains("line 149"),
            "start_line alone should yield a 50-line window 100..=149, got: {body:?}"
        );
        assert!(
            !body.contains("line 150"),
            "window should stop at start+49 (line 149), got: {body:?}"
        );
        assert!(
            !body.contains("line 99"),
            "window should start at start_line (line 100), got: {body:?}"
        );
    }

    /// Bug 2026-08-25-run-command-nested-buffer-recursion: an oversized
    /// mid-range slice reported `shown_lines` in the ORIGINAL buffer's frame
    /// but emitted `next` in the freshly-minted `@file_*` slice's own 1-based
    /// frame. The two differ by `start - 1`, so following `next` re-read
    /// already-seen lines and minted yet another handle every time — the
    /// "chain that never converges" in the report.
    ///
    /// The contract is pinned by `format_read_file_auto_chunked_mid_file`:
    /// `next.start_line == shown_lines[1] + 1`, both in one frame.
    #[tokio::test]
    async fn read_file_buffer_oversized_slice_next_continues_from_shown_lines() {
        let lines: Vec<String> = (1..=40)
            .map(|i| format!("line {i:04} {}", "x".repeat(900)))
            .collect();
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", lines.join("\n"));

        let result = ReadFile
            .call(
                json!({ "path": &buf_id, "start_line": 13, "end_line": 24 }),
                &ctx,
            )
            .await
            .unwrap();

        let shown = result["shown_lines"]
            .as_array()
            .unwrap_or_else(|| panic!("oversized slice must paginate, got: {result}"));
        assert_eq!(
            shown[0].as_u64().unwrap(),
            13,
            "shown_lines must start at the requested line, got: {result}"
        );
        let shown_end = shown[1].as_u64().unwrap();
        let next = result["next"]
            .as_str()
            .unwrap_or_else(|| panic!("an incomplete read must offer next, got: {result}"));
        assert!(
            next.contains(&format!("start_line={}", shown_end + 1)),
            "next must resume at shown_lines[1] + 1 = {}, got: {next}",
            shown_end + 1
        );
        assert!(
            next.contains(&buf_id),
            "next must address the original buffer {buf_id}, not a fresh handle: {next}"
        );
        assert_eq!(
            result["total_lines"].as_u64().unwrap(),
            40,
            "total_lines must be the buffer's total, so shown_lines reads against it: {result}"
        );
    }

    /// The same defect on the real-file path (`read_with_line_range`), which
    /// carries a byte-identical copy of the oversized-slice block.
    #[tokio::test]
    async fn read_file_oversized_range_next_continues_from_shown_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.txt");
        let lines: Vec<String> = (1..=40)
            .map(|i| format!("line {i:04} {}", "x".repeat(900)))
            .collect();
        std::fs::write(&path, lines.join("\n")).unwrap();
        let ctx = test_ctx().await;

        let result = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "start_line": 13, "end_line": 24 }),
                &ctx,
            )
            .await
            .unwrap();

        let shown = result["shown_lines"]
            .as_array()
            .unwrap_or_else(|| panic!("oversized range must paginate, got: {result}"));
        assert_eq!(
            shown[0].as_u64().unwrap(),
            13,
            "shown_lines must start at the requested line, got: {result}"
        );
        let shown_end = shown[1].as_u64().unwrap();
        let next = result["next"]
            .as_str()
            .unwrap_or_else(|| panic!("an incomplete read must offer next, got: {result}"));
        assert!(
            next.contains(&format!("start_line={}", shown_end + 1)),
            "next must resume at shown_lines[1] + 1 = {}, got: {next}",
            shown_end + 1
        );
        assert_eq!(
            result["total_lines"].as_u64().unwrap(),
            40,
            "total_lines must be the file's total, so shown_lines reads against it: {result}"
        );
    }
    // ---- the whole-file summary must fit the inline budget and carry ONE handle ----
    //
    // `read_full_file` summarises a file over the inline limit and attaches the buffer handle
    // (`file_id`). The summaries were bounded by COUNT (all symbols; 20+10 lines; 30 lines;
    // 30 sections), and a count has no size, so a 1,500-function file or a file of a few very
    // wide lines made the JSON exceed the inline limit. `call_content` then buffered it a
    // second time under `@tool_*`, leaving the caller two handles for one read and a
    // `json_path="$.field"` hint that reaches nothing. Measured 2026-10-05: `read_file` on a
    // 6,206-line source file returned `@tool_0bce7715` (20,636 B) beside `@file_0bce76f9`.

    /// Every distinct buffer handle named in `text`, so "one handle" is counted, not assumed.
    fn handles_in(text: &str) -> std::collections::BTreeSet<String> {
        text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '@' || c == '_'))
            .filter(|t| {
                ["@file_", "@tool_", "@cmd_", "@bg_"]
                    .iter()
                    .any(|p| t.starts_with(p))
            })
            .map(str::to_owned)
            .collect()
    }

    /// The primary block of `call_content` for `path`, as text.
    async fn read_text(path: &std::path::Path) -> String {
        let ctx = test_ctx().await;
        let content = ReadFile
            .call_content(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();
        content[0]
            .as_text()
            .map(|t| t.text.clone())
            .unwrap_or_default()
    }

    #[tokio::test]
    async fn a_source_file_with_many_symbols_is_summarised_inline_with_one_handle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.rs");
        let src: String = (1..=1500).map(|i| format!("fn f{i:04}() {{}}\n")).collect();
        std::fs::write(&path, &src).unwrap();
        assert!(
            src.len() > 20_000,
            "fixture must be far over the inline limit"
        );

        let text = read_text(&path).await;

        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.400}"
        );
        assert!(
            !text.contains("buffered_bytes"),
            "the `@tool_*` envelope's field leaked: {text:.400}"
        );
        let handles = handles_in(&text);
        assert_eq!(handles.len(), 1, "one read, one handle; got {handles:?}");
        assert!(handles.iter().next().unwrap().starts_with("@file_"));
        assert!(text.contains("f0001"), "the FIRST symbol must survive");
        assert!(text.contains("f1500"), "the LAST symbol must survive");
        assert!(
            text.contains("entries omitted"),
            "a cut must say so, and say how much: {text:.600}"
        );
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} bytes is over the inline limit",
            text.len()
        );
    }

    #[tokio::test]
    async fn a_source_file_summary_within_the_budget_is_not_cut() {
        // Over the inline limit as TEXT (40 functions of ~330 B), but the symbol list is a
        // few KB: nothing to cut, so nothing may be, and no marker may claim otherwise.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fits.rs");
        let src: String = (1..=40)
            .map(|i| format!("fn g{i:02}() {{ let _ = \"{}\"; }}\n", "p".repeat(300)))
            .collect();
        std::fs::write(&path, &src).unwrap();
        assert!(crate::tools::exceeds_inline_limit(&src));
        let ctx = test_ctx().await;

        let result = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        assert_eq!(
            result["symbols"],
            crate::tools::file_summary::summarize_source(path.to_str().unwrap(), &src)["symbols"],
            "a summary that fits must be returned exactly as the summarizer built it"
        );
        assert!(result.get("symbols_truncated").is_none(), "{result}");
        let hint = result["overflow"]["hint"].as_str().unwrap_or("");
        assert!(!hint.contains("entries omitted"), "{hint}");
    }
    /// CONTROL AT THE EDGE of the contract: a file whose summary USED TO FIT must come back
    /// exactly as it did before any bound existed. The golden is what `fac7abce` (before
    /// `bound_summary`) returned for this fixture, captured by running that commit's code, with
    /// the buffer handle replaced by `@file_X` and the range hint updated to the concrete bounds.
    /// The 17,200 B source file has an 8,938 B summary that fits the 10,003 B inline limit. A bound sized for
    /// the worst case (6,000 B) cut it and added `<key>_truncated`, `total_<key>`,
    /// `<key>_omitted`, a note in the hint and a gap line: a contract change for ordinary files.
    #[tokio::test]
    async fn a_summary_that_fits_is_returned_exactly_as_before_any_bound_existed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fits.rs");
        let src: String = (1..=200)
            .map(|i| format!("fn f{i:03}() {{ let _ = \"{}\"; }}\n", "p".repeat(60)))
            .collect();
        std::fs::write(&path, &src).unwrap();
        let ctx = test_ctx().await;

        let result = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        let id = result["file_id"].as_str().unwrap().to_string();
        let got: Value = serde_json::from_str(
            &serde_json::to_string(&result)
                .unwrap()
                .replace(&id, "@file_X"),
        )
        .unwrap();
        let golden: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/golden/read_file_summary_fits.json"
        ))
        .unwrap();
        assert_eq!(got, golden, "a summary that fit changed shape or content");
        // The size this fixture sits at is the point: over the old 6,000 B budget, under the limit.
        assert!(
            (6_100..9_000).contains(&got["symbols"].to_string().len()),
            "the fixture drifted off the edge: {} B",
            got["symbols"].to_string().len()
        );
        assert!(
            !crate::tools::exceeds_inline_limit(&result.to_string()),
            "{} B",
            result.to_string().len()
        );
    }

    #[tokio::test]
    async fn the_cut_symbol_list_shows_its_gap_between_the_two_halves() {
        // The gap line must sit WHERE the entries are missing, with the neighbours' line
        // numbers either side: a gap line at the wrong index tells the reader the wrong
        // thing about which lines the omitted symbols cover.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gap.rs");
        let src: String = (1..=1500).map(|i| format!("fn f{i:04}() {{}}\n")).collect();
        std::fs::write(&path, &src).unwrap();
        let ctx = test_ctx().await;
        let result = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        let gap = &result["symbols_omitted"];
        let after = gap["after"].as_u64().unwrap() as usize;
        let from = gap["from_line"].as_u64().unwrap();
        let to = gap["to_line"].as_u64().unwrap();
        assert_eq!(
            from as usize,
            after + 1,
            "each `fn` is on its own line: {gap}"
        );
        assert_eq!(to + 1, result["symbols"][after]["line"].as_u64().unwrap());

        let rendered = format_read_file(&result);
        let lines: Vec<&str> = rendered.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.contains("symbols omitted"))
            .unwrap_or_else(|| panic!("no gap line in: {rendered:.600}"));
        assert!(
            lines[at].contains(&format!("(L{from}-L{to})")),
            "{}",
            lines[at]
        );
        assert!(
            lines[at - 1].ends_with(&format!("L{}", from - 1)),
            "the entry before the gap must be the last kept head symbol: {}",
            lines[at - 1]
        );
        assert!(
            lines[at + 1].ends_with(&format!("L{}", to + 1)),
            "the entry after the gap must be the first kept tail symbol: {}",
            lines[at + 1]
        );
    }

    #[tokio::test]
    async fn a_file_of_few_very_wide_lines_is_summarised_inline_with_one_handle() {
        // Twelve lines of 6 KB: far under any line budget, so only a byte bound can refuse it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.txt");
        let body: String = (b'a'..=b'l')
            .map(|c| format!("{}\n", (c as char).to_string().repeat(6_000)))
            .collect();
        std::fs::write(&path, &body).unwrap();

        let text = read_text(&path).await;

        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.300}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
        assert!(
            text.contains("bytes shown"),
            "a cut must say so: {text:.300}"
        );
        assert!(text.contains("aaaa"), "the head of the file must survive");
        assert!(text.contains("llll"), "the tail of the file must survive");
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} B",
            text.len()
        );
    }

    #[tokio::test]
    async fn one_enormous_json_line_is_summarised_inline_with_one_handle() {
        // The invalid-JSON fallback path: a single 80 KB line that does not parse falls back
        // to the generic head/tail summary, which is one line wide.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("broken.json");
        let body = format!("{{\"items\": [{}", "{\"k\": \"v\"}, ".repeat(6_500));
        std::fs::write(&path, &body).unwrap();
        assert!(body.len() > 70_000);

        // The renderer prints no content for type `json` (only a schema), so the bound is
        // asserted on the VALUE it was applied to, where `head` and `tail` both live.
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();
        for field in ["head", "tail"] {
            let s = value[field]
                .as_str()
                .unwrap_or_else(|| panic!("`{field}` missing from {value:.300}"));
            assert!(
                s.contains("bytes shown"),
                "`{field}` was not cut: {} B",
                s.len()
            );
        }
        assert!(
            !crate::tools::exceeds_inline_limit(&value.to_string()),
            "the summary is {} B and would be buffered a second time",
            value.to_string().len()
        );

        // And through the real entry point: inline, one handle.
        let text = read_text(&path).await;
        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.300}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
    }

    #[tokio::test]
    async fn a_wide_config_preview_is_summarised_inline_with_one_handle() {
        // `summarize_config` takes the first 30 LINES; here each is 700 B.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.ini");
        let body: String = (0..40)
            .map(|i| format!("key{i:02}={}\n", "v".repeat(700)))
            .collect();
        std::fs::write(&path, &body).unwrap();

        let text = read_text(&path).await;

        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.300}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
        assert!(text.contains("bytes shown"), "{text:.300}");
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} B",
            text.len()
        );
    }

    #[tokio::test]
    async fn wide_yaml_keys_are_bounded_by_bytes_not_by_the_thirty_entry_count() {
        // 30 top-level keys of 600 B each: the entry COUNT (30) is within its cap, the BYTES
        // (~20 KB of `sections`) are not.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.yaml");
        let body: String = (0..30)
            .map(|i| format!("{}{i:02}: 1\n", "k".repeat(600)))
            .collect();
        std::fs::write(&path, &body).unwrap();

        let text = read_text(&path).await;

        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.300}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
        assert!(text.contains("entries omitted"), "{text:.300}");
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} B",
            text.len()
        );
    }
    #[tokio::test]
    async fn a_json_object_with_wide_keys_is_summarised_inline_with_one_handle() {
        // A VALID object of 30 keys, each 600 B wide: `summarize_json` lists them under
        // `schema.keys`, one level down from where a top-level-only bound would look.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wide.json");
        let body = format!(
            "{{{}}}",
            (0..30)
                .map(|i| format!("\"{}{i:02}\": {i}", "k".repeat(600)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        std::fs::write(&path, &body).unwrap();
        assert!(crate::tools::exceeds_inline_limit(&body));

        let text = read_text(&path).await;

        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.300}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
        assert!(text.contains("entries omitted"), "{text:.300}");
        assert!(
            text.contains("keys omitted"),
            "the gap must be shown where it falls: {text:.600}"
        );
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} B",
            text.len()
        );
    }
    // ---- one reach test per renderer site that prints a gap ----
    //
    // `format_read_file_summary` has a separate loop per summary type, each calling
    // `omitted_gap` for its own array key. A site with no test is a site whose gap line can
    // vanish while every other assertion (the hint's `entries omitted`) stays green.

    #[tokio::test]
    async fn a_wide_yaml_shows_its_gap_line_between_the_kept_sections() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gap.yaml");
        let body: String = (0..30)
            .map(|i| format!("{}{i:02}: 1\n", "k".repeat(600)))
            .collect();
        std::fs::write(&path, &body).unwrap();
        let text = read_text(&path).await;
        assert!(text.contains("sections omitted"), "{text:.600}");
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
    }
    #[tokio::test]
    async fn a_single_enormous_yaml_key_is_bounded_too() {
        // ONE top-level key of 20 KB: the `sections` array has a single entry, so a bound that
        // only looks at arrays of two or more lets the whole thing through to a second handle.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.yaml");
        std::fs::write(&path, format!("{}: 1\n", "k".repeat(20_000))).unwrap();

        let text = read_text(&path).await;

        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.300}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
        assert!(text.contains("entries omitted"), "{text:.300}");
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} B",
            text.len()
        );
    }
    // ---- read_markdown: the three responses the first sweep probed and left ----

    /// Quote-heavy body, so escaping inflates it: every `"` serializes to two bytes.
    fn quoted_body(lines: usize, width: usize) -> String {
        (0..lines)
            .map(|_| format!("{}\n", "\"".repeat(width)))
            .collect()
    }

    #[tokio::test]
    async fn a_tier_two_markdown_that_serializes_over_the_limit_gets_a_handle_not_a_tool_buffer() {
        // 30 headings (under HEADINGS_HARD_CAP), 180 lines (over LINE_SOFT_CAP: tier 2), 7.8 KB
        // RAW, under the limit. Serialized with its heading map and with every quote doubled it
        // is far over, and the response used to be buffered under a bare `@tool_*`.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tier2.md");
        let body: String = (1..=30)
            .map(|i| format!("## Section {i:02}\n{}\n", quoted_body(4, 60)))
            .collect();
        assert!(
            body.len() < 10_003 && body.lines().count() > 150,
            "{}",
            body.len()
        );
        std::fs::write(&path, &body).unwrap();
        let ctx = test_ctx().await;

        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();
        assert!(value["file_id"].is_string(), "no handle: {value:.300}");
        assert!(
            value.get("content").is_none(),
            "the body must not ride along"
        );

        let text = assert_inline_with_one_handle(&path, "tier 2 markdown").await;
        assert!(text.contains("Section 01"), "the heading map must be there");
    }

    #[tokio::test]
    async fn a_tier_one_markdown_that_serializes_over_the_limit_gets_a_handle_too() {
        // 20 headings, 80 lines: tier 1. 6.3 KB raw, doubled quotes push it over once serialized.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tier1.md");
        let body: String = (1..=20)
            .map(|i| format!("## S{i:02}\n{}\n", quoted_body(2, 150)))
            .collect();
        assert!(
            body.len() < 10_003 && body.lines().count() < 150,
            "{}",
            body.len()
        );
        std::fs::write(&path, &body).unwrap();
        assert_inline_with_one_handle(&path, "tier 1 markdown").await;
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();
        assert!(value["file_id"].is_string() && value.get("content").is_none());
    }

    #[tokio::test]
    async fn a_markdown_that_serializes_within_the_limit_still_returns_its_body_inline() {
        // The control: plain text, 8 KB, 30 headings: tier 2 as always, body inline, no handle.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plain.md");
        let body: String = (1..=30)
            .map(|i| {
                format!(
                    "## Section {i:02}\n{}\n\n\n\n\n\n",
                    "plain words here".repeat(10)
                )
            })
            .collect();
        assert!(!crate::tools::exceeds_inline_limit(&body));
        std::fs::write(&path, &body).unwrap();
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();
        assert_eq!(value["content"].as_str().unwrap(), body);
        assert!(value.get("file_id").is_none(), "{value:.200}");
    }

    /// `## Big` with `n` `###` sub-headings, each carrying `body` bytes of text.
    fn big_section_file(n: usize, body: usize) -> String {
        let mut s = String::from("## Big\n");
        for i in 1..=n {
            s.push_str(&format!(
                "### Sub {i:03} {}\n{}\n\n",
                "s".repeat(60),
                "b".repeat(body)
            ));
        }
        s
    }

    fn error_body_len(rec: &crate::error::RecoverableError) -> usize {
        rec.message.len()
            + rec.hint().unwrap_or_default().len()
            + serde_json::to_string(&rec.extra).unwrap().len()
    }

    #[tokio::test]
    async fn the_oversized_section_error_bounds_its_section_map_and_keeps_the_route() {
        // 300 sub-headings: the error's `extra` was 26,629 B, put inline by the server, because
        // an `Err` never reaches `call_content`'s buffering.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bigsec.md");
        std::fs::write(&path, big_section_file(300, 20)).unwrap();
        let ctx = test_ctx().await;

        let err = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "heading": "## Big" }),
                &ctx,
            )
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("an oversized section is a RecoverableError");

        assert!(
            error_body_len(rec) <= crate::tools::INLINE_BYTE_BUDGET,
            "the error body is {} B",
            error_body_len(rec)
        );
        let map = rec.extra["section_map"].as_array().unwrap();
        assert!(map.len() < 300 && map.len() > 20, "{} kept", map.len());
        assert!(map[0]["h"].as_str().unwrap().contains("Sub 001"));
        assert!(map.last().unwrap()["h"]
            .as_str()
            .unwrap()
            .contains("Sub 300"));
        assert_eq!(rec.extra["section_map_truncated"], true);
        assert_eq!(rec.extra["total_section_map"], 300);
        let file_id = rec.extra["file_id"].as_str().unwrap().to_string();
        // The route `next_actions` names must still be in the kept map.
        let first_action = rec.extra["next_actions"][0].as_str().unwrap();
        assert!(first_action.contains("Sub 001") && first_action.contains(&file_id));

        // And the cut note's own route works: follow its line range on the section's handle.
        let hint = rec.hint().unwrap();
        assert!(hint.contains("entries omitted"), "{hint}");
        let after = rec.extra["section_map_omitted"]["after"].as_u64().unwrap();
        let (from, to) = (
            rec.extra["section_map_omitted"]["from_line"]
                .as_u64()
                .unwrap(),
            rec.extra["section_map_omitted"]["to_line"]
                .as_u64()
                .unwrap(),
        );
        assert!(
            hint.contains(&format!("start_line={from}, end_line={to}")),
            "{hint}"
        );
        let followed = ReadFile
            .call(
                json!({ "path": file_id, "start_line": from, "end_line": from + 2 }),
                &ctx,
            )
            .await
            .unwrap();
        let content = followed["content"].as_str().unwrap();
        assert!(
            content.starts_with(&format!("### Sub {:03}", after + 1)),
            "line {from} of the section buffer is not the first omitted sub-heading: {content:.80}"
        );
        assert!(to > from);
    }

    #[tokio::test]
    async fn the_oversized_section_error_clips_the_sections_own_huge_heading() {
        // The section's OWN heading is 12 KB: it is echoed in the message and the breadcrumb.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hugeown.md");
        let mut body = format!("## {}\n", "o".repeat(12_000));
        for i in 1..=40 {
            body.push_str(&format!("### Sub {i:03}\n{}\n\n", "b".repeat(300)));
        }
        std::fs::write(&path, &body).unwrap();
        let ctx = test_ctx().await;

        let err = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "heading": format!("## {}", "o".repeat(40)) }),
                &ctx,
            )
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("an oversized section is a RecoverableError");

        assert!(
            error_body_len(rec) <= crate::tools::INLINE_BYTE_BUDGET,
            "the error body is {} B",
            error_body_len(rec)
        );
        assert!(
            rec.message.len() < 400,
            "the message echoes {} B",
            rec.message.len()
        );
        let crumb = rec.extra["breadcrumb"][0].as_str().unwrap();
        assert!(
            crumb.len() <= 200 && crumb.starts_with("## ooo"),
            "{} B",
            crumb.len()
        );
    }

    #[tokio::test]
    async fn the_oversized_section_error_keeps_a_map_that_fits_whole() {
        // 40 sub-headings of 300 B: the section is over the inline limit (14.8 KB) but its map
        // (~3.6 KB) fits, so nothing in the error changes shape.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("smallmap.md");
        std::fs::write(&path, big_section_file(40, 300)).unwrap();
        let ctx = test_ctx().await;
        let err = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "heading": "## Big" }),
                &ctx,
            )
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .unwrap();
        assert_eq!(rec.extra["section_map"].as_array().unwrap().len(), 40);
        assert!(rec.extra.get("section_map_truncated").is_none());
        assert!(!rec.hint().unwrap().contains("omitted"));
    }
    #[tokio::test]
    async fn the_oversized_section_error_clips_a_huge_sub_heading_and_keeps_its_route() {
        // A 12 KB FIRST sub-heading: `next_actions` echoes it and `section_map` lists it, so the
        // error body was 12,700 B with the map dropped to `summary_omitted`, contradicting the
        // claim that the first sub-heading is always kept. The echoed text is clipped to a
        // prefix with its true length beside it, and a prefix still resolves the heading.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("hugesub.md");
        let mut body = format!("## Big\n### {}\nfirst body\n\n", "s".repeat(12_000));
        for i in 2..=40 {
            body.push_str(&format!("### Sub {i:03}\n{}\n\n", "b".repeat(300)));
        }
        std::fs::write(&path, &body).unwrap();
        let ctx = test_ctx().await;

        let err = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "heading": "## Big" }),
                &ctx,
            )
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("an oversized section is a RecoverableError");

        assert!(
            error_body_len(rec) <= crate::tools::INLINE_BYTE_BUDGET,
            "the error body is {} B",
            error_body_len(rec)
        );
        assert!(
            rec.extra.get("summary_omitted").is_none(),
            "{:?}",
            rec.extra
        );
        let map = rec.extra["section_map"].as_array().unwrap();
        assert!(map.len() > 30, "the map was gutted: {} entries", map.len());
        let first = &map[0];
        assert!(first["h"].as_str().unwrap().starts_with("### sss"));
        assert!(
            first["h"].as_str().unwrap().len() <= 200,
            "the heading was not clipped"
        );
        assert!(first["h_bytes"].as_u64().unwrap() > 12_000, "{first}");
        assert!(
            map[1].get("h_bytes").is_none(),
            "a short heading must not be marked clipped"
        );

        // The route in `next_actions` still works: a PREFIX of the heading resolves it.
        let action = rec.extra["next_actions"][0].as_str().unwrap();
        assert!(action.len() < 400, "next_actions[0] is {} B", action.len());
        let file_id = rec.extra["file_id"].as_str().unwrap();
        let quoted = action
            .split("heading=")
            .nth(1)
            .unwrap()
            .trim_end_matches(')');
        let heading: String = serde_json::from_str(quoted).unwrap();
        // The prefix resolves the 12 KB sub-heading. That section is ITSELF over the inline
        // limit (its heading alone is 12 KB), so the answer is its own oversized-section error,
        // naming exactly the two lines it spans: the heading and its one body line.
        let followed = ReadFile
            .call(json!({ "path": file_id, "heading": heading }), &ctx)
            .await
            .unwrap_err();
        let rec2 = followed
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("the resolved section is oversized");
        assert!(
            rec2.message.contains("spans 2 lines"),
            "the clipped heading did not resolve its section: {}",
            rec2.message
        );
        assert!(
            error_body_len(rec2) <= crate::tools::INLINE_BYTE_BUDGET,
            "the follow-up error body is {} B",
            error_body_len(rec2)
        );
    }

    fn two_sections(width: usize) -> String {
        format!(
            "## M1\n{}\n\n## M2\n{}\n",
            "lorem ipsum dolor sit amet ".repeat(width / 27),
            "consectetur adipiscing elit ".repeat(width / 28)
        )
    }

    #[tokio::test]
    async fn a_multi_heading_read_drops_the_duplicate_sections_when_it_would_not_fit() {
        // Two sections of ~4.5 KB: `content` is the two joined (9.2 KB, fits), `sections` repeats
        // the same text (serialized 18.9 KB together, one `@tool_*`).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi.md");
        std::fs::write(&path, two_sections(4_500)).unwrap();
        let ctx = test_ctx().await;
        let input = json!({ "path": path.to_str().unwrap(), "headings": ["## M1", "## M2"] });

        let value = ReadFile.call(input.clone(), &ctx).await.unwrap();

        let content = value["content"].as_str().unwrap();
        assert!(content.contains("lorem") && content.contains("consectetur"));
        assert!(value.get("sections").is_none(), "the duplicate stayed");
        assert_eq!(value["sections_omitted"], true);
        assert!(value["hint"]
            .as_str()
            .unwrap()
            .contains("`sections` omitted"));
        assert!(!crate::tools::exceeds_inline_limit(&value.to_string()));
        let text = ReadFile
            .call_content(input, &ctx)
            .await
            .unwrap()
            .remove(0)
            .as_text()
            .map(|t| t.text.clone())
            .unwrap();
        assert!(!text.contains("@tool_"), "{text:.200}");
    }

    #[tokio::test]
    async fn a_multi_heading_read_that_fits_keeps_its_per_section_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi-small.md");
        std::fs::write(&path, two_sections(1_000)).unwrap();
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "headings": ["## M1", "## M2"] }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(value["sections"].as_array().unwrap().len(), 2);
        assert!(value.get("sections_omitted").is_none());
    }
    #[tokio::test]
    async fn a_single_enormous_json_key_is_bounded_too() {
        // ONE top-level key of 20 KB in a VALID object: `schema.keys` has a single entry, one
        // level down, so a nested collector that only takes arrays of two or more lets it through.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.json");
        std::fs::write(&path, format!("{{\"{}\": 1}}", "k".repeat(20_000))).unwrap();

        let text = assert_inline_with_one_handle(&path, "one huge JSON key").await;
        assert!(text.contains("entries omitted"), "{text:.300}");
    }
    #[tokio::test]
    async fn a_generic_file_with_one_wide_head_keeps_the_head_close_to_the_budget() {
        // 20 lines of 600 B then 10 short ones: `head` (12 KB) is the only wide string, `tail`
        // (~400 B) is part of the fixed cost. The best share for `head` is ~8 KB, over HALF of
        // it (6 KB), so a search capped at half returns a ~5 KB envelope for a file that could carry 9.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("headwide.txt");
        let mut body: String = (0..20)
            .map(|i| format!("{i:02}{}\n", "x".repeat(598)))
            .collect();
        body.extend((0..10).map(|i| format!("short line {i:02} {}\n", "s".repeat(20))));
        std::fs::write(&path, &body).unwrap();
        let ctx = test_ctx().await;

        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        assert!(
            value["head"].as_str().unwrap().contains("bytes shown"),
            "{value:.200}"
        );
        let size = value.to_string().len();
        assert!(
            (8_800..=crate::tools::INLINE_BYTE_BUDGET).contains(&size),
            "{size} B: the head was cut far below the {} B target",
            crate::tools::INLINE_BYTE_BUDGET
        );
    }

    // ---- TOML flat keys: the route the hint names must work ----

    /// `n` flat TOML keys of 600 B each, written in line order `order` (names `kNN`).
    fn wide_flat_toml(order: impl Iterator<Item = usize>) -> String {
        order
            .map(|i| format!("{}{i:02} = 1\n", "k".repeat(600)))
            .collect()
    }

    /// The `(start_line, end_line)` pairs with real numbers in a hint (the generic `N`/`M`
    /// placeholders do not match).
    fn numeric_routes(hint: &str) -> Vec<(u64, u64)> {
        let re = regex::Regex::new(r"start_line=(\d+), end_line=(\d+)").unwrap();
        re.captures_iter(hint)
            .map(|c| (c[1].parse().unwrap(), c[2].parse().unwrap()))
            .collect()
    }

    #[tokio::test]
    async fn a_toml_whose_keys_sort_against_their_line_order_offers_no_false_route() {
        // Written z..a: alphabetical order is the REVERSE of line order. The gap used to come
        // out `from_line: 15, to_line: 4` and the hint offered an impossible range.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("reversed.toml");
        std::fs::write(&path, wide_flat_toml((0..20).rev())).unwrap();
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        let gap = &value["keys_omitted"];
        assert!(
            gap["count"].as_u64().unwrap() > 0,
            "nothing was cut: {value:.200}"
        );
        assert!(
            gap["from_line"].is_null() && gap["to_line"].is_null(),
            "{gap}"
        );
        let hint = value["overflow"]["hint"].as_str().unwrap();
        let routes = numeric_routes(hint);
        assert_eq!(
            routes.as_slice(),
            &[(1, 20)],
            "the whole-file range must be the only concrete route: {hint}"
        );
        assert!(
            hint.contains("keys:") && hint.contains("entries omitted"),
            "{hint}"
        );

        // Follow the whole-file route to get the first page from the handle.
        let file_id = value["file_id"].as_str().unwrap();
        let (start, end) = routes[0];
        let followed = ReadFile
            .call(
                json!({ "path": file_id, "start_line": start, "end_line": end }),
                &ctx,
            )
            .await
            .unwrap();
        assert!(
            followed["content"]
                .as_str()
                .unwrap()
                .starts_with(&"k".repeat(600)),
            "{followed:.200}"
        );
    }

    #[tokio::test]
    async fn a_toml_whose_keys_are_in_line_order_offers_a_route_that_returns_the_gap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ordered.toml");
        std::fs::write(&path, wide_flat_toml(0..20)).unwrap();
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        let after = value["keys_omitted"]["after"].as_u64().unwrap() as usize;
        let hint = value["overflow"]["hint"].as_str().unwrap();
        let routes = numeric_routes(hint);
        let [whole_file, gap] = routes.as_slice() else {
            panic!("expected the whole-file route and the gap route: {hint}");
        };
        assert_eq!(*whole_file, (1, 20), "{hint}");
        let (start, end) = *gap;
        assert!(
            start <= end,
            "an impossible range was offered: {start}-{end}"
        );

        // Follow it: the lines it names are exactly the omitted keys, the first one first.
        let file_id = value["file_id"].as_str().unwrap();
        let followed = ReadFile
            .call(
                json!({ "path": file_id, "start_line": start, "end_line": end }),
                &ctx,
            )
            .await
            .unwrap();
        let content = followed["content"].as_str().unwrap();
        assert!(
            content.starts_with(&format!("{}{after:02}", "k".repeat(600))),
            "line {start} is not the first omitted key (index {after}): {content:.40}"
        );
        assert_eq!(content.lines().count() as u64, end - start + 1);
    }

    #[tokio::test]
    async fn a_multi_heading_read_keeps_its_coverage_and_drops_only_the_duplicate() {
        // A third, unread heading makes `coverage` non-empty. The duplicate `sections` is the
        // first thing to go and it is enough: `coverage` must survive. A drop order of
        // coverage-first, or dropping both once the response is over, would lose it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi-cov.md");
        std::fs::write(&path, format!("{}\n## M3\nshort\n", two_sections(4_500))).unwrap();
        let ctx = test_ctx().await;

        let value = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "headings": ["## M1", "## M2"] }),
                &ctx,
            )
            .await
            .unwrap();

        assert!(value.get("sections").is_none() && value["sections_omitted"] == true);
        assert!(
            value.get("coverage_omitted").is_none(),
            "coverage was dropped too"
        );
        assert_eq!(value["coverage"]["unread"][0], "## M3", "{value:.300}");
    }

    #[tokio::test]
    async fn a_multi_heading_read_whose_content_serializes_over_the_limit_takes_the_error_path() {
        // Two sections of 3,000 quotes: the joined content is ~6 KB RAW, under the limit, but
        // ~12 KB serialized. The oversized test must measure what lands in the response.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi-quotes.md");
        let body = format!(
            "## Q1\n{}\n\n## Q2\n{}\n",
            "\"".repeat(3_000),
            "\"".repeat(3_000)
        );
        std::fs::write(&path, &body).unwrap();
        assert!(body.len() < 10_003);
        let ctx = test_ctx().await;

        let err = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "headings": ["## Q1", "## Q2"] }),
                &ctx,
            )
            .await
            .unwrap_err();
        let rec = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("an over-limit combined read is a RecoverableError");
        assert!(
            rec.message.contains("exceeds inline threshold"),
            "{}",
            rec.message
        );
        assert!(rec.extra["file_id"].is_string());
    }
    // ---- SWEEPS: what is measured must be what is returned ----
    //
    // `read()` adds `"format": "markdown"` AFTER the tier builders measured their response, and
    // the multi-heading read added its hint and `sections_omitted` after it measured. Every key
    // added after the measurement widens a window just below the inline limit: a response the
    // builder judged to fit (<= 10,003 B) came back 10,004-10,136 B and was buffered under a
    // `@tool_*` beside its own handle. Point probes at the edges miss that; a sweep that walks
    // the content size across the whole band, one response kind at a time, cannot.

    // cap-class: NOT_A_CAP — the inline limit the sweeps assert AGAINST; it shapes no result
    const LIMIT: usize = 10_003; // `exceeds_inline_limit`: len / 4 > 2,500

    /// What one sweep saw, for the assertions after it.
    #[derive(Default)]
    struct Sweep {
        points: usize,
        worst: usize,
        /// Largest response that was returned UNCUT and inline (it sits on the edge).
        worst_uncut: usize,
        cut: usize,
        uncut: usize,
    }

    #[tokio::test]
    async fn sweep_tier_three_heading_map_across_the_edge_band() {
        // 100 headings (over HEADINGS_HARD_CAP, so always tier 3); the LAST heading widens by
        // 2 B per point, walking the uncut response from ~9.9 KB to ~10.3 KB.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("map.md");
        let ctx = test_ctx().await;
        let mut sw = Sweep::default();
        for x in (1_300..=1_600).step_by(2) {
            let mut body: String = (1..100)
                .map(|i| format!("## H{i:03} {}\nb\n\n", "w".repeat(60)))
                .collect();
            body.push_str(&format!("## H100 {}\nb\n", "w".repeat(60 + x)));
            std::fs::write(&path, &body).unwrap();

            let value = ReadFile
                .call(json!({ "path": path.to_str().unwrap() }), &ctx)
                .await
                .unwrap();
            let size = value.to_string().len();
            assert!(size <= LIMIT, "x={x}: the returned map is {size} B");
            let text = assert_inline_with_one_handle(&path, &format!("tier-3 map x={x}")).await;
            assert!(text.contains("H001"), "x={x}: the first heading was lost");
            sw.points += 1;
            sw.worst = sw.worst.max(size);
            if value.get("headings_truncated").is_some() {
                sw.cut += 1;
            } else {
                sw.uncut += 1;
                sw.worst_uncut = sw.worst_uncut.max(size);
            }
        }
        eprintln!(
            "SWEEP tier3: {} points, worst {} B, worst uncut {} B, cut {}, uncut {}",
            sw.points, sw.worst, sw.worst_uncut, sw.cut, sw.uncut
        );
        assert!(
            sw.cut > 0 && sw.uncut > 0,
            "the sweep never crossed the edge"
        );
        assert!(
            sw.worst_uncut >= 9_985,
            "the sweep stopped short of the band: {}",
            sw.worst_uncut
        );
    }

    #[tokio::test]
    async fn sweep_tier_one_and_two_fall_through_across_the_edge_band() {
        // 30 headings, tier 1/2 (raw body under the limit); the last section widens by 2 B per
        // point so the serialized response (body + heading map + hint + format) crosses the limit.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inline.md");
        let ctx = test_ctx().await;
        let mut sw = Sweep::default();
        for x in (1_000..=1_500).step_by(2) {
            let mut body: String = (1..30)
                .map(|i| format!("## S{i:02}\n{}\n\n", "p".repeat(250)))
                .collect();
            body.push_str(&format!("## S30\n{}\n", "p".repeat(250 + x)));
            assert!(
                body.len() <= LIMIT,
                "x={x}: the raw body must stay under the limit"
            );
            std::fs::write(&path, &body).unwrap();

            let value = ReadFile
                .call(json!({ "path": path.to_str().unwrap() }), &ctx)
                .await
                .unwrap();
            let size = value.to_string().len();
            assert!(size <= LIMIT, "x={x}: the returned response is {size} B");
            let text = read_text(&path).await;
            assert!(
                !text.contains("@tool_"),
                "x={x}: parked under @tool_: {text:.120}"
            );
            assert!(handles_in(&text).len() <= 1, "x={x}: {text:.120}");
            sw.points += 1;
            sw.worst = sw.worst.max(size);
            if value.get("content").is_some() {
                sw.uncut += 1;
                sw.worst_uncut = sw.worst_uncut.max(size);
            } else {
                assert!(
                    value["file_id"].is_string(),
                    "x={x}: fell through without a handle"
                );
                sw.cut += 1;
            }
        }
        eprintln!(
            "SWEEP tier1/2: {} points, worst {} B, worst inline {} B, inline {}, fell through {}",
            sw.points, sw.worst, sw.worst_uncut, sw.uncut, sw.cut
        );
        assert!(
            sw.cut > 0 && sw.uncut > 0,
            "the sweep never crossed the edge"
        );
        assert!(
            sw.worst_uncut >= 9_985,
            "the sweep stopped short of the band: {}",
            sw.worst_uncut
        );
    }

    #[tokio::test]
    async fn sweep_multi_heading_read_across_the_edge_band() {
        // Two sections of width n: `content` is ~2n. It fits alone from ~9.5 KB to 10,003 B, where
        // the response (content + hint + `sections_omitted` + format) is what must fit, or the read
        // must take the error path. At no point may the result be parked under `@tool_*`.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi.md");
        let ctx = test_ctx().await;
        let mut sw = Sweep::default();
        for n in 4_800..=5_000 {
            std::fs::write(&path, two_sections_exact(n)).unwrap();
            let input = json!({ "path": path.to_str().unwrap(), "headings": ["## M1", "## M2"] });

            let text = match ReadFile.call_content(input.clone(), &ctx).await {
                Ok(mut content) => content.remove(0).as_text().map(|t| t.text.clone()).unwrap(),
                // The error path (content alone does not fit) surfaces as an `Err`.
                Err(e) => e.to_string(),
            };
            assert!(
                !text.contains("@tool_"),
                "n={n}: parked under @tool_: {text:.120}"
            );
            assert!(handles_in(&text).len() <= 1, "n={n}: {text:.120}");
            sw.points += 1;
            match ReadFile.call(input, &ctx).await {
                Ok(value) => {
                    let size = value.to_string().len();
                    assert!(size <= LIMIT, "n={n}: the returned response is {size} B");
                    sw.worst = sw.worst.max(size);
                    sw.worst_uncut = sw.worst_uncut.max(size);
                    sw.uncut += 1;
                }
                Err(e) => {
                    let rec = e.downcast_ref::<crate::error::RecoverableError>().unwrap();
                    assert!(rec.extra["file_id"].is_string(), "n={n}");
                    sw.cut += 1;
                }
            }
        }
        eprintln!(
            "SWEEP multi: {} points, worst ok {} B, ok {}, error path {}",
            sw.points, sw.worst, sw.uncut, sw.cut
        );
        assert!(
            sw.cut > 0 && sw.uncut > 0,
            "the sweep never crossed the edge"
        );
        // The decision to take the error path is deliberately CONSERVATIVE by the 24 B of
        // `"coverage_omitted":true,` it always counts (coverage's presence is only known after
        // it is marked), so the largest inline response sits up to 24 B under the limit.
        assert!(
            sw.worst >= 9_975,
            "the sweep stopped short of the band: {}",
            sw.worst
        );
    }
    #[tokio::test]
    async fn sweep_tier_two_fall_through_across_the_edge_band() {
        // The same sweep, for TIER 2: 210 lines (over LINE_SOFT_CAP), 30 headings. The earlier
        // sweep has ~90 lines and only ever builds tier 1, so a tier-2 candidate built without
        // `format` slipped past it.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("inline2.md");
        let ctx = test_ctx().await;
        let mut sw = Sweep::default();
        for x in (2_300..=2_900).step_by(2) {
            let section = |i: usize, last: usize| {
                format!("## S{i:02}\n{}{}\n\n", "p".repeat(40) + "\n", {
                    let mut lines = "q".repeat(40) + "\n";
                    lines = lines.repeat(3);
                    lines + &"r".repeat(40 + last)
                })
            };
            let mut body: String = (1..30).map(|i| section(i, 0)).collect();
            body.push_str(&section(30, x));
            assert!(body.lines().count() > 150, "{}", body.lines().count());
            assert!(
                body.len() <= LIMIT,
                "x={x}: the raw body must stay under the limit"
            );
            std::fs::write(&path, &body).unwrap();

            let value = ReadFile
                .call(json!({ "path": path.to_str().unwrap() }), &ctx)
                .await
                .unwrap();
            let size = value.to_string().len();
            assert!(size <= LIMIT, "x={x}: the returned response is {size} B");
            let text = read_text(&path).await;
            assert!(
                !text.contains("@tool_"),
                "x={x}: parked under @tool_: {text:.120}"
            );
            assert!(handles_in(&text).len() <= 1, "x={x}: {text:.120}");
            sw.points += 1;
            sw.worst = sw.worst.max(size);
            if value.get("content").is_some() {
                assert!(
                    value["lines"].as_u64().unwrap() > 150,
                    "this must be tier 2"
                );
                sw.uncut += 1;
                sw.worst_uncut = sw.worst_uncut.max(size);
            } else {
                sw.cut += 1;
            }
        }
        eprintln!(
            "SWEEP tier2: {} points, worst {} B, worst inline {} B, inline {}, fell through {}",
            sw.points, sw.worst, sw.worst_uncut, sw.uncut, sw.cut
        );
        assert!(
            sw.cut > 0 && sw.uncut > 0,
            "the sweep never crossed the edge"
        );
        assert!(
            sw.worst_uncut >= 9_985,
            "the sweep stopped short of the band: {}",
            sw.worst_uncut
        );
    }

    #[tokio::test]
    async fn sweep_multi_heading_read_with_coverage_across_the_edge_band() {
        // A third, unread heading keeps `coverage` in the response. The candidate that drops only
        // `sections` then carries `coverage` too, and its fit is decided by what it MEASURES: a
        // candidate built without `format` was accepted up to 21 B too large (the no-coverage
        // sweep cannot see this: the 24 B it always reserves for `coverage_omitted` absorbs it).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi-cov.md");
        let ctx = test_ctx().await;
        let mut sw = Sweep::default();
        for n in 4_700..=4_950 {
            std::fs::write(&path, format!("{}\n## M3\nshort\n", two_sections_exact(n))).unwrap();
            let input = json!({ "path": path.to_str().unwrap(), "headings": ["## M1", "## M2"] });
            match ReadFile.call(input, &ctx).await {
                Ok(value) => {
                    let size = value.to_string().len();
                    assert!(size <= LIMIT, "n={n}: the returned response is {size} B");
                    sw.worst = sw.worst.max(size);
                    sw.uncut += 1;
                    if value.get("coverage").is_some() {
                        sw.worst_uncut = sw.worst_uncut.max(size);
                    }
                }
                Err(_) => sw.cut += 1,
            }
            sw.points += 1;
        }
        eprintln!(
            "SWEEP multi+coverage: {} points, worst ok {} B, worst with coverage kept {} B, ok {}, error path {}",
            sw.points, sw.worst, sw.worst_uncut, sw.uncut, sw.cut
        );
        assert!(
            sw.cut > 0 && sw.uncut > 0,
            "the sweep never crossed the edge"
        );
        assert!(
            sw.worst_uncut >= 9_985,
            "no response that KEPT its coverage reached the edge: {}",
            sw.worst_uncut
        );
    }

    /// `## M1` and `## M2`, each a single line of exactly `n` plain bytes.
    fn two_sections_exact(n: usize) -> String {
        format!("## M1\n{}\n\n## M2\n{}\n", "m".repeat(n), "n".repeat(n))
    }

    // ---- JSON escaping must not break the one-handle guarantee ----
    //
    // The summary is measured against the SERIALIZED inline limit, and escaping inflates raw
    // bytes: 2x for `"` `\` and tab, 6x for `\x01` and the ESC of ANSI colour codes. A cut sized
    // in raw bytes passed its tests on plain text and left these over the limit: two handles.
    // Measured by the reviewer through `call_content`: 11,593 B for quotes, 33,769 B for `\x01`.

    const INFLATING_CHARS: [(&str, char); 5] = [
        ("quote", '"'),
        ("backslash", '\\'),
        ("tab", '\t'),
        ("control", '\u{1}'),
        ("ansi-escape", '\u{1b}'),
    ];

    /// The outcome every case here must reach: inline, no `@tool_*`, exactly one handle.
    async fn assert_inline_with_one_handle(path: &std::path::Path, what: &str) -> String {
        let text = read_text(path).await;
        assert!(
            !text.contains("@tool_"),
            "{what}: a second handle was minted: {text:.200}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{what}: {text:.200}");
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{what}: {} B is over the inline limit",
            text.len()
        );
        text
    }

    #[tokio::test]
    async fn wide_lines_of_every_escaping_kind_come_back_inline_with_one_handle() {
        for (name, ch) in INFLATING_CHARS {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("wide.txt");
            let line = ch.to_string().repeat(6_000);
            std::fs::write(&path, format!("{}\n", [line.as_str(); 12].join("\n"))).unwrap();
            assert_inline_with_one_handle(&path, &format!("wide .txt of {name}")).await;
        }
    }

    #[tokio::test]
    async fn config_previews_of_every_escaping_kind_come_back_inline_with_one_handle() {
        for (name, ch) in INFLATING_CHARS {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("wide.ini");
            let body: String = (0..40)
                .map(|i| format!("key{i:02}={}\n", ch.to_string().repeat(700)))
                .collect();
            std::fs::write(&path, body).unwrap();
            assert_inline_with_one_handle(&path, &format!(".ini of {name}")).await;
        }
    }

    #[tokio::test]
    async fn symbolless_source_of_every_escaping_kind_comes_back_inline_with_one_handle() {
        // A `.rs` file with no symbols falls back to the generic head/tail summary: the shape
        // of a generated or data-only source file.
        for (name, ch) in INFLATING_CHARS {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("data.rs");
            let line = format!("// {}", ch.to_string().repeat(6_000));
            std::fs::write(&path, format!("{}\n", [line.as_str(); 12].join("\n"))).unwrap();
            assert_inline_with_one_handle(&path, &format!("symbol-less .rs of {name}")).await;
        }
    }

    #[tokio::test]
    async fn wide_markdown_summary_lines_of_every_escaping_kind_come_back_inline() {
        // `.mdx` takes the Markdown SUMMARY (headings array), whose entries carry the heading
        // text: quote-heavy headings make every entry cost double.
        for (name, ch) in INFLATING_CHARS {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("wide.mdx");
            let body: String = (1..=40)
                .map(|i| format!("# H{i:02} {}\nbody\n", ch.to_string().repeat(300)))
                .collect();
            std::fs::write(&path, body).unwrap();
            assert_inline_with_one_handle(&path, &format!(".mdx of {name}")).await;
        }
    }

    #[tokio::test]
    async fn a_file_whose_symbol_names_are_quote_heavy_comes_back_inline_with_one_handle() {
        // Kotlin allows backtick identifiers containing quotes. Each symbol's NAME doubles when
        // serialized, so an array-entry budget measured in raw bytes would overshoot.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Quoted.kt");
        let src: String = (0..400)
            .map(|i| format!("fun `say \"a\" \"b\" \"c\" \"d\" \"e\" {i:03}`() {{}}\n"))
            .collect();
        std::fs::write(&path, &src).unwrap();
        let ctx = test_ctx().await;
        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();
        let names: Vec<&str> = value["symbols"]
            .as_array()
            .unwrap_or_else(|| panic!("no symbols in {value:.300}"))
            .iter()
            .filter_map(|s| s["name"].as_str())
            .collect();
        assert!(
            names.iter().any(|n| n.contains('"')),
            "the fixture must reach the summary with quotes in its names: {names:.5?}"
        );

        assert_inline_with_one_handle(&path, "quote-heavy symbol names").await;
    }

    #[tokio::test]
    async fn a_wide_toml_shows_its_gap_line_between_the_kept_sections() {
        // 40 `[table]` headers of 600 B: the `sections` list, 30 entries after its own cap.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gap.toml");
        let body: String = (0..40)
            .map(|i| format!("[{}{i:02}]\nv = 1\n", "t".repeat(600)))
            .collect();
        std::fs::write(&path, &body).unwrap();
        let text = read_text(&path).await;
        assert!(text.contains("sections omitted"), "{text:.600}");
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} B",
            text.len()
        );
    }

    #[tokio::test]
    async fn a_wide_flat_toml_shows_its_gap_line_between_the_kept_keys() {
        // No table headers: the summary lists top-level `keys`, capped at 20 by the summarizer.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("flat.toml");
        let body: String = (0..20)
            .map(|i| format!("{}{i:02} = 1\n", "k".repeat(600)))
            .collect();
        std::fs::write(&path, &body).unwrap();
        let text = read_text(&path).await;
        assert!(text.contains("keys omitted"), "{text:.600}");
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
    }

    #[tokio::test]
    async fn a_wide_mdx_shows_its_gap_line_between_the_kept_headings() {
        // `.mdx` is a Markdown SUMMARY type that `read_file` does not route to the heading-map
        // reader, so it reaches the `markdown` branch of the summary renderer.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gap.mdx");
        let body: String = (1..=35)
            .map(|i| format!("# H{i:02} {}\nbody\n", "w".repeat(400)))
            .collect();
        std::fs::write(&path, &body).unwrap();
        let text = read_text(&path).await;
        assert!(text.contains("headings omitted"), "{text:.600}");
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
    }

    // ---- read_markdown's oversized tier: the heading map is bounded by bytes ----
    //
    // `HEADINGS_HARD_CAP` (40) is a TRIGGER into the oversized tier, not a cap on what the
    // tier returns: it then lists EVERY heading beside `file_id`. Its size is the headings'
    // text, so the overflow point depends on heading width, not on a heading count. A file of
    // 200 ordinary 60-character headings is ~15 KB of map.

    fn markdown_with_headings(n: usize, width: usize) -> String {
        (1..=n)
            .map(|i| format!("## Section {i:03} {}\nbody {i}\n\n", "w".repeat(width)))
            .collect()
    }

    #[tokio::test]
    async fn a_markdown_file_with_many_headings_is_mapped_inline_with_one_handle() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("many.md");
        std::fs::write(&path, markdown_with_headings(200, 60)).unwrap();

        let text = read_text(&path).await;

        assert!(
            !text.contains("@tool_"),
            "a second handle was minted: {text:.300}"
        );
        assert_eq!(handles_in(&text).len(), 1, "{text:.300}");
        assert!(
            text.contains("Section 001"),
            "the FIRST heading must survive"
        );
        assert!(
            text.contains("Section 200"),
            "the LAST heading must survive"
        );
        assert!(
            text.contains("entries omitted"),
            "a cut must say so: {text:.300}"
        );
        assert!(
            text.contains("headings omitted"),
            "and show where: {text:.300}"
        );
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "{} B",
            text.len()
        );
    }

    #[tokio::test]
    async fn a_markdown_heading_map_that_fits_is_returned_whole() {
        // 60 short headings: over HEADINGS_HARD_CAP (so the oversized tier), but a ~1.5 KB map.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("short.md");
        std::fs::write(&path, markdown_with_headings(60, 4)).unwrap();
        let ctx = test_ctx().await;

        let result = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        assert_eq!(
            result["headings"].as_array().unwrap().len(),
            60,
            "{result:.300}"
        );
        assert!(result.get("headings_truncated").is_none(), "{result:.300}");
        assert!(!result["hint"].as_str().unwrap().contains("omitted"));
    }
    #[tokio::test]
    async fn the_cut_heading_map_shows_its_gap_between_the_two_halves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gapmap.md");
        std::fs::write(&path, markdown_with_headings(200, 60)).unwrap();
        let ctx = test_ctx().await;
        let result = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        let gap = &result["headings_omitted"];
        let after = gap["after"].as_u64().unwrap() as usize;
        let from = gap["from_line"].as_u64().unwrap();
        let to = gap["to_line"].as_u64().unwrap();
        let headings = result["headings"].as_array().unwrap();
        // Heading i (1-based) is on line 3i-2, so the gap spans the line AFTER the last kept
        // head heading up to the line before the first kept tail heading.
        assert_eq!(from, headings[after - 1]["l"].as_u64().unwrap() + 3);
        assert_eq!(to + 1, headings[after]["l"].as_u64().unwrap());

        let rendered = ReadFile
            .format_compact(&result)
            .expect("a markdown result renders");
        let lines: Vec<&str> = rendered.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.contains("headings omitted"))
            .unwrap_or_else(|| panic!("no gap line in: {rendered:.600}"));
        assert!(
            lines[at].contains(&format!("(L{from}-L{to})")),
            "{}",
            lines[at]
        );
        assert!(
            lines[at - 1].contains(headings[after - 1]["h"].as_str().unwrap()),
            "the entry before the gap must be the last kept head heading: {}",
            lines[at - 1]
        );
        assert!(
            lines[at + 1].contains(headings[after]["h"].as_str().unwrap()),
            "the entry after the gap must be the first kept tail heading: {}",
            lines[at + 1]
        );
    }

    #[tokio::test]
    async fn a_default_markdown_read_marks_every_heading_seen_so_no_unread_list_is_returned() {
        // PINS A REACHABILITY FACT the tier-3 bound relies on. A default (whole-file) read marks
        // every heading as seen, so `markdown_coverage` has nothing unread to report even after
        // a section was read first: no `coverage.unread` list can sit beside the heading map and
        // double its size. (If this ever fails, the bound still cuts a nested array; this test
        // only says the case just became reachable.)
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cov.md");
        std::fs::write(&path, markdown_with_headings(200, 60)).unwrap();
        let ctx = test_ctx().await;
        ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "heading": "## Section 001" }),
                &ctx,
            )
            .await
            .unwrap();

        let value = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();

        assert!(
            value["headings"].as_array().unwrap().len() > 10,
            "{value:.200}"
        );
        assert!(
            value.get("coverage").is_none(),
            "{:.300}",
            value["coverage"]
        );
    }

    /// R3: an oversized RANGE of a real file names the FILE's one handle, in the file's line
    /// numbers, so the handle follows the file when it changes, and that widens nothing.
    ///
    /// History: bug 2026-08-25-file-slice-handle-refreshes-to-whole-file. The range used to get
    /// its own handle, minted with `source_path` pointing at the whole file, so the first
    /// `get()` after an mtime bump replaced the 12-line excerpt with the entire file under a
    /// handle whose numbers described the excerpt (measured: minted as 12 lines, served 41, its
    /// line 1 the file's line 1). The fix then made the range a snapshot of its own. Under R3
    /// the range has no handle of its own: the handle IS the file, and `shown_lines` /
    /// `total_lines` were always in the file's frame, so "its line 13 is the file's line 13"
    /// holds before and after the change.
    #[tokio::test]
    async fn a_ranged_read_names_the_files_one_handle_which_follows_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.txt");
        let lines: Vec<String> = (1..=40)
            .map(|i| format!("line {i:04} {}", "x".repeat(900)))
            .collect();
        std::fs::write(&path, lines.join("\n")).unwrap();
        let ctx = test_ctx().await;

        let result = ReadFile
            .call(
                json!({ "path": path.to_str().unwrap(), "start_line": 13, "end_line": 24 }),
                &ctx,
            )
            .await
            .unwrap();
        let file_id = result["file_id"]
            .as_str()
            .unwrap_or_else(|| panic!("oversized range should be buffered: {result}"))
            .to_string();
        assert_eq!(result["shown_lines"][0], json!(13), "{result}");
        assert_eq!(result["total_lines"], json!(40), "{result}");
        let held = ctx.output_buffer.get_stream(&file_id).unwrap();
        assert_eq!(
            held.lines().nth(12),
            Some(lines[12].as_str()),
            "the handle's line 13 must be the file's line 13"
        );
        assert_eq!(held.lines().count(), 40, "the handle holds the whole file");
        let whole = ReadFile
            .call(json!({ "path": path.to_str().unwrap() }), &ctx)
            .await
            .unwrap();
        assert_eq!(
            whole["file_id"].as_str(),
            Some(file_id.as_str()),
            "a whole read of the same file must name the same handle"
        );

        // Replace the file and push its mtime past the entry's timestamp: the handle is the
        // file's, so it now holds the new file.
        std::fs::write(&path, "REPLACED\n").unwrap();
        let future = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
        filetime::set_file_mtime(&path, filetime::FileTime::from_system_time(future)).unwrap();
        assert_eq!(
            ctx.output_buffer.get_stream(&file_id).as_deref(),
            Some("REPLACED\n"),
            "the file's handle must follow the file"
        );
    }

    /// Bug 2026-08-25-run-command-nested-buffer-recursion, second mechanism —
    /// the one that produces the "recurses into meta-wrappers" headline.
    ///
    /// `INLINE_BYTE_BUDGET` caps the RAW chunk at 90% of
    /// `TOOL_OUTPUT_BUFFER_THRESHOLD`, but the threshold that decides whether
    /// `call_content` re-wraps a response applies to the SERIALIZED JSON.
    /// Inside a JSON string every `\n` costs two bytes, so the per-line
    /// escaping charge scales with line count and eats the whole 10% of
    /// headroom the constant's doc comment budgets for key names.
    ///
    /// Measured 2026-08-25 against the live server: a 1200-line buffer read
    /// as one range produced `buffered_bytes: 10169` — the caller got a
    /// `@tool_*` envelope instead of their lines, and its hint sent them to
    /// `json_path="$.content"`, which peels to another `@file_*`, which
    /// slices to another `@tool_*`. That is the reported chain.
    #[tokio::test]
    async fn read_file_buffer_range_chunk_fits_the_threshold_it_is_measured_against() {
        let lines: Vec<String> = (1..=1200).map(|i| format!("ln {i:05}")).collect();
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", lines.join("\n"));

        let result = ReadFile
            .call(
                json!({ "path": &buf_id, "start_line": 1, "end_line": 1200 }),
                &ctx,
            )
            .await
            .unwrap();

        let serialized = serde_json::to_string(&result).unwrap().len();
        assert!(
            serialized <= crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
            "a paginated response must fit the threshold it is measured \
                 against, or call_content re-wraps it and the caller gets an \
                 envelope instead of lines; got {serialized} bytes vs {}",
            crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD
        );
        assert!(
            result["content"]
                .as_str()
                .is_some_and(|c| c.starts_with("ln 00001")),
            "the chunk should still start at the requested line: {result}"
        );
    }

    /// Same arithmetic, the whole-buffer branch — it inlines a chunk against
    /// the same budget and is measured against the same threshold.
    #[tokio::test]
    async fn read_file_buffer_full_chunk_fits_the_threshold_it_is_measured_against() {
        let lines: Vec<String> = (1..=1200).map(|i| format!("ln {i:05}")).collect();
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", lines.join("\n"));

        let result = ReadFile
            .call(json!({ "path": &buf_id }), &ctx)
            .await
            .unwrap();

        let serialized = serde_json::to_string(&result).unwrap().len();
        assert!(
            serialized <= crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
            "a paginated response must fit the threshold it is measured \
                 against; got {serialized} bytes vs {}",
            crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD
        );
    }

    /// The third arm of the same contract, and the one the two above cannot
    /// reach: a chunk that is ONE line wider than the whole budget.
    ///
    /// `read_from_buffer`'s doc comment promises it "never re-wraps its own
    /// result in a `@tool_*` envelope". The safety valve in
    /// `extract_lines_with_cost` always yields at least one line — deliberately,
    /// to stop an agent re-requesting the same range forever — so when a single
    /// line exceeds the budget it is emitted whole and the promise breaks.
    ///
    /// Both sibling tests use 1200 SHORT lines. That fixture can never reach the
    /// valve: the budget stops it at a line boundary long before any one line is
    /// oversized. They assert exactly the property under test here and would
    /// both stay green with this defect present — which is why this arm is
    /// written with a fixture whose premise is asserted rather than assumed.
    ///
    /// Real shape: a `run_command` envelope pretty-prints to 4 lines, of which line 3 is
    /// the entire stdout as one JSON-escaped string. Since the two coordinate spaces were
    /// unified behind `line_addressable_text`, a stdout CONTAINING newlines expands into many
    /// short lines and no longer reaches this valve — so the shape that does is stdout with
    /// no newline in it: a captured one-line API response, a base64 blob, or any `@cmd_*`
    /// buffer, which is not expanded at all. See
    /// `docs/issues/archive/2026-08-28-tool-buffer-grep-returns-envelope-not-stdout.md`.
    #[tokio::test]
    async fn read_file_buffer_single_oversized_line_still_fits_the_threshold() {
        // LOAD-BEARING SEPARATOR — a space, not `\n`. `line_addressable_text` materializes
        // escaped newlines, so a `\n`-joined stdout becomes 1200 short lines and this fixture
        // goes inert. That is not hypothetical: it is what the guard below caught the moment
        // grep's and read_file's coordinate spaces were unified.
        let stdout = (1..=1200)
            .map(|i| format!("row {i:05}"))
            .collect::<Vec<_>>()
            .join(" ");
        let envelope = json!({ "exit_code": 0, "stdout": stdout }).to_string();
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", envelope);

        // Premise of the fixture, asserted rather than assumed: in the coordinate space the
        // production path actually addresses, the payload really is ONE line wider than the
        // budget. If a future edit makes this fixture many-short-lines, this fails here
        // instead of silently degrading into a copy of the two tests above.
        //
        // DERIVED FROM THE PRODUCTION FUNCTION, not re-typed. This block used to call
        // `to_string_pretty` itself, which made it a second implementation of the coordinate
        // space — it kept passing while the shipped derivation moved underneath it, and the
        // fixture guard went on certifying a premise the production path no longer saw.
        let pretty = {
            let raw = ctx.output_buffer.get(&buf_id).unwrap().stdout;
            crate::tools::output_buffer::line_addressable_text(&buf_id, raw)
        };
        let widest = pretty.lines().map(|l| l.len()).max().unwrap();
        assert!(
            widest > crate::tools::INLINE_BYTE_BUDGET,
            "fixture must contain a single line wider than the whole budget, \
             or it cannot reach the safety valve and proves nothing; widest \
             line is {widest} vs budget {}",
            crate::tools::INLINE_BYTE_BUDGET
        );

        let oversized_lineno = pretty
            .lines()
            .position(|l| l.len() > crate::tools::INLINE_BYTE_BUDGET)
            .unwrap()
            + 1;

        let result = ReadFile
            .call(
                json!({
                    "path": &buf_id,
                    "start_line": oversized_lineno,
                    "end_line": oversized_lineno,
                }),
                &ctx,
            )
            .await
            .unwrap();

        let serialized = serde_json::to_string(&result).unwrap().len();
        assert!(
            serialized <= crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
            "a single over-budget line must still be paginated to fit, or \
             call_content re-wraps the response and the caller gets an envelope \
             instead of content — the exact outcome read_from_buffer's doc \
             comment rules out; got {serialized} bytes vs {}",
            crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD
        );

        // Fitting is not enough on its own: a response that fits by silently
        // dropping the line would pass the assertion above and strand the
        // caller. It has to say the line was cut AND name the way through.
        let rendered = serde_json::to_string(&result).unwrap();
        assert!(
            rendered.contains("json_path"),
            "the response must name the addressing mode that does reach the \
             payload, or the caller has a smaller response and no route: {result}"
        );
    }

    #[test]
    fn normalize_line_nav_aliases_maps_offset_and_limit() {
        let mut input = json!({ "path": "x", "offset": 100, "limit": 50 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(100));
        assert_eq!(input["end_line"], json!(149));
    }

    #[test]
    fn normalize_line_nav_aliases_limit_only_defaults_offset_to_one() {
        let mut input = json!({ "path": "x", "limit": 30 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(1));
        assert_eq!(input["end_line"], json!(30));
    }

    #[test]
    fn normalize_line_nav_aliases_offset_only_leaves_end_line_unset() {
        let mut input = json!({ "path": "x", "offset": 42 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(42));
        assert!(input.get("end_line").is_none());
    }

    #[test]
    fn normalize_line_nav_aliases_explicit_start_line_wins() {
        let mut input = json!({ "path": "x", "start_line": 10, "offset": 100, "limit": 5 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(10));
        // The aliases must not overwrite an explicit start_line or inject an end_line.
        assert!(input.get("end_line").is_none());
    }

    #[test]
    fn normalize_line_nav_aliases_noop_without_aliases() {
        let mut input = json!({ "path": "x" });
        normalize_line_nav_aliases(&mut input);
        assert!(input.get("start_line").is_none());
        assert!(input.get("end_line").is_none());
    }

    #[test]
    fn normalize_line_nav_aliases_end_line_alone_starts_at_line_one() {
        // `end_line` with no `start_line` key has one reading: the first N lines, as `limit`
        // alone already does.
        let mut input = json!({ "path": "x", "end_line": 30 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(1));
        assert_eq!(input["end_line"], json!(30));
    }

    #[test]
    fn normalize_line_nav_aliases_leaves_an_end_beside_an_invalid_start_to_the_validator() {
        // `start_line=-1` is present but reads as absent. A key that is there is not the "end
        // only" shape, so it is not rewritten and the validator still refuses it.
        let mut input = json!({ "path": "x", "start_line": -1, "end_line": 2 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(-1));
        assert_eq!(input["end_line"], json!(2));
    }

    #[test]
    fn normalize_line_nav_aliases_end_line_beside_offset_starts_at_the_offset() {
        // `offset` is the native-Read start line. An end beside it must not be answered from line
        // 1, which would drop the offset in silence.
        let mut input = json!({ "path": "x", "offset": 10, "end_line": 20 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(10));
        assert_eq!(input["end_line"], json!(20));
    }

    #[test]
    fn normalize_line_nav_aliases_end_line_beside_a_null_start_line_starts_at_line_one() {
        // A client that sends an unset parameter as `null` has sent no start line.
        let mut input = json!({ "path": "x", "start_line": null, "end_line": 5 });
        normalize_line_nav_aliases(&mut input);
        assert_eq!(input["start_line"], json!(1));
        assert_eq!(input["end_line"], json!(5));
    }

    #[tokio::test]
    async fn read_file_end_line_alone_reads_from_line_one_on_a_real_file() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "f.txt", "a\nb\nc").await;
        let out = ReadFile
            .call(json!({ "path": "f.txt", "end_line": 2 }), &ctx)
            .await
            .expect("end_line alone must read lines 1..=end_line");
        assert_eq!(out["content"], json!("a\nb"), "{out}");
    }

    #[tokio::test]
    async fn read_file_end_line_alone_reads_from_line_one_on_a_buffer() {
        let content: Vec<String> = (1..=300).map(|i| format!("line {i}")).collect();
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", content.join("\n"));
        let out = ReadFile
            .call(json!({ "path": buf_id, "end_line": 3 }), &ctx)
            .await
            .expect("end_line alone must read lines 1..=end_line of a buffer");
        assert_eq!(out["content"], json!("line 1\nline 2\nline 3"), "{out}");
    }

    #[tokio::test]
    async fn read_file_end_line_alone_slices_the_value_of_a_json_path() {
        let ctx = test_ctx().await;
        let t = ctx
            .output_buffer
            .store_tool("probe", json!({ "v": "a\nb\nc" }).to_string());
        let out = ReadFile
            .call(
                json!({ "path": t, "json_path": "$.v", "end_line": 2 }),
                &ctx,
            )
            .await
            .expect("end_line alone must slice the value from its first line");
        assert_eq!(out["content"], json!("a\nb"), "{out}");
    }

    #[tokio::test]
    async fn read_file_end_line_alone_on_markdown_is_a_line_range_not_the_heading_map() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "notes.md", MD_FIXTURE).await;
        let out = ReadFile
            .call(json!({ "path": "notes.md", "end_line": 3 }), &ctx)
            .await
            .expect("end_line alone must read a markdown file's first lines");
        let content = out["content"].as_str().unwrap();
        assert_eq!(content.lines().count(), 3, "{content}");
        assert!(
            out.get("headings").is_none(),
            "a line range must not return the heading map: {out}"
        );
    }

    #[tokio::test]
    async fn read_file_end_line_beside_an_invalid_start_line_is_still_refused() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "f.txt", "a\nb\nc").await;
        let err = ReadFile
            .call(
                json!({ "path": "f.txt", "start_line": -1, "end_line": 2 }),
                &ctx,
            )
            .await
            .expect_err("a start_line that is present and invalid is not the end-only shape");
        // The refusal names the `start_line` that was sent. It used to say that no
        // `start_line` came, which is false for this input.
        assert!(
            err.to_string()
                .contains("start_line -1 is not a line number"),
            "{err}"
        );
        assert!(
            !err.to_string()
                .contains("end_line provided without start_line"),
            "{err}"
        );
    }

    /// The input of the 2026-12-15 failure: a `start_line` that carries the full stop of the
    /// sentence it was copied from. It has one reading, so the read runs.
    #[tokio::test]
    async fn read_file_reads_a_start_line_that_carries_trailing_punctuation() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "f.txt", "a\nb\nc\nd").await;
        let out = ReadFile
            .call(
                json!({ "path": "f.txt", "start_line": "2. ", "end_line": 3 }),
                &ctx,
            )
            .await
            .expect("\"2. \" reads as line 2");
        assert_eq!(out["content"], json!("b\nc"), "{out}");
    }

    /// A `start_line` that has no reading still refuses, and the words name the value that
    /// came instead of claiming that none came.
    #[tokio::test]
    async fn read_file_names_a_start_line_that_is_not_a_number() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "f.txt", "a\nb\nc").await;
        let err = ReadFile
            .call(
                json!({ "path": "f.txt", "start_line": "two", "end_line": 3 }),
                &ctx,
            )
            .await
            .expect_err("a start_line with no reading is refused");
        assert!(
            err.to_string()
                .contains("start_line \"two\" is not a line number"),
            "{err}"
        );
    }

    #[tokio::test]
    async fn read_file_buffer_offset_limit_returns_slice_not_head() {
        // Regression: read_file(@buf, offset=N, limit=M) is native-Read line nav and must
        // return lines N..=N+M-1, NOT silently return the buffer head.
        let lines: Vec<String> = (1..=300).map(|i| format!("line {i}")).collect();
        let content = lines.join("\n");
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", content);

        let tool = ReadFile;
        let result = tool
            .call(json!({ "path": buf_id, "offset": 100, "limit": 50 }), &ctx)
            .await
            .unwrap();

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("line 100") && body.contains("line 149"),
            "offset=100 limit=50 should yield lines 100..=149, got: {body:?}"
        );
        assert!(
            !body.contains("line 99"),
            "window should start at offset (line 100), not the head, got: {body:?}"
        );
        assert!(
            !body.contains("line 150"),
            "window should stop at offset+limit-1 (line 149), got: {body:?}"
        );
    }

    #[tokio::test]
    async fn read_file_buffer_offset_string_typed_maps_to_range() {
        // MCP clients pass offset/limit as strings ("128"); optional_u64_param coerces them.
        let lines: Vec<String> = (1..=300).map(|i| format!("line {i}")).collect();
        let content = lines.join("\n");
        let ctx = test_ctx().await;
        let buf_id = ctx.output_buffer.store_tool("cmd", content);

        let tool = ReadFile;
        let result = tool
            .call(
                json!({ "path": buf_id, "offset": "200", "limit": "10" }),
                &ctx,
            )
            .await
            .unwrap();

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("line 200") && body.contains("line 209"),
            "offset=\"200\" limit=\"10\" should yield lines 200..=209, got: {body:?}"
        );
        assert!(
            !body.contains("line 199") && !body.contains("line 210"),
            "string-typed offset/limit must map to the exact window, got: {body:?}"
        );
    }

    /// A source file whose first lines carry imports AND symbol declarations: `mod`
    /// declarations, a struct and an `impl` with a method, so a line range over it
    /// overlaps named symbols.
    fn head_read_fixture() -> &'static str {
        "\
use std::collections::HashMap;
use std::path::Path;

mod helpers;
mod util;

/// Config for the thing.
pub struct Config {
    pub name: String,
    pub value: u64,
}

impl Config {
    pub fn new(name: String) -> Self {
        Self {
            name,
            value: 0,
        }
    }
}
"
    }

    async fn ctx_with_file(dir: &std::path::Path, name: &str, body: &str) -> ToolContext {
        std::fs::create_dir_all(dir.join(".codescout")).unwrap();
        std::fs::write(dir.join(name), body).unwrap();
        let mut ctx = test_ctx().await;
        ctx.agent = Agent::new(Some(dir.to_path_buf())).await.unwrap();
        ctx
    }

    const MD_FIXTURE: &str = "\
# Title

## A
line a1
line a2
line a3
line a4
line a5
line a6
line a7
line a8
line a9
line a10

## B
line b1
line b2
line b3
line b4
line b5
line b6
line b7
line b8
line b9
line b10
";

    #[tokio::test]
    async fn read_file_on_markdown_returns_the_heading_map_by_default() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "notes.md", MD_FIXTURE).await;
        let out = ReadFile
            .call(json!({"path": "notes.md"}), &ctx)
            .await
            .unwrap();
        assert_eq!(out["format"], "markdown");
        assert!(out["headings"].is_array(), "{out}");
    }

    #[tokio::test]
    async fn read_file_on_markdown_serves_heading_and_headings() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "notes.md", MD_FIXTURE).await;
        let one = ReadFile
            .call(json!({"path": "notes.md", "heading": "## A"}), &ctx)
            .await
            .unwrap();
        let one_content = one["content"].as_str().unwrap();
        // The whole-file default tier ALSO contains "## A" (it contains everything),
        // so that assertion alone is monotone under widening — a mutation that killed
        // the single-heading dispatch branch and fell through to the full file passed
        // it silently. Assert the heading-scoped read actually scoped: it must exclude
        // the sibling section.
        assert!(one_content.contains("## A"), "{one}");
        assert!(
            !one_content.contains("## B"),
            "heading=\"## A\" leaked the sibling section, so this did not scope: {one}"
        );
        let two = ReadFile
            .call(
                json!({"path": "notes.md", "headings": ["## A", "## B"]}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(two["sections"].as_array().map(|s| s.len()), Some(2));
    }

    #[tokio::test]
    async fn read_file_on_markdown_honours_offset_and_limit() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "notes.md", MD_FIXTURE).await;
        let out = ReadFile
            .call(json!({"path": "notes.md", "offset": 5, "limit": 3}), &ctx)
            .await
            .unwrap();
        let content = out["content"].as_str().unwrap();
        assert_eq!(content.lines().count(), 3, "{content}");
        assert!(
            out.get("headings").is_none(),
            "a line range must not return the heading map"
        );
    }

    #[tokio::test]
    async fn read_file_on_markdown_defaults_a_start_or_offset_to_fifty_lines() {
        let dir = tempfile::tempdir().unwrap();
        let lines: Vec<_> = (1..=60).map(|n| format!("Line {n}")).collect();
        let ctx = ctx_with_file(dir.path(), "notes.md", &lines.join("\n")).await;
        let expected = lines[3..53].join("\n");
        for input in [
            json!({"path": "notes.md", "start_line": 4}),
            json!({"path": "notes.md", "offset": 4}),
        ] {
            let out = ReadFile.call(input.clone(), &ctx).await.unwrap();
            assert_eq!(out["format"], "markdown", "{input}: {out}");
            assert_eq!(out["content"], expected.as_str(), "{input}: {out}");
        }
    }

    #[tokio::test]
    async fn read_file_force_on_markdown_is_a_raw_line_range() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "notes.md", MD_FIXTURE).await;
        let out = ReadFile
            .call(
                json!({"path": "notes.md", "start_line": 1, "end_line": 2, "force": true}),
                &ctx,
            )
            .await
            .unwrap();
        assert!(
            out.get("format").is_none(),
            "force skips the markdown path: {out}"
        );
    }

    #[tokio::test]
    async fn heading_on_a_non_markdown_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "main.rs", "fn main() {}\n").await;
        let err = ReadFile
            .call(json!({"path": "main.rs", "heading": "## A"}), &ctx)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("markdown"), "{err}");
    }

    #[tokio::test]
    async fn read_file_refuses_a_managed_ledger_and_names_doc() {
        let text = "---\nid: '0123456789abcdef'\nentry_prefix: R\n---\n## R-1 — x\n";
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs/trackers")).unwrap();
        let ctx = ctx_with_file(dir.path(), "docs/trackers/x.md", text).await;
        let err = ReadFile
            .call(json!({"path": "docs/trackers/x.md"}), &ctx)
            .await
            .unwrap_err();
        assert!(
            err.to_string()
                .contains(r#"codescout call doc '{"action":"get""#),
            "{err}"
        );
    }

    // F1: `force=true` used to route around the markdown dispatch above — and with it,
    // the librarian guard that dispatch calls — landing on the raw line-range path with
    // no guard of its own. Regression for
    // docs/issues/archive/2026-08-16-edit-file-replace-all-bypasses-the-librarian-guard.md's
    // read twin: a managed ledger's frontmatter came back verbatim under `force=true`.
    #[tokio::test]
    async fn read_file_force_true_on_a_managed_ledger_is_still_refused() {
        let text = "---\nid: '0123456789abcdef'\nentry_prefix: R\n---\n## R-1 — x\n";
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("docs/trackers")).unwrap();
        let ctx = ctx_with_file(dir.path(), "docs/trackers/x.md", text).await;
        let err = ReadFile
            .call(
                json!({
                    "path": "docs/trackers/x.md",
                    "start_line": 1,
                    "end_line": 5,
                    "force": true
                }),
                &ctx,
            )
            .await
            .unwrap_err();
        assert!(
            err.to_string()
                .contains(r#"codescout call doc '{"action":"get""#),
            "{err}"
        );
    }

    // F2: `is_markdown_target` lowercases before comparing the extension, but
    // `resolve_markdown_source`'s own gate didn't — so `read_file` routed an uppercase
    // `.MD` path INTO the markdown dispatch, which then refused it as "not a markdown
    // file". Regression for that mismatch.
    #[tokio::test]
    async fn read_file_on_uppercase_md_extension_is_read_as_markdown() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "NOTES.MD", MD_FIXTURE).await;
        let out = ReadFile
            .call(json!({"path": "NOTES.MD"}), &ctx)
            .await
            .unwrap();
        assert_eq!(out["format"], "markdown", "{out}");
    }

    // M1a: `is_markdown_target`'s `@file_` branch (read_markdown.rs's
    // `is_markdown_target`) is the path Iron Law 6 tells agents to use for a second,
    // heading-scoped read of a large markdown file already buffered by a first read
    // (`read_file("@file_ref", heading="## Section")`). Nothing exercised it.
    // M1a: `is_markdown_target`'s `@file_` branch (read_markdown.rs's
    // `is_markdown_target`) is the path Iron Law 6 tells agents to use for a second,
    // heading-scoped read of a large markdown file already buffered by a first read
    // (`read_file("@file_ref", heading="## Section")`). Nothing exercised it. No
    // `heading`/`headings` param here on purpose — those alone force the markdown
    // dispatch regardless of `is_markdown_target`'s answer, which would make this
    // test pass even with the `@file_` branch dead.
    // M1a: `is_markdown_target`'s `@file_` branch (read_markdown.rs's
    // `is_markdown_target`) is the path Iron Law 6 tells agents to use for a second,
    // heading-scoped read of a large markdown file already buffered by a first read
    // (`read_file("@file_ref", heading="## Section")`). Nothing exercised it. No
    // `heading`/`headings` param here on purpose — those alone force the markdown
    // dispatch regardless of `is_markdown_target`'s answer, which would make this
    // test pass even with the `@file_` branch dead.
    #[tokio::test]
    async fn read_file_on_a_markdown_backed_file_buffer_dispatches_to_markdown_read() {
        let dir = tempfile::tempdir().unwrap();
        // `store_file` stats `source_path` on every `get()` for mtime-based
        // auto-refresh (output_buffer.rs), so the path must exist on disk or the
        // entry is evicted before `is_markdown_target` ever sees it.
        let file_path = dir.path().join("notes.md");
        std::fs::write(&file_path, MD_FIXTURE).unwrap();
        let ctx = test_ctx().await;
        let buf_id = ctx
            .output_buffer
            .store_file(file_path.to_string_lossy().into_owned(), MD_FIXTURE.into());
        let out = ReadFile.call(json!({"path": buf_id}), &ctx).await.unwrap();
        assert_eq!(
            out["format"], "markdown",
            "@file_ ref backed by a .md source_path should dispatch to markdown::read: {out}"
        );
    }

    /// Without this guard the markdown route would swallow `json_path` silently — a new
    /// instance of the very class Task 7 closes for `offset`/`limit`.
    #[tokio::test]
    async fn json_path_on_markdown_is_refused_not_silently_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "notes.md", MD_FIXTURE).await;
        let err = ReadFile
            .call(json!({"path": "notes.md", "json_path": "$.a"}), &ctx)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("only supported for JSON"), "{err}");
    }

    /// M1b: sibling of `json_path_on_markdown_is_refused_not_silently_ignored` for the
    /// `toml_key` half of `wants_format` — same guard, untested until now. Without it
    /// the markdown route would swallow `toml_key` silently on a `.md` file instead of
    /// falling through to the typed-format error.
    #[tokio::test]
    async fn toml_key_on_markdown_is_refused_not_silently_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "notes.md", MD_FIXTURE).await;
        let err = ReadFile
            .call(json!({"path": "notes.md", "toml_key": "a"}), &ctx)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("only supported for TOML"), "{err}");
    }

    /// A file-head read is the canonical "show me the imports" operation, and
    /// `symbols(include_body=true)` cannot serve it: `symbols` is a definition
    /// projection and does not return `use` lines. The lines asked for come back
    /// though `mod` and `struct` declarations begin inside them.
    #[tokio::test]
    async fn head_read_of_imports_is_allowed_though_symbols_overlap() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "cfg.rs", head_read_fixture()).await;

        let result = ReadFile
            .call(
                json!({ "path": "cfg.rs", "start_line": 1, "end_line": 20 }),
                &ctx,
            )
            .await
            .expect("a file-head read must return the lines it asked for");

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("use std::collections::HashMap"),
            "the head read must return the imports it asked for, got: {result}"
        );
    }

    /// A range that overlaps a symbol is served. Lines 13-20 of the fixture sit inside
    /// `impl Config`, and the caller gets exactly those lines, not a redirect to `symbols`.
    #[tokio::test]
    async fn a_range_overlapping_a_symbol_is_served() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "cfg.rs", head_read_fixture()).await;

        let result = ReadFile
            .call(
                json!({ "path": "cfg.rs", "start_line": 13, "end_line": 20 }),
                &ctx,
            )
            .await
            .expect("a range overlapping a symbol must be served");

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("pub fn new(name: String) -> Self {"),
            "the range must return the lines it asked for, got: {result}"
        );
    }

    /// `force` is accepted and changes nothing for a source range: the answer equals the one
    /// without it, in every key.
    #[tokio::test]
    async fn force_does_not_change_a_source_range() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = ctx_with_file(dir.path(), "cfg.rs", head_read_fixture()).await;

        let plain = ReadFile
            .call(
                json!({ "path": "cfg.rs", "start_line": 13, "end_line": 20 }),
                &ctx,
            )
            .await
            .expect("a range overlapping a symbol must be served");
        let forced = ReadFile
            .call(
                json!({ "path": "cfg.rs", "start_line": 13, "end_line": 20, "force": true }),
                &ctx,
            )
            .await
            .expect("force must not fail a source range");

        assert_eq!(forced, plain);
    }

    /// A read that starts at line 1 and runs past line 60 is served like any other range.
    #[tokio::test]
    async fn a_range_from_line_one_past_sixty_is_served() {
        let dir = tempfile::tempdir().unwrap();
        let long = format!("{}\n{}", head_read_fixture(), "// filler\n".repeat(80));
        let ctx = ctx_with_file(dir.path(), "cfg.rs", &long).await;

        let result = ReadFile
            .call(
                json!({ "path": "cfg.rs", "start_line": 1, "end_line": 61 }),
                &ctx,
            )
            .await
            .expect("a head range past the old window must be served");

        let body = result.get("content").and_then(|v| v.as_str()).unwrap_or("");
        assert!(
            body.contains("use std::collections::HashMap;") && body.contains("// filler"),
            "the range must return its first and its last lines, got: {result}"
        );
    }

    /// A source range too large for one answer is paged, and the page that follows it is a call
    /// the caller can make without `force`: it starts on the line after the last one shown.
    #[tokio::test]
    async fn a_source_range_continuation_reads_on_without_force() {
        let dir = tempfile::tempdir().unwrap();
        let padding: String = (1..=400)
            .map(|n| format!("    let v{n} = {n}; // padding padding padding\n"))
            .collect();
        let body = format!("{}\nfn big() {{\n{padding}}}\n", head_read_fixture());
        let ctx = ctx_with_file(dir.path(), "cfg.rs", &body).await;

        let first = ReadFile
            .call(
                json!({ "path": "cfg.rs", "start_line": 13, "end_line": 420 }),
                &ctx,
            )
            .await
            .expect("a long range overlapping a symbol must be served");
        assert_eq!(
            first["complete"],
            json!(false),
            "the fixture must overflow one answer: {first}"
        );
        let next_start = first["shown_lines"][1].as_u64().unwrap() + 1;

        let second = ReadFile
            .call(
                json!({ "path": "cfg.rs", "start_line": next_start, "end_line": 420 }),
                &ctx,
            )
            .await
            .expect("the continuation must be a call that works without force");
        let text = second.get("content").and_then(|v| v.as_str()).unwrap_or("");
        let want = body.lines().nth(next_start as usize - 1).unwrap();
        assert!(
            text.starts_with(want),
            "the page must start on line {next_start} ({want:?}), got: {second}"
        );
    }
}

#[cfg(test)]
#[path = "read_file_buffer_edge_tests.rs"]
mod buffer_edge_tests;

#[cfg(test)]
#[path = "read_file_one_handle_tests.rs"]
mod one_handle_tests;

#[cfg(test)]
#[path = "read_file_job_log_tests.rs"]
mod job_log_tests;

#[cfg(test)]
#[path = "read_file_route_path_tests.rs"]
mod route_path_tests;
