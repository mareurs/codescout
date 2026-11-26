//! `codescout constitution-check [--path <path>]` — read-only, fast query for
//! codescout-companion's hooks. With `--path`, returns path-scoped rules
//! matching that path (for the PreToolUse hook); without it, returns global
//! (path-less) rules (for the UserPromptSubmit hook). Always exits 0; on any
//! internal error, prints `[]` rather than failing, so a broken query
//! degrades to "no injection" instead of blocking the caller.

use crate::librarian::current_project::lookup_git_root;
use crate::librarian::tools::constitution_check::{
    find_global_rules, find_matching_rules, MatchedRule,
};
use clap::Args;

#[derive(Debug, Args)]
pub struct ConstitutionCheckArgs {
    /// Project root override. Defaults to current working directory.
    #[arg(long)]
    pub project: Option<std::path::PathBuf>,

    /// The file path a tool is about to touch. Omit to query global
    /// (path-less) rules instead of path-scoped ones.
    #[arg(long)]
    pub path: Option<String>,
}

pub async fn run(args: ConstitutionCheckArgs) {
    let hits = rules(&args);
    println!(
        "{}",
        serde_json::to_string(&hits).unwrap_or_else(|_| "[]".to_string())
    );
}

/// The rules the call asks for, read from the `constitution` box collection of the git root at or
/// above `--project` (or the working directory). No git root is no rules.
fn rules(args: &ConstitutionCheckArgs) -> Vec<MatchedRule> {
    let Some(start) = args
        .project
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .and_then(|p| std::fs::canonicalize(p).ok())
    else {
        return Vec::new();
    };
    let Some(root) = lookup_git_root(&start) else {
        return Vec::new();
    };
    match &args.path {
        Some(p) => find_matching_rules(&root, p),
        None => find_global_rules(&root),
    }
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn run_never_panics_on_a_project_with_no_constitution_trackers() {
        let dir = tempfile::tempdir().unwrap();
        run(ConstitutionCheckArgs {
            project: Some(dir.path().to_path_buf()),
            path: Some("src/solver/x.kt".to_string()),
        })
        .await;
        // No assertion beyond "did not panic" — this is a smoke test for the
        // always-degrade-gracefully contract `find_matching_rules` already
        // covers in detail (see src/librarian/tools/constitution_check.rs).
    }

    #[tokio::test]
    async fn run_never_panics_in_global_mode() {
        let dir = tempfile::tempdir().unwrap();
        run(ConstitutionCheckArgs {
            project: Some(dir.path().to_path_buf()),
            path: None,
        })
        .await;
    }
}
