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

    /// Attempt no `audit_issues` tracker, which is also the default: a tracker is tried only with
    /// `--tracker-id`.
    #[arg(long = "no-emit-tracker")]
    pub no_emit_tracker: bool,

    /// Try to update this `audit_issues` tracker (codescout writes no augmentation params, so the
    /// answer carries `tracker_error`).
    #[arg(long = "tracker-id")]
    pub tracker_id: Option<String>,

    /// File of accepted findings: `--fail-on` then trips on a finding that the file does not
    /// list. Lines are `<md file><TAB><reference>`; the line number is not part of the key.
    #[arg(long = "baseline")]
    pub baseline: Option<String>,

    /// With `--baseline`: write the findings that reach `--fail-on` to the file and exit 0.
    #[arg(long = "write-baseline", requires = "baseline")]
    pub write_baseline: bool,

    // There is no `--reindex`: the audit reads no catalog. A cited 16-hex id is a `legacy_id`
    // (low, never gating) whatever any catalog holds, so there is nothing for a reindex to seed.
    #[command(flatten)]
    pub common: CommonOpts,
}

/// Whether this invocation writes, and so takes the project write lock. Mirrors the MCP
/// `librarian(audit_doc_refs)` arm of `LibrarianAdapter::is_write`: the audit writes only when it
/// tries a tracker, which the CLI asks for with `--tracker-id` (and not `--no-emit-tracker`).
pub(crate) fn takes_the_write_lock(args: &AuditArgs) -> bool {
    emits_tracker(args)
}

/// The CLI's `emit_tracker`: a tracker is tried only for an explicit `--tracker-id`.
fn emits_tracker(args: &AuditArgs) -> bool {
    args.tracker_id.is_some() && !args.no_emit_tracker
}

pub async fn run(args: AuditArgs) -> Result<()> {
    let common = args.common.clone();
    let output = common.output();
    let ctx = open_ctx(&common).await?;

    let _lock = if takes_the_write_lock(&args) {
        Some(crate::cli::write_lock::take(&ctx, "audit-doc-refs").await?)
    } else {
        None
    };
    let v = run_with_ctx(&ctx, &args).await?;

    let exit_code = v.get("exit_code").and_then(|x| x.as_i64()).unwrap_or(0) as i32;

    crate::cli::format::print(&v, &output)?;

    if exit_code != 0 {
        std::process::exit(exit_code);
    }
    Ok(())
}

/// The testable body of `run`: the tool call with a caller-supplied context, so a test can use
/// an in-memory catalog.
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
    tool_args.insert("emit_tracker".into(), Value::Bool(emits_tracker(args)));
    if let Some(id) = &args.tracker_id {
        tool_args.insert("tracker_id".into(), Value::String(id.clone()));
    }
    tool_args.insert("fail_on".into(), Value::String(args.fail_on.clone()));
    if let Some(b) = &args.baseline {
        tool_args.insert("baseline".into(), Value::String(b.clone()));
        tool_args.insert("write_baseline".into(), Value::Bool(args.write_baseline));
    }

    crate::librarian::tools::librarian::stamp_audit_verb(ctx, "audit_doc_refs");
    crate::librarian::tools::audit_doc_refs::call(ctx, Value::Object(tool_args)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;

    fn args() -> AuditArgs {
        AuditArgs {
            paths: Vec::new(),
            fail_on: "never".into(),
            no_emit_tracker: true,
            tracker_id: None,
            baseline: None,
            write_baseline: false,
            common: CommonOpts::default(),
        }
    }

    fn verb(ctx: &crate::librarian::tools::ToolContext) -> Option<String> {
        ctx.catalog
            .lock()
            .conn
            .query_row("SELECT verb FROM audit_ctx", [], |r| r.get(0))
            .unwrap()
    }

    // The MCP path stamps `librarian.audit_doc_refs` before it dispatches. The CLI reaches the same
    // tool without `Librarian::call`, so its seam must stamp the same value: a NULL verb splits the
    // audit trail by origin. The stamp lands before the tool looks at anything, so the result of
    // the call below does not matter.
    #[tokio::test]
    async fn cli_path_stamps_the_same_audit_verb_as_the_mcp_path() {
        let ctx = TestToolContextBuilder::new(Catalog::open_in_memory().unwrap()).build();
        assert_eq!(verb(&ctx), None, "control: a fresh context carries no verb");
        let _ = run_with_ctx(&ctx, &args()).await;
        assert_eq!(verb(&ctx).as_deref(), Some("librarian.audit_doc_refs"));
    }
}
