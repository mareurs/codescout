//! The derived arm of `doc(create)` (E6b Task 8, R15, R24, O-1): on an opted-in checkout plain,
//! entry and collection create publish the file first (no clobber), then row it through
//! `ensure_old_row`, then write the augmentation and the registration in one short transaction. A
//! failure after the publish removes the call's own file and takes back a row it inserted. The file
//! carries no `id:`, the row holds the indexer's formula, and no refusal names an absolute path.
//! On a checkout whose old-catalog rows are not kept (`old_rows_maintained` is `false`, Task 12) the
//! create writes no row unless `augment` needs one; a test whose subject is the row runs in a mixed
//! umbrella, where rows are kept, and has a stopped-checkout twin.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::lifecycle::testkit::BOX;
use crate::librarian::tools::row_upkeep::old_rows_maintained;
use crate::librarian::tools::testfixture::{
    break_derived_index, catalog_snapshot, derived_ctx, id_at, in_mixed_umbrella, mixed_umbrella,
    plain, sibling_repo,
};
use crate::librarian::workspace::{Root, Umbrella};

/// A named-key ledger `d`: an entry's key is its title's slug.
const LEDGER_README: &str = "docs/boxes/d/d/readme.md";
const LEDGER: &str = "---\ntitle: Decisions\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: name\n---\n\n# Decisions\n";
/// Where the entry `Pick X` of `d` lands.
const PICK_X: &str = "docs/boxes/d/d/pick-x.md";
/// The readme of the box `d` that holds `d` and, once created, `frictions`.
const BOX_README: &str = "docs/boxes/d/readme.md";
/// Where a new collection `frictions` of the box `d` lands.
const FRICTIONS: &str = "docs/boxes/d/frictions/readme.md";
const ALPHA: &str = "docs/alpha.md";
const ALPHA_TEXT: &str = "---\nkind: spec\ntitle: Alpha\nstatus: draft\n---\n\n# Alpha\n";
/// A tracker that owns the entry prefix `R`.
const OWNER: &str = "docs/trackers/a.md";
const OWNER_TEXT: &str =
    "---\nkind: tracker\ntitle: A\nstatus: active\nentry_prefix: R\n---\n\n# A\n";

async fn create(ctx: &ToolContext, args: Value) -> anyhow::Result<Value> {
    let mut args = args;
    args["action"] = json!("create");
    Artifact.call(ctx, args).await
}

fn plain_args(rel: &str, title: &str) -> Value {
    json!({"rel_path": rel, "kind": "spec", "title": title, "body": "body"})
}

fn entry_args() -> Value {
    json!({"collection": "d", "kind": "decision", "title": "Pick X"})
}

fn collection_args() -> Value {
    json!({
        "kind": "collection", "rel_path": FRICTIONS, "title": "Frictions",
        "extra": {
            "lifetime": "ledger",
            "entry_kinds": ["friction"],
            "statuses": {"open": "open", "done": "terminal"},
            "initial_status": "open"
        },
        "body": "What goes wrong while we work.\n"
    })
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the create must be refused"))
}

fn count(ctx: &ToolContext, table: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn row_of(ctx: &ToolContext, root: &Path, rel: &str) -> Option<ArtifactRow> {
    artifact::get(&ctx.catalog.lock(), &id_at(root, rel)).unwrap()
}

fn sha_of(path: &Path) -> String {
    crate::librarian::util::sha_of_bytes(&std::fs::read(path).unwrap())
}

/// The `id:` the frontmatter of the file at `path` declares.
fn frontmatter_id(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let (fm, _) = crate::librarian::frontmatter::parse(&text).unwrap();
    fm.unwrap().id
}

/// No text names `reindex` or any of `paths`.
fn assert_names_no_path(texts: &[String], paths: &[&Path]) {
    for msg in texts {
        assert!(!msg.contains("reindex"), "{msg}");
        for path in paths {
            for spelled in [
                path.display().to_string(),
                crate::util::fs::to_forward_slash(path),
            ] {
                assert!(!msg.contains(&spelled), "names a path: {msg}");
            }
        }
        assert!(!msg.contains("/tmp") && !msg.contains("/dev/shm"), "{msg}");
    }
}

/// A plain create writes the file, then exactly one row at its path, whose id is the hash of that
/// path; the answer names it by key and keeps `id` only where the key cannot address it. Its subject
/// is the row, so it runs where rows are kept, a mixed umbrella (Task 12); the stopped twin is
/// [`a_derived_create_on_a_stopped_checkout_writes_no_row`].
#[tokio::test]
async fn a_derived_plain_create_writes_the_file_then_one_row_at_its_path() {
    let (_tmp, root, ctx) = mixed_umbrella(&[("docs/a/dup.md", "# A\n")]);
    let before = count(&ctx, "artifact");

    let out = create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();

    assert_eq!(out, json!({"key": "x", "rel_path": "docs/x.md"}), "{out}");
    let full = root.join("docs/x.md");
    let row = row_of(&ctx, &root, "docs/x.md").expect("a row at the id the path gives");
    assert_eq!(row.id, crate::librarian::ids::artifact_id_from_abs(&full));
    assert_eq!(row.abs_path, full);
    assert_eq!(row.source.as_deref(), Some("generated"));
    assert_eq!(row.file_sha256, sha_of(&full), "the row describes the file");
    assert_eq!(count(&ctx, "artifact"), before + 1, "exactly one row");

    // A key another document holds cannot address the new file: the answer keeps `id`.
    let out = create(&ctx, plain_args("docs/b/dup.md", "Dup"))
        .await
        .unwrap();
    assert_eq!(
        out,
        json!({"key": "dup", "rel_path": "docs/b/dup.md", "id": id_at(&root, "docs/b/dup.md")}),
        "{out}"
    );
    assert_eq!(count(&ctx, "artifact"), before + 2);
}

/// O-1: the derived create writes no `id:` into the frontmatter, in the main checkout and in a
/// linked worktree. The row is kept where rows are kept, a mixed umbrella (Task 12); the stopped
/// twin, with no `id:` and no row, is [`a_derived_create_on_a_stopped_checkout_writes_no_row`].
#[tokio::test]
async fn a_derived_create_writes_no_frontmatter_id() {
    let (_tmp, root, ctx) = mixed_umbrella(&[]);
    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert_eq!(frontmatter_id(&root.join("docs/x.md")), None);
    assert!(
        row_of(&ctx, &root, "docs/x.md").is_some(),
        "the row is kept"
    );

    let (_tmp, _main, wt, project) = linked_worktree(&[]);
    let (_sibling, ctx) = in_mixed_umbrella(project, &[]);
    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert_eq!(frontmatter_id(&wt.join("docs/x.md")), None);
    assert!(row_of(&ctx, &wt, "docs/x.md").is_some(), "the row is kept");
}

/// M-3: a collection readme's row holds what the old indexer writes for that file, not the
/// create's `COLLECTION_STATUS`. Its subject is the row, so it runs in a mixed umbrella (Task 12);
/// on a stopped checkout the readme gets no row
/// ([`a_derived_create_on_a_stopped_checkout_writes_no_row`]).
#[tokio::test]
async fn a_derived_collection_create_rows_the_status_reindex_writes() {
    let (_tmp, root, ctx) = mixed_umbrella(&[(BOX_README, BOX)]);

    create(&ctx, collection_args()).await.unwrap();

    let row = row_of(&ctx, &root, FRICTIONS).expect("the readme has a row");
    let indexed = Catalog::open_in_memory().unwrap();
    crate::librarian::indexer::index_repo_sync(
        &indexed,
        &ctx.rules,
        &root,
        &globset::GlobSet::empty(),
        false,
        false,
        false,
    )
    .unwrap();
    let reindexed = artifact::get(&indexed, &row.id)
        .unwrap()
        .expect("the old indexer rows the readme");
    assert_eq!(
        (row.kind.as_str(), row.status.as_str()),
        (reindexed.kind.as_str(), reindexed.status.as_str()),
        "the row is the indexer's"
    );
    assert_ne!(row.status, "active", "not the create's collection status");
}

/// R3, R19: a create in a linked worktree writes the worktree's file and a row at the worktree's
/// path, forks nothing, and leaves the main checkout's rows byte-identical. Its subject is the row,
/// so it runs in a mixed umbrella (Task 12); the stopped twin is
/// [`a_derived_create_in_a_stopped_worktree_writes_no_row_and_leaves_the_main_row_byte_identical`].
#[tokio::test]
async fn a_derived_create_in_a_worktree_writes_the_worktree_file_and_leaves_the_main_row_byte_identical(
) {
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, ALPHA_TEXT)]);
    let main_row = TestArtifactRowBuilder::new(&id_at(&main, ALPHA))
        .with_abs_path(main.join(ALPHA))
        .with_kind("spec")
        .with_status("draft")
        .with_title("Alpha")
        .build();
    let (_sibling, ctx) = in_mixed_umbrella(project, std::slice::from_ref(&main_row));
    let main_before = raw_row(&ctx, &main_row.id);

    let out = create(&ctx, plain_args("docs/new.md", "New"))
        .await
        .unwrap();

    assert_eq!(out["rel_path"], json!("docs/new.md"), "{out}");
    assert!(wt.join("docs/new.md").is_file());
    assert!(
        !main.join("docs/new.md").exists(),
        "the main checkout is untouched"
    );
    assert_eq!(
        raw_row(&ctx, &main_row.id),
        main_before,
        "the main row, every column"
    );
    let new_row = row_of(&ctx, &wt, "docs/new.md").expect("a row at the worktree path");
    assert_eq!(new_row.abs_path, wt.join("docs/new.md"));
    assert_eq!(count(&ctx, "artifact"), 2);
    assert_eq!(count(&ctx, "events"), 0, "no worktree_fork");
    assert_eq!(count(&ctx, "artifact_link"), 0, "no worktree_of");
}

/// The stopped twin of
/// [`a_derived_create_in_a_worktree_writes_the_worktree_file_and_leaves_the_main_row_byte_identical`]
/// (Task 12): in a linked worktree of a solo opted-in checkout the create writes the worktree's file
/// and no row, forks nothing, and leaves the main checkout's row byte-identical.
#[tokio::test]
async fn a_derived_create_in_a_stopped_worktree_writes_no_row_and_leaves_the_main_row_byte_identical(
) {
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, ALPHA_TEXT)]);
    let main_row = TestArtifactRowBuilder::new(&id_at(&main, ALPHA))
        .with_abs_path(main.join(ALPHA))
        .with_kind("spec")
        .with_status("draft")
        .with_title("Alpha")
        .build();
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
    assert!(!old_rows_maintained(&ctx, &wt), "precondition");
    let main_before = raw_row(&ctx, &main_row.id);

    let out = create(&ctx, plain_args("docs/new.md", "New"))
        .await
        .unwrap();

    assert_eq!(out, json!({"key": "new", "rel_path": "docs/new.md"}));
    assert!(wt.join("docs/new.md").is_file());
    assert_eq!(frontmatter_id(&wt.join("docs/new.md")), None);
    assert!(!main.join("docs/new.md").exists());
    assert_eq!(raw_row(&ctx, &main_row.id), main_before, "the main row");
    assert_eq!(count(&ctx, "artifact"), 1, "no row at the worktree path");
    assert_eq!(count(&ctx, "events"), 0, "no worktree_fork");
    assert_eq!(count(&ctx, "artifact_link"), 0, "no worktree_of");
}

/// T12-I1: in a stopped linked worktree a create writes no row, and where the key cannot address
/// the file its answer carries `id`, the hash of the session's path (R19). That id resolves in the
/// same session: `doc(get)` names the file before any row exists, a typed write by that id rows
/// the document at that very id, and the id still names the file after. With a main-checkout row
/// at `<main_root>/<rel>` the typed write still rows the worktree path, at the same id.
// mutation: drop the session-path match of `read_by_hex`'s no-row branch.
#[tokio::test]
async fn a_stopped_worktree_resolves_the_id_its_rowless_create_answers() {
    const KEYLESS: &str = "docs/Spec Notes.md";
    for with_main_row in [false, true] {
        let label = if with_main_row {
            "with a main row"
        } else {
            "without a main row"
        };
        let (_tmp, main, wt, project) = linked_worktree(&[]);
        let main_row = TestArtifactRowBuilder::new(&id_at(&main, KEYLESS))
            .with_abs_path(main.join(KEYLESS))
            .with_kind("spec")
            .with_status("draft")
            .with_title("Spec Notes")
            .build();
        let rows: &[ArtifactRow] = if with_main_row {
            std::slice::from_ref(&main_row)
        } else {
            &[]
        };
        let ctx = derived_ctx(project, rows);
        assert!(!old_rows_maintained(&ctx, &wt), "{label}: precondition");

        let out = create(&ctx, plain_args(KEYLESS, "Spec Notes"))
            .await
            .unwrap_or_else(|e| panic!("{label}: create: {e:#}"));
        let id = out["id"]
            .as_str()
            .unwrap_or_else(|| panic!("{label}: a keyless file is answered by id: {out}"))
            .to_string();
        assert_eq!(id, id_at(&wt, KEYLESS), "{label}: the session path's id");
        assert!(row_of(&ctx, &wt, KEYLESS).is_none(), "{label}: no row yet");

        let get = |id: String| {
            let ctx = &ctx;
            async move {
                Artifact
                    .call(ctx, json!({"action": "get", "id": id}))
                    .await
                    .unwrap_or_else(|e| panic!("{label}: get by the answered id: {e:#}"))
            }
        };
        assert_eq!(get(id.clone()).await["rel_path"], json!(KEYLESS), "{label}");

        Artifact
            .call(
                &ctx,
                json!({"action": "event_create", "id": id,
                       "event": {"kind": "note", "payload": {"text": "hello"}}}),
            )
            .await
            .unwrap_or_else(|e| panic!("{label}: event_create by the answered id: {e:#}"));
        let row = row_of(&ctx, &wt, KEYLESS).expect("the typed write rows the document");
        let at_path: Vec<String> = {
            let cat = ctx.catalog.lock();
            let mut stmt = cat
                .conn
                .prepare("SELECT id FROM artifact WHERE abs_path = ?1")
                .unwrap();
            stmt.query_map(
                [crate::util::fs::to_forward_slash(&wt.join(KEYLESS))],
                |r| r.get(0),
            )
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        assert_eq!(
            at_path,
            vec![id.clone()],
            "{label}: the row at the worktree path"
        );
        let forks: i64 = ctx
            .catalog
            .lock()
            .conn
            .query_row(
                "SELECT count(*) FROM events WHERE kind = 'worktree_fork'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(forks, 0, "{label}: no fork, with a main row or without");
        assert_eq!(row.id, id, "{label}: the row has the answered id");
        assert_eq!(row.abs_path, wt.join(KEYLESS), "{label}");
        assert_eq!(get(id.clone()).await["rel_path"], json!(KEYLESS), "{label}");
    }
}

/// Every column of the row `id`, unmasked.
fn raw_row(ctx: &ToolContext, id: &str) -> Vec<String> {
    let cat = ctx.catalog.lock();
    let mut stmt = cat
        .conn
        .prepare("SELECT * FROM artifact WHERE id = ?1")
        .unwrap();
    let width = stmt.column_count();
    stmt.query_row([id], |r| {
        (0..width)
            .map(|i| r.get_ref(i).map(|v| format!("{v:?}")))
            .collect::<Result<Vec<_>, _>>()
    })
    .unwrap()
}

/// The first writer of a path wins: a second create whose file appears between its own check and
/// its publish answers `path exists: <rel_path>` and writes no row; the winner's bytes and row stay.
/// Plain and entry create alike. Its subject is the rows, so it runs in a mixed umbrella (Task 12);
/// the stopped twin is [`two_derived_creates_on_one_path_on_a_stopped_checkout_leave_one_file`].
#[tokio::test]
async fn two_derived_creates_on_one_path_leave_one_file_and_one_row() {
    for (label, rel, winner, loser) in [
        (
            "plain",
            "docs/x.md",
            plain_args("docs/x.md", "Winner"),
            plain_args("docs/x.md", "Loser"),
        ),
        ("entry", PICK_X, entry_args(), entry_args()),
    ] {
        let (tmp, root, ctx) = mixed_umbrella(&[(BOX_README, BOX), (LEDGER_README, LEDGER)]);
        create(&ctx, winner)
            .await
            .unwrap_or_else(|e| panic!("{label}: the winner: {e:#}"));
        let full = root.join(rel);
        let bytes = std::fs::read(&full).unwrap();
        let row = row_of(&ctx, &root, rel).expect("the winner's row");
        // The winner's file is set aside so the loser passes its checks, and comes back just before
        // the loser publishes, as a racing winner's would.
        let aside = tmp.path().join("aside.md");
        std::fs::rename(&full, &aside).unwrap();
        let back = full.clone();
        let _race = crate::util::fs::set_before_publish(move |_| {
            std::fs::rename(&aside, &back).unwrap();
        });

        let msg = refusal(create(&ctx, loser).await);

        assert!(
            msg.contains(&format!("path exists: {rel}")),
            "{label}: {msg}"
        );
        assert_eq!(
            std::fs::read(&full).unwrap(),
            bytes,
            "{label}: the winner's bytes"
        );
        assert_eq!(
            row_of(&ctx, &root, rel),
            Some(row),
            "{label}: the winner's row"
        );
        assert_eq!(
            count(&ctx, "artifact"),
            1,
            "{label}: the loser wrote no row"
        );
    }
}

/// The stopped twin of [`two_derived_creates_on_one_path_leave_one_file_and_one_row`] (Task 12): on
/// a solo opted-in checkout the first writer still wins by the file, the loser answers
/// `path exists: <rel_path>`, the winner's bytes stay, and neither writes a row. Plain and entry
/// create alike.
#[tokio::test]
async fn two_derived_creates_on_one_path_on_a_stopped_checkout_leave_one_file() {
    for (label, rel, winner, loser) in [
        (
            "plain",
            "docs/x.md",
            plain_args("docs/x.md", "Winner"),
            plain_args("docs/x.md", "Loser"),
        ),
        ("entry", PICK_X, entry_args(), entry_args()),
    ] {
        let (tmp, root) = opted_in(&[(BOX_README, BOX), (LEDGER_README, LEDGER)]);
        let ctx = derived_ctx(plain(&root), &[]);
        assert!(!old_rows_maintained(&ctx, &root), "precondition");
        create(&ctx, winner)
            .await
            .unwrap_or_else(|e| panic!("{label}: the winner: {e:#}"));
        let full = root.join(rel);
        let bytes = std::fs::read(&full).unwrap();
        let aside = tmp.path().join("aside.md");
        std::fs::rename(&full, &aside).unwrap();
        let back = full.clone();
        let _race = crate::util::fs::set_before_publish(move |_| {
            std::fs::rename(&aside, &back).unwrap();
        });

        let msg = refusal(create(&ctx, loser).await);

        assert!(
            msg.contains(&format!("path exists: {rel}")),
            "{label}: {msg}"
        );
        assert_eq!(
            std::fs::read(&full).unwrap(),
            bytes,
            "{label}: the winner's bytes"
        );
        assert_eq!(count(&ctx, "artifact"), 0, "{label}: no row");
    }
}

/// A failure after the publish (the augmentation write) removes the call's own file and the row
/// `ensure_old_row` inserted, and the refusal names the file by `rel_path`.
#[tokio::test]
async fn a_derived_create_whose_augmentation_write_fails_removes_its_file_and_its_inserted_row_and_names_rel_path(
) {
    let (tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    trip_augmentation_inserts(&ctx);

    let msg = refusal(
        create(
            &ctx,
            json!({"rel_path": "docs/x.md", "kind": "tracker", "title": "X", "body": "b",
                   "augment": {"prompt": "p"}}),
        )
        .await,
    );

    assert!(!root.join("docs/x.md").exists(), "the file is removed");
    assert_eq!(count(&ctx, "artifact"), 0, "the inserted row is taken back");
    assert_eq!(count(&ctx, "artifact_augmentation"), 0);
    assert!(msg.contains("docs/x.md"), "names rel_path: {msg}");
    assert!(msg.contains("augmentation tripwire"), "the cause: {msg}");
    assert_names_no_path(&[msg], &[tmp.path(), &root]);
}

/// A trigger that refuses every insert into `artifact_augmentation`.
fn trip_augmentation_inserts(ctx: &ToolContext) {
    ctx.catalog
        .lock()
        .conn
        .execute_batch(
            "CREATE TRIGGER aug_tripwire BEFORE INSERT ON artifact_augmentation
             BEGIN SELECT RAISE(ABORT, 'augmentation tripwire'); END;",
        )
        .unwrap();
}

/// N-9 / N-10b: a refusal from inside `ensure_old_row` (an id another path's row holds) comes after
/// the publish: the file is removed, no row is added, and the refusal is `ensure_old_row`'s, naming
/// rel paths only. `ensure_old_row` runs where rows are kept, so it runs in a mixed umbrella (Task
/// 12); the stopped twin is [`a_stopped_checkout_create_never_reaches_ensure_old_row`].
#[tokio::test]
async fn a_derived_create_refused_inside_ensure_old_row_removes_its_file() {
    let (tmp, root, ctx) = mixed_umbrella(&[("docs/old.md", ALPHA_TEXT)]);
    let holder = TestArtifactRowBuilder::new(&id_at(&root, "docs/x.md"))
        .with_abs_path(root.join("docs/old.md"))
        .build();
    artifact::upsert(&ctx.catalog.lock(), &holder).unwrap();

    let err = create(&ctx, plain_args("docs/x.md", "X"))
        .await
        .expect_err("the id is held at another path");

    let msg = format!("{err:#}");
    assert!(
        err.downcast_ref::<super::LibrarianRecoverableError>()
            .is_some(),
        "a recoverable refusal: {msg}"
    );
    assert!(
        msg.contains("cannot get an old-catalog row")
            && msg.contains("`docs/x.md`")
            && msg.contains("`docs/old.md`"),
        "ensure_old_row's refusal: {msg}"
    );
    assert!(!root.join("docs/x.md").exists(), "the file is removed");
    assert_eq!(count(&ctx, "artifact"), 1, "no row was added");
    assert_eq!(
        artifact::get(&ctx.catalog.lock(), &holder.id).unwrap(),
        Some(holder),
        "the holder is unchanged"
    );
    assert_names_no_path(&[msg], &[tmp.path(), &root]);
}

/// The stopped twin of [`a_derived_create_refused_inside_ensure_old_row_removes_its_file`] (Task
/// 12): a create that writes no row never asks `ensure_old_row`, so the id another path's row holds
/// refuses nothing: the file is written, no row is added and the holder is unchanged.
#[tokio::test]
async fn a_stopped_checkout_create_never_reaches_ensure_old_row() {
    let (_tmp, root) = opted_in(&[("docs/old.md", ALPHA_TEXT)]);
    let holder = TestArtifactRowBuilder::new(&id_at(&root, "docs/x.md"))
        .with_abs_path(root.join("docs/old.md"))
        .build();
    let ctx = derived_ctx(plain(&root), std::slice::from_ref(&holder));
    assert!(!old_rows_maintained(&ctx, &root), "precondition");

    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();

    assert!(root.join("docs/x.md").is_file(), "the file is written");
    assert_eq!(count(&ctx, "artifact"), 1, "no row was added");
    assert_eq!(
        artifact::get(&ctx.catalog.lock(), &holder.id).unwrap(),
        Some(holder),
        "the holder is unchanged"
    );
}

/// A prefix claim is checked against the documents of the index, so a file the old catalog has no
/// row for still owns its prefix; the owner is named below the git root.
#[tokio::test]
async fn a_derived_create_refuses_a_taken_prefix_named_by_a_file_the_catalog_has_no_row_for() {
    let (tmp, root) = opted_in(&[(OWNER, OWNER_TEXT)]);
    let ctx = derived_ctx(plain(&root), &[]);

    let msg = refusal(
        create(
            &ctx,
            json!({"rel_path": "docs/b.md", "kind": "tracker", "title": "B", "body": "b",
                   "extra": {"entry_prefix": "R"}}),
        )
        .await,
    );

    assert!(
        msg.contains("already taken") && msg.contains(&format!("`R` is owned by {OWNER}")),
        "{msg}"
    );
    assert!(!root.join("docs/b.md").exists(), "nothing was written");
    assert_eq!(count(&ctx, "artifact"), 0);
    assert_names_no_path(&[msg], &[tmp.path(), &root]);

    // A claim of a shared prefix needs no owner check.
    create(
        &ctx,
        json!({"rel_path": "docs/log.md", "kind": "tracker", "title": "Log", "body": "b",
               "extra": {"entry_prefix": "F"}}),
    )
    .await
    .unwrap();
}

/// R24: a create that claims no prefix reads no index, so it writes on an index that cannot be
/// opened. It asserts the row, so it runs in a mixed umbrella (Task 12); on a stopped checkout it
/// writes the file and no row, and the upkeep rule reads no index either.
#[tokio::test]
async fn a_derived_create_that_claims_no_prefix_writes_on_a_broken_index() {
    let (_tmp, root, ctx) = mixed_umbrella(&[]);
    break_derived_index(&root);

    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();

    assert!(root.join("docs/x.md").is_file());
    assert!(row_of(&ctx, &root, "docs/x.md").is_some());

    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    assert!(!old_rows_maintained(&ctx, &root), "precondition");
    break_derived_index(&root);
    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert!(root.join("docs/x.md").is_file());
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// `augment` on a derived create writes the augmentation on the row it ensured.
#[tokio::test]
async fn a_derived_create_with_augment_writes_the_augmentation() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);

    create(
        &ctx,
        json!({"rel_path": "docs/t.md", "kind": "tracker", "title": "T", "body": "b",
               "augment": {"prompt": "refresh me"}}),
    )
    .await
    .unwrap();

    let aug = crate::librarian::catalog::augmentation::get(
        &ctx.catalog.lock(),
        &id_at(&root, "docs/t.md"),
    )
    .unwrap()
    .expect("the augmentation is on the row");
    assert_eq!(aug.prompt, "refresh me");
}

/// The old indexer's rules a subproject create is classified by: a tag only a path below the git
/// root matches.
const SUB_RULES: &str =
    "[[rule]]\nglob = \"sub/docs/*.md\"\nkind = \"spec\"\ntags = [\"sub-rule\"]\n";

/// R24: in a monorepo subproject the file lands in the project folder, as today, and the row facts
/// use the path below the git root (its id, and the rules that match that path). Its subject is the
/// row, so the checkout is in a mixed umbrella (Task 12). On a stopped checkout (the same session
/// with no umbrella) the file lands in the same place and no row is written.
#[tokio::test]
async fn a_monorepo_subproject_create_rows_its_path_below_the_git_root() {
    let (_tmp, root) = opted_in(&[("sub/README.md", "# Sub\n")]);
    let (_sibling_tmp, sibling) = sibling_repo();
    let session = |umbrellas: Vec<Umbrella>| {
        let project = CurrentProject {
            abs_path: root.join("sub"),
            ..plain(&root)
        };
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_umbrellas(umbrellas)
            .with_current_project(Arc::new(project))
            .with_derived_reads()
            .with_rules(crate::librarian::classify::load_rules(SUB_RULES).unwrap())
            .build()
    };
    let ctx = session(vec![Umbrella {
        name: "u".into(),
        members: vec![root.clone(), sibling],
    }]);
    assert!(old_rows_maintained(&ctx, &root), "precondition: rows kept");

    let out = create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();

    assert_eq!(out["rel_path"], json!("sub/docs/x.md"), "{out}");
    assert!(root.join("sub/docs/x.md").is_file());
    let row = row_of(&ctx, &root, "sub/docs/x.md").expect("the id of the path below the git root");
    assert_eq!(row.abs_path, root.join("sub/docs/x.md"));
    assert!(
        row.tags.contains(&"sub-rule".to_string()),
        "classified by its path below the git root: {:?}",
        row.tags
    );

    let ctx = session(vec![]);
    assert!(!old_rows_maintained(&ctx, &root), "precondition: stopped");
    let out = create(&ctx, plain_args("docs/y.md", "Y")).await.unwrap();
    assert_eq!(out["rel_path"], json!("sub/docs/y.md"), "{out}");
    assert!(root.join("sub/docs/y.md").is_file());
    assert_eq!(count(&ctx, "artifact"), 0, "no row");
}

/// E4a-R10: no refusal of the derived create names an absolute path or `reindex`, whichever it is.
/// The cases that need a symbolic link or a directory mode are in
/// [`refusals_through_links_and_modes_name_no_absolute_path`] (unix only).
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let (tmp, root) = opted_in(&[
        (ALPHA, ALPHA_TEXT),
        (BOX_README, BOX),
        (LEDGER_README, LEDGER),
        (OWNER, OWNER_TEXT),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    let mut texts = Vec::new();

    // A path that exists, plain mode.
    let msg = refusal(create(&ctx, plain_args(ALPHA, "A")).await);
    assert!(msg.contains("path exists: docs/alpha.md"), "{msg}");
    texts.push(msg);
    // A path that appears before the publish, exclusive mode.
    {
        let racer = root.join(PICK_X);
        let _race = crate::util::fs::set_before_publish(move |_| {
            std::fs::write(&racer, "RACER").unwrap();
        });
        let msg = refusal(create(&ctx, entry_args()).await);
        assert!(msg.contains(&format!("path exists: {PICK_X}")), "{msg}");
        texts.push(msg);
    }
    // A taken prefix.
    texts.push(refusal(
        create(
            &ctx,
            json!({"rel_path": "docs/b.md", "kind": "tracker", "title": "B", "body": "b",
                   "extra": {"entry_prefix": "R"}}),
        )
        .await,
    ));
    // A failed transaction after the publish.
    trip_augmentation_inserts(&ctx);
    texts.push(refusal(
        create(
            &ctx,
            json!({"rel_path": "docs/aug.md", "kind": "tracker", "title": "A", "body": "b",
                   "augment": {"prompt": "p"}}),
        )
        .await,
    ));

    assert_eq!(texts.len(), 4);
    assert_names_no_path(&texts, &[tmp.path(), &root]);
}

/// [`refusals_name_no_absolute_path`] for the cases a unix file system sets up: a symbolic link at
/// the path, a parent that leaves the repository through a link, and a parent this user cannot
/// write to.
#[cfg(unix)]
#[tokio::test]
async fn refusals_through_links_and_modes_name_no_absolute_path() {
    use std::os::unix::fs::PermissionsExt;
    let (tmp, root) = opted_in(&[(ALPHA, ALPHA_TEXT)]);
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(outside.join("missing.md"), root.join("docs/link.md")).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("docs/esc")).unwrap();
    let ctx = derived_ctx(plain(&root), &[]);
    let mut texts = Vec::new();

    // A symbolic link, and a parent that leaves the repository.
    texts.push(refusal(create(&ctx, plain_args("docs/link.md", "L")).await));
    texts.push(refusal(
        create(&ctx, plain_args("docs/esc/new.md", "E")).await,
    ));
    // An unwritable parent.
    let ro = root.join("docs/ro");
    std::fs::create_dir_all(&ro).unwrap();
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
    let probe = std::fs::File::create(ro.join("probe")).is_ok();
    if probe {
        eprintln!("the unwritable-parent case skipped: a directory's mode does not bind this user");
    } else {
        let msg = refusal(create(&ctx, plain_args("docs/ro/x.md", "R")).await);
        assert!(
            msg.contains("could not write docs/ro/x.md; nothing was written"),
            "{msg}"
        );
        texts.push(msg);
    }
    std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(texts.len(), if probe { 2 } else { 3 });
    assert_names_no_path(&texts, &[tmp.path(), &root, &outside]);
}

/// R15, R18 (Task 12): on a solo opted-in checkout with writes on, the old catalog's rows are not
/// kept, so a derived create, plain, entry and collection, writes its file and no row: the old
/// catalog is as it was. Each answer names the file by key and `rel_path`, and keeps `id` (the hash
/// of the file's path) only where the key cannot address it. A create in a linked worktree of such a
/// checkout writes no row either.
// mutation: call `ensure_old_row` whatever `old_rows_maintained` answers; answer a rowless create
// with an `id` the key can address.
#[tokio::test]
async fn a_derived_create_on_a_stopped_checkout_writes_no_row() {
    let (_tmp, root) = opted_in(&[
        ("docs/a/dup.md", "# A\n"),
        (BOX_README, BOX),
        (LEDGER_README, LEDGER),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);
    assert!(
        !old_rows_maintained(&ctx, &root),
        "precondition: the checkout's rows are not kept"
    );
    let before = catalog_snapshot(&ctx, &root);

    let answers = [
        (
            create(&ctx, plain_args("docs/x.md", "X")).await,
            json!({"key": "x", "rel_path": "docs/x.md"}),
        ),
        (
            create(&ctx, entry_args()).await,
            json!({"key": "pick-x", "rel_path": PICK_X, "collection": "d"}),
        ),
        (
            create(&ctx, collection_args()).await,
            json!({"key": "d-frictions", "rel_path": FRICTIONS, "collection": "d/frictions"}),
        ),
        (
            create(&ctx, plain_args("docs/b/dup.md", "Dup")).await,
            json!({"key": "dup", "rel_path": "docs/b/dup.md", "id": id_at(&root, "docs/b/dup.md")}),
        ),
    ];
    for (out, expected) in answers {
        let out = out.unwrap_or_else(|e| panic!("{expected}: {e:#}"));
        assert_eq!(out, expected);
    }
    for rel in ["docs/x.md", PICK_X, FRICTIONS, "docs/b/dup.md"] {
        assert!(root.join(rel).is_file(), "{rel} is written");
        assert_eq!(frontmatter_id(&root.join(rel)), None, "{rel}: no `id:`");
    }
    assert_eq!(count(&ctx, "artifact"), 0, "no row");
    assert_eq!(
        catalog_snapshot(&ctx, &root),
        before,
        "the old catalog as it was"
    );

    let (_tmp, _main, wt, project) = linked_worktree(&[]);
    let ctx = derived_ctx(project, &[]);
    assert!(!old_rows_maintained(&ctx, &wt), "precondition (worktree)");
    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert!(wt.join("docs/x.md").is_file());
    assert_eq!(
        frontmatter_id(&wt.join("docs/x.md")),
        None,
        "worktree: no `id:`"
    );
    assert_eq!(count(&ctx, "artifact"), 0, "no row in the worktree");
}

/// R15 (Task 12): `augment` on a stopped checkout still needs the row (the augmentation lives in the
/// old catalog), so the create writes its row through `ensure_old_row` and the augmentation on it.
#[tokio::test]
async fn a_derived_create_with_augment_on_a_stopped_checkout_writes_its_row_and_augmentation() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    assert!(!old_rows_maintained(&ctx, &root), "precondition");

    create(
        &ctx,
        json!({"rel_path": "docs/t.md", "kind": "tracker", "title": "T", "body": "b",
               "augment": {"prompt": "refresh me"}}),
    )
    .await
    .unwrap();

    let row = row_of(&ctx, &root, "docs/t.md").expect("the row the augmentation needs");
    assert_eq!(row.file_sha256, sha_of(&root.join("docs/t.md")));
    assert_eq!(count(&ctx, "artifact"), 1);
    let aug = crate::librarian::catalog::augmentation::get(&ctx.catalog.lock(), &row.id)
        .unwrap()
        .expect("the augmentation is on the row");
    assert_eq!(aug.prompt, "refresh me");
}

/// R11 (Task 12): in an umbrella whose other member has not opted in, the opted-in checkout keeps
/// its rows, so a derived create writes its row.
#[tokio::test]
async fn a_derived_create_in_a_mixed_umbrella_writes_its_row() {
    let (_tmp, root, ctx) = mixed_umbrella(&[]);
    assert!(old_rows_maintained(&ctx, &root), "precondition");

    let out = create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();

    assert_eq!(out, json!({"key": "x", "rel_path": "docs/x.md"}));
    let row = row_of(&ctx, &root, "docs/x.md").expect("a row at the id the path gives");
    assert_eq!(row.source.as_deref(), Some("generated"));
    assert_eq!(row.file_sha256, sha_of(&root.join("docs/x.md")));
    assert_eq!(count(&ctx, "artifact"), 1);
}

/// I-4 (Task 12): the temp-workspace guard keeps temp rows out of a shared catalog, and on the
/// derived arm `ensure_old_row` runs it before each insert. A stopped checkout's create that writes
/// no row is not refused; one with `augment` needs its row, so it is refused and its file removed.
#[tokio::test]
async fn a_derived_create_on_a_stopped_checkout_asks_the_temp_guard_only_for_a_row() {
    use crate::librarian::derived::guard::IGNORE_LINE;
    let (_scratch, env, inside, outside) =
        crate::librarian::tools::temp_write_guard::synthetic_temp();
    let root = inside.join("checkout");
    let ignore = format!("{IGNORE_LINE}\n");
    crate::librarian::derived::testkit::committed_checkout(&root, &[(".gitignore", &ignore)]);
    let ctx = TestToolContextBuilder::new(Catalog::open(&outside.join("catalog.db")).unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .with_temp_guard(env)
        .build();
    assert!(!old_rows_maintained(&ctx, &root), "precondition");

    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert!(root.join("docs/x.md").is_file());
    assert_eq!(count(&ctx, "artifact"), 0);

    let msg = refusal(
        create(
            &ctx,
            json!({"rel_path": "docs/t.md", "kind": "tracker", "title": "T", "body": "b",
                   "augment": {"prompt": "p"}}),
        )
        .await,
    );
    assert!(msg.contains("temp dir"), "the guard refuses the row: {msg}");
    assert!(!root.join("docs/t.md").exists(), "the file is removed");
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// R19, R25 (Task 12): documents a stopped checkout's create wrote with no row are rowed on demand
/// by the typed writes that need a row: `append_entry` with a cite (its `entry_cite` rows need the
/// ledger's row), `event_create` and `link` by key succeed, and the old catalog grows by exactly the
/// row of each document they touch, at its own path.
#[tokio::test]
async fn a_typed_write_after_a_rowless_create_rows_the_document_on_demand() {
    const LOG: &str = "docs/trackers/log.md";
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    assert!(!old_rows_maintained(&ctx, &root), "precondition");
    for (rel, args) in [
        ("docs/made.md", plain_args("docs/made.md", "made")),
        ("docs/other.md", plain_args("docs/other.md", "other")),
        (
            LOG,
            json!({"rel_path": LOG, "kind": "tracker", "title": "Log", "status": "active",
                   "extra": {"entry_prefix": ["F", "W"]},
                   "body": "| ID | Title |\n|----|-------|\n\n## Archive\n\nOld things.\n"}),
        ),
    ] {
        create(&ctx, args)
            .await
            .unwrap_or_else(|e| panic!("create {rel}: {e:#}"));
    }
    assert_eq!(count(&ctx, "artifact"), 0, "the creates wrote no row");

    let rowed = |ctx: &ToolContext| -> Vec<String> {
        ["docs/made.md", "docs/other.md", LOG]
            .into_iter()
            .filter(|rel| row_of(ctx, &root, rel).is_some())
            .map(str::to_string)
            .collect()
    };
    Artifact
        .call(
            &ctx,
            json!({"action": "append_entry", "id": "log", "id_prefix": "F", "title": "First",
                   "body": "It broke.", "anchor_heading": "## Archive",
                   "cites": ["docs/other.md"]}),
        )
        .await
        .unwrap_or_else(|e| panic!("append_entry by key: {e:#}"));
    assert_eq!(rowed(&ctx), vec![LOG.to_string()]);
    assert_eq!(count(&ctx, "artifact"), 1);

    Artifact
        .call(
            &ctx,
            json!({"action": "event_create", "id": "made",
                   "event": {"kind": "note", "payload": {"text": "hello"}}}),
        )
        .await
        .unwrap_or_else(|e| panic!("event_create by key: {e:#}"));
    assert_eq!(
        rowed(&ctx),
        vec!["docs/made.md".to_string(), LOG.to_string()]
    );
    assert_eq!(count(&ctx, "artifact"), 2);

    Artifact
        .call(
            &ctx,
            json!({"action": "link", "src_id": "made", "dst_id": "other", "rel": "implements"}),
        )
        .await
        .unwrap_or_else(|e| panic!("link by key: {e:#}"));
    assert_eq!(
        rowed(&ctx),
        vec![
            "docs/made.md".to_string(),
            "docs/other.md".to_string(),
            LOG.to_string()
        ]
    );
    assert_eq!(count(&ctx, "artifact"), 3);
    assert_eq!(count(&ctx, "artifact_link"), 1);
}

// ---- E7c-1 Task 6: the write guard (R1) and `repo` (R8) ----

/// A context that reads `root`'s derived index although `root` has not opted in, the old catalog
/// holding the row the old indexer makes for each of `rows`: what a write guard test needs, where
/// [`derived_ctx`] insists on an opted-in checkout.
fn not_opted_ctx(root: &Path, rows: &[&str]) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for rel in rows {
        artifact::upsert(
            &cat,
            &crate::librarian::tools::testfixture::indexed_row(root, rel),
        )
        .unwrap();
    }
    TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .with_derived_reads()
        .build()
}

/// Every file below `dir` outside `.git`, one line per file with its content hash, sorted.
fn tree_listing(dir: &Path) -> String {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            // The checkout write lock's own files are made by the call's gate, not by the call.
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == ".git" || name.starts_with("checkout.lock") {
                continue;
            }
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                out.push(format!(
                    "{} {}",
                    path.strip_prefix(base).unwrap().display(),
                    sha_of(&path)
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out.join("\n")
}

/// A box create at `docs/boxes/e/readme.md`.
fn box_args() -> Value {
    json!({"kind": "box", "rel_path": "docs/boxes/e/readme.md", "title": "E"})
}

/// The four ways a call creates: plain, entry, collection, box.
fn the_four_creates() -> [(&'static str, Value); 4] {
    [
        ("plain", plain_args("docs/new.md", "New")),
        ("entry", entry_args()),
        ("collection", collection_args()),
        ("box", box_args()),
    ]
}

/// Every refusal of `messages` is the write guard's: its own text, the line to commit and the file
/// that takes it, and no absolute path.
fn assert_guard_refusals(messages: &[String], root: &Path) {
    assert!(!messages.is_empty());
    for msg in messages {
        assert!(msg.contains("has not opted in"), "{msg}");
        assert!(msg.contains("/.codescout/derived.db*"), "{msg}");
        assert!(msg.contains(".gitignore"), "{msg}");
        assert!(
            !msg.contains(&root.display().to_string()),
            "names an absolute path: {msg}"
        );
    }
}

/// R1 (E7c-1): a create in a checkout that has not opted in is refused with the line to commit,
/// whichever way it creates (plain, entry, collection, box), with `repo` naming the session's own
/// root or without it: no file, no directory and no old-catalog row appears, and the files and
/// the catalog are as they were. The old catalog holds a row for each document, so a write that
/// ran anyway would have found it.
#[tokio::test]
async fn a_write_in_a_checkout_that_has_not_opted_in_is_refused_and_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    crate::librarian::derived::testkit::committed_checkout(
        &root,
        &[
            (ALPHA, ALPHA_TEXT),
            (BOX_README, BOX),
            (LEDGER_README, LEDGER),
        ],
    );
    let ctx = not_opted_ctx(&root, &[ALPHA, BOX_README, LEDGER_README]);
    let files_before = tree_listing(&root);
    let catalog_before = catalog_snapshot(&ctx, &root);
    assert_eq!(count(&ctx, "artifact"), 3, "precondition: the old rows");

    let mut messages = Vec::new();
    for (_, args) in the_four_creates() {
        let mut with_repo = args.clone();
        with_repo["repo"] = json!("r");
        messages.push(refusal(create(&ctx, args).await));
        messages.push(refusal(create(&ctx, with_repo).await));
    }
    // Into the verb, past the dispatcher.
    for (_, args) in the_four_creates() {
        messages.push(refusal(super::create::call(&ctx, args).await));
    }
    assert_guard_refusals(&messages, &root);

    assert_eq!(tree_listing(&root), files_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
    assert_eq!(count(&ctx, "artifact"), 3);
}

/// A checkout whose derived catalog git ignores only through `.git/info/exclude` has not opted in
/// (the committed `.gitignore` lacks the line), although the derived index can be read there: the
/// write guard refuses it with its own text, for the plain create and for the lifecycle creates,
/// where the resolver of a derived write would accept it.
/// Mutation: replace `derived_checkout_for_write(ctx)?` in `create::write_project` by
/// `ctx.current_project` -> the files are written.
#[tokio::test]
async fn a_checkout_that_ignores_the_index_only_through_info_exclude_is_refused_by_the_guard() {
    let (_tmp, root) = crate::librarian::derived::testkit::ignored_only_by_info_exclude(&[
        (BOX_README, BOX),
        (LEDGER_README, LEDGER),
    ]);
    let ctx = not_opted_ctx(&root, &[]);
    let files_before = tree_listing(&root);
    let catalog_before = catalog_snapshot(&ctx, &root);

    let mut messages = Vec::new();
    for (_, args) in the_four_creates() {
        messages.push(refusal(create(&ctx, args).await));
    }
    assert_guard_refusals(&messages, &root);

    assert_eq!(tree_listing(&root), files_before);
    assert_eq!(catalog_snapshot(&ctx, &root), catalog_before);
}

/// R1 (E7c-1): a create with no project is refused with its own text, before any change.
#[tokio::test]
async fn a_create_with_no_project_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: tmp.path().to_path_buf(),
        })
        .build();

    for (label, args) in the_four_creates() {
        let msg = refusal(create(&ctx, args).await);
        assert!(msg.contains("no project is active"), "{label}: {msg}");
    }
    assert_eq!(count(&ctx, "artifact"), 0);
    assert!(std::fs::read_dir(tmp.path()).unwrap().next().is_none());
}

/// A context over the opted-in checkout at `root` whose workspace holds a second root, `other`,
/// at `other_path`: a root the session's checkout is not.
fn two_root_ctx(root: &Path, other_path: &Path) -> ToolContext {
    TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.to_path_buf(),
        })
        .with_root(Root {
            name: "other".into(),
            path: other_path.to_path_buf(),
        })
        .with_current_project(Arc::new(plain(root)))
        .with_derived_reads()
        .build()
}

/// R8 (E7c-1): `repo` names the session's own root, and nothing else. A `repo` naming another root
/// of the workspace, or none, is refused with the remedy (`workspace=<that repository>`), for the
/// plain create and the lifecycle creates, and no file appears in either checkout.
#[tokio::test]
async fn a_repo_naming_another_root_is_refused_with_the_workspace_remedy() {
    let files = [(BOX_README, BOX), (LEDGER_README, LEDGER)];
    let (_tmp, root) = opted_in(&files);
    let (_other_tmp, other) = opted_in(&files);
    let ctx = two_root_ctx(&root, &other);
    let (root_before, other_before) = (tree_listing(&root), tree_listing(&other));

    let mut messages = Vec::new();
    for (_, args) in the_four_creates() {
        for name in ["other", "nowhere"] {
            let mut args = args.clone();
            args["repo"] = json!(name);
            messages.push(refusal(create(&ctx, args).await));
        }
    }
    for msg in &messages {
        assert!(msg.contains("workspace=<"), "{msg}");
        assert!(msg.contains("`repo`"), "{msg}");
    }
    assert_names_no_path(&messages, &[&root, &other]);
    assert_eq!(tree_listing(&root), root_before);
    assert_eq!(tree_listing(&other), other_before);
    assert_eq!(count(&ctx, "artifact"), 0);
}

/// R8 (E7c-1): `repo` naming the session's own root writes as the same call without `repo`: the
/// same answer, the same file bytes (no `id:` in the frontmatter) and the same old catalog.
#[tokio::test]
async fn a_repo_naming_the_sessions_own_root_writes_as_without_repo() {
    let files = [(BOX_README, BOX), (LEDGER_README, LEDGER)];
    let mut runs = Vec::new();
    for with_repo in [false, true] {
        let (_tmp, root) = opted_in(&files);
        let ctx = derived_ctx(plain(&root), &[]);
        let mut answers = Vec::new();
        for (label, mut args) in the_four_creates() {
            if with_repo {
                args["repo"] = json!("r");
            }
            let out = create(&ctx, args)
                .await
                .unwrap_or_else(|e| panic!("{label}, repo={with_repo}: {e:#}"));
            answers.push(out);
        }
        runs.push((
            answers,
            tree_listing(&root),
            catalog_snapshot(&ctx, &root),
            frontmatter_id(&root.join("docs/new.md")),
        ));
    }
    assert_eq!(runs[0], runs[1], "repo naming the own root changes nothing");
    assert_eq!(runs[1].3, None, "the derived arm writes no `id:`");
}

/// R8 (E7c-1): `repo` is judged before the opt-in. In a checkout that has not opted in (committed
/// `.gitignore` without the line, and one that ignores the index only through `.git/info/exclude`),
/// a `repo` naming another root or no root is refused with the workspace remedy, never with the
/// opt-in line, which an agent would commit into a repository it did not mean to write; nothing
/// changes. `repo` naming the session's own root reaches the guard and gets the opt-in refusal.
/// Mutation: ask `derived_checkout_for_write` before `repo` in `create::write_project` -> the first
/// two refusals carry `has not opted in`.
#[tokio::test]
async fn a_repo_naming_another_root_is_refused_before_the_opt_in_is_asked() {
    let files = [(BOX_README, BOX), (LEDGER_README, LEDGER)];
    let tmp = tempfile::tempdir().unwrap();
    let plain_root = std::fs::canonicalize(tmp.path()).unwrap().join("plain");
    crate::librarian::derived::testkit::committed_checkout(&plain_root, &files);
    let (_excl_tmp, excl_root) =
        crate::librarian::derived::testkit::ignored_only_by_info_exclude(&files);
    let (_other_tmp, other) = opted_in(&files);
    for root in [&plain_root, &excl_root] {
        let ctx = two_root_ctx(root, &other);
        let (files_before, other_before) = (tree_listing(root), tree_listing(&other));
        let catalog_before = catalog_snapshot(&ctx, root);

        let mut messages = Vec::new();
        for (_, args) in the_four_creates() {
            for name in ["other", "nowhere"] {
                let mut args = args.clone();
                args["repo"] = json!(name);
                messages.push(refusal(create(&ctx, args).await));
            }
        }
        for msg in &messages {
            assert!(msg.contains("workspace=<"), "{msg}");
            assert!(!msg.contains("has not opted in"), "{msg}");
        }
        assert_names_no_path(&messages, &[root, &other]);
        assert_eq!(tree_listing(root), files_before);
        assert_eq!(tree_listing(&other), other_before);
        assert_eq!(catalog_snapshot(&ctx, root), catalog_before);

        let mut own = Vec::new();
        for (_, mut args) in the_four_creates() {
            args["repo"] = json!("r");
            own.push(refusal(create(&ctx, args).await));
        }
        assert_guard_refusals(&own, root);
        assert_eq!(tree_listing(root), files_before);
    }
}

/// R8 (E7c-1): in a monorepo subproject the root `r` is the git root and the session writes into
/// the folder `sub` below it, so `repo=r` is refused with a text that says so, names no absolute
/// path and does not claim the root is another checkout; the same call without `repo` writes below
/// the folder.
#[tokio::test]
async fn a_repo_naming_the_git_root_of_a_subproject_session_is_refused_with_the_folder() {
    let (_tmp, root) = opted_in(&[("sub/README.md", "# Sub\n")]);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(CurrentProject {
            abs_path: root.join("sub"),
            ..plain(&root)
        }))
        .with_derived_reads()
        .build();
    let before = tree_listing(&root);

    let mut args = plain_args("docs/x.md", "X");
    args["repo"] = json!("r");
    let msg = refusal(create(&ctx, args).await);

    assert!(msg.contains("`repo` names the root `r`"), "{msg}");
    assert!(msg.contains("the folder `sub` of that checkout"), "{msg}");
    assert!(msg.contains("leave `repo` out"), "{msg}");
    assert!(!msg.contains("is not that checkout"), "{msg}");
    assert_names_no_path(&[msg], &[&root]);
    assert_eq!(tree_listing(&root), before);

    let out = create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert_eq!(out["rel_path"], json!("sub/docs/x.md"), "{out}");
}

/// The protected-file refusal of a create at `.codescout/project.toml` names the file by its
/// `rel_path`, and no absolute path.
#[tokio::test]
async fn a_create_at_a_protected_config_file_is_refused_without_an_absolute_path() {
    let (_tmp, root, ctx) = mixed_umbrella(&[("docs/a.md", "# A\n")]);

    let text = refusal(create(&ctx, plain_args(".codescout/project.toml", "P")).await);

    assert!(text.contains("configuration file"), "the refusal: {text}");
    assert!(
        text.contains("'.codescout/project.toml'"),
        "names the file by its rel_path: {text}"
    );
    assert_names_no_path(&[text], &[root.as_path()]);
    assert!(!root.join(".codescout/project.toml").exists());
}
