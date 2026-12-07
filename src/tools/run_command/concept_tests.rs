//! A `grep` or `rg` command takes the concept-search path: `RunCommand::concept_event` parses the
//! command, `call_content` completes it with the hits read from the command's own output (the
//! inline `stdout`, or the buffer entry when the response carries an `output_id`).
//!
//! docs/superpowers/specs/2026-12-07-concept-grep-search-design.md

use super::*;
use crate::concept_search::{Decision, Outcome, Source};
use crate::tools::Tool;
use crate::usage::concept_rows::CONCEPT_SINK;

const CONCEPT: &str = "route|forward|resume";

async fn project() -> (tempfile::TempDir, ToolContext) {
    project_with(true).await
}

async fn project_with(enabled: bool) -> (tempfile::TempDir, ToolContext) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path().join("src/a.rs"),
        "fn route() {}\nfn forward() {}\nfn resume() {}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        format!("[project]\nname = \"demo\"\n\n[embeddings]\nurl = \"http://127.0.0.1:9/v1\"\n\n[concept_search]\nenabled = {enabled}\n"),
    )
    .unwrap();
    let agent = crate::agent::Agent::new(Some(dir.path().to_path_buf()))
        .await
        .unwrap();
    let ctx = ToolContext {
        agent,
        lsp: crate::lsp::LspManager::new_arc(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    (dir, ctx)
}

/// One `run_command` call inside a sink scope: the primary block's text and the decision.
async fn run(ctx: &ToolContext, input: Value) -> (String, Option<Decision>) {
    CONCEPT_SINK
        .scope(std::cell::RefCell::new(None), async {
            let out = RunCommand.call_content(input, ctx).await.unwrap();
            let text = out[0].as_text().map(|t| t.text.clone()).unwrap_or_default();
            (text, CONCEPT_SINK.with(|s| s.borrow_mut().take()))
        })
        .await
}

fn cmd(c: &str) -> Value {
    json!({ "command": c, "timeout_secs": 20 })
}

#[tokio::test]
async fn a_grep_command_records_a_concept_decision() {
    let (_dir, ctx) = project().await;
    let (_, d) = run(&ctx, cmd(&format!("grep -rnE '{CONCEPT}' src"))).await;
    let d = d.expect("a grep command records a decision");
    assert_eq!(d.source, Source::RunCommand);
    assert!(d.fired, "{d:?}");
    let hits = d.hits_in.expect("an inline grep has hit counts");
    assert_eq!(hits.lines, 3);
    assert_eq!(hits.files, vec!["src/a.rs".to_string()]);
}

#[tokio::test]
async fn a_buffered_grep_command_counts_hits_from_the_buffer() {
    let (dir, ctx) = project().await;
    let body: String = (0..2000)
        .map(|i| format!("fn route_{i}() {{}}\n"))
        .collect();
    std::fs::write(dir.path().join("src/big.rs"), body).unwrap();
    let (text, d) = run(
        &ctx,
        cmd("grep -rnE 'route|forward|resume' src/big.rs src/a.rs"),
    )
    .await;
    assert!(
        text.contains("output_id"),
        "the output must exceed the inline limit ({}): {text}",
        crate::tools::INLINE_MAX_RESPONSE_LEN
    );
    let hits = d
        .unwrap()
        .hits_in
        .expect("a buffered grep reads its buffer");
    assert_eq!(hits.lines, 2003);
    assert_eq!(hits.files.len(), 2);
}

#[tokio::test]
async fn a_non_grep_command_records_nothing() {
    let (_dir, ctx) = project().await;
    let (_, d) = run(&ctx, cmd("ls")).await;
    assert!(d.is_none(), "{d:?}");
}

#[tokio::test]
async fn a_background_grep_records_nothing() {
    let (_dir, ctx) = project().await;
    let input = json!({
        "command": format!("grep -rnE '{CONCEPT}' src"),
        "run_in_background": true,
    });
    let (_, d) = run(&ctx, input).await;
    assert!(d.is_none(), "{d:?}");
}

#[tokio::test]
async fn a_piped_grep_command_has_no_hit_counts() {
    let (_dir, ctx) = project().await;
    let (_, d) = run(&ctx, cmd(&format!("grep -rnE '{CONCEPT}' src | head -1"))).await;
    let d = d.unwrap();
    assert!(d.fired, "{d:?}");
    assert!(d.hits_in.is_none(), "stdout is head's, not grep's: {d:?}");
}

#[tokio::test]
async fn a_grep_followed_by_another_stage_has_no_hit_counts() {
    let (_dir, ctx) = project().await;
    for tail in ["; echo done", " && echo done", " || echo done"] {
        let (_, d) = run(&ctx, cmd(&format!("grep -rnE '{CONCEPT}' src{tail}"))).await;
        let d = d.unwrap();
        assert!(d.hits_in.is_none(), "{tail:?}: stdout is mixed: {d:?}");
    }
}

#[tokio::test]
async fn a_grep_error_is_unknown_hits_not_zero_hits() {
    let (_dir, ctx) = project().await;
    let (_, d) = run(&ctx, cmd(&format!("grep -rnE '{CONCEPT}' no_such_dir_xyz"))).await;
    let d = d.unwrap();
    assert!(d.hits_in.is_none(), "exit 2 with no output: {d:?}");
    // And a clean no-match is a real zero.
    let (_, d) = run(&ctx, cmd("grep -rnE 'zzz|yyy' src")).await;
    let hits = d.unwrap().hits_in.expect("exit 1 is zero hits");
    assert_eq!((hits.lines, hits.files.len()), (0, 0));
}

#[tokio::test]
async fn a_grep_of_one_file_is_vetoed_by_its_scope() {
    let (_dir, ctx) = project().await;
    let (_, d) = run(&ctx, cmd(&format!("grep -nE '{CONCEPT}' src/a.rs"))).await;
    let d = d.unwrap();
    assert_eq!(d.verdict.reason, "scope_file");
    assert_eq!(d.outcome, Outcome::NotConcept);
}

#[tokio::test]
async fn a_grep_whose_stdout_is_not_its_match_lines_has_no_hit_counts() {
    let (_dir, ctx) = project().await;
    // Each of these exits 0 (or prints counts or names) with an empty or foreign stdout: zero
    // lines would be a false "no match" that adds the zero-hits signal.
    for c in [
        "grep -rq 'route|forward|resume' src".to_string(),
        format!("grep -rnE '{CONCEPT}' src > out.txt"),
        format!("grep -rnE '{CONCEPT}' src >> out.txt"),
        format!("grep -rlE '{CONCEPT}' src"),
        format!("grep -rcE '{CONCEPT}' src"),
        format!("grep -rnE '{CONCEPT}' src > /dev/null"),
    ] {
        let (_, d) = run(&ctx, cmd(&c)).await;
        let d = d.unwrap_or_else(|| panic!("no decision for {c}"));
        assert!(d.hits_in.is_none(), "{c}: {d:?}");
    }
}

/// `run` inside a scope that counts the hit computations of the call.
async fn run_counting(ctx: &ToolContext, input: Value) -> (usize, Option<Decision>) {
    crate::tools::core::types::HIT_COMPUTATIONS
        .scope(std::cell::Cell::new(0), async {
            let (_, d) = run(ctx, input).await;
            (
                crate::tools::core::types::HIT_COMPUTATIONS.with(std::cell::Cell::get),
                d,
            )
        })
        .await
}

#[tokio::test]
async fn a_command_the_detector_vetoes_or_a_switch_that_is_off_reads_no_output() {
    let (_dir, on) = project().await;
    let (reads, d) = run_counting(&on, cmd(&format!("grep -rnE '{CONCEPT}' src"))).await;
    assert_eq!(reads, 1, "control: a concept grep reads its hits");
    assert!(d.unwrap().hits_in.is_some());

    let (reads, d) = run_counting(&on, cmd("grep -rnE 'CREATE TABLE' src")).await;
    assert_eq!(reads, 0, "a vetoed pattern must not be read");
    assert_eq!(d.unwrap().outcome, Outcome::NotConcept);

    let (_dir, off) = project_with(false).await;
    let (reads, d) = run_counting(&off, cmd(&format!("grep -rnE '{CONCEPT}' src"))).await;
    assert_eq!(reads, 0, "a switch that is off must not read the output");
    assert_eq!(d.unwrap().outcome, Outcome::Off);
}
