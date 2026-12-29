//! `edit_code` — unified symbol mutation: rename (LSP), remove, replace, insert.

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::error::RecoverableError;
use crate::symbol::callback::{has_callback_call_statement, is_callback_symbol};
use crate::tools::write_report::{annotate, changed_lines, syntax_checked, Check};
use crate::tools::{optional_bool_param, Tool, ToolContext};
use crate::usage::completeness_cause::Cause;
use crate::util::text::{
    convert_indent_unit, file_indent, indent_unit_conflict, reindent_to, UnitConflict,
};

use super::callers_check::{advice_for, check_callers};
use super::display::{
    format_insert_code, format_remove_symbol, format_rename_symbol, format_replace_symbol,
};
use crate::fs::{
    get_lsp_client, guard_not_markdown, require_path_param, resolve_write_path_for, uri_to_path,
};
use crate::symbol::edit::{
    anchor_indent, apply_text_edits, clamp_range_to_parent, collect_all_name_paths,
    editing_end_line, editing_end_line_strict, editing_start_line, find_ast_name_path,
    find_parent_symbol, skip_lead_region, text_sweep_in_tree, write_lines, CorruptionVerdict,
    LeadClass,
};
use crate::symbol::query::{
    count_symbols_by_name_path, fetch_validated_symbol, find_unique_symbol_by_name_path,
};

/// Actions for which `body` is a precondition rather than a convenience.
///
/// `required` in JSON Schema is a flat list, so "required when `action` is one of X" is
/// expressible only via `if`/`then` or `oneOf` — which many MCP clients never surface to
/// the model. The remaining honest option is to say it in the description, and until
/// 2026-08-16 nothing did: `body` was described purely by what it *means* per action
/// ("replace: new body; insert: code to inject"), which reads as documentation of an
/// optional convenience. Measured 2026-08-15 over the live call log, that omission is
/// **41% of all schema errors** — the single largest class.
///
/// See `docs/issues/archive/2026-08-15-conditionally-required-params-advertised-optional.md`.
const BODY_REQUIRED_ACTIONS: &[&str] = &["replace", "insert"];

/// Actions for which `new_name` is a precondition. Same contract as
/// [`BODY_REQUIRED_ACTIONS`].
///
/// The filed bug named only `body`; `new_name` carries the same defect. Its description
/// was `"rename only"`, and this tool uses that identical phrasing for params that are
/// genuinely optional — `attributes` ("replace only: … Omit to keep the default") and
/// `position` ("insert only, default 'after'"). The phrase marks *scope*, not
/// *obligation*, so it cannot tell a reader which kind they are looking at.
const NEW_NAME_REQUIRED_ACTIONS: &[&str] = &["rename"];

/// Render the requirement clause that opens a conditionally-required param's description.
///
/// Kept as one function so every such param states the obligation in the same words, which
/// is what lets `edit_code_advertises_every_conditionally_required_param` assert on it
/// without pattern-matching prose.
fn required_for(actions: &[&str]) -> String {
    let list = actions
        .iter()
        .map(|a| format!("'{a}'"))
        .collect::<Vec<_>>()
        .join(" and ");
    format!("REQUIRED for action={list}.")
}

/// Recovery text for a missing `body`, shared by the `replace` and `insert` arms so
/// the two cannot drift apart.
const BODY_PARAM_HINT: &str = "Pass the code as body=\"...\" — for 'replace' the new \
     symbol body, for 'insert' the code to inject. `content` is accepted as an alias \
     (that is edit_file's name for the same argument).";

/// Read the replacement code, accepting `content` as an alias for `body`.
///
/// SECOND layer. `Tool::param_aliases()` below declares `("content", "body")`, and
/// `call_content` rewrites it onto `body` before `call()` ever runs — so every
/// caller that goes through the boundary never reaches the `.or_else` here at all.
/// This fallback is redundant for ALL of it, not just part: unlike `read_file`'s
/// `output_id`/`file_id` (which the shared `PATH_PARAM_ALIAS_MAP` does not carry,
/// so that second layer is the only other resolver for those two), every pair
/// `edit_code` declares — the path family via `require_path_param`, `symbol` via
/// `name_path` below, and `body` via `content` here — has a matching first-layer
/// entry. Kept anyway because direct-`call()` tests (bypassing `call_content`)
/// depend on it. `edit_file`'s markdown grammar and `doc(update)` call this
/// argument `content`, `edit_code` calls it `body`, and callers carry a whole call
/// shape over from one to the other — that's the alias's origin. Canonical `body`
/// wins if both are present, matching `require_str_param_or_hint`'s precedence.
///
/// Unlike `edit_file`'s `action="edit"`, an absent value here is never silently
/// treated as empty — both call sites refuse. That asymmetry is deliberate: an empty
/// replacement is meaningful for a scoped text swap and meaningless as a symbol body.
/// docs/issues/archive/2026-08-17-symbol-addressing-and-replacement-params-differ-across-sibling-edit-tools.md
fn body_param(input: &Value) -> Option<&str> {
    input
        .get("body")
        .or_else(|| input.get("content"))
        .and_then(|v| v.as_str())
}

pub struct EditCode;

#[async_trait::async_trait]
impl Tool for EditCode {
    fn name(&self) -> &str {
        "edit_code"
    }

    /// `destructive` stays `true`: `action="remove"` deletes a symbol and
    /// `action="rename"` rewrites call sites across the whole codebase via LSP.
    fn annotations(&self) -> Option<rmcp::model::ToolAnnotations> {
        crate::tools::annot::writer_closed()
    }

    fn is_write(&self, _input: &Value) -> bool {
        true
    }

    fn tracks_write_progress(&self) -> bool {
        true
    }

    fn description(&self) -> &str {
        "Mutate a symbol. 'replace' overwrites it and PRESERVES outer #[...] attributes \
         unless `attributes` is set. 'insert' adds `body` before/after `symbol`. \
         'remove' deletes it. 'rename' renames across the codebase via LSP."
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            // `symbol` is MANDATORY and is deliberately NOT named here — it is the
            // canonical of the declared alias `("name_path", "symbol")`, and a
            // validating client checks `input_schema` BEFORE the server runs
            // `normalize_params`. So `edit_code(name_path="Foo/bar", action=…)` — the
            // exact call the alias exists to repair — would be rejected client-side
            // for a missing `symbol` key that the server would have supplied itself.
            // The obligation moved into `symbol`'s own description below, and it is
            // still ENFORCED at runtime by `require_str_param_or_hint` in call().
            // Pinned registry-wide by `no_declared_alias_canonicalises_to_a_required_param`
            // (src/server.rs). `action` stays: nothing aliases to it.
            "required": ["action"],
            // NO top-level anyOf/oneOf/allOf — the Anthropic Messages API rejects them
            // and Claude Code drops the whole tool client-side. The path alternation is
            // enforced in call() below, not here. See
            // no_tool_schema_declares_a_top_level_combinator (src/server.rs).
            "properties": {
                "symbol":   {
                    "type": "string",
                    "description": "REQUIRED. Symbol name-path, e.g. \"MyStruct/my_method\" or \"my_fn\"."
                },
                "path":     { "type": "string", "description": "File path (relative to project root) containing the symbol." },
                "action":   { "type": "string", "enum": ["rename", "remove", "replace", "insert"], "description": "Edit to perform." },
                "new_name": {
                    "type": "string",
                    "description": format!(
                        "{} Applied across the codebase via LSP.",
                        required_for(NEW_NAME_REQUIRED_ACTIONS)
                    )
                },
                "body": {
                    "type": "string",
                    "description": format!(
                        "{} The new symbol, or the code to insert.",
                        required_for(BODY_REQUIRED_ACTIONS)
                    )
                },
                "attributes": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "replace only: the full outer-attribute and doc-comment lines, indented to the symbol's column, that replace every existing one; [] drops them all. Omit it to keep them, unless `body` starts with its own."
                },
                "position": {
                    "type": "string",
                    "enum": ["before", "after"],
                    "description": "insert only, default 'after'"
                },
                "reindent": {
                    "type": "boolean",
                    "description": "replace and insert only, default true. false splices the body exactly as written, for a body that mixes indentation levels (a method plus a top-level class)."
                },
                "force": {
                    "type": "boolean",
                    "default": false,
                    "description": "replace only: allow a >50% reduction of the symbol."
                },
                "at_line": {
                    "type": "integer",
                    "description": "Tie-breaker when two symbols share one name_path (two #[cfg] variants): a line inside the one you mean."
                }
            }
        })
    }

    /// `lines` and `checked` on this tool's answer are explained once per session by the
    /// `write-answers` guide (CAP-18).
    fn relevant_guide_topic(&self, _result: &Value) -> Option<&str> {
        Some("write-answers")
    }

    fn param_aliases(&self) -> crate::tools::param_alias::AliasMap {
        &[
            ("file_path", "path"),
            ("relative_path", "path"),
            ("file", "path"),
            ("name_path", "symbol"),
            ("content", "body"),
            // FR-11: the spellings agents sent for the replacement code in 34 failed calls
            // (29 sessions, 2026-10-12..11-10); the schema text "not code/new_body" did not stop them.
            ("code", "body"),
            ("new_body", "body"),
            ("new_code", "body"),
            ("new_source", "body"),
        ]
    }

    fn format_compact(&self, result: &Value) -> Option<String> {
        let mut base = if result.get("files_changed").is_some() {
            Some(format_rename_symbol(result))
        } else if result.get("removed_lines").is_some() {
            Some(format_remove_symbol(result))
        } else if result.get("replaced_lines").is_some() {
            Some(format_replace_symbol(result))
        } else if result.get("inserted_at_line").is_some() {
            Some(format_insert_code(result))
        } else {
            None
        };
        // A repaired (truncated) LSP range must reach the caller in the COMPACT
        // form too — a warning only present in the raw JSON is a silent fix.
        if let (Some(s), Some(w)) = (base.as_mut(), result["warning"].as_str()) {
            s.push('\n');
            s.push_str(w);
        }
        if let (Some(s), Some(names)) = (base.as_mut(), result["also_defined"].as_array()) {
            let names: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
            s.push_str(&format!(
                "\nalso defined outside the target: {}",
                names.join(", ")
            ));
        }
        if let (Some(s), Some(h)) = (base.as_mut(), result["hint"].as_str()) {
            s.push('\n');
            s.push_str(h);
        }
        if let (Some(s), Some(a)) = (base.as_mut(), result["advice"]["text"].as_str()) {
            s.push('\n');
            s.push_str(a);
        }
        base
    }

    async fn call(&self, input: Value, ctx: &ToolContext) -> anyhow::Result<Value> {
        crate::tools::write_progress::mark_before_write();
        // A replay (`path` is an `@ack_*` handle) swaps in the stored input, so it runs before
        // any parameter check.
        let input = crate::tools::maybe_replay_ack(ctx, input, "edit_code").await?;
        // `name_path` is an accepted alias, primarily via `Tool::param_aliases()`
        // below (`("name_path", "symbol")`), which `call_content` rewrites before
        // `call()` runs. This `require_str_param_or_hint` fallback is a SECOND,
        // redundant layer — kept only because direct-`call()` tests bypass
        // `call_content` entirely. `symbols` — the tool Iron Law 1 sends you to
        // first — calls this same address `name_path`, so the value gets copied
        // straight from that call into this one. Refusing the sibling's spelling made
        // the prescribed find-then-edit handoff cost a round-trip.
        // docs/issues/archive/2026-08-17-symbol-addressing-and-replacement-params-differ-across-sibling-edit-tools.md
        let name_path = crate::tools::require_str_param_or_hint(
            &input,
            "symbol",
            &["name_path"],
            "Name the symbol, e.g. symbol=\"MyStruct/my_method\" for a method or \
         symbol=\"my_fn\" for a free function. `name_path` is accepted as an alias \
         (that is symbols()' name for the same address).",
        )?;
        let rel_path = require_path_param(&input)?;
        // `action` indexes a different enum per tool, so the shared table has no entry.
        // The per-action requirements themselves are Class A, already in the schema
        // description via `required_for()`. BL-3 Class B.
        let action = crate::tools::require_str_param_or_hint(
            &input,
            "action",
            &[],
            "Pass the operation, e.g. action=\"replace\". One of: rename, remove, replace, \
     insert. `replace` and `insert` also require `body`; `rename` also requires \
     `new_name`.",
        )?;
        // Optional tie-breaker for two symbols whose name_paths are byte-identical
        // (two inherent impl blocks for one type, two #[cfg]-gated definitions).
        // No more specific name exists for those, so a line is the only key left.
        let at_line = input["at_line"].as_u64().map(|n| n as u32);

        let result = match action {
            "rename" => {
                let Some(new_name) = input["new_name"].as_str() else {
                    return Err(RecoverableError::new("action 'rename' requires 'new_name'").into());
                };
                let mut result = self.do_rename(ctx, name_path, rel_path, new_name).await?;
                // The symbol now answers to `new_name`; the old name path finds nothing.
                result["hint"] = json!(verify_callers_hint(
                    &renamed_name_path(name_path, new_name),
                    rel_path
                ));
                Ok(result)
            }
            "remove" => {
                if let Some(pending) = pending_out_of_root(ctx, &input, rel_path).await? {
                    return Ok(pending);
                }
                self.do_remove(ctx, name_path, rel_path, at_line).await
            }
            "replace" => {
                let Some(body) = body_param(&input) else {
                    // Message text held stable — usage.db classifies error families by
                    // this string. The recovery goes in the hint.
                    return Err(RecoverableError::with_hint(
                        "action 'replace' requires 'body'".to_string(),
                        BODY_PARAM_HINT.to_string(),
                    )
                    .into());
                };
                // Optional `attributes: Vec<String>` — when present (even if
                // empty) it overrides the body-leads-with-decorator heuristic
                // and replaces all outer attributes with the supplied list.
                // Empty array drops all attributes. Omitted (None) keeps the
                // default preserve-when-safe behavior. Closes U-19 + U-21
                // (codescout-usage-frictions tracker).
                let attributes: Option<Vec<String>> = match input.get("attributes") {
                    Some(Value::Array(arr)) => {
                        let mut out = Vec::with_capacity(arr.len());
                        for (i, v) in arr.iter().enumerate() {
                            let Some(s) = v.as_str() else {
                                return Err(RecoverableError::new(format!(
                                    "action 'replace': attributes[{i}] must be a string"
                                ))
                                .into());
                            };
                            out.push(s.to_string());
                        }
                        Some(out)
                    }
                    Some(Value::Null) | None => None,
                    Some(_) => {
                        return Err(RecoverableError::new(
                            "action 'replace': attributes must be an array of strings (or omitted)",
                        )
                        .into());
                    }
                };
                let reindent = reindent_param(&input)?;
                if let Some(pending) = pending_out_of_root(ctx, &input, rel_path).await? {
                    return Ok(pending);
                }
                // The callers text for `replace` is `advice`, set by `do_replace` only when
                // it is warranted; `hint` is left to the unverified-edit warning.
                self.do_replace(
                    ctx,
                    name_path,
                    rel_path,
                    body,
                    attributes.as_deref(),
                    at_line,
                    reindent,
                    crate::tools::parse_bool_param(&input["force"]),
                )
                .await
            }
            "insert" => {
                let Some(body) = body_param(&input) else {
                    return Err(RecoverableError::with_hint(
                        "action 'insert' requires 'body'".to_string(),
                        BODY_PARAM_HINT.to_string(),
                    )
                    .into());
                };
                let position = input["position"].as_str().unwrap_or("after");
                let reindent = reindent_param(&input)?;
                if let Some(pending) = pending_out_of_root(ctx, &input, rel_path).await? {
                    return Ok(pending);
                }
                self.do_insert(ctx, name_path, rel_path, body, position, at_line, reindent)
                    .await
            }
            _ => Err(RecoverableError::new(format!("unknown action '{action}'")).into()),
        }?;

        if action != "rename"
            && (result.get("removed_lines").is_some()
                || result.get("replaced_lines").is_some()
                || result.get("inserted_at_line").is_some())
        {
            if let Ok(root) = ctx
                .agent
                .require_project_root_for(ctx.workspace_override.as_deref())
                .await
            {
                let sid = ctx.caller_session_for_overlay();
                crate::librarian::kg::overlay::record_observed_edit_for_abs_path(
                    &root.join(rel_path),
                    name_path,
                    "edit_code",
                    sid.as_deref(),
                );
            }
        }

        Ok(result)
    }
}

/// The `pending_ack` envelope for a write outside the project root, or `None` when the path may
/// be written now. Nothing is written; replaying the handle in `path` approves the directory and
/// performs the edit, as for `edit_file` and `create_file`.
async fn pending_out_of_root(
    ctx: &ToolContext,
    input: &Value,
    rel_path: &str,
) -> anyhow::Result<Option<Value>> {
    match crate::tools::resolve_write_or_capture(ctx, "edit_code", input, rel_path).await? {
        crate::tools::WriteOutcome::Write(_) => Ok(None),
        crate::tools::WriteOutcome::Pending(envelope) => Ok(Some(envelope)),
    }
}

/// `rename` mints no handle: it refuses a file outside the project root with the reason that is
/// true of it, instead of the generic write refusal that points at a handle.
fn refuse_rename_outside_root(
    raw: &str,
    root: &std::path::Path,
    security: &crate::util::path_security::PathSecurityConfig,
    session_roots: &[std::path::PathBuf],
) -> anyhow::Result<()> {
    use crate::util::path_security::{classify_write_path, WritePathDecision};
    if matches!(
        classify_write_path(raw, root, security, session_roots),
        WritePathDecision::OutsideRoot { .. }
    ) {
        return Err(RecoverableError::with_hint(
            format!("rename refused: '{raw}' is outside the project root"),
            "rename works on files inside the project root only.",
        )
        .into());
    }
    Ok(())
}

/// The `hint` a successful `rename` or `replace` carries: the `references(...)` call that checks
/// the symbol's callers.
///
/// It is text a caller copies and runs, and both arguments are strings the caller gave (a path with
/// a `"` or `\` in it, or a symbol name), so each is written as a JSON string literal
/// ([`crate::util::text::json_quote`]) rather than between two raw quotes.
pub(super) fn verify_callers_hint(name_path: &str, rel_path: &str) -> String {
    format!(
        "verify callers: references(symbol={}, path={})",
        crate::util::text::json_quote(name_path),
        crate::util::text::json_quote(rel_path)
    )
}

/// Set `response["advice"]` when there is advice. Never touches `hint`: a `replace` that already
/// carries a safety warning there (the edit was written but not verified) keeps it.
pub(super) fn attach_advice(response: &mut Value, advice: Option<Value>) {
    if let Some(advice) = advice {
        response["advice"] = advice;
    }
}
/// The checks a `replace` or `remove` ran and passed. `Clean` means the file did not regress
/// and no symbol was dropped; `Unverified` means the symbol extraction failed, so only the
/// answer's `corruption_check: "skipped"` speaks. Every other verdict rolled the write back and
/// never reaches an answer. `symbols_known` is true when the AST of the file existed before and
/// after the write: `Clean` without it means nothing was compared. `syntax` is listed only for
/// a file whose grammar parsed it after the write (see `write_report::syntax_checked`).
pub(super) fn checked_for(
    verdict: &CorruptionVerdict,
    path: &std::path::Path,
    after: &str,
    symbols_known: bool,
) -> Vec<Check> {
    if *verdict != CorruptionVerdict::Clean {
        return Vec::new();
    }
    let mut checked = syntax_checked(path, after);
    if symbols_known {
        checked.push(Check::Symbols);
    }
    checked
}

/// Write `lines` (the ranges of the file as it stands after the write that differ from
/// `before`) and `checked` onto a success answer. A read failure names no lines.
fn annotate_write(
    response: Value,
    before: &str,
    path: &std::path::Path,
    verdict: &CorruptionVerdict,
    symbols_known: bool,
) -> Value {
    let after = std::fs::read_to_string(path).unwrap_or_default();
    let checked = checked_for(verdict, path, &after, symbols_known);
    annotate(response, changed_lines(before, &after), &checked)
}

/// Finish a `replace` response: mark an unverified edit, then attach the callers advice.
///
/// Kept as one function because both steps write next to the single-valued `hint`, and the
/// order is the contract: `Unverified` sets `hint`, `attach_advice` must leave it alone
/// (bug `b2eaa51eba0cec2a`). The verdict cannot be forced through a real file, so this is
/// where a test can reach it.
pub(super) fn finish_replace_response(
    response: &mut Value,
    verdict: &CorruptionVerdict,
    extract_err: Option<String>,
    advice: Option<Value>,
) {
    // The write succeeded but the dropped-symbol / dropped-sibling checks could
    // not run. Say so — the previous code reported a bare "ok" here, which read
    // as "verified clean" when nothing had actually been verified.
    if *verdict == CorruptionVerdict::Unverified {
        response["corruption_check"] = json!("skipped");
        response["corruption_check_error"] =
            json!(extract_err.unwrap_or_else(|| "post-edit symbol extraction failed".to_string()));
        response["hint"] = json!(
            "The edit was written but NOT verified against dropped symbols. \
             Re-read the file with symbols(path) to confirm it is intact."
        );
    }
    attach_advice(response, advice);
}

/// The name path `name_path` has after a rename to `new_name`: its last `/` segment replaced.
/// `"Agent/old"`, `"new"` gives `"Agent/new"`; a path with no `/` is just `new_name`.
pub(super) fn renamed_name_path(name_path: &str, new_name: &str) -> String {
    match name_path.rfind('/') {
        Some(at) => format!("{}{new_name}", &name_path[..=at]),
        None => new_name.to_string(),
    }
}

/// The new name of a rename must be an identifier of the file's language. The language
/// server was the only check, and for Python it accepts `class`, `1x` and the empty name,
/// writes them, and leaves a file that no longer parses. Albert's finding A-007.
///
/// Only the languages whose identifier rules are known are checked. For the others an empty
/// name is still refused and anything else is left to the language server, because some of
/// them allow names this check would refuse (Kotlin backtick names, C# `@` names).
pub(crate) fn validate_rename_target(new_name: &str, lang: &str) -> Result<(), RecoverableError> {
    if new_name.trim().is_empty() {
        return Err(RecoverableError::with_hint(
            "new_name is empty",
            "Pass the identifier the symbol should have, for example new_name=\"parse_config\".",
        ));
    }
    // (allows `$`, allows a `r#` raw prefix, keywords that cannot name a symbol)
    let (dollar, raw_prefix, keywords): (bool, bool, &[&str]) = match lang {
        "python" => (false, false, PYTHON_KEYWORDS),
        // rust-analyzer writes a keyword as a raw identifier (`r#fn`), which is valid code.
        "rust" => (false, true, &[]),
        "go" => (false, false, &[]),
        "java" | "javascript" | "javascriptreact" | "typescript" | "typescriptreact" => {
            (true, false, &[])
        }
        _ => return Ok(()),
    };
    let ident = if raw_prefix {
        new_name.strip_prefix("r#").unwrap_or(new_name)
    } else {
        new_name
    };
    let mut chars = ident.chars();
    let first_ok = chars
        .next()
        .is_some_and(|c| c.is_alphabetic() || c == '_' || (dollar && c == '$'));
    let rest_ok = chars.all(|c| c.is_alphanumeric() || c == '_' || (dollar && c == '$'));
    if !first_ok || !rest_ok {
        return Err(RecoverableError::with_hint(
            format!("new_name '{new_name}' is not a valid {lang} identifier"),
            "Use letters, digits and underscores, and do not start with a digit.",
        ));
    }
    if keywords.contains(&ident) {
        return Err(RecoverableError::with_hint(
            format!("new_name '{new_name}' is a {lang} keyword and cannot name a symbol"),
            "Choose another name. Nothing was written.",
        ));
    }
    Ok(())
}

/// Python's reserved words (`keyword.kwlist`): none of them can name a function, class or
/// variable, and a rename to one writes a file that no longer parses.
const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

/// What a removal left behind: source files that still name the removed symbol. `None` when
/// no source file does. Documentation and config files that mention the name are expected
/// and do not make a removal incomplete. Albert's finding A-006.
pub(crate) fn remove_leftover_report(
    name: &str,
    matches: &[crate::symbol::edit::TextualMatch],
) -> Option<Value> {
    let source_files: Vec<&str> = matches
        .iter()
        .filter(|m| m.kind == "source")
        .map(|m| m.file.as_str())
        .collect();
    if source_files.is_empty() {
        return None;
    }
    let remaining: Vec<Value> = matches
        .iter()
        .map(|m| {
            json!({
                "file": m.file,
                "lines": m.lines,
                "previews": m.previews,
                "occurrence_count": m.occurrence_count,
                "kind": m.kind,
            })
        })
        .collect();
    Some(json!({
        "remaining_references": remaining,
        "completeness_warning": format!(
            "`{name}` was removed, but {} source file(s) still name it: {}. \
             Those references no longer resolve and the code that holds them may not build or \
             import. Update or remove them, or restore the symbol with git.",
            source_files.len(),
            source_files.join(", ")
        ),
    }))
}

/// Rollback message for a `replace` whose body declares a DIFFERENT symbol than the target.
///
/// `appeared` is the name path the post-edit AST gained (`CorruptionVerdict::TargetRenamed`),
/// which is a full path for a nested symbol (`Agent/new`), not a bare name.
///
/// Wording of the message is load-bearing for telemetry: `usage::db::normalize_err_family`
/// files a message that starts `edit_code replace(` and contains `) was given a complete
/// declaration, but it declares ` under `replace_would_rename`.
pub(crate) fn replace_would_rename_reason(
    name_path: &str,
    rel_path: &str,
    appeared: &str,
) -> (String, String) {
    // `appeared` is a name path for a nested symbol: `rename` takes its last segment only,
    // and the new symbol is addressed in the caller's own form, not the AST's.
    let new_leaf = appeared.rsplit('/').next().unwrap_or(appeared);
    let new_name_path = renamed_name_path(name_path, new_leaf);
    (
        format!(
            "edit_code replace('{name_path}') was given a complete declaration, but it \
             declares `{appeared}` instead of `{name_path}`. `replace` cannot rename — \
             applying this would have removed `{name_path}` and added a different \
             symbol. File restored."
        ),
        format!(
            "To rename and change the body, send two calls in order: (1) \
             edit_code(action=\"rename\", symbol=\"{name_path}\", path=\"{rel_path}\", \
             new_name=\"{new_leaf}\"), then (2) edit_code(action=\"replace\", \
             symbol=\"{new_name_path}\", path=\"{rel_path}\", body=<the declaration you \
             just sent>). To replace only the body, keep the declared name identical \
             to `symbol`."
        ),
    )
}
/// Rollback message for a `replace` whose body declares SEVERAL symbols and none of them is the
/// target (`CorruptionVerdict::TargetReplacedBySeveral`).
///
/// Wording of the message is load-bearing for telemetry: `usage::db::normalize_err_family` reads
/// it. The hint is built per call so the caller can send its calls as they stand.
pub(crate) fn replace_by_several_reason(
    name_path: &str,
    rel_path: &str,
    new_names: &[String],
) -> (String, String) {
    (
        format!(
            "edit_code replace('{name_path}') was given a body that declares {} \
             symbols ({}) and none of them is `{name_path}`. `replace` swaps one \
             symbol for one symbol and keeps its name. File restored.",
            new_names.len(),
            new_names
                .iter()
                .map(|n| format!("`{n}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!(
            "To keep `{name_path}`, send two calls in order: (1) \
             edit_code(action=\"replace\", symbol=\"{name_path}\", path=\"{rel_path}\", \
             body=<only the declaration of `{name_path}`, under its own name>), then (2) \
             edit_code(action=\"insert\", symbol=\"{name_path}\", path=\"{rel_path}\", \
             position=\"after\", body=<the other declarations>). To rename it instead, \
             use edit_code(action=\"rename\", symbol=\"{name_path}\", path=\"{rel_path}\", \
             new_name=<the new name>)."
        ),
    )
}

/// A rollback reason with the hint owned: lets the arms that return a `&'static str` hint
/// share a `match` with `replace_would_rename_reason`, whose hint is built per call.
fn owned_hint((message, hint): (String, &'static str)) -> (String, String) {
    (message, hint.to_string())
}

/// Rollback message for a `replace` whose re-parse lost sibling symbols.
///
/// `syntax_regressed` is whether the file parsed before the edit and does not after it.
/// It is passed in because `corruption_verdict` ranks the name-set checks above it, so
/// the verdict alone cannot say which of two causes fired. When the file stopped parsing,
/// the replacement body is the first suspect: the caller wrote it, and a parse failure can
/// hide every symbol after the break. The range stays named second, because a real
/// overshoot can also break the parse.
///
/// **The flag being false does NOT clear the body.** Measured 2026-09-30: it is false for
/// the double-indented body that started this (a Python dedent to a level no enclosing
/// block has), because tree-sitter-python does not flag indentation errors. So the
/// `false` branch ranks the body first too, and names the range only as the fallback.
/// See `docs/issues/archive/2026-09-30-edit-code-syntax-guard-accepts-python-indentation-errors-tree-sitter-does-not-flag.md`.
///
/// Wording is load-bearing for telemetry: `usage::db::normalize_err_family` files a
/// message containing `dropped sibling` under `replace_dropped_sibling` and one
/// containing `left the file syntactically invalid` under `edit_would_break_syntax`.
pub(crate) fn replace_siblings_dropped_reason(
    name_path: &str,
    dropped: &[String],
    syntax_regressed: bool,
) -> (String, &'static str) {
    if syntax_regressed {
        return (
            format!(
                "edit_code replace('{name_path}') left the file syntactically invalid — it \
                 parsed before this edit and does not parse after it — and these symbols \
                 were lost along with the parse: {}. Check the replacement body first, since \
                 a parse failure can hide every symbol after it: its indentation against the \
                 symbol's column, and unclosed brackets or quotes. If the body is sound, the \
                 range may have overshot into adjacent code. File restored.",
                dropped.join(", ")
            ),
            "Check the replacement body first: its indentation against the symbol's \
             column, and balanced brackets and quotes. symbols(name=..., \
             include_body=true) shows the declaration as it stands, and refreshing the \
             index will not change this result. Only if the body is sound, refresh with \
             symbols(path) and narrow the edit via edit_file with unique anchors.",
        );
    }
    (
        format!(
            "edit_code replace('{name_path}') would have dropped sibling symbols: {}. \
             The cause is not determined by the syntax check, so check the replacement body \
             first: its indentation against the symbol's column (Python's grammar accepts \
             some mis-indentation without failing to parse, yet the symbols after it are \
             lost), and unclosed brackets or quotes. If the body is sound, the range may \
             have overshot into adjacent code (likely a stale LSP range). File restored.",
            dropped.join(", ")
        ),
        "Check the replacement body first: its indentation against the symbol's \
         column, and balanced brackets and quotes. symbols(name=..., \
         include_body=true) shows the declaration as it stands. If the body is sound, \
         refresh with symbols(path) and retry, or narrow the edit via edit_file with \
         unique anchors.",
    )
}

/// Rollback message for a `replace` that left the file unparseable with no symbol lost.
///
/// In `replace` the caller supplied the body, so it is the first suspect and the range
/// the second; the old text asserted only the range. `remove` takes no body, so its own
/// message keeps the range wording.
pub(crate) fn replace_syntax_broken_reason(name_path: &str) -> (String, &'static str) {
    (
        format!(
            "edit_code('{name_path}') left the file syntactically invalid — it \
             parsed before this edit and does not parse after it. No symbol was \
             lost. Check the replacement body first: its indentation against the \
             symbol's column, and unclosed brackets or quotes. If the body is sound, \
             the edit most likely overshot into adjacent code and took a delimiter \
             with it. File restored."
        ),
        "Check the replacement body first: its indentation against the symbol's \
         column, and balanced brackets and quotes. If it is sound, re-read with \
         symbols(path) to refresh the ranges, then retry; if the range still looks \
         wrong, narrow the edit via edit_file with unique anchors. Serialize write \
         calls — parallel edit_code writes in one block can leave the LSP with a \
         stale view (BUG-021).",
    )
}

/// Read the optional `reindent` switch: `true` (the default) re-bases a body onto the target
/// symbol's column, `false` splices it exactly as the caller wrote it.
///
/// An absent or null value is the default. A value that is present and cannot be read as a
/// boolean is REFUSED rather than defaulted: `optional_bool_param` reads an unreadable value
/// as absent, and for a switch whose whole purpose is "do not touch my layout" a typo that
/// silently means "do touch it" is exactly the failure the switch exists to prevent.
fn reindent_param(input: &Value) -> Result<bool, RecoverableError> {
    match input.get("reindent") {
        None | Some(Value::Null) => Ok(true),
        Some(raw) => optional_bool_param(input, "reindent").ok_or_else(|| {
            RecoverableError::with_hint(
                format!("'reindent' must be true or false, got {raw}"),
                "Pass reindent=false to keep your body's indentation exactly as written, or \
                 omit it to have the body re-based onto the target symbol's column.",
            )
        }),
    }
}

/// Re-base `body` onto `target_base`, or return it untouched when the caller turned
/// re-basing off. The one place the three splice sites ask the question, so they cannot
/// disagree about it.
fn rebase_body(body: &str, target_base: &str, reindent: bool) -> String {
    if reindent {
        reindent_to(body, target_base)
    } else {
        body.to_string()
    }
}
/// Refusal text for a body whose inner indentation is in a different unit from the file's, when
/// converting it would be a guess. `why` says which guess.
///
/// Returns `(message, hint)` so a test can read both without a live tool call. The hint names the
/// file's own unit as the repair and `reindent=false` as the way to take the layout into one's
/// own hands — a caller who reads "wrong unit" can act on either, which is the question a
/// refusal has to be answerable by.
pub(crate) fn indent_unit_refusal(
    action: &str,
    label: &str,
    conflict: &UnitConflict,
    why: &str,
) -> (String, String) {
    let (body, file) = (conflict.body.name(), conflict.file.name());
    (
        format!(
            "edit_code {action}('{label}') was given a body indented with {body}, but this \
             symbol's file indents with {file}; re-basing it onto the symbol's column would \
             leave one block indented with both, and it was not converted because {why}. \
             Not written."
        ),
        format!(
            "Indent the body with the file's own unit ({file}) and retry. To splice the body \
             exactly as written instead, pass reindent=false — the syntax check still applies. \
             symbols(name=..., include_body=true) shows the declaration as it stands."
        ),
    )
}

/// [`rebase_body`], first converting the body to the file's indentation unit when the re-base
/// would otherwise leave one block indented with both tabs and spaces.
///
/// The operator's ruling (2026-09-30) is to convert rather than refuse, with three points left to
/// the implementation, each answered from the file and never assumed: how many spaces a tab
/// stands for (the width `file_indent` reads from the file), what to do in a file that already
/// mixes units (nothing to convert to, so refuse), and string literal interiors (left as they
/// are, by the same mask the shift uses). Where the file or the body leaves the conversion a
/// guess, this refuses with the reason. A conversion that happens is returned as a note so the
/// caller is told, not surprised.
///
/// Asked only when `reindent` is on: with it off the body is spliced as written, and the
/// caller has taken the layout into their own hands. The repair closure in `do_insert` keeps
/// calling [`rebase_body`] directly, because it cannot return an error and its input is the
/// body that already passed this check before its escapes were decoded.
fn checked_rebase(
    body: &str,
    target_base: &str,
    reindent: bool,
    action: &str,
    label: &str,
    file_lines: &[&str],
) -> Result<(String, Option<String>), RecoverableError> {
    if reindent {
        if let Some(conflict) = indent_unit_conflict(body, target_base) {
            let refuse = |why: &str| {
                let (message, hint) = indent_unit_refusal(action, label, &conflict, why);
                RecoverableError::with_hint(message, hint)
            };
            let Some(file) = file_indent(file_lines) else {
                return Err(refuse(
                    "the file does not settle one indentation unit (it mixes tabs and spaces, \
                     or shows no firm width)",
                ));
            };
            return match convert_indent_unit(body, file) {
                Some(converted) => {
                    let note = format!(
                        "body re-indented from {} to {} to match the file",
                        conflict.body.name(),
                        file.describe()
                    );
                    Ok((rebase_body(&converted, target_base, true), Some(note)))
                }
                _ => Err(refuse(
                    "the body's own indentation cannot be converted without guessing (a line \
                     that mixes tabs and spaces, or no clear step)",
                )),
            };
        }
    }
    Ok((rebase_body(body, target_base, reindent), None))
}

impl EditCode {
    /// Did the rename reach only the declaration, while other source files still name the
    /// symbol?
    ///
    /// True is the disagreement, not a certainty: the LSP resolving nothing outside the
    /// declaration file means either the symbol genuinely has no external users, or the
    /// language server did not resolve its cross-file references. `text_sweep` cannot tell
    /// those apart — but it can say that other *source* files spell the name, which in the
    /// second case is a tree that no longer builds.
    ///
    /// Two things this deliberately does NOT do, each of which was considered:
    ///
    /// * It does not fire on source matches alone. `TextualMatch::kind` classifies the FILE,
    ///   not the occurrence, so a comment mentioning the name inside a `.rs` file is
    ///   `kind: "source"` (`text_sweep_finds_matches_in_comments_and_docs`). Gating on that
    ///   would refuse a rename because a docstring says the word.
    /// * It does not widen the rename to cover them. Renaming every `kind: "source"` match
    ///   would rewrite comments and any unrelated symbol sharing the name — a silent
    ///   over-reach in place of a silent under-reach.
    ///
    /// The rule is `references`' own `completeness_warning` (`src/tools/symbol/references.rs`)
    /// applied to the write path, which had strictly more information and said nothing.
    /// See `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md`.
    pub(super) fn rename_under_reached(
        lsp_files: &std::collections::HashSet<PathBuf>,
        declaration: &std::path::Path,
        textual: &[crate::symbol::edit::TextualMatch],
    ) -> bool {
        lsp_files.iter().all(|p| p == declaration) && textual.iter().any(|m| m.kind == "source")
    }

    async fn do_rename(
        &self,
        ctx: &ToolContext,
        name_path: &str,
        rel_path: &str,
        new_name: &str,
    ) -> anyhow::Result<Value> {
        {
            let root = ctx
                .agent
                .require_project_root_for(ctx.workspace_override.as_deref())
                .await?;
            let security = ctx
                .agent
                .security_config_for(ctx.workspace_override.as_deref())
                .await;
            let session_roots = ctx
                .agent
                .session_write_roots_snapshot_for(ctx.workspace_override.as_deref())
                .await;
            refuse_rename_outside_root(rel_path, &root, &security, &session_roots)?;
        }
        let full_path =
            resolve_write_path_for(&ctx.agent, ctx.workspace_override.as_deref(), rel_path).await?;
        guard_not_markdown(&full_path)?;
        let (client, lang) = get_lsp_client(
            &ctx.agent,
            &*ctx.lsp,
            &full_path,
            ctx.workspace_override.as_deref(),
        )
        .await?;

        // The language server is the only other check on `new_name`, and for Python it writes
        // `class` and `1x`. Albert's finding A-007.
        validate_rename_target(new_name, &lang)?;

        let symbols = client.document_symbols(&full_path, &lang).await?;
        let sym = find_unique_symbol_by_name_path(&symbols, name_path)?;

        let edit = client
            .rename(&full_path, sym.start_line, sym.start_col, new_name, &lang)
            .await?;

        let root = ctx
            .agent
            .require_project_root_for(ctx.workspace_override.as_deref())
            .await?;
        let security = ctx
            .agent
            .security_config_for(ctx.workspace_override.as_deref())
            .await;
        let session_roots = ctx
            .agent
            .session_write_roots_snapshot_for(ctx.workspace_override.as_deref())
            .await;
        let mut lsp_files: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();

        struct PlannedWrite {
            path: PathBuf,
            pre_image: String,
            new_content: String,
            edit_count: usize,
        }
        let mut plan: Vec<PlannedWrite> = Vec::new();
        let plan_path = |path: PathBuf,
                         plain_edits: Vec<lsp_types::TextEdit>,
                         plan: &mut Vec<PlannedWrite>|
         -> anyhow::Result<()> {
            if plan.iter().any(|p| p.path == path) {
                return Ok(());
            }
            let path_str = path
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("non-UTF8 path from LSP: {:?}", path))?;
            refuse_rename_outside_root(path_str, &root, &security, &session_roots)?;
            crate::util::path_security::validate_write_path(
                path_str,
                &root,
                &security,
                &session_roots,
            )?;
            // This loop's `fs::write` FOLLOWS a leaf link, which no other `edit_code` action does. The
            // classifier above asks the deny list of the link's end but the ROOTS only of the link's
            // own location, so THIS look is the only check that the end is inside a write root: the
            // resolved target must itself be writable. Delete it and a rename writes through an
            // in-root link to anywhere the deny list does not name. (A dangling link is refused here
            // too, but the pre-image read below would fail on it anyway.)
            // A link whose end is outside the root gets the rename refusal, not the generic write
            // refusal (which points at a handle rename does not mint).
            if let Ok(end) = std::fs::canonicalize(&path) {
                if end != path {
                    if let Some(end_str) = end.to_str() {
                        refuse_rename_outside_root(end_str, &root, &security, &session_roots)
                            .map_err(|e| {
                                RecoverableError::with_hint(
                                    format!(
                                        "{} — reached through the symbolic link '{}'",
                                        e,
                                        path.display()
                                    ),
                                    "rename works on files inside the project root only.",
                                )
                            })?;
                    }
                }
            }
            crate::fs::validate_leaf_link_target(
                &path,
                &root,
                &security,
                &session_roots,
                crate::fs::LinkTarget::Writable,
            )?;
            let pre_image = std::fs::read_to_string(&path)?;
            let new_content = apply_text_edits(&pre_image, &plain_edits);
            let edit_count = plain_edits.len();
            plan.push(PlannedWrite {
                path,
                pre_image,
                new_content,
                edit_count,
            });
            Ok(())
        };

        if let Some(changes) = &edit.changes {
            for (uri, edits) in changes {
                let Some(path) = uri_to_path(uri.as_str()) else {
                    continue;
                };
                plan_path(path, edits.clone(), &mut plan)?;
            }
        }

        if let Some(doc_changes) = &edit.document_changes {
            let operations: Vec<&lsp_types::DocumentChangeOperation> = match doc_changes {
                lsp_types::DocumentChanges::Edits(edits) => {
                    for text_edit in edits {
                        let Some(path) = uri_to_path(text_edit.text_document.uri.as_str()) else {
                            continue;
                        };
                        let plain_edits: Vec<lsp_types::TextEdit> = text_edit
                            .edits
                            .iter()
                            .map(|e| match e {
                                lsp_types::OneOf::Left(te) => te.clone(),
                                lsp_types::OneOf::Right(ate) => ate.text_edit.clone(),
                            })
                            .collect();
                        plan_path(path, plain_edits, &mut plan)?;
                    }
                    vec![]
                }
                lsp_types::DocumentChanges::Operations(ops) => ops.iter().collect(),
            };
            for change in operations {
                if let lsp_types::DocumentChangeOperation::Edit(text_edit) = change {
                    let Some(path) = uri_to_path(text_edit.text_document.uri.as_str()) else {
                        continue;
                    };
                    let plain_edits: Vec<lsp_types::TextEdit> = text_edit
                        .edits
                        .iter()
                        .map(|e| match e {
                            lsp_types::OneOf::Left(te) => te.clone(),
                            lsp_types::OneOf::Right(ate) => ate.text_edit.clone(),
                        })
                        .collect();
                    plan_path(path, plain_edits, &mut plan)?;
                }
            }
        }

        let mut files_changed = 0usize;
        let mut total_edits = 0usize;
        if !plan.is_empty() {
            crate::tools::write_progress::mark_writing();
        }
        for (i, planned) in plan.iter().enumerate() {
            if let Err(e) = std::fs::write(&planned.path, &planned.new_content) {
                let mut dirty: Vec<String> = Vec::new();
                for prev in plan.iter().take(i) {
                    if let Err(restore_err) = std::fs::write(&prev.path, &prev.pre_image) {
                        tracing::error!(
                            "rename rollback failed for {:?}: {}",
                            prev.path,
                            restore_err,
                        );
                        dirty.push(prev.path.display().to_string());
                    }
                }
                if dirty.is_empty() {
                    anyhow::bail!(
                        "write failed for {:?}: {} (previous {} file(s) restored)",
                        planned.path,
                        e,
                        i,
                    );
                } else {
                    anyhow::bail!(
                        "write failed for {:?}: {}; rollback ALSO failed for: {} \
                         — these files are now in an inconsistent state and need \
                         manual review",
                        planned.path,
                        e,
                        dirty.join(", "),
                    );
                }
            }
            lsp_files.insert(planned.path.clone());
            files_changed += 1;
            total_edits += planned.edit_count;
        }
        if !plan.is_empty() {
            crate::tools::write_progress::mark_written();
        }

        for path in &lsp_files {
            ctx.lsp.notify_file_changed(path).await;
            ctx.agent
                .mark_file_dirty_for(ctx.workspace_override.as_deref(), path.clone())
                .await;
        }
        if !lsp_files.is_empty() {
            let sid = ctx.caller_session_for_overlay();
            let recorded_sym = renamed_name_path(name_path, new_name);
            for path in &lsp_files {
                let sym = if *path == full_path {
                    recorded_sym.as_str()
                } else {
                    ""
                };
                crate::librarian::kg::overlay::record_observed_edit_for_abs_path(
                    path,
                    sym,
                    "edit_code",
                    sid.as_deref(),
                );
            }
        }

        let mut corruption_hints: Vec<Value> = vec![];
        if new_name.len() >= 4 {
            if let Ok(embedded_re) =
                regex::Regex::new(&format!(r"[a-zA-Z0-9]{}", regex::escape(new_name)))
            {
                for path in &lsp_files {
                    let Ok(content) = std::fs::read_to_string(path) else {
                        continue;
                    };
                    let rel = crate::util::fs::relative_display_path(path, &root);
                    let mut flagged_lines: Vec<u32> = vec![];
                    let mut previews: Vec<String> = vec![];
                    for (i, line) in content.lines().enumerate() {
                        if embedded_re.is_match(line) {
                            flagged_lines.push((i + 1) as u32);
                            if previews.len() < 3 {
                                previews.push(line.trim().to_string());
                            }
                        }
                    }
                    if !flagged_lines.is_empty() {
                        corruption_hints.push(json!({
                            "file": rel,
                            "lines": flagged_lines,
                            "previews": previews,
                        }));
                    }
                }
            }
        }

        let old_name_str = name_path.rsplit('/').next().unwrap_or(name_path);
        let (textual, sweep_skipped, sweep_skip_reason, textual_files_total) =
            if old_name_str.len() < 4 {
                (
                    vec![],
                    true,
                    Some(format!(
                        "name too short ({} chars, minimum 4)",
                        old_name_str.len()
                    )),
                    0,
                )
            } else {
                let display_root = root.clone();
                // The walk covers the tree that holds the edited file: for a file in a linked
                // worktree that is the worktree, which `.worktrees` hides from a walk of the project.
                let sweep_root = crate::util::path_security::lsp_root_for(&root, &full_path);
                let sweep_name = old_name_str.to_string();
                let sweep_files = lsp_files.clone();
                let sweep_result = tokio::task::spawn_blocking(move || {
                    text_sweep_in_tree(&display_root, &sweep_root, &sweep_name, &sweep_files, 20, 2)
                })
                .await;
                match sweep_result {
                    Ok(Ok((matches, total_files))) => (matches, false, None::<String>, total_files),
                    Ok(Err(e)) => {
                        tracing::warn!("text sweep after rename failed: {e}");
                        (vec![], false, Some(format!("sweep error: {e}")), 0)
                    }
                    Err(join_err) => {
                        tracing::warn!("text sweep task join failed: {join_err}");
                        (
                            vec![],
                            false,
                            Some(format!("sweep task failed: {join_err}")),
                            0,
                        )
                    }
                }
            };

        let textual_total: usize = textual.iter().map(|m| m.occurrence_count).sum();

        // Did the rename actually reach the callers?
        //
        // The LSP resolving nothing outside the declaration file means one of two things:
        // the symbol genuinely has no external users, or the language server does not
        // resolve cross-file references for it — measured and reproducible on Kotlin for a
        // top-level `object`, with the tree compiling green in the same session. The sweep
        // cannot tell those apart. It CAN tell that other *source* files name the symbol,
        // and in the second case those files no longer compile.
        //
        // This is the rule `references` already applies on the read path (its
        // `completeness_warning`, `src/tools/symbol/references.rs`). The write path had
        // strictly more information in hand — the sweep, already classified — and returned
        // a bare `status: "ok"`. Porting the rule, not inventing one.
        //
        // Deliberately NOT gated on "any source match": `kind` classifies the FILE, not the
        // occurrence, so a comment mentioning the name in a .rs file is `kind: "source"`
        // (see `text_sweep_finds_matches_in_comments_and_docs`). Gating on that would fire
        // on a docstring. The narrow signal is the *disagreement*: LSP reached nothing
        // outside the declaration while source files say otherwise.
        //
        // Nor is the rename widened to cover them. Same reason: renaming every
        // `kind: "source"` match would rewrite comments and any unrelated symbol that
        // happens to share the name — trading a silent under-reach for a silent over-reach.
        // The writes below already landed; what was wrong was calling that a success.
        //
        // See `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md`.
        let under_reached = Self::rename_under_reached(&lsp_files, &full_path, &textual);
        let uncovered_sources: Vec<String> = textual
            .iter()
            .filter(|m| m.kind == "source")
            .map(|m| m.file.clone())
            .collect();

        // `text_sweep` skips the files the language server edited, so a comment or string that
        // still held the old name in an edited file was never counted, and the reply read
        // "nothing else mentions it". Look in those files too, after the writes. These matches
        // are kept out of `under_reached` and `uncovered_sources` above: a leftover in a file
        // the rename DID reach is not evidence that the rename missed a caller. Albert's
        // finding A-008.
        let mut textual = textual;
        let mut textual_files_total = textual_files_total;
        let mut textual_total = textual_total;
        if !sweep_skipped {
            let edited_root = root.clone();
            let edited_name = old_name_str.to_string();
            let edited_files = lsp_files.clone();
            let left = tokio::task::spawn_blocking(move || {
                crate::symbol::edit::text_sweep_in_files(
                    &edited_root,
                    &edited_name,
                    &edited_files,
                    2,
                )
            })
            .await;
            match left {
                Ok(Ok(left)) => {
                    textual_files_total += left.len();
                    textual_total += left.iter().map(|m| m.occurrence_count).sum::<usize>();
                    textual.extend(left);
                }
                Ok(Err(e)) => tracing::warn!("sweep of the edited files after rename failed: {e}"),
                Err(e) => tracing::warn!("sweep task of the edited files failed: {e}"),
            }
        }
        let textual_shown = textual.len();

        let textual_json: Vec<Value> = textual
            .into_iter()
            .map(|m| {
                json!({
                    "file": m.file,
                    "lines": m.lines,
                    "previews": m.previews,
                    "occurrence_count": m.occurrence_count,
                    "kind": m.kind,
                })
            })
            .collect();

        let mut result = json!({
            "status": if under_reached { "incomplete" } else { "ok" },
            "old_name": old_name_str,
            "new_name": new_name,
            "files_changed": files_changed,
            "total_edits": total_edits,
            "textual_matches": textual_json,
            "textual_match_count": textual_total,
            "textual_matches_shown": textual_shown,
            "textual_files_total": textual_files_total,
            "textual_files_truncated": textual_files_total > textual_shown,
            "sweep_skipped": sweep_skipped,
            // The old hint pointed only at OVER-reach — string literals and comments inside
            // the files that changed. The failure that actually breaks a build is the
            // opposite one, in the files that did NOT change, and a caller following the
            // old text verifies the single edited file and concludes the rename is sound.
            // Name the under-reach first when it is present.
            "verify_hint": if under_reached {
                "INCOMPLETE: the rename edited only the declaration file, but source files listed \
                 in `completeness_warning` still reference the old name — they will not compile. \
                 Rename those occurrences too, then build. (The usual caution about over-reach \
                 into string literals and comments still applies to the file that did change.)"
            } else {
                "LSP rename may match occurrences inside string literals, comments, or macro arguments. Verify each changed file is still valid (e.g. cargo check / tsc --noEmit)."
            },
        });
        if under_reached {
            let shown = uncovered_sources
                .iter()
                .take(4)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let more = uncovered_sources.len().saturating_sub(4);
            result["completeness_warning"] = json!(format!(
                "the LSP resolved no reference outside the declaration file, so only that file \
                 was renamed — but `{old_name_str}` appears as a whole word in {n} other source \
                 file(s): {shown}{extra}. Either the symbol is genuinely unused and those are \
                 comments, or the language server under-reported and the tree no longer builds. \
                 Check with grep(pattern, whole_word=true) before treating this rename \
                 as done.",
                n = uncovered_sources.len(),
                extra = if more > 0 {
                    format!(" (+{more} more)")
                } else {
                    String::new()
                },
            ));
            result["uncovered_source_files"] = json!(uncovered_sources);
            crate::usage::completeness_cause::record(Cause::RenameDeclarationOnly);
        }
        if !corruption_hints.is_empty() {
            result["corruption_warning"] = json!(
                "new_name appears immediately after an alphanumeric character in the files \
                 below — the LSP may have applied an edit at the wrong column. Inspect \
                 these lines and run a build check (e.g. cargo check) before proceeding."
            );
            result["corruption_hints"] = json!(corruption_hints);
        }
        if let Some(reason) = sweep_skip_reason {
            result["sweep_skip_reason"] = json!(reason);
        }
        Ok(result)
    }

    async fn do_remove(
        &self,
        ctx: &ToolContext,
        name_path: &str,
        rel_path: &str,
        at_line: Option<u32>,
    ) -> anyhow::Result<Value> {
        let full_path =
            resolve_write_path_for(&ctx.agent, ctx.workspace_override.as_deref(), rel_path).await?;
        guard_not_markdown(&full_path)?;
        let (client, lang) = get_lsp_client(
            &ctx.agent,
            &*ctx.lsp,
            &full_path,
            ctx.workspace_override.as_deref(),
        )
        .await?;

        let (sym, symbols, range_repair) =
            fetch_validated_symbol(&client, &full_path, &lang, name_path, at_line).await?;

        let content = std::fs::read_to_string(&full_path)?;
        let lines: Vec<&str> = content.lines().collect();

        let start0 = editing_start_line(&sym, &lines);
        let end0 = (editing_end_line(&sym) as usize + 1).min(lines.len());

        let (start, end) = if let Some(parent) = find_parent_symbol(&symbols, &sym.name_path) {
            let parent_body_start = parent.start_line as usize + 1;
            // `+ 1`: parent.end_line is the last line the parent node SPANS
            // (inclusive). For dedent-delimited languages (Python, ...) that is the
            // last child's last body line, so the first line NOT in the parent body
            // is `end_line + 1`. A bare `end_line` clamped a replace/remove of the
            // LAST child back by one, dropping its trailing statement — a sibling of
            // the do_insert fix (docs/issues/archive/2026-06-05-edit-code-insert-after-last-python-method.md).
            // Brace languages are unaffected: a child's end is always strictly below
            // the parent closer, so the clamp never binds.
            let parent_body_end_exclusive = parent.end_line as usize + 1;
            clamp_range_to_parent(start0, end0, parent_body_start, parent_body_end_exclusive)
        } else {
            (start0, end0)
        };

        if start >= lines.len() {
            return Err(RecoverableError::with_hint(
                format!(
                    "symbol range out of bounds: start line {} but file has {} lines",
                    start + 1,
                    lines.len(),
                ),
                "The LSP may have stale data. Try symbols(path) to refresh.",
            )
            .into());
        }

        let mut new_lines: Vec<&str> = Vec::new();
        new_lines.extend_from_slice(&lines[..start]);
        new_lines.extend_from_slice(&lines[end..]);

        // `remove` had NO post-edit verification at all — it wrote and returned `ok`.
        // The reported corruption was therefore not a check that missed; it was a check
        // that did not exist on this path, while `replace` next door had one. Reported
        // once, when an AST-repaired range overshot the start by two lines and took the
        // preceding function's `)` and `}` with it, leaving the file invalid under
        // `status: "ok"`. See
        // docs/issues/archive/2026-08-07-edit-code-remove-ast-repair-over-deletes.md.
        let pre_ast = crate::ast::extract_symbols(&full_path).ok();
        let pre_set = pre_ast.as_ref().map(|s| collect_all_name_paths(s));
        let target_ast_name_path = pre_ast
            .as_ref()
            .and_then(|s| find_ast_name_path(s, &sym.name, sym.start_line));

        crate::tools::write_progress::mark_writing();
        write_lines(&full_path, &new_lines, content.ends_with('\n'))?;
        crate::tools::write_progress::mark_written();

        let post_ast = crate::ast::extract_symbols(&full_path);
        let extract_err = post_ast.as_ref().err().map(|e| e.to_string());
        let post_ast = post_ast.ok();

        let syntax_regressed = std::fs::read_to_string(&full_path)
            .ok()
            .zip(crate::ast::detect_language(&full_path))
            .map(|(post_src, l)| crate::symbol::edit::syntax_regressed(&content, &post_src, l))
            .unwrap_or(false);

        // `pre_count = 0` deliberately: dropping the target IS the operation here, so the
        // TargetDropped arm must never fire. What means something on a removal is that a
        // SIBLING vanished, or that the file stopped parsing.
        // A removal legitimately takes the target's own descendants with it, so they
        // are not part of the question the sibling check asks ("did the range
        // overshoot into ADJACENT code?"). Without this split, removing a non-empty
        // module reported its own children as dropped siblings — a wrong diagnosis of
        // a correct operation — and rolled the removal back, so a non-empty module
        // could not be removed at all.
        // docs/issues/archive/2026-08-11-edit-code-cannot-remove-nonempty-module.md gap 2
        let (sibling_set, removed_descendants) =
            match (pre_set.as_ref(), target_ast_name_path.as_deref()) {
                (Some(set), Some(target)) => {
                    let (outside, descendants) =
                        crate::symbol::edit::split_target_subtree(set, target);
                    (Some(outside), descendants)
                }
                // The target has no AST name_path, so the prefix split above has
                // nothing to key on. That is not a lookup failure: for a Rust `impl`
                // block the extractor emits no symbol at all, hoisting its methods to
                // `Type/method`. Fall back to the target's own LSP child list, which
                // names the same descendants without trusting the suspect range.
                // docs/issues/archive/2026-08-27-edit-code-remove-cannot-remove-an-impl-block.md
                (Some(set), None) => {
                    let descendants = crate::symbol::edit::descendant_ast_paths(
                        pre_ast.as_deref().unwrap_or(&[]),
                        &sym,
                    );
                    let mut outside = set.clone();
                    for d in &descendants {
                        outside.remove(d);
                    }
                    (Some(outside), descendants)
                }
                _ => (pre_set.clone(), Vec::new()),
            };

        let verdict = crate::symbol::edit::corruption_verdict(
            0,
            sibling_set.as_ref(),
            target_ast_name_path.as_deref(),
            &sym.name_path,
            post_ast.as_deref(),
            syntax_regressed,
        );

        let rollback_reason = match &verdict {
            CorruptionVerdict::SyntaxBroken => Some((
                format!(
                    "edit_code remove('{name_path}') left the file syntactically invalid — \
                     it parsed before this edit and does not parse after it. No sibling \
                     symbol was dropped, so the range most likely overshot into adjacent \
                     code and took a delimiter with it. File restored."
                ),
                "Re-read with symbols(path) to refresh the range, then retry; if it still \
                 looks wrong, narrow the edit via edit_file with unique anchors. Serialize \
                 write calls — parallel edit_code writes in one block can leave the LSP \
                 with a stale view (BUG-021).",
            )),
            CorruptionVerdict::SiblingsDropped(dropped) => Some((
                format!(
                    "edit_code remove('{name_path}') would have dropped sibling symbols: \
                     {}. The range overshot into adjacent code (likely a stale LSP range). \
                     File restored.",
                    dropped.join(", ")
                ),
                "Try symbols(path) to refresh, then retry; or narrow the edit via \
                 edit_file with unique anchors.",
            )),
            // `pre_count = 0` above means the rename branch, which is nested inside the
            // same `pre_count > 0` test as TargetDropped, is unreachable here too — a
            // removal replaces the target with nothing, so no name can appear.
            CorruptionVerdict::TargetDropped
            | CorruptionVerdict::TargetRenamed(_)
            | CorruptionVerdict::TargetReplacedBySeveral(_)
            | CorruptionVerdict::Clean
            | CorruptionVerdict::Unverified => None,
        };

        if let Some((msg, hint)) = rollback_reason {
            crate::tools::write_progress::mark_writing();
            write_lines(&full_path, &lines, content.ends_with('\n'))?;
            crate::tools::write_progress::mark_before_write();
            ctx.lsp.notify_file_changed(&full_path).await;
            ctx.agent
                .mark_file_dirty_for(ctx.workspace_override.as_deref(), full_path)
                .await;
            return Err(RecoverableError::with_hint(msg, hint).into());
        }

        ctx.lsp.notify_file_changed(&full_path).await;
        ctx.agent
            .mark_file_dirty_for(ctx.workspace_override.as_deref(), full_path.clone())
            .await;
        let line_count = end - start;
        let removed_range = format!("{}-{}", start + 1, end);
        let mut response = json!({
            "status": "ok",
            "removed_lines": removed_range,
            "line_count": line_count,
        });
        if let Some(r) = range_repair {
            response["warning"] = json!(r.warning(&sym.name));
        }
        // Naming what went with the target. These are expected — removing a module
        // removes its contents — but silence would leave the caller to discover the
        // scope of their own removal by re-reading the file.
        if !removed_descendants.is_empty() {
            response["removed_descendants"] = json!(removed_descendants);
        }
        if verdict == CorruptionVerdict::Unverified {
            response["corruption_check"] = json!("skipped");
            response["corruption_check_error"] = json!(
                extract_err.unwrap_or_else(|| "post-edit symbol extraction failed".to_string())
            );
            response["hint"] = json!(
                "The removal was written but NOT verified against dropped siblings. \
                 Re-read the file with symbols(path) to confirm it is intact."
            );
        }
        // `remove` deleted the symbol without asking whether anything still names it, so a
        // caller or an import left behind surfaced at the next build, under `status: "ok"`.
        // Sweep for the name after the write, in every file (the edited one too). The check is
        // textual: it can name a same-named symbol that is unrelated, which is why it warns
        // and does not refuse. Albert's finding A-006.
        if sym.name.len() >= 4 {
            if let Ok(project_root) = ctx
                .agent
                .require_project_root_for(ctx.workspace_override.as_deref())
                .await
            {
                let sweep_root =
                    crate::util::path_security::lsp_root_for(&project_root, &full_path);
                let sweep_name = sym.name.clone();
                let swept = tokio::task::spawn_blocking(move || {
                    text_sweep_in_tree(
                        &project_root,
                        &sweep_root,
                        &sweep_name,
                        &std::collections::HashSet::new(),
                        20,
                        2,
                    )
                })
                .await;
                if let Ok(Ok((matches, _total_files))) = swept {
                    if let Some(report) = remove_leftover_report(&sym.name, &matches) {
                        let note = report["completeness_warning"]
                            .as_str()
                            .unwrap_or_default()
                            .to_string();
                        response["remaining_references"] = report["remaining_references"].clone();
                        response["completeness_warning"] = json!(note);
                        crate::usage::completeness_cause::record(Cause::RemovedStillNamed);
                        // `warning` is what the compact form prints, so the note reaches the
                        // caller in both forms.
                        response["warning"] = match response["warning"].as_str() {
                            Some(w) => json!(format!("{w} {note}")),
                            None => json!(note),
                        };
                    }
                }
            }
        }
        Ok(annotate_write(
            response,
            &content,
            &full_path,
            &verdict,
            pre_ast.is_some() && post_ast.is_some(),
        ))
    }

    // Eight arguments with `reindent`. The caller's options (`at_line`, `attributes`,
    // `reindent`) are independent per-call choices that arrive together from `call()`; a
    // bundle struct would be used by exactly these two methods and read no better.
    // Nine arguments with `reindent` and `force`. The caller's options (`at_line`, `attributes`,
    // `reindent`, `force`) are independent per-call choices that arrive together from `call()`; a
    // bundle struct would be used by exactly these two methods and read no better.
    #[allow(clippy::too_many_arguments)]
    async fn do_replace(
        &self,
        ctx: &ToolContext,
        name_path: &str,
        rel_path: &str,
        new_body: &str,
        attributes: Option<&[String]>,
        at_line: Option<u32>,
        reindent: bool,
        force: bool,
    ) -> anyhow::Result<Value> {
        let full_path =
            resolve_write_path_for(&ctx.agent, ctx.workspace_override.as_deref(), rel_path).await?;
        guard_not_markdown(&full_path)?;
        let (client, lang) = get_lsp_client(
            &ctx.agent,
            &*ctx.lsp,
            &full_path,
            ctx.workspace_override.as_deref(),
        )
        .await?;

        let (sym, symbols, range_repair) =
            fetch_validated_symbol(&client, &full_path, &lang, name_path, at_line).await?;

        let content = std::fs::read_to_string(&full_path)?;
        let lines: Vec<&str> = content.lines().collect();

        let start0 = editing_start_line(&sym, &lines);
        let end0 = (editing_end_line(&sym) as usize + 1).min(lines.len());

        let (start, end) = if let Some(parent) = find_parent_symbol(&symbols, &sym.name_path) {
            let parent_body_start = parent.start_line as usize + 1;
            // `+ 1`: parent.end_line is the last line the parent node SPANS
            // (inclusive). For dedent-delimited languages (Python, ...) that is the
            // last child's last body line, so the first line NOT in the parent body
            // is `end_line + 1`. A bare `end_line` clamped a replace/remove of the
            // LAST child back by one, dropping its trailing statement — a sibling of
            // the do_insert fix (docs/issues/archive/2026-06-05-edit-code-insert-after-last-python-method.md).
            // Brace languages are unaffected: a child's end is always strictly below
            // the parent closer, so the clamp never binds.
            let parent_body_end_exclusive = parent.end_line as usize + 1;
            clamp_range_to_parent(start0, end0, parent_body_start, parent_body_end_exclusive)
        } else {
            (start0, end0)
        };

        // U-19 + U-21 fix: when `attributes` is explicitly supplied (Some, even
        // empty), force `start = start0` so the full decorator+symbol range
        // gets replaced, and prepend the supplied attributes verbatim to the
        // new body. Skips the body_leads_with_decorator heuristic — the
        // caller's intent is explicit. `attributes: []` drops all outer
        // attributes; non-empty replaces them with exactly that list.
        // What the supplied list is about to delete. Replace semantics are correct
        // and documented, but a destructive write that GROWS the file passes every
        // size guard by construction, so the only defence is saying what went. Same
        // argument, same shape as the librarian's `replaced_subsections` and
        // `remove`'s `removed_descendants`.
        let mut removed_attributes: Vec<String> = Vec::new();
        let (start, effective_body): (usize, String) = if let Some(attrs) = attributes {
            let supplied: std::collections::HashSet<&str> =
                attrs.iter().map(|a| a.trim()).collect();
            let decl = (sym.start_line as usize).min(lines.len());
            removed_attributes = lines[start.min(decl)..decl]
                .iter()
                .map(|l| l.trim())
                // `#[` is Rust/other attribute syntax; `@` covers Java/Kotlin/Python
                // decorators. Doc comments are deliberately NOT counted — this field
                // answers "which attributes did I lose", and folding two classes into
                // one list is how the lead region caused trouble before.
                .filter(|t| t.starts_with("#[") || t.starts_with('@'))
                .filter(|t| !supplied.contains(t))
                .map(|t| t.to_string())
                .collect();
            let attrs_block = attrs.join("\n");
            let combined = if attrs_block.is_empty() {
                new_body.to_string()
            } else {
                format!("{attrs_block}\n{new_body}")
            };
            (start, combined)
        } else {
            // R-08 / BUG-031 reconciliation: editing_start_line walks back past
            // preceding doc comments / attributes so that a new_body containing
            // doc-comments+signature replaces them cleanly (no BUG-031 duplication).
            // But when the LLM passes a new_body that intentionally omits decorators
            // (e.g. only changing the body), that walk-back drops the existing doc
            // comment. Detect this: if new_body does NOT lead with a decorator,
            // narrow `start` forward past any leading decorator/attribute lines in
            // the captured range so they are preserved.
            //
            // Asking that as ONE all-or-nothing question silently dropped doc
            // comments: a body leading with `#[test]` (or even a plain `//`) was
            // treated as owning the entire lead region, so the file's `///` lines
            // fell inside the replaced range and were never re-emitted. The lead
            // region holds two independent classes -- documentation and attributes
            // -- so each is preserved unless the body supplies its own of that
            // class. See docs/issues/ for the doc-comment-drop report.
            let body_lead = new_body
                .lines()
                .find(|l| !l.trim().is_empty())
                .map(|l| l.trim_start());
            let body_supplies_docs = body_lead.is_some_and(|t| {
                t.starts_with("///")
                    || t.starts_with("//!")
                    || t.starts_with("/**")
                    || t.starts_with("/*")
            });
            let body_leads_with_decorator = body_lead.is_some_and(|t| {
                t.starts_with("///")
                    || t.starts_with("//!")
                    || t.starts_with("//")
                    || t.starts_with("#[")
                    || t.starts_with("/**")
                    || t.starts_with("/*")
                    || t.starts_with('@')
            });

            let start_narrowed = {
                let mut s = start;
                // Phase 1 -- documentation. Skipped past whenever the body brings
                // none of its own, including when the body leads with an attribute.
                // This is the phase the old single-question form never reached.
                if !body_supplies_docs {
                    s = skip_lead_region(&lines, s, end, LeadClass::Docs);
                }
                // Phase 2 -- attributes as well, but only when the body supplies no
                // lead region at all. A body opening with `#[...]` is stating its
                // own attributes, so the file's are its to replace. (Preserving
                // attributes past a body that DOES lead with a decorator is a
                // separate, accepted limitation -- the explicit `attributes` param
                // is the channel for it, and
                // archive/2026-05-18-edit-code-replace-misses-outer-attrs.md is
                // wontfix.)
                if !body_leads_with_decorator {
                    s = skip_lead_region(&lines, s, end, LeadClass::All);
                }
                s
            };
            (start_narrowed, new_body.to_string())
        };

        if start >= lines.len() {
            return Err(RecoverableError::with_hint(
                format!(
                    "symbol range out of bounds: start line {} but file has {} lines",
                    start + 1,
                    lines.len(),
                ),
                "The LSP may have stale data. Try symbols(path) to refresh.",
            )
            .into());
        }

        if is_callback_symbol(&sym) && !has_callback_call_statement(&full_path, new_body, &sym.name)
        {
            let callee = sym.name.split(['(', ' ']).next().unwrap_or_default();
            return Err(RecoverableError::with_hint(
                format!(
                    "this edit replaces the whole call: body has no callback call statement — send `{callee}(…, () => {{…}})`, not only the function or inner statements"
                ),
                "Include the enclosing call in `body`, or use action=\"remove\" to delete the callback.",
            )
            .into());
        }

        // Re-base the replacement onto the symbol's own indentation column. The
        // caller often supplies a body dedented to column 0 (e.g. copied from a
        // `symbols` dump); splicing that verbatim into a nested symbol breaks
        // indentation — a hard IndentationError in Python, mis-aligned code in
        // brace languages like Kotlin. `reindent_to` is a no-op when the body is
        // already based at the target, so correctly-indented input is untouched.
        // See do_insert for why the column is sampled at the validated `start_line`
        // rather than at the editing range's start.
        let target_base = anchor_indent(&lines, sym.start_line as usize);
        let (effective_body, indent_note) = checked_rebase(
            &effective_body,
            &target_base,
            reindent,
            "replace",
            name_path,
            &lines,
        )?;

        let pre_ast = crate::ast::extract_symbols(&full_path).ok();
        let pre_set = pre_ast.as_ref().map(|s| collect_all_name_paths(s));
        let target_ast_name_path = pre_ast
            .as_ref()
            .and_then(|s| find_ast_name_path(s, &sym.name, sym.start_line));
        // Count the target in the AST's own dialect. `sym.name_path` is the LSP's, and the two
        // differ for a method inside a Rust `impl` block (LSP `impl Agent/old`, AST `Agent/old`),
        // so counting by it gave 0 and switched off every target-gone verdict behind
        // `pre_count > 0`: such a method could be renamed or replaced by several declarations
        // under `status: ok`. Falls back to the LSP path when the AST has no match (a
        // backtick-quoted Kotlin name, a range the AST places elsewhere), which is the old
        // behaviour. Bug 6c65843c8018bffa.
        let counted_name_path: &str = target_ast_name_path.as_deref().unwrap_or(&sym.name_path);
        let pre_count = pre_ast
            .as_ref()
            .map(|syms| count_symbols_by_name_path(syms, counted_name_path))
            .unwrap_or(0);

        // bug 7dc6ea026d9881e6: `replace` overwrites the symbol's WHOLE range, so a
        // caller who supplied a partial body — having read only the top of the
        // function — deletes the remainder and gets `status: "ok"` back with no
        // delta. The three PROSE write paths (doc update, markdown edit_file,
        // memory write) already run this guard. This is the code one, and Iron Law 2
        // mandates `edit_code` for structural edits, which makes it the surface most
        // likely to be handed a body assembled from a partial read.
        //
        // Computed over the REPLACED RANGE, never the whole file. A whole-file check
        // is monotone under this defect for any symbol that is a small fraction of
        // its file — which is most of them — so it would pass on exactly the writes
        // worth catching.
        //
        // Refuse before writing; `force` acknowledges an intentional reduction.
        // It bypasses only this size guard, never the corruption checks below.
        let shrink =
            crate::util::shrink_guard::check(&lines[start..end].join("\n"), &effective_body);

        if let Some(report) = shrink.as_ref().filter(|_| !force) {
            return Err(RecoverableError::with_hint(
                format!(
                    "shrink guard: replacing '{}' {}",
                    sym.name,
                    report.describe()
                ),
                "Re-read the complete declaration with symbols(include_body=true). \
                 If the reduction is intentional, repeat edit_code(action=\"replace\", \
                 symbol=..., path=..., body=..., force=true).",
            )
            .into());
        }

        // Runs on the pre-write file: the edited file is excluded from the candidates, so
        // the order against the write does not matter. It sits after the shrink guard so
        // a refused edit never spends the check's budget. `lang` is the LSP languageId;
        // the check keys on the AST vocabulary (they differ for React files:
        // `typescriptreact` is `tsx`).
        let callers = check_callers(
            ctx,
            &full_path,
            crate::lsp::servers::ast_language_for_lsp_id(&lang),
            &sym.name,
            &lines[start..end].join("\n"),
            &effective_body,
        )
        .await;

        let mut new_lines = Vec::new();
        new_lines.extend_from_slice(&lines[..start]);
        new_lines.extend(effective_body.lines());
        new_lines.extend_from_slice(&lines[end..]);

        crate::tools::write_progress::mark_writing();
        write_lines(&full_path, &new_lines, content.ends_with('\n'))?;
        crate::tools::write_progress::mark_written();

        // Keep the re-extraction ERROR rather than discarding it with `.ok()` — when
        // the post-edit AST is unavailable the corruption checks cannot run, and the
        // agent needs to know that (omnibus 49ee6a03, F10).
        let post_ast = crate::ast::extract_symbols(&full_path);
        let extract_err = post_ast.as_ref().err().map(|e| e.to_string());
        let post_ast = post_ast.ok();

        // Read back what was actually written rather than re-joining `new_lines`: the
        // question is whether the FILE parses, and `write_lines` owns the trailing-newline
        // decision. Nothing to verify if the read fails — the name-set checks below still
        // run and `Unverified` still covers a failed re-extract.
        let syntax_regressed = std::fs::read_to_string(&full_path)
            .ok()
            .zip(crate::ast::detect_language(&full_path))
            .map(|(post_src, lang)| {
                crate::symbol::edit::syntax_regressed(&content, &post_src, lang)
            })
            .unwrap_or(false);

        let verdict = crate::symbol::edit::corruption_verdict(
            pre_count,
            pre_set.as_ref(),
            target_ast_name_path.as_deref(),
            counted_name_path,
            post_ast.as_deref(),
            syntax_regressed,
        );

        // Both corrupting verdicts roll the file back identically; only the message differs.
        let rollback_reason: Option<(String, String)> = match &verdict {
            CorruptionVerdict::TargetRenamed(appeared) => {
                Some(replace_would_rename_reason(name_path, rel_path, appeared))
            }
            CorruptionVerdict::TargetReplacedBySeveral(new_names) => {
                Some(replace_by_several_reason(name_path, rel_path, new_names))
            }
            CorruptionVerdict::TargetDropped => Some((
                format!(
                    "edit_code replace('{name_path}') dropped the symbol definition — \
                     body must be the complete declaration (attributes, doc comments, \
                     signature, and body), not just body statements. File restored."
                ),
                "Use symbols(symbol=..., include_body=true) to see the expected format."
                    .to_string(),
            )),
            CorruptionVerdict::SiblingsDropped(dropped) => Some(owned_hint(
                replace_siblings_dropped_reason(name_path, dropped, syntax_regressed),
            )),
            // The verdict the name-set checks structurally cannot reach: an edit that
            // drops a closing delimiter loses no symbol name, so it used to land here as
            // `Clean` with `status: "ok"` and no rollback, leaving the file invalid.
            // Reported once, on a removal whose AST-repaired range overshot the start by
            // two lines and took the previous function's `)` and `}` with it.
            // See docs/issues/archive/2026-08-07-edit-code-remove-ast-repair-over-deletes.md.
            CorruptionVerdict::SyntaxBroken => {
                Some(owned_hint(replace_syntax_broken_reason(name_path)))
            }
            CorruptionVerdict::Clean | CorruptionVerdict::Unverified => None,
        };

        if let Some((msg, hint)) = rollback_reason {
            crate::tools::write_progress::mark_writing();
            write_lines(&full_path, &lines, content.ends_with('\n'))?;
            crate::tools::write_progress::mark_before_write();
            ctx.lsp.notify_file_changed(&full_path).await;
            ctx.agent
                .mark_file_dirty_for(ctx.workspace_override.as_deref(), full_path)
                .await;
            return Err(RecoverableError::with_hint(msg, hint).into());
        }

        ctx.lsp.notify_file_changed(&full_path).await;
        ctx.agent
            .mark_file_dirty_for(ctx.workspace_override.as_deref(), full_path.clone())
            .await;
        let mut response =
            json!({ "status": "ok", "replaced_lines": format!("{}-{}", start + 1, end) });
        // Both advisories share one `warning` key, so they are JOINED, not assigned.
        // A second `response["warning"] = ...` silently drops the first, and the case
        // where both fire — a repaired range that also shrank — is precisely the one
        // a caller needs both halves of. A lone warning still renders byte-identically:
        // joining a one-element list is that element, so no existing assertion moves.
        let mut warnings: Vec<String> = Vec::new();
        if let Some(r) = range_repair {
            warnings.push(r.warning(&sym.name));
        }
        if let Some(report) = shrink {
            warnings.push(format!(
                "shrink: forced replace of '{}' {}.",
                sym.name,
                report.describe_applied()
            ));
        }
        if !warnings.is_empty() {
            response["warning"] = json!(warnings.join(" | "));
        }
        if !removed_attributes.is_empty() {
            response["removed_attributes"] = json!(removed_attributes);
        }
        if let Some(note) = indent_note {
            response["indent_converted"] = json!(note);
        }
        // The write added symbols the target did not contain. `replace` is symbol-scoped,
        // so they were inserted, not reconciled against same-named definitions elsewhere,
        // and `replaced_lines` alone says nothing about them. Report; never roll back —
        // a body may add a helper on purpose.
        if let (Some(pre), Some(post)) = (pre_ast.as_deref(), post_ast.as_deref()) {
            let target = target_ast_name_path.as_deref().unwrap_or(&sym.name_path);
            let added = crate::symbol::edit::added_outside_target(pre, post, target);
            if !added.is_empty() {
                response["also_defined"] = json!(added);
            }
        }
        finish_replace_response(
            &mut response,
            &verdict,
            extract_err,
            advice_for(&callers, &sym.name, name_path, rel_path),
        );
        Ok(annotate_write(
            response,
            &content,
            &full_path,
            &verdict,
            pre_ast.is_some() && post_ast.is_some(),
        ))
    }

    // Eight arguments with `reindent`; see `do_replace` for why these are not bundled.
    #[allow(clippy::too_many_arguments)]
    async fn do_insert(
        &self,
        ctx: &ToolContext,
        name_path: &str,
        rel_path: &str,
        code: &str,
        position: &str,
        at_line: Option<u32>,
        reindent: bool,
    ) -> anyhow::Result<Value> {
        let full_path =
            resolve_write_path_for(&ctx.agent, ctx.workspace_override.as_deref(), rel_path).await?;
        guard_not_markdown(&full_path)?;
        let (client, lang) = get_lsp_client(
            &ctx.agent,
            &*ctx.lsp,
            &full_path,
            ctx.workspace_override.as_deref(),
        )
        .await?;

        let (sym, symbols, range_repair) =
            fetch_validated_symbol(&client, &full_path, &lang, name_path, at_line).await?;

        let content = std::fs::read_to_string(&full_path)?;
        let lines: Vec<&str> = content.lines().collect();
        // Re-base the inserted code onto the indentation of the symbol we are
        // inserting next to, so a sibling method/function lands at the right
        // column instead of wherever the caller happened to dedent it. No-op
        // when the code is already correctly based (e.g. top-level inserts).
        //
        // Sampled at `sym.start_line`, not at `editing_start_line`. Both name the
        // same symbol, but only `start_line` is validated on every fetch (see
        // `validate_symbol_position`); `editing_start_line` keys off
        // `range_start_line`, which nothing checks, and its documented
        // discard-the-walk-back path can leave it on a ` * ` block-comment
        // continuation whose leading whitespace is one column deeper than the
        // declaration it belongs to. The editing *range* still starts where
        // `editing_start_line` says — that is a different question from what column
        // this symbol sits at.
        let target_base = anchor_indent(&lines, sym.start_line as usize);
        let (reindented, indent_note) =
            checked_rebase(code, &target_base, reindent, "insert", &sym.name, &lines)?;
        let code_lines: Vec<&str> = reindented.lines().collect();
        let insert_at0 = match position {
            "before" => editing_start_line(&sym, &lines),
            _ => match editing_end_line_strict(&sym) {
                Some(end) => (end as usize + 1).min(lines.len()),
                None => {
                    // BUG-051 residual closure (2026-05-17): refuse universally
                    // when AST cannot pinpoint the symbol's end. The earlier
                    // parented-fallback path used the lenient `editing_end_line`
                    // (which falls back to LSP's `end_line`), but the parent
                    // body-end clamp below only catches over-extension — under-
                    // extension still landed inserts mid-body. Refusing in both
                    // top-level and parented cases prevents silent file
                    // corruption; the BUG-029 happy path is unaffected because
                    // it relies on AST returning Some, which strict still does.
                    //
                    // Diagnose the cause instead of guessing it. The old message
                    // asserted "AST parse failed" and hinted "the file likely has
                    // syntax errors" for EVERY cause — wrong whenever the file
                    // parses fine, which is the common case: a symbol the
                    // tree-sitter extractor does not surface at all (a method of an
                    // `impl` nested in a function body is the measured example, see
                    // `ast_does_not_expose_methods_of_an_impl_nested_in_a_function`)
                    // while the LSP resolves it happily. That hint sent a session
                    // hunting for syntax errors that did not exist.
                    let (msg, hint) = if crate::ast::has_syntax_errors(&content, &lang) {
                        (
                            format!(
                                "cannot determine end of '{}' for insert-after — the file has \
                                 syntax errors, so its AST is incomplete",
                                sym.name
                            ),
                            "Fix the syntax errors first, then retry — confirming a symbol's \
                             end line needs a clean parse.",
                        )
                    } else {
                        (
                            format!(
                                "cannot determine end of '{}' for insert-after — the file parses \
                                 cleanly, but the AST does not pinpoint this symbol's end",
                                sym.name
                            ),
                            "The AST extractor does not surface every symbol the LSP does; a \
                             method inside an impl-block nested in a function body is the known \
                             case. Insert-after refuses rather than trust the LSP end, which can \
                             be short and would splice the new code mid-body (BUG-051). Use \
                             edit_code(action='replace') on the ENCLOSING symbol to add the \
                             sibling, or edit_file with unique anchors.",
                        )
                    };
                    return Err(RecoverableError::with_hint(msg, hint).into());
                }
            },
        };

        let insert_at = if let Some(parent) = find_parent_symbol(&symbols, &sym.name_path) {
            let parent_body_start = parent.start_line as usize + 1;
            // Tree-sitter's `end_line` is the last line the parent node SPANS
            // (inclusive): for brace languages that's the closer `}` line, for
            // dedent-delimited languages (Python, ...) it's the last child's last
            // body line. The first line NOT in the parent body is therefore
            // `end_line + 1`. Using a bare `end_line` here under-extended the
            // exclusive bound by one and, when inserting after the LAST child of a
            // Python-style class, clamped insert_at0 (strict-AST child_end + 1)
            // back into the child body — splicing the new sibling before the
            // child's trailing statement and orphaning it (2026-06-05 regression).
            // Brace languages are unaffected: a child's strict-AST end is always
            // strictly below the parent closer, so insert_at0 never reaches this
            // bound.
            //
            // `parent` comes from the raw LSP `symbols` list — never AST-repaired.
            // Trusting `parent.end_line` as-is re-introduces the exact truncation
            // this whole repair mechanism exists to fix, one level up: when the
            // LSP under-reports the PARENT's own end (e.g. its last child's tail
            // is a multi-line macro call, confusing the same LSP boundary logic
            // that motivated the child-level repair), the clamp silently drags a
            // correctly AST-resolved child insert position backward into the
            // child's own body (2026-07-19 regression: insert landed inside a
            // sibling's multi-line `assert_eq!` argument list). `editing_end_line`
            // re-resolves the parent's end from the AST the same way the child's
            // end already is, falling back to the raw LSP value only when AST
            // can't pin the parent down — never worse than the prior behavior.
            let parent_end = editing_end_line(parent);
            let parent_body_end_exclusive = parent_end as usize + 1;
            insert_at0
                .max(parent_body_start)
                .min(parent_body_end_exclusive)
        } else {
            insert_at0
        };

        let mut new_lines = Vec::new();
        new_lines.extend_from_slice(&lines[..insert_at]);
        if crate::symbol::edit::blank_precedes_insert(
            position,
            &code_lines,
            insert_at.checked_sub(1).and_then(|i| lines.get(i)).copied(),
        ) {
            new_lines.push("");
        }
        new_lines.extend(code_lines.iter().copied());
        if crate::symbol::edit::blank_follows_insert(
            position,
            &code_lines,
            lines.get(insert_at).copied(),
        ) {
            new_lines.push("");
        }
        new_lines.extend_from_slice(&lines[insert_at..]);

        // Safety net + frictionless repair, shared with edit_file through
        // edit_repair::finalize_edit_content. do_insert has no LSP round-trip to
        // self-heal a malformed insert (unlike do_replace, which re-parses and
        // restores): an insert that introduces an unrepairable parse error is
        // rejected without writing, while an insert whose body arrived with
        // literal escape sequences (a backslash-n instead of a real newline) is
        // auto-decoded and written.
        let mut candidate = new_lines.join("\n");
        if content.ends_with('\n') && !candidate.is_empty() {
            candidate.push('\n');
        }
        let reassemble = |decoded_code: &str| -> String {
            let reindented = rebase_body(decoded_code, &target_base, reindent);
            let decoded_lines: Vec<&str> = reindented.lines().collect();
            let mut rl: Vec<&str> = Vec::new();
            rl.extend_from_slice(&lines[..insert_at]);
            if crate::symbol::edit::blank_precedes_insert(
                position,
                &decoded_lines,
                insert_at.checked_sub(1).and_then(|i| lines.get(i)).copied(),
            ) {
                rl.push("");
            }
            rl.extend(decoded_lines.iter().copied());
            if crate::symbol::edit::blank_follows_insert(
                position,
                &decoded_lines,
                lines.get(insert_at).copied(),
            ) {
                rl.push("");
            }
            rl.extend_from_slice(&lines[insert_at..]);
            let mut out = rl.join("\n");
            if content.ends_with('\n') && !out.is_empty() {
                out.push('\n');
            }
            out
        };
        // One refusal, reachable by two routes: `finalize_edit_content` (tree-sitter says the
        // insert introduced a parse error) and the indentation check just below.
        let refuse_insert = || -> anyhow::Error {
            RecoverableError::with_hint(
                format!(
                    "inserting near '{}' would introduce syntax errors — not written",
                    sym.name
                ),
                "Check the inserted code's braces/indentation; verify the target with \
                 symbols(path) and retry.",
            )
            .into()
        };
        let (final_content, repaired) = match crate::tools::edit_repair::finalize_edit_content(
            &full_path, &content, candidate, code, reassemble,
        ) {
            crate::tools::edit_repair::RepairResult::Repaired(c) => (c, true),
            crate::tools::edit_repair::RepairResult::Clean(c) => (c, false),
            crate::tools::edit_repair::RepairResult::Introduced(_) => return Err(refuse_insert()),
        };

        // `finalize_edit_content` asks tree-sitter only, and tree-sitter-python does not flag
        // a dedent to a column no enclosing block has or a tab/space mix — CPython refuses
        // both at import. `syntax_regressed` adds that question, gated on the file having been
        // clean before, so an already-broken file is still editable. Kept out of
        // `finalize_edit_content` itself because edit_file shares it and runs an
        // escape-decoding repair on whatever it flags.
        // docs/issues/archive/2026-09-30-edit-code-syntax-guard-accepts-python-indentation-errors-tree-sitter-does-not-flag.md
        if crate::ast::detect_language(&full_path).is_some_and(|lang| {
            crate::symbol::edit::syntax_regressed(&content, &final_content, lang)
        }) {
            return Err(refuse_insert());
        }

        // The text above is joined with "\n". A CRLF file keeps its endings (Albert's A-009).
        let final_content = if crate::symbol::edit::dominant_line_ending(&content) == "\r\n" {
            final_content.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            final_content
        };
        crate::tools::write_progress::mark_writing();
        crate::util::fs::atomic_write(&full_path, &final_content)?;
        crate::tools::write_progress::mark_written();
        let insert_path = full_path.clone();
        ctx.lsp.notify_file_changed(&full_path).await;
        ctx.agent
            .mark_file_dirty_for(ctx.workspace_override.as_deref(), full_path)
            .await;
        let mut response =
            json!({ "status": "ok", "inserted_at_line": insert_at + 1, "position": position });
        if repaired {
            response["note"] = json!(crate::tools::edit_repair::REPAIR_NOTE);
        }
        if let Some(note) = indent_note {
            response["indent_converted"] = json!(note);
        }
        if let Some(r) = range_repair {
            response["warning"] = json!(r.warning(&sym.name));
        }
        // `repaired` means the escape-decoding repair rewrote the body, which the answer says.
        let checked = if repaired {
            Vec::new()
        } else {
            syntax_checked(&insert_path, &final_content)
        };
        Ok(annotate(
            response,
            changed_lines(&content, &final_content),
            &checked,
        ))
    }
}

#[cfg(test)]
mod checked_rebase_tests {
    use super::{anchor_indent, checked_rebase};

    // mutation: revert 9ade814a7 by replacing `first_code_base(block)` in
    // `src/util/text.rs::shift_source` with the first non-blank line's `leading_ws` —
    // `shift_source` returns `Some("")`, `checked_rebase` shifts every line by two spaces,
    // and `run(` lands at column 4 (`return` at column 6) instead of column 2.
    #[test]
    fn checked_rebase_preserves_ts_method_with_col0_doc_and_member_column_body() {
        let file_lines = [
            "class Svc {",
            "  /** old doc */",
            "  run(x: number): number {",
            "    return x;",
            "  }",
            "}",
        ];
        let target_base = anchor_indent(&file_lines, 2);
        assert_eq!(target_base, "  ");

        // Load-bearing: `/** mixed doc */` sits at column 0 while `run(` sits at column 2
        // (`target_base`) — the exact 4th shape produced by a `symbols include_body` copy.
        // Indenting the doc to column 2 would make `min_indent` equal `target_base` and hide
        // a revert of `first_code_base`.
        let body = "/** mixed doc */\n  run(x: number): number {\n    return x + 1;\n  }";
        let (rebased, note) =
            checked_rebase(body, &target_base, true, "replace", "Svc/run", &file_lines)
                .expect("4th TS shape must not fail");
        assert_eq!(
            rebased, body,
            "run( must stay at member column 2, not double-indent to column 4"
        );
        assert_eq!(note, None);

        // Load-bearing: multi-line `/** ... */` at column 0 before `  run(` at column 2;
        // catches a partial revert of `first_code_base` that skips only single-line `/* ... */`.
        let multiline_doc =
            "/**\n * mixed doc\n */\n  run(x: number): number {\n    return x + 1;\n  }";
        let (rebased_multi, note_multi) = checked_rebase(
            multiline_doc,
            &target_base,
            true,
            "replace",
            "Svc/run",
            &file_lines,
        )
        .expect("multi-line doc 4th TS shape must not fail");
        assert_eq!(rebased_multi, multiline_doc);
        assert_eq!(note_multi, None);
    }

    // mutation: make `checked_rebase` skip rebasing (or make `shift_source` return `None`
    // whenever a block opens with `/**`) — this dedented method stays at column 0 instead of
    // shifting onto member column 2.
    #[test]
    fn checked_rebase_still_shifts_dedented_ts_method_with_doc_comment() {
        let file_lines = [
            "class Svc {",
            "  /** old doc */",
            "  run(x: number): number {",
            "    return x;",
            "  }",
            "}",
        ];
        let target_base = anchor_indent(&file_lines, 2);
        // Load-bearing: both `/** doc */` and `run(` sit at column 0, unlike the 4th shape above.
        let body = "/** doc */\nrun(x: number): number {\n  return x + 1;\n}";
        let (rebased, note) =
            checked_rebase(body, &target_base, true, "replace", "Svc/run", &file_lines)
                .expect("dedented doc-leading method must rebase cleanly");
        assert_eq!(
            rebased,
            "  /** doc */\n  run(x: number): number {\n    return x + 1;\n  }"
        );
        assert_eq!(note, None);
    }

    // mutation: revert 9ade814a7 (`first_base` measured on the first non-blank line instead of
    // `first_code_base`) — `shift_source` returns `Some("")`, `indent_unit_conflict` flags the
    // single leading space on ` * doc` against the tab target, `convert_indent_unit` refuses
    // step < 2, and `checked_rebase` returns `Err` instead of `Ok((body, None))`.
    #[test]
    fn checked_rebase_does_not_flag_unit_conflict_on_col0_jsdoc_in_tab_indented_ts_file() {
        let file_lines = [
            "class Svc {",
            "\t/** old doc */",
            "\trun(x: number): number {",
            "\t\treturn x;",
            "\t}",
            "}",
        ];
        let target_base = anchor_indent(&file_lines, 2);
        assert_eq!(target_base, "\t");

        // Load-bearing: `/**` at column 0, ` * doc` with one leading space (standard JSDoc),
        // and `\trun(` already at the tab member column.
        let body = "/**\n * doc\n */\n\trun(x: number): number {\n\t\treturn x + 1;\n\t}";
        let (rebased, note) =
            checked_rebase(body, &target_base, true, "replace", "Svc/run", &file_lines).expect(
                "tab-indented method with col-0 JSDoc must not trigger unit-conflict refusal",
            );
        assert_eq!(rebased, body);
        assert_eq!(note, None);
    }

    // mutation: revert decorator/attribute skipping in `first_code_base` — `shift_source`
    // returns `Some("")`, `checked_rebase` double-indents `run(` / `fn run(` and flags a false
    // unit conflict when a col-0 multi-line decorator has space-indented args in a tab file.
    #[test]
    fn checked_rebase_preserves_indented_declarations_under_col0_decorators_and_attributes() {
        let ts_lines = [
            "class Svc {",
            "  @Get()",
            "  run(x: number): number {",
            "    return x;",
            "  }",
            "}",
        ];
        let ts_target = anchor_indent(&ts_lines, 2);
        let ts_body = "@Get()\n  run(x: number): number {\n    return x + 1;\n  }";
        let (rebased, note) =
            checked_rebase(ts_body, &ts_target, true, "replace", "Svc/run", &ts_lines)
                .expect("col-0 decorator above indented TS method must not fail");
        assert_eq!(rebased, ts_body);
        assert_eq!(note, None);

        // Tab-indented TS file with col-0 multi-line decorator carrying space-indented args.
        let tab_ts_lines = [
            "class Svc {",
            "\t@Component({",
            "\t\tselector: 'app',",
            "\t})",
            "\trun() {",
            "\t\treturn 1;",
            "\t}",
            "}",
        ];
        let tab_target = anchor_indent(&tab_ts_lines, 4);
        let tab_body = "@Component({\n  selector: 'app',\n})\n\trun() {\n\t\treturn 2;\n\t}";
        let (rebased_tab, note_tab) = checked_rebase(
            tab_body,
            &tab_target,
            true,
            "replace",
            "Svc/run",
            &tab_ts_lines,
        )
        .expect("tab-indented method under col-0 multi-line decorator must not fail");
        assert_eq!(rebased_tab, tab_body);
        assert_eq!(note_tab, None);

        // Rust impl method with col-0 multi-line attribute above an indented `fn`.
        let rs_lines = [
            "impl Svc {",
            "    #[inline]",
            "    fn run(&self) -> i32 {",
            "        1",
            "    }",
            "}",
        ];
        let rs_target = anchor_indent(&rs_lines, 2);
        let rs_body = "#[allow(\n    dead_code,\n)]\n    fn run(&self) -> i32 {\n        2\n    }";
        let (rebased_rs, note_rs) =
            checked_rebase(rs_body, &rs_target, true, "replace", "Svc/run", &rs_lines)
                .expect("col-0 Rust attribute above indented fn must not fail");
        assert_eq!(rebased_rs, rs_body);
        assert_eq!(note_rs, None);
    }

    // mutation: skip inline attributes/decorators in `first_code_base` — `first_code_base` would
    // jump past the col-0 declaration line to the indented body line and skip rebasing.
    #[test]
    fn checked_rebase_still_shifts_inline_attribute_and_decorator_declarations_at_col0() {
        let rs_lines = [
            "impl Svc {",
            "    #[inline] fn run(&self) -> i32 {",
            "        1",
            "    }",
            "}",
        ];
        let rs_target = anchor_indent(&rs_lines, 1);
        let rs_body = "#[inline] fn run(&self) -> i32 {\n    2\n}";
        let (rebased_rs, note_rs) =
            checked_rebase(rs_body, &rs_target, true, "replace", "Svc/run", &rs_lines)
                .expect("inline col-0 Rust attribute + fn must rebase");
        assert_eq!(
            rebased_rs,
            "    #[inline] fn run(&self) -> i32 {\n        2\n    }"
        );
        assert_eq!(note_rs, None);

        let java_lines = [
            "class Svc {",
            "    @Override public void run() {",
            "        work();",
            "    }",
            "}",
        ];
        let java_target = anchor_indent(&java_lines, 1);
        let java_body = "@Override public void run() {\n    work();\n}";
        let (rebased_java, note_java) = checked_rebase(
            java_body,
            &java_target,
            true,
            "replace",
            "Svc/run",
            &java_lines,
        )
        .expect("inline col-0 Java annotation + method must rebase");
        assert_eq!(
            rebased_java,
            "    @Override public void run() {\n        work();\n    }"
        );
        assert_eq!(note_java, None);
    }
}
