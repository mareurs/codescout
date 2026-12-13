//! The markdown grammar of `edit_file` (see `edit_file::call`): the tool entry over the
//! heading-addressed edit engine in `crate::markdown::section_edit`.

use anyhow::Result;
use serde_json::{json, Value};

use super::super::{parse_bool_param, ToolContext};
use crate::error::RecoverableError;
use crate::markdown::section_edit::{
    apply_frontmatter_mutation, apply_planned_edits, find_consumed_subsections,
    perform_scoped_edit, perform_section_edit_ext, plan_batch, prefix_scoped_error,
    require_dispatchable_action, require_new_string, subsection_guard_error, SECTION_EDIT_ACTIONS,
};

pub(crate) const LONG_DOCS: &str =
    "### Workflow: Editing a Markdown Document\n\n\
     | Step | Tool | Purpose |\n\
     |------|------|---------|\n\
     | 1 | `read_file(path)` | Get heading map — see all sections |\n\
     | 2 | `read_file(path, headings=[...])` | Read target sections (one call, multiple sections) |\n\
     | 3a | `edit_file(path, heading, action, body)` | Whole-section: replace (body only — heading preserved), insert, remove |\n\
     | 3b | `edit_file(path, heading, action=\"edit\", old_string, new_string)` | Surgical: scoped string replacement within a section |\n\
     | 3c | `edit_file(path, edits=[...])` | Batch: multiple edits across sections, atomic |\n\
     | 3d | `edit_file(path, frontmatter={set: {status: \"fixed\"}})` | Mutate the YAML frontmatter block (status flips, closed dates, etc.) without sed. Combinable with any body edit above — one atomic write covers both. |\n\n\
     ### Action semantics — pick the right verb\n\n\
     | Action | Effect on target section | Use when |\n\
     |---|---|---|\n\
     | `replace` | **OVERWRITES the entire body** (from line after the heading until next sibling heading). Heading preserved; subsections refused unless `include_subsections=true`. | The whole section body should be rewritten from scratch (e.g. refreshing a stale memory table). |\n\
     | `insert_before` / `insert_after` | Adds a new sibling section before/after the target. Target body **preserved**. `insert_before`'s body must open with its own heading line (refused otherwise, since the text would land in the preceding section). `at=\"end-of-section\"` (default) or `\"after-heading-line\"` for `insert_after`. | Adding adjacent sections without touching the target's body. |\n\
     | `remove` | Deletes target section (heading + body). | Removing a section entirely. |\n\
     | `edit` | Surgical text replacement within the section via `old_string` / `new_string`. Surrounding body preserved. | Fixing a typo, updating a single line, scoped substring change. |\n\n\
     **Common footgun:** reaching for `action=\"replace\"` when you meant `action=\"insert_after\"`. `replace` destroys the existing body; `insert_after` adds adjacent without loss. Verify-after-edit with `read_file(path, heading=\"...\")` on any non-trivial mutation.";

/// Heading-addressed markdown edit. Reached through `edit_file`, which has already run
/// `maybe_replay_ack` and decided the call is markdown grammar.
pub(crate) async fn edit(input: Value, ctx: &ToolContext) -> Result<Value> {
    let path = crate::tools::require_str_param_or_hint(
        &input,
        "path",
        crate::fs::PATH_PARAM_ALIASES,
        "edit_file(path=\"docs/x.md\", heading=\"## Section\", action=\"replace\", body=\"...\"). path is required on every call.",
    )?;

    let resolved =
        match crate::tools::resolve_write_or_capture(ctx, "edit_file", &input, path).await? {
            crate::tools::WriteOutcome::Write(p) => p,
            crate::tools::WriteOutcome::Pending(env) => return Ok(env),
        };

    let file_content = std::fs::read_to_string(&resolved)?;

    // Reject ledgers (a declared `entry_prefix`) — use doc(action="update") instead.
    // docs/issues/archive/2026-09-01-artifact-create-stamps-an-id-that-guard-locks-the-file.md
    crate::util::librarian_guard::guard_not_librarian_managed(
        path,
        &file_content,
        crate::util::librarian_guard::Access::Write,
    )?;

    // Working buffer — frontmatter mutation (if requested) lands here first,
    // then body edits run on the result. One atomic_write at the end keeps
    // mixed frontmatter+body edits transactional.
    let mut new_content = file_content.clone();

    // ── Frontmatter mutation (optional) ──────────────────────────
    let frontmatter_changed = if input["frontmatter"].is_object() {
        new_content = apply_frontmatter_mutation(&new_content, &input["frontmatter"])?;
        true
    } else {
        false
    };

    // ── Body edit mode detection ─────────────────────────────────
    let has_edits = input["edits"].is_array();
    let has_heading = input["heading"].is_string();
    let has_action = input["action"].is_string();

    if has_edits && (has_heading || has_action) {
        return Err(RecoverableError::with_hint(
            "edits array is mutually exclusive with top-level heading/action",
            "Use either edits=[] for batch mode, or heading+action for single edit.",
        )
        .into());
    }

    let has_body_edit = has_edits || has_heading || has_action;
    if !frontmatter_changed && !has_body_edit {
        return Err(RecoverableError::with_hint(
            "no operation specified",
            "Pass `frontmatter: {set:{...}, delete:[...]}`, `edits=[...]`, or `heading`+`action`.",
        )
        .into());
    }

    if has_edits {
        // ── Batch mode ───────────────────────────────────────────
        // Every edit resolves its heading against `snapshot` (the buffer as it
        // stood right after frontmatter mutation, before any body edit) rather
        // than a running mutated buffer — this is what makes the batch
        // order-independent. See `plan_batch`.
        let edits = input["edits"].as_array().unwrap();
        let snapshot = new_content.clone();
        let planned = plan_batch(&snapshot, edits, input["force"].as_bool().unwrap_or(false))?;
        new_content = apply_planned_edits(&snapshot, planned);
    } else if has_body_edit {
        // ── Single edit mode ─────────────────────────────────────
        let heading = crate::tools::require_str_param_or_hint(
            &input,
            "heading",
            &[],
            "Name the section to edit, e.g. heading=\"## Section\". For multiple edits use edits=[{heading, action, content}].",
        )?;
        // 1-indexed selector among identical headings — the only way to reach
        // either of two byte-identical ones. See `HeadingQuery`.
        let query = crate::markdown::headings::HeadingQuery::new(
            heading,
            input["occurrence"].as_u64().map(|n| n as usize),
        );
        let action = crate::tools::require_str_param_or_hint(
            &input,
            "action",
            &[],
            &format!(
                "Set action to one of: {}. E.g. action=\"replace\", body=\"...\".",
                SECTION_EDIT_ACTIONS.join(" | ")
            ),
        )?;
        require_dispatchable_action(action, "")?;

        new_content = if action == "edit" {
            let old_string = crate::tools::require_str_param(&input, "old_string")?;
            let new_string = require_new_string(&input, "", "body")?;
            let replace_all_val = parse_bool_param(&input["replace_all"]);
            perform_scoped_edit(&new_content, query, old_string, new_string, replace_all_val)
                .map_err(|e| prefix_scoped_error(e, "", "Check heading name and old_string."))?
        } else {
            let content = input["body"].as_str();
            if action == "replace" && !input["include_subsections"].as_bool().unwrap_or(false) {
                if let Ok(victims) = find_consumed_subsections(&new_content, query) {
                    if !victims.is_empty() {
                        return Err(subsection_guard_error(None, heading, &victims).into());
                    }
                }
            }
            perform_section_edit_ext(
                &new_content,
                query,
                action,
                content,
                input["at"].as_str(),
                input["force"].as_bool().unwrap_or(false),
            )
            .map_err(|e| {
                RecoverableError::with_hint(e.to_string(), "Check heading name and action.")
            })?
        };
    }

    // ── Body-shrink guard ──────────────────────────────────────
    // Refuse a write that cuts the file by >50% in EITHER bytes or lines,
    // unless the caller passed `force: true`. The predicate, the 200-byte
    // floor and the reason there are two dimensions all live in
    // crate::util::shrink_guard, shared with doc(update) and
    // memory(write) — three private copies is how the line-truncation gap
    // survived being fixed once.
    let force = input["force"].as_bool().unwrap_or(false);
    if !force {
        if let Some(report) = crate::util::shrink_guard::check(&file_content, &new_content) {
            return Err(RecoverableError::with_hint(
                format!(
                    "body-shrink guard: write to {} {}",
                    resolved.display(),
                    report.describe()
                ),
                "Use action='edit' with old_string/new_string for surgical mutation, or pass force=true if the shrinkage is intentional.",
            )
            .into());
        }
    }

    crate::util::fs::atomic_write(&resolved, &new_content)?;

    if let Ok(mut cov) = ctx.section_coverage.lock() {
        cov.update_mtime(&resolved);
    }

    ctx.agent
        .reload_config_if_project_toml_for(ctx.workspace_override.as_deref(), &resolved)
        .await;
    ctx.lsp.notify_file_changed(&resolved).await;
    ctx.agent
        .invalidate_call_edges_for(ctx.workspace_override.as_deref(), &resolved)
        .await;
    ctx.agent
        .mark_file_dirty_for(ctx.workspace_override.as_deref(), resolved.clone())
        .await;

    // Coverage hint: warn about unread sections.
    let all_headings = crate::markdown::headings::parse_all_headings(&new_content);
    if !all_headings.is_empty() {
        let heading_texts: Vec<String> = all_headings.iter().map(|h| h.text.clone()).collect();
        if let Ok(mut cov) = ctx.section_coverage.lock() {
            if let Some(hint) = cov.unread_hint(&resolved, &heading_texts) {
                return Ok(crate::tools::write_report::annotate(
                    json!({"status": "ok", "hint": hint}),
                    crate::tools::write_report::changed_lines(&file_content, &new_content),
                    &[],
                ));
            }
        }
    }

    Ok(crate::tools::write_report::annotate(
        json!("ok"),
        crate::tools::write_report::changed_lines(&file_content, &new_content),
        &[],
    ))
}
