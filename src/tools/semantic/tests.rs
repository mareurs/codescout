use super::index::{
    already_running_elsewhere_response, format_index_status, running_elsewhere_indexing_block,
};
use super::semantic_search::{
    apply_file_diversity_cap, format_search_result_item, format_semantic_search,
};
use super::*;
use crate::agent::Agent;
use crate::lsp::LspManager;
use crate::tools::{Tool, ToolContext};
use serde_json::json;
use tempfile::tempdir;

mod limit_wiring;
mod offset_wiring;
mod score_format;

fn sr(file: &str, score: f32) -> crate::embed::schema::SearchResult {
    crate::embed::schema::SearchResult {
        id: 0,
        file_path: file.to_string(),
        language: "rust".to_string(),
        content: String::new(),
        start_line: 0,
        end_line: 0,
        score,
        source: "project".to_string(),
        project_id: String::new(),
    }
}

#[test]
fn file_diversity_cap_drops_excess_same_file_entries() {
    let input = vec![
        sr("a.rs", 0.9),
        sr("a.rs", 0.8),
        sr("a.rs", 0.7),
        sr("a.rs", 0.6),
        sr("b.rs", 0.5),
        sr("a.rs", 0.4),
    ];
    let out = apply_file_diversity_cap(input, 3);
    let files: Vec<&str> = out.iter().map(|r| r.file_path.as_str()).collect();
    // a.rs capped at 3; later a.rs entry dropped; b.rs survives with original ordering
    assert_eq!(files, vec!["a.rs", "a.rs", "a.rs", "b.rs"]);
}

#[test]
fn file_diversity_cap_zero_disables() {
    let input = vec![sr("a.rs", 0.9), sr("a.rs", 0.8), sr("a.rs", 0.7)];
    let out = apply_file_diversity_cap(input.clone(), 0);
    assert_eq!(out.len(), 3);
}

#[test]
fn file_diversity_cap_preserves_score_order() {
    // Order is preserved — cap does not re-rank; it just filters.
    let input = vec![
        sr("a.rs", 0.9),
        sr("b.rs", 0.8),
        sr("a.rs", 0.7),
        sr("c.rs", 0.6),
    ];
    let out = apply_file_diversity_cap(input, 1);
    let files: Vec<&str> = out.iter().map(|r| r.file_path.as_str()).collect();
    assert_eq!(files, vec!["a.rs", "b.rs", "c.rs"]);
}

#[tokio::test]
async fn index_project_sets_initial_running_state() {
    use crate::agent::IndexingState;
    // Call index_project on a project with no embedder configured.
    // It will start and quickly fail in the background, but the
    // initial Running state is set synchronously before the spawn.
    let (_dir, ctx) = project_ctx().await;
    let _ = IndexProject.call(json!({}), &ctx).await;

    // State should not be left Idle after a call — it was either
    // set to Running (still in progress) or transitioned to Done/Failed.
    let state = ctx.agent.indexing.lock().unwrap().clone();
    assert!(!matches!(state, IndexingState::Idle));
}

async fn project_ctx() -> (tempfile::TempDir, ToolContext) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    (
        dir,
        ToolContext {
            agent,
            lsp: LspManager::new_arc(),
            output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: None,
        },
    )
}

#[tokio::test]
async fn index_status_no_index() {
    let (_dir, ctx) = project_ctx().await;
    let result = IndexStatus.call(json!({}), &ctx).await.unwrap();
    assert_eq!(result["indexed"], false);
}

#[tokio::test]
async fn index_status_shows_running_progress() {
    use crate::agent::IndexingState;
    let (_dir, ctx) = project_ctx().await;

    // Simulate mid-run state — IndexStatus appends the indexing block
    // regardless of whether Qdrant is reachable.
    {
        let mut state = ctx.agent.indexing.lock().unwrap();
        *state = IndexingState::Running {
            done: 10,
            total: 50,
            eta_secs: Some(20),
        };
    }

    let result = IndexStatus.call(json!({}), &ctx).await.unwrap();
    let indexing = &result["indexing"];
    assert_eq!(indexing["status"], "running");
    assert_eq!(indexing["done"], 10);
    assert_eq!(indexing["total"], 50);
    assert_eq!(indexing["eta_secs"], 20);

    // eta_secs: None renders as JSON null
    {
        let mut state = ctx.agent.indexing.lock().unwrap();
        *state = IndexingState::Running {
            done: 50,
            total: 50,
            eta_secs: None,
        };
    }
    let result2 = IndexStatus.call(json!({}), &ctx).await.unwrap();
    assert_eq!(result2["indexing"]["eta_secs"], serde_json::Value::Null);
}

#[tokio::test]
async fn index_status_running_zero_zero_carries_liveness_note() {
    use crate::agent::IndexingState;
    let (_dir, ctx) = project_ctx().await;

    // Project-scope builds (sync_project) never advance done/total — they
    // sit at 0/0 for the whole build. Status must NOT let that read as a
    // stall: it annotates the 0/0 case with a liveness note + chunks_so_far.
    {
        let mut state = ctx.agent.indexing.lock().unwrap();
        *state = IndexingState::Running {
            done: 0,
            total: 0,
            eta_secs: None,
        };
    }

    let result = IndexStatus.call(json!({}), &ctx).await.unwrap();
    let indexing = &result["indexing"];
    assert_eq!(indexing["status"], "running");
    assert_eq!(indexing["done"], 0);
    assert_eq!(indexing["total"], 0);

    let note = indexing["note"]
        .as_str()
        .expect("0/0 running state must carry an explanatory note");
    assert!(
        note.contains("0/0") && note.contains("not a stall"),
        "note must explain 0/0 is the healthy in-progress shape, not a stall, got: {note}"
    );
    assert!(
        note.contains("incremental") && note.contains("no total"),
        "note must also cover the incremental catch-up (small chunk_count moves, no total), got: {note}"
    );
    assert!(
        indexing["chunks_so_far"].is_u64(),
        "chunks_so_far must be present as the adjacent liveness number, got: {}",
        indexing["chunks_so_far"]
    );

    // The non-zero path must NOT carry the note — it is specific to 0/0.
    {
        let mut state = ctx.agent.indexing.lock().unwrap();
        *state = IndexingState::Running {
            done: 5,
            total: 20,
            eta_secs: Some(10),
        };
    }
    let result2 = IndexStatus.call(json!({}), &ctx).await.unwrap();
    assert!(
        result2["indexing"]["note"].is_null(),
        "non-zero progress must not carry the 0/0 liveness note"
    );
}

#[test]
fn resolve_done_total_prefers_qdrant_count_over_placeholder() {
    use super::index::resolve_done_total;

    // Qdrant supplied the totals (top-level file_count/chunk_count present):
    // prefer them over the producer's 0 placeholder (see IndexProject::call).
    let with_qdrant = json!({ "file_count": 1185, "chunk_count": 31286 });
    assert_eq!(resolve_done_total(&with_qdrant, "file_count", 0), 1185);
    assert_eq!(resolve_done_total(&with_qdrant, "chunk_count", 0), 31286);

    // Qdrant unavailable (key absent): fall back to the variant value.
    let no_qdrant = json!({ "indexed": false });
    assert_eq!(resolve_done_total(&no_qdrant, "file_count", 0), 0);
    assert_eq!(resolve_done_total(&no_qdrant, "chunk_count", 7), 7);
}

#[tokio::test]
async fn tools_error_without_project() {
    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    assert!(SemanticSearch
        .call(json!({ "query": "test" }), &ctx)
        .await
        .is_err());
    assert!(IndexProject.call(json!({}), &ctx).await.is_err());
    assert!(IndexStatus.call(json!({}), &ctx).await.is_err());
}

#[tokio::test]
async fn semantic_search_schema_has_detail_level() {
    let schema = SemanticSearch.input_schema();
    let props = schema["properties"].as_object().unwrap();
    assert!(
        props.contains_key("detail_level"),
        "should accept detail_level parameter"
    );
    assert!(
        props.contains_key("offset"),
        "should accept offset parameter"
    );
}

#[test]
fn preview_truncation_works() {
    // Helper mirrors the inline logic in SemanticSearch::call
    let truncate = |content: &str| -> String {
        let first_line = content.lines().next().unwrap_or("").trim();
        let char_count = first_line.chars().count();
        if char_count > 50 {
            let truncated: String = first_line.chars().take(47).collect();
            format!("{}...", truncated)
        } else {
            first_line.to_string()
        }
    };

    // ASCII: long content truncated to 47 chars + "..."
    let long_ascii = "x".repeat(100);
    let preview = truncate(&long_ascii);
    assert_eq!(preview.chars().count(), 50); // 47 + "..."
    assert!(preview.ends_with("..."));

    // Unicode: multi-byte chars must not panic
    // Each '日' is 3 bytes; 51 chars = 153 bytes — old [..47] would panic mid-codepoint
    let long_unicode = "日".repeat(51);
    let preview_unicode = truncate(&long_unicode);
    assert_eq!(preview_unicode.chars().count(), 50); // 47 '日' + "..."
    assert!(preview_unicode.ends_with("..."));

    // Emoji: also multi-byte
    let emoji_line = "🦀".repeat(51);
    let preview_emoji = truncate(&emoji_line);
    assert_eq!(preview_emoji.chars().count(), 50);

    // Multi-line: only first line is used
    let multiline = "first line\nsecond line\nthird line";
    assert_eq!(truncate(multiline), "first line");

    // Short content: no truncation
    assert_eq!(truncate("short"), "short");
}

#[tokio::test]
async fn semantic_search_schema_has_scope() {
    let schema = SemanticSearch.input_schema();
    let props = schema["properties"].as_object().unwrap();
    assert!(props.contains_key("scope"), "should accept scope parameter");
}

#[test]
fn semantic_search_schema_has_include_memories() {
    let schema = SemanticSearch.input_schema();
    assert!(schema["properties"]["include_memories"].is_object());
    assert_eq!(schema["properties"]["include_memories"]["type"], "boolean");
}

#[test]
fn semantic_search_schema_has_project() {
    let schema = SemanticSearch.input_schema();
    let props = schema["properties"].as_object().unwrap();
    assert!(
        props.contains_key("project_id"),
        "schema should have project_id param"
    );
}

#[tokio::test]
async fn concurrent_semantic_search_does_not_deadlock() {
    let (_dir, ctx) = project_ctx().await;
    let ctx = std::sync::Arc::new(ctx);
    let input = json!({"query": "test"});

    // Run two searches concurrently — neither should hang.
    // They'll likely error (no embedder available in test), but that's fine.
    // The point is they complete without deadlocking.
    let ctx1 = ctx.clone();
    let input1 = input.clone();
    let ctx2 = ctx.clone();
    let input2 = input.clone();

    let (r1, r2) = tokio::join!(
        async move { SemanticSearch.call(input1, &ctx1).await },
        async move { SemanticSearch.call(input2, &ctx2).await },
    );

    // Both should complete (either Ok or Err, but not hang)
    // We expect errors since there's no embedder in test environment
    let _ = r1;
    let _ = r2;
}

// --- format_semantic_search tests ---

#[test]
fn semantic_search_basic() {
    let val = serde_json::json!({
        "results": [
            {
                "file_path": "src/tools/output.rs",
                "language": "rust",
                "content": "pub struct OutputGuard {\n    mode: OutputMode,\n}",
                "start_line": 35,
                "end_line": 50,
                "score": 0.923,
                "source": "project"
            },
            {
                "file_path": "src/tools/mod.rs",
                "language": "rust",
                "content": "pub trait Tool {\n    fn name(&self) -> &str;\n}",
                "start_line": 120,
                "end_line": 140,
                "score": 0.81,
                "source": "project"
            }
        ],
        "total": 2
    });
    let result = format_semantic_search(&val);
    assert!(result.starts_with("2 results\n"));
    assert!(result.contains("src/tools/output.rs:35-50"));
    assert!(result.contains("src/tools/mod.rs:120-140"));
    assert!(result.contains("pub struct OutputGuard {"));
    assert!(result.contains("pub trait Tool {"));
}

#[test]
fn semantic_search_single_result() {
    let val = serde_json::json!({
        "results": [
            {
                "file_path": "src/main.rs",
                "language": "rust",
                "content": "fn main() {}",
                "start_line": 1,
                "end_line": 1,
                "score": 0.95,
                "source": "project"
            }
        ],
        "total": 1
    });
    let result = format_semantic_search(&val);
    assert!(result.starts_with("1 result\n"));
    assert!(!result.starts_with("1 results"));
    assert!(result.contains("src/main.rs:1"));
}

#[test]
fn semantic_search_empty() {
    let val = serde_json::json!({
        "results": [],
        "total": 0
    });
    assert_eq!(format_semantic_search(&val), "0 results");
}

#[test]
fn semantic_search_missing_results() {
    let val = serde_json::json!({});
    assert_eq!(format_semantic_search(&val), "");
}

#[test]
fn semantic_search_with_staleness() {
    let val = serde_json::json!({
        "results": [
            {
                "file_path": "src/a.rs",
                "content": "fn foo() {}",
                "start_line": 1,
                "end_line": 5,
                "score": 0.9,
                "source": "project"
            }
        ],
        "total": 1,
        "git_sync": { "status": "behind", "behind_commits": 5 }
    });
    let result = format_semantic_search(&val);
    assert!(result.contains("5 commits not yet indexed"));
    assert!(result.contains("index(action='build')"));
}

#[test]
fn semantic_search_with_overflow() {
    let val = serde_json::json!({
        "results": [
            {
                "file_path": "src/a.rs",
                "content": "fn foo() {}",
                "start_line": 1,
                "end_line": 5,
                "score": 0.9,
                "source": "project"
            }
        ],
        "total": 50,
        "overflow": {
            "shown": 10,
            "total": 50,
            "hint": "Use detail_level='full' with offset for pagination"
        }
    });
    let result = format_semantic_search(&val);
    assert!(result.contains("10 of 50"));
}

#[test]
fn semantic_search_long_content_truncated() {
    let long_content = "a".repeat(80);
    let val = serde_json::json!({
        "results": [
            {
                "file_path": "src/a.rs",
                "content": long_content,
                "start_line": 1,
                "end_line": 10,
                "score": 0.85,
                "source": "project"
            }
        ],
        "total": 1
    });
    let result = format_semantic_search(&val);
    assert!(result.contains("..."));
    assert!(!result.contains(&"a".repeat(80)));
}

#[test]
fn semantic_search_score_alignment() {
    let val = serde_json::json!({
        "results": [
            {
                "file_path": "a.rs",
                "content": "short",
                "start_line": 1, "end_line": 1,
                "score": 0.9, "source": "project"
            },
            {
                "file_path": "very/long/path/to/file.rs",
                "content": "long path",
                "start_line": 100, "end_line": 200,
                "score": 0.85, "source": "project"
            }
        ],
        "total": 2
    });
    let result = format_semantic_search(&val);
    assert!(result.contains("a.rs:1"));
    assert!(result.contains("very/long/path/to/file.rs:100-200"));
}

// --- format_index_status tests ---

/// The model and timestamp arms are live again.
///
/// This test passed continuously from `79e0e4f2` (2026-05-13) to 2026-08-26 while both
/// arms were unreachable, because it hand-builds the response it asserts on — the
/// product had stopped emitting `indexed_with_model` and `indexed_at` and nothing said
/// so. The fixture is left in place deliberately, since it is still the right unit test
/// for the formatter, but the keys are now genuinely produced: `IndexStatus::call` reads
/// them from the sidecar, and `preserve_does_not_erase_a_recorded_model` pins the write
/// side.
/// docs/issues/archive/2026-08-26-index-status-model-fields-dropped-but-still-documented.md
#[test]
fn format_index_status_shows_model_and_timestamp() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 42,
        "chunk_count": 1234,
        "git_sync": { "status": "up_to_date" },
        "indexed_with_model": "text-embedding-3-small",
        "indexed_at": "2026-03-01 14:22"
    });
    let out = format_index_status(&result);
    assert!(
        out.contains("42 files"),
        "should show file count, got: {out}"
    );
    assert!(
        out.contains("1234 chunks"),
        "should show chunk count, got: {out}"
    );
    assert!(
        out.contains("text-embedding-3-small"),
        "should show model, got: {out}"
    );
    assert!(
        out.contains("2026-03-01"),
        "should show timestamp, got: {out}"
    );
}

/// An AUTHORITATIVE model mismatch leads the compact line, ahead of a vector hole.
///
/// Ordering is the design, not a preference. A hole means some chunks cannot be
/// returned; a mismatch means every score is compared across two embedding spaces — the
/// results still arrive and are quietly wrong, which is the worse thing to leave unsaid.
/// The two common swaps share a dimension (`AllMiniLM`/`BGESmall` both 384d,
/// `CodeRankEmbed`/`Jina` both 768d), so the existing dimension guard cannot see them
/// and this line is the only place a user finds out.
#[test]
fn format_index_status_leads_with_model_mismatch_over_a_vector_hole() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 100,
        "chunk_count": 5000,
        "chunks_without_vectors": 7,
        "indexed_with_model": "local:AllMiniLML6V2Q",
        "model_mismatch": {
            "indexed_with": "local:AllMiniLML6V2Q",
            "configured": "local:BGESmallENV15",
            "name_is_authoritative": true,
        },
    });
    let out = format_index_status(&result);
    assert!(
        out.starts_with("MODEL MISMATCH"),
        "a mismatch must outrank a hole: {out}"
    );
    assert!(
        out.contains("local:AllMiniLML6V2Q") && out.contains("local:BGESmallENV15"),
        "must name both models — one alone tells the reader nothing: {out}"
    );
    assert_eq!(
        out.matches("local:AllMiniLML6V2Q").count(),
        1,
        "the stored model must not be printed twice: {out}"
    );
}

/// A NON-authoritative name difference must not shout MISMATCH.
///
/// When the backend is a configured endpoint, the model name is a field in the request
/// that the server is free to ignore. Measured 2026-08-26 against this host's
/// llama-server: `CodeRankEmbed`, `all-minilm` and `total-nonsense-model` all returned
/// the byte-identical 768-d vector, because it serves whichever gguf is loaded. So the
/// labels differing proves two writers disagreed, NOT that there are two embedding
/// spaces — and this repo's own sidecar hit exactly that on the first live call of the
/// feature, which is why the distinction is pinned rather than trusted.
#[test]
fn format_index_status_softens_a_name_difference_on_a_remote_endpoint() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 100,
        "chunk_count": 5000,
        "indexed_with_model": "all-minilm",
        "model_mismatch": {
            "indexed_with": "all-minilm",
            "configured": "CodeRankEmbed",
            "name_is_authoritative": false,
        },
    });
    let out = format_index_status(&result);
    assert!(
        !out.contains("MODEL MISMATCH"),
        "must not announce a verdict the name cannot support: {out}"
    );
    assert!(
        !out.contains("crosses two embedding spaces"),
        "that consequence is exactly what a name difference does NOT establish here: {out}"
    );
    assert!(
        out.contains("all-minilm") && out.contains("CodeRankEmbed"),
        "still names both, so the reader can check: {out}"
    );
    assert!(
        out.contains("may ignore the name"),
        "and says why it is not a verdict: {out}"
    );
}

/// No mismatch key means no banner. An index built and queried with one model is the
/// normal case, and it must render as the plain line.
#[test]
fn format_index_status_has_no_mismatch_banner_when_models_agree() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 10,
        "chunk_count": 100,
        "indexed_with_model": "CodeRankEmbed",
        "configured_model": "CodeRankEmbed",
    });
    let out = format_index_status(&result);
    assert!(out.starts_with("indexed"), "{out}");
    assert!(!out.contains("MISMATCH"), "{out}");
    assert!(
        out.contains("CodeRankEmbed"),
        "still names the model: {out}"
    );
}

#[test]
fn format_index_status_stale_shows_commit_count() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 10,
        "chunk_count": 100,
        "git_sync": { "status": "behind", "behind_commits": 5 }
    });
    let out = format_index_status(&result);
    assert!(
        out.contains("5 commits not yet indexed"),
        "should note git sync lag, got: {out}"
    );
}

/// The compact line must not call an index "good" off a non-zero chunk count.
///
/// That single word was the whole overclaim: an index holding 486 of 1606 files with
/// an entire top-level directory at zero rendered as `good · queryable`, and nothing
/// on the surface disagreed. `indexed` states what this path actually knows —
/// coverage is not checked here, and the JSON's `coverage_hint` names the tool that
/// does check it.
/// docs/issues/archive/2026-08-26-index-status-claims-complete-without-checking-coverage.md
#[test]
fn format_index_status_does_not_claim_good_without_checking_coverage() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 486,
        "chunk_count": 21557,
        "coverage": "unchecked",
    });
    let out = format_index_status(&result);
    assert!(
        !out.contains("good"),
        "\"good\" is derived from nothing but a non-zero chunk count: {out}"
    );
    assert!(
        out.starts_with("indexed"),
        "should state what is known, not a verdict: {out}"
    );
}

/// A vector hole is cheaply knowable, so it leads the line rather than hiding behind
/// the file/chunk counts.
///
/// `queryable` stays true on purpose — an index with a hole IS queryable, it simply
/// cannot return the holed chunks — so the honest signal has to be an ADDITIONAL
/// field rather than a downgrade of that one.
#[test]
fn format_index_status_leads_with_degraded_when_chunks_have_no_vector() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 100,
        "chunk_count": 5000,
        "chunks_without_vectors": 7,
        "integrity": "degraded",
    });
    let out = format_index_status(&result);
    assert!(
        out.starts_with("DEGRADED"),
        "a hole must lead, not trail: {out}"
    );
    assert!(out.contains('7'), "must name the count: {out}");
    assert!(
        out.contains("queryable"),
        "and must not imply the index is unusable: {out}"
    );
}

/// A sync that skipped chunks is a bigger gap than a vector hole -- the chunks
/// never made it into the store at all, not merely un-embedded -- so it leads
/// the line ahead of the hole arm, and stays queryable for the same reason holes
/// do: the index still answers, it just cannot return what it never received.
/// docs/issues/archive/2026-08-26-index-status-claims-complete-without-checking-coverage.md
#[test]
fn format_index_status_leads_with_degraded_when_the_last_sync_skipped_chunks() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 100,
        "chunk_count": 5000,
        "last_sync_skipped": {"count": 3, "sample": ["src/a.rs:1 -- boom"]},
        "integrity": "degraded",
    });
    let out = format_index_status(&result);
    assert!(
        out.starts_with("DEGRADED"),
        "a skipped-chunk sync must lead, not trail: {out}"
    );
    assert!(out.contains('3'), "must name the count: {out}");
    assert!(
        out.contains("queryable"),
        "and must not imply the index is unusable: {out}"
    );
}

/// A skipped-chunk sync outranks a vector hole when both are present -- the
/// skipped chunks are wholly absent from the store, which is the more severe of
/// the two knowable-cheaply facts.
#[test]
fn format_index_status_skipped_outranks_a_vector_hole() {
    let result = serde_json::json!({
        "indexed": true,
        "file_count": 100,
        "chunk_count": 5000,
        "chunks_without_vectors": 7,
        "last_sync_skipped": {"count": 3, "sample": []},
        "integrity": "degraded",
    });
    let out = format_index_status(&result);
    assert!(
        out.contains("skipped"),
        "the skipped-chunk fact must be named when both hold: {out}"
    );
}

#[test]
fn search_result_item_content_is_last_field() {
    // Regression: content must be last — it is the bulk payload.
    // The item formatter emits no score; `score::stamp_scores` adds one, before `content`,
    // when the score measures relevance.
    let item =
        format_search_result_item("src/foo.rs", 10, 20, "project", "fn hello() {}".to_string());
    let keys: Vec<&str> = item
        .as_object()
        .unwrap()
        .keys()
        .map(|s| s.as_str())
        .collect();

    assert!(
        keys.iter().all(|k| *k != "score"),
        "score must not appear in output, got key order: {keys:?}"
    );
    let content_pos = keys.iter().position(|k| *k == "content").unwrap();
    assert_eq!(
        content_pos,
        keys.len() - 1,
        "content must be the last field, got key order: {keys:?}"
    );
}

#[tokio::test]
async fn semantic_search_uses_scope_for_library_search() {
    // Scope "lib:nonexistent" should return a RecoverableError (not a panic or fatal error).
    // Since issue #5, search_multi_db validates the scope against the registry, so an
    // unregistered library name returns a RecoverableError before any embedder call.
    let (_dir, ctx) = project_ctx().await;
    let tool = SemanticSearch;
    let result = tool
        .call(
            json!({"query": "runtime", "scope": "lib:nonexistent"}),
            &ctx,
        )
        .await;
    // Acceptable outcomes:
    // 1. RecoverableError about unregistered library name
    // 2. RecoverableError about missing embedder / model config
    // A plain anyhow error from source_filter/search_scoped code paths would be a regression.
    match &result {
        Ok(val) => {
            assert!(val["total"].as_u64().unwrap_or(0) == 0);
        }
        Err(e) => {
            let msg = e.to_string();
            assert!(
                msg.contains("model")
                    || msg.contains("embed")
                    || msg.contains("project")
                    || msg.contains("not registered")
                    || msg.contains("registered")
                    || msg.contains("hybrid_query")
                    || msg.contains("retrieval stack"),
                "unexpected error (not embedder or registry-related): {msg}"
            );
        }
    }
}
/// `scope="lib:<name>"` is checked against the registry before any embedder call, so these two
/// cases need no embedding model: an unregistered name and a registered-but-unindexed one each
/// get a refusal that says what to do, not an empty page that reads as "no match".
#[tokio::test]
async fn a_library_search_refuses_an_unregistered_library_by_name() {
    let (_dir, ctx) = project_ctx().await;
    let err = SemanticSearch
        .call(json!({"query": "runtime", "scope": "lib:ghost"}), &ctx)
        .await
        .expect_err("an unregistered library must be refused");
    let rec = err
        .downcast_ref::<crate::tools::RecoverableError>()
        .expect("a RecoverableError, not a plain failure");
    assert_eq!(rec.message, "library 'ghost' is not registered");
    assert!(
        format!("{:?}", rec.guidance).contains("library(action='list')"),
        "the hint must point at the registry listing: {:?}",
        rec.guidance
    );
}

#[tokio::test]
async fn a_library_search_refuses_a_registered_library_that_is_not_indexed() {
    let (_dir, ctx) = project_ctx().await;
    let lib_dir = tempfile::tempdir().unwrap();
    {
        let mut inner = ctx.agent.inner.write().await;
        let project = inner.active_project_mut().unwrap();
        project.library_registry.register(
            "testlib".to_string(),
            lib_dir.path().to_path_buf(),
            "rust".to_string(),
            crate::library::registry::DiscoveryMethod::Manual,
            true,
        );
        assert!(
            !project.library_registry.lookup("testlib").unwrap().indexed,
            "a freshly registered library starts unindexed"
        );
    }
    let err = SemanticSearch
        .call(json!({"query": "runtime", "scope": "lib:testlib"}), &ctx)
        .await
        .expect_err("an unindexed library must be refused");
    let rec = err
        .downcast_ref::<crate::tools::RecoverableError>()
        .expect("a RecoverableError, not a plain failure");
    assert_eq!(
        rec.message,
        "library 'testlib' is registered but not indexed"
    );
    assert!(
        format!("{:?}", rec.guidance).contains("scope='lib:testlib'"),
        "the hint must name the index call for this library: {:?}",
        rec.guidance
    );
}

// --- Progress notification tests (T11) ---

use crate::tools::progress::test_support::CountingSink;
use std::sync::atomic::Ordering;

fn make_progress_pair() -> (
    std::sync::Arc<crate::tools::progress::ProgressReporter>,
    std::sync::Arc<CountingSink>,
) {
    let sink = std::sync::Arc::new(CountingSink::default());
    let reporter = crate::tools::progress::ProgressReporter::with_sink(
        sink.clone(),
        rmcp::model::NumberOrString::Number(1),
    );
    (reporter, sink)
}

async fn project_ctx_with_progress(
) -> (tempfile::TempDir, ToolContext, std::sync::Arc<CountingSink>) {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    let (reporter, sink) = make_progress_pair();
    let ctx = ToolContext {
        agent,
        lsp: LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: Some(reporter),
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx, sink)
}

#[tokio::test]
async fn semantic_search_emits_progress_text() {
    // SemanticSearch calls report_text("loading embedding model") and report_text("searching")
    // even when the embedder itself fails. Verify the text sink fires at least once.
    let (_dir, ctx, sink) = project_ctx_with_progress().await;
    let _ = SemanticSearch
        .call(json!({"query": "test function"}), &ctx)
        .await;
    assert!(
        sink.text_calls.load(Ordering::Relaxed) >= 1,
        "expected at least 1 report_text() call from semantic_search"
    );
}

#[tokio::test]
async fn index_project_emits_progress_on_start() {
    // Progress is opt-in: a ctx with `progress: Some(_)` models a client that
    // sent `_meta.progressToken`, so index_project emits an initial progress +
    // status-text report. BUG-038 was the OLD unconditional emit (token
    // synthesized from the request id) that fired even without opt-in and
    // crashed Claude Code 2.x; see server.rs::call_tool.
    let (_dir, ctx, sink) = project_ctx_with_progress().await;
    let result = IndexProject.call(json!({}), &ctx).await;
    assert!(result.is_ok());
    assert!(
        sink.progress_calls.load(Ordering::Relaxed) >= 1,
        "index_project should emit an initial progress report when the client opted in"
    );
    assert!(
        sink.text_calls.load(Ordering::Relaxed) >= 1,
        "index_project should emit an initial status text when the client opted in"
    );
}

// --- Preflight elicitation tests (T7) ---

#[tokio::test]
async fn index_project_no_elicit_for_normal_project() {
    // A tiny project well under an explicit 10 000-byte threshold.
    // Writing project.toml makes the coupling explicit: preflight must
    // read the threshold, compare it to the ~14-byte file, decide Clear,
    // and never trigger elicitation.  If elicitation WERE triggered,
    // ctx.peer = None would cause the tool to abort with
    // "does not support elicitation" — caught by the Err arm below.
    let (dir, mut ctx) = project_ctx().await;

    let cs_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&cs_dir).unwrap();
    std::fs::write(
        cs_dir.join("project.toml"),
        "[project]\nname = \"test\"\n\n[security]\nmax_index_bytes = 10000\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("main.rs"), "fn main() {}\n").unwrap();

    // Rebuild agent so it picks up the new project.toml.
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    ctx.agent = agent;

    let result = IndexProject.call(json!({}), &ctx).await;
    match &result {
        Ok(_) => { /* indexing ran through preflight — test passes */ }
        Err(e) => {
            let msg = format!("{e:?}");
            assert!(
                !msg.contains("client does not support elicitation"),
                "preflight should not have elicited for a tiny project: {msg}"
            );
        }
    }
}

#[tokio::test]
async fn index_project_aborts_when_elicit_unavailable_on_oversized_root() {
    // Force max_index_bytes = 0 so any non-empty directory triggers
    // RequiresConfirmation. With peer = None, elicit returns Ok(None)
    // and the tool must refuse with a clear error rather than proceeding.
    let (dir, mut ctx) = project_ctx().await;

    let cs_dir = dir.path().join(".codescout");
    std::fs::create_dir_all(&cs_dir).unwrap();
    std::fs::write(
        cs_dir.join("project.toml"),
        "[project]\nname = \"test\"\n\n[security]\nmax_index_bytes = 0\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("main.rs"), "fn main() {}\n").unwrap();

    // Rebuild agent so it picks up the new project.toml.
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    ctx.agent = agent;

    let err = IndexProject.call(json!({}), &ctx).await.unwrap_err();
    let msg = format!("{err:?}");
    assert!(
        msg.contains("does not support elicitation") || msg.contains("user did not confirm"),
        "expected elicit-unavailable abort, got: {msg}"
    );
    // TODO: add confirm=true and confirm=false tests once a MockPeer exists.
}

#[tokio::test]
async fn index_action_unknown_errors() {
    let (_dir, ctx) = project_ctx().await;
    let err = Index
        .call(json!({ "action": "wat" }), &ctx)
        .await
        .unwrap_err();
    assert!(
        err.to_string().contains("unknown index action"),
        "expected unknown action error, got: {err}"
    );
}

#[tokio::test]
async fn index_action_missing_errors() {
    let (_dir, ctx) = project_ctx().await;
    let err = Index.call(json!({}), &ctx).await.unwrap_err();
    assert!(
        err.to_string().contains("index requires 'action'"),
        "expected missing action error, got: {err}"
    );
}

#[test]
fn index_is_write_depends_on_action() {
    assert!(Index.is_write(&json!({ "action": "build" })));
    assert!(!Index.is_write(&json!({ "action": "status" })));
    assert!(!Index.is_write(&json!({})));
}

#[test]
fn already_running_elsewhere_response_names_the_holder_pid() {
    let v = already_running_elsewhere_response(Some(4242));
    assert_eq!(v["status"], "already_running_elsewhere");
    assert_eq!(v["holder_pid"], 4242);
}

/// `cancel` finds only the build this server started. When another process holds the index
/// lock, the old answer was "no_active_sync", which reads as "nothing is running" while
/// `status` reports `running_elsewhere`. Albert's finding A-004.
#[test]
fn cancel_without_a_handle_reports_a_build_another_process_holds() {
    let v = super::index::cancel_answer_without_a_handle(Some(Some(4242)));
    assert_eq!(v["status"], "running_elsewhere");
    assert_eq!(v["holder_pid"], 4242);
    let hint = v["hint"].as_str().unwrap();
    assert!(hint.contains("4242"), "the hint must name the pid: {hint}");
    assert!(hint.contains("cannot cancel"), "got: {hint}");
}

#[test]
fn cancel_without_a_handle_and_without_a_lock_still_says_no_active_sync() {
    let v = super::index::cancel_answer_without_a_handle(None);
    assert_eq!(v["status"], "no_active_sync");
}

#[test]
fn cancel_names_a_holder_whose_pid_is_unknown() {
    let v = super::index::cancel_answer_without_a_handle(Some(None));
    assert_eq!(v["status"], "running_elsewhere");
    assert!(v["holder_pid"].is_null());
}

#[test]
fn already_running_elsewhere_response_allows_an_unknown_holder_pid() {
    let v = already_running_elsewhere_response(None);
    assert_eq!(v["status"], "already_running_elsewhere");
    assert_eq!(v["holder_pid"], serde_json::Value::Null);
}

#[test]
fn running_elsewhere_indexing_block_names_the_holder_pid() {
    let v = running_elsewhere_indexing_block(Some(4242));
    assert_eq!(v["status"], "running_elsewhere");
    assert_eq!(v["holder_pid"], 4242);
}

// --- member-scoped semantic_search paths are workspace-root-relative -----------------------
// docs/issues/archive/2026-11-05-member-semantic-result-paths-miss-workspace-root.md (25c50e1b512bce92)

fn member_hit(file: &str) -> crate::retrieval::search::Hit {
    crate::retrieval::search::Hit {
        chunk_id: format!("chunk-{file}"),
        file_path: file.to_string(),
        start_line: 1,
        end_line: 2,
        content: String::new(),
        score: 1.0,
        rerank_score: None,
    }
}

#[test]
fn lift_member_paths_prefixes_the_member_root() {
    let mut hits = vec![member_hit("src/ser.rs")];
    super::semantic_search::lift_member_paths(&mut hits, "crates/nu-json");
    assert_eq!(hits[0].file_path, "crates/nu-json/src/ser.rs");
}

#[test]
fn lift_member_paths_leaves_the_workspace_root_project_alone() {
    let mut hits = vec![member_hit("src/ser.rs")];
    super::semantic_search::lift_member_paths(&mut hits, ".");
    assert_eq!(hits[0].file_path, "src/ser.rs");
}

#[test]
fn lift_member_paths_normalises_backslash_separators() {
    let mut hits = vec![member_hit("src/ser.rs")];
    super::semantic_search::lift_member_paths(&mut hits, "crates\\nu-json");
    assert_eq!(hits[0].file_path, "crates/nu-json/src/ser.rs");
}

/// A workspace with no `workspace.toml` and two manifest members, `crates/alpha` and `crates/beta`.
fn two_member_workspace() -> (tempfile::TempDir, std::path::PathBuf) {
    let host = tempdir().unwrap();
    let root = std::fs::canonicalize(host.path()).unwrap();
    for (member, file) in [("alpha", "ser.rs"), ("beta", "lib.rs")] {
        let dir = root.join("crates").join(member);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("Cargo.toml"),
            format!("[package]\nname = \"{member}\"\nversion = \"0.1.0\"\n"),
        )
        .unwrap();
        std::fs::write(dir.join("src").join(file), "pub fn f() {}\n").unwrap();
    }
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    (host, root)
}

fn ctx_for(agent: Agent, workspace_override: Option<std::path::PathBuf>) -> ToolContext {
    ToolContext {
        agent,
        lsp: LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override,
    }
}

/// The hits of `project_id` as the store returns them (member-root-relative), after the step
/// `SemanticSearch::call` applies to an explicit `project_id`.
async fn lifted_paths(ctx: &ToolContext, project_id: &str) -> Vec<String> {
    let focused = ctx
        .agent
        .project_root_for(ctx.workspace_override.as_deref())
        .await;
    let mut hits = vec![member_hit("src/ser.rs")];
    super::semantic_search::lift_explicit_member_hits(
        ctx,
        project_id,
        focused.as_deref(),
        &mut hits,
    )
    .await;
    hits.into_iter().map(|h| h.file_path).collect()
}

#[tokio::test]
async fn an_explicit_member_project_id_yields_paths_that_exist_under_the_workspace_root() {
    let (_host, root) = two_member_workspace();
    let agent = Agent::new(Some(root.clone())).await.unwrap();
    let projects = agent.discovered_projects_at(None).await;
    let alpha = projects
        .iter()
        .find(|p| p.id == "alpha")
        .unwrap_or_else(|| {
            panic!(
                "fixture must discover member `alpha`: {:?}",
                projects.iter().map(|p| &p.id).collect::<Vec<_>>()
            )
        });
    assert_eq!(
        alpha.relative_root,
        std::path::PathBuf::from("crates/alpha")
    );
    let ctx = ctx_for(agent, None);

    let paths = lifted_paths(&ctx, "alpha").await;

    assert_eq!(paths, vec!["crates/alpha/src/ser.rs".to_string()]);
    assert!(
        root.join(&paths[0]).is_file(),
        "{} must exist under the workspace root",
        paths[0]
    );
}

#[tokio::test]
async fn an_unknown_project_id_keeps_its_paths() {
    let (_host, root) = two_member_workspace();
    let ctx = ctx_for(Agent::new(Some(root)).await.unwrap(), None);
    assert_eq!(
        lifted_paths(&ctx, "no-such-member").await,
        vec!["src/ser.rs".to_string()]
    );
}

/// Pinning the member as the workspace is the other way to reach its files: `read_file` then
/// resolves against the member root, which is exactly what the store's paths are relative to.
///
/// This guards discovery, not the prefix logic: under its own pin the member is listed as `.`, a
/// root project, so `lift_explicit_member_hits` returns before it computes any prefix. The test
/// that guards against doubling the prefix is `a_focused_member_does_not_double_the_prefix`.
#[tokio::test]
async fn pinning_the_member_workspace_does_not_double_the_prefix() {
    let (_host, root) = two_member_workspace();
    let member_root = root.join("crates/alpha");
    std::fs::create_dir_all(member_root.join(".codescout")).unwrap();
    let ctx = ctx_for(
        Agent::new(Some(root.clone())).await.unwrap(),
        Some(member_root.clone()),
    );

    let paths = lifted_paths(&ctx, "alpha").await;

    assert_eq!(paths, vec!["src/ser.rs".to_string()]);
    assert!(member_root.join(&paths[0]).is_file());
}

/// Focusing a member inside the workspace (`activate_within_workspace`) moves the root
/// `read_file` resolves against to the member's directory, while the discovered list keeps the
/// member's path relative to the workspace root.
#[tokio::test]
async fn a_focused_member_does_not_double_the_prefix() {
    let (_host, root) = two_member_workspace();
    let agent = Agent::new(Some(root.clone())).await.unwrap();
    agent
        .activate_within_workspace("alpha", None)
        .await
        .unwrap();
    let ctx = ctx_for(agent, None);

    let paths = lifted_paths(&ctx, "alpha").await;

    assert_eq!(paths, vec!["src/ser.rs".to_string()]);
    let focused = ctx.agent.project_root_for(None).await.unwrap();
    assert!(focused.join(&paths[0]).is_file());
}

/// A session focused on member `alpha` that passes an explicit `project_id` naming a sibling member
/// `beta`. `beta`'s directory is not under the focused root (`crates/alpha`), so the prefix is the
/// path from the focused root to it: `../beta`. The hit then opens with `read_file`, which resolves
/// a relative path against the focused root, as the tool's documentation says.
/// BUG docs/issues/2026-11-08-semantic-search-sibling-member-project-id-returns-member-relative-paths-and-the-call-site-is-untested.md
#[tokio::test]
async fn sibling_member_hits_resolve_against_the_focused_root() {
    let (_host, root) = two_member_workspace();
    let agent = Agent::new(Some(root.clone())).await.unwrap();
    agent
        .activate_within_workspace("alpha", None)
        .await
        .unwrap();
    let ctx = ctx_for(agent, None);
    let focused = ctx.agent.project_root_for(None).await.unwrap();
    assert!(
        focused.ends_with("crates/alpha"),
        "precondition: focused on alpha, got {}",
        focused.display()
    );

    let mut hits = vec![member_hit("src/lib.rs")];
    super::semantic_search::lift_explicit_member_hits(&ctx, "beta", Some(&focused), &mut hits)
        .await;

    assert_eq!(hits[0].file_path, "../beta/src/lib.rs");
    assert!(
        focused.join(&hits[0].file_path).is_file(),
        "the lifted path resolves against the focused root"
    );
}
/// The prefix `lift_explicit_member_hits` builds: down into a member, up out of one, across to a
/// sibling, and nothing when the focused root is the member itself.
#[test]
fn relative_path_between_climbs_out_of_the_first_directory_and_descends_into_the_second() {
    use super::semantic_search::relative_path_between as between;
    use std::path::Path;
    let cases = [
        ("/w/crates/alpha", "/w/crates/alpha", Some("")),
        ("/w", "/w/crates/beta", Some("crates/beta")),
        ("/w/crates/alpha", "/w/crates/beta", Some("../beta")),
        ("/w/crates/alpha/src", "/w/crates/beta", Some("../../beta")),
        ("/w/crates/beta/sub", "/w/crates/beta", Some("..")),
    ];
    for (from, to, expected) in cases {
        assert_eq!(
            between(Path::new(from), Path::new(to)),
            expected.map(std::path::PathBuf::from),
            "from {from} to {to}"
        );
    }
    assert_eq!(between(Path::new("rel"), Path::new("/abs")), None);
}
/// The page `SemanticSearch::call` returns, for a session focused on member `alpha`, as the
/// `file_path` of its one hit. The store keeps the hit relative to `crates/beta`.
/// BUG docs/issues/2026-11-08-semantic-search-sibling-member-project-id-returns-member-relative-paths-and-the-call-site-is-untested.md
async fn page_path_for_a_beta_hit(input: serde_json::Value, is_library: bool) -> String {
    let (_host, root) = two_member_workspace();
    let agent = Agent::new(Some(root.clone())).await.unwrap();
    agent
        .activate_within_workspace("alpha", None)
        .await
        .unwrap();
    let ctx = ctx_for(agent, None);
    let focused = ctx.agent.project_root_for(None).await.unwrap();
    let mut hits = vec![member_hit("src/lib.rs")];
    let page = super::semantic_search::rooted_search_response(
        &ctx,
        &input,
        is_library,
        "beta",
        Some(&focused),
        &mut hits,
        10,
    )
    .await;
    page["results"][0]["file_path"]
        .as_str()
        .unwrap()
        .to_string()
}

/// The decision `SemanticSearch::call` makes after the search, reached with hits the test supplies:
/// an explicit `project_id` re-roots the hits, whose page then carries the path that resolves.
#[tokio::test]
async fn the_page_of_an_explicit_sibling_member_carries_the_rooted_path() {
    let path = page_path_for_a_beta_hit(json!({ "query": "q", "project_id": "beta" }), false).await;
    assert_eq!(path, "../beta/src/lib.rs");
}

/// Without a `project_id` the id is the focused project's own, whose paths already resolve: the
/// page keeps the path as the store returned it.
#[tokio::test]
async fn the_page_of_a_search_without_a_project_id_keeps_the_stored_path() {
    let path = page_path_for_a_beta_hit(json!({ "query": "q" }), false).await;
    assert_eq!(path, "src/lib.rs");
}

/// A library's chunks are stored relative to the library directory, which is not a workspace
/// member: an explicit id that names one is not re-rooted.
#[tokio::test]
async fn the_page_of_a_library_search_keeps_the_stored_path() {
    let path = page_path_for_a_beta_hit(json!({ "query": "q", "project_id": "beta" }), true).await;
    assert_eq!(path, "src/lib.rs");
}
