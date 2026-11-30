//! `doc(augment)` on the write guard (E7c-1): a checkout that has opted in to the derived index
//! resolves the document over it and refuses the call with the line that names the sidecar file; a
//! checkout that has not is refused too, and so is a hex id only the old catalog holds. The params
//! refusals of E7b-2 and the worktree and sidecar-confinement cases stay with `augment.rs`'s own
//! tests.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, augment, LibrarianRecoverableError, Tool, ToolContext};
use crate::librarian::catalog::artifact;
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::{committed_checkout, opted_in};
use crate::librarian::preview::row::TestArtifactRowBuilder;
use crate::librarian::tools::testfixture::{catalog_snapshot, derived_ctx, id_at, plain};
use crate::librarian::tools::TestToolContextBuilder;

const TASKS: &str = "docs/trackers/tasks.md";
const OTHER: &str = "docs/trackers/other.md";
const SIDECAR: &str = "docs/augmentations/docs-trackers-tasks.yaml";

/// The text of a tracker, declaring `SIDECAR` when `declared`.
fn tracker_text(declared: bool) -> String {
    let declaration = if declared {
        format!("expects_augmentation: {SIDECAR}\n")
    } else {
        String::new()
    };
    format!("---\nkind: tracker\ntitle: Tasks\nstatus: active\n{declaration}---\n\n# Tasks\n")
}

/// `doc(action="augment", id=…, augment=…)` through the dispatcher.
async fn augment_doc(ctx: &ToolContext, id: &str, spec: Value) -> anyhow::Result<Value> {
    Artifact
        .call(ctx, json!({"action": "augment", "id": id, "augment": spec}))
        .await
}

fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the augment must be refused"))
}

fn count(ctx: &ToolContext, table: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

/// An opted-in checkout holding the tracker `TASKS` (declaring its sidecar) and the plain tracker
/// `OTHER`, and a context over it whose old catalog is empty.
fn checkout() -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let (declared, plain_text) = (tracker_text(true), tracker_text(false));
    let (tmp, root) = opted_in(&[(TASKS, declared.as_str()), (OTHER, plain_text.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    (tmp, root, ctx)
}

/// [`checkout`] in an umbrella with a member that has not opted in, so the checkout's old-catalog
/// rows are kept: the setting in which a writer that still ensured a row would write one.
fn rowed_checkout(files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
    let (tmp, root) = opted_in(files);
    let project = crate::librarian::current_project::CurrentProject {
        umbrella: Some("u".into()),
        ..plain(&root)
    };
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_umbrellas(crate::librarian::tools::testfixture::rows_kept_umbrella(
            &root,
        ))
        .with_current_project(Arc::new(project))
        .build();
    (tmp, root, ctx)
}

/// The bytes of each of `paths` below `root` (`None` for a file that is not there).
fn bytes_of(root: &Path, paths: &[&str]) -> Vec<Option<Vec<u8>>> {
    paths
        .iter()
        .map(|p| std::fs::read(root.join(p)).ok())
        .collect()
}

/// An augment of `rel`'s document, by the door and into the verb, as a replace and as a merge, is
/// refused with the one line that names the document and its sidecar; the document, the sidecar
/// and the old catalog are byte-identical afterwards, and no row is written.
async fn assert_refused_and_untouched(ctx: &ToolContext, root: &Path, rel: &str, want: &str) {
    assert!(
        want.contains(rel) && want.contains(SIDECAR),
        "the line names the document and the sidecar: {want}"
    );
    let watched = [rel, SIDECAR];
    let files_before = bytes_of(root, &watched);
    let catalog_before = catalog_snapshot(ctx, root);
    for merge in [false, true] {
        let spec = json!({"prompt": "Changed.", "merge": merge});
        let door = refusal(augment_doc(ctx, "tasks", spec.clone()).await);
        let verb = refusal(
            augment::call(
                ctx,
                json!({"id": "tasks", "prompt": "Changed.", "merge": merge}),
            )
            .await,
        );
        for msg in [door, verb] {
            assert!(msg.contains(want), "merge={merge}: {msg}");
            assert!(!msg.contains(&root.display().to_string()), "{msg}");
        }
    }
    assert_eq!(bytes_of(root, &watched), files_before);
    assert_eq!(catalog_snapshot(ctx, root), catalog_before);
    assert_eq!(count(ctx, "artifact"), 0, "no row is written");
    assert_eq!(count(ctx, "artifact_augmentation"), 0, "no augmentation");
}

/// The refusal of a document that declares no sidecar: it names the default path to declare.
fn undeclared_line() -> String {
    super::params_refusal::augment_refusal_for(TASKS, &super::params_refusal::DeclaredSidecar::None)
        .message
}

/// The refusal of a document that declares the sidecar `path`.
fn declared_line(path: &str) -> String {
    super::params_refusal::augment_refusal_for(
        TASKS,
        &super::params_refusal::DeclaredSidecar::Path(path.into()),
    )
    .message
}

/// A replace and a merge of a document with no sidecar are refused naming the document and the
/// sidecar it would declare; no sidecar appears and no row is written. Mutation: restore the old
/// `call_derived` (ensure a row, upsert the augmentation) -> the replace succeeds and writes a row
/// in this rows-kept checkout.
#[tokio::test]
async fn augment_is_refused_naming_the_document_and_the_sidecar() {
    let plain_text = tracker_text(false);
    let (_tmp, root, ctx) = rowed_checkout(&[(TASKS, plain_text.as_str())]);

    assert_refused_and_untouched(&ctx, &root, TASKS, &undeclared_line()).await;

    assert!(!root.join(SIDECAR).exists(), "no sidecar appears");
}

/// A document that declares its sidecar, the file present: the refusal leaves the sidecar's bytes
/// and the document's as they were, and the old catalog empty.
#[tokio::test]
async fn augment_of_a_document_with_a_declared_sidecar_is_refused_and_leaves_the_sidecar() {
    let declared = tracker_text(true);
    let sidecar_text = "prompt: Committed.\nentry_collection: items\n";
    let (_tmp, root) = opted_in(&[(TASKS, declared.as_str()), (SIDECAR, sidecar_text)]);
    let project = crate::librarian::current_project::CurrentProject {
        umbrella: Some("u".into()),
        ..plain(&root)
    };
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_umbrellas(crate::librarian::tools::testfixture::rows_kept_umbrella(
            &root,
        ))
        .with_current_project(Arc::new(project))
        .build();

    assert_refused_and_untouched(&ctx, &root, TASKS, &declared_line(SIDECAR)).await;

    assert_eq!(
        std::fs::read_to_string(root.join(SIDECAR)).unwrap(),
        sidecar_text
    );
}

/// From a linked worktree the same one line, naming the document: no shadow, no fork, no row.
#[tokio::test]
async fn augment_in_a_linked_worktree_is_refused_naming_the_document_and_the_sidecar() {
    let plain_text = tracker_text(false);
    let (_tmp, main, wt, project) =
        crate::librarian::derived::testkit::linked_worktree(&[(TASKS, plain_text.as_str())]);
    let ctx = derived_ctx(
        project,
        &[crate::librarian::tools::testfixture::indexed_row(
            &main, TASKS,
        )],
    );
    // The row the old catalog holds for the document stays as it is: the refusal touches no table.
    let rows_before = count(&ctx, "artifact");

    let want = undeclared_line();
    let before = (
        bytes_of(&main, &[TASKS, SIDECAR]),
        bytes_of(&wt, &[TASKS, SIDECAR]),
    );
    let catalog_before = catalog_snapshot(&ctx, &main);
    for merge in [false, true] {
        let msg = refusal(augment_doc(&ctx, "tasks", json!({"prompt": "p", "merge": merge})).await);
        assert!(msg.contains(&want), "merge={merge}: {msg}");
    }
    assert_eq!(
        (
            bytes_of(&main, &[TASKS, SIDECAR]),
            bytes_of(&wt, &[TASKS, SIDECAR])
        ),
        before
    );
    assert_eq!(catalog_snapshot(&ctx, &main), catalog_before);
    assert_eq!(count(&ctx, "artifact"), rows_before);
    assert_eq!(count(&ctx, "artifact_augmentation"), 0);
}

/// A document the index does not hold is a recoverable refusal, and nothing is written.
#[tokio::test]
async fn a_document_the_index_does_not_hold_is_refused_recoverably() {
    let (_tmp, root, ctx) = checkout();
    let before = catalog_snapshot(&ctx, &root);

    let err = augment::call(&ctx, json!({"id": "nope", "prompt": "Test"}))
        .await
        .unwrap_err();

    assert!(
        err.downcast_ref::<LibrarianRecoverableError>().is_some(),
        "{err:#}"
    );
    assert!(format!("{err:#}").contains("nope"), "{err:#}");
    assert_eq!(catalog_snapshot(&ctx, &root), before);
}

/// R2 (E7c-1): a hex id only the old catalog holds (a document the key space keeps out, with a
/// row) is refused like a key the index does not hold: the file and its row stay, and no
/// augmentation appears.
#[tokio::test]
async fn a_hex_id_the_index_does_not_hold_is_refused() {
    let vendor = "contrib/vendor.md";
    let vendor_text = "---\nkind: tracker\nstatus: active\n---\n\n# Vendor\n";
    let (_tmp, root) = opted_in(&[
        (".codescout/key-space.toml", "exclude = [\"contrib\"]\n"),
        (vendor, vendor_text),
    ]);
    let row = TestArtifactRowBuilder::new(&id_at(&root, vendor))
        .with_abs_path(root.join(vendor))
        .with_kind("tracker")
        .build();
    let ctx = derived_ctx(plain(&root), std::slice::from_ref(&row));
    let hex = id_at(&root, vendor);

    for merge in [false, true] {
        let msg = refusal(
            augment_doc(
                &ctx,
                &format!("  {hex} "),
                json!({"prompt": "p", "merge": merge}),
            )
            .await,
        );
        assert!(
            msg.contains(&crate::librarian::tools::doc_ref::outside_key_space_where_instead())
                && !msg.contains("workspace="),
            "the not-indexed remedy, with no workspace= remedy: {msg}"
        );
    }

    assert_eq!(
        std::fs::read_to_string(root.join(vendor)).unwrap(),
        vendor_text
    );
    assert_eq!(count(&ctx, "artifact"), 1, "its row stays");
    assert_eq!(count(&ctx, "artifact_augmentation"), 0, "no augmentation");
    assert!(artifact::get(&ctx.catalog.lock(), &row.id)
        .unwrap()
        .is_some());
}

/// R1 (E7c-1): an augment in a checkout that has not opted in is refused with the line to commit,
/// before any change, replace and merge alike, by hex id through the dispatcher and by key into the
/// verb: the file's bytes and the catalog (the old row and its augmentation) are as they were.
#[tokio::test]
async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
    let text = tracker_text(false);
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    committed_checkout(&root, &[(TASKS, text.as_str())]);
    // One old row with an augmentation, so "nothing changes" can go red.
    let cat = Catalog::open_in_memory().unwrap();
    let hex = id_at(&root, TASKS);
    artifact::upsert(
        &cat,
        &TestArtifactRowBuilder::new(&hex)
            .with_abs_path(root.join(TASKS))
            .with_kind("tracker")
            .build(),
    )
    .unwrap();
    augmentation::upsert(
        &cat,
        &AugmentationRow {
            artifact_id: hex.clone(),
            prompt: "Kept.".into(),
            params: "{}".into(),
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            params_schema: None,
            append_mode: false,
            history_cap: None,
            entry_collection: None,
        },
    )
    .unwrap();
    let ctx = TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .build();
    let file_before = std::fs::read(root.join(TASKS)).unwrap();
    let catalog_before = catalog_snapshot(&ctx, &root);
    assert!(
        catalog_before.contains("Kept."),
        "precondition: the snapshot holds the augmentation: {catalog_before}"
    );

    let mut messages = Vec::new();
    for merge in [false, true] {
        messages.push(refusal(
            augment_doc(&ctx, &hex, json!({"prompt": "Changed.", "merge": merge})).await,
        ));
        messages.push(refusal(
            augment::call(
                &ctx,
                json!({"id": "tasks", "prompt": "Changed.", "merge": merge}),
            )
            .await,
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
    assert_eq!(std::fs::read(root.join(TASKS)).unwrap(), file_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
}

/// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
/// (the committed `.gitignore` lacks the line), although the derived index can be read there: the
/// write guard refuses it with its own text, before the resolver, which would accept it.
/// Mutation: drop `derived_checkout_for_write` from `augment::call` -> the augment succeeds.
#[tokio::test]
async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
    let text = tracker_text(false);
    let (_tmp, root) =
        crate::librarian::derived::testkit::ignored_only_by_info_exclude(&[(TASKS, text.as_str())]);
    // `derived_ctx` insists on an opted-in checkout: build the context by hand.
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .build();
    let file_before = std::fs::read(root.join(TASKS)).unwrap();
    let catalog_before = catalog_snapshot(&ctx, &root);

    for merge in [false, true] {
        let msg = refusal(
            augment::call(
                &ctx,
                json!({"id": "tasks", "prompt": "Changed.", "merge": merge}),
            )
            .await,
        );
        assert!(msg.contains("has not opted in"), "{msg}");
    }

    assert_eq!(std::fs::read(root.join(TASKS)).unwrap(), file_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
}

/// An augment of a document with no `expects_augmentation:` answers with the default path to
/// declare, and says to declare it. Mutation: name the default path as already declared -> the
/// "add `expects_augmentation:" text is gone.
#[tokio::test]
async fn an_undeclared_document_is_told_to_declare_the_default_sidecar() {
    let text = tracker_text(false);
    let (_tmp, _root, ctx) = rowed_checkout(&[(TASKS, text.as_str())]);
    let msg = refusal(augment::call(&ctx, json!({"id": "tasks", "prompt": "p"})).await);
    assert!(
        msg.contains(&format!(
            "add `expects_augmentation: {SIDECAR}` to its frontmatter"
        )),
        "{msg}"
    );
    assert!(!msg.contains("which the document declares"), "{msg}");
}

/// A document whose declared sidecar is NOT the default path (a moved or archived document keeps
/// its old sidecar) is told the declared path, never the default: the agent must not write an
/// orphan second file. Mutation: name `sidecar_path_of(rel)` always -> the declared path is absent.
#[tokio::test]
async fn a_non_default_declared_sidecar_is_the_one_named() {
    const DECLARED: &str = "docs/augmentations/legacy-name.yaml";
    let text = format!(
        "---\nkind: tracker\ntitle: Tasks\nstatus: active\nexpects_augmentation: {DECLARED}\n---\n\n# Tasks\n"
    );
    let (_tmp, root, ctx) = rowed_checkout(&[(TASKS, text.as_str()), (DECLARED, "prompt: P\n")]);
    let before = std::fs::read(root.join(DECLARED)).unwrap();

    for merge in [false, true] {
        let msg = refusal(
            augment::call(&ctx, json!({"id": "tasks", "prompt": "p", "merge": merge})).await,
        );
        assert!(
            msg.contains(&format!(
                "sidecar file {DECLARED}, which the document declares"
            )),
            "{msg}"
        );
        assert!(
            !msg.contains(SIDECAR),
            "the default path is not named: {msg}"
        );
    }
    assert_eq!(std::fs::read(root.join(DECLARED)).unwrap(), before);
}

/// A declared path that leaves the repository is not echoed as a remedy: the line says what is
/// true of it.
#[tokio::test]
async fn a_declared_sidecar_that_leaves_the_repository_is_not_echoed() {
    let text = "---\nkind: tracker\ntitle: Tasks\nstatus: active\nexpects_augmentation: ../outside.yaml\n---\n\n# Tasks\n";
    let (_tmp, _root, ctx) = rowed_checkout(&[(TASKS, text)]);
    let msg = refusal(augment::call(&ctx, json!({"id": "tasks", "prompt": "p"})).await);
    assert!(msg.contains("leaves the repository"), "{msg}");
    assert!(
        !msg.contains("outside.yaml") && !msg.contains(".."),
        "{msg}"
    );
}
