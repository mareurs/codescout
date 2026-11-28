use anyhow::Result;
use rusqlite::Connection;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::derived_read::{with_subject, DocNames, Read};
use super::ToolContext;
use crate::librarian::catalog::{event_edges, events};
use crate::librarian::derived::query;

#[derive(Debug, Deserialize, JsonSchema)]
pub struct Args {
    pub artifact_id: String,
    #[serde(default)]
    pub since: Option<i64>,
    #[serde(default)]
    pub until: Option<i64>,
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    50
}
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a: Args = serde_json::from_value(args).map_err(|e| {
        super::deser_error(e, "event_list", "doc(action=\"event_list\") requires 'id'", "e.g. doc(action=\"event_list\", id=\"<key>\"). Add kinds=[...] to filter, or since/until (ms epoch) to bound the window.")
    })?;
    // E4b2-R3: over the checkout's derived index the events are the sections of the document's file
    // (E4b2-R4); otherwise the old catalog's rows, by the id as given (a context that does not read the derived index).
    let (kinds, since, until, limit) = (a.kinds.clone(), a.since, a.until, a.limit);
    let read = with_subject(ctx, &a.artifact_id, move |fresh, target, _ids| {
        derived_page(
            &fresh.conn,
            &target.rel_path,
            kinds.as_deref(),
            (since, until),
            limit,
        )
    })
    .await?;
    match read {
        Read::Derived { value, .. } => Ok(value),
        Read::OldCatalog(id) => old_page(ctx, &a, &id),
    }
}

/// The answer, once the events of one page are listed: `truncated` says whether more matched than
/// `limit`, and then `truncated_hint` says how to see them.
fn page(items: Vec<Value>, truncated: bool) -> Value {
    let count = items.len();
    let mut result = json!({
        "items": items,
        "count": count,
        "truncated": truncated,
    });
    if truncated {
        result["truncated_hint"] = json!(
            "more events match than were returned; raise `limit` (or narrow `kinds`/`since`/`until`)"
        );
    }
    result
}

/// The page of the document at `rel_path` over the derived index `conn` (E4b2-R4): its event
/// sections, newest first. `window` is `(since, until)`, both inclusive and both applied in SQL, so
/// `truncated` describes the filtered set.
///
/// `triggered_by_source` is `"<kind>:<uri>"` of the section's source. `mutates_artifacts` is, for
/// each form the section names, one reference string ([`DocNames::reference_of_form`], E4c2-R7):
/// the bare key of the one document of the index that holds it, else the form's text.
/// `resolved_by_verdict_id` is looked up among the events of this document.
fn derived_page(
    conn: &Connection,
    rel_path: &str,
    kinds: Option<&[String]>,
    window: (Option<i64>, Option<i64>),
    limit: usize,
) -> Result<Value> {
    // Overfetch one past `limit`, as the old path does: a full page that holds everything is
    // distinguishable from a cut one.
    let mut rows = query::events_of(
        conn,
        rel_path,
        kinds,
        window.0,
        window.1,
        limit.saturating_add(1),
    )?;
    let truncated = rows.len() > limit;
    rows.truncate(limit);

    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let triggered_by_source = r
            .source
            .as_ref()
            .and_then(|s| Some(format!("{}:{}", s["kind"].as_str()?, s["uri"].as_str()?)));
        let mutates = r
            .mutates
            .iter()
            .map(|form| DocNames::reference_of_form(conn, form))
            .collect::<Result<Vec<String>>>()?;
        out.push(json!({
            "id": r.event_id,
            "kind": r.kind,
            "payload": r.payload,
            "anchor_commit": r.anchor_commit,
            "head_commit": r.head_commit,
            "author": r.author,
            "created_at": r.created_at_ms,
            "parent_event_id": r.parent,
            "triggered_by_source": triggered_by_source,
            "mutates_artifacts": mutates,
            "resolves_intent_id": r.resolves,
            "resolved_by_verdict_id": query::event_resolved_by(conn, rel_path, &r.event_id)?,
        }));
    }
    Ok(page(out, truncated))
}

/// The page of the old catalog's events of the artifact `id`.
fn old_page(ctx: &ToolContext, a: &Args, id: &str) -> Result<Value> {
    let kinds_owned: Option<Vec<String>> = a.kinds.clone();
    let kinds_refs: Option<Vec<&str>> = kinds_owned
        .as_ref()
        .map(|v| v.iter().map(|s| s.as_str()).collect());
    // Overfetch one past `limit` so a full-but-complete page is distinguishable
    // from a truncated one; without the `truncated` flag an agent reads a capped
    // page as the complete event history (silent-cap family — see
    // docs/issues/archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md).
    let mut rows = {
        let cat = ctx.catalog.lock();
        events::timeline_for_artifact(
            &cat,
            id,
            kinds_refs.as_deref(),
            a.until,
            a.limit.saturating_add(1),
        )?
    };
    let truncated = rows.len() > a.limit;
    rows.truncate(a.limit);
    if let Some(since) = a.since {
        rows.retain(|e| e.created_at >= since);
    }

    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        let cat = ctx.catalog.lock();
        let edges = event_edges::outgoing(&cat, &r.id)?;
        let parent = edges
            .iter()
            .find(|e| e.rel == "parent")
            .and_then(|e| e.dst_event_id.clone());
        let triggered_by = edges
            .iter()
            .find(|e| e.rel == "triggered_by")
            .and_then(|e| e.dst_source_id.clone());
        let mutates: Vec<String> = edges
            .iter()
            .filter(|e| e.rel == "mutates")
            .filter_map(|e| e.dst_artifact_id.clone())
            .collect();
        let resolves_intent_id = edges
            .iter()
            .find(|e| e.rel == "resolves")
            .and_then(|e| e.dst_event_id.clone());
        let resolved_by_verdict_id = event_edges::incoming_by_rel(&cat, &r.id, "resolves")?
            .into_iter()
            .next()
            .map(|e| e.src_event_id);
        let payload: Value = serde_json::from_str(&r.payload).unwrap_or(Value::Null);
        out.push(json!({
            "id": r.id,
            "kind": r.kind,
            "payload": payload,
            "anchor_commit": r.anchor_commit,
            "head_commit": r.head_commit,
            "author": r.author,
            "created_at": r.created_at,
            "parent_event_id": parent,
            "triggered_by_source": triggered_by,
            "mutates_artifacts": mutates,
            "resolves_intent_id": resolves_intent_id,
            "resolved_by_verdict_id": resolved_by_verdict_id,
        }));
    }
    Ok(page(out, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{
        upsert as art_insert, ArtifactRow, TestArtifactRowBuilder,
    };
    use crate::librarian::tools::event_create::tests::mk_ctx;
    use tempfile::TempDir;

    fn art(id: &str) -> ArtifactRow {
        TestArtifactRowBuilder::new(id).build()
    }

    fn seed_artifact(ctx: &ToolContext, id: &str) {
        let cat = ctx.catalog.lock();
        art_insert(&cat, &art(id)).unwrap();
    }

    /// An event of `kind` on `artifact_id` at `at` milliseconds, recorded in the catalog as a writer
    /// leaves it (the event row, and a `resolves` edge to the intent `resolves`); its id. These tests
    /// read the old catalog's events: a writer of events needs an opted-in checkout.
    fn add_event(
        ctx: &ToolContext,
        artifact_id: &str,
        kind: &str,
        payload: Value,
        at: i64,
        resolves: Option<&str>,
    ) -> String {
        use crate::librarian::catalog::event_edges::{insert_many, EdgeRow};
        use crate::librarian::catalog::events::{insert, TestEventRowBuilder};
        let cat = ctx.catalog.lock();
        let event = TestEventRowBuilder::new(artifact_id, kind)
            .with_payload(payload.to_string())
            .with_created_at(at)
            .build();
        insert(&cat, &event).unwrap();
        if let Some(intent) = resolves {
            insert_many(
                &cat,
                &[EdgeRow {
                    src_event_id: event.id.clone(),
                    dst_event_id: Some(intent.to_string()),
                    dst_artifact_id: None,
                    dst_source_id: None,
                    rel: "resolves".into(),
                }],
            )
            .unwrap();
        }
        event.id
    }

    #[tokio::test]
    async fn returns_events_newest_first() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed_artifact(&ctx, "aaaaaaaaaaaaaaaa");
        for i in 1..=3 {
            add_event(
                &ctx,
                "aaaaaaaaaaaaaaaa",
                "note",
                json!({"text": format!("n{i}")}),
                i * 1000,
                None,
            );
        }
        let res = call(&ctx, json!({"artifact_id": "aaaaaaaaaaaaaaaa"}))
            .await
            .unwrap();
        let arr = res["items"].as_array().unwrap();
        assert_eq!(arr.len(), 3);
        // Newest first: payload.text == "n3" first
        assert_eq!(arr[0]["payload"]["text"], "n3");
        assert_eq!(arr[2]["payload"]["text"], "n1");
    }

    #[tokio::test]
    async fn since_filter_excludes_older() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed_artifact(&ctx, "aaaaaaaaaaaaaaaa");
        add_event(
            &ctx,
            "aaaaaaaaaaaaaaaa",
            "note",
            json!({"text": "old"}),
            1000,
            None,
        );
        add_event(
            &ctx,
            "aaaaaaaaaaaaaaaa",
            "note",
            json!({"text": "new"}),
            3000,
            None,
        );
        let res = call(
            &ctx,
            json!({"artifact_id": "aaaaaaaaaaaaaaaa", "since": 2000}),
        )
        .await
        .unwrap();
        let arr = res["items"].as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(arr[0]["payload"]["text"], "new");
    }

    #[tokio::test]
    async fn intent_verdict_pair_flattens_resolves_edges() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed_artifact(&ctx, "aaaaaaaaaaaaaaaa");
        let intent_id = add_event(
            &ctx,
            "aaaaaaaaaaaaaaaa",
            "intent",
            json!({"hypothesis": "h"}),
            1000,
            None,
        );
        let verdict_id = add_event(
            &ctx,
            "aaaaaaaaaaaaaaaa",
            "verdict",
            json!({"outcome": "confirmed", "summary": "s"}),
            2000,
            Some(&intent_id),
        );
        let res = call(&ctx, json!({"artifact_id": "aaaaaaaaaaaaaaaa"}))
            .await
            .unwrap();
        let arr = res["items"].as_array().unwrap();
        // verdict (newest) first
        assert_eq!(arr[0]["id"], verdict_id);
        assert_eq!(arr[0]["resolves_intent_id"], intent_id);
        // intent shows it was resolved
        assert_eq!(arr[1]["id"], intent_id);
        assert_eq!(arr[1]["resolved_by_verdict_id"], verdict_id);
    }

    #[tokio::test]
    async fn truncation_signals_capped_page() {
        // Silent-cap regression: a limit-capped timeline must flag that more
        // events exist, so an agent does not read the page as the complete
        // history. docs/issues/archive/2026-07-10-silent-cap-missing-overflow-signals-audit.md
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        seed_artifact(&ctx, "aaaaaaaaaaaaaaaa");
        for i in 1..=3 {
            add_event(
                &ctx,
                "aaaaaaaaaaaaaaaa",
                "note",
                json!({"text": format!("n{i}")}),
                i * 1000,
                None,
            );
        }
        let res = call(&ctx, json!({"artifact_id": "aaaaaaaaaaaaaaaa", "limit": 2}))
            .await
            .unwrap();
        assert_eq!(
            res["truncated"],
            json!(true),
            "3 events, limit 2 -> truncated"
        );
        assert_eq!(
            res["items"].as_array().unwrap().len(),
            2,
            "page capped to limit"
        );
        // Boundary: a page that holds everything must not flag truncation.
        let full = call(
            &ctx,
            json!({"artifact_id": "aaaaaaaaaaaaaaaa", "limit": 10}),
        )
        .await
        .unwrap();
        assert_eq!(
            full["truncated"],
            json!(false),
            "3 events, limit 10 -> not truncated"
        );
        assert_eq!(full["items"].as_array().unwrap().len(), 3);
    }
}

/// `doc(event_list)` over the checkout's derived index (E4b-2 Task 4): the events are the sections
/// of the document's file, the old catalog holds none of them.
///
/// Every test builds a temp project that is its own opted-in git repository
/// (`derived::testkit::opted_in`), so a derived read never touches the developer's checkout.
#[cfg(test)]
mod derived_tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::catalog::event_text::{render_event_section, EventSource, EventText};
    use crate::librarian::catalog::events::TestEventRowBuilder;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::tools::artifact::Artifact;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    use crate::librarian::tools::{
        LibrarianRecoverableError, TestToolContextBuilder, Tool, ToolContext,
    };
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use tempfile::TempDir;

    const E0: i64 = 1_794_637_800_000;
    const STEP: i64 = 60_000;
    const NOTES: &str = "docs/notes.md";
    const PLAN: &str = "# Plan\n";

    fn event(id: &str, kind: &str, at: i64) -> EventText {
        EventText {
            id: id.to_owned(),
            kind: kind.to_owned(),
            created_at_ms: E0 + at * STEP,
            author: Some("alice".to_owned()),
            anchor_commit: None,
            head_commit: None,
            parent: None,
            resolves: None,
            source: None,
            mutates: Vec::new(),
            payload: json!({"text": id}),
        }
    }

    /// A document whose event sections are `events`, in that order, under one `## Events` heading.
    fn with_events(events: &[EventText]) -> String {
        let mut text = String::from("---\ntitle: Notes\n---\n# Notes\n\n## Events\n\n");
        for e in events {
            text.push_str(&render_event_section(e));
        }
        text
    }

    /// An opted-in checkout holding `docs/notes.md` (`events`) and `docs/plan.md`, and a context
    /// that reads its derived index with an old catalog that holds no row at all.
    fn checkout(events: &[EventText]) -> (TempDir, PathBuf, ToolContext) {
        let (tmp, root) = opted_in(&[(NOTES, &with_events(events)), ("docs/plan.md", PLAN)]);
        let ctx = derived_ctx(plain(&root), &[]);
        (tmp, root, ctx)
    }

    /// `doc(event_list)` through the real dispatch (`resolve_doc_refs` runs first).
    async fn list(ctx: &ToolContext, mut args: Value) -> anyhow::Result<Value> {
        args["action"] = json!("event_list");
        Artifact.call(ctx, args).await
    }

    async fn listed(ctx: &ToolContext, args: Value) -> Value {
        list(ctx, args.clone())
            .await
            .unwrap_or_else(|e| panic!("event_list {args}: {e:#}"))
    }

    fn ids(v: &Value) -> Vec<String> {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["id"].as_str().unwrap().to_owned())
            .collect()
    }

    // mutation: read the old catalog on the derived path, or leave out one output key, or map
    // `created_at` to anything but the section's millisecond time.
    #[tokio::test]
    async fn event_list_on_a_derived_checkout_reads_the_event_sections() {
        let mut parent = event("p", "note", 0);
        parent.author = None;
        let mut child = event("c", "decision", 1);
        child.parent = Some("p".to_owned());
        child.anchor_commit = Some("a1".to_owned());
        child.head_commit = Some("h1".to_owned());
        child.payload = json!({"decision": "go", "why": ["x"]});
        let (_tmp, _root, ctx) = checkout(&[parent, child]);

        let v = listed(&ctx, json!({"id": "notes"})).await;

        assert_eq!(ids(&v), ["c", "p"], "newest first: {v}");
        assert_eq!(v["count"], 2);
        assert_eq!(v["truncated"], false);
        assert!(v.get("truncated_hint").is_none(), "{v}");
        let c = &v["items"][0];
        assert_eq!(
            c,
            &json!({
                "id": "c",
                "kind": "decision",
                "payload": {"decision": "go", "why": ["x"]},
                "anchor_commit": "a1",
                "head_commit": "h1",
                "author": "alice",
                "created_at": E0 + STEP,
                "parent_event_id": "p",
                "triggered_by_source": null,
                "mutates_artifacts": [],
                "resolves_intent_id": null,
                "resolved_by_verdict_id": null,
            })
        );
        let p = &v["items"][1];
        assert_eq!(p["payload"], json!({"text": "p"}));
        assert_eq!(p["created_at"], E0);
        assert!(p["author"].is_null(), "an event without an author: {p}");
        assert!(p["parent_event_id"].is_null());
    }

    // mutation: cut the page at `limit + 1`, or never overfetch, or drop the hint.
    #[tokio::test]
    async fn event_list_pages_with_truncated_and_a_hint_when_more_match() {
        let events: Vec<EventText> = (0..3).map(|i| event(&format!("e{i}"), "note", i)).collect();
        let (_tmp, _root, ctx) = checkout(&events);

        let cut = listed(&ctx, json!({"id": "notes", "limit": 2})).await;
        assert_eq!(ids(&cut), ["e2", "e1"]);
        assert_eq!(
            (&cut["count"], &cut["truncated"]),
            (&json!(2), &json!(true))
        );
        assert!(
            cut["truncated_hint"]
                .as_str()
                .unwrap()
                .contains("raise `limit`"),
            "{cut}"
        );

        let full = listed(&ctx, json!({"id": "notes", "limit": 3})).await;
        assert_eq!(full["count"], 3);
        assert_eq!(
            full["truncated"], false,
            "a full page that holds all: {full}"
        );
        assert!(full.get("truncated_hint").is_none());
    }

    // mutation: apply `since` after the page is cut (the old order): the first call below would
    // report `truncated` true for the two events that match.
    #[tokio::test]
    async fn event_list_since_is_applied_before_the_page_is_cut() {
        let events: Vec<EventText> = (0..4).map(|i| event(&format!("e{i}"), "note", i)).collect();
        let (_tmp, _root, ctx) = checkout(&events);

        let two = listed(
            &ctx,
            json!({"id": "notes", "since": E0 + 2 * STEP, "limit": 2}),
        )
        .await;
        assert_eq!(ids(&two), ["e3", "e2"], "since is inclusive");
        assert_eq!(
            two["truncated"], false,
            "`truncated` describes the filtered set: {two}"
        );

        let three = listed(&ctx, json!({"id": "notes", "since": E0 + STEP, "limit": 2})).await;
        assert_eq!(ids(&three), ["e3", "e2"]);
        assert_eq!(three["truncated"], true, "e1 matches too: {three}");

        let window = listed(
            &ctx,
            json!({"id": "notes", "since": E0 + STEP, "until": E0 + 2 * STEP}),
        )
        .await;
        assert_eq!(ids(&window), ["e2", "e1"], "until is inclusive");
    }

    // mutation: look the verdict up in every document, or swap the two directions.
    #[tokio::test]
    async fn event_list_shows_resolved_by_verdict_id_and_resolves_intent_id() {
        let intent = event("i1", "intent", 0);
        let mut verdict = event("v1", "verdict", 1);
        verdict.resolves = Some("i1".to_owned());
        let unrelated = event("n1", "note", 2);
        // A verdict of ANOTHER document that resolves the same id is not shown (E4b2-R4).
        let mut elsewhere = event("v-other", "verdict", 3);
        elsewhere.resolves = Some("i1".to_owned());
        let (_tmp, root) = opted_in(&[
            (NOTES, &with_events(&[intent, verdict, unrelated])),
            ("docs/other.md", &with_events(&[elsewhere])),
        ]);
        let ctx = derived_ctx(plain(&root), &[]);

        let v = listed(&ctx, json!({"id": "notes"})).await;

        let by_id = |id: &str| {
            v["items"]
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["id"] == id)
                .unwrap_or_else(|| panic!("{id} missing: {v}"))
                .clone()
        };
        assert_eq!(by_id("v1")["resolves_intent_id"], "i1");
        assert!(by_id("v1")["resolved_by_verdict_id"].is_null());
        assert_eq!(by_id("i1")["resolved_by_verdict_id"], "v1");
        assert!(by_id("i1")["resolves_intent_id"].is_null());
        assert!(by_id("n1")["resolved_by_verdict_id"].is_null());
    }

    // mutation: show the uri alone, or the kind alone, or `{kind}/{uri}`.
    #[tokio::test]
    async fn event_list_triggered_by_source_is_kind_colon_uri() {
        let mut with_source = event("s1", "note", 1);
        with_source.source = Some(EventSource {
            kind: "url".to_owned(),
            uri: "https://example.org/x".to_owned(),
            payload: Some(json!({"fetched": true})),
        });
        let without = event("s0", "note", 0);
        let (_tmp, _root, ctx) = checkout(&[without, with_source]);

        let v = listed(&ctx, json!({"id": "notes"})).await;

        assert_eq!(
            v["items"][0]["triggered_by_source"],
            "url:https://example.org/x"
        );
        assert!(v["items"][1]["triggered_by_source"].is_null());
    }

    // E4c2-R7: `mutates_artifacts` holds `reference_of_form` per form: the bare key of a document
    // exactly one holds, else the form's text (no document, a shared key, an entry token).
    // mutation: show the old id of a sole holder, or the grammar form for a target that resolves,
    // or the key of a shared form, or drop the form of one that does not resolve.
    #[tokio::test]
    async fn event_list_derived_mutates_artifacts_hold_references() {
        let mut e = event("m1", "note", 0);
        e.mutates = vec![
            "[[plan]]".to_owned(),
            "[[ghost]]".to_owned(),
            "[[plan:ABC-1]]".to_owned(),
            "[[same]]".to_owned(),
        ];
        let (_tmp, root) = opted_in(&[
            (NOTES, &with_events(&[e])),
            ("docs/plan.md", PLAN),
            ("docs/x/same.md", PLAN),
            ("docs/y/same.md", PLAN),
        ]);
        let ctx = derived_ctx(plain(&root), &[]);

        let v = listed(&ctx, json!({"id": "notes"})).await;

        assert_eq!(
            v["items"][0]["mutates_artifacts"],
            json!(["plan", "[[ghost]]", "[[plan:ABC-1]]", "[[same]]"]),
            "the key of a document the index holds once, the form text of anything else: {v}"
        );
    }

    // mutation: resolve the key through the old catalog, or give the hex id its own path.
    #[tokio::test]
    async fn event_list_by_key_and_by_hex_id_agree() {
        let events = [event("a", "note", 0), event("b", "note", 1)];
        let (_tmp, root, ctx) = checkout(&events);
        {
            let cat = ctx.catalog.lock();
            let count: i64 = cat
                .conn
                .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
                .unwrap();
            assert_eq!(count, 0, "precondition: the old catalog lacks the document");
        }

        let by_key = listed(&ctx, json!({"id": "notes"})).await;
        let by_form = listed(&ctx, json!({"id": " [[notes]] "})).await;
        let by_hex = listed(&ctx, json!({"id": id_at(&root, NOTES)})).await;

        assert_eq!(ids(&by_key), ["b", "a"], "{by_key}");
        assert_eq!(by_form, by_key);
        assert_eq!(by_hex, by_key);
    }

    // mutation: refuse a document with no event, or leave out `truncated`.
    #[tokio::test]
    async fn event_list_on_a_document_with_no_events_is_empty_not_an_error() {
        let (_tmp, _root, ctx) = checkout(&[]);

        for id in ["notes", "plan"] {
            let v = listed(&ctx, json!({"id": id})).await;
            assert_eq!(
                v,
                json!({"items": [], "count": 0, "truncated": false}),
                "{id}"
            );
        }
        // A key that is no document is still refused, by the resolver.
        let err = list(&ctx, json!({"id": "ghost"})).await.unwrap_err();
        let refusal = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("a recoverable refusal, got: {err:#}"));
        assert!(refusal.message.contains("ghost"), "{}", refusal.message);
    }

    /// A context in `root` that does NOT read the derived index, its old catalog holding an
    /// artifact row at `abs` with `id` and one `note` event.
    fn old_ctx(root: &Path, id: &str, abs: PathBuf) -> ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        crate::librarian::catalog::artifact::upsert(
            &cat,
            &TestArtifactRowBuilder::new(id).with_abs_path(abs).build(),
        )
        .unwrap();
        crate::librarian::catalog::events::insert(
            &cat,
            &TestEventRowBuilder::new(id, "note")
                .with_id("old-event")
                .with_payload(r#"{"text":"from the old catalog"}"#)
                .with_created_at(7)
                .build(),
        )
        .unwrap();
        TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(plain(root)))
            .build()
    }

    // mutation: read the sections whenever the repository has them, whatever the context.
    #[tokio::test]
    async fn event_list_with_no_derived_checkout_is_unchanged() {
        let (_tmp, root) = opted_in(&[
            (NOTES, &with_events(&[event("section", "note", 0)])),
            ("docs/plan.md", PLAN),
        ]);
        let id = id_at(&root, NOTES);
        let ctx = old_ctx(&root, &id, root.join(NOTES));
        assert!(
            crate::librarian::tools::derived_checkout(&ctx)
                .unwrap()
                .is_none(),
            "precondition: the context does not read the derived index"
        );

        let v = listed(&ctx, json!({"id": id})).await;

        assert_eq!(ids(&v), ["old-event"], "the old catalog's rows: {v}");
        assert_eq!(v["items"][0]["created_at"], 7);
        assert_eq!(v["items"][0]["payload"]["text"], "from the old catalog");
    }
}
