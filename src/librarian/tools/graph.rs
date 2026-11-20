use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};

use super::{LibrarianRecoverableError, ToolContext};
use crate::librarian::catalog::links;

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
        super::deser_error(e, "graph", "doc(action=\"graph\") requires 'id' and 'depth'", "e.g. doc(action=\"graph\", id=\"<16-hex>\", depth=2). Get an id from doc(action=\"find\", ...).")
    })?;
    if a.depth < 1 || a.depth > 3 {
        return Err(LibrarianRecoverableError::new(
            "depth must be between 1 and 3",
        ));
    }

    let cat = ctx.catalog.lock();
    let rels_filter = a.rels.as_deref();

    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    let mut edges: Vec<Value> = Vec::new();

    visited.insert(a.id.clone());
    queue.push_back((a.id.clone(), 0));

    let mut artifact_ids_ordered: Vec<String> = vec![a.id.clone()];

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

    /// `depth` has no default, so a call with a valid `id` and no `depth` is refused with serde's
    /// `missing field depth`. The lead must name both required parameters: with `requires 'id'`
    /// alone, it sent a caller whose `id` was correct to audit it.
    #[tokio::test]
    async fn a_call_missing_depth_or_id_is_told_it_requires_both() {
        let ctx = mk_ctx(Catalog::open_in_memory().unwrap());
        for (args, missing) in [
            (json!({"id": "a"}), "depth"),
            (json!({"depth": 2}), "id"),
            (json!({}), "id"),
        ] {
            let err = call(&ctx, args.clone()).await.unwrap_err().to_string();
            assert!(
                err.contains("requires 'id' and 'depth'"),
                "{args}: the lead must name both required parameters; got: {err}"
            );
            assert!(
                err.contains(&format!("missing field `{missing}`")),
                "{args}: serde's own text names the one that is missing; got: {err}"
            );
        }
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
