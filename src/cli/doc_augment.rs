//! `codescout doc augment <id>`: refused. An augmentation is the sidecar file the document declares
//! with `expects_augmentation:`; the answer names it. The flags below are read only so that the
//! server's one refusal line is the answer to any of them.

use anyhow::{Context, Result};
use clap::Args;
use serde_json::Value;

use crate::cli::{open_ctx, CommonOpts};

#[derive(Debug, Args)]
pub struct AugmentArgs {
    /// Artifact id.
    pub id: String,
    /// Refused: set the prompt in the sidecar file (or `@<file>` / `-`).
    #[arg(long)]
    pub prompt: Option<String>,
    /// Refused: set the prompt in the sidecar file. Mutually exclusive with --prompt.
    #[arg(long = "prompt-file")]
    pub prompt_file: Option<std::path::PathBuf>,
    /// Refused: codescout writes no augmentation params. Records live in a box.
    #[arg(long)]
    pub params: Option<String>,
    /// Refused: set the params schema in the sidecar file.
    #[arg(long = "params-schema")]
    pub params_schema: Option<String>,
    /// Refused: there is nothing to merge into; edit the sidecar file.
    #[arg(long)]
    pub merge: bool,
    /// Refused: set append_mode in the sidecar file.
    #[arg(long = "append-mode")]
    pub append_mode: bool,
    /// Refused: set history_cap in the sidecar file.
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

/// The write itself, after the lock.
async fn run_with_ctx(
    ctx: &crate::librarian::tools::ToolContext,
    args: AugmentArgs,
) -> Result<Value> {
    let tool_args = build_augment_tool_args(&args)?;
    // Through the dispatcher, which resolves a key in `id` and names the path the write landed on.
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

    fn args(id: &str, prompt: Option<&str>, merge: bool) -> AugmentArgs {
        AugmentArgs {
            id: id.into(),
            prompt: prompt.map(String::from),
            prompt_file: None,
            params: None,
            params_schema: None,
            merge,
            append_mode: false,
            history_cap: None,
            common: CommonOpts::default(),
        }
    }

    // `Artifact::call` validates nothing and `augment::Args` is `deny_unknown_fields`, so the CLI
    // must send the MCP shape: `id` and `merge` at the top, the augmentation's own fields inside
    // `augment`. The old direct call sent them all flat.
    #[test]
    fn augment_sends_the_mcp_shape() {
        let mut a = args("0123456789abcdef", Some("prompt text"), true);
        a.params = Some(r#"{"k":1}"#.into());
        a.params_schema = Some(r#"{"type":"object"}"#.into());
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

    /// A call without `--prompt` or `--merge` is not refused by the CLI: the server's one line
    /// (which names the sidecar) is the answer, so the agent is not sent to add flags first.
    #[test]
    fn augment_without_a_prompt_is_sent_to_the_server() {
        let v = build_augment_tool_args(&args("0123456789abcdef", None, false)).unwrap();
        assert_eq!(
            v,
            serde_json::json!({"id": "0123456789abcdef", "augment": {}})
        );
    }
}
