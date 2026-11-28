//! `doc(augment)` on the write guard (E7c-1): a checkout that has opted in to the derived index
//! resolves the document over it and keeps the augmentation in the old catalog; a checkout that has
//! not is refused, and so is a hex id only the old catalog holds. The params refusals of E7b-2 and
//! the worktree, sidecar-confinement and merge cases stay with `augment.rs`'s own tests.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, augment, LibrarianRecoverableError, Tool, ToolContext};
use crate::librarian::augmentation_sidecar as sc;
use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::Catalog;
use crate::librarian::derived::testkit::{committed_checkout, opted_in};
use crate::librarian::tools::testfixture::{catalog_snapshot, derived_ctx, id_at, plain};
use crate::librarian::tools::TestToolContextBuilder;

const TASKS: &str = "docs/trackers/tasks.md";
const OTHER: &str = "docs/trackers/other.md";
const SIDECAR: &str = "docs/augmentations/tasks.yaml";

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

fn augmentation_of(ctx: &ToolContext, root: &Path, rel: &str) -> Option<AugmentationRow> {
    augmentation::get(&ctx.catalog.lock(), &id_at(root, rel)).unwrap()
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

/// A prompt replace by key writes the augmentation of the row at the document's path, answers by
/// `key` and `rel_path`, and a second replace replaces the first. A key that reaches the verb in its
/// bracketed spelling (a direct caller of `augment::call`, past the door) names the same document.
#[tokio::test]
async fn a_replace_by_key_writes_the_prompt_and_answers_by_key_and_rel_path() {
    let (_tmp, root, ctx) = checkout();

    let first = augment::call(&ctx, json!({"id": "tasks", "prompt": "Old"}))
        .await
        .unwrap();
    assert_eq!(
        first,
        json!({"status": "ok", "key": "tasks", "rel_path": TASKS})
    );
    augment::call(&ctx, json!({"id": "tasks", "prompt": "New"}))
        .await
        .unwrap();
    assert_eq!(augmentation_of(&ctx, &root, TASKS).unwrap().prompt, "New");

    augment::call(&ctx, json!({"id": "[[tasks]]", "prompt": "Bracketed"}))
        .await
        .unwrap();
    assert_eq!(
        augmentation_of(&ctx, &root, TASKS).unwrap().prompt,
        "Bracketed"
    );
    assert!(
        augmentation_of(&ctx, &root, OTHER).is_none(),
        "the other document has none"
    );
}

/// A replace stores `append_mode` and `history_cap`.
#[tokio::test]
async fn a_replace_persists_append_mode_and_history_cap() {
    let (_tmp, root, ctx) = checkout();

    augment::call(
        &ctx,
        json!({"id": "tasks", "prompt": "track me", "append_mode": true, "history_cap": 10}),
    )
    .await
    .unwrap();

    let row = augmentation_of(&ctx, &root, TASKS).unwrap();
    assert!(row.append_mode);
    assert_eq!(row.history_cap, Some(10));
}

/// A replace that omits them resets them: `append_mode` off, no `history_cap`.
#[tokio::test]
async fn a_replace_defaults_append_mode_off_and_history_cap_unset() {
    let (_tmp, root, ctx) = checkout();

    augment::call(&ctx, json!({"id": "tasks", "prompt": "no append"}))
        .await
        .unwrap();

    let row = augmentation_of(&ctx, &root, TASKS).unwrap();
    assert!(!row.append_mode);
    assert_eq!(row.history_cap, None);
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

/// Writes the sidecar of the tracker the way the export leaves it, from the augmentation the row
/// holds, so a test starts from the post-export state.
fn export_sidecar(ctx: &ToolContext, root: &Path) -> std::path::PathBuf {
    let sidecar = root.join(SIDECAR);
    let row = augmentation_of(ctx, root, TASKS).expect("the augment made the row");
    sc::write(&sidecar, &sc::AugmentationSidecar::from_row(&row)).unwrap();
    sidecar
}

/// A shape change follows the committed sidecar: a stale sidecar restores silently on a fresh
/// clone, and nothing else updates one.
#[tokio::test]
async fn a_shape_change_writes_through_to_the_committed_sidecar() {
    let (_tmp, root, ctx) = checkout();

    augment::call(&ctx, json!({"id": "tasks", "prompt": "before"}))
        .await
        .unwrap();
    let sidecar = export_sidecar(&ctx, &root);
    assert_eq!(sc::read(&sidecar).unwrap().prompt, "before");

    augment::call(&ctx, json!({"id": "tasks", "prompt": "after"}))
        .await
        .unwrap();

    assert_eq!(
        sc::read(&sidecar).unwrap().prompt,
        "after",
        "the committed sidecar must follow the catalog, or a fresh clone restores the superseded \
         shape and reports success"
    );
}

/// Creation stays `doctor(fix="export_augmentations")`'s job: an augment never creates a sidecar
/// that is declared but absent.
#[tokio::test]
async fn write_through_never_creates_a_sidecar_that_does_not_exist() {
    let (_tmp, root, ctx) = checkout();

    augment::call(&ctx, json!({"id": "tasks", "prompt": "p"}))
        .await
        .unwrap();

    assert!(
        !root.join(SIDECAR).exists(),
        "declared-but-absent is the export's case and doctor reports it; creating the file here \
         would make every augment call a repo-writing side effect"
    );
}

/// A replace authors the whole shape, so the refusal to republish a field the call did not set
/// does not fire: a field it omitted resets, and the sidecar follows the row.
#[tokio::test]
async fn a_replace_call_publishes_the_whole_shape_including_fields_it_omitted() {
    let (_tmp, root, ctx) = checkout();
    augment::call(&ctx, json!({"id": "tasks", "prompt": "p"}))
        .await
        .unwrap();
    let sidecar = export_sidecar(&ctx, &root);
    let mut committed = sc::read(&sidecar).unwrap();
    committed.render_template = Some("about to be replaced, deliberately".into());
    sc::write(&sidecar, &committed).unwrap();

    augment::call(&ctx, json!({"id": "tasks", "prompt": "p2"}))
        .await
        .expect("a replace call speaks for the whole shape and must not be refused");

    assert_eq!(
        sc::read(&sidecar).unwrap().render_template,
        None,
        "replace semantics reset the omitted field, and the sidecar must follow the row rather \
         than keep a value the row no longer holds"
    );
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
            msg.contains(crate::librarian::tools::doc_ref::HEX_FILE_NOT_INDEXED_WHERE_INSTEAD)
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
    let ctx = TestToolContextBuilder::new(cat)
        .with_root(crate::librarian::workspace::Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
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
        .with_derived_reads()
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
