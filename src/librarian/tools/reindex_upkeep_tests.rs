//! `reindex` and the row-upkeep rule (E6b Task 12: R11, R18): a target whose checkout keeps no
//! old-catalog rows (`row_upkeep::old_rows_maintained` is `false`) skips the old phase (the old
//! indexer and `restore_declared_augmentations`), and the answer names it in `old_phase_skipped`;
//! the derived phase still runs. A mixed umbrella, the rollback switch, a checkout that has not
//! opted in and a target with no git repository are indexed as before.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::row_upkeep::{old_rows_maintained, ROWS_NOT_MAINTAINED};
use super::{TestToolContextBuilder, ToolContext};
use crate::librarian::catalog::{artifact, Catalog};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::guard::IGNORE_LINE;
use crate::librarian::derived::testkit::{committed_checkout, opted_in};
use crate::librarian::derived_vectors::test_support::{
    InMemoryDerivedFactory, InMemoryDerivedStore,
};
use crate::librarian::embedding::test_support::CountingEmbedder;
use crate::librarian::embedding::EmbeddingService;
use crate::librarian::tools::testfixture::{
    catalog_snapshot, id_at, indexed_row, mixed_umbrella, old_arm_legs, plain,
};
use crate::librarian::workspace::{Root, Umbrella};

const ALPHA: &str = "docs/alpha.md";
const ALPHA_TEXT: &str = "---\nkind: spec\ntitle: Alpha\nstatus: draft\n---\n\n# Alpha\n\nalpha\n";
/// A tracker that declares a committed augmentation sidecar.
const TRACKER: &str = "docs/trackers/t.md";
const TRACKER_TEXT: &str = "---\nkind: tracker\ntitle: T\nstatus: active\n\
     expects_augmentation: docs/augmentations/t.yaml\n---\n\n# T\n";
const SIDECAR: &str = "docs/augmentations/t.yaml";
/// A file written after the commit: the old indexer would row it.
const NEW: &str = "docs/new.md";
const NEW_TEXT: &str = "---\nkind: spec\ntitle: New\nstatus: draft\n---\n\n# New\n\nnew text\n";

async fn reindex(ctx: &ToolContext, scope: &str) -> Value {
    super::reindex::call(ctx, json!({"scope": scope}))
        .await
        .unwrap_or_else(|e| panic!("reindex scope={scope}: {e:#}"))
}

fn count(ctx: &ToolContext, table: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn has_row(ctx: &ToolContext, root: &Path, rel: &str) -> bool {
    artifact::get(&ctx.catalog.lock(), &id_at(root, rel))
        .unwrap()
        .is_some()
}

/// The rel paths the derived index of `root` holds a document for, read with SQL from `derived.db`.
fn indexed_documents(root: &Path) -> Vec<String> {
    let fresh = crate::librarian::derived::reader::open_fresh(root).unwrap();
    let mut stmt = fresh
        .conn
        .prepare("SELECT rel_path FROM document ORDER BY rel_path")
        .unwrap();
    stmt.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<Vec<String>, _>>()
        .unwrap()
}

/// The `old_phase_skipped` entry of the checkout `name`.
fn skipped(name: &str) -> Value {
    json!({"checkout": name, "reason": ROWS_NOT_MAINTAINED})
}

/// The session in `project`, reading derived with an embedder and a derived vector store, so the
/// derived phase runs; `off` sets the rollback switch.
fn session(project: CurrentProject, umbrellas: Vec<Umbrella>, off: bool) -> ToolContext {
    let store: Arc<dyn crate::librarian::derived_vectors::DerivedVectorStore> =
        Arc::new(InMemoryDerivedStore::new());
    let mut builder = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_umbrellas(umbrellas)
        .with_current_project(Arc::new(project))
        .with_derived_reads()
        .with_embedding(Arc::new(EmbeddingService::new(CountingEmbedder::new(4))))
        .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)));
    if off {
        builder = builder.with_derived_writes_off();
    }
    builder.build()
}

/// A solo opted-in checkout holding `ALPHA` and the declaring `TRACKER` (committed), its sidecar
/// and `NEW` on disk, and a session in it whose old catalog holds the tracker's row as the old
/// indexer makes it, with no augmentation; `off` sets the rollback switch.
fn solo(off: bool) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(&[(ALPHA, ALPHA_TEXT), (TRACKER, TRACKER_TEXT)]);
    crate::librarian::augmentation_sidecar::write(
        &root.join(SIDECAR),
        &crate::librarian::augmentation_sidecar::AugmentationSidecar {
            schema_version: 1,
            prompt: "committed prompt".into(),
            entry_collection: Some("rows".into()),
            params_schema: None,
            render_template: None,
            append_mode: false,
            history_cap: None,
            owner: Some(TRACKER.into()),
        },
    )
    .unwrap();
    std::fs::write(root.join(NEW), NEW_TEXT).unwrap();
    let ctx = session(plain(&root), vec![], off);
    {
        let cat = ctx.catalog.lock();
        let row = indexed_row(&root, TRACKER);
        artifact::insert_new(&cat, &row).unwrap();
    }
    (tmp, root, ctx)
}

/// R11, R18: on a solo opted-in checkout (writes on) the old phase is skipped: the new file gets no
/// row, nothing else is rowed, the declared sidecar is not attached to the row that exists, and the
/// answer names the checkout in `old_phase_skipped`. The derived phase still runs, and the derived
/// index holds the new file.
// mutation: drop the skip (index every target); pass every target to
// `restore_declared_augmentations`; leave `old_phase_skipped` out.
#[tokio::test]
async fn reindex_skips_the_old_phase_of_a_checkout_whose_rows_are_not_maintained() {
    let (_tmp, root, ctx) = solo(false);
    assert!(
        !old_rows_maintained(&ctx, &root),
        "precondition: the checkout's rows are not kept"
    );

    let out = reindex(&ctx, "project").await;

    assert_eq!(
        out["old_phase_skipped"],
        json!([skipped("checkout")]),
        "{out}"
    );
    assert!(!has_row(&ctx, &root, NEW), "the new file gets no row");
    assert_eq!(count(&ctx, "artifact"), 1, "only the tracker's row: {out}");
    assert_eq!(out["added"], json!(0), "{out}");
    assert_eq!(out["augmentations_restored"], json!(0), "{out}");
    assert!(
        out["vectorless_note"]
            .as_str()
            .is_some_and(|n| n.contains("`old_phase_skipped`")),
        "the note does not call embeddings disabled: {out}"
    );
    assert_eq!(
        count(&ctx, "artifact_augmentation"),
        0,
        "the declared sidecar is not attached"
    );
    let derived = &out["derived_embed"];
    assert!(
        derived["chunks"].as_u64().is_some_and(|n| n > 0),
        "the derived phase ran: {out}"
    );
    assert_eq!(derived["errors"], json!([]), "{out}");
    let documents = indexed_documents(&root);
    assert!(
        documents.contains(&NEW.to_string()),
        "the derived index has the new file: {documents:?}"
    );
}

/// R11 (Review Focus 9): an opted-in checkout in an umbrella whose other member has not opted in
/// keeps its rows: `reindex` rows its files at scope project and at scope umbrella (the sibling's
/// too), and the answer has no `old_phase_skipped`.
#[tokio::test]
async fn a_mixed_umbrella_keeps_indexing_its_opted_in_member() {
    let (_tmp, root, ctx) = mixed_umbrella(&[(ALPHA, ALPHA_TEXT)]);
    assert!(
        old_rows_maintained(&ctx, &root),
        "precondition: a mixed umbrella keeps rows"
    );

    let out = reindex(&ctx, "project").await;
    assert!(out.get("old_phase_skipped").is_none(), "{out}");
    assert!(
        has_row(&ctx, &root, ALPHA),
        "the opted-in member is indexed"
    );

    let out = reindex(&ctx, "umbrella").await;
    assert!(out.get("old_phase_skipped").is_none(), "{out}");
    assert!(has_row(&ctx, &root, ALPHA));
    let sibling = root.parent().unwrap().join("sibling");
    assert!(
        has_row(&ctx, &sibling, "docs/sibling.md"),
        "the sibling is indexed"
    );
}

/// R11, R18: in an umbrella whose every member has opted in, `reindex` at scope umbrella skips the
/// old phase of each member, in target order, and rows nothing; at scope project only the session's
/// checkout is named.
#[tokio::test]
async fn a_fully_opted_in_umbrella_skips_every_member() {
    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    let ignore = format!("{IGNORE_LINE}\n");
    let (a, b) = (base.join("a"), base.join("b"));
    committed_checkout(&a, &[(".gitignore", &ignore), (ALPHA, ALPHA_TEXT)]);
    committed_checkout(&b, &[(".gitignore", &ignore), ("docs/b.md", "# B\n")]);
    let project = CurrentProject {
        umbrella: Some("u".into()),
        ..plain(&a)
    };
    let umbrella = Umbrella {
        name: "u".into(),
        members: vec![a.clone(), b.clone()],
    };
    let ctx = session(project, vec![umbrella], false);
    assert!(!old_rows_maintained(&ctx, &a) && !old_rows_maintained(&ctx, &b));

    let out = reindex(&ctx, "umbrella").await;
    assert_eq!(
        out["old_phase_skipped"],
        json!([skipped("a"), skipped("b")]),
        "{out}"
    );
    assert_eq!(count(&ctx, "artifact"), 0, "{out}");

    let out = reindex(&ctx, "project").await;
    assert_eq!(out["old_phase_skipped"], json!([skipped("a")]), "{out}");
    assert_eq!(count(&ctx, "artifact"), 0, "{out}");
}

/// The twin of the skip with the rollback switch set: the old phase runs, the new file and the
/// committed ones get rows, the declared sidecar is attached, and the answer has no
/// `old_phase_skipped`.
#[tokio::test]
async fn the_rollback_switch_brings_the_old_phase_back() {
    let (_tmp, root, ctx) = solo(true);
    assert!(old_rows_maintained(&ctx, &root), "precondition");

    let out = reindex(&ctx, "project").await;

    assert!(out.get("old_phase_skipped").is_none(), "{out}");
    assert!(has_row(&ctx, &root, NEW), "the new file is rowed");
    assert!(has_row(&ctx, &root, ALPHA));
    assert_eq!(out["augmentations_restored"], json!(1), "{out}");
    assert_eq!(count(&ctx, "artifact_augmentation"), 1);
}

/// A target with no git repository has no checkout to ask about: it is indexed as before, in a
/// context that reads derived with writes on.
#[tokio::test]
async fn a_target_with_no_git_repository_is_indexed_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join(ALPHA), ALPHA_TEXT).unwrap();
    if crate::librarian::current_project::lookup_git_root(&dir).is_some() {
        // The temp directory lies inside a git repository: no target without one can be made.
        return;
    }
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: dir.clone(),
        })
        .with_derived_reads()
        .build();

    let out = reindex(&ctx, "all").await;

    assert!(out.get("old_phase_skipped").is_none(), "{out}");
    assert!(has_row(&ctx, &dir, ALPHA), "{out}");
}

/// A checkout that has not opted in and an opted-in one with the rollback switch set reindex as
/// before: the new file is rowed in both, the catalogs are equal, and no answer has
/// `old_phase_skipped`. A linked worktree with the switch set is not named there either.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_reindexes_exactly_as_before() {
    let [not_opted, switch, worktree] = old_arm_legs(&[(ALPHA, ALPHA_TEXT)]);

    let mut snapshots = Vec::new();
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        assert!(old_rows_maintained(ctx, root), "precondition ({label})");
        std::fs::write(root.join(NEW), NEW_TEXT).unwrap();

        let out = reindex(ctx, "project").await;

        assert!(out.get("old_phase_skipped").is_none(), "{label}: {out}");
        assert_eq!(out["added"], json!(1), "{label}: {out}");
        assert_eq!(out["removed"], json!(0), "{label}: {out}");
        assert!(has_row(ctx, root, NEW), "{label}: the new file is rowed");
        snapshots.push(catalog_snapshot(ctx, root));
    }
    assert_eq!(snapshots[0], snapshots[1], "the two legs reindex alike");

    let out = reindex(&worktree.ctx, "project").await;
    assert!(out.get("old_phase_skipped").is_none(), "{out}");
}
