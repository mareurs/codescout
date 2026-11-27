//! `reindex` and the row-upkeep rule (E6b Task 12: R11, R18): a target whose checkout keeps no
//! old-catalog rows (`row_upkeep::old_rows_maintained` is `false`) skips the old phase (the old
//! indexer and `restore_declared_augmentations`), and the answer names it in `old_phase_skipped`;
//! the derived phase still runs. An opted-in member of a mixed umbrella, and a member with no git
//! repository in an umbrella that keeps its rows, are indexed as before; a checkout or target that
//! has not opted in is refused, or skipped and named when others have opted in (E7e-1).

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
    catalog_snapshot, id_at, indexed_row, mixed_umbrella, plain, rows_kept_umbrella,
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
/// derived phase runs.
fn session(project: CurrentProject, umbrellas: Vec<Umbrella>) -> ToolContext {
    let store: Arc<dyn crate::librarian::derived_vectors::DerivedVectorStore> =
        Arc::new(InMemoryDerivedStore::new());
    TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_umbrellas(umbrellas)
        .with_current_project(Arc::new(project))
        .with_derived_reads()
        .with_embedding(Arc::new(EmbeddingService::new(CountingEmbedder::new(4))))
        .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)))
        .build()
}

/// A solo opted-in checkout holding `ALPHA` and the declaring `TRACKER` (committed), its sidecar
/// and `NEW` on disk, and a session in it whose old catalog holds the tracker's row as the old
/// indexer makes it, with no augmentation. With `kept` the checkout sits in an umbrella with a
/// member that has no git repository, which keeps its old-catalog rows (`rows_kept_umbrella`).
fn solo(kept: bool) -> (tempfile::TempDir, PathBuf, ToolContext) {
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
    let umbrellas = if kept {
        rows_kept_umbrella(&root)
    } else {
        vec![]
    };
    let ctx = session(plain(&root), umbrellas);
    {
        let cat = ctx.catalog.lock();
        let row = indexed_row(&root, TRACKER);
        artifact::insert_new(&cat, &row).unwrap();
    }
    (tmp, root, ctx)
}

/// R11, R18: on a solo opted-in checkout the old phase is skipped: the new file gets no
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
    assert!(has_row(&ctx, &root, ALPHA));
    // E7e-1: the sibling has not opted in, so its old phase does not run; it is named, with what
    // to commit, where it used to be indexed.
    let sibling = root.parent().unwrap().join("sibling");
    assert!(
        !has_row(&ctx, &sibling, "docs/sibling.md"),
        "the sibling is not indexed"
    );
    let skipped = out["old_phase_skipped"].as_array().unwrap();
    assert_eq!(skipped.len(), 1, "{out}");
    assert_eq!(skipped[0]["checkout"], "sibling", "{out}");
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
    let ctx = session(project, vec![umbrella]);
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

/// A target with no git repository has no checkout to ask about: a context that does not read
/// derived (`DerivedSource::Absent`, the old arm) indexes it as before. A context that reads
/// derived (E7e-1) refuses it as not a git repository with one `git init` clause, and writes no row.
#[tokio::test]
async fn a_target_with_no_git_repository_is_indexed_by_the_old_arm_and_refused_when_derived_reads_are_on(
) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    std::fs::write(dir.join(ALPHA), ALPHA_TEXT).unwrap();
    if crate::librarian::current_project::lookup_git_root(&dir).is_some() {
        // The temp directory lies inside a git repository: no target without one can be made.
        return;
    }
    let build = |derived: bool| {
        let builder =
            TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).with_root(Root {
                name: "r".into(),
                path: dir.clone(),
            });
        if derived {
            builder.with_derived_reads().build()
        } else {
            builder.build()
        }
    };

    let ctx = build(false);
    let out = reindex(&ctx, "all").await;
    assert!(out.get("old_phase_skipped").is_none(), "{out}");
    assert!(has_row(&ctx, &dir, ALPHA), "{out}");

    let ctx = build(true);
    let err = super::reindex::call(&ctx, json!({"scope": "all"}))
        .await
        .expect_err("a target with no repository has not opted in");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("(not a git repository)")
            && msg.matches("git init").count() == 1
            && !msg.contains(IGNORE_LINE),
        "{msg}"
    );
    assert!(!has_row(&ctx, &dir, ALPHA));
}

/// The twin of the skip on a checkout that keeps its rows (a member of its umbrella has no git
/// repository, `rows_kept_umbrella`): the old phase runs, the new file and the committed ones get
/// rows, the declared sidecar is attached, and the answer has no `old_phase_skipped`.
#[tokio::test]
async fn a_checkout_that_keeps_its_rows_brings_the_old_phase_back() {
    let (_tmp, root, ctx) = solo(true);
    assert!(old_rows_maintained(&ctx, &root), "precondition");

    let out = reindex(&ctx, "project").await;

    assert!(out.get("old_phase_skipped").is_none(), "{out}");
    assert!(has_row(&ctx, &root, NEW), "the new file is rowed");
    assert!(has_row(&ctx, &root, ALPHA));
    assert_eq!(out["augmentations_restored"], json!(1), "{out}");
    assert_eq!(count(&ctx, "artifact_augmentation"), 1);
}

/// E7e-1 Task 3 (R2): `reindex` of a checkout that has not opted in refuses, with a recoverable
/// one-line refusal naming the line to commit and no path, and runs no old phase: the new file
/// gets no row, the commit backfill writes no `commits` row, the old catalog is as it was, and no
/// derived index is made.
// mutation: drop the refusal (let the old phase run for a checkout that has not opted in); let
// the backfill run for it.
#[tokio::test]
async fn reindex_on_a_checkout_that_has_not_opted_in_refuses_and_runs_no_old_phase() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    committed_checkout(&root, &[(ALPHA, ALPHA_TEXT)]);
    let ctx = session(plain(&root), vec![]);
    {
        let cat = ctx.catalog.lock();
        artifact::insert_new(&cat, &indexed_row(&root, ALPHA)).unwrap();
    }
    std::fs::write(root.join(NEW), NEW_TEXT).unwrap();
    let before = catalog_snapshot(&ctx, &root);
    let commits = count(&ctx, "commits");

    for scope in ["project", "repo"] {
        let err = super::reindex::call(&ctx, json!({"scope": scope}))
            .await
            .expect_err("a reindex of a checkout that has not opted in is refused");
        let msg = err
            .downcast::<super::LibrarianRecoverableError>()
            .unwrap_or_else(|e| panic!("{scope}: a refusal must be recoverable: {e:#}"))
            .message;
        assert!(msg.contains("has not opted in"), "{scope}: {msg}");
        assert!(msg.contains(IGNORE_LINE), "{scope}: {msg}");
        assert!(msg.contains("repeat the call"), "{scope}: {msg}");
        assert!(!msg.contains('\n'), "one line: {msg}");
        assert!(
            !msg.contains(tmp.path().to_str().unwrap()),
            "no absolute path: {msg}"
        );
    }

    assert!(!has_row(&ctx, &root, NEW), "the new file gets no row");
    assert_eq!(catalog_snapshot(&ctx, &root), before, "the old catalog");
    assert_eq!(count(&ctx, "commits"), commits, "no commit backfill");
    assert!(
        !root.join(".codescout/derived.db").exists(),
        "no derived index is made"
    );
}

/// In an umbrella, a member that has not opted in is left out of the old phase and named in
/// `old_phase_skipped` with what to do; the opted-in member is indexed as before. An umbrella
/// none of whose members has opted in is refused, naming them.
// mutation: index the members that have not opted in; leave the all-unopted refusal out.
#[tokio::test]
async fn an_umbrella_reindex_skips_the_members_that_have_not_opted_in_and_refuses_when_none_has() {
    let (_tmp, root, ctx) = mixed_umbrella(&[(ALPHA, ALPHA_TEXT)]);
    let sibling = root.parent().unwrap().join("sibling");

    let out = reindex(&ctx, "umbrella").await;

    assert!(
        has_row(&ctx, &root, ALPHA),
        "the opted-in member is indexed"
    );
    assert!(
        !has_row(&ctx, &sibling, "docs/sibling.md"),
        "the member that has not opted in is not: {out}"
    );
    let skipped = out["old_phase_skipped"].as_array().expect("named");
    assert_eq!(skipped.len(), 1, "{out}");
    assert_eq!(skipped[0]["checkout"], "sibling", "{out}");
    let reason = skipped[0]["reason"].as_str().unwrap();
    assert!(
        reason.contains(IGNORE_LINE) && !reason.contains('\n'),
        "{reason}"
    );
    assert!(!skipped[0].to_string().contains(root.to_str().unwrap()));
    // The commit backfill is skipped for it too: nothing is written to the old catalog.
    let commits_of = |dir: &Path| -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row(
                "SELECT count(*) FROM commits WHERE git_root LIKE ?1",
                [format!("{}%", dir.display())],
                |r| r.get(0),
            )
            .unwrap()
    };
    assert_eq!(
        commits_of(&sibling),
        0,
        "no commit backfill for the sibling"
    );
    assert!(commits_of(&root) > 0, "the opted-in member is backfilled");

    let tmp = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(tmp.path()).unwrap();
    let (a, b) = (base.join("a"), base.join("b"));
    committed_checkout(&a, &[(ALPHA, ALPHA_TEXT)]);
    committed_checkout(&b, &[("docs/b.md", "# B\n")]);
    let project = CurrentProject {
        umbrella: Some("u".into()),
        ..plain(&a)
    };
    let umbrella = Umbrella {
        name: "u".into(),
        members: vec![a.clone(), b.clone()],
    };
    let ctx = session(project, vec![umbrella]);
    let err = super::reindex::call(&ctx, json!({"scope": "umbrella"}))
        .await
        .expect_err("no member has opted in");
    let msg = err
        .downcast::<super::LibrarianRecoverableError>()
        .unwrap()
        .message;
    assert!(msg.contains("`a`") && msg.contains("`b`"), "{msg}");
    assert!(msg.contains(IGNORE_LINE) && !msg.contains('\n'), "{msg}");
    assert_eq!(count(&ctx, "artifact"), 0);
}
