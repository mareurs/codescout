//! The derived arm of `doc(create)` (E6b Task 8, R15, R24, O-1): on an opted-in checkout plain,
//! entry and collection create publish the file first (no clobber), then row it through
//! `ensure_old_row`, then write the augmentation and the registration in one short transaction. A
//! failure after the publish removes the call's own file and takes back a row it inserted. The file
//! carries no `id:`, the row holds the indexer's formula, and no refusal names an absolute path.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    break_derived_index, catalog_snapshot, derived_ctx, id_at, old_arm_legs, plain,
};
use crate::librarian::workspace::Root;

/// A named-key ledger `d`: an entry's key is its title's slug.
const LEDGER_README: &str = "docs/trackers/ledgers/d/readme.md";
const LEDGER: &str = "---\ntitle: Decisions\nentry_kinds: [decision]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: name\n---\n\n# Decisions\n";
/// Where the entry `Pick X` of `d` lands.
const PICK_X: &str = "docs/trackers/ledgers/d/pick-x.md";
/// Where a new collection `frictions` lands.
const FRICTIONS: &str = "docs/trackers/ledgers/frictions/readme.md";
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
/// path; the answer names it by key and keeps `id` only where the key cannot address it.
#[tokio::test]
async fn a_derived_plain_create_writes_the_file_then_one_row_at_its_path() {
    let (_tmp, root) = opted_in(&[("docs/a/dup.md", "# A\n")]);
    let ctx = derived_ctx(plain(&root), &[]);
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
/// linked worktree.
#[tokio::test]
async fn a_derived_create_writes_no_frontmatter_id() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert_eq!(frontmatter_id(&root.join("docs/x.md")), None);
    assert!(
        row_of(&ctx, &root, "docs/x.md").is_some(),
        "the row is kept"
    );

    let (_tmp, _main, wt, project) = linked_worktree(&[]);
    let ctx = derived_ctx(project, &[]);
    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();
    assert_eq!(frontmatter_id(&wt.join("docs/x.md")), None);
    assert!(row_of(&ctx, &wt, "docs/x.md").is_some(), "the row is kept");
}

/// M-3: a collection readme's row holds what the old indexer writes for that file, not the
/// create's `COLLECTION_STATUS`.
#[tokio::test]
async fn a_derived_collection_create_rows_the_status_reindex_writes() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);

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
/// path, forks nothing, and leaves the main checkout's rows byte-identical.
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
    let ctx = derived_ctx(project, std::slice::from_ref(&main_row));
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
/// Plain and entry create alike.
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
        let (tmp, root) = opted_in(&[(LEDGER_README, LEDGER)]);
        let ctx = derived_ctx(plain(&root), &[]);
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
/// rel paths only.
#[tokio::test]
async fn a_derived_create_refused_inside_ensure_old_row_removes_its_file() {
    let (tmp, root) = opted_in(&[("docs/old.md", ALPHA_TEXT)]);
    let holder = TestArtifactRowBuilder::new(&id_at(&root, "docs/x.md"))
        .with_abs_path(root.join("docs/old.md"))
        .build();
    let ctx = derived_ctx(plain(&root), std::slice::from_ref(&holder));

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
/// opened.
#[tokio::test]
async fn a_derived_create_that_claims_no_prefix_writes_on_a_broken_index() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    break_derived_index(&root);

    create(&ctx, plain_args("docs/x.md", "X")).await.unwrap();

    assert!(root.join("docs/x.md").is_file());
    assert!(row_of(&ctx, &root, "docs/x.md").is_some());
}

/// `augment` on a derived create writes the augmentation on the row it ensured.
#[tokio::test]
async fn a_derived_create_with_augment_writes_the_augmentation() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);

    create(
        &ctx,
        json!({"rel_path": "docs/t.md", "kind": "tracker", "title": "T", "body": "b",
               "augment": {"prompt": "refresh me", "params": {"items": []}}}),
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
    assert_eq!(aug.params, r#"{"items":[]}"#);
}

/// R24: `repo` can name another repository, so a create that names one takes the old arm: the
/// frontmatter carries the row's id.
#[tokio::test]
async fn a_create_with_repo_takes_the_old_arm() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);

    let mut args = plain_args("docs/x.md", "X");
    args["repo"] = json!("r");
    create(&ctx, args).await.unwrap();

    let id = id_at(&root, "docs/x.md");
    assert_eq!(frontmatter_id(&root.join("docs/x.md")), Some(id.clone()));
    let row = row_of(&ctx, &root, "docs/x.md").unwrap();
    assert_eq!(row.id, id);
}

/// The old indexer's rules a subproject create is classified by: a tag only a path below the git
/// root matches.
const SUB_RULES: &str =
    "[[rule]]\nglob = \"sub/docs/*.md\"\nkind = \"spec\"\ntags = [\"sub-rule\"]\n";

/// R24: in a monorepo subproject the file lands in the project folder, as today, and the row facts
/// use the path below the git root (its id, and the rules that match that path).
#[tokio::test]
async fn a_monorepo_subproject_create_rows_its_path_below_the_git_root() {
    let (_tmp, root) = opted_in(&[("sub/README.md", "# Sub\n")]);
    let project = CurrentProject {
        abs_path: root.join("sub"),
        ..plain(&root)
    };
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_current_project(Arc::new(project))
        .with_derived_reads()
        .with_rules(crate::librarian::classify::load_rules(SUB_RULES).unwrap())
        .build();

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
}

/// E4a-R10: no refusal of the derived create names an absolute path or `reindex`, whichever it is.
/// The cases that need a symbolic link or a directory mode are in
/// [`refusals_through_links_and_modes_name_no_absolute_path`] (unix only).
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let (tmp, root) = opted_in(&[
        (ALPHA, ALPHA_TEXT),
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

/// A checkout that has not opted in, and an opted-in one with the rollback switch set, create as
/// the old arm did, plain, entry and collection: the file carries the row's `id:` (plain), the
/// collection row keeps the create's status, the catalogs are equal, and each answer is named as
/// that checkout names a write result. A linked worktree with the switch set writes the old arm's
/// row at the worktree path.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_writes_exactly_as_before() {
    let [not_opted, switch, worktree] = old_arm_legs(&[(LEDGER_README, LEDGER)]);

    let mut written = Vec::new();
    for leg in [&not_opted, &switch] {
        let (label, root, ctx) = (leg.label, &leg.root, &leg.ctx);
        let opted = !std::ptr::eq(leg, &not_opted);
        let answers = [
            (
                create(ctx, plain_args("docs/new.md", "New")).await,
                "docs/new.md",
                "new",
                None,
            ),
            (create(ctx, entry_args()).await, PICK_X, "pick-x", Some("d")),
            (
                create(ctx, collection_args()).await,
                FRICTIONS,
                "frictions",
                Some("frictions"),
            ),
        ];
        for (out, rel, key, collection) in answers {
            let out = out.unwrap_or_else(|e| panic!("{label} {rel}: {e:#}"));
            let mut expected = if opted {
                json!({"key": key, "rel_path": rel})
            } else {
                json!({
                    "id": id_at(root, rel),
                    "abs_path": crate::util::fs::to_forward_slash(&root.join(rel)),
                    "key": key,
                    "rel_path": rel,
                })
            };
            if let Some(c) = collection {
                expected["collection"] = json!(c);
            }
            assert_eq!(out, expected, "{label} {rel}");
        }
        assert_eq!(
            frontmatter_id(&root.join("docs/new.md")),
            Some(id_at(root, "docs/new.md")),
            "{label}: the old arm writes the id"
        );
        assert_eq!(
            row_of(ctx, root, FRICTIONS).unwrap().status,
            "active",
            "{label}: the old arm's collection status"
        );
        // The plain file declares its own id, the hash of its path, so its content hash differs
        // between the legs by that alone.
        let new_sha = sha_of(&root.join("docs/new.md"));
        written.push(catalog_snapshot(ctx, root).replace(&new_sha, "<sha of docs/new.md>"));
    }
    assert_eq!(written[0], written[1], "the two legs write alike");

    let wt = worktree
        .ctx
        .current_project
        .as_deref()
        .unwrap()
        .git_root
        .clone();
    create(&worktree.ctx, plain_args("docs/new.md", "New"))
        .await
        .unwrap();
    assert_eq!(
        frontmatter_id(&wt.join("docs/new.md")),
        Some(id_at(&wt, "docs/new.md")),
        "the old arm writes the worktree path's id"
    );
    assert!(row_of(&worktree.ctx, &wt, "docs/new.md").is_some());
}
