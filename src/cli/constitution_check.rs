//! `codescout constitution-check [--path <path>]` — read-only, fast query for
//! codescout-companion's hooks. With `--path`, returns path-scoped rules
//! matching that path (for the PreToolUse hook); without it, returns global
//! (path-less) rules (for the UserPromptSubmit hook). Always exits 0; on any
//! internal error, prints `[]` rather than failing, so a broken query
//! degrades to "no injection" instead of blocking the caller.

use crate::librarian::current_project::{linked_checkout, lookup_git_root};
use crate::librarian::tools::constitution_check::{
    find_global_rules, find_matching_rules, has_constitution, MatchedRule,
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
/// above `--project` (or the working directory). No git root is no rules. In a linked worktree they
/// are those of the main checkout: a rule is in force for the repository, not for one commit of it.
/// A main checkout with no such collection (a bare repository, a branch from before the box) has no
/// say, and the worktree's own rules count.
fn rules(args: &ConstitutionCheckArgs) -> Vec<MatchedRule> {
    let Some(start) = args
        .project
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .and_then(|p| std::fs::canonicalize(p).ok())
    else {
        return Vec::new();
    };
    let root = match linked_checkout(&start) {
        Some((_, main)) if has_constitution(&main) => main,
        _ => match lookup_git_root(&start) {
            Some(root) => root,
            None => return Vec::new(),
        },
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
    use std::path::{Path, PathBuf};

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

    /// A main checkout whose `constitution` box holds one rule with this status, committed, and a
    /// linked worktree of that commit. Returns the temp folder and the two roots.
    fn main_and_worktree(status: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (main, wt) = (dir.path().join("main"), dir.path().join("wt"));
        let coll = main.join("docs/boxes/constitution/constitution");
        std::fs::create_dir_all(&coll).unwrap();
        std::fs::write(
            coll.join("readme.md"),
            "---\ntitle: Constitution\nlifetime: ledger\nentry_kinds: [rule]\nstatuses: {active: open, superseded: terminal}\ninitial_status: active\n---\n",
        )
        .unwrap();
        set_rule(&main, status);
        git(&main, &["init", "-q"]);
        git(&main, &["add", "-A"]);
        git(&main, &["commit", "-q", "-m", "init"]);
        git(&main, &["worktree", "add", "-q", wt.to_str().unwrap()]);
        (dir, main, wt)
    }

    fn set_rule(root: &Path, status: &str) {
        std::fs::write(
            root.join("docs/boxes/constitution/constitution/r-1.md"),
            format!("---\nentry_kind: rule\ntitle: R\nstatus: {status}\nstatus_since: 2026-11-26\ncreated: 2026-11-26\n---\n\nPush to x only.\n"),
        )
        .unwrap();
    }

    fn git(cwd: &Path, args: &[&str]) {
        let mut cmd = std::process::Command::new("git");
        cmd.args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .current_dir(cwd);
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    }

    fn ids(root: &Path) -> Vec<String> {
        let args = ConstitutionCheckArgs {
            project: Some(root.to_path_buf()),
            path: None,
        };
        rules(&args).into_iter().map(|r| r.id).collect()
    }

    #[test]
    fn a_linked_worktree_gets_a_rule_that_the_main_checkout_added_later() {
        let (_dir, main, wt) = main_and_worktree("superseded");
        set_rule(&main, "active");
        assert_eq!(ids(&main), ["r-1"]);
        assert_eq!(ids(&wt), ["r-1"]);
    }

    #[test]
    fn a_linked_worktree_drops_a_rule_that_the_main_checkout_closed() {
        let (_dir, main, wt) = main_and_worktree("active");
        assert_eq!(ids(&wt), ["r-1"]);
        set_rule(&main, "superseded");
        assert_eq!(ids(&main), Vec::<String>::new());
        assert_eq!(ids(&wt), Vec::<String>::new());
    }

    /// A bare repository with worktrees, a main checkout that was moved, or one on a branch from
    /// before the box: the main folder has no rules to give, so the worktree's own ones count.
    #[test]
    fn a_linked_worktree_keeps_its_own_rules_when_the_main_checkout_has_no_constitution() {
        let (_dir, main, wt) = main_and_worktree("active");
        std::fs::remove_dir_all(main.join("docs")).unwrap();
        assert_eq!(ids(&main), Vec::<String>::new());
        assert_eq!(ids(&wt), ["r-1"]);
    }
}
