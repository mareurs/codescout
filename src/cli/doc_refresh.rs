//! `codescout doc refresh <verb>` — gather / list-stale.
//!
//! Both verbs are read-only: `list-stale` scans for augmented artifacts
//! whose last refresh is older than a threshold; `gather` collects the
//! augmentation context for one artifact without writing the body.

use anyhow::Result;
use clap::{Args, Subcommand};
use serde_json::Value;

use crate::cli::{open_ctx, CommonOpts};

#[derive(Debug, Subcommand)]
pub enum Verb {
    /// List augmented artifacts whose last refresh is older than threshold_hours.
    #[command(name = "list-stale")]
    ListStale(ListStaleArgs),
    /// Gather augmentation context for an artifact (collect — does NOT write).
    Gather(GatherArgs),
}

#[derive(Debug, Args)]
pub struct ListStaleArgs {
    /// Hours since last refresh to consider stale (default 24).
    #[arg(long = "threshold-hours")]
    pub threshold_hours: Option<i64>,
    /// project|repo|umbrella|all
    #[arg(long)]
    pub scope: Option<String>,
    /// Max results.
    #[arg(long)]
    pub limit: Option<usize>,
    #[command(flatten)]
    pub common: CommonOpts,
}

pub async fn dispatch(verb: Verb) -> Result<()> {
    match verb {
        Verb::ListStale(args) => run_list_stale(args).await,
        Verb::Gather(args) => run_gather(args).await,
    }
}

async fn run_list_stale(args: ListStaleArgs) -> Result<()> {
    let common = args.common.clone();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    let mut tool_args = serde_json::Map::new();
    // `refresh_stale::call` deserialises Args directly (no `action` discriminant)
    // — mirrors the dispatcher in `artifact_refresh::call` for `list_stale`.
    if let Some(t) = args.threshold_hours {
        tool_args.insert("threshold_hours".into(), Value::Number(t.into()));
    }
    if let Some(s) = &args.scope {
        tool_args.insert("scope".into(), Value::String(s.clone()));
    }
    if let Some(l) = args.limit {
        tool_args.insert("limit".into(), Value::Number(l.into()));
    }
    let v = crate::librarian::tools::refresh_stale::call(&ctx, Value::Object(tool_args)).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}

#[derive(Debug, Args)]
pub struct GatherArgs {
    /// Artifact id to gather context for.
    pub id: String,
    #[command(flatten)]
    pub common: CommonOpts,
}

async fn run_gather(args: GatherArgs) -> Result<()> {
    let common = args.common.clone();
    let output = common.output();
    let ctx = open_ctx(&common).await?;
    // `doc(action="gather")` reads `id` (a key resolves there); the dispatcher adds the action.
    let tool_args = serde_json::json!({
        "id": args.id,
    });
    let v = crate::cli::doc::via_artifact(&ctx, "gather", tool_args).await?;
    crate::cli::format::print(&v, &output)?;
    Ok(())
}
