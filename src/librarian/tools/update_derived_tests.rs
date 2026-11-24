//! The derived arm of `doc(update)` (E6a Task 2b): on an opted-in checkout the call resolves its
//! key over the derived index, edits the file in the session's own checkout, keeps an old row at
//! the same path in step, forks nothing in a linked worktree and writes no `field_patch` event.

use std::path::Path;
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::query;
use crate::librarian::derived::reader::open_fresh;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::tools::testfixture::{
    break_derived_index, catalog_snapshot, derived_ctx, id_at, old_arm_legs, plain,
    BROKEN_INDEX_REFUSAL,
};
use crate::librarian::workspace::Root;

fn spec_text(title: &str) -> String {
    format!("---\nkind: spec\ntitle: {title}\nstatus: draft\n---\n\n# {title}\n\ncontent\n")
}

/// The old catalog's row of `rel` under `root`, as `create` or the indexer would have made it.
fn row(root: &Path, rel: &str, kind: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .with_kind(kind)
        .with_status("active")
        .with_title("Old title")
        .with_file_sha256("stale")
        .with_updated_at(1)
        .build()
}

async fn update(ctx: &ToolContext, id: &str, patch: Value) -> anyhow::Result<Value> {
    Artifact
        .call(ctx, json!({"action": "update", "id": id, "patch": patch}))
        .await
}

/// The refusal text of a failed call: message and hint.
fn refusal(result: anyhow::Result<Value>) -> String {
    format!("{:#}", result.expect_err("the update must be refused"))
}

fn count(ctx: &ToolContext, table: &str) -> i64 {
    ctx.catalog
        .lock()
        .conn
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

fn event_kinds(ctx: &ToolContext) -> Vec<String> {
    let cat = ctx.catalog.lock();
    let mut stmt = cat
        .conn
        .prepare("SELECT kind FROM events ORDER BY kind")
        .unwrap();
    let kinds = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    kinds
}

fn old_row(ctx: &ToolContext, root: &Path, rel: &str) -> ArtifactRow {
    artifact::get(&ctx.catalog.lock(), &id_at(root, rel))
        .unwrap()
        .unwrap_or_else(|| panic!("no old row at {rel}"))
}

fn sha_of(path: &Path) -> String {
    crate::librarian::util::sha_of_bytes(&std::fs::read(path).unwrap())
}

const ALPHA: &str = "docs/alpha.md";
const BETA: &str = "docs/beta.md";

/// Review Focus 1: a write by key to an opted-in document that has no old row changes the file,
/// writes no row, no event and no link, and names the document by `key`.
#[tokio::test]
async fn update_by_key_edits_the_file_and_writes_no_old_row() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);

    let hex = id_at(&root, ALPHA);
    for (text, status) in [
        ("alpha", "active"),
        ("[[alpha]]", "fixed"),
        (hex.as_str(), "shipped"),
    ] {
        let out = update(&ctx, text, json!({"status": status})).await.unwrap();
        assert_eq!(
            out,
            json!({"key": "alpha", "updated": true}),
            "{text}: {out}"
        );
        let file = std::fs::read_to_string(root.join(ALPHA)).unwrap();
        assert!(
            file.contains(&format!("status: {status}")),
            "{text}: {file}"
        );
        assert!(
            !file.contains(&id_at(&root, ALPHA)),
            "no id is seeded: {file}"
        );
    }
    for table in [
        "artifact",
        "events",
        "artifact_link",
        "artifact_augmentation",
    ] {
        assert_eq!(count(&ctx, table), 0, "{table} stays empty");
    }
}

/// R4: the old row whose `abs_path` is the file moves (status, title, hash); the row of another
/// file does not, and the row's id and other columns stay.
#[tokio::test]
async fn update_refreshes_the_old_row_at_the_same_path() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str()), (BETA, beta.as_str())]);
    let ctx = derived_ctx(
        plain(&root),
        &[row(&root, ALPHA, "spec"), row(&root, BETA, "spec")],
    );
    let beta_before = old_row(&ctx, &root, BETA);

    update(
        &ctx,
        "alpha",
        json!({"status": "fixed", "title": "Changed"}),
    )
    .await
    .unwrap();

    let moved = old_row(&ctx, &root, ALPHA);
    assert_eq!(moved.status, "fixed");
    assert_eq!(moved.title.as_deref(), Some("Changed"));
    assert_eq!(moved.file_sha256, sha_of(&root.join(ALPHA)));
    assert!(moved.updated_at > 1, "updated_at moved");
    assert_eq!(moved.kind, "spec");
    assert_eq!(old_row(&ctx, &root, BETA), beta_before, "another row stays");
    assert_eq!(count(&ctx, "artifact"), 2, "no row was inserted or deleted");
}

/// Review Focus 3: a worktree session's update changes the worktree's file only, forks nothing
/// and leaves the main checkout's row as it was.
#[tokio::test]
async fn update_in_a_worktree_session_edits_the_worktree_file_and_forks_nothing() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(project, &[row(&main, ALPHA, "spec")]);
    let main_file = std::fs::read(main.join(ALPHA)).unwrap();
    let main_row = old_row(&ctx, &main, ALPHA);

    for text in ["alpha".to_string(), id_at(&main, ALPHA)] {
        let out = update(&ctx, &text, json!({"title": format!("From {text}")}))
            .await
            .unwrap();
        assert_eq!(
            out,
            json!({"key": "alpha", "updated": true}),
            "{text}: {out}"
        );
    }

    let wt_file = std::fs::read_to_string(wt.join(ALPHA)).unwrap();
    assert!(wt_file.contains("title: From "), "{wt_file}");
    assert_eq!(
        std::fs::read(main.join(ALPHA)).unwrap(),
        main_file,
        "main file"
    );
    assert_eq!(count(&ctx, "artifact"), 1, "no shadow row");
    assert_eq!(count(&ctx, "events"), 0, "no worktree_fork event");
    assert_eq!(count(&ctx, "artifact_link"), 0, "no worktree_of link");
    assert_eq!(old_row(&ctx, &main, ALPHA), main_row, "the main row");
}

/// R3: a shadow row left by an earlier fork has the worktree's path, so the worktree update
/// refreshes it; the main row still does not move.
#[tokio::test]
async fn a_pre_e6a_shadow_row_is_refreshed_by_a_worktree_update() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(
        project,
        &[row(&main, ALPHA, "spec"), row(&wt, ALPHA, "spec")],
    );
    let main_row = old_row(&ctx, &main, ALPHA);

    update(&ctx, "alpha", json!({"status": "fixed"}))
        .await
        .unwrap();

    let shadow = old_row(&ctx, &wt, ALPHA);
    assert_eq!(shadow.status, "fixed");
    assert_eq!(shadow.file_sha256, sha_of(&wt.join(ALPHA)));
    assert_eq!(old_row(&ctx, &main, ALPHA), main_row, "the main row stays");
    assert_eq!(count(&ctx, "artifact"), 2);
    assert_eq!(count(&ctx, "events"), 0);
}

/// R5: a body change on the derived arm records no `field_patch`; the old arm (the rollback
/// switch) records one, so the test is not an absence the old arm shares.
#[tokio::test]
async fn a_body_update_writes_no_field_patch_event_on_a_derived_checkout() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let rows = [row(&root, ALPHA, "spec")];

    let ctx = derived_ctx(plain(&root), &rows);
    update(&ctx, "alpha", json!({"body": "# Alpha\n\nnew content\n"}))
        .await
        .unwrap();
    assert!(std::fs::read_to_string(root.join(ALPHA))
        .unwrap()
        .contains("new content"));
    assert_eq!(
        event_kinds(&ctx),
        Vec::<String>::new(),
        "no event of any kind"
    );

    let [_, switch, _] = old_arm_legs(&[(ALPHA, alpha.as_str())]);
    let off = &switch.ctx;
    update(off, "alpha", json!({"body": "# Alpha\n\nnewer content\n"}))
        .await
        .unwrap();
    assert_eq!(
        event_kinds(off),
        vec!["field_patch".to_string()],
        "the old arm"
    );
}

/// R13 in a worktree: `params`, `commit_refresh` and an entry-prefix claim refuse naming the
/// main checkout, before anything is written, with and without a shadow row.
#[tokio::test]
async fn params_in_a_worktree_update_are_refused_naming_the_main_checkout() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[(ALPHA, alpha.as_str())]);
    for shadow in [false, true] {
        let mut rows = vec![row(&main, ALPHA, "spec")];
        if shadow {
            rows.push(row(&wt, ALPHA, "spec"));
        }
        let ctx = derived_ctx(project.clone(), &rows);
        let before = std::fs::read(wt.join(ALPHA)).unwrap();
        for args in [
            json!({"action": "update", "id": "alpha", "patch": {"params": {"a": 1}}}),
            json!({"action": "update", "id": "alpha", "commit_refresh": true}),
            json!({"action": "update", "id": "alpha",
                   "patch": {"status": "fixed", "extra": {"entry_prefix": "Q"}}}),
        ] {
            let msg = refusal(Artifact.call(&ctx, args.clone()).await);
            assert!(msg.contains("main checkout"), "{args}: {msg}");
            assert_eq!(
                std::fs::read(wt.join(ALPHA)).unwrap(),
                before,
                "{args}: file"
            );
        }
        assert_eq!(count(&ctx, "events"), 0);
        assert_eq!(count(&ctx, "artifact"), rows.len() as i64);
    }
}

const TRACKER_REL: &str = "docs/trackers/t.md";
const TRACKER: &str = "---\nkind: tracker\ntitle: T\nstatus: active\nentry_prefix: R\n---\n\n# T\n\n## Template\n\n## R-1 — a\n\nfirst\n";

fn augmentation_row(id: &str) -> AugmentationRow {
    AugmentationRow {
        artifact_id: id.into(),
        prompt: "p".into(),
        params: r#"{"items":[{"id":"F-1","t":"a"}],"note":"base"}"#.into(),
        last_refreshed_at: None,
        refresh_count: 0,
        created_at: "2026-01-01T00:00:00.000Z".into(),
        updated_at: "2026-01-01T00:00:00.000Z".into(),
        render_template: None,
        params_schema: None,
        append_mode: false,
        history_cap: None,
        entry_collection: Some("items".into()),
        refreshed_at_commit: None,
    }
}

/// R13 in the main checkout: `params`, `commit_refresh` and a prefix claim apply to the old row at
/// the document's path; a document with no row refuses each, with the file unchanged; a row with no
/// augmentation refuses `params` rather than drop them.
#[tokio::test]
async fn params_in_a_main_update_apply_to_the_existing_row_and_refuse_without_one() {
    let solo = spec_text("Solo");
    let (_tmp, root) = opted_in(&[
        (TRACKER_REL, TRACKER),
        ("docs/solo.md", solo.as_str()),
        ("docs/bare.md", solo.as_str()),
    ]);
    let ctx = derived_ctx(
        plain(&root),
        &[
            row(&root, TRACKER_REL, "tracker"),
            row(&root, "docs/bare.md", "spec"),
        ],
    );
    let tracker = id_at(&root, TRACKER_REL);
    augmentation::upsert(&ctx.catalog.lock(), &augmentation_row(&tracker)).unwrap();

    // With a row that has an augmentation: all three apply.
    let out = Artifact
        .call(
            &ctx,
            json!({"action": "update", "id": "t", "commit_refresh": true,
                   "patch": {"params": {"note": "new"}, "extra": {"entry_prefix": "Q"}}}),
        )
        .await
        .unwrap();
    assert_eq!(out["updated"], json!(true), "{out}");
    assert_eq!(out["committed"], json!(true), "{out}");
    assert_eq!(out["entries_before"], json!(1), "{out}");
    let stored = augmentation::get(&ctx.catalog.lock(), &tracker)
        .unwrap()
        .unwrap();
    assert!(
        stored.params.contains("\"note\":\"new\""),
        "{}",
        stored.params
    );
    assert_eq!(stored.refresh_count, 1);
    assert!(std::fs::read_to_string(root.join(TRACKER_REL))
        .unwrap()
        .contains("entry_prefix: Q"));

    // A claim another document owns is refused by the guard the old arm runs, file unchanged.
    let before = std::fs::read(root.join("docs/bare.md")).unwrap();
    let msg = refusal(update(&ctx, "bare", json!({"extra": {"entry_prefix": "Q"}})).await);
    assert!(msg.contains("already taken"), "{msg}");
    assert_eq!(std::fs::read(root.join("docs/bare.md")).unwrap(), before);

    // A row with no augmentation: `params` would be dropped, so they are refused.
    let msg = refusal(update(&ctx, "bare", json!({"status": "fixed", "params": {"a": 1}})).await);
    assert!(msg.contains("no augmentation"), "{msg}");
    assert_eq!(std::fs::read(root.join("docs/bare.md")).unwrap(), before);

    // No row at all: each is refused and the file stays.
    let before = std::fs::read(root.join("docs/solo.md")).unwrap();
    for args in [
        json!({"action": "update", "id": "solo", "patch": {"params": {"a": 1}}}),
        json!({"action": "update", "id": "solo", "commit_refresh": true}),
        json!({"action": "update", "id": "solo", "patch": {"extra": {"entry_prefix": "Z"}}}),
    ] {
        let msg = refusal(Artifact.call(&ctx, args.clone()).await);
        assert!(
            msg.contains("holds no record of this document"),
            "{args}: {msg}"
        );
        assert_eq!(
            std::fs::read(root.join("docs/solo.md")).unwrap(),
            before,
            "{args}"
        );
    }
    // The patch's other fields apply without a row.
    update(&ctx, "solo", json!({"status": "fixed"}))
        .await
        .unwrap();
    assert_eq!(count(&ctx, "artifact"), 2, "still no row for the document");
}

/// A refusal leaves the file byte-identical and the old catalog as it was: the shrink guard, a
/// shared key and a patch with both body fields.
#[tokio::test]
async fn a_derived_update_that_refuses_leaves_the_file_unchanged() {
    let long = format!("{}{}", spec_text("Long"), "line of content\n".repeat(200));
    let (_tmp, root) = opted_in(&[
        ("docs/long.md", long.as_str()),
        ("docs/a/x.md", "# A\n"),
        ("docs/b/x.md", "# B\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[row(&root, "docs/long.md", "spec")]);
    let files = ["docs/long.md", "docs/a/x.md", "docs/b/x.md"];
    let before: Vec<Vec<u8>> = files
        .iter()
        .map(|f| std::fs::read(root.join(f)).unwrap())
        .collect();
    let row_before = old_row(&ctx, &root, "docs/long.md");

    let msg = refusal(update(&ctx, "long", json!({"body": "tiny"})).await);
    assert!(msg.contains("body-shrink guard"), "{msg}");
    let msg = refusal(update(&ctx, "x", json!({"status": "fixed"})).await);
    assert!(
        msg.contains("docs/a/x.md") && msg.contains("docs/b/x.md"),
        "{msg}"
    );
    let msg = refusal(update(&ctx, "long", json!({"body": "a", "body_edits": []})).await);
    assert!(msg.contains("mutually exclusive"), "{msg}");

    let after: Vec<Vec<u8>> = files
        .iter()
        .map(|f| std::fs::read(root.join(f)).unwrap())
        .collect();
    assert_eq!(after, before);
    assert_eq!(old_row(&ctx, &root, "docs/long.md"), row_before);
    assert_eq!(count(&ctx, "events"), 0);
}

/// Review Focus 5: a document `create` made (its row exists), a derived update of it, then the typed
/// writes that still resolve through the old row: all work. Its premise is a checkout whose rows are
/// kept, so it runs in a mixed umbrella (Task 12; a stopped checkout's twin is
/// `create_derived_tests::a_typed_write_after_a_rowless_create_rows_the_document_on_demand`).
#[tokio::test]
async fn a_typed_write_after_a_create_and_a_derived_update_still_resolves() {
    let (_tmp, root, ctx) = crate::librarian::tools::testfixture::mixed_umbrella(&[]);
    assert!(
        crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: the checkout's rows are kept"
    );
    for name in ["made", "other"] {
        Artifact
            .call(
                &ctx,
                json!({"action": "create", "rel_path": format!("docs/{name}.md"), "kind": "spec",
                       "title": name, "body": "body"}),
            )
            .await
            .unwrap_or_else(|e| panic!("create {name}: {e:#}"));
    }
    assert_eq!(count(&ctx, "artifact"), 2, "create keeps writing its row");

    update(&ctx, "made", json!({"status": "fixed"}))
        .await
        .unwrap();
    assert_eq!(
        old_row(&ctx, &root, "docs/made.md").status,
        "fixed",
        "the row follows"
    );

    Artifact
        .call(
            &ctx,
            json!({"action": "event_create", "id": "made",
                   "event": {"kind": "note", "payload": {"text": "hello"}}}),
        )
        .await
        .unwrap_or_else(|e| panic!("event_create by key: {e:#}"));
    Artifact
        .call(
            &ctx,
            json!({"action": "link", "src_id": "made", "dst_id": "other", "rel": "implements"}),
        )
        .await
        .unwrap_or_else(|e| panic!("link by key: {e:#}"));
    assert_eq!(event_kinds(&ctx), vec!["note".to_string()]);
    assert_eq!(count(&ctx, "artifact_link"), 1);
}

/// R1: a derived index that cannot be read refuses the update and never falls back to the old
/// arm: the file and the old catalog are untouched.
#[tokio::test]
async fn a_broken_index_refuses_the_update_and_leaves_the_file_unchanged() {
    let alpha = spec_text("Alpha");
    let (_tmp, root) = opted_in(&[(ALPHA, alpha.as_str())]);
    let ctx = derived_ctx(plain(&root), &[row(&root, ALPHA, "spec")]);
    let before = std::fs::read(root.join(ALPHA)).unwrap();
    let row_before = old_row(&ctx, &root, ALPHA);
    break_derived_index(&root);

    for text in ["alpha".to_string(), id_at(&root, ALPHA)] {
        let msg = refusal(update(&ctx, &text, json!({"status": "fixed"})).await);
        assert!(msg.contains(BROKEN_INDEX_REFUSAL), "{text}: {msg}");
    }
    assert_eq!(std::fs::read(root.join(ALPHA)).unwrap(), before);
    assert_eq!(old_row(&ctx, &root, ALPHA), row_before);
    assert_eq!(count(&ctx, "events"), 0);
}

/// R2: a hex id only the old catalog holds (a document the key space keeps out, with a row) runs
/// the old arm: its file changes, its row is rewritten and the body change records a `field_patch`.
/// The id may come padded, as the door would have trimmed it.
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
    let ctx = derived_ctx(plain(&root), &[row(&root, "contrib/vendor.md", "spec")]);
    let hex = id_at(&root, "contrib/vendor.md");

    let out = update(
        &ctx,
        &format!("  {hex} "),
        json!({"status": "fixed", "body": "# Vendor\n\nchanged\n"}),
    )
    .await
    .unwrap();
    assert_eq!(out["updated"], json!(true), "{out}");
    let file = std::fs::read_to_string(root.join("contrib/vendor.md")).unwrap();
    assert!(
        file.contains("status: fixed") && file.contains("changed"),
        "{file}"
    );
    assert_eq!(old_row(&ctx, &root, "contrib/vendor.md").status, "fixed");
    assert_eq!(
        event_kinds(&ctx),
        vec!["field_patch".to_string()],
        "the old arm records its field_patch"
    );
}

/// E4a-R10 and the plan's constraint: no refusal of the derived arm names an absolute path or
/// `reindex`, whichever refusal it is.
#[tokio::test]
async fn refusals_name_no_absolute_path() {
    let long = format!("{}{}", spec_text("Long"), "line of content\n".repeat(200));
    let (tmp, main, wt, project) = linked_worktree(&[
        ("docs/long.md", long.as_str()),
        ("docs/solo.md", "# Solo\n"),
        ("docs/a/x.md", "# A\n"),
        ("docs/b/x.md", "# B\n"),
    ]);
    let ctx = derived_ctx(project.clone(), &[]);
    let (main_ctx, _main_tmp) = {
        let (tmp, root) = opted_in(&[
            ("docs/solo.md", "# Solo\n"),
            ("docs/long.md", long.as_str()),
        ]);
        (derived_ctx(plain(&root), &[]), (tmp, root))
    };

    let mut texts = Vec::new();
    for (ctx, id, patch) in [
        (&ctx, "long", json!({"body": "tiny"})),
        (&ctx, "x", json!({"status": "fixed"})),
        (&ctx, "nothing-has-this", json!({"status": "fixed"})),
        (&ctx, "solo", json!({"params": {"a": 1}})),
        (&main_ctx, "solo", json!({"params": {"a": 1}})),
        (&main_ctx, "long", json!({"body": "tiny"})),
        (&main_ctx, "0123456789abcdef", json!({"status": "fixed"})),
    ] {
        texts.push(refusal(update(ctx, id, patch).await));
    }
    texts.push(refusal(
        Artifact
            .call(
                &main_ctx,
                json!({"action": "update", "id": "solo", "commit_refresh": true}),
            )
            .await,
    ));
    // A prefix another document owns: the owner is named below the git root, never by its
    // stored absolute path.
    let (_owner_tmp, owner_root) = opted_in(&[
        (TRACKER_REL, TRACKER),
        ("docs/bare.md", spec_text("Bare").as_str()),
    ]);
    let owner_ctx = derived_ctx(
        plain(&owner_root),
        &[
            row(&owner_root, TRACKER_REL, "tracker"),
            row(&owner_root, "docs/bare.md", "spec"),
        ],
    );
    let taken = refusal(update(&owner_ctx, "bare", json!({"extra": {"entry_prefix": "R"}})).await);
    assert!(
        taken.contains("already taken") && taken.contains(TRACKER_REL),
        "the refusal names the owner by its path below the git root: {taken}"
    );
    assert!(
        !taken.contains(&owner_root.display().to_string()),
        "names a path: {taken}"
    );
    texts.push(taken);
    for msg in texts {
        assert!(!msg.contains("reindex"), "{msg}");
        for path in [tmp.path(), main.as_path(), wt.as_path()] {
            assert!(
                !msg.contains(&path.display().to_string()),
                "names a path: {msg}"
            );
        }
        assert!(!msg.contains("/tmp") && !msg.contains("/dev/shm"), "{msg}");
    }
}

/// A checkout that has not opted in, and an opted-in one with the rollback switch set, write as
/// the old arm did: a `field_patch` event, the row rewritten with the new hash and status, equal
/// catalogs, and the answer named as each checkout names a write result. A linked worktree with the
/// switch set forks, as the old arm does (pinned in `update_worktree_target_tests`): the switch
/// really restores it.
#[tokio::test]
async fn a_checkout_that_has_not_opted_in_writes_exactly_as_before() {
    let alpha = spec_text("Alpha");
    let new_body = json!({"status": "fixed", "body": "# Alpha\n\nnew content\n"});
    let [not_opted, switch, worktree] = old_arm_legs(&[(ALPHA, alpha.as_str())]);

    let mut written = Vec::new();
    for leg in [&not_opted, &switch] {
        let (label, root) = (leg.label, &leg.root);
        let id = id_at(root, ALPHA);
        let out = update(&leg.ctx, &id, new_body.clone()).await.unwrap();
        // The old arm's answer is named as every write result of its checkout is: by id where the
        // checkout has not opted in, by key where it has (the result naming of an opted-in checkout).
        let expected = if std::ptr::eq(leg, &not_opted) {
            json!({"id": id, "updated": true})
        } else {
            json!({"key": "alpha", "updated": true})
        };
        assert_eq!(out, expected, "{label}: {out}");
        assert_eq!(
            event_kinds(&leg.ctx),
            vec!["field_patch".to_string()],
            "{label}"
        );
        let row = old_row(&leg.ctx, root, ALPHA);
        assert_eq!(row.file_sha256, sha_of(&root.join(ALPHA)), "{label}");
        assert_eq!(row.status, "fixed", "{label}");
        written.push(catalog_snapshot(&leg.ctx, root));
    }
    assert_eq!(written[0], written[1], "the two legs write alike");

    let wt = worktree
        .ctx
        .current_project
        .as_deref()
        .unwrap()
        .git_root
        .clone();
    update(
        &worktree.ctx,
        &id_at(&worktree.root, ALPHA),
        json!({"status": "fixed"}),
    )
    .await
    .unwrap();
    assert_eq!(
        count(&worktree.ctx, "artifact"),
        2,
        "the old arm forks a shadow row"
    );
    assert!(event_kinds(&worktree.ctx).contains(&"worktree_fork".to_string()));
    assert!(std::fs::read_to_string(wt.join(ALPHA))
        .unwrap()
        .contains("status: fixed"));
}

/// M-1: the old arm resolves its `id` on entry, so a key that reaches it unresolved (the gate
/// closed between the door and the verb, or a caller of `update::call`) answers as the
/// door-resolved call does, never "unknown id".
#[tokio::test]
async fn update_resolves_a_key_that_reaches_its_old_arm_unresolved() {
    let alpha = spec_text("Alpha");
    for leg in old_arm_legs(&[(ALPHA, alpha.as_str())]).iter().take(2) {
        let by_door = update(&leg.ctx, "alpha", json!({"status": "fixed"}))
            .await
            .unwrap();
        let direct = super::update::call(
            &leg.ctx,
            json!({"action": "update", "id": "alpha", "patch": {"status": "active"}}),
        )
        .await
        .unwrap_or_else(|e| panic!("{}: {e:#}", leg.label));
        assert_eq!(direct, by_door, "{}", leg.label);
        assert!(
            std::fs::read_to_string(leg.root.join(ALPHA))
                .unwrap()
                .contains("status: active"),
            "{}",
            leg.label
        );
    }
}

/// The rule every classifier-tag test commits: documents under `docs/` get the tag `rule-tag`.
const RULES: &str = "[[rule]]\nglob = \"docs/*.md\"\nkind = \"spec\"\ntags = [\"rule-tag\"]\n";

fn tagged_text(tags: &[&str]) -> String {
    let list: String = tags.iter().map(|t| format!("- {t}\n")).collect();
    format!(
        "---\nkind: spec\ntitle: Alpha\nstatus: draft\ntags:\n{list}---\n\n# Alpha\n\ncontent\n"
    )
}

/// The tags the derived index holds for `rel` now (the rule's tag included, sorted).
fn indexed_tags(root: &Path, rel: &str) -> Vec<String> {
    let fresh = open_fresh(root).unwrap();
    query::document_at(&fresh.conn, rel).unwrap().unwrap().tags
}

fn sorted(mut tags: Vec<String>) -> Vec<String> {
    tags.sort();
    tags
}

/// A derived context whose old catalog uses `RULES` as the old indexer's rules (`ctx.rules`).
fn ctx_with_rules(project: CurrentProject, rows: &[ArtifactRow]) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for row in rows {
        artifact::upsert(&cat, row).unwrap();
    }
    TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_current_project(Arc::new(project))
        .with_derived_reads()
        .with_rules(crate::librarian::classify::load_rules(RULES).unwrap())
        .build()
}

/// A tag a classifier rule adds is in the derived index and in the old row, and in no file. A
/// derived update keeps it on the refreshed row, for a body-only change and for a `tags` patch,
/// which is what a reindex (either indexer) writes: the file's tags, then the rule's.
#[tokio::test]
async fn the_refresh_keeps_a_classifier_rule_tag_on_the_row() {
    let alpha = tagged_text(&["mine"]);
    let (_tmp, root) = opted_in(&[
        (".codescout/librarian.toml", RULES),
        (ALPHA, alpha.as_str()),
    ]);
    let mut seeded = row(&root, ALPHA, "spec");
    seeded.tags = vec!["mine".into(), "rule-tag".into()];
    let ctx = ctx_with_rules(plain(&root), &[seeded]);
    assert_eq!(
        indexed_tags(&root, ALPHA),
        ["mine", "rule-tag"],
        "precondition: the index holds the rule's tag, which the file does not state"
    );

    update(&ctx, "alpha", json!({"body": "# Alpha\n\nnew content\n"}))
        .await
        .unwrap();
    assert_eq!(
        sorted(old_row(&ctx, &root, ALPHA).tags),
        ["mine", "rule-tag"],
        "a body-only update keeps the rule tag"
    );

    update(&ctx, "alpha", json!({"tags": ["other"]}))
        .await
        .unwrap();
    let file = std::fs::read_to_string(root.join(ALPHA)).unwrap();
    assert!(
        file.contains("- other") && !file.contains("rule-tag"),
        "{file}"
    );
    let tags = sorted(old_row(&ctx, &root, ALPHA).tags);
    assert_eq!(
        tags,
        ["other", "rule-tag"],
        "a removed tag goes, the rule's stays"
    );
    assert_eq!(
        tags,
        indexed_tags(&root, ALPHA),
        "the row equals what the index derives"
    );
}

/// A document whose file name gives no key is named by its `rel_path` and by `id`, the handle the
/// next call can address it by; `key` is null. In a worktree session the `id` resolves back to the
/// worktree's own file.
#[tokio::test]
async fn a_keyless_document_is_named_by_rel_path_and_id() {
    use super::write_target::{resolve_for_write, WriteResolution};
    let rel = "docs/Spec Notes.md";
    let text = spec_text("Notes");

    let (_tmp, root) = opted_in(&[(rel, text.as_str())]);
    let ctx = derived_ctx(plain(&root), &[]);
    let hex = id_at(&root, rel);
    let out = update(&ctx, &hex, json!({"status": "fixed"}))
        .await
        .unwrap();
    assert_eq!(
        out,
        json!({"key": null, "rel_path": rel, "id": hex, "updated": true}),
        "{out}"
    );
    assert!(std::fs::read_to_string(root.join(rel))
        .unwrap()
        .contains("status: fixed"));

    let (_tmp, main, wt, project) = linked_worktree(&[(rel, text.as_str())]);
    let ctx = derived_ctx(project, &[]);
    let out = update(&ctx, &id_at(&main, rel), json!({"status": "fixed"}))
        .await
        .unwrap();
    assert_eq!(out["rel_path"], json!(rel), "{out}");
    assert_eq!(out["key"], Value::Null, "{out}");
    let emitted = out["id"]
        .as_str()
        .expect("a keyless document keeps its id")
        .to_string();
    let project = ctx.current_project.as_deref().unwrap();
    match resolve_for_write(&ctx, project, "id", &emitted)
        .await
        .unwrap()
    {
        WriteResolution::Derived(target) => {
            assert_eq!(
                target.abs_path,
                wt.join(rel),
                "the id resolves to the worktree file"
            );
        }
        other => panic!("the emitted id must resolve to a derived target: {other:?}"),
    }
    assert!(std::fs::read_to_string(wt.join(rel))
        .unwrap()
        .contains("status: fixed"));
    assert!(!std::fs::read_to_string(main.join(rel))
        .unwrap()
        .contains("status: fixed"));
}
