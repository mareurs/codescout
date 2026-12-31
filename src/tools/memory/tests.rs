use super::*;
use crate::agent::Agent;
use std::sync::Arc;
use tempfile::tempdir;

mod intent;
mod read_miss;
mod same_name;
mod worktree;

fn lsp() -> Arc<dyn crate::lsp::LspProvider> {
    crate::lsp::LspManager::new_arc()
}

/// `resolved_chunk_budget`'s wiring, not `chunk_size_for_model`'s own correctness
/// (tested in `codescout_embed`'s own `smoke::` module) — a differential over the
/// RESOLVED model, so a mutation that hardcoded a constant or read the wrong field
/// (`p.config.embeddings.model_or_default()`, the divergent copy this replaced)
/// cannot pass by coincidence. Fixed as part of Task 8,
/// docs/plans/2026-09-17-embedding-config-consolidation.md.
///
/// `#[serial_test::serial]` is load-bearing, not hygiene. The `temp_env` window below
/// UNSETS every embedding variable and restores the ambient values on exit; a bare
/// `#[test]` ran concurrently with the `tools::config::tests` ones that read those
/// variables as ground truth, and `status_reports_local_onnx_for_an_urlless_bare_model_name`
/// passed its "ambient url is set, skip" guard inside this window, then saw the url
/// restored and reported `remote-http` (measured: 20 of 30 runs with both tests selected
/// and `CODESCOUT_EMBEDDER_URL` exported). The default serial group is the one those
/// readers are already in. Locking against annotated tests is all `serial` can do — see
/// `docs/conventions/test-env-isolation.md` — which is why
/// `tests/env_mutation_isolation.rs` refuses a `temp_env` user that does not carry it.
/// docs/issues/archive/2026-09-24-bare-model-status-test-flips-to-remote-http-under-the-full-lane.md.
#[test]
#[serial_test::serial]
fn resolved_chunk_budget_reflects_the_projects_configured_model() {
    // `resolved_chunk_budget` resolves through
    // `RetrievalConfig::from_env_and_project`, so ANY ambient embedding-model
    // variable outranks both roots' project.toml, collapses the differential to a
    // single model, and leaves `assert_ne!` below comparing a value to itself — a
    // false red on every machine that configures codescout (which is every
    // MCP-spawned shell here). The names are DERIVED from
    // `embedding_env::all_names()` rather than re-typed: a hand-kept list stops
    // covering the resolver the moment a name is added, which is exactly what the
    // 2026-09-17 deprecated-alias chain did to `tests/retrieval_unit.rs`.
    //
    // Only the env layer needs neutralising, not the global config: a
    // `~/.config/codescout/config.toml` is merged UNDER each project.toml, and both
    // fixtures set `[embeddings].model` explicitly, so the overlay wins either way.
    let unset: Vec<&'static str> = crate::config::embedding_env::all_names();
    temp_env::with_vars_unset(unset, || {
        let small = tempdir().unwrap();
        std::fs::create_dir_all(small.path().join(".codescout")).unwrap();
        std::fs::write(
            small.path().join(".codescout/project.toml"),
            "[project]\nname = \"small\"\n\n[embeddings]\nmodel = \"local:AllMiniLML6V2Q\"\n",
        )
        .unwrap();

        let large = tempdir().unwrap();
        std::fs::create_dir_all(large.path().join(".codescout")).unwrap();
        std::fs::write(
            large.path().join(".codescout/project.toml"),
            "[project]\nname = \"large\"\n\n[embeddings]\nmodel = \"local:JinaEmbeddingsV2BaseCode\"\n",
        )
        .unwrap();

        let small_budget = super::resolved_chunk_budget(small.path()).unwrap();
        let large_budget = super::resolved_chunk_budget(large.path()).unwrap();

        assert_ne!(
            small_budget, large_budget,
            "two roots with different configured models must not yield the same budget"
        );
        assert_eq!(
            large_budget,
            crate::embed::chunk_size_for_model("local:JinaEmbeddingsV2BaseCode"),
            "the large root's budget must be the one its OWN configured model implies"
        );
    });
}

/// Memory writes may return either `"ok"` (no best-effort side-effect
/// failures) or `{"status":"ok", "warnings":[…]}` (one or more non-fatal
/// side effects failed — e.g. no semantic index built in the test fixture
/// so `cross_embed_memory` fails). Both count as a successful write; this
/// helper keeps tests indifferent to which shape they got.
fn assert_memory_write_ok(result: &Value) {
    if result == &json!("ok") {
        return;
    }
    assert_eq!(result["status"], json!("ok"), "unexpected result: {result}");
}

/// Constant-vector test double for `DenseEmbedder`, shared by every test that
/// needs a network-free embedder. Both sides return the same vector, which is
/// enough to exercise store/recall plumbing without asserting on similarity.
struct FixedEmbedder;
#[async_trait::async_trait]
impl crate::retrieval::embedder::DenseEmbedder for FixedEmbedder {
    async fn embed(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
        Ok(vec![1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
    }

    async fn embed_document(&self, text: &str) -> anyhow::Result<Vec<f32>> {
        self.embed(text).await
    }

    #[cfg(test)]
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// Builds a real `Agent` with no store/embedder override — `semantic_memory_store()`
/// and `memory_embedder()` resolve however the environment resolves them. Only
/// for tests that install their OWN isolation immediately afterward (before any
/// tool call can trigger resolution); everything else must use
/// `test_ctx_with_project()` below.
///
/// One override IS installed here, and deliberately not left to callers: the
/// code-chunk search behind anchor creation. It is a THIRD resolution path —
/// anchor creation embeds via the embedder seam and then searches code
/// through a client neither the store nor the embedder seam covers — so no caller
/// stubbing "its own isolation" was ever closing it. No memory test wants a real
/// one, and unlike the other two seams this override is read per call instead of
/// initialising a cache, so installing it up front constrains nothing.
async fn test_ctx_with_project_raw() -> (tempfile::TempDir, ToolContext) {
    let dir = tempdir().unwrap();
    // Create .codescout dir so MemoryStore::open works
    std::fs::create_dir_all(dir.path().join(".codescout")).unwrap();
    let agent = Agent::new(Some(dir.path().to_path_buf())).await.unwrap();
    agent.set_code_search_for_test(std::sync::Arc::new(NoCodeSearch)
        as std::sync::Arc<dyn crate::retrieval::search::CodeChunkSearch>);
    (
        dir,
        ToolContext {
            agent,
            lsp: lsp(),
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

/// Network-free `CodeChunkSearch` for anchor creation. Returns no hits, which is
/// the same state the suite already tolerated with the retrieval stack offline —
/// so installing it changes no assertion, only where the emptiness comes from.
struct NoCodeSearch;
#[async_trait::async_trait]
impl crate::retrieval::search::CodeChunkSearch for NoCodeSearch {
    async fn search_code(
        &self,
        _project_id: &str,
        _query: &str,
        _opts: crate::retrieval::search::SearchOpts,
    ) -> anyhow::Result<Vec<crate::retrieval::search::Hit>> {
        Ok(Vec::new())
    }
}

/// Regression for docs/issues/archive/2026-08-26-test-fixtures-write-into-the-live-memories-collection.md:
/// `test_ctx_with_project_raw()` resolves its store/embedder from ambient
/// config, and on a machine with a real local Qdrant + embedder configured in
/// the shell environment, that silently cross-embeds fixture memories into the
/// real `memories` collection. Every test that doesn't need to install its own
/// stub (i.e. almost all of them) should use THIS function instead, which
/// pre-installs a network-free store and embedder before any tool call can
/// trigger the ambient resolution path.
async fn test_ctx_with_project() -> (tempfile::TempDir, ToolContext) {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let (dir, ctx) = test_ctx_with_project_raw().await;
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    ctx.agent
        .set_semantic_memory_store_for_test(
            Arc::new(InMemorySemanticMemoryStore::new()) as Arc<dyn SemanticMemoryStore>
        )
        .map_err(|_| ())
        .expect("set store");
    (dir, ctx)
}

/// Regression for docs/issues/archive/2026-08-26-test-fixtures-write-into-the-live-memories-collection.md:
/// the default `test_ctx_with_project()` must resolve a store/embedder that is
/// pre-installed and deterministic, never one resolved from ambient config —
/// on a machine with a real local Qdrant + embedder configured in the shell
/// environment, the ambient path silently cross-embeds fixture memories into
/// the real `memories` collection.
#[tokio::test]
async fn test_ctx_with_project_writes_land_in_an_isolated_store() {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;

    // The default context's store resolves via `Agent::semantic_memory_store()`,
    // which lazily caches whatever it resolves. On a machine with no ambient
    // Qdrant/embedder config, that path can ALREADY succeed today via the
    // always-compiled SqliteVec fallback — round-tripping a write through it
    // would pass whether or not the isolation seam is installed, and so
    // wouldn't distinguish "resolved from ambient config" from "the test
    // double". Assert on the concrete TYPE instead: it must be the specific
    // `InMemorySemanticMemoryStore` this test never constructed itself, proving
    // `test_ctx_with_project()` pre-installed it rather than deferring to
    // whatever the environment happens to resolve.
    let (_dir, ctx) = test_ctx_with_project().await;

    let store = ctx.agent.semantic_memory_store().await.unwrap();
    assert!(
        store
            .as_any()
            .downcast_ref::<InMemorySemanticMemoryStore>()
            .is_some(),
        "the default test context must resolve the in-memory test double, not a store \
         resolved from ambient config"
    );

    let embedder = ctx.agent.memory_embedder().await.unwrap();
    assert!(
        embedder.as_any().downcast_ref::<FixedEmbedder>().is_some(),
        "the default test context must resolve the fixed test embedder, not one resolved \
         from ambient config"
    );
}

/// Regression for the second half of
/// docs/issues/archive/2026-08-29-wedged-embed-server-hangs-cargo-test-forever.md:
/// anchor creation must reach code search through `Agent::code_search`, not build
/// its own `RetrievalClient::from_env`.
///
/// Until 2026-08-30 it built its own, so a memory `write` in tests queried whatever
/// retrieval stack the developer had running even with the embedder and store seams
/// installed. Measured that day: `tools::memory::tests` took 1.16s against a live
/// local embedder and 20.65s against one that accepted connections and never
/// answered — 76 passing either way, so the coupling was invisible to the gate and
/// showed up only as an unexplained slowdown, in the counter-intuitive direction
/// (slower when the stack is DOWN).
///
/// **The mutation this must die on:** restore
/// `RetrievalClient::from_env(Some(&root))` at the `find_semantic_anchors` call
/// site. `calls` then stays 0, because the real client is used instead of the seam.
/// Asserting `> 0` rather than on any search result is deliberate — the assertion
/// is about which code path ran, and a hit-count assertion would pass for a real
/// client that happened to return nothing.
#[tokio::test]
async fn a_memory_write_reaches_code_search_through_the_seam() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct CountingCodeSearch {
        calls: Arc<AtomicUsize>,
    }
    #[async_trait::async_trait]
    impl crate::retrieval::search::CodeChunkSearch for CountingCodeSearch {
        async fn search_code(
            &self,
            _project_id: &str,
            _query: &str,
            _opts: crate::retrieval::search::SearchOpts,
        ) -> anyhow::Result<Vec<crate::retrieval::search::Hit>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(Vec::new())
        }
    }

    let (_dir, ctx) = test_ctx_with_project().await;
    let calls = Arc::new(AtomicUsize::new(0));
    // Overwrites the default `NoCodeSearch` the raw helper installed — the reason
    // this seam replaces rather than set-onces.
    ctx.agent
        .set_code_search_for_test(Arc::new(CountingCodeSearch {
            calls: calls.clone(),
        })
            as Arc<dyn crate::retrieval::search::CodeChunkSearch>);

    Memory
        .call(
            json!({ "action": "write", "topic": "seam-probe",
                    "content": "# Seam probe\n\nContent long enough to anchor." }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        calls.load(Ordering::SeqCst) > 0,
        "a memory write must reach code search through Agent::code_search; a count \
         of 0 means find_semantic_anchors built its own RetrievalClient again and \
         the suite is back to talking to the developer's live retrieval stack"
    );
}

async fn test_ctx_no_project() -> ToolContext {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let ctx = ToolContext {
        agent: Agent::new(None).await.unwrap(),
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // Network-free stubs, installed before any tool call can trigger ambient
    // resolution — see test_ctx_with_project's doc comment for why every
    // real-Agent fixture needs this, not just the two named helpers. The
    // code-search override is a THIRD, separate resolution path (see
    // test_ctx_with_project_raw's doc comment) that neither the embedder nor
    // the store seam covers.
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    ctx.agent
        .set_semantic_memory_store_for_test(
            Arc::new(InMemorySemanticMemoryStore::new()) as Arc<dyn SemanticMemoryStore>
        )
        .map_err(|_| ())
        .expect("set store");
    ctx.agent.set_code_search_for_test(
        Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
    );
    ctx
}

#[tokio::test]
async fn write_and_read_roundtrip() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let result = Memory
        .call(
            json!({
                "action": "write",
                "topic": "test-topic",
                "content": "hello memory"
            }),
            &ctx,
        )
        .await
        .unwrap();
    // `write` answers with a bare `"ok"` (the no-echo write convention), or with
    // `{"status": "ok", "warnings": [...]}` when an OPTIONAL step attached one —
    // semantic anchor creation needs a reachable embedder and warns rather than
    // failing when it is not.
    //
    // Assert on the status alone. This used to be `assert_eq!(result, "ok")`,
    // which failed on the object form, so an unreachable embedder was
    // indistinguishable from a code regression: two stale env vars pointing at a
    // dead port turned this into a red gate that read as a broken build.
    // A warning from an optional service is not a write failure; the functional
    // check is the read assertion below.
    // docs/issues/archive/2026-08-27-cargo-test-fails-from-bash-passes-via-run-command.md
    let status = result
        .as_str()
        .or_else(|| result["status"].as_str())
        .unwrap_or_else(|| {
            panic!("write returned neither a bare status string nor a `status` field: {result}")
        });
    assert_eq!(
        status, "ok",
        "write should report ok; full result: {result}"
    );

    let result = Memory
        .call(json!({ "action": "read", "topic": "test-topic" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["content"], "hello memory");
}

/// The one operator rule that can fire end-to-end, driven through the real call path.
///
/// This closes a gap that the fix for
/// `docs/issues/archive/2026-08-28-triggered-operator-rules-route-nothing-in-production.md`
/// named in its own `unverified:` field and deliberately left open: *"no test drives a
/// real `memory(action="write")` call through `call_content` and asserts the OP-3 block
/// appears."* Until this existed the chain was covered by two tests meeting at a verified
/// point — the real tool returns `Some(key)`, and `route()` delivers given a `Some`
/// selector — which is not the same claim as the composition working. Every link can pass
/// while the joint does not.
///
/// **Delivery is not effectiveness, and this test proves only the first.** OP-3 forbids writing
/// a durable fact to Claude Code's **built-in** memory (`<config-dir>/projects/.../memory/`,
/// written by the harness's own tools). Its selector is `memory.write` — *codescout's* `memory`
/// tool. Those are different mechanisms, so the trigger fires precisely when the agent is
/// already doing the right thing, and cannot fire on the violation: an agent that reaches for
/// the built-in store produces no call for `route()` to see, at all, ever.
///
/// So a green here means the routing chain works end to end. It does **not** mean OP-3 is
/// effective, and it does **not** make the rule's resident copy in `~/.claude*/CLAUDE.md`
/// redundant — that copy is the only one reaching an agent *before* it chooses a store.
/// Removing it on the strength of this test would delete the preventive copy and keep the
/// congratulatory one. Spelled out here because this is the site where that inference is most
/// tempting: the test is named for OP-3 and it passes.
///
/// OP-3 shares its real blocker with OP-2, and they are one problem rather than two: in both
/// cases the event that should trigger the rule never enters this process. OP-2 serves
/// `Agent`/`Task`, harness tools that are not `crate::tools::Tool` implementors here; OP-3's
/// violation is a native write to a path codescout is never called about. Neither is reachable
/// by any amount of `selector_key` work, and both want a companion-plugin hook.
///
/// **It must be `call_content`, not `call`.** `call` returns the tool's own JSON and never
/// consults the router at all: `call_content` projects the selector and runs the engine
/// coordinator, and `emit_operator_rules` (`src/engines/emitters.rs`) declines on
/// `if ctx.selector.is_none()`, then stamps the once-per-session ledger and renders the
/// blocks. A test against `call` would be green in a world where routing is entirely dead,
/// which is the world that shipped for three days.
///
/// The write has to genuinely succeed. `call_content` propagates the tool's error with
/// `?` before it reaches the routing block, so a failing write produces no operator
/// content and this test would fail for a reason unrelated to routing — hence
/// `test_ctx_with_project`, not a bare context.
///
/// **Mutation that must kill this:** make `Tool::selector_key`'s default return `None`
/// again (`src/tools/core/types.rs`). `Memory` no longer overrides it — as of 2026-09-01
/// the inverted default *is* the mechanism — so that one edit removes the key, and
/// `Shape::matches` reads `None` as "cannot match". `every_registered_tool_supplies_a_selector_key`
/// (`src/server.rs`) fires on the same mutation across all 21 registered tools; this test
/// is the one that proves the delivery those keys exist for.
#[tokio::test]
async fn a_real_memory_write_call_delivers_op_3() {
    let (_dir, ctx) = test_ctx_with_project().await;

    let out = Memory
        .call_content(
            serde_json::json!({
                "action": "write",
                "topic": "op3-routing-probe",
                "content": "A real write, so `call_content` reaches the router instead of \
                            short-circuiting on the error path.",
            }),
            &ctx,
        )
        .await
        .expect("the write must succeed — call_content's `?` would skip the router");

    let text = out
        .iter()
        .filter_map(|c| c.as_text().map(|t| t.text.clone()))
        .collect::<Vec<_>>()
        .join("\n");

    assert!(
        text.contains("operator-rule OP-3"),
        "a real memory(action=\"write\") must deliver OP-3 through call_content — this is \
         the composition the two unit tests could not establish. Got: {text}"
    );
    // The marker alone is not the rule: a mutation that emitted the comment with an
    // empty or wrong body would otherwise ship green. Same reasoning as
    // `a_triggered_operator_rule_is_delivered_once_per_session`, which asserts against
    // the stub rather than the real tool.
    assert!(
        text.contains("codescout memory or a tracker"),
        "the OP-3 block arrived without its body — marker present, rule text absent: {text}"
    );
}

#[tokio::test]
async fn read_missing_returns_null() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let err = Memory
        .call(json!({ "action": "read", "topic": "nonexistent" }), &ctx)
        .await;
    assert!(err.is_err());
    let msg = err.unwrap_err().to_string();
    assert!(msg.contains("nonexistent"), "got: {msg}");
}

#[tokio::test]
async fn list_after_writes() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({ "action": "write", "topic": "b-topic", "content": "b" }),
            &ctx,
        )
        .await
        .unwrap();
    Memory
        .call(
            json!({ "action": "write", "topic": "a-topic", "content": "a" }),
            &ctx,
        )
        .await
        .unwrap();

    let result = Memory
        .call(json!({ "action": "list" }), &ctx)
        .await
        .unwrap();
    let topics: Vec<&str> = result["topics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(topics, vec!["a-topic", "b-topic"]);
}
/// D1 of the hint-family sweep, REACH and REMEDY. `Memory::json_path_hint` returned the constant
/// `$.field` whenever the payload had no `content` string, bypassing the default's array
/// detection. A `memory(recall)` of 48 results (11,517 B, keys `results`, `count`, `has_more`)
/// advertised `$.field`, and following it failed with `path segment 'field' not found`.
///
/// This goes through the real `call_content` and then FOLLOWS the hint with a real `read_file`
/// on the same buffer — the check an agent performs. Asserting the hint's text would pass
/// whatever the route does. `list` is the overflowing action because it needs no embedder;
/// it carries the same shape (an array under a named key beside small scalars).
#[tokio::test]
async fn an_overflowing_memory_list_hints_a_path_that_returns_the_topics() {
    use crate::tools::hint_probe::{envelope_of, follow_hint};
    let (_dir, ctx) = test_ctx_with_project().await;
    for i in 0..260 {
        Memory
            .call(
                json!({
                    "action": "write",
                    "topic": format!("overflow-probe-topic-with-a-long-name-{i:04}"),
                    "content": "x",
                }),
                &ctx,
            )
            .await
            .unwrap();
    }

    let content = Memory
        .call_content(json!({ "action": "list" }), &ctx)
        .await
        .unwrap();
    let envelope = envelope_of(&content);
    assert!(
        envelope["output_id"]
            .as_str()
            .unwrap_or("")
            .starts_with("@tool_"),
        "the list must overflow, or this test checks nothing: {envelope}"
    );

    let (jp, followed) = follow_hint(&envelope, &ctx).await;
    let value =
        followed.unwrap_or_else(|e| panic!("following the hinted route {jp:?} failed: {e}"));
    // The projected array is itself over the inline budget, so it comes back as the first
    // page of the value, on the SAME `@tool_*` handle (one line per topic between the
    // brackets). Read its first and last lines through that handle and `json_path`: the
    // route must deliver the topics, not merely not error.
    assert_eq!(
        value["value_type"], "array",
        "{jp:?} must project an array: {value}"
    );
    assert!(
        value.get("file_id").is_none(),
        "a read of a buffer mints no handle: {value}"
    );
    let handle = envelope["output_id"].as_str().unwrap();
    assert!(
        value["next"]
            .as_str()
            .is_some_and(|n| n.contains(handle) && n.contains("json_path=")),
        "an oversized extraction must page on its own handle: {value}"
    );
    let line = |n: u64| {
        let ctx = &ctx;
        let jp = jp.clone();
        async move {
            crate::tools::read_file::ReadFile
                .call(
                    json!({ "path": handle, "json_path": jp, "start_line": n, "end_line": n }),
                    ctx,
                )
                .await
                .unwrap_or_else(|e| panic!("reading line {n} of {handle} {jp} failed: {e}"))
                .to_string()
        }
    };
    assert!(
        line(2)
            .await
            .contains("overflow-probe-topic-with-a-long-name-0000"),
        "the first line of the projected array must be the first topic"
    );
    assert!(
        line(261)
            .await
            .contains("overflow-probe-topic-with-a-long-name-0259"),
        "the last line of the projected array must be the last topic"
    );
}

/// The hint's decision, tested by FOLLOWING it for each payload shape memory can overflow with.
/// A `content` string hints itself and its route returns that text; an array under a named key
/// hints the array and its route returns the rows. (A payload with neither gets the shared
/// default's placeholder, pinned on purpose in `core/types.rs`; it is a placeholder and
/// following it is expected to fail, so it has no row here.) This replaces a test that compared
/// the hint to a string: the strings it compared are what a following test now exercises.
#[tokio::test]
async fn memory_hints_lead_to_the_data_for_each_payload_shape() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let text = "memory text ".repeat(50);
    let content = json!({ "content": text, "topic": "t" });
    let rows = json!({
        "results": [{ "topic": "row-a" }, { "topic": "row-b" }, { "topic": "row-c" }],
        "count": 3,
        "has_more": false,
    });

    let jp = Memory.json_path_hint(&content);
    let got = crate::tools::hint_probe::follow_path_on(&content, &jp, &ctx)
        .await
        .unwrap_or_else(|e| panic!("content route {jp:?} failed: {e}"));
    assert_eq!(got["value_type"], "string", "{jp:?}: {got}");
    assert!(
        got.to_string().contains("memory text"),
        "{jp:?} must return the text: {got}"
    );

    let jp = Memory.json_path_hint(&rows);
    let got = crate::tools::hint_probe::follow_path_on(&rows, &jp, &ctx)
        .await
        .unwrap_or_else(|e| panic!("array route {jp:?} failed: {e}"));
    assert_eq!(got["value_type"], "array", "{jp:?}: {got}");
    let rendered = got.to_string();
    assert!(
        rendered.contains("row-a") && rendered.contains("row-c"),
        "{jp:?} must return the rows, first to last: {rendered}"
    );
}
/// An EMPTY array is still the answer. `{"results": [], ...}` is a real payload (a recall that
/// matched nothing, beside a note long enough to overflow), and the route `$.results[*]` is valid
/// on it: it projects to `[]`. A default that skipped empty arrays when choosing the largest
/// would fall to the `$.field` placeholder instead, and following THAT fails with
/// `path segment 'field' not found`. Asserted by following the hint on a real buffer, so it fails
/// on the behaviour and not on a spelling.
#[tokio::test]
async fn a_hint_naming_an_empty_array_is_a_route_that_works() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let payload = json!({ "results": [], "count": 0, "has_more": false });
    let jp = Memory.json_path_hint(&payload);
    let id = ctx.output_buffer.store_tool("memory", payload.to_string());

    let value = crate::tools::read_file::ReadFile
        .call(json!({ "path": id, "json_path": jp }), &ctx)
        .await
        .unwrap_or_else(|e| {
            panic!("following the hinted route {jp:?} on an empty array failed: {e}")
        });
    assert_eq!(
        value["value_type"], "array",
        "the route {jp:?} must project the (empty) array: {value}"
    );
}

#[tokio::test]
async fn delete_removes_entry() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({ "action": "write", "topic": "to-delete", "content": "bye" }),
            &ctx,
        )
        .await
        .unwrap();
    Memory
        .call(json!({ "action": "delete", "topic": "to-delete" }), &ctx)
        .await
        .unwrap();

    let err = Memory
        .call(json!({ "action": "read", "topic": "to-delete" }), &ctx)
        .await;
    assert!(err.is_err());
}

#[tokio::test]
async fn memory_delete_removes_anchor_sidecar() {
    use crate::memory::anchors::anchor_path_for_topic;

    let (dir, ctx) = test_ctx_with_project().await;

    // Write a memory; this also creates the path-anchor sidecar
    // (see write_creates_anchor_sidecar).
    Memory
        .call(
            json!({
                "action": "write",
                "topic": "anchor-leak-fixture",
                "content": "anchors should not leak on delete"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let memories_dir = dir.path().join(".codescout/memories");
    let sidecar = anchor_path_for_topic(&memories_dir, "anchor-leak-fixture");

    // Sidecar may or may not exist depending on whether path-anchor
    // computation found matching files in the empty fixture project.
    // Pre-create one so the test is deterministic.
    std::fs::create_dir_all(&memories_dir).unwrap();
    std::fs::write(&sidecar, "anchors = []\n").unwrap();
    assert!(sidecar.exists(), "fixture sidecar must exist pre-delete");

    Memory
        .call(
            json!({
                "action": "delete",
                "topic": "anchor-leak-fixture"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        !sidecar.exists(),
        "anchor sidecar should be removed when its memory is deleted"
    );
}

#[tokio::test]
async fn memory_forget_delegates_to_store() {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use crate::retrieval::memory_payload::{point_id_for, SemanticMemory};
    use std::sync::Arc;

    let (_dir, ctx) = test_ctx_with_project_raw().await;

    // Swap in the in-memory stub before any tool call — once Agent caches a
    // store via semantic_memory_store(), set_semantic_memory_store_for_test
    // would fail with SetError.
    let stub: Arc<InMemorySemanticMemoryStore> = Arc::new(InMemorySemanticMemoryStore::new());
    ctx.agent
        .set_semantic_memory_store_for_test(stub.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .expect("set stub");

    // Resolve the active project_id (matches what the tool will look up).
    let project_id = ctx
        .agent
        .with_project(|p| Ok(p.config.project.name.clone()))
        .await
        .unwrap();

    // Pre-seed a memory with a known id.
    let id = point_id_for(&project_id, "unstructured", "to-forget");
    let mem = SemanticMemory {
        project_id: project_id.clone(),
        bucket: "unstructured".into(),
        title: "to-forget".into(),
        content: "doomed".into(),
        anchors: vec![],
        created_at: "2026-05-13T00:00:00Z".into(),
        updated_at: "2026-05-13T00:00:00Z".into(),
    };
    stub.upsert(&mem, &[0.0_f32; 8]).await.unwrap();
    assert_eq!(
        stub.list(&project_id, MemoryFilter::default())
            .await
            .unwrap()
            .len(),
        1,
        "fixture must seed exactly one memory"
    );

    // Forget via the unified tool — exercises the
    // set_semantic_memory_store_for_test seam end-to-end.
    Memory
        .call(json!({ "action": "forget", "id": id.to_string() }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        stub.list(&project_id, MemoryFilter::default())
            .await
            .unwrap()
            .len(),
        0,
        "forget must remove the memory from the stub"
    );

    // Idempotency: a second forget on the same id must not error.
    Memory
        .call(json!({ "action": "forget", "id": id.to_string() }), &ctx)
        .await
        .unwrap();
}

#[tokio::test]
async fn memory_remember_then_recall_e2e_via_test_seams() {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let (_dir, ctx) = test_ctx_with_project_raw().await;

    // Stub the dense embedder so memory ops don't need a live retrieval
    // stack. A constant vector makes every recall match every memory at
    // cosine 1.0, which is enough to exercise the round-trip without
    // requiring real semantic similarity.
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");

    // Stub the semantic memory store too — same seam pattern as 4g.
    let stub: Arc<InMemorySemanticMemoryStore> = Arc::new(InMemorySemanticMemoryStore::new());
    ctx.agent
        .set_semantic_memory_store_for_test(stub.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .expect("set store");

    // remember — exercises the full tool path: project_id resolution,
    // dense embedding via the seam, point_id derivation, upsert.
    Memory
        .call(
            json!({
                "action": "remember",
                "content": "shipped fix for migration default path",
                "title": "step-7-cli-fix",
                "bucket": "unstructured",
            }),
            &ctx,
        )
        .await
        .unwrap();

    // recall — same path in reverse: embed query, dense KNN, payload decode.
    let result = Memory
        .call(
            json!({
                "action": "recall",
                "query": "migration default path",
                "limit": 3,
            }),
            &ctx,
        )
        .await
        .unwrap();

    let hits = result["results"]
        .as_array()
        .unwrap_or_else(|| panic!("expected `results` array, got: {result}"));
    assert_eq!(hits.len(), 1, "expected exactly one hit; got: {result}");
    assert_eq!(hits[0]["title"], "step-7-cli-fix");
    assert_eq!(hits[0]["bucket"], "unstructured");
    assert!(hits[0]["content"]
        .as_str()
        .unwrap()
        .contains("migration default path"));
}
/// Regression for the workspace-pin gap: cross-embedding a memory under a
/// `workspace=` pin must store it under the PINNED project_id, not the
/// session-default project. Previously `cross_embed_memory` resolved the
/// project via `active_project()` (the session default), silently landing
/// the semantic memory in the wrong project.
#[tokio::test]
async fn cross_embed_memory_stores_under_pinned_project_not_session_default() {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    // Session-default project (from Agent::new in the helper).
    let (_default_dir, mut ctx) = test_ctx_with_project_raw().await;

    // A second, DISTINCT project we will pin via workspace_override.
    let pinned_dir = tempdir().unwrap();
    std::fs::create_dir_all(pinned_dir.path().join(".codescout")).unwrap();
    std::fs::write(
        pinned_dir.path().join(".codescout").join("project.toml"),
        "[project]\nname = \"pinned-proj\"\n",
    )
    .unwrap();
    // Make the pinned workspace resident so the pin can resolve it.
    ctx.agent
        .ensure_resident(pinned_dir.path().to_path_buf())
        .await
        .unwrap();

    // Network-free stubs: constant embedder + in-memory store.
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    let stub: Arc<InMemorySemanticMemoryStore> = Arc::new(InMemorySemanticMemoryStore::new());
    ctx.agent
        .set_semantic_memory_store_for_test(stub.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .expect("set store");

    let default_id = ctx
        .agent
        .with_project(|p| Ok(p.config.project.name.clone()))
        .await
        .unwrap();
    assert_ne!(default_id, "pinned-proj", "test setup: names must differ");

    // Cross-embed a memory UNDER THE PIN.
    ctx.workspace_override = Some(pinned_dir.path().to_path_buf());
    super::cross_embed_memory(
        &ctx,
        &json!({}),
        "pinned-note",
        "belongs to the pinned project",
        &std::collections::HashSet::new(),
    )
    .await
    .unwrap();

    // It must land under the pinned project_id, not the session default.
    assert_eq!(
        stub.list("pinned-proj", MemoryFilter::default())
            .await
            .unwrap()
            .len(),
        1,
        "cross-embed must store under the pinned project_id"
    );
    assert_eq!(
        stub.list(&default_id, MemoryFilter::default())
            .await
            .unwrap()
            .len(),
        0,
        "cross-embed must NOT store under the session-default project_id"
    );
}
/// An UNPINNED cross-embed resolves the session default once and hands that one root to
/// every consumer. It used to pass `None` to the embedder and the store, so each
/// re-resolved "the current default" on its own and a concurrent `activate` between the
/// two could split a row from its database.
/// docs/issues/archive/2026-10-24-a-memory-call-resolves-its-root-three-times-so-a-concurrent-activate-can-split-the-row-from-its-database.md
#[tokio::test]
async fn an_unpinned_cross_embed_pins_every_resolution_to_one_default_root() {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let (_dir, ctx) = test_ctx_with_project_raw().await;
    assert!(ctx.workspace_override.is_none(), "test setup: unpinned");
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    ctx.agent
        .set_semantic_memory_store_for_test(
            Arc::new(InMemorySemanticMemoryStore::new()) as Arc<dyn SemanticMemoryStore>
        )
        .map_err(|_| ())
        .expect("set store");
    let default_root = ctx
        .agent
        .default_workspace_root()
        .await
        .expect("an activated default workspace");

    super::cross_embed_memory(
        &ctx,
        &json!({}),
        "note",
        "some content",
        &std::collections::HashSet::new(),
    )
    .await
    .unwrap();

    let seen = ctx.agent.memory_pin_log.lock().unwrap().clone();
    assert_eq!(
        seen,
        vec![Some(default_root.clone()), Some(default_root)],
        "the embedder and the store must each receive the one root resolved at the top of the call"
    );
}

fn guidance_text_of(e: &anyhow::Error) -> String {
    let r = e
        .downcast_ref::<RecoverableError>()
        .expect("must stay a RecoverableError so sibling calls survive");
    format!("{:?}", r.guidance)
}

#[test]
fn a_lite_stack_memory_call_is_not_sent_to_the_qdrant_script() {
    let e = embedder_unavailable(
        anyhow::anyhow!("connection refused"),
        crate::retrieval::code_store::VectorBackend::SqliteVec,
    );
    let g = guidance_text_of(&e);
    assert!(
        g.contains("CODESCOUT_EMBEDDER_URL"),
        "the lite stack's fix is its embedding endpoint: {g}"
    );
    assert!(
        !g.contains("retrieval-stack.sh"),
        "the lite stack has no script to start: {g}"
    );
}

#[test]
fn a_qdrant_memory_call_is_told_to_start_the_stack() {
    let e = embedder_unavailable(
        anyhow::anyhow!("connection refused"),
        crate::retrieval::code_store::VectorBackend::Qdrant,
    );
    let g = guidance_text_of(&e);
    assert!(g.contains("retrieval-stack.sh up"), "hint: {g}");
}

#[test]
fn the_embedder_cause_stays_in_the_message() {
    let e = embedder_unavailable(
        anyhow::anyhow!("connection refused"),
        crate::retrieval::code_store::VectorBackend::SqliteVec,
    );
    assert!(
        e.to_string()
            .starts_with("embedder unavailable: connection refused"),
        "the cause must lead the message: {e}"
    );
}

/// What the helper tests cannot see: the two real call sites. A `memory` call whose embedder
/// cannot be built must refuse with the fix of the backend this process resolves, so a call
/// site that hard-codes one backend's text fails here on the other backend's builds.
///
/// Uses the RAW context: the default one pre-installs a working embedder, which wins over the
/// build error. Nothing here reaches ambient resolution or the store — the call refuses first.
async fn refusal_of_a_memory_call_with_an_unbuildable_embedder(
    input: serde_json::Value,
) -> anyhow::Error {
    let (_dir, ctx) = test_ctx_with_project_raw().await;
    ctx.agent
        .set_memory_embedder_build_error_for_test("connection refused");
    Memory
        .call(input, &ctx)
        .await
        .expect_err("an embedder that cannot be built must refuse the call")
}

fn assert_names_the_resolved_backends_fix(e: &anyhow::Error) {
    let backend = crate::retrieval::code_store::VectorBackend::resolve();
    let g = guidance_text_of(e);
    assert!(
        g.contains(backend.offline_hint()),
        "the hint must be the resolved backend's own ({backend:?}): {g}"
    );
    assert!(
        e.to_string()
            .starts_with("embedder unavailable: connection refused"),
        "the embedder's own cause must lead the message: {e}"
    );
}

#[tokio::test]
async fn remember_with_an_unbuildable_embedder_names_the_resolved_backends_fix() {
    let e = refusal_of_a_memory_call_with_an_unbuildable_embedder(json!({
        "action": "remember",
        "content": "a note",
        "title": "t",
        "bucket": "unstructured",
    }))
    .await;
    assert_names_the_resolved_backends_fix(&e);
}

#[tokio::test]
async fn recall_with_an_unbuildable_embedder_names_the_resolved_backends_fix() {
    let e = refusal_of_a_memory_call_with_an_unbuildable_embedder(json!({
        "action": "recall",
        "query": "a note",
    }))
    .await;
    assert_names_the_resolved_backends_fix(&e);
}

/// A markdown `write` embeds the content once and upserts the point once, anchors included.
/// `cross_embed_memory` and the old `create_semantic_anchors` each used to embed the same content and
/// each upsert it, one after the other (two embeds and two upserts per write).
/// docs/issues/2026-10-30-memory-write-embeds-and-upserts-the-same-content-twice.md
mod single_embed_and_upsert {
    use super::*;
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    struct CountingEmbedder(Arc<AtomicUsize>);
    #[async_trait::async_trait]
    impl DenseEmbedder for CountingEmbedder {
        async fn embed(&self, text: &str) -> anyhow::Result<Vec<f32>> {
            self.embed_document(text).await
        }
        async fn embed_document(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(vec![1.0_f32, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0])
        }
        #[cfg(test)]
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// Records the anchors of every upsert, then delegates.
    struct RecordingStore {
        inner: InMemorySemanticMemoryStore,
        upserted_anchors: Arc<Mutex<Vec<Vec<String>>>>,
    }
    #[async_trait::async_trait]
    impl SemanticMemoryStore for RecordingStore {
        async fn upsert(
            &self,
            m: &crate::retrieval::memory_payload::SemanticMemory,
            dense: &[f32],
        ) -> anyhow::Result<()> {
            self.upserted_anchors
                .lock()
                .unwrap()
                .push(m.anchors.iter().map(|a| a.path.clone()).collect());
            self.inner.upsert(m, dense).await
        }
        async fn search(
            &self,
            project_id: &str,
            query: &[f32],
            top_n: usize,
            bucket: Option<&str>,
        ) -> anyhow::Result<Vec<crate::retrieval::memory::MemoryHit>> {
            self.inner.search(project_id, query, top_n, bucket).await
        }
        async fn delete(&self, project_id: &str, id: uuid::Uuid) -> anyhow::Result<()> {
            self.inner.delete(project_id, id).await
        }
        async fn list(
            &self,
            project_id: &str,
            filter: MemoryFilter,
        ) -> anyhow::Result<Vec<crate::retrieval::memory::MemoryHit>> {
            self.inner.list(project_id, filter).await
        }
        #[cfg(test)]
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    struct Search(anyhow::Result<Vec<crate::retrieval::search::Hit>>);
    #[async_trait::async_trait]
    impl crate::retrieval::search::CodeChunkSearch for Search {
        async fn search_code(
            &self,
            _project_id: &str,
            _query: &str,
            _opts: crate::retrieval::search::SearchOpts,
        ) -> anyhow::Result<Vec<crate::retrieval::search::Hit>> {
            match &self.0 {
                Ok(h) => Ok(h.clone()),
                Err(e) => Err(anyhow::anyhow!("{e}")),
            }
        }
    }

    async fn ctx_with(
        search: anyhow::Result<Vec<crate::retrieval::search::Hit>>,
    ) -> (
        tempfile::TempDir,
        ToolContext,
        Arc<AtomicUsize>,
        Arc<Mutex<Vec<Vec<String>>>>,
    ) {
        let embeds = Arc::new(AtomicUsize::new(0));
        let (dir, ctx, upserts) = ctx_with_embedder(
            search,
            Arc::new(CountingEmbedder(embeds.clone())) as Arc<dyn DenseEmbedder>,
        )
        .await;
        (dir, ctx, embeds, upserts)
    }

    /// `ctx_with`, for a test that supplies its own embedder. The embedder slot is a
    /// `OnceCell`, so a test cannot swap it after `ctx_with` has installed one.
    async fn ctx_with_embedder(
        search: anyhow::Result<Vec<crate::retrieval::search::Hit>>,
        embedder: Arc<dyn DenseEmbedder>,
    ) -> (tempfile::TempDir, ToolContext, Arc<Mutex<Vec<Vec<String>>>>) {
        let (dir, ctx) = test_ctx_with_project_raw().await;
        let upserts = Arc::new(Mutex::new(Vec::new()));
        ctx.agent
            .set_memory_embedder_for_test(embedder)
            .map_err(|_| ())
            .expect("set embedder");
        ctx.agent
            .set_semantic_memory_store_for_test(Arc::new(RecordingStore {
                inner: InMemorySemanticMemoryStore::new(),
                upserted_anchors: upserts.clone(),
            }) as Arc<dyn SemanticMemoryStore>)
            .map_err(|_| ())
            .expect("set store");
        ctx.agent.set_code_search_for_test(
            Arc::new(Search(search)) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
        );
        (dir, ctx, upserts)
    }

    fn hit(path: &str) -> crate::retrieval::search::Hit {
        crate::retrieval::search::Hit {
            chunk_id: "c".into(),
            file_path: path.into(),
            start_line: 1,
            end_line: 2,
            content: String::new(),
            score: 1.0,
            rerank_score: Some(1.0),
        }
    }
    /// An embedder that is down: counts the attempts and fails every one.
    struct FailingEmbedder(Arc<AtomicUsize>);
    #[async_trait::async_trait]
    impl DenseEmbedder for FailingEmbedder {
        async fn embed(&self, text: &str) -> anyhow::Result<Vec<f32>> {
            self.embed_document(text).await
        }
        async fn embed_document(&self, _text: &str) -> anyhow::Result<Vec<f32>> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Err(anyhow::anyhow!("embedder is down"))
        }
        #[cfg(test)]
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    #[tokio::test]
    async fn a_write_embeds_once_and_upserts_once_with_its_anchors() {
        let (_dir, ctx, embeds, upserts) = ctx_with(Ok(vec![hit("src/lib.rs")])).await;
        let r = Memory
            .call(
                json!({"action": "write", "topic": "once", "content": "# Once\n\nbody"}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r, json!("ok"), "no side effect may warn: {r}");
        assert_eq!(embeds.load(Ordering::SeqCst), 1, "one embed per write");
        assert_eq!(
            *upserts.lock().unwrap(),
            vec![vec!["src/lib.rs".to_string()]],
            "one upsert, and it already carries the anchors"
        );
    }

    #[tokio::test]
    async fn a_failed_anchor_search_still_files_the_memory_once_without_anchors() {
        let (_dir, ctx, embeds, upserts) = ctx_with(Err(anyhow::anyhow!("search is down"))).await;
        let r = Memory
            .call(
                json!({"action": "write", "topic": "once", "content": "# Once\n\nbody"}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(r["status"], json!("ok"), "{r}");
        assert!(
            r["warnings"][0]
                .as_str()
                .unwrap()
                .contains("semantic anchor creation failed"),
            "the failed search must still be reported: {r}"
        );
        assert_eq!(embeds.load(Ordering::SeqCst), 1);
        assert_eq!(*upserts.lock().unwrap(), vec![Vec::<String>::new()]);
    }
    /// The other failure of the one embed+upsert: with the embedder down nothing can be
    /// stored, so the write must upsert nothing and report the failure exactly once —
    /// not once per former embed call, and not as a silent success.
    #[tokio::test]
    async fn a_failed_embed_stores_nothing_and_warns_once() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let (_dir, ctx, upserts) = ctx_with_embedder(
            Ok(vec![hit("src/lib.rs")]),
            Arc::new(FailingEmbedder(attempts.clone())) as Arc<dyn DenseEmbedder>,
        )
        .await;
        let r = Memory
            .call(
                json!({"action": "write", "topic": "embed-down", "content": "# Down\n\nbody"}),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            r["status"],
            json!("ok"),
            "the file write itself succeeds: {r}"
        );
        let warnings = r["warnings"].as_array().expect("a warnings array");
        assert_eq!(
            warnings
                .iter()
                .filter(|w| w.as_str().unwrap_or("").contains("cross-embed failed"))
                .count(),
            1,
            "the failed embed must be reported exactly once: {r}"
        );
        assert!(
            upserts.lock().unwrap().is_empty(),
            "nothing can be stored without an embedding"
        );
        assert_eq!(
            attempts.load(Ordering::SeqCst),
            1,
            "one embed attempt per write, with no retry"
        );
    }
    /// A code-search seam that records the length (in chars) and text of every query it is
    /// asked, and answers with no hits.
    struct QuerySpy(Arc<Mutex<Vec<String>>>);
    #[async_trait::async_trait]
    impl crate::retrieval::search::CodeChunkSearch for QuerySpy {
        async fn search_code(
            &self,
            _project_id: &str,
            query: &str,
            _opts: crate::retrieval::search::SearchOpts,
        ) -> anyhow::Result<Vec<crate::retrieval::search::Hit>> {
            self.0.lock().unwrap().push(query.to_string());
            Ok(Vec::new())
        }
    }

    /// Installs a [`QuerySpy`] over the stub `ctx_with` put in place; the seam is read per call,
    /// so overwriting it is allowed (see `a_memory_write_reaches_code_search_through_the_seam`).
    fn spy_on_queries(ctx: &ToolContext) -> Arc<Mutex<Vec<String>>> {
        let queries = Arc::new(Mutex::new(Vec::new()));
        ctx.agent
            .set_code_search_for_test(Arc::new(QuerySpy(queries.clone()))
                as Arc<dyn crate::retrieval::search::CodeChunkSearch>);
        queries
    }

    /// The anchor query is embedded by the retrieval stack on its own side, and an embedder
    /// refuses an input past its context ("input is too large", HTTP 500). The memory's own
    /// vector is built from budget-sized segments for exactly that reason, so the anchor query
    /// must be bounded by the same budget: a long memory used to send its WHOLE content, fail
    /// the search, and be filed without anchors behind a warning.
    /// docs/issues/archive/2026-11-06-long-memory-semantic-anchor-input-too-large.md
    ///
    /// `serial`: the budget is read from the env-resolved model, twice (here and in the write),
    /// and `resolved_chunk_budget_reflects_the_projects_configured_model` unsets those variables
    /// in a window; a bare `#[tokio::test]` could see two different budgets across that window.
    #[tokio::test]
    #[serial_test::serial]
    async fn a_long_memory_anchors_through_a_query_bounded_by_the_chunk_budget() {
        let (dir, ctx, _embeds, upserts) = ctx_with(Ok(Vec::new())).await;
        let queries = spy_on_queries(&ctx);
        let budget = super::super::resolved_chunk_budget(dir.path()).unwrap();
        let line = "alpha beta gamma delta epsilon\n";
        let content = format!("# Long\n\n{}", line.repeat(budget * 4 / line.len() + 1));
        assert!(
            content.chars().count() > budget * 3,
            "the fixture must be several times the budget"
        );

        let r = Memory
            .call(
                json!({"action": "write", "topic": "long", "content": content}),
                &ctx,
            )
            .await
            .unwrap();

        assert_eq!(
            r,
            json!("ok"),
            "a long memory must write without a warning: {r}"
        );
        let queries = queries.lock().unwrap();
        assert!(!queries.is_empty(), "the anchor search must have run");
        for q in queries.iter() {
            assert!(
                q.chars().count() <= budget,
                "the anchor query must fit the chunk budget ({budget} chars), got {} chars",
                q.chars().count()
            );
            assert!(!q.trim().is_empty(), "the bounded query must carry content");
            assert!(
                content.starts_with(q.as_str()),
                "the bounded query is the head of the memory"
            );
            // A lower bound too: a query of only the first line or heading would satisfy every
            // check above while anchoring from almost nothing.
            assert!(
                q.chars().count() > budget / 2,
                "the anchor query must use most of the budget ({budget} chars), got {} chars",
                q.chars().count()
            );
        }
        assert_eq!(upserts.lock().unwrap().len(), 1, "still one upsert");
    }
    /// A short heading followed by ONE line longer than the budget: `segment_for_budget` flushes the
    /// heading as a segment of its own before it cuts the long line, so taking its first segment gave
    /// a query of the heading alone ("# Title\n\n") and anchors from the title only, behind an `ok`
    /// with no warning. The query is a budget-bounded PREFIX of the memory instead.
    /// `serial` for the reason `a_long_memory_anchors_through_a_query_bounded_by_the_chunk_budget` gives.
    #[tokio::test]
    #[serial_test::serial]
    async fn a_heading_before_one_over_budget_line_still_anchors_from_the_body() {
        let (dir, ctx, _embeds, _upserts) = ctx_with(Ok(Vec::new())).await;
        let queries = spy_on_queries(&ctx);
        let budget = super::super::resolved_chunk_budget(dir.path()).unwrap();
        let content = format!("# Title\n\n{}", "word ".repeat(budget * 3 / 5 + 1));
        assert!(
            content.lines().nth(2).unwrap().chars().count() > budget,
            "the fixture's body line must exceed the budget on its own"
        );

        let r = Memory
            .call(
                json!({"action": "write", "topic": "heading-long-line", "content": content}),
                &ctx,
            )
            .await
            .unwrap();

        assert_eq!(r, json!("ok"), "{r}");
        let queries = queries.lock().unwrap();
        assert!(!queries.is_empty(), "the anchor search must have run");
        for q in queries.iter() {
            assert!(
                q.chars().count() <= budget,
                "the anchor query must fit the chunk budget ({budget} chars), got {} chars",
                q.chars().count()
            );
            assert!(
                q.contains("word"),
                "the anchor query must carry body text, not the heading alone: {q:?}"
            );
            assert!(
                q.chars().count() > budget / 2,
                "the anchor query must use most of the budget ({budget} chars), got {} chars",
                q.chars().count()
            );
            assert!(
                content.starts_with(q.as_str()),
                "the bounded query is a prefix of the memory"
            );
        }
    }
    /// The prefix helper's edges: under or at the budget is the content untouched, a cut never
    /// exceeds the budget in chars (multibyte included), never splits a word when it can avoid
    /// it, and never yields a blank query.
    #[test]
    fn the_anchor_query_prefix_is_bounded_and_word_aligned() {
        use super::super::anchor_query_prefix as prefix;
        assert_eq!(prefix("", 10), "");
        assert_eq!(prefix("exactly ten", 11), "exactly ten", "fits exactly");
        assert_eq!(
            prefix("  keep me  \n", 100),
            "  keep me  \n",
            "under budget: untouched"
        );
        assert_eq!(
            prefix("abc def ghi", 9),
            "abc def ",
            "cut after the last whitespace"
        );
        assert_eq!(
            prefix("abc def ghi", 7),
            "abc def",
            "window already ends at a word"
        );
        assert_eq!(prefix("abcdefghij", 4), "abcd", "no whitespace: hard cut");
        assert_eq!(prefix("ééééé", 3), "ééé", "cuts on char boundaries");
        assert_eq!(
            prefix("a bcdefghij", 5),
            "a bcd",
            "a lone early space is not a cut point"
        );
        let long = prefix("   \n   x y z", 4);
        assert!(!long.trim().is_empty(), "never blank: {long:?}");
        for budget in 1..40 {
            let text = "# Title\n\nword ".to_string() + &"word ".repeat(30);
            let p = prefix(&text, budget);
            assert!(p.chars().count() <= budget.max(1), "budget {budget}: {p:?}");
            assert!(
                text.starts_with(p),
                "budget {budget} must be a prefix: {p:?}"
            );
        }
    }

    /// The bound must not touch a memory that already fits: its query is its whole content.
    #[tokio::test]
    async fn a_short_memory_anchors_through_its_whole_content() {
        let (_dir, ctx, _embeds, _upserts) = ctx_with(Ok(Vec::new())).await;
        let queries = spy_on_queries(&ctx);
        let content = "# Short\n\nunder the budget\n";

        let r = Memory
            .call(
                json!({"action": "write", "topic": "short", "content": content}),
                &ctx,
            )
            .await
            .unwrap();

        assert_eq!(r, json!("ok"), "{r}");
        assert_eq!(*queries.lock().unwrap(), vec![content.to_string()]);
    }
}

/// CONSERVATION: segmenting must not drop or duplicate a single character.
///
/// This is the invariant that matters, because the defect being fixed IS silent
/// content loss — a segmenter that quietly dropped a tail would remove the error
/// while preserving the data loss, which is strictly worse than the bug. Checked
/// across budgets that divide the input evenly and unevenly, and against content
/// whose lines fall both under and over the budget.
#[test]
fn segmenting_never_drops_or_duplicates_content() {
    let cases: Vec<String> = vec![
        "short".into(),
        "a\nb\nc\n".into(),
        "line of moderate length\n".repeat(50),
        // One line far longer than any budget below: no boundary can help, so this
        // exercises the hard-split path.
        format!("prefix\n{}\nsuffix\n", "x".repeat(5000)),
        "no trailing newline at all".into(),
        "\n\n\n".into(),
    ];
    for content in &cases {
        for budget in [1usize, 7, 64, 1000, 100_000] {
            let segs = crate::embed::document::segment_for_budget(content, budget);
            assert_eq!(
                segs.concat(),
                *content,
                "budget={budget} must preserve content exactly (len {})",
                content.len()
            );
            for s in &segs {
                assert!(
                    s.chars().count() <= budget,
                    "segment of {} chars exceeds budget {budget}",
                    s.chars().count()
                );
            }
        }
    }
}

/// Content at or under the budget is ONE segment — the pre-fix path, byte-identical.
///
/// Without this, a conservative budget would quietly start pooling ordinary memories,
/// trading a data-loss bug for a retrieval-quality one.
#[test]
fn content_within_budget_is_never_segmented() {
    for content in ["", "one line", "two\nlines\n"] {
        let segs = crate::embed::document::segment_for_budget(content, 1000);
        assert!(
            segs.len() <= 1,
            "{content:?} fits the budget and must not be split: {segs:?}"
        );
    }
}

/// Re-normalising after pooling is load-bearing, not cosmetic.
///
/// Two orthogonal unit vectors mean-pool to norm 1/sqrt(2) ≈ 0.707. The sqlite-vec
/// store queries with `embedding MATCH vec_f32(?)`, whose metric is L2 — so an
/// unnormalised pooled vector would sit measurably closer to the origin than any
/// unpooled embedding, putting every segmented memory further from every query in
/// proportion to how varied its content is. A test that only asserted "a vector came
/// back" would pass against that.
#[test]
fn pooling_returns_a_unit_vector_and_rejects_ragged_input() {
    let pooled =
        crate::embed::document::mean_pool_normalized(&[vec![1.0, 0.0], vec![0.0, 1.0]]).unwrap();
    let norm: f32 = pooled.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!(
        (norm - 1.0).abs() < 1e-5,
        "pooled vector must be unit-norm, got {norm}"
    );
    assert!(
        (pooled[0] - pooled[1]).abs() < 1e-5,
        "orthogonal inputs must pool symmetrically, got {pooled:?}"
    );

    assert!(
        crate::embed::document::mean_pool_normalized(&[]).is_err(),
        "nothing to pool must error, not return a bogus vector"
    );
    assert!(
        crate::embed::document::mean_pool_normalized(&[vec![1.0, 0.0], vec![1.0]]).is_err(),
        "ragged dimensions must error rather than silently produce a truncated vector"
    );

    // Degenerate all-zero input must not divide by zero into NaNs — a NaN vector
    // poisons the index silently, where a zero vector reads as "no signal".
    let zero = crate::embed::document::mean_pool_normalized(&[vec![0.0, 0.0]]).unwrap();
    assert!(
        zero.iter().all(|x| x.is_finite()),
        "all-zero input must not produce NaNs: {zero:?}"
    );
}

/// The budget is derived from the CONFIGURED MODEL, not a constant — and the two
/// backends this bug spans must land far apart.
#[test]
fn the_embedding_budget_tracks_the_model() {
    // The reporter's backend. fastembed truncates at 512 and the table clamps to
    // min(256, 512) = 256 tokens.
    let mini = crate::embed::chunk_size_for_model("local:AllMiniLML6V2Q");
    // This stack's backend, measured at 2048 tokens on 2026-08-26.
    let coderank = crate::embed::chunk_size_for_model("CodeRankEmbed");
    assert!(mini > 0 && coderank > 0);
    assert!(
        coderank > mini * 3,
        "CodeRankEmbed's measured 2048-token window must yield a far larger budget \
         than AllMiniLM's 256 — a shared constant would make these equal: \
         {coderank} vs {mini}"
    );
}

/// End to end through the embedder seam: under budget is one call, over budget pools
/// into a still-unit-norm vector.
#[tokio::test]
async fn under_budget_makes_one_call_and_over_budget_pools_to_unit_norm() {
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct CountingEmbedder {
        calls: AtomicUsize,
    }
    #[async_trait::async_trait]
    impl DenseEmbedder for CountingEmbedder {
        async fn embed(&self, text: &str) -> anyhow::Result<Vec<f32>> {
            self.embed_document(text).await
        }
        async fn embed_document(&self, text: &str) -> anyhow::Result<Vec<f32>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            // Real backends return unit-norm vectors (measured 2026-08-26:
            // CodeRankEmbed L2 = 1.000000). Vary the direction by input length so
            // pooling has something non-trivial to average.
            let n = (text.len() % 7) as f32 + 1.0;
            let norm = (n * n + 1.0).sqrt();
            Ok(vec![n / norm, 1.0 / norm])
        }
        #[cfg(test)]
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    let short = CountingEmbedder {
        calls: AtomicUsize::new(0),
    };
    let v = crate::embed::document::embed_document_pooled(&short, "well under budget", 1000)
        .await
        .unwrap();
    assert_eq!(
        short.calls.load(Ordering::SeqCst),
        1,
        "under budget must be exactly ONE call — the pre-fix path, unchanged"
    );
    let norm: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!((norm - 1.0).abs() < 1e-5, "got {norm}");

    let long_embedder = CountingEmbedder {
        calls: AtomicUsize::new(0),
    };
    let long = "some line of text\n".repeat(300); // ~5400 chars
    let v2 = crate::embed::document::embed_document_pooled(&long_embedder, &long, 500)
        .await
        .unwrap();
    let calls = long_embedder.calls.load(Ordering::SeqCst);
    assert!(
        calls >= 10,
        "a ~5400-char memory at budget 500 must segment; got {calls} call(s)"
    );
    let norm2: f32 = v2.iter().map(|x| x * x).sum::<f32>().sqrt();
    assert!(
        (norm2 - 1.0).abs() < 1e-5,
        "a pooled vector must still be unit-norm, got {norm2}"
    );
}

#[tokio::test]
async fn memory_recall_signals_has_more_when_capped() {
    // Silent-cap regression: a limit-capped recall must flag that more memories
    // match. docs/issues/archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let (_dir, ctx) = test_ctx_with_project_raw().await;
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    let stub: Arc<InMemorySemanticMemoryStore> = Arc::new(InMemorySemanticMemoryStore::new());
    ctx.agent
        .set_semantic_memory_store_for_test(stub.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .expect("set store");

    for i in 0..4 {
        Memory
            .call(
                json!({
                    "action": "remember",
                    "content": format!("memory number {i}"),
                    "title": format!("t{i}"),
                    "bucket": "unstructured",
                }),
                &ctx,
            )
            .await
            .unwrap();
    }

    let result = Memory
        .call(
            json!({"action": "recall", "query": "memory", "limit": 2}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        result["results"].as_array().unwrap().len(),
        2,
        "capped to limit"
    );
    assert_eq!(
        result["has_more"],
        json!(true),
        "4 memories, limit 2 -> has_more"
    );
}

#[tokio::test]
async fn tools_error_without_active_project() {
    let ctx = test_ctx_no_project().await;
    assert!(Memory
        .call(
            json!({ "action": "write", "topic": "x", "content": "y" }),
            &ctx
        )
        .await
        .is_err());
    assert!(Memory
        .call(json!({ "action": "read", "topic": "x" }), &ctx)
        .await
        .is_err());
    assert!(Memory
        .call(json!({ "action": "list" }), &ctx)
        .await
        .is_err());
    assert!(Memory
        .call(json!({ "action": "delete", "topic": "x" }), &ctx)
        .await
        .is_err());
}

#[tokio::test]
async fn nested_topic_works() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({
                "action": "write",
                "topic": "debugging/async-patterns",
                "content": "avoid blocking the runtime"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let result = Memory
        .call(
            json!({ "action": "read", "topic": "debugging/async-patterns" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["content"], "avoid blocking the runtime");
}

#[test]
fn list_memories_format_compact() {
    use serde_json::json;
    let tool = Memory;
    let r = json!({ "topics": ["a", "b", "c"] });
    let t = tool.format_compact(&r).unwrap();
    assert!(t.contains("3"), "got: {t}");
}

/// The live `memory` tool's schema carries the private-store fields.
///
/// This replaces four near-identical tests that asserted the same two properties
/// on `WriteMemory` / `ReadMemory` / `DeleteMemory` / `ListMemories` — four
/// `impl Tool` blocks `src/server.rs` never registered, so no client was ever
/// served those schemas. Four green assertions about a schema nobody receives
/// carried no information about the one that ships. There is one schema, so
/// there is one test.
///
/// docs/issues/archive/2026-08-27-unregistered-memory-tool-structs-read-as-the-live-tool.md
#[test]
fn memory_schema_carries_the_private_store_fields() {
    let schema = Memory.input_schema();
    assert!(schema["properties"]["private"].is_object());
    assert_eq!(schema["properties"]["private"]["type"], "boolean");
    assert!(schema["properties"]["include_private"].is_object());
    assert_eq!(schema["properties"]["include_private"]["type"], "boolean");
}

#[tokio::test]
async fn write_private_goes_to_private_store() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({"action": "write", "topic": "prefs", "content": "verbose", "private": true}),
            &ctx,
        )
        .await
        .unwrap();
    // not in shared store
    let shared = ctx
        .agent
        .with_project(|p| p.memory.read("prefs"))
        .await
        .unwrap();
    assert_eq!(shared, None);
    // is in private store
    let private = ctx
        .agent
        .with_project(|p| p.private_memory.read("prefs"))
        .await
        .unwrap();
    assert_eq!(private, Some("verbose".to_string()));
}

/// F13 through the real dispatch: a memory topic that is a link to a secret must not be
/// readable through `memory(action="read")`, shared or private, and the refusal must be a
/// `RecoverableError` (so sibling parallel tool calls survive).
#[cfg(unix)]
#[tokio::test]
async fn read_refuses_a_topic_that_is_a_symlink_to_a_secret() {
    let (dir, ctx) = test_ctx_with_project().await;
    let secret = dir.path().join("home/.ssh/id_rsa");
    std::fs::create_dir_all(secret.parent().unwrap()).unwrap();
    std::fs::write(&secret, "PRIVATE").unwrap();
    for (private, sub) in [(false, "memories"), (true, "private-memories")] {
        let store_dir = dir.path().join(".codescout").join(sub);
        std::fs::create_dir_all(&store_dir).unwrap();
        std::os::unix::fs::symlink(&secret, store_dir.join("arch.md")).unwrap();

        let err = Memory
            .call(
                json!({"action": "read", "topic": "arch", "private": private}),
                &ctx,
            )
            .await
            .expect_err("a linked topic must not be served");

        let rec = err
            .downcast_ref::<RecoverableError>()
            .unwrap_or_else(|| panic!("private={private}: must be recoverable, got {err:#}"));
        assert!(
            rec.to_string()
                .contains("memory target must be a regular file"),
            "private={private}: got {rec}"
        );
        assert!(!format!("{err:#}").contains("PRIVATE"));
    }
}

/// The memory store writes through `tempfile::NamedTempFile::persist`, not `atomic_write`, and no
/// write classifier is consulted. The issue file lists a write onto a leaf link as never run. Whatever
/// the store does with the link, it must not modify the file the link points at.
/// `docs/issues/archive/2026-10-17-write-allowlist-canonicalizes-only-the-parent-so-a-leaf-symlink-or-a-missing-subdir-escapes.md`
#[cfg(unix)]
#[tokio::test]
async fn a_memory_write_onto_a_leaf_link_never_modifies_the_file_it_points_at() {
    let (dir, ctx) = test_ctx_with_project().await;
    let victim = dir.path().join("elsewhere/victim.md");
    std::fs::create_dir_all(victim.parent().unwrap()).unwrap();
    std::fs::write(&victim, "VICTIM-ORIGINAL").unwrap();
    for (private, sub) in [(false, "memories"), (true, "private-memories")] {
        let store_dir = dir.path().join(".codescout").join(sub);
        std::fs::create_dir_all(&store_dir).unwrap();
        std::os::unix::fs::symlink(&victim, store_dir.join("arch.md")).unwrap();

        // Ok or a refusal are both acceptable; a write through the link is not.
        let _ = Memory
            .call(
                json!({"action": "write", "topic": "arch", "private": private,
                       "content": "# Arch\n\nNEW CONTENT long enough to anchor."}),
                &ctx,
            )
            .await;

        assert_eq!(
            std::fs::read_to_string(&victim).unwrap(),
            "VICTIM-ORIGINAL",
            "private={private}: the memory write must not reach the file the link points at"
        );
    }
}

// ── shrink guard (CM-6) ─────────────────────────────────────────────────
//
// `write` replaces a topic wholesale. Writing two new sections to a
// 17-section memory deleted the other fifteen and returned `{"status":"ok"}`.
// docs/issues/archive/2026-08-28-memory-write-has-no-shrink-guard.md

/// 751 bytes — the size measured in the reproduction, and comfortably over
/// `memory::SHRINK_GUARD_MIN_BYTES`.
fn ten_section_memory() -> String {
    let mut s = String::from("# Big memory\n");
    for i in 1..=10 {
        s.push_str(&format!(
            "\n## Section {i}\nLoad-bearing content that must not vanish silently.\n"
        ));
    }
    assert!(s.len() > crate::memory::SHRINK_GUARD_MIN_BYTES);
    s
}

#[tokio::test]
async fn write_refuses_a_destructive_overwrite() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let original = ten_section_memory();
    Memory
        .call(
            json!({"action": "write", "topic": "big", "content": original}),
            &ctx,
        )
        .await
        .unwrap();

    let err = Memory
        .call(
            json!({"action": "write", "topic": "big",
                   "content": "# Big memory\n\n## Section 11\nJust the new one.\n"}),
            &ctx,
        )
        .await
        .expect_err("replacing ten sections with one must be refused");

    let msg = err.to_string();
    assert!(
        msg.contains("memory-shrink guard"),
        "the error must name the guard so the caller can find it; got: {msg}"
    );

    // The assertion that actually matters. An error that still writes is worse
    // than no guard at all — the caller believes it failed AND has lost the
    // data. Mutating the guard to warn-and-proceed must fail HERE, not above.
    let on_disk = ctx
        .agent
        .with_project(|p| p.memory.read("big"))
        .await
        .unwrap();
    assert_eq!(
        on_disk,
        Some(original),
        "a refused write must leave the topic byte-identical"
    );
}

/// Gives the project of `ctx` a `topic_cap_bytes`, and checks that the active project now holds it:
/// a cap that never reached the config would let every test below pass for the wrong reason.
async fn with_topic_cap(dir: &tempfile::TempDir, ctx: &ToolContext, cap: usize) {
    std::fs::write(
        dir.path().join(".codescout/project.toml"),
        format!("[project]\nname = \"capped\"\n[memory]\ntopic_cap_bytes = {cap}\n"),
    )
    .unwrap();
    ctx.agent.activate(dir.path().to_path_buf()).await.unwrap();
    let read = ctx
        .agent
        .with_project(|p| Ok(p.config.memory.topic_cap_bytes))
        .await
        .unwrap();
    assert_eq!(
        read,
        Some(cap),
        "test setup: the cap is in the active config"
    );
}

// mutation: `Memory::call` passes `None` where it passes the project's cap.
#[tokio::test]
async fn write_and_section_verbs_refuse_to_grow_a_shared_topic_past_the_project_cap() {
    let (dir, ctx) = test_ctx_with_project().await;
    with_topic_cap(&dir, &ctx, 200).await;
    let small = "x".repeat(100);
    Memory
        .call(
            json!({"action": "write", "topic": "t", "content": small}),
            &ctx,
        )
        .await
        .unwrap();

    let err = Memory
        .call(
            json!({"action": "write", "topic": "t", "content": "x".repeat(300)}),
            &ctx,
        )
        .await
        .expect_err("growing a topic from 100 B to 300 B with a cap of 200 B must be refused");
    assert!(err.to_string().contains("memory topic cap"), "{err}");

    let err = Memory
        .call(
            json!({"action": "write", "topic": "t", "content": "x".repeat(300), "force": true}),
            &ctx,
        )
        .await
        .expect_err("force lifts the shrink guard and not the cap");
    assert!(err.to_string().contains("memory topic cap"), "{err}");

    Memory
        .call(
            json!({"action": "write", "topic": "u", "content": "# U\n\n## S\n\nbody\n"}),
            &ctx,
        )
        .await
        .unwrap();
    let err = Memory
        .call(
            json!({"action": "add", "topic": "u", "subject": "S", "content": "y".repeat(300)}),
            &ctx,
        )
        .await
        .expect_err("a section verb that grows a topic past the cap must be refused");
    assert!(err.to_string().contains("memory topic cap"), "{err}");

    let on_disk = |topic: &'static str| ctx.agent.with_project(move |p| p.memory.read(topic));
    assert_eq!(on_disk("t").await.unwrap(), Some(small));
    assert_eq!(
        on_disk("u").await.unwrap(),
        Some("# U\n\n## S\n\nbody\n".into())
    );
}

// mutation: the refusal ignores `private`, so a note that only this machine keeps is capped as well.
#[tokio::test]
async fn a_private_topic_and_a_shrinking_write_pass_under_a_project_cap() {
    let (dir, ctx) = test_ctx_with_project().await;
    with_topic_cap(&dir, &ctx, 200).await;

    Memory
        .call(
            json!({"action": "write", "topic": "p", "content": "x".repeat(300), "private": true}),
            &ctx,
        )
        .await
        .expect("a private topic has no cap");

    ctx.agent
        .with_project(|p| p.memory.write("big", &"x".repeat(400)))
        .await
        .unwrap();
    Memory
        .call(
            json!({"action": "write", "topic": "big", "content": "x".repeat(300)}),
            &ctx,
        )
        .await
        .expect("a topic over the cap may shrink and stay over it");
}

#[tokio::test]
async fn forced_writes_preserve_history_in_the_selected_store_and_refuse_invalid_bytes() {
    let (_dir, ctx) = test_ctx_with_project().await;
    for private in [false, true] {
        let store = ctx
            .agent
            .with_project(|p| {
                Ok(if private {
                    p.private_memory.clone()
                } else {
                    p.memory.clone()
                })
            })
            .await
            .unwrap();
        let old = ten_section_memory();
        store.write("history-test", &old).unwrap();
        Memory.call(json!({"action":"write","topic":"history-test","content":"pruned","force":true,"private":private}), &ctx)
            .await.unwrap();
        let files: Vec<_> = walkdir::WalkDir::new(store.dir().join(".history"))
            .into_iter()
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "bak"))
            .collect();
        assert_eq!(files.len(), 1, "private={private}");
        assert_eq!(std::fs::read(files[0].path()).unwrap(), old.as_bytes());
        let invalid = [0x61, 0xff, 0x62];
        std::fs::write(store.dir().join("invalid.md"), invalid).unwrap();
        assert!(Memory.call(json!({"action":"write","topic":"invalid","content":"replacement","force":true,"private":private}), &ctx).await.is_err());
        assert_eq!(
            std::fs::read(store.dir().join("invalid.md")).unwrap(),
            invalid
        );
    }
}

#[tokio::test]
async fn write_with_force_permits_the_overwrite() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({"action": "write", "topic": "big", "content": ten_section_memory()}),
            &ctx,
        )
        .await
        .unwrap();

    Memory
        .call(
            json!({"action": "write", "topic": "big", "content": "pruned", "force": true}),
            &ctx,
        )
        .await
        .expect("force=true is the documented escape and must work");

    let on_disk = ctx
        .agent
        .with_project(|p| p.memory.read("big"))
        .await
        .unwrap();
    assert_eq!(on_disk, Some("pruned".to_string()));
}

/// The private store is a different directory, so a guard hoisted above the
/// private/project branch would check the wrong file. Pinned here because
/// that mistake is invisible: it silently guards nothing on this path.
#[tokio::test]
async fn write_guard_also_covers_the_private_store() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let original = ten_section_memory();
    Memory
        .call(
            json!({"action": "write", "topic": "big", "content": original, "private": true}),
            &ctx,
        )
        .await
        .unwrap();

    let err = Memory
        .call(
            json!({"action": "write", "topic": "big", "content": "x", "private": true}),
            &ctx,
        )
        .await
        .expect_err("the private store must be guarded too");
    assert!(err.to_string().contains("memory-shrink guard"));

    let on_disk = ctx
        .agent
        .with_project(|p| p.private_memory.read("big"))
        .await
        .unwrap();
    assert_eq!(on_disk, Some(original));
}

/// A guard that blocks first writes would make the tool unusable. The
/// shrink check has nothing to compare against, so it must stay silent.
#[tokio::test]
async fn write_guard_is_silent_on_a_first_write() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({"action": "write", "topic": "brand-new", "content": "x"}),
            &ctx,
        )
        .await
        .expect("a first write destroys nothing and must not be blocked");
}

#[tokio::test]
async fn schema_advertises_force() {
    let schema = Memory.input_schema();
    assert_eq!(schema["properties"]["force"]["type"], "boolean");
    // The description must say REPLACES, not "overwrites" — the wrong mental
    // model ("write appends") is what the guard exists to catch, so the schema
    // has to correct it at the point of use.
    let desc = schema["properties"]["force"]["description"]
        .as_str()
        .unwrap();
    assert!(desc.contains("REPLACES"), "got: {desc}");
}

#[tokio::test]
async fn read_private_reads_from_private_store() {
    let (_dir, ctx) = test_ctx_with_project().await;
    ctx.agent
        .with_project(|p| p.private_memory.write("wip", "issue-42"))
        .await
        .unwrap();
    let result = Memory
        .call(
            json!({"action": "read", "topic": "wip", "private": true}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(result["content"], "issue-42");
}

#[tokio::test]
async fn read_private_does_not_see_shared() {
    let (_dir, ctx) = test_ctx_with_project().await;
    ctx.agent
        .with_project(|p| p.memory.write("shared-topic", "data"))
        .await
        .unwrap();
    // private store doesn't have the topic → should error, not return shared data
    let err = Memory
        .call(
            json!({"action": "read", "topic": "shared-topic", "private": true}),
            &ctx,
        )
        .await;
    assert!(err.is_err());
}

#[tokio::test]
async fn delete_private_removes_from_private_store() {
    let (_dir, ctx) = test_ctx_with_project().await;
    ctx.agent
        .with_project(|p| p.private_memory.write("tmp", "gone"))
        .await
        .unwrap();
    Memory
        .call(
            json!({"action": "delete", "topic": "tmp", "private": true}),
            &ctx,
        )
        .await
        .unwrap();
    let result = ctx
        .agent
        .with_project(|p| p.private_memory.read("tmp"))
        .await
        .unwrap();
    assert_eq!(result, None);
}

#[tokio::test]
async fn delete_private_does_not_affect_shared_store() {
    let (_dir, ctx) = test_ctx_with_project().await;
    ctx.agent
        .with_project(|p| p.memory.write("tmp", "keep"))
        .await
        .unwrap();
    Memory
        .call(
            json!({"action": "delete", "topic": "tmp", "private": true}),
            &ctx,
        )
        .await
        .unwrap();
    let result = ctx
        .agent
        .with_project(|p| p.memory.read("tmp"))
        .await
        .unwrap();
    assert_eq!(result, Some("keep".to_string()));
}

#[tokio::test]
async fn list_memories_default_returns_topics_key() {
    let (_dir, ctx) = test_ctx_with_project().await;
    ctx.agent
        .with_project(|p| p.memory.write("arch", "..."))
        .await
        .unwrap();
    let result = Memory
        .call(json!({ "action": "list" }), &ctx)
        .await
        .unwrap();
    assert!(result["topics"].is_array());
    assert!(result["shared"].is_null()); // old shape preserved by default
}

#[tokio::test]
async fn list_memories_include_private_returns_shared_and_private_keys() {
    let (_dir, ctx) = test_ctx_with_project().await;
    ctx.agent
        .with_project(|p| {
            p.memory.write("arch", "...")?;
            p.private_memory.write("prefs", "...")?;
            Ok(())
        })
        .await
        .unwrap();
    let result = Memory
        .call(json!({"action": "list", "include_private": true}), &ctx)
        .await
        .unwrap();
    assert!(result["shared"].is_array());
    assert!(result["private"].is_array());
    assert!(result["topics"].is_null()); // new shape, no "topics" key
    let shared: Vec<_> = result["shared"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(shared.contains(&"arch"));
    let private: Vec<_> = result["private"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(private.contains(&"prefs"));
}

#[tokio::test]
async fn list_memories_include_private_empty_private_store() {
    let (_dir, ctx) = test_ctx_with_project().await;
    ctx.agent
        .with_project(|p| p.memory.write("arch", "..."))
        .await
        .unwrap();
    let result = Memory
        .call(json!({"action": "list", "include_private": true}), &ctx)
        .await
        .unwrap();
    let private = result["private"].as_array().unwrap();
    assert!(private.is_empty());
}

// --- format_list_memories / format_read_memory tests ---

#[test]
fn format_list_memories_shows_topic_names() {
    let result = serde_json::json!({
        "topics": ["architecture", "conventions", "gotchas"]
    });
    let out = format_list_memories(&result);
    assert!(out.contains("architecture"), "should list topic names");
    assert!(out.contains("conventions"), "should list topic names");
    assert!(out.contains("gotchas"), "should list topic names");
    assert!(out.contains('3'), "should include count");
}

#[test]
fn format_list_memories_empty() {
    let result = serde_json::json!({ "topics": [] });
    let out = format_list_memories(&result);
    assert!(out.contains('0'), "should say 0 topics");
}

#[test]
fn format_list_memories_include_private_shows_both() {
    let result = serde_json::json!({ "shared": ["arch", "conventions"], "private": ["prefs"] });
    let out = format_list_memories(&result);
    assert!(out.contains("2 shared"));
    assert!(out.contains("1 private"));
    assert!(out.contains("arch"));
    assert!(out.contains("prefs"));
}

#[test]
fn format_list_memories_include_private_empty_private() {
    let result = serde_json::json!({ "shared": ["arch"], "private": [] });
    let out = format_list_memories(&result);
    assert!(out.contains("1 shared"));
    assert!(out.contains("0 private"));
}

#[test]
fn format_read_memory_shows_content() {
    let result = serde_json::json!({
        "content": "## Layers\n\nAgent → Server → Tools"
    });
    let out = format_read_memory(&result);
    assert!(out.contains("Layers"), "should show content");
    assert!(
        out.contains("Agent → Server → Tools"),
        "should show full content"
    );
}

#[test]
fn memory_declares_output_form_text() {
    // Pinned wire contract: small `memory` results (topic lists / read content)
    // render via the compact text form, not pretty JSON. Both helpers are
    // lossless (all topic names, full content verbatim), so the small path is
    // safe to flip.
    use crate::tools::{OutputForm, Tool};
    assert_eq!(Memory.output_form(), OutputForm::Text);
}

#[tokio::test]
async fn memory_write_and_read_via_dispatch() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;

    // write
    let w = tool
        .call(
            json!({ "action": "write", "topic": "test/key", "content": "hello" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_memory_write_ok(&w);

    // read
    let r = tool
        .call(json!({ "action": "read", "topic": "test/key" }), &ctx)
        .await
        .unwrap();
    assert_eq!(r["content"], json!("hello"));

    drop(dir);
}

#[tokio::test]
async fn memory_read_accepts_name_alias_for_topic() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;

    let w = tool
        .call(
            json!({ "action": "write", "topic": "alias-test", "content": "hi" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_memory_write_ok(&w);

    let r = tool
        .call(json!({ "action": "read", "name": "alias-test" }), &ctx)
        .await
        .unwrap();
    assert_eq!(r["content"], json!("hi"));

    let r2 = tool
        .call(json!({ "action": "read", "key": "alias-test" }), &ctx)
        .await
        .unwrap();
    assert_eq!(r2["content"], json!("hi"));

    drop(dir);
}

#[tokio::test]
async fn memory_read_missing_topic_and_aliases_returns_recoverable() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;

    let err = tool
        .call(json!({ "action": "read" }), &ctx)
        .await
        .unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("topic"), "error should mention topic: {msg}");

    drop(dir);
}

#[tokio::test]
async fn memory_read_missing_topic_embeds_available_and_suggestions() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;

    for topic in ["iel-solver-debug", "iel-solver-config", "prompt-hamsa"] {
        let w = tool
            .call(
                json!({ "action": "write", "topic": topic, "content": "x" }),
                &ctx,
            )
            .await
            .unwrap();
        assert_memory_write_ok(&w);
    }

    let err = tool
        .call(
            json!({ "action": "read", "topic": "iel-solver-toolkit" }),
            &ctx,
        )
        .await
        .unwrap_err();

    let rec = err
        .downcast_ref::<RecoverableError>()
        .expect("missing-topic read should be a RecoverableError");
    assert!(
        rec.message.contains("iel-solver-toolkit"),
        "message should name the missing topic: {}",
        rec.message
    );

    // The full store is previewed inline so the caller needn't run `list`.
    let available = rec.extra["available_topics"]
        .as_array()
        .expect("available_topics should be an array");
    assert_eq!(available.len(), 3, "all topics previewed: {available:?}");
    assert!(available.iter().any(|t| t == "prompt-hamsa"));

    // Token overlap surfaces the siblings, ranked alphabetically on the tie,
    // and excludes the unrelated topic.
    let suggestions = rec.extra["did_you_mean"]
        .as_array()
        .expect("did_you_mean should be present when siblings share tokens");
    assert_eq!(
        suggestions,
        &vec![json!("iel-solver-config"), json!("iel-solver-debug")],
        "siblings ranked, unrelated topic excluded"
    );

    drop(dir);
}

#[test]
fn closest_topics_ranks_by_token_overlap() {
    let available = vec![
        "iel-solver-debug-toolkit".to_string(),
        "iel-solver".to_string(),
        "research/agent-memory".to_string(),
        "prompt-hamsa".to_string(),
    ];

    // Two shared tokens (iel, solver) beats one; unrelated topics dropped.
    let hits = closest_topics("iel-solver-config", &available);
    assert_eq!(hits, vec!["iel-solver", "iel-solver-debug-toolkit"]);

    // Nothing shares a token -> no suggestions (full list still shown upstream).
    assert!(closest_topics("zzz-unrelated", &available).is_empty());
}

#[tokio::test]
async fn memory_large_read_buffers_as_file_ref() {
    // Regression: memory(action="read") for large topics must return a @file_* ref
    // rather than {"content":"..."} inline. Without this, call_content wraps the
    // result in a 3-line @tool_* JSON envelope, making start_line/end_line useless.
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;

    // Write a topic whose content exceeds TOOL_OUTPUT_BUFFER_THRESHOLD (10 KB)
    let big: String = (1..=300)
        .map(|i| format!("# line {:04} padding_padding_padding_pad\n", i))
        .collect();
    assert!(
        big.len() > crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        "test data must exceed threshold ({} bytes), got {}",
        crate::tools::TOOL_OUTPUT_BUFFER_THRESHOLD,
        big.len()
    );
    tool.call(
        json!({ "action": "write", "topic": "large-topic", "content": big }),
        &ctx,
    )
    .await
    .unwrap();

    let result = tool
        .call(json!({ "action": "read", "topic": "large-topic" }), &ctx)
        .await
        .unwrap();

    // Large content: must return @file_* ref, not inline {"content": "..."}
    assert!(
        result.get("file_id").is_some(),
        "large memory read should return @file_* ref; got: {}",
        result
    );
    assert_eq!(result["total_lines"].as_u64().unwrap(), 300);

    // Regression: the overflow envelope must carry a `hint` naming the returned
    // file_id, matching every other buffering call site in the tool layer
    // (read_markdown.rs, read_file.rs). Without it an agent has no cue that the
    // buffer needs dereferencing at all — see
    // docs/issues/archive/2026-09-19-memory-read-buffer-lacks-a-hint.md.
    let file_id = result["file_id"].as_str().unwrap().to_string();
    let hint = result["hint"]
        .as_str()
        .expect("buffered memory read must carry a `hint` field");
    assert!(
        hint.contains(&file_id),
        "hint should name the returned file_id; got hint: {hint:?}, file_id: {file_id:?}"
    );
    assert!(
        !hint.contains("heading="),
        "the memory buffer's source_path is always None (synthetic @-path), so \
         is_markdown_target never recognizes it as markdown — heading= addressing \
         does not work on this buffer, and the hint must not advertise it: {hint:?}"
    );

    // Verify the @file_* ref is line-navigable
    let sub = crate::tools::read_file::ReadFile
        .call(
            json!({"path": file_id, "start_line": 10, "end_line": 10}),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        sub["content"].as_str().unwrap_or("").contains("line 0010"),
        "sub-range on @file_* ref should return line 10; got: {}",
        sub
    );

    drop(dir);
}
/// A buffered memory read is a SNAPSHOT under a synthetic `@memory:<topic>:filtered` name, so it
/// is reused only for byte-identical content: the same view read again keeps its handle and mints
/// nothing, while another filter of the same topic is another view with its own handle. Driven
/// through the real `call_content` and counted on the buffer.
#[tokio::test]
async fn an_identical_memory_view_read_again_keeps_its_handle() {
    let (dir, ctx) = test_ctx_with_project().await;
    let body = |tag: &str| -> String {
        (1..=300)
            .map(|i| format!("{tag} line {i:04} padding_padding_padding\n"))
            .collect()
    };
    let content = format!("# Topic\n\n## A\n{}\n## B\n{}", body("a"), body("b"));
    Memory
        .call(
            json!({ "action": "write", "topic": "views", "content": content }),
            &ctx,
        )
        .await
        .unwrap();
    let handle_of = |input: Value| {
        let ctx = &ctx;
        async move {
            let blocks = Memory.call_content(input.clone(), ctx).await.unwrap();
            let text = crate::tools::hint_probe::primary_text(&blocks);
            let handles: std::collections::BTreeSet<String> = text
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '@' || c == '_'))
                .filter(|t| t.len() > "@file_".len() && t.starts_with("@file_"))
                .map(str::to_owned)
                .collect();
            assert_eq!(handles.len(), 1, "{input}: {text:.300}");
            handles.into_iter().next().unwrap()
        }
    };
    let whole = json!({ "action": "read", "topic": "views" });
    let only_a = json!({ "action": "read", "topic": "views", "sections": ["A"] });
    let only_b = json!({ "action": "read", "topic": "views", "sections": ["B"] });

    let w1 = handle_of(whole.clone()).await;
    let a1 = handle_of(only_a.clone()).await;
    let count = ctx.output_buffer.entry_count();
    assert_eq!(
        handle_of(whole).await,
        w1,
        "the same view got a second handle"
    );
    assert_eq!(
        handle_of(only_a).await,
        a1,
        "the same filtered view got a second handle"
    );
    assert_eq!(
        ctx.output_buffer.entry_count(),
        count,
        "a repeated view minted"
    );
    assert_ne!(w1, a1, "two different views shared one handle");
    let b1 = handle_of(only_b).await;
    assert_ne!(
        a1, b1,
        "another filter of the topic overwrote the first view"
    );
    assert!(
        ctx.output_buffer
            .get(&a1)
            .unwrap()
            .stdout
            .contains("a line 0001"),
        "the first view must keep its own content"
    );
    drop(dir);
}

// The inline-or-buffer decision for a memory read must be made on the response that would be
// RETURNED (`{"content": ...}`, compact JSON), not on the raw text: a topic of 5,000 `"` is 5,000
// raw bytes and 10,014 serialized, so the raw gate returned it inline and `call_content` then
// re-buffered the whole response under `@tool_*`. Drives the real tool across the edge for each
// escaping class and asserts the one-handle contract: a `file_id` arm exactly when the inline
// response would be over the limit, and an inline arm that fits.
#[tokio::test]
async fn a_memory_read_decides_inline_or_buffered_on_the_serialized_response() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let classes: [(&str, &str); 5] = [
        ("ascii", "a"),
        ("quote", "\""),
        ("backslash", "\\"),
        ("control", "\u{1}"),
        ("euro", "\u{20ac}"),
    ];
    let sample_dates = json!({"created": "2026-01-01", "updated": "2026-01-01"});
    let overhead = json!({"content": "", "metadata": sample_dates})
        .to_string()
        .len();
    for (name, ch) in classes {
        let per = (json!({"content": ch.repeat(1000), "metadata": sample_dates})
            .to_string()
            .len()
            - overhead)
            / 1000;
        let edge = (crate::tools::INLINE_MAX_RESPONSE_LEN - overhead) / per;
        for n in edge - 3..=edge + 3 {
            let content = ch.repeat(n);
            let topic = format!("edge-{name}-{n}");
            tool.call(
                json!({ "action": "write", "topic": topic, "content": content }),
                &ctx,
            )
            .await
            .unwrap();
            let result = tool
                .call(json!({ "action": "read", "topic": topic }), &ctx)
                .await
                .unwrap();
            assert!(result["metadata"]["created"].is_string(), "{result:.200}");
            assert!(result["metadata"]["updated"].is_string(), "{result:.200}");
            let serialized = json!({"content": content, "metadata": result["metadata"]})
                .to_string()
                .len();
            let over = crate::tools::exceeds_inline_limit_len(serialized);
            let text = result.to_string();
            if over {
                assert!(
                    result.get("file_id").is_some() && result.get("content").is_none(),
                    "{name} n={n}: the inline response would be {serialized} B, over the limit, \
                     so the read must come back as one file_id, got {text:.200}"
                );
            } else {
                assert!(
                    result.get("content").is_some(),
                    "{name} n={n}: {serialized} B fits, so the read must stay inline, got {text:.200}"
                );
            }
            assert!(
                !crate::tools::exceeds_inline_limit(&text),
                "{name} n={n}: the returned response is {} B and would be re-buffered",
                text.len()
            );
        }
    }
    drop(dir);
}
// The `missing` key rides in the inline response too, so it must be inside the measure: a read whose
// filtered content alone fits but whose content PLUS the `missing` list does not must be buffered.
#[tokio::test]
async fn a_memory_read_counts_the_missing_list_in_the_response_it_measures() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let mut buffered = 0;
    let mut inline = 0;
    let overhead = json!({
        "content": "## A\n",
        "missing": ["Nope"],
        "metadata": {"created": "2026-01-01", "updated": "2026-01-01"}
    })
    .to_string()
    .len();
    let edge = crate::tools::INLINE_MAX_RESPONSE_LEN - overhead;
    for n in edge - 16..=edge + 16 {
        let topic = format!("missing-edge-{n}");
        let body = format!("## A\n{}\n", "a".repeat(n));
        tool.call(
            json!({ "action": "write", "topic": topic, "content": body }),
            &ctx,
        )
        .await
        .unwrap();
        let result = tool
            .call(
                json!({ "action": "read", "topic": topic, "sections": ["A", "Nope"] }),
                &ctx,
            )
            .await
            .unwrap();
        assert_eq!(
            result["missing"],
            json!(["Nope"]),
            "n={n}: the unmatched section is reported: {result:.200}"
        );
        assert!(result["metadata"]["updated"].is_string(), "{result:.200}");
        let text = result.to_string();
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "n={n}: the returned response is {} B and would be re-buffered",
            text.len()
        );
        if result.get("file_id").is_some() {
            buffered += 1;
        } else {
            inline += 1;
        }
    }
    assert!(
        buffered > 0 && inline > 0,
        "the sweep must cross the edge: {inline} inline, {buffered} buffered"
    );
    drop(dir);
}

#[tokio::test]
async fn memory_list_via_dispatch() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    tool.call(
        json!({ "action": "write", "topic": "a", "content": "x" }),
        &ctx,
    )
    .await
    .unwrap();
    let result = tool.call(json!({ "action": "list" }), &ctx).await.unwrap();
    let topics = result["topics"].as_array().expect("expected topics array");
    assert!(topics.iter().any(|t| t.as_str() == Some("a")));
    drop(dir);
}

#[tokio::test]
async fn memory_delete_via_dispatch() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    tool.call(
        json!({ "action": "write", "topic": "to_delete", "content": "x" }),
        &ctx,
    )
    .await
    .unwrap();
    tool.call(json!({ "action": "delete", "topic": "to_delete" }), &ctx)
        .await
        .unwrap();
    let result = tool
        .call(json!({ "action": "read", "topic": "to_delete" }), &ctx)
        .await;
    assert!(result.is_err(), "expected error reading deleted topic");
    drop(dir);
}

#[tokio::test]
async fn memory_unknown_action_returns_recoverable_error() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let result = tool.call(json!({ "action": "explode" }), &ctx).await;
    assert!(result.is_err());
    drop(dir);
}

#[tokio::test]
async fn memory_remember_requires_content() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let result = tool.call(json!({ "action": "remember" }), &ctx).await;
    assert!(result.is_err(), "should error without content");
}

#[tokio::test]
async fn memory_recall_requires_query() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let result = tool.call(json!({ "action": "recall" }), &ctx).await;
    assert!(result.is_err(), "should error without query");
}

#[tokio::test]
async fn memory_forget_requires_id() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let result = tool.call(json!({ "action": "forget" }), &ctx).await;
    assert!(result.is_err(), "should error without id");
}

#[test]
fn extract_title_first_sentence() {
    assert_eq!(
        extract_title("Hello world. More text here."),
        "Hello world."
    );
}

#[test]
fn extract_title_truncates_long_content() {
    let long = "a".repeat(200);
    let title = extract_title(&long);
    assert!(title.len() <= 83); // 80 + "..."
}

#[test]
fn extract_title_short_content() {
    assert_eq!(extract_title("Short"), "Short");
}

#[test]
fn extract_title_used_in_cross_embed_context() {
    // Verify extract_title works for typical memory topics
    assert_eq!(
        extract_title("Three layer architecture design."),
        "Three layer architecture design."
    );
}

#[test]
fn extract_title_multibyte_at_boundary() {
    // \u{2500} (box drawing char) is 3 bytes each. 27 chars = 81 bytes.
    // Byte 80 falls inside the 27th char (bytes 78..81), so naive
    // content[..80] would panic. safe_truncate rounds down to byte 78.
    let content: String = "\u{2500}".repeat(27);
    let title = extract_title(&content);
    // Should not panic and should end with "..."
    assert!(
        title.ends_with("..."),
        "expected trailing '...', got: {title}"
    );
    // Title body (minus the "...") should be valid UTF-8 and <= 80 bytes
    let body = &title[..title.len() - 3];
    assert!(body.len() <= 80);
    assert!(
        body.len().is_multiple_of(3),
        "should truncate at char boundary"
    );
}

#[tokio::test]
async fn memory_write_still_works_without_embedder() {
    // Write should succeed even if cross-embedding fails
    let (_dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let result = tool
        .call(
            json!({ "action": "write", "topic": "test-topic", "content": "hello" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_memory_write_ok(&result);

    // Verify markdown file was written
    let read_result = tool
        .call(json!({ "action": "read", "topic": "test-topic" }), &ctx)
        .await
        .unwrap();
    assert_eq!(read_result["content"], "hello");
}

#[tokio::test]
async fn memory_delete_still_works_without_embedder() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    tool.call(
        json!({ "action": "write", "topic": "del-me", "content": "x" }),
        &ctx,
    )
    .await
    .unwrap();
    let result = tool
        .call(json!({ "action": "delete", "topic": "del-me" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result, json!("ok"));
}

/// A delete whose file goes but whose semantic index point does not.
/// docs/boxes/quality/frictions/2026-12-29-memory-delete-answers-ok-even-when-the-index-point-was-not.md
mod delete_when_the_index_point_stays {
    use super::*;
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use crate::retrieval::embedder::DenseEmbedder;
    use crate::retrieval::memory::MemoryHit;
    use crate::retrieval::memory_payload::SemanticMemory;
    use std::sync::atomic::{AtomicBool, Ordering};

    /// Refuses each delete while `down` is set, and delegates everything else.
    #[derive(Default)]
    struct FlakyDeleteStore {
        inner: InMemorySemanticMemoryStore,
        down: AtomicBool,
    }
    #[async_trait::async_trait]
    impl SemanticMemoryStore for FlakyDeleteStore {
        async fn upsert(&self, m: &SemanticMemory, dense: &[f32]) -> anyhow::Result<()> {
            self.inner.upsert(m, dense).await
        }
        async fn search(
            &self,
            project_id: &str,
            query: &[f32],
            top_n: usize,
            bucket: Option<&str>,
        ) -> anyhow::Result<Vec<MemoryHit>> {
            self.inner.search(project_id, query, top_n, bucket).await
        }
        async fn delete(&self, project_id: &str, id: uuid::Uuid) -> anyhow::Result<()> {
            if self.down.load(Ordering::SeqCst) {
                return Err(anyhow::anyhow!("disk on fire").context("delete the point"));
            }
            self.inner.delete(project_id, id).await
        }
        async fn list(
            &self,
            project_id: &str,
            filter: MemoryFilter,
        ) -> anyhow::Result<Vec<MemoryHit>> {
            self.inner.list(project_id, filter).await
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    struct Fixture {
        dir: tempfile::TempDir,
        ctx: ToolContext,
        store: Arc<FlakyDeleteStore>,
        /// The `project_id` of each call.
        member: Option<&'static str>,
    }

    impl Fixture {
        async fn new() -> Self {
            let (dir, ctx) = test_ctx_with_project_raw().await;
            Self::over(dir, ctx, None)
        }

        /// `ctx` must not have a store or an embedder yet: each is set once.
        fn over(dir: tempfile::TempDir, ctx: ToolContext, member: Option<&'static str>) -> Self {
            let store = Arc::new(FlakyDeleteStore::default());
            ctx.agent
                .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
                .map_err(|_| ())
                .expect("set embedder");
            ctx.agent
                .set_semantic_memory_store_for_test(store.clone() as Arc<dyn SemanticMemoryStore>)
                .map_err(|_| ())
                .expect("set store");
            Self {
                dir,
                ctx,
                store,
                member,
            }
        }

        async fn call(&self, mut input: Value) -> anyhow::Result<Value> {
            input["topic"] = json!("gone");
            if let Some(id) = self.member {
                input["project_id"] = json!(id);
            }
            Memory.call(input, &self.ctx).await
        }

        async fn write(&self) {
            let input = json!({ "action": "write", "content": "text" });
            self.call(input).await.unwrap();
        }

        async fn delete(&self) -> anyhow::Result<Value> {
            self.call(json!({ "action": "delete" })).await
        }

        fn file(&self) -> PathBuf {
            self.dir.path().join(".codescout/memories/gone.md")
        }

        /// The points under the key of the project that the calls name.
        async fn points(&self) -> usize {
            let keys = self.ctx.agent.checkout_keys(None, self.member);
            let keys = keys.await.unwrap();
            let listed = self.store.list(&keys.own, MemoryFilter::default());
            listed.await.unwrap().len()
        }
    }

    fn warnings(answer: &Value) -> Vec<&str> {
        assert_eq!(answer["status"], json!("ok"), "{answer}");
        let warnings = answer["warnings"].as_array().unwrap();
        warnings.iter().map(|w| w.as_str().unwrap()).collect()
    }

    #[tokio::test]
    async fn a_failed_point_delete_is_a_warning_whose_remedy_works() {
        let f = Fixture::new().await;
        f.write().await;
        assert_eq!(f.points().await, 1, "precondition: the write filed a point");

        f.store.down.store(true, Ordering::SeqCst);
        let answer = f.delete().await.unwrap();

        assert!(!f.file().exists(), "the file is deleted all the same");
        assert_eq!(f.points().await, 1, "precondition: the point stayed");
        let warnings = warnings(&answer);
        assert_eq!(warnings.len(), 1, "{answer}");
        for part in [
            "'gone'",
            "delete the point: disk on fire",
            "repeat this delete",
        ] {
            assert!(warnings[0].contains(part), "no `{part}` in: {answer}");
        }

        f.store.down.store(false, Ordering::SeqCst);
        assert_eq!(f.delete().await.unwrap(), json!("ok"));
        assert_eq!(f.points().await, 0, "the repeated delete removes the point");
    }

    #[tokio::test]
    async fn a_delete_that_removes_the_point_answers_plain_ok() {
        let f = Fixture::new().await;
        f.write().await;

        assert_eq!(f.delete().await.unwrap(), json!("ok"));

        assert!(!f.file().exists());
        assert_eq!(f.points().await, 0);
    }

    /// While main holds a copy, a worktree's repeated delete is refused, so the remedy is another.
    #[tokio::test]
    async fn the_remedy_in_a_worktree_works_while_main_holds_a_copy() {
        let f = Fixture::new().await;
        let main = tempdir().unwrap();
        let main_memories = main.path().join(".codescout").join("memories");
        seed(&main_memories, "gone", "# main");
        make_linked_worktree_of(f.dir.path(), main.path());
        f.write().await;
        assert_eq!(f.points().await, 1, "precondition: the write filed a point");

        f.store.down.store(true, Ordering::SeqCst);
        let answer = f.delete().await.unwrap();

        assert!(!f.file().exists());
        let both = warnings(&answer);
        assert_eq!(both.len(), 2, "{answer}");
        assert!(both[0].contains("still holds a copy"), "{answer}");
        assert!(both[1].contains("disk on fire"), "{answer}");
        assert!(both[1].contains("write the topic here"), "{answer}");
        assert!(!both[1].contains("repeat this delete"), "{answer}");

        f.store.down.store(false, Ordering::SeqCst);
        f.delete().await.expect_err("main alone holds the topic");
        f.write().await;
        let healed = f.delete().await.unwrap();
        assert_eq!(warnings(&healed).len(), 1, "main's copy only: {healed}");
        assert_eq!(f.points().await, 0, "write, then delete, removes the point");
    }

    /// A member whose own layout also holds the topic: the delete says that this copy stays, and a
    /// repeated delete is refused there too.
    #[tokio::test]
    async fn a_member_delete_names_the_copy_of_its_other_layout() {
        let (dir, root, mut ctx) = workspace_ctx_with_sub_project().await;
        // That fixture's agent has a store already, so a new one takes its place.
        ctx.agent = Agent::new(Some(root.clone())).await.unwrap();
        ctx.agent.set_code_search_for_test(
            Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
        );
        let f = Fixture::over(dir, ctx, Some("svc"));
        seed(&local_layout_dir(&root), "gone", "# own layout");
        f.write().await;
        assert_eq!(f.points().await, 1, "precondition: the write filed a point");

        f.store.down.store(true, Ordering::SeqCst);
        let answer = f.delete().await.unwrap();

        assert!(!ws_layout_dir(&root).join("gone.md").exists());
        let both = warnings(&answer);
        assert_eq!(both.len(), 2, "{answer}");
        let copy = local_layout_dir(&root).join("gone.md");
        let copy = crate::util::fs::to_forward_slash(&copy);
        assert!(both[0].contains(&copy), "{answer}");
        assert!(both[1].contains("disk on fire"), "{answer}");
        assert!(both[1].contains("write the topic here"), "{answer}");

        f.store.down.store(false, Ordering::SeqCst);
        f.delete()
            .await
            .expect_err("the other layout alone holds the topic");
        f.write().await;
        let healed = f.delete().await.unwrap();
        assert_eq!(warnings(&healed).len(), 1, "the copy only: {healed}");
        assert!(warnings(&healed)[0].contains(&copy), "{healed}");
        assert_eq!(f.points().await, 0, "write, then delete, removes the point");
    }

    /// A store that cannot be opened keeps its point too: Qdrant that is down fails here, before
    /// any delete is sent. A config that does not parse fails at the same step without a network.
    #[tokio::test]
    async fn a_store_that_cannot_be_opened_is_a_warning_too() {
        let (dir, ctx) = test_ctx_with_project_raw().await;
        seed(&dir.path().join(".codescout/memories"), "gone", "text");
        std::fs::write(dir.path().join(".codescout/project.toml"), "not toml [").unwrap();

        let input = json!({ "action": "delete", "topic": "gone" });
        let answer = Memory.call(input, &ctx).await.unwrap();

        assert!(!dir.path().join(".codescout/memories/gone.md").exists());
        let warnings = warnings(&answer);
        assert_eq!(warnings.len(), 1, "{answer}");
        // Not the cause: it differs between the builds and the backends.
        assert!(warnings[0].contains("index point failed"), "{answer}");
    }

    /// A private topic has no point, so the state of the store does not concern it.
    #[tokio::test]
    async fn a_private_delete_does_not_touch_the_store() {
        let f = Fixture::new().await;
        f.store.down.store(true, Ordering::SeqCst);
        let args = |action: &str| json!({ "action": action, "topic": "gone", "content": "text", "private": true });
        Memory.call(args("write"), &f.ctx).await.unwrap();

        let answer = Memory.call(args("delete"), &f.ctx).await.unwrap();
        assert_eq!(answer, json!("ok"));
    }
}

/// A member that `workspace.toml` declares with an id that is not its `project.toml` name has two
/// memory keys: a server that starts in the member's directory uses the name, the workspace's server
/// and the CLI use the id. That is decided, and codescout names the fix (one name for both).
/// docs/boxes/quality/bugs/2026-12-29-a-declared-workspace-member-whose-id-differs-from-its.md
mod declared_member_whose_id_is_not_its_name {
    use super::*;
    use crate::cli::tool_ctx::lookup_tool_ctx;
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    use crate::retrieval::embedder::DenseEmbedder;

    const ID: &str = "declared-id";
    const NAME: &str = "name-on-disk";

    /// One store for every context, as Qdrant is.
    struct Machine {
        _dir: tempfile::TempDir,
        root: PathBuf,
        member: PathBuf,
        /// `None`: each context has the store that production gives it.
        store: Option<Arc<InMemorySemanticMemoryStore>>,
        owners: Option<crate::memory::checkout::NameOwners>,
    }

    /// The url is never contacted; it lets `codescout index --verify` build its client.
    fn project_toml(name: &str) -> String {
        format!(
            "[project]\nname = \"{name}\"\nlanguages = [\"markdown\"]\n\n\
             [embeddings]\nmodel = \"fixture-model\"\nurl = \"http://127.0.0.1:9/v1\"\n"
        )
    }

    impl Machine {
        fn new() -> Self {
            let dir = tempdir().unwrap();
            let root = std::fs::canonicalize(dir.path()).unwrap();
            let member = root.join("addon");
            // Its own repository, so each server keeps its topics in `<member>/.codescout`.
            std::fs::create_dir_all(member.join(".git")).unwrap();
            for (at, name) in [(&root, "home"), (&member, NAME)] {
                std::fs::create_dir_all(at.join(".codescout")).unwrap();
                std::fs::write(at.join(".codescout/project.toml"), project_toml(name)).unwrap();
            }
            std::fs::write(
                crate::config::workspace::workspace_config_path(&root),
                format!(
                    "[workspace]\nname = \"home\"\n\n\
                     [[project]]\nid = \"{ID}\"\nroot = \"addon\"\nlanguages = [\"python\"]\n"
                ),
            )
            .unwrap();
            Self {
                _dir: dir,
                root,
                member,
                store: Some(Arc::new(InMemorySemanticMemoryStore::new())),
                owners: None,
            }
        }

        fn isolated(&self, ctx: ToolContext) -> ToolContext {
            if let Some(owners) = &self.owners {
                ctx.agent.memory_name_owners.set(owners.clone()).unwrap();
            }
            ctx.agent.set_code_search_for_test(
                Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
            );
            ctx.agent
                .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
                .map_err(|_| ())
                .expect("set embedder");
            if let Some(store) = &self.store {
                ctx.agent
                    .set_semantic_memory_store_for_test(
                        store.clone() as Arc<dyn SemanticMemoryStore>
                    )
                    .map_err(|_| ())
                    .expect("set store");
            }
            ctx
        }

        /// What the CLI and the dashboard build for `root`.
        async fn cli(&self, root: &std::path::Path) -> ToolContext {
            self.isolated(lookup_tool_ctx(root).await.unwrap())
        }

        /// An MCP server that starts in `root`.
        async fn server(&self, root: &std::path::Path) -> ToolContext {
            let mut ctx = lookup_tool_ctx(root).await.unwrap();
            ctx.agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
            self.isolated(ctx)
        }

        async fn points(&self, key: &str) -> usize {
            let store = self.store.as_ref().unwrap();
            let listed = store.list(key, MemoryFilter::default());
            listed.await.unwrap().len()
        }

        fn file(&self) -> PathBuf {
            self.member.join(".codescout/memories/gotchas.md")
        }
    }

    async fn call(ctx: &ToolContext, input: Value) -> Value {
        Memory.call(input, ctx).await.unwrap()
    }

    fn write(text: &str) -> Value {
        json!({ "action": "write", "topic": "gotchas", "content": text })
    }

    fn delete() -> Value {
        json!({ "action": "delete", "topic": "gotchas" })
    }

    fn by_id(mut input: Value) -> Value {
        input["project_id"] = json!(ID);
        input
    }

    // mutation: skip the look under the other name in `remove_cross_embedded_memory`.
    #[tokio::test]
    async fn a_delete_by_id_names_the_point_under_the_other_name_and_how_to_remove_it() {
        let m = Machine::new();
        for from_cli in [true, false] {
            call(&m.server(&m.member).await, write("text")).await;
            assert!(m.file().exists());

            let answer = if from_cli {
                call(&m.cli(&m.member).await, delete()).await
            } else {
                call(&m.server(&m.root).await, by_id(delete())).await
            };

            assert!(!m.file().exists());
            assert_eq!((m.points(NAME).await, m.points(ID).await), (1, 0));
            assert_eq!(answer["status"], "ok", "{answer}");
            let warnings = answer["warnings"].as_array().unwrap();
            assert_eq!(warnings.len(), 1, "{answer}");
            let warning = warnings[0].as_str().unwrap();
            // The CLI has opened the member itself, by its id, so a pin there finds the id again.
            let there = match from_cli {
                true => format!("in a server started in {}", m.member.display()),
                false => format!("workspace=\"{}\"", m.member.display()),
            };
            let edit = format!("set `name = \"{ID}\"`");
            for part in [NAME, "gotchas", there.as_str(), edit.as_str()] {
                assert!(warning.contains(part), "{part}: {warning}");
            }

            // The call that the warning names removes the point.
            let mut there = m.server(&m.member).await;
            if !from_cli {
                there = m.server(&m.root).await;
                there.workspace_override = Some(m.member.clone());
            }
            assert_eq!(call(&there, delete()).await, json!("ok"));
            assert_eq!((m.points(NAME).await, m.points(ID).await), (0, 0));
        }
    }

    #[tokio::test]
    async fn a_delete_by_id_with_nothing_under_the_other_name_answers_ok() {
        let m = Machine::new();
        let workspace = m.server(&m.root).await;
        let other = json!({ "action": "write", "topic": "other", "content": "stays" });
        call(&m.server(&m.member).await, other).await;
        call(&workspace, by_id(write("text"))).await;

        assert_eq!(call(&workspace, by_id(delete())).await, json!("ok"));
        assert_eq!((m.points(NAME).await, m.points(ID).await), (1, 0));
    }

    #[tokio::test]
    async fn two_servers_file_one_topic_under_two_keys() {
        let m = Machine::new();
        let workspace = m.server(&m.root).await;
        call(&workspace, by_id(write("from the workspace"))).await;
        assert!(m.file().exists(), "both servers write this one file");

        call(&m.server(&m.member).await, write("from the member")).await;

        assert_eq!(
            std::fs::read_to_string(m.file()).unwrap(),
            "from the member"
        );
        assert_eq!((m.points(NAME).await, m.points(ID).await), (1, 1));
        let search = by_id(json!({ "action": "read", "query": "anything" }));
        let found = call(&workspace, search).await;
        assert_eq!(found["results"][0]["content"], "from the workspace");
    }

    /// The fix that the note of `codescout index --verify` names.
    #[tokio::test]
    async fn a_member_whose_name_is_made_its_id_has_one_key() {
        let m = Machine::new();
        call(&m.server(&m.member).await, write("old")).await;
        std::fs::write(m.member.join(".codescout/project.toml"), project_toml(ID)).unwrap();

        let workspace = m.server(&m.root).await;
        call(&workspace, by_id(write("from the workspace"))).await;
        call(&m.server(&m.member).await, write("from the member")).await;

        let old_and_one = (m.points(NAME).await, m.points(ID).await);
        assert_eq!(old_and_one, (1, 1), "the point under the old name stays");
        let search = by_id(json!({ "action": "read", "query": "anything" }));
        let found = call(&workspace, search).await;
        let results = found["results"].as_array().unwrap();
        assert_eq!(results.len(), 1, "{found}");
        assert_eq!(results[0]["content"], "from the member");
        assert_eq!(
            call(&m.cli(&m.member).await, delete()).await,
            json!("ok"),
            "one name, so no second place to look"
        );
        assert_eq!((m.points(NAME).await, m.points(ID).await), (1, 0));
    }

    /// The workspace is a linked worktree and the member is a part of it: both keys end in `@wt`,
    /// which is no difference between the names.
    // mutation: return `None` for every path of a linked worktree in `TwoNames::of`.
    #[tokio::test]
    async fn a_member_in_a_linked_worktree_is_told_of_its_two_names_only() {
        for name in [NAME, ID] {
            let m = Machine::new();
            std::fs::remove_dir_all(m.member.join(".git")).unwrap();
            std::fs::write(m.member.join(".codescout/project.toml"), project_toml(name)).unwrap();
            let main = tempdir().unwrap();
            make_linked_worktree_of(&m.root, main.path());
            // Main's copy is not in the way: a server in the member does not read it.
            let main_topics = main.path().join("addon/.codescout/memories");
            seed(&main_topics, "gotchas", "# main");
            let own_key = format!("{name}@wt");
            call(&m.server(&m.member).await, write("text")).await;
            assert_eq!(m.points(&own_key).await, 1, "the control: a worktree's key");

            let answer = call(&m.cli(&m.member).await, delete()).await;
            if name == ID {
                assert_eq!(answer, json!("ok"));
                assert_eq!(m.points(&own_key).await, 0);
                continue;
            }
            assert_eq!(answer["warnings"].as_array().unwrap().len(), 1, "{answer}");
            let warning = answer["warnings"][0].as_str().unwrap();
            let file = m.member.join(".codescout/project.toml");
            for part in [
                format!("as `{NAME}`"),
                format!("in a server started in {}", m.member.display()),
                format!("`name = \"{ID}\"` under `[project]` in {}", file.display()),
            ] {
                assert!(warning.contains(&part), "{part}: {warning}");
            }
            assert_eq!(m.points(&own_key).await, 1);

            // The call that the warning names removes the point.
            let there = m.server(&m.member).await;
            assert_eq!(call(&there, delete()).await, json!("ok"));
            assert_eq!(m.points(&own_key).await, 0);

            // Git does not carry an ignored `workspace.toml` into the worktree. The workspace's
            // server reads main's, so it warns there too.
            call(&there, write("again")).await;
            std::fs::remove_file(m.file()).unwrap();
            std::fs::remove_dir_all(&main_topics).unwrap();
            let config = crate::config::workspace::workspace_config_path;
            std::fs::create_dir_all(main.path().join(".codescout")).unwrap();
            std::fs::rename(config(&m.root), config(main.path())).unwrap();
            let answer = call(&m.server(&m.root).await, by_id(delete())).await;
            let warning = answer["warnings"][0].as_str().unwrap_or_default();
            assert!(warning.contains(&format!("as `{NAME}`")), "{answer}");
        }
    }

    /// Another directory owns `NAME`, so its point is not this member's, and a server here files
    /// under a key of its own.
    // mutation: look under the bare name in `Agent::server_at_holds_topic`.
    #[tokio::test]
    async fn a_delete_by_id_does_not_name_a_point_of_another_owner_of_the_name() {
        use crate::memory::checkout::{checkout_keys, NameOwners};
        let mut m = Machine::new();
        let owners = NameOwners {
            memory: m.root.join("owners"),
            index: None,
        };
        m.owners = Some(owners.clone());
        let owner = m.root.join("owner");
        std::fs::create_dir_all(owner.join(".codescout")).unwrap();
        std::fs::write(owner.join(".codescout/project.toml"), project_toml(NAME)).unwrap();
        call(&m.server(&owner).await, write("of the owner")).await;
        let key =
            |root: &std::path::Path| checkout_keys(root, NAME.into(), Some(owners.clone())).own;
        assert_eq!(key(&owner), NAME);
        let split = key(&m.member);
        assert_ne!(split, NAME);

        let workspace = m.server(&m.root).await;
        call(&workspace, by_id(write("text"))).await;
        assert_eq!(call(&workspace, by_id(delete())).await, json!("ok"));

        call(&m.server(&m.member).await, write("of the member")).await;
        assert_eq!(m.points(&split).await, 1);
        let answer = call(&workspace, by_id(delete())).await;
        assert_eq!(answer["warnings"].as_array().unwrap().len(), 1, "{answer}");
        assert_eq!(m.points(NAME).await, 1);
    }

    /// Under sqlite-vec the workspace's server and the member's have a store each, so a point can
    /// stay there with two names and with one.
    // mutation: read `semantic_memory_store_for(pin)` in `Agent::server_at_holds_topic`.
    #[cfg(not(feature = "server-stack"))]
    #[tokio::test]
    async fn a_delete_by_id_names_a_point_in_the_store_of_the_members_directory() {
        for name in [NAME, ID] {
            let mut m = Machine::new();
            m.store = None;
            std::fs::write(m.member.join(".codescout/project.toml"), project_toml(name)).unwrap();
            call(&m.server(&m.member).await, write("text")).await;
            let workspace = m.server(&m.root).await;

            let answer = call(&workspace, by_id(delete())).await;
            let warnings = answer["warnings"].as_array().unwrap();
            assert_eq!(warnings.len(), 1, "{name}: {answer}");
            let warning = warnings[0].as_str().unwrap();
            assert_eq!(warning.contains("set `name"), name == NAME, "{warning}");

            let mut pinned = m.server(&m.root).await;
            pinned.workspace_override = Some(m.member.clone());
            assert_eq!(call(&pinned, delete()).await, json!("ok"));
            assert_eq!(call(&workspace, by_id(delete())).await, json!("ok"));
        }
    }

    /// A pin at the workspace root means the project that the session is focused on there, so the
    /// pinned call would delete the member's topic, not the root's.
    // mutation: make `pin_finds_it` true in `remove_cross_embedded_memory`.
    #[cfg(not(feature = "server-stack"))]
    #[tokio::test]
    async fn a_delete_of_the_roots_topic_from_a_focused_member_names_no_pinned_call() {
        let mut m = Machine::new();
        m.store = None;
        call(&m.server(&m.root).await, write("of the root")).await;
        let ctx = m.server(&m.root).await;
        let id = ctx
            .agent
            .inner
            .read()
            .await
            .default_workspace()
            .unwrap()
            .focused
            .clone();
        ctx.agent.activate_within_workspace(ID).await.unwrap();

        let mut input = delete();
        input["project_id"] = json!(id);
        let answer = call(&ctx, input).await;

        let warning = answer["warnings"][0].as_str().unwrap();
        assert!(!warning.contains("workspace=\""), "{warning}");
        assert!(
            warning.contains(&format!("a server started in {}", m.root.display())),
            "{warning}"
        );
        assert_eq!(call(&m.server(&m.root).await, delete()).await, json!("ok"));
    }

    /// A server with `--locked-project` drops `workspace=`, so the pinned call would delete the
    /// topic of the project it is locked to.
    // mutation: drop the lock from `pin_finds_it`.
    #[tokio::test]
    async fn a_delete_in_a_locked_server_names_no_pinned_call() {
        let m = Machine::new();
        call(&m.server(&m.member).await, write("text")).await;
        let workspace = m.server(&m.root).await;

        let answer = crate::tools::invocation_context::scope_locked_project(
            Some(m.root.clone()),
            call(&workspace, by_id(delete())),
        )
        .await;

        let warning = answer["warnings"][0].as_str().unwrap();
        assert!(!warning.contains("workspace=\""), "{warning}");
        assert!(warning.contains("in a server started in"), "{warning}");
    }

    /// A member's database that cannot be read does not keep the point of this call.
    #[cfg(not(feature = "server-stack"))]
    #[tokio::test]
    async fn a_failed_look_in_the_members_store_is_said_and_the_delete_is_done() {
        let mut m = Machine::new();
        m.store = None;
        let workspace = m.server(&m.root).await;
        call(&workspace, by_id(write("text"))).await;
        let found = || async {
            let search = by_id(json!({ "action": "read", "query": "anything" }));
            let found = call(&workspace, search).await;
            found["results"].as_array().map_or(0, Vec::len)
        };
        assert_eq!(found().await, 1);
        let dir = m.member.join(".codescout/embeddings");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{NAME}.memories.db")), "not a database").unwrap();

        let answer = call(&workspace, by_id(delete())).await;
        let warning = answer["warnings"][0].as_str().unwrap();
        assert!(
            warning.contains("the look for one of 'gotchas' there failed"),
            "{warning}"
        );
        assert_eq!(found().await, 0);
    }

    // mutation: leave `two_names` out of the report of `IndexVerify`.
    #[cfg(all(feature = "remote-embed", not(feature = "server-stack")))]
    #[tokio::test]
    async fn verify_names_the_fix_of_a_member_with_two_names() {
        let m = Machine::new();
        let verify = |ctx| async move {
            let tool = crate::tools::semantic::IndexVerify;
            tool.call(json!({}), &ctx).await.unwrap()
        };
        let report = verify(m.cli(&m.member).await).await;
        let note = report["two_names"].as_str().unwrap();
        assert!(note.contains(&format!("name = \"{ID}\"")), "{note}");

        let report = verify(m.cli(&m.root).await).await;
        assert!(report.get("two_names").is_none(), "{report}");

        // In a linked worktree too, and there also not when the names agree.
        std::fs::remove_dir_all(m.member.join(".git")).unwrap();
        let main = tempdir().unwrap();
        make_linked_worktree_of(&m.root, main.path());
        for (name, told) in [(NAME, true), (ID, false)] {
            std::fs::write(m.member.join(".codescout/project.toml"), project_toml(name)).unwrap();
            let report = verify(m.cli(&m.member).await).await;
            assert_eq!(report.get("two_names").is_some(), told, "{report}");
        }
    }
}

#[tokio::test]
async fn memory_write_private_not_cross_embedded() {
    // Private memories should not attempt cross-embedding
    let (_dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let result = tool
            .call(
                json!({ "action": "write", "topic": "secret", "content": "private data", "private": true }),
                &ctx,
            )
            .await
            .unwrap();
    assert_eq!(result, json!("ok"));
}

#[tokio::test]
async fn write_creates_anchor_sidecar() {
    let (dir, ctx) = test_ctx_with_project().await;

    // Create a source file in the temp project
    std::fs::create_dir_all(dir.path().join("src/tools")).unwrap();
    std::fs::write(dir.path().join("src/tools/mod.rs"), "pub fn tool() {}").unwrap();

    let input = json!({
        "action": "write",
        "topic": "architecture",
        "content": "## Tools\nThe tool trait lives in `src/tools/mod.rs`."
    });
    let result = Memory.call(input, &ctx).await.unwrap();
    assert_memory_write_ok(&result);

    // Check sidecar was created
    let sidecar = dir
        .path()
        .join(".codescout/memories/architecture.anchors.toml");
    assert!(sidecar.exists(), "anchor sidecar should be created");
    let af = crate::memory::anchors::read_anchor_file(&sidecar).unwrap();
    assert_eq!(af.anchors.len(), 1);
    assert_eq!(af.anchors[0].path, "src/tools/mod.rs");
}

#[tokio::test]
async fn refresh_anchors_clears_staleness() {
    let (dir, ctx) = test_ctx_with_project().await;
    let memories_dir = dir.path().join(".codescout/memories");
    std::fs::create_dir_all(&memories_dir).unwrap();
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "v1").unwrap();

    // Write memory to create sidecar
    Memory
        .call(
            json!({
                "action": "write",
                "topic": "test-topic",
                "content": "References `src/a.rs`."
            }),
            &ctx,
        )
        .await
        .unwrap();

    // Modify file to make it stale
    std::fs::write(dir.path().join("src/a.rs"), "v2").unwrap();

    // Verify stale
    let af =
        crate::memory::anchors::read_anchor_file(&memories_dir.join("test-topic.anchors.toml"))
            .unwrap();
    let report = crate::memory::anchors::check_path_staleness(dir.path(), &af).unwrap();
    assert!(!report.is_fresh());

    // Refresh anchors
    let result = Memory
        .call(
            json!({
                "action": "refresh_anchors",
                "topic": "test-topic"
            }),
            &ctx,
        )
        .await
        .unwrap();
    // The file was changed above, so the answer names it.
    assert_eq!(result["status"], "ok", "{result}");
    assert_eq!(result["rehashed_changed"], json!(["src/a.rs"]), "{result}");

    // Verify fresh
    let af =
        crate::memory::anchors::read_anchor_file(&memories_dir.join("test-topic.anchors.toml"))
            .unwrap();
    let report = crate::memory::anchors::check_path_staleness(dir.path(), &af).unwrap();
    assert!(report.is_fresh());
}

/// The existence check read the raw topic, while every other step sanitizes it: a `..` topic passed
/// on a file outside the memories.
// mutation: join the raw topic to the memories dir again.
#[tokio::test]
async fn refresh_anchors_looks_for_the_topic_inside_the_memories_only() {
    let (dir, ctx) = test_ctx_with_project().await;
    let memories_dir = dir.path().join(".codescout/memories");
    std::fs::create_dir_all(&memories_dir).unwrap();
    std::fs::write(dir.path().join(".codescout/outside.md"), "x").unwrap();
    std::fs::write(memories_dir.join("inside.md"), "x").unwrap();
    let refresh = |topic: &'static str| {
        Memory.call(json!({ "action": "refresh_anchors", "topic": topic }), &ctx)
    };
    let refused = refresh("../outside").await.unwrap_err().to_string();
    assert!(refused.contains("not found"), "{refused}");
    refresh("inside").await.unwrap();

    // The store keeps `v1.2` as `v1.md`, and the check looked for `v1.2.md`.
    for input in [
        json!({ "action": "write", "topic": "v1.2", "content": "x" }),
        json!({ "action": "reviewed", "topic": "v1.2" }),
    ] {
        Memory.call(input, &ctx).await.unwrap();
    }
}

#[tokio::test]
async fn memory_write_routes_to_project_dir() {
    use crate::agent::Agent;
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let root = dir.path();

    // Multi-project structure: root gradle project + mcp-server sub-project
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let mcp = root.join("mcp-server");
    std::fs::create_dir_all(&mcp).unwrap();
    std::fs::write(mcp.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();
    // .codescout dir needed for Agent::new
    std::fs::create_dir_all(root.join(".codescout")).unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let lsp: Arc<dyn crate::lsp::LspProvider> = crate::lsp::LspManager::new_arc();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // Network-free stubs, installed before any tool call can trigger ambient
    // resolution — this test's "write" actions succeed, which reaches the
    // best-effort semantic-anchor side effect in Memory::call; without this,
    // it silently cross-embeds into whatever real embedder/store the
    // ambient environment resolves. See test_ctx_with_project's doc comment.
    // The code-search override is a THIRD, separate resolution path (see
    // test_ctx_with_project_raw's doc comment) that neither the embedder nor
    // the store seam covers.
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    ctx.agent
        .set_semantic_memory_store_for_test(
            Arc::new(InMemorySemanticMemoryStore::new()) as Arc<dyn SemanticMemoryStore>
        )
        .map_err(|_| ())
        .expect("set store");
    ctx.agent.set_code_search_for_test(
        Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
    );

    // Write memory to mcp-server project
    Memory
        .call(
            json!({
                "action": "write",
                "topic": "conventions",
                "content": "Use camelCase",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();

    // File should be in per-project dir
    let project_mem_path = root.join(".codescout/projects/mcp-server/memories/conventions.md");
    assert!(
        project_mem_path.exists(),
        "memory should be in per-project dir: {project_mem_path:?}"
    );

    // Write memory with no project param — resolves to workspace root dir
    Memory
        .call(
            json!({
                "action": "write",
                "topic": "root-conventions",
                "content": "Use Kotlin idioms"
            }),
            &ctx,
        )
        .await
        .unwrap();

    // Root memory in workspace-level dir
    let root_mem_path = root.join(".codescout/memories/root-conventions.md");
    assert!(
        root_mem_path.exists(),
        "root memory should be in workspace-level dir: {root_mem_path:?}"
    );

    // list scoped to mcp-server should only show conventions
    let list_result = Memory
        .call(
            json!({ "action": "list", "project_id": "mcp-server" }),
            &ctx,
        )
        .await
        .unwrap();
    let topics: Vec<&str> = list_result["topics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(topics, vec!["conventions"]);

    // read scoped to mcp-server
    let read_result = Memory
        .call(
            json!({ "action": "read", "topic": "conventions", "project_id": "mcp-server" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(read_result["content"], "Use camelCase");

    // delete scoped to mcp-server
    Memory
        .call(
            json!({ "action": "delete", "topic": "conventions", "project_id": "mcp-server" }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(!project_mem_path.exists(), "memory should be deleted");
}

/// Root gradle project plus a real `mcp-server` sub-project, so `project_ids()` is
/// non-empty and an unknown id is genuinely unknown rather than merely unlisted.
///
/// Worth noting why this fixture is needed: under the pre-fix code a BOGUS id also
/// resolved to `.codescout/projects/<id>/memories`, so
/// `memory_write_routes_to_project_dir`'s path assertion passes whether or not
/// `mcp-server` is actually discovered. The hint assertions below are the first
/// thing in the suite that can tell the difference.
async fn multi_project_ctx() -> (tempfile::TempDir, ToolContext) {
    let (dir, ctx, _store) = multi_project_ctx_with_store().await;
    (dir, ctx)
}

/// [`multi_project_ctx`] plus a handle on the in-memory semantic store, so a test can
/// assert WHICH project key a memory landed under, not merely that a write succeeded.
async fn multi_project_ctx_with_store() -> (
    tempfile::TempDir,
    ToolContext,
    std::sync::Arc<crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore>,
) {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let mcp = root.join("mcp-server");
    std::fs::create_dir_all(&mcp).unwrap();
    std::fs::write(mcp.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();
    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // Network-free stubs, installed before any tool call can trigger ambient
    // resolution — see test_ctx_with_project's doc comment. The code-search
    // override is a THIRD, separate resolution path (see
    // test_ctx_with_project_raw's doc comment) that neither the embedder nor
    // the store seam covers.
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    let store = Arc::new(InMemorySemanticMemoryStore::new());
    ctx.agent
        .set_semantic_memory_store_for_test(store.clone() as Arc<dyn SemanticMemoryStore>)
        .map_err(|_| ())
        .expect("set store");
    ctx.agent.set_code_search_for_test(
        Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
    );
    (dir, ctx, store)
}

/// Points the store holds for `project_id`, whatever their bucket.
async fn points_under(
    store: &crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore,
    project_id: &str,
) -> usize {
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};
    store
        .list(project_id, MemoryFilter::default())
        .await
        .unwrap()
        .len()
}

/// The `memory` tool takes `project_id` to scope a call to a workspace project. The file
/// write honors it; the cross-embed read the FOCUSED project's name instead, so a member's
/// memory was filed under another project's key.
/// docs/issues/archive/2026-10-29-memory-write-with-a-project-id-cross-embeds-under-the-focused-project-not-the-named-one.md
#[tokio::test]
async fn a_write_with_a_project_id_cross_embeds_under_the_named_project() {
    let (_dir, ctx, store) = multi_project_ctx_with_store().await;
    let focused = ctx
        .agent
        .with_project(|p| Ok(p.config.project.name.clone()))
        .await
        .unwrap();
    assert_ne!(focused, "mcp-server", "test setup: the focus is the root");

    Memory
        .call(
            json!({
                "action": "write",
                "topic": "conventions",
                "content": "Use camelCase",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        points_under(&store, "mcp-server").await,
        1,
        "the point must carry the named project's key"
    );
    assert_eq!(
        points_under(&store, &focused).await,
        0,
        "the point must NOT carry the focused project's key"
    );
}

#[tokio::test]
async fn a_delete_with_a_project_id_removes_the_named_projects_point() {
    let (_dir, ctx, store) = multi_project_ctx_with_store().await;
    let args = |action: &str| {
        json!({
            "action": action,
            "topic": "conventions",
            "content": "Use camelCase",
            "project_id": "mcp-server"
        })
    };
    Memory.call(args("write"), &ctx).await.unwrap();
    assert_eq!(
        points_under(&store, "mcp-server").await,
        1,
        "precondition: the write filed a point under the named project"
    );

    Memory.call(args("delete"), &ctx).await.unwrap();

    assert_eq!(
        points_under(&store, "mcp-server").await,
        0,
        "the delete must remove the point the write filed"
    );
}

#[tokio::test]
async fn remember_with_a_project_id_files_under_the_named_project() {
    let (_dir, ctx, store) = multi_project_ctx_with_store().await;

    Memory
        .call(
            json!({
                "action": "remember",
                "content": "The member builds with tsc",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(points_under(&store, "mcp-server").await, 1);
}
#[tokio::test]
async fn forget_with_a_project_id_removes_the_named_projects_point() {
    use crate::memory::semantic_store::{MemoryFilter, SemanticMemoryStore};

    let (_dir, ctx, store) = multi_project_ctx_with_store().await;
    Memory
        .call(
            json!({
                "action": "remember",
                "content": "The member builds with tsc",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();
    let hits = store
        .list("mcp-server", MemoryFilter::default())
        .await
        .unwrap();
    assert_eq!(
        hits.len(),
        1,
        "precondition: remember filed a point under the named project"
    );
    let id = hits[0].id.to_string();

    Memory
        .call(
            json!({ "action": "forget", "id": id, "project_id": "mcp-server" }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(
        points_under(&store, "mcp-server").await,
        0,
        "forget must remove the point from the project the call names, not the focused one"
    );
}
/// A memory filed for a member that was dormant at the time carries the member's id as its
/// key. Once the member is activated and focused, a call without `project_id` reads under its
/// `config.project.name`; the two must be the same string or the memory is stranded.
#[tokio::test]
async fn a_memory_filed_for_a_dormant_member_is_found_once_the_member_is_focused() {
    let (_dir, ctx, _store) = multi_project_ctx_with_store().await;
    Memory
        .call(
            json!({
                "action": "remember",
                "content": "The member builds with tsc",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();

    ctx.agent
        .activate_within_workspace("mcp-server")
        .await
        .unwrap();
    ctx.agent.switch_focus("mcp-server").await.unwrap();
    let out = Memory
        .call(json!({ "action": "recall", "query": "tsc" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        out["count"], 1,
        "the focused member must read the key the dormant filing used: {out}"
    );
}

/// `project_id` may name the root project by its workspace id while a member is focused. That
/// must file under the key the root uses when it is focused itself.
#[tokio::test]
async fn a_project_id_naming_the_root_files_under_the_roots_own_key() {
    let (_dir, ctx, _store) = multi_project_ctx_with_store().await;
    let root_id = ctx
        .agent
        .workspace_summary()
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.root == ".")
        .expect("the workspace lists its root project")
        .id;
    ctx.agent
        .activate_within_workspace("mcp-server")
        .await
        .unwrap();
    ctx.agent.switch_focus("mcp-server").await.unwrap();

    Memory
        .call(
            json!({
                "action": "remember",
                "content": "The root builds with gradle",
                "project_id": root_id
            }),
            &ctx,
        )
        .await
        .unwrap();
    ctx.agent.switch_focus(&root_id).await.unwrap();
    let out = Memory
        .call(json!({ "action": "recall", "query": "gradle" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        out["count"], 1,
        "the root, once focused, must read the key a project_id naming it filed under: {out}"
    );
}

#[tokio::test]
async fn recall_with_a_project_id_reads_the_named_projects_points() {
    let (_dir, ctx, _store) = multi_project_ctx_with_store().await;
    Memory
        .call(
            json!({
                "action": "remember",
                "content": "The member builds with tsc",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();

    let hits = Memory
        .call(
            json!({
                "action": "recall",
                "query": "how does the member build",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        hits.to_string().contains("The member builds with tsc"),
        "recall scoped to the member must find the member's memory: {hits}"
    );

    // The focused project (the root) holds no such memory: recall without a
    // `project_id` reads the focused project's key, and the memory was filed under the
    // member's. Without this half the test passes on the old code, where `remember` and
    // `recall` both ignored `project_id` and so agreed with each other.
    let unscoped = Memory
        .call(
            json!({ "action": "recall", "query": "how does the member build" }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        !unscoped.to_string().contains("The member builds with tsc"),
        "a recall without project_id must not return the member's memory: {unscoped}"
    );
}

#[tokio::test]
async fn memory_write_with_unknown_project_id_errors_and_leaves_no_directory() {
    let (dir, ctx) = multi_project_ctx().await;
    let phantom = dir.path().join(".codescout/projects/zz-not-a-project");

    let err = Memory
        .call(
            json!({
                "action": "write",
                "topic": "conventions",
                "content": "should never land",
                "project_id": "zz-not-a-project"
            }),
            &ctx,
        )
        .await
        .unwrap_err();

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("an unknown project_id is a correctable input mistake, not a bail");
    assert!(
        rec.message.contains("zz-not-a-project"),
        "message must name the offending id; got: {}",
        rec.message
    );
    let hint = rec
        .hint()
        .expect("expected Hint guidance listing the real ids");
    assert!(
        hint.contains("mcp-server"),
        "hint must list the workspace's real project ids; got: {hint}"
    );

    // The half a response-only test would miss. The error and the litter are
    // separate failures, and a fix could close one without the other.
    assert!(
        !phantom.exists(),
        "a rejected write must not create {phantom:?}"
    );
}

#[tokio::test]
async fn memory_read_with_unknown_project_id_says_no_such_project_not_no_topics() {
    let (dir, ctx) = multi_project_ctx().await;
    let phantom = dir.path().join(".codescout/projects/zz-not-a-project");

    let err = Memory
        .call(
            json!({ "action": "read", "topic": "conventions", "project_id": "zz-not-a-project" }),
            &ctx,
        )
        .await
        .unwrap_err();

    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("unknown project_id on read is also a correctable input mistake");
    assert!(
        rec.message.contains("zz-not-a-project"),
        "message must name the absent project; got: {}",
        rec.message
    );

    // The exact regression: a read against a non-existent project used to report
    // it as merely EMPTY — "no memory topics exist yet", available_topics: [] —
    // which a caller acts on. Absent and empty must not read the same.
    let combined = format!("{} {}", rec.message, rec.hint().unwrap_or_default());
    assert!(
        !combined.contains("no memory topics exist yet"),
        "a non-existent project must not be reported as empty; got: {combined}"
    );

    assert!(
        !phantom.exists(),
        "a rejected read must not create {phantom:?}"
    );
}

/// `project` is refused by name, and `project_id` still routes — both in one test.
///
/// **Renamed from `memory_write_accepts_project_alias_for_project_id`.** That test pinned an
/// UNDOCUMENTED alias: the schema advertised `project_id` alone while the runtime also
/// honoured `project`, accepted 2026-06-09 because the onboarding prompt taught that
/// spelling. The prompt surfaces now say `project_id` everywhere, so the alias had no
/// caller — and a param the schema does not advertise is unreachable to any agent reading
/// the tool list, which is the same defect the prompt fix was about, pointing the other way.
///
/// **The alias is refused rather than deleted, and that distinction is the point.** Simply
/// removing the `or_else` would have restored the ORIGINAL 2026-06-09 defect in its harder
/// direction — `project` silently dropped, the write misrouted to the focused project, and
/// a scoped-looking result that is not scoped. A refusal naming the right key cannot fail
/// that way.
///
/// **The control is not decoration.** Asserting only the refusal passes against a
/// `resolve_memory_dirs` that refuses everything; asserting only the routing passes against
/// one that ignores the key. Neither half alone discriminates.
///
/// docs/issues/archive/2026-09-02-activation-banner-names-a-project-param-symbols-does-not-have.md
#[tokio::test]
async fn memory_refuses_the_project_key_and_still_routes_project_id() {
    use crate::agent::Agent;
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let root = dir.path();

    // Multi-project: root gradle project + mcp-server sub-project.
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let mcp = root.join("mcp-server");
    std::fs::create_dir_all(&mcp).unwrap();
    // Substantive manifest: an empty `{}` is NOT enough for discovery to register
    // a project, so this fixture used to declare an `mcp-server` that did not
    // exist — and the assertions below passed anyway, because an unknown
    // project_id silently got its own `projects/<id>/memories` tree. Matching the
    // sibling fixture's content makes the sub-project real, so the routing control
    // below is tested against a project that is actually there.
    std::fs::write(mcp.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();
    std::fs::create_dir_all(root.join(".codescout")).unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let lsp: Arc<dyn crate::lsp::LspProvider> = crate::lsp::LspManager::new_arc();
    let ctx = ToolContext {
        agent,
        lsp,
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    // Network-free stubs, installed before any tool call can trigger ambient
    // resolution — the control write below succeeds, which reaches the best-effort
    // semantic-anchor side effect in Memory::call. See test_ctx_with_project's doc
    // comment. The code-search override is a THIRD, separate resolution path (see
    // test_ctx_with_project_raw's doc comment) that neither the embedder nor the
    // store seam covers.
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    ctx.agent
        .set_semantic_memory_store_for_test(
            Arc::new(InMemorySemanticMemoryStore::new()) as Arc<dyn SemanticMemoryStore>
        )
        .map_err(|_| ())
        .expect("set store");
    ctx.agent.set_code_search_for_test(
        Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
    );

    let project_mem_path = root.join(".codescout/projects/mcp-server/memories/conventions.md");
    let root_mem_path = root.join(".codescout/memories/conventions.md");

    // 1. `project` is refused, and the refusal names the key that works.
    let err = Memory
        .call(
            json!({
                "action": "write",
                "topic": "conventions",
                "content": "Use camelCase",
                "project": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap_err();
    let rec = err
        .downcast_ref::<crate::error::RecoverableError>()
        .expect("a wrong-but-close key is a correctable input mistake, not a bail");
    assert!(
        rec.message.contains("project_id"),
        "the refusal must name the key that works, or it teaches nothing: {}",
        rec.message
    );
    assert!(
        rec.hint().unwrap_or("").contains("mcp-server"),
        "the hint must carry the caller's own value back, so the retry is a copy rather \
         than a re-derivation: {:?}",
        rec.hint()
    );

    // 2. And nothing was written ANYWHERE. This is the assertion that separates a refusal
    //    from the 2026-06-09 defect it replaces: that bug's symptom was a write landing in
    //    the root dir, which a caller reading `ok` would never notice.
    assert!(!project_mem_path.exists(), "a refused call must not write");
    assert!(
        !root_mem_path.exists(),
        "a refused call must not misroute to the root memory dir either: {root_mem_path:?}"
    );

    // 3. Control: the advertised key still routes to the per-project dir, and not to root.
    //    Without this, every assertion above is satisfied by a function that refuses all input.
    Memory
        .call(
            json!({
                "action": "write",
                "topic": "conventions",
                "content": "Use camelCase",
                "project_id": "mcp-server"
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        project_mem_path.exists(),
        "project_id= must route to the per-project dir: {project_mem_path:?}"
    );
    assert!(
        !root_mem_path.exists(),
        "project_id= must NOT misroute to the root memory dir: {root_mem_path:?}"
    );

    let read_result = Memory
        .call(
            json!({ "action": "read", "topic": "conventions", "project_id": "mcp-server" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(read_result["content"], "Use camelCase");
}

#[tokio::test]
async fn memory_read_sections_filter_integration() {
    let (_dir, ctx) = test_ctx_with_project().await;

    // Write a multi-section memory
    let content =
        "# Lang Patterns\n\nIntro.\n\n### Rust\n\nRust stuff.\n\n### TypeScript\n\nTS stuff.\n";
    Memory
        .call(
            json!({ "action": "write", "topic": "language-patterns", "content": content }),
            &ctx,
        )
        .await
        .unwrap();

    // Filter to Rust only
    let result = Memory
        .call(
            json!({ "action": "read", "topic": "language-patterns", "sections": ["Rust"] }),
            &ctx,
        )
        .await
        .unwrap();
    let text = result["content"].as_str().unwrap();
    assert!(text.contains("### Rust"), "should contain Rust section");
    assert!(text.contains("Rust stuff."));
    assert!(
        !text.contains("### TypeScript"),
        "should not contain TypeScript"
    );
    assert!(text.contains("# Lang Patterns"), "should contain preamble");

    // Empty sections array → full content (same as omitting the param)
    let result = Memory
        .call(
            json!({ "action": "read", "topic": "language-patterns", "sections": [] }),
            &ctx,
        )
        .await
        .unwrap();
    let text = result["content"].as_str().unwrap();
    assert!(
        text.contains("### Rust") && text.contains("### TypeScript"),
        "empty sections = full content"
    );

    // Unknown section → RecoverableError; hint lists available sections.
    // Tool::call returns Err(RecoverableError) directly — route_tool_error is
    // only invoked by the MCP server, not in unit tests.
    let err = Memory
        .call(
            json!({ "action": "read", "topic": "language-patterns", "sections": ["Go"] }),
            &ctx,
        )
        .await
        .unwrap_err();
    let rec = err
        .downcast_ref::<RecoverableError>()
        .expect("should be RecoverableError");
    let hint = rec.hint().unwrap_or("");
    assert!(
        hint.contains("Rust") && hint.contains("TypeScript"),
        "hint should list available sections: {hint}"
    );

    // Partial match → content + missing list
    let result = Memory
        .call(
            json!({ "action": "read", "topic": "language-patterns", "sections": ["Rust", "Go"] }),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        result["content"].as_str().is_some(),
        "matched sections should be in content"
    );
    let missing = result["missing"]
        .as_array()
        .expect("missing field should be present");
    assert_eq!(missing, &[json!("Go")]);
}

#[tokio::test]
async fn memory_read_sections_string_coerced() {
    let (_dir, ctx) = test_ctx_with_project().await;

    let content =
        "# Lang Patterns\n\nIntro.\n\n### Rust\n\nRust stuff.\n\n### TypeScript\n\nTS stuff.\n";
    Memory
        .call(
            json!({ "action": "write", "topic": "lang-coerce-test", "content": content }),
            &ctx,
        )
        .await
        .unwrap();

    // Simulate MCP client that stringifies array params
    let result = Memory
        .call(
            json!({ "action": "read", "topic": "lang-coerce-test", "sections": "[\"Rust\"]" }),
            &ctx,
        )
        .await
        .unwrap();
    let text = result["content"].as_str().unwrap();
    assert!(text.contains("### Rust"), "should contain Rust section");
    assert!(
        !text.contains("### TypeScript"),
        "should not contain TypeScript"
    );
}

#[tokio::test]
async fn memory_read_sections_filter_private_integration() {
    let (_dir, ctx) = test_ctx_with_project().await;

    // Write a private multi-section memory
    let content = "### Rust\n\nRust stuff.\n\n### Python\n\nPython stuff.\n";
    Memory
        .call(
            json!({ "action": "write", "topic": "lang", "content": content, "private": true }),
            &ctx,
        )
        .await
        .unwrap();

    // Filtering applies in the private branch too
    let result = Memory
        .call(
            json!({ "action": "read", "topic": "lang", "sections": ["Rust"], "private": true }),
            &ctx,
        )
        .await
        .unwrap();
    let text = result["content"].as_str().unwrap();
    assert!(text.contains("### Rust"), "should contain Rust");
    assert!(!text.contains("### Python"), "should not contain Python");
}

// ─── read-union across a sub-project's two memory layouts ────────────────────
//
// A sub-project has two memory directories and always has had:
//   `<ws>/.codescout/projects/<id>/memories`  — `Workspace::memory_dir_for_project`
//   `<ws>/<rel>/.codescout/memories`          — `MemoryStore::open(project.root)`
// Reads now union both; writes still target the first alone.
//
// docs/issues/archive/2026-07-07-memory-tool-hides-project-memories-after-workspace-activate.md

/// Two-project workspace (`test` at the root, `svc` beneath it), with the
/// semantic store and embedder isolated exactly as `test_ctx_with_project` does —
/// a workspace fixture must not become the ambient-resolution hole that
/// `docs/issues/archive/2026-08-26-test-fixtures-write-into-the-live-memories-collection.md`
/// closed.
async fn workspace_ctx_with_sub_project() -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
    use crate::memory::semantic_store::SemanticMemoryStore;
    use crate::retrieval::embedder::DenseEmbedder;
    use std::sync::Arc;

    let dir = tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("build.gradle.kts"), "").unwrap();
    let svc = root.join("svc");
    std::fs::create_dir_all(&svc).unwrap();
    std::fs::write(svc.join("package.json"), r#"{"scripts":{"build":"tsc"}}"#).unwrap();

    let codescout = root.join(".codescout");
    std::fs::create_dir_all(&codescout).unwrap();
    std::fs::write(
        codescout.join("workspace.toml"),
        r#"
[workspace]
name = "test"

[[project]]
id = "test"
root = "."
languages = ["kotlin"]

[[project]]
id = "svc"
root = "svc"
languages = ["typescript"]
"#,
    )
    .unwrap();
    std::fs::write(
        codescout.join("project.toml"),
        "[project]\nname = \"test\"\nlanguages = [\"kotlin\"]\n",
    )
    .unwrap();

    let agent = Agent::new(Some(root.to_path_buf())).await.unwrap();
    let ctx = ToolContext {
        agent,
        lsp: lsp(),
        output_buffer: std::sync::Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: std::sync::Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: std::sync::Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    ctx.agent
        .set_memory_embedder_for_test(Arc::new(FixedEmbedder) as Arc<dyn DenseEmbedder>)
        .map_err(|_| ())
        .expect("set embedder");
    ctx.agent
        .set_semantic_memory_store_for_test(
            Arc::new(InMemorySemanticMemoryStore::new()) as Arc<dyn SemanticMemoryStore>
        )
        .map_err(|_| ())
        .expect("set store");
    // The code-search override is a THIRD, separate resolution path (see
    // test_ctx_with_project_raw's doc comment) that neither the embedder nor
    // the store seam above covers.
    ctx.agent.set_code_search_for_test(
        Arc::new(NoCodeSearch) as Arc<dyn crate::retrieval::search::CodeChunkSearch>
    );
    // CANONICALISED, and handing it back is what makes the callers' path assertions
    // portable. `Agent::new` canonicalises the root it is given, so every path
    // `resolve_memory_dirs` returns is already normalised while `dir.path()` is not.
    //
    // On Linux the two spellings coincide, so the difference is invisible to the local
    // gate. On macOS the temp dir resolves /var -> /private/var; on Windows
    // canonicalisation adds the `\\?\` verbatim prefix AND expands the `RUNNER~1` 8.3
    // short name. Comparing a resolved path against a raw `dir.path()` therefore passes
    // here and fails on both other platforms — it did, on six lanes, for five days
    // (CI run 33404896131).
    //
    // Returned rather than left to each test to remember: two of the six callers compare
    // paths today, and a seventh written from this fixture would reintroduce the bug with
    // nothing local able to catch it.
    let canonical_root = std::fs::canonicalize(dir.path()).expect("canonicalise temp root");
    (dir, canonical_root, ctx)
}

/// The write target for sub-project `svc`.
fn ws_layout_dir(root: &std::path::Path) -> std::path::PathBuf {
    root.join(".codescout")
        .join("projects")
        .join("svc")
        .join("memories")
}

/// The project-local layout for sub-project `svc`.
fn local_layout_dir(root: &std::path::Path) -> std::path::PathBuf {
    root.join("svc").join(".codescout").join("memories")
}

fn seed(dir: &std::path::Path, topic: &str, body: &str) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join(format!("{topic}.md")), body).unwrap();
}

/// `memory(action="list")` reports BOTH of a sub-project's memory layouts.
///
/// Before the union each surface saw one directory, so a project holding topics
/// in the other one was reported as empty — measured on a real 12-sub-project
/// workspace where 53 memories sat project-local and the workspace tree held 0.
#[tokio::test]
async fn memory_list_unions_both_layouts_for_a_sub_project() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    seed(&ws_layout_dir(&root), "from-workspace-tree", "# W");
    seed(&local_layout_dir(&root), "from-project-local", "# L");

    let listed = Memory
        .call(json!({ "action": "list", "project_id": "svc" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        listed["topics"],
        json!(["from-project-local", "from-workspace-tree"]),
        "list must union both layouts, sorted and deduped: {listed:?}"
    );
}

/// A topic living ONLY in the project-local layout is now readable — and the
/// response says where it came from, because a later `memory(write)` on that
/// topic targets the workspace tree and would leave this file shadowed.
#[tokio::test]
async fn memory_read_falls_back_to_the_other_layout_and_names_the_write_target() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    seed(&local_layout_dir(&root), "only-local", "# Local only");

    let read = Memory
        .call(
            json!({ "action": "read", "topic": "only-local", "project_id": "svc" }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(read["content"], json!("# Local only"), "got: {read:?}");
    assert!(
        read.get("from_main_checkout").is_none(),
        "a sub-project's other layout is not the main checkout: {read:?}"
    );
    let from = read["resolved_from"].as_str().unwrap_or_default();
    let target = read["write_target"].as_str().unwrap_or_default();
    assert!(
        from.ends_with("svc/.codescout/memories"),
        "resolved_from must name the layout it actually read: {read:?}"
    );
    assert!(
        target.ends_with("projects/svc/memories"),
        "write_target must name where a write would land instead: {read:?}"
    );
}
// `resolved_from` and `write_target` ride in the response, so the inline-or-buffered decision must
// count them: a read from the OTHER layout whose content alone fits but whose content plus those two
// paths does not must come back as one `file_id`, not as an inline response `call_content` then
// re-buffers under `@tool_*`. Sweeps the ~125 B window the two paths open at the edge.
#[tokio::test]
async fn a_memory_read_from_the_other_layout_counts_its_provenance_keys_in_the_gate() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    let mut buffered = 0;
    let mut inline = 0;
    // The window opens at 9_000, not at the Unix edge: a Windows path is longer and its
    // backslashes are doubled in JSON, so the same edge sits lower there.
    for n in 9_000..=9_990 {
        let topic = format!("shadow-{n}");
        seed(&local_layout_dir(&root), &topic, &"a".repeat(n));
        let read = Memory
            .call(
                json!({ "action": "read", "topic": topic, "project_id": "svc" }),
                &ctx,
            )
            .await
            .unwrap();
        assert!(
            read.get("resolved_from").is_some() && read.get("write_target").is_some(),
            "n={n}: the provenance keys must be present in either arm: {read:.200}"
        );
        let text = read.to_string();
        assert!(
            !crate::tools::exceeds_inline_limit(&text),
            "n={n}: the returned response is {} B and would be re-buffered under @tool_*",
            text.len()
        );
        if read.get("file_id").is_some() {
            buffered += 1;
        } else {
            inline += 1;
        }
    }
    assert!(
        buffered > 0 && inline > 0,
        "the sweep must cross the edge: {inline} inline, {buffered} buffered"
    );
}

/// Negative control for the test above: a topic served FROM the write target
/// carries no provenance fields at all. Without this, a formatter that always
/// stamped them would pass the fallback test unchanged.
#[tokio::test]
async fn memory_read_from_the_write_target_carries_no_provenance_fields() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    seed(&ws_layout_dir(&root), "in-write-target", "# W");

    let read = Memory
        .call(
            json!({ "action": "read", "topic": "in-write-target", "project_id": "svc" }),
            &ctx,
        )
        .await
        .unwrap();

    assert_eq!(read["content"], json!("# W"), "got: {read:?}");
    assert!(
        read.get("resolved_from").is_none() && read.get("write_target").is_none(),
        "a read served by the write target is the normal case and must stay quiet: {read:?}"
    );
}

/// The union must not CREATE the directory it looks into.
///
/// `MemoryStore::from_dir` calls `create_dir_all`, so routing a read through it
/// would have made every list materialise the other layout — the same litter
/// class as
/// `docs/issues/archive/2026-08-08-memory-dir-for-project-materializes-any-id.md`,
/// re-introduced by the fix for a different bug. `from_dir_readonly` exists for
/// exactly this, and this test is what holds it in place.
#[tokio::test]
async fn a_union_read_does_not_materialise_the_other_layouts_directory() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    seed(&ws_layout_dir(&root), "only-in-tree", "# W");
    let local = local_layout_dir(&root);
    assert!(!local.exists(), "precondition: the local layout is absent");

    Memory
        .call(json!({ "action": "list", "project_id": "svc" }), &ctx)
        .await
        .unwrap();
    Memory
        .call(
            json!({ "action": "read", "topic": "only-in-tree", "project_id": "svc" }),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        !local.exists(),
        "a read created {} — an empty directory that reads as an empty memory set",
        local.display()
    );
}

/// The ROOT project has one directory, not two, so every read path here reduces
/// to its previous single-directory behaviour. This is why a single-project repo
/// never reproduced the bug and sees no change from the fix.
#[tokio::test]
async fn the_root_project_resolves_a_single_directory() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;

    // No `project_id`: focus defaults to the root project (`Workspace::new`), and
    // this is the path that must stay byte-identical to its pre-union behaviour.
    let dirs = resolve_memory_dirs(&json!({}), &ctx).await.unwrap();

    assert_eq!(dirs.primary, root.join(".codescout").join("memories"));
    assert!(
        dirs.secondary.is_none(),
        "the root project's two layouts are the same path, so there is nothing to \
         union — got {:?}",
        dirs.secondary
    );
}

/// A sub-project resolves two distinct directories — the precondition every test
/// above rests on, asserted directly so a change that collapsed them would fail
/// here rather than silently making the union a no-op everywhere.
#[tokio::test]
async fn a_sub_project_resolves_two_distinct_directories() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;

    let dirs = resolve_memory_dirs(&json!({ "project_id": "svc" }), &ctx)
        .await
        .unwrap();

    assert_eq!(dirs.primary, ws_layout_dir(&root));
    assert_eq!(dirs.secondary, Some(local_layout_dir(&root)));
}
/// `src/a.rs` with different content in the root project and in `svc`; the root is focused.
fn seed_diverging_sources(root: &std::path::Path) {
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/a.rs"), "root version").unwrap();
    std::fs::create_dir_all(root.join("svc/src")).unwrap();
    std::fs::write(root.join("svc/src/a.rs"), "svc version").unwrap();
}

/// Is the anchor sidecar of `topic` in `svc`'s write target fresh against `against`?
fn svc_anchors_fresh_against(
    root: &std::path::Path,
    topic: &str,
    against: &std::path::Path,
) -> bool {
    let sidecar = ws_layout_dir(root).join(format!("{topic}.anchors.toml"));
    let af = crate::memory::anchors::read_anchor_file(&sidecar).expect("sidecar written");
    assert_eq!(af.anchors.len(), 1, "one cited path");
    crate::memory::anchors::check_path_staleness(against, &af)
        .unwrap()
        .is_fresh()
}

/// A write by `project_id` anchors against that project's root, not the focused project's.
#[tokio::test]
async fn a_write_by_project_id_anchors_against_that_projects_root() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    seed_diverging_sources(&root);

    Memory
        .call(
            json!({"action": "write", "project_id": "svc", "topic": "t", "content": "see `src/a.rs`"}),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        svc_anchors_fresh_against(&root, "t", &root.join("svc")),
        "the hash must be svc/src/a.rs's"
    );
    assert!(
        !svc_anchors_fresh_against(&root, "t", &root),
        "the hash must not be the focused root's src/a.rs"
    );
}

/// The section verbs share the anchor root of `write`.
#[tokio::test]
async fn an_add_by_project_id_anchors_against_that_projects_root() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    seed_diverging_sources(&root);
    Memory
        .call(
            json!({"action": "write", "project_id": "svc", "topic": "t", "content": "## One\nplain\n"}),
            &ctx,
        )
        .await
        .unwrap();

    Memory
        .call(
            json!({"action": "add", "project_id": "svc", "topic": "t", "subject": "Two", "content": "see `src/a.rs`"}),
            &ctx,
        )
        .await
        .unwrap();

    assert!(
        svc_anchors_fresh_against(&root, "t", &root.join("svc")),
        "the hash must be svc/src/a.rs's"
    );
    assert!(
        !svc_anchors_fresh_against(&root, "t", &root),
        "the hash must not be the focused root's src/a.rs"
    );
}

/// A write and the read and `reviewed` that follow it by the same `project_id` agree on the root:
/// the read reports no anchor change, and `reviewed` finds nothing to rehash and keeps the hash.
#[tokio::test]
async fn a_member_read_and_reviewed_after_its_write_use_the_members_root() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    seed_diverging_sources(&root);
    Memory
        .call(
            json!({"action": "write", "project_id": "svc", "topic": "t", "content": "see `src/a.rs`"}),
            &ctx,
        )
        .await
        .unwrap();

    let read = Memory
        .call(
            json!({"action": "read", "project_id": "svc", "topic": "t"}),
            &ctx,
        )
        .await
        .unwrap();
    assert!(
        read["metadata"].get("anchors_changed").is_none(),
        "a fresh write must not read back as stale: {read}"
    );

    let reviewed = Memory
        .call(
            json!({"action": "reviewed", "project_id": "svc", "topic": "t"}),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(reviewed, json!("ok"), "nothing to rehash: {reviewed}");
    assert!(
        svc_anchors_fresh_against(&root, "t", &root.join("svc")),
        "reviewed must keep svc/src/a.rs's hash"
    );
}

/// Make `dir` look like a linked git worktree of `main`: the `.git` FILE a `git worktree add`
/// leaves, whose pointer has a `worktrees` component. Detection is filesystem-only.
fn make_linked_worktree_of(dir: &std::path::Path, main: &std::path::Path) {
    std::fs::write(
        dir.join(".git"),
        format!("gitdir: {}/.git/worktrees/wt\n", main.display()),
    )
    .unwrap();
}

/// A linked worktree reads the main checkout's memories under its own, and writes only its own.
///
/// The worktree was checked out at one commit, so its `.codescout/memories/` is a snapshot of the
/// main checkout's, or empty when the main checkout never committed them (98
/// `memory_target_not_found` events in 12 projects, 2026-10-03..10-24). Reads now fall through to
/// the main checkout. A write must never reach the main checkout: that is another session's tree.
///
/// docs/issues/archive/2026-09-24-residual-worktree-memory-resolution-choice.md
#[tokio::test]
async fn a_linked_worktree_reads_the_main_checkouts_memories_and_writes_only_its_own() {
    let (dir, ctx) = test_ctx_with_project().await;
    let main = tempdir().unwrap();
    let main_memories = main.path().join(".codescout").join("memories");
    let wt_memories = dir.path().join(".codescout").join("memories");
    seed(&main_memories, "only-in-main", "# M");
    seed(&main_memories, "in-both", "# M-both");
    seed(&wt_memories, "in-both", "# W-both");
    make_linked_worktree_of(dir.path(), main.path());

    let list = Memory
        .call(json!({ "action": "list" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        list["topics"],
        json!(["in-both", "only-in-main"]),
        "the union lists a topic held by both layers once: {list:?}"
    );

    let inherited = Memory
        .call(json!({ "action": "read", "topic": "only-in-main" }), &ctx)
        .await
        .unwrap();
    assert_eq!(inherited["content"], json!("# M"), "got: {inherited:?}");
    assert_eq!(
        inherited["resolved_from"],
        json!(crate::util::fs::to_forward_slash(&main_memories)),
        "a topic from the main checkout must say where it came from: {inherited:?}"
    );
    // One directory, two spellings on Windows: `write_target` is the canonical long form, the
    // worktree fixture is the 8.3 short form. Compare them in one spelling.
    assert_eq!(
        crate::util::long_path::comparable(std::path::Path::new(
            inherited["write_target"].as_str().unwrap()
        )),
        crate::util::long_path::comparable(&wt_memories),
        "{inherited:?}"
    );
    assert_eq!(
        inherited["from_main_checkout"],
        json!(true),
        "{inherited:?}"
    );
    let rendered = format_read_memory(&inherited);
    assert!(
        rendered.contains("MAIN checkout"),
        "the note must name the main checkout as the source: {rendered}"
    );
    assert!(
        !rendered.contains("other memory store"),
        "the sub-project wording must not be used for a worktree: {rendered}"
    );

    let shadowed = Memory
        .call(json!({ "action": "read", "topic": "in-both" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        shadowed["content"],
        json!("# W-both"),
        "the worktree's own copy must win over the main checkout's: {shadowed:?}"
    );
    assert!(shadowed.get("resolved_from").is_none(), "{shadowed:?}");

    Memory
        .call(
            json!({ "action": "write", "topic": "only-in-main", "content": "# forked" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(wt_memories.join("only-in-main.md")).unwrap(),
        "# forked",
        "the write must land in the worktree"
    );
    assert_eq!(
        std::fs::read_to_string(main_memories.join("only-in-main.md")).unwrap(),
        "# M",
        "a worktree write must never touch the main checkout"
    );
    let forked = Memory
        .call(json!({ "action": "read", "topic": "only-in-main" }), &ctx)
        .await
        .unwrap();
    assert_eq!(forked["content"], json!("# forked"), "{forked:?}");
    assert!(forked.get("resolved_from").is_none(), "{forked:?}");
}

/// Only a LINKED worktree inherits. A plain checkout (`.git` is a directory), a submodule (its
/// `.git` file points into `.git/modules/`) and a directory with no `.git` read their own store
/// and nothing else, byte for byte as before.
#[tokio::test]
async fn only_a_linked_worktree_inherits_memories() {
    let main = tempdir().unwrap();
    seed(
        &main.path().join(".codescout").join("memories"),
        "only-in-main",
        "# M",
    );

    for (label, setup) in [
        ("no .git at all", None),
        ("a plain checkout", Some(false)),
        ("a submodule", Some(true)),
    ] {
        let (dir, ctx) = test_ctx_with_project().await;
        match setup {
            None => {}
            Some(false) => std::fs::create_dir(dir.path().join(".git")).unwrap(),
            Some(true) => std::fs::write(
                dir.path().join(".git"),
                format!("gitdir: {}/.git/modules/sub\n", main.path().display()),
            )
            .unwrap(),
        }
        let dirs = resolve_memory_dirs(&json!({}), &ctx).await.unwrap();
        assert!(
            dirs.inherited.is_empty(),
            "{label}: inherited nothing expected, got {:?}",
            dirs.inherited
        );
        let list = Memory
            .call(json!({ "action": "list" }), &ctx)
            .await
            .unwrap();
        assert_eq!(list["topics"], json!([]), "{label}: {list:?}");
    }
}

/// Reading through to the main checkout must not create anything there. `from_dir` would
/// `create_dir_all`, which in the main checkout is litter in a tree the session does not own.
#[tokio::test]
async fn a_worktree_read_does_not_create_the_main_checkouts_memory_directory() {
    let (dir, ctx) = test_ctx_with_project().await;
    let main = tempdir().unwrap();
    make_linked_worktree_of(dir.path(), main.path());
    let main_memories = main.path().join(".codescout").join("memories");
    assert!(!main_memories.exists(), "precondition");

    Memory
        .call(json!({ "action": "list" }), &ctx)
        .await
        .unwrap();
    let missing = Memory
        .call(json!({ "action": "read", "topic": "nothing-here" }), &ctx)
        .await;
    assert!(missing.is_err(), "a missing topic is still an error");

    assert!(
        !main.path().join(".codescout").exists(),
        "a read created {} in the main checkout",
        main_memories.display()
    );
}
/// A worktree can delete only what it holds. A topic only the main checkout holds is refused by
/// name, because answering `"ok"` while the topic stays listed is a lie, and removing it would
/// write into another checkout. A topic both layers hold loses the worktree's copy, and the answer
/// says the main checkout's copy now shows through.
///
/// docs/issues/archive/2026-09-24-residual-worktree-memory-resolution-choice.md
#[tokio::test]
async fn a_worktree_delete_refuses_a_main_only_topic_and_warns_when_a_copy_shows_through() {
    let (dir, ctx) = test_ctx_with_project().await;
    let main = tempdir().unwrap();
    let main_memories = main.path().join(".codescout").join("memories");
    let wt_memories = dir.path().join(".codescout").join("memories");
    seed(&main_memories, "only-in-main", "# M");
    seed(&main_memories, "in-both", "# M-both");
    seed(&wt_memories, "in-both", "# W-both");
    seed(&wt_memories, "only-here", "# own");
    make_linked_worktree_of(dir.path(), main.path());

    let refused = Memory
        .call(json!({ "action": "delete", "topic": "only-in-main" }), &ctx)
        .await
        .expect_err("deleting a topic only the main checkout holds must be refused");
    let message = format!("{refused:#}");
    assert!(
        message.contains(&main_memories.display().to_string()),
        "the refusal must name where the topic lives: {message}"
    );
    assert_eq!(
        std::fs::read_to_string(main_memories.join("only-in-main.md")).unwrap(),
        "# M",
        "a refused delete must leave the main checkout untouched"
    );

    let shadowed = Memory
        .call(json!({ "action": "delete", "topic": "in-both" }), &ctx)
        .await
        .unwrap();
    assert!(
        !wt_memories.join("in-both.md").exists(),
        "the worktree's own copy is deleted"
    );
    assert_eq!(
        std::fs::read_to_string(main_memories.join("in-both.md")).unwrap(),
        "# M-both",
        "the main checkout's copy is not touched"
    );
    // Read the warning strings themselves: `Value::to_string` escapes a Windows backslash.
    let warnings = shadowed["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|w| w.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        warnings.contains(&main_memories.display().to_string()),
        "the answer must say a copy still shows through: {shadowed:?}"
    );
    let after = Memory
        .call(json!({ "action": "read", "topic": "in-both" }), &ctx)
        .await
        .unwrap();
    assert_eq!(after["content"], json!("# M-both"), "{after:?}");

    let plain = Memory
        .call(json!({ "action": "delete", "topic": "only-here" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        plain,
        json!("ok"),
        "a delete with nothing behind it stays plain"
    );
}

/// The provenance fields must be RENDERED, not merely carried.
///
/// `format_read_memory` returns `$.content` alone, so a field added to the JSON
/// and left out of the formatter reaches nobody — the exact failure shipped and
/// fixed the same day in
/// `docs/issues/archive/2026-08-26-read-file-truncation-flag-never-rendered.md`.
/// The note is head-placed because this function's output IS the memory body: a
/// trailing note is what truncation cuts, and what a caller pasting the result
/// would carry into the memory.
#[test]
fn format_read_memory_renders_the_shadow_warning_at_the_head() {
    let plain = format_read_memory(&json!({ "content": "# Arch" }));
    assert_eq!(plain, "# Arch", "the normal case stays verbatim");

    let shadowed = format_read_memory(&json!({
        "content": "# Arch",
        "resolved_from": "/ws/svc/.codescout/memories",
        "write_target": "/ws/.codescout/projects/svc/memories",
    }));
    assert!(
        shadowed.starts_with('⚠'),
        "the note must lead, not trail: {shadowed}"
    );
    assert!(
        shadowed.contains("/ws/svc/.codescout/memories")
            && shadowed.contains("/ws/.codescout/projects/svc/memories"),
        "both paths must survive into the rendered text: {shadowed}"
    );
    assert!(
        shadowed.ends_with("# Arch"),
        "the memory body must still be there, and last: {shadowed}"
    );
}

/// Regression for
/// `docs/issues/archive/2026-09-14-a-workspace-pin-to-an-unparseable-config-silently-reads-the-default-project.md`.
///
/// A `workspace=` pin at a project whose `.codescout/project.toml` fails to parse used to
/// answer with the SESSION DEFAULT project's memories — no error, no warning, and no scope
/// note naming the substitution. The caller asked about project A and was answered about
/// project B. The WRITE half of the same parameter already refused on the identical config
/// (`write gate: missing field 'project'`), so the two halves of one parameter disagreed
/// about what an unparseable config means.
///
/// **Assert on IDENTITY, never on a count — the bug file says so and it is right.** Both
/// projects have memories here, so `topics.len() > 0`, `!topics.is_empty()` and every count
/// assertion pass in the *failing* world. Only the marker topic distinguishes "answered
/// about the pin" from "answered about the default". The panic path prints what actually
/// came back for the same reason: a bare `is_err()` failure would not say WHICH project
/// answered, which is the entire question.
///
/// **The control is load-bearing.** Without the valid pin below, the refusal is
/// indistinguishable from "a pin always refuses" — a test that would stay green if
/// `workspace=` were broken outright.
#[tokio::test]
async fn a_pin_at_an_unparseable_config_refuses_instead_of_answering_about_the_default() {
    let (home, mut ctx) = test_ctx_with_project().await;
    let home_memories = home.path().join(".codescout").join("memories");
    std::fs::create_dir_all(&home_memories).unwrap();
    std::fs::write(home_memories.join("home-only-marker.md"), "# home").unwrap();

    // Two pinned roots, structurally identical — same layout, same single marker. The
    // ONLY difference is that `bad`'s project.toml has no `[project]` table. Anything
    // else differing would make the refusal attributable to the wrong cause.
    let good = tempdir().unwrap();
    let bad = tempdir().unwrap();
    for (dir, toml, marker) in [
        (
            &good,
            "[project]\nname = \"good\"\nlanguages = [\"rust\"]\n",
            "good-only-marker.md",
        ),
        (
            &bad,
            "[security]\nfile_write_enabled = true\n",
            "bad-only-marker.md",
        ),
    ] {
        let mem = dir.path().join(".codescout").join("memories");
        std::fs::create_dir_all(&mem).unwrap();
        std::fs::write(dir.path().join(".codescout").join("project.toml"), toml).unwrap();
        std::fs::write(mem.join(marker), "# marker").unwrap();
    }

    // CONTROL: a pin whose config parses answers about the PINNED project.
    ctx.workspace_override = Some(good.path().to_path_buf());
    let topics = resolve_memory_dirs(&json!({}), &ctx)
        .await
        .expect("a pin at a VALID config must resolve")
        .list_union()
        .unwrap();
    assert!(
        topics.iter().any(|t| t == "good-only-marker"),
        "control: a valid pin must answer about the pinned project, got {topics:?}"
    );
    assert!(
        !topics.iter().any(|t| t == "home-only-marker"),
        "control: a valid pin must not answer about the session default, got {topics:?}"
    );

    // THE DEFECT: same call, same shape, config that does not parse.
    ctx.workspace_override = Some(bad.path().to_path_buf());
    match resolve_memory_dirs(&json!({}), &ctx).await {
        Err(_) => {}
        Ok(dirs) => {
            let topics = dirs.list_union().unwrap_or_default();
            panic!(
                "a pin at an unparseable config must REFUSE, not answer — got {topics:?}. \
                 If that contains `home-only-marker`, the pin was silently replaced by the \
                 session default, which is the filed defect verbatim."
            );
        }
    }
}

// ---- a section-filtered read keeps ONE handle whatever the caller names ----
//
// `missing` echoes the caller's own section names, which have no length of their own. The inline
// candidate was measured, but the `file_id` arm that replaced it (file_id, total_lines, hint and the
// same `missing`, plus `extra` re-applied after it was built) was never measured: measured
// 2026-10-07, a missing name of 9,947 ASCII bytes came back inline at exactly 10,003 B and one of
// 9,948 as a 10,090 B `file_id` arm that `call_content` buffered again under `@tool_*`.

/// Every distinct buffer handle named in `text`; a prose mention like `@tool_*` is not one.
fn buffer_handles_in(text: &str) -> std::collections::BTreeSet<String> {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '@' || c == '_'))
        .filter(|t| {
            ["@file_", "@tool_", "@cmd_", "@bg_"]
                .iter()
                .any(|p| t.len() > p.len() && t.starts_with(p))
        })
        .map(str::to_owned)
        .collect()
}

/// ASCII, the two-byte escapes, the six-byte escapes and two multi-byte characters.
const ECHO_CLASSES7: [(&str, &str); 7] = [
    ("ascii", "a"),
    ("quote", "\""),
    ("backslash", "\\"),
    ("control", "\u{1}"),
    ("esc", "\u{1b}"),
    ("euro", "\u{20ac}"),
    ("emoji", "\u{1F600}"),
];

/// The marker `clip_input_echo` writes into a clipped echo.
const ECHO_CLIP_MARKER: &str = "the rest is the value you passed";

/// One read through the REAL tool, checked against the one-handle contract: no `@tool_*`, at most
/// one handle counting the `file_id`, a compact response within the limit whenever no `@tool_*` is
/// minted, and a `file_id` whose hinted line route returns the section that matched. Returns the
/// response, its compact size and every breach found (empty when the contract holds).
async fn read_under_contract(
    ctx: &ToolContext,
    input: Value,
    label: &str,
) -> (Value, usize, Vec<String>) {
    let v = Memory
        .call(input.clone(), ctx)
        .await
        .unwrap_or_else(|e| panic!("{label}: {e}"));
    let compact = v.to_string().len();
    let blocks = Memory.call_content(input, ctx).await.unwrap();
    let text = crate::tools::hint_probe::primary_text(&blocks);
    let handles = buffer_handles_in(&text);
    let minted_tool = handles.iter().any(|h| h.starts_with("@tool_"));
    let mut breaches = vec![];
    if minted_tool || handles.len() > 1 {
        breaches.push(format!(
            "{label}: a {compact} B response was delivered with handles {handles:?}"
        ));
    }
    if !minted_tool && crate::tools::exceeds_inline_limit_len(compact) {
        breaches.push(format!("{label}: {compact} B is over the inline limit"));
    }
    if let Some(fid) = v["file_id"].as_str() {
        let hint = v["hint"].as_str().unwrap_or_default();
        if !hint.contains(fid) || !hint.contains("start_line/end_line") {
            breaches.push(format!(
                "{label}: the hint names no line route on {fid}: {hint}"
            ));
        }
        let total = v["total_lines"].as_u64().unwrap_or(0);
        let read = crate::tools::read_file::ReadFile
            .call(
                json!({ "path": fid, "start_line": 1, "end_line": total }),
                ctx,
            )
            .await
            .map(|r| r.to_string());
        if !matches!(&read, Ok(r) if r.contains("real body line")) {
            let shown: String = format!("{read:?}").chars().take(200).collect();
            breaches.push(format!(
                "{label}: the hinted route through {fid} returned no data: {shown}"
            ));
        }
    }
    (v, compact, breaches)
}

/// The topic bodies the sweep reads: one whose filtered content is tiny, so the read stays inline
/// once the echo is bounded, and one near the limit, so the same read takes the `file_id` arm.
fn missing_echo_bodies() -> [(&'static str, String); 2] {
    [
        ("small", "## Real\nreal body line\n".to_string()),
        (
            "big",
            format!("## Real\nreal body line\n{}\n", "a".repeat(9_800)),
        ),
    ]
}

/// The missing name echoed back must be bounded: one name of any length in any escaping class keeps
/// the read to one handle within the limit, on both layouts, and the clipped echo says so.
#[tokio::test]
async fn an_overlong_missing_section_name_keeps_one_handle_and_fits() {
    let mut breaches = vec![];
    let mut unmarked = vec![];
    let (mut inline, mut file_id) = (0, 0);

    let (_dir, ctx) = test_ctx_with_project().await;
    for (shape, body) in missing_echo_bodies() {
        let topic = format!("missing-echo-{shape}");
        Memory
            .call(
                json!({ "action": "write", "topic": topic, "content": body }),
                &ctx,
            )
            .await
            .unwrap();
        for (class, unit) in ECHO_CLASSES7 {
            let per = crate::util::text::json_escaped_len(unit);
            let mut counts = std::collections::BTreeSet::new();
            if shape == "small" {
                counts.extend((9_900..=10_100).map(|e| e / per));
            } else {
                counts.insert(10_000 / per);
            }
            counts.extend([12_000 / per, 60_000 / per]);
            for n in counts {
                let name = unit.repeat(n);
                let label = format!("{shape}/{class} x{n} ({} raw B)", name.len());
                let input = json!({ "action": "read", "topic": topic, "sections": ["Real", name] });
                let (v, compact, b) = read_under_contract(&ctx, input, &label).await;
                if class == "ascii" && (9_945..=9_950).contains(&n) {
                    eprintln!(
                        "{label}: {compact} B, file_id arm: {}, breaches: {}",
                        v.get("file_id").is_some(),
                        b.len()
                    );
                }
                breaches.extend(b);
                if !v["missing"].to_string().contains(ECHO_CLIP_MARKER) {
                    unmarked.push(format!(
                        "{label}: missing {:.120}",
                        v["missing"].to_string()
                    ));
                }
                if v.get("file_id").is_some() {
                    file_id += 1;
                } else {
                    inline += 1;
                }
            }
        }
    }

    // The other layout adds `resolved_from` and `write_target` to both arms.
    let (_dir2, root, ctx2) = workspace_ctx_with_sub_project().await;
    for (shape, body) in missing_echo_bodies() {
        let topic = format!("missing-echo-other-{shape}");
        seed(&local_layout_dir(&root), &topic, &body);
        for (class, unit) in ECHO_CLASSES7 {
            let per = crate::util::text::json_escaped_len(unit);
            let mut counts: std::collections::BTreeSet<usize> =
                [10_000 / per, 12_000 / per, 60_000 / per].into();
            if class == "ascii" && shape == "small" {
                counts.extend(9_780..=9_960);
            }
            for n in counts {
                let name = unit.repeat(n);
                let label = format!("other/{shape}/{class} x{n} ({} raw B)", name.len());
                let input = json!({
                    "action": "read", "topic": topic, "project_id": "svc",
                    "sections": ["Real", name],
                });
                let (v, _, b) = read_under_contract(&ctx2, input, &label).await;
                breaches.extend(b);
                if v.get("resolved_from").is_none() || v.get("write_target").is_none() {
                    breaches.push(format!("{label}: the provenance keys are gone: {v:.200}"));
                }
                if !v["missing"].to_string().contains(ECHO_CLIP_MARKER) {
                    unmarked.push(format!(
                        "{label}: missing {:.120}",
                        v["missing"].to_string()
                    ));
                }
                if v.get("file_id").is_some() {
                    file_id += 1;
                } else {
                    inline += 1;
                }
            }
        }
    }

    assert!(
        breaches.is_empty(),
        "{} contract breaches, first: {:#?}",
        breaches.len(),
        &breaches[..breaches.len().min(12)]
    );
    assert!(
        unmarked.is_empty(),
        "{} missing echoes carry no clip marker, first: {:#?}",
        unmarked.len(),
        &unmarked[..unmarked.len().min(6)]
    );
    assert!(
        inline > 0 && file_id > 0,
        "both arms must be exercised: {inline} inline, {file_id} file_id"
    );
}

/// The NUMBER of missing names is bounded too: forty are kept, the rest counted under
/// `missing_names_omitted`. When the kept list itself is too wide for the `file_id` arm it is
/// dropped and counted under `missing_omitted`, and the arm's hint still reads the section.
#[tokio::test]
async fn a_read_naming_many_missing_sections_keeps_forty_and_counts_the_rest() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({ "action": "write", "topic": "many-missing", "content": "## Real\nreal body line\n" }),
            &ctx,
        )
        .await
        .unwrap();

    let mut short = vec![json!("Real")];
    short.extend((0..100).map(|i| json!(format!("nope-{i:03}"))));
    let input = json!({ "action": "read", "topic": "many-missing", "sections": short });
    let (v, _, b) = read_under_contract(&ctx, input, "100 short names").await;
    assert!(b.is_empty(), "{b:#?}");
    let text = v.to_string();
    assert!(
        text.contains("missing_names_omitted"),
        "the names past the cap must be counted: {text:.300}"
    );
    assert_eq!(v["missing_names_omitted"], json!(60), "{text:.300}");
    let kept = v["missing"].as_array().cloned().unwrap_or_default();
    assert_eq!(kept.len(), 40, "{text:.300}");
    assert_eq!(kept[0], json!("nope-000"));
    assert_eq!(kept[39], json!("nope-039"));

    let mut wide = vec![json!("Real")];
    wide.extend((0..100).map(|i| json!(format!("nope-{i:03}-{}", "x".repeat(1_000)))));
    let input = json!({ "action": "read", "topic": "many-missing", "sections": wide });
    let (v, compact, b) = read_under_contract(&ctx, input, "100 wide names").await;
    assert!(b.is_empty(), "{b:#?}");
    assert!(v.get("file_id").is_some(), "{compact} B: {v:.300}");
    assert!(v.get("missing").is_none(), "{v:.300}");
    assert_eq!(v["missing_omitted"], json!(100), "{v:.300}");
}

/// The `file_id` arm is measured with everything it carries. `extra` holds the two layout paths:
/// when they are so wide that dropping `missing` is not enough they are clipped, with a marker, to
/// the room left; when dropping `missing` is enough, `missing` goes and the paths stay whole.
/// Driven on `apply_sections_filter` directly: no fixture can root a project at a path this wide.
#[test]
fn a_file_id_arm_with_wide_layout_paths_is_measured_and_fits() {
    let buf = Arc::new(crate::tools::output_buffer::OutputBuffer::new(20));
    let content = format!("## Real\nreal body line\n{}\n", "a".repeat(11_000));

    let widest = format!("/{}", "\"".repeat(3_000));
    let extra = vec![
        ("resolved_from", json!(widest.clone())),
        ("write_target", json!(widest.clone())),
    ];
    let sections = vec!["Real".to_string(), "Nope".to_string()];
    let v = apply_sections_filter(content.clone(), "t", &sections, &buf, &extra).unwrap();
    let len = v.to_string().len();
    assert!(crate::tools::response_fits(&v), "{len} B: {v:.300}");
    assert!(v.get("file_id").is_some(), "{v:.300}");
    assert_eq!(v["missing_omitted"], json!(1), "{v:.300}");
    for key in ["resolved_from", "write_target"] {
        assert!(
            v[key].as_str().is_some_and(|p| p.contains("bytes shown")),
            "{key} must be clipped with a marker: {:.200}",
            v[key]
        );
    }

    let mid = format!("/{}", "\"".repeat(1_500));
    let extra = vec![
        ("resolved_from", json!(mid.clone())),
        ("write_target", json!(mid.clone())),
    ];
    let mut many = vec!["Real".to_string()];
    many.extend((0..40).map(|i| format!("nope-{i:03}-{}", "x".repeat(400))));
    let v = apply_sections_filter(content, "t", &many, &buf, &extra).unwrap();
    let len = v.to_string().len();
    assert!(crate::tools::response_fits(&v), "{len} B: {v:.300}");
    assert_eq!(v["missing_omitted"], json!(40), "{v:.300}");
    assert_eq!(v["resolved_from"], json!(mid), "the paths stay whole");
    assert_eq!(v["write_target"], json!(mid), "the paths stay whole");
}

/// Fix 5: a memory view larger than one entry's share of the pool is kept as a marked prefix,
/// the response says so beside a `total_lines` that counts the whole view, and the same view read
/// again is the same handle. Driven on `apply_sections_filter` with the pool at its floor.
#[test]
fn an_oversized_memory_view_is_cut_says_so_and_keeps_one_handle() {
    let buf = Arc::new(crate::tools::output_buffer::OutputBuffer::with_byte_limit(
        20,
        crate::tools::output_buffer::MIN_POOL_BYTES,
    ));
    let content: String = (1..=150_000).map(|i| format!("line {i:07}\n")).collect();
    let first = apply_sections_filter(content.clone(), "t", &[], &buf, &[]).unwrap();
    let id = first["file_id"].as_str().expect("buffered").to_string();
    assert_eq!(first["total_lines"], json!(150_000));
    let t = buf.stored_truncation(&id).expect("the view is cut");
    let counts = format!(
        "{} of 150000 lines kept, {} omitted",
        t.kept_lines,
        150_000 - t.kept_lines
    );
    assert!(
        first["output_truncated"].as_array().is_some_and(|a| a
            .iter()
            .any(|n| n.as_str().is_some_and(|s| s.contains(&counts)))),
        "the response must say the view is cut: {first:.600}"
    );
    let again = apply_sections_filter(content, "t", &[], &buf, &[]).unwrap();
    assert_eq!(again["file_id"], json!(id), "one view, one handle");
}

/// An over-budget read with no `sections` names the sections of the topic beside the handle, so
/// the second call reads the one part the caller came for. The response still fits, and a topic
/// with no headings carries no `sections` key.
#[test]
fn an_oversized_memory_read_lists_its_sections_beside_the_handle() {
    let buf = Arc::new(crate::tools::output_buffer::OutputBuffer::new(20));
    let content: String = (1..=40)
        .map(|i| format!("## Part {i}\n{}\n", "body line\n".repeat(100)))
        .collect();
    let v = apply_sections_filter(content.clone(), "t", &[], &buf, &[]).unwrap();
    assert!(v["file_id"].is_string(), "must be buffered: {v:.300}");
    assert!(crate::tools::response_fits(&v), "{v:.300}");
    let names: Vec<&str> = v["sections"]
        .as_array()
        .unwrap_or_else(|| panic!("sections missing: {v:.300}"))
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(names.len(), 40);
    assert_eq!(names[0], "Part 1");
    assert_eq!(names[39], "Part 40");
    assert!(
        v["hint"].as_str().unwrap().contains("sections="),
        "the hint names the way to one part: {v:.300}"
    );
    // The names are the ones `sections=[...]` accepts.
    let one = apply_sections_filter(content, "t", &["Part 7".to_string()], &buf, &[]).unwrap();
    assert!(
        one["content"].as_str().unwrap().contains("## Part 7"),
        "{one:.200}"
    );

    let flat: String = "plain line\n".repeat(5_000);
    let v = apply_sections_filter(flat, "t", &[], &buf, &[]).unwrap();
    assert!(v["file_id"].is_string(), "must be buffered: {v:.300}");
    assert!(v.get("sections").is_none(), "no headings, no key: {v:.300}");
}

/// The `sections` list is the first thing the `file_id` arm gives up when it does not fit, and
/// the hint that advertises it goes with it: the hint must not name a list the response lacks.
#[test]
fn a_section_list_too_wide_for_the_response_is_dropped_first() {
    let buf = Arc::new(crate::tools::output_buffer::OutputBuffer::new(20));
    let content: String = (1..=60)
        .map(|i| {
            format!(
                "## {i:03}-{}\n{}\n",
                "h".repeat(400),
                "body line\n".repeat(50)
            )
        })
        .collect();
    let v = apply_sections_filter(content, "t", &[], &buf, &[]).unwrap();
    assert!(v["file_id"].is_string(), "must be buffered: {v:.300}");
    assert!(crate::tools::response_fits(&v), "{v:.300}");
    assert!(
        v.get("sections").is_none(),
        "too wide, so dropped: {v:.300}"
    );
    assert!(
        !v["hint"].as_str().unwrap_or_default().contains("sections="),
        "the hint must not advertise a list that was dropped: {v:.300}"
    );
}

/// `memory` renders a read as TEXT, and `format_read_memory` rendered `content` alone, so the
/// sections that matched nothing never reached the caller: a read naming one real and one absent
/// section looked exactly like a read naming only the real one.
#[tokio::test]
async fn a_text_render_of_a_filtered_read_names_the_missing_sections() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({ "action": "write", "topic": "render-missing", "content": "## Real\nreal body line\n" }),
            &ctx,
        )
        .await
        .unwrap();
    let input = json!({ "action": "read", "topic": "render-missing", "sections": ["Real", "Absent-Section"] });
    let text =
        crate::tools::hint_probe::primary_text(&Memory.call_content(input, &ctx).await.unwrap());
    assert!(text.contains("real body line"), "{text}");
    assert!(
        text.contains("Absent-Section"),
        "the missing section must be rendered: {text}"
    );

    let mut many = vec![json!("Real")];
    many.extend((0..45).map(|i| json!(format!("nope-{i:03}"))));
    let input = json!({ "action": "read", "topic": "render-missing", "sections": many });
    let text =
        crate::tools::hint_probe::primary_text(&Memory.call_content(input, &ctx).await.unwrap());
    assert!(text.contains("nope-039"), "{text:.400}");
    assert!(
        text.contains("5 more"),
        "the names past the cap must be counted: {text:.400}"
    );
}

/// The `file_id` arm from the OTHER layout carries `resolved_from` and `write_target` too, so the
/// measure that decides whether its `missing` list stays must count them. Thirty-three names
/// (each under the 300 B echo clip) of 270 to 300 B sweep that arm across the limit in 33 B steps,
/// through the ~125 B window the two paths open: an arm measured without them is returned with
/// them and `call_content` re-buffers it under `@tool_*`.
#[tokio::test]
async fn a_file_id_arm_from_the_other_layout_counts_its_paths_in_the_measure() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    let topic = "other-arm-edge";
    let body = format!("## Real\nreal body line\n{}\n", "a".repeat(11_000));
    seed(&local_layout_dir(&root), topic, &body);
    let (mut kept, mut dropped) = (0, 0);
    let mut breaches = vec![];
    for width in 270..=300 {
        let mut sections = vec![json!("Real")];
        sections.extend((0..33).map(|i| json!(format!("{i:02}{}", "m".repeat(width - 2)))));
        let input = json!({
            "action": "read", "topic": topic, "project_id": "svc", "sections": sections,
        });
        let label = format!("33 names of {width} B");
        let (v, _, b) = read_under_contract(&ctx, input, &label).await;
        breaches.extend(b);
        assert!(v.get("file_id").is_some(), "{label}: {v:.200}");
        assert!(
            v.get("resolved_from").is_some() && v.get("write_target").is_some(),
            "{label}: the provenance keys are gone: {v:.200}"
        );
        if v.get("missing").is_some() {
            kept += 1;
        } else {
            assert_eq!(v["missing_omitted"], json!(33), "{label}: {v:.200}");
            dropped += 1;
        }
    }
    assert!(breaches.is_empty(), "{breaches:#?}");
    assert!(
        kept > 0 && dropped > 0,
        "the sweep must cross the edge: {kept} kept, {dropped} dropped"
    );
}

#[test]
fn memory_read_prints_record_dates_ahead_of_the_body() {
    let value = json!({
        "content": "# Topic\nBody",
        "metadata": {
            "created": "2026-11-03",
            "updated": "2026-11-18",
            "verified": "2026-11-21",
            "anchors_changed": 1
        }
    });
    assert_eq!(
        format_read_memory(&value),
        "Record metadata: created=2026-11-03 · updated=2026-11-18 · verified=2026-11-21 · anchors_changed=1\n\n# Topic\nBody"
    );
}

#[test]
fn strip_member_prefix_handles_unix_windows_nested_and_sibling_prefixes() {
    assert_eq!(
        strip_member_prefix("worker/jobs/app.py", "worker").as_deref(),
        Some("jobs/app.py")
    );
    assert_eq!(
        strip_member_prefix("crates/foo/src/lib.rs", "crates/foo").as_deref(),
        Some("src/lib.rs")
    );
    assert_eq!(
        strip_member_prefix("crates\\foo\\src\\lib.rs", "crates\\foo\\").as_deref(),
        Some("src/lib.rs")
    );
    assert_eq!(
        strip_member_prefix("./worker/./util.py", "./worker/").as_deref(),
        Some("util.py")
    );
    assert_eq!(strip_member_prefix("worker-old/app.py", "worker"), None);
    assert_eq!(
        strip_member_prefix("crates/foobar/src/lib.rs", "crates/foo"),
        None
    );
    assert_eq!(strip_member_prefix("main.py", "worker"), None);
    assert_eq!(strip_member_prefix("worker", "worker"), None);
    assert_eq!(strip_member_prefix("worker/", "worker"), None);
    assert_eq!(
        strip_member_prefix("main.py", ".").as_deref(),
        Some("main.py")
    );
}

#[tokio::test]
async fn member_memory_write_filters_and_strips_root_hits_through_the_code_search_seam() {
    use crate::memory::semantic_store::MemoryFilter;
    use crate::retrieval::search::{CodeChunkSearch, Hit, SearchOpts};
    use std::sync::{Arc, Mutex};

    type RecordedSearchCalls = Arc<Mutex<Vec<(String, Option<String>)>>>;

    struct RootOnlySearch {
        root_id: String,
        calls: RecordedSearchCalls,
        hits: Vec<Hit>,
    }

    #[async_trait::async_trait]
    impl CodeChunkSearch for RootOnlySearch {
        async fn has_code_index(&self, project_id: &str) -> anyhow::Result<bool> {
            Ok(project_id == self.root_id)
        }

        async fn search_code(
            &self,
            project_id: &str,
            _query: &str,
            opts: SearchOpts,
        ) -> anyhow::Result<Vec<Hit>> {
            self.calls
                .lock()
                .unwrap()
                .push((project_id.to_string(), opts.path));
            Ok(self.hits.clone())
        }
    }

    let hit = |path: &str| Hit {
        chunk_id: format!("c:{path}"),
        file_path: path.into(),
        start_line: 1,
        end_line: 2,
        content: String::new(),
        score: 0.9,
        rerank_score: Some(0.9),
    };

    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    let root_id = crate::config::project::ProjectConfig::load_or_default(&root)
        .unwrap()
        .project
        .name;
    let calls = Arc::new(Mutex::new(Vec::new()));
    ctx.agent.set_code_search_for_test(Arc::new(RootOnlySearch {
        root_id: root_id.clone(),
        calls: calls.clone(),
        hits: vec![
            hit("main.rs"),
            hit("svc/src/lib.rs"),
            hit("svc\\src\\win.rs"),
            hit("svc-extra/src/lib.rs"),
        ],
    }) as Arc<dyn CodeChunkSearch>);

    let out = Memory
        .call(
            json!({
                "action": "write",
                "topic": "member-anchors",
                "project_id": "svc",
                "content": "# Member anchors\n\nCovers svc behaviour."
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(out, json!("ok"), "{out}");

    assert_eq!(
        *calls.lock().unwrap(),
        vec![(root_id, Some("svc".to_string()))],
        "anchor search must query the root index scoped to the member directory"
    );

    let store = ctx.agent.semantic_memory_store_for(None).await.unwrap();
    let filed = store.list("svc", MemoryFilter::default()).await.unwrap();
    assert_eq!(filed.len(), 1);
    let anchors: Vec<String> = filed[0]
        .memory
        .anchors
        .iter()
        .map(|a| a.path.clone())
        .collect();
    assert_eq!(
        anchors,
        vec!["src/lib.rs", "src/win.rs"],
        "only hits inside svc/ may become anchors, with svc/ stripped and normalized"
    );
}

#[tokio::test]
async fn member_memory_write_with_own_index_does_not_fall_back_to_root() {
    use crate::retrieval::search::{CodeChunkSearch, Hit, SearchOpts};
    use std::sync::{Arc, Mutex};

    type RecordedSearchCalls = Arc<Mutex<Vec<(String, Option<String>)>>>;

    struct MemberIndexedSearch {
        calls: RecordedSearchCalls,
    }

    #[async_trait::async_trait]
    impl CodeChunkSearch for MemberIndexedSearch {
        async fn has_code_index(&self, project_id: &str) -> anyhow::Result<bool> {
            Ok(project_id == "svc")
        }

        async fn search_code(
            &self,
            project_id: &str,
            _query: &str,
            opts: SearchOpts,
        ) -> anyhow::Result<Vec<Hit>> {
            self.calls
                .lock()
                .unwrap()
                .push((project_id.to_string(), opts.path));
            Ok(vec![Hit {
                chunk_id: "c:own".into(),
                file_path: "src/own.rs".into(),
                start_line: 1,
                end_line: 2,
                content: String::new(),
                score: 0.9,
                rerank_score: Some(0.9),
            }])
        }
    }

    let (_dir, _root, ctx) = workspace_ctx_with_sub_project().await;
    let calls = Arc::new(Mutex::new(Vec::new()));
    ctx.agent
        .set_code_search_for_test(Arc::new(MemberIndexedSearch {
            calls: calls.clone(),
        }) as Arc<dyn CodeChunkSearch>);

    let out = Memory
        .call(
            json!({
                "action": "write",
                "topic": "own-index",
                "project_id": "svc",
                "content": "# Own index\n\nMember has its own index."
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(out, json!("ok"), "{out}");
    assert_eq!(
        *calls.lock().unwrap(),
        vec![("svc".to_string(), None)],
        "a member with its own index must search its own index directly"
    );
}

#[tokio::test]
async fn member_memory_write_when_neither_member_nor_root_is_indexed_returns_empty_anchors() {
    use crate::memory::semantic_store::MemoryFilter;
    use crate::retrieval::search::{CodeChunkSearch, Hit, SearchOpts};
    use std::sync::Arc;

    struct UnindexedSearch;
    #[async_trait::async_trait]
    impl CodeChunkSearch for UnindexedSearch {
        async fn has_code_index(&self, _project_id: &str) -> anyhow::Result<bool> {
            Ok(false)
        }

        async fn search_code(
            &self,
            _project_id: &str,
            _query: &str,
            _opts: SearchOpts,
        ) -> anyhow::Result<Vec<Hit>> {
            Ok(Vec::new())
        }
    }

    let (_dir, _root, ctx) = workspace_ctx_with_sub_project().await;
    ctx.agent
        .set_code_search_for_test(Arc::new(UnindexedSearch) as Arc<dyn CodeChunkSearch>);

    let out = Memory
        .call(
            json!({
                "action": "write",
                "topic": "unindexed",
                "project_id": "svc",
                "content": "# Unindexed\n\nNeither member nor root is indexed."
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(out, json!("ok"), "{out}");
    let store = ctx.agent.semantic_memory_store_for(None).await.unwrap();
    let filed = store.list("svc", MemoryFilter::default()).await.unwrap();
    assert_eq!(filed.len(), 1);
    assert!(filed[0].memory.anchors.is_empty());
}

#[tokio::test]
async fn member_memory_write_surfaces_has_code_index_error_as_warning() {
    use crate::memory::semantic_store::MemoryFilter;
    use crate::retrieval::search::{CodeChunkSearch, Hit, SearchOpts};
    use std::sync::Arc;

    struct FailingHasIndex;
    #[async_trait::async_trait]
    impl CodeChunkSearch for FailingHasIndex {
        async fn has_code_index(&self, _project_id: &str) -> anyhow::Result<bool> {
            Err(anyhow::anyhow!("index store unavailable"))
        }

        async fn search_code(
            &self,
            _project_id: &str,
            _query: &str,
            _opts: SearchOpts,
        ) -> anyhow::Result<Vec<Hit>> {
            Ok(Vec::new())
        }
    }

    let (_dir, _root, ctx) = workspace_ctx_with_sub_project().await;
    ctx.agent
        .set_code_search_for_test(Arc::new(FailingHasIndex) as Arc<dyn CodeChunkSearch>);

    let out = Memory
        .call(
            json!({
                "action": "write",
                "topic": "store-down",
                "project_id": "svc",
                "content": "# Store down\n\nCode index check fails."
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(out["status"], json!("ok"), "{out}");
    let warning = out["warnings"][0]
        .as_str()
        .unwrap_or_else(|| panic!("expected warning from failed has_code_index: {out}"));
    assert!(
        warning.contains("index store unavailable"),
        "store error must surface rather than be swallowed: {warning}"
    );
    let store = ctx.agent.semantic_memory_store_for(None).await.unwrap();
    let filed = store.list("svc", MemoryFilter::default()).await.unwrap();
    assert_eq!(filed.len(), 1);
    assert!(filed[0].memory.anchors.is_empty());
}
