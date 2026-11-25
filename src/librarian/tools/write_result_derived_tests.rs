//! On the derived path the write results name a document by key (E4c2-R6): `create` answers
//! `{key, rel_path}`, `update` `{key, updated, ..}`, `name_the_target` adds `key` and `rel_path`
//! and drops a ledger `artifact_id`, and `link`'s `superseded` names its document the same way.
//! Each keeps the 16-hex `id` exactly where the key cannot address the document (E4c2-R3): the
//! key is null, another document of the checkout holds it, the document is in another repository,
//! or the holders of the key could not be counted. A project that is not opted in answers as
//! before (R5).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, create, update, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::catalog::artifact::{self, ArtifactRow, TestArtifactRowBuilder};
use crate::librarian::catalog::augmentation::{self, AugmentationRow};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::testkit::{committed_checkout, git, linked_worktree, opted_in};
use crate::librarian::lifecycle::scan::{key_listings_of, list_checkout_paths};
use crate::librarian::tools::testfixture::{derived_ctx, id_at, mixed_umbrella, plain};
use crate::librarian::workspace::Root;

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

/// A temp project that is its own git repository with `files` committed and no opt-in line, so
/// a context that reads derived indexes reads the old catalog here.
fn not_opted_in(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
    committed_checkout(&root, files);
    (tmp, root)
}

/// The production context (derived reads on) of `project`, in a repository that has not opted
/// in, its old catalog holding `rows`.
fn old_path_ctx(project: CurrentProject, rows: &[ArtifactRow]) -> ToolContext {
    let cat = Catalog::open_in_memory().unwrap();
    for row in rows {
        artifact::upsert(&cat, row).unwrap();
    }
    let ctx = TestToolContextBuilder::new(cat)
        .with_root(Root {
            name: "r".into(),
            path: project.git_root.clone(),
        })
        .with_current_project(Arc::new(project))
        .with_derived_reads()
        .build();
    assert!(
        super::derived_checkout(&ctx).unwrap().is_none(),
        "precondition: the old path"
    );
    ctx
}

const TRACKER_REL: &str = "docs/trackers/t.md";
const OTHER_REL: &str = "docs/specs/other.md";
const TRACKER: &str = "---\nkind: tracker\ntitle: T\nstatus: active\nentry_prefix: R\n---\n\n# T\n\n## Template\n\n## R-1 — a\n\nfirst\n";

/// An opted-in checkout holding a tracker (`docs/trackers/t.md`, a prose ledger with prefix `R`
/// whose augmentation has the entry collection `items`), a spec and `extra`; the derived context
/// of a plain session in it. Returns the temp dir, the root, the context and the tracker's id.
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
    let tracker = id_at(&root, TRACKER_REL);
    augmentation::upsert(
        &ctx.catalog.lock(),
        &AugmentationRow {
            artifact_id: tracker.clone(),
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
        },
    )
    .unwrap();
    (tmp, root, ctx, tracker)
}

/// A uniquely keyed new file: `{key, rel_path}` and nothing else, after one listing of the git
/// root. A name that gives no key keeps `id` (R3 (a)) and asks for no listing. It asserts the row,
/// so it runs in a mixed umbrella, where rows are kept (E6b Task 12); the stopped twin is
/// [`create_on_a_stopped_checkout_answers_alike_and_writes_no_row`].
#[tokio::test]
async fn create_on_the_derived_path_returns_key_and_rel_path_without_id_or_abs_path() {
    let (_tmp, root, ctx) = mixed_umbrella(&[]);
    let listed = key_listings_of(&root);

    let v = create::call(&ctx, spec("docs/specs/my-spec.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["key"], json!("my-spec"));
    assert_eq!(v["rel_path"], json!("docs/specs/my-spec.md"));
    assert_eq!(key_listings_of(&root) - listed, 1, "one listing per write");
    assert!(root.join("docs/specs/my-spec.md").is_file());
    assert!(
        artifact::get(&ctx.catalog.lock(), &id_at(&root, "docs/specs/my-spec.md"))
            .unwrap()
            .is_some(),
        "the row is written as on the old path"
    );

    let listed = key_listings_of(&root);
    let v = create::call(&ctx, spec("docs/Spec Notes.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["key"], Value::Null, "{v}");
    assert_eq!(v["id"], json!(id_at(&root, "docs/Spec Notes.md")), "{v}");
    assert_eq!(
        key_listings_of(&root),
        listed,
        "a null key has no holders to count"
    );
}

/// The stopped twin of [`create_on_the_derived_path_returns_key_and_rel_path_without_id_or_abs_path`]
/// (E6b Task 12): on a solo opted-in checkout the answers are the same, `{key, rel_path}` after one
/// listing, and `id` (the hash of the file's path) for a null key, and no row is written.
#[tokio::test]
async fn create_on_a_stopped_checkout_answers_alike_and_writes_no_row() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    assert!(
        !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
        "precondition: the checkout's rows are not kept"
    );
    let listed = key_listings_of(&root);

    let v = create::call(&ctx, spec("docs/specs/my-spec.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["key"], json!("my-spec"));
    assert_eq!(v["rel_path"], json!("docs/specs/my-spec.md"));
    assert_eq!(key_listings_of(&root) - listed, 1, "one listing per write");
    assert!(root.join("docs/specs/my-spec.md").is_file());

    let listed = key_listings_of(&root);
    let v = create::call(&ctx, spec("docs/Spec Notes.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["key"], Value::Null, "{v}");
    assert_eq!(v["id"], json!(id_at(&root, "docs/Spec Notes.md")), "{v}");
    assert_eq!(key_listings_of(&root), listed);
    let rows: i64 = ctx
        .catalog
        .lock()
        .conn
        .query_row("SELECT count(*) FROM artifact", [], |r| r.get(0))
        .unwrap();
    assert_eq!(rows, 0, "no row");
}

/// R3 (b): another file of the checkout already has the key, so the key names neither and the
/// result keeps `id`. The control in the same checkout: a key nobody else holds drops it.
#[tokio::test]
async fn create_of_a_file_whose_key_another_file_holds_keeps_id() {
    let (_tmp, root) = opted_in(&[("docs/a/x.md", "# x\n")]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = create::call(&ctx, spec("docs/b/x.md")).await.unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["id"], json!(id_at(&root, "docs/b/x.md")), "{v}");
    assert_eq!(v["key"], json!("x"), "{v}");

    let v = create::call(&ctx, spec("docs/b/y.md")).await.unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "control: {v}");
}

/// R3 (d): git cannot list the checkout (its index is not an index), so the holders of the key
/// cannot be counted and the result keeps `id`. The write itself is not refused.
#[tokio::test]
async fn create_keeps_id_when_the_checkout_cannot_be_listed() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);
    std::fs::write(root.join(".git/index"), b"not an index").unwrap();
    assert!(
        list_checkout_paths(&root).is_err(),
        "precondition: git cannot list the checkout"
    );

    let v = create::call(&ctx, spec("docs/x.md")).await.unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["id"], json!(id_at(&root, "docs/x.md")), "{v}");
    assert_eq!(v["key"], json!("x"), "{v}");
    assert!(root.join("docs/x.md").is_file());
}

/// A sub-project's create resolves `rel_path` below the project, names the file relative to the
/// git root, and counts the key's holders over the git root, the top level git can list; the
/// project folder, which git would refuse, is never listed.
#[tokio::test]
async fn create_in_a_sub_project_lists_the_git_root_and_reports_a_git_root_relative_path() {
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
    let (at_root, at_sub) = (key_listings_of(&root), key_listings_of(&sub));

    let v = create::call(&ctx, spec("docs/guide.md")).await.unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["rel_path"], json!("sub/docs/guide.md"), "{v}");
    assert_eq!(v["key"], json!("guide"), "{v}");
    assert_eq!(
        (
            key_listings_of(&root) - at_root,
            key_listings_of(&sub) - at_sub
        ),
        (1, 0),
        "the git root is listed once, the project folder never"
    );
}

/// R3 (c): `create(repo=...)` into a workspace root that is another repository. A key there
/// addresses nothing from this session, so the result keeps `id`; nothing is listed.
#[tokio::test]
async fn create_into_another_repository_keeps_id() {
    let (_tmp, root) = opted_in(&[]);
    let (_other_tmp, other) = opted_in(&[]);
    let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: root.clone(),
        })
        .with_root(Root {
            name: "other".into(),
            path: other.clone(),
        })
        .with_current_project(Arc::new(plain(&root)))
        .with_derived_reads()
        .build();
    assert!(super::derived_checkout(&ctx).unwrap().is_some());
    let listed = (key_listings_of(&root), key_listings_of(&other));

    let mut args = spec("docs/far.md");
    args["repo"] = json!("other");
    let v = create::call(&ctx, args).await.unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["id"], json!(id_at(&other, "docs/far.md")), "{v}");
    assert_eq!(v["key"], json!("far"), "{v}");
    assert_eq!(v["rel_path"], json!("docs/far.md"), "{v}");
    assert_eq!(
        (key_listings_of(&root), key_listings_of(&other)),
        listed,
        "a foreign document keeps its id without a count"
    );
}

/// R5: a project that has not opted in answers `{abs_path, id, key, rel_path}` for every name,
/// a shared key and a null key among them, and lists nothing.
#[tokio::test]
async fn create_on_the_old_path_is_unchanged() {
    let (_tmp, root) = not_opted_in(&[("docs/a/x.md", "# x\n")]);
    let ctx = old_path_ctx(plain(&root), &[]);
    let listed = key_listings_of(&root);

    for rel in ["docs/specs/my-spec.md", "docs/b/x.md", "docs/Spec Notes.md"] {
        let v = create::call(&ctx, spec(rel)).await.unwrap();
        assert_eq!(
            sorted_keys(&v),
            ["abs_path", "id", "key", "rel_path"],
            "{rel}: {v}"
        );
        assert_eq!(v["id"], json!(id_at(&root, rel)), "{rel}: {v}");
        assert_eq!(
            v["abs_path"],
            json!(crate::util::fs::to_forward_slash(&root.join(rel))),
            "{rel}: {v}"
        );
        assert_eq!(v["rel_path"], json!(rel), "{rel}: {v}");
    }
    assert_eq!(key_listings_of(&root), listed, "the old path lists nothing");
}

/// `update` names no path (so the guide router keeps it on `librarian`): `{key, updated}` for a
/// uniquely keyed document, and `id` beside them when another document holds the key.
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

    let out = update::call(
        &ctx,
        json!({"id": id_at(&root, "docs/alpha.md"), "patch": {"title": "New"}}),
    )
    .await
    .unwrap();
    assert_eq!(sorted_keys(&out), ["key", "updated"], "{out}");
    assert_eq!(out["key"], json!("alpha"), "{out}");
    let text = std::fs::read_to_string(root.join("docs/alpha.md")).unwrap();
    assert!(text.contains("title: New"), "{text}");

    let beta_id = id_at(&root, "docs/a/beta.md");
    let out = update::call(&ctx, json!({"id": beta_id, "patch": {"title": "New"}}))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&out), ["id", "key", "updated"], "{out}");
    assert_eq!(out["id"], json!(beta_id), "{out}");
    assert_eq!(out["key"], json!("beta"), "{out}");
}

/// A worktree session's update by a main-checkout id lands on the worktree's copy and forks
/// nothing (E6a-R3): the id never changes, so the answer is `{key, updated}` with no
/// `requested_id` and no `abs_path`, and the copy is named by its key.
#[tokio::test]
async fn update_in_a_worktree_session_names_the_copy_by_key_without_requested_id_or_abs_path() {
    let alpha = spec_text("Alpha");
    let (_tmp, main, wt, project) = linked_worktree(&[("docs/alpha.md", alpha.as_str())]);
    let main_id = id_at(&main, "docs/alpha.md");
    let ctx = derived_ctx(project, &[row(&main, "docs/alpha.md", "spec")]);

    let out = update::call(&ctx, json!({"id": main_id, "patch": {"title": "New"}}))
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

/// R5: in a project that has not opted in, `update` answers `{id, updated}`, and in a worktree
/// session `{abs_path, id, requested_id, updated}`, as before.
#[tokio::test]
async fn update_on_the_old_path_is_unchanged() {
    let alpha = spec_text("Alpha");
    let rel = "docs/alpha.md";

    let (_tmp, root) = not_opted_in(&[(rel, alpha.as_str())]);
    let ctx = old_path_ctx(plain(&root), &[row(&root, rel, "spec")]);
    let out = update::call(
        &ctx,
        json!({"id": id_at(&root, rel), "patch": {"title": "New"}}),
    )
    .await
    .unwrap();
    assert_eq!(sorted_keys(&out), ["id", "updated"], "{out}");
    assert_eq!(out["id"], json!(id_at(&root, rel)), "{out}");

    let (_tmp, main) = not_opted_in(&[(rel, alpha.as_str())]);
    let wt = main.join(".worktrees/feat");
    git(
        &main,
        &[
            "worktree",
            "add",
            "--quiet",
            "-b",
            "feat",
            wt.to_str().unwrap(),
        ],
    );
    let wt = std::fs::canonicalize(&wt).unwrap();
    let project = crate::librarian::current_project::resolve(
        &wt,
        &crate::librarian::workspace::WorkspaceConfig::default(),
    )
    .unwrap();
    assert_eq!(
        project.main_root.as_deref(),
        Some(main.as_path()),
        "precondition"
    );
    let main_id = id_at(&main, rel);
    let ctx = old_path_ctx(project, &[row(&main, rel, "spec")]);
    let out = update::call(&ctx, json!({"id": main_id, "patch": {"title": "New"}}))
        .await
        .unwrap();
    assert_eq!(
        sorted_keys(&out),
        ["abs_path", "id", "requested_id", "updated"],
        "{out}"
    );
    assert_eq!(out["requested_id"], json!(main_id), "{out}");
    assert_eq!(
        out["abs_path"],
        json!(wt.join(rel).to_string_lossy()),
        "{out}"
    );
}

/// The writes routed through `name_the_target` (`link`, `augment`, `update_entry`) name the file
/// they wrote by `key` and `rel_path`, without `abs_path`, and `update_entry`'s ledger
/// `artifact_id` goes because the key addresses the tracker.
#[tokio::test]
async fn name_the_target_on_the_derived_path_adds_key_and_rel_path_and_drops_abs_path_and_artifact_id(
) {
    let (_tmp, root, ctx, tracker) = ledger_checkout(&[]);
    let named = json!({"status": "ok", "key": "t", "rel_path": TRACKER_REL});

    let out = Artifact
        .call(
            &ctx,
            json!({"action": "link", "src_id": id_at(&root, OTHER_REL), "dst_id": tracker,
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

    let out = Artifact
        .call(
            &ctx,
            json!({"action": "augment", "id": tracker, "merge": true,
                   "augment": {"params": {"note": "x"}}}),
        )
        .await
        .unwrap();
    assert_eq!(out, named, "augment: {out}");

    let out = Artifact
        .call(
            &ctx,
            json!({"action": "update_entry", "id": tracker, "entry_collection": "items",
                   "entry_id": "F-1", "fields": {"t": "b"}}),
        )
        .await
        .unwrap();
    assert!(
        out.get("artifact_id").is_none() && out.get("abs_path").is_none(),
        "update_entry: {out}"
    );
    assert_eq!(out["key"], json!("t"), "{out}");
    assert_eq!(out["rel_path"], json!(TRACKER_REL), "{out}");
    assert_eq!(
        out["entry_id"],
        json!("F-1"),
        "the entry token stays: {out}"
    );
}

/// `update_entry`'s `artifact_id` follows the reference rule as `append_entry`'s does: gone where
/// the key addresses the tracker, kept (hex) where another file holds the key.
#[tokio::test]
async fn update_entry_artifact_id_follows_the_reference_rule() {
    let args = |tracker: &str| {
        json!({"action": "update_entry", "id": tracker, "entry_collection": "items",
               "entry_id": "F-1", "fields": {"t": "b"}})
    };

    let (_tmp, _root, ctx, tracker) = ledger_checkout(&[]);
    let out = Artifact.call(&ctx, args(&tracker)).await.unwrap();
    assert!(out.get("artifact_id").is_none(), "unique key: {out}");
    assert_eq!(out["key"], json!("t"), "{out}");

    let (_tmp, _root, ctx, tracker) = ledger_checkout(&[("docs/elsewhere/t.md", "# t\n")]);
    let out = Artifact.call(&ctx, args(&tracker)).await.unwrap();
    assert_eq!(out["artifact_id"], json!(tracker), "shared key: {out}");
    assert_eq!(out["key"], json!("t"), "{out}");
    assert_eq!(out["rel_path"], json!(TRACKER_REL), "{out}");
    assert!(out.get("abs_path").is_none(), "{out}");
}

/// A write routed through `name_the_target` (`augment`, a plain `link`) to a file whose key
/// another file holds names it by `key` and `rel_path`, and by its 16-hex `id` too: the key names
/// two files, and nothing else in the answer addresses this one (E4c2-R3 (b)).
// mutation: drop the `id` `name_the_target` adds where the key cannot address the file.
#[tokio::test]
async fn a_routed_write_to_a_shared_key_names_its_document_by_id() {
    const SHARED: &str = "docs/specs/a/plan.md";
    let plan = spec_text("Plan");
    let (_tmp, root) = opted_in(&[
        (SHARED, plan.as_str()),
        ("docs/specs/b/plan.md", plan.as_str()),
        (OTHER_REL, plan.as_str()),
    ]);
    let ctx = derived_ctx(
        plain(&root),
        &[row(&root, SHARED, "spec"), row(&root, OTHER_REL, "spec")],
    );
    let hex = id_at(&root, SHARED);

    for args in [
        json!({"action": "augment", "id": hex, "augment": {"prompt": "p"}}),
        json!({"action": "link", "src_id": hex, "dst_id": id_at(&root, OTHER_REL),
               "rel": "implements"}),
    ] {
        let out = Artifact.call(&ctx, args.clone()).await.unwrap();
        assert_eq!(
            sorted_keys(&out),
            ["id", "key", "rel_path", "status"],
            "{args}: {out}"
        );
        assert_eq!(out["key"], json!("plan"), "{args}: {out}");
        assert_eq!(out["rel_path"], json!(SHARED), "{args}: {out}");
        assert_eq!(out["id"], json!(hex), "{args}: {out}");
    }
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
/// `key` and `rel_path`. A destination whose key another file holds has no `[[key]]` form that
/// names it alone, so the link has no text home: it is refused (E7b-1 R5) before the status
/// moves, and no answer names the destination.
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
        let dst = id_at(&root, "docs/specs/old-plan.md");

        let result = Artifact
            .call(
                &ctx,
                json!({"action": "link", "src_id": id_at(&root, "docs/specs/new-plan.md"),
                       "dst_id": dst, "rel": "supersedes"}),
            )
            .await;
        if shared {
            let msg = format!("{:#}", result.expect_err("a destination with a shared key"));
            assert!(msg.contains("target not nameable"), "{msg}");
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

/// R3 (d): the write lands on a path git ignores, while one listed file holds its key. The one
/// holder the count finds is that other file, so the key names it and not the write: the result
/// keeps `id`.
#[tokio::test]
async fn a_write_git_ignores_keeps_id_when_another_file_holds_its_key() {
    let (_tmp, root) = opted_in(&[("docs/x.md", "# x\n"), ("ignored/.gitignore", "*.md\n")]);
    let ctx = derived_ctx(plain(&root), &[]);
    let listed = key_listings_of(&root);

    let v = create::call(&ctx, spec("ignored/x.md")).await.unwrap();
    assert!(
        !list_checkout_paths(&root)
            .unwrap()
            .contains(&"ignored/x.md".to_owned()),
        "precondition: git does not list the write"
    );
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["id"], json!(id_at(&root, "ignored/x.md")), "{v}");
    assert_eq!(v["key"], json!("x"), "{v}");
    assert_eq!(
        key_listings_of(&root) - listed,
        1,
        "still one listing per write"
    );
}

/// R3 (d), the same through a nested repository: git does not descend into it, so a write there
/// is not listed and the one listed holder of its key is another file. The result keeps `id`.
#[tokio::test]
async fn a_write_inside_a_nested_repository_keeps_id_when_another_file_holds_its_key() {
    let (_tmp, root) = opted_in(&[("docs/x.md", "# x\n")]);
    let nested = root.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "--quiet"]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = create::call(&ctx, spec("nested/x.md")).await.unwrap();
    assert!(
        !list_checkout_paths(&root)
            .unwrap()
            .contains(&"nested/x.md".to_owned()),
        "precondition: git does not list the write"
    );
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["id"], json!(id_at(&root, "nested/x.md")), "{v}");
    assert_eq!(v["key"], json!("x"), "{v}");
}

/// R3 (d): no listed file holds the key, not even the write (git ignores it), so the key
/// addresses nothing and the result keeps `id`.
#[tokio::test]
async fn a_write_whose_key_no_listed_file_holds_keeps_id() {
    let (_tmp, root) = opted_in(&[("ignored/.gitignore", "*.md\n")]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = create::call(&ctx, spec("ignored/lonely.md")).await.unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["id"], json!(id_at(&root, "ignored/lonely.md")), "{v}");
    assert_eq!(v["key"], json!("lonely"), "{v}");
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
