//! A `memory(read)` of a topic that does not exist answers with the nearest
//! names, not with the whole store.

use super::*;

/// Write `names` as memory topics through the tool.
async fn write_topics(tool: &Memory, ctx: &ToolContext, names: &[String]) {
    for t in names {
        tool.call(
            json!({ "action": "write", "topic": t, "content": "x" }),
            ctx,
        )
        .await
        .unwrap();
    }
}

async fn miss(tool: &Memory, ctx: &ToolContext, topic: &str) -> RecoverableError {
    let err = tool
        .call(json!({ "action": "read", "topic": topic }), ctx)
        .await
        .unwrap_err();
    err.downcast::<RecoverableError>()
        .expect("a missing topic is a RecoverableError")
}

fn many_topics() -> Vec<String> {
    let mut v: Vec<String> = (0..7).map(|i| format!("solver-note-{i}")).collect();
    v.extend((0..20).map(|i| format!("unrelated-{i}")));
    v
}

#[tokio::test]
async fn a_large_store_is_not_listed_in_full() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    write_topics(&tool, &ctx, &many_topics()).await;

    let rec = miss(&tool, &ctx, "solver-note-x").await;

    assert!(
        rec.extra.get("available_topics").is_none(),
        "27 topics must not all come back: {:?}",
        rec.extra.get("available_topics")
    );
    assert_eq!(rec.extra["available_count"], json!(27));
    drop(dir);
}

#[tokio::test]
async fn the_five_nearest_names_come_back() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    write_topics(&tool, &ctx, &many_topics()).await;

    let rec = miss(&tool, &ctx, "solver-note-x").await;

    let near = rec.extra["did_you_mean"].as_array().unwrap();
    assert_eq!(near.len(), 5, "{near:?}");
    assert!(near
        .iter()
        .all(|t| t.as_str().unwrap().starts_with("solver-note-")));
    drop(dir);
}

#[tokio::test]
async fn a_large_store_with_no_near_name_points_to_list() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    write_topics(&tool, &ctx, &many_topics()).await;

    let rec = miss(&tool, &ctx, "qqq").await;

    assert!(rec.extra.get("available_topics").is_none());
    let hint = rec.hint().unwrap_or_default().to_string();
    assert!(hint.contains("27 topic(s)"), "{hint}");
    assert!(hint.contains("memory(action=\"list\")"), "{hint}");
    drop(dir);
}

/// The memories box of a project: one collection `memories/core`.
fn put_memories_box(root: &std::path::Path) {
    let dir = root.join("docs/boxes/memories/core");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("readme.md"),
        "---\nkind: collection\ntitle: Core\nlifetime: ledger\ntype: memory\n---\nA box.\n",
    )
    .unwrap();
}

/// A project with a memories box keeps its memories there, so a miss in the topic store names it,
/// with topics or with none. A project with no such box is told nothing about boxes.
// mutation: return `None` from `keeps_memories_in_a_box`.
#[tokio::test]
async fn a_miss_names_the_memories_box_of_the_project_and_only_then() {
    let (dir, ctx) = test_ctx_with_project().await;
    let tool = Memory;
    let hint = |rec: &RecoverableError| rec.hint().unwrap_or_default().to_string();

    let before = hint(&miss(&tool, &ctx, "conventions").await);
    assert!(!before.contains("codescout box"), "{before}");

    put_memories_box(dir.path());
    let empty = hint(&miss(&tool, &ctx, "conventions").await);
    assert!(empty.contains("codescout box memories list"), "{empty}");
    assert!(!empty.contains("action='write'"), "one home: {empty}");

    write_topics(&tool, &ctx, &["onboarding".to_string()]).await;
    let some = hint(&miss(&tool, &ctx, "conventions").await);
    assert!(some.contains("codescout box memories list"), "{some}");
    assert!(some.contains("available_topics"), "{some}");
}

/// A read by `query` searches the topic store alone, so in a project with a memories box it says
/// where the memories are, with a hit and with none.
// mutation: drop the `hint` of the box from `read_by_query`.
#[tokio::test]
async fn a_read_by_query_names_the_memories_box_of_the_project_and_only_then() {
    let (dir, ctx) = test_ctx_with_project().await;
    let query = json!({ "action": "read", "query": "how do I run the tests" });

    let before = Memory.call(query.clone(), &ctx).await.unwrap();
    assert!(!before.to_string().contains("codescout box"), "{before}");

    put_memories_box(dir.path());
    let none = Memory.call(query.clone(), &ctx).await.unwrap();
    assert_eq!(none["count"], json!(0), "{none}");
    write_topics(&Memory, &ctx, &["onboarding".to_string()]).await;
    let one = Memory.call(query, &ctx).await.unwrap();
    assert_eq!(one["count"], json!(1), "{one}");
    for answer in [none, one] {
        let hint = answer["hint"].as_str().unwrap_or_default();
        assert!(hint.contains("codescout box memories find"), "{answer}");
    }
}

#[test]
fn closest_topics_gives_up_to_five() {
    let available: Vec<String> = (0..9).map(|i| format!("alpha-{i}")).collect();
    assert_eq!(closest_topics("alpha-x", &available).len(), 5);
}
