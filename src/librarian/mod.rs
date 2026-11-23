//! librarian — workspace artifact registry embedded in codescout.

pub mod adapter;
pub(crate) mod advertised;
pub use adapter::{
    adapters_for, install_augmentation_guard_oracle, install_catalog_frontmatter_sync,
    try_build_runtime_with,
};

pub mod classify;
pub mod cutover;
pub mod filter;
pub mod requirements;

pub mod catalog;

pub mod frontmatter;
pub mod ids;
pub mod statements;
pub mod util;

pub mod augmentation_sidecar;

pub mod artifact_store;
pub mod derived;
pub mod derived_vectors;
#[cfg(feature = "server-stack")]
pub mod derived_vectors_qdrant;
pub mod embed_text;
pub mod embedding;
// The entry-id allocation rule both arms of `append_entry` share, and the derived arm's allocation
// from the ledger's file alone (E6b-R9).
pub(crate) mod entry_alloc;
pub mod entry_token;
pub mod freshness;
pub mod identity;
pub mod indexer;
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

pub mod tools;
pub mod tracker_migration;

use anyhow::Result;

/// [`derived_writes_off_from`] over the process environment: whether this process's environment
/// sets the rollback switch of the derived write arm (`CODESCOUT_DERIVED_WRITES=0`, E6a-R1). The
/// command line is one call per process, and [`LibrarianEnv::from_env`] reads the same variable
/// into the context that call builds, so this answers what the context's
/// [`tools::ToolContext::derived_writes_off`] will say. For a decision that is taken before the
/// context is opened (a box write in a linked worktree, which must not open one to be refused).
pub(crate) fn derived_writes_off_in_env() -> bool {
    derived_writes_off_from(|name| std::env::var(name).ok())
}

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
    /// `CODESCOUT_DERIVED_WRITES=0` — the rollback switch of the derived write arm (E6a-R1):
    /// `true` makes every write of the built context take the old arm. `false` (also `Default`)
    /// leaves the derived arm to the opt-in check. See [`tools::derived_writes_switch_is_off`].
    pub derived_writes_off: bool,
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

/// The variable that closes the derived write arm when it is `0` (E6a-R1).
const DERIVED_WRITES_ENV: &str = "CODESCOUT_DERIVED_WRITES";

/// [`LibrarianEnv::derived_writes_off`] from an environment `lookup`: the variable
/// [`DERIVED_WRITES_ENV`] through [`tools::derived_writes_switch_is_off`]. [`LibrarianEnv::from_env`]
/// passes the process environment; a test passes a map, so none mutates the process environment.
fn derived_writes_off_from(lookup: impl Fn(&str) -> Option<String>) -> bool {
    tools::derived_writes_switch_is_off(lookup(DERIVED_WRITES_ENV).as_deref())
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
            derived_writes_off: derived_writes_off_from(|name| std::env::var(name).ok()),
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
    fn the_vector_cache_lives_in_the_machine_directory_whatever_catalog_is_opened() {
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
        // `<dir>/catalog.db`: the live server opens this path.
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
    let db_path = paths.catalog;
    let ws_arc = std::sync::Arc::new(ws);
    let catalog = catalog::Catalog::open_with_workspace(&db_path, &ws_arc)?;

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
    )
    .map(std::sync::Arc::new);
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

    let catalog = std::sync::Arc::new(parking_lot::Mutex::new(catalog));

    // Artifact vector backend: Qdrant (default) or the sqlite-vec escape hatch.
    // Resolved per the layered config; Qdrant unreachable → degrade to None
    // (artifact semantic search unavailable) rather than crash the librarian.
    let project_path = current_project
        .as_deref()
        .map(|cp| cp.abs_path.to_string_lossy().into_owned());
    let artifact_store: Option<std::sync::Arc<dyn artifact_store::ArtifactVectorStore>> =
        match artifact_store::ArtifactBackend::resolve(project_path.as_deref()) {
            artifact_store::ArtifactBackend::SqliteVec => Some(std::sync::Arc::new(
                artifact_store::SqliteVecArtifactStore::new(std::sync::Arc::clone(&catalog)),
            )),
            #[cfg(feature = "server-stack")]
            artifact_store::ArtifactBackend::Qdrant => {
                let connected = async {
                    let config = crate::retrieval::config::RetrievalConfig::from_env()?;
                    let qdrant =
                        crate::retrieval::qdrant::QdrantWrap::connect(&config.qdrant_url).await?;
                    // ONE COLLECTION PER PROJECT, `artifact_chunks_<base>_<hash>`.
                    // The old shared `artifacts` collection is ARTIFACT-grain
                    // and this reader is chunk-grain, so none of its points
                    // resolve here; it is superseded rather than migrated.
                    // Per-project rather than one collection scoped by a
                    // `project_id` payload, because that scoping was already
                    // broken: the id was derived by looking a path up in the
                    // deprecated `[[roots]]` registry, which misses under the
                    // `[[project]]` model, so 4395 of 5388 live points carried
                    // an EMPTY project_id.
                    //
                    // The store is NOT given the active project. It was, as the
                    // fallback for that empty id — and the fallback then filed
                    // every non-active reindex target's vectors under the active
                    // project while reporting success. Both callers now derive the
                    // id from the project they are actually indexing or reading,
                    // and an empty one is refused at `collection_for`.
                    // docs/issues/2026-09-03-per-project-vector-collections-follow-the-server-cwd-not-the-workspace-param.md
                    //
                    // Cross-project scopes fan out; see QdrantArtifactStore::knn.
                    anyhow::Ok((
                        qdrant,
                        config.collection(artifact_store::ARTIFACT_COLLECTION_PREFIX),
                    ))
                }
                .await;
                match connected {
                    Ok((qdrant, prefix)) => Some(std::sync::Arc::new(
                        artifact_store::QdrantArtifactStore::new(qdrant, prefix),
                    )),
                    Err(err) => {
                        tracing::warn!(
                            "artifact vector backend (qdrant) unavailable: {err:#}; artifact \
                             semantic search disabled. Set `[librarian] vector_backend = \
                             \"sqlite-vec\"` (or CODESCOUT_ARTIFACT_BACKEND=sqlite-vec) for the \
                             offline backend."
                        );
                        None
                    }
                }
            }
            #[cfg(not(feature = "server-stack"))]
            artifact_store::ArtifactBackend::Qdrant => {
                tracing::warn!(
                    "artifact vector backend is `qdrant` but this build lacks the `server-stack` \
                     feature; artifact semantic search disabled. Use `[librarian] vector_backend \
                     = \"sqlite-vec\"` (or CODESCOUT_ARTIFACT_BACKEND=sqlite-vec)."
                );
                None
            }
        };

    let artifact_store_present = artifact_store.is_some();
    Ok(tools::ToolContext {
        catalog,
        workspace: ws_arc,
        rules: std::sync::Arc::new(rules),
        embedding,
        artifact_store,
        // `Some` exactly when `artifact_store` is. Nothing is opened or connected here: each
        // checkout's backend is resolved, and its store reached, at `for_checkout`.
        derived_vectors: artifact_store_present.then(|| {
            std::sync::Arc::new(derived_vectors::ProductionDerivedVectors)
                as std::sync::Arc<dyn derived_vectors::DerivedVectorsFactory>
        }),
        current_project,
        lsp,
        temp_guard: tools::temp_write_guard::TempGuardEnv::from_env(),
        // The long-lived context holds none: a progress reporter is PER-CALL state,
        // built from that request's `_meta.progressToken`. `derive_ctx` supplies it
        // per call from the core context, so a reporter cached here would belong to
        // whichever request happened to construct this one.
        progress: None,
        // Every MCP context reads a checkout's derived index where its repository has opted
        // in (E4a-R4, E4a-R17). No switch: the integration branch is not released before the
        // cutover window (E4a-R22).
        derived: tools::DerivedSource::Checkout,
        // The boot context answers no call; `derive_ctx` sets each call's from its project.
        tool_timeout_secs: crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
        // Likewise: `derive_ctx` sets each MCP call's, and the CLI sets its own from the project
        // (`cli::open_ctx_with`).
        write_lock_timeout_secs: crate::config::project::DEFAULT_WRITE_LOCK_TIMEOUT_SECS,
        // The rollback switch of the derived write arm, as `from_env` read it; `derive_ctx`
        // carries it into each call's context.
        derived_writes_off: env.derived_writes_off,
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
pub(crate) async fn reindex_cli(env: &LibrarianEnv, repo: Option<&str>) -> Result<()> {
    use std::path::PathBuf;

    let cfg_path = match env.workspace.clone() {
        Some(p) => p,
        None => workspace::default_config_path()?,
    };
    let ws = workspace::load(&cfg_path)?;
    let ignore = workspace::compile_ignore(&ws.ignore)?;
    let mut rules = classify::compile_rules(&ws.rules)?;
    rules.extend(classify::default_rules()?);
    let paths = env.machine_paths();
    let cache = std::sync::Arc::new(vector_cache::VectorCache::open(&paths.vector_cache));
    let db_path = paths.catalog;
    let cat = catalog::Catalog::open(&db_path)?;

    let embedding = if let Some(model) = env.embed_model.as_deref() {
        let url = env.embed_url.clone();
        let api_key = env.embed_api_key.clone();
        match codescout_embed::create_embedder_with_config(model, url.as_deref(), api_key).await {
            // Same model-derived budget as the primary construction site above.
            Ok(e) => Some(
                embedding::EmbeddingService::with_budget(
                    std::sync::Arc::from(e),
                    codescout_embed::chunk_size_for_model(model),
                )
                .with_concurrency(env.embed_concurrency.unwrap_or(1))
                .with_vector_cache(model, cache),
            ),
            Err(err) => {
                eprintln!("warn: embedding service unavailable: {err:#}");
                None
            }
        }
    } else {
        None
    };

    let roots: Vec<&workspace::Root> = match repo {
        Some(name) => ws.roots.iter().filter(|r| r.name == name).collect(),
        None => ws.roots.iter().collect(),
    };
    if roots.is_empty() {
        anyhow::bail!("no matching roots");
    }

    // There is deliberately NO force/wipe step here, and re-adding one is a
    // data-loss bug rather than a feature.
    //
    // A `DELETE FROM artifact WHERE abs_path LIKE '<root>/%'` before the re-walk
    // destroys more than artifact rows: `artifact_augmentation` is declared
    // `REFERENCES artifact(id) ON DELETE CASCADE` and `Catalog::open` sets
    // `PRAGMA foreign_keys = ON`, so the DELETE silently wipes every
    // augmentation under the root — prompt, params_schema, render_template,
    // entry_collection. The real MCP path removed exactly that block in
    // `d482ca8a` and records the reasoning at `tools/reindex.rs`; forced re-walk
    // now lives where it belongs, as `index_repo_sync`'s `force_rewalk` /
    // `force_embed`.
    //
    // This function carried a copy of the DELETE that was never correct: its
    // `LIKE` had no `%`, so it matched only an `abs_path` exactly equal to
    // `<root>/` and removed zero rows. Removed 2026-08-30. It is recorded here
    // because the shape reads as an obvious missing-`%` typo, and "fixing" the
    // typo is what restores the cascade.

    // Whole-workspace reindex: drop rows for repos no longer in workspace.toml.
    if repo.is_none() {
        let active: Vec<&std::path::Path> = ws.roots.iter().map(|r| r.path.as_path()).collect();
        // Scope == active (this workspace's own roots): the catalog is a single
        // machine-global DB, so the orphan sweep must never reach other
        // workspaces' rows (3ea49090). Per-file deletions are handled by the
        // indexer walk; de-registered-root cleanup is an explicit scoped prune
        // (7ca71bf7).
        let orphans = catalog::artifact::delete_orphan_repos(&cat, &active, &active)?;
        if orphans > 0 {
            eprintln!("dropped {orphans} orphan rows from inactive repos");
        }
    }

    // Artifact vector backend for the CLI reindex. sqlite-vec → None
    // (write_embeddings_v2 on the owned catalog); Qdrant → the store.
    let root_paths: Vec<PathBuf> = ws.roots.iter().map(|r| r.path.clone()).collect();
    let artifact_store: Option<std::sync::Arc<dyn artifact_store::ArtifactVectorStore>> =
        match artifact_store::ArtifactBackend::resolve(None) {
            artifact_store::ArtifactBackend::SqliteVec => None,
            #[cfg(feature = "server-stack")]
            artifact_store::ArtifactBackend::Qdrant => {
                let config = crate::retrieval::config::RetrievalConfig::from_env()?;
                let qdrant =
                    match crate::retrieval::qdrant::QdrantWrap::connect(&config.qdrant_url).await {
                        Ok(q) => q,
                        Err(e) => anyhow::bail!(
                            "connect to Qdrant for artifact reindex failed: {e:#} — set \
                         `[librarian] vector_backend = \"sqlite-vec\"` (or \
                         CODESCOUT_ARTIFACT_BACKEND=sqlite-vec) for the offline backend"
                        ),
                    };
                // See the note at the sibling call in `build_tool_context_with`
                // — the two must derive collection names the SAME way or the CLI
                // and the MCP server read different stores.
                //
                // This path walks EVERY root, so there is no single active project —
                // and the store no longer wants one. It used to be handed a
                // `fallback_root` here, guarded by a comment arguing the fallback was
                // "never reached" because this loop looks each `root.path` up in the
                // list it came from. That argument was sound HERE and false at the MCP
                // call site, which looks a foreign target up in the same list; the
                // asymmetry is what shipped the misfiling bug. The constructor now
                // takes no project at all, so the claim is carried by the signature
                // instead of by a comment that was only locally true.
                let prefix = config.collection(artifact_store::ARTIFACT_COLLECTION_PREFIX);
                Some(std::sync::Arc::new(
                    artifact_store::QdrantArtifactStore::new(qdrant, prefix),
                ))
            }
            #[cfg(not(feature = "server-stack"))]
            artifact_store::ArtifactBackend::Qdrant => anyhow::bail!(
                "artifact reindex requested the `qdrant` backend but this build lacks the \
                 `server-stack` feature; rebuild with `--features server-stack` or set \
                 `[librarian] vector_backend = \"sqlite-vec\"` \
                 (CODESCOUT_ARTIFACT_BACKEND=sqlite-vec)."
            ),
        };

    let mut total = indexer::IndexReport::default();
    for root in roots {
        let project_id = crate::librarian::tools::containing_root(&root_paths, &root.path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let r = indexer::index_repo(
            &cat,
            &rules,
            &root.path,
            &ignore,
            embedding.as_ref(),
            artifact_store.as_deref(),
            &project_id,
        )
        .await?;
        total.added += r.added;
        total.updated += r.updated;
        total.removed += r.removed;
        total.unchanged += r.unchanged;
        total.unknown_ids.extend(r.unknown_ids);
    }

    println!(
        "added: {} updated: {} removed: {} unchanged: {} unknown: {}",
        total.added,
        total.updated,
        total.removed,
        total.unchanged,
        total.unknown_ids.len()
    );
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
    async fn reindex_cli_indexes_repo() {
        let tmp = tempfile::TempDir::new().unwrap();
        let repo_root = tmp.path().join("repo_a");
        std::fs::create_dir_all(repo_root.join("docs/specs")).unwrap();
        std::fs::write(repo_root.join("docs/specs/a.md"), "# a\n").unwrap();

        let ws_path = tmp.path().join("workspace.toml");
        // Forward-slash form for the TOML literal — Windows backslashes in a
        // bare double-quoted TOML string trigger escape parsing (e.g. \U is an
        // 8-hex-digit Unicode escape sequence) and the load fails.
        let ws_content = format!(
            r#"
[[roots]]
name = "repo_a"
path = "{}"

[[rule]]
glob = "**/docs/specs/*.md"
kind = "spec"
"#,
            crate::util::fs::RepoPath::from(&repo_root)
        );
        std::fs::write(&ws_path, ws_content).unwrap();

        let db_path = tmp.path().join("catalog.db");
        let env = LibrarianEnv {
            workspace: Some(ws_path.clone()),
            db: Some(db_path.clone()),
            ..Default::default()
        };

        reindex_cli(&env, None).await.unwrap();
        // Second call is idempotent.
        reindex_cli(&env, None).await.unwrap();

        // Verify catalog contents: 1 artifact indexed.
        let cat = catalog::Catalog::open(&db_path).unwrap();
        let count: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1);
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

    /// `LibrarianEnv::derived_writes_off` reaches the context `build_tool_context_with` builds, and
    /// the default (no switch) leaves the derived write arm to the opt-in check. Both values are
    /// checked, so a constant in the builder fails one of them.
    #[tokio::test]
    async fn the_built_context_carries_the_derived_writes_switch_of_its_env() {
        for off in [true, false] {
            let tmp = tempfile::TempDir::new().unwrap();
            let workspace = tmp.path().join("workspace.toml");
            std::fs::write(&workspace, "").unwrap();
            let env = LibrarianEnv {
                workspace: Some(workspace),
                db: Some(tmp.path().join("catalog.db")),
                derived_writes_off: off,
                ..Default::default()
            };
            let ctx = build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
                .await
                .expect("an empty workspace file is a valid workspace");
            assert_eq!(ctx.derived_writes_off, off);
        }
    }

    /// The wiring of `LibrarianEnv::from_env` to the variable: its subject is the process
    /// environment, so each case runs in a child process whose environment carries (or lacks) the
    /// variable (`platform::test_child`, `docs/conventions/test-env-isolation.md`). No test mutates
    /// the shared process's environment.
    #[cfg(unix)]
    #[test]
    fn from_env_closes_the_derived_write_gate_for_a_variable_of_zero() {
        crate::platform::test_child::run(
            module_path!(),
            "from_env_closes_the_derived_write_gate_for_a_variable_of_zero",
            &[("CODESCOUT_DERIVED_WRITES", Some("0"))],
            || assert!(LibrarianEnv::from_env().derived_writes_off),
        );
    }

    #[cfg(unix)]
    #[test]
    fn from_env_leaves_the_derived_write_gate_open_without_the_variable() {
        crate::platform::test_child::run(
            module_path!(),
            "from_env_leaves_the_derived_write_gate_open_without_the_variable",
            &[("CODESCOUT_DERIVED_WRITES", None)],
            || assert!(!LibrarianEnv::from_env().derived_writes_off),
        );
    }

    /// The environment's `CODESCOUT_DERIVED_WRITES` closes the gate for `0` and for nothing else,
    /// and no other variable does. Over a lookup, never the process environment.
    #[test]
    fn the_derived_writes_switch_is_read_from_its_variable() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            }
        };
        assert!(derived_writes_off_from(env(&[(
            "CODESCOUT_DERIVED_WRITES",
            "0"
        )])));
        assert!(!derived_writes_off_from(env(&[(
            "CODESCOUT_DERIVED_WRITES",
            "1"
        )])));
        assert!(!derived_writes_off_from(env(&[])));
        assert!(
            !derived_writes_off_from(env(&[("CODESCOUT_DERIVED_WRITE", "0")])),
            "another variable does not close the gate"
        );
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

    /// `reindex_cli` must never delete artifact rows under the root before its
    /// re-walk.
    ///
    /// The artifact row itself would come back — `id = sha256(abs_path)`, so the
    /// walk re-inserts the same id — and that is precisely what makes the loss
    /// quiet. What does not come back is the **augmentation**:
    /// `artifact_augmentation` is `REFERENCES artifact(id) ON DELETE CASCADE`
    /// and `Catalog::open` sets `PRAGMA foreign_keys = ON`, so a wipe-then-rewalk
    /// destroys shape that lives nowhere but this machine-local, gitignored
    /// catalog.
    ///
    /// The mutation this exists to kill is re-adding
    /// `DELETE FROM artifact WHERE abs_path LIKE '<root>/%'`. Until 2026-08-30
    /// that statement sat in this function with no `%`, matching zero rows — one
    /// character from the data-loss path `d482ca8a` removed from the MCP side,
    /// and shaped exactly like a typo someone would helpfully "fix".
    ///
    /// Asserting the artifact COUNT cannot catch that repair, because the count
    /// is 1 either way. Only the augmentation discriminates.
    #[tokio::test]
    async fn reindex_cli_never_wipes_augmentations_under_the_root() {
        let tmp = tempfile::TempDir::new().unwrap();
        let repo_root = tmp.path().join("repo_a");
        std::fs::create_dir_all(repo_root.join("docs/specs")).unwrap();
        std::fs::write(repo_root.join("docs/specs/a.md"), "# a\n").unwrap();

        let ws_path = tmp.path().join("workspace.toml");
        let ws_content = format!(
            r#"
[[roots]]
name = "repo_a"
path = "{}"

[[rule]]
glob = "**/docs/specs/*.md"
kind = "spec"
"#,
            crate::util::fs::RepoPath::from(&repo_root)
        );
        std::fs::write(&ws_path, ws_content).unwrap();

        let db_path = tmp.path().join("catalog.db");
        let env = LibrarianEnv {
            workspace: Some(ws_path.clone()),
            db: Some(db_path.clone()),
            ..Default::default()
        };

        reindex_cli(&env, None).await.unwrap();

        // Attach an augmentation to the freshly indexed artifact.
        let id: String = {
            let cat = catalog::Catalog::open(&db_path).unwrap();
            let id: String = cat
                .conn
                .query_row("SELECT id FROM artifact", [], |r| r.get(0))
                .unwrap();
            catalog::augmentation::upsert(
                &cat,
                &catalog::augmentation::AugmentationRow {
                    artifact_id: id.clone(),
                    prompt: "maintain the T-N table".into(),
                    params: "{}".into(),
                    last_refreshed_at: None,
                    refresh_count: 0,
                    created_at: "0".into(),
                    updated_at: "0".into(),
                    render_template: None,
                    params_schema: None,
                    append_mode: false,
                    history_cap: None,
                    entry_collection: None,
                    refreshed_at_commit: None,
                },
            )
            .unwrap();
            id
        };

        reindex_cli(&env, None).await.unwrap();

        let cat = catalog::Catalog::open(&db_path).unwrap();
        let count: i64 = cat
            .conn
            .query_row("SELECT COUNT(*) FROM artifact", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "the re-walk still indexes the one spec");

        let aug = catalog::augmentation::get(&cat, &id).unwrap().expect(
            "augmentation must survive reindex_cli — a wipe-then-rewalk \
                     cascade-deletes it while the artifact row silently returns",
        );
        assert_eq!(aug.prompt, "maintain the T-N table");
    }
}
