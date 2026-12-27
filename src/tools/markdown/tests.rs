use crate::tools::Tool;

#[tokio::test]
async fn read_markdown_empty_file_returns_small_tier() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("empty.md");
    std::fs::write(&file, "").unwrap();

    let out = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert_eq!(out["content"].as_str(), Some(""));
    assert_eq!(out["lines"].as_u64(), Some(0));
    assert!(out.get("hint").is_none());
    assert!(out.get("file_id").is_none());
}

#[tokio::test]
async fn empty_file_returns_slim_shape() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.md");
    std::fs::write(&path, "").unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap()}),
        &ctx,
    )
    .await
    .unwrap();

    assert_eq!(result.get("content").and_then(|v| v.as_str()), Some(""));
    assert_eq!(result.get("lines").and_then(|v| v.as_u64()), Some(0));
    // `format` is now stamped by the `read()` wrapper on every result (Task 7 —
    // `read_file`'s `format_compact` uses it to pick the markdown renderer), so an
    // empty file carries it too; only the shape-slimming fields stay absent.
    assert_eq!(
        result.get("format").and_then(|v| v.as_str()),
        Some("markdown"),
        "expected `format: markdown`, got: {result}"
    );
    assert!(
        result.get("heading_count").is_none(),
        "expected no `heading_count` field, got: {result}"
    );
}

#[tokio::test]
async fn read_markdown_large_no_headings_hint_pivots_to_line_ranges() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("flat.md");
    // ~100KB of plain lines, no headings.
    let content: String = (0..10_000).map(|i| format!("line {}\n", i)).collect();
    std::fs::write(&file, &content).unwrap();

    let out = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(out.get("file_id").is_some(), "still large tier");
    assert_eq!(out["headings"].as_array().map(|a| a.len()), Some(0));
    let hint = out["hint"].as_str().unwrap();
    assert!(
        hint.contains("start_line"),
        "hint must mention start_line; got: {hint}"
    );
    assert!(
        !hint.contains("heading=\""),
        "hint must not suggest heading nav when there are no headings; got: {hint}"
    );
}

use crate::markdown::section_edit::{
    find_consumed_subsections, perform_scoped_edit, perform_section_edit, perform_section_edit_ext,
    PlannedEdit,
};

// ── perform_section_edit tests (moved from section_edit.rs) ──────────

use crate::agent::Agent;
use crate::lsp::LspManager;
use serde_json::json;
use tempfile::tempdir;

async fn test_ctx() -> crate::tools::ToolContext {
    crate::tools::ToolContext {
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
async fn project_ctx() -> (tempfile::TempDir, crate::tools::ToolContext) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    (
        dir,
        crate::tools::ToolContext {
            agent,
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
        },
    )
}
#[tokio::test]
async fn edit_markdown_outside_project_returns_pending_ack() {
    let (_dir, ctx) = project_ctx().await;
    let result = super::edit_markdown::edit(
        json!({
            "path": "/var/outside_ce_md/notes.md",
            "heading": "## Notes",
            "action": "replace",
            "body": "new body"
        }),
        &ctx,
    )
    .await
    .expect("out-of-scope edit should return Ok(pending_ack)");
    let handle = result["pending_ack"].as_str().expect("pending_ack handle");
    assert!(handle.starts_with("@ack_"), "got: {result}");
    let stored = ctx.output_buffer.get_pending_write(handle).unwrap();
    assert_eq!(stored.tool_name, "edit_file");
    assert_eq!(stored.input["body"], json!("new body"));
}

#[tokio::test]
async fn read_markdown_accepts_file_path_alias() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("doc.md");
    std::fs::write(&file, "# Title\n\nbody\n").unwrap();

    let out = super::read(json!({ "file_path": file.to_str().unwrap() }), &ctx)
        .await
        .expect("read_markdown should accept the file_path alias");
    assert!(out.to_string().contains("Title"), "got: {out}");
}

#[tokio::test]
async fn edit_markdown_accepts_file_path_alias() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    std::fs::write(&file, "# Title\n\nold body\n").unwrap();

    let result = super::edit_markdown::edit(
        json!({
            "file_path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "replace",
            "body": "new body"
        }),
        &ctx,
    )
    .await;
    assert!(
        result.is_ok(),
        "edit_markdown via file_path alias: {result:?}"
    );
    let body = std::fs::read_to_string(&file).unwrap();
    assert!(
        body.contains("new body"),
        "edit should have applied: {body}"
    );
}

/// The `content` -> `body` rename, driven through the REAL dispatch boundary so
/// the alias rewrite is exercised rather than assumed. `Tool::call()` is the
/// wrong level for this: `normalize_params` runs in `call_content`, so a direct
/// `call()` with `content` would simply drop it, which is the same observable a
/// broken alias produces.
///
/// Both directions are asserted. The canonical key alone is monotone under "the
/// alias was never declared", and the alias alone is monotone under "nothing was
/// renamed at all" — a build that still read `content` natively passes the
/// second and fails the first.
#[tokio::test]
async fn edit_file_takes_body_and_still_accepts_content_as_an_alias() {
    let (dir, ctx) = project_ctx().await;

    for (key, marker) in [("body", "via body"), ("content", "via content")] {
        let file = dir.path().join(format!("doc-{key}.md"));
        std::fs::write(&file, "# Title\n\nold body\n").unwrap();

        let out = crate::tools::edit_file::EditFile
            .call_content(
                json!({
                    "path": file.to_str().unwrap(),
                    "heading": "# Title",
                    "action": "replace",
                    key: marker,
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("edit_file via {key}: {e}"));

        let written = std::fs::read_to_string(&file).unwrap();
        assert!(
            written.contains(marker),
            "{key} must reach the markdown section writer; file is: {written}"
        );

        let rendered = format!("{out:?}");
        assert_eq!(
            rendered.contains("not a parameter of edit_file"),
            key == "content",
            "the alias route must announce the rewrite and the canonical route \
             must stay silent — got {rendered} for key {key}"
        );
    }
}

/// An `edits[]` item names its section text `body`, as the top level does. `content` is accepted
/// too (batch callers use it), and an item with both is refused: it has no single reading.
/// `usage.db`, 2026-11-28 to 2026-12-28: 20 of 20 items that said `body` were refused.
#[tokio::test]
async fn a_batch_item_takes_body_or_content_and_refuses_both() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("batch.md");
    let original = "# A\n\nold a\n\n# B\n\nold b\n";
    for key in ["body", "content"] {
        std::fs::write(&file, original).unwrap();
        for (action, text) in [("replace", "new a"), ("insert_after", "# C\n\nnew c\n")] {
            super::edit_markdown::edit(
                json!({
                    "path": file.to_str().unwrap(),
                    "edits": [{ "heading": "# A", "action": action, key: text }],
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("{key} with {action}: {e}"));
        }
        let after = std::fs::read_to_string(&file).unwrap();
        for part in ["new a", "new c", "old b"] {
            assert!(after.contains(part), "{key}: {part} is missing: {after}");
        }
        assert!(!after.contains("old a"), "{key}: {after}");

        let msg = format!(
            "{:?}",
            super::edit_markdown::edit(
                json!({
                    "path": file.to_str().unwrap(),
                    "edits": [{ "heading": "# B", "action": "edit", "old_string": "old b", key: "x" }],
                }),
                &ctx,
            )
            .await
        );
        assert!(
            msg.contains(&format!("Rename {key} to new_string")),
            "the refusal must name the key that the caller used: {msg}"
        );
    }

    std::fs::write(&file, original).unwrap();
    let msg = format!(
        "{:?}",
        super::edit_markdown::edit(
            json!({
                "path": file.to_str().unwrap(),
                "edits": [{ "heading": "# A", "action": "replace", "body": "x", "content": "y" }],
            }),
            &ctx,
        )
        .await
    );
    assert!(msg.contains("edits[0]: both body and content"), "{msg}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), original);
}

/// `action="edit"` + `content` is the mistake this whole guard exists for: `content`
/// is the right key for `replace` / `insert_*`, is declared in the same schema, and
/// was simply unread here — so `new_string` defaulted to `""` and the call DELETED
/// the match and returned success. Five such calls damaged four files in one
/// session, three of them reaching commits with a green gate.
///
/// The load-bearing assertion is the second one: refusing is good, but leaving the
/// file untouched is the property that was actually violated.
///
/// The key is spelled `body` at the top level since 2026-09-12 (`content` remains a
/// declared alias). The NAME of this test still says `content` on purpose: the
/// archived bug file below cites it by name in its regression-test table, and a
/// rename would silently invalidate that citation.
/// See `docs/issues/archive/2026-08-17-edit-markdown-edit-action-deletes-when-new-string-is-omitted.md`.
#[tokio::test]
async fn edit_action_with_content_instead_of_new_string_is_refused_and_changes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    let original = "# Title\n\nkeep this sentence\n";
    std::fs::write(&file, original).unwrap();

    let result = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "edit",
            "old_string": "keep this sentence",
            "body": "replaced sentence",
        }),
        &ctx,
    )
    .await;

    let msg = format!("{result:?}");
    assert!(
        msg.contains("new_string is required"),
        "must refuse rather than silently delete; got: {msg}"
    );
    assert!(
        msg.contains("body"),
        "the error must name the key the caller actually passed AT THIS LEVEL — \
         `body` here — or it reads as a \
         missing-param error and the caller re-sends the same key; got: {msg}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        original,
        "a refused edit must leave the file byte-identical — the original defect \
         deleted old_string and reported ok"
    );
}

/// The bare form: `action="edit"` with neither `new_string` nor `content`. Same
/// destructive default, without the wrong-key clue, so the hint has to teach the
/// explicit-empty-string form instead.
#[tokio::test]
async fn edit_action_without_any_replacement_key_is_refused() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    let original = "# Title\n\nkeep this sentence\n";
    std::fs::write(&file, original).unwrap();

    let result = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "edit",
            "old_string": "keep this sentence",
        }),
        &ctx,
    )
    .await;

    let msg = format!("{result:?}");
    assert!(
        msg.contains("new_string is required"),
        "omitting the replacement entirely must refuse; got: {msg}"
    );
    assert!(
        msg.contains("new_string=\\\"\\\"") || msg.contains(r#"new_string="""#),
        "the hint must name the explicit-empty form, since deletion is a real use \
         case that this guard would otherwise make unreachable; got: {msg}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        original,
        "a refused edit must leave the file byte-identical"
    );
}

/// Deliberate deletion stays reachable — and must, or this guard would trade one
/// defect for a missing capability. `new_string: ""` is the difference between
/// asking for a deletion and forgetting the replacement; the old default could
/// not tell those apart, which is the entire bug.
#[tokio::test]
async fn edit_action_with_explicit_empty_new_string_still_deletes() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    std::fs::write(&file, "# Title\n\ndrop this. keep this.\n").unwrap();

    let result = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "edit",
            "old_string": "drop this. ",
            "new_string": "",
        }),
        &ctx,
    )
    .await;
    assert!(
        result.is_ok(),
        "explicit empty replacement must apply: {result:?}"
    );

    let body = std::fs::read_to_string(&file).unwrap();
    assert!(
        !body.contains("drop this"),
        "deletion should have applied: {body}"
    );
    assert!(
        body.contains("keep this."),
        "only the match should go: {body}"
    );
}

/// Both keys present means the caller is describing two different actions at once.
/// Picking one silently is what let the original defect hide, so it is refused.
///
/// The whole-section key is `body` at this level since 2026-09-12; the test NAME
/// still says `content` because the archived bug file cites it by name.
#[tokio::test]
async fn edit_action_rejects_both_new_string_and_content() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    let original = "# Title\n\nalpha\n";
    std::fs::write(&file, original).unwrap();

    let result = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "edit",
            "old_string": "alpha",
            "new_string": "beta",
            "body": "gamma",
        }),
        &ctx,
    )
    .await;

    let msg = format!("{result:?}");
    assert!(
        msg.contains("both new_string and body"),
        "an ambiguous pair must be refused, not silently resolved, and the refusal \
         must name this level's key (`body`), not the nested one; got: {msg}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        original,
        "a refused edit must leave the file byte-identical"
    );
}

/// `edit_markdown` shares the shrink predicate with `doc(update)` and
/// `memory(write)` (`crate::util::shrink_guard`), and until 2026-08-29 all three
/// tested only bytes. This surface had no shrink-guard coverage at all, so the
/// line arm is pinned here rather than assumed to come along with the shared
/// helper.
///
/// The fixture's lines must be of UNEQUAL length. With uniform lines the byte
/// and line ratios are the same number, so the test would pass with the line arm
/// deleted — see `util::shrink_guard::tests::a_uniform_fixture_cannot_tell_the_arms_apart`.
#[tokio::test]
async fn shrink_guard_blocks_a_line_truncation_that_keeps_the_bytes() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("wide.md");

    // Fat lines at the front carry the bytes; thin ones behind carry the lines.
    let fat: Vec<String> = (0..10).map(|_| "X".repeat(1000)).collect();
    let thin: Vec<String> = (0..90).map(|_| "y".repeat(10)).collect();
    let body = format!("{}\n{}", fat.join("\n"), thin.join("\n"));
    let original = format!("# Title\n\n{body}\n");
    std::fs::write(&file, &original).unwrap();

    let truncated = fat.join("\n");
    assert!(
        truncated.len() * 2 >= original.len(),
        "fixture must keep a majority of BYTES or the byte arm catches it and \
         this proves nothing about lines"
    );

    let result = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "replace",
            "body": truncated,
        }),
        &ctx,
    )
    .await;

    let msg = format!("{result:?}");
    assert!(
        msg.contains("body-shrink guard"),
        "a 90% line truncation must be refused; got: {msg}"
    );
    assert!(
        msg.contains("lines"),
        "the message must name the dimension that tripped — telling the caller \
         bytes shrank when they did not is how a warning gets ignored; got: {msg}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        original,
        "a refused write must leave the file byte-identical"
    );
}

/// The escape hatch still works on the new arm: the same truncation goes
/// through with `force: true`. Without this, a guard that over-fires would have
/// no way out and the fix would be worse than the bug.
#[tokio::test]
async fn shrink_guard_line_arm_yields_to_force() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("wide_forced.md");

    let fat: Vec<String> = (0..10).map(|_| "X".repeat(1000)).collect();
    let thin: Vec<String> = (0..90).map(|_| "y".repeat(10)).collect();
    let original = format!("# Title\n\n{}\n{}\n", fat.join("\n"), thin.join("\n"));
    std::fs::write(&file, &original).unwrap();

    let result = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "replace",
            "body": fat.join("\n"),
            "force": true,
        }),
        &ctx,
    )
    .await;

    assert!(result.is_ok(), "force must bypass the line arm: {result:?}");
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(
        after.lines().count() < original.lines().count(),
        "the forced write must actually have shrunk the file"
    );
}

/// The batch path is a SECOND read site with its own copy of the default, so a fix
/// applied only to the single-edit path leaves the hole open here. Covered
/// separately for that reason, not for symmetry.
#[test]
fn batch_edit_action_requires_new_string() {
    let doc = "## A\n\nhello world\n";
    let edits = json!([{
        "heading": "## A",
        "action": "edit",
        "old_string": "hello",
        "content": "goodbye",
    }]);
    let err = crate::markdown::section_edit::plan_batch(doc, edits.as_array().unwrap(), false)
        .expect_err("batch edit without new_string must be refused")
        .to_string();
    assert!(
        err.contains("new_string is required"),
        "batch path must refuse too; got: {err}"
    );
    assert!(
        err.contains("edits[0]"),
        "batch errors must locate the offending entry; got: {err}"
    );
}

/// The ambiguity gate lives in `plan_scoped_edit`; this asserts it REACHES a caller
/// with the offending entry located. That is not free: `prefix_scoped_error` must
/// downcast and preserve the `RecoverableError`, and a plain `anyhow` would lose the
/// count and the line list to the generic fallback hint. An alarm nothing reaches is
/// exactly as informative as no alarm.
#[test]
fn batch_edit_ambiguous_old_string_is_refused_and_located() {
    let doc = "## A\n\nrow one\nrow one\n";
    let edits = json!([{
        "heading": "## A",
        "action": "edit",
        "old_string": "row one",
        "new_string": "row X",
    }]);
    let err = crate::markdown::section_edit::plan_batch(doc, edits.as_array().unwrap(), false)
        .expect_err("an ambiguous old_string must be refused in batch mode too")
        .to_string();
    assert!(err.contains("found 2 times"), "{err}");
    assert!(
        err.contains("lines 3, 4"),
        "must survive prefixing intact; got: {err}"
    );
    assert!(
        err.contains("edits[0]"),
        "batch errors must locate the offending entry; got: {err}"
    );
}

/// Synthesize markdown content with `lines` total lines and `sections` H2 sections.
fn synth_md(lines: usize, sections: usize) -> String {
    let mut out = String::from("# Title\n\n");
    let per_section = (lines.saturating_sub(2) / sections.max(1)).max(1);
    for i in 0..sections {
        out.push_str(&format!("## Section {}\n\n", i + 1));
        for _ in 0..per_section {
            out.push_str("body line\n");
        }
    }
    out
}

#[tokio::test]
async fn read_markdown_small_returns_full_content_no_hint() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("small.md");
    // synth_md(30, 0) → only a "# Title" heading (1 heading total) → below the ≥2
    // threshold, so no nav hint is emitted.  The 2-section variant is covered by
    // `small_file_with_multiple_sections_gets_nav_hint`.
    std::fs::write(&file, synth_md(30, 0)).unwrap();

    let out = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(
        out.get("content").is_some(),
        "small tier must include content"
    );
    assert!(
        out.get("hint").is_none(),
        "small tier must not include hint when fewer than 2 sections"
    );
    assert!(out.get("file_id").is_none(), "small tier must not buffer");
    assert!(
        out.get("heading_map").is_none(),
        "small tier has no heading_map"
    );
    assert!(
        out.get("heading_count").is_none(),
        "small tier must not report heading_count (dropped in B4)"
    );
}

#[tokio::test]
async fn read_markdown_medium_returns_content_with_hint() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("medium.md");
    // 300 lines: > LINE_SOFT_CAP (150) but well under INLINE_BYTE_BUDGET.
    std::fs::write(&file, synth_md(300, 6)).unwrap();

    let out = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(out.get("content").is_some(), "medium tier includes content");
    assert!(out.get("hint").is_some(), "medium tier includes hint");
    assert!(out.get("lines").is_some(), "medium tier reports line count");
    assert!(out.get("file_id").is_none(), "medium tier does not buffer");
    let hint = out["hint"].as_str().unwrap();
    assert!(
        hint.contains("heading="),
        "hint must reference heading-nav recipe"
    );
}

#[tokio::test]
async fn read_markdown_large_returns_summary_no_content() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("large.md");
    // Force byte size above INLINE_BYTE_BUDGET. Each "body line\n" = 10 bytes;
    // 10_000 lines ≈ 100KB, comfortably above typical INLINE_BYTE_BUDGET.
    std::fs::write(&file, synth_md(10_000, 20)).unwrap();

    let out = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    assert!(
        out.get("content").is_none(),
        "large tier must NOT include content"
    );
    assert!(
        out.get("file_id").is_some(),
        "large tier buffers with file_id"
    );
    assert!(
        out.get("headings").is_some(),
        "large tier includes headings"
    );
    assert!(out.get("hint").is_some(), "large tier includes hint");
    assert!(out.get("lines").is_some());
    let hint = out["hint"].as_str().unwrap();
    assert!(hint.contains("heading="), "hint mentions heading nav");
    assert!(
        hint.contains("@file_"),
        "hint references the file_id to steer reuse; got: {hint}"
    );
}

#[tokio::test]
async fn read_markdown_large_includes_hint_referencing_file_id() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("big.md");
    std::fs::write(&file, synth_md(10_000, 20)).unwrap();

    let out = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();

    let hint = out["hint"]
        .as_str()
        .expect("large-tier response must include hint");
    assert!(
        hint.contains("@file_"),
        "hint must reference the file_id to steer reuse, got: {hint}"
    );
}

#[tokio::test]
async fn heading_on_large_section_returns_ok_false_with_hint_and_section_map() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("big.md");
    // One H1 containing many H2 subsections — H1 match will be oversized.
    let mut body = String::from("# Root\n\n");
    for i in 0..200 {
        body.push_str(&format!("## Sub {i}\n\n"));
        body.push_str(&"word ".repeat(500));
        body.push_str("\n\n");
    }
    std::fs::write(&file, &body).unwrap();

    let err = super::read(
        json!({ "path": file.to_str().unwrap(), "heading": "# Root" }),
        &ctx,
    )
    .await
    .unwrap_err();

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("oversized heading must be RecoverableError (isError:false)");
    assert!(
        rec.message.contains("too large") || rec.message.contains("exceeds"),
        "error message should explain oversize; got: {}",
        rec.message
    );
    let hint = rec.hint().expect("expected Hint guidance");
    assert!(
        hint.contains("@file_") || hint.contains("section_map") || hint.contains("start_line"),
        "hint must steer to file_id/section_map/line-range; got: {hint}"
    );
    assert!(
        rec.extra.get("file_id").is_some(),
        "extra must include file_id for subsequent buffer-ref reads"
    );
    let sm = rec
        .extra
        .get("section_map")
        .expect("extra must include nested section_map");
    let arr = sm.as_array().expect("section_map is an array");
    assert!(
        !arr.is_empty(),
        "section_map must list nested sub-headings (H2s under H1)"
    );
    let first = &arr[0];
    assert!(
        first.get("h").is_some() && first.get("l").is_some(),
        "section_map entries must use {{h, l}} shape; got: {first}"
    );
    assert!(
        rec.extra.get("next_actions").is_some(),
        "extra must include concrete next_actions"
    );
}

/// R3, the heading-shaped twin of the ranged-read case: an oversized SECTION names the FILE's
/// one handle, the same handle a whole read of the file names, and that handle follows the
/// file when it is rewritten.
///
/// History: bug `docs/issues/archive/2026-08-25-file-slice-handle-refreshes-to-whole-file.md`.
/// The section used to get a handle of its own holding only the section, made a snapshot so a
/// refresh could not widen it into the document while its numbers described the section. Under
/// R3 the section has no handle of its own, and every number the oversized response states is
/// in the file's line numbers, so following the file widens nothing it described.
#[tokio::test]
async fn a_section_read_names_the_files_one_handle_which_follows_the_file() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("big.md");
    let mut body = String::from("# Root\n\n");
    for i in 0..200 {
        body.push_str(&format!("## Sub {i}\n\n"));
        body.push_str(&"word ".repeat(500));
        body.push_str("\n\n");
    }
    std::fs::write(&file, &body).unwrap();

    let err = super::read(
        json!({ "path": file.to_str().unwrap(), "heading": "# Root" }),
        &ctx,
    )
    .await
    .unwrap_err();
    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("oversized heading must be RecoverableError");
    let file_id = rec
        .extra
        .get("file_id")
        .and_then(|v| v.as_str())
        .expect("extra must include file_id")
        .to_string();
    assert_eq!(
        ctx.output_buffer.get_stream(&file_id).as_deref(),
        Some(body.as_str()),
        "the section names the handle holding the whole file"
    );
    let whole = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        whole["file_id"].as_str(),
        Some(file_id.as_str()),
        "a whole read of the same file must name the same handle"
    );

    // Rewrite the document entirely and advance its mtime past the entry's.
    std::fs::write(&file, "# Different\n\nnothing to see here\n").unwrap();
    let future = std::time::SystemTime::now() + std::time::Duration::from_secs(2);
    filetime::set_file_mtime(&file, filetime::FileTime::from_system_time(future)).unwrap();

    assert_eq!(
        ctx.output_buffer.get_stream(&file_id).as_deref(),
        Some("# Different\n\nnothing to see here\n"),
        "the file's handle must follow the file"
    );
}

/// Bug 2026-08-25-read-markdown-next-actions-uses-file-line-numbers, restated under R3.
///
/// Every number the oversized-section payload hands back must address the handle it names,
/// proven by FOLLOWING it. The bug was a section-only handle steered with the section's file
/// lines (start_line=304 against a 207-line buffer). Under R3 the handle IS the file, so the
/// numbers are the file's lines and must be stated that way: the range route starts at the
/// section's own first line (`line_range[0]`), not at 1.
///
/// A fixture whose section starts at line 1 passes under both frames, because they coincide
/// there. That is why `heading_on_large_section_returns_ok_false_with_hint_and_section_map`
/// does not catch a frame error — its `# Root` is at line 1. Here the section starts at file
/// line 304.
#[tokio::test]
async fn oversized_section_steering_numbers_are_the_files_lines_on_its_one_handle() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("deep.md");

    let mut body = String::from("# Doc\n\n");
    for i in 1..=300 {
        body.push_str(&format!("filler line {i}\n"));
    }
    body.push_str("\n## Big\n\n");
    for s in ["A", "B"] {
        body.push_str(&format!("### Sub {s}\n\n"));
        for i in 1..=100 {
            body.push_str(&format!("sub {s} content line {i} {}\n", "a".repeat(52)));
        }
        body.push('\n');
    }
    std::fs::write(&file, &body).unwrap();

    let err = super::read(
        json!({ "path": file.to_str().unwrap(), "heading": "## Big" }),
        &ctx,
    )
    .await
    .unwrap_err();
    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("oversized heading must be RecoverableError");
    let file_id = rec.extra["file_id"]
        .as_str()
        .expect("extra must include file_id")
        .to_string();
    let (start_ln, end_ln) = (
        rec.extra["line_range"][0].as_u64().unwrap(),
        rec.extra["line_range"][1].as_u64().unwrap(),
    );
    assert_eq!(start_ln, 304, "fixture: `## Big` is file line 304");

    let actions: Vec<&str> = rec.extra["next_actions"]
        .as_array()
        .expect("next_actions array")
        .iter()
        .filter_map(|a| a.as_str())
        .collect();

    // 1. The line-range action names the section's lines in the file, which are the handle's.
    //    Followed, its first line is the section's heading.
    let range_action = actions
        .iter()
        .find(|s| s.contains("start_line="))
        .unwrap_or_else(|| panic!("expected a line-range next_action, got: {actions:?}"));
    assert_eq!(
        *range_action,
        format!("read_file({file_id:?}, start_line={start_ln}, end_line={end_ln})"),
        "the range route must span the section in the file's line numbers"
    );
    let head = super::read(
        json!({ "path": &file_id, "start_line": start_ln, "end_line": start_ln }),
        &ctx,
    )
    .await
    .unwrap_or_else(|e| panic!("line {start_ln} must be readable in {file_id}: {e}"));
    assert_eq!(
        head["content"].as_str(),
        Some("## Big"),
        "the range route's first line must be the section heading; got: {head}"
    );

    // 2. The sub-heading action must be pasteable — the heading needs quoting.
    let heading_action = actions
        .iter()
        .find(|s| s.contains("heading="))
        .unwrap_or_else(|| panic!("expected a sub-heading next_action, got: {actions:?}"));
    assert!(
        heading_action.contains("heading=\"### Sub A\""),
        "the heading argument must be quoted to be pasteable; got: {heading_action}"
    );

    // 3. section_map's line numbers address the handle too: the file's line of `### Sub A`
    //    (306), proven by following the number.
    let sm = rec.extra["section_map"]
        .as_array()
        .expect("section_map array");
    let first_line = sm[0]["l"].as_u64().expect("section_map entry has l");
    assert_eq!(first_line, 306, "`### Sub A` is file line 306: {sm:?}");
    let probe = super::read(
        json!({ "path": &file_id, "start_line": first_line, "end_line": first_line }),
        &ctx,
    )
    .await
    .unwrap_or_else(|e| panic!("section_map line {first_line} must be readable in {file_id}: {e}"));
    assert!(
        probe["content"]
            .as_str()
            .unwrap_or("")
            .contains("### Sub A"),
        "section_map line {first_line} should land on '### Sub A' inside {file_id}; got: {probe}"
    );
}

// ── BUG-043: subsection-consumption detection ──────────────────────────

/// `find_consumed_subsections` returns empty when the section has no nested
/// sub-headings — safe to `replace` without losing structure.
#[test]
fn find_consumed_subsections_empty_for_leaf_section() {
    let content = "# Title\n## Setup\nsome content\n## Usage\nuse it\n";
    let result = find_consumed_subsections(content, "## Setup").unwrap();
    assert!(
        result.is_empty(),
        "leaf section has no subsections to consume: {result:?}"
    );
}

/// Core BUG-043 repro: `## File Map` is the only level-2 heading and is
/// followed only by level-3 task headings. Its section extends to EOF,
/// so `replace` would wipe every `###` task. `find_consumed_subsections`
/// must return those `###` headings so the tool can refuse the edit.
#[test]
fn find_consumed_subsections_lists_level3_children_under_level2() {
    let content = "\
# Plan
intro

## File Map
map body

### Task A
work
### Task B
more work
### Task C
even more
";
    let result = find_consumed_subsections(content, "## File Map").unwrap();
    assert_eq!(
        result,
        vec![
            "### Task A".to_string(),
            "### Task B".to_string(),
            "### Task C".to_string(),
        ],
        "must list every heading that would be wiped by replace"
    );
}

/// Sibling `##` heading is NOT a child — doesn't count as consumed.
#[test]
fn find_consumed_subsections_stops_at_sibling_heading() {
    let content = "# Title\n## Setup\n### Step 1\ndo it\n## Usage\nuse it\n";
    let result = find_consumed_subsections(content, "## Setup").unwrap();
    assert_eq!(
        result,
        vec!["### Step 1".to_string()],
        "only the ### under ## Setup is consumed; ## Usage is a sibling"
    );
}
/// When the document's fences do not balance, every fence line is text (the rule of
/// `parse_all_headings`), so a `###` after a stray fence in the section is a subsection that a
/// `replace` would wipe, and it is listed.
#[test]
fn find_consumed_subsections_reads_fences_by_the_whole_documents_balance() {
    let content = "## A\n\n```\nstray\n\n### Sub\n\ns\n\n## B\n\nb\n";
    let result = find_consumed_subsections(content, "## A").unwrap();
    assert_eq!(result, vec!["### Sub"]);
    // Balanced, the fenced `###` is code and is not listed.
    let content = "## A\n\n```\n### code\n```\n\n### Sub\n\ns\n\n## B\n";
    let result = find_consumed_subsections(content, "## A").unwrap();
    assert_eq!(result, vec!["### Sub"]);
}

#[test]
fn replace_body_only() {
    let content = "# Title\n## Setup\nold content\nmore old\n## Usage\nuse it\n";
    let result =
        perform_section_edit(content, "## Setup", "replace", Some("new content\n")).unwrap();
    assert_eq!(
        result,
        "# Title\n## Setup\n\nnew content\n## Usage\nuse it\n"
    );
}

#[test]
fn replace_with_heading() {
    let content = "# Title\n## Setup\nold content\n## Usage\nuse it\n";
    let result = perform_section_edit(
        content,
        "## Setup",
        "replace",
        Some("## Installation\nnew steps\n"),
    )
    .unwrap();
    assert_eq!(
        result,
        "# Title\n## Installation\nnew steps\n## Usage\nuse it\n"
    );
}

/// THE SEPARATOR BEFORE A SIBLING HEADING BELONGS TO THE DOCUMENT, NOT TO THE SECTION.
/// `compute_section_end` returns the next heading's line index, so the blank line before
/// it falls INSIDE the replaced span; the replacement then ends with exactly one `\n`
/// (`ensure_trailing_newline`), and the separator is gone. Silent: content is intact, the
/// heading map still reads correctly, and the response is `{updated: true}`.
///
/// LOAD-BEARING FIXTURE DETAIL — the blank lines. Every other fixture in this file is
/// compact markdown (`"# Title\n## Setup\nold content\n"`) with no blank line anywhere, so
/// the separator question CANNOT ARISE in them and all of them passed throughout the
/// defect's life. Tidying the blank lines out of these three tests leaves them green and
/// no longer discriminating.
///
/// Fix is PRESERVATION, not normalisation: the number of blank lines before the boundary
/// heading is counted in the original and re-emitted, so a genuinely compact document is
/// still returned byte-identical. That is why the compact fixtures above stay green.
/// See `docs/issues/archive/2026-09-15-doc-section-replace-drops-the-blank-line-before-the-next-heading.md`.
#[test]
fn replace_preserves_the_blank_line_before_the_next_heading() {
    let content = "# Title\n\n## Setup\n\nold content\n\n## Usage\n\nuse it\n";
    let result =
        perform_section_edit(content, "## Setup", "replace", Some("new content\n")).unwrap();
    assert_eq!(
        result,
        "# Title\n\n## Setup\n\nnew content\n\n## Usage\n\nuse it\n"
    );
}

/// Same boundary, different action. `insert_before` splices at the target heading's line
/// start, so the document's existing blank line ends up ABOVE the inserted text and the
/// inserted text butts against the heading it was inserted before. Nothing is destroyed
/// here — the separation is displaced — which is why "preserve what the span destroyed"
/// is the wrong frame and "the boundary before a heading carries the document's
/// separation" is the right one.
#[test]
fn insert_before_keeps_the_new_section_separated_from_the_target() {
    let content = "# Title\n\n## Setup\n\nsteps\n";
    let result = perform_section_edit(
        content,
        "## Setup",
        "insert_before",
        Some("## Intro\n\nwords\n"),
    )
    .unwrap();
    assert_eq!(
        result,
        "# Title\n\n## Intro\n\nwords\n\n## Setup\n\nsteps\n"
    );
}

/// The third arm, and the one measured in the wild on 2026-09-16: two
/// `insert_after` + `at: "end-of-section"` calls into two bug files each cost the blank
/// line before the NEXT `##`. The bug file originally named `replace` as the trigger, so a
/// reader would not have checked after an insert.
#[test]
fn insert_after_keeps_the_new_section_separated_from_the_following_heading() {
    let content = "# Title\n\n## Setup\n\nsteps\n\n## Usage\n\nuse it\n";
    let result = perform_section_edit(
        content,
        "## Setup",
        "insert_after",
        Some("### Detail\n\nmore\n"),
    )
    .unwrap();
    assert_eq!(
        result,
        "# Title\n\n## Setup\n\nsteps\n\n### Detail\n\nmore\n\n## Usage\n\nuse it\n"
    );
}

#[test]
fn replace_empty_section() {
    let content = "# Title\n## Empty\n## Next\nstuff\n";
    let result =
        perform_section_edit(content, "## Empty", "replace", Some("now has content\n")).unwrap();
    assert_eq!(
        result,
        "# Title\n## Empty\n\nnow has content\n## Next\nstuff\n"
    );
}

#[test]
fn insert_before() {
    let content = "# Title\n## Setup\ncontent\n";
    let result = perform_section_edit(
        content,
        "## Setup",
        "insert_before",
        Some("## Prerequisites\ninstall stuff\n"),
    )
    .unwrap();
    assert_eq!(
        result,
        "# Title\n## Prerequisites\ninstall stuff\n## Setup\ncontent\n"
    );
}
/// The repro from `docs/issues/archive/2026-10-02-edit-file-insert-before-with-a-headingless-body-lands-in-the-previous-section.md`.
const HEADINGLESS_INSERT_FIXTURE: &str =
    "# Title\n\nIntro paragraph.\n\n## First\n\nFirst body.\n\n## Second\n\nSecond body.\n";

/// `insert_before` adds a SIBLING section. A body with no heading line adds no section: the
/// splice lands at the target heading's line start, i.e. at the END OF THE PRECEDING
/// section, and the call used to report ok. It is refused instead, and the file is untouched.
#[tokio::test]
async fn a_headingless_insert_before_is_refused_and_writes_nothing() {
    use crate::error::RecoverableError;
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    std::fs::write(&file, HEADINGLESS_INSERT_FIXTURE).unwrap();

    let err = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "## Second",
            "action": "insert_before",
            "body": "A new section body with no heading line.\n",
        }),
        &ctx,
    )
    .await
    .expect_err("a headingless insert_before cannot be a sibling section");

    let rec = err
        .downcast_ref::<RecoverableError>()
        .unwrap_or_else(|| panic!("must be a RecoverableError, not a fatal one: {err:#}"));
    let text = rec.to_string();
    assert!(
        text.contains("insert_before") && text.contains("heading"),
        "the refusal must name the action and the missing heading: {text}"
    );
    assert!(
        rec.hint().is_some_and(|h| h.contains("heading")),
        "the refusal must carry a corrective hint: {rec:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        HEADINGLESS_INSERT_FIXTURE,
        "a refused edit must not touch the file"
    );
}

/// Same refusal through the `edits[]` batch path, which reaches `plan_section_edit` by its
/// own route. An earlier edit in the batch must not be applied either: the batch is atomic.
#[tokio::test]
async fn a_headingless_insert_before_in_a_batch_is_refused_and_writes_nothing() {
    use crate::error::RecoverableError;
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    std::fs::write(&file, HEADINGLESS_INSERT_FIXTURE).unwrap();

    let err = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "edits": [
                { "heading": "## First", "action": "replace", "content": "swapped\n" },
                { "heading": "## Second", "action": "insert_before", "content": "no heading here\n" },
            ],
        }),
        &ctx,
    )
    .await
    .expect_err("a headingless insert_before in a batch cannot be a sibling section");

    let rec = err
        .downcast_ref::<RecoverableError>()
        .unwrap_or_else(|| panic!("must be a RecoverableError, not a fatal one: {err:#}"));
    assert!(
        rec.to_string().contains("edits[1]"),
        "the refusal must locate the offending batch entry: {rec}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        HEADINGLESS_INSERT_FIXTURE,
        "an atomic batch with a refused entry must write nothing"
    );
}

/// Positive twin of the two refusals above: an `insert_before` whose body OPENS with a
/// heading is a real sibling section, and lands as one, through both entry points. Without
/// this an implementation that refuses every `insert_before` would satisfy the tests above.
#[tokio::test]
async fn an_insert_before_with_a_leading_heading_still_adds_the_section() {
    let (dir, ctx) = project_ctx().await;
    let want = "# Title\n\nIntro paragraph.\n\n## First\n\nFirst body.\n\n## Middle\n\nmiddle text\n\n## Second\n\nSecond body.\n";

    let single = dir.path().join("single.md");
    std::fs::write(&single, HEADINGLESS_INSERT_FIXTURE).unwrap();
    super::edit_markdown::edit(
        json!({
            "path": single.to_str().unwrap(),
            "heading": "## Second",
            "action": "insert_before",
            "body": "## Middle\n\nmiddle text\n",
        }),
        &ctx,
    )
    .await
    .expect("a heading-leading insert_before must apply");
    assert_eq!(std::fs::read_to_string(&single).unwrap(), want);

    let batch = dir.path().join("batch.md");
    std::fs::write(&batch, HEADINGLESS_INSERT_FIXTURE).unwrap();
    super::edit_markdown::edit(
        json!({
            "path": batch.to_str().unwrap(),
            "edits": [
                { "heading": "## Second", "action": "insert_before", "content": "## Middle\n\nmiddle text\n" },
            ],
        }),
        &ctx,
    )
    .await
    .expect("a heading-leading insert_before must apply in a batch");
    assert_eq!(std::fs::read_to_string(&batch).unwrap(), want);
}

/// What counts as "opens with a heading" is decided on the FIRST NON-BLANK line, and it
/// must be a real ATX heading. Each case here is refused for a different reason a lazier
/// predicate (`contains('#')`, `starts_with('#')`, "any heading anywhere") would miss; the
/// last one is the accepted counterpart, so the predicate cannot be "always refuse".
#[test]
fn insert_before_heading_detection_uses_the_first_non_blank_line() {
    let content = HEADINGLESS_INSERT_FIXTURE;
    let plan = |body: &str| {
        let off = crate::markdown::section_edit::LineOffsets::new(content);
        crate::markdown::section_edit::plan_section_edit(
            content,
            &off,
            "## Second",
            "insert_before",
            Some(body),
            None,
            false,
            0,
        )
    };

    for (why, body) in [
        ("empty body", ""),
        ("blank-only body", "\n\n"),
        ("hashtag, no space after the #", "#hashtag line\n"),
        ("seven hashes is not a heading", "####### too deep\n"),
        (
            "prose BEFORE the heading still lands in the preceding section",
            "lead-in prose\n\n## Middle\n\nbody\n",
        ),
        (
            "a heading only inside a code fence is not a heading",
            "```\n## not a heading\n```\n",
        ),
    ] {
        assert!(plan(body).is_err(), "{why}: must be refused, body {body:?}");
    }

    for (why, body) in [
        ("leading blank lines are skipped", "\n\n## Middle\n\nbody\n"),
        (
            "any level opens a sibling-or-nested section",
            "### Deeper\n\nbody\n",
        ),
        ("a heading with no trailing newline", "## Middle"),
    ] {
        assert!(plan(body).is_ok(), "{why}: must be accepted, body {body:?}");
    }
}

/// `insert_after` is NOT given the same rule: a headingless body is the documented way to
/// append prose to a section (`at` default `end-of-section`) or to its opening
/// (`at="after-heading-line"`). Pinned through the real entry point so a blanket
/// "both inserts need a heading" change cannot slip in as a drive-by.
#[tokio::test]
async fn a_headingless_insert_after_still_appends_to_the_section() {
    let (dir, ctx) = project_ctx().await;

    let end = dir.path().join("end.md");
    std::fs::write(&end, HEADINGLESS_INSERT_FIXTURE).unwrap();
    super::edit_markdown::edit(
        json!({
            "path": end.to_str().unwrap(),
            "heading": "## First",
            "action": "insert_after",
            "body": "appended prose\n",
        }),
        &ctx,
    )
    .await
    .expect("a headingless insert_after must still apply");
    assert_eq!(
        std::fs::read_to_string(&end).unwrap(),
        "# Title\n\nIntro paragraph.\n\n## First\n\nFirst body.\n\nappended prose\n\n## Second\n\nSecond body.\n"
    );

    let batch = dir.path().join("batch.md");
    std::fs::write(&batch, HEADINGLESS_INSERT_FIXTURE).unwrap();
    super::edit_markdown::edit(
        json!({
            "path": batch.to_str().unwrap(),
            "edits": [
                { "heading": "## First", "action": "insert_after", "at": "after-heading-line", "content": "opening prose\n" },
            ],
        }),
        &ctx,
    )
    .await
    .expect("a headingless insert_after must still apply in a batch");
    assert!(
        std::fs::read_to_string(&batch)
            .unwrap()
            .contains("## First\nopening prose\n"),
        "after-heading-line insert must land directly under the heading"
    );
}

#[test]
fn insert_after() {
    let content = "# Title\n## Setup\ncontent\n## Usage\nuse it\n";
    let result = perform_section_edit(
        content,
        "## Setup",
        "insert_after",
        Some("\n## Testing\ntest it\n"),
    )
    .unwrap();
    assert_eq!(
        result,
        "# Title\n## Setup\ncontent\n\n## Testing\ntest it\n## Usage\nuse it\n"
    );
}

#[test]
fn remove_section() {
    let content = "# Title\n## Setup\ncontent\n\n## Usage\nuse it\n";
    let result = perform_section_edit(content, "## Setup", "remove", None).unwrap();
    assert_eq!(result, "# Title\n## Usage\nuse it\n");
}

#[test]
fn remove_last_section() {
    let content = "# Title\n## Setup\ncontent\n";
    let result = perform_section_edit(content, "## Setup", "remove", None).unwrap();
    assert_eq!(result, "# Title\n");
}

#[test]
fn nested_section_replace() {
    let content = "# Title\n## Parent\nparent text\n### Child\nchild text\n## Sibling\nsibling\n";
    let result =
        perform_section_edit(content, "## Parent", "replace", Some("replaced all\n")).unwrap();
    assert_eq!(
        result,
        "# Title\n## Parent\n\nreplaced all\n## Sibling\nsibling\n"
    );
}

#[test]
fn trailing_newline_normalization() {
    let content = "# Title\n## Setup\ncontent";
    let result = perform_section_edit(content, "## Setup", "replace", Some("new")).unwrap();
    assert!(
        result.ends_with('\n'),
        "result should end with newline: {:?}",
        result
    );
}

#[test]
fn replace_body_preserves_blank_line_after_heading() {
    let content = "# Title\n\n## Goals\n\n- item 1\n- item 2\n\n## Next\n\nmore\n";
    let result = perform_section_edit(content, "Goals", "replace", Some("- new item\n")).unwrap();
    assert!(
        result.contains("## Goals\n\n- new item\n"),
        "should have blank line between heading and body: {:?}",
        result
    );
}

#[test]
fn replace_body_no_double_blank_when_content_starts_with_newline() {
    let content = "# Title\n\n## Goals\n\n- item 1\n";
    let result = perform_section_edit(content, "Goals", "replace", Some("\n- new item\n")).unwrap();
    assert!(
        result.contains("## Goals\n\n- new item\n"),
        "should not produce double blank line: {:?}",
        result
    );
    assert!(
        !result.contains("## Goals\n\n\n"),
        "must not have triple newline: {:?}",
        result
    );
}

#[test]
fn remove_only_section() {
    let content = "## Only\ncontent\n";
    let result = perform_section_edit(content, "## Only", "remove", None).unwrap();
    assert!(result.trim().is_empty() || result == "\n");
}

#[test]
fn consecutive_edits() {
    let content = "# Title\n## A\noriginal a\n## B\noriginal b\n";
    let after_first =
        perform_section_edit(content, "## A", "replace", Some("updated a\n")).unwrap();
    assert!(after_first.contains("updated a"));
    let after_second =
        perform_section_edit(&after_first, "## B", "replace", Some("updated b\n")).unwrap();
    assert!(after_second.contains("updated a"));
    assert!(after_second.contains("updated b"));
}

#[test]
fn smart_replace_detection_non_heading() {
    let content = "# Title\n## Setup\nold content\n";
    let result =
        perform_section_edit(content, "## Setup", "replace", Some("#hashtag comment\n")).unwrap();
    assert!(result.contains("## Setup"));
    assert!(result.contains("#hashtag comment"));
}
#[test]
fn replace_with_deeper_heading_preserves_target_heading() {
    // Regression for docs/issues/archive/2026-07-02-edit-markdown-replace-drops-target-heading-on-heading-shaped-content.md:
    // new content whose first line is a heading at a DEEPER level than the
    // target is a subsection of the target, not a replacement for the
    // target's own heading line -- the target heading must survive.
    let content = "# Title\n## Unreleased\n### Added\nold entry\n## Next\nstuff\n";
    let result = perform_section_edit(
        content,
        "## Unreleased",
        "replace",
        Some("### Added\nnew entry\n"),
    )
    .unwrap();
    assert_eq!(
        result,
        "# Title\n## Unreleased\n\n### Added\nnew entry\n## Next\nstuff\n"
    );
}

#[test]
fn heading_inside_code_block_edit() {
    // A heading inside a fenced code block is part of the section body,
    // so replacing the section should consume it.
    let content = "# Title\n## Real\ncontent\n```\n## Fake\n```\n";
    let result =
        perform_section_edit(content, "## Real", "replace", Some("new content\n")).unwrap();
    assert!(result.contains("## Real"));
    assert!(result.contains("new content"));
    // ## Fake is inside a code block — it's part of ## Real's body and gets replaced
    assert!(
        !result.contains("## Fake"),
        "code block content should be replaced as part of the section body"
    );
}

/// Regression: a level-1 heading inside a fenced code block must NOT split a
/// level-2 section boundary. Without code-block tracking in `compute_section_end`,
/// the `# comment` line would be treated as a section boundary, leaving a stray
/// tail and corrupting the document.
#[test]
fn code_block_heading_different_level_does_not_split_section() {
    let content =
        "# Title\n## Section\ntext\n```bash\n# not a heading\nmore code\n```\n## Next\nstuff\n";
    let result =
        perform_section_edit(content, "## Section", "replace", Some("replaced\n")).unwrap();
    assert!(result.contains("## Section"));
    assert!(result.contains("replaced"));
    assert!(result.contains("## Next"));
    assert!(result.contains("stuff"));
    // The code block content must be consumed as part of ## Section's body
    assert!(
        !result.contains("# not a heading"),
        "code block content should have been replaced along with the section body"
    );
}

/// Regression: `insert_after` on a section whose body contains a fenced code
/// block with a higher-level heading must insert AFTER the code block, not
/// in the middle of it.
#[test]
fn insert_after_section_with_code_block_heading() {
    let content = "## Reading\n```bash\n# shell comment\nls -la\n```\n## Next\ntext\n";
    let result = perform_section_edit(
        content,
        "## Reading",
        "insert_after",
        Some("## Inserted\nnew section\n"),
    )
    .unwrap();
    // The inserted section should appear between ## Reading and ## Next
    let reading_pos = result.find("## Reading").unwrap();
    let inserted_pos = result.find("## Inserted").unwrap();
    let next_pos = result.find("## Next").unwrap();
    assert!(
            reading_pos < inserted_pos && inserted_pos < next_pos,
            "## Inserted should be between ## Reading and ## Next, got positions: reading={reading_pos}, inserted={inserted_pos}, next={next_pos}"
        );
    // The code block should remain intact inside ## Reading
    assert!(result.contains("# shell comment"));
}

#[test]
fn duplicate_heading_edit_error() {
    let content = "# Title\n## Example\nfirst\n## Other\n## Example\nsecond\n";
    let err = perform_section_edit(content, "## Example", "replace", Some("x")).unwrap_err();
    assert!(
        err.to_string().contains("found") && err.to_string().contains("times"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn heading_not_found() {
    let content = "# Title\n## Setup\ntext";
    let err = perform_section_edit(content, "## Nonexistent", "replace", Some("x")).unwrap_err();
    assert!(
        err.to_string().contains("not found"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn missing_content_for_replace() {
    let content = "# Title\n## Setup\ntext";
    let err = perform_section_edit(content, "## Setup", "replace", None).unwrap_err();
    assert!(
        err.to_string().contains("content"),
        "unexpected error: {}",
        err
    );
}

#[test]
fn invalid_action() {
    let content = "# Title\n## Setup\ntext";
    let err = perform_section_edit(content, "## Setup", "invalid", Some("x")).unwrap_err();
    assert!(
        err.to_string().contains("invalid"),
        "unexpected error: {}",
        err
    );
}

// ── perform_scoped_edit tests (action="edit") ────────────────────────

#[test]
fn scoped_edit_refuses_an_ambiguous_old_string_and_names_every_line() {
    // Was a test that the edit silently took the FIRST of three matches. That was the
    // defect, not the contract. The INPUT is kept deliberately — the old behaviour is
    // what a reader needs to see is gone.
    let content = "# Title\n## Setup\nfoo bar foo\nmore foo\n## Next\nfoo\n";
    let err = perform_scoped_edit(content, "## Setup", "foo", "baz", false).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("found 3 times"), "must name the count: {msg}");
    assert!(msg.contains("lines 3, 3, 4"), "must name every line: {msg}");
    // `## Next`'s `foo` is on line 6 and must NOT be counted: the tally is
    // section-scoped because the edit is.
    assert!(
        !msg.contains(", 6"),
        "must not reach the ## Next section: {msg}"
    );
}

#[test]
fn scoped_edit_refuses_the_dash_anchor_that_corrupted_a_live_tracker() {
    // The archived bug's shape, reduced: a GFM table whose separator row CONTAINS
    // `---`, in the same section as a `---` horizontal rule. The caller means the
    // rule; first-match took the separator and split the table header from it — and
    // the result still renders as valid markdown, which is why nothing downstream
    // noticed.
    //
    // FIXTURE NOTE — the `|---|` on line 5 is load-bearing TWICE, and a tidy-up erases
    // either without failing anything. (1) Its `---` is what makes the anchor ambiguous
    // at all: widening to `|----|` keeps that, but `|:-:|` silently stops testing the
    // gate. (2) That match starts MID-LINE at column 2, which is the ONLY reason this
    // test can tell the two line-number formulas apart — `.lines().count()+1` counts the
    // partial `|` as a line and reports 6, counting newlines reports 5. Move the table
    // to a line start and the formula regression becomes invisible here.
    let content = "# T\n## S\n\n| a |\n|---|\n| 1 |\n\n---\n\n## Next\n";
    let err = perform_scoped_edit(content, "## S", "---", "===", false).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("found 2 times"), "{msg}");
    assert!(
        msg.contains("lines 5, 8"),
        "mid-line match must report 5, not 6 (see FIXTURE NOTE): {msg}"
    );

    // The escape hatch still works, and is what makes refusing affordable.
    let all = perform_scoped_edit(content, "## S", "---", "===", true).unwrap();
    assert_eq!(all, "# T\n## S\n\n| a |\n|===|\n| 1 |\n\n===\n\n## Next\n");
}

#[test]
fn scoped_edit_still_edits_when_the_anchor_is_unique() {
    // Anti-vacuity floor: a gate that refused everything would satisfy both tests
    // above, and this is the only one that can tell that apart.
    let content = "# Title\n## Setup\nfoo bar\nmore qux\n## Next\nfoo\n";
    let result = perform_scoped_edit(content, "## Setup", "qux", "baz", false).unwrap();
    assert_eq!(
        result,
        "# Title\n## Setup\nfoo bar\nmore baz\n## Next\nfoo\n"
    );
}

#[test]
fn scoped_edit_replace_all() {
    let content = "# Title\n## Setup\nfoo bar foo\nmore foo\n## Next\nfoo\n";
    let result = perform_scoped_edit(content, "## Setup", "foo", "baz", true).unwrap();
    assert_eq!(
        result,
        "# Title\n## Setup\nbaz bar baz\nmore baz\n## Next\nfoo\n"
    );
}

#[test]
fn scoped_edit_not_found() {
    let content = "# Title\n## Setup\ncontent\n";
    let err = perform_scoped_edit(content, "## Setup", "nonexistent", "x", false).unwrap_err();
    assert!(
        err.to_string().contains("not found"),
        "unexpected error: {}",
        err
    );
}
#[test]
fn scoped_edit_preamble_sentinel_edits_text_before_first_heading() {
    // The bug this pins: the text between frontmatter and the first heading has
    // no section to name, so every write surface refuses it except a whole-body
    // overwrite. `heading: "^"` is the reserved sentinel for that region.
    let content = "Some preamble text.\nMore preamble.\n## First\nhello world\n";
    let result = perform_scoped_edit(
        content,
        "^",
        "Some preamble text.",
        "Corrected preamble.",
        false,
    )
    .unwrap();
    assert_eq!(
        result,
        "Corrected preamble.\nMore preamble.\n## First\nhello world\n"
    );
}

#[test]
fn scoped_edit_preamble_sentinel_does_not_reach_into_the_first_section() {
    // "hello" appears in both the preamble and the first section's body — the
    // sentinel must scope strictly to the preamble, same as a named heading
    // scopes strictly to its own section.
    let content = "hello preamble\n## First\nhello world\n";
    let result = perform_scoped_edit(content, "^", "hello", "hi", false).unwrap();
    assert_eq!(result, "hi preamble\n## First\nhello world\n");
}

/// Every surface a CALLER reads must name the preamble sentinel.
///
/// The capability shipped 2026-08-21 and was named only in `PREAMBLE_SENTINEL`'s own doc
/// comment and in the two tests above — surfaces a caller failing at this never opens. A
/// session met three correct refusals in a row, concluded the region was unreachable by any
/// sanctioned path, and edited around the librarian guard with `python3`. It then published
/// that false conclusion in a commit message. The capability was available throughout.
///
/// So this is a REACHABILITY test, not a documentation nicety: being tested end-to-end is
/// exactly why the gap was expensive — the feature works, nothing fails loudly, and the only
/// observable is a caller doing something worse.
/// docs/issues/archive/2026-09-08-the-preamble-sentinel-is-absent-from-every-surface-a-caller-reads.md
///
/// CEILING, stated because it is invisible: this buys ARRIVAL, never ANSWERABILITY. It
/// cannot check that a surface explains *when* to reach for the sentinel, only that the
/// sentinel is named at all. Do not read a green here as "the docs are good".
#[test]
fn every_caller_facing_surface_names_the_preamble_sentinel() {
    use crate::markdown::section_edit::{plan_batch, PREAMBLE_SENTINEL};

    // The production path first: this is the error a caller actually hits, and the only
    // assertion here that pins the sentinel's VALUE rather than the concept's name. It
    // reds if `PREAMBLE_SENTINEL` changes without the message following it.
    let err = plan_batch("preamble\n## S\nbody\n", &[serde_json::json!({})], false)
        .expect_err("an edit with no heading must be refused");
    let msg = format!("{err:#}");
    assert!(
        msg.contains(PREAMBLE_SENTINEL),
        "the missing-heading error must name the preamble sentinel — it is emitted to a \
         caller who has just discovered the heading grammar does not fit their target. \
         Got: {msg}"
    );

    // Then the schema surfaces. `include_str!` rather than rendering the tools, because the
    // point is the committed text an agent reads before ever making a call.
    const EDIT_FILE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/tools/edit_file/mod.rs"
    ));
    const DOC: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/librarian/tools/artifact.rs"
    ));
    // `doc`'s own body_edits error, and the one the filing session actually hit. It is a
    // SEPARATE call site from `plan_batch`'s above: `doc` refuses a heading-less edit in
    // update.rs before markdown ever sees it, so a mutation of either leaves the other's
    // assertion green. Four surfaces, four sites.
    const DOC_UPDATE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/librarian/tools/update.rs"
    ));
    let surfaces: &[(&str, &str)] = &[
        ("src/tools/edit_file/mod.rs", EDIT_FILE),
        ("src/librarian/tools/artifact.rs", DOC),
        ("src/librarian/tools/update.rs", DOC_UPDATE),
    ];

    // NON-VACUITY FIRST. Every assertion below is a `contains` over an included file, and a
    // `contains` over an empty string fails loudly while a missing include fails to COMPILE —
    // but an empty list passes silently, which is the shape that reports a clean gate.
    assert!(
        !surfaces.is_empty(),
        "surfaces is empty — the positive half cannot fail"
    );

    for (name, src) in surfaces {
        assert!(
            !src.is_empty(),
            "{name}: included as empty, so every check below is vacuous"
        );
        // The CONCEPT's name, not the prose around it, and case-insensitively: the schema
        // descriptions shout it and the error hints say it in a sentence. A rewrite that
        // keeps the word survives; deleting the mention reds. Asserting the sentinel's
        // literal `"^"` here instead would be near-vacuous — a caret inside quotes occurs
        // in regexes.
        assert!(
            src.to_ascii_uppercase().contains("PREAMBLE"),
            "{name}: nothing here names the PREAMBLE region. A caller reading this surface \
             cannot learn the region is addressable, and the errors they hit while failing \
             are the only other place it could be said."
        );
    }
}

#[test]
fn scoped_edit_preamble_sentinel_not_found_reports_closest_match() {
    let content = "Some preamble text.\n## First\nbody\n";
    let err = perform_scoped_edit(content, "^", "nonexistent", "x", false).unwrap_err();
    assert!(
        err.to_string().contains("not found"),
        "unexpected error: {err}"
    );
}

#[test]
fn scoped_edit_miss_names_the_heading_it_actually_bound() {
    // The disclosure half of
    // docs/issues/2026-09-03-a-bare-heading-query-cannot-reach-the-exact-match-tiers.md.
    // Tiers 3-4 stay for convenience, so a fuzzy bind still happens after that fix; what
    // must not remain is the caller being unable to SEE it. Reported by a second session
    // whose miss message named the wrong cause with a similarity score attached, sending
    // them to re-read an `old_string` that was correct all along.
    //
    // FIXTURE DETAIL IS LOAD-BEARING: "slug" matches no heading exactly, so it resolves
    // through tier 4 (substring) and the heading BOUND differs from the string typed. Give
    // the `###` a title containing no "slug", or query an exact heading, and the two
    // coincide -- the test then passes for a reason unrelated to the property it names.
    let content =
        "# Title\n## Alpha\n### One slug, two spellings\nbody here\n## Index\nindex body\n";

    let err = perform_scoped_edit(content, "slug", "NO-SUCH-TEXT", "x", false).unwrap_err();
    let msg = err.to_string();

    assert!(
        msg.contains("### One slug, two spellings"),
        "a fuzzy bind must name the heading it ACTUALLY bound, not echo the query back -- \
         otherwise the caller reads a true statement about a section they did not ask for \
         as a false one about the section they did: {msg}"
    );
}

#[test]
fn scoped_edit_preamble_sentinel_with_no_headings_targets_whole_content() {
    let content = "just prose\nno headings at all\n";
    let result = perform_scoped_edit(content, "^", "prose", "text", false).unwrap();
    assert_eq!(result, "just text\nno headings at all\n");
}

// An empty `old_string` matches at every offset. Against an EMPTY preamble (a file whose first
// line is a heading) it matches exactly once, so the ambiguity gate stays silent and the edit
// "succeeds" by splicing the corrective trailing newline into the file. In a non-empty section it
// matches len+1 times and the refusal blames ambiguity instead of the empty string.
// docs/boxes/quality/frictions/2026-12-17-edit-file-markdown-edit-with-heading-and-an-empty-old-string.md
#[test]
fn scoped_edit_refuses_an_empty_old_string_in_an_empty_preamble() {
    let content = "# Title\n\nbody\n";
    let err = perform_scoped_edit(content, "^", "", "", false)
        .expect_err("an empty old_string must be refused, not applied as a newline write");
    assert!(
        err.to_string().contains("old_string must not be empty"),
        "the refusal must name the empty old_string: {err}"
    );
}

#[test]
fn scoped_edit_names_the_empty_old_string_not_ambiguity_in_a_named_section() {
    let content = "## A\n\nbody\n";
    let err = perform_scoped_edit(content, "## A", "", "x", false).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("old_string must not be empty"),
        "a refusal that blames ambiguity sends the caller to the wrong fix: {msg}"
    );
}

#[test]
fn scoped_edit_miss_surfaces_rich_diagnostic() {
    let doc = "## State\n\n_Last refresh: `ddf8215`_\n";
    let err =
        perform_scoped_edit(doc, "State", "_Last refresh: `8481bea`_", "x", false).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("ddf8215"), "shows current text: {msg}");
    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("recoverable");
    let hint = rec.hint().unwrap_or("").to_lowercase();
    assert!(
        hint.contains("re-read") || hint.contains("changed"),
        "carries tier-B hint, not the generic one: {hint:?}"
    );
}

#[test]
fn scoped_edit_does_not_affect_other_sections() {
    let content = "# Title\n## A\nhello world\n## B\nhello world\n";
    let result = perform_scoped_edit(content, "## A", "hello", "goodbye", false).unwrap();
    assert!(result.contains("## A\ngoodbye world"));
    assert!(result.contains("## B\nhello world"));
}

#[test]
fn scoped_edit_empty_replacement() {
    let content = "# Title\n## Setup\nremove this word\n";
    let result = perform_scoped_edit(content, "## Setup", " this", "", false).unwrap();
    assert_eq!(result, "# Title\n## Setup\nremove word\n");
}

/// CRLF-tolerant fallback: a Windows-checked-out markdown file has `\r\n` line
/// endings, but a multi-line `old_string` arrives with bare `\n` newlines (the
/// normal MCP-payload shape) — the exact `contains` check fails on every line
/// boundary even though the content is otherwise identical. Mirrors edit_file's
/// own `find_crlf_tolerant_windows` fallback (see that function's doc comment).
#[test]
fn scoped_edit_crlf_tolerant_multiline_old_string() {
    let content = "# Title\r\n## Setup\r\nfoo\r\nbar\r\nbaz\r\n";
    let old_string = "foo\nbar";
    let result = perform_scoped_edit(content, "## Setup", old_string, "FOO\nBAR", false).unwrap();
    assert!(
        result.contains("FOO\r\nBAR\r\nbaz"),
        "expected CRLF-tolerant replace preserving \\r\\n, got: {result:?}"
    );
}

/// Class-A fusion (sibling of the insert_after bug): when the scoped-edit
/// old_string consumes the section's trailing newline and new_string does
/// not restore it, the edited section fuses onto the following heading,
/// silently demoting it. The tool must guarantee the section keeps its
/// trailing newline.
#[test]
fn scoped_edit_consuming_trailing_newline_preserves_following_heading() {
    let content = "## A\nkeep\nold line\n## B\nbody\n";
    // old_string includes the line's trailing newline; new_string omits it.
    let result = perform_scoped_edit(content, "## A", "old line\n", "new line", false).unwrap();
    assert!(
        !result.contains("new line## B"),
        "scoped edit fused onto the following heading: {result:?}"
    );
    let headings = crate::markdown::headings::parse_all_headings(&result);
    let heading_texts: Vec<&str> = headings.iter().map(|h| h.text.as_str()).collect();
    assert!(
        heading_texts.contains(&"## B"),
        "following heading demoted to body text; headings found: {heading_texts:?}"
    );
}

// ── batch mode tests ────────────────────────────────────────────────

#[test]
fn batch_replace_two_sections() {
    let content = "# Title\n## A\nold a\n## B\nold b\n";
    let after_a = perform_section_edit(content, "## A", "replace", Some("new a\n")).unwrap();
    let after_b = perform_section_edit(&after_a, "## B", "replace", Some("new b\n")).unwrap();
    assert!(after_b.contains("new a"));
    assert!(after_b.contains("new b"));
}

#[test]
fn batch_mixed_actions() {
    let content = "# Title\n## A\ncontent a\n## B\ncontent b\n## C\ncontent c\n";
    let step1 = perform_section_edit(content, "## A", "replace", Some("updated a\n")).unwrap();
    let step2 = perform_section_edit(&step1, "## B", "remove", None).unwrap();
    let step3 = perform_section_edit(
        &step2,
        "## C",
        "insert_after",
        Some("\n## D\nnew section\n"),
    )
    .unwrap();
    assert!(step3.contains("updated a"));
    assert!(!step3.contains("## B"));
    assert!(step3.contains("## D\nnew section"));
}

#[test]
fn batch_edit_action() {
    let content = "# Title\n## A\nhello world\n## B\nhello world\n";
    let result = perform_scoped_edit(content, "## A", "hello", "goodbye", false).unwrap();
    let result = perform_scoped_edit(&result, "## B", "hello", "hi", false).unwrap();
    assert!(result.contains("goodbye world"));
    assert!(result.contains("hi world"));
}

// ── fenced code block edge cases ────────────────────────────────────

/// Multiple code blocks in a single section — all must be part of the section body.
#[test]
fn multiple_code_blocks_in_section() {
    let content = concat!(
        "# Title\n",
        "## Setup\n",
        "First block:\n",
        "```bash\n",
        "# install deps\n",
        "apt install foo\n",
        "```\n",
        "Second block:\n",
        "```python\n",
        "# run script\n",
        "import sys\n",
        "```\n",
        "## Next\n",
        "other\n",
    );
    let result =
        perform_section_edit(content, "## Setup", "replace", Some("simplified\n")).unwrap();
    assert!(result.contains("## Setup"));
    assert!(result.contains("simplified"));
    assert!(result.contains("## Next"));
    assert!(!result.contains("# install deps"));
    assert!(!result.contains("# run script"));
}

/// Code block with language tag — the ``` fence detection must work with ```bash, ```python, etc.
#[test]
fn code_block_with_language_tag() {
    let content = "## Sec\n```rust\n// # Not a heading\nfn main() {}\n```\n## Next\ntext\n";
    let result = perform_section_edit(content, "## Sec", "replace", Some("new\n")).unwrap();
    assert!(result.contains("## Sec"));
    assert!(result.contains("## Next"));
    assert!(!result.contains("fn main"));
}

/// Section whose entire body is a code block.
#[test]
fn section_body_is_entirely_code_block() {
    let content = "## Code\n```\n# heading-like\nsome code\n```\n## After\ntext\n";
    let result = perform_section_edit(content, "## Code", "replace", Some("replaced\n")).unwrap();
    assert_eq!(result, "## Code\n\nreplaced\n## After\ntext\n");
}

/// Code block at the very end of the file (last section, code block is last content).
#[test]
fn code_block_at_end_of_file() {
    let content = "# Title\n## Last\ntext\n```\n# inside fence\ncode\n```\n";
    let result = perform_section_edit(content, "## Last", "replace", Some("new last\n")).unwrap();
    assert!(result.contains("new last"));
    assert!(!result.contains("# inside fence"));
    assert!(result.ends_with('\n'));
}

/// Unclosed code fence — historically (CommonMark-conformant) everything from
/// ``` to EOF was treated as inside the code block, so `# looks like heading`
/// was masked and `## Broken`'s section extended to EOF. As of the
/// last-heading-unaddressable fix (docs/issues/archive/2026-05-21-edit-markdown-last-heading-unaddressable.md),
/// unbalanced ``` is treated as plain text — otherwise an unmatched fence
/// dropped into a batch edit silently hides every subsequent heading. With
/// the new rule, `# looks like heading` is parsed as a real H1, so it
/// terminates `## Broken`'s section and survives the replace.
#[test]
fn unclosed_code_fence() {
    let content = "# Title\n## Broken\ntext\n```\n# looks like heading\ncode\n";
    let result = perform_section_edit(content, "## Broken", "replace", Some("fixed\n")).unwrap();
    assert!(result.contains("fixed"));
    // Unbalanced fence is treated as plain text, so the H1 below it survives.
    assert!(result.contains("# looks like heading"));
}
/// A fence opened before the section and never closed makes the WHOLE document's fences
/// unbalanced, so every fence line is plain text for the section end exactly as for
/// `parse_all_headings`: `## fake` between the two `~~~` lines inside `## S` ends `## S`, even
/// though the part from `## S` onward is balanced on its own.
#[test]
fn a_fence_left_open_before_the_section_unbalances_the_whole_document_for_the_section_end() {
    let content = "# T\n\n## A\n\n```\n\n## S\n\nbody\n\n~~~\n## fake\n~~~\n\n## Next\n\nn\n";
    let result = perform_section_edit(content, "## S", "remove", None).unwrap();
    assert_eq!(
        result, "# T\n\n## A\n\n```\n\n## fake\n~~~\n\n## Next\n\nn\n",
        "only `## S` through the line before `## fake` is removed"
    );
}

/// Multiple `#` levels inside a single code block — none should act as boundaries.
#[test]
fn multiple_heading_levels_inside_code_block() {
    let content = concat!(
        "## Section\n",
        "```markdown\n",
        "# H1 inside\n",
        "## H2 inside\n",
        "### H3 inside\n",
        "```\n",
        "## Real Next\n",
        "content\n",
    );
    let result = perform_section_edit(content, "## Section", "replace", Some("clean\n")).unwrap();
    assert!(result.contains("clean"));
    assert!(result.contains("## Real Next"));
    assert!(!result.contains("# H1 inside"));
    assert!(!result.contains("## H2 inside"));
    assert!(!result.contains("### H3 inside"));
}

/// Consecutive code fences with no content between them.
#[test]
fn consecutive_code_fences() {
    let content = "## Sec\n```\n# a\n```\n```\n# b\n```\n## Next\ntext\n";
    let result = perform_section_edit(content, "## Sec", "replace", Some("new\n")).unwrap();
    assert!(result.contains("## Next"));
    assert!(!result.contains("# a"));
    assert!(!result.contains("# b"));
}

/// Insert_before a section that is preceded by a code block ending.
#[test]
fn insert_before_section_after_code_block() {
    let content = "## First\ntext\n```\n# comment\n```\n## Second\nmore\n";
    let result = perform_section_edit(
        content,
        "## Second",
        "insert_before",
        Some("## Middle\ninserted\n"),
    )
    .unwrap();
    let first_pos = result.find("## First").unwrap();
    let middle_pos = result.find("## Middle").unwrap();
    let second_pos = result.find("## Second").unwrap();
    assert!(first_pos < middle_pos && middle_pos < second_pos);
}

/// Remove a section whose body contains code blocks.
#[test]
fn remove_section_with_code_blocks() {
    let content =
        "# Title\n## Keep\nkept\n## Remove\ntext\n```\n# fake\ncode\n```\n## Also Keep\nstuff\n";
    let result = perform_section_edit(content, "## Remove", "remove", None).unwrap();
    assert!(result.contains("## Keep"));
    assert!(result.contains("kept"));
    assert!(result.contains("## Also Keep"));
    assert!(result.contains("stuff"));
    assert!(!result.contains("## Remove"));
    assert!(!result.contains("# fake"));
}

/// Scoped edit (action="edit") within a section that has code blocks —
/// the old_string/new_string should work on the full section body including code blocks.
#[test]
fn scoped_edit_in_section_with_code_block() {
    let content =
            "## Config\nSet `foo=bar` in config.\n```toml\n# main config\nfoo = \"bar\"\n```\n## Next\ntext\n";
    let result = perform_scoped_edit(content, "## Config", "foo", "baz", true).unwrap();
    assert!(result.contains("Set `baz=bar`"));
    assert!(result.contains("baz = \"bar\""));
    // Should not touch ## Next
    assert!(result.contains("## Next\ntext"));
}

/// Regression for the reported symptom: a section holding a four-backtick block
/// that itself contains a three-backtick block. The inner fence used to close
/// the outer one, so the `#` line after it became a phantom heading, the section
/// ended early, and a scoped edit targeting text past the outer fence failed
/// with `old_string not found` on byte-present text.
/// docs/issues/archive/2026-08-11-artifact-nested-fence-closes-outer-fence.md
#[test]
fn scoped_edit_reaches_text_after_a_nested_fence() {
    let content = "\
## Task

````markdown
# Page Title

```toml
# .codescout/project.toml
```
````

Add it to the SUMMARY, matching the existing entry style.

## Next
next body
";
    let result = perform_scoped_edit(
        content,
        "## Task",
        "matching the existing entry style",
        "matching the neighbouring entries",
        false,
    )
    .unwrap();
    assert!(result.contains("matching the neighbouring entries"));
    assert!(
        result.contains("# .codescout/project.toml"),
        "the fenced TOML comment must survive untouched"
    );
    assert!(result.contains("## Next\nnext body"));
}

/// The nested fence must not make the outer block's `#` lines addressable as
/// sections that `replace` would then consume.
#[test]
fn find_consumed_subsections_ignores_headings_inside_a_nested_fence() {
    let content = "\
## Task

````markdown
# Page Title

```toml
# .codescout/project.toml
```
````

### Real Child

## Next
";
    let victims = find_consumed_subsections(content, "## Task").unwrap();
    assert_eq!(victims, vec!["### Real Child"]);
}

// ── heading matching edge cases ─────────────────────────────────────

/// Heading with inline code backticks — the tool should match via stripped formatting.
#[test]
fn heading_with_backtick_code() {
    let content = "# Title\n## The `auth` Module\ncontent\n## Other\ntext\n";
    // Query without backticks should match via strip_inline_formatting
    let result =
        perform_section_edit(content, "## The auth Module", "replace", Some("new\n")).unwrap();
    assert!(result.contains("new"));
    assert!(result.contains("## Other"));
}

/// Heading with bold formatting — matched via stripping.
#[test]
fn heading_with_bold_formatting() {
    let content = "# Title\n## **Important** Notes\ncontent\n";
    let result =
        perform_section_edit(content, "## Important Notes", "replace", Some("updated\n")).unwrap();
    assert!(result.contains("updated"));
}

/// Prefix match — partial heading should match.
#[test]
fn heading_prefix_match() {
    let content = "# Title\n## Installation and Setup Guide\ncontent\n";
    let result =
        perform_section_edit(content, "## Installation", "replace", Some("simplified\n")).unwrap();
    assert!(result.contains("simplified"));
}

// ── boundary conditions ─────────────────────────────────────────────

/// Section with only whitespace lines as body.
#[test]
fn section_with_whitespace_only_body() {
    let content = "# Title\n## Empty-ish\n\n\n\n## Next\ncontent\n";
    let result =
        perform_section_edit(content, "## Empty-ish", "replace", Some("now has stuff\n")).unwrap();
    assert!(result.contains("now has stuff"));
    assert!(result.contains("## Next"));
}

/// Replace the top-level `#` heading — its section spans to EOF (or next `#`),
/// so all child sections (##, ###, etc.) are part of its body and get replaced.
#[test]
fn replace_top_level_heading_consumes_children() {
    let content = "# Title\nintro text\n## Child\nchild text\n";
    let result = perform_section_edit(content, "# Title", "replace", Some("new intro\n")).unwrap();
    assert!(result.contains("new intro"));
    // ## Child is a subsection of # Title — it gets replaced too
    assert!(
        !result.contains("## Child"),
        "child section should be consumed by parent replace"
    );
}

/// Insert after the last section in the document.
#[test]
fn insert_after_last_section() {
    let content = "# Title\n## Only\ncontent\n";
    let result = perform_section_edit(
        content,
        "## Only",
        "insert_after",
        Some("\n## Appended\nnew stuff\n"),
    )
    .unwrap();
    assert!(result.contains("## Only\ncontent"));
    assert!(result.contains("## Appended\nnew stuff"));
}

#[test]
fn insert_after_h1_default_appends_at_end_of_section() {
    // Regression pin for 2026-05-09-edit-markdown-insert-after-h1.
    // Default `at="end-of-section"` semantic: for a sole H1 wrapping the
    // whole document, "section end" == EOF. Content lands at the bottom.
    let content = "# Title\n\nintro paragraph\n\nmore body\n";
    let result =
        perform_section_edit(content, "# Title", "insert_after", Some("appended\n")).unwrap();
    assert_eq!(
        result, "# Title\n\nintro paragraph\n\nmore body\n\nappended\n",
        "default insert_after on sole H1 should land at end-of-section (EOF here)"
    );
}

#[test]
fn insert_after_h1_with_at_after_heading_line_inserts_right_after_heading() {
    // Fix for 2026-05-09-edit-markdown-insert-after-h1.
    // Opt-in `at="after-heading-line"` puts content immediately after the
    // heading line itself, which is the intuitive behavior for whole-doc-wrap H1.
    let content = "# Title\n\nintro paragraph\n\nmore body\n";
    let result = perform_section_edit_ext(
        content,
        "# Title",
        "insert_after",
        Some("inserted right after\n"),
        Some("after-heading-line"),
        false,
    )
    .unwrap();
    assert_eq!(
        result, "# Title\ninserted right after\n\nintro paragraph\n\nmore body\n",
        "at=after-heading-line should insert directly after the heading line"
    );
}

#[test]
fn insert_after_with_explicit_end_of_section_matches_default() {
    // `at="end-of-section"` is the explicit form of the default.
    let content = "# Title\n## Setup\ncontent\n## Usage\nuse it\n";
    let default_result = perform_section_edit(
        content,
        "## Setup",
        "insert_after",
        Some("\n## Testing\ntest\n"),
    )
    .unwrap();
    let explicit_result = perform_section_edit_ext(
        content,
        "## Setup",
        "insert_after",
        Some("\n## Testing\ntest\n"),
        Some("end-of-section"),
        false,
    )
    .unwrap();
    assert_eq!(default_result, explicit_result);
}

#[test]
fn insert_after_invalid_at_value_errors() {
    let content = "# Title\nbody\n";
    let err = perform_section_edit_ext(
        content,
        "# Title",
        "insert_after",
        Some("x\n"),
        Some("nonsense"),
        false,
    )
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("invalid at=") && msg.contains("nonsense"),
        "error should name the invalid value, got: {msg}"
    );
}

#[test]
fn replace_refuses_when_surface_markers_would_be_dropped() {
    // F-7: replace whose new content omits `<!-- @surface NAME -->` or
    // `<!-- @end -->` lines present in the OLD body must refuse with a
    // RecoverableError listing the lost markers. The bug surfaced in real
    // use when editing src/prompts/source.md — the `## Deeper guidance`
    // section's body contained the @end marker for `server_instructions`
    // surface AND the @surface opener for `onboarding_prompt`; replace
    // wiped both, breaking the build's slice extraction.
    let content = "## Deeper guidance\n\
                   \n\
                   list:\n\
                   - one\n\
                   - two\n\
                   <!-- @end -->\n\
                   \n\
                   <!-- @surface next_surface -->\n\
                   intro\n\
                   ## Next Heading\nbody\n";
    let err = perform_section_edit_ext(
        content,
        "## Deeper guidance",
        "replace",
        Some("list:\n- new\n- entries\n"),
        None,
        false,
    )
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("prompt marker(s)"),
        "error should mention 'prompt marker(s)', got: {msg}"
    );
    assert!(
        msg.contains("<!-- @end -->"),
        "error should list the @end marker, got: {msg}"
    );
    assert!(
        msg.contains("<!-- @surface next_surface -->"),
        "error should list the @surface marker, got: {msg}"
    );
}

// A `replace` whose body is only a same-level heading line is read as a new heading with no
// body, so it deleted the whole section body and answered ok (friction F-10 of
// embedder-stack-ops-session-log: a 34-line plan section, no guard fired because the shrink
// guard looks at whole-file totals). The call is refused unless `force` says the wipe is meant.
#[test]
fn replace_with_only_a_same_level_heading_refuses_when_it_would_drop_a_body() {
    let content = "# T\n\n## Old\n\nline one\nline two\nline three\n\n## Next\n\nkeep\n";
    let err = perform_section_edit_ext(content, "## Old", "replace", Some("## New"), None, false)
        .expect_err("a heading-only body over a non-empty section must be refused");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("3 line(s)"),
        "the refusal should name how many body lines would go, got: {msg}"
    );
    let hint = err
        .downcast_ref::<crate::error::RecoverableError>()
        .and_then(|r| r.hint())
        .unwrap_or_default()
        .to_string();
    assert!(
        hint.contains("force=true") && hint.contains("followed by"),
        "the hint should give the rename call and the wipe escape, got: {hint}"
    );
}

#[test]
fn replace_with_only_a_same_level_heading_wipes_the_body_under_force() {
    let content = "# T\n\n## Old\n\nline one\nline two\n\n## Next\n\nkeep\n";
    let result =
        perform_section_edit_ext(content, "## Old", "replace", Some("## New"), None, true).unwrap();
    assert!(result.contains("## New"), "got:\n{result}");
    assert!(
        !result.contains("line one"),
        "force wipes the body, got:\n{result}"
    );
    assert!(
        result.contains("## Next\n\nkeep"),
        "the next section stays, got:\n{result}"
    );
}

#[test]
fn replace_with_a_heading_and_a_body_renames_without_a_refusal() {
    let content = "# T\n\n## Old\n\nline one\n\n## Next\n\nkeep\n";
    let result = perform_section_edit_ext(
        content,
        "## Old",
        "replace",
        Some("## New\n\nline one\n"),
        None,
        false,
    )
    .unwrap();
    assert!(result.contains("## New\n\nline one"), "got:\n{result}");
    assert!(
        !result.contains("## Old"),
        "the old heading is replaced, got:\n{result}"
    );
}

#[test]
fn replace_with_only_a_same_level_heading_renames_an_empty_section() {
    let content = "# T\n\n## Old\n\n## Next\n\nkeep\n";
    let result =
        perform_section_edit_ext(content, "## Old", "replace", Some("## New"), None, false)
            .unwrap();
    assert!(result.contains("## New"), "got:\n{result}");
    assert!(!result.contains("## Old"), "got:\n{result}");
}

#[test]
fn replace_keeps_the_next_sections_seg_marker() {
    // A `@seg` line sits just before the heading it opens a segment for, so it belongs to
    // the NEXT section: a replace of section A neither drops it nor needs it re-supplied.
    let content = "# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nb\n";
    let result =
        perform_section_edit_ext(content, "## A", "replace", Some("new\n"), None, false).unwrap();
    assert!(
        result.contains("<!-- @seg b -->\n## B"),
        "the next section's @seg marker must survive, got:\n{result}"
    );
    assert!(result.contains("new"), "new body missing, got:\n{result}");
}

#[test]
fn insert_after_lands_before_the_next_sections_seg_marker() {
    let content = "# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nb\n";
    let result = perform_section_edit_ext(
        content,
        "## A",
        "insert_after",
        Some("## Z\n\nz\n"),
        None,
        false,
    )
    .unwrap();
    let z = result.find("## Z").expect("inserted section present");
    let marker = result.find("<!-- @seg b -->").expect("marker kept");
    assert!(
        z < marker,
        "inserted text must come before the next section's marker, got:\n{result}"
    );
    assert!(
        result.contains("<!-- @seg b -->\n## B"),
        "marker must stay glued to its heading, got:\n{result}"
    );
}

#[test]
fn replace_refuses_when_a_seg_marker_would_be_dropped() {
    let content = "# T\n\n## A\n\n<!-- @seg a1 -->\nx\n<!-- @seg a2 -->\ny\n";
    let err =
        perform_section_edit_ext(content, "## A", "replace", Some("z\n"), None, false).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("<!-- @seg a2 -->"),
        "error should name the lost @seg marker, got: {msg}"
    );
    assert!(
        msg.contains("prompt marker(s)"),
        "a lost @seg line is a prompt marker, not a surface marker, got: {msg}"
    );
    let forced =
        perform_section_edit_ext(content, "## A", "replace", Some("z\n"), None, true).unwrap();
    assert!(
        !forced.contains("@seg"),
        "force=true must apply the replace, got:\n{forced}"
    );
}

#[test]
fn insert_before_lands_before_the_seg_marker_of_its_anchor() {
    // The marker run directly above `## B` is the START of section B, so a sibling inserted
    // before B goes above the marker, not between the marker and its heading.
    let content = "# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nb\n";
    let result = perform_section_edit_ext(
        content,
        "## B",
        "insert_before",
        Some("## Z\n\nz\n"),
        None,
        false,
    )
    .unwrap();
    assert_eq!(
        result, "# T\n\n## A\n\na\n## Z\n\nz\n<!-- @seg b -->\n## B\n\nb\n",
        "insert_before must land above the marker run"
    );
}

#[test]
fn insert_after_and_insert_before_agree_on_a_seg_boundary() {
    // The same boundary named from either side yields the same document.
    let content = "# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nb\n";
    let after = perform_section_edit_ext(
        content,
        "## A",
        "insert_after",
        Some("## Z\n\nz\n"),
        None,
        false,
    )
    .unwrap();
    let before = perform_section_edit_ext(
        content,
        "## B",
        "insert_before",
        Some("## Z\n\nz\n"),
        None,
        false,
    )
    .unwrap();
    assert_eq!(after, before);
}

#[test]
fn remove_takes_the_seg_marker_run_of_the_removed_section() {
    let content = "# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nb\n<!-- @seg c -->\n## C\n\nc\n";
    let result = perform_section_edit_ext(content, "## B", "remove", None, None, false).unwrap();
    assert_eq!(
        result, "# T\n\n## A\n\na\n<!-- @seg c -->\n## C\n\nc\n",
        "the removed section's own marker goes with it; the next section's stays"
    );
}

#[test]
fn a_seg_marker_split_from_its_heading_by_a_blank_line_is_not_a_run() {
    // Fail-safe: only marker lines DIRECTLY before the heading count.
    let content = "# T\n\n## A\n\na\n<!-- @seg b -->\n\n## B\n\nb\n";
    let inserted = perform_section_edit_ext(
        content,
        "## B",
        "insert_before",
        Some("## Z\n\nz\n"),
        None,
        false,
    )
    .unwrap();
    assert_eq!(
        inserted, "# T\n\n## A\n\na\n<!-- @seg b -->\n\n## Z\n\nz\n\n## B\n\nb\n",
        "a marker split off by a blank line stays where it is"
    );
    let removed = perform_section_edit_ext(content, "## B", "remove", None, None, false).unwrap();
    assert!(
        removed.contains("<!-- @seg b -->"),
        "a marker split off by a blank line is not removed with the section, got:\n{removed}"
    );
}

#[test]
fn a_document_without_markers_edits_as_before() {
    let content = "# T\n\n## A\n\na\n\n## B\n\nb\n";
    let inserted = perform_section_edit_ext(
        content,
        "## B",
        "insert_before",
        Some("## Z\n\nz\n"),
        None,
        false,
    )
    .unwrap();
    assert_eq!(inserted, "# T\n\n## A\n\na\n\n## Z\n\nz\n\n## B\n\nb\n");
    let removed = perform_section_edit_ext(content, "## A", "remove", None, None, false).unwrap();
    assert_eq!(removed, "# T\n\n## B\n\nb\n");
    let replaced =
        perform_section_edit_ext(content, "## A", "replace", Some("new\n"), None, false).unwrap();
    assert_eq!(replaced, "# T\n\n## A\n\nnew\n\n## B\n\nb\n");
}

#[test]
fn replace_leaves_the_marker_run_before_its_own_heading_alone() {
    let content = "# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nb\n";
    let result =
        perform_section_edit_ext(content, "## B", "replace", Some("new\n"), None, false).unwrap();
    assert_eq!(result, "# T\n\n## A\n\na\n<!-- @seg b -->\n## B\n\nnew\n");
}

#[test]
fn replace_with_force_drops_markers_silently() {
    // F-7: force=true bypasses the marker-preservation gate. Used when the
    // structural change is intentional (e.g. removing a deprecated surface).
    let content = "## Section\n\
                   body\n\
                   <!-- @end -->\n";
    let result = perform_section_edit_ext(
        content,
        "## Section",
        "replace",
        Some("new body\n"),
        None,
        true,
    )
    .unwrap();
    assert!(
        !result.contains("<!-- @end -->"),
        "force=true must allow marker removal, got:\n{result}"
    );
    assert!(
        result.contains("new body"),
        "result should contain new body, got:\n{result}"
    );
}

#[test]
fn replace_preserves_markers_when_new_content_includes_them() {
    // F-7: happy path — when the new content explicitly re-includes the
    // markers, the gate passes silently and the replace proceeds.
    let content = "## Section\n\
                   list:\n\
                   - one\n\
                   <!-- @end -->\n\
                   \n\
                   <!-- @surface other -->\n";
    let result = perform_section_edit_ext(
        content,
        "## Section",
        "replace",
        Some("list:\n- new\n<!-- @end -->\n\n<!-- @surface other -->\n"),
        None,
        false,
    )
    .unwrap();
    assert!(
        result.contains("<!-- @end -->"),
        "@end marker should be preserved, got:\n{result}"
    );
    assert!(
        result.contains("<!-- @surface other -->"),
        "@surface marker should be preserved, got:\n{result}"
    );
    assert!(
        result.contains("- new"),
        "new content should be in result, got:\n{result}"
    );
}

#[test]
fn replace_gate_ignores_marker_shaped_text_in_prose() {
    // F-7 false-positive guard: marker matching must be strict (anchored
    // to whole-line, exact prefix/suffix), so prose that *quotes* the
    // marker shape doesn't trip the gate. Pairs with F-5's parser-side
    // issue in extract_surface — both should be line-anchored.
    let content = "## Section\n\
                   Prose with inline reference to <!-- @surface foo --> not on its own line.\n\
                   Another line says the marker is `<!-- @end -->` (code-quoted).\n";
    // Should be allowed — no markers are alone on a line.
    let result = perform_section_edit_ext(
        content,
        "## Section",
        "replace",
        Some("new body\n"),
        None,
        false,
    );
    assert!(
        result.is_ok(),
        "marker-shaped text in prose should not trigger the gate, got: {:?}",
        result.err()
    );
}

/// Regression: insert_after with content lacking a trailing newline must NOT
/// fuse the inserted block's last line onto the following heading. Previously
/// `format!("{}{}{}", before, new, after)` concatenated `new` directly with
/// the next heading line, silently demoting it (and every sibling after it)
/// to body text. The tool must guarantee a trailing newline regardless of
/// whether the caller supplied one.
#[test]
fn insert_after_without_trailing_newline_preserves_following_heading() {
    let content = "## Section A\ncontent here\n\n## Constraint Stream Patterns\nmore content\n";
    // Caller forgets the trailing newline — the historical foot-gun.
    let result =
        perform_section_edit(content, "## Section A", "insert_after", Some("new entry")).unwrap();

    // The following heading must survive as a recognized heading, not fuse
    // into "new entry## Constraint Stream Patterns".
    assert!(
        !result.contains("new entry## Constraint Stream Patterns"),
        "inserted content fused onto the following heading: {result:?}"
    );
    let headings = crate::markdown::headings::parse_all_headings(&result);
    let heading_texts: Vec<&str> = headings.iter().map(|h| h.text.as_str()).collect();
    assert!(
        heading_texts.contains(&"## Constraint Stream Patterns"),
        "following heading was demoted to body text; headings found: {heading_texts:?}"
    );
    assert!(
        result.contains("new entry"),
        "inserted content missing: {result:?}"
    );
}

/// Deeply nested section (###) inside a ## section — replace ## consumes ### children.
#[test]
fn replace_consumes_nested_children() {
    let content = "# Title\n## Parent\ntext\n### Child1\nc1\n### Child2\nc2\n## Sibling\nother\n";
    let result = perform_section_edit(content, "## Parent", "replace", Some("flat now\n")).unwrap();
    assert!(result.contains("flat now"));
    assert!(result.contains("## Sibling"));
    assert!(!result.contains("### Child1"));
    assert!(!result.contains("### Child2"));
}

/// Code block inside a nested ### section — replace of parent ## should consume everything.
#[test]
fn code_block_inside_nested_child_consumed_by_parent_replace() {
    let content = concat!(
        "## Parent\n",
        "intro\n",
        "### Child\n",
        "```bash\n",
        "# shell comment\n",
        "echo hello\n",
        "```\n",
        "## Next\n",
        "other\n",
    );
    let result = perform_section_edit(content, "## Parent", "replace", Some("replaced\n")).unwrap();
    assert!(result.contains("replaced"));
    assert!(result.contains("## Next"));
    assert!(!result.contains("### Child"));
    assert!(!result.contains("# shell comment"));
}

#[tokio::test]
async fn read_markdown_accepts_file_id_buffer_ref_for_line_range() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("large.md");
    std::fs::write(&file, synth_md(10_000, 20)).unwrap();

    // First call: populate the buffer via the large tier.
    let first = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let file_id = first["file_id"].as_str().unwrap().to_string();

    // Second call: use the buffer ref for a line slice.
    let slice = super::read(
        json!({ "path": file_id, "start_line": 1, "end_line": 5 }),
        &ctx,
    )
    .await
    .unwrap();

    let content = slice["content"].as_str().unwrap();
    assert!(content.lines().count() <= 5);
}

#[tokio::test]
async fn buffer_ref_accepts_single_heading_nav() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("big.md");
    std::fs::write(&file, synth_md(10_000, 20)).unwrap();

    let first = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let fid = first["file_id"].as_str().unwrap().to_string();

    let second = super::read(json!({ "path": fid, "heading": "## Section 5" }), &ctx)
        .await
        .unwrap();
    assert!(
        second.get("content").is_some() || second.get("file_id").is_some(),
        "heading nav on @file_* must return content or a nested buffer, got: {second}"
    );
}

#[tokio::test]
async fn buffer_ref_accepts_multi_heading_nav() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("big.md");
    // 500 sections keeps each section small (~20 lines) so combining two
    // doesn't overflow the inline limit, while the file total (~100KB) still
    // triggers Tier-3 and returns a file_id.
    std::fs::write(&file, synth_md(10_000, 500)).unwrap();

    let first = super::read(json!({ "path": file.to_str().unwrap() }), &ctx)
        .await
        .unwrap();
    let fid = first["file_id"].as_str().unwrap().to_string();

    let second = super::read(
        json!({
            "path": fid,
            "headings": ["## Section 3", "## Section 5"],
        }),
        &ctx,
    )
    .await
    .unwrap();
    let content = second["content"].as_str().expect("content present");
    assert!(content.contains("## Section 3") && content.contains("## Section 5"));
}

#[tokio::test]
async fn many_headings_escalates_to_map_shape_even_when_bytes_fit() {
    // Spec B1: a file with > HEADINGS_HARD_CAP (40) sections must not return
    // full content even if byte budget is satisfied. We use 41 sections with
    // minimal bodies so the file stays well under INLINE_BYTE_BUDGET (~9 KB)
    // but exceeds the heading-count gate. Without the fix, this hits Tier 2
    // and returns full content; with the fix it escalates to Tier 3 MAP shape.
    let body = synth_md(205, 41); // ~41 sections, ~205 lines, ~1.8 KB
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("many.md");
    std::fs::write(&path, &body).unwrap();

    let ctx = test_ctx().await;
    let result = super::read(serde_json::json!({"path": path.to_str().unwrap()}), &ctx)
        .await
        .unwrap();

    assert!(
        result.get("content").is_none(),
        "expected MAP shape (no content), got: {result}"
    );
    assert!(
        result.get("headings").is_some() || result.get("heading_map").is_some(),
        "expected headings array, got: {result}"
    );
    assert!(
        result.get("file_id").is_some(),
        "expected file_id for MAP shape, got: {result}"
    );
}

#[tokio::test]
async fn read_markdown_call_content_returns_text_map_not_json() {
    // Regression: small heading-map (ToC) results used to serialize as pretty
    // JSON via the default Tool::call_content path because ReadMarkdown (now
    // folded into ReadFile) did not declare OutputForm::Text. The MAP renderer
    // existed in format_compact but only fired on the buffered (large-byte)
    // axis. Now both axes reach it, so a sub-threshold ToC comes through as
    // the indented `# Heading  Ln` form.
    let body = synth_md(205, 41); // > HEADINGS_HARD_CAP, ~1.8 KB → small path, MAP shape
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("toc.md");
    std::fs::write(&path, &body).unwrap();

    let ctx = test_ctx().await;
    let content = crate::tools::read_file::ReadFile
        .call_content(serde_json::json!({"path": path.to_str().unwrap()}), &ctx)
        .await
        .unwrap();

    assert_eq!(content.len(), 1, "expected exactly 1 content block");
    let text = content[0].as_text().map(|t| t.text.as_str()).unwrap_or("");
    assert!(
        text.contains("lines") && text.contains('L'),
        "expected text MAP form with line markers, got: {text}"
    );
    assert!(
        !text.trim_start().starts_with('{'),
        "MAP output must be text, not JSON, got: {text}"
    );
    assert!(
        !text.contains("\"headings\""),
        "MAP output must not carry the raw JSON headings key, got: {text}"
    );
}

#[tokio::test]
async fn line_range_past_eof_returns_recoverable_error() {
    let body = "# Tiny\n\nbody\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tiny.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let result = super::read(
        serde_json::json!({
            "path": path.to_str().unwrap(),
            "start_line": 9000,
            "end_line": 9999,
        }),
        &ctx,
    )
    .await;

    let err = result.expect_err("expected RecoverableError for OOR slice");
    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("expected RecoverableError");
    assert!(
        rec.message.contains("start_line"),
        "expected start_line in message, got: {}",
        rec.message
    );
    assert_eq!(
        rec.extra.get("lines").and_then(|v| v.as_u64()),
        Some(3),
        "expected lines=3 in extra, got: {:?}",
        rec.extra
    );
}

#[tokio::test]
async fn read_file_on_markdown_offset_slice_excludes_its_neighbours() {
    // docs/issues/archive/2026-09-02-read-markdown-silently-ignores-offset-and-limit.md
    //
    // `read_file` normalises native-`Read`-style offset/limit into start_line/end_line
    // before doing anything else; `read_markdown` -- the tool Iron Law 4 then redirected
    // every `.md` read to -- did not, so an agent arriving with native-Read habits landed
    // on exactly the tool that dropped them. Silently: the whole heading map came back
    // with no error and no `corrections` note, which is a plausible answer to a question
    // nobody asked.
    //
    // Task 7 folded `read_markdown` into `read_file`, so the surface this guards is now
    // `ReadFile::call` -- which normalises BEFORE dispatching to `markdown::read`. That
    // ordering is load-bearing: `markdown::read` reads only the canonical bounds.
    // Un-normalised offset/limit falls through to the default heading map. Keep this call
    // on the public tool so the test exercises the normalisation that fixes the bug.
    //
    // NOT redundant with `read_file_on_markdown_honours_offset_and_limit` (read_file.rs),
    // which asserts `content.lines().count() == 3`. A cardinality assertion is monotone
    // under TRANSLATION of the window: an off-by-one normalisation (`start_line = offset
    // + 1`) still yields 3 lines and passes it. The exclusion pair below pins the window's
    // POSITION and catches exactly that. Each is blind where the other sees; deleting
    // either as a duplicate removes real coverage in one direction.
    let body = "# Title\n\nalpha\nbravo\ncharlie\ndelta\necho\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("aliases.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let out = crate::tools::read_file::ReadFile
        .call(
            serde_json::json!({
                "path": path.to_str().unwrap(),
                "offset": 4,
                "limit": 2,
            }),
            &ctx,
        )
        .await
        .expect("offset/limit must be honoured, not dropped");

    let text = serde_json::to_string(&out).unwrap();
    // offset=4, limit=2 -> lines 4..=5, which is "bravo\ncharlie".
    assert!(
        text.contains("bravo") && text.contains("charlie"),
        "expected the offset/limit slice, got: {text}"
    );
    // THE DISCRIMINATING HALF. Containment alone is monotone under WIDENING -- returning
    // the whole file contains the slice and would pass. These two lines are outside it on
    // either side, so a dropped alias (which yields the heading map for the whole file)
    // fails here rather than passing quietly.
    assert!(
        !text.contains("alpha") && !text.contains("delta"),
        "the slice must EXCLUDE lines outside 4..=5; a dropped alias returns everything: {text}"
    );
}

#[tokio::test]
async fn read_file_on_markdown_explicit_start_line_wins_over_aliases() {
    // Same precedence rule `read_file` enforces on every route: start_line/end_line are
    // authoritative and the aliases are left untouched when either is present. Before the
    // Task 7 fold this guarded two TOOLS agreeing; it now guards the two ROUTES inside one
    // -- the markdown dispatch and the raw line-range path share a single
    // `normalize_line_nav_aliases` call at `ReadFile::call`, so a precedence change there
    // must not come out differing by file type. Without it, the same parameters would be
    // honoured with different priorities, which is worse than dropping the aliases
    // outright -- a caller cannot see which rule applied.
    let body = "# Title\n\nalpha\nbravo\ncharlie\ndelta\necho\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("precedence.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let out = crate::tools::read_file::ReadFile
        .call(
            serde_json::json!({
                "path": path.to_str().unwrap(),
                "start_line": 6,
                "end_line": 6,
                "offset": 3,
                "limit": 1,
            }),
            &ctx,
        )
        .await
        .expect("explicit start_line/end_line must win");

    let text = serde_json::to_string(&out).unwrap();
    assert!(
        text.contains("delta"),
        "expected line 6 (start_line), got: {text}"
    );
    assert!(
        !text.contains("alpha"),
        "offset=3 must NOT override an explicit start_line: {text}"
    );
}

#[tokio::test]
async fn bogus_heading_error_carries_headings_array() {
    let body = "# A\n\n## B\n\n## C\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("h.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({
            "path": path.to_str().unwrap(),
            "heading": "## Nonexistent",
        }),
        &ctx,
    )
    .await;

    // Now returns Ok({ok:false,...}) — not Err — so the MCP layer routes through
    // format_compact's ERROR branch and renders as clean text instead of JSON.
    let value = result.unwrap();
    assert_eq!(value["ok"], serde_json::json!(false));
    assert!(
        value["headings"].as_array().is_some_and(|a| !a.is_empty()),
        "headings array must be present and non-empty, got: {value}"
    );
}

#[tokio::test]
async fn small_file_with_multiple_sections_gets_nav_hint() {
    let body = "# A\n\nbody\n\n## B\n\nmore\n\n## C\n\nend\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("h.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap()}),
        &ctx,
    )
    .await
    .unwrap();

    let hint = result
        .get("hint")
        .and_then(|v| v.as_str())
        .expect("expected nav hint for small file with ≥2 sections");
    assert!(
        hint.contains("heading"),
        "hint should mention heading argument, got: {hint}"
    );
    assert!(
        hint.contains("3 sections"),
        "hint should mention section count, got: {hint}"
    );
}

#[tokio::test]
async fn small_file_with_no_sections_has_no_nav_hint() {
    let body = "plain text\nno headings\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flat.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap()}),
        &ctx,
    )
    .await
    .unwrap();

    assert!(
        result.get("hint").is_none(),
        "expected no hint when no headings exist, got: {result}"
    );
}

#[tokio::test]
async fn tier3_map_shape_fields_are_canonical() {
    // Spec MAP shape: {lines, headings:[{h,l}], file_id, hint, format}
    // Forbidden: total_lines, total_bytes, heading_count,
    // heading_map, must_follow, sections_returned.
    // `format` is EXPECTED (not forbidden) since Task 7: the `read()` wrapper stamps
    // `"format": "markdown"` on every result so `read_file`'s `format_compact` can
    // pick the markdown renderer without inspecting the shape.
    let body = synth_md(5000, 50); // forces Tier 3 via byte budget
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.md");
    std::fs::write(&path, &body).unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap()}),
        &ctx,
    )
    .await
    .unwrap();

    for forbidden in [
        "total_lines",
        "total_bytes",
        "heading_count",
        "heading_map",
        "must_follow",
        "sections_returned",
    ] {
        assert!(
            result.get(forbidden).is_none(),
            "forbidden field `{forbidden}` present in MAP response: {result}"
        );
    }
    assert!(result.get("lines").is_some(), "expected `lines`");
    assert!(result.get("headings").is_some(), "expected `headings`");
    assert!(result.get("file_id").is_some(), "expected `file_id`");
    assert!(result.get("hint").is_some(), "expected `hint`");

    let first = &result["headings"][0];
    assert!(
        first.get("h").is_some() && first.get("l").is_some(),
        "expected heading entry shape {{h, l}}, got: {first}"
    );
    assert!(
        first.get("level").is_none() && first.get("text").is_none() && first.get("line").is_none(),
        "expected old fields absent, got: {first}"
    );
}

// ── format_compact CONTENT shape ─────────────────────────────────────────────

#[test]
fn format_compact_content_passthrough_with_hint_footer() {
    let response = serde_json::json!({
        "content": "# Hi\n\nbody\n",
        "lines": 3,
        "hint": "3 lines, 2 sections — read_file(path, heading=\"## Section\") to focus",
    });
    let out = crate::tools::markdown::read_markdown::format_read(&response).unwrap_or_default();
    assert!(out.contains("# Hi"), "missing body, got: {out}");
    assert!(out.contains("body"), "missing body, got: {out}");
    assert!(out.contains("2 sections"), "missing hint, got: {out}");
}

#[test]
fn format_compact_content_no_hint_when_absent() {
    let response = serde_json::json!({"content": "# Hi\n", "lines": 1});
    let out = crate::tools::markdown::read_markdown::format_read(&response).unwrap_or_default();
    assert_eq!(out.trim(), "# Hi");
}

#[test]
fn format_compact_content_with_breadcrumb_renders_section_header() {
    let response = serde_json::json!({
        "content": "## Mid\n\nbody\n",
        "lines": 3,
        "breadcrumb": ["# Top", "## Mid"],
        "line_range": [10, 20],
    });
    let out = crate::tools::markdown::read_markdown::format_read(&response).unwrap_or_default();
    assert!(
        out.contains("§ ## Mid"),
        "missing section header, got: {out}"
    );
}

// ── format_compact MAP shape ───────────────────────────────────────────────────

#[test]
fn format_compact_map_shape_renders_indented_headings() {
    let response = serde_json::json!({
        "lines": 329,
        "headings": [
            {"h": "# codescout", "l": 1},
            {"h": "## Development Commands", "l": 7},
            {"h": "### Skill Frictions", "l": 32},
        ],
        "file_id": "@file_xyz",
        "hint": "use \"@file_xyz\" — heading=\"## Section\" or start_line/end_line",
    });
    let out = crate::tools::markdown::read_markdown::format_read(&response).unwrap_or_default();

    assert!(out.contains("329 lines"), "missing line count, got: {out}");
    assert!(out.contains("@file_xyz"), "missing file_id, got: {out}");
    // Whole lines, not `contains`: a substring is satisfied by any WIDER indent, so it caught
    // a removed indent and missed a wrong one.
    let lines: Vec<&str> = out.lines().collect();
    for want in [
        "# codescout  L1",
        "  ## Development Commands  L7",
        "    ### Skill Frictions  L32",
    ] {
        assert!(
            lines.contains(&want),
            "heading line must be exactly {want:?} (indent = (level-1)*2), got: {out}"
        );
    }
    assert!(
        out.starts_with("329"),
        "header line should come first, got: {out}"
    );
    assert!(out.contains("next: "), "missing next cue, got: {out}");
}

#[test]
fn format_compact_section_map_renders_same_as_headings() {
    // Heading-targeted oversized uses `section_map` instead of `headings`.
    // Same rendering rules apply.
    let response = serde_json::json!({
        "lines": 200,
        "section_map": [
            {"h": "### Sub A", "l": 100},
            {"h": "### Sub B", "l": 150},
        ],
        "file_id": "@file_abc",
        "hint": "use \"@file_abc\" — pick a sub-heading from `section_map` or start_line/end_line",
    });
    let out = crate::tools::markdown::read_markdown::format_read(&response).unwrap_or_default();
    let lines: Vec<&str> = out.lines().collect();
    for want in ["    ### Sub A  L100", "    ### Sub B  L150"] {
        assert!(
            lines.contains(&want),
            "section_map line must be exactly {want:?}, got: {out}"
        );
    }
    assert!(out.contains("@file_abc"));
}

#[test]
fn format_compact_error_shape_renders_headings_with_error_prefix() {
    let response = serde_json::json!({
        "ok": false,
        "error": "heading '## Foo' not found",
        "headings": [
            {"h": "# A", "l": 1},
            {"h": "## B", "l": 5},
        ],
        "hint": "pick a heading from `headings` array or use start_line/end_line",
    });
    let out = crate::tools::markdown::read_markdown::format_read(&response).unwrap_or_default();

    assert!(
        out.starts_with("error:"),
        "expected error prefix, got: {out}"
    );
    assert!(
        out.contains("## Foo' not found"),
        "missing error message, got: {out}"
    );
    let lines: Vec<&str> = out.lines().collect();
    for want in ["# A  L1", "  ## B  L5"] {
        assert!(
            lines.contains(&want),
            "available-headings line must be exactly {want:?}, got: {out}"
        );
    }
    assert!(out.contains("next: "), "missing next cue, got: {out}");
}

#[test]
fn format_compact_error_without_headings_still_renders_error_prefix() {
    let response = serde_json::json!({
        "ok": false,
        "error": "start_line 9000 exceeds file length 3",
        "lines": 3,
        "hint": "valid range is 1..=3; ...",
    });
    let out = crate::tools::markdown::read_markdown::format_read(&response).unwrap_or_default();

    assert!(out.starts_with("error:"));
    assert!(out.contains("exceeds file length"));
    assert!(out.contains("next: valid range"));
}

// ── format_compact live-render verification ───────────────────────────────────

#[tokio::test]
async fn format_compact_live_renders_a_long_file_as_map_shape() {
    // Live verification of the MAP branch: read() a real file over the inline byte limit,
    // then render the response through format_read, the path call_content uses when the
    // response is buffered. The fixture is generated, not the repo's CLAUDE.md: that file is
    // edited freely and is now far under the limit, and a fixture must keep its load-bearing
    // detail. That detail is SIZE IN BYTES (~14 KB): a file that is merely over the line cap
    // gets tier 2 (content + heading map, no `file_id`), not the MAP shape asserted here.
    let filler = "x".repeat(60);
    let mut body = String::from("# codescout\n\n## Section A\n\n");
    for i in 0..200 {
        body.push_str(&format!("line {i} {filler}\n"));
    }
    body.push_str("\n### Sub B\n\ntail\n");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("long.md");
    std::fs::write(&path, &body).unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap()}),
        &ctx,
    )
    .await
    .unwrap();

    assert!(
        result.get("headings").is_some(),
        "expected MAP shape for a {}-byte file, got: {result}",
        body.len()
    );
    assert!(result.get("file_id").is_some(), "MAP requires file_id");

    let rendered = crate::tools::markdown::read_markdown::format_read(&result)
        .expect("format_compact must return Some for MAP shape");

    assert!(
        rendered.contains("lines  @file_"),
        "MAP header must show `<n> lines  <file_id>`, got first 200 chars: {}",
        rendered.chars().take(200).collect::<String>()
    );
    let lines: Vec<&str> = rendered.lines().collect();
    for want in [
        "# codescout  L1",
        "  ## Section A  L3",
        "    ### Sub B  L206",
    ] {
        assert!(
            lines.contains(&want),
            "MAP line must be exactly {want:?}, got: {rendered}"
        );
    }
    assert!(rendered.contains("next: "), "MAP must end with next-cue");
    // The hint must carry the file_id verbatim so the agent can copy-paste it.
    let file_id = result["file_id"].as_str().unwrap();
    assert!(
        rendered.contains(file_id),
        "rendered text must include file_id `{}` verbatim",
        file_id
    );
}

#[tokio::test]
async fn format_compact_live_renders_heading_not_found_as_error_with_headings() {
    // Live verification of the ERROR branch: read a real file with a bogus
    // heading, then render the Ok({ok:false,...}) response through format_compact.
    // The call now returns Ok instead of Err — no envelope reconstruction needed.

    let body = "# A\n\n## B\n\n## C\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("h.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let value = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap(), "heading": "## Nonexistent"}),
        &ctx,
    )
    .await
    .unwrap();

    let rendered = crate::tools::markdown::read_markdown::format_read(&value)
        .expect("format_compact must return Some for ERROR shape");

    assert!(
        rendered.starts_with("error: "),
        "ERROR must start with `error: `, got: {rendered}"
    );
    assert!(
        rendered.contains("Nonexistent"),
        "error msg must reference the missing heading"
    );
    assert!(
        rendered.contains("available headings:"),
        "ERROR with headings must show the list"
    );
    let lines: Vec<&str> = rendered.lines().collect();
    for want in ["# A  L1", "  ## B  L3"] {
        assert!(
            lines.contains(&want),
            "ERROR must indent headings same as MAP: want line {want:?}, got: {rendered}"
        );
    }
    assert!(rendered.contains("next: "), "ERROR must end with next-cue");
}

// ── empty file + heading arg regression ──────────────────────────────────────

#[tokio::test]
async fn empty_file_with_heading_arg_returns_recoverable_error() {
    // Spec F-R2-04: when caller asks for a heading on an empty file, return
    // ERROR shape (not silent success with empty content).
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.md");
    std::fs::write(&path, "").unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap(), "heading": "## Anything"}),
        &ctx,
    )
    .await;

    let err = result.expect_err("expected RecoverableError for heading on empty file");
    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("expected RecoverableError");
    // The error must indicate the heading wasn't found OR that the file has no headings.
    assert!(
        rec.message.to_lowercase().contains("not found")
            || rec.message.to_lowercase().contains("empty")
            || rec.message.to_lowercase().contains("no headings"),
        "error should mention not-found / empty / no-headings, got: {}",
        rec.message
    );
}

#[tokio::test]
async fn heading_not_found_returns_ok_soft_error_rendering_as_text() {
    // Regression: read_markdown(heading="## Missing") must return Ok({ok:false,...})
    // NOT Err(RecoverableError), so format_compact routes through the ERROR branch
    // and renders as clean text (not JSON).

    let body = "# A\n\nsome content\n\n## B\n\nmore content\n";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("soft.md");
    std::fs::write(&path, body).unwrap();

    let ctx = test_ctx().await;
    let result = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap(), "heading": "## Nope"}),
        &ctx,
    )
    .await;

    // Must be Ok, not Err
    let value = result.expect("heading-not-found must return Ok, not Err");

    // The value must carry ok:false
    assert_eq!(
        value["ok"],
        serde_json::json!(false),
        "ok must be false, got: {value}"
    );

    // error field must reference the missing heading
    let err_msg = value["error"]
        .as_str()
        .expect("error field must be a string");
    assert!(
        err_msg.contains("Nope"),
        "error must reference the missing heading 'Nope', got: {err_msg}"
    );

    // headings array must be non-empty
    assert!(
        value["headings"].as_array().is_some_and(|a| !a.is_empty()),
        "headings array must be non-empty, got: {value}"
    );

    // format_compact must render as text (ERROR branch), not JSON
    let rendered = crate::tools::markdown::read_markdown::format_read(&value)
        .expect("format_compact must return Some for ERROR shape");

    assert!(
        rendered.starts_with("error: "),
        "rendered output must start with 'error: ', got: {rendered}"
    );
    assert!(
        rendered.contains("Nope"),
        "rendered output must reference the missing heading 'Nope'"
    );
    assert!(
        rendered.contains("available headings:"),
        "rendered output must contain 'available headings:'"
    );
    assert!(
        rendered.contains("# A  L1"),
        "rendered output must show heading # A at L1, got: {rendered}"
    );
    assert!(
        rendered.contains("## B  L5"),
        "rendered output must show heading ## B at L5, got: {rendered}"
    );
    assert!(
        rendered.contains("next: "),
        "rendered output must contain 'next: ' cue"
    );
}
#[tokio::test]
async fn heading_not_found_error_uses_single_quotes_not_debug() {
    // The heading-not-found error must use the single-quote convention
    // (heading '<x>' not found), not Debug/`{:?}` double-quotes.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("q.md");
    std::fs::write(&path, "# A\n\n## B\n").unwrap();

    let ctx = test_ctx().await;
    let value = crate::tools::markdown::read_markdown::read(
        serde_json::json!({"path": path.to_str().unwrap(), "heading": "## Missing"}),
        &ctx,
    )
    .await
    .unwrap();
    let err_msg = value["error"]
        .as_str()
        .expect("error field must be a string");
    assert!(
        err_msg.contains("'## Missing'"),
        "error must single-quote the heading, got: {err_msg}"
    );
    assert!(
        !err_msg.contains("\"## Missing\""),
        "error must NOT use Debug/double-quotes, got: {err_msg}"
    );
}

#[test]
fn replace_preserves_trailing_horizontal_rule_separator() {
    // F-3: a `---` separator between two same-level sections must survive a
    // wholesale-body `replace` on the section above it. The HR belongs to
    // neither section; it is a between-sections separator.
    let content = "## Scan state\n\nold body line\n\n---\n\n## How to use\n\ndetails\n";
    let result = perform_section_edit(
        content,
        "Scan state",
        "replace",
        Some("new table content\n"),
    )
    .unwrap();

    assert!(
        result.contains("new table content"),
        "new body must be present: {result:?}"
    );
    assert!(
        result.contains("---"),
        "trailing horizontal-rule separator must survive replace: {result:?}"
    );
    // The HR must still sit between the two headings (not be re-injected
    // somewhere else by accident).
    let hr_pos = result.find("---").unwrap();
    let next_heading_pos = result.find("## How to use").unwrap();
    assert!(
        hr_pos < next_heading_pos,
        "HR must precede the next heading: {result:?}"
    );
    assert!(
        result.find("new table content").unwrap() < hr_pos,
        "new content must precede the HR: {result:?}"
    );
}

#[test]
fn replace_does_not_preserve_hr_when_body_is_only_hr() {
    // Edge case: section body is *only* an HR (no real content before it).
    // In that case the HR is the body — replace should consume it like any
    // other body content. Otherwise we would preserve content the caller
    // explicitly asked to overwrite.
    let content = "## Divider\n\n---\n\n## Next\n\ndetails\n";
    let result =
        perform_section_edit(content, "Divider", "replace", Some("real content\n")).unwrap();

    assert!(result.contains("real content"));
    // The HR that used to BE the body is gone. (The trailing-`---` heuristic
    // only fires when there's body content BEFORE the HR.)
    let divider_pos = result.find("## Divider").unwrap();
    let next_pos = result.find("## Next").unwrap();
    let between = &result[divider_pos..next_pos];
    assert!(
        !between.contains("---"),
        "HR-only body must be replaced, not preserved: {between:?}"
    );
}

#[test]
fn replace_preserves_hr_separator_with_trailing_blank_lines() {
    // Variant: `---` followed by multiple blank lines before the next heading.
    // Must still be detected and preserved.
    let content = "## A\n\nbody A\n\n---\n\n\n## B\n\nbody B\n";
    let result = perform_section_edit(content, "A", "replace", Some("new A\n")).unwrap();

    assert!(result.contains("new A"));
    assert!(
        result.contains("---"),
        "HR with multiple trailing blank lines must survive: {result:?}"
    );
}

/// The F-3 horizontal-rule boundary has the SAME defect, and here it is not cosmetic.
///
/// In CommonMark a `---` line directly beneath paragraph text is a SETEXT HEADING
/// UNDERLINE, not a horizontal rule. So dropping the blank line turns `new A\n---` into an
/// H2 titled "new A": F-3 preserves the separator's BYTES and inverts its MEANING, which
/// is strictly worse than having dropped it.
///
/// WHY THE FIVE EXISTING HR TESTS CANNOT SEE THIS: every one of them asserts
/// `result.contains("---")`. That is an existence assertion, monotone under widening —
/// the bytes are all still present in the damaged output, so it is satisfied either way.
/// § Testing Discipline's first law, holding inside the suite that guards F-3.
/// Assert on the BOUNDARY, which is the thing that changes.
#[test]
fn replace_preserves_the_blank_line_before_a_trailing_hr_separator() {
    let content = "## A\n\nbody A\n\n---\n\n## B\n\nbody B\n";
    let result = perform_section_edit(content, "A", "replace", Some("new A\n")).unwrap();
    assert_eq!(result, "## A\n\nnew A\n\n---\n\n## B\n\nbody B\n");
    assert!(
        !result.contains("new A\n---"),
        "a `---` directly under text is a setext H2 underline, not an HR: {result:?}"
    );
}

#[test]
fn replace_does_not_misdetect_emphasis_as_hr() {
    // Sanity: `***` is also a CommonMark HR marker, but a single `*` is not.
    // Ensure the detector doesn't trigger on lines containing emphasis markers
    // that aren't true HRs.
    let content = "## A\n\nbody with *emphasis* end\n\n## B\n\nbody B\n";
    let result = perform_section_edit(content, "A", "replace", Some("new A\n")).unwrap();
    assert!(result.contains("new A"));
    assert!(
        !result.contains("*emphasis*"),
        "original body must be fully replaced when no HR is present: {result:?}"
    );
}

#[test]
fn replace_preserves_asterisk_hr_separator() {
    // CommonMark supports `***` and `___` as HR markers too. Confirm.
    let content = "## A\n\nbody A\n\n***\n\n## B\n\nbody B\n";
    let result = perform_section_edit(content, "A", "replace", Some("new A\n")).unwrap();
    assert!(result.contains("new A"));
    assert!(
        result.contains("***"),
        "`***` HR must survive replace: {result:?}"
    );
}

// ── LineOffsets tests ───────────────────────────────────────────────────────

#[test]
fn line_offsets_maps_indices_to_byte_starts() {
    use crate::markdown::section_edit::LineOffsets;
    // "a\nb\nc" -> lines ["a","b","c"], starts at 0,2,4; past-end = len 5
    let off = LineOffsets::new("a\nb\nc");
    assert_eq!(off.line_start(0), 0);
    assert_eq!(off.line_start(1), 2);
    assert_eq!(off.line_start(2), 4);
    assert_eq!(off.line_start(3), 5); // == content.len()
    assert_eq!(off.line_start(99), 5);
}

#[test]
fn line_offsets_handles_trailing_newline() {
    use crate::markdown::section_edit::LineOffsets;
    // "a\nb\n" -> split yields ["a","b",""], 3 lines; len = 4
    let off = LineOffsets::new("a\nb\n");
    assert_eq!(off.line_start(0), 0);
    assert_eq!(off.line_start(1), 2);
    assert_eq!(off.line_start(2), 4); // the trailing empty line starts at len
    assert_eq!(off.line_start(3), 4);
}

#[test]
fn line_offsets_reproduces_join_boundaries() {
    use crate::markdown::section_edit::{join_lines, LineOffsets};
    // Invariant the whole design rests on: content[..line_start(i)] == join_lines(&lines[..i])
    let content = "# H\n\nbody line\n## Sub\nmore\n";
    let lines: Vec<&str> = content.split('\n').collect();
    let off = LineOffsets::new(content);
    // NOTE: bounded to `lines.len()` exclusive. `join_lines` unconditionally
    // appends a trailing '\n', so `join_lines(&lines[..lines.len()])` equals
    // `content + "\n"` — one extra newline — and the invariant holds only for
    // `i < lines.len()`. The one production path that reaches `i == lines.len()`
    // is `plan_section_edit`'s `insert_after` end-of-section on the LAST section,
    // which compensates with an explicit "\n" prefix (see that arm).
    for i in 0..lines.len() {
        assert_eq!(&content[..off.line_start(i)], join_lines(&lines[..i]));
    }
}
#[test]
fn detect_overlaps_allows_disjoint_and_boundary_inserts() {
    let e = |s: usize, en: usize, order: usize| PlannedEdit {
        span: s..en,
        replacement: "X".into(),
        edit_index: order,
        order,
    };
    assert!(crate::markdown::section_edit::detect_overlaps(&[e(0, 5, 0), e(5, 10, 1)]).is_ok());
    let ins = PlannedEdit {
        span: 5..5,
        replacement: "I".into(),
        edit_index: 1,
        order: 1,
    };
    assert!(crate::markdown::section_edit::detect_overlaps(&[e(0, 5, 0), ins]).is_ok());
}

#[test]
fn detect_overlaps_rejects_true_intersection() {
    let a = PlannedEdit {
        span: 0..8,
        replacement: "A".into(),
        edit_index: 0,
        order: 0,
    };
    let b = PlannedEdit {
        span: 4..12,
        replacement: "B".into(),
        edit_index: 1,
        order: 1,
    };
    let err = crate::markdown::section_edit::detect_overlaps(&[a, b])
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("edits[0]") && err.contains("edits[1]"),
        "got: {err}"
    );
}

#[test]
fn detect_overlaps_rejects_interior_insert() {
    let span = PlannedEdit {
        span: 0..8,
        replacement: "A".into(),
        edit_index: 0,
        order: 0,
    };
    let ins = PlannedEdit {
        span: 4..4,
        replacement: "I".into(),
        edit_index: 1,
        order: 1,
    };
    assert!(crate::markdown::section_edit::detect_overlaps(&[span, ins]).is_err());
}

#[test]
fn apply_planned_edits_splices_end_to_start() {
    let original = "0123456789";
    let edits = vec![
        PlannedEdit {
            span: 6..8,
            replacement: "ZZ".into(),
            edit_index: 1,
            order: 1,
        },
        PlannedEdit {
            span: 2..4,
            replacement: "XY".into(),
            edit_index: 0,
            order: 0,
        },
    ];
    let out = crate::markdown::section_edit::apply_planned_edits(original, edits);
    assert_eq!(out.trim_end_matches('\n'), "01XY45ZZ89");
}

#[test]
fn apply_planned_edits_orders_coincident_inserts_by_order() {
    let original = "AB";
    let edits = vec![
        PlannedEdit {
            span: 1..1,
            replacement: "b".into(),
            edit_index: 1,
            order: 1,
        },
        PlannedEdit {
            span: 1..1,
            replacement: "a".into(),
            edit_index: 0,
            order: 0,
        },
    ];
    let out = crate::markdown::section_edit::apply_planned_edits(original, edits);
    assert_eq!(out.trim_end_matches('\n'), "AabB");
}

#[test]
fn batch_coincident_insert_and_span_is_order_independent() {
    use serde_json::json;
    // insert_before B is a zero-width insert at B's start byte; remove B is a
    // non-zero span starting at the SAME byte. detect_overlaps allows this pair.
    // Both array orders must produce identical, uncorrupted output.
    let doc = "## A\naaa\n## B\nbbb\n";
    let ins = json!({"heading":"B","action":"insert_before","content":"## INSERTED"});
    let rem = json!({"heading":"B","action":"remove"});

    let out1 = crate::markdown::section_edit::apply_planned_edits(
        doc,
        crate::markdown::section_edit::plan_batch(
            doc,
            json!([ins.clone(), rem.clone()]).as_array().unwrap(),
            false,
        )
        .unwrap(),
    );
    let out2 = crate::markdown::section_edit::apply_planned_edits(
        doc,
        crate::markdown::section_edit::plan_batch(
            doc,
            json!([rem, ins]).as_array().unwrap(),
            false,
        )
        .unwrap(),
    );

    assert_eq!(
        out1, out2,
        "coincident insert+span must be order-independent (C-1)"
    );
    assert!(out1.contains("INSERTED"), "insert survived: {out1:?}");
    assert!(!out1.contains("bbb"), "B removed: {out1:?}");
    assert!(
        out1.starts_with("## A\naaa\n"),
        "A section intact and uncorrupted: {out1:?}"
    );
    assert_eq!(
        out1, "## A\naaa\n## INSERTED\n",
        "expected exact output: {out1:?}"
    );
}

#[test]
fn plan_section_edit_replace_matches_legacy_output() {
    let content = "# Doc\n\n## A\nold body\n\n## B\ntail\n";
    let legacy = crate::markdown::section_edit::perform_section_edit_ext(
        content,
        "## A",
        "replace",
        Some("new body"),
        None,
        false,
    )
    .unwrap();
    let off = crate::markdown::section_edit::LineOffsets::new(content);
    let planned = crate::markdown::section_edit::plan_section_edit(
        content,
        &off,
        "## A",
        "replace",
        Some("new body"),
        None,
        false,
        0,
    )
    .unwrap();
    assert_eq!(
        crate::markdown::section_edit::apply_planned_edits(content, planned),
        legacy
    );
}

#[test]
fn plan_section_edit_insert_after_and_remove_match_legacy() {
    let content = "## A\nbody\n## B\nmore\n";
    for (action, arg, at) in [
        ("insert_after", Some("added"), None),
        ("insert_before", Some("## added"), None),
        ("remove", None, None),
    ] {
        let legacy = crate::markdown::section_edit::perform_section_edit_ext(
            content, "## A", action, arg, at, false,
        )
        .unwrap();
        let off = crate::markdown::section_edit::LineOffsets::new(content);
        let planned = crate::markdown::section_edit::plan_section_edit(
            content, &off, "## A", action, arg, at, false, 0,
        )
        .unwrap();
        assert_eq!(
            crate::markdown::section_edit::apply_planned_edits(content, planned),
            legacy,
            "mismatch for action {action}"
        );
    }
}

#[test]
fn plan_section_edit_insert_after_last_section_matches_legacy() {
    // EOF-append edge (note ‡): insert_after end-of-section on the LAST section,
    // file ending in '\n'. insert_idx == lines.len(); legacy emits a blank line
    // before the inserted text and the span model must reproduce it via the "\n" prefix.
    let content = "## A\nbody\n"; // A is the last (and only) section
    let legacy = crate::markdown::section_edit::perform_section_edit_ext(
        content,
        "## A",
        "insert_after",
        Some("added"),
        None,
        false,
    )
    .unwrap();
    let off = crate::markdown::section_edit::LineOffsets::new(content);
    let planned = crate::markdown::section_edit::plan_section_edit(
        content,
        &off,
        "## A",
        "insert_after",
        Some("added"),
        None,
        false,
        0,
    )
    .unwrap();
    assert_eq!(
        crate::markdown::section_edit::apply_planned_edits(content, planned),
        legacy,
        "insert_after on the last section must reproduce legacy EOF blank-line behavior"
    );
}

#[test]
fn plan_scoped_edit_and_legacy_agree_on_refusal_and_on_edit() {
    // Parity between the planner and the legacy wrapper. "first-only" is no longer a
    // mode — an ambiguous old_string is refused — so parity is asserted on BOTH sides
    // of the new contract, not just the surviving one.
    let content = "## A\nrow one\nrow one\n## B\n";
    let off = crate::markdown::section_edit::LineOffsets::new(content);

    // Ambiguous: both paths refuse, and refuse identically.
    let legacy_err = crate::markdown::section_edit::perform_scoped_edit(
        content, "## A", "row one", "row X", false,
    )
    .unwrap_err();
    let planned_err = crate::markdown::section_edit::plan_scoped_edit(
        content, &off, "## A", "row one", "row X", false, 0,
    )
    .unwrap_err();
    assert_eq!(legacy_err.to_string(), planned_err.to_string());
    assert!(
        legacy_err.to_string().contains("found 2 times"),
        "{legacy_err}"
    );

    // Unambiguous: both paths edit, to the same bytes. Without this half the test
    // would still pass if the planner had been changed to refuse everything.
    let legacy = crate::markdown::section_edit::perform_scoped_edit(
        content,
        "## A",
        "row one\nrow one",
        "row X",
        false,
    )
    .unwrap();
    let planned = crate::markdown::section_edit::plan_scoped_edit(
        content,
        &off,
        "## A",
        "row one\nrow one",
        "row X",
        false,
        0,
    )
    .unwrap();
    assert_eq!(
        crate::markdown::section_edit::apply_planned_edits(content, planned),
        legacy
    );
}

#[test]
fn plan_scoped_edit_replace_all_matches_legacy() {
    let content = "## A\nx\nx\n## B\nx\n"; // only the two x's under A should change
    let legacy =
        crate::markdown::section_edit::perform_scoped_edit(content, "## A", "x", "y", true)
            .unwrap();
    let off = crate::markdown::section_edit::LineOffsets::new(content);
    let planned =
        crate::markdown::section_edit::plan_scoped_edit(content, &off, "## A", "x", "y", true, 0)
            .unwrap();
    assert_eq!(
        crate::markdown::section_edit::apply_planned_edits(content, planned),
        legacy
    );
}

#[test]
fn plan_scoped_edit_missing_old_string_errors() {
    let content = "## A\nbody\n";
    let off = crate::markdown::section_edit::LineOffsets::new(content);
    let err = crate::markdown::section_edit::plan_scoped_edit(
        content, &off, "## A", "nope", "z", false, 0,
    );
    assert!(err.is_err());
}

#[test]
fn batch_rename_heading_and_add_row_is_order_independent() {
    use serde_json::json;
    let doc = "# T\n\n## The 7 cases\n| 7 | seven |\n";
    let rename = json!({"heading":"The 7 cases","action":"edit",
        "old_string":"## The 7 cases","new_string":"## The 8 cases"});
    let addrow = json!({"heading":"The 7 cases","action":"edit",
        "old_string":"| 7 | seven |","new_string":"| 7 | seven |\n| 8 | eight |"});

    let plan_a = crate::markdown::section_edit::plan_batch(
        doc,
        json!([rename, addrow]).as_array().unwrap(),
        false,
    )
    .unwrap();
    let plan_b = crate::markdown::section_edit::plan_batch(
        doc,
        json!([addrow, rename]).as_array().unwrap(),
        false,
    )
    .unwrap();
    let out_a = crate::markdown::section_edit::apply_planned_edits(doc, plan_a);
    let out_b = crate::markdown::section_edit::apply_planned_edits(doc, plan_b);

    assert_eq!(out_a, out_b, "batch must be order-independent");
    assert!(
        out_a.contains("## The 8 cases"),
        "heading renamed: {out_a:?}"
    );
    assert!(out_a.contains("| 8 | eight |"), "row 8 added: {out_a:?}");
    assert!(out_a.contains("| 7 | seven |"), "row 7 kept: {out_a:?}");
}

#[test]
fn batch_true_overlap_is_rejected() {
    use serde_json::json;
    let doc = "## A\nhello world\n";
    let arr = json!([
        {"heading":"A","action":"replace","content":"brand new"},
        {"heading":"A","action":"edit","old_string":"hello","new_string":"HELLO"}
    ]);
    let res = crate::markdown::section_edit::plan_batch(doc, arr.as_array().unwrap(), false);
    assert!(
        res.is_err(),
        "overlapping replace+edit on same section must be rejected"
    );
}

#[test]
fn batch_mixed_actions_scrambled_order_is_stable() {
    use serde_json::json;
    let doc = "## A\naaa\n## B\nbbb\n## C\nccc\n";
    let edits = json!([
        {"heading":"C","action":"edit","old_string":"ccc","new_string":"CCC"},
        {"heading":"A","action":"insert_after","content":"after-a","at":"after-heading-line"},
        {"heading":"B","action":"remove"}
    ]);
    let rev = json!([
        {"heading":"B","action":"remove"},
        {"heading":"A","action":"insert_after","content":"after-a","at":"after-heading-line"},
        {"heading":"C","action":"edit","old_string":"ccc","new_string":"CCC"}
    ]);
    let out1 = crate::markdown::section_edit::apply_planned_edits(
        doc,
        crate::markdown::section_edit::plan_batch(doc, edits.as_array().unwrap(), false).unwrap(),
    );
    let out2 = crate::markdown::section_edit::apply_planned_edits(
        doc,
        crate::markdown::section_edit::plan_batch(doc, rev.as_array().unwrap(), false).unwrap(),
    );
    assert_eq!(out1, out2, "disjoint edits must be permutation-invariant");
    assert!(
        out1.contains("CCC") && out1.contains("after-a") && !out1.contains("bbb"),
        "got: {out1:?}"
    );
}

#[test]
fn similarity_ranks_closeness() {
    use crate::markdown::section_edit::similarity;
    assert!((similarity("abc", "abc") - 1.0).abs() < 1e-9);
    let a = "_Last refresh: `8481bea`_";
    let b = "_Last refresh: `ddf8215`_";
    assert!(
        similarity(a, b) > 0.6,
        "framed lines with a changed token stay similar"
    );
    assert!(similarity("totally different", "xxxxxxxxxxxxx") < 0.4);
}

#[test]
fn render_visible_whitespace_marks_invisibles() {
    use crate::markdown::section_edit::render_visible_whitespace;
    assert_eq!(render_visible_whitespace("a b\tc"), "a·b→c");
    assert_eq!(render_visible_whitespace("x\u{00A0}y"), "x⟨NBSP⟩y");
    assert_eq!(render_visible_whitespace("trail "), "trail·");
}

#[test]
fn classify_whitespace_diff_names_the_culprit() {
    use crate::markdown::section_edit::classify_whitespace_diff;
    let c = classify_whitespace_diff("a b", "a\u{00A0}b").unwrap();
    assert!(
        c.to_lowercase().contains("non-breaking") || c.contains("U+00A0"),
        "got: {c}"
    );
    let c = classify_whitespace_diff("    x", "\tx").unwrap();
    assert!(
        c.to_lowercase().contains("tab") || c.to_lowercase().contains("indent"),
        "got: {c}"
    );
    let c = classify_whitespace_diff("done", "done ").unwrap();
    assert!(c.to_lowercase().contains("trailing"), "got: {c}");
    let c = classify_whitespace_diff("row", "row\r").unwrap();
    assert!(
        c.to_lowercase().contains("cr") || c.to_lowercase().contains("line ending"),
        "got: {c}"
    );
    assert!(classify_whitespace_diff("v1.0", "v2.0").is_none());
}

#[test]
fn line_in_code_block_detects_fence_and_indent() {
    use crate::markdown::section_edit::line_in_code_block;
    let section = "## H\nprose\n```\ncode line\n```\nmore prose\n    indented code\n";
    let lines: Vec<&str> = section.split('\n').collect();
    let idx = |t: &str| lines.iter().position(|l| *l == t).unwrap();
    assert!(!line_in_code_block(section, idx("prose")));
    assert!(line_in_code_block(section, idx("code line")));
    assert!(!line_in_code_block(section, idx("more prose")));
    assert!(line_in_code_block(section, idx("    indented code")));
}

#[test]
fn line_in_code_block_detects_tilde_fence() {
    use crate::markdown::section_edit::line_in_code_block;
    let section = "## H\nprose\n~~~\ncode line\n~~~\nmore prose\n";
    let lines: Vec<&str> = section.split('\n').collect();
    let idx = |t: &str| lines.iter().position(|l| *l == t).unwrap();
    assert!(!line_in_code_block(section, idx("prose")));
    assert!(line_in_code_block(section, idx("code line")));
    assert!(!line_in_code_block(section, idx("more prose")));
}

#[test]
fn diagnose_visible_drift_shows_want_have_and_tier() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    let section = "## State\n\n_Last refresh: `ddf8215`_\n";
    let e = diagnose_scoped_miss(section, "_Last refresh: `8481bea`_", "## State");
    let msg = e.to_string();
    assert!(
        msg.contains("8481bea") && msg.contains("ddf8215"),
        "want/have shown: {msg}"
    );
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("visible_drift")
    );
    let hint = e.hint().unwrap_or("").to_lowercase();
    assert!(
        hint.contains("re-read") || hint.contains("changed"),
        "tier-B hint: {hint:?}"
    );
}

#[test]
fn diagnose_whitespace_tier_classifies_and_flags_code() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    let section = "## H\n```\nlet x =\u{00A0}1;\n```\n";
    let e = diagnose_scoped_miss(section, "let x = 1;", "## H");
    let msg = e.to_string();
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("whitespace_invisible")
    );
    assert!(
        msg.contains("U+00A0") || msg.to_lowercase().contains("non-breaking"),
        "classified: {msg}"
    );
    assert!(
        msg.to_lowercase().contains("code"),
        "code-block significance note: {msg}"
    );
}

#[test]
fn diagnose_giant_old_string_bails_to_no_close_cheaply() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    // Pins the I1 perf guard: a section line HIGHLY similar to an OVERSIZED
    // old_string. Without the OLD_STRING_CAP guard the fuzzy pass scores ~1.0
    // and classifies `visible_drift`; WITH the guard, an old_string longer than
    // the cap short-circuits to `old_string_too_large` BEFORE the O(n²) pass.
    // Deleting the guard flips this to `visible_drift` and fails the assert.
    let body_line = "y".repeat(9000); // > OLD_STRING_CAP (8192)
    let section = format!("## H\n{body_line}\n");
    let old_string = format!("{}z", "y".repeat(8999)); // len 9000, ~0.9999 similar
    let e = diagnose_scoped_miss(&section, &old_string, "## H");
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("old_string_too_large"),
        "oversized old_string must short-circuit before the fuzzy pass"
    );
}

#[test]
fn diagnose_no_close_nudges_heading() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    let section = "## State\n\n_Last refresh: `ddf8215`_\n";
    let e = diagnose_scoped_miss(section, "completely unrelated content xyz", "## State");
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("no_similar_match")
    );
    assert!(
        e.to_string().to_lowercase().contains("heading"),
        "wrong-heading nudge: {e}"
    );
}
#[test]
fn diagnose_empty_old_string_gets_own_tier() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    let section = "## State\n\n_Last refresh: `ddf8215`_\n";
    let e = diagnose_scoped_miss(section, "", "## State");
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("old_string_empty")
    );
    assert!(
        e.to_string().to_lowercase().contains("empty"),
        "must name the actual cause: {e}"
    );
}

#[test]
fn diagnose_section_too_many_lines_gets_own_tier() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    let section = format!("## H\n{}", "line\n".repeat(401));
    let e = diagnose_scoped_miss(&section, "line", "## H");
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("section_too_many_lines")
    );
    assert!(
        e.to_string().contains("400"),
        "must name the actual cause: {e}"
    );
}

#[test]
fn diagnose_section_too_many_bytes_gets_own_tier() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    // One line, well under the 400-line cap, but over the 64 KB byte cap.
    let section = format!("## H\n{}\n", "y".repeat(70_000));
    let e = diagnose_scoped_miss(&section, "needle", "## H");
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("section_too_many_bytes")
    );
    assert!(
        e.to_string().contains("64"),
        "must name the actual cause: {e}"
    );
}

#[test]
fn diagnose_old_string_longer_than_section_gets_own_tier() {
    use crate::markdown::section_edit::diagnose_scoped_miss;
    let section = "## H\none\ntwo\n";
    let old_string = "one\ntwo\nthree\nfour\nfive\n";
    let e = diagnose_scoped_miss(section, old_string, "## H");
    assert_eq!(
        e.extra.get("scoped_miss_tier").and_then(|v| v.as_str()),
        Some("old_string_longer_than_section")
    );
    assert!(
        e.to_string().to_lowercase().contains("more lines"),
        "must name the actual cause: {e}"
    );
}

#[test]
fn diagnose_causes_produce_pairwise_distinguishable_messages() {
    // The bug this pins: six bail-out causes collapsed into one identical message.
    // Any two causes sharing a message text means the collapse crept back in.
    use crate::markdown::section_edit::diagnose_scoped_miss;
    let long_section = format!("## H\n{}", "line\n".repeat(401));
    let big_section = format!("## H\n{}\n", "y".repeat(70_000));
    let small_section = "## H\none\ntwo\n";
    let cases = [
        diagnose_scoped_miss(small_section, "", "## H"),
        diagnose_scoped_miss(small_section, &format!("{}z", "y".repeat(8199)), "## H"),
        diagnose_scoped_miss(&long_section, "line", "## H"),
        diagnose_scoped_miss(&big_section, "needle", "## H"),
        diagnose_scoped_miss(small_section, "one\ntwo\nthree\nfour\nfive\n", "## H"),
        diagnose_scoped_miss(small_section, "totally unrelated text", "## H"),
    ];
    let messages: Vec<String> = cases.iter().map(|e| e.to_string()).collect();
    for i in 0..messages.len() {
        for j in (i + 1)..messages.len() {
            assert_ne!(
                messages[i], messages[j],
                "causes {i} and {j} produced the same message"
            );
        }
    }
}

/// The markdown route's not-found hint must name the per-call `workspace=` pin,
/// the same remedy `read_file` gives; it shares `FILE_NOT_FOUND_HINT` with it.
#[tokio::test]
async fn read_markdown_file_not_found_hint_names_the_workspace_pin() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();

    let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
        .await
        .unwrap();
    let mut ctx = test_ctx().await;
    ctx.agent = agent;

    let err = super::read(json!({ "path": "definitely-absent-doc.md" }), &ctx)
        .await
        .expect_err("the file does not exist under this root");
    let hint = err
        .downcast_ref::<crate::error::RecoverableError>()
        .and_then(|e| e.hint())
        .expect("a missing markdown file is a RecoverableError with a hint");
    assert!(
        hint.contains("workspace="),
        "the hint must name the per-call workspace= pin, got: {hint}"
    );
}

/// Sibling of `read_file`'s `file_not_found_names_the_root_it_searched`. Same
/// clobber, same silent form, but `resolve_markdown_source` carries its own
/// not-found arm — fixing one site does not cover the other, so both are pinned.
///
/// The path is RELATIVE on purpose: an absolute one would make the assertion
/// vacuous, since the caller's own argument would already carry the root. What has
/// to appear is the root the tool resolved it against — the thing that separates
/// "this file is absent" from "you are pointed at a tree where it never was".
///
/// docs/issues/archive/2026-08-26-workspace-read-only-flips-mid-session.md
#[tokio::test]
async fn read_markdown_file_not_found_names_the_root_it_searched() {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();

    let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
        .await
        .unwrap();
    let mut ctx = test_ctx().await;
    ctx.agent = agent;

    let err = super::read(json!({ "path": "definitely-absent-doc.md" }), &ctx)
        .await
        .expect_err("the file does not exist under this root");
    let msg = format!("{err:#}");

    assert!(
        msg.contains("file not found:"),
        "usage classification keys on this exact prefix \
         (src/usage/db.rs normalize_err_family): {msg}"
    );
    assert!(
        msg.contains(&root.display().to_string()),
        "the error must name the ROOT it resolved against, so a caller can tell \
         'this file is absent' from 'you are pointed at the wrong tree': {msg}"
    );
}

// ── invalid-action reporting: one kill per dispatcher ────────────────────────
//
// `bug-fix-session-log:F-117`. Three dispatchers share the shape
// `if action == "edit" { scoped } else { plan_section_edit(..) }`; all three used to let an
// unrecognised action fall through to `plan_section_edit`, whose own four-member message is
// correct for ITS direct callers (`augmentation.rs` never dispatches `edit`) and short by one
// for theirs. Site 1 is `apply_body_edits`, tested in `src/librarian/tools/update.rs`.

/// Site 2 of 3 — `edit_file(heading=, action=)`, the single-edit grammar.
#[tokio::test]
async fn single_edit_invalid_action_names_the_edit_action_it_dispatches() {
    let (dir, ctx) = project_ctx().await;
    let file = dir.path().join("doc.md");
    let original = "# Title\n\nalpha body\n";
    std::fs::write(&file, original).unwrap();

    let result = super::edit_markdown::edit(
        json!({
            "path": file.to_str().unwrap(),
            "heading": "# Title",
            "action": "probe_invalid",
            "body": "x",
        }),
        &ctx,
    )
    .await;

    let msg = format!("{result:?}");
    // Spelled out rather than read from SECTION_EDIT_ACTIONS: a test that consults the same
    // const the message is built from asserts the const against itself and survives a member
    // being deleted from both.
    assert!(
        msg.contains("expected one of: replace, insert_before, insert_after, remove, edit"),
        "the invalid-action error must name every action this dispatcher handles, not the \
         shorter set its callee implements; got: {msg}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        original,
        "a refused action must leave the file byte-identical"
    );
}

/// Site 3 of 3 — `edit_file(edits=[...])`, batch mode, and the worst of the three before the
/// fix: its missing-action error named *no* actions at all, so BOTH of its discovery routes
/// omitted `edit` and a batch caller could only learn the action by tripping the nested-heading
/// replace guard. Hence the second assertion, which has no counterpart at the other two sites.
#[test]
fn plan_batch_invalid_and_missing_action_both_name_the_edit_action() {
    let snapshot = "# Doc\n\n## A\nalpha body\n";

    let invalid = vec![json!({"heading": "## A", "action": "probe_invalid", "content": "x"})];
    let msg = crate::markdown::section_edit::plan_batch(snapshot, &invalid, false)
        .expect_err("an action no branch dispatches must be refused")
        .to_string();
    assert!(
        msg.contains("expected one of: replace, insert_before, insert_after, remove, edit"),
        "batch invalid-action must name this dispatcher's five; got: {msg}"
    );
    assert!(
        msg.contains("edits[0]"),
        "must locate the entry with THIS path's prefix; got: {msg}"
    );

    let missing = vec![json!({"heading": "## A", "content": "x"})];
    let msg = crate::markdown::section_edit::plan_batch(snapshot, &missing, false)
        .expect_err("a missing action must be refused")
        .to_string();
    assert!(
        msg.contains("edit"),
        "batch missing-action used to name no actions at all, leaving `edit` unreachable from \
         both of this surface's error paths; got: {msg}"
    );
}

/// Per-member positive control covering sites 2 and 3 at once: every action the invalid-action
/// message advertises must actually reach a branch. Without it the new validator could refuse a
/// valid action, or the const could advertise one no dispatcher implements, and both
/// invalid-action tests above would still pass — they only read a message.
#[test]
fn every_advertised_batch_action_actually_dispatches() {
    let snapshot = "# Doc\n\n## A\nalpha body\n";
    for (action, extra) in [
        ("replace", json!({"content": "new"})),
        ("insert_before", json!({"content": "## New\n\nnew"})),
        ("insert_after", json!({"content": "new"})),
        ("remove", json!({})),
        ("edit", json!({"old_string": "alpha", "new_string": "beta"})),
    ] {
        let mut entry = json!({"heading": "## A", "action": action});
        for (k, v) in extra.as_object().unwrap() {
            entry[k] = v.clone();
        }
        let out = crate::markdown::section_edit::plan_batch(
            snapshot,
            std::slice::from_ref(&entry),
            false,
        );
        assert!(
            out.is_ok(),
            "action {action:?} is advertised by the invalid-action error but did not \
             dispatch: {:?}",
            out.unwrap_err()
        );
    }
}

/// A buffered markdown RANGE page, as DELIVERED (the Text form `call_content` returns, which is
/// all a caller reads). `format_read`'s content branch printed `content` and a truncation hint
/// only, and dropped `file_id`, `shown_lines`, `complete` and `next`: the caller got 9 KB of a
/// range with no handle, no sign the page was partial, and no route to the rest. Measured on
/// review (baseline, 0499c606 and 6ebd0615 alike): 9,276 B delivered, no `@file_`, no "next".
/// The page must name its handle, how much it shows, and a `next` route that works.
#[tokio::test]
async fn a_buffered_markdown_range_page_delivers_its_handle_count_and_next() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("pg.md");
    let lines: Vec<String> = (1..=600)
        .map(|i| format!("a line {i:04} {}", "x".repeat(48)))
        .collect();
    std::fs::write(&file, format!("# D\n\n## A\n{}\n", lines.join("\n"))).unwrap();
    let path = file.to_str().unwrap().to_string();
    let input = json!({ "path": path, "start_line": 3, "end_line": 500 });

    let v = crate::tools::read_file::ReadFile
        .call(input.clone(), &ctx)
        .await
        .unwrap();
    assert_eq!(
        v["format"],
        json!("markdown"),
        "fixture: the markdown range arm"
    );
    assert_eq!(v["complete"], json!(false), "fixture: a partial page");
    let file_id = v["file_id"].as_str().unwrap().to_string();
    let next = v["next"].as_str().unwrap().to_string();
    let shown = v["content"].as_str().unwrap().lines().count();
    let total = v["total_lines"].as_u64().unwrap();

    let blocks = crate::tools::read_file::ReadFile
        .call_content(input, &ctx)
        .await
        .unwrap();
    let text = crate::tools::hint_probe::primary_text(&blocks);
    assert!(
        text.contains(&format!("Buffer: {file_id}")),
        "the page does not name its handle: {:?}",
        &text[text.len().saturating_sub(300)..]
    );
    assert!(
        text.contains(&format!("[{shown} of {total} lines shown]")),
        "the page does not say it is partial: {:?}",
        &text[text.len().saturating_sub(300)..]
    );
    assert!(
        text.contains(&format!("Next: {next}")),
        "the page names no route to the rest: {:?}",
        &text[text.len().saturating_sub(300)..]
    );

    // Following the delivered `next` continues where the page stopped.
    let route =
        regex::Regex::new(r#"Next: read_file\("([^"]+)", start_line=(\d+), end_line=(\d+)\)"#)
            .unwrap();
    let c = route.captures(&text).expect("a parseable next route");
    let start: u64 = c[2].parse().unwrap();
    assert_eq!(start, v["shown_lines"][1].as_u64().unwrap() + 1);
    let cont = crate::tools::read_file::ReadFile
        .call(
            json!({ "path": &c[1], "start_line": start, "end_line": c[3].parse::<u64>().unwrap() }),
            &ctx,
        )
        .await
        .unwrap();
    let first = cont["content"].as_str().unwrap().lines().next().unwrap();
    assert_eq!(
        first,
        lines[(start - 4) as usize],
        "next resumed at the wrong line"
    );
}

/// The count a buffered markdown range page's TEXT prints is the span `shown_lines` names,
/// as the raw renderer prints it. Counting `content.lines()` counted the marker a clamped line
/// ends with (`\n…[truncated: …]`) as a second line: a page showing line 2 alone read
/// `[2 of 6 lines shown]` beside `shown_lines: [2, 2]`, where the raw renderer said `[1 of 6`.
/// From review M (rm_k_markdown_range_page_text_counts_the_lines_it_shows).
#[tokio::test]
async fn a_markdown_range_page_text_counts_the_lines_it_shows() {
    let ctx = test_ctx().await;
    let dir = tempdir().unwrap();
    let file = dir.path().join("wide.md");
    std::fs::write(
        &file,
        format!(
            "# T\n{}\nafter one\nafter two\n## H\nbody",
            "M".repeat(20_000)
        ),
    )
    .unwrap();
    let input = json!({ "path": file.to_str().unwrap(), "start_line": 2, "end_line": 4 });
    let v = crate::tools::read_file::ReadFile
        .call(input.clone(), &ctx)
        .await
        .unwrap();
    assert_eq!(
        v["format"],
        json!("markdown"),
        "fixture: the markdown range arm"
    );
    assert_eq!(v["shown_lines"], json!([2, 2]), "fixture: {v:.200}");
    assert_eq!(v["line_truncated"], json!(true), "fixture: a clamped line");
    let blocks = crate::tools::read_file::ReadFile
        .call_content(input, &ctx)
        .await
        .unwrap();
    let text = crate::tools::hint_probe::primary_text(&blocks);
    assert!(
        text.contains("[1 of 6 lines shown]"),
        "the text must count the one line shown, as shown_lines does: {}",
        text.lines().rev().take(3).collect::<Vec<_>>().join(" | ")
    );
}

/// `frontmatter` is not a parameter. A call that carries it is refused, even beside a body edit
/// that would otherwise land, so the key is never dropped without a word; the refusal names the
/// calls that replace it.
#[tokio::test]
async fn a_frontmatter_argument_is_refused_and_writes_nothing() {
    let (dir, ctx) = project_ctx().await;
    let path = dir.path().join("bug.md");
    let before = "---\nkind: bug\nstatus: open\n---\n\n## Summary\n\nold\n";
    std::fs::write(&path, before).unwrap();

    for input in [
        json!({ "path": path.to_str().unwrap(), "frontmatter": { "set": { "status": "fixed" } } }),
        json!({ "path": path.to_str().unwrap(), "frontmatter": { "set": { "status": "fixed" } },
                "heading": "## Summary", "action": "replace", "body": "new" }),
    ] {
        let err = crate::tools::edit_file::EditFile
            .call(input, &ctx)
            .await
            .expect_err("a frontmatter argument is refused");
        let re = err
            .downcast_ref::<crate::error::RecoverableError>()
            .expect("a recoverable refusal");
        assert!(
            re.message.contains("no `frontmatter` parameter"),
            "got: {}",
            re.message
        );
        let hint = match &re.guidance {
            Some(crate::error::Guidance::Hint(h)) => h.clone(),
            other => panic!("the refusal carries a hint, got {other:?}"),
        };
        for call in ["box <box> edit", "call doc", "old_string"] {
            assert!(hint.contains(call), "the hint names `{call}`: {hint}");
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
    }
}
