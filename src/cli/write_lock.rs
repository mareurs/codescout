//! The project write lock, taken by the CLI commands that write.
//!
//! The MCP server serialises every write on `<project root>/.codescout/write.lock`; the CLI
//! locks the same kind of file, so a `codescout doc update` run from a shell waits for an agent's
//! `append_entry` instead of rewriting a ledger under it (a lost update).
//!
//! **Which file.** The CLI locks `<lock_root>/.codescout/write.lock`, where [`lock_root`] is the
//! nearest directory, from the project the CLI resolved up to its git root, that holds a
//! `.codescout/project.toml` (the git root when none does). MCP locks the directory it was
//! launched, activated or pinned at, with no walk upward. The two reach the SAME file when MCP's
//! activated directory is the nearest one holding a `project.toml`. They reach DIFFERENT files
//! when MCP is activated at a directory without a `project.toml`, or for an umbrella member, and
//! the two writers then do not exclude each other. Plan E's per-ledger file lock is the fix; this
//! module is the per-project lock only.
//!
//! **When.** The lock is taken after `open_ctx` and held until the tool body returns, so a
//! refusal costs no catalog work and the order matches MCP (flock before SQLite). A command that
//! does not write takes none.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};

use crate::agent::{acquire_write_guard, holder_record_path, open_lock_file, WriteGuard};
use crate::librarian::current_project::CurrentProject;

/// The directory whose `.codescout/write.lock` the CLI locks for a project that starts at `start`
/// inside the git root `git_root`: the nearest directory from `start` up to and including
/// `git_root` that holds `.codescout/project.toml`, else `git_root`.
pub(crate) fn lock_root_for(start: &Path, git_root: &Path) -> PathBuf {
    for dir in start.ancestors() {
        if dir.join(".codescout").join("project.toml").is_file() {
            return dir.to_path_buf();
        }
        if dir == git_root {
            break;
        }
    }
    git_root.to_path_buf()
}

/// The directory whose `.codescout/write.lock` the CLI locks for `cp`: the nearest directory from
/// `cp.abs_path` up to and including `cp.git_root` that holds `.codescout/project.toml`, else
/// `cp.git_root`.
pub(crate) fn lock_root(cp: &CurrentProject) -> PathBuf {
    lock_root_for(&cp.abs_path, &cp.git_root)
}

/// Take the project write lock for `command`, waiting up to the project's
/// `security.write_lock_timeout_secs`. The returned guard releases the lock when dropped.
///
/// A CLI process that resolved no project has nothing to lock: that is an error naming
/// `--project`, never a command that runs unlocked.
pub(crate) async fn take(
    ctx: &crate::librarian::tools::ToolContext,
    command: &str,
) -> Result<WriteGuard> {
    let (root, timeout) = lock_target(ctx)?;
    // The writers that take this lock read the derived index. A cold one is built here, before the
    // wait, because a build inside the lock outlasts the wait of the next writer.
    if let Some(cp) = ctx.current_project.as_deref() {
        crate::librarian::derived::reader::warm(&cp.git_root).await;
    }
    take_at(&root, timeout, command).await
}

/// [`take`] for a write that reads no derived index (`audit-doc-refs --write-baseline`): the same
/// lock and wait, and no index is built before it.
pub(crate) async fn take_unindexed(
    ctx: &crate::librarian::tools::ToolContext,
    command: &str,
) -> Result<WriteGuard> {
    let (root, timeout) = lock_target(ctx)?;
    take_at(&root, timeout, command).await
}

/// The directory whose lock a CLI write of `ctx` takes, and how long it waits for it.
fn lock_target(ctx: &crate::librarian::tools::ToolContext) -> Result<(PathBuf, Duration)> {
    let cp = ctx.current_project.as_deref().ok_or_else(|| {
        anyhow!(
            "no project to lock for this write; run it inside a project or pass `--project <dir>`"
        )
    })?;
    let root = lock_root(cp);
    let config = crate::config::project::ProjectConfig::load_or_default(&root)
        .context("reading the project's write-lock timeout")?;
    Ok((
        root,
        Duration::from_secs(config.security.write_lock_timeout_secs),
    ))
}

/// [`take`] below the project lookup: lock `<root>/.codescout/write.lock` within `timeout`.
///
/// The in-process mutex is fresh, because a CLI process runs one command and nothing else in it
/// contends; the cross-process flock is what excludes MCP and other CLI processes. A refusal
/// carries the holder record (for example `codescout:sid-beta append_entry`) in its message.
///
/// The lock files it makes are machine-local, so git is told to ignore them in the repository's
/// `info/exclude` ([`crate::memory::ignore_local_files`]), as a server start does.
pub(crate) async fn take_at(root: &Path, timeout: Duration, command: &str) -> Result<WriteGuard> {
    let file = open_lock_file(root).context("opening the project write lock file")?;
    let guard = acquire_write_guard(
        Arc::new(tokio::sync::Mutex::new(())),
        file,
        holder_record_path(root),
        timeout,
        &format!("codescout-cli {command}"),
    )
    .await?;
    // Under the lock, so two CLI writers of one project do not rewrite the exclude file at once. A
    // writer of another worktree or of a nested project can: the file is one for the repository. A
    // line that it drops comes back with the next write.
    crate::memory::ignore_local_files(root);
    Ok(guard)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::audit_doc_refs::AuditArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct AuditCli {
        #[command(flatten)]
        args: AuditArgs,
    }

    fn audit(argv: &[&str]) -> AuditArgs {
        AuditCli::try_parse_from(std::iter::once("audit-doc-refs").chain(argv.iter().copied()))
            .expect("the audit-doc-refs argv parses")
            .args
    }

    fn project(abs_path: &Path, git_root: &Path) -> CurrentProject {
        CurrentProject {
            abs_path: abs_path.to_path_buf(),
            git_root: git_root.to_path_buf(),
            main_root: None,
            umbrella: None,
        }
    }

    // mutation: make `lock_root_for` return `git_root`. (This test also pins that `lock_root` agrees
    // with it; a `lock_root` that stopped calling it and kept its own loop would still pass.)
    #[test]
    fn lock_root_for_matches_lock_root() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        // A nested project: its `project.toml` is nearer than the git root.
        let nested = repo.join("packages/app");
        std::fs::create_dir_all(nested.join(".codescout")).unwrap();
        std::fs::write(
            nested.join(".codescout/project.toml"),
            "[project]\nname = \"app\"\n",
        )
        .unwrap();
        let deep = nested.join("src/deep");
        std::fs::create_dir_all(&deep).unwrap();
        let bare = repo.join("docs");
        std::fs::create_dir_all(&bare).unwrap();

        for start in [&deep, &nested, &bare, &repo] {
            assert_eq!(
                lock_root_for(start, &repo),
                lock_root(&project(start, &repo)),
                "the same root for a start of {start:?}"
            );
        }
        assert_eq!(lock_root_for(&deep, &repo), nested);
        assert_eq!(lock_root_for(&bare, &repo), repo);
    }

    // mutation: make `lock_root` return `cp.abs_path.clone()`.
    #[test]
    fn the_lock_root_is_the_nearest_project_toml_within_the_git_root() {
        let tmp = tempfile::tempdir().unwrap();

        let repo = tmp.path().join("repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join(".codescout")).unwrap();
        std::fs::write(
            repo.join(".codescout/project.toml"),
            "[project]\nname = \"t\"\n",
        )
        .unwrap();
        let deep = repo.join("sub/dir");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(
            lock_root(&project(&deep, &repo)),
            repo,
            "a project.toml above the working directory, inside the git root, names the root"
        );

        let repo2 = tmp.path().join("repo2");
        std::fs::create_dir_all(repo2.join(".git")).unwrap();
        let x = repo2.join("x");
        std::fs::create_dir_all(&x).unwrap();
        assert_eq!(
            lock_root(&project(&x, &repo2)),
            repo2,
            "with no project.toml anywhere the git root is the lock root"
        );
    }

    /// The lock files are out of `git status` with no server ever started, also for a project below the
    /// git root: its document writes take the checkout lock at the root.
    // mutation: drop `ignore_local_files`, or the checkout lock at the root from `append_to_git_exclude`.
    #[tokio::test]
    async fn a_cli_lock_leaves_no_lock_file_in_git_status() {
        use crate::librarian::derived::testkit::{committed_checkout, git};
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("repo");
        committed_checkout(&root, &[("README.md", "x\n")]);
        let sub = root.join("packages/app");
        std::fs::create_dir_all(&sub).unwrap();
        for dir in [&sub, &root] {
            let _lock = take_at(dir, Duration::from_secs(5), "box x add")
                .await
                .unwrap();
            let _checkout = crate::agent::acquire_checkout_lock(&root, Duration::from_secs(5), "t")
                .await
                .unwrap();
            assert!(dir.join(".codescout/write.lock").exists());
            assert_eq!(git(&root, &["status", "--porcelain", "-uall"]), "");
        }
        assert!(!root.join(".gitignore").exists());
    }

    // mutation: open the lock file under `root.join("sub")` in `take_at`.
    #[tokio::test]
    async fn a_held_lock_refuses_the_cli_and_names_the_holder() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let held = acquire_write_guard(
            Arc::new(tokio::sync::Mutex::new(())),
            open_lock_file(root).unwrap(),
            holder_record_path(root),
            Duration::from_secs(1),
            "codescout:sid-beta append_entry",
        )
        .await
        .unwrap();

        let err = take_at(root, Duration::from_millis(200), "doc update")
            .await
            .err()
            .expect("a held lock refuses the CLI");
        assert!(
            format!("{err:#}").contains("codescout:sid-beta append_entry"),
            "the refusal names the holder record, got: {err:#}"
        );

        drop(held);
        assert!(
            take_at(root, Duration::from_millis(200), "doc update")
                .await
                .is_ok(),
            "the lock is free again once the holder drops it"
        );
    }

    /// `doctor` only reads (E8-6 Ruling C), so its command takes no project write lock: the code of
    /// `cli/doctor.rs` outside its tests names no `write_lock`.
    // mutation: take `write_lock::take(&ctx, "doctor")` in `doctor::run` again.
    #[test]
    fn doctor_never_takes_the_lock() {
        let src = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli/doctor.rs"),
        )
        .unwrap();
        let live = src
            .split("#[cfg(test)]\nmod tests")
            .next()
            .expect("split yields a first part");
        assert!(
            live.contains("pub async fn run("),
            "the scan reads the command's code"
        );
        assert!(
            !live.contains("write_lock"),
            "`codescout doctor` takes a lock"
        );
    }

    /// `audit-doc-refs` writes no tracker, so only `--write-baseline` gives it a lock to take (see
    /// `audit_doc_refs_takes_the_lock_only_to_write_a_baseline`): `--no-emit-tracker` is
    /// accepted and ignored (CI passes it), and `--tracker-id` is no flag.
    // mutation: drop the hidden `--no-emit-tracker` arg; add `--tracker-id` back.
    #[test]
    fn audit_doc_refs_accepts_no_emit_tracker_and_has_no_tracker_id() {
        let _ = audit(&["--no-emit-tracker"]);
        assert!(AuditCli::try_parse_from(["audit-doc-refs", "--tracker-id", "t"]).is_err());
    }

    /// `audit-doc-refs` is a read, except that `--write-baseline` writes a file: only then does it
    /// take the project write lock, and a held lock refuses it with the holder named.
    // mutation: take the lock for every run; or never take it (the baseline is then written under
    // another session's write).
    #[tokio::test]
    async fn audit_doc_refs_takes_the_lock_only_to_write_a_baseline() {
        let (_tmp, root) = crate::librarian::derived::testkit::opted_in(&[("docs/a.md", "x\n")]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout/project.toml"),
            "[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = 1\n",
        )
        .unwrap();
        let ctx = crate::librarian::tools::testfixture::derived_ctx(
            crate::librarian::tools::testfixture::plain(&root),
        );
        let held = take_at(
            &root,
            Duration::from_secs(1),
            "codescout:sid-beta append_entry",
        )
        .await
        .unwrap();

        let read = crate::cli::audit_doc_refs::lock_for(&ctx, &audit(&["--baseline", "b.txt"]))
            .await
            .unwrap();
        assert!(read.is_none(), "a run that writes nothing takes no lock");

        let write_args = audit(&["--baseline", "b.txt", "--write-baseline"]);
        let err = crate::cli::audit_doc_refs::lock_for(&ctx, &write_args)
            .await
            .err()
            .expect("a held lock refuses a baseline write");
        assert!(
            format!("{err:#}").contains("codescout:sid-beta append_entry"),
            "the refusal names the holder, got: {err:#}"
        );

        drop(held);
        let free = crate::cli::audit_doc_refs::lock_for(&ctx, &write_args)
            .await
            .unwrap();
        assert!(free.is_some(), "the lock is taken once it is free");
    }

    /// An opted-in project whose derived index is cold, with a 1 s write-lock wait, and its context.
    fn cold_project() -> (
        tempfile::TempDir,
        PathBuf,
        crate::librarian::tools::ToolContext,
    ) {
        let (tmp, root) = crate::librarian::derived::testkit::opted_in(&[("docs/a.md", "x\n")]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout/project.toml"),
            "[project]\nname = \"t\"\n[security]\nwrite_lock_timeout_secs = 1\n",
        )
        .unwrap();
        let ctx = crate::librarian::tools::testfixture::derived_ctx(
            crate::librarian::tools::testfixture::plain(&root),
        );
        assert!(
            !root.join(".codescout/derived.db").exists(),
            "the fixture starts cold"
        );
        (tmp, root, ctx)
    }

    /// A writer that finds the derived index cold builds it before it waits for the project lock,
    /// so a build never runs inside the lock: here the lock is held by another, the wait is refused,
    /// and the index is built all the same.
    // mutation: take the lock first, or leave the warm-up out of `take`.
    #[tokio::test]
    async fn take_builds_a_cold_index_before_it_waits_for_the_lock() {
        let (_tmp, root, ctx) = cold_project();
        let held = take_at(
            &root,
            Duration::from_secs(1),
            "codescout:sid-beta append_entry",
        )
        .await
        .unwrap();
        let err = take(&ctx, "doc update")
            .await
            .err()
            .expect("a held lock refuses the second writer");
        assert!(
            format!("{err:#}").contains("codescout:sid-beta append_entry"),
            "the refusal names the holder, got: {err:#}"
        );
        assert!(
            root.join(".codescout/derived.db").exists(),
            "the index was built before the wait, not inside a lock"
        );
        drop(held);
    }

    /// The baseline write reads no index, so its lock builds none.
    // mutation: warm inside `take_unindexed`, or in `lock_for`.
    #[tokio::test]
    async fn a_baseline_write_builds_no_derived_index() {
        let (_tmp, root, ctx) = cold_project();
        let write_args = audit(&["--baseline", "b.txt", "--write-baseline"]);
        let guard = crate::cli::audit_doc_refs::lock_for(&ctx, &write_args)
            .await
            .unwrap();
        assert!(guard.is_some(), "the baseline write takes the lock");
        assert!(
            !root.join(".codescout/derived.db").exists(),
            "and builds no index it does not read"
        );
    }
}
