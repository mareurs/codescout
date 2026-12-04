//! `reindex` runs no old phase. It refuses when no target has opted in and runs the derived phase
//! when an embedder is configured. A target that has not opted in is refused, or left out when
//! others have opted in (E7e-1). `force` is accepted and changes nothing.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::{TestToolContextBuilder, ToolContext};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::guard::IGNORE_LINE;
use crate::librarian::derived::testkit::{committed_checkout, opted_in};
use crate::librarian::derived_vectors::test_support::{
    InMemoryDerivedFactory, InMemoryDerivedStore,
};
use crate::librarian::embedding::test_support::CountingEmbedder;
use crate::librarian::embedding::EmbeddingService;
use crate::librarian::tools::testfixture::{mixed_umbrella, plain, umbrella_with_a_missing_member};
use crate::librarian::workspace::{Root, Umbrella};

const ALPHA: &str = "docs/alpha.md";
const ALPHA_TEXT: &str = "---\nkind: spec\ntitle: Alpha\nstatus: draft\n---\n\n# Alpha\n\nalpha\n";
/// A file written after the commit.
const NEW: &str = "docs/new.md";
const NEW_TEXT: &str = "---\nkind: spec\ntitle: New\nstatus: draft\n---\n\n# New\n\nnew text\n";

async fn reindex(ctx: &ToolContext, scope: &str) -> Value {
    super::reindex::call(ctx, json!({"scope": scope}))
        .await
        .unwrap_or_else(|e| panic!("reindex scope={scope}: {e:#}"))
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
/// no embedder. With `kept` the checkout sits in an umbrella whose other member has no git
/// repository (`umbrella_with_a_missing_member`).
fn bare(kept: bool) -> (tempfile::TempDir, PathBuf, ToolContext) {
    let (tmp, root) = opted_in(&[(ALPHA, ALPHA_TEXT)]);
    std::fs::write(root.join(NEW), NEW_TEXT).unwrap();
    let umbrellas = if kept {
        umbrella_with_a_missing_member(&root)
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

/// A reindex of an opted-in checkout with no embedder runs no derived phase and no old one: the
/// answer carries no backfill or orphan counter and no derived index is made, in or out of an
/// umbrella.
// mutation: report a backfill or orphan counter again.
#[tokio::test]
async fn a_reindex_with_no_embedder_runs_no_derived_phase_and_no_old_one() {
    for kept in [true, false] {
        let (_tmp, root, ctx) = bare(kept);
        let out = reindex(&ctx, "project").await;
        for gone in ["backfill_error_count", "backfill_errors", "orphans_removed"] {
            assert!(out.get(gone).is_none(), "kept={kept}: `{gone}`: {out}");
        }
        assert!(out.get("derived_embed").is_none(), "kept={kept}: {out}");
        assert!(
            !root.join(".codescout/derived.db").exists(),
            "kept={kept}: no derived index is made"
        );
    }
}

/// With an embedder and a derived store the derived phase runs and holds the new file; the answer
/// carries none of the old phase's counters.
#[tokio::test]
async fn a_reindex_with_an_embedder_runs_the_derived_phase() {
    let (_tmp, root) = opted_in(&[(ALPHA, ALPHA_TEXT)]);
    std::fs::write(root.join(NEW), NEW_TEXT).unwrap();
    let ctx = session(plain(&root), umbrella_with_a_missing_member(&root));

    let out = reindex(&ctx, "project").await;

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

/// `force` is accepted and changes nothing: the answer is that of the call without it.
// mutation: reject an argument the schema does not list; let `force` re-walk.
#[tokio::test]
async fn force_is_accepted_and_changes_nothing() {
    let (_tmp, _root, ctx) = bare(true);
    let plain_out = reindex(&ctx, "project").await;

    let out = super::reindex::call(&ctx, json!({"scope": "project", "force": true}))
        .await
        .expect("force is accepted");

    assert_eq!(out["scope"], plain_out["scope"]);
    assert_eq!(out["targets"], plain_out["targets"]);
}

/// A target with no git repository has no checkout to opt in: the reindex refuses it as not a
/// git repository with one `git init` clause (E7e-1).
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
}

/// E7e-1 Task 3 (R2): `reindex` of a checkout that has not opted in refuses, with a recoverable
/// one-line refusal naming the line to commit and no path, and makes no derived index.
// mutation: drop the refusal.
#[tokio::test]
async fn reindex_on_a_checkout_that_has_not_opted_in_refuses_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    committed_checkout(&root, &[(ALPHA, ALPHA_TEXT)]);
    let ctx = session(plain(&root), vec![]);
    std::fs::write(root.join(NEW), NEW_TEXT).unwrap();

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

    assert!(
        !root.join(".codescout/derived.db").exists(),
        "no derived index is made"
    );
}

/// In an umbrella with a member that has not opted in, a reindex runs no old phase; an umbrella
/// none of whose members has opted in is refused, naming them.
// mutation: leave the all-unopted refusal out.
#[tokio::test]
async fn an_umbrella_reindex_is_refused_when_no_member_has_opted_in() {
    let (_tmp, _root, ctx) = mixed_umbrella(&[(ALPHA, ALPHA_TEXT)]);

    let out = reindex(&ctx, "umbrella").await;

    assert!(out.get("old_phase_skipped").is_none(), "{out}");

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
}
