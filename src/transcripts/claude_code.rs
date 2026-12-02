//! Parse Claude Code `.jsonl` session records into typed turns.

use super::{Speaker, Turn};

/// Turns shorter than this (after stripping and trimming) are dropped.
const MIN_CHARS: usize = 20;

/// Remove every `open_prefix ... close_prefix ...>` block. An unclosed
/// opening tag is left in place.
fn strip_blocks(text: &str, open_prefix: &str, close_prefix: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(open_prefix) {
        let after_open = start + open_prefix.len();
        let end = rest[after_open..].find(close_prefix).and_then(|c| {
            let close_at = after_open + c + close_prefix.len();
            rest[close_at..].find('>').map(|g| close_at + g + 1)
        });
        match end {
            Some(end) => {
                out.push_str(&rest[..start]);
                rest = &rest[end..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// Strip system reminders, pasted content and local-command blocks.
pub fn strip_noise(text: &str) -> String {
    let s = strip_blocks(text, "<system-reminder>", "</system-reminder");
    let s = strip_blocks(&s, "<pasted_content", "</pasted_content");
    strip_blocks(&s, "<local-command-", "</local-command-")
}

/// Parse one transcript line into a turn; `None` for anything that is not
/// typed text (sidechains, tool traffic, noise-only or short turns, bad JSON).
pub fn parse_record(line: &str) -> Option<Turn> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    if v.get("isSidechain").and_then(|b| b.as_bool()) == Some(true) {
        return None;
    }
    let speaker = match v.get("type").and_then(|t| t.as_str())? {
        "user" => Speaker::Operator,
        "assistant" => Speaker::Agent,
        _ => return None,
    };
    let content = v.get("message")?.get("content")?;
    let raw = match content {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
            .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    let text = strip_noise(&raw).trim().to_string();
    if text.chars().count() < MIN_CHARS {
        return None;
    }
    let field = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    Some(Turn {
        uuid: field("uuid"),
        timestamp: field("timestamp"),
        speaker,
        cwd: field("cwd"),
        git_branch: field("gitBranch"),
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rec(kind: &str, content: serde_json::Value) -> String {
        json!({"type": kind, "uuid": "u1", "timestamp": "2026-12-01T10:00:00.000Z",
               "cwd": "/w", "gitBranch": "main", "isSidechain": false,
               "message": {"content": content}})
        .to_string()
    }

    #[test]
    fn a_typed_user_string_becomes_an_operator_turn() {
        let t = parse_record(&rec("user", json!("please fix the failing build now"))).unwrap();
        assert_eq!(t.speaker, Speaker::Operator);
        assert_eq!(t.uuid, "u1");
        assert_eq!(t.timestamp, "2026-12-01T10:00:00.000Z");
        assert_eq!(t.cwd, "/w");
        assert_eq!(t.git_branch, "main");
        assert_eq!(t.text, "please fix the failing build now");
    }

    #[test]
    fn an_assistant_text_block_becomes_an_agent_turn() {
        let c = json!([{"type": "text", "text": "I will fix the build by editing the lockfile."}]);
        let t = parse_record(&rec("assistant", c)).unwrap();
        assert_eq!(t.speaker, Speaker::Agent);
        assert_eq!(t.speaker.as_str(), "agent");
        assert!(t.text.starts_with("I will fix"));
    }

    #[test]
    fn tool_results_tool_calls_and_sidechains_are_dropped() {
        let result = json!([{"type": "tool_result", "tool_use_id": "x",
            "content": "a very long tool output that is more than twenty chars"}]);
        assert!(parse_record(&rec("user", result)).is_none());
        let call = json!([{"type": "tool_use", "id": "x", "name": "Bash",
            "input": {"command": "cargo build --workspace --all-targets"}}]);
        assert!(parse_record(&rec("assistant", call)).is_none());
        let mut side: serde_json::Value =
            serde_json::from_str(&rec("user", json!("a long enough sidechain prompt text")))
                .unwrap();
        side["isSidechain"] = json!(true);
        assert!(parse_record(&side.to_string()).is_none());
    }

    #[test]
    fn system_reminders_pasted_content_and_local_commands_are_stripped() {
        let only = "<system-reminder>some long reminder text here</system-reminder>\
<pasted_content_ab12>a big paste of text that is long</pasted_content_ab12>\
<local-command-stdout>output of a local command</local-command-stdout>";
        assert_eq!(strip_noise(only), "");
        assert!(parse_record(&rec("user", json!(only))).is_none());
        let mixed = format!(
            "<system-reminder>noise noise</system-reminder>explain the cache design please{only}"
        );
        let t = parse_record(&rec("user", json!(mixed))).unwrap();
        assert_eq!(t.text, "explain the cache design please");
    }

    #[test]
    fn a_turn_under_20_characters_is_dropped() {
        assert!(parse_record(&rec("user", json!("short one"))).is_none());
        assert!(parse_record(&rec("user", json!("exactly twenty chars"))).is_some());
        assert!(parse_record(&rec("user", json!("nineteen chars here"))).is_none());
    }

    #[test]
    fn a_malformed_line_returns_none() {
        assert!(parse_record("{not json").is_none());
        assert!(parse_record("").is_none());
        assert!(parse_record(r#"{"type":"summary"}"#).is_none());
    }
}
