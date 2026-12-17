//! `codescout box umbrella [--json]`: report the repository's resolved path, main checkout, and
//! matching librarian umbrella (if any), strictly read-only without creating any files.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;

use super::{project_root, wants_json, BoxArgs};
use crate::cli::hot_view::{not_shown, one_line, Outcome};
use crate::librarian::current_project::workspace_with_project_umbrellas;
use crate::librarian::workspace::{
    default_config_path, load as load_workspace, Umbrella, WorkspaceConfig,
};
use crate::util::fs::to_forward_slash;
use crate::util::path_security::{is_linked_worktree, worktree_main_root};

/// The `schema_version` of `codescout box umbrella --json`.
pub(crate) const UMBRELLA_SCHEMA_VERSION: u64 = 1;

/// Whether `args` invokes `codescout box umbrella`.
pub(super) fn is_umbrella(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("umbrella")
}

/// Read the global workspace config without creating it. An empty `LIBRARIAN_WORKSPACE` disables
/// the global config; a missing default file yields an empty config.
fn load_global_readonly() -> Result<WorkspaceConfig, String> {
    match std::env::var_os("LIBRARIAN_WORKSPACE") {
        Some(raw) if raw.is_empty() => Ok(WorkspaceConfig::default()),
        Some(raw) => load_workspace(Path::new(&raw)).map_err(|e| one_line(&e)),
        None => {
            let Ok(path) = default_config_path() else {
                return Ok(WorkspaceConfig::default());
            };
            if !path.exists() {
                return Ok(WorkspaceConfig::default());
            }
            load_workspace(&path).map_err(|e| one_line(&e))
        }
    }
}

/// Find the first umbrella whose members contain `main_checkout` or `repo`.
fn match_umbrella<'a>(
    umbrellas: &'a [Umbrella],
    repo: &Path,
    main_checkout: &Path,
) -> Option<&'a Umbrella> {
    umbrellas.iter().find(|u| {
        u.members.iter().any(|m| {
            let member = std::fs::canonicalize(m).unwrap_or_else(|_| m.clone());
            main_checkout.starts_with(&member) || repo.starts_with(&member)
        })
    })
}

fn canonical_or_self(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Evaluate `codescout box umbrella [--json]` in `cwd`. Never writes to disk.
pub(super) fn umbrella_run(args: &BoxArgs, cwd: &Path) -> Outcome {
    let json_mode = wants_json(args);
    let root = match project_root(args, cwd) {
        Ok(root) => root,
        Err(why) => return not_shown(json_mode, &one_line(&why)),
    };
    let global = match load_global_readonly() {
        Ok(ws) => ws,
        Err(why) => return not_shown(json_mode, &why),
    };
    let repo = canonical_or_self(&root);
    let main_checkout = if is_linked_worktree(&repo) {
        worktree_main_root(&repo)
            .map(|p| canonical_or_self(&p))
            .unwrap_or_else(|| repo.clone())
    } else {
        repo.clone()
    };
    let ws = workspace_with_project_umbrellas(&main_checkout, &Arc::new(global));
    let matched = match_umbrella(&ws.umbrellas, &repo, &main_checkout);

    let repo_str = to_forward_slash(&repo);
    let main_str = to_forward_slash(&main_checkout);

    if json_mode {
        let umbrella_val = match matched {
            Some(u) => {
                let members: Vec<String> = u
                    .members
                    .iter()
                    .map(|m| to_forward_slash(&canonical_or_self(m)))
                    .collect();
                json!({
                    "name": u.name,
                    "members": members,
                })
            }
            None => serde_json::Value::Null,
        };
        let payload = json!({
            "schema_version": UMBRELLA_SCHEMA_VERSION,
            "repo": repo_str,
            "main_checkout": main_str,
            "umbrella": umbrella_val,
        });
        Outcome {
            code: 0,
            stdout: format!("{payload}\n"),
        }
    } else {
        let mut out = format!("repo: {repo_str}\nmain_checkout: {main_str}\n");
        match matched {
            Some(u) => {
                out.push_str(&format!("umbrella: {}\n", u.name));
                for m in &u.members {
                    out.push_str(&format!(
                        "  - {}\n",
                        to_forward_slash(&canonical_or_self(m))
                    ));
                }
            }
            None => out.push_str("umbrella: none\n"),
        }
        Outcome {
            code: 0,
            stdout: out,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::boxes::tests::Repo;

    #[test]
    fn match_umbrella_handles_main_checkout_worktree_and_outside_repo() {
        let a = Repo::new();
        let b = Repo::new();
        let outside = Repo::new();
        let umbrellas = vec![Umbrella {
            name: "suite".to_string(),
            members: vec![a.path().to_path_buf(), b.path().to_path_buf()],
        }];
        let a_canon = canonical_or_self(a.path());
        let outside_canon = canonical_or_self(outside.path());
        assert_eq!(
            match_umbrella(&umbrellas, &a_canon, &a_canon).map(|u| u.name.as_str()),
            Some("suite")
        );
        // Linked worktree path outside the umbrella still matches via main_checkout.
        assert_eq!(
            match_umbrella(&umbrellas, &outside_canon, &a_canon).map(|u| u.name.as_str()),
            Some("suite")
        );
        assert!(match_umbrella(&umbrellas, &outside_canon, &outside_canon).is_none());
    }
}
