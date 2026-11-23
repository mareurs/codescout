//! `codescout doc event <verb>` — create / list.

use anyhow::Result;
use clap::{Args, Subcommand};
use serde_json::Value;

use crate::cli::{open_ctx, CommonOpts};

#[derive(Debug, Subcommand)]
pub enum Verb {
    /// List events for an artifact, newest-first.
    List(ListArgs),
    /// Append an event to an artifact's log.
    Create(CreateArgs),
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Artifact id to list events for.
    #[arg(long = "id")]
    pub artifact_id: String,
    /// Comma-separated event kinds (note, reviewed, status_change, …).
    #[arg(long)]
    pub kinds: Option<String>,
    /// Lower bound on event timestamp (ms epoch).
    #[arg(long)]
    pub since: Option<i64>,
    /// Upper bound on event timestamp (ms epoch).
    #[arg(long)]
    pub until: Option<i64>,
    /// Max results to return.
    #[arg(long, default_value_t = 50)]
    pub limit: usize,
    #[command(flatten)]
    pub common: CommonOpts,
}

pub async fn dispatch(verb: Verb) -> Result<()> {
    match verb {
        Verb::List(args) => run_list(args).await,
        Verb::Create(args) => run_create(args).await,
    }
}

async fn run_list(args: ListArgs) -> Result<()> {
    let common = args.common.clone();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let mut tool_args = serde_json::Map::new();
    // `doc(action="event_list")` names the document `id` (the dispatcher resolves a key there and
    // copies it to the `artifact_id` the timeline reads); the CLI flag stays `--id`.
    tool_args.insert("id".into(), Value::String(args.artifact_id.clone()));
    if let Some(k) = &args.kinds {
        let list: Vec<Value> = k
            .split(',')
            .map(|s| Value::String(s.trim().into()))
            .collect();
        tool_args.insert("kinds".into(), Value::Array(list));
    }
    if let Some(s) = args.since {
        tool_args.insert("since".into(), Value::Number(s.into()));
    }
    if let Some(u) = args.until {
        tool_args.insert("until".into(), Value::Number(u.into()));
    }
    tool_args.insert("limit".into(), Value::Number(args.limit.into()));
    let v = crate::cli::doc::via_artifact(&ctx, "event_list", Value::Object(tool_args)).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

#[derive(Debug, Args)]
pub struct CreateArgs {
    /// Artifact id this event is anchored to.
    #[arg(long = "id")]
    pub artifact_id: String,
    /// Event kind (note, reviewed, status_change, field_patch, superseded_by, external_signal, intent, verdict).
    #[arg(long)]
    pub kind: String,
    /// Payload as `@<file>`, `-`, or literal JSON string.
    #[arg(long)]
    pub payload: Option<String>,
    /// Event author.
    #[arg(long)]
    pub author: Option<String>,
    /// Git commit anchoring this event.
    #[arg(long = "anchor-commit")]
    pub anchor_commit: Option<String>,
    /// HEAD commit at write time.
    #[arg(long = "head-commit")]
    pub head_commit: Option<String>,
    /// Parent event id for threading.
    #[arg(long = "parent-event-id")]
    pub parent_event_id: Option<String>,
    /// Intent event id this verdict resolves.
    #[arg(long = "resolves-intent-event-id")]
    pub resolves_intent_event_id: Option<String>,
    /// Comma-separated documents also mutated by this event, each a key, `[[key]]` or 16-hex id.
    #[arg(long = "also-mutates")]
    pub also_mutates: Option<String>,
    /// External signal source URI (must be paired with --source-kind).
    #[arg(long = "source-uri")]
    pub source_uri: Option<String>,
    /// External signal source kind (must be paired with --source-uri).
    #[arg(long = "source-kind")]
    pub source_kind: Option<String>,
    #[command(flatten)]
    pub common: CommonOpts,
}

async fn run_create(args: CreateArgs) -> Result<()> {
    let common = args.common.clone();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let tool_args = build_create_tool_args(&args)?;
    let _lock = crate::cli::write_lock::take(&ctx, "doc event create").await?;
    let v = event_create_call(&ctx, tool_args).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

/// The MCP shape of `doc(action="event_create")`: `{id, event: {kind, payload, ..}}`, so the event
/// kind never shares a key with the document `kind` (`flatten_event_args`, `artifact.rs`).
/// `Artifact::call` validates nothing, and `event_create::Args` refuses unknown fields, so the
/// shape is built here and pinned by a test.
fn build_create_tool_args(args: &CreateArgs) -> Result<Value> {
    use anyhow::Context;
    let mut event = serde_json::Map::new();
    event.insert("kind".into(), Value::String(args.kind.clone()));
    // event_create::call requires `payload` as an object. Default to `{}`
    // when omitted (validation will reject if the kind needs fields).
    let payload_value: Value = if let Some(p) = &args.payload {
        let raw = crate::cli::read_at_or_stdin(p)?;
        serde_json::from_str(&raw).context("--payload is not valid JSON")?
    } else {
        Value::Object(serde_json::Map::new())
    };
    event.insert("payload".into(), payload_value);
    if let Some(a) = &args.author {
        event.insert("author".into(), Value::String(a.clone()));
    }
    if let Some(c) = &args.anchor_commit {
        event.insert("anchor_commit".into(), Value::String(c.clone()));
    }
    if let Some(c) = &args.head_commit {
        event.insert("head_commit".into(), Value::String(c.clone()));
    }
    if let Some(p) = &args.parent_event_id {
        event.insert("parent_event_id".into(), Value::String(p.clone()));
    }
    if let Some(p) = &args.resolves_intent_event_id {
        event.insert("resolves_intent_event_id".into(), Value::String(p.clone()));
    }
    if let Some(m) = &args.also_mutates {
        let list: Vec<Value> = m
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| Value::String(s.trim().into()))
            .collect();
        event.insert("also_mutates".into(), Value::Array(list));
    }
    match (&args.source_uri, &args.source_kind) {
        (Some(uri), Some(kind)) => {
            event.insert(
                "source".into(),
                serde_json::json!({
                    "uri": uri,
                    "kind": kind,
                }),
            );
        }
        (None, None) => {}
        _ => {
            return Err(anyhow::anyhow!(
                "--source-uri and --source-kind must be passed together"
            ));
        }
    }
    let mut tool_args = serde_json::Map::new();
    tool_args.insert("id".into(), Value::String(args.artifact_id.clone()));
    tool_args.insert("event".into(), Value::Object(event));
    Ok(Value::Object(tool_args))
}

/// The write itself, after the lock: `doc(action="event_create")` through the dispatcher, which
/// stamps `doc.event_create`. A seam so a test can run it against an in-memory catalog
/// (`run_create` opens an on-disk one).
async fn event_create_call(
    ctx: &crate::librarian::tools::ToolContext,
    tool_args: Value,
) -> Result<Value> {
    crate::cli::doc::via_artifact(ctx, "event_create", tool_args).await
}

#[cfg(test)]
mod tests {
    use super::*;

    // `event_create_call` goes through `Artifact::call`, which stamps `doc.<action>` into
    // `audit_ctx`; the MCP action is `event_create`, so the exact verb is `doc.event_create`.
    // See the same test family in `src/cli/doc.rs`. The id is 16-hex so `resolve_doc_refs`
    // returns it without a catalog lookup (a key or any other text needs an active project and
    // is refused before the stamp: that case is pinned in `tests/cli_doc.rs`).
    #[tokio::test]
    async fn event_create_stamps_the_same_audit_verb_as_the_mcp_path() {
        let cat = crate::librarian::catalog::Catalog::open_in_memory().unwrap();
        let ctx = crate::librarian::tools::TestToolContextBuilder::new(cat).build();
        let verb = |ctx: &crate::librarian::tools::ToolContext| -> Option<String> {
            ctx.catalog
                .lock()
                .conn
                .query_row("SELECT verb FROM audit_ctx", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(verb(&ctx), None, "control: nothing stamped yet");
        let _ = event_create_call(
            &ctx,
            serde_json::json!({"id": "0123456789abcdef", "event": {"kind": "note", "payload": {}}}),
        )
        .await;
        assert_eq!(verb(&ctx).as_deref(), Some("doc.event_create"));
    }

    fn create_args() -> CreateArgs {
        CreateArgs {
            artifact_id: "0123456789abcdef".into(),
            kind: "note".into(),
            payload: Some(r#"{"text":"x"}"#.into()),
            author: Some("me".into()),
            anchor_commit: Some("abc".into()),
            head_commit: Some("def".into()),
            parent_event_id: Some("p1".into()),
            resolves_intent_event_id: Some("i1".into()),
            also_mutates: Some("aaaaaaaaaaaaaaaa, bbbbbbbbbbbbbbbb".into()),
            source_uri: Some("https://example.test/x".into()),
            source_kind: Some("url".into()),
            common: CommonOpts::default(),
        }
    }

    // `Artifact::call` validates nothing and `event_create::Args` is `deny_unknown_fields`, so
    // the CLI must send the MCP shape: the document id beside an `event` object that holds the
    // event's own fields. The old direct call sent `artifact_id` and a flat `kind`.
    #[test]
    fn event_create_sends_the_mcp_shape() {
        let v = build_create_tool_args(&create_args()).unwrap();
        assert_eq!(
            v,
            serde_json::json!({
                "id": "0123456789abcdef",
                "event": {
                    "kind": "note",
                    "payload": {"text": "x"},
                    "author": "me",
                    "anchor_commit": "abc",
                    "head_commit": "def",
                    "parent_event_id": "p1",
                    "resolves_intent_event_id": "i1",
                    "also_mutates": ["aaaaaaaaaaaaaaaa", "bbbbbbbbbbbbbbbb"],
                    "source": {"uri": "https://example.test/x", "kind": "url"},
                },
            })
        );
        // The shape the dispatcher's own flattener turns into `event_create::Args`.
        let mut with_action = v.clone();
        with_action["action"] = serde_json::json!("event_create");
        crate::librarian::tools::artifact::preflight(&with_action)
            .expect("the dispatcher accepts the CLI's event_create input");
    }

    #[test]
    fn event_create_refuses_a_lone_source_flag() {
        let mut a = create_args();
        a.source_kind = None;
        let err = build_create_tool_args(&a).unwrap_err();
        assert!(
            format!("{err:#}").contains("--source-uri and --source-kind must be passed together")
        );
    }
}
