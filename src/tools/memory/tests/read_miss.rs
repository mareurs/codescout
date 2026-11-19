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

#[test]
fn closest_topics_gives_up_to_five() {
    let available: Vec<String> = (0..9).map(|i| format!("alpha-{i}")).collect();
    assert_eq!(closest_topics("alpha-x", &available).len(), 5);
}
