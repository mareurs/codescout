//! `create` results name the document by location (E4c-1 Task 2).
//!
//! `create` answers `{key, rel_path}` (E4c2-R6): `rel_path` is relative to the git root of the
//! session (forward slashes), `key` is `identity::key::key_of` over that path and is `null` when
//! the file name gives none or the key space puts the path outside it. `id` is there only where the
//! key cannot address the file, so a null key keeps it; no answer carries `abs_path`.

use serde_json::{json, Value};

use super::testfixture::{derived_ctx, plain};
use super::{create, ToolContext};
use crate::librarian::current_project::CurrentProject;
use crate::librarian::derived::testkit::{linked_worktree, opted_in};

fn spec(rel_path: &str) -> Value {
    json!({"rel_path": rel_path, "kind": "spec", "title": "T", "body": "body"})
}

fn sorted_keys(v: &Value) -> Vec<&str> {
    let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort_unstable();
    keys
}

/// The session in the folder `proj` of the opted-in checkout at `root` (a monorepo subproject).
fn ctx_below(root: &std::path::Path, proj: &std::path::Path) -> ToolContext {
    derived_ctx(
        CurrentProject {
            abs_path: proj.to_path_buf(),
            ..plain(root)
        },
        &[],
    )
}

#[tokio::test]
async fn create_result_carries_rel_path_and_a_key_when_the_name_gives_one() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = create::call(&ctx, spec("docs/specs/my-spec.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
    assert_eq!(v["rel_path"], json!("docs/specs/my-spec.md"));
    assert_eq!(v["key"], json!("my-spec"));

    // Through `repo=<the session's own root>` too: the write path is one.
    let mut with_repo = spec("docs/specs/other.md");
    with_repo["repo"] = json!("r");
    let v = create::call(&ctx, with_repo).await.unwrap();
    assert_eq!(v["rel_path"], json!("docs/specs/other.md"), "{v}");
    assert_eq!(v["key"], json!("other"), "{v}");
    assert_eq!(sorted_keys(&v), ["key", "rel_path"], "{v}");
}

#[tokio::test]
async fn create_result_of_a_file_without_a_key_has_a_null_key_and_has_rel_path() {
    let (_tmp, root) = opted_in(&[]);
    let ctx = derived_ctx(plain(&root), &[]);

    // A space is outside the key charset: `key_of` refuses the name. The key cannot address the
    // file, so the answer keeps `id`.
    let v = create::call(&ctx, spec("docs/Spec Notes.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["key"], Value::Null, "{v}");
    assert_eq!(v["rel_path"], json!("docs/Spec Notes.md"));

    // A hex16-shaped name is refused as a key too.
    let v = create::call(&ctx, spec("docs/0123456789abcdef.md"))
        .await
        .unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["key"], Value::Null, "{v}");
}

#[tokio::test]
async fn create_in_a_subproject_reports_the_git_root_relative_path() {
    let (_tmp, root) = opted_in(&[]);
    let proj = root.join("myproj");
    std::fs::create_dir_all(&proj).unwrap();
    let ctx = ctx_below(&root, &proj);

    let v = create::call(&ctx, spec("docs/guide.md")).await.unwrap();
    assert_eq!(v["rel_path"], json!("myproj/docs/guide.md"), "{v}");
    assert_eq!(v["key"], json!("guide"), "{v}");
    assert!(proj.join("docs/guide.md").is_file());
    assert!(v.get("abs_path").is_none(), "{v}");

    // A folder-index readme at the project base takes its folder's name, which is the
    // project's folder when the path is read from the git root.
    let v = create::call(&ctx, spec("README.md")).await.unwrap();
    assert_eq!(v["rel_path"], json!("myproj/README.md"), "{v}");
    assert_eq!(v["key"], json!("myproj"), "{v}");
}

#[tokio::test]
async fn create_outside_the_key_space_reports_a_null_key() {
    let (_tmp, root) = opted_in(&[(".codescout/key-space.toml", "exclude = [\"contrib\"]\n")]);
    let ctx = derived_ctx(plain(&root), &[]);

    let v = create::call(&ctx, spec("contrib/x.md")).await.unwrap();
    assert_eq!(sorted_keys(&v), ["id", "key", "rel_path"], "{v}");
    assert_eq!(v["key"], Value::Null, "{v}");
    assert_eq!(v["rel_path"], json!("contrib/x.md"));

    // The control: the same name outside the excluded folder has a key, so the answer above
    // comes from the key space and not from the fixture.
    let v = create::call(&ctx, spec("docs/x.md")).await.unwrap();
    assert_eq!(v["key"], json!("x"), "{v}");
}

#[tokio::test]
async fn create_in_a_worktree_session_reports_the_worktree_relative_path() {
    let (_tmp, _main, wt, project) = linked_worktree(&[]);
    let ctx = derived_ctx(project, &[]);

    let v = create::call(&ctx, spec("docs/specs/w.md")).await.unwrap();
    assert_eq!(v["rel_path"], json!("docs/specs/w.md"), "{v}");
    assert_eq!(v["key"], json!("w"), "{v}");
    assert!(wt.join("docs/specs/w.md").is_file());
    assert!(v.get("abs_path").is_none(), "{v}");
}
