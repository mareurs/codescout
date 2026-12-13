//! `codescout audit-doc-refs` — CLI wrapper over the librarian
//! `audit_doc_refs` tool. Exists so CI gates and other non-MCP callers can
//! run the audit without going through the MCP server.

use anyhow::Result;
use clap::Args;
use serde_json::Value;

use crate::cli::{open_ctx, CommonOpts};

#[derive(Debug, Args)]
pub struct AuditArgs {
    /// Glob patterns to scan, repeatable. When omitted the scan covers BOTH
    /// `DEFAULT_AUDIT_GLOBS` (docs/**/*.md, CLAUDE.md, **/CLAUDE.md, **/README.md,
    /// CHANGELOG.md, CONTRIBUTING.md) and `DEFAULT_AUDIT_CODE_GLOBS` (**/*.rs, *.py,
    /// *.sh, *.yml-adjacent source types with a tree-sitter grammar, ...), minus
    /// `DEFAULT_AUDIT_EXCLUDES`. Source files are routed through `scan_code_comments`,
    /// so only their COMMENTS are scanned and every finding there is forced to `med`.
    /// See `src/librarian/tools/audit_doc_refs/mod.rs` for the authoritative lists —
    /// this text drifted from them once and understated the scan by two markdown
    /// surfaces and the entire code glob set.
    #[arg(long = "paths")]
    pub paths: Vec<String>,

    /// Exit-code threshold. `high` exits 1 on any unresolved high-severity
    /// finding; `med` on high or med; `low` on any finding whose verdict is not
    /// `resolved`/`external`; `never` (default) always exits 0. `any` is a
    /// pre-existing alias for `low`, kept so existing callers are unaffected.
    ///
    /// Caveat for `low`/`any`: they also trip on `resolved_basename`, which is
    /// a SUCCESSFUL resolution that `docs/RELEASE.md` step 5 calls OK — the
    /// exemption covers only `resolved`/`external`. Measured 2026-08-07: 3 of
    /// 44 findings on `docs/RELEASE.md`, 2426 of 47094 repo-wide. Prefer `high`
    /// or `med` for gates until that is settled.
    #[arg(
        long = "fail-on",
        default_value = "never",
        value_parser = crate::librarian::tools::audit_doc_refs::FAIL_ON_VALUES,
    )]
    pub fail_on: String,

    /// Accepted and ignored: the audit writes no tracker. Kept because the CI `audit-doc-refs`
    /// job passes it.
    #[arg(long = "no-emit-tracker", hide = true)]
    pub no_emit_tracker: bool,

    /// File of accepted findings: `--fail-on` then trips on a finding that the file does not
    /// list. Lines are `<md file><TAB><reference>`; the line number is not part of the key.
    #[arg(long = "baseline")]
    pub baseline: Option<String>,

    /// With `--baseline`: write the findings that reach `--fail-on` to the file and exit 0. The
    /// file must be inside the project, and the write takes the project write lock.
    #[arg(long = "write-baseline", requires = "baseline")]
    pub write_baseline: bool,

    // There is no `--reindex`: the audit reads no catalog. A cited 16-hex id is a `legacy_id`
    // (low, never gating) whatever any catalog holds, so there is nothing for a reindex to seed.
    #[command(flatten)]
    pub common: CommonOpts,
}

pub async fn run(args: AuditArgs) -> Result<()> {
    let common = args.common.clone();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    // A read, like the MCP `librarian(audit_doc_refs)`, until it writes the baseline file.
    let _lock = lock_for(&ctx, &args).await?;
    let v = run_with_ctx(&ctx, &args).await?;

    let exit_code = v.get("exit_code").and_then(|x| x.as_i64()).unwrap_or(0) as i32;

    crate::cli::format::print(&v, &output)?;

    if exit_code != 0 {
        std::process::exit(exit_code);
    }
    Ok(())
}

/// The project write lock for a run: taken only when the run writes the baseline file
/// (`--write-baseline`), which is the one write of this command. Any other run reads and takes none.
pub(crate) async fn lock_for(
    ctx: &crate::librarian::tools::ToolContext,
    args: &AuditArgs,
) -> Result<Option<crate::agent::WriteGuard>> {
    if !args.write_baseline {
        return Ok(None);
    }
    Ok(Some(
        crate::cli::write_lock::take_unindexed(ctx, "audit-doc-refs --write-baseline").await?,
    ))
}

/// The tool call of `run`: the CLI arguments in the tool's shape.
async fn run_with_ctx(
    ctx: &crate::librarian::tools::ToolContext,
    args: &AuditArgs,
) -> Result<Value> {
    let mut tool_args = serde_json::Map::new();
    if !args.paths.is_empty() {
        let list: Vec<Value> = args
            .paths
            .iter()
            .map(|s| Value::String(s.clone()))
            .collect();
        tool_args.insert("paths".into(), Value::Array(list));
    }
    tool_args.insert("fail_on".into(), Value::String(args.fail_on.clone()));
    if let Some(b) = &args.baseline {
        tool_args.insert("baseline".into(), Value::String(b.clone()));
        tool_args.insert("write_baseline".into(), Value::Bool(args.write_baseline));
    }

    crate::librarian::tools::audit_doc_refs::call(ctx, Value::Object(tool_args)).await
}
