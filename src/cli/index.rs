//! The index run behind `codescout index`, shared with `codescout transcripts sync`.

use std::path::Path;

use crate::retrieval::code_store::VectorBackend;

/// Build or refresh the retrieval index of the project at `root`; returns the printed report.
pub async fn index_project(root: &Path, force: bool) -> anyhow::Result<String> {
    index_project_on(root, force, VectorBackend::resolve()).await
}

/// [`index_project`] on a named vector backend instead of the one the environment selects.
pub async fn index_project_on(
    root: &Path,
    force: bool,
    backend: VectorBackend,
) -> anyhow::Result<String> {
    index_project_on_with(root, force, backend, |r| async move {
        crate::librarian::tools::reindex_derived::sync_checkout_from_env(&r).await
    })
    .await
}

async fn index_project_on_with<F, Fut>(
    root: &Path,
    force: bool,
    backend: VectorBackend,
    derived_sync: F,
) -> anyhow::Result<String>
where
    F: FnOnce(std::path::PathBuf) -> Fut,
    Fut: std::future::Future<
        Output = Option<crate::librarian::tools::reindex_derived::AutoDerivedSyncOutcome>,
    >,
{
    // Resolve project_id via Agent activation, then drive the retrieval-stack sync directly.
    let agent = crate::agent::Agent::new(Some(root.to_path_buf())).await?;
    let (project_id, ignore_patterns) = agent
        .with_project(|p| {
            Ok((
                p.project_id().to_string(),
                p.config.ignored_paths.for_index()?,
            ))
        })
        .await?;
    // A member opened by its directory is keyed by the id the workspace above gives it,
    // as the server keys it; `Agent::new` saw only the name on disk.
    let project_id = crate::agent::workspace_member_id(root)
        .await
        .unwrap_or(project_id);
    // The same sync the server runs: a linked worktree builds its delta index.
    let (report, suffix) = crate::agent::project_sync::sync_once_on(
        root.to_path_buf(),
        project_id,
        force,
        ignore_patterns,
        backend,
    )
    .await?;
    let mut out = format!("{report}{suffix}");
    if let Some(crate::librarian::tools::reindex_derived::AutoDerivedSyncOutcome::Ran(derived)) =
        derived_sync(root.to_path_buf()).await
    {
        if let Some(line) = format_derived_summary(&derived) {
            out.push('\n');
            out.push_str(&line);
        }
    }
    Ok(out)
}

/// Concise summary line appended to `codescout index` output when derived vectors processed chunks,
/// removed stale vectors, or recorded errors.
fn format_derived_summary(
    report: &crate::librarian::tools::reindex_derived::DerivedEmbedReport,
) -> Option<String> {
    if report.chunks == 0 && report.removed == 0 && report.errors.is_empty() {
        return None;
    }
    let mut line = format!(
        "Derived vectors: {} embedded, {} cached, {} up-to-date, {} removed",
        report.embedded, report.from_cache, report.up_to_date, report.removed
    );
    if !report.errors.is_empty() {
        line.push_str(&format!(", {} error(s)", report.errors.len()));
    }
    Some(line)
}

/// What the scope check of a build decided.
#[derive(Debug, PartialEq, Eq)]
pub enum ScopeGate {
    /// Build.
    Proceed,
    /// Do not build; the text goes to stderr and the exit code is 2.
    Refused(String),
}

/// The scope check a build runs first: a broad root (home directory, system path) or more
/// indexable bytes than `security.max_index_bytes` needs a decision. `yes` makes it; otherwise a
/// terminal is asked (`ask` gets the scope text and answers the question) and a pipe is refused.
/// An unreadable root is not a refusal: the build reports that itself.
pub async fn scope_gate(
    root: &Path,
    yes: bool,
    interactive: bool,
    ask: impl FnOnce(&str) -> bool,
) -> ScopeGate {
    use crate::embed::preflight::{check_index_scope, PreflightVerdict};
    if yes {
        return ScopeGate::Proceed;
    }
    let config = crate::config::project::ProjectConfig::load_or_default(root).ok();
    let max = config
        .as_ref()
        .map(|c| c.security.max_index_bytes)
        .unwrap_or_else(|| crate::config::project::SecuritySection::default().max_index_bytes);
    let patterns = match config.map(|c| c.ignored_paths.for_index()).transpose() {
        Ok(patterns) => patterns.unwrap_or_default(),
        Err(e) => return ScopeGate::Refused(format!("{e:#}")),
    };
    let walk_root = root.to_path_buf();
    let verdict =
        tokio::task::spawn_blocking(move || check_index_scope(&walk_root, max, &patterns)).await;
    let Ok(Ok(PreflightVerdict::RequiresConfirmation(info))) = verdict else {
        return ScopeGate::Proceed;
    };
    let scope = info.elicitation_message();
    if interactive {
        if ask(&scope) {
            ScopeGate::Proceed
        } else {
            ScopeGate::Refused("Not indexed.".to_string())
        }
    } else {
        ScopeGate::Refused(format!(
            "{scope}\n\nRefusing to index without a confirmation. Re-run with `--yes` to index \
             this root, or narrow the root with `-p <DIR>`."
        ))
    }
}

/// Print `scope` to stderr and read one line from stdin; only `y` or `yes` goes on.
pub fn ask_on_terminal(scope: &str) -> bool {
    use std::io::Write;
    eprintln!("{scope}");
    eprint!("Index it? [y/N] ");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    if std::io::stdin().read_line(&mut line).is_err() {
        return false;
    }
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// The JSON `codescout index --status` answers for the project at `root`.
pub async fn index_status(root: &Path) -> anyhow::Result<String> {
    run_tool(&crate::tools::semantic::IndexStatus, root).await
}

/// The JSON `codescout index --verify` answers for the project at `root`.
pub async fn index_verify(root: &Path) -> anyhow::Result<String> {
    run_tool(&crate::tools::semantic::IndexVerify, root).await
}

async fn run_tool<T: crate::tools::Tool>(tool: &T, root: &Path) -> anyhow::Result<String> {
    let ctx = crate::cli::tool_ctx::server_tool_ctx(root).await?;
    let out = tool.call(serde_json::json!({}), &ctx).await?;
    Ok(serde_json::to_string_pretty(&out)?)
}

#[cfg(all(test, feature = "remote-embed"))]
mod tests {
    use super::*;
    use crate::retrieval::code_store::VectorBackend;

    /// `project.toml` for a fixture root. The `[embeddings]` url is never answered: the HTTP
    /// embedder is built without contacting it, so a build that embeds fails and one that does
    /// not succeeds. (Only a `remote-embed` build has that transport; the test is gated on it.)
    /// No ambient env decides which embedder runs (docs/conventions/test-env-isolation.md).
    fn project_toml(name: &str) -> String {
        format!(
            "[project]\nname = \"{name}\"\nlanguages = [\"rust\"]\n\n\
             [embeddings]\nmodel = \"fixture-model\"\nurl = \"http://127.0.0.1:9/v1\"\n"
        )
    }

    /// `<tmp>/proj` (main) and `<tmp>/wt` (a linked worktree of it holding `src/a.rs`).
    fn linked_worktree() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("proj");
        let wt = dir.path().join("wt");
        let meta = main.join(".git").join("worktrees").join("wtname");
        std::fs::create_dir_all(&meta).unwrap();
        std::fs::write(meta.join("HEAD"), "ref: refs/heads/feature\n").unwrap();
        std::fs::create_dir_all(main.join(".codescout")).unwrap();
        std::fs::write(main.join(".codescout/project.toml"), project_toml("proj")).unwrap();
        std::fs::create_dir_all(wt.join(".codescout")).unwrap();
        std::fs::create_dir_all(wt.join("src")).unwrap();
        std::fs::write(wt.join(".git"), format!("gitdir: {}\n", meta.display())).unwrap();
        std::fs::write(wt.join(".codescout/project.toml"), project_toml("proj-wt")).unwrap();
        std::fs::write(wt.join("src/a.rs"), "fn a() {}\n").unwrap();
        (dir, wt)
    }

    /// In a linked worktree the build is the delta sync (`sync_worktree`), as the server's
    /// build is. Only `sync_worktree` records the dirty set, and it does so before it embeds,
    /// so it is on disk even though the fixture's embedder cannot be reached. `sync_project`,
    /// which the build used to call directly, records none.
    #[tokio::test]
    async fn cli_index_in_a_linked_worktree_runs_the_delta_sync() {
        let (_dir, wt) = linked_worktree();

        let _ = index_project_on(&wt, false, VectorBackend::SqliteVec).await;

        let state = crate::retrieval::index_state::read_index_state(&wt)
            .expect("a worktree build must record the dirty set for the delta it syncs");
        assert!(
            state.dirty_paths.contains(&"src/a.rs".to_string()),
            "src/a.rs is not in main's index, so it is dirty: {:?}",
            state.dirty_paths
        );
    }

    // mutation: fail `index_project_on` when derived sync returns `None`/skips, or drop the
    // summary line when derived sync ran with `chunks > 0`.
    #[tokio::test]
    async fn cli_index_runs_best_effort_derived_sync_without_failing_code_index() {
        use crate::librarian::tools::reindex_derived::{
            AutoDerivedSyncOutcome, DerivedEmbedReport,
        };

        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap().join("empty");
        crate::librarian::derived::testkit::committed_checkout(
            &root,
            &[(".codescout/project.toml", &project_toml("empty-idx"))],
        );

        // Non-opted-in checkout via production `index_project_on` skips cleanly and creates no
        // derived db or vectors sidecar.
        let plain_out = index_project_on(&root, false, VectorBackend::SqliteVec)
            .await
            .expect("non-opted-in index_project_on must succeed");
        assert!(
            !plain_out.contains("Derived vectors:"),
            "non-opted-in checkout must not print derived summary: {plain_out}"
        );
        assert!(!root.join(".codescout/derived.db").exists());
        assert!(!root.join(".codescout/derived.db.vectors").exists());

        // Derived sync failure (`None`) never fails `index_project_on_with`.
        let err_out =
            index_project_on_with(&root, false, VectorBackend::SqliteVec, |_r| async { None })
                .await
                .expect("derived sync error must not fail code indexing");
        assert!(!err_out.contains("Derived vectors:"), "{err_out}");

        // Derived sync that ran over chunks appends the summary line.
        let ran_out = index_project_on_with(&root, false, VectorBackend::SqliteVec, |_r| async {
            Some(AutoDerivedSyncOutcome::Ran(DerivedEmbedReport {
                chunks: 5,
                embedded: 3,
                from_cache: 1,
                up_to_date: 1,
                removed: 2,
                errors: vec!["one warning".into()],
                ..DerivedEmbedReport::default()
            }))
        })
        .await
        .expect("index_project_on_with with derived report must succeed");
        assert!(
            ran_out.contains(
                "\nDerived vectors: 3 embedded, 1 cached, 1 up-to-date, 2 removed, 1 error(s)"
            ),
            "expected derived summary line in output: {ran_out}"
        );
    }
}

#[cfg(test)]
mod derived_summary_tests {
    use super::*;
    use crate::librarian::tools::reindex_derived::DerivedEmbedReport;

    // mutation: emit a summary line when `chunks == 0` or omit the error count when `errors` is
    // non-empty.
    #[test]
    fn format_derived_summary_handles_empty_clean_and_error_reports() {
        assert_eq!(format_derived_summary(&DerivedEmbedReport::default()), None);

        let clean = DerivedEmbedReport {
            chunks: 4,
            embedded: 2,
            from_cache: 1,
            up_to_date: 1,
            removed: 0,
            ..DerivedEmbedReport::default()
        };
        assert_eq!(
            format_derived_summary(&clean).as_deref(),
            Some("Derived vectors: 2 embedded, 1 cached, 1 up-to-date, 0 removed")
        );

        let with_errs = DerivedEmbedReport {
            errors: vec!["boom".into(), "pow".into()],
            ..clean
        };
        assert_eq!(
            format_derived_summary(&with_errs).as_deref(),
            Some("Derived vectors: 2 embedded, 1 cached, 1 up-to-date, 0 removed, 2 error(s)")
        );

        let removals_only = DerivedEmbedReport {
            removed: 2,
            ..DerivedEmbedReport::default()
        };
        assert_eq!(
            format_derived_summary(&removals_only).as_deref(),
            Some("Derived vectors: 0 embedded, 0 cached, 0 up-to-date, 2 removed")
        );
    }
}
