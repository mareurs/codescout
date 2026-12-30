use super::super::routes::DashboardState;
use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};

/// Dashboard endpoint: report basic index health.
///
/// Post-L-01 the dashboard queries Qdrant via the retrieval stack rather
/// than reading the legacy sqlite db. Drift telemetry was sqlite-only and
/// is dropped; `get_drift` below returns a stub envelope for compatibility
/// with the existing UI until the dashboard catches up.
pub async fn get_index(State(state): State<DashboardState>) -> Json<Value> {
    let client = match crate::retrieval::client::RetrievalClient::from_env(Some(
        &state.project_root,
    ))
    .await
    {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!(target: "dashboard", "retrieval stack offline: {e}");
            return Json(json!({
                "available": false,
                "reason": format!("Retrieval stack offline: {e}"),
            }));
        }
    };

    let project_id = index_id(&state.project_root).await;
    let collection = client.config.collection("code_chunks");
    match client.project_index_stats(&collection, &project_id).await {
        Ok((chunks, files)) => Json(json!({
            "available": chunks > 0,
            "file_count": files,
            "chunk_count": chunks,
            "project_id": project_id,
            "collection": collection,
        })),
        Err(e) => Json(json!({
            "available": false,
            "reason": format!("Index status query failed: {e}"),
        })),
    }
}

/// The id under which `codescout index` stores the project at `root`: the one its workspace gives
/// it, else its own name; in a linked worktree, that of the worktree's own index.
async fn index_id(root: &std::path::Path) -> String {
    let id = match crate::agent::workspace_member_id(root).await {
        Some(id) => id,
        None => match crate::config::project::ProjectConfig::load_or_default(root) {
            Ok(config) => config.project.name,
            Err(_) => root
                .file_name()
                .map_or_else(|| "root".into(), |name| name.to_string_lossy().into_owned()),
        },
    };
    crate::tools::semantic::index::store_project_id(id, Some(root))
}

#[derive(Deserialize)]
pub struct DriftParams {
    #[allow(dead_code)]
    pub threshold: Option<f32>,
}

/// Drift telemetry was a sqlite-side feature of the legacy index and is
/// dropped in L-01 step 8. Return an empty envelope so existing UI code
/// that polls this endpoint still works without 404s; rewire to a
/// Qdrant-backed drift query in a future commit if telemetry shows users
/// miss it.
pub async fn get_drift(
    State(_state): State<DashboardState>,
    Query(_params): Query<DriftParams>,
) -> Json<Value> {
    Json(json!({
        "available": false,
        "files": [],
        "note": "Drift detection was removed in L-01 step 8. Track in issue if needed.",
    }))
}

#[cfg(test)]
mod tests {
    // mutation: answer with the directory name, or skip `workspace_member_id` or `store_project_id`.
    #[tokio::test]
    async fn the_index_id_is_the_one_that_codescout_index_uses() {
        let host = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(host.path()).unwrap().join("dir");
        let member = root.join("addon");
        std::fs::create_dir_all(member.join(".codescout")).unwrap();
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        for (at, name) in [(&root, "home"), (&member, "own-name")] {
            let toml = format!("[project]\nname = \"{name}\"\n");
            std::fs::write(at.join(".codescout/project.toml"), toml).unwrap();
        }
        assert_eq!(super::index_id(&root).await, "home");
        assert_eq!(super::index_id(&member).await, "own-name");

        let workspace = "[workspace]\nname = \"home\"\n\n\
                         [[project]]\nid = \"addon-id\"\nroot = \"addon\"\nlanguages = [\"python\"]\n";
        std::fs::write(
            crate::config::workspace::workspace_config_path(&root),
            workspace,
        )
        .unwrap();
        assert_eq!(super::index_id(&member).await, "addon-id");

        let git_dir = root.join(".git/worktrees/wt");
        std::fs::create_dir_all(&git_dir).unwrap();
        std::fs::write(git_dir.join("HEAD"), "ref: refs/heads/wt\n").unwrap();
        let worktree = host.path().join("wt");
        std::fs::create_dir_all(&worktree).unwrap();
        let pointer = format!("gitdir: {}\n", git_dir.display());
        std::fs::write(worktree.join(".git"), pointer).unwrap();
        assert_eq!(super::index_id(&worktree).await, "home@wt");
    }
}
