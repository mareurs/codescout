//! `codescout concept-replay` — a hidden calibration command. Reads one JSONL event per stdin
//! line (a grep the agent ran, with the hits it showed), runs the concept detector and, for a
//! non-vetoed event at or above `--search-min-score` (or a forced one), the semantic search; writes
//! one JSONL verdict per input line, in order. The output carries the raw detector score, so the
//! probe applies its threshold and floor grid offline. A line that cannot be read yields
//! `{"id", "error"}` and the run goes on. It never opens `usage.db`.
//!
//! Input: `{"id", "source": "mcp_grep"|"run_command", "input": {..tool input..},
//! "hits": {"lines": N, "files": [..]}|null, "force_search": bool}`. The `piped` flag of a parsed
//! command is not interpreted here: the hits come from the line.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Args;
use serde_json::{json, Value};

use crate::concept_search::attach::{attach, Policy};
use crate::concept_search::detect::{GrepHits, DETECTOR_VERSION};
use crate::concept_search::parse::{pending_from_command, pending_from_grep_input, Pending};

#[derive(Debug, Args)]
pub struct ConceptReplayArgs {
    /// Project root (defaults to the current directory).
    #[arg(long)]
    pub project: Option<PathBuf>,

    /// Search every non-vetoed event scoring at least this (plus every forced one).
    #[arg(long, default_value_t = 0.0)]
    pub search_min_score: f32,
}

/// The id of a line, when it is readable as a string.
fn id_of(v: &Value) -> Value {
    match v.get("id") {
        Some(id @ Value::String(_)) => id.clone(),
        _ => Value::Null,
    }
}

fn error_line(id: Value, msg: impl std::fmt::Display) -> Value {
    json!({ "id": id, "error": msg.to_string() })
}

/// The pending grep of one input line, `Ok(None)` when the parser does not take it.
fn pending_of(v: &Value, root: &std::path::Path) -> Result<Option<Pending>, String> {
    let source = v.get("source").and_then(Value::as_str).unwrap_or_default();
    let input = v.get("input").unwrap_or(&Value::Null);
    match source {
        "mcp_grep" => Ok(pending_from_grep_input(input, Some(root))),
        "run_command" => {
            let command = input
                .get("command")
                .and_then(Value::as_str)
                .ok_or("run_command input has no string `command`")?;
            Ok(pending_from_command(command, Some(root)))
        }
        other => Err(format!(
            "unknown source {other:?}: expected \"mcp_grep\" or \"run_command\""
        )),
    }
}

async fn replay_line(
    line: &str,
    root: &std::path::Path,
    ctx: &crate::tools::ToolContext,
    min_score: f32,
) -> Value {
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return error_line(Value::Null, format!("invalid JSON: {e}")),
    };
    let id = id_of(&v);
    let pending = match pending_of(&v, root) {
        Ok(Some(p)) => p,
        Ok(None) => return json!({ "id": id, "parsed": false }),
        Err(e) => return error_line(id, e),
    };
    let hits: Option<GrepHits> = match v.get("hits") {
        None | Some(Value::Null) => None,
        Some(h) => match serde_json::from_value::<GrepHitsIn>(h.clone()) {
            Ok(h) => Some(GrepHits {
                lines: h.lines,
                files: h.files,
            }),
            Err(e) => return error_line(id, format!("invalid hits: {e}")),
        },
    };
    let policy = Policy {
        enabled: true,
        emit_block: false,
        threshold: min_score,
        floor: 0.0,
        force_search: v
            .get("force_search")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    let (d, _) = attach(ctx, pending.complete(hits), &policy).await;
    json!({
        "id": id,
        "detector_version": DETECTOR_VERSION,
        "parsed": true,
        "source": d.source,
        "pattern": d.pattern,
        "scope": d.scope,
        "score": d.verdict.score,
        "vetoed": d.verdict.vetoed,
        "signals": d.verdict.signals,
        "reason": d.verdict.reason,
        "query": d.verdict.query,
        "outcome": d.outcome,
        "error": d.error,
        "hits": d.attached,
        "search_ms": d.search_ms,
    })
}

#[derive(serde::Deserialize)]
struct GrepHitsIn {
    lines: usize,
    #[serde(default)]
    files: Vec<String>,
}

pub async fn run(args: ConceptReplayArgs) -> Result<()> {
    let root = match args.project {
        Some(p) => p,
        None => std::env::current_dir().context("reading the current directory")?,
    };
    let root = std::fs::canonicalize(&root)
        .with_context(|| format!("project directory {}", root.display()))?;
    let agent = crate::agent::Agent::new(Some(root.clone())).await?;
    let ctx = crate::tools::ToolContext {
        agent,
        lsp: crate::lsp::LspManager::new_arc(),
        output_buffer: Arc::new(crate::tools::output_buffer::OutputBuffer::new(20)),
        progress: None,
        peer: None,
        section_coverage: Arc::new(std::sync::Mutex::new(
            crate::tools::section_coverage::SectionCoverage::new(),
        )),
        guide_hints_emitted: Arc::new(parking_lot::Mutex::new(Default::default())),
        workspace_override: None,
    };
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.context("reading stdin")?;
        let v = replay_line(&line, &root, &ctx, args.search_min_score).await;
        if writeln!(out, "{v}").and_then(|()| out.flush()).is_err() {
            break; // the reader went away
        }
    }
    Ok(())
}
