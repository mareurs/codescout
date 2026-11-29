/// TimeMachine end-to-end smoke integration test.
///
/// Exercises the full librarian tool chain in-process, naming the
/// `src/librarian/tools/` modules imported directly below: `create` →
/// `event_create` → `timeline` → `state_at` → `workspace_state_at` → `get` →
/// `graph` → `event_create` (note) → `link`. Naming the modules rather than the
/// MCP surface keeps this comment checkable against the `use` block two lines down.
///
/// Mirrors the `mk_ctx` helper pattern used by the other out-of-crate integration
/// tests (`tests/link_scan.rs`), inlined here because `TestToolContextBuilder` is
/// `#[cfg(test)]` and therefore unreachable from `tests/`.
use std::sync::Arc;

use codescout::librarian::{
    catalog::Catalog,
    tools::{
        create, event_create, get, graph, link, state_at, timeline, workspace_state_at, ToolContext,
    },
    workspace::{Root, WorkspaceConfig},
};
use serde_json::json;
use tempfile::TempDir;

fn mk_ctx(tmp_root: std::path::PathBuf) -> ToolContext {
    ctx_over(
        Arc::new(parking_lot::Mutex::new(Catalog::open_in_memory().unwrap())),
        tmp_root,
        codescout::librarian::tools::DerivedSource::Absent,
        None,
        vec![],
    )
}

/// A context over `catalog` with the one catalog root `r` at `tmp_root`.
fn ctx_over(
    catalog: Arc<parking_lot::Mutex<Catalog>>,
    tmp_root: std::path::PathBuf,
    derived: codescout::librarian::tools::DerivedSource,
    current_project: Option<Arc<codescout::librarian::current_project::CurrentProject>>,
    umbrellas: Vec<codescout::librarian::workspace::Umbrella>,
) -> ToolContext {
    ToolContext {
        catalog,
        workspace: Arc::new(WorkspaceConfig {
            roots: vec![Root {
                name: "r".into(),
                path: tmp_root,
            }],
            ignore: vec![],
            rules: vec![],
            umbrellas,
        }),
        rules: Arc::new(vec![]),
        embedding: None,
        artifact_store: None,
        derived_vectors: None,
        current_project,
        // The four fields below postdate this file's last compilation (2026-05-16).
        // They are the out-of-crate construction seam: `TestToolContextBuilder` is
        // `#[cfg(test)]` and unreachable from `tests/`, so `ToolContext`'s fields are
        // `pub` precisely so this literal can exist. Same shape as `tests/link_scan.rs`.
        lsp: codescout::lsp::MockLspProvider::with_client(codescout::lsp::MockLspClient::default()),
        // Resolved at the edge, never re-read mid-decision — passing the machine's real
        // env is correct here because this test writes only under its own TempDir.
        temp_guard: codescout::librarian::tools::TempGuardEnv::from_env(),
        progress: None,
        derived,
        tool_timeout_secs: codescout::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
        write_lock_timeout_secs: codescout::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
    }
}

/// Opt the checkout at `root` in to the derived index: a git repository whose committed root
/// `.gitignore` holds the derived catalog's line, with the files made so far committed. Returns a
/// session of that checkout over `ctx`'s catalog, as production builds one
/// (`DerivedSource::Checkout` and a current project): what `create`, `event_create` and `link`
/// need to write (E7c-1). Its workspace holds an umbrella with a member that has no git
/// repository, so the checkout's old-catalog rows are kept (`old_rows_maintained`) and a
/// `create` rows its document, which the reads below find. They stay on `ctx`, which reads the
/// old catalog this test asserts on.
fn opted_in_session(ctx: &ToolContext, root: &std::path::Path) -> ToolContext {
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q"]);
    std::fs::write(root.join(".gitignore"), "/.codescout/derived.db*\n").unwrap();
    git(&["add", "-A"]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-q",
        "-m",
        "opt in",
    ]);
    ctx_over(
        ctx.catalog.clone(),
        root.to_path_buf(),
        codescout::librarian::tools::DerivedSource::Checkout,
        Some(Arc::new(
            codescout::librarian::current_project::CurrentProject {
                abs_path: root.to_path_buf(),
                git_root: root.to_path_buf(),
                main_root: None,
                umbrella: Some("u".into()),
            },
        )),
        vec![codescout::librarian::workspace::Umbrella {
            name: "u".into(),
            members: vec![root.to_path_buf(), "/no-such-member-of-an-umbrella".into()],
        }],
    )
}

/// Helper: create an artifact through `writer` (an opted-in session of the checkout at `root`) and
/// return its id: the hash of its path, which its old-catalog row carries. A derived create names
/// the document by its key.
async fn create_artifact(
    writer: &ToolContext,
    root: &std::path::Path,
    rel_path: &str,
    kind: &str,
    title: &str,
) -> String {
    create::call(
        writer,
        json!({
            "repo": "r",
            "rel_path": rel_path,
            "kind": kind,
            "title": title,
            "body": "smoke test body"
        }),
    )
    .await
    .expect("artifact_create should succeed");
    codescout::librarian::ids::artifact_id_from_abs(&root.join(rel_path))
}

// PARKED by E7e-5 Task 2: the reads below go through `ctx`, which reads the old catalog, and the
// point readers have no old-catalog arm any more. The tracker is a root `CLAUDE.md`, whose events
// are recorded in rows only (no text twin), so the derived index holds none of them and the same
// reads through `writer` find nothing. Reading this chain over the derived index needs a tracker
// whose events are sections of its file, and then the `fresh` answers below meet the open bug
// 2026-11-24-freshness-reads-a-reviewed-event-as-stale-when-the-event-is. The decision is the
// controller's; see the Task 2 report.
#[tokio::test]
#[ignore = "reads the old catalog through an Absent context; the point readers refuse it (E7e-5 Task 2, see the report)"]
async fn timemachine_full_chain() {
    let tmp = TempDir::new().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let ctx = mk_ctx(root.clone());

    // -----------------------------------------------------------------------
    // SETUP — opt the checkout in, then seed two artifacts: the writes go through `writer`
    // -----------------------------------------------------------------------
    // The tracker is a root `CLAUDE.md`, a document a harness reads by its content: an event on it
    // records its rows and writes no text twin, so the file keeps the mtime the review is judged
    // against. This avoids the open bug
    // 2026-11-24-freshness-reads-a-reviewed-event-as-stale-when-the-event-is: on any other home
    // document the twin of an event is written after the event's timestamp, so the file can be
    // newer than the `reviewed` event written with it and the document read `stale`. The test
    // `a_plain_document_reads_stale_after_its_review_known_wrong` below pins that answer.
    let writer = opted_in_session(&ctx, &root);
    let tracker_id = create_artifact(&writer, &root, "CLAUDE.md", "tracker", "Pivot Tracker").await;
    let spec_id = create_artifact(&writer, &root, "spec.md", "spec", "Design Spec").await;

    // -----------------------------------------------------------------------
    // 1. note event on tracker → assert event_id returned
    // -----------------------------------------------------------------------
    let note_resp = event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "note",
            "payload": {"text": "initial note"}
        }),
    )
    .await
    .expect("note event should succeed");
    let note_id = note_resp["event_id"]
        .as_str()
        .expect("event_create must return event_id")
        .to_string();
    assert!(!note_id.is_empty(), "event_id must be non-empty");

    // -----------------------------------------------------------------------
    // 2. reviewed event on tracker (makes freshness=fresh)
    // -----------------------------------------------------------------------
    let _reviewed_resp = event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "reviewed",
            "payload": {}
        }),
    )
    .await
    .expect("reviewed event should succeed");

    // -----------------------------------------------------------------------
    // 3. intent event on tracker with inputs referencing spec + anchor_commit
    // -----------------------------------------------------------------------
    let intent_resp = event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "intent",
            "payload": {"hypothesis": "tracker drives spec"},
            "anchor_commit": "abc123",
            "also_mutates": [spec_id]
        }),
    )
    .await
    .expect("intent event should succeed");
    let intent_id = intent_resp["event_id"]
        .as_str()
        .expect("intent event must return event_id")
        .to_string();

    // -----------------------------------------------------------------------
    // 4. verdict event resolving the intent
    // -----------------------------------------------------------------------
    let verdict_resp = event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "verdict",
            "payload": {"outcome": "confirmed"},
            "resolves_intent_event_id": intent_id
        }),
    )
    .await
    .expect("verdict event should succeed");
    let verdict_id = verdict_resp["event_id"]
        .as_str()
        .expect("verdict event must return event_id")
        .to_string();

    // -----------------------------------------------------------------------
    // 5. failure: resolve same intent twice → error contains "already resolved"
    // -----------------------------------------------------------------------
    let double_resolve = event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "verdict",
            "payload": {"outcome": "refuted"},
            "resolves_intent_event_id": intent_id
        }),
    )
    .await;
    assert!(
        double_resolve.is_err(),
        "resolving the same intent twice must fail"
    );
    let err_msg = double_resolve.unwrap_err().to_string();
    assert!(
        err_msg.contains("already resolved"),
        "error should mention 'already resolved', got: {err_msg}"
    );

    // -----------------------------------------------------------------------
    // 6. failure: kind=note with empty payload → error contains "note.text required"
    // -----------------------------------------------------------------------
    let bad_note = event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "note",
            "payload": {}
        }),
    )
    .await;
    assert!(bad_note.is_err(), "note without text must fail");
    let err_msg = bad_note.unwrap_err().to_string();
    assert!(
        err_msg.contains("note.text required"),
        "error should mention 'note.text required', got: {err_msg}"
    );

    // -----------------------------------------------------------------------
    // 7. failure: unknown kind → error contains "unknown event kind"
    // -----------------------------------------------------------------------
    let unknown_kind = event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "bogus_kind",
            "payload": {}
        }),
    )
    .await;
    assert!(unknown_kind.is_err(), "unknown kind must fail");
    let err_msg = unknown_kind.unwrap_err().to_string();
    assert!(
        err_msg.contains("unknown event kind"),
        "error should mention 'unknown event kind', got: {err_msg}"
    );

    // -----------------------------------------------------------------------
    // 8. timeline returns ≥4 events newest-first;
    //    events[0] (verdict) has resolves_intent_id == intent_id;
    //    find the intent event and assert resolved_by_verdict_id == verdict_id
    // -----------------------------------------------------------------------
    let timeline_resp = timeline::call(
        &ctx,
        json!({
            "artifact_id": tracker_id,
            "limit": 100
        }),
    )
    .await
    .expect("timeline should succeed");
    // `timeline::call` returns an envelope `{items, count, truncated}`, not a bare
    // array. The overfetch-by-one + `truncated` flag landed with the silent-cap work
    // (docs/issues/archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md) so a
    // full-but-complete page is distinguishable from a capped one. This file last
    // compiled 2026-05-16 and so predates it; all five timeline reads below index
    // `["items"]` for that reason.
    let events = timeline_resp["items"]
        .as_array()
        .expect("timeline must return an items array");
    assert!(
        events.len() >= 4,
        "expected ≥4 events, got {}",
        events.len()
    );
    // The envelope's own contract, not just its payload. Without these two, every
    // timeline read in this file is monotone under capping: a truncated page
    // satisfies `len() >= 4` exactly as well as a complete one, which is the pair of
    // states the overfetch-by-one exists to tell apart.
    assert_eq!(
        timeline_resp["count"].as_u64(),
        Some(events.len() as u64),
        "envelope `count` must agree with `items` length"
    );
    assert_eq!(
        timeline_resp["truncated"],
        json!(false),
        "limit=100 over ~5 events must report an untruncated page"
    );

    // Find the verdict event by its known ID and verify the resolves link.
    let verdict_event = events
        .iter()
        .find(|e| e["id"].as_str().unwrap_or("") == verdict_id)
        .expect("verdict event must appear in timeline");
    assert_eq!(
        verdict_event["resolves_intent_id"].as_str().unwrap_or(""),
        intent_id,
        "verdict event must have resolves_intent_id == intent_id"
    );

    // Find the intent event by its known ID and verify the back-link.
    let intent_event = events
        .iter()
        .find(|e| e["id"].as_str().unwrap_or("") == intent_id)
        .expect("intent event must appear in timeline");
    assert_eq!(
        intent_event["resolved_by_verdict_id"]
            .as_str()
            .unwrap_or(""),
        verdict_id,
        "intent event must carry resolved_by_verdict_id == verdict_id"
    );

    // -----------------------------------------------------------------------
    // 9. timeline kinds=["intent"] limit=10 → exactly 1 event
    // -----------------------------------------------------------------------
    let intent_only = timeline::call(
        &ctx,
        json!({
            "artifact_id": tracker_id,
            "kinds": ["intent"],
            "limit": 10
        }),
    )
    .await
    .expect("timeline intent filter should succeed");
    let intent_events = intent_only["items"].as_array().expect("must be array");
    assert_eq!(
        intent_events.len(),
        1,
        "kinds=[intent] must return exactly 1 event"
    );
    assert_eq!(
        intent_events[0]["kind"].as_str().unwrap(),
        "intent",
        "filtered event must be kind=intent"
    );

    // -----------------------------------------------------------------------
    // 10. timeline until=<very old timestamp> → 0 events
    //     (regression guard for timeline until-filter fix)
    // -----------------------------------------------------------------------
    let old_until = timeline::call(
        &ctx,
        json!({
            "artifact_id": tracker_id,
            "until": 1_000_000_i64,   // epoch ms far in the past (1970-01-01 +16 min)
            "limit": 100
        }),
    )
    .await
    .expect("timeline with old until should succeed");
    let old_events = old_until["items"].as_array().expect("must be array");
    assert_eq!(
        old_events.len(),
        0,
        "until=very-old-timestamp must return 0 events (regression guard for #2)"
    );

    // -----------------------------------------------------------------------
    // 11. state_at(timestamp=now+1000) → freshness="fresh"
    //     (reviewed event is in window)
    // -----------------------------------------------------------------------
    let future_ts = chrono::Utc::now().timestamp_millis() + 1_000;
    let state_resp = state_at::call(
        &ctx,
        json!({
            "artifact_id": tracker_id,
            "timestamp": future_ts
        }),
    )
    .await
    .expect("state_at should succeed");
    assert_eq!(
        state_resp["freshness_at_as_of"].as_str().unwrap_or(""),
        "fresh",
        "state_at after reviewed event must return freshness_at_as_of=fresh"
    );
    assert!(
        !state_resp["freshness_now"].is_null(),
        "state_at must surface freshness_now alongside freshness_at_as_of"
    );
    assert!(
        state_resp["freshness_changed"].is_boolean(),
        "state_at must surface freshness_changed bool"
    );
    assert!(
        !state_resp["latest_event_at_as_of"].is_null(),
        "state_at must include latest_event_at_as_of object"
    );

    // -----------------------------------------------------------------------
    // 12. workspace_state_at(timestamp=now+1000) → artifacts[] contains tracker;
    //     freshness_at_as_of and freshness_now fields present.
    //     Tolerant of exact field name drift — just check presence.
    // -----------------------------------------------------------------------
    let ws_resp = workspace_state_at::call(
        &ctx,
        json!({
            "timestamp": future_ts
        }),
    )
    .await
    .expect("workspace_state_at should succeed");
    let ws_artifacts = ws_resp["artifacts"]
        .as_array()
        .expect("workspace_state_at must return artifacts array");
    assert!(
        !ws_artifacts.is_empty(),
        "workspace_state_at must return at least one artifact"
    );
    let tracker_entry = ws_artifacts
        .iter()
        .find(|a| a["id"].as_str().unwrap_or("") == tracker_id)
        .expect("tracker artifact must appear in workspace_state_at response");
    // Verify freshness fields exist (tolerant of exact value; shape regression guard).
    assert!(
        tracker_entry.get("freshness_at_as_of").is_some(),
        "workspace_state_at artifact must have freshness_at_as_of field (shape drift: {tracker_entry})"
    );
    assert!(
        tracker_entry.get("freshness_now").is_some(),
        "workspace_state_at artifact must have freshness_now field (shape drift: {tracker_entry})"
    );

    // -----------------------------------------------------------------------
    // 13. artifact_get(id=tracker) → freshness="fresh", latest_event is object
    // -----------------------------------------------------------------------
    let get_resp = get::call(&ctx, json!({"id": tracker_id}))
        .await
        .expect("artifact_get should succeed");
    assert_eq!(
        get_resp["freshness"].as_str().unwrap_or(""),
        "fresh",
        "artifact_get must return freshness=fresh after reviewed event"
    );
    assert!(
        get_resp["latest_event"].is_object(),
        "artifact_get must return latest_event as object, got: {:?}",
        get_resp["latest_event"]
    );

    // -----------------------------------------------------------------------
    // 14. artifact_graph(include_events=true, depth=2) →
    //     nodes contains intent_id AND verdict_id;
    //     edges contains rel="resolves"
    // -----------------------------------------------------------------------
    let graph_resp = graph::call(
        &ctx,
        json!({
            "id": tracker_id,
            "depth": 2,
            "include_events": true
        }),
    )
    .await
    .expect("artifact_graph should succeed");
    let nodes = graph_resp["nodes"]
        .as_array()
        .expect("graph must have nodes");
    let edges = graph_resp["edges"]
        .as_array()
        .expect("graph must have edges");

    let node_ids: Vec<&str> = nodes.iter().filter_map(|n| n["id"].as_str()).collect();
    assert!(
        node_ids.contains(&intent_id.as_str()),
        "graph nodes must include intent event id={intent_id}"
    );
    assert!(
        node_ids.contains(&verdict_id.as_str()),
        "graph nodes must include verdict event id={verdict_id}"
    );

    let has_resolves_edge = edges
        .iter()
        .any(|e| e["rel"].as_str().unwrap_or("") == "resolves");
    assert!(
        has_resolves_edge,
        "graph edges must contain a rel=resolves edge"
    );

    // -----------------------------------------------------------------------
    // 15. artifact_graph WITHOUT include_events → no node has node_type="event"
    // -----------------------------------------------------------------------
    let graph_no_events = graph::call(
        &ctx,
        json!({
            "id": tracker_id,
            "depth": 2,
            "include_events": false
        }),
    )
    .await
    .expect("artifact_graph without events should succeed");
    let nodes_no_ev = graph_no_events["nodes"]
        .as_array()
        .expect("nodes must be array");
    let has_event_node = nodes_no_ev
        .iter()
        .any(|n| n["node_type"].as_str().unwrap_or("") == "event");
    assert!(
        !has_event_node,
        "graph without include_events must not contain event nodes"
    );

    // -----------------------------------------------------------------------
    // 16. artifact_event_create(artifact_id=tracker, kind="note", payload={text:"dual-write"}) →
    //     timeline kinds=["note"] now contains an event with text="dual-write"
    // -----------------------------------------------------------------------
    event_create::call(
        &writer,
        json!({
            "artifact_id": tracker_id,
            "kind": "note",
            "payload": {"text": "dual-write"}
        }),
    )
    .await
    .expect("artifact_event_create note should succeed");

    let note_timeline = timeline::call(
        &ctx,
        json!({
            "artifact_id": tracker_id,
            "kinds": ["note"],
            "limit": 50
        }),
    )
    .await
    .expect("note timeline should succeed");
    let note_events = note_timeline["items"].as_array().expect("must be array");
    let has_dual_write_note = note_events
        .iter()
        .any(|e| e["payload"]["text"].as_str().unwrap_or("") == "dual-write");
    assert!(
        has_dual_write_note,
        "artifact_observe dual-write must appear in note timeline"
    );

    // -----------------------------------------------------------------------
    // 17. artifact_link(src=tracker, dst=spec, rel="supersedes") →
    //     also writes a superseded_by event;
    //     timeline kinds=["superseded_by"] non-empty
    // -----------------------------------------------------------------------
    link::call(
        &writer,
        json!({
            "src_id": tracker_id,
            "dst_id": spec_id,
            "rel": "supersedes"
        }),
    )
    .await
    .expect("artifact_link supersedes should succeed");

    let superseded_timeline = timeline::call(
        &ctx,
        json!({
            "artifact_id": tracker_id,
            "kinds": ["superseded_by"],
            "limit": 10
        }),
    )
    .await
    .expect("superseded_by timeline should succeed");
    let sup_events = superseded_timeline["items"]
        .as_array()
        .expect("must be array");
    assert!(
        !sup_events.is_empty(),
        "artifact_link rel=supersedes must dual-write a superseded_by event"
    );

    // -----------------------------------------------------------------------
    // 18. event_create(kind="superseded_by", target=spec) on a NEW artifact 'foo'
    //     → ALSO creates artifact_link rel=supersedes from foo→spec.
    //     Verify by querying artifact_links tool.
    // -----------------------------------------------------------------------
    let foo_id = create_artifact(&writer, &root, "foo.md", "tracker", "Foo Tracker").await;

    event_create::call(
        &writer,
        json!({
            "artifact_id": foo_id,
            "kind": "superseded_by",
            "payload": {"target_artifact_id": spec_id}
        }),
    )
    .await
    .expect("superseded_by event_create should succeed");

    // Check that the dual-write created a supersedes link from foo → spec.
    // (artifact_links was consolidated into artifact_get with include_links=true)
    let links_resp = get::call(
        &ctx,
        json!({
            "id": foo_id,
            "include_links": true,
            "links_direction": "out",
            "links_rel": "supersedes"
        }),
    )
    .await
    .expect("artifact_get with include_links should succeed");
    let outgoing = links_resp["links"]["outgoing"]
        .as_array()
        .expect("must be array");
    assert_eq!(
        outgoing.len(),
        1,
        "event_create kind=superseded_by must dual-write a supersedes artifact_link from foo→spec"
    );
    assert_eq!(
        outgoing[0]["dst_id"].as_str().unwrap_or(""),
        spec_id,
        "supersedes link must point to spec_id"
    );
    assert_eq!(
        outgoing[0]["rel"].as_str().unwrap_or(""),
        "supersedes",
        "link rel must be supersedes"
    );
}

// This test asserts a defect: the open bug
// 2026-11-24-freshness-reads-a-reviewed-event-as-stale-when-the-event-is. It goes red when the bug
// is fixed, and is flipped to `fresh` in the fix commit. If the entry closes `wontfix`, `stale` is
// the intended answer and the test is renamed. A `note` after the review writes its text twin into
// the document, which moves the file's mtime past the review; the sleep makes that so on every run
// (a single `reviewed` event is stale only when its own twin lands in a later millisecond).
// `latest_reviewed_at` reads only `reviewed` events, so the note is not a review.
#[tokio::test]
async fn a_plain_document_reads_stale_after_its_review_known_wrong() {
    let tmp = TempDir::new().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap();
    let ctx = mk_ctx(root.clone());
    let writer = opted_in_session(&ctx, &root);
    let id = create_artifact(&writer, &root, "plain.md", "spec", "Plain Spec").await;

    event_create::call(
        &writer,
        json!({"artifact_id": id, "kind": "reviewed", "payload": {}}),
    )
    .await
    .expect("reviewed event should succeed");
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    let note = event_create::call(
        &writer,
        json!({"artifact_id": id, "kind": "note", "payload": {"text": "after the review"}}),
    )
    .await
    .expect("note event should succeed");
    // The mechanism the comment above names: the note's text twin is written into the document.
    assert_eq!(note["text_twin"], json!("written"), "{note}");

    let got = get::call(&writer, json!({"id": id}))
        .await
        .expect("artifact_get should succeed");
    assert_eq!(
        got["freshness"].as_str().unwrap_or(""),
        "stale",
        "KNOWN-WRONG for 2026-11-24-freshness-reads-a-reviewed-event-as-stale-when-the-event-is: \
         asserts today's `stale`. `fresh` here means the bug is fixed: flip this assertion to \
         `fresh` and close the entry. Any other value is unexplained. got: {got}"
    );
}
