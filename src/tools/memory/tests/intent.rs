//! The intent actions of the `memory` tool: `add`, `edit`, `drop` on a topic section, `add`,
//! `edit`, `now`, `close` on a box entry, `read` with `query`, `list` with `box`, and `reviewed`.
//! The section functions and the box route have their own tests (`src/memory/intent/`); these pin
//! what the tool adds on top: the dispatch, the write lock, the `topic`/`box` rule, the worktree
//! refusal, the re-embed warning, and the absent librarian runtime.

use super::*;

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::memory::semantic_store::test_support::InMemorySemanticMemoryStore;
use crate::memory::semantic_store::SemanticMemoryStore;
use crate::retrieval::embedder::DenseEmbedder;

/// The actions the schema advertises, in its order.
fn advertised() -> Vec<String> {
    Memory.input_schema()["properties"]["action"]["enum"]
        .as_array()
        .expect("the schema carries an action enum")
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect()
}

fn memories(dir: &tempfile::TempDir) -> std::path::PathBuf {
    dir.path().join(".codescout").join("memories")
}

/// The `RecoverableError` an expected refusal must be; a plain error would reach the client as
/// `isError: true` and abort sibling calls.
fn refusal(err: &anyhow::Error) -> &RecoverableError {
    err.downcast_ref::<RecoverableError>()
        .unwrap_or_else(|| panic!("expected a RecoverableError, got a plain error: {err:#}"))
}

#[test]
fn the_schema_advertises_the_ten_intent_actions_in_order() {
    assert_eq!(
        advertised(),
        ["read", "list", "add", "edit", "now", "close", "drop", "write", "delete", "reviewed"]
    );
    let schema = Memory.input_schema();
    let mut props: Vec<&str> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    props.sort_unstable();
    let mut want = vec![
        "action",
        "topic",
        "box",
        "subject",
        "kind",
        "content",
        "old_string",
        "new_string",
        "new_title",
        "status",
        "fields",
        "query",
        "limit",
        "sections",
        "force",
        "private",
        "include_private",
        "project_id",
    ];
    want.sort_unstable();
    assert_eq!(props, want, "title, bucket and id leave the schema");
}

#[test]
fn every_advertised_mutating_action_is_a_write_and_reads_are_not() {
    let actions = advertised();
    assert_eq!(actions.len(), 10, "{actions:?}");
    for action in &actions {
        let reads = matches!(action.as_str(), "read" | "list");
        assert_eq!(
            Memory.is_write(&json!({ "action": action })),
            !reads,
            "`{action}`: only read and list bypass the write lock"
        );
        // The same action on a box route keeps its answer: the lock follows the verb.
        assert_eq!(
            Memory.is_write(&json!({ "action": action, "box": "b", "query": "q" })),
            !reads,
            "`{action}` with a box"
        );
    }
    assert!(!Memory.is_write(&json!({ "action": "recall" })));
    assert!(
        !Memory.is_write(&json!({})),
        "a missing action is not a write"
    );
}

#[tokio::test]
async fn the_unadvertised_actions_stay_writes_and_stay_dispatched() {
    let actions = advertised();
    for action in ["remember", "recall", "forget", "refresh_anchors"] {
        assert!(
            !actions.iter().any(|a| a == action),
            "`{action}` is not advertised"
        );
    }
    for action in ["remember", "forget", "refresh_anchors"] {
        assert!(
            Memory.is_write(&json!({ "action": action })),
            "`{action}` still takes the write lock"
        );
    }

    let (dir, ctx) = test_ctx_with_project().await;
    let remembered = Memory
        .call(
            json!({ "action": "remember", "content": "a fact", "title": "t", "bucket": "code" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(remembered, json!("ok"));
    let recalled = Memory
        .call(json!({ "action": "recall", "query": "a fact" }), &ctx)
        .await
        .unwrap();
    let id = recalled["results"][0]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("recall found the remembered fact: {recalled}"))
        .to_string();
    assert_eq!(recalled["results"][0]["bucket"], json!("code"));
    let forgotten = Memory
        .call(json!({ "action": "forget", "id": id }), &ctx)
        .await
        .unwrap();
    assert_eq!(forgotten, json!("ok"));
    let after = Memory
        .call(json!({ "action": "recall", "query": "a fact" }), &ctx)
        .await
        .unwrap();
    assert_eq!(after["count"], json!(0), "forget removed it: {after}");

    seed(&memories(&dir), "kept", "# Kept\n");
    let refreshed = Memory
        .call(
            json!({ "action": "refresh_anchors", "topic": "kept" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(refreshed, json!("ok"));
}

#[tokio::test]
async fn reviewed_clears_staleness_as_refresh_anchors_does() {
    let (dir, ctx) = test_ctx_with_project().await;
    let memories_dir = memories(&dir);
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "v1").unwrap();
    Memory
        .call(
            json!({ "action": "write", "topic": "t", "content": "References `src/a.rs`." }),
            &ctx,
        )
        .await
        .unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "v2").unwrap();
    let sidecar = memories_dir.join("t.anchors.toml");
    let af = crate::memory::anchors::read_anchor_file(&sidecar).unwrap();
    assert!(
        !crate::memory::anchors::check_path_staleness(dir.path(), &af)
            .unwrap()
            .is_fresh()
    );

    let result = Memory
        .call(json!({ "action": "reviewed", "topic": "t" }), &ctx)
        .await
        .unwrap();
    assert_eq!(result["status"], "ok");
    assert_eq!(
        result["rehashed_changed"],
        json!(["src/a.rs"]),
        "the changed anchor is named: {result}"
    );
    let af = crate::memory::anchors::read_anchor_file(&sidecar).unwrap();
    assert!(
        crate::memory::anchors::check_path_staleness(dir.path(), &af)
            .unwrap()
            .is_fresh()
    );
    assert_eq!(
        std::fs::read_to_string(memories_dir.join("t.md")).unwrap(),
        "References `src/a.rs`.",
        "reviewed leaves the text as it is"
    );
}
/// The bug's case: two anchored paths both drifted, and `reviewed` names both. Before, it answered
/// `"ok"`, so a caller who had changed one file also accepted the other without being told.
#[tokio::test]
async fn reviewed_names_every_anchored_path_whose_hash_had_changed() {
    let (dir, ctx) = test_ctx_with_project().await;
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "a1").unwrap();
    std::fs::write(dir.path().join("src/b.rs"), "b1").unwrap();
    Memory
        .call(
            json!({ "action": "write", "topic": "t",
                    "content": "References `src/a.rs` and `src/b.rs`." }),
            &ctx,
        )
        .await
        .unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "a2").unwrap();
    std::fs::write(dir.path().join("src/b.rs"), "b2").unwrap();

    let result = Memory
        .call(json!({ "action": "reviewed", "topic": "t" }), &ctx)
        .await
        .unwrap();

    assert_eq!(
        result["rehashed_changed"],
        json!(["src/a.rs", "src/b.rs"]),
        "{result}"
    );
    assert!(result["hint"].as_str().is_some(), "{result}");
}

/// With nothing changed since the last review the answer stays the plain `"ok"`: the response is
/// silent when it has nothing to say.
#[tokio::test]
async fn reviewed_on_a_topic_with_no_changed_anchor_answers_plain_ok() {
    let (dir, ctx) = test_ctx_with_project().await;
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/a.rs"), "a1").unwrap();
    Memory
        .call(
            json!({ "action": "write", "topic": "t", "content": "References `src/a.rs`." }),
            &ctx,
        )
        .await
        .unwrap();

    let result = Memory
        .call(json!({ "action": "reviewed", "topic": "t" }), &ctx)
        .await
        .unwrap();

    assert_eq!(result, json!("ok"));
}
/// A section verb that meets a store another writer holds for its whole wait answers a refusal
/// that says to retry, not a plain error that would reach the client as `isError: true`. The
/// refusal is found by the type of the timeout, so a `.context(...)` laid over it later cannot
/// hide it. The test waits out the 5 s of the lock limit and asserts no upper bound, so a loaded
/// host only makes it slower.
#[tokio::test]
async fn a_section_verb_on_a_store_another_writer_holds_is_a_refusal_that_says_to_retry() {
    let (dir, ctx) = test_ctx_with_project().await;
    let text = "# Notes\n\n## Keep\n\nkept\n";
    seed(&memories(&dir), "notes", text);
    let store = crate::memory::MemoryStore::from_dir(memories(&dir)).unwrap();
    let _held = crate::memory::hold_lease(&store, "notes").unwrap();

    let err = Memory
        .call(
            json!({ "action": "add", "topic": "notes", "subject": "New", "content": "first" }),
            &ctx,
        )
        .await
        .unwrap_err();

    let r = refusal(&err);
    assert!(r.message.contains("was not changed"), "{r}");
    assert!(
        r.hint().is_some_and(|h| h.contains("retry the call")),
        "{r}"
    );
    assert_eq!(
        std::fs::read_to_string(memories(&dir).join("notes.md")).unwrap(),
        text,
        "the refused call wrote nothing"
    );
}

#[tokio::test]
async fn add_with_neither_topic_nor_box_names_both() {
    let (_dir, ctx) = test_ctx_with_project().await;
    for action in ["add", "edit", "now", "close", "drop"] {
        let err = Memory
            .call(
                json!({ "action": action, "subject": "S", "content": "c" }),
                &ctx,
            )
            .await
            .unwrap_err();
        let r = refusal(&err);
        assert!(
            r.message.contains("`topic`") && r.message.contains("`box`"),
            "`{action}`: {r}"
        );
        assert!(r.hint().is_some(), "`{action}` carries a hint: {r}");
    }
}

#[tokio::test]
async fn add_with_both_topic_and_box_is_refused() {
    let (dir, ctx) = test_ctx_with_project().await;
    seed(&memories(&dir), "notes", "# Notes\n");
    let err = Memory
        .call(
            json!({
                "action": "add", "topic": "notes", "box": "residuals",
                "subject": "S", "content": "c", "kind": "finding"
            }),
            &ctx,
        )
        .await
        .unwrap_err();
    let r = refusal(&err);
    assert!(
        r.message.contains("`topic`") && r.message.contains("`box`"),
        "{r}"
    );
    assert_eq!(
        std::fs::read_to_string(memories(&dir).join("notes.md")).unwrap(),
        "# Notes\n",
        "a refused call writes nothing"
    );
}

#[tokio::test]
async fn drop_on_a_box_and_now_on_a_topic_are_refused_by_name() {
    let (dir, ctx) = test_ctx_with_project().await;
    seed(&memories(&dir), "notes", "# Notes\n\n## S\n\nx\n");
    let err = Memory
        .call(
            json!({ "action": "drop", "box": "residuals", "subject": "S" }),
            &ctx,
        )
        .await
        .unwrap_err();
    let r = refusal(&err);
    assert!(r.message.contains("topic"), "{r}");
    for action in ["now", "close"] {
        let err = Memory
            .call(
                json!({ "action": action, "topic": "notes", "subject": "S", "content": "c", "status": "done" }),
                &ctx,
            )
            .await
            .unwrap_err();
        let r = refusal(&err);
        assert!(r.message.contains("box"), "`{action}`: {r}");
        assert!(r.hint().is_some(), "`{action}`: {r}");
    }
}

/// A linked worktree sees the main checkout's topics, but a section verb never writes there and
/// never makes a shadow copy here: it refuses, naming the main checkout.
#[tokio::test]
async fn add_to_a_topic_held_only_by_main_refuses_and_names_main() {
    let (dir, ctx) = test_ctx_with_project().await;
    let main = tempdir().unwrap();
    let main_memories = main.path().join(".codescout").join("memories");
    let wt_memories = memories(&dir);
    seed(&main_memories, "only-in-main", "# M\n\n## S\n\nx\n");
    make_linked_worktree_of(dir.path(), main.path());

    for (action, extra) in [
        ("add", json!({ "content": "more" })),
        ("edit", json!({ "old_string": "x", "new_string": "y" })),
        ("drop", json!({})),
    ] {
        let mut input = json!({ "action": action, "topic": "only-in-main", "subject": "S" });
        for (k, v) in extra.as_object().unwrap() {
            input[k] = v.clone();
        }
        let err = Memory.call(input, &ctx).await.unwrap_err();
        let r = refusal(&err);
        assert!(
            r.message.contains(&main_memories.display().to_string()),
            "`{action}` names the main checkout: {r}"
        );
        assert!(r.hint().is_some(), "`{action}`: {r}");
        assert!(
            !wt_memories.join("only-in-main.md").exists(),
            "`{action}` made no shadow copy in the worktree"
        );
        assert_eq!(
            std::fs::read_to_string(main_memories.join("only-in-main.md")).unwrap(),
            "# M\n\n## S\n\nx\n",
            "`{action}` left the main checkout untouched"
        );
    }
}

#[tokio::test]
async fn box_actions_without_a_doc_tool_say_the_librarian_runtime_is_absent() {
    let (_dir, ctx) = test_ctx_with_project().await;
    assert!(
        ctx.agent.box_doc().is_none(),
        "precondition: the slot is empty"
    );
    for input in [
        json!({ "action": "add", "box": "b", "kind": "finding", "subject": "S", "content": "c" }),
        json!({ "action": "edit", "box": "b", "subject": "S", "old_string": "a", "new_string": "b" }),
        json!({ "action": "now", "box": "b", "subject": "S", "content": "c" }),
        json!({ "action": "close", "box": "b", "subject": "S", "status": "done", "content": "c" }),
        json!({ "action": "list", "box": "b" }),
        json!({ "action": "read", "box": "b", "query": "q" }),
    ] {
        let err = Memory.call(input.clone(), &ctx).await.unwrap_err();
        let r = refusal(&err);
        assert!(r.message.contains("librarian runtime"), "{input}: {r}");
        assert!(
            r.hint().is_some_and(|h| h.contains("topic")),
            "{input}: the hint names the topic route that still works: {r}"
        );
    }
}

#[tokio::test]
async fn topic_actions_work_without_a_doc_tool() {
    let (dir, ctx) = test_ctx_with_project().await;
    assert!(
        ctx.agent.box_doc().is_none(),
        "precondition: the slot is empty"
    );
    let file = memories(&dir).join("notes.md");
    seed(&memories(&dir), "notes", "# Notes\n\n## Keep\n\nkept\n");

    let added = Memory
        .call(
            json!({ "action": "add", "topic": "notes", "subject": "New", "content": "first" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_memory_write_ok(&added);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("## New\n\nfirst"),
        "add created the section"
    );

    let edited = Memory
        .call(
            json!({
                "action": "edit", "topic": "notes", "subject": "New",
                "old_string": "first", "new_string": "second"
            }),
            &ctx,
        )
        .await
        .unwrap();
    assert_memory_write_ok(&edited);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("## New\n\nsecond") && !text.contains("first"),
        "{text}"
    );

    let dropped = Memory
        .call(
            json!({ "action": "drop", "topic": "notes", "subject": "New" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_memory_write_ok(&dropped);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("## New"), "{text}");
    assert!(text.contains("## Keep\n\nkept"), "{text}");

    let read = Memory
        .call(json!({ "action": "read", "topic": "notes" }), &ctx)
        .await
        .unwrap();
    assert_eq!(read["content"], json!(text));
    let list = Memory
        .call(json!({ "action": "list" }), &ctx)
        .await
        .unwrap();
    assert_eq!(list["topics"], json!(["notes"]));
}

#[tokio::test]
async fn read_with_query_returns_what_recall_returns() {
    let (_dir, ctx) = test_ctx_with_project().await;
    for (title, content) in [("one", "migration default path"), ("two", "lock timeout")] {
        Memory
            .call(
                json!({ "action": "remember", "content": content, "title": title, "bucket": "code" }),
                &ctx,
            )
            .await
            .unwrap();
    }
    let query = json!({ "query": "migration default path", "limit": 5 });
    let mut recall = query.clone();
    recall["action"] = json!("recall");
    let mut read = query;
    read["action"] = json!("read");

    let recalled = Memory.call(recall, &ctx).await.unwrap();
    let read = Memory.call(read, &ctx).await.unwrap();
    let mut titles: Vec<&str> = recalled["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["title"].as_str().unwrap())
        .collect();
    titles.sort_unstable();
    assert_eq!(
        titles,
        ["one", "two"],
        "the fixture is not vacuous: {recalled}"
    );
    assert_eq!(read, recalled, "read with query is the recall path");
}

#[tokio::test]
async fn a_zero_hit_read_with_a_query_names_the_store_it_searched() {
    let (_dir, ctx) = test_ctx_with_project().await;
    let project = semantic_project_key(&json!({}), &ctx).await.unwrap();

    let read = Memory
        .call(json!({ "action": "read", "query": "nothing here" }), &ctx)
        .await
        .unwrap();
    assert_eq!(
        read["count"],
        json!(0),
        "the fixture holds no memory: {read}"
    );
    let note = read["note"]
        .as_str()
        .unwrap_or_else(|| panic!("a zero names its scope: {read}"));
    assert!(note.contains("semantic memory store"), "{note}");
    assert!(note.contains(&format!("`{project}`")), "{note}");
    assert!(note.contains("`nothing here`"), "{note}");
    assert!(
        read["hint"]
            .as_str()
            .is_some_and(|h| h.contains("memory(action=\"list\")")),
        "{read}"
    );

    // The unadvertised `recall` stays as it was: no note, and the rest of the answer is the same.
    let recalled = Memory
        .call(json!({ "action": "recall", "query": "nothing here" }), &ctx)
        .await
        .unwrap();
    assert!(recalled.get("note").is_none(), "{recalled}");
    assert!(recalled.get("hint").is_none(), "{recalled}");
    let mut without_scope = read.clone();
    without_scope.as_object_mut().unwrap().remove("note");
    without_scope.as_object_mut().unwrap().remove("hint");
    assert_eq!(without_scope, recalled);
}

/// A zero that `limit: 0` made is not an absence: recall answers `count: 0, has_more: true` when
/// a memory matches, and the read then carries no note that says nothing matched.
#[tokio::test]
async fn a_read_with_a_query_and_limit_zero_that_has_more_carries_no_zero_hit_note() {
    let (_dir, ctx) = test_ctx_with_project().await;
    Memory
        .call(
            json!({
                "action": "remember", "content": "migration default path", "title": "one",
                "bucket": "code"
            }),
            &ctx,
        )
        .await
        .unwrap();
    let read = Memory
        .call(
            json!({ "action": "read", "query": "migration default path", "limit": 0 }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(read["count"], json!(0), "{read}");
    assert_eq!(
        read["has_more"],
        json!(true),
        "the fixture is not vacuous: {read}"
    );
    assert!(
        read.get("note").is_none(),
        "a capped zero is not reported as no match: {read}"
    );
    assert!(read.get("hint").is_none(), "{read}");
}

/// The bug the section verbs were fixed for, on `delete`: a topic only the member's own layout
/// holds was answered `"ok"` with the file and the listing unchanged (and its semantic copy
/// deleted). It is refused now, naming the layout and the file, with nothing removed; the hint's
/// remedy, a call pinned to the member's root, then removes the file.
#[tokio::test]
async fn delete_of_a_topic_only_the_other_layout_holds_is_refused_and_removes_nothing() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    let own = local_layout_dir(&root);
    seed(&own, "only-local", "# L\n\n## S\n\nx\n");

    let err = Memory
        .call(
            json!({ "action": "delete", "topic": "only-local", "project_id": "svc" }),
            &ctx,
        )
        .await
        .expect_err("a delete that removes nothing must not answer ok");
    let r = refusal(&err);
    assert!(
        r.message.contains(&crate::util::fs::to_forward_slash(&own)),
        "names the layout that holds the topic: {r}"
    );
    assert!(r.message.contains("only-local.md"), "names the file: {r}");
    assert!(
        own.join("only-local.md").exists(),
        "the refused delete removed nothing"
    );
    let listed = Memory
        .call(json!({ "action": "list", "project_id": "svc" }), &ctx)
        .await
        .unwrap();
    assert!(
        listed.to_string().contains("only-local"),
        "the topic is still listed: {listed}"
    );

    // The remedy the hint names: the same delete, pinned to the member's root, without project_id.
    let member = root.join("svc");
    let pinned = ToolContext {
        agent: ctx.agent.clone(),
        lsp: ctx.lsp.clone(),
        output_buffer: ctx.output_buffer.clone(),
        progress: None,
        peer: None,
        section_coverage: ctx.section_coverage.clone(),
        guide_hints_emitted: ctx.guide_hints_emitted.clone(),
        workspace_override: Some(member),
    };
    Memory
        .call(
            json!({ "action": "delete", "topic": "only-local" }),
            &pinned,
        )
        .await
        .unwrap_or_else(|e| panic!("the pinned delete reaches the member's layout: {e:#}"));
    assert!(
        !own.join("only-local.md").exists(),
        "the pinned delete removed the member's file"
    );
}

/// A workspace member reached by id reads its own layout (`<member>/.codescout/memories`) beside
/// the write target (`<workspace>/.codescout/projects/<id>/memories`). A section verb on a topic
/// only the member's own layout holds is refused, naming that layout and the file, and never
/// steering to a `write` that would shadow it. The hint's remedy, a call pinned to the member's
/// root, is run here and changes the member's file.
#[tokio::test]
async fn a_section_verb_on_a_topic_only_the_other_layout_holds_is_refused_without_a_write_hint() {
    let (_dir, root, ctx) = workspace_ctx_with_sub_project().await;
    let own = local_layout_dir(&root);
    let target = ws_layout_dir(&root);
    let original = "# L\n\n## S\n\nx\n";
    seed(&own, "only-local", original);

    for (action, extra) in [
        ("add", json!({ "content": "more" })),
        ("edit", json!({ "old_string": "x", "new_string": "y" })),
        ("drop", json!({})),
    ] {
        let mut input = json!({
            "action": action, "topic": "only-local", "subject": "S", "project_id": "svc"
        });
        for (k, v) in extra.as_object().unwrap() {
            input[k] = v.clone();
        }
        let err = Memory.call(input, &ctx).await.unwrap_err();
        let r = refusal(&err);
        assert!(
            r.message.contains(&crate::util::fs::to_forward_slash(&own)),
            "`{action}` names the layout that holds the topic: {r}"
        );
        assert!(
            r.message.contains("only-local.md"),
            "`{action}` names the file: {r}"
        );
        let hint = r
            .hint()
            .unwrap_or_else(|| panic!("`{action}` has a hint: {r}"));
        assert!(
            !hint.contains("action=\"write\""),
            "`{action}` must not steer to memory(action=\"write\"): {hint}"
        );
        assert!(!format!("{r}").contains("memory(action=\"write\")"), "{r}");
        assert!(
            !target.join("only-local.md").exists(),
            "`{action}` made no copy in the write target"
        );
        assert_eq!(
            std::fs::read_to_string(own.join("only-local.md")).unwrap(),
            original
        );
    }

    // The remedy the hint names: the same verb, pinned to the member's root, without project_id.
    let member = root.join("svc");
    let hint = {
        let err = Memory
            .call(
                json!({
                    "action": "add", "topic": "only-local", "subject": "S",
                    "content": "more", "project_id": "svc"
                }),
                &ctx,
            )
            .await
            .unwrap_err();
        refusal(&err).hint().unwrap().to_string()
    };
    assert!(
        hint.contains(&format!(
            "workspace=\"{}\"",
            crate::util::fs::to_forward_slash(&member)
        )),
        "{hint}"
    );
    let pinned = ToolContext {
        agent: ctx.agent.clone(),
        lsp: ctx.lsp.clone(),
        output_buffer: ctx.output_buffer.clone(),
        progress: None,
        peer: None,
        section_coverage: ctx.section_coverage.clone(),
        guide_hints_emitted: ctx.guide_hints_emitted.clone(),
        workspace_override: Some(member.clone()),
    };
    let added = Memory
        .call(
            json!({ "action": "add", "topic": "only-local", "subject": "S", "content": "more" }),
            &pinned,
        )
        .await
        .unwrap_or_else(|e| panic!("the pinned call reaches the member's layout: {e:#}"));
    assert_memory_write_ok(&added);
    assert!(
        std::fs::read_to_string(own.join("only-local.md"))
            .unwrap()
            .contains("x\n\nmore"),
        "the member's own file changed"
    );
    assert!(!target.join("only-local.md").exists(), "still no copy");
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
async fn add_reports_a_failed_reembed_in_warnings() {
    let (dir, ctx) = test_ctx_with_project_raw().await;
    let attempts = Arc::new(AtomicUsize::new(0));
    ctx.agent
        .set_memory_embedder_for_test(
            Arc::new(FailingEmbedder(attempts.clone())) as Arc<dyn DenseEmbedder>
        )
        .map_err(|_| ())
        .expect("set embedder");
    ctx.agent
        .set_semantic_memory_store_for_test(
            Arc::new(InMemorySemanticMemoryStore::new()) as Arc<dyn SemanticMemoryStore>
        )
        .map_err(|_| ())
        .expect("set store");
    seed(&memories(&dir), "notes", "# Notes\n");

    let r = Memory
        .call(
            json!({ "action": "add", "topic": "notes", "subject": "S", "content": "fact" }),
            &ctx,
        )
        .await
        .unwrap();
    assert_eq!(r["status"], json!("ok"), "the file write succeeds: {r}");
    let warnings = r["warnings"].as_array().expect("a warnings array");
    assert_eq!(
        warnings
            .iter()
            .filter(|w| w.as_str().unwrap_or("").contains("cross-embed failed"))
            .count(),
        1,
        "the failed re-embed is reported once: {r}"
    );
    assert_eq!(attempts.load(Ordering::SeqCst), 1, "one re-embed attempt");
    assert!(std::fs::read_to_string(memories(&dir).join("notes.md"))
        .unwrap()
        .contains("## S\n\nfact"));
}

#[tokio::test]
async fn edit_with_an_absent_old_string_names_the_dirs_it_searched() {
    let (dir, ctx) = test_ctx_with_project().await;
    let original = "# Notes\n\n## S\n\nthe text\n";
    seed(&memories(&dir), "notes", original);

    let err = Memory
        .call(
            json!({
                "action": "edit", "topic": "notes", "subject": "S",
                "old_string": "absent", "new_string": "x"
            }),
            &ctx,
        )
        .await
        .unwrap_err();
    let r = refusal(&err);
    assert!(r.message.contains("topic `notes`"), "{r}");
    assert_eq!(
        r.message.matches("in topic").count(),
        1,
        "the scope is put on the message once: {r}"
    );
    let searched = r.extra["searched"]
        .as_array()
        .unwrap_or_else(|| panic!("the refusal names the dirs it searched: {}", r.to_body()));
    let primary = resolve_memory_dir(&json!({}), &ctx).await.unwrap();
    assert_eq!(
        searched,
        &vec![json!(crate::util::fs::to_forward_slash(&primary))],
        "{}",
        r.to_body()
    );
    assert!(r.hint().is_some(), "{r}");
    assert_eq!(
        std::fs::read_to_string(memories(&dir).join("notes.md")).unwrap(),
        original
    );
}

/// The box route, end to end through the tool: the slot on `Agent` holds a real `doc` adapter over
/// a catalog rooted at the project, built as the box route's own tests build it.
mod with_a_doc_tool {
    use super::*;

    use crate::librarian::adapter::adapters_for;
    use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::embedding::EmbeddingService;
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;

    const VECTOR: [f32; 4] = [1.0, 0.0, 0.0, 0.0];

    struct UnitEmbedder;
    #[async_trait::async_trait]
    impl codescout_embed::Embedder for UnitEmbedder {
        fn dimensions(&self) -> usize {
            VECTOR.len()
        }
        async fn embed(&self, texts: &[&str]) -> anyhow::Result<Vec<Vec<f32>>> {
            Ok(texts.iter().map(|_| VECTOR.to_vec()).collect())
        }
    }

    /// The tool context of a call made by `agent`, pinned to `pin` when one is given (the
    /// `workspace` parameter of a call lands there).
    fn call_ctx(agent: Agent, pin: Option<std::path::PathBuf>) -> ToolContext {
        ToolContext {
            agent,
            lsp: lsp(),
            output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
            progress: None,
            peer: None,
            section_coverage: Arc::new(std::sync::Mutex::new(
                crate::tools::section_coverage::SectionCoverage::new(),
            )),
            guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
            workspace_override: pin,
        }
    }

    /// The `doc` tool over an in-memory catalog whose one root is `root`.
    fn doc_over(root: &std::path::Path) -> Arc<dyn Tool> {
        let lib = Arc::new(
            TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
                .with_root(Root {
                    name: "r".into(),
                    path: root.to_path_buf(),
                })
                .with_embedding(Arc::new(EmbeddingService::new(Arc::new(UnitEmbedder))))
                .with_artifact_store(Arc::new(InMemoryArtifactStore::default()))
                .build(),
        );
        adapters_for(lib)
            .into_iter()
            .find(|t| t.name() == "doc")
            .expect("the `doc` tool must be registered")
    }

    /// The box `notes` (kind `finding`, statuses `open` and terminal `done`), made through `doc`.
    async fn make_notes_box(ctx: &ToolContext) {
        let created = ctx
            .agent
            .box_doc()
            .unwrap()
            .call(
                json!({
                    "action": "create",
                    "kind": "collection",
                    "rel_path": "docs/boxes/notes/notes/readme.md",
                    "title": "Box notes",
                    "extra": {
                        "lifetime": "ledger",
                "entry_kinds": ["finding"],
                        "statuses": { "open": "open", "done": "terminal" },
                        "initial_status": "open"
                    },
                    "body": "A box.\n"
                }),
                ctx,
            )
            .await;
        created.unwrap_or_else(|e| panic!("making the box: {e:#}"));
    }

    /// A git checkout with the `doc` tool in the agent's slot, and the tool context of a call.
    async fn fixture() -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
        let tmp = tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("proj");
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        git2::Repository::init(&root).unwrap();
        let agent = Agent::new(Some(root.clone())).await.unwrap();
        agent.set_box_doc(doc_over(&root));
        let ctx = call_ctx(agent, None);
        make_notes_box(&ctx).await;
        (tmp, root, ctx)
    }

    // mutation: the MCP `edit` drops `status`, so it asks for `old_string` or changes nothing.
    #[tokio::test]
    async fn box_edit_takes_a_status_through_the_memory_route() {
        let (_tmp, _root, ctx) = fixture().await;
        Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Lock wait", "content": "The lock waits five seconds.\n"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));

        let err = Memory
            .call(
                json!({ "action": "edit", "box": "notes", "subject": "Lock wait", "status": "done" }),
                &ctx,
            )
            .await
            .expect_err("a terminal status is `close`");
        let text = format!("{err:#}");
        assert!(text.contains("is terminal; use close"), "{text}");

        let moved = Memory
            .call(
                json!({ "action": "edit", "box": "notes", "subject": "Lock wait", "status": "open" }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("edit status: {e:#}"));
        assert_eq!(moved["status"], json!("open"), "{moved}");
    }

    #[tokio::test]
    async fn box_edit_sets_the_title_through_the_memory_route_and_refuses_what_it_cannot() {
        let (_tmp, _root, ctx) = fixture().await;
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Lock wait", "content": "The lock waits five seconds.\n"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));
        let path = added["entry"]["path"].as_str().unwrap().to_string();
        let before = std::fs::read_to_string(&path).unwrap();

        // Nothing is written by a refusal: a mix of the two kinds, a `fields` that is no object, an
        // undeclared field, and a set that changes nothing.
        for (input, says) in [
            (
                json!({
                    "action": "edit", "box": "notes", "subject": "Lock wait",
                    "new_title": "Lock timing", "old_string": "five", "new_string": "5"
                }),
                "one kind of change per call",
            ),
            (
                json!({ "action": "edit", "box": "notes", "subject": "Lock wait", "fields": [1] }),
                "`fields` must be a JSON object",
            ),
            (
                json!({
                    "action": "edit", "box": "notes", "subject": "Lock wait",
                    "new_title": "Lock timing", "fields": { "bogus": 1 }
                }),
                "bogus",
            ),
            (
                json!({ "action": "edit", "box": "notes", "subject": "Lock wait", "fields": {} }),
                "nothing to change",
            ),
        ] {
            let err = Memory
                .call(input.clone(), &ctx)
                .await
                .expect_err(&format!("{input}"));
            let text = format!("{err:#}");
            assert!(text.contains(says), "{input}: {text}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), before, "{input}");
        }

        // The title alone: the entry is found by its new title, and the body is the same.
        Memory
            .call(
                json!({
                    "action": "edit", "box": "notes", "subject": "Lock wait", "new_title": "Lock timing"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("edit title: {e:#}"));
        let listed = Memory
            .call(json!({ "action": "list", "box": "notes" }), &ctx)
            .await
            .unwrap();
        assert_eq!(
            listed["entries"][0]["title"],
            json!("Lock timing"),
            "{listed}"
        );
        let after = std::fs::read_to_string(&path).unwrap();
        assert!(after.contains("The lock waits five seconds."), "{after}");
    }

    #[tokio::test]
    async fn box_actions_reach_the_registered_doc_tool() {
        let (_tmp, _root, ctx) = fixture().await;
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Lock wait", "content": "The lock waits five seconds.\n"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));
        assert_eq!(added["committed"], json!(false), "{added}");
        let path = added["entry"]["path"].as_str().unwrap().to_string();

        let listed = Memory
            .call(json!({ "action": "list", "box": "notes" }), &ctx)
            .await
            .unwrap();
        assert_eq!(listed["count"], json!(1), "{listed}");
        assert_eq!(listed["entries"][0]["title"], json!("Lock wait"));

        Memory
            .call(
                json!({
                    "action": "edit", "box": "notes", "subject": "Lock wait",
                    "old_string": "five", "new_string": "5"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("edit: {e:#}"));
        Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Lock wait", "content": "measuring" }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("now: {e:#}"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("waits 5 seconds"), "{text}");
        assert!(text.contains("## Now\n\nmeasuring"), "{text}");

        let found = Memory
            .call(
                json!({ "action": "read", "box": "notes", "query": "lock" }),
                &ctx,
            )
            .await
            .unwrap();
        // No row is embedded in this fixture, so the search finds nothing; the answer still shows
        // it went to that box's query (box_query's own tests pin its hits).
        assert_eq!(found["box"], json!("notes"), "{found}");
        assert_eq!(found["query"], json!("lock"), "{found}");
        assert!(
            found["note"].as_str().is_some_and(|n| n.contains("notes")),
            "{found}"
        );

        let closed = Memory
            .call(
                json!({
                    "action": "close", "box": "notes", "subject": "Lock wait",
                    "status": "done", "content": "measured"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("close: {e:#}"));
        assert_eq!(closed["status"], json!("done"), "{closed}");
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("## Closed\n\nmeasured"));
    }
    /// `close` of an entry that is closed already is refused by the box function, as it is on the
    /// command line: a refusal naming the entry and its status, and nothing is written.
    #[tokio::test]
    async fn close_of_an_entry_that_is_closed_already_is_a_refusal_and_writes_nothing() {
        let (_tmp, _root, ctx) = fixture().await;
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Lock wait", "content": "The lock waits five seconds.\n"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));
        let path = added["entry"]["path"].as_str().unwrap().to_string();
        let close = |reason: &str| {
            json!({
                "action": "close", "box": "notes", "subject": "Lock wait",
                "status": "done", "content": reason
            })
        };
        Memory
            .call(close("measured"), &ctx)
            .await
            .unwrap_or_else(|e| panic!("the first close: {e:#}"));
        let closed = std::fs::read_to_string(&path).unwrap();

        let err = Memory
            .call(close("measured again"), &ctx)
            .await
            .unwrap_err();

        let r = refusal(&err);
        assert!(
            r.message.contains("closed already") && r.message.contains("its status is `done`"),
            "{r}"
        );
        assert!(
            r.guidance
                .as_ref()
                .is_some_and(|g| g.text().contains("`edit`")),
            "the refusal says what to do instead: {r}"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            closed,
            "a refused close writes nothing"
        );
    }

    /// `list` with `box` leaves out the closed entry and says how many: `not_listed` in the answer.
    #[tokio::test]
    async fn list_with_a_box_counts_the_closed_entries_it_leaves_out() {
        let (_tmp, _root, ctx) = fixture().await;
        for subject in ["Open one", "Closed one"] {
            Memory
                .call(
                    json!({
                        "action": "add", "box": "notes", "kind": "finding",
                        "subject": subject, "content": "body\n"
                    }),
                    &ctx,
                )
                .await
                .unwrap_or_else(|e| panic!("add: {e:#}"));
        }
        Memory
            .call(
                json!({
                    "action": "close", "box": "notes", "subject": "Closed one",
                    "status": "done", "content": "measured"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("close: {e:#}"));

        let listed = Memory
            .call(json!({ "action": "list", "box": "notes" }), &ctx)
            .await
            .unwrap();

        assert_eq!(listed["count"], json!(1), "{listed}");
        assert_eq!(listed["entries"][0]["title"], json!("Open one"), "{listed}");
        assert_eq!(
            listed["not_listed"],
            json!({ "terminal": 1, "archived": 0 }),
            "{listed}"
        );
    }

    /// An entry whose `Now` and `Closed` are `###` headings under a `##` goal: `now` and `close`
    /// replace them where they are, through the tool, and add no `## Now` or `## Closed`.
    #[tokio::test]
    async fn now_and_close_reach_sections_at_a_deeper_level_than_the_entrys() {
        let (_tmp, _root, ctx) = fixture().await;
        let body = "## Goal\n\ng\n\n### Now\n\nstate\n\n### Closed\n\nold reason\n";
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Deep now", "content": body
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));
        let path = added["entry"]["path"].as_str().unwrap().to_string();

        Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Deep now", "content": "fresh" }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("now: {e:#}"));
        Memory
            .call(
                json!({
                    "action": "close", "box": "notes", "subject": "Deep now",
                    "status": "done", "content": "new reason"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("close: {e:#}"));

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("## Goal\n\ng\n\n### Now\n\nfresh\n\n### Closed\n\nnew reason\n"),
            "{text}"
        );
        assert!(
            !text.contains("state") && !text.contains("old reason"),
            "{text}"
        );
        for name in ["Now", "Closed"] {
            let headings = text
                .lines()
                .filter(|l| l.starts_with('#') && l.trim_start_matches('#').trim() == name)
                .count();
            assert_eq!(
                headings, 1,
                "one {name} heading, no second one added: {text}"
            );
        }
    }
    /// A box `now` whose new body would balance an entry's unbalanced fences (the stray fence is in
    /// `Now`) is refused through the tool, the entry is left as it was, and the remedy names the
    /// call that edits an entry anywhere: `memory(action="edit", box=...)`.
    #[tokio::test]
    async fn now_that_would_balance_an_entrys_fences_names_the_box_edit_remedy() {
        let (_tmp, _root, ctx) = fixture().await;
        let body = "## Goal\n\ng\n\n## Now\n\n```\nstate\n";
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Stray fence", "content": body
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));
        let path = added["entry"]["path"].as_str().unwrap().to_string();
        let before = std::fs::read_to_string(&path).unwrap();

        let err = Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Stray fence", "content": "fresh" }),
                &ctx,
            )
            .await
            .unwrap_err();
        let r = refusal(&err);
        assert!(
            r.message.contains("own code fences do not balance")
                && r.message.contains("would balance them"),
            "{r}"
        );
        assert!(
            r.hint()
                .is_some_and(|h| h.contains("memory(action=\"edit\", box=")),
            "{r}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

        // The remedy works: a box edit removes the stray fence, and `now` then replaces the section.
        Memory
            .call(
                json!({
                    "action": "edit", "box": "notes", "subject": "Stray fence",
                    "old_string": "```\nstate", "new_string": "state"
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("edit: {e:#}"));
        Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Stray fence", "content": "fresh" }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("now after the fix: {e:#}"));
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("## Now\n\nfresh"));
    }
    /// An entry whose body has a `# Now` heading (a title) and no `Now` section: `now` creates the
    /// section beside the entry's others. It is not refused as "the document title", a refusal whose
    /// remedy ("choose another name") a verb that fixes its name cannot follow.
    #[tokio::test]
    async fn now_on_an_entry_whose_body_has_a_title_named_now_creates_the_section() {
        let (_tmp, _root, ctx) = fixture().await;
        let body = "# Now\n\ntitle text\n\n## Goal\n\ng\n";
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Title named now", "content": body
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("add: {e:#}"));
        let path = added["entry"]["path"].as_str().unwrap().to_string();

        Memory
        .call(
            json!({ "action": "now", "box": "notes", "subject": "Title named now", "content": "fresh" }),
            &ctx,
        )
        .await
        .unwrap_or_else(|e| panic!("now: {e:#}"));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("# Now\n\ntitle text\n\n## Goal\n\ng\n"),
            "the title and its text are as they were: {text}"
        );
        assert!(text.contains("## Now\n\nfresh\n"), "{text}");
    }

    /// A refusal of a section verb on a box entry names lines of the entry's body (the text after the
    /// frontmatter), and the entry's file holds its frontmatter before them. The scope prefix says where
    /// line 1 is, and the claim is true: the line the refusal names is that line of the body, found in
    /// the file after the closing `---` of the frontmatter.
    #[tokio::test]
    async fn a_box_refusal_that_names_a_line_says_where_line_1_of_the_body_is_in_the_file() {
        // The file the box writes has a blank line between the closing `---` and the body; a file
        // written by hand may have none. Either way the scope prefix says where body line 1 is.
        for blank_after_frontmatter in [true, false] {
            let (_tmp, _root, ctx) = fixture().await;
            let body = "## Goal\n\ng\n\n## Now\n\n```\nstate\n";
            let added = Memory
                .call(
                    json!({
                        "action": "add", "box": "notes", "kind": "finding",
                        "subject": "Counted fence", "content": body
                    }),
                    &ctx,
                )
                .await
                .unwrap_or_else(|e| panic!("add: {e:#}"));
            let path = added["entry"]["path"].as_str().unwrap().to_string();
            if !blank_after_frontmatter {
                let file = std::fs::read_to_string(&path).unwrap();
                let edited = file.replacen("---\n\n## Goal", "---\n## Goal", 1);
                assert_ne!(file, edited, "the file had a blank line to remove: {file}");
                std::fs::write(&path, edited).unwrap();
            }
            let file = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = file.lines().collect();

            let err = Memory
                .call(
                    json!({ "action": "now", "box": "notes", "subject": "Counted fence", "content": "fresh" }),
                    &ctx,
                )
                .await
                .unwrap_err();
            let r = refusal(&err);
            let number_after = |marker: &str| -> usize {
                r.message
                    .split(marker)
                    .nth(1)
                    .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| panic!("the refusal holds `{marker}` and a number: {r}"))
            };
            let starts = number_after("line 1 of its body is line ");
            let named = number_after("opened on its line ");
            assert_eq!(
                lines[starts + named - 2],
                "```",
                "blank_after_frontmatter={blank_after_frontmatter}: body line {named} is file line {}: {r}",
                starts + named - 1
            );
        }
    }

    #[tokio::test]
    async fn read_with_a_box_and_a_zero_limit_is_refused() {
        let (_tmp, _root, ctx) = fixture().await;
        let err = Memory
            .call(
                json!({ "action": "read", "box": "notes", "query": "q", "limit": 0 }),
                &ctx,
            )
            .await
            .unwrap_err();
        let r = refusal(&err);
        assert!(r.message.contains("limit"), "{r}");
    }

    /// `project_id`, `private` and `include_private` scope a memory topic; on a box action they
    /// would be ignored, so each is refused by name, before anything is written. A `false` flag
    /// asks for what happens anyway and passes.
    #[tokio::test]
    async fn topic_scope_parameters_on_a_box_action_are_refused_by_name() {
        let (_tmp, root, ctx) = fixture().await;
        let calls = [
            json!({ "action": "add", "box": "notes", "kind": "finding", "subject": "S", "content": "c\n" }),
            json!({ "action": "edit", "box": "notes", "subject": "S", "old_string": "c", "new_string": "d" }),
            json!({ "action": "now", "box": "notes", "subject": "S", "content": "c" }),
            json!({ "action": "close", "box": "notes", "subject": "S", "status": "done", "content": "c" }),
            json!({ "action": "list", "box": "notes" }),
            json!({ "action": "read", "box": "notes", "query": "q" }),
        ];
        for call in &calls {
            for (param, value) in [
                ("project_id", json!("svc")),
                ("private", json!(true)),
                ("include_private", json!(true)),
            ] {
                let mut input = call.clone();
                input[param] = value;
                let err = Memory.call(input.clone(), &ctx).await.unwrap_err();
                let r = refusal(&err);
                assert!(
                    r.message.contains(&format!("`{param}`"))
                        && r.message.contains("box=\"notes\""),
                    "{input}: the refusal names the parameter and the box: {r}"
                );
                assert!(
                    r.hint()
                        .is_some_and(|h| h.contains(&format!("omit {param}"))),
                    "{input}: {r}"
                );
            }
        }
        let dir = root.join("docs/boxes/notes/notes");
        let files: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        assert_eq!(files.len(), 1, "only the readme: nothing was written");

        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding", "subject": "S",
                    "content": "c\n", "private": false
                }),
                &ctx,
            )
            .await
            .unwrap_or_else(|e| panic!("a false flag passes: {e:#}"));
        assert_eq!(added["committed"], json!(false), "{added}");
    }

    /// A session whose project is a linked git worktree of a main checkout that holds the box
    /// `notes`, as `git worktree add` makes it. Returns the temp dir, the main checkout, the
    /// worktree (both canonical), the worktree session's context and a context of the same
    /// session pinned to the main checkout.
    async fn worktree_fixture() -> (
        tempfile::TempDir,
        std::path::PathBuf,
        std::path::PathBuf,
        ToolContext,
        ToolContext,
    ) {
        let (tmp, main, wt) = crate::librarian::tools::testfixture::repo_with_worktree();
        let main = std::fs::canonicalize(main).unwrap();
        let wt = std::fs::canonicalize(wt).unwrap();
        for root in [&main, &wt] {
            std::fs::create_dir_all(root.join(".codescout")).unwrap();
        }
        let agent = Agent::new(Some(wt.clone())).await.unwrap();
        agent.set_box_doc(doc_over(&main));
        let session = call_ctx(agent.clone(), None);
        let pinned = call_ctx(agent, Some(main.clone()));
        make_notes_box(&pinned).await;
        // The box is committed on the branch too: the worktree holds the same readme.
        let readme = "docs/boxes/notes/notes/readme.md";
        std::fs::create_dir_all(wt.join(readme).parent().unwrap()).unwrap();
        std::fs::copy(main.join(readme), wt.join(readme)).unwrap();
        (tmp, main, wt, session, pinned)
    }

    /// The files of the box folder under `root`, sorted.
    fn box_files(root: &std::path::Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root.join("docs/boxes/notes/notes"))
            .map(|dir| {
                dir.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// Asserts that `result` is the worktree refusal of box writes for `action`: it names the
    /// tool, the verb, the box and the main checkout, and its hint pins the call to the main
    /// checkout.
    fn assert_worktree_refusal(
        action: &str,
        main: &std::path::Path,
        result: anyhow::Result<Value>,
    ) {
        let err = match result {
            Ok(answer) => panic!("`{action}` on a box wrote from a linked worktree: {answer}"),
            Err(e) => e,
        };
        let r = refusal(&err);
        let main = main.display().to_string();
        assert!(
            r.message
                .contains(&format!("memory(action=\"{action}\", box=\"notes\")")),
            "`{action}`: the refusal names the tool, the verb and the box: {r}"
        );
        assert!(
            r.message.contains(&main),
            "`{action}` names the main checkout: {r}"
        );
        assert!(
            r.hint()
                .is_some_and(|h| h.contains(&format!("workspace=\"{main}\""))),
            "`{action}`: the hint pins the call to the main checkout: {r}"
        );
    }

    /// In a linked worktree, `doc` reads an entry the main checkout holds and writes the
    /// worktree's copy, so a box write there would replace the branch's text with the main body.
    /// Every box write is refused before it reads or writes anything; box reads still answer; the
    /// remedy the hint names, a call pinned to the main checkout, writes the main entry.
    #[tokio::test]
    async fn box_writes_in_a_linked_worktree_are_refused_and_name_the_main_checkout() {
        let (_tmp, main, wt, session, pinned) = worktree_fixture().await;
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Lock wait", "content": "main body\n"
                }),
                &pinned,
            )
            .await
            .unwrap_or_else(|e| panic!("add pinned to the main checkout: {e:#}"));
        let main_entry = std::path::PathBuf::from(added["entry"]["path"].as_str().unwrap());
        assert!(main_entry.starts_with(&main), "{added}");
        // The branch holds its own committed copy of the entry, with a line main does not have.
        let wt_entry = wt.join(main_entry.strip_prefix(&main).unwrap());
        let main_text = std::fs::read_to_string(&main_entry).unwrap();
        let branch_text = format!("{main_text}branch-only line\n");
        std::fs::write(&wt_entry, &branch_text).unwrap();

        for input in [
            json!({ "action": "now", "box": "notes", "subject": "Lock wait", "content": "measuring" }),
            json!({
                "action": "edit", "box": "notes", "subject": "Lock wait",
                "old_string": "main body", "new_string": "changed"
            }),
            json!({
                "action": "close", "box": "notes", "subject": "Lock wait",
                "status": "done", "content": "measured"
            }),
            json!({
                "action": "add", "box": "notes", "kind": "finding",
                "subject": "Born here", "content": "x\n"
            }),
        ] {
            let action = input["action"].as_str().unwrap().to_string();
            let result = Memory.call(input, &session).await;
            assert_eq!(
                std::fs::read_to_string(&wt_entry).unwrap(),
                branch_text,
                "`{action}` left the worktree's copy of the entry as the branch has it ({result:?})"
            );
            assert_eq!(
                std::fs::read_to_string(&main_entry).unwrap(),
                main_text,
                "`{action}` left the main checkout's entry untouched"
            );
            assert_worktree_refusal(&action, &main, result);
        }
        let entry_file = main_entry
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let mut expected = vec![entry_file, "readme.md".to_string()];
        expected.sort();
        assert_eq!(
            box_files(&wt),
            expected,
            "no entry was born in the worktree"
        );
        assert_eq!(box_files(&main), expected, "no entry was born in main");

        // Box reads still answer from the worktree.
        let listed = Memory
            .call(json!({ "action": "list", "box": "notes" }), &session)
            .await
            .unwrap_or_else(|e| panic!("list from the worktree: {e:#}"));
        assert_eq!(listed["count"], json!(1), "{listed}");
        Memory
            .call(
                json!({ "action": "read", "box": "notes", "query": "lock" }),
                &session,
            )
            .await
            .unwrap_or_else(|e| panic!("read from the worktree: {e:#}"));

        // The hint's remedy: the same call pinned to the main checkout writes the main entry.
        Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Lock wait", "content": "measuring" }),
                &pinned,
            )
            .await
            .unwrap_or_else(|e| panic!("now pinned to the main checkout: {e:#}"));
        assert!(
            std::fs::read_to_string(&main_entry)
                .unwrap()
                .contains("## Now\n\nmeasuring"),
            "the pinned call wrote the main entry"
        );
        assert_eq!(std::fs::read_to_string(&wt_entry).unwrap(), branch_text);
    }

    /// An entry `add` would file from a worktree lands under the worktree, where the box route,
    /// which lists the main checkout's folder, never sees it, so the next `now` on it would fail.
    /// `add` is refused before it writes, and so is the `now`.
    #[tokio::test]
    async fn add_then_now_in_a_linked_worktree_writes_nothing() {
        let (_tmp, main, wt, session, _pinned) = worktree_fixture().await;
        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Born here", "content": "x\n"
                }),
                &session,
            )
            .await;
        assert_eq!(
            box_files(&wt),
            ["readme.md"],
            "add wrote nothing in the worktree ({added:?})"
        );
        assert_eq!(box_files(&main), ["readme.md"], "add wrote nothing in main");
        assert_worktree_refusal("add", &main, added);
        let now = Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Born here", "content": "y" }),
                &session,
            )
            .await;
        assert_worktree_refusal("now", &main, now);
    }
    /// The path of the committed entry "Lock wait" of the box `notes`, relative to a checkout.
    const LOCK_WAIT: &str = "docs/boxes/notes/notes/2026-11-01-lock-wait.md";
    const NOTES_README: &str = "docs/boxes/notes/notes/readme.md";

    /// A linked worktree of an opted-in checkout (E6a-R7): the main checkout commits the box
    /// `notes` and the entry "Lock wait", the worktree holds the same files, and the session is in
    /// the worktree with a `doc` tool that reads the derived index. `batched` makes the readme say
    /// `commit: batched`; `writes_off` sets the rollback switch of the `doc` tool's context. Returns
    /// the temp dir, the main checkout, the worktree and the worktree session's context.
    async fn opted_in_worktree(
        batched: bool,
        writes_off: bool,
    ) -> (
        tempfile::TempDir,
        std::path::PathBuf,
        std::path::PathBuf,
        ToolContext,
    ) {
        let readme = format!(
            "---\nkind: collection\ntitle: Box notes\nlifetime: ledger\nentry_kinds: [finding]\n\
             statuses: {{open: open, done: terminal}}\ninitial_status: open\n{}---\nA box.\n",
            if batched { "commit: batched\n" } else { "" }
        );
        let entry = "---\nentry_kind: finding\ntitle: Lock wait\nstatus: open\n\
                     status_since: 2026-11-01\ncreated: 2026-11-01\n---\nmain body\n";
        let (tmp, main, wt, _project) = crate::librarian::derived::testkit::linked_worktree(&[
            (NOTES_README, readme.as_str()),
            (LOCK_WAIT, entry),
        ]);
        let mut builder = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: wt.clone(),
            })
            .with_embedding(Arc::new(EmbeddingService::new(Arc::new(UnitEmbedder))))
            .with_artifact_store(Arc::new(InMemoryArtifactStore::default()))
            .with_derived_reads();
        if writes_off {
            builder = builder.with_derived_writes_off();
        }
        let doc = adapters_for(Arc::new(builder.build()))
            .into_iter()
            .find(|t| t.name() == "doc")
            .expect("the `doc` tool must be registered");
        let agent = Agent::new(Some(wt.clone())).await.unwrap();
        agent.set_box_doc(doc);
        (tmp, main, wt, call_ctx(agent, None))
    }

    /// The text of the file `rel` under `root`.
    fn text_of(root: &std::path::Path, rel: &str) -> String {
        std::fs::read_to_string(root.join(rel)).unwrap()
    }

    /// E6a-R7: with the write gate open a box write in a linked worktree resolves in the worktree:
    /// `now` changes the worktree's entry and the main checkout's file stays as it was, and a
    /// `list` from the worktree lists the worktree's folder.
    // mutation: keep `refuse_box_write_in_a_worktree` refusing whatever the gate says; or leave
    // `box_root` mapping a worktree root to the main checkout.
    #[tokio::test]
    async fn now_in_a_linked_worktree_writes_the_worktree_entry_and_lists_it() {
        let (_tmp, main, wt, session) = opted_in_worktree(false, false).await;
        let main_before = text_of(&main, LOCK_WAIT);

        let done = Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Lock wait", "content": "measuring" }),
                &session,
            )
            .await
            .unwrap_or_else(|e| panic!("now in a worktree of an opted-in checkout: {e:#}"));

        assert!(
            text_of(&wt, LOCK_WAIT).contains("## Now\n\nmeasuring"),
            "the worktree's entry took the write: {done}"
        );
        assert_eq!(
            text_of(&main, LOCK_WAIT),
            main_before,
            "the main checkout's entry is as it was"
        );
        let listed = Memory
            .call(json!({ "action": "list", "box": "notes" }), &session)
            .await
            .unwrap_or_else(|e| panic!("list from the worktree: {e:#}"));
        assert_eq!(listed["count"], json!(1), "{listed}");
        assert!(
            listed["entries"][0]["path"]
                .as_str()
                .unwrap()
                .starts_with(&wt.display().to_string()),
            "the list names the worktree's file: {listed}"
        );
    }

    /// E6a-R7: `add`, `edit` and `close` run in the worktree too; the entry `add` files lands in the
    /// worktree's folder and the next `list` there shows it, and the main checkout's folder holds
    /// no new file.
    #[tokio::test]
    async fn add_in_a_linked_worktree_lands_in_the_worktree_and_a_list_there_shows_it() {
        let (_tmp, main, wt, session) = opted_in_worktree(false, false).await;
        let main_files = box_files(&main);

        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Born here", "content": "x\n"
                }),
                &session,
            )
            .await
            .unwrap_or_else(|e| panic!("add in a worktree of an opted-in checkout: {e:#}"));
        let born = wt.join(added["entry"]["path"].as_str().unwrap());
        assert!(
            born.is_file(),
            "the entry is a file of the worktree: {added}"
        );

        let listed = Memory
            .call(json!({ "action": "list", "box": "notes" }), &session)
            .await
            .unwrap();
        let titles: Vec<&str> = listed["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["title"].as_str().unwrap())
            .collect();
        assert!(titles.contains(&"Born here"), "{listed}");
        assert_eq!(box_files(&main), main_files, "main's folder is as it was");

        for input in [
            json!({
                "action": "edit", "box": "notes", "subject": "Born here",
                "old_string": "x", "new_string": "y"
            }),
            json!({
                "action": "close", "box": "notes", "subject": "Born here",
                "status": "done", "content": "seen"
            }),
        ] {
            let action = input["action"].as_str().unwrap().to_string();
            Memory
                .call(input, &session)
                .await
                .unwrap_or_else(|e| panic!("`{action}` in the worktree: {e:#}"));
        }
        assert!(text_of(&wt, LOCK_WAIT).contains("main body"));
        assert_eq!(
            box_files(&main),
            main_files,
            "main's folder is still as it was"
        );
    }

    /// E6a-R7: reads follow the writes: with the gate open `list` from the worktree reads the
    /// worktree's folder, so an entry only the worktree holds is listed and the main checkout's
    /// folder does not hold it.
    #[tokio::test]
    async fn box_reads_in_a_linked_worktree_see_the_worktrees_folder() {
        let (_tmp, main, wt, session) = opted_in_worktree(false, false).await;
        std::fs::write(
            wt.join("docs/boxes/notes/notes/2026-11-02-wt-only.md"),
            "---\nentry_kind: finding\ntitle: Worktree only\nstatus: open\n\
             status_since: 2026-11-02\ncreated: 2026-11-02\n---\nbody\n",
        )
        .unwrap();

        let listed = Memory
            .call(json!({ "action": "list", "box": "notes" }), &session)
            .await
            .unwrap_or_else(|e| panic!("list from the worktree: {e:#}"));

        let dir = listed["dir"].as_str().unwrap();
        assert!(
            dir.starts_with(&wt.display().to_string()),
            "the box folder is the worktree's: {listed}"
        );
        assert_eq!(listed["count"], json!(2), "{listed}");
        assert!(
            !main
                .join("docs/boxes/notes/notes/2026-11-02-wt-only.md")
                .exists(),
            "the main checkout does not hold it"
        );
    }

    /// With the gate open a batched box takes a write in a linked worktree on the memory route as an
    /// unbatched one does. The route records and commits nothing for any box, so there is no pending
    /// record to protect: the worktree's entry changes, the answer says it is not committed, and the
    /// main checkout's files are as they were.
    // mutation: keep `refuse_box_write_in_a_worktree` refusing a box that says `commit: batched`.
    #[tokio::test]
    async fn a_batched_box_in_a_linked_worktree_takes_a_write_and_says_it_is_not_committed() {
        let (_tmp, main, wt, session) = opted_in_worktree(true, false).await;
        let (main_before, main_files) = (text_of(&main, LOCK_WAIT), box_files(&main));
        let wt_files = box_files(&wt);

        let now = Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Lock wait", "content": "measuring" }),
                &session,
            )
            .await
            .unwrap_or_else(|e| panic!("now on a batched box in a worktree: {e:#}"));
        assert!(
            text_of(&wt, LOCK_WAIT).contains("## Now\n\nmeasuring"),
            "the worktree's entry took the write: {now}"
        );
        assert_eq!(now["committed"], json!(false), "{now}");

        let added = Memory
            .call(
                json!({
                    "action": "add", "box": "notes", "kind": "finding",
                    "subject": "Born here", "content": "x\n"
                }),
                &session,
            )
            .await
            .unwrap_or_else(|e| panic!("add on a batched box in a worktree: {e:#}"));
        assert_eq!(added["committed"], json!(false), "{added}");

        assert_eq!(
            box_files(&wt).len(),
            wt_files.len() + 1,
            "the worktree gained the entry"
        );
        assert_eq!(text_of(&main, LOCK_WAIT), main_before);
        assert_eq!(
            box_files(&main),
            main_files,
            "the main checkout is as it was"
        );
        assert!(
            !wt.join(".codescout/box/state/batched").exists(),
            "the memory route records nothing"
        );
    }

    /// E6a-R7 with the rollback switch set: the gate is closed, so the refusal is the one a
    /// checkout that has not opted in gets, word for word.
    #[tokio::test]
    async fn a_linked_worktree_on_a_checkout_that_has_not_opted_in_is_still_refused_naming_the_main_checkout(
    ) {
        let (_tmp, main, wt, session) = opted_in_worktree(false, true).await;
        let wt_before = text_of(&wt, LOCK_WAIT);

        let result = Memory
            .call(
                json!({ "action": "now", "box": "notes", "subject": "Lock wait", "content": "m" }),
                &session,
            )
            .await;

        let err = result.expect_err("the closed gate refuses");
        let r = refusal(&err);
        let slash = crate::util::fs::to_forward_slash;
        let (checkout, main) = (slash(&wt), slash(&main));
        assert_eq!(
            r.message,
            format!(
                "memory(action=\"now\", box=\"notes\") writes a box entry, and this call's \
                 checkout {checkout} is a linked worktree of the main checkout {main}: a box entry \
                 written from a worktree is not reachable from the next call, so box writes are \
                 refused here"
            )
        );
        assert_eq!(text_of(&wt, LOCK_WAIT), wt_before);
    }

    /// E6a-R1 through the box route: a worktree whose derived index cannot be read refuses the box
    /// writes that resolve a document (`now`, `edit`, `close`) and never falls back to the main
    /// checkout or the old catalog; nothing is written. (`add` resolves no document: `doc(create)`
    /// reads no index, on a main checkout as in a worktree, so it is not tested here.)
    #[tokio::test]
    async fn a_broken_index_refuses_a_box_write_in_a_worktree() {
        let (_tmp, main, wt, session) = opted_in_worktree(false, false).await;
        crate::librarian::tools::testfixture::break_derived_index(&wt);
        let (main_before, wt_before) = (text_of(&main, LOCK_WAIT), text_of(&wt, LOCK_WAIT));
        let wt_files = box_files(&wt);

        for input in [
            json!({ "action": "now", "box": "notes", "subject": "Lock wait", "content": "m" }),
            json!({
                "action": "edit", "box": "notes", "subject": "Lock wait",
                "old_string": "main body", "new_string": "changed"
            }),
            json!({
                "action": "close", "box": "notes", "subject": "Lock wait",
                "status": "done", "content": "seen"
            }),
        ] {
            let action = input["action"].as_str().unwrap().to_string();
            let err = Memory
                .call(input, &session)
                .await
                .expect_err("a broken index refuses the write");
            let r = refusal(&err);
            assert!(
                format!("{r:?}")
                    .contains(crate::librarian::tools::testfixture::BROKEN_INDEX_REFUSAL),
                "`{action}`: {r:?}"
            );
        }
        assert_eq!(text_of(&main, LOCK_WAIT), main_before);
        assert_eq!(text_of(&wt, LOCK_WAIT), wt_before);
        assert_eq!(box_files(&wt), wt_files);
    }
}
