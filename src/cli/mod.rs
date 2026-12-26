//! CLI dispatch layer for `codescout doc …` subcommands.
//!
//! Each verb translates clap-parsed args into a `serde_json::Value` shaped
//! like the corresponding librarian-mcp tool's input, calls the tool, and
//! routes the response through `format::print`.

pub mod format;
pub mod observations;

pub mod anchor_gate;
pub mod anchors;
pub mod audit_doc_refs;
pub mod boxes;
pub mod call;
mod call_help;
pub mod concept_replay;
pub mod constitution_check;
pub mod doc;
pub mod doc_augment;
pub mod doc_event;
pub mod guide;
pub mod help_grammar;
pub mod hot_view;
pub mod index;
pub mod key_gate;
pub mod onboard;
pub mod py;
pub mod release;
pub mod symbols;
pub mod tee;
mod text_fields;
pub(crate) mod tool_ctx;
pub mod trackers;
pub mod transcripts;

pub mod doctor;
pub mod write_lock;

pub use crate::usage::door::{parse_door_client, set_process_client_override};

use anyhow::{anyhow, Context, Result};
use clap::Args;
use std::io::Read;
use std::path::PathBuf;

/// Flags shared by every CLI subcommand.
#[derive(Debug, Clone, Default, Args)]
pub struct CommonOpts {
    /// Optional project root override (defaults to cwd).
    #[arg(long)]
    pub project: Option<PathBuf>,
    /// Emit JSON to stdout.
    #[arg(long)]
    pub json: bool,
    /// Force no color (also implicit when stdout is not a TTY).
    #[arg(long = "no-color")]
    pub no_color: bool,
}

/// Whether the short-form doc verbs (`get`, `find`, `create`, `update`) print JSON: when `--json`
/// is given, or when stdout is not a terminal (a script, a pipe or an agent reads it). A person at
/// a terminal gets the table.
pub fn short_form_json(json_flag: bool, stdout_is_terminal: bool) -> bool {
    json_flag || !stdout_is_terminal
}

impl CommonOpts {
    pub fn output(&self) -> format::OutputOpts {
        format::OutputOpts {
            json: self.json,
            no_color: self.no_color,
        }
    }
}

/// Build the librarian-mcp `ToolContext`. Honors `--project` by overriding
/// `LibrarianEnv::cwd` on the local struct before delegating to the shared
/// bootstrap — never mutating `LIBRARIAN_CWD` in the process environment, so
/// concurrent in-process callers (such as parallel tests) cannot race on it.
///
/// The CLI is a one-shot process (unlike the long-running MCP server, which
/// threads its single shared `LspManager` into `try_build_runtime`) — there
/// is no pre-existing shared instance to reuse here, so this constructs its
/// own, mirroring `CodeScoutServer::new`'s own default-path construction.
pub async fn open_ctx(opts: &CommonOpts) -> Result<crate::librarian::tools::ToolContext> {
    let mut env = crate::librarian::LibrarianEnv::from_env();
    if let Some(p) = opts.project.as_ref() {
        env.cwd = Some(p.clone());
    }
    open_ctx_with(&env).await
}

/// The CLI's context for `env`: the shared bootstrap's, as the MCP server builds it, so the CLI
/// reads a checkout's derived index in a repository that has opted in (E4c1-R7) and refuses a read
/// elsewhere as the server does. Three things differ from a server call and are the CLI's own:
/// `current_project` is
/// resolved from the process's canonicalised `cwd` (or `--project`) rather than the host's active
/// project, with umbrellas from the global registry only (the server also reads the project's own
/// `.codescout/workspace.toml`); `tool_timeout_secs` is the default; and `write_lock_timeout_secs`
/// is the `security.write_lock_timeout_secs` of the project whose lock the CLI's write commands take
/// (`write_lock::lock_root`), so a `doc` write's checkout lock waits what its project lock waits
/// (E6b-R27). A project file that does not load leaves the default; `write_lock::take` refuses
/// the write on it.
pub(crate) async fn open_ctx_with(
    env: &crate::librarian::LibrarianEnv,
) -> Result<crate::librarian::tools::ToolContext> {
    let lsp = crate::lsp::LspManager::new_arc();
    let mut ctx = crate::librarian::build_tool_context_with(lsp, env)
        .await
        .context("opening librarian tool context")?;
    if let Some(cp) = ctx.current_project.as_deref() {
        let root = write_lock::lock_root(cp);
        match crate::config::project::ProjectConfig::load_or_default(&root) {
            Ok(config) => ctx.write_lock_timeout_secs = config.security.write_lock_timeout_secs,
            Err(e) => {
                tracing::warn!("the project's write-lock timeout could not be read: {e:#}")
            }
        }
    }
    Ok(ctx)
}

/// Resolve a CLI string that may be `@<path>`, `-` (stdin), or a literal value.
pub fn read_at_or_stdin(value: &str) -> Result<String> {
    if value == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .context("reading stdin")?;
        return Ok(buf);
    }
    if let Some(path) = value.strip_prefix('@') {
        if path.is_empty() {
            return Err(anyhow!("`@` must be followed by a file path"));
        }
        return std::fs::read_to_string(path).with_context(|| format!("reading {path}"));
    }
    Ok(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn read_at_or_stdin_reads_file_when_at_prefix() {
        let mut tmp = tempfile::NamedTempFile::new().unwrap();
        writeln!(tmp, "hello from file").unwrap();
        let arg = format!("@{}", tmp.path().display());
        let got = read_at_or_stdin(&arg).unwrap();
        assert_eq!(got.trim_end(), "hello from file");
    }

    #[test]
    fn read_at_or_stdin_rejects_missing_file() {
        let err = read_at_or_stdin("@/definitely/not/a/path").unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("/definitely/not/a/path"),
            "error should name the missing path; got: {msg}"
        );
    }

    #[test]
    fn read_at_or_stdin_returns_raw_text_without_at_prefix() {
        // Anything not starting with `@` (and not equal to `-`) is treated as the literal value.
        let got = read_at_or_stdin("plain value").unwrap();
        assert_eq!(got, "plain value");
    }

    /// The CLI reads the derived index where the MCP server, built from the same environment, does
    /// (E4c1-R7): the session's project is a repository that has opted in, and `open_ctx` adds nothing
    /// of its own to what the shared bootstrap built. Two things stay the CLI's own, and are pinned
    /// here so a change to either is a decision: the current project is resolved from the process's
    /// `cwd` (the same project the server resolves from that directory), and `tool_timeout_secs` is
    /// the default, the one a server context has before `derive_ctx` sets a call's.
    #[tokio::test]
    async fn open_ctx_yields_checkout() {
        use crate::librarian::derived::guard::IGNORE_LINE;
        use crate::librarian::derived::testkit::committed_checkout;
        use crate::librarian::tools::derived_checkout;

        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let root = base.join("checkout");
        let ignore = format!("{IGNORE_LINE}\n");
        committed_checkout(&root, &[(".gitignore", &ignore), ("docs/a.md", "# A\n")]);
        let workspace = base.join("workspace.toml");
        std::fs::write(&workspace, "").unwrap();
        let env = crate::librarian::LibrarianEnv {
            workspace: Some(workspace),
            db: Some(base.join("catalog.db")),
            cwd: Some(root.clone()),
            ..Default::default()
        };

        let server =
            crate::librarian::build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
                .await
                .unwrap();
        assert!(
            derived_checkout(&server).unwrap().is_some(),
            "precondition: the MCP context reads this project's checkout"
        );

        let cli = open_ctx_with(&env).await.unwrap();
        assert!(
            derived_checkout(&cli).unwrap().is_some(),
            "the CLI reads the checkout's derived index in an opted-in repository"
        );
        assert_eq!(
            cli.current_project.as_deref().map(|p| p.git_root.clone()),
            Some(root),
            "the same project the server resolves from this cwd"
        );
        assert_eq!(
            cli.tool_timeout_secs,
            crate::config::project::DEFAULT_TOOL_TIMEOUT_SECS,
            "the CLI keeps the default tool timeout"
        );
    }

    /// `open_ctx` passes `--project` via `LibrarianEnv::cwd` rather than `std::env::set_var` on
    /// `LIBRARIAN_CWD`, so concurrent in-process callers resolve their own checkouts without
    /// racing or mutating the process environment.
    #[tokio::test]
    async fn open_ctx_passes_project_as_value_without_mutating_process_env() {
        use crate::librarian::derived::guard::IGNORE_LINE;
        use crate::librarian::derived::testkit::committed_checkout;

        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let root_a = base.join("checkout-a");
        let root_b = base.join("checkout-b");
        let ignore = format!("{IGNORE_LINE}\n");
        committed_checkout(&root_a, &[(".gitignore", &ignore), ("docs/a.md", "# A\n")]);
        committed_checkout(&root_b, &[(".gitignore", &ignore), ("docs/b.md", "# B\n")]);

        let before = std::env::var_os("LIBRARIAN_CWD");
        let opts_a = CommonOpts {
            project: Some(root_a.clone()),
            json: false,
            no_color: true,
        };
        let opts_b = CommonOpts {
            project: Some(root_b.clone()),
            json: false,
            no_color: true,
        };
        let (ctx_a, ctx_b) = tokio::join!(open_ctx(&opts_a), open_ctx(&opts_b));
        let ctx_a = ctx_a.unwrap();
        let ctx_b = ctx_b.unwrap();
        assert_eq!(
            ctx_a.current_project.as_deref().map(|p| p.git_root.clone()),
            Some(root_a)
        );
        assert_eq!(
            ctx_b.current_project.as_deref().map(|p| p.git_root.clone()),
            Some(root_b)
        );
        assert_eq!(
            std::env::var_os("LIBRARIAN_CWD"),
            before,
            "open_ctx must not mutate LIBRARIAN_CWD in the process environment"
        );
    }

    /// A Qdrant backend that cannot connect leaves the derived vectors wired with a working
    /// factory: each checkout's backend is resolved at `for_checkout`, not here, so a checkout that
    /// selects sqlite-vec still gets its store. The
    /// `server-stack` build takes the same line when the connect fails; this lean-lane test, where
    /// the `Qdrant` arm always yields `None`, is the proof of it.
    #[cfg(not(feature = "server-stack"))]
    #[tokio::test]
    async fn a_qdrant_backend_that_cannot_connect_leaves_the_derived_vectors_wired() {
        use crate::librarian::derived::guard::IGNORE_LINE;
        use crate::librarian::derived::testkit::committed_checkout;
        use crate::librarian::derived_vectors::ArtifactBackend;

        let tmp = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(tmp.path()).unwrap();
        let root = base.join("checkout");
        let ignore = format!("{IGNORE_LINE}\n");
        committed_checkout(&root, &[(".gitignore", &ignore), ("docs/a.md", "# A\n")]);
        std::fs::create_dir_all(root.join(".codescout")).unwrap();
        std::fs::write(
            root.join(".codescout/project.toml"),
            "[librarian]\nvector_backend = \"qdrant\"\n",
        )
        .unwrap();
        let workspace = base.join("workspace.toml");
        std::fs::write(&workspace, "").unwrap();
        let env = crate::librarian::LibrarianEnv {
            workspace: Some(workspace),
            db: Some(base.join("catalog.db")),
            cwd: Some(root.clone()),
            ..Default::default()
        };

        let ctx =
            crate::librarian::build_tool_context_with(crate::lsp::LspManager::new_arc(), &env)
                .await
                .unwrap();
        assert_eq!(
            ArtifactBackend::resolve_with(None, Some(root.to_str().unwrap())),
            ArtifactBackend::Qdrant,
            "precondition: the project file selects the Qdrant backend"
        );
        let factory = ctx
            .derived_vectors
            .as_ref()
            .expect("the derived vectors are wired whether or not the Qdrant connection succeeded");
        // A checkout that selects the offline backend gets a store from the wired factory: the
        // factory is the production one, which resolves each checkout's backend itself.
        let offline = base.join("offline");
        committed_checkout(&offline, &[(".gitignore", &ignore), ("docs/a.md", "# A\n")]);
        std::fs::create_dir_all(offline.join(".codescout")).unwrap();
        std::fs::write(
            offline.join(".codescout/project.toml"),
            "[librarian]\nvector_backend = \"sqlite-vec\"\n",
        )
        .unwrap();
        assert_eq!(
            ArtifactBackend::resolve_with(None, Some(offline.to_str().unwrap())),
            ArtifactBackend::SqliteVec,
            "precondition: the second checkout's project file selects sqlite-vec"
        );
        assert!(
            factory.for_checkout(&offline).is_ok(),
            "the wired factory makes the store of a checkout that selects sqlite-vec"
        );
    }
}
