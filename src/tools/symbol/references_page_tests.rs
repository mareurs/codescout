//! `references` serves pages of its result, says when a result is capped, and labels a group that
//! shows less than its file holds.
//!
//! The unit tests in `references_page.rs`, `file_page.rs` and `file_group_totals_tests.rs` prove
//! the parts. They cannot see whether `References::call_with_settle` calls them. These drive the
//! tool, with a mock server that answers eight references: one declaration and seven uses.
//!
//!   src/lib.rs  1   (the declaration)
//!   src/u1.rs   4
//!   src/u2.rs   2
//!   src/u3.rs   1
//!
//! The round-robin order over those files, hottest first with ties by path, is
//! `u1 u2 lib u3 u1 u2 u1 u1`, so a page of three starts `u1 u2 lib`.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tempfile::tempdir;

use crate::agent::Agent;
use crate::lsp::mock::{MockLspClient, MockLspProvider};
use crate::symbol_model::{SymbolInfo, SymbolKind};
use crate::tools::symbol::references::References;
use crate::tools::{Tool, ToolContext};

const POLL: Duration = Duration::from_millis(10);
const DEADLINE: Duration = Duration::from_secs(30);

struct Fixture {
    _dir: tempfile::TempDir,
    ctx: ToolContext,
    client: Arc<MockLspClient>,
}

fn location(file: &std::path::Path, line: u32) -> lsp_types::Location {
    lsp_types::Location {
        uri: url::Url::from_file_path(file)
            .unwrap()
            .as_str()
            .parse::<lsp_types::Uri>()
            .unwrap(),
        range: lsp_types::Range {
            start: lsp_types::Position { line, character: 3 },
            end: lsp_types::Position { line, character: 9 },
        },
    }
}

async fn fixture() -> Fixture {
    let dir = tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let src = std::fs::canonicalize(dir.path()).unwrap().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let lib = src.join("lib.rs");
    std::fs::write(&lib, "fn helper() {}\n").unwrap();
    let mut answers = vec![location(&lib, 0)];
    for (name, uses) in [("u1.rs", 4u32), ("u2.rs", 2), ("u3.rs", 1)] {
        let path = src.join(name);
        std::fs::write(&path, "fn caller() { helper(); }\n".repeat(uses as usize)).unwrap();
        for line in 0..uses {
            answers.push(location(&path, line));
        }
    }
    let helper = SymbolInfo {
        name: "helper".to_string(),
        name_path: "helper".to_string(),
        kind: SymbolKind::Function,
        file: lib.clone(),
        start_line: 0,
        end_line: 0,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    };
    let client = Arc::new(
        MockLspClient::new()
            .with_symbols(&lib, vec![helper])
            .with_references_script(vec![Ok(answers); 10_000]),
    );
    let ctx = ToolContext {
        agent: Agent::new(Some(dir.path().to_path_buf())).await.unwrap(),
        lsp: MockLspProvider::with_shared_clients(vec![Arc::clone(&client)]),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    Fixture {
        _dir: dir,
        ctx,
        client,
    }
}

async fn call(fx: &Fixture, extra: Value) -> anyhow::Result<Value> {
    let mut input = json!({ "symbol": "helper", "path": "src/lib.rs" });
    for (k, v) in extra.as_object().unwrap() {
        input[k] = v.clone();
    }
    References
        .call_with_settle(input, &fx.ctx, DEADLINE, POLL)
        .await
}

/// The `(file, line)` of every reference on a page.
fn refs(result: &Value) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    for group in result["file_groups"].as_array().unwrap() {
        let file = group["file"].as_str().unwrap().to_string();
        for item in group["items"].as_array().unwrap() {
            out.push((file.clone(), item["line"].as_u64().unwrap()));
        }
    }
    out
}

fn group<'a>(result: &'a Value, suffix: &str) -> &'a Value {
    result["file_groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["file"].as_str().unwrap().ends_with(suffix))
        .unwrap_or_else(|| panic!("no group for {suffix}: {result}"))
}

/// Before the fix `offset` was never read, so every page was page 0.
#[tokio::test]
async fn offset_pages_the_result_without_overlap() {
    let fx = fixture().await;
    let mut seen: BTreeSet<(String, u64)> = BTreeSet::new();
    let mut sizes = Vec::new();

    for offset in [0, 3, 6] {
        let result = call(&fx, json!({ "limit": 3, "offset": offset }))
            .await
            .unwrap();
        assert_eq!(result["total"].as_u64(), Some(8), "{result}");
        let page = refs(&result);
        sizes.push(page.len());
        for r in page {
            assert!(seen.insert(r.clone()), "{r:?} came on two pages");
        }
    }

    assert_eq!(sizes, vec![3, 3, 2]);
    assert_eq!(seen.len(), 8, "the pages together hold every reference");
}

/// An offset past the last reference is an error, not "0 references" for a symbol that has 8.
#[tokio::test]
async fn an_offset_past_the_last_reference_is_refused_and_says_how_many_there_are() {
    let fx = fixture().await;

    let err = call(&fx, json!({ "limit": 3, "offset": 50 }))
        .await
        .expect_err("offset past the end must be refused");

    let said = err.to_string();
    assert!(said.contains("offset 50"), "got: {said}");
    assert!(said.contains('8'), "got: {said}");
}

#[tokio::test]
async fn a_negative_offset_is_refused_before_any_server_call() {
    let fx = fixture().await;

    let err = call(&fx, json!({ "offset": -1 }))
        .await
        .expect_err("a negative offset must be refused");

    assert!(err.to_string().contains("non-negative integer"), "{err}");
    assert_eq!(
        fx.client
            .references_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        0,
        "the refusal comes before the language server is asked"
    );
}

#[tokio::test]
async fn detail_level_is_refused_by_name_before_any_server_call() {
    let fx = fixture().await;

    let err = call(&fx, json!({ "detail_level": "full" }))
        .await
        .expect_err("detail_level must be refused");

    let said = err.to_string();
    assert!(said.contains("detail_level"), "got: {said}");
    assert!(said.contains("references"), "got: {said}");
    assert_eq!(
        fx.client
            .references_calls
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
}

/// The hint used to say "Use detail_level='full' with offset/limit to paginate", which was false
/// for `detail_level` and for `offset`. It names the offset that works now.
#[tokio::test]
async fn a_capped_page_names_the_next_offset_and_not_detail_level() {
    let fx = fixture().await;

    let result = call(&fx, json!({ "limit": 3 })).await.unwrap();

    let overflow = &result["overflow"];
    assert_eq!(overflow["shown"], 3, "{result}");
    assert_eq!(overflow["total"], 8, "{result}");
    assert_eq!(overflow["next_offset"], 3, "{result}");
    let hint = overflow["hint"].as_str().unwrap();
    assert!(hint.contains("offset=3"), "got: {hint}");
    assert!(!hint.contains("detail_level"), "got: {hint}");
}

#[tokio::test]
async fn a_result_that_fits_has_no_overflow() {
    let fx = fixture().await;

    let result = call(&fx, json!({})).await.unwrap();

    assert!(result.get("overflow").is_none(), "{result}");
    assert_eq!(refs(&result).len(), 8);
}

/// The hottest file `u1` holds 4 references and the page of 3 shows 1 of them.
#[tokio::test]
async fn a_group_that_is_cut_carries_the_total_of_its_file() {
    let fx = fixture().await;

    let result = call(&fx, json!({ "limit": 3 })).await.unwrap();

    assert_eq!(group(&result, "u1.rs")["count"], 1, "{result}");
    assert_eq!(group(&result, "u1.rs")["total"], 4, "{result}");
    assert_eq!(group(&result, "u2.rs")["total"], 2, "{result}");
    assert!(
        group(&result, "lib.rs").get("total").is_none(),
        "a file shown whole carries no total: {result}"
    );
}

/// What a caller reads: the count line, then the overflow line, then the groups.
#[tokio::test]
async fn the_summary_says_how_many_are_shown_and_labels_cut_groups() {
    let fx = fixture().await;
    let result = call(&fx, json!({ "limit": 3 })).await.unwrap();

    let text = References.format_compact(&result).expect("compact text");

    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("8 references in 4 files"), "{text}");
    let second = lines.next().unwrap_or_default();
    assert!(
        second.contains("showing 3 of 8"),
        "the second line must say that the result is capped: {text}"
    );
    assert!(second.contains("offset=3"), "{text}");
    assert!(text.contains("u1.rs (1 of 4)"), "{text}");
    assert!(text.contains("lib.rs (1)"), "{text}");
}

/// The warning stays first, as the summary text always put it, and the count line follows it.
#[tokio::test]
async fn the_overflow_line_sits_under_the_count_line_not_above_the_warning() {
    let mut result = json!({
        "file_groups": [
            { "file": "a.rs", "count": 1, "total": 3, "items": [{"line": 1, "context": "x"}] },
            { "file": "b.rs", "count": 1, "items": [{"line": 2, "context": "y"}] },
        ],
        "total": 4,
        "files": 2,
        "overflow": { "shown": 2, "total": 4, "offset": 0, "next_offset": 2, "hint": "offset 0; pass offset=2 for the next page, or raise `limit`" },
    });
    result["completeness_warning"] = json!("the set may be incomplete");

    let text = References.format_compact(&result).expect("compact text");

    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("warning:"), "{text}");
    let count = lines
        .iter()
        .position(|l| l.starts_with("4 references in 2 files"))
        .expect("count line");
    assert!(
        lines[count + 1].contains("showing 2 of 4"),
        "the overflow line follows the count line: {text}"
    );
}
