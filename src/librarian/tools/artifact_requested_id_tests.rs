//! The `doc` write actions that go through `name_the_target`, called by a main-checkout id in a
//! worktree session.
//!
//! `docs/issues/2026-11-17-in-a-worktree-session-doc-update-by-a-listed-id-writes-the-worktree-copy-under-a-new-id.md`
//!
//! The dispatcher already names the file such a write landed on (`abs_path`). It did not say
//! that the row is another row than the one the caller passed. `update` answers with
//! `requested_id` since `2ab2be97d`; these tests hold the same for the dispatcher's own cases.

use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;
use crate::librarian::tools::artifact::Artifact;
use crate::librarian::tools::worktree::test_support::{seed_main_tracker, wt_ctx};
use crate::librarian::tools::{TestToolContextBuilder, Tool, ToolContext};
use serde_json::{json, Value};

const SHADOW: &str = "/repo/.worktrees/feat/docs/trackers/t.md";
const OTHER: &str = "/repo/docs/specs/other.md";

fn seed_other(ctx: &ToolContext) -> String {
    let id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(OTHER));
    upsert(
        &ctx.catalog.lock(),
        &TestArtifactRowBuilder::new(&id)
            .with_abs_path(OTHER)
            .with_kind("spec")
            .build(),
    )
    .unwrap();
    id
}

type BuildArgs = fn(&str, &str) -> Value;

const CASES: [(&str, BuildArgs); 3] = [
    ("update_entry", |id, _| {
        json!({"action": "update_entry", "id": id, "entry_collection": "items",
               "entry_id": "F-1", "fields": {"t": "b"}})
    }),
    ("augment", |id, _| {
        json!({"action": "augment", "id": id, "merge": true,
               "augment": {"params": {"note": "x"}}})
    }),
    (
        "link",
        |id, dst| json!({"action": "link", "src_id": id, "dst_id": dst, "rel": "implements"}),
    ),
];

#[tokio::test]
async fn a_write_by_a_main_id_in_a_worktree_session_names_the_id_it_was_given() {
    for (action, build) in CASES {
        let ctx = wt_ctx(Catalog::open_in_memory().unwrap());
        let main_id = seed_main_tracker(&ctx.catalog.lock());
        let other = seed_other(&ctx);
        let out = Artifact
            .call(&ctx, build(&main_id, &other))
            .await
            .unwrap_or_else(|e| panic!("{action} failed: {e:#}"));
        // Boundary: the path the write landed on is already named.
        assert_eq!(out["abs_path"], json!(SHADOW), "{action}: {out}");
        // The defect: nothing says the row is not the one that was passed.
        assert_eq!(out["requested_id"], json!(main_id), "{action}: {out}");
    }
}

#[tokio::test]
async fn a_write_outside_a_worktree_session_carries_no_requested_id() {
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
    let main = "/repo/docs/trackers/t.md";
    let main_id = crate::librarian::ids::artifact_id_from_abs(std::path::Path::new(main));
    upsert(
        &ctx.catalog.lock(),
        &TestArtifactRowBuilder::new(&main_id)
            .with_abs_path(main)
            .with_kind("tracker")
            .build(),
    )
    .unwrap();
    let other = seed_other(&ctx);
    let out = Artifact
        .call(&ctx, CASES[2].1(&main_id, &other))
        .await
        .unwrap();
    assert!(out.get("abs_path").is_some(), "{out}");
    assert!(out.get("requested_id").is_none(), "{out}");
}
