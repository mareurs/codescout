use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::ToolContext;

/// How many entries the derived phase's `errors` sample shows. The count beside it is exact.
pub(super) const ERROR_SAMPLE: usize = 20;

/// The arguments of `reindex`. A key not listed here (`force`, which the tool once took) is
/// accepted and ignored: `serde` skips unknown fields, and the librarian's `ignored_params`
/// answer names an undeclared key.
#[derive(Deserialize)]
struct Args {
    repo: Option<String>,
    /// When true, the derived phase embeds every chunk again and reads no cached vector, however
    /// its markers stand (after switching embedding models or backends, or to refresh vectors a
    /// marker vouches for wrongly).
    reembed: Option<bool>,
    /// Scope of the reindex. Defaults to `project` when a current project is
    /// resolved, else `all`. Mirrors the read-tool scope semantics.
    scope: Option<super::scope::Scope>,
}

// Ruling 1/2 (Task 4 brief): `ctx.project_root()` does not exist — `project_root()`
// lives on the *agent* and is async. Duplicated from gather.rs:294 rather than made
// `pub` mid-run. A shard is a per-REPO committed artifact, so export runs once
// against the current project's root, never once per reindex target.
//
// Task 6: `abs_path` is a sub-project inside a repo (e.g. a monorepo member),
// never the export destination — `.codescout/audit/` belongs at the repo
// root so every sub-project's shard lands in the one place `read_shards`
// looks. Use `main_root` (linked worktree → its main checkout) or else
// `git_root`, and drop the `ctx.workspace.roots.first()` fallback entirely:
// guessing an unrelated configured root is worse than skipping export this
// call, which is what `None` now means to every caller.
//
// KNOWN GAP (Important 4, task-6 review) — same helper, same limitation as
// audit_log.rs's copy: `main_root` assumes a linked worktree lives UNDER its
// main checkout, which is this repo's convention, not a git guarantee.
// `git worktree add ../elsewhere` breaks it — `/elsewhere`'s own rows then
// attribute outside whatever `repo_root` this function returns, land in
// `ExportReport::foreign` on every export, and are never claimed by any
// export call this codebase issues. Documented, not handled — see the fuller
// note on audit_log.rs's `project_root()`.
fn project_root(ctx: &ToolContext) -> Option<std::path::PathBuf> {
    ctx.current_project
        .as_ref()
        .map(|cp| cp.main_root.clone().unwrap_or_else(|| cp.git_root.clone()))
}

/// Per target of a reindex: its name and whether it has no git repository, when the target's
/// checkout has not opted in (or has no repository to opt in); `None` for an opted-in target and
/// for a checkout whose opt-in git cannot read (the derived phase names the cause).
/// Names are checkout names ([`checkout_name`]) or a directory's, never a path.
///
/// [`checkout_name`]: crate::librarian::derived::fanout::checkout_name
fn unopted_targets(targets: &[std::path::PathBuf]) -> Vec<Option<(String, bool)>> {
    use crate::librarian::derived::fanout::{checkout_name, dir_name};
    targets
        .iter()
        .map(
            |target| match crate::librarian::current_project::lookup_git_root(target) {
                Some(git_root) => matches!(
                    crate::librarian::derived::guard::opted_in(&git_root),
                    Ok(false)
                )
                .then(|| (checkout_name(&git_root), false)),
                None => Some((dir_name(target), true)),
            },
        )
        .collect()
}

/// The refusal of a reindex none of whose targets has opted in: for one checkout the shared
/// what, why and where instead of a checkout that has not opted in; for several, the members'
/// form naming each by name. One line, never a path.
fn reindex_refusal(
    scope: super::scope::Scope,
    unopted: &[Option<(String, bool)>],
) -> anyhow::Error {
    use super::scope::Scope;
    let named: Vec<&(String, bool)> = unopted.iter().flatten().collect();
    if let ([(_, no_git)], Scope::Project | Scope::Repo) = (named.as_slice(), scope) {
        return super::LibrarianRecoverableError::new(super::not_opted_in_refusal(
            *no_git,
            "`reindex` fills its derived index",
        ));
    }
    let names: Vec<String> = named.iter().map(|(name, _)| name.clone()).collect();
    let no_git: Vec<String> = named
        .iter()
        .filter(|(_, no_git)| *no_git)
        .map(|(name, _)| name.clone())
        .collect();
    let scope = match scope {
        Scope::Project => "project",
        Scope::Repo => "repo",
        Scope::Umbrella => "umbrella",
        Scope::All => "all",
    };
    super::LibrarianRecoverableError::new(super::members_refusal(
        scope,
        "`reindex` fills it",
        &names,
        &no_git,
    ))
}

/// `reindex`: fill the derived index of the checkouts that have opted in, and export the audit
/// shard. Per call: resolve the targets, refuse when none has opted in, run the derived phase when
/// an embedder and a derived store are configured, and export the audit shard. Nothing is written
/// to the old catalog's documents or commits.
pub async fn call(ctx: &ToolContext, args: Value) -> Result<Value> {
    use super::scope::Scope;

    let a: Args = serde_json::from_value(args)?;

    // A cache whose file failed to open is tried again by this call: the server keeps one cache
    // for its life, and a failed open must not turn it off for good (C3-R13). The guard writes what
    // the call staged however it ends. A cancelled call (the client went away mid-drain) would
    // otherwise leave its rows in that shared cache for the next call to write and count.
    let _flush_on_exit = ctx.embedding.as_ref().map(|svc| {
        svc.rearm_cache();
        svc.flush_on_drop()
    });

    let effective_scope = a.scope.unwrap_or_else(|| {
        if ctx.current_project.is_some() {
            Scope::Project
        } else {
            Scope::All
        }
    });

    // targets: the abs roots this reindex covers.
    let targets: Vec<std::path::PathBuf> = match effective_scope {
        Scope::All => {
            if let Some(ref repo_name) = a.repo {
                let root = ctx
                    .workspace
                    .roots
                    .iter()
                    .find(|r| &r.name == repo_name)
                    .ok_or_else(|| anyhow::anyhow!("unknown repo `{}`", repo_name))?;
                vec![root.path.clone()]
            } else {
                ctx.workspace.roots.iter().map(|r| r.path.clone()).collect()
            }
        }
        Scope::Repo => {
            let cp = ctx.current_project.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "scope=repo requires a resolved current project; cwd is outside all \
                     workspace roots. Pass scope=\"all\" to reindex everything."
                )
            })?;
            vec![cp.git_root.clone()]
        }
        Scope::Project => {
            let cp = ctx.current_project.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "scope=project requires a resolved current project; cwd is outside all \
                     workspace roots. Pass scope=\"all\" to reindex everything."
                )
            })?;
            vec![cp.abs_path.clone()]
        }
        Scope::Umbrella => {
            let cp = ctx.current_project.as_deref().ok_or_else(|| {
                anyhow::anyhow!("scope=umbrella requires a resolved current project")
            })?;
            let umbrella_name = cp.umbrella.as_deref().ok_or_else(|| {
                anyhow::anyhow!(
                    "scope=umbrella but no umbrella declared for {}",
                    cp.abs_path.display(),
                )
            })?;
            let umbrella = ctx
                .workspace
                .umbrellas
                .iter()
                .find(|u| u.name == umbrella_name)
                .ok_or_else(|| {
                    anyhow::anyhow!("umbrella `{umbrella_name}` not found in workspace config")
                })?;
            umbrella.members.clone()
        }
    };

    // E7e-1: a reindex fills the derived index of a checkout that has opted in. When no target
    // has (a checkout without the committed line, or no git repository), it is refused here; a
    // target that has not, among others that have, is named by the derived phase of an umbrella in
    // `not_opted_in`.
    let unopted = unopted_targets(&targets);
    if !targets.is_empty() && unopted.iter().all(Option::is_some) {
        return Err(reindex_refusal(effective_scope, &unopted));
    }

    // The derived phase (E5a): it runs for a checkout that has opted in to the derived index, at a
    // scope that names that one checkout, with an embedder and a derived store attached; at scope
    // `umbrella` it runs for each opted-in member in turn (E5c-R4, `derived_embed` is then
    // `{members, not_opted_in}`), and scope `all` has none (its targets are the workspace roots,
    // not checkouts); otherwise `derived_embed` is absent. A phase that cannot start, and an
    // opt-in that cannot be read (git cannot open the repository, or read its `HEAD` or committed
    // `.gitignore`), are reported in `derived_embed.errors`, never as a failed reindex.
    let derived_embed = match (
        effective_scope,
        ctx.embedding.as_ref(),
        ctx.derived_vectors.as_ref(),
    ) {
        (Scope::Project | Scope::Repo, Some(svc), Some(_)) => match super::derived_checkout(ctx) {
            Ok(Some(project)) => Some(serde_json::to_value(
                super::reindex_derived::run(ctx, project, svc, a.reembed.unwrap_or(false))
                    .await
                    .unwrap_or_else(|e| {
                        super::reindex_derived::DerivedEmbedReport::did_not_run(&e)
                    }),
            )?),
            Ok(None) => None,
            Err(e) => Some(serde_json::to_value(
                super::reindex_derived::DerivedEmbedReport::did_not_run(&e),
            )?),
        },
        (Scope::Umbrella, Some(svc), Some(_)) => {
            match super::reindex_derived::run_umbrella(ctx, svc, a.reembed.unwrap_or(false)).await {
                Some(report) => Some(serde_json::to_value(report)?),
                None => None,
            }
        }
        _ => None,
    };

    // Fold-in, best effort: an export failure must never fail a reindex. The
    // envelope reports it so a silently-never-exporting machine is visible
    // (a committed replica that quietly stops updating is the IC-13 this
    // whole phase exists to avoid). Ruling 2: export runs once against the
    // CURRENT PROJECT's root, never once per reindex target — a shard is a
    // per-repo committed artifact, and `targets` may span several repos.
    //
    // Ruling 18 (task-6 round-3 review): gated on the DESTINATION repo's own
    // `.gitattributes` opt-in — writing `.codescout/audit/*.jsonl` into a repo
    // that has not declared `merge=union` for it turns the next branch merge
    // into a plain-text conflict instead of a clean union. A manual
    // `export=true` call (audit_log.rs) is a deliberate, individually-reviewed
    // action and stays ungated; this automatic every-reindex path is exactly
    // the one where nobody is watching each write, so it is the one that
    // needs the check.
    let audit_export = match project_root(ctx) {
        Some(root)
            if crate::librarian::catalog::audit::shard::gitattributes_declares_shard_union(
                &root,
            ) =>
        {
            match crate::librarian::catalog::audit::shard::export(&ctx.catalog.lock().conn, &root) {
                Ok(r) => json!({"exported": r.exported, "through_seq": r.through_seq}),
                Err(e) => {
                    tracing::warn!("audit shard export failed: {e}");
                    json!({"error": e.to_string()})
                }
            }
        }
        Some(_) => json!({
            "skipped": "repo has not opted in — .gitattributes lacks `.codescout/audit/*.jsonl merge=union` (Ruling 18)"
        }),
        None => json!({"skipped": "no current project"}),
    };

    let mut out = json!({
        "audit_export": audit_export,
        "scope": match effective_scope {
            Scope::Project => "project",
            Scope::Repo => "repo",
            Scope::Umbrella => "umbrella",
            Scope::All => "all",
        },
        "targets": targets.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
    });
    if let Some(report) = derived_embed {
        out["derived_embed"] = report;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::testfixture::{indexed_row, opt_in_in_place};
    use crate::librarian::tools::TestToolContextBuilder;
    use crate::librarian::workspace::Root;
    use std::sync::Arc;
    use tempfile::TempDir;

    /// A session whose one root is `tmp_root`, made an opted-in checkout.
    fn mk_ctx(tmp_root: std::path::PathBuf) -> ToolContext {
        opt_in_in_place(&tmp_root);
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp_root,
            })
            .build()
    }

    /// `tmp_root` is the opted-in git root; the session's project is its `project_subdir`.
    fn mk_ctx_with_project(tmp_root: std::path::PathBuf, project_subdir: &str) -> ToolContext {
        opt_in_in_place(&tmp_root);
        TestToolContextBuilder::new(Catalog::open_in_memory().unwrap())
            .with_root(Root {
                name: "r".into(),
                path: tmp_root.clone(),
            })
            .with_current_project(Arc::new(
                crate::librarian::current_project::CurrentProject {
                    abs_path: tmp_root.join(project_subdir),
                    git_root: tmp_root.clone(),
                    main_root: None,
                    umbrella: None,
                },
            ))
            .build()
    }

    /// The answer of a project-scoped reindex names the scope and the one project directory it
    /// ran for, not the repository root or a sibling project.
    #[tokio::test]
    async fn project_scope_names_only_its_project() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("p1/docs")).unwrap();
        std::fs::create_dir_all(root.join("p2/docs")).unwrap();
        std::fs::write(root.join("p1/docs/a.md"), "# A\n").unwrap();
        std::fs::write(root.join("p2/docs/b.md"), "# B\n").unwrap();

        let ctx = mk_ctx_with_project(root.to_path_buf(), "p1");

        let v = call(&ctx, json!({})).await.unwrap();

        assert_eq!(v["scope"].as_str().unwrap(), "project");
        let targets = v["targets"].as_array().unwrap();
        assert_eq!(targets.len(), 1);
        let target = targets[0].as_str().unwrap();
        assert!(
            target.ends_with("p1"),
            "target should end with p1, got: {target}"
        );
    }

    // Task 6, required test 5/6: the reindex fold-in export must target the
    // current project's git_root (via `project_root`), never its `abs_path`
    // when the current project is a sub-project inside a larger repo.
    // Mutation this catches: reverting `project_root` to read `cp.abs_path`
    // (or to fall back to `ctx.workspace.roots.first()`) instead of
    // `cp.main_root.unwrap_or(cp.git_root)` — the shard directory would then
    // land at `root/p1/.codescout/audit` instead of `root/.codescout/audit`,
    // and a later reindex of a sibling sub-project would never find it.
    #[tokio::test]
    async fn audit_export_targets_the_repo_root_not_the_sub_projects_abs_path() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("p1/docs")).unwrap();
        std::fs::write(root.join("p1/docs/a.md"), "# A\n").unwrap();
        // Ruling 18 (task-6 round-3 review): the fold-in export is gated on the
        // destination repo's own opt-in — without this file the call would be
        // skipped entirely and `exported` would stay 0 regardless of whether
        // `project_root` resolves correctly, defeating this test's own point.
        std::fs::write(
            root.join(".gitattributes"),
            ".codescout/audit/*.jsonl merge=union\n",
        )
        .unwrap();

        let ctx = mk_ctx_with_project(root.to_path_buf(), "p1");
        // An old-catalog row the audit trail records (the reindex writes none itself).
        crate::librarian::catalog::artifact::insert_new(
            &ctx.catalog.lock(),
            &indexed_row(&std::fs::canonicalize(root).unwrap(), "p1/docs/a.md"),
        )
        .unwrap();

        let v = call(&ctx, json!({})).await.unwrap();

        let exported = v["audit_export"]["exported"].as_u64().unwrap_or(0);
        assert!(exported >= 1, "{v}");
        assert!(
            root.join(".codescout").join("audit").is_dir(),
            "the shard must land at the git root"
        );
        assert!(
            !root.join("p1").join(".codescout").join("audit").exists(),
            "export must never use the sub-project's abs_path as its destination"
        );
    }

    // Ruling 18 (task-6 round-3 review): the automatic fold-in export must NOT
    // write into a repo that has not declared `merge=union` for the shard
    // path — writing anyway would arm the very branch-merge conflict the
    // attribute exists to prevent, in the one path (automatic, every-reindex)
    // where nobody reviews the individual write. Mutation this catches:
    // dropping the `gitattributes_declares_shard_union` guard from the
    // `Some(root)` match arm — this test's directory would then gain a
    // `.codescout/audit/` the same way the opted-in sibling test does.
    #[tokio::test]
    async fn audit_export_is_skipped_when_the_repo_has_not_opted_in_via_gitattributes() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("p1/docs")).unwrap();
        std::fs::write(root.join("p1/docs/a.md"), "# A\n").unwrap();
        // Deliberately no `.gitattributes` at all.

        let ctx = mk_ctx_with_project(root.to_path_buf(), "p1");
        crate::librarian::catalog::artifact::insert_new(
            &ctx.catalog.lock(),
            &indexed_row(&std::fs::canonicalize(root).unwrap(), "p1/docs/a.md"),
        )
        .unwrap();
        let v = call(&ctx, json!({})).await.unwrap();

        assert!(
            v["audit_export"]["skipped"].is_string(),
            "must report a skip, not attempt the export: {v}"
        );
        assert!(
            !root.join(".codescout").join("audit").exists(),
            "no shard directory may be created for a repo that has not opted in"
        );
    }

    #[tokio::test]
    async fn project_scope_errors_without_current_project() {
        let tmp = TempDir::new().unwrap();
        let ctx = mk_ctx(tmp.path().to_path_buf());
        let err = call(&ctx, json!({"scope": "project"})).await.unwrap_err();
        assert!(err.to_string().contains("scope=project"));
    }

    #[tokio::test]
    async fn defaults_to_all_when_no_current_project() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        std::fs::write(root.join("a.md"), "# A\n").unwrap();
        let ctx = mk_ctx(root.to_path_buf());
        let v = call(&ctx, json!({})).await.unwrap();
        assert_eq!(v["scope"].as_str().unwrap(), "all");
        assert_eq!(v["targets"].as_array().unwrap().len(), 1, "{v}");
    }

    // ---------------------------------------------------------------------------------------------
    // E5c Task 3: `reindex` at scope `umbrella` runs the derived phase per opted-in member (R4).
    // ---------------------------------------------------------------------------------------------

    /// A factory with one in-memory store per checkout root, recording which roots asked, and
    /// refusing the roots in `refuse`.
    struct PerRootFactory {
        stores: parking_lot::Mutex<
            Vec<(
                std::path::PathBuf,
                Arc<crate::librarian::derived_vectors::test_support::InMemoryDerivedStore>,
            )>,
        >,
        refuse: Vec<std::path::PathBuf>,
    }

    impl PerRootFactory {
        fn new(refuse: Vec<std::path::PathBuf>) -> Arc<Self> {
            Arc::new(Self {
                stores: parking_lot::Mutex::new(Vec::new()),
                refuse,
            })
        }

        fn roots(&self) -> Vec<std::path::PathBuf> {
            self.stores.lock().iter().map(|(r, _)| r.clone()).collect()
        }

        fn stored(&self, root: &std::path::Path) -> usize {
            self.stores
                .lock()
                .iter()
                .find(|(r, _)| r == root)
                .map_or(0, |(_, s)| s.chunk_ids().len())
        }
    }

    impl crate::librarian::derived_vectors::DerivedVectorsFactory for PerRootFactory {
        fn for_checkout(
            &self,
            root: &std::path::Path,
        ) -> anyhow::Result<Arc<dyn crate::librarian::derived_vectors::DerivedVectorStore>>
        {
            if self.refuse.iter().any(|r| r == root) {
                anyhow::bail!("the derived store of {} is unreadable", root.display());
            }
            let store = Arc::new(
                crate::librarian::derived_vectors::test_support::InMemoryDerivedStore::new(),
            );
            self.stores.lock().push((root.to_path_buf(), store.clone()));
            Ok(store)
        }
    }

    /// An umbrella `u` of `alpha` and `beta` (opted in, directories `a-dir` and `b-dir`) and
    /// `gamma` (not opted in), the session in `alpha`; an embedder and `factory` attached.
    fn umbrella_fixture(
        factory: Option<Arc<PerRootFactory>>,
        refuse: &[&str],
    ) -> (
        TempDir,
        ToolContext,
        Arc<PerRootFactory>,
        Vec<std::path::PathBuf>,
    ) {
        use crate::librarian::tools::find_derived::find_derived_tests::{
            base_of, in_umbrella, md, member, member_not_opted_in, umbrella_ctx,
        };
        let tmp = TempDir::new().unwrap();
        let base = base_of(&tmp);
        let doc = md("plan", "active", "A", "");
        let alpha = member(&base, "a-dir", "alpha", &[("docs/a.md", &doc)]);
        let beta = member(&base, "b-dir", "beta", &[("docs/b.md", &doc)]);
        let gamma = member_not_opted_in(&base, "g-dir", "gamma");
        let refused: Vec<_> = refuse.iter().map(|d| base.join(d)).collect();
        let factory = factory.unwrap_or_else(|| PerRootFactory::new(refused));
        let mut ctx = umbrella_ctx(in_umbrella(&alpha), &[&alpha, &beta, &gamma], &[]);
        ctx.embedding = Some(Arc::new(
            crate::librarian::embedding::EmbeddingService::new(
                crate::librarian::embedding::test_support::CountingEmbedder::new(4),
            ),
        ));
        ctx.derived_vectors = Some(factory.clone());
        (tmp, ctx, factory, vec![alpha, beta, gamma])
    }

    #[tokio::test]
    async fn an_umbrella_reindex_embeds_every_opted_in_member() {
        let (_tmp, ctx, factory, roots) = umbrella_fixture(None, &[]);
        let out = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();
        let d = &out["derived_embed"];
        let members = d["members"].as_array().unwrap_or_else(|| panic!("{out}"));
        let names: Vec<&str> = members
            .iter()
            .map(|m| m["checkout"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["alpha", "beta"], "named by repo name: {d}");
        for m in members {
            let chunks = m["chunks"].as_u64().unwrap();
            assert!(chunks > 0, "{m}");
            assert_eq!(m["embedded"].as_u64().unwrap(), chunks, "{m}");
            assert_eq!(m["error_count"].as_u64().unwrap(), 0, "{m}");
        }
        assert_eq!(d["not_opted_in"], json!(["gamma"]), "{d}");
        let mut seen = factory.roots();
        seen.sort();
        let mut want = vec![roots[0].clone(), roots[1].clone()];
        want.sort();
        assert_eq!(
            seen, want,
            "the factory saw both opted-in member roots only"
        );
        assert!(factory.stored(&roots[0]) > 0 && factory.stored(&roots[1]) > 0);
        assert!(
            !d.to_string().contains('/'),
            "no path in derived_embed: {d}"
        );
    }

    #[tokio::test]
    async fn an_umbrella_reindex_with_no_opted_in_member_is_refused_naming_each_member() {
        use crate::librarian::tools::find_derived::find_derived_tests::{
            base_of, in_umbrella, member_not_opted_in, umbrella_ctx,
        };
        let tmp = TempDir::new().unwrap();
        let base = base_of(&tmp);
        let one = member_not_opted_in(&base, "one", "one");
        let two = member_not_opted_in(&base, "two", "two");
        let build = || {
            let mut ctx = umbrella_ctx(in_umbrella(&one), &[&one, &two], &[]);
            ctx.embedding = Some(Arc::new(
                crate::librarian::embedding::EmbeddingService::new(
                    crate::librarian::embedding::test_support::CountingEmbedder::new(4),
                ),
            ));
            ctx.derived_vectors = Some(PerRootFactory::new(vec![]));
            ctx
        };
        // E7e-1: no member has opted in, so the reindex refuses, naming each member.
        let err = call(&build(), json!({"scope": "umbrella"}))
            .await
            .expect_err("no member has opted in");
        assert!(
            err.downcast_ref::<crate::librarian::tools::LibrarianRecoverableError>()
                .is_some_and(|e| e.message.contains("`one`") && e.message.contains("`two`")),
            "{err:#}"
        );
    }

    #[tokio::test]
    async fn a_member_that_cannot_start_is_its_entrys_error() {
        let (_tmp, ctx, factory, roots) = umbrella_fixture(None, &["a-dir"]);
        let out = call(&ctx, json!({"scope": "umbrella"})).await.unwrap();
        let members = out["derived_embed"]["members"].as_array().unwrap();
        assert_eq!(members.len(), 2, "{out}");
        let alpha = &members[0];
        assert_eq!(alpha["checkout"], "alpha");
        assert_eq!(alpha["embedded"], 0, "{alpha}");
        assert_eq!(alpha["error_count"], 1, "{alpha}");
        assert!(
            alpha["errors"][0].as_str().unwrap().contains("did not run"),
            "{alpha}"
        );
        let beta = &members[1];
        assert_eq!(beta["checkout"], "beta");
        assert!(beta["embedded"].as_u64().unwrap() > 0, "{beta}");
        assert_eq!(beta["error_count"], 0, "{beta}");
        assert!(factory.stored(&roots[1]) > 0, "beta is embedded");
    }

    #[tokio::test]
    async fn scope_all_runs_no_derived_phase() {
        let (_tmp, ctx, factory, _roots) = umbrella_fixture(None, &[]);
        let out = call(&ctx, json!({"scope": "all"})).await.unwrap();
        assert!(out.get("derived_embed").is_none(), "{out}");
        assert!(factory.roots().is_empty(), "no store was asked for");
    }
}
