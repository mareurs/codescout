use anyhow::Result;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};

use super::derived_read::{old_id_of_form, with_subject, Read};
use super::doc_ref::OldIds;
use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::links;
use crate::librarian::derived::query;

use rusqlite::OptionalExtension;

#[derive(Deserialize)]
struct Args {
    id: String,
    depth: usize,
    #[serde(default)]
    rels: Option<Vec<String>>,
    #[serde(default)]
    include_events: bool,
}
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    let a: Args = serde_json::from_value(args).map_err(|e| {
        crate::tools::RecoverableError::with_hint(format!("doc(action=\"graph\") requires 'id': {e}"), "e.g. doc(action=\"graph\", id=\"<16-hex>\", depth=2). Get an id from doc(action=\"find\", ...).")
    })?;
    // Before any derived work: the range is the same whichever catalog answers.
    if a.depth < 1 || a.depth > 3 {
        return Err(LibrarianRecoverableError::new(
            "depth must be between 1 and 3",
        ));
    }

    // E4b2-R3: over the checkout's derived index the walk follows the edge table of the document
    // `id` names (E4b2-R12), through one open index; otherwise the old catalog's links, by the id
    // as given or as `with_subject` resolved it.
    let (depth, rels, include_events) = (a.depth, a.rels.clone(), a.include_events);
    let read = with_subject(ctx, &a.id, move |fresh, target, ids| {
        derived_graph(
            &fresh.conn,
            &target.rel_path,
            ids,
            depth,
            rels.as_deref(),
            include_events,
        )
    })
    .await?;
    match read {
        Read::Derived { value, .. } => Ok(value),
        Read::OldCatalog(id) => old_graph(ctx, &a, &id),
    }
}

/// The graph of the document at `subject` over the derived index `conn` (E4b2-R12): breadth-first
/// along its resolved edges to `depth`, outgoing only, a document visited once whatever the cycle.
///
/// A node is a document (its old id, and its `key` when it has one); an edge's `src` and `dst` are
/// old ids and its `rel` is the stored one (`cites` for an unlabelled citation), which `rels`
/// filters; the same (src, dst, rel) is listed once, however often the document cites it. `unresolved` totals the citations that did not resolve in the documents whose edges the
/// walk read, so a document at the frontier (a node whose edges were not followed) adds nothing.
/// With `include_events` each visited document adds its event sections as nodes and their
/// `parent`, `resolves`, `mutates` and `triggered_by` edges.
fn derived_graph(
    conn: &Connection,
    subject: &str,
    ids: &OldIds,
    depth: usize,
    rels: Option<&[String]>,
    include_events: bool,
) -> Result<Value> {
    let mut visited: HashSet<String> = HashSet::from([subject.to_owned()]);
    let mut order: Vec<String> = vec![subject.to_owned()];
    let mut queue: VecDeque<(String, usize)> = VecDeque::from([(subject.to_owned(), 0)]);
    let mut edges: Vec<Value> = Vec::new();
    let mut listed: HashSet<(String, String, String)> = HashSet::new();
    let mut unresolved = 0usize;

    while let Some((current, current_depth)) = queue.pop_front() {
        if current_depth >= depth {
            continue;
        }
        let (outgoing, broken) = query::edges_from(conn, &current)?;
        unresolved += broken;
        for edge in outgoing {
            if rels.is_some_and(|rels| !rels.contains(&edge.rel)) {
                continue;
            }
            let (src, dst) = (
                ids.id_for(&edge.src_rel_path),
                ids.id_for(&edge.dst_rel_path),
            );
            // One edge per (src, dst, rel), as the old link table keyed it: a document that cites a
            // target five times has one edge to it, not five.
            if listed.insert((src.clone(), dst.clone(), edge.rel.clone())) {
                edges.push(json!({"src": src, "dst": dst, "rel": edge.rel}));
            }
            if visited.insert(edge.dst_rel_path.clone()) {
                order.push(edge.dst_rel_path.clone());
                queue.push_back((edge.dst_rel_path, current_depth + 1));
            }
        }
    }

    let mut nodes: Vec<Value> = Vec::with_capacity(order.len());
    for rel_path in &order {
        let mut node = json!({"node_type": "artifact", "id": ids.id_for(rel_path)});
        if let Some(key) = query::document_at(conn, rel_path)?.and_then(|d| d.key) {
            node["key"] = json!(key);
        }
        nodes.push(node);
    }

    if include_events {
        let mut seen_events: HashSet<String> = HashSet::new();
        let mut seen_sources: HashSet<String> = HashSet::new();
        for rel_path in &order {
            let artifact_id = ids.id_for(rel_path);
            for ev in query::events_of(conn, rel_path, None, None, None, usize::MAX)? {
                if !seen_events.insert(ev.event_id.clone()) {
                    continue;
                }
                nodes.push(json!({
                    "node_type": "event",
                    "id": ev.event_id,
                    "artifact_id": artifact_id,
                    "kind": ev.kind,
                }));
                let mut link = |dst: &str, rel: &str| {
                    edges.push(json!({"src": ev.event_id, "dst": dst, "rel": rel}));
                };
                if let Some(parent) = &ev.parent {
                    link(parent, "parent");
                }
                if let Some(resolves) = &ev.resolves {
                    link(resolves, "resolves");
                }
                for form in &ev.mutates {
                    link(&old_id_of_form(conn, ids, form)?, "mutates");
                }
                let source = ev.source.as_ref().and_then(|s| {
                    Some((
                        s["kind"].as_str()?.to_owned(),
                        s["uri"].as_str()?.to_owned(),
                    ))
                });
                if let Some((kind, uri)) = source {
                    let source_id = format!("{kind}:{uri}");
                    link(&source_id, "triggered_by");
                    if seen_sources.insert(source_id.clone()) {
                        nodes.push(json!({
                            "node_type": "source",
                            "id": source_id,
                            "kind": kind,
                            "uri": uri,
                        }));
                    }
                }
            }
        }
    }

    Ok(json!({
        "nodes": nodes,
        "edges": edges,
        "unresolved": unresolved,
    }))
}

/// The graph of the old catalog from the artifact `id`.
fn old_graph(ctx: &ToolContext, a: &Args, id: &str) -> Result<Value> {
    let cat = ctx.catalog.lock();
    let rels_filter = a.rels.as_deref();

    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    let mut edges: Vec<Value> = Vec::new();

    visited.insert(id.to_owned());
    queue.push_back((id.to_owned(), 0));

    let mut artifact_ids_ordered: Vec<String> = vec![id.to_owned()];

    while let Some((current_id, current_depth)) = queue.pop_front() {
        if current_depth >= a.depth {
            continue;
        }
        let outgoing = links::outgoing(&cat, &current_id)?;
        for link in outgoing {
            if let Some(rels) = rels_filter {
                if !rels.contains(&link.rel) {
                    continue;
                }
            }
            edges.push(json!({
                "src": link.src_id,
                "dst": link.dst_id,
                "rel": link.rel,
            }));
            if !visited.contains(&link.dst_id) {
                visited.insert(link.dst_id.clone());
                artifact_ids_ordered.push(link.dst_id.clone());
                queue.push_back((link.dst_id, current_depth + 1));
            }
        }
    }

    let mut nodes: Vec<Value> = visited
        .iter()
        .map(|id| json!({"node_type": "artifact", "id": id}))
        .collect();

    if a.include_events {
        let mut visited_events: HashSet<String> = HashSet::new();
        let mut visited_sources: HashSet<String> = HashSet::new();

        for artifact_id in &artifact_ids_ordered {
            let events = crate::librarian::catalog::events::timeline_for_artifact(
                &cat,
                artifact_id,
                None,
                None,
                usize::MAX,
            )?;
            for ev in &events {
                if visited_events.contains(&ev.id) {
                    continue;
                }
                visited_events.insert(ev.id.clone());
                nodes.push(json!({
                    "node_type": "event",
                    "id": ev.id,
                    "artifact_id": ev.artifact_id,
                    "kind": ev.kind,
                }));

                let event_outgoing =
                    crate::librarian::catalog::event_edges::outgoing(&cat, &ev.id)?;
                for ee in event_outgoing {
                    if let Some(ref dst_event_id) = ee.dst_event_id {
                        edges.push(json!({
                            "src": ee.src_event_id,
                            "dst": dst_event_id,
                            "rel": ee.rel,
                        }));
                    } else if let Some(ref dst_artifact_id) = ee.dst_artifact_id {
                        edges.push(json!({
                            "src": ee.src_event_id,
                            "dst": dst_artifact_id,
                            "rel": ee.rel,
                        }));
                    } else if let Some(ref dst_source_id) = ee.dst_source_id {
                        edges.push(json!({
                            "src": ee.src_event_id,
                            "dst": dst_source_id,
                            "rel": ee.rel,
                        }));
                        if !visited_sources.contains(dst_source_id) {
                            visited_sources.insert(dst_source_id.clone());
                            let src_row: Option<(String, String, Option<String>)> = cat
                                .conn
                                .query_row(
                                    "SELECT id, kind, uri FROM sources WHERE id=?1",
                                    rusqlite::params![dst_source_id],
                                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                                )
                                .optional()?;
                            if let Some((sid, skind, suri)) = src_row {
                                nodes.push(json!({
                                    "node_type": "source",
                                    "id": sid,
                                    "kind": skind,
                                    "uri": suri,
                                }));
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(json!({
        "nodes": nodes,
        "edges": edges,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
    use crate::librarian::catalog::links::{self, LinkRow};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;

    fn mk_ctx(cat: Catalog) -> ToolContext {
        TestToolContextBuilder::new(cat).build()
    }

    fn mk_row(id: &str) -> ArtifactRow {
        TestArtifactRowBuilder::new(id).with_updated_at(1).build()
    }

    fn mk_link(src: &str, dst: &str, rel: &str) -> LinkRow {
        LinkRow {
            src_id: src.into(),
            dst_id: dst.into(),
            rel: rel.into(),
            created_at: 0,
        }
    }

    #[tokio::test]
    async fn linear_chain_depth_2() {
        // A→B→C→D via implements; seed=A depth=2 → nodes {A,B,C}, edges {A→B, B→C}
        let cat = Catalog::open_in_memory().unwrap();
        for id in ["a", "b", "c", "d"] {
            artifact::upsert(&cat, &mk_row(id)).unwrap();
        }
        links::insert(&cat, &mk_link("a", "b", "implements")).unwrap();
        links::insert(&cat, &mk_link("b", "c", "implements")).unwrap();
        links::insert(&cat, &mk_link("c", "d", "implements")).unwrap();

        let ctx = mk_ctx(cat);
        let v = call(&ctx, json!({"id": "a", "depth": 2})).await.unwrap();

        let nodes = v["nodes"].as_array().unwrap();
        let edges = v["edges"].as_array().unwrap();
        assert_eq!(nodes.len(), 3, "expected 3 nodes (A, B, C)");
        assert_eq!(edges.len(), 2, "expected 2 edges (A→B, B→C)");
    }

    #[tokio::test]
    async fn rejects_invalid_depth() {
        let cat = Catalog::open_in_memory().unwrap();
        let ctx = mk_ctx(cat);
        let err = call(&ctx, json!({"id": "a", "depth": 5})).await;
        assert!(err.is_err());
    }

    #[tokio::test]
    async fn graph_includes_event_nodes_when_requested() {
        use crate::librarian::catalog::artifact::upsert as art_upsert;
        use crate::librarian::tools::event_create::tests::mk_ctx as mk_ctx_with_root;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx_with_root(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_upsert(&cat, &mk_row("a")).unwrap();
        }

        let intent_res = crate::librarian::tools::event_create::call(
            &ctx,
            json!({
                "artifact_id": "a",
                "kind": "intent",
                "payload": {"hypothesis": "h"}
            }),
        )
        .await
        .unwrap();
        let intent_id = intent_res["event_id"].as_str().unwrap().to_string();

        let verdict_res = crate::librarian::tools::event_create::call(
            &ctx,
            json!({
                "artifact_id": "a",
                "kind": "verdict",
                "payload": {"outcome": "confirmed", "summary": "ok"},
                "resolves_intent_event_id": intent_id.clone()
            }),
        )
        .await
        .unwrap();
        let verdict_id = verdict_res["event_id"].as_str().unwrap().to_string();

        let res = call(&ctx, json!({"id": "a", "depth": 2, "include_events": true}))
            .await
            .unwrap();

        let nodes = res["nodes"].as_array().unwrap();
        let node_ids: Vec<String> = nodes
            .iter()
            .filter_map(|n| n["id"].as_str().map(String::from))
            .collect();
        assert!(
            node_ids.iter().any(|n| n == &intent_id),
            "intent node missing: {:?}",
            node_ids
        );
        assert!(
            node_ids.iter().any(|n| n == &verdict_id),
            "verdict node missing: {:?}",
            node_ids
        );

        let edges = res["edges"].as_array().unwrap();
        assert!(
            edges.iter().any(|e| e["rel"] == "resolves"),
            "resolves edge missing: {:?}",
            edges
        );
    }

    #[tokio::test]
    async fn graph_excludes_events_by_default() {
        use crate::librarian::catalog::artifact::upsert as art_upsert;
        use crate::librarian::tools::event_create::tests::mk_ctx as mk_ctx_with_root;
        use tempfile::TempDir;

        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx_with_root(tmp.path().to_path_buf());
        {
            let cat = ctx.catalog.lock();
            art_upsert(&cat, &mk_row("a")).unwrap();
        }

        crate::librarian::tools::event_create::call(
            &ctx,
            json!({
                "artifact_id": "a",
                "kind": "intent",
                "payload": {"hypothesis": "h"}
            }),
        )
        .await
        .unwrap();

        let res = call(&ctx, json!({"id": "a", "depth": 2})).await.unwrap();

        let nodes = res["nodes"].as_array().unwrap();
        for n in nodes {
            if let Some(t) = n.get("node_type") {
                assert_ne!(t, "event", "unexpected event node: {:?}", n);
                assert_ne!(t, "source", "unexpected source node: {:?}", n);
            }
        }
    }
}

/// `doc(graph)` over the checkout's derived index (E4b-2 Task 5, E4b2-R12): a node is a document,
/// an edge a resolved citation, an event node a section of a visited document.
///
/// Every test builds a temp project that is its own opted-in git repository
/// (`derived::testkit::opted_in`), so a derived read never touches the developer's checkout.
#[cfg(test)]
mod derived_tests {
    use super::*;
    use crate::librarian::catalog::artifact::TestArtifactRowBuilder;
    use crate::librarian::catalog::event_text::{render_event_section, EventSource, EventText};
    use crate::librarian::catalog::Catalog;
    use crate::librarian::derived::testkit::opted_in;
    use crate::librarian::tools::artifact::Artifact;
    use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};
    use crate::librarian::tools::{LibrarianRecoverableError, TestToolContextBuilder, Tool};
    use std::path::PathBuf;
    use std::sync::Arc;
    use tempfile::TempDir;

    const E0: i64 = 1_794_637_800_000;
    const STEP: i64 = 60_000;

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

    /// A document that cites `cites` (free text, one citation per line) and whose event sections
    /// are `events`, in that order.
    fn doc(title: &str, cites: &str, events: &[EventText]) -> String {
        let mut text = format!("# {title}\n\n{cites}\n");
        if !events.is_empty() {
            text.push_str("\n## Events\n\n");
            for e in events {
                text.push_str(&render_event_section(e));
            }
        }
        text
    }

    /// An opted-in checkout of `files` and a context that reads its derived index, the old catalog
    /// holding no row at all.
    fn checkout(files: &[(&str, &str)]) -> (TempDir, PathBuf, ToolContext) {
        let (tmp, root) = opted_in(files);
        let ctx = derived_ctx(plain(&root), &[]);
        (tmp, root, ctx)
    }

    /// `doc(graph)` through the real dispatch (`resolve_doc_refs` runs first).
    async fn graph(ctx: &ToolContext, mut args: Value) -> anyhow::Result<Value> {
        args["action"] = json!("graph");
        Artifact.call(ctx, args).await
    }

    async fn graphed(ctx: &ToolContext, args: Value) -> Value {
        graph(ctx, args.clone())
            .await
            .unwrap_or_else(|e| panic!("graph {args}: {e:#}"))
    }

    /// The ids of the nodes of `node_type`, in the order the response lists them.
    fn node_ids(v: &Value, node_type: &str) -> Vec<String> {
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["node_type"] == node_type)
            .map(|n| n["id"].as_str().unwrap().to_owned())
            .collect()
    }

    /// The `(src, dst, rel)` of every edge, in the order the response lists them.
    fn edge_triples(v: &Value) -> Vec<(String, String, String)> {
        v["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let s = |k: &str| e[k].as_str().unwrap().to_owned();
                (s("src"), s("dst"), s("rel"))
            })
            .collect()
    }

    fn triple(src: &str, dst: &str, rel: &str) -> (String, String, String) {
        (src.to_owned(), dst.to_owned(), rel.to_owned())
    }

    /// `a -> b -> c -> d`, one plain citation each.
    fn chain() -> Vec<(&'static str, String)> {
        vec![
            ("docs/a.md", doc("A", "See [[b]].", &[])),
            ("docs/b.md", doc("B", "See [[c]].", &[])),
            ("docs/c.md", doc("C", "See [[d]].", &[])),
            ("docs/d.md", doc("D", "The end.", &[])),
        ]
    }

    fn files_of<'a>(files: &'a [(&'static str, String)]) -> Vec<(&'a str, &'a str)> {
        files.iter().map(|(p, t)| (*p, t.as_str())).collect()
    }

    // mutation: walk one level too many or too few, follow an edge backwards, count the depth
    // from 1, or leave the walk's frontier out of `nodes`.
    #[tokio::test]
    async fn graph_on_a_derived_checkout_follows_resolved_edges_to_depth() {
        let files = chain();
        let (_tmp, root, ctx) = checkout(&files_of(&files));
        let id = |name: &str| id_at(&root, &format!("docs/{name}.md"));

        let one = graphed(&ctx, json!({"id": "a", "depth": 1})).await;
        assert_eq!(node_ids(&one, "artifact"), [id("a"), id("b")], "{one}");
        assert_eq!(edge_triples(&one), [triple(&id("a"), &id("b"), "cites")]);

        let two = graphed(&ctx, json!({"id": "a", "depth": 2})).await;
        assert_eq!(
            node_ids(&two, "artifact"),
            [id("a"), id("b"), id("c")],
            "{two}"
        );
        assert_eq!(
            edge_triples(&two),
            [
                triple(&id("a"), &id("b"), "cites"),
                triple(&id("b"), &id("c"), "cites")
            ]
        );

        let three = graphed(&ctx, json!({"id": "a", "depth": 3})).await;
        assert_eq!(
            node_ids(&three, "artifact"),
            [id("a"), id("b"), id("c"), id("d")],
            "{three}"
        );
        assert_eq!(edge_triples(&three).len(), 3);

        // Outgoing edges only: from the end of the chain nothing leaves.
        let tail = graphed(&ctx, json!({"id": "d", "depth": 3})).await;
        assert_eq!(node_ids(&tail, "artifact"), [id("d")]);
        assert!(edge_triples(&tail).is_empty());

        // The key, a `[[key]]` form and the hex id name the same subject.
        let by_hex = graphed(&ctx, json!({"id": id("a"), "depth": 1})).await;
        let by_form = graphed(&ctx, json!({"id": " [[a]] ", "depth": 1})).await;
        assert_eq!(by_hex, one);
        assert_eq!(by_form, one);
    }

    // mutation: mark a document visited only when it is dequeued (a cycle then repeats nodes), or
    // not at all (it never ends), or key the set on the key instead of the path.
    #[tokio::test]
    async fn graph_visits_a_cycle_once() {
        let files = [
            ("docs/a.md", doc("A", "See [[b]] and itself, [[a]].", &[])),
            ("docs/b.md", doc("B", "Back to [[a]].", &[])),
        ];
        let (_tmp, root, ctx) = checkout(&files_of(&files));
        let (a, b) = (id_at(&root, "docs/a.md"), id_at(&root, "docs/b.md"));

        let v = graphed(&ctx, json!({"id": "a", "depth": 3})).await;

        assert_eq!(node_ids(&v, "artifact"), [a.clone(), b.clone()], "{v}");
        assert_eq!(
            edge_triples(&v),
            [
                triple(&a, &b, "cites"),
                triple(&a, &a, "cites"),
                triple(&b, &a, "cites")
            ],
            "every edge of every visited document is listed once, however the walk loops"
        );
    }

    // mutation: give the node the key of its neighbour, or leave the key out, or write `"key":
    // null` for a document that has none, or show the path in place of the old id.
    #[tokio::test]
    async fn graph_nodes_carry_old_ids_and_keys() {
        let files = [
            ("docs/a.md", doc("A", "See [[b]].", &[])),
            ("docs/b.md", doc("B", "No citations.", &[])),
            // `Bad_Name` is no key: the document has none (and cites a document).
            ("docs/Bad_Name.md", doc("Bad", "See [[b]].", &[])),
        ];
        let (_tmp, root, ctx) = checkout(&files_of(&files));
        {
            let cat = ctx.catalog.lock();
            let count: i64 = cat
                .conn
                .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
                .unwrap();
            assert_eq!(
                count, 0,
                "precondition: the old catalog lacks the documents"
            );
        }

        let v = graphed(&ctx, json!({"id": "a", "depth": 1})).await;
        assert_eq!(
            v["nodes"],
            json!([
                {"node_type": "artifact", "id": id_at(&root, "docs/a.md"), "key": "a"},
                {"node_type": "artifact", "id": id_at(&root, "docs/b.md"), "key": "b"},
            ])
        );

        let keyless = graphed(
            &ctx,
            json!({"id": id_at(&root, "docs/Bad_Name.md"), "depth": 1}),
        )
        .await;
        let subject = &keyless["nodes"][0];
        assert_eq!(subject["id"], id_at(&root, "docs/Bad_Name.md"), "{keyless}");
        assert!(
            subject.get("key").is_none(),
            "a document with no key has no `key` field: {subject}"
        );
        assert_eq!(keyless["nodes"][1]["key"], "b");
    }

    // mutation: filter on the kind (`file`) or on the target, show an unlabelled edge as an empty
    // rel, or apply the filter to the walk only (the edge stays listed).
    #[tokio::test]
    async fn graph_rels_filter_uses_cites_for_an_unlabelled_edge() {
        let files = [
            (
                "docs/a.md",
                doc("A", "**Depends on:** [[b]]\n\nSee [[c]].", &[]),
            ),
            ("docs/b.md", doc("B", "Fin.", &[])),
            ("docs/c.md", doc("C", "Fin.", &[])),
        ];
        let (_tmp, root, ctx) = checkout(&files_of(&files));
        let id = |name: &str| id_at(&root, &format!("docs/{name}.md"));

        let all = graphed(&ctx, json!({"id": "a", "depth": 1})).await;
        assert_eq!(
            edge_triples(&all),
            [
                triple(&id("a"), &id("b"), "depends_on"),
                triple(&id("a"), &id("c"), "cites")
            ],
            "precondition: one labelled and one unlabelled citation: {all}"
        );

        let labelled = graphed(&ctx, json!({"id": "a", "depth": 1, "rels": ["depends_on"]})).await;
        assert_eq!(
            edge_triples(&labelled),
            [triple(&id("a"), &id("b"), "depends_on")]
        );
        assert_eq!(node_ids(&labelled, "artifact"), [id("a"), id("b")]);

        let unlabelled = graphed(&ctx, json!({"id": "a", "depth": 1, "rels": ["cites"]})).await;
        assert_eq!(
            edge_triples(&unlabelled),
            [triple(&id("a"), &id("c"), "cites")]
        );
        assert_eq!(node_ids(&unlabelled, "artifact"), [id("a"), id("c")]);

        let none = graphed(&ctx, json!({"id": "a", "depth": 1, "rels": ["implements"]})).await;
        assert!(edge_triples(&none).is_empty());
        assert_eq!(node_ids(&none, "artifact"), [id("a")]);
    }

    /// The fixture of `derived::query`: `docs/a.md` carries one citation of each of the nine edge
    /// kinds (three resolve, two are `local` or `cross_repo`, five do not).
    const CITING: &str = "# A\n\n## L-1 — local definition\n\n\
         **Depends on:** [[target]]\n\n\
         See [[target]] and [[target:F-1]].\n\
         Back to L-1 here.\nUnknown [[nokey]].\n\
         Colliding [[same]].\nCross [[other-repo/target]].\n\
         Malformed [[Bad Key!]].\nUndefined [[target:Z-9]].\n\
         Ambiguous [[logs:F-1]].\n";

    // mutation: count `local` or `cross_repo` edges, leave one of the five kinds out, count the
    // edges of a document the walk reached but did not expand, or leave `unresolved` out when 0.
    #[tokio::test]
    async fn graph_unresolved_counts_the_five_kinds_and_not_local_or_cross_repo() {
        let files = [
            ("docs/a.md", CITING.to_owned()),
            (
                "docs/target.md",
                "# Target\n\n## F-1 — the entry\n".to_owned(),
            ),
            ("docs/dup/same.md", "# one\n".to_owned()),
            ("docs/other/same.md", "# two\n".to_owned()),
            ("logs/readme.md", "# Logs\n".to_owned()),
            ("logs/x-log.md", "## F-1 — x\n".to_owned()),
            ("logs/y-log.md", "## F-1 — y\n".to_owned()),
            // `front` cites `a`, and has a broken citation of its own.
            (
                "docs/front.md",
                doc("Front", "See [[a]]. Broken [[nokey]].", &[]),
            ),
        ];
        let (_tmp, root, ctx) = checkout(&files_of(&files));

        let v = graphed(&ctx, json!({"id": "a", "depth": 1})).await;
        assert_eq!(
            v["unresolved"], 5,
            "unknown_key, key_collision, undefined_token, ambiguous_token, malformed: {v}"
        );
        assert_eq!(
            edge_triples(&v).len(),
            2,
            "the three resolved citations are two edges: `[[target]]` and `[[target:F-1]]` give the \
             same (src, dst, rel), and `**Depends on:**` is another rel: {v}"
        );

        // The count covers the documents whose edges the walk read: at depth 1 from `front` (one
        // broken citation of its own), `a` is a node but its edges are not walked, so its five are
        // not counted; at depth 2 they are, and the two documents' counts add.
        let shallow = graphed(&ctx, json!({"id": "front", "depth": 1})).await;
        assert_eq!(node_ids(&shallow, "artifact").len(), 2, "{shallow}");
        assert_eq!(shallow["unresolved"], 1, "{shallow}");
        let deep = graphed(&ctx, json!({"id": "front", "depth": 2})).await;
        assert_eq!(deep["unresolved"], 6, "{deep}");

        // The `rels` filter does not change what is unresolved.
        let filtered = graphed(&ctx, json!({"id": "a", "depth": 1, "rels": ["implements"]})).await;
        assert_eq!(filtered["unresolved"], 5, "{filtered}");

        // A document with nothing unresolved still says so: 0 is an answer.
        let clean = graphed(&ctx, json!({"id": "target", "depth": 1})).await;
        assert_eq!(clean["unresolved"], 0, "{clean}");
        let _ = root;
    }
    // mutation: no dedupe, or dedupe on (src, dst) alone (the second rel of a pair is lost), or on
    // dst alone (the second source of a target is lost).
    #[tokio::test]
    async fn graph_lists_an_edge_once_per_src_dst_rel() {
        let files = [
            (
                "docs/a.md",
                doc(
                    "A",
                    "See [[b]] and [[b]] and [[b]].\n\n**Depends on:** [[b]]\n\nAlso [[c]] and [[b]].",
                    &[],
                ),
            ),
            ("docs/b.md", doc("B", "Also [[c]] twice, [[c]].", &[])),
            ("docs/c.md", doc("C", "Fin.", &[])),
        ];
        let (_tmp, root, ctx) = checkout(&files_of(&files));
        let id = |name: &str| id_at(&root, &format!("docs/{name}.md"));

        let v = graphed(&ctx, json!({"id": "a", "depth": 2})).await;

        assert_eq!(
            edge_triples(&v),
            [
                triple(&id("a"), &id("b"), "cites"),
                triple(&id("a"), &id("b"), "depends_on"),
                triple(&id("a"), &id("c"), "cites"),
                triple(&id("b"), &id("c"), "cites"),
            ],
            "the first occurrence of each (src, dst, rel), in citation order: {v}"
        );
        assert_eq!(node_ids(&v, "artifact"), [id("a"), id("b"), id("c")]);
    }

    // mutation: check the depth after the subject is resolved (the refusal then names the
    // subject), or widen the range, or drop the check on the derived path.
    #[tokio::test]
    async fn graph_depth_outside_one_to_three_is_refused_as_today() {
        let files = chain();
        let (_tmp, _root, ctx) = checkout(&files_of(&files));

        for depth in [0, 4, 99] {
            // `ghost` is no document: the depth is refused before the subject is looked at.
            for id in ["a", "ghost"] {
                let err = graph(&ctx, json!({"id": id, "depth": depth}))
                    .await
                    .unwrap_err();
                let refusal = err
                    .downcast_ref::<LibrarianRecoverableError>()
                    .unwrap_or_else(|| panic!("a recoverable refusal, got: {err:#}"));
                assert_eq!(
                    refusal.message, "depth must be between 1 and 3",
                    "depth {depth}, id {id}"
                );
            }
        }
        for depth in [1, 2, 3] {
            assert!(graph(&ctx, json!({"id": "a", "depth": depth}))
                .await
                .is_ok());
        }
    }

    /// `notes` (events `p`, `c`, `i1`, `v1`, `m1`, `s1`, and `dup`) cites `plan` (events `pe` and
    /// `dup`); `ghost` is no document.
    fn eventful() -> Vec<(&'static str, String)> {
        let p = event("p", "note", 0);
        let mut c = event("c", "decision", 1);
        c.parent = Some("p".to_owned());
        let i1 = event("i1", "intent", 2);
        let mut v1 = event("v1", "verdict", 3);
        v1.resolves = Some("i1".to_owned());
        let mut m1 = event("m1", "note", 4);
        m1.mutates = vec!["[[plan]]".to_owned(), "[[ghost]]".to_owned()];
        let mut s1 = event("s1", "note", 5);
        s1.source = Some(EventSource {
            kind: "url".to_owned(),
            uri: "https://example.org/x".to_owned(),
            payload: None,
        });
        let dup_notes = event("dup", "note", 6);
        let pe = event("pe", "note", 0);
        let dup_plan = event("dup", "note", 1);
        vec![
            (
                "docs/notes.md",
                // `notes` cites `plan` only through the `m1` section's `**Mutates:**` form: an
                // event section is part of the document, and its forms are citations.
                doc(
                    "Notes",
                    "No citation outside the events.",
                    &[p, c, i1, v1, m1, s1, dup_notes],
                ),
            ),
            ("docs/plan.md", doc("Plan", "Fin.", &[pe, dup_plan])),
        ]
    }

    // mutation: the `artifact_id` of every event node is the subject's, or the path; leave out one
    // of `parent`, `resolves`, `mutates`; show the form for a `mutates` target the index resolves;
    // list a duplicated event id twice; add the events when `include_events` is false.
    #[tokio::test]
    async fn graph_include_events_adds_event_nodes_with_the_old_artifact_id_and_parent_resolves_mutates_triggered_by_edges(
    ) {
        let files = eventful();
        let (_tmp, root, ctx) = checkout(&files_of(&files));
        let (notes, plan) = (id_at(&root, "docs/notes.md"), id_at(&root, "docs/plan.md"));

        let v = graphed(
            &ctx,
            json!({"id": "notes", "depth": 1, "include_events": true}),
        )
        .await;

        let nodes = v["nodes"].as_array().unwrap();
        let event_node = |id: &str| -> Value {
            nodes
                .iter()
                .find(|n| n["node_type"] == "event" && n["id"] == id)
                .unwrap_or_else(|| panic!("event node {id} missing: {v}"))
                .clone()
        };
        assert_eq!(
            event_node("c"),
            json!({"node_type": "event", "id": "c", "artifact_id": notes, "kind": "decision"})
        );
        assert_eq!(
            event_node("pe"),
            json!({"node_type": "event", "id": "pe", "artifact_id": plan, "kind": "note"}),
            "an event of a visited neighbour carries that document's old id"
        );
        // Documents come first, then the events of each visited document in visit order, newest
        // first within one.
        let events = node_ids(&v, "event");
        assert_eq!(
            events,
            ["dup", "s1", "m1", "v1", "i1", "c", "p", "pe"],
            "the event `dup` of `plan` is the one of `notes`, already listed: {v}"
        );
        assert_eq!(event_node("dup")["artifact_id"], json!(notes));

        let edges = edge_triples(&v);
        for expected in [
            triple(&notes, &plan, "cites"),
            triple("c", "p", "parent"),
            triple("v1", "i1", "resolves"),
            triple("m1", &plan, "mutates"),
            triple("m1", "[[ghost]]", "mutates"),
            triple("s1", "url:https://example.org/x", "triggered_by"),
        ] {
            assert!(edges.contains(&expected), "{expected:?} missing: {edges:?}");
        }
        assert_eq!(edges.len(), 6, "no other edge: {edges:?}");

        // Without `include_events` the same call shows neither the nodes nor their edges.
        let plain_call = graphed(&ctx, json!({"id": "notes", "depth": 1})).await;
        assert!(node_ids(&plain_call, "event").is_empty(), "{plain_call}");
        assert!(node_ids(&plain_call, "source").is_empty());
        assert_eq!(edge_triples(&plain_call), [triple(&notes, &plan, "cites")]);
    }

    // mutation: name the source by its uri alone or `{kind}/{uri}`, list the node once per event,
    // or leave it out; point the edge at anything but the node's id.
    #[tokio::test]
    async fn graph_names_a_source_node_with_the_kind_colon_uri_id() {
        let source = |kind: &str, uri: &str| EventSource {
            kind: kind.to_owned(),
            uri: uri.to_owned(),
            payload: None,
        };
        let mut e1 = event("e1", "note", 0);
        e1.source = Some(source("url", "https://example.org/x"));
        let mut e2 = event("e2", "note", 1);
        e2.source = Some(source("url", "https://example.org/x"));
        let mut e3 = event("e3", "note", 2);
        e3.source = Some(source("file", "docs/other.md"));
        let e4 = event("e4", "note", 3);
        let files = [("docs/a.md", doc("A", "Fin.", &[e1, e2, e3, e4]))];
        let (_tmp, _root, ctx) = checkout(&files_of(&files));

        let v = graphed(&ctx, json!({"id": "a", "depth": 1, "include_events": true})).await;

        let sources: Vec<&Value> = v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["node_type"] == "source")
            .collect();
        assert_eq!(
            sources,
            [
                &json!({"node_type": "source", "id": "file:docs/other.md", "kind": "file", "uri": "docs/other.md"}),
                &json!({"node_type": "source", "id": "url:https://example.org/x", "kind": "url", "uri": "https://example.org/x"}),
            ],
            "one node per distinct source, in the order the events are listed: {v}"
        );
        let triggered: Vec<(String, String, String)> = edge_triples(&v)
            .into_iter()
            .filter(|t| t.2 == "triggered_by")
            .collect();
        assert_eq!(
            triggered,
            [
                triple("e3", "file:docs/other.md", "triggered_by"),
                triple("e2", "url:https://example.org/x", "triggered_by"),
                triple("e1", "url:https://example.org/x", "triggered_by"),
            ],
            "one edge per event with a source, none for e4"
        );
    }

    /// The ids of the old catalog's two artifacts in `old_ctx`.
    const OLD_A: &str = "aaaaaaaaaaaaaaaa";
    const OLD_B: &str = "bbbbbbbbbbbbbbbb";

    /// A context in `root` that does NOT read the derived index, its old catalog holding the
    /// artifacts `OLD_A` -> `OLD_B`.
    fn old_ctx(root: &std::path::Path) -> ToolContext {
        use crate::librarian::catalog::{artifact, links};
        let cat = Catalog::open_in_memory().unwrap();
        for id in [OLD_A, OLD_B] {
            artifact::upsert(
                &cat,
                &TestArtifactRowBuilder::new(id).with_updated_at(1).build(),
            )
            .unwrap();
        }
        links::insert(
            &cat,
            &links::LinkRow {
                src_id: OLD_A.into(),
                dst_id: OLD_B.into(),
                rel: "implements".into(),
                created_at: 0,
            },
        )
        .unwrap();
        TestToolContextBuilder::new(cat)
            .with_current_project(Arc::new(plain(root)))
            .build()
    }

    // mutation: read the edge table whenever the repository has one, whatever the context, or add
    // `key` / `unresolved` to the old shape.
    #[tokio::test]
    async fn graph_with_no_derived_checkout_is_unchanged() {
        let files = chain();
        let (_tmp, root) = opted_in(&files_of(&files));
        let ctx = old_ctx(&root);
        assert!(
            crate::librarian::tools::derived_checkout(&ctx)
                .unwrap()
                .is_none(),
            "precondition: the context does not read the derived index"
        );

        let v = graphed(&ctx, json!({"id": OLD_A, "depth": 2})).await;

        // The old code lists the nodes in a hash set's order: compare them sorted.
        let mut nodes = v["nodes"].as_array().unwrap().clone();
        nodes.sort_by_key(|n| n["id"].as_str().unwrap().to_owned());
        assert_eq!(
            nodes,
            [
                json!({"node_type": "artifact", "id": OLD_A}),
                json!({"node_type": "artifact", "id": OLD_B}),
            ],
            "the old catalog's artifacts, in the old shape: {v}"
        );
        assert_eq!(
            v["edges"],
            json!([{"src": OLD_A, "dst": OLD_B, "rel": "implements"}])
        );
        assert_eq!(
            v.as_object().unwrap().len(),
            2,
            "neither `unresolved` nor any other key joins the old shape: {v}"
        );
    }
}
