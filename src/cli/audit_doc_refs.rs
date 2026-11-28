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

    /// Skip writing the `audit_issues` tracker artifact. By default a tracker
    /// is upserted at `docs/trackers/audit-issues.md`.
    #[arg(long = "no-emit-tracker")]
    pub no_emit_tracker: bool,

    /// Existing tracker id to update (creates new if omitted and
    /// `--no-emit-tracker` is unset).
    #[arg(long = "tracker-id")]
    pub tracker_id: Option<String>,

    /// File of accepted findings: `--fail-on` then trips on a finding that the file does not
    /// list. Lines are `<md file><TAB><reference>`; the line number is not part of the key.
    #[arg(long = "baseline")]
    pub baseline: Option<String>,

    /// With `--baseline`: write the findings that reach `--fail-on` to the file and exit 0.
    #[arg(long = "write-baseline", requires = "baseline")]
    pub write_baseline: bool,

    // THERE IS DELIBERATELY NO `--reindex`, AND ADDING ONE IS THE TRAP THIS NOTE EXISTS
    // TO CLOSE. It was built, measured, and removed on 2026-09-14.
    //
    // The reasoning looks airtight until you run it: the `ArtifactId` check resolves cited
    // 16-hex ids against the librarian catalog, CI's catalog is empty, so seed it first.
    // What that misses is that `id = sha256(ABSOLUTE path)`. A citation written on a
    // developer machine names an id that exists only where the checkout sits at the SAME
    // absolute path, and a CI runner never does —
    // `/home/runner/work/codescout/codescout/docs/TAXONOMY.md` hashes to a different id
    // than the same file under any author's home.
    //
    // Measured, by cloning this repo to a second path and auditing it there:
    //   same path as the citing authors:  1683 artifacts indexed ->   9 high findings
    //   a clone at a DIFFERENT path:      1682 artifacts indexed -> 50+ (the display cap)
    // and all 9 of the first set were cross-repo ids — live on the machine, absent from
    // any single-repo catalog. So reindexing in CI moves the job from vacuous-green to
    // capped-red, and there are no true positives on either side of that trade.
    //
    // The guard belongs where the ids were minted. See
    // `docs/boxes/knowledge/adr/2026-11-23-a-dead-artifact-id-citation-is-refused-at-commit-time-on-the.md`.
    #[command(flatten)]
    pub common: CommonOpts,
}

/// Whether this invocation writes, and so takes the project write lock. Mirrors the MCP
/// `librarian(audit_doc_refs)` arm of `LibrarianAdapter::is_write`: the audit writes unless it is
/// told to emit no tracker, and the CLI sends `emit_tracker` as `!no_emit_tracker`.
pub(crate) fn takes_the_write_lock(args: &AuditArgs) -> bool {
    !args.no_emit_tracker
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
    tool_args.insert("emit_tracker".into(), Value::Bool(!args.no_emit_tracker));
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

    // The stamp must land BEFORE the audit writes, not merely by the time the call returns: the
    // bug's symptom was NULL verbs on the rows this command writes. With tracker emission on, the
    // audit gives the tracker the catalog lacks its row (a checkout whose rows are not kept), an
    // audited `artifact` insert. Every audited row of the run must carry the CLI's verb.
    #[tokio::test]
    async fn rows_written_during_the_audit_carry_the_cli_verb() {
        use crate::librarian::derived::testkit::opted_in;
        use crate::librarian::tools::testfixture::{derived_ctx, id_at, plain};

        let rel = "docs/trackers/doc-ref-audit.md";
        let body = "---\nkind: tracker\ntitle: Doc Ref Audit\n---\nAuto-managed.\n";
        let (_tmp, root) = opted_in(&[(rel, body)]);
        let ctx = derived_ctx(plain(&root), &[]);
        let tracker_id = id_at(&root, rel);

        let mut a = args();
        a.no_emit_tracker = false;
        let _ = run_with_ctx(&ctx, &a).await;

        let verbs: Vec<Option<String>> = {
            let cat = ctx.catalog.lock();
            let mut stmt = cat
                .conn
                .prepare(
                    "SELECT verb FROM catalog_audit \
                     WHERE tbl = 'artifact' AND op = 'insert' AND row_id = ?1",
                )
                .unwrap();
            stmt.query_map([&tracker_id], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(
            verbs,
            vec![Some("librarian.audit_doc_refs".to_string())],
            "the tracker's row, written during the audit, must carry the CLI verb"
        );
    }
}
