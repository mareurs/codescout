//! The `uses` pass of a single-file overview, against a mock language server.
//!
//! Every test drives `count_uses`, the seam that takes the budget, with virtual time
//! (`start_paused`): a delay of the mock is a tokio timer, so the schedule is deterministic and the
//! number of requests is read off the mock (`references_calls`), not inferred from timing.

use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;

use crate::lsp::mock::MockLspClient;
use crate::symbol_model::{SymbolInfo, SymbolKind};
use crate::tools::symbol::overview_uses::{attach_uses, count_uses, Uses, MAX_IN_FLIGHT};

fn sym(name: &str, kind: SymbolKind, file: &std::path::Path, line: u32) -> SymbolInfo {
    SymbolInfo {
        name: name.to_string(),
        name_path: name.to_string(),
        kind,
        file: file.to_path_buf(),
        start_line: line,
        end_line: line,
        start_col: 3,
        children: vec![],
        range_start_line: None,
        detail: None,
    }
}

fn at(file: &std::path::Path, line: u32) -> lsp_types::Location {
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

fn file() -> std::path::PathBuf {
    std::path::PathBuf::from("/tmp/uses-test/src/lib.rs")
}

fn other() -> std::path::PathBuf {
    std::path::PathBuf::from("/tmp/uses-test/src/other.rs")
}

// cap-class: NOT_A_CAP — the time budget a test hands to `count_uses`; it bounds a mock run in virtual time and shapes no result
const BUDGET: Duration = Duration::from_secs(2);

#[tokio::test(start_paused = true)]
async fn the_declaration_is_not_a_use() {
    let f = file();
    let client = MockLspClient::new().with_references_sequence(vec![vec![
        at(&f, 0),
        at(&other(), 4),
        at(&f, 9),
    ]]);
    let symbols = [sym("helper", SymbolKind::Function, &f, 0)];

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(pass.rows, vec![Uses::Count(2)]);
    assert!(!pass.spent);
}

#[tokio::test(start_paused = true)]
async fn a_symbol_with_only_its_declaration_has_zero_uses() {
    let f = file();
    let client = MockLspClient::new()
        .with_cold_start_window(false)
        .with_references_sequence(vec![vec![at(&f, 0)]]);
    let symbols = [sym("unused", SymbolKind::Function, &f, 0)];

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(pass.rows, vec![Uses::Count(0)]);
}

#[tokio::test(start_paused = true)]
async fn a_declaration_only_answer_while_starting_is_provisional() {
    let f = file();
    let client = MockLspClient::new()
        .with_cold_start_window(true)
        .with_references_sequence(vec![vec![at(&f, 0)]]);
    let symbols = [sym("exported", SymbolKind::Function, &f, 0)];

    let pass = count_uses(
        std::sync::Arc::new(client),
        &f,
        "typescript",
        &symbols,
        BUDGET,
    )
    .await;

    assert_eq!(pass.rows, vec![Uses::Unknown]);
    assert!(!pass.spent, "the server answered within the budget");
    let mut json = [json!({"name": "exported"})];
    let note = attach_uses(&mut json, &pass).expect("the provisional count needs a hint");
    assert_eq!(json[0].get("uses"), Some(&serde_json::Value::Null));
    assert!(note.contains("still starting"), "{note}");
}

#[tokio::test(start_paused = true)]
async fn an_empty_answer_is_unknown_never_zero() {
    let f = file();
    let client = MockLspClient::new().with_references_sequence(vec![vec![]]);
    let symbols = [sym("helper", SymbolKind::Function, &f, 0)];

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(pass.rows, vec![Uses::Unknown]);
    assert!(!pass.spent, "an empty answer is not a spent budget");
}

#[tokio::test(start_paused = true)]
async fn a_failed_request_is_unknown_and_the_pass_goes_on() {
    let f = file();
    let client = MockLspClient::new().with_references_script(vec![
        Err("server crashed".to_string()),
        Ok(vec![at(&f, 5), at(&other(), 1)]),
    ]);
    let symbols = [
        sym("first", SymbolKind::Function, &f, 0),
        sym("second", SymbolKind::Function, &f, 5),
    ];

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(pass.rows, vec![Uses::Unknown, Uses::Count(1)]);
}

#[tokio::test(start_paused = true)]
async fn a_request_in_flight_is_cut_at_the_budget() {
    let f = file();
    let client = MockLspClient::new()
        .with_references_sequence(vec![vec![at(&f, 0), at(&other(), 1)]])
        .with_references_delays(vec![Duration::from_secs(60)]);
    let symbols = [sym("slow", SymbolKind::Function, &f, 0)];

    let started = tokio::time::Instant::now();
    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(pass.rows, vec![Uses::Unknown]);
    assert!(pass.spent);
    assert!(
        started.elapsed() <= BUDGET + Duration::from_millis(50),
        "the pass waited {:?} for a request instead of cutting it at {BUDGET:?}",
        started.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn a_slow_row_does_not_block_the_rows_after_it() {
    let f = file();
    // The mock hands out its answers in the order the calls finish, not the order they start:
    // the cut row never takes one, so the two answers below belong to `b` and `c`.
    let client = MockLspClient::new()
        .with_references_sequence(vec![
            vec![at(&f, 5), at(&other(), 2), at(&other(), 3)],
            vec![at(&f, 9), at(&other(), 4)],
        ])
        .with_references_delays(vec![
            Duration::from_secs(60),
            Duration::ZERO,
            Duration::ZERO,
        ]);
    let symbols = [
        sym("slow", SymbolKind::Function, &f, 0),
        sym("b", SymbolKind::Function, &f, 5),
        sym("c", SymbolKind::Function, &f, 9),
    ];

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(
        pass.rows,
        vec![Uses::Unknown, Uses::Count(2), Uses::Count(1)]
    );
    assert!(pass.spent, "the slow row was cut at the budget");
}

#[tokio::test(start_paused = true)]
async fn only_the_in_flight_limit_is_asked_while_the_requests_hang() {
    let f = file();
    let rows = MAX_IN_FLIGHT + 4;
    let client = MockLspClient::new()
        .with_references_sequence(vec![vec![at(&f, 0), at(&other(), 1)]; rows])
        .with_references_delays(vec![Duration::from_secs(60); rows]);
    let symbols: Vec<SymbolInfo> = (0..rows)
        .map(|i| sym(&format!("s{i}"), SymbolKind::Function, &f, i as u32 * 3))
        .collect();

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert!(pass.rows.iter().all(|r| *r == Uses::Unknown));
    assert!(pass.spent);
    assert_eq!(
        client.references_calls.load(Ordering::SeqCst),
        MAX_IN_FLIGHT,
        "the rows beyond the limit must not be asked once the budget is spent"
    );
}

#[tokio::test(start_paused = true)]
async fn modules_and_impl_blocks_are_not_asked_and_carry_no_field() {
    let f = file();
    let client =
        MockLspClient::new().with_references_sequence(vec![vec![at(&f, 7), at(&other(), 1)]]);
    let symbols = [
        sym("tests", SymbolKind::Module, &f, 0),
        sym("impl Tool for Symbols", SymbolKind::Object, &f, 3),
        sym("helper", SymbolKind::Function, &f, 7),
    ];

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(
        pass.rows,
        vec![Uses::NotApplicable, Uses::NotApplicable, Uses::Count(1)]
    );
    assert_eq!(client.references_calls.load(Ordering::SeqCst), 1);
    assert!(!pass.spent);
}

// ---- the overview of one file: `Symbols::call` over a mock language server -------------------

mod overview {
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    use serde_json::{json, Value};

    use super::{at, sym};
    use crate::agent::Agent;
    use crate::lsp::mock::{MockLspClient, MockLspProvider};
    use crate::symbol_model::SymbolKind;
    use crate::tools::symbol::Symbols;
    use crate::tools::{Tool, ToolContext};

    struct Project {
        _dir: tempfile::TempDir,
        ctx: ToolContext,
        client: Arc<MockLspClient>,
    }

    /// A project whose `src/lib.rs` holds three top-level functions (`first` L1, `second` L3,
    /// `third` L5). The mock serves them as document symbols and answers `references` from `tune`.
    async fn project(
        tune: impl FnOnce(MockLspClient, &std::path::Path) -> MockLspClient,
    ) -> Project {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        let lib = root.join("src/lib.rs");
        std::fs::write(&lib, "fn first() {}\n\nfn second() {}\n\nfn third() {}\n").unwrap();
        let symbols = vec![
            {
                // `first` has one child, so a test can tell `depth` 0 from `depth` 1.
                let mut first = sym("first", SymbolKind::Function, &lib, 0);
                first.children = vec![sym("inner", SymbolKind::Variable, &lib, 0)];
                first
            },
            sym("second", SymbolKind::Function, &lib, 2),
            sym("third", SymbolKind::Function, &lib, 4),
        ];
        let client = Arc::new(tune(MockLspClient::new().with_symbols(&lib, symbols), &lib));
        let ctx = ToolContext {
            agent: Agent::new(Some(root)).await.unwrap(),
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
        Project {
            _dir: dir,
            ctx,
            client,
        }
    }

    fn uses_of(result: &Value) -> Vec<Value> {
        result["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.get("uses").cloned().unwrap_or(json!("absent")))
            .collect()
    }

    fn children_of_first(result: &Value) -> usize {
        result["symbols"][0]
            .get("children")
            .and_then(|c| c.as_array())
            .map_or(0, |c| c.len())
    }

    #[tokio::test]
    async fn a_single_file_overview_lists_top_level_symbols_only_by_default() {
        let p = project(|m, _| m).await;

        let result = Symbols
            .call(json!({ "path": "src/lib.rs" }), &p.ctx)
            .await
            .unwrap();

        assert_eq!(result["symbols"].as_array().unwrap().len(), 3);
        assert_eq!(
            children_of_first(&result),
            0,
            "the default overview of one file stops at the top level"
        );
    }

    #[tokio::test]
    async fn depth_one_asks_a_single_file_overview_for_the_children() {
        let p = project(|m, _| m).await;

        let result = Symbols
            .call(json!({ "path": "src/lib.rs", "depth": 1 }), &p.ctx)
            .await
            .unwrap();

        assert_eq!(children_of_first(&result), 1);
    }

    #[tokio::test]
    async fn each_top_level_symbol_carries_its_uses() {
        for (warming, declaration_only) in [(false, json!(0)), (true, Value::Null)] {
            let p = project(|m, lib| {
                m.with_cold_start_window(warming)
                    .with_references_sequence(vec![
                        vec![at(lib, 0), at(lib, 2), at(lib, 4)],
                        vec![at(lib, 2)],
                        vec![at(lib, 4), at(lib, 0)],
                    ])
            })
            .await;

            let result = Symbols
                .call(json!({ "path": "src/lib.rs" }), &p.ctx)
                .await
                .unwrap();

            assert_eq!(uses_of(&result), vec![json!(2), declaration_only, json!(1)]);
            assert_eq!(result.get("uses_note").is_some(), warming, "{result}");
        }
    }

    #[tokio::test]
    async fn with_uses_false_asks_the_server_nothing() {
        let p =
            project(|m, lib| m.with_references_sequence(vec![vec![at(lib, 0), at(lib, 2)]])).await;

        let result = Symbols
            .call(json!({ "path": "src/lib.rs", "with_uses": false }), &p.ctx)
            .await
            .unwrap();

        assert_eq!(
            uses_of(&result),
            vec![json!("absent"), json!("absent"), json!("absent")]
        );
        assert_eq!(p.client.references_calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_spent_budget_leaves_null_rows_and_says_why() {
        let p = project(|m, lib| {
            // The mock answers in the order calls finish: row 2 hangs and never takes one.
            m.with_references_sequence(vec![
                vec![at(lib, 0), at(lib, 2)],
                vec![at(lib, 4), at(lib, 0)],
                vec![at(lib, 2), at(lib, 0)],
            ])
            .with_references_delays(vec![
                std::time::Duration::ZERO,
                std::time::Duration::from_secs(60),
            ])
        })
        .await;

        let result = Symbols
            .call(json!({ "path": "src/lib.rs" }), &p.ctx)
            .await
            .unwrap();

        assert_eq!(uses_of(&result), vec![json!(1), json!(null), json!(1)]);
        let note = result["uses_note"].as_str().expect("a note says why");
        assert!(
            note.contains("2 of 3") && note.contains("budget"),
            "the note must give the counted share and the reason: {note}"
        );
        assert_eq!(p.client.references_calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_file_served_from_tree_sitter_carries_no_uses() {
        // No document symbols registered: the mock answers `[]` like a cold server, the overview
        // falls over to tree-sitter, and the server has resolved nothing to count against.
        let p = project(|_, _| MockLspClient::new()).await;

        let result = Symbols
            .call(json!({ "path": "src/lib.rs" }), &p.ctx)
            .await
            .unwrap();

        assert!(result["symbols"].as_array().is_some_and(|s| !s.is_empty()));
        assert!(uses_of(&result).iter().all(|u| u == &json!("absent")));
        assert_eq!(p.client.references_calls.load(Ordering::SeqCst), 0);
    }
}

// ---- the text an agent reads ------------------------------------------------------------------

#[test]
fn the_overview_text_shows_each_count_and_the_note() {
    let val = json!({
        "file": "src/lib.rs",
        "symbols": [
            { "name": "first", "kind": "Function", "start_line": 1, "end_line": 1, "uses": 12 },
            { "name": "second", "kind": "Function", "start_line": 3, "end_line": 3, "uses": 0 },
            { "name": "third", "kind": "Function", "start_line": 5, "end_line": 5, "uses": null },
            { "name": "tests", "kind": "Module", "start_line": 7, "end_line": 9 }
        ],
        "uses_note": "uses counted for 2 of 3 symbols: the 2 s budget is spent"
    });

    let text = crate::tools::symbol::display::format_overview_symbols(&val);

    assert!(text.contains("uses=12"), "{text}");
    assert!(text.contains("uses=0"), "{text}");
    assert!(
        text.contains("uses=?"),
        "a null count reads as unknown, not 0: {text}"
    );
    assert_eq!(
        text.matches("uses=").count(),
        3,
        "a module row has no count: {text}"
    );
    assert!(
        text.contains("the 2 s budget is spent"),
        "the note must reach the reader: {text}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_slow_first_row_does_not_hold_the_window_shut_for_the_rows_beyond_it() {
    let f = file();
    // One request hangs at the head. Every later request answers at once. The window must keep
    // moving past the answered rows, or the rows beyond `MAX_IN_FLIGHT` are never asked.
    let rows = MAX_IN_FLIGHT + 4;
    let mut delays = vec![Duration::ZERO; rows];
    delays[0] = Duration::from_secs(60);
    let client = MockLspClient::new()
        .with_references_sequence(vec![vec![at(&f, 0), at(&other(), 1)]; rows])
        .with_references_delays(delays);
    let symbols: Vec<SymbolInfo> = (0..rows)
        .map(|i| sym(&format!("s{i}"), SymbolKind::Function, &f, i as u32 * 3))
        .collect();

    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;

    assert_eq!(pass.rows[0], Uses::Unknown, "the head row was cut");
    assert!(
        pass.rows[1..].iter().all(|r| *r == Uses::Count(2)),
        "rows after the slow head must all be counted: {:?}",
        pass.rows
    );
}

/// A pass that leaves one row without a number, against a client whose cold-start window is `open`.
async fn note_of_a_pass_with_a_missing_number(open: bool) -> String {
    let f = file();
    let client = MockLspClient::new()
        .with_cold_start_window(open)
        .with_references_sequence(vec![vec![at(&f, 0), at(&other(), 1)]])
        .with_references_delays(vec![Duration::from_secs(60)]);
    let symbols = [sym("slow", SymbolKind::Function, &f, 0)];
    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;
    let mut rows = vec![json!({"name": "slow"})];
    attach_uses(&mut rows, &pass).expect("a row has no number, so a note says why")
}

#[tokio::test(start_paused = true)]
async fn in_the_cold_start_window_the_note_says_the_server_is_still_starting() {
    let note = note_of_a_pass_with_a_missing_number(true).await;

    assert!(
        note.contains("still starting") && note.contains("again"),
        "an agent that meets `uses=?` while the server warms up must be told to ask again: {note}"
    );
}

#[tokio::test(start_paused = true)]
async fn once_the_server_is_warm_the_note_does_not_say_it_is_starting() {
    let note = note_of_a_pass_with_a_missing_number(false).await;

    assert!(
        !note.contains("starting"),
        "a warm server is not starting: {note}"
    );
    assert!(note.contains("budget"), "the reason stays: {note}");
}

#[tokio::test(start_paused = true)]
async fn a_complete_pass_has_no_note_even_in_the_cold_start_window() {
    let f = file();
    let client = MockLspClient::new()
        .with_cold_start_window(true)
        .with_references_sequence(vec![vec![at(&f, 0), at(&other(), 1)]]);
    let symbols = [sym("fast", SymbolKind::Function, &f, 0)];
    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;
    let mut rows = vec![json!({"name": "fast"})];

    assert_eq!(attach_uses(&mut rows, &pass), None);
}

#[tokio::test(start_paused = true)]
async fn a_request_cut_at_the_budget_is_not_dropped_so_no_cancel_reaches_the_server() {
    // Dropping a request sends `$/cancelRequest`, and pyright answers every later `references`
    // request with an internal error after one. The pass must stop waiting, not stop the request.
    let f = file();
    let client = std::sync::Arc::new(
        MockLspClient::new()
            .with_references_sequence(vec![vec![at(&f, 0), at(&other(), 1)]])
            .with_references_delays(vec![Duration::from_secs(60)]),
    );
    let symbols = [sym("slow", SymbolKind::Function, &f, 0)];

    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;
    assert_eq!(pass.rows, vec![Uses::Unknown]);
    // Let the cut request run to its end in virtual time.
    tokio::time::sleep(Duration::from_secs(61)).await;

    assert_eq!(
        client.references_dropped_unfinished.load(Ordering::SeqCst),
        0,
        "the cut request was dropped before it finished, so the server would be sent a cancel"
    );
}

/// A count whose every place is in the definition file is provisional while the server starts: a
/// TypeScript server that has not loaded the other files of the project answers a file's own
/// declaration and its own calls only. On 2026-12-14 the first overview of `src/radar/boxes.ts`
/// said `uses=0` for `readOpenWork` and `uses=1` for `parseBoxJson`; the same call a few minutes
/// later said 6 and 12. The `references` tool already treats that answer as provisional
/// (`Settle::ExternalZero`); the overview must say so too, whether or not every row has a number.
///
/// Mutation that must kill this: drop the `file_local` count from `attach_uses`, and the cold
/// overview presents the numbers as final again.
/// `docs/boxes/quality/frictions/2026-12-14-symbols-overview-uses-0-for-readopenwork-src-radar-boxes-ts.md`
async fn note_of_a_complete_pass(
    open: bool,
    locations: Vec<lsp_types::Location>,
) -> Option<String> {
    let f = file();
    let client = MockLspClient::new()
        .with_cold_start_window(open)
        .with_references_sequence(vec![locations]);
    let symbols = [sym("helper", SymbolKind::Function, &f, 0)];
    let client = std::sync::Arc::new(client);
    let pass = count_uses(client.clone(), &f, "rust", &symbols, BUDGET).await;
    let mut rows = vec![json!({"name": "helper"})];
    let note = attach_uses(&mut rows, &pass);
    assert_eq!(
        rows[0]["uses"],
        json!(locations_outside_declaration(&pass)),
        "the number stays: the note qualifies it"
    );
    note
}

fn locations_outside_declaration(pass: &crate::tools::symbol::overview_uses::UsesPass) -> usize {
    match pass.rows[0] {
        Uses::Count(n) => n,
        other => panic!("a counted row was expected, got {other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_count_from_this_file_alone_is_provisional_while_the_server_starts() {
    let f = file();
    let note = note_of_a_complete_pass(true, vec![at(&f, 0), at(&f, 4)])
        .await
        .expect("every place is in the definition file and the server is starting: a note says so");

    assert!(
        note.contains("this file") && note.contains("still starting") && note.contains("again"),
        "the note names what the number covers and what to do: {note}"
    );
}

#[tokio::test(start_paused = true)]
async fn a_count_from_this_file_alone_is_final_once_the_server_is_warm() {
    let f = file();

    assert_eq!(
        note_of_a_complete_pass(false, vec![at(&f, 0), at(&f, 4)]).await,
        None
    );
}

#[tokio::test(start_paused = true)]
async fn a_use_in_another_file_makes_the_cold_count_final() {
    let f = file();

    assert_eq!(
        note_of_a_complete_pass(true, vec![at(&f, 0), at(&other(), 1)]).await,
        None
    );
}
