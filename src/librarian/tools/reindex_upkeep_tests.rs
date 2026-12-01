//! `reindex` runs no old phase. It refuses when no target has opted in, backfills the `commits`
//! of each opted-in target, runs the derived phase when an embedder is configured, and writes no
//! `artifact` row, whether or not the checkout once kept its old-catalog rows. A target that has
//! not opted in is refused, or left out when others have opted in (E7e-1). `force` is accepted and
//! changes nothing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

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
    catalog_snapshot, indexed_row, mixed_umbrella, plain, rows_kept_umbrella,
};
use crate::librarian::workspace::{Root, Umbrella};

const ALPHA: &str = "docs/alpha.md";
const ALPHA_TEXT: &str = "---\nkind: spec\ntitle: Alpha\nstatus: draft\n---\n\n# Alpha\n\nalpha\n";
/// A file written after the commit: `reindex` makes no row for it.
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
        .with_embedding(Arc::new(EmbeddingService::new(CountingEmbedder::new(4))))
        .with_derived_vectors(Arc::new(InMemoryDerivedFactory::new(store)))
        .build()
}

/// An opted-in checkout holding `ALPHA` (committed) and `NEW` (on disk), a session in it with
/// no embedder and an empty old catalog. With `kept` the checkout sits in an umbrella whose other
/// member has no git repository (`rows_kept_umbrella`), the shape that once kept old-catalog rows.
fn bare(kept: bool) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(&[(ALPHA, ALPHA_TEXT)]);
    std::fs::write(root.join(NEW), NEW_TEXT).unwrap();
    let umbrellas = if kept {
        rows_kept_umbrella(&root)
    } else {
        vec![]
    };
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_umbrellas(umbrellas)
        .with_current_project(Arc::new(plain(&root)))
        .build();
    (tmp, root, ctx)
}

/// A reindex of an opted-in checkout with no embedder backfills the commits, runs no derived
/// phase and writes no `artifact` row, whether or not the checkout keeps old-catalog rows.
// mutation: make `reindex` write an `artifact` row for a checkout that keeps its rows.
#[tokio::test]
async fn a_reindex_with_no_embedder_backfills_commits_and_writes_no_row() {
    for kept in [true, false] {
        let (_tmp, root, ctx) = bare(kept);
        let out = reindex(&ctx, "project").await;
        assert_eq!(count(&ctx, "artifact"), 0, "kept={kept}: {out}");
        assert!(count(&ctx, "commits") > 0, "kept={kept}: backfilled: {out}");
        assert_eq!(out["backfill_error_count"], json!(0), "kept={kept}: {out}");
        assert!(out.get("derived_embed").is_none(), "kept={kept}: {out}");
        assert!(
            !root.join(".codescout/derived.db").exists(),
            "kept={kept}: no derived index is made"
        );
    }
}

/// With an embedder and a derived store the derived phase runs and holds the new file; the old
/// catalog gets no row and the answer carries none of the old phase's counters.
#[tokio::test]
async fn a_reindex_with_an_embedder_runs_the_derived_phase_and_writes_no_row() {
    let (_tmp, root) = opted_in(&[(ALPHA, ALPHA_TEXT)]);
    std::fs::write(root.join(NEW), NEW_TEXT).unwrap();
    let ctx = session(plain(&root), rows_kept_umbrella(&root));

    let out = reindex(&ctx, "project").await;

    assert_eq!(count(&ctx, "artifact"), 0, "{out}");
    for gone in [
        "added",
        "updated",
        "removed",
        "embedded",
        "old_phase_skipped",
    ] {
        assert!(
            out.get(gone).is_none(),
            "`{gone}` is an old-phase field: {out}"
        );
    }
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

/// `force` is accepted and changes nothing: the answer and the old catalog, rows it holds
/// included, are those of the call without it.
// mutation: reject an argument the schema does not list; let `force` re-walk.
#[tokio::test]
async fn force_is_accepted_and_changes_nothing() {
    let (_tmp, root, ctx) = bare(true);
    artifact::insert_new(&ctx.catalog.lock(), &indexed_row(&root, ALPHA)).unwrap();
    let plain_out = reindex(&ctx, "project").await;
    let before = catalog_snapshot(&ctx, &root);
    let commits = count(&ctx, "commits");

    let out = super::reindex::call(&ctx, json!({"scope": "project", "force": true}))
        .await
        .expect("force is accepted");

    assert_eq!(count(&ctx, "artifact"), 1, "the seeded row only: {out}");
    assert_eq!(catalog_snapshot(&ctx, &root), before);
    assert_eq!(count(&ctx, "commits"), commits);
    assert_eq!(out["scope"], plain_out["scope"]);
    assert_eq!(out["targets"], plain_out["targets"]);
    assert_eq!(out["backfill_error_count"], json!(0), "{out}");
}

/// A target with no git repository has no checkout to opt in: the reindex refuses it as not a
/// git repository with one `git init` clause (E7e-1), and writes no row.
#[tokio::test]
async fn a_target_with_no_git_repository_is_refused_as_not_a_git_repository() {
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
        .build();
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
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// E7e-1 Task 3 (R2): `reindex` of a checkout that has not opted in refuses, with a recoverable
/// one-line refusal naming the line to commit and no path, and writes nothing: the old catalog is
/// byte-identical, the commit backfill writes no `commits` row, and no derived index is made.
// mutation: drop the refusal; let the backfill run for a checkout that has not opted in.
#[tokio::test]
async fn reindex_on_a_checkout_that_has_not_opted_in_refuses_and_writes_nothing() {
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

    assert_eq!(count(&ctx, "artifact"), 1, "only the seeded row");
    assert_eq!(catalog_snapshot(&ctx, &root), before, "the old catalog");
    assert_eq!(count(&ctx, "commits"), commits, "no commit backfill");
    assert!(
        !root.join(".codescout/derived.db").exists(),
        "no derived index is made"
    );
}

/// In an umbrella, a member that has not opted in is left out (no commit backfill, nothing
/// written for it) while the opted-in member is backfilled; an umbrella none of whose members
/// has opted in is refused, naming them.
// mutation: backfill the members that have not opted in; leave the all-unopted refusal out.
#[tokio::test]
async fn an_umbrella_reindex_backfills_the_opted_in_members_and_refuses_when_none_has() {
    let (_tmp, root, ctx) = mixed_umbrella(&[(ALPHA, ALPHA_TEXT)]);
    let sibling = root.parent().unwrap().join("sibling");

    let out = reindex(&ctx, "umbrella").await;

    assert_eq!(count(&ctx, "artifact"), 0, "no row for any member: {out}");
    assert!(out.get("old_phase_skipped").is_none(), "{out}");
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

/// In an umbrella whose every member has opted in, `reindex` at scope umbrella backfills each
/// member's commits and writes no row; at scope project only the session's checkout is backfilled.
#[tokio::test]
async fn a_fully_opted_in_umbrella_is_backfilled_per_member_and_writes_no_row() {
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
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: a.clone(),
        })
        .with_umbrellas(vec![umbrella])
        .with_current_project(Arc::new(project))
        .build();
    let commits_of = |dir: &Path| -> i64 {
        ctx.catalog
            .lock()
            .conn
            .query_row(
                "SELECT count(*) FROM commits WHERE git_root = ?1",
                [crate::util::fs::RepoPath::from(dir).into_string()],
                |r| r.get(0),
            )
            .unwrap()
    };

    let out = reindex(&ctx, "project").await;
    assert!(commits_of(&a) > 0 && commits_of(&b) == 0, "{out}");

    let out = reindex(&ctx, "umbrella").await;
    assert!(commits_of(&a) > 0 && commits_of(&b) > 0, "{out}");
    assert_eq!(count(&ctx, "artifact"), 0, "{out}");
}
