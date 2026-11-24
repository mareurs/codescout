//! The derived arm of `doc(delete)` (E6a Task 3): on an opted-in checkout the call resolves its key
//! over the derived index, removes the file in the session's own checkout, removes the old catalog's
//! row only at that same path (with its cascade and its vectors), and never touches the main
//! checkout's row from a linked worktree.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, Tool, ToolContext};
use crate::librarian::artifact_store::test_support::InMemoryArtifactStore;
use crate::librarian::artifact_store::ArtifactVectorStore;
use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::entry_cite::{self, EntryCiteRow};
use crate::librarian::catalog::events::{self, TestEventRowBuilder};
use crate::librarian::catalog::links::{self, LinkRow};
use crate::librarian::catalog::observations::{self, ObservationRow};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    break_derived_index, catalog_snapshot, derived_ctx, id_at, old_arm_legs, plain,
    BROKEN_INDEX_REFUSAL,
};

fn spec_text(title: &str) -> String {
    format!("---\nkind: spec\ntitle: {title}\nstatus: draft\n---\n\n# {title}\n\ncontent\n")
}

const ALPHA: &str = "docs/alpha.md";
const BETA: &str = "docs/beta.md";

/// The old catalog's row of `rel` under `root`, as `create` or the indexer would have made it.
fn row(root: &Path, rel: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .with_kind("spec")
        .with_status("active")
        .with_title("Old title")
        .with_file_sha256("stale")
        .with_updated_at(1)
        .build()
}

async fn delete(ctx: &ToolContext, id: &str, force: bool) -> anyhow::Result<Value> {
    let mut args = json!({"action": "delete", "id": id});
    if force {
        args["force"] = json!(true);
    }
    Artifact.call(ctx, args).await
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the delete must be refused"))
}

fn count(ctx: &ToolContext, table: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn old_row(ctx: &ToolContext, root: &Path, rel: &str) -> Option<ArtifactRow> {
    artifact::get(&ctx.catalog.lock(), &id_at(root, rel)).unwrap()
}

/// Everything the old catalog keeps about the document with id `id`: augmentation, events, links
/// both ways, observations and outgoing entry citations (by `slug`).
fn give_history(ctx: &ToolContext, id: &str, slug: &str, other: &str) {
    let cat = ctx.catalog.lock();
    cat.conn
        .execute("UPDATE artifact SET slug = ?2 WHERE id = ?1", [id, slug])
        .unwrap();
    augmentation::upsert(
        &cat,
        &AugmentationRow {
            artifact_id: id.into(),
            prompt: "p".into(),
            params: r#"{"note":"kept"}"#.into(),
            last_refreshed_at: None,
            refresh_count: 0,
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            render_template: None,
            params_schema: None,
            append_mode: false,
            history_cap: None,
            entry_collection: None,
            refreshed_at_commit: None,
        },
    )
    .unwrap();
    events::insert(&cat, &TestEventRowBuilder::new(id, "note").build()).unwrap();
    for (src, dst) in [(id, other), (other, id)] {
        links::insert(
            &cat,
            &LinkRow {
                src_id: src.into(),
                dst_id: dst.into(),
                rel: "implements".into(),
                created_at: 1,
            },
        )
        .unwrap();
    }
    observations::insert(
        &cat,
        &ObservationRow {
            id: None,
            artifact_id: id.into(),
            text: "seen".into(),
            source: None,
            created_at: 1,
        },
    )
    .unwrap();
    entry_cite::insert_with(
        &cat.conn,
        &EntryCiteRow {
            src_slug: slug.into(),
            src_local: "W-1".into(),
            dst_ref: "elsewhere:X-1".into(),
            rel: "cites".into(),
            origin: "write".into(),
            created_at: 1,
        },
    )
    .unwrap();
}

/// What the old catalog holds about `id`, as the numbers a cascade changes.
fn history_of(ctx: &ToolContext, id: &str, slug: &str) -> Value {
    let cat = ctx.catalog.lock();
    json!({
        "row": artifact::get(&cat, id).unwrap().is_some(),
        "augmentation": augmentation::get(&cat, id).unwrap().is_some(),
        "events": count_events(&cat, id),
        "links_out": links::outgoing(&cat, id).unwrap().len(),
        "links_in": links::incoming(&cat, id).unwrap().len(),
        "observations": observations::list_for_artifact(&cat, id).unwrap().len(),
        "entry_cite_out": entry_cite::outgoing(&cat, slug).unwrap().len(),
    })
}

fn count_events(cat: &Catalog, id: &str) -> i64 {
    cat.conn
        .query_row(
            "SELECT count(*) FROM events WHERE artifact_id = ?1",
            [id],
            |r| r.get(0),
        )
        .unwrap()
}

/// `history_of` for a document whose row and cascade are gone.
fn no_history() -> Value {
    json!({"row": false, "augmentation": false, "events": 0, "links_out": 0,
           "links_in": 0, "observations": 0, "entry_cite_out": 0})
}

/// Two chunk vectors under `id`.
async fn vectors(store: &InMemoryArtifactStore, id: &str) {
    for chunk in ["c1", "c2"] {
        store
            .upsert("p", &format!("{id}-{chunk}"), id, &[1.0, 0.0])
            .await
            .unwrap();
    }
}

/// R6: a delete by key (bare or bracketed) removes the file and names the document by `key` and
/// `rel_path`, never by an absolute path; an old row is not needed.
#[tokio::test]
async fn delete_by_key_removes_the_file_and_names_key_and_rel_path() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    let out = delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(
        out,
        json!({"key": "alpha", "rel_path": ALPHA, "deleted": true, "vectors_deleted": false}),
        "{out}"
    );
    assert!(!root.join(ALPHA).exists(), "the file is gone");
    assert!(root.join(BETA).exists(), "the other file stays");
    assert!(!out.to_string().contains(&root.display().to_string()));

    let out = delete(&ctx, "[[beta]]", true).await.unwrap();
    assert_eq!(out["key"], json!("beta"), "{out}");
    assert_eq!(out["rel_path"], json!(BETA), "{out}");
    assert!(!root.join(BETA).exists());
}

/// A hex id the index holds names the same document as its key does.
#[tokio::test]
async fn delete_by_hex_id_resolves_over_the_index() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let out = delete(&ctx, &id_at(&root, ALPHA), true).await.unwrap();
    assert_eq!(out["key"], json!("alpha"), "{out}");
    assert_eq!(out["rel_path"], json!(ALPHA), "{out}");
    assert!(
        out.get("id").is_none(),
        "a keyed document drops `id`: {out}"
    );
    assert!(!root.join(ALPHA).exists());
}

/// A document whose file name gives no key is named by `rel_path` and by `id`, the handle the next
/// call can address it by; `key` is null.
#[tokio::test]
async fn a_keyless_document_is_named_by_rel_path_and_id() {
    let rel = "docs/Spec Notes.md";
    let text = spec_text("Notes");
    let (_tmp, root) = opted_in(&[(rel, text.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let hex = id_at(&root, rel);

    let dry = delete(&ctx, &hex, false).await.unwrap();
    assert_eq!(dry["rel_path"], json!(rel), "{dry}");
    assert_eq!(dry["id"], json!(hex), "{dry}");
    assert!(
        dry["hint"].as_str().unwrap().contains(&hex),
        "the hint names the handle that works: {dry}"
    );

    let out = delete(&ctx, &hex, true).await.unwrap();
    assert_eq!(
        out,
        json!({"key": null, "rel_path": rel, "id": hex, "deleted": true,
               "vectors_deleted": false}),
        "{out}"
    );
    assert!(!root.join(rel).exists());
}

/// R6: the old row whose `abs_path` is the file goes with its whole cascade, and its vectors go
/// (only its own); the row, history and vectors of another document stay.
#[tokio::test]
async fn delete_removes_the_old_row_and_its_cascade_at_the_same_path() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let store = Arc::new(InMemoryArtifactStore::default());
    let (a, b) = (id_at(&root, ALPHA), id_at(&root, BETA));
    vectors(&store, &a).await;
    vectors(&store, &b).await;
    let mut ctx = derived_ctx(plain(&root), &[row(&root, ALPHA), row(&root, BETA)]);
    ctx.artifact_store = Some(store.clone());
    give_history(&ctx, &a, "alpha-slug", &b);
    events::insert(
        &ctx.catalog.lock(),
        &TestEventRowBuilder::new(&b, "note").build(),
    )
    .unwrap();
    let mut beta_expected = history_of(&ctx, &b, "beta-slug");
    // The links between the two documents are rows of both: they go with the deleted one.
    beta_expected["links_out"] = json!(0);
    beta_expected["links_in"] = json!(0);

    let out = delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(
        out,
        json!({"key": "alpha", "rel_path": ALPHA, "deleted": true, "vectors_deleted": true}),
        "{out}"
    );
    assert!(!root.join(ALPHA).exists());
    assert_eq!(
        history_of(&ctx, &a, "alpha-slug"),
        no_history(),
        "the cascade"
    );
    assert_eq!(store.chunks_under(&a), 0, "its vectors");
    assert_eq!(store.chunks_under(&b), 2, "another document's vectors");
    assert_eq!(count(&ctx, "artifact"), 1);
    assert!(old_row(&ctx, &root, BETA).is_some());
    assert_eq!(
        history_of(&ctx, &b, "beta-slug"),
        beta_expected,
        "another document's history (but the links to the deleted one)"
    );
}

/// R6: no old row at the path is a success: the file goes, nothing in the old catalog changes, and
/// no vector is asked for.
#[tokio::test]
async fn delete_with_no_old_row_succeeds() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let store = Arc::new(InMemoryArtifactStore::default());
    vectors(&store, &id_at(&root, BETA)).await;
    let mut ctx = derived_ctx(plain(&root), &[row(&root, BETA)]);
    ctx.artifact_store = Some(store.clone());

    let out = delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(out["deleted"], json!(true), "{out}");
    assert_eq!(
        out["vectors_deleted"],
        json!(false),
        "no row, no vectors asked: {out}"
    );
    assert!(!root.join(ALPHA).exists());
    assert_eq!(count(&ctx, "artifact"), 1, "the other row stays");
    assert_eq!(store.chunks_under(&id_at(&root, BETA)), 2);
}

/// Review Focus 4: a worktree session's delete removes the worktree's file; the main checkout's
/// file, row, events, params, links and vectors stay. The vectors that stay are those of the main
/// path's id, which is the id `old_id` names in a worktree.
#[tokio::test]
async fn delete_in_a_worktree_leaves_the_main_row_its_events_params_and_vectors() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, alpha.as_str()), (BETA, "# Beta\n")]);
    let store = Arc::new(InMemoryArtifactStore::default());
    let (a, b) = (id_at(&main, ALPHA), id_at(&main, BETA));
    vectors(&store, &a).await;
    let mut ctx = derived_ctx(project, &[row(&main, ALPHA), row(&main, BETA)]);
    ctx.artifact_store = Some(store.clone());
    give_history(&ctx, &a, "alpha-slug", &b);
    let main_file = std::fs::read(main.join(ALPHA)).unwrap();
    let main_row = old_row(&ctx, &main, ALPHA);
    let main_history = history_of(&ctx, &a, "alpha-slug");
    assert_eq!(main_history["events"], json!(1), "precondition");

    // The preview reads the worktree's own path: the main row's cascades are not reported.
    let dry = delete(&ctx, "alpha", false).await.unwrap();
    assert_eq!(dry["old_catalog_row"], json!(false), "{dry}");
    assert_eq!(dry["cascades"]["has_events"], json!(false), "{dry}");
    assert_eq!(dry["cascades"]["links_out"], json!(0), "{dry}");
    for text in ["alpha".to_string(), id_at(&main, ALPHA)] {
        // Restore the worktree file for the second round.
        if !wt.join(ALPHA).exists() {
            std::fs::write(wt.join(ALPHA), &alpha).unwrap();
        }
        let out = delete(&ctx, &text, true).await.unwrap();
        assert_eq!(
            out,
            json!({"key": "alpha", "rel_path": ALPHA, "deleted": true, "vectors_deleted": false}),
            "{text}: {out}"
        );
        assert!(!wt.join(ALPHA).exists(), "{text}: the worktree's file");
        assert_eq!(
            std::fs::read(main.join(ALPHA)).unwrap(),
            main_file,
            "{text}: main file"
        );
        assert_eq!(
            old_row(&ctx, &main, ALPHA),
            main_row,
            "{text}: the main row"
        );
        assert_eq!(
            history_of(&ctx, &a, "alpha-slug"),
            main_history,
            "{text}: its history"
        );
        assert_eq!(store.chunks_under(&a), 2, "{text}: the main row's vectors");
        assert_eq!(count(&ctx, "artifact"), 2, "{text}");
    }
}

/// R3, R6: a shadow row left by an earlier fork has the worktree's path, so the worktree delete
/// removes it, its cascade and its vectors; the main row, its history and its vectors stay.
#[tokio::test]
async fn delete_in_a_worktree_removes_a_shadow_row_at_the_worktree_path() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, alpha.as_str()), (BETA, "# Beta\n")]);
    let store = Arc::new(InMemoryArtifactStore::default());
    let (main_id, shadow_id) = (id_at(&main, ALPHA), id_at(&wt, ALPHA));
    vectors(&store, &main_id).await;
    vectors(&store, &shadow_id).await;
    let mut ctx = derived_ctx(
        project,
        &[row(&main, ALPHA), row(&wt, ALPHA), row(&main, BETA)],
    );
    ctx.artifact_store = Some(store.clone());
    give_history(&ctx, &main_id, "main-slug", &id_at(&main, BETA));
    give_history(&ctx, &shadow_id, "shadow-slug", &id_at(&main, BETA));
    let main_row = old_row(&ctx, &main, ALPHA);
    let main_history = history_of(&ctx, &main_id, "main-slug");

    let out = delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(out["vectors_deleted"], json!(true), "{out}");
    assert!(!wt.join(ALPHA).exists());
    assert!(main.join(ALPHA).exists());

    assert!(old_row(&ctx, &wt, ALPHA).is_none(), "the shadow row");
    assert_eq!(
        history_of(&ctx, &shadow_id, "shadow-slug"),
        no_history(),
        "the shadow's cascade"
    );
    assert_eq!(store.chunks_under(&shadow_id), 0, "the shadow's vectors");
    assert_eq!(old_row(&ctx, &main, ALPHA), main_row, "the main row");
    assert_eq!(history_of(&ctx, &main_id, "main-slug"), main_history);
    assert_eq!(store.chunks_under(&main_id), 2, "the main row's vectors");
    assert_eq!(count(&ctx, "artifact"), 2);
}

/// A dry run (no `force`) reports the cascades of the row it would remove, or says none exist,
/// deletes nothing and names no absolute path.
#[tokio::test]
async fn a_dry_run_reports_the_cascades_that_exist_and_deletes_nothing() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let store = Arc::new(InMemoryArtifactStore::default());
    let a = id_at(&root, ALPHA);
    vectors(&store, &a).await;
    let mut ctx = derived_ctx(plain(&root), &[row(&root, ALPHA)]);
    ctx.artifact_store = Some(store.clone());
    give_history(&ctx, &a, "alpha-slug", &id_at(&root, ALPHA));
    let before = history_of(&ctx, &a, "alpha-slug");

    let dry = delete(&ctx, "alpha", false).await.unwrap();
    assert_eq!(dry["dry_run"], json!(true), "{dry}");
    assert_eq!(dry["deleted"], json!(false), "{dry}");
    assert_eq!(dry["key"], json!("alpha"), "{dry}");
    assert_eq!(dry["rel_path"], json!(ALPHA), "{dry}");
    assert_eq!(dry["old_catalog_row"], json!(true), "{dry}");
    assert_eq!(dry["cascades"]["augmentation"], json!(true), "{dry}");
    assert_eq!(dry["cascades"]["has_events"], json!(true), "{dry}");
    assert_eq!(dry["cascades"]["links_out"], json!(1), "{dry}");
    assert_eq!(dry["cascades"]["links_in"], json!(1), "{dry}");
    assert_eq!(dry["cascades"]["observations"], json!(1), "{dry}");
    assert_eq!(dry["cascades"]["entry_cite_out"], json!(1), "{dry}");
    assert_eq!(
        dry["cascades"]["entry_cite_out_unrebuildable"],
        json!(1),
        "{dry}"
    );
    assert_eq!(dry["file_git_state"], json!("committed_clean"), "{dry}");
    assert!(
        dry["hint"].as_str().unwrap().contains("id=\"alpha\""),
        "the hint repeats the call with force: {dry}"
    );
    assert!(
        !dry.to_string().contains(&tmp.path().display().to_string()),
        "{dry}"
    );
    assert!(!dry.to_string().contains("abs_path"), "{dry}");

    // No old row: the cascades are all empty and the preview says so.
    let none = delete(&ctx, "beta", false).await.unwrap();
    assert_eq!(none["old_catalog_row"], json!(false), "{none}");
    assert_eq!(
        none["cascades"],
        json!({"augmentation": false, "links_out": 0, "links_in": 0, "observations": 0,
               "has_events": false, "entry_cite_out": 0, "entry_cite_out_unrebuildable": 0}),
        "{none}"
    );

    assert!(
        root.join(ALPHA).exists() && root.join(BETA).exists(),
        "no file went"
    );
    assert_eq!(
        history_of(&ctx, &a, "alpha-slug"),
        before,
        "no row or history went"
    );
    assert_eq!(store.chunks_under(&a), 2, "no vector went");
}

/// A directory is not a document, and a file outside the managed roots is not the derived arm's:
/// the hex id of a directory the checkout holds, and of a row outside every managed root, are
/// refused (the second by the old arm, unchanged) and nothing goes.
#[tokio::test]
async fn delete_refuses_a_file_outside_the_managed_roots_and_a_directory() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let outside = tempfile::tempdir().unwrap();
    let outside_file = outside.path().join("elsewhere.md");
    std::fs::write(&outside_file, "# Elsewhere\n").unwrap();
    let outside_row = TestArtifactRowBuilder::new("eeee11112222ffff")
        .with_abs_path(outside_file.clone())
        .with_kind("spec")
        .build();

    // The directory by the id of its path, with and without a row naming it.
    for with_row in [true, false] {
        let rows = if with_row {
            vec![row(&root, "docs")]
        } else {
            vec![]
        };
        let ctx = derived_ctx(plain(&root), &rows);
        for force in [false, true] {
            let result = delete(&ctx, &id_at(&root, "docs"), force).await;
            result.expect_err("a directory is not deleted");
            assert!(root.join("docs").is_dir(), "row {with_row}, force {force}");
            assert!(root.join(ALPHA).exists());
        }
    }

    // A row outside every managed root: the old arm's refusal, the file stays.
    let ctx = derived_ctx(plain(&root), &[outside_row]);
    for force in [false, true] {
        let msg = refusal(delete(&ctx, "eeee11112222ffff", force).await);
        assert!(msg.contains("outside every managed root"), "{msg}");
        assert!(outside_file.exists());
    }
}

/// A document behind a link out of the repository is not a document of the index, so the key is
/// refused and the file behind the link survives (the guard on the target's own parent is pinned in
/// `delete.rs`, where a target can be built by hand).
#[cfg(unix)]
#[tokio::test]
async fn a_document_behind_a_link_out_of_the_repository_is_not_deleted() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[("docs/sub/alpha.md", alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("alpha.md"), &alpha).unwrap();
    std::fs::remove_dir_all(root.join("docs/sub")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("docs/sub")).unwrap();

    for force in [false, true] {
        let msg = refusal(delete(&ctx, "alpha", force).await);
        assert!(
            !msg.contains(&outside.path().display().to_string()),
            "names a path: {msg}"
        );
        assert!(outside.path().join("alpha.md").exists(), "force {force}");
    }
}

/// R1: a derived index that cannot be read refuses the delete and never falls back to the old
/// arm: the file, the old row and the vectors stay.
#[tokio::test]
async fn a_broken_index_refuses_the_delete_and_keeps_the_file() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let store = Arc::new(InMemoryArtifactStore::default());
    let a = id_at(&root, ALPHA);
    vectors(&store, &a).await;
    let mut ctx = derived_ctx(plain(&root), &[row(&root, ALPHA)]);
    ctx.artifact_store = Some(store.clone());
    let before = std::fs::read(root.join(ALPHA)).unwrap();
    break_derived_index(&root);

    for text in ["alpha".to_string(), a.clone()] {
        for force in [false, true] {
            let msg = refusal(delete(&ctx, &text, force).await);
            assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{text} {force}: {msg}");
        }
    }
    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), before);
    assert!(old_row(&ctx, &root, ALPHA).is_some());
    assert_eq!(store.chunks_under(&a), 2);
}

/// E4a-R10: no refusal of the derived arm names an absolute path or `reindex`.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let (tmp, main, wt, project) = linked_worktree(&[
        ("docs/solo.md", "# Solo\n"),
        ("docs/a/x.md", "# A\n"),
        ("docs/b/x.md", "# B\n"),
        ("docs/gone.md", "# Gone\n"),
    ]);
    std::fs::remove_file(wt.join("docs/gone.md")).unwrap();
    let ctx = derived_ctx(project, &[]);

    let mut texts = Vec::new();
    for id in ["x", "nothing-has-this", "0123456789abcdef", "gone"] {
        for force in [false, true] {
            texts.push(refusal(delete(&ctx, id, force).await));
        }
    }
    // A broken index.
    let (_tmp2, broken_root) = opted_in(&[("docs/solo.md", "# Solo\n")]);
    let broken = derived_ctx(plain(&broken_root), &[]);
    break_derived_index(&broken_root);
    texts.push(refusal(delete(&broken, "solo", true).await));
    // The documents the refusals were about are all still there.
    assert!(wt.join("docs/solo.md").exists() && wt.join("docs/a/x.md").exists());

    for msg in texts {
        assert!(!msg.contains("reindex"), "{msg}");
        for path in [
            tmp.path(),
            main.as_path(),
            wt.as_path(),
            broken_root.as_path(),
        ] {
            assert!(
                !msg.contains(&path.display().to_string()),
                "names a path: {msg}"
            );
        }
        assert!(!msg.contains("/tmp") && !msg.contains("/dev/shm"), "{msg}");
    }
}

/// The derived arm leaves no ghost: the next call by key refuses (the index drops the document
/// when it next opens fresh), and only the row at the target's own path went from the old catalog.
#[tokio::test]
async fn a_deleted_document_is_not_found_by_key_afterwards() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let ctx = derived_ctx(plain(&root), &[row(&root, ALPHA), row(&root, BETA)]);
    assert_eq!(count(&ctx, "artifact"), 2);

    delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(
        count(&ctx, "artifact"),
        1,
        "only the row at the target's path went"
    );

    let get = Artifact
        .call(&ctx, json!({"action": "get", "id": "alpha"}))
        .await;
    let msg = refusal(get);
    assert!(msg.contains("alpha"), "{msg}");
    let again = refusal(delete(&ctx, "alpha", true).await);
    assert!(again.contains("alpha"), "{again}");
    assert!(root.join(BETA).exists());
    assert!(Artifact
        .call(&ctx, json!({"action": "get", "id": "beta"}))
        .await
        .is_ok());
}

/// R2: a hex id only the old catalog holds (a document the key space keeps out, with a row) runs
/// the old arm unchanged: its answer names `deleted_abs_path`, and its row and file go.
#[tokio::test]
async fn a_hex_id_the_index_does_not_hold_runs_the_old_arm() {
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        (
            "contrib/vendor.md",
            "---\nkind: spec\nstatus: draft\n---\n\n# Vendor\n",
        ),
        (ALPHA, spec_text("Alpha").as_str()),
    ]);
    let ctx = derived_ctx(plain(&root), &[row(&root, "contrib/vendor.md")]);
    let hex = id_at(&root, "contrib/vendor.md");

    let dry = delete(&ctx, &format!("  {hex} "), false).await.unwrap();
    assert_eq!(dry["id"], json!(hex), "{dry}");
    assert!(
        dry.get("would_delete_abs_path").is_some(),
        "the old dry run: {dry}"
    );

    let out = delete(&ctx, &format!("  {hex} "), true).await.unwrap();
    assert_eq!(out["deleted"], json!(true), "{out}");
    assert_eq!(out["id"], json!(hex), "{out}");
    assert!(
        out["deleted_abs_path"]
            .as_str()
            .unwrap()
            .ends_with("contrib/vendor.md"),
        "{out}"
    );
    assert!(!root.join("contrib/vendor.md").exists());
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// A checkout that has not opted in, and an opted-in one with the rollback switch set, delete as
/// the old arm did, alike: the full answer (the hex id and the absolute path of the file), the old
/// row and its cascade gone, the vectors gone, equal catalogs; their dry runs differ only in the
/// sentence on where scan citations are rebuilt. A linked worktree with the switch set is refused
/// the main checkout's row.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_writes_exactly_as_before() {
    let alpha = spec_text("Alpha");
    let [not_opted, switch, worktree] =
        old_arm_legs(&[(ALPHA, alpha.as_str()), (BETA, "# Beta\n")]);

    let mut written = Vec::new();
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        let (a, b) = (id_at(root, ALPHA), id_at(root, BETA));
        ctx_vectors(ctx, &a).await;
        ctx_vectors(ctx, &b).await;
        give_history(ctx, &a, "alpha-slug", &b);

        // A key is the door's to resolve, from the old catalog's row; the id is what the old arm names.
        let dry = delete(ctx, &a, false).await.unwrap();
        assert_eq!(dry["id"], json!(a), "{label}: {dry}");
        assert_eq!(
            dry["would_delete_abs_path"],
            json!(root.join(ALPHA).display().to_string()),
            "{label}: {dry}"
        );
        assert!(
            dry.get("rel_path").is_none() && dry.get("old_catalog_row").is_none(),
            "{label}: {dry}"
        );

        let out = delete(ctx, &a, true).await.unwrap();
        assert_eq!(
            out,
            json!({"id": a, "deleted_abs_path": root.join(ALPHA).display().to_string(),
                   "deleted": true, "vectors_deleted": true}),
            "{label}: {out}"
        );
        assert!(!root.join(ALPHA).exists(), "{label}");
        assert_eq!(count(ctx, "artifact"), 1, "{label}");
        assert_eq!(count(ctx, "events"), 0, "{label}: the cascade");
        assert_eq!(ctx_chunks(ctx, &a).await, 0, "{label}");
        assert_eq!(ctx_chunks(ctx, &b).await, 2, "{label}");
        let masked = |v: &Value| {
            let mut v = v.clone();
            // The sentence on the scan citations names where each checkout rebuilds them from.
            if let Some(fields) = v.as_object_mut() {
                fields.remove("recoverable");
            }
            v.to_string()
                .replace(&a, "<alpha>")
                .replace(&root.display().to_string(), "<root>")
        };
        written.push((masked(&dry), masked(&out), catalog_snapshot(ctx, root)));
    }
    assert_eq!(written[0], written[1], "the two legs delete alike");

    let wt = worktree
        .ctx
        .current_project
        .as_deref()
        .unwrap()
        .git_root
        .clone();
    let msg = refusal(delete(&worktree.ctx, &id_at(&worktree.root, ALPHA), true).await);
    assert!(msg.contains("belongs to the main checkout"), "{msg}");
    assert!(worktree.root.join(ALPHA).exists() && wt.join(ALPHA).exists());
}

/// M-1: the old arm resolves its `id` on entry, so a key that reaches it unresolved (the gate
/// closed between the door and the verb, or a caller of `delete::call`) answers as the
/// door-resolved call does, never "unknown id".
#[tokio::test]
async fn delete_resolves_a_key_that_reaches_its_old_arm_unresolved() {
    let alpha = spec_text("Alpha");
    for leg in old_arm_legs(&[(ALPHA, alpha.as_str())]).iter().take(2) {
        let by_door = delete(&leg.ctx, "alpha", false).await.unwrap();
        let direct = super::delete::call(&leg.ctx, json!({"action": "delete", "id": "alpha"}))
            .await
            .unwrap_or_else(|e| panic!("{}: {e:#}", leg.label));
        assert_eq!(direct, by_door, "{}", leg.label);
        assert_eq!(
            by_door["id"],
            json!(id_at(&leg.root, ALPHA)),
            "{}",
            leg.label
        );
    }
}

/// Two chunk vectors under `id` in the context's vector store.
async fn ctx_vectors(ctx: &ToolContext, id: &str) {
    let store = ctx.artifact_store.as_ref().expect("a vector store");
    for chunk in ["c1", "c2"] {
        store
            .upsert("p", &format!("{id}-{chunk}"), id, &[1.0, 0.0])
            .await
            .unwrap();
    }
}

/// How many chunk vectors [`ctx_vectors`] stored under `id` are left.
async fn ctx_chunks(ctx: &ToolContext, id: &str) -> usize {
    let store = ctx.artifact_store.as_ref().expect("a vector store");
    store
        .knn(None, &[1.0, 0.0], 1000)
        .await
        .unwrap()
        .iter()
        .filter(|(chunk, _)| chunk.starts_with(&format!("{id}-")))
        .count()
}

/// E6b-R25, the stale-row repair: a committed document the working tree deleted, whose old row is
/// still at its path, is deleted again by key and by hex id. The row goes with its cascade and its
/// vectors, the answer says the file was already gone and names no absolute path, and the other
/// document's row, history and vectors stay. A dry run first drops nothing and names the row.
// mutation: answer `Write(refusal)` for every resolver refusal in `resolve_for_delete` (no `Gone`).
#[tokio::test]
async fn delete_of_a_document_deleted_from_the_working_tree_drops_its_row_and_vectors() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    for by in ["key", "hex"] {
        let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
        std::fs::remove_file(root.join(ALPHA)).unwrap();
        let store = Arc::new(InMemoryArtifactStore::default());
        let (a, b) = (id_at(&root, ALPHA), id_at(&root, BETA));
        vectors(&store, &a).await;
        vectors(&store, &b).await;
        let mut ctx = derived_ctx(plain(&root), &[row(&root, ALPHA), row(&root, BETA)]);
        ctx.artifact_store = Some(store.clone());
        give_history(&ctx, &a, "alpha-slug", &b);
        let id = if by == "key" {
            "alpha".to_string()
        } else {
            a.clone()
        };

        let dry = delete(&ctx, &id, false).await.unwrap();
        assert_eq!(dry["dry_run"], json!(true), "{by}: {dry}");
        assert_eq!(dry["file"], json!("already gone"), "{by}: {dry}");
        assert_eq!(dry["old_catalog_row"], json!(true), "{by}: {dry}");
        assert_eq!(dry["cascades"]["has_events"], json!(true), "{by}: {dry}");
        assert!(history_of(&ctx, &a, "alpha-slug")["row"] == json!(true));
        assert_eq!(store.chunks_under(&a), 2, "{by}: a dry run drops nothing");

        let out = delete(&ctx, &id, true).await.unwrap();
        assert_eq!(
            out,
            json!({"key": "alpha", "rel_path": ALPHA, "deleted": true,
                   "file": "already gone", "vectors_deleted": true}),
            "{by}: {out}"
        );
        assert!(!out.to_string().contains(&root.display().to_string()));
        assert_eq!(history_of(&ctx, &a, "alpha-slug"), no_history(), "{by}");
        assert_eq!(store.chunks_under(&a), 0, "{by}: its vectors");
        assert_eq!(
            store.chunks_under(&b),
            2,
            "{by}: another document's vectors"
        );
        assert!(old_row(&ctx, &root, BETA).is_some(), "{by}");
        assert!(root.join(BETA).exists(), "{by}");
    }
}

/// E6b-R25: a document whose working-tree file is gone and whose path holds no old row has nothing
/// to delete: by key and by hex, dry run and force, the call is refused, names the file by its
/// `rel_path`, and writes nothing.
// mutation: answer `{"deleted": false}` instead of refusing when `call_gone` finds no row.
#[tokio::test]
async fn delete_of_a_gone_document_with_no_row_refuses_and_writes_nothing() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    std::fs::remove_file(root.join(ALPHA)).unwrap();
    let ctx = derived_ctx(plain(&root), &[row(&root, BETA)]);
    let before = catalog_snapshot(&ctx, &root);

    for id in ["alpha".to_string(), id_at(&root, ALPHA)] {
        for force in [false, true] {
            let err = delete(&ctx, &id, force)
                .await
                .expect_err("nothing to delete");
            let rec = err
                .downcast_ref::<super::LibrarianRecoverableError>()
                .unwrap_or_else(|| panic!("{id}: not recoverable: {err:#}"));
            if id == "alpha" {
                assert_eq!(
                    rec.message,
                    format!(
                        "`id`: the file `{ALPHA}` is deleted in this checkout's working tree, and \
                         the old catalog has no row at its path, so there is nothing to delete"
                    ),
                    "{id} {force}"
                );
            } else {
                // A hex id with no row names nothing the index or the old catalog holds: the
                // resolver's refusal, unchanged.
                assert!(
                    rec.message.contains("not among this checkout"),
                    "{}",
                    rec.message
                );
            }
            assert!(!rec.message.contains(&root.display().to_string()));
        }
    }
    assert_eq!(catalog_snapshot(&ctx, &root), before, "nothing is written");
    assert!(root.join(BETA).exists());
}

/// E6b final review m-C: the retry the failed-catalog-delete text names reaches the row. An
/// uncommitted document whose file is gone and whose row is still at its path (the state a delete
/// whose catalog write failed leaves): a retry by key is refused, because the index no longer lists
/// the file and git never held it, while a retry by the row's hex id drops the row.
// mutation: answer `Write(refusal)` for a hex id in `resolve_for_delete` (no `Gone` by hex).
#[tokio::test]
async fn an_uncommitted_document_whose_file_is_gone_is_reached_by_its_row_id() {
    let beta = spec_text("Beta");
    let (_tmp, root) = opted_in(&[(BETA, beta.as_str())]);
    std::fs::write(root.join(ALPHA), spec_text("Alpha")).unwrap();
    let ctx = derived_ctx(plain(&root), &[row(&root, ALPHA), row(&root, BETA)]);
    let seen = delete(&ctx, "alpha", false).await.unwrap();
    assert_eq!(
        seen["old_catalog_row"],
        json!(true),
        "precondition: the index holds the uncommitted file and its row: {seen}"
    );
    std::fs::remove_file(root.join(ALPHA)).unwrap();
    let a = id_at(&root, ALPHA);

    let by_key = refusal(delete(&ctx, "alpha", true).await);
    assert!(!by_key.contains(&root.display().to_string()), "{by_key}");
    assert!(
        old_row(&ctx, &root, ALPHA).is_some(),
        "a refused retry drops nothing"
    );

    let out = delete(&ctx, &a, true).await.unwrap();
    assert_eq!(out["deleted"], json!(true), "{out}");
    assert_eq!(out["file"], json!("already gone"), "{out}");
    assert!(old_row(&ctx, &root, ALPHA).is_none(), "the row is dropped");
    assert!(old_row(&ctx, &root, BETA).is_some());
}
