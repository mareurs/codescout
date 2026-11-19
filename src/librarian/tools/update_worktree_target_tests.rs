//! `update` in a worktree session, by the id `find` listed.
//!
//! `docs/issues/2026-11-17-in-a-worktree-session-doc-update-by-a-listed-id-writes-the-worktree-copy-under-a-new-id.md`
//!
//! `resolve_write_target` forks a main-checkout row into a shadow row at the worktree path, so
//! the write lands in the worktree's copy under the shadow's id. The answer must say so: the id
//! it carries is not the id the caller passed.

use crate::librarian::catalog::artifact::{self, TestArtifactRowBuilder};
use crate::librarian::catalog::Catalog;

const TEXT: &str = "---\nid: ID\nkind: spec\ntitle: Old\nstatus: draft\n---\n\n# Old\n\ncontent\n";

struct Scenario {
    _tmp: tempfile::TempDir,
    ctx: crate::librarian::tools::ToolContext,
    main_path: std::path::PathBuf,
    wt_path: std::path::PathBuf,
    main_id: String,
}

fn scenario() -> Scenario {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("repo");
    let wt = main.join(".worktrees/feat");
    let rel = "docs/specs/s.md";
    std::fs::create_dir_all(main.join("docs/specs")).unwrap();
    std::fs::create_dir_all(wt.join("docs/specs")).unwrap();
    let main_path = main.join(rel);
    let wt_path = wt.join(rel);
    let main_id = crate::librarian::ids::artifact_id_from_abs(&main_path);
    // git's checkout copy: identical at fork.
    std::fs::write(&main_path, TEXT.replace("ID", &main_id)).unwrap();
    std::fs::write(&wt_path, TEXT.replace("ID", &main_id)).unwrap();
    let ctx =
        crate::librarian::tools::TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_current_project(std::sync::Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: wt.clone(),
                    git_root: wt.clone(),
                    main_root: Some(main.clone()),
                    umbrella: None,
                },
            ))
            .build();
    artifact::upsert(
        &ctx.catalog.lock(),
        &TestArtifactRowBuilder::new(&main_id)
            .with_abs_path(&main_path)
            .with_kind("spec")
            .build(),
    )
    .unwrap();
    Scenario {
        _tmp: tmp,
        ctx,
        main_path,
        wt_path,
        main_id,
    }
}

/// The write lands in the worktree's copy (the overlay's design) and the answer names the
/// row it changed: the id it carries differs from the one passed, so the answer returns the
/// id passed and the path written.
#[tokio::test]
async fn an_update_by_a_main_id_names_the_worktree_row_it_wrote() {
    let s = scenario();
    let out = crate::librarian::tools::update::call(
        &s.ctx,
        serde_json::json!({"id": s.main_id, "patch": {"title": "New"}}),
    )
    .await
    .unwrap();

    // Boundary: the overlay behaviour the bug does not contest.
    assert_eq!(out["updated"], true, "{out}");
    assert_ne!(out["id"], serde_json::json!(s.main_id), "{out}");
    assert!(std::fs::read_to_string(&s.wt_path)
        .unwrap()
        .contains("title: New"));
    assert!(std::fs::read_to_string(&s.main_path)
        .unwrap()
        .contains("title: Old"));

    // The bug: nothing in the answer says the id changed or where the write went.
    assert_eq!(out["requested_id"], serde_json::json!(s.main_id), "{out}");
    assert_eq!(
        out["abs_path"],
        serde_json::json!(s.wt_path.to_string_lossy()),
        "{out}"
    );
}

/// An update by an id that needs no fork carries neither field.
#[tokio::test]
async fn an_update_by_the_row_id_itself_carries_no_requested_id() {
    let s = scenario();
    let first = crate::librarian::tools::update::call(
        &s.ctx,
        serde_json::json!({"id": s.main_id, "patch": {"title": "New"}}),
    )
    .await
    .unwrap();
    let shadow_id = first["id"].as_str().unwrap().to_string();
    let out = crate::librarian::tools::update::call(
        &s.ctx,
        serde_json::json!({"id": shadow_id, "patch": {"title": "Newer"}}),
    )
    .await
    .unwrap();
    assert_eq!(out["id"], serde_json::json!(shadow_id), "{out}");
    assert!(out.get("requested_id").is_none(), "{out}");
}
