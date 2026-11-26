//! `codescout doc augment <id>` — attach or merge augmentation params/prompt.

use anyhow::{Context, Result};
use clap::Args;
use serde_json::Value;

use crate::cli::{open_ctx, CommonOpts};

#[derive(Debug, Args)]
pub struct AugmentArgs {
    /// Artifact id.
    pub id: String,
    /// Persistent prompt (or `@<file>` / `-`). Required unless `--merge` is passed.
    #[arg(long)]
    pub prompt: Option<String>,
    /// Persistent prompt loaded from file path. Mutually exclusive with --prompt.
    #[arg(long = "prompt-file")]
    pub prompt_file: Option<std::path::PathBuf>,
    /// Refused: codescout writes no augmentation params. Records live in a box.
    #[arg(long)]
    pub params: Option<String>,
    /// Params JSON Schema (`@<file>` / `-` / literal JSON).
    #[arg(long = "params-schema")]
    pub params_schema: Option<String>,
    /// MiniJinja render template (or `@<file>` / `-`).
    #[arg(long = "render-template")]
    pub render_template: Option<String>,
    /// Patch only the fields you pass (prompt, schema, template). Requires prior augmentation.
    #[arg(long)]
    pub merge: bool,
    /// Append-mode: prepend dated section to body instead of replacing.
    #[arg(long = "append-mode")]
    pub append_mode: bool,
    /// Max number of dated ## YYYY-MM-DD sections to retain.
    #[arg(long = "history-cap")]
    pub history_cap: Option<usize>,
    #[command(flatten)]
    pub common: CommonOpts,
}

pub async fn run(args: AugmentArgs) -> Result<()> {
    let common = args.common.clone();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let _lock = crate::cli::write_lock::take(&ctx, "doc augment").await?;
    let v = run_with_ctx(&ctx, args).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

/// The testable body of `run`, split out so a unit test can supply an
/// in-memory `ToolContext` instead of going through `open_ctx` (which opens a
/// real on-disk catalog). Not `pub` outside the crate — `run` is the public
/// entry point; this exists for `mod tests` below.
async fn run_with_ctx(
    ctx: &crate::librarian::tools::ToolContext,
    args: AugmentArgs,
) -> Result<Value> {
    let tool_args = build_augment_tool_args(&args)?;
    // Through the dispatcher, which resolves a key in `id`, stamps `doc.augment` (after the key
    // resolves) and names the path the write landed on. Stamping inside `augment::call` would
    // clobber the outer verb of `audit_doc_refs` and `legibility_scan`, which call it directly
    // from inside their own `librarian.<action>`-stamped call; the dispatcher is the one place
    // that stamps for a caller that has no outer verb.
    crate::cli::doc::via_artifact(ctx, "augment", tool_args).await
}

/// The MCP shape of `doc(action="augment")`: `{id, merge?, augment: {prompt, params, ..}}`, so the
/// augmentation's own fields never collide with the document's (`flatten_augment_args`,
/// `artifact.rs`). `Artifact::call` validates nothing and `augment::Args` refuses unknown fields,
/// so the shape is built here and pinned by a test.
fn build_augment_tool_args(args: &AugmentArgs) -> Result<Value> {
    // Resolve prompt from --prompt OR --prompt-file (mutually exclusive).
    let prompt = match (args.prompt.as_ref(), args.prompt_file.as_ref()) {
        (Some(p), None) => Some(crate::cli::read_at_or_stdin(p)?),
        (None, Some(path)) => Some(
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?,
        ),
        (Some(_), Some(_)) => {
            return Err(anyhow::anyhow!(
                "pass at most one of --prompt or --prompt-file"
            ));
        }
        (None, None) => None,
    };

    if !args.merge && prompt.is_none() {
        return Err(anyhow::anyhow!(
            "--prompt (or --prompt-file) is required unless --merge is passed"
        ));
    }

    let mut augment = serde_json::Map::new();
    if let Some(p) = prompt {
        augment.insert("prompt".into(), Value::String(p));
    }
    if let Some(params) = &args.params {
        let raw = crate::cli::read_at_or_stdin(params)?;
        let parsed: Value = serde_json::from_str(&raw).context("--params is not valid JSON")?;
        augment.insert("params".into(), parsed);
    }
    if let Some(s) = &args.params_schema {
        let raw = crate::cli::read_at_or_stdin(s)?;
        let parsed: Value =
            serde_json::from_str(&raw).context("--params-schema is not valid JSON")?;
        augment.insert("params_schema".into(), parsed);
    }
    if let Some(t) = &args.render_template {
        augment.insert(
            "render_template".into(),
            Value::String(crate::cli::read_at_or_stdin(t)?),
        );
    }
    if args.append_mode {
        augment.insert("append_mode".into(), Value::Bool(true));
    }
    if let Some(cap) = args.history_cap {
        augment.insert("history_cap".into(), Value::Number(cap.into()));
    }

    let mut tool_args = serde_json::Map::new();
    tool_args.insert("id".into(), Value::String(args.id.clone()));
    if args.merge {
        tool_args.insert("merge".into(), Value::Bool(true));
    }
    tool_args.insert("augment".into(), Value::Object(augment));
    Ok(Value::Object(tool_args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::catalog::Catalog;
    use crate::librarian::tools::TestToolContextBuilder;

    fn mk_ctx() -> crate::librarian::tools::ToolContext {
        let cat = Catalog::open_in_memory().unwrap();
        TestToolContextBuilder::new(cat).build()
    }

    fn args(id: &str, prompt: Option<&str>, merge: bool) -> AugmentArgs {
        AugmentArgs {
            id: id.into(),
            prompt: prompt.map(String::from),
            prompt_file: None,
            params: None,
            params_schema: None,
            render_template: None,
            merge,
            append_mode: false,
            history_cap: None,
            common: CommonOpts::default(),
        }
    }

    // F2: the CLI's `run_with_ctx` goes through the `doc` dispatcher (`Artifact::call`), which
    // stamps `doc.<action>` into `audit_ctx`. Without a stamp on this path a CLI-driven
    // augmentation write would be recorded with a NULL verb, indistinguishable in the audit trail
    // from a call whose stamping failed outright.
    //
    // The exact VALUE is load-bearing, not incidental: it must equal what `Artifact::call` stamps
    // for the same action (`format!("doc.{action}")`), and a merely non-null verb would leave the
    // audit trail split by ORIGIN, one operation under two names.
    //
    // The id is 16-hex so `resolve_doc_refs` returns it without a catalog lookup; any other text
    // is a key and needs an active project (a refused key leaves no stamp, pinned in
    // `tests/cli_doc.rs`). The target need not exist: the stamp lands at dispatch, before the tool
    // looks anything up, so a failure below it does not hide the bug.
    #[tokio::test]
    async fn cli_path_stamps_the_same_audit_verb_as_the_mcp_path() {
        let ctx = mk_ctx();
        let _ = run_with_ctx(&ctx, args("0123456789abcdef", Some("prompt text"), false)).await;
        let verb: Option<String> = ctx
            .catalog
            .lock()
            .conn
            .query_row("SELECT verb FROM audit_ctx", [], |r| r.get(0))
            .unwrap();
        assert_eq!(verb.as_deref(), Some("doc.augment"));
    }

    // `Artifact::call` validates nothing and `augment::Args` is `deny_unknown_fields`, so the CLI
    // must send the MCP shape: `id` and `merge` at the top, the augmentation's own fields inside
    // `augment`. The old direct call sent them all flat.
    #[test]
    fn augment_sends_the_mcp_shape() {
        let mut a = args("0123456789abcdef", Some("prompt text"), true);
        a.params = Some(r#"{"k":1}"#.into());
        a.params_schema = Some(r#"{"type":"object"}"#.into());
        a.render_template = Some("tpl".into());
        a.append_mode = true;
        a.history_cap = Some(3);
        let v = build_augment_tool_args(&a).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "id": "0123456789abcdef",
                "merge": true,
                "augment": {
                    "prompt": "prompt text",
                    "params": {"k": 1},
                    "params_schema": {"type": "object"},
                    "render_template": "tpl",
                    "append_mode": true,
                    "history_cap": 3,
                },
            })
        );
        let mut with_action = v.clone();
        with_action["action"] = serde_json::json!("augment");
        crate::librarian::tools::artifact::preflight(&with_action)
            .expect("the dispatcher accepts the CLI's augment input");
    }

    #[test]
    fn augment_without_a_prompt_or_merge_keeps_its_refusal() {
        let err = build_augment_tool_args(&args("0123456789abcdef", None, false)).unwrap_err();
        assert!(
            format!("{err:#}").contains("--prompt (or --prompt-file) is required unless --merge")
        );
    }
}
