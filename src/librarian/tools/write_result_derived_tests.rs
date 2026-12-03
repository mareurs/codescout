//! On the derived path the write results name a document by key (E4c2-R6): `create` answers
//! `{key, rel_path}`, `update` `{key, updated, ..}`, `augment`, `link` and `append_entry` name their
//! document by `key` and `rel_path` (a ledger `artifact_id` goes where the key addresses it), and
//! `link`'s `superseded` names its document the same way.
//! Each keeps the 16-hex `id` exactly where the key cannot address the document (E4c2-R3): the
//! key is null, another document of the checkout holds it, the document is in another repository,
//! or the holders of the key could not be counted. A write in a project that is not opted in is
//! refused by the write guard (E7c-1, R1) and answers nothing of the kind.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::{artifact::Artifact, create, update, Tool, ToolContext};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};
use crate::librarian::preview::row::{ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::tools::testfixture::{derived_ctx, id_at, mixed_umbrella, plain};

fn spec(rel_path: &str) -> Value {
    json!({"rel_path": rel_path, "kind": "spec", "title": "T", "body": "body"})
}

fn spec_text(title: &str) -> String {
    format!("---\nkind: spec\ntitle: {title}\nstatus: draft\n---\n\n# {title}\n\ncontent\n")
}

fn sorted_keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {v}"))
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

/// The old catalog's row of the file `rel` under `root`, at the id E3's rule gives it.
fn row(root: &Path, rel: &str, kind: &str) -> ArtifactRow {
    TestArtifactRowBuilder::new(&id_at(root, rel))
        .with_abs_path(root.join(rel))
        .with_kind(kind)
        .build()
}

const TRACKER_REL: &str = "docs/trackers/t.md";
const OTHER_REL: &str = "docs/specs/other.md";
const TRACKER: &str = "---\nkind: tracker\ntitle: T\nstatus: active\nentry_prefix: R\n---\n\n# T\n\n## Template\n\n## R-1 — a\n\nfirst\n";

/// An opted-in checkout holding a tracker (`docs/trackers/t.md`, a prose ledger with prefix `R`
/// whose augmentation has the entry collection `items`), a spec and `extra`; the derived context
/// of a plain session in it. Returns the temp dir, the root, the context and the tracker's key.
fn ledger_checkout(extra: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf, ToolContext, String) {
    let other = spec_text("Other");
    let mut files = vec![(TRACKER_REL, TRACKER), (OTHER_REL, other.as_str())];
    files.extend_from_slice(extra);
    let (tmp, root) = opted_in(&files);
    let ctx = derived_ctx(
        plain(&root),
        &[
            row(&root, TRACKER_REL, "tracker"),
            row(&root, OTHER_REL, "spec"),
        ],
    );
    augmentation::upsert(
        &ctx.catalog.lock(),
        &AugmentationRow {
            artifact_id: id_at(&root, TRACKER_REL),
            prompt: "p".into(),
            params: r#"{"items":[{"id":"F-1","t":"a"}],"note":"base"}"#.into(),
            created_at: "2026-01-01T00:00:00.000Z".into(),
            updated_at: "2026-01-01T00:00:00.000Z".into(),
            params_schema: None,
            append_mode: false,
            history_cap: None,
            entry_collection: Some("items".into()),
        },
    )
    .unwrap();
    (tmp, root, ctx, "t".to_string())
}

/// E8-1a: on a checkout whose old-catalog rows are kept (an umbrella with a member that has not
/// opted in) the answers are the same as on a stopped one, `{key, rel_path}`, with
/// a null key where the name gives none (K3: never an `id`), and no row is written.
#[tokio::test]
async fn create_on_the_derived_path_returns_key_and_rel_path_and_writes_no_row() {
    let (_tmp, root, ctx) = mixed_umbrella(&[]);
    assert!(
        crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: the checkout's rows are kept"
    );

    let v = create::call(&ctx, spec("docs/specs/my-spec.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["key"], json!("my-spec"));
    assert_eq!(v["rel_path"], json!("docs/specs/my-spec.md"));
    assert!(root.join("docs/specs/my-spec.md").is_file());

    let v = create::call(&ctx, spec("docs/Spec Notes.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["key"], Value::Null, "{v}");
    let rows: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "no row");
}

/// The stopped twin of [`create_on_the_derived_path_returns_key_and_rel_path_without_id_or_abs_path`]
/// (E6b Task 12): on a solo opted-in checkout the answers are the same, `{key, rel_path}`, with a
/// null key where the name gives none, and no row is written.
#[tokio::test]
async fn create_on_a_stopped_checkout_answers_alike_and_writes_no_row() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    assert!(
        !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: the checkout's rows are not kept"
    );

    let v = create::call(&ctx, spec("docs/specs/my-spec.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["key"], json!("my-spec"));
    assert_eq!(v["rel_path"], json!("docs/specs/my-spec.md"));
    assert!(root.join("docs/specs/my-spec.md").is_file());

    let v = create::call(&ctx, spec("docs/Spec Notes.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["key"], Value::Null, "{v}");
    let rows: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "no row");
}

/// A sub-project's create resolves `rel_path` below the project and names the file relative to the
/// git root.
#[tokio::test]
async fn create_in_a_sub_project_reports_a_git_root_relative_path() {
    let (_tmp, root) = opted_in(&[]);
    let sub = root.join("sub");
    std::fs::create_dir_all(&sub).unwrap();
    let ctx = derived_ctx(
        CurrentProject {
            abs_path: sub.clone(),
            git_root: root.clone(),
            main_root: None,
            umbrella: None,
        },
        &[],
    );

    let v = create::call(&ctx, spec("docs/guide.md")).await.unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["rel_path"], json!("sub/docs/guide.md"), "{v}");
    assert_eq!(v["key"], json!("guide"), "{v}");
}

/// A create is not refused when git cannot list the checkout (its index is not an index): the
/// result names the file by its key and path (K3: no listing runs, so none can fail).
// mutation: make `written_names` run a git listing and refuse on its error.
#[tokio::test]
async fn a_create_in_a_checkout_git_cannot_list_succeeds_and_names_the_key() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    std::fs::write(root.join(".git/index"), b"not an index").unwrap();
    assert!(
        crate::librarian::lifecycle::scan::list_checkout_paths(&root).is_err(),
        "precondition: git cannot list the checkout"
    );

    let v = create::call(&ctx, spec("docs/x.md")).await.unwrap();
    assert_eq!(v, json!({"key": "x", "rel_path": "docs/x.md"}), "{v}");
    assert!(root.join("docs/x.md").is_file());
}

/// A plain create lands, and is named by its key and path, where git does not list it: a path git
/// ignores (while one listed file holds the key, and while none does) and a path inside a nested
/// repository (while one listed file holds the key).
#[tokio::test]
async fn a_create_git_does_not_list_succeeds_and_names_the_key() {
    let (_tmp, root) = opted_in(&[("docs/x.md", "# x\n"), ("ignored/.gitignore", "*.md\n")]);
    let nested = root.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    crate::librarian::derived::testkit::git(&nested, &["init", "--quiet"]);
    let ctx = derived_ctx(plain(&root), &[]);

    for (rel, key) in [
        ("ignored/x.md", "x"),
        ("ignored/lonely.md", "lonely"),
        ("nested/x.md", "x"),
    ] {
        let v = create::call(&ctx, spec(rel))
            .await
            .unwrap_or_else(|e| panic!("{rel}: {e:#}"));
        assert!(
            !crate::librarian::lifecycle::scan::list_checkout_paths(&root)
                .unwrap()
                .contains(&rel.to_owned()),
            "precondition: git does not list {rel}"
        );
        assert_eq!(v, json!({"key": key, "rel_path": rel}), "{rel}: {v}");
        assert!(root.join(rel).is_file(), "{rel}");
    }
}

/// `update` names no path (so the guide router keeps it on `librarian`): `{key, updated}` (K3: no
/// `id`).
#[tokio::test]
async fn update_on_the_derived_path_returns_key_and_updated_and_no_path() {
    let (alpha, beta) = (spec_text("Alpha"), spec_text("Beta"));
    let (_tmp, root) = opted_in(&[
        ("docs/alpha.md", alpha.as_str()),
        ("docs/a/beta.md", beta.as_str()),
        ("docs/b/beta.md", beta.as_str()),
    ]);
    let ctx = derived_ctx(
        plain(&root),
        &[
            row(&root, "docs/alpha.md", "spec"),
            row(&root, "docs/a/beta.md", "spec"),
        ],
    );

    let out = update::call(&ctx, json!({"id": "alpha", "patch": {"title": "New"}}))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&out), ["key", "updated"], "{out}");
    assert_eq!(out["key"], json!("alpha"), "{out}");
    let text = std::fs::read_to_string(root.join("docs/alpha.md")).unwrap();
    assert!(text.contains("title: New"), "{text}");
}

/// A worktree session's update by key lands on the worktree's copy and forks nothing (E6a-R3): the
/// answer is `{key, updated}` with no `requested_id` and no `abs_path`.
#[tokio::test]
async fn update_in_a_worktree_session_names_the_copy_by_key_without_requested_id_or_abs_path() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[("docs/alpha.md", alpha.as_str())]);
    let ctx = derived_ctx(project, &[row(&main, "docs/alpha.md", "spec")]);

    let out = update::call(&ctx, json!({"id": "alpha", "patch": {"title": "New"}}))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&out), ["key", "updated"], "{out}");
    assert_eq!(out["key"], json!("alpha"), "{out}");
    let text = std::fs::read_to_string(wt.join("docs/alpha.md")).unwrap();
    assert!(
        text.contains("title: New"),
        "the worktree's copy is written: {text}"
    );
}

/// `link` names the file it wrote by `key` and `rel_path`, without `abs_path`; an `augment`, which
/// is refused (E8-1a), names the document by `rel_path` and no id or absolute path.
#[tokio::test]
async fn link_and_augment_name_the_file_they_wrote_by_key_and_rel_path_without_abs_path_or_artifact_id(
) {
    let (_tmp, root, ctx, tracker) = ledger_checkout(&[]);

    let out = Artifact
        .call(
            &ctx,
            json!({"action": "link", "src_id": "other", "dst_id": tracker,
                   "rel": "implements"}),
        )
        .await
        .unwrap();
    // The link names its source, a plain document: a ledger holds no relation line (E7b-1 R5).
    assert_eq!(
        out,
        json!({"status": "ok", "key": "other", "rel_path": OTHER_REL}),
        "link: {out}"
    );

    let err = Artifact
        .call(
            &ctx,
            json!({"action": "augment", "id": tracker, "augment": {"prompt": "p"}}),
        )
        .await
        .unwrap_err();
    let text = format!("{err:#}");
    assert!(
        text.starts_with(&format!("{TRACKER_REL}: ")),
        "augment: {text}"
    );
    assert!(
        !text.contains(&id_at(&root, TRACKER_REL)) && !text.contains(&root.display().to_string()),
        "augment: {text}"
    );
}

/// In an `append_entry` result `id` is the entry token, not a document reference: it stays when
/// the ledger `artifact_id` goes.
#[tokio::test]
async fn append_entry_keeps_its_entry_token_id() {
    let (_tmp, _root, ctx, tracker) = ledger_checkout(&[]);
    let out = Artifact
        .call(
            &ctx,
            json!({"action": "append_entry", "id": tracker, "id_prefix": "R",
                   "anchor_heading": "## Template", "title": "second", "body": "b"}),
        )
        .await
        .unwrap();
    assert_eq!(out["id"], json!("R-2"), "{out}");
    assert!(out.get("artifact_id").is_none(), "{out}");
    assert!(out.get("abs_path").is_none(), "{out}");
    assert_eq!(out["key"], json!("t"), "{out}");
    assert_eq!(out["rel_path"], json!(TRACKER_REL), "{out}");
}

/// A `supersedes` link moves the destination's status; `superseded` names that document by
/// `key` and `rel_path`. A destination whose key another file holds has no input that names it alone
/// (K2): it is refused before the status moves, and no answer names the destination.
#[tokio::test]
async fn link_superseded_follows_the_reference_rule() {
    let (new_plan, old_plan) = (spec_text("New plan"), spec_text("Old plan"));
    for shared in [false, true] {
        let mut files = vec![
            ("docs/specs/new-plan.md", new_plan.as_str()),
            ("docs/specs/old-plan.md", old_plan.as_str()),
        ];
        if shared {
            files.push(("docs/archive/old-plan.md", "# another old plan\n"));
        }
        let (_tmp, root) = opted_in(&files);
        let ctx = derived_ctx(
            plain(&root),
            &[
                row(&root, "docs/specs/new-plan.md", "spec"),
                row(&root, "docs/specs/old-plan.md", "spec"),
            ],
        );
        let result = Artifact
            .call(
                &ctx,
                json!({"action": "link", "src_id": "new-plan",
                       "dst_id": "old-plan", "rel": "supersedes"}),
            )
            .await;
        if shared {
            let msg = format!("{:#}", result.expect_err("a destination with a shared key"));
            assert!(msg.contains("rename one of them"), "{msg}");
            assert_eq!(
                std::fs::read_to_string(root.join("docs/specs/old-plan.md")).unwrap(),
                old_plan,
                "the destination's status is not written"
            );
            continue;
        }
        let out = result.unwrap();
        let superseded = &out["superseded"];
        assert_eq!(
            sorted_keys(superseded),
            ["key", "previous_status", "rel_path", "status"],
            "{out}"
        );
        assert_eq!(superseded["key"], json!("old-plan"), "{out}");
        assert_eq!(
            superseded["rel_path"],
            json!("docs/specs/old-plan.md"),
            "{out}"
        );
        assert_eq!(superseded["status"], json!("superseded"), "{out}");
        // The dispatcher names the file the link wrote, the destination, the same way.
        assert!(out.get("abs_path").is_none(), "{out}");
        assert_eq!(out["rel_path"], json!("docs/specs/old-plan.md"), "{out}");
    }
}

/// The other side of the membership rule: a listed write that is the one holder of its key drops
/// `id`, in a checkout that also holds an ignored file of another key and a listed file of
/// another key.
#[tokio::test]
async fn a_listed_write_that_is_the_one_holder_of_its_key_drops_id() {
    let (_tmp, root) = opted_in(&[
        ("docs/x.md", "# x\n"),
        ("ignored/.gitignore", "*.md\n"),
        ("ignored/y.md", "# y\n"),
    ]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = create::call(&ctx, spec("docs/specs/fresh.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["key"], json!("fresh"), "{v}");
    assert_eq!(v["rel_path"], json!("docs/specs/fresh.md"), "{v}");
}
