//! The derived arm of `doc(delete)` (E6a Task 3): on an opted-in checkout the call resolves its key
//! over the derived index and removes the file in the session's own checkout. It writes nothing
//! else and no vector (E8-1a), in a worktree session too. A committed document whose file is
//! already gone has nothing left to delete (`call_gone`).

use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, Tool, ToolContext};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    break_derived_index, derived_ctx, id_at, plain, BROKEN_INDEX_REFUSAL,
};

fn spec_text(title: &str) -> String {
    format!("---\nkind: spec\ntitle: {title}\nstatus: draft\n---\n\n# {title}\n\ncontent\n")
}

const ALPHA: &str = "docs/alpha.md";
const BETA: &str = "docs/beta.md";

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

/// R6: a delete by key (bare or bracketed) removes the file and names the document by `key` and
/// `rel_path`, never by an absolute path.
#[tokio::test]
async fn delete_by_key_removes_the_file_and_names_key_and_rel_path() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    let out = delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(
        out,
        json!({"key": "alpha", "rel_path": ALPHA, "deleted": true}),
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

/// E8-1a: a forced delete removes the file and nothing else. The answer is exactly the file's
/// (`deleted: true`, no `old_catalog_row`, `cascades` or `vectors_deleted`), and the other document
/// stays.
// mutation: report `old_catalog_row` or `cascades` in the forced answer again.
#[tokio::test]
async fn a_forced_delete_removes_the_file_and_answers_deleted_true_with_no_old_row() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    let out = delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(
        out,
        json!({"key": "alpha", "rel_path": ALPHA, "deleted": true}),
        "{out}"
    );
    assert!(!root.join(ALPHA).exists());
    assert_eq!(std::fs::read(root.join(BETA)).unwrap(), beta.as_bytes());
}

/// Review Focus 4: a worktree session's delete removes the worktree's file; the main checkout's
/// file stays. The preview reports no old-catalog row and no cascades.
#[tokio::test]
async fn delete_in_a_worktree_removes_the_worktree_file_and_leaves_the_main_file() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, alpha.as_str()), (BETA, "# Beta\n")]);
    let ctx = derived_ctx(project, &[]);
    let main_file = std::fs::read(main.join(ALPHA)).unwrap();

    // The preview reports no old-catalog row and no cascades.
    let dry = delete(&ctx, "alpha", false).await.unwrap();
    assert!(dry.get("old_catalog_row").is_none(), "{dry}");
    assert!(dry.get("cascades").is_none(), "{dry}");
    for text in ["alpha".to_string(), "[[alpha]]".to_string()] {
        // Restore the worktree file for the second round.
        if !wt.join(ALPHA).exists() {
            std::fs::write(wt.join(ALPHA), &alpha).unwrap();
        }
        let out = delete(&ctx, &text, true).await.unwrap();
        assert_eq!(
            out,
            json!({"key": "alpha", "rel_path": ALPHA, "deleted": true}),
            "{text}: {out}"
        );
        assert!(!wt.join(ALPHA).exists(), "{text}: the worktree's file");
        assert_eq!(
            std::fs::read(main.join(ALPHA)).unwrap(),
            main_file,
            "{text}: main file"
        );
    }
}

/// E8-1a: a dry run (no `force`) answers the file's git state and what git can restore, names
/// no catalog (no `old_catalog_row`, no `cascades`, no `catalog` in `recoverable`), deletes
/// nothing and names no absolute path. The answer has the same keys for every document.
// mutation: report `old_catalog_row` or `cascades` in the dry run again.
#[tokio::test]
async fn a_delete_dry_run_answers_file_git_state_and_no_catalog_keys() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    let dry = delete(&ctx, "alpha", false).await.unwrap();
    assert_eq!(dry["dry_run"], json!(true), "{dry}");
    assert_eq!(dry["deleted"], json!(false), "{dry}");
    assert_eq!(dry["key"], json!("alpha"), "{dry}");
    assert_eq!(dry["rel_path"], json!(ALPHA), "{dry}");
    assert_eq!(dry["file_git_state"], json!("committed_clean"), "{dry}");
    for gone in ["old_catalog_row", "cascades", "vectors_deleted"] {
        assert!(dry.get(gone).is_none(), "{gone}: {dry}");
    }
    let recoverable = dry["recoverable"].as_str().unwrap();
    assert_eq!(
        recoverable, "the file is committed and git can restore it exactly",
        "{dry}"
    );
    assert!(!recoverable.contains("catalog"), "{dry}");
    assert!(
        dry["hint"].as_str().unwrap().contains("id=\"alpha\""),
        "the hint repeats the call with force: {dry}"
    );
    assert!(
        !dry.to_string().contains(&tmp.path().display().to_string()),
        "{dry}"
    );
    assert!(!dry.to_string().contains("abs_path"), "{dry}");

    // Another document: the same keys and sentence.
    let none = delete(&ctx, "beta", false).await.unwrap();
    assert_eq!(none["file_git_state"], dry["file_git_state"], "{none}");
    assert_eq!(none["recoverable"], dry["recoverable"], "{none}");
    for gone in ["old_catalog_row", "cascades", "vectors_deleted"] {
        assert!(none.get(gone).is_none(), "{gone}: {none}");
    }

    assert!(
        root.join(ALPHA).exists() && root.join(BETA).exists(),
        "no file went"
    );
}

/// A directory is not a document: the hex id of a directory the checkout holds is refused and
/// nothing goes.
#[tokio::test]
async fn delete_refuses_a_directory() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    // The directory by the id of its path.
    for force in [false, true] {
        let result = delete(&ctx, &id_at(&root, "docs"), force).await;
        result.expect_err("a directory is not deleted");
        assert!(root.join("docs").is_dir(), "force {force}");
        assert!(root.join(ALPHA).exists());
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

/// R1: a derived index that cannot be read refuses the delete, with the index's own refusal: the
/// file stays.
#[tokio::test]
async fn a_broken_index_refuses_the_delete_and_keeps_the_file() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let before = std::fs::read(root.join(ALPHA)).unwrap();
    break_derived_index(&root);

    for text in ["alpha", "[[alpha]]"] {
        for force in [false, true] {
            let msg = refusal(delete(&ctx, text, force).await);
            assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{text} {force}: {msg}");
        }
    }
    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), before);
}

/// E4a-R10: no refusal of the derived arm names an absolute path or `reindex`.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let (tmp, main, wt, project) = linked_worktree(&[
        ("docs/solo.md", "# Solo\n"),
        ("docs/a/x.md", "# A\n"),
        ("docs/b/x.md", "# B\n"),
    ]);
    let ctx = derived_ctx(project, &[]);

    let mut texts = Vec::new();
    for id in ["x", "nothing-has-this", "0123456789abcdef"] {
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

/// The derived arm leaves no ghost: `get` by key refuses (the index drops the document when it
/// next opens fresh), and a second delete answers that nothing is left to delete.
#[tokio::test]
async fn a_deleted_document_is_not_found_by_key_afterwards() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    delete(&ctx, "alpha", true).await.unwrap();

    let get = Artifact
        .call(&ctx, json!({"action": "get", "id": "alpha"}))
        .await;
    let msg = refusal(get);
    assert!(msg.contains("alpha"), "{msg}");
    let again = delete(&ctx, "alpha", true).await.unwrap();
    assert_eq!(again["deleted"], json!(false), "{again}");
    assert!(root.join(BETA).exists());
    assert!(Artifact
        .call(&ctx, json!({"action": "get", "id": "beta"}))
        .await
        .is_ok());
}

/// H1: the hex id of a file the key space keeps out (one the index does not hold) is refused with
/// the one hex refusal: the file stays.
#[tokio::test]
async fn a_hex_id_the_index_does_not_hold_is_refused() {
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        (
            "contrib/vendor.md",
            "---\nkind: spec\nstatus: draft\n---\n\n# Vendor\n",
        ),
        (ALPHA, spec_text("Alpha").as_str()),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let hex = id_at(&root, "contrib/vendor.md");

    for force in [false, true] {
        let msg = refusal(delete(&ctx, &format!("  {hex} "), force).await);
        assert_eq!(
            msg,
            crate::librarian::tools::doc_ref::hex_refusal("id").message
        );
    }
    assert!(root.join("contrib/vendor.md").exists());
}

/// R1 (E7c-1): a delete in a checkout that has not opted in is refused with the line to commit,
/// before any change, dry run and force alike: the file's bytes are as they were.
#[tokio::test]
async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
    let alpha = spec_text("Alpha");
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    crate::librarian::derived::testkit::committed_checkout(&root, &[(ALPHA, alpha.as_str())]);
    let a = id_at(&root, ALPHA);
    let ctx =
        crate::librarian::tools::TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(crate::librarian::workspace::Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(plain(&root)))
            .build();
    let file_before = std::fs::read(root.join(ALPHA)).unwrap();

    // By id through the dispatcher, and by key straight into the verb (the dispatcher leaves a
    // key to the verb, and the verb refuses it too).
    let mut messages = Vec::new();
    for force in [false, true] {
        messages.push(refusal(delete(&ctx, &a, force).await));
        messages.push(refusal(
            super::delete::call(&ctx, json!({"id": "alpha", "force": force})).await,
        ));
    }
    for msg in messages {
        assert!(msg.contains("has not opted in"), "{msg}");
        assert!(msg.contains("/.codescout/derived.db*"), "{msg}");
        assert!(msg.contains(".gitignore"), "{msg}");
        assert!(
            !msg.contains(&root.display().to_string()),
            "names an absolute path: {msg}"
        );
    }
    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), file_before);
}

/// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
/// (the committed `.gitignore` lacks the line), although the derived index can be read there: the
/// write guard refuses it with its own text, before the resolver, which would accept it.
/// Mutation: drop `derived_checkout_for_write` from `delete::call` -> the delete succeeds.
#[tokio::test]
async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = crate::librarian::derived::testkit::ignored_only_by_info_exclude(&[(
        ALPHA,
        alpha.as_str(),
    )]);
    // `derived_ctx` insists on an opted-in checkout: build the context by hand.
    let ctx =
        crate::librarian::tools::TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(crate::librarian::workspace::Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(Arc::new(plain(&root)))
            .build();
    let file_before = std::fs::read(root.join(ALPHA)).unwrap();

    for force in [false, true] {
        let msg = refusal(super::delete::call(&ctx, json!({"id": "alpha", "force": force})).await);
        assert!(msg.contains("has not opted in"), "{msg}");
    }

    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), file_before);
}

/// A committed document the working tree deleted, named by its key bare or bracketed: by dry run
/// and by force the call answers that nothing is left to delete and removes no file.
// mutation: refuse the gone document again.
#[tokio::test]
async fn delete_of_a_file_already_gone_leaves_nothing() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    std::fs::remove_file(root.join(ALPHA)).unwrap();
    let ctx = derived_ctx(plain(&root), &[]);

    for id in ["alpha", "[[alpha]]"] {
        for force in [false, true] {
            let out = delete(&ctx, id, force)
                .await
                .unwrap_or_else(|e| panic!("{id} {force}: {e:#}"));
            assert_eq!(
                out,
                json!({"key": "alpha", "rel_path": ALPHA, "deleted": false,
                       "note": format!("`{ALPHA}` is already deleted in this checkout's \
                                        working tree: nothing is left to delete")}),
                "{id} {force}"
            );
        }
    }
    assert!(root.join(BETA).exists());
}

/// An uncommitted document whose file is gone after the index saw it: a retry by key is refused, because the index no longer lists the file and git never
/// held it, and a retry by its hex id is refused with the one hex refusal (H1).
#[tokio::test]
async fn an_uncommitted_document_whose_file_is_gone_is_refused_by_key_and_by_hex() {
    let beta = spec_text("Beta");
    let (_tmp, root) = opted_in(&[(BETA, beta.as_str())]);
    std::fs::write(root.join(ALPHA), spec_text("Alpha")).unwrap();
    let ctx = derived_ctx(plain(&root), &[]);
    let seen = delete(&ctx, "alpha", false).await.unwrap();
    assert_eq!(
        seen["file_git_state"],
        json!("not_committed"),
        "precondition: the index holds the uncommitted file: {seen}"
    );
    std::fs::remove_file(root.join(ALPHA)).unwrap();
    let a = id_at(&root, ALPHA);

    let by_key = refusal(delete(&ctx, "alpha", true).await);
    assert!(!by_key.contains(&root.display().to_string()), "{by_key}");

    let by_hex = refusal(delete(&ctx, &a, true).await);
    assert_eq!(
        by_hex,
        crate::librarian::tools::doc_ref::hex_refusal("id").message
    );
    assert!(root.join(BETA).exists());
}
