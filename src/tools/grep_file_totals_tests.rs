//! A trimmed `grep` result labelled each file group with the number of matches it SHOWED, `(2)`,
//! while the file held more. The overflow hint knew the real count (`narrow with … (12 matches)`),
//! but the group label did not carry it, so `(4)` read as the file's whole share.
//!
//! These tests hold the exact case: when collection finished, every file's total is known, so a
//! group that shows less than its file holds is labelled `(2 of 9)`. When collection stopped
//! early the per-file count is only a floor, so the label stays the shown count.

use super::*;
use crate::agent::Agent;
use crate::lsp::LspManager;
use crate::tools::ToolContext;

/// The same context as `tests::rooted_ctx` in `grep.rs`, which is private to that module.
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

/// `n` lines that each match `TARGET`.
fn lines(n: usize) -> String {
    (0..n).map(|i| format!("// TARGET {i}\n")).collect()
}

async fn search(dir: &std::path::Path, limit: u64) -> Value {
    let ctx = rooted_ctx(dir).await;
    Grep.call(
        json!({ "pattern": "TARGET", "path": dir.to_str().unwrap(), "limit": limit }),
        &ctx,
    )
    .await
    .unwrap()
}

fn group<'a>(res: &'a Value, file: &str) -> &'a Value {
    res["file_groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["file"].as_str().is_some_and(|f| f.ends_with(file)))
        .unwrap_or_else(|| panic!("no group for {file}: {res}"))
}

#[tokio::test]
async fn a_group_that_shows_less_than_its_file_holds_carries_the_file_total() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), lines(9)).unwrap();
    std::fs::write(dir.path().join("b.rs"), lines(3)).unwrap();
    // 12 matches, limit 4: the candidate cap is 16, so every match is counted.
    let res = search(dir.path(), 4).await;
    assert!(
        res["overflow"].get("total_is_lower_bound").is_none(),
        "{res}"
    );
    assert_eq!(group(&res, "a.rs")["total"].as_u64(), Some(9), "{res}");
    assert_eq!(group(&res, "b.rs")["total"].as_u64(), Some(3), "{res}");
}

#[tokio::test]
async fn the_rendered_label_says_shown_of_total() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), lines(9)).unwrap();
    std::fs::write(dir.path().join("b.rs"), lines(3)).unwrap();
    let res = search(dir.path(), 4).await;
    let out = format_grep(&res);
    assert!(out.contains("a.rs (2 of 9)"), "{out}");
    assert!(out.contains("b.rs (2 of 3)"), "{out}");
}

#[tokio::test]
async fn a_group_that_shows_all_of_its_file_gets_no_total() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), lines(2)).unwrap();
    std::fs::write(dir.path().join("b.rs"), lines(9)).unwrap();
    // limit 4 → round-robin gives a.rs 2 (all it holds) and b.rs 2.
    let res = search(dir.path(), 4).await;
    assert!(group(&res, "a.rs").get("total").is_none(), "{res}");
    assert_eq!(group(&res, "b.rs")["total"].as_u64(), Some(9), "{res}");
}

#[tokio::test]
async fn a_result_that_stopped_collecting_early_keeps_the_shown_count() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.rs"), lines(30)).unwrap();
    // limit 2 → candidate cap 8, far below the 30 matches: the count is a floor.
    let res = search(dir.path(), 2).await;
    assert_eq!(
        res["overflow"]["total_is_lower_bound"],
        json!(true),
        "{res}"
    );
    assert!(
        group(&res, "a.rs").get("total").is_none(),
        "a floor must not be written as a total: {res}"
    );
}
