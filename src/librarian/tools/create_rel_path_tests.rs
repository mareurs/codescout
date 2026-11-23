//! `create` results and the routed writes name the document by location (E4c-1 Task 2).
//!
//! `create` answers `{id, abs_path, rel_path, key}` on every path: `rel_path` is relative to the
//! git root of the session (forward slashes), `key` is `identity::key::key_of` over that path and
//! is `null` when the file name gives none or the key space puts the path outside it. `update`
//! answers exactly what it answered before. `name_the_target` adds `rel_path` beside the
//! `abs_path` it adds.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{json, Value};

use super::{artifact::Artifact, create, TestToolContextBuilder, Tool, ToolContext};
use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;
use crate::librarian::current_project::CurrentProject;
use crate::librarian::workspace::Root;

/// A context whose workspace root `r` is `git_root`, and whose project sits at `abs_path` below
/// it; `main_root` makes the project a linked worktree.
fn ctx_for(git_root: &Path, abs_path: &Path, main_root: Option<&Path>) -> ToolContext {
    TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
        .with_root(Root {
            name: "r".into(),
            path: git_root.to_path_buf(),
        })
        .with_current_project(Arc::new(CurrentProject {
            abs_path: abs_path.to_path_buf(),
            git_root: git_root.to_path_buf(),
            main_root: main_root.map(Path::to_path_buf),
            umbrella: None,
        }))
        .build()
}

fn spec(rel_path: &str) -> Value {
    json!({"rel_path": rel_path, "kind": "spec", "title": "T", "body": "body"})
}

fn sorted_keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    keys
}

#[tokio::test]
async fn create_result_carries_rel_path_and_a_key_when_the_name_gives_one() {
    let tmp = tempfile::TempDir::new().unwrap();
    let ctx = ctx_for(tmp.path(), tmp.path(), None);

    let v = create::call(&ctx, spec("docs/specs/my-spec.md"))
        .await
        .unwrap();
    assert_eq!(
        sorted_keys(&v),
        ["abs_path", "id", "key", "rel_path"],
        "{v}"
    );
    assert_eq!(v["rel_path"], json!("docs/specs/my-spec.md"));
    assert_eq!(v["key"], json!("my-spec"));

    // Through `repo=<workspace root>` too: the write path is one.
    let mut with_repo = spec("docs/specs/other.md");
    with_repo["repo"] = json!("r");
    let v = create::call(&ctx, with_repo).await.unwrap();
    assert_eq!(v["rel_path"], json!("docs/specs/other.md"), "{v}");
    assert_eq!(v["key"], json!("other"), "{v}");
}

#[tokio::test]
async fn create_result_of_a_file_without_a_key_has_a_null_key_and_has_rel_path() {
    let tmp = tempfile::TempDir::new().unwrap();
    let ctx = ctx_for(tmp.path(), tmp.path(), None);

    // A space is outside the key charset: `key_of` refuses the name.
    let v = create::call(&ctx, spec("docs/Spec Notes.md"))
        .await
        .unwrap();
    assert_eq!(
        sorted_keys(&v),
        ["abs_path", "id", "key", "rel_path"],
        "{v}"
    );
    assert_eq!(v["key"], Value::Null, "{v}");
    assert_eq!(v["rel_path"], json!("docs/Spec Notes.md"));

    // A hex16-shaped name is refused as a key too.
    let v = create::call(&ctx, spec("docs/0123456789abcdef.md"))
        .await
        .unwrap();
    assert_eq!(
        sorted_keys(&v),
        ["abs_path", "id", "key", "rel_path"],
        "{v}"
    );
    assert_eq!(v["key"], Value::Null, "{v}");
}

#[tokio::test]
async fn create_in_a_subproject_reports_the_git_root_relative_path() {
    let tmp = tempfile::TempDir::new().unwrap();
    let proj = tmp.path().join("myproj");
    std::fs::create_dir_all(&proj).unwrap();
    let ctx = ctx_for(tmp.path(), &proj, None);

    let v = create::call(&ctx, spec("docs/guide.md")).await.unwrap();
    assert_eq!(v["rel_path"], json!("myproj/docs/guide.md"), "{v}");
    assert_eq!(v["key"], json!("guide"), "{v}");
    assert!(
        v["abs_path"]
            .as_str()
            .unwrap()
            .ends_with("myproj/docs/guide.md"),
        "{v}"
    );

    // A folder-index readme at the project base takes its folder's name, which is the
    // project's folder when the path is read from the git root.
    let v = create::call(&ctx, spec("README.md")).await.unwrap();
    assert_eq!(v["rel_path"], json!("myproj/README.md"), "{v}");
    assert_eq!(v["key"], json!("myproj"), "{v}");
}

#[tokio::test]
async fn create_outside_the_key_space_reports_a_null_key() {
    let tmp = tempfile::TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join(".codescout")).unwrap();
    std::fs::write(
        tmp.path().join(".codescout/key-space.toml"),
        "exclude = [\"contrib\"]\n",
    )
    .unwrap();
    let ctx = ctx_for(tmp.path(), tmp.path(), None);

    let v = create::call(&ctx, spec("contrib/x.md")).await.unwrap();
    assert_eq!(
        sorted_keys(&v),
        ["abs_path", "id", "key", "rel_path"],
        "{v}"
    );
    assert_eq!(v["key"], Value::Null, "{v}");
    assert_eq!(v["rel_path"], json!("contrib/x.md"));

    // The control: the same name outside the excluded folder has a key, so the answer above
    // comes from the key space and not from the fixture.
    let v = create::call(&ctx, spec("docs/x.md")).await.unwrap();
    assert_eq!(v["key"], json!("x"), "{v}");
}

#[tokio::test]
async fn create_in_a_worktree_session_reports_the_worktree_relative_path() {
    let tmp = tempfile::TempDir::new().unwrap();
    let main = tmp.path().join("repo");
    let wt = main.join(".worktrees/feat");
    std::fs::create_dir_all(&wt).unwrap();
    let ctx = ctx_for(&wt, &wt, Some(&main));

    let v = create::call(&ctx, spec("docs/specs/w.md")).await.unwrap();
    assert_eq!(v["rel_path"], json!("docs/specs/w.md"), "{v}");
    assert_eq!(v["key"], json!("w"), "{v}");
    assert!(
        v["abs_path"]
            .as_str()
            .unwrap()
            .contains("/.worktrees/feat/docs/specs/w.md"),
        "{v}"
    );
}

const MAIN: &str = "/repo/docs/trackers/t.md";
const SHADOW: &str = "/repo/.worktrees/feat/docs/trackers/t.md";

/// A tracker row at `abs`, the shape the fixtures of `artifact`'s own tests use.
fn seed_row(ctx: &ToolContext, abs: &str, kind: &str) -> String {
    let id = crate::librarian::ids::artifact_id_from_abs(Path::new(abs));
    artifact::upsert(
        &ctx.catalog.lock(),
        &TestArtifactRowBuilder::new(&id)
            .with_abs_path(abs)
            .with_kind(kind)
            .build(),
    )
    .unwrap();
    id
}

#[tokio::test]
async fn name_the_target_adds_rel_path_beside_abs_path() {
    use crate::librarian::tools::worktree::test_support::{seed_main_tracker, wt_ctx};
    for worktree in [false, true] {
        let ctx = if worktree {
            wt_ctx(Catalog::open_in_memory().unwrap())
        } else {
            ctx_for(Path::new("/repo"), Path::new("/repo"), None)
        };
        let src = if worktree {
            seed_main_tracker(&ctx.catalog.lock())
        } else {
            seed_row(&ctx, MAIN, "tracker")
        };
        let dst = seed_row(&ctx, "/repo/docs/specs/other.md", "spec");
        let out = Artifact
            .call(
                &ctx,
                json!({"action": "link", "src_id": src, "dst_id": dst, "rel": "implements"}),
            )
            .await
            .unwrap();
        let want = if worktree { SHADOW } else { MAIN };
        assert_eq!(out["abs_path"], json!(want), "worktree={worktree}: {out}");
        assert_eq!(
            out["rel_path"],
            json!("docs/trackers/t.md"),
            "worktree={worktree}: {out}"
        );
    }
}

/// What a bare `"ok"` answer becomes (the `augment` shape): `{status, abs_path, rel_path}`.
#[tokio::test]
async fn a_bare_ok_write_answer_is_promoted_and_names_both_paths() {
    let ctx = ctx_for(Path::new("/repo"), Path::new("/repo"), None);
    let id = seed_row(&ctx, MAIN, "tracker");
    let out = Artifact
        .call(
            &ctx,
            json!({"action": "augment", "id": id,
                   "augment": {"prompt": "p", "params": {"note": "x"}}}),
        )
        .await
        .unwrap();
    assert_eq!(
        out,
        json!({"status": "ok", "abs_path": MAIN, "rel_path": "docs/trackers/t.md"}),
        "{out}"
    );
}

/// An `update` names no path, so the guide router keeps sending it to `librarian`
/// (`adapter.rs`, pinned there). The exact key set, in a plain session and a worktree session
/// where the write lands on the shadow row.
#[tokio::test]
async fn update_results_are_unchanged() {
    const TEXT: &str =
        "---\nid: ID\nkind: spec\ntitle: Old\nstatus: draft\n---\n\n# Old\n\ncontent\n";
    for worktree in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let main: PathBuf = tmp.path().join("repo");
        let wt = main.join(".worktrees/feat");
        let rel = "docs/specs/s.md";
        std::fs::create_dir_all(main.join("docs/specs")).unwrap();
        std::fs::create_dir_all(wt.join("docs/specs")).unwrap();
        let main_path = main.join(rel);
        let main_id = crate::librarian::ids::artifact_id_from_abs(&main_path);
        std::fs::write(&main_path, TEXT.replace("ID", &main_id)).unwrap();
        std::fs::write(wt.join(rel), TEXT.replace("ID", &main_id)).unwrap();
        let ctx = if worktree {
            ctx_for(&wt, &wt, Some(&main))
        } else {
            ctx_for(&main, &main, None)
        };
        artifact::upsert(
            &ctx.catalog.lock(),
            &TestArtifactRowBuilder::new(&main_id)
                .with_abs_path(&main_path)
                .with_kind("spec")
                .build(),
        )
        .unwrap();

        let out = crate::librarian::tools::update::call(
            &ctx,
            json!({"id": main_id, "patch": {"title": "New"}}),
        )
        .await
        .unwrap();
        let want: &[&str] = if worktree {
            &["abs_path", "id", "requested_id", "updated"]
        } else {
            &["id", "updated"]
        };
        assert_eq!(sorted_keys(&out), want, "worktree={worktree}: {out}");
    }
}
