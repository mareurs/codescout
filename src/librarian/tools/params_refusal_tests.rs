//! Every write of augmentation params is refused before any write (E7b-2 Task 3): the five
//! writers, in the main checkout and in a linked worktree of an opted-in repository, answer with
//! one refusal and leave the ledger file, the catalog and the checkout's git state as they were.

use serde_json::{json, Value};

use super::testfixture::{catalog_snapshot, derived_ctx, id_at, indexed_row, plain};
use super::{artifact::Artifact, LibrarianRecoverableError, Tool, ToolContext};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::derived::testkit::{git, linked_worktree, opted_in};

const TASKS: &str = "docs/trackers/tasks.md";
const TASKS_TEXT: &str =
    "---\nkind: tracker\ntitle: Tasks\nstatus: active\nentry_prefix: T\n---\n\n# Tasks\n\n## Archive\n";
const PARAMS: &str = r#"{"items":[{"id":"T-1","status":"open"}]}"#;

/// One way a write reaches a tool, with a params ledger seeded in its catalog.
struct Leg {
    label: String,
    /// The checkout whose ledger file the catalog row points at (the main checkout of a worktree).
    root: std::path::PathBuf,
    /// The linked worktree of the session, on the worktree legs.
    wt: Option<std::path::PathBuf>,
    ctx: ToolContext,
    /// The `id` the writer receives for the ledger: the key the caller typed.
    doc: String,
    /// Keeps the leg's temp directories alive.
    _hold: Box<dyn std::any::Any>,
}

fn aug(id: &str) -> AugmentationRow {
    AugmentationRow {
        artifact_id: id.into(),
        prompt: "Track tasks.".into(),
        params: PARAMS.into(),
        created_at: "2026-01-01T00:00:00.000Z".into(),
        updated_at: "2026-01-01T00:00:00.000Z".into(),
        params_schema: None,
        append_mode: false,
        history_cap: None,
        entry_collection: Some("items".into()),
    }
}

/// Every arm a params write can reach: the derived arm in the main checkout and in a linked
/// worktree. Each holds the ledger `tasks` with a params entry. A checkout that has not opted in is
/// refused by the write guard before the params refusal is reached.
fn legs() -> Vec<Leg> {
    let mut legs = Vec::new();

    let (tmp, root) = opted_in(&[(TASKS, TASKS_TEXT)]);
    let ctx = derived_ctx(plain(&root), &[indexed_row(&root, TASKS)]);
    augmentation::upsert(&ctx.catalog.lock(), &aug(&id_at(&root, TASKS))).unwrap();
    legs.push(Leg {
        label: MAIN_LEG.into(),
        root,
        wt: None,
        ctx,
        doc: "tasks".into(),
        _hold: Box::new(tmp),
    });

    let (tmp, main, wt, project) = linked_worktree(&[(TASKS, TASKS_TEXT)]);
    let ctx = derived_ctx(project, &[indexed_row(&main, TASKS)]);
    augmentation::upsert(&ctx.catalog.lock(), &aug(&id_at(&main, TASKS))).unwrap();
    legs.push(Leg {
        label: "derived, linked worktree".into(),
        root: main,
        wt: Some(wt),
        ctx,
        doc: "tasks".into(),
        _hold: Box::new(tmp),
    });

    legs
}

/// What a write could change: the ledger bytes, the old catalog's tables, the observation rows,
/// and the checkout's git state (a forked worktree or branch, a created file).
fn state(leg: &Leg) -> String {
    let observations: i64 = leg
        .ctx
        .catalog
        .lock()
        .conn
        .query_row("SELECT count(*) FROM artifact_observation", [], |r| {
            r.get(0)
        })
        .unwrap();
    format!(
        "{}\nledger: {:?}\nobservations: {observations}\nworktrees:\n{}branches:\n{}status:\n{}",
        catalog_snapshot(&leg.ctx, &leg.root),
        std::fs::read(leg.root.join(TASKS)).unwrap(),
        git(&leg.root, &["worktree", "list"]),
        git(&leg.root, &["branch", "--list"]),
        git(
            &leg.root,
            &["status", "--porcelain", "--", ".", ":!.codescout"]
        ),
    )
}

async fn call(ctx: &ToolContext, action: &str, mut args: Value) -> anyhow::Result<Value> {
    args["action"] = json!(action);
    Artifact.call(ctx, args).await
}

/// The refusal of `doc` (the caller's `id`, or the new path for a create): the one recoverable
/// error, its text naming the document and the box, never a path.
fn assert_refusal(label: &str, doc: &str, result: anyhow::Result<Value>) {
    let err = result.expect_err(&format!("{label}: the params write must be refused"));
    let refusal = err
        .downcast_ref::<LibrarianRecoverableError>()
        .unwrap_or_else(|| panic!("{label}: not a recoverable refusal: {err:#}"));
    let text = refusal.to_string();
    assert!(
        text.starts_with(&format!(
            "{doc}: codescout does not write augmentation params"
        )),
        "{label}: {text}"
    );
    assert!(text.contains("codescout box <key> add"), "{label}: {text}");
    assert!(!text.contains('\n'), "{label}: one line: {text}");
    assert!(
        !text.contains("/tmp") && !text.contains("/dev/shm") && !text.contains("checkout"),
        "{label}: names a path: {text}"
    );
}

/// Run `args` through `action` on every leg: each refuses naming the leg's `doc`, and `state` is as before.
async fn refused_everywhere(action: &str, args: Value) {
    for leg in legs() {
        let before = state(&leg);
        let result = call(&leg.ctx, action, args.clone()).await;
        assert_refusal(&leg.label, &leg.doc, result);
        assert_eq!(state(&leg), before, "{}: nothing is written", leg.label);
    }
}

/// The label of the leg that is the opted-in main checkout.
const MAIN_LEG: &str = "derived, main checkout";

/// The legs a prompt-only or schema `augment` reaches its writer on: only the opted-in main
/// checkout. A linked worktree is refused (the refusal under test is not it), and a checkout that
/// has not opted in is refused by the write guard
/// (`augment_derived_tests::a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing`).
/// Exactly one leg is expected, so a renamed label cannot leave a test with nothing to check.
fn augment_legs() -> Vec<Leg> {
    let legs: Vec<Leg> = legs().into_iter().filter(|l| l.label == MAIN_LEG).collect();
    assert_eq!(
        legs.len(),
        1,
        "the main-checkout leg `{MAIN_LEG}` is missing"
    );
    legs
}

#[tokio::test]
async fn append_entry_with_params_is_refused_and_writes_nothing() {
    refused_everywhere(
        "append_entry",
        json!({"id": "tasks", "id_prefix": "T", "entry_collection": "items",
               "entry": {"title": "One"}, "title": "One", "body": "b",
               "anchor_heading": "## Archive"}),
    )
    .await;
}

/// `update_entry` names the key the caller typed on the direct call, on the preflight and through
/// the `doc` adapter alike.
#[tokio::test]
async fn update_entry_refusal_names_the_typed_key_on_every_path() {
    let args = json!({"action": "update_entry", "id": "tasks", "entry_id": "T-1"});
    let direct = super::update_entry::call(&legs()[0].ctx, args.clone()).await;
    assert_refusal("direct", "tasks", direct);
    let pre = super::update_entry::preflight(&args).map(|_| Value::Null);
    assert_refusal("preflight", "tasks", pre);
    let adapter = Artifact.call(&legs()[0].ctx, args).await;
    assert_refusal("adapter", "tasks", adapter);
}

#[tokio::test]
async fn update_entry_is_refused_and_writes_nothing() {
    refused_everywhere(
        "update_entry",
        json!({"id": "tasks", "entry_collection": "items", "entry_id": "T-1",
               "fields": {"status": "done"}}),
    )
    .await;
}

#[tokio::test]
async fn augment_with_params_is_refused_and_writes_nothing() {
    refused_everywhere(
        "augment",
        json!({"id": "tasks", "augment": {"prompt": "p", "params": {"items": []}}}),
    )
    .await;
    refused_everywhere(
        "augment",
        json!({"id": "tasks", "merge": true, "augment": {"params": {"items": []}}}),
    )
    .await;
}

#[tokio::test]
async fn augment_with_entry_collection_is_refused() {
    refused_everywhere(
        "augment",
        json!({"id": "tasks", "augment": {"prompt": "p", "entry_collection": "items"}}),
    )
    .await;
}

#[tokio::test]
async fn augment_with_params_path_to_a_missing_file_gets_the_refusal_not_an_io_error() {
    refused_everywhere(
        "augment",
        json!({"id": "tasks",
               "augment": {"prompt": "p", "params_path": "/nonexistent-dir/params.json"}}),
    )
    .await;
}

#[tokio::test]
async fn update_with_patch_params_is_refused_and_writes_nothing() {
    refused_everywhere(
        "update",
        json!({"id": "tasks", "patch": {"status": "fixed", "params": {"items": []}}}),
    )
    .await;
}

#[tokio::test]
async fn create_with_augment_params_is_refused_and_writes_nothing() {
    let rel = "docs/trackers/new.md";
    for params in [
        json!({"prompt": "p", "params": {"items": []}}),
        json!({"prompt": "p", "entry_collection": "items"}),
    ] {
        for leg in legs() {
            let before = state(&leg);
            let result = call(
                &leg.ctx,
                "create",
                json!({"rel_path": rel, "kind": "tracker", "title": "New", "body": "# New\n",
                       "augment": params}),
            )
            .await;
            assert_refusal(&leg.label, rel, result);
            assert_eq!(state(&leg), before, "{}: nothing is written", leg.label);
            assert!(!leg.root.join(rel).exists(), "{}: no file", leg.label);
            if let Some(wt) = &leg.wt {
                assert!(
                    !wt.join(rel).exists(),
                    "{}: no file in the worktree",
                    leg.label
                );
                assert!(!wt.join("docs/trackers").join("new.md").exists());
            }
        }
    }
}

/// An augment that carries none of the params fields is refused too (E8-1a): an augmentation is
/// the sidecar file the document declares, and codescout writes neither it nor a row. The
/// document, the old catalog (its augmentation row, params included) and the git state are as
/// they were.
#[tokio::test]
async fn augment_with_a_prompt_only_is_refused_naming_the_sidecar_and_writes_nothing() {
    for leg in augment_legs() {
        let before = state(&leg);
        let result = call(
            &leg.ctx,
            "augment",
            json!({"id": "tasks", "augment": {"prompt": "A new prompt."}}),
        )
        .await;
        let err = result.expect_err(&leg.label);
        let refusal = err
            .downcast_ref::<LibrarianRecoverableError>()
            .unwrap_or_else(|| panic!("{}: not recoverable: {err:#}", leg.label));
        assert_eq!(
            refusal.message,
            super::params_refusal::augment_refusal_for(
                TASKS,
                &super::params_refusal::DeclaredSidecar::None
            )
            .message,
            "{}",
            leg.label
        );
        assert_eq!(state(&leg), before, "{}: nothing is written", leg.label);
        let row = augmentation::get(&leg.ctx.catalog.lock(), &id_at(&leg.root, TASKS))
            .unwrap()
            .unwrap();
        assert_eq!(row.prompt, "Track tasks.", "{}", leg.label);
        assert_eq!(row.params, PARAMS, "{}: params kept", leg.label);
    }
}

/// A document that declares its sidecar, the file present: an augment is refused and the sidecar
/// keeps its bytes, whether it agrees with the old row's collection (`items`) or not (`other`).
#[tokio::test]
async fn an_augment_leaves_a_declared_sidecar_as_it_was_whether_or_not_it_agrees_with_the_row() {
    const SIDECAR: &str = "docs/augmentations/tasks.yaml";
    for committed in [
        "prompt: Old.\nentry_collection: items\n",
        "prompt: Old.\nentry_collection: other\n",
    ] {
        let tasks = TASKS_TEXT.replace(
            "entry_prefix: T\n",
            "entry_prefix: T\nexpects_augmentation: docs/augmentations/tasks.yaml\n",
        );
        let (_tmp, root) = opted_in(&[(TASKS, tasks.as_str()), (SIDECAR, committed)]);
        let ctx = derived_ctx(plain(&root), &[indexed_row(&root, TASKS)]);
        let id = id_at(&root, TASKS);
        augmentation::upsert(&ctx.catalog.lock(), &aug(&id)).unwrap();
        let catalog_before = catalog_snapshot(&ctx, &root);

        let err = call(
            &ctx,
            "augment",
            json!({"id": "tasks", "augment": {"prompt": "New prompt."}}),
        )
        .await
        .expect_err("an augment is refused");

        assert!(
            format!("{err:#}").contains("expects_augmentation: docs/augmentations/tasks.yaml"),
            "{err:#}"
        );
        assert_eq!(
            std::fs::read_to_string(root.join(SIDECAR)).unwrap(),
            committed
        );
        assert_eq!(std::fs::read_to_string(root.join(TASKS)).unwrap(), tasks);
        assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    }
}

/// A linked-worktree session gets the refusal on every writer and forks nothing: the main
/// checkout's worktree list and the ledger are as they were.
#[tokio::test]
async fn a_linked_worktree_params_write_is_refused_and_forks_nothing() {
    let writes: [(&str, Value); 5] = [
        (
            "append_entry",
            json!({"id": "tasks", "id_prefix": "T", "entry_collection": "items",
                   "entry": {"title": "One"}, "title": "One", "body": "b",
                   "anchor_heading": "## Archive"}),
        ),
        (
            "update_entry",
            json!({"id": "tasks", "entry_collection": "items", "entry_id": "T-1",
                   "fields": {"status": "done"}}),
        ),
        (
            "augment",
            json!({"id": "tasks", "augment": {"prompt": "p", "params": {"items": []}}}),
        ),
        (
            "update",
            json!({"id": "tasks", "patch": {"params": {"items": []}}}),
        ),
        (
            "create",
            json!({"rel_path": "docs/trackers/new.md", "kind": "tracker", "title": "New",
                   "body": "# New\n", "augment": {"prompt": "p", "params": {"items": []}}}),
        ),
    ];
    for leg in legs()
        .into_iter()
        .filter(|l| l.label.contains("linked worktree"))
    {
        for (action, args) in &writes {
            let before = state(&leg);
            let doc = if *action == "create" {
                "docs/trackers/new.md"
            } else {
                &leg.doc
            };
            let result = call(&leg.ctx, action, args.clone()).await;
            assert_refusal(&format!("{} {action}", leg.label), doc, result);
            assert_eq!(state(&leg), before, "{} {action}: forks nothing", leg.label);
        }
    }
}

/// A `params_schema` is no way in: a replace and a merge that carry one are refused like any
/// augment (E8-1a) and the old row, its schema and its params are as they were.
#[tokio::test]
async fn an_augment_with_a_params_schema_is_refused_and_writes_nothing() {
    for leg in augment_legs() {
        for args in [
            json!({"id": "tasks", "augment": {"prompt": "p",
                   "params_schema": {"type": "object", "required": ["nope"]}}}),
            json!({"id": "tasks", "merge": true,
                   "augment": {"params_schema": {"type": "object", "required": ["nope"]}}}),
        ] {
            let before = state(&leg);
            let err = call(&leg.ctx, "augment", args).await.expect_err(&leg.label);
            assert!(
                format!("{err:#}").contains("does not write augmentations"),
                "{}: {err:#}",
                leg.label
            );
            assert_eq!(state(&leg), before, "{}: nothing is written", leg.label);
        }
    }
}
