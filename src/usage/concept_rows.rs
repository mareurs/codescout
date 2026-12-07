//! The fifth task-local sink: the concept-search decision of one tool call.
//!
//! Same shape as `deliveries`: `UsageRecorder::record_content` scopes it around the call's
//! future, drains it inside the scope, and `write_content` turns the value into one
//! `concept_searches` row linked to the call's `tool_calls.id`. Deliberately not a
//! `ToolContext` field (see `deliveries::DELIVERY_SINK`), so it holds only while no
//! `tokio::spawn` separates `record_content` from the code that calls [`record`].

use crate::concept_search::Decision;
use std::cell::RefCell;

/// The most files of the grep's own hits kept in `grep_files_json`.
// cap-class: NOT_A_CAP — bounds the file list stored in a usage row; grep_hit_files keeps the real count and no result is shortened
const GREP_FILES_CAP: usize = 50;

tokio::task_local! {
    /// Scoped around exactly one tool call's future; `None` means no decision was made.
    pub(crate) static CONCEPT_SINK: RefCell<Option<Decision>>;
}

/// Replace the sink's value: only the last decision of a call is kept, so a call that
/// records twice writes one row. Outside a scope it does nothing, so a test that calls a
/// tool directly must not panic.
pub(crate) fn record(decision: Decision) {
    let _ = CONCEPT_SINK.try_with(|sink| *sink.borrow_mut() = Some(decision));
}

/// The text a serde-tagged unit enum serializes to, `None` when it is not a string.
fn serde_str<T: serde::Serialize>(v: &T) -> Option<String> {
    match serde_json::to_value(v).ok()? {
        serde_json::Value::String(s) => Some(s),
        _ => None,
    }
}

/// Insert the row for `d`, linked to `tool_call_id`.
pub(crate) fn row_written(
    conn: &rusqlite::Connection,
    d: &Decision,
    tool_call_id: i64,
) -> rusqlite::Result<()> {
    let source = serde_str(&d.source).unwrap_or_default();
    // `Scope` is adjacently tagged: `{"kind": "...", "path": ...}`.
    let scope = serde_json::to_value(&d.scope)
        .ok()
        .and_then(|v| v.get("kind").and_then(|k| k.as_str().map(str::to_string)))
        .unwrap_or_default();
    let outcome = serde_str(&d.outcome).unwrap_or_default();
    let signals_json = serde_json::to_string(&d.verdict.signals).unwrap_or_else(|_| "[]".into());
    let grep_files_json = d.hits_in.as_ref().map(|h| {
        let capped: Vec<&String> = h.files.iter().take(GREP_FILES_CAP).collect();
        serde_json::to_string(&capped).unwrap_or_else(|_| "[]".into())
    });
    let hits_json = if d.attached.is_empty() {
        None
    } else {
        serde_json::to_string(&d.attached).ok()
    };
    // Spec §4: the derived query is stored for a row that searched (fired, or forced), NULL
    // for one that only scored.
    let query = (d.fired || d.search_ms.is_some())
        .then_some(d.verdict.query.as_deref())
        .flatten();
    conn.execute(
        "INSERT INTO concept_searches (tool_call_id, source, detector_version, pattern, query, \
         scope, score, fired, signals_json, reason, grep_hit_lines, grep_hit_files, \
         grep_files_json, outcome, error, hits_json, attached_bytes, search_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        rusqlite::params![
            tool_call_id,
            source,
            crate::concept_search::DETECTOR_VERSION,
            d.pattern,
            query,
            scope,
            f64::from(d.verdict.score),
            d.fired,
            signals_json,
            d.verdict.reason,
            d.hits_in.as_ref().map(|h| h.lines as i64),
            d.hits_in.as_ref().map(|h| h.files.len() as i64),
            grep_files_json,
            outcome,
            d.error,
            hits_json,
            d.attached_bytes as i64,
            d.search_ms.map(|m| m as i64),
        ],
    )?;
    Ok(())
}
