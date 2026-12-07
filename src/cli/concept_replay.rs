//! `codescout concept-replay` — a hidden calibration command. Reads one JSONL event per stdin
//! line (a grep the agent ran, with the hits it showed), runs the concept detector and, for a
//! non-vetoed event at or above `--search-min-score` (or a forced one), the semantic search; writes
//! one JSONL verdict per input line, in order. The output carries the raw detector score, so the
//! probe applies its threshold and floor grid offline. A line that cannot be read yields
//! `{"id", "error"}` and the run goes on. It never opens `usage.db`.
//!
//! Input: `{"id", "source": "mcp_grep"|"run_command", "input": {..tool input..},
//! "hits": {"lines": N, "files": [..]}|null, "force_search": bool}`. The `stdout_not_matches`
//! flag of a parsed command is not interpreted here: the hits come from the line.

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use clap::Args;
use serde_json::{json, Value};

use crate::concept_search::attach::{attach, Policy};
use crate::concept_search::detect::{GrepEvent, GrepHits, Scope, Source, DETECTOR_VERSION};
use crate::concept_search::parse::{
    lenient_bool, pending_from_command, pending_from_grep_input, Pending,
};

#[derive(Debug, Args)]
pub struct ConceptReplayArgs {
    /// Project root (defaults to the current directory).
    #[arg(long)]
    pub project: Option<PathBuf>,

    /// Search every non-vetoed event scoring at least this (plus every forced one).
    #[arg(long, default_value_t = 0.0)]
    pub search_min_score: f32,
}

/// The id of a line: a string as is, a number stringified, anything else null.
fn id_of(v: &Value) -> Value {
    match v.get("id") {
        Some(id @ Value::String(_)) => id.clone(),
        Some(Value::Number(n)) => Value::String(n.to_string()),
        _ => Value::Null,
    }
}

fn error_line(id: Value, msg: impl std::fmt::Display) -> Value {
    json!({ "id": id, "detector_version": DETECTOR_VERSION, "error": msg.to_string() })
}

/// After a timed-out search the search keeps running in the background (and a `busy` outcome
/// means earlier ones still do); the next search waits this long so it does not compete with them.
const SETTLE_AFTER_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);

/// One throwaway search through the attach path, so the cold embedder and index load does not
/// land on the first replayed event. Its result, an error included, is ignored.
async fn warm_up(ctx: &crate::tools::ToolContext) {
    let event = GrepEvent {
        source: Source::McpGrep,
        pattern: "warm up".to_string(),
        ignore_case: false,
        fixed_string: false,
        pipe_alternates: true,
        scope: Scope::Project,
        hits: None,
    };
    let policy = Policy {
        enabled: true,
        search_served: true,
        emit_block: false,
        threshold: 0.0,
        floor: 0.0,
        force_search: true,
    };
    let _ = attach(ctx, event, &policy).await;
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
        Ok(None) => {
            return json!({ "id": id, "detector_version": DETECTOR_VERSION, "parsed": false })
        }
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
        search_served: true,
        emit_block: false,
        threshold: min_score,
        floor: 0.0,
        force_search: lenient_bool(v.get("force_search")),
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
    warm_up(&ctx).await;
    let mut stdin = std::io::stdin().lock();
    let mut buf = Vec::new();
    let mut settle = false;
    loop {
        buf.clear();
        if stdin.read_until(b'\n', &mut buf).context("reading stdin")? == 0 {
            break;
        }
        // Bytes that are not UTF-8 become U+FFFD; the JSON parse then decides.
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\n', '\r']);
        if settle {
            tokio::time::sleep(SETTLE_AFTER_TIMEOUT).await;
        }
        let v = replay_line(line, &root, &ctx, args.search_min_score).await;
        settle = v["outcome"] == "timeout" || v["outcome"] == "busy";
        // Lock per write, never across an await.
        let mut out = std::io::stdout().lock();
        if writeln!(out, "{v}").and_then(|()| out.flush()).is_err() {
            break; // the reader went away
        }
    }
    Ok(())
}
