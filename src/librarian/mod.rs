//! librarian — workspace artifact registry embedded in codescout.

pub mod adapter;
pub(crate) mod advertised;
pub use adapter::{adapters_for, try_build_runtime_with};

pub mod classify;
pub(crate) mod code_refs;
pub mod cutover;
pub mod filter;
pub mod requirements;

pub mod frontmatter;
pub mod ids;
#[cfg(test)]
pub(crate) mod old_fixture;
pub mod statements;
pub mod util;

pub mod augmentation_sidecar;

pub mod derived;
pub mod derived_vectors;
#[cfg(feature = "server-stack")]
pub mod derived_vectors_qdrant;
pub mod embed_text;
pub mod embedding;
// The entry-id allocation rule, and the allocation from the ledger's file alone that
// `append_entry` runs (E6b-R9).
pub(crate) mod entry_alloc;
pub mod entry_token;
pub mod freshness;
pub mod identity;
pub mod lifecycle;
pub mod preview;
pub(crate) mod read_door;
pub mod reindex_progress;
pub mod session_registry;
pub mod vector_cache;
pub(crate) mod windows_spelling;
#[cfg(all(test, windows))]
mod windows_spelling_tests;
pub mod workspace;

pub mod current_project;

pub mod text;
pub mod tools;
pub mod tracker_migration;
#[cfg(test)]
mod writers_boundary_tests;

use anyhow::Result;

/// The environment-derived inputs to [`build_tool_context`], captured as data.
///
/// Exists so tests can *inject* these instead of calling `std::env::set_var`. Mutating
/// process env in a parallel test binary is UB (glibc may `realloc` `environ` under a
/// concurrent `getenv`), and the reader set is effectively the whole suite. See
/// `docs/issues/archive/2026-07-13-test-env-access-ub-nonserial-writers-race-build-tool-context.md`.
#[derive(Debug, Clone, Default)]
pub struct LibrarianEnv {
    /// `LIBRARIAN_WORKSPACE` — path to workspace.toml. `None` → the default config path.
    pub workspace: Option<std::path::PathBuf>,
    /// `LIBRARIAN_DB` — catalog path. `None` → the platform data-local default.
    pub db: Option<std::path::PathBuf>,
    /// `LIBRARIAN_EMBED_MODEL`, falling back to the resolved `CODESCOUT_EMBEDDING_MODEL`
    /// family when unset — absent from BOTH disables the embedding service entirely.
    ///
    /// The fallback exists because the split used to be **mandatory**: the librarian's
    /// artifact embedder and codescout's code-retrieval embedder read two entirely
    /// separate variable families, so configuring one did nothing for the other, and a
    /// deployment that set `CODESCOUT_EMBEDDER_URL` but forgot `LIBRARIAN_EMBED_MODEL`
    /// lost artifact search with no error — the 2026-07-10 outage. Making it optional
    /// keeps the capability (a project that genuinely wants a different model for
    /// artifacts can still set `LIBRARIAN_EMBED_MODEL` explicitly, and it wins) while
    /// removing the trap for everyone who doesn't need that.
    pub embed_model: Option<String>,
    /// `LIBRARIAN_EMBED_URL`, same fallback shape as `embed_model`.
    pub embed_url: Option<String>,
    /// `LIBRARIAN_EMBED_API_KEY`, same fallback shape as `embed_model`.
    pub embed_api_key: Option<String>,
    /// `LIBRARIAN_EMBED_CONCURRENCY` — how many artifact embeds a reindex keeps in flight.
    /// `None` (unset, blank, not a whole number, or `0`) means 1: the sequential loop. There is
    /// deliberately no `CODESCOUT_EMBEDDING_*` fallback and no default derived from the URL: how a
    /// server scales with parallel requests depends on its hardware, which the client cannot
    /// see, so only the operator can say. See [`embedding::EmbeddingService::with_concurrency`].
    pub embed_concurrency: Option<usize>,
    /// `LIBRARIAN_CWD` — overrides the process cwd for current-project resolution.
    pub cwd: Option<std::path::PathBuf>,
    /// Ask [`workspace::load_or_init`] to create the default `workspace.toml` when it is
    /// absent. True only from [`LibrarianEnv::from_env`]; `Default` leaves it false so a
    /// test that builds a `LibrarianEnv` without a `workspace` path never writes into the
    /// real config directory. It has no effect when `workspace` names an explicit path.
    pub init_default_workspace: bool,
}

/// `explicit` (the `LIBRARIAN_EMBED_*` value) wins if set; otherwise falls back to
/// `fallback` (the already-resolved `CODESCOUT_EMBEDDING_*` value for the same
/// setting). Pure over both arguments — no env access — so the precedence is an
/// ordinary unit test, the same discipline `EmbedEnv`/`merge_embed_config` use for
/// the sibling resolution in `src/retrieval/config.rs`.
///
/// Blank-is-absent on both sides: an exported-but-empty `LIBRARIAN_EMBED_MODEL=`
/// must not shadow a real fallback, matching `non_empty`'s policy for every other
/// embed field in this consolidation.
fn librarian_embed_field(explicit: Option<String>, fallback: Option<String>) -> Option<String> {
    let non_blank = |v: Option<String>| v.filter(|s| !s.trim().is_empty());
    non_blank(explicit).or_else(|| non_blank(fallback))
}
/// Parse `LIBRARIAN_EMBED_CONCURRENCY`. A whole number of at least 1 is the value; anything
/// else — unset, blank, `abc`, `-2`, `3.5`, `0` — is `None`, which the caller reads as 1.
///
/// `0` is `None` rather than an error because "zero requests at a time" has no meaning, and a
/// reindex that never starts would be the only reading of it. A value that is set but rejected
/// is reported by the caller (see [`LibrarianEnv::from_env`]), not here, so this stays pure.
fn parse_embed_concurrency(raw: Option<&str>) -> Option<usize> {
    raw.and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|n| *n >= 1)
}

/// Where the machine keeps its librarian files.
///
/// The catalog is whatever `LIBRARIAN_DB` names, or `catalog.db` in the data directory. The
/// vector cache is named by the machine, never by a catalog that a caller opens: it is
/// `vector-cache.db` in the directory of `LIBRARIAN_DB` when that has a parent, else in the
/// data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachinePaths {
    /// The catalog file.
    pub catalog: std::path::PathBuf,
    /// The vector cache file.
    pub vector_cache: std::path::PathBuf,
}

/// The pure form of [`LibrarianEnv::machine_paths`]: `db` is `LIBRARIAN_DB`, `data_dir` is the
/// platform data-local directory. `/tmp` stands in when the platform names none.
pub(crate) fn machine_paths(
    db: Option<&std::path::Path>,
    data_dir: Option<std::path::PathBuf>,
) -> MachinePaths {
    use std::path::{Path, PathBuf};

    // An empty parent (`catalog.db`) stays empty: the cache is then a bare file name.
    let dir = match db.and_then(Path::parent) {
        Some(parent) => parent.to_path_buf(),
        None => data_dir
            .unwrap_or_else(|| PathBuf::from("/tmp"))
            .join("librarian"),
    };
    MachinePaths {
        catalog: match db {
            Some(db) => db.to_path_buf(),
            None => dir.join("catalog.db"),
        },
        vector_cache: dir.join(vector_cache::VECTOR_CACHE_FILE),
    }
}

impl LibrarianEnv {
    /// Read the real process environment. The production entry point.
    ///
    /// The `CODESCOUT_EMBEDDING_*` reads go through [`crate::config::embedding_env::read`],
    /// the same warning-emitting function `RetrievalConfig` uses — so a deprecated alias
    /// reached only through this fallback still warns once, not silently.
    pub fn from_env() -> Self {
        use crate::config::embedding_env as envs;
        use std::path::PathBuf;
        Self {
            workspace: std::env::var_os("LIBRARIAN_WORKSPACE").map(PathBuf::from),
            db: std::env::var_os("LIBRARIAN_DB").map(PathBuf::from),
            embed_model: librarian_embed_field(
                std::env::var("LIBRARIAN_EMBED_MODEL").ok(),
                envs::read(&envs::MODEL),
            ),
            embed_url: librarian_embed_field(
                std::env::var("LIBRARIAN_EMBED_URL").ok(),
                envs::read(&envs::URL),
            ),
            embed_api_key: librarian_embed_field(
                std::env::var("LIBRARIAN_EMBED_API_KEY").ok(),
                envs::read(&envs::API_KEY),
            ),
            embed_concurrency: {
                let raw = std::env::var("LIBRARIAN_EMBED_CONCURRENCY").ok();
                let parsed = parse_embed_concurrency(raw.as_deref());
                // A value that was set and then ignored must not pass silently: the operator
                // asked for parallel embedding and would otherwise get 1 with no word of it.
                if let (None, Some(value)) = (parsed, raw.as_deref().map(str::trim)) {
                    if !value.is_empty() {
                        tracing::warn!(
                            value,
                            "LIBRARIAN_EMBED_CONCURRENCY must be a whole number of at least 1; using 1"
                        );
                    }
                }
                parsed
            },
            cwd: std::env::var_os("LIBRARIAN_CWD").map(PathBuf::from),
            init_default_workspace: true,
        }
    }
    /// The machine's catalog and vector cache paths for this environment.
    pub fn machine_paths(&self) -> MachinePaths {
        machine_paths(self.db.as_deref(), dirs::data_local_dir())
    }
}

#[cfg(test)]
mod librarian_env_tests {
    use super::{
        librarian_embed_field, machine_paths, parse_embed_concurrency,
        should_init_default_workspace, LibrarianEnv,
    };
    use std::path::{Path, PathBuf};

    #[test]
    fn explicit_wins_when_both_are_set() {
        assert_eq!(
            librarian_embed_field(Some("CodeRankEmbed".into()), Some("AllMiniLML6V2Q".into())),
            Some("CodeRankEmbed".into())
        );
    }

    #[test]
    fn fallback_is_used_when_explicit_is_absent() {
        assert_eq!(
            librarian_embed_field(None, Some("AllMiniLML6V2Q".into())),
            Some("AllMiniLML6V2Q".into())
        );
    }

    #[test]
    fn both_absent_stays_absent() {
        // This is the "absent disables the embedding service entirely" case the
        // struct's doc comment names — must not be silently defaulted to
        // something, or every project would get librarian embedding whether it
        // configured anything or not.
        assert_eq!(librarian_embed_field(None, None), None);
    }
    #[test]
    fn a_whole_number_of_at_least_one_is_the_concurrency() {
        assert_eq!(parse_embed_concurrency(Some("1")), Some(1));
        assert_eq!(parse_embed_concurrency(Some("8")), Some(8));
        assert_eq!(parse_embed_concurrency(Some(" 4 ")), Some(4));
    }

    #[test]
    fn anything_else_is_no_setting_and_so_one() {
        // Each of these must come back `None`, which `build_tool_context` reads as 1. Zero is the
        // case that matters most: taken literally it would never start a request.
        for raw in [
            None,
            Some(""),
            Some("   "),
            Some("0"),
            Some("-2"),
            Some("3.5"),
            Some("eight"),
            Some("8 requests"),
        ] {
            assert_eq!(parse_embed_concurrency(raw), None, "{raw:?}");
        }
    }

    #[test]
    fn the_default_env_has_no_concurrency_setting() {
        // `Default` is what every test literal `..Default::default()` and a run with the variable
        // unset both land on: it must mean "one at a time", never a parallel run by accident.
        assert_eq!(LibrarianEnv::default().embed_concurrency, None);
    }

    #[test]
    fn a_blank_explicit_does_not_shadow_a_real_fallback() {
        // An exported-but-empty LIBRARIAN_EMBED_MODEL= must not win over a
        // configured CODESCOUT_EMBEDDING_MODEL — the same class of silent-loss
        // defect `non_empty` guards against for the sibling fields.
        assert_eq!(
            librarian_embed_field(Some("".into()), Some("AllMiniLML6V2Q".into())),
            Some("AllMiniLML6V2Q".into())
        );
    }

    #[test]
    fn a_blank_fallback_does_not_win_over_nothing() {
        assert_eq!(librarian_embed_field(None, Some("  ".into())), None);
    }
    #[test]
    fn init_is_requested_only_for_the_default_path() {
        let asked = LibrarianEnv {
            init_default_workspace: true,
            ..Default::default()
        };
        assert!(should_init_default_workspace(&asked));

        let explicit_path = LibrarianEnv {
            workspace: Some("/somewhere/else.toml".into()),
            init_default_workspace: true,
            ..Default::default()
        };
        assert!(
            !should_init_default_workspace(&explicit_path),
            "a path the user named is theirs: a missing file stays an error"
        );

        assert!(
            !should_init_default_workspace(&LibrarianEnv::default()),
            "tests build LibrarianEnv::default() and must never write the real config dir"
        );
    }

    #[test]
    fn from_env_requests_the_default_file() {
        // Reads the process environment, sets nothing.
        assert!(LibrarianEnv::from_env().init_default_workspace);
        assert!(!LibrarianEnv::default().init_default_workspace);
    }
    // mutation: take the cache from the data dir even when `db` has a parent; drop the `/tmp` fallback;
    // make the catalog always `<dir>/catalog.db`.
    #[test]
    fn the_vector_cache_lives_in_the_machine_directory_whatever_catalog_path_is_named() {
        let p = machine_paths(
            Some(Path::new("/m/lib/catalog.db")),
            Some(PathBuf::from("/d")),
        );
        assert_eq!(
            (p.catalog, p.vector_cache),
            (
                PathBuf::from("/m/lib/catalog.db"),
                PathBuf::from("/m/lib/vector-cache.db")
            )
        );
        let p = machine_paths(None, Some(PathBuf::from("/d")));
        assert_eq!(
            (p.catalog, p.vector_cache),
            (
                PathBuf::from("/d/librarian/catalog.db"),
                PathBuf::from("/d/librarian/vector-cache.db")
            )
        );
        // A `LIBRARIAN_DB` with another file name is the catalog as given, never
        // `<dir>/catalog.db`: the export reads this path.
        let p = machine_paths(
            Some(Path::new("/m/lib/other.db")),
            Some(PathBuf::from("/d")),
        );
        assert_eq!(
            (p.catalog, p.vector_cache),
            (
                PathBuf::from("/m/lib/other.db"),
                PathBuf::from("/m/lib/vector-cache.db")
            )
        );
        assert_eq!(
            machine_paths(None, None).vector_cache,
            PathBuf::from("/tmp/librarian/vector-cache.db")
        );
        assert_eq!(
            machine_paths(Some(Path::new("catalog.db")), None).vector_cache,
            PathBuf::from("vector-cache.db")
        );
        // No parent at all: the data directory, never a path made from the catalog.
        assert_eq!(
            machine_paths(Some(Path::new("/")), Some(PathBuf::from("/d"))).vector_cache,
            PathBuf::from("/d/librarian/vector-cache.db")
        );
    }
}

/// Whether this run may create the default workspace file: only when the caller asked
/// (`init_default_workspace`) AND the path is the default one. A path named through
/// `LIBRARIAN_WORKSPACE` is the user's, so a missing file there stays an error.
fn should_init_default_workspace(env: &LibrarianEnv) -> bool {
    env.init_default_workspace && env.workspace.is_none()
}

/// Resolve and load the global workspace config for `env`. `default_path` supplies the
/// path used when `env.workspace` names none; it is a parameter so a test can aim the
/// default at a tempdir without touching the process environment.
fn load_workspace_config(
    env: &LibrarianEnv,
    default_path: impl FnOnce() -> Result<std::path::PathBuf>,
) -> Result<workspace::WorkspaceConfig> {
    use anyhow::Context as _;

    let cfg_path = match env.workspace.clone() {
        Some(p) => p,
        None => default_path()?,
    };
    workspace::load_or_init(&cfg_path, should_init_default_workspace(env)).with_context(|| {
        // The remedy depends on the cause: creating a file only helps when none exists.
        let remedy = if cfg_path.exists() {
            "That file exists but could not be loaded: fix its content or permissions, \
             or set LIBRARIAN_WORKSPACE to another path."
        } else {
            "Set LIBRARIAN_WORKSPACE to another path, or create an empty file there."
        };
        format!(
            "Load workspace config from {} (the global librarian file, not \
             .codescout/workspace.toml). {remedy}",
            cfg_path.display()
        )
    })
}

pub async fn build_tool_context(
    lsp: std::sync::Arc<dyn crate::lsp::LspProvider>,
) -> Result<tools::ToolContext> {
    build_tool_context_with(lsp, &LibrarianEnv::from_env()).await
}

pub async fn build_tool_context_with(
    lsp: std::sync::Arc<dyn crate::lsp::LspProvider>,
    env: &LibrarianEnv,
) -> Result<tools::ToolContext> {
    let ws = load_workspace_config(env, workspace::default_config_path)?;
    let paths = env.machine_paths();
    let cache = std::sync::Arc::new(vector_cache::VectorCache::open(&paths.vector_cache));
    let ws_arc = std::sync::Arc::new(ws);

    // Optionally initialise the embedding service. Requires an embed model.
    // When absent (CI, tests, first-run) we skip embedding silently.
    let embedding = if let Some(model) = env.embed_model.as_deref() {
        match codescout_embed::create_embedder_with_config(
            model,
            env.embed_url.as_deref(),
            env.embed_api_key.clone(),
        )
        .await
        {
            // Budget derived from the configured model, never a literal: the backend
            // REJECTS oversized input rather than truncating it, and the rejection is
            // absorbing — the artifact lands vectorless with no error downstream.
            Ok(e) => Some(std::sync::Arc::new(
                embedding::EmbeddingService::with_budget(
                    std::sync::Arc::from(e),
                    codescout_embed::chunk_size_for_model(model),
                )
                .with_concurrency(env.embed_concurrency.unwrap_or(1))
                .with_vector_cache(model, cache),
            )),
            Err(err) => {
                tracing::warn!("embedding service unavailable: {err:#}");
                None
            }
        }
    } else {
        None
    };

    let current_project = current_project::current_project_for(
        env.cwd.clone(),
        std::env::current_dir().ok(),
        &ws_arc,
    );
    // The umbrellas of the project's own `.codescout/workspace.toml` come before the global ones,
    // as in a server call (`LibrarianAdapter::derive_ctx`): the project's umbrella name and its
    // members come from one list. Membership is resolved against the main root of a linked
    // worktree, as `current_project::resolve` does.
    let (current_project, workspace) = match current_project {
        Some(cp) => {
            let workspace =
                current_project::workspace_with_project_umbrellas(&cp.abs_path, &ws_arc);
            let umbrella = current_project::lookup_umbrella(
                cp.main_root.as_deref().unwrap_or(&cp.abs_path),
                &workspace,
            );
            (
                Some(std::sync::Arc::new(current_project::CurrentProject {
                    umbrella,
                    ..cp
                })),
                workspace,
            )
        }
        None => (None, std::sync::Arc::clone(&ws_arc)),
    };
    if let Some(cp) = current_project.as_deref() {
        tracing::debug!(
            "current project resolved: abs_path={} git_root={} umbrella={:?}",
            cp.abs_path.display(),
            cp.git_root.display(),
            cp.umbrella,
        );
    } else {
        tracing::debug!("current project unresolved — defaulting to workspace-wide scope");
    }

    // Layered rules: project overrides > workspace > built-in defaults.
    // First-match-wins, so order matters.
    let mut rules: Vec<classify::CompiledRule> = Vec::new();
    if let Some(cp) = current_project.as_deref() {
        let project_rules = classify::load_project_rules(&cp.abs_path)?;
        if !project_rules.is_empty() {
            tracing::info!(
                "loaded {} project-local classifier rule(s) from {}",
                project_rules.len(),
                cp.abs_path.join(classify::PROJECT_RULES_REL).display()
            );
        }
        rules.extend(project_rules);
    }
    rules.extend(classify::compile_rules(&ws_arc.rules)?);
    rules.extend(classify::default_rules()?);

    Ok(tools::ToolContext {
        // Nothing opens it here: `doctor fix=export_augmentations` reads it per call.
        old_catalog_path: paths.catalog,
        workspace,
        rules: std::sync::Arc::new(rules),
        embedding,
        // Always `Some`. Nothing is opened or connected here: each checkout's backend is
        // resolved, and its store reached, at `for_checkout`.
        derived_vectors: Some(
            std::sync::Arc::new(derived_vectors::ProductionDerivedVectors)
                as std::sync::Arc<dyn derived_vectors::DerivedVectorsFactory>,
        ),
        current_project,
        lsp,
        // The long-lived context holds none: a progress reporter is PER-CALL state,
        // built from that request's `_meta.progressToken`. `derive_ctx` supplies it
        // per call from the core context, so a reporter cached here would belong to
        // whichever request happened to construct this one.
        progress: None,
        // The boot context answers no call; `derive_ctx` sets each call's from its project.
        tool_timeout_secs: crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
        // Likewise: `derive_ctx` sets each MCP call's, and the CLI sets its own from the project
        // (`cli::open_ctx_with`).
        write_lock_timeout_secs: crate::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
    })
}

#[cfg(test)]
pub(crate) fn import_codescout(
    registry_path: &std::path::Path,
    ws_path: &std::path::Path,
) -> Result<()> {
    use anyhow::Context as _;
    use std::path::PathBuf;

    // --- parse registry ---
    #[derive(serde::Deserialize)]
    struct CodescoutProject {
        name: String,
        path: PathBuf,
    }
    #[derive(serde::Deserialize)]
    struct CodescoutRegistry {
        #[serde(default)]
        projects: Vec<CodescoutProject>,
    }

    let raw = std::fs::read_to_string(registry_path)
        .with_context(|| format!("reading codescout registry at {}", registry_path.display()))?;
    let reg: CodescoutRegistry = toml::from_str(&raw).context("parsing codescout registry TOML")?;

    if ws_path.exists() {
        anyhow::bail!(
            "workspace.toml already exists at {}. Merge manually.",
            ws_path.display()
        );
    }

    // --- build roots ---
    let roots: Vec<workspace::Root> = reg
        .projects
        .into_iter()
        .map(|p| workspace::Root {
            name: p.name,
            path: p.path,
        })
        .collect();
    let n = roots.len();

    // --- default classification rules (8) ---
    let rules = vec![
        classify::Rule {
            glob: "**/docs/superpowers/specs/*.md".into(),
            kind: "spec".into(),
            status: Some("active".into()),
            time_scope: None,
            tags: vec![],
        },
        classify::Rule {
            glob: "**/docs/superpowers/plans/*.md".into(),
            kind: "plan".into(),
            status: None,
            time_scope: None,
            tags: vec![],
        },
        classify::Rule {
            glob: "**/docs/research/*.md".into(),
            kind: "memory".into(),
            status: None,
            time_scope: Some("dated_snapshot".into()),
            tags: vec![],
        },
        classify::Rule {
            glob: "**/docs/audits/*.md".into(),
            kind: "audit".into(),
            status: None,
            time_scope: None,
            tags: vec![],
        },
        classify::Rule {
            glob: "**/docs/handoffs/*.md".into(),
            kind: "handoff".into(),
            status: None,
            time_scope: None,
            tags: vec![],
        },
        classify::Rule {
            glob: "**/docs/runbooks/*.md".into(),
            kind: "runbook".into(),
            status: None,
            time_scope: None,
            tags: vec![],
        },
        classify::Rule {
            glob: "**/ROADMAP.md".into(),
            kind: "roadmap".into(),
            status: None,
            time_scope: None,
            tags: vec![],
        },
        classify::Rule {
            glob: "**/docs/manual/**/*.md".into(),
            kind: "doc".into(),
            status: None,
            time_scope: None,
            tags: vec![],
        },
    ];

    // --- serialise and write ---
    let cfg = workspace::WorkspaceConfig {
        roots,
        ignore: vec![],
        rules,
        umbrellas: vec![],
    };
    let toml_str = toml::to_string_pretty(&cfg).context("serialising workspace.toml")?;

    if let Some(parent) = ws_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating dir {}", parent.display()))?;
    }
    std::fs::write(ws_path, &toml_str).with_context(|| format!("writing {}", ws_path.display()))?;

    println!("imported {} roots and 9 rules to {}", n, ws_path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // No `#[serial]`: these tests take their workspace/db/registry paths as ARGUMENTS
    // now, so they are isolated by construction. They used to serialize only because
    // they mutated process env, which is UB in a parallel test binary. See
    // docs/issues/archive/2026-07-13-test-env-access-ub-nonserial-writers-race-build-tool-context.md

    #[test]
    fn imports_codescout_projects() {
        let tmp = tempfile::TempDir::new().unwrap();
        let registry = tmp.path().join("projects.toml");
        std::fs::write(
            &registry,
            r#"
[[projects]]
name = "proj-a"
path = "/tmp/proj-a"

[[projects]]
name = "proj-b"
path = "/tmp/proj-b"
"#,
        )
        .unwrap();
        let ws_path = tmp.path().join("workspace.toml");
        import_codescout(&registry, &ws_path).unwrap();
        let cfg = workspace::load(&ws_path).unwrap();
        assert_eq!(cfg.roots.len(), 2);
        assert_eq!(cfg.rules.len(), 8);
        // Second call must refuse (file already exists).
        assert!(import_codescout(&registry, &ws_path).is_err());
    }

    #[tokio::test]
    async fn a_missing_explicit_workspace_is_an_error_that_names_a_real_remedy() {
        let tmp = tempfile::TempDir::new().unwrap();
        let missing = tmp.path().join("missing.toml");
        let env = LibrarianEnv {
            workspace: Some(missing.clone()),
            db: Some(tmp.path().join("catalog.db")),
            init_default_workspace: true,
            ..Default::default()
        };

        let err = build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
            .await
            .err()
            .expect("a missing explicit workspace file must fail");
        let msg = format!("{err:#}");

        assert!(msg.contains(&missing.display().to_string()), "{msg}");
        assert!(
            msg.contains("LIBRARIAN_WORKSPACE") && msg.contains("create an empty file"),
            "the remedy for a missing file must be named: {msg}"
        );
        assert!(
            !msg.contains("import-codescout"),
            "the hint named a command that no longer exists: {msg}"
        );
        assert!(!missing.exists(), "an explicit path is never created");
    }

    /// A server start opens no catalog (E8-4 Ruling C): building the context on a machine whose
    /// catalog path holds no file leaves none there, and none of the files SQLite puts beside one.
    #[tokio::test]
    async fn a_server_start_creates_no_catalog_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let workspace = tmp.path().join("workspace.toml");
        std::fs::write(&workspace, "").unwrap();
        let catalog = tmp.path().join("machine").join("catalog.db");
        let env = LibrarianEnv {
            workspace: Some(workspace),
            db: Some(catalog.clone()),
            cwd: Some(tmp.path().to_path_buf()),
            ..Default::default()
        };
        assert_eq!(env.machine_paths().catalog, catalog);

        let ctx = build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
            .await
            .expect("an empty workspace file is a valid workspace");

        assert_eq!(
            ctx.old_catalog_path, catalog,
            "the export still knows where to look"
        );
        for path in [
            catalog.clone(),
            catalog.with_extension("db-wal"),
            catalog.with_extension("db-shm"),
        ] {
            assert!(!path.exists(), "a server start created {}", path.display());
        }
    }

    /// A server start in a machine whose catalog path already holds an old catalog leaves it
    /// byte-identical and puts no SQLite side file beside it while the context lives (E8-4
    /// review M3). The file is a real SQLite database in WAL mode, closed cleanly: a startup that
    /// opened it and kept the connection would leave `-wal`/`-shm` beside it, and one that wrote
    /// to it (a migration) would change its bytes.
    #[tokio::test]
    async fn a_server_start_leaves_an_existing_catalog_file_untouched() {
        let tmp = tempfile::TempDir::new().unwrap();
        let workspace = tmp.path().join("workspace.toml");
        std::fs::write(&workspace, "").unwrap();
        let catalog = tmp.path().join("machine").join("catalog.db");
        std::fs::create_dir_all(catalog.parent().unwrap()).unwrap();
        {
            let conn = rusqlite::Connection::open(&catalog).unwrap();
            let mode: String = conn
                .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
                .unwrap();
            assert_eq!(mode, "wal", "precondition: the catalog is in WAL mode");
            conn.execute_batch(
                "CREATE TABLE artifact (id TEXT PRIMARY KEY, abs_path TEXT);
                 INSERT INTO artifact VALUES ('0123456789abcdef', '/r/docs/a.md');",
            )
            .unwrap();
        }
        let side = |suffix: &str| catalog.with_file_name(format!("catalog.db-{suffix}"));
        assert!(
            !side("wal").exists() && !side("shm").exists(),
            "precondition: a clean close leaves no side file"
        );
        let bytes = std::fs::read(&catalog).unwrap();
        let env = LibrarianEnv {
            workspace: Some(workspace),
            db: Some(catalog.clone()),
            cwd: Some(tmp.path().to_path_buf()),
            ..Default::default()
        };

        let ctx = build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
            .await
            .expect("an empty workspace file is a valid workspace");

        assert_eq!(ctx.old_catalog_path, catalog);
        assert_eq!(
            std::fs::read(&catalog).unwrap(),
            bytes,
            "a server start changed the catalog file"
        );
        for suffix in ["wal", "shm", "journal"] {
            assert!(
                !side(suffix).exists(),
                "a server start created {}",
                side(suffix).display()
            );
        }
        drop(ctx);
    }
    // mutation: open `paths.catalog` in `build_tool_context_with` and keep the connection (as the
    // context's old `Catalog` did) -> `catalog.db-shm` exists while the context lives.

    #[test]
    fn a_malformed_workspace_file_is_not_told_to_be_created() {
        // The file exists, so "create an empty file there" would be wrong advice: the
        // remedy is to fix it, or to point LIBRARIAN_WORKSPACE somewhere else.
        let tmp = tempfile::TempDir::new().unwrap();
        let bad = tmp.path().join("workspace.toml");
        std::fs::write(&bad, "this is [[ not toml").unwrap();
        let env = LibrarianEnv {
            workspace: Some(bad.clone()),
            init_default_workspace: true,
            ..Default::default()
        };

        let err = load_workspace_config(&env, || unreachable!("an explicit path needs no default"))
            .expect_err("a malformed file must fail");
        let msg = format!("{err:#}");

        assert!(msg.contains(&bad.display().to_string()), "{msg}");
        assert!(msg.contains("LIBRARIAN_WORKSPACE"), "{msg}");
        assert!(
            !msg.contains("create an empty file"),
            "an existing file must not be told to be created: {msg}"
        );
        assert_eq!(
            std::fs::read_to_string(&bad).unwrap(),
            "this is [[ not toml",
            "the user's file is left untouched"
        );
    }
    /// The wiring from `LibrarianEnv::embed_concurrency` to the service a reindex runs on.
    /// `RemoteEmbedder::from_url` does not connect, so an unreachable URL still builds a service.
    #[cfg(feature = "remote-embed")]
    async fn embedding_concurrency_built_from(embed_concurrency: Option<usize>) -> usize {
        let tmp = tempfile::TempDir::new().unwrap();
        let workspace = tmp.path().join("workspace.toml");
        std::fs::write(&workspace, "").unwrap();
        let env = LibrarianEnv {
            workspace: Some(workspace),
            db: Some(tmp.path().join("catalog.db")),
            embed_model: Some("any-model".into()),
            embed_url: Some("http://127.0.0.1:1/v1".into()),
            embed_concurrency,
            ..Default::default()
        };
        let ctx = build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
            .await
            .expect("an empty workspace file is a valid workspace");
        ctx.embedding
            .expect("a model and a URL build an embedding service")
            .concurrency()
    }

    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn the_concurrency_setting_reaches_the_service_a_reindex_runs_on() {
        // Load-bearing: 5 is neither the default nor a value any other field could produce, so
        // a wiring that dropped the setting (or hard-coded the default) cannot pass.
        assert_eq!(embedding_concurrency_built_from(Some(5)).await, 5);
    }

    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn no_concurrency_setting_builds_a_sequential_service() {
        assert_eq!(embedding_concurrency_built_from(None).await, 1);
    }

    /// `RemoteEmbedder::dimensions()` is 0 until its first embed, and the cache file is created
    /// at the first call that needs it, so a fresh service has neither a width nor a file.
    #[cfg(feature = "remote-embed")]
    #[tokio::test]
    async fn the_service_a_reindex_runs_on_carries_a_vector_cache_in_the_machine_directory() {
        let tmp = tempfile::TempDir::new().unwrap();
        let workspace = tmp.path().join("workspace.toml");
        std::fs::write(&workspace, "").unwrap();
        let env = LibrarianEnv {
            workspace: Some(workspace),
            db: Some(tmp.path().join("catalog.db")),
            embed_model: Some("any-model".into()),
            embed_url: Some("http://127.0.0.1:1/v1".into()),
            ..Default::default()
        };
        let ctx = build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
            .await
            .expect("an empty workspace file is a valid workspace");
        let svc = ctx
            .embedding
            .expect("a model and a URL build an embedding service");

        assert_eq!(svc.cache_status(), vector_cache::CacheStatus::On);
        assert_eq!(
            svc.vector_cache().expect("a cache is attached").path(),
            Some(tmp.path().join("vector-cache.db").as_path())
        );
        assert_eq!(
            svc.model_key().expect("a cache brings a key"),
            &vector_cache::ModelKey::new(
                "any-model",
                codescout_embed::chunk_size_for_model("any-model")
            ),
            "the key is the configured model and the budget the service segments at"
        );
        assert_eq!(
            svc.embedder.dimensions(),
            0,
            "a remote embedder learns its width at its first embed"
        );
        assert!(
            !tmp.path().join("vector-cache.db").exists(),
            "the file is created at the first call that needs it"
        );
    }

    #[test]
    fn the_default_path_is_created_only_when_the_env_asks() {
        let tmp = tempfile::TempDir::new().unwrap();

        let asked_path = tmp.path().join("asked/librarian/workspace.toml");
        let asked = LibrarianEnv {
            init_default_workspace: true,
            ..Default::default()
        };
        load_workspace_config(&asked, || Ok(asked_path.clone())).unwrap();
        assert!(
            asked_path.exists(),
            "the env asked: the default file is created"
        );

        let quiet_path = tmp.path().join("quiet/workspace.toml");
        let quiet = LibrarianEnv::default();
        assert!(load_workspace_config(&quiet, || Ok(quiet_path.clone())).is_err());
        assert!(
            !quiet_path.exists(),
            "LibrarianEnv::default() must never write a file"
        );
    }
}
