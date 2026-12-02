//! Parse Claude Code `.jsonl` session records into typed turns.

use super::{Speaker, Turn};
use std::path::PathBuf;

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
    let flag = |k: &str| v.get(k).and_then(|b| b.as_bool()) == Some(true);
    if flag("isCompactSummary") {
        return None;
    }
    let speaker = match v.get("type").and_then(|t| t.as_str())? {
        "user" => {
            if flag("isMeta") {
                return None;
            }
            // Newer transcripts mark the origin of a prompt; only a human typed it.
            if let Some(kind) = v
                .get("origin")
                .and_then(|o| o.get("kind"))
                .and_then(|k| k.as_str())
            {
                if kind != "human" {
                    return None;
                }
            }
            Speaker::Operator
        }
        "assistant" => {
            if flag("isApiErrorMessage") {
                return None;
            }
            Speaker::Agent
        }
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
    // Shape guard: the header written from these must round-trip through `parse_header`.
    let uuid = field("uuid");
    let timestamp = field("timestamp");
    let hex = |c: char| matches!(c, '0'..='9' | 'a'..='f');
    if uuid.chars().count() < 8
        || !uuid.chars().take(8).all(hex)
        || !uuid.chars().all(|c| hex(c) || c == '-')
        || timestamp.chars().count() < 19
    {
        return None;
    }
    Some(Turn {
        uuid,
        timestamp,
        speaker,
        cwd: field("cwd"),
        git_branch: field("gitBranch"),
        text,
    })
}

/// One Claude Code session file found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub profile: String,
    pub project: String,
    pub session_id: String,
    pub path: PathBuf,
}

/// Which sources a sync extracts. Explicit filters use the vocabulary of `search`.
#[derive(Debug, Clone, Default)]
pub struct SourceFilter {
    /// Exact config directory name.
    pub profile: Option<String>,
    /// Case-sensitive substring of the project directory name.
    pub project: Option<String>,
    /// Prefix of the session id.
    pub session: Option<String>,
    /// Also extract automated runs.
    pub all: bool,
}

/// An automated run: cwd under `/tmp` or under a `.cache` directory.
pub fn is_noise_project(project: &str) -> bool {
    project.starts_with("-tmp-") || project.contains("--cache-")
}

impl SourceFilter {
    /// Whether the explicit filters accept `s`.
    pub fn selects(&self, s: &SourceFile) -> bool {
        self.profile.as_deref().is_none_or(|p| s.profile == p)
            && self
                .project
                .as_deref()
                .is_none_or(|p| s.project.contains(p))
            && self
                .session
                .as_deref()
                .is_none_or(|p| s.session_id.starts_with(p))
    }

    /// Whether the noise rule drops `s`; `--all` and an explicit project filter turn it off.
    pub fn excludes_noise(&self, s: &SourceFile) -> bool {
        !self.all && self.project.is_none() && is_noise_project(&s.project)
    }
}

/// Find `*.jsonl` files directly inside each project directory of the
/// given `.../projects` roots, sorted by path. The profile is the name of the
/// root's parent directory. A root that cannot be read yields nothing.
pub fn discover(roots: &[PathBuf]) -> Vec<SourceFile> {
    let mut found = Vec::new();
    for root in roots {
        let profile = root
            .parent()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let Ok(projects) = std::fs::read_dir(root) else {
            continue;
        };
        for project in projects.flatten() {
            let pdir = project.path();
            if !pdir.is_dir() {
                continue;
            }
            let project_name = project.file_name().to_string_lossy().into_owned();
            let Ok(files) = std::fs::read_dir(&pdir) else {
                continue;
            };
            for f in files.flatten() {
                let path = f.path();
                if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                    continue;
                }
                let Some(stem) = path.file_stem() else {
                    continue;
                };
                found.push(SourceFile {
                    profile: profile.clone(),
                    project: project_name.clone(),
                    session_id: stem.to_string_lossy().into_owned(),
                    path,
                });
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_record_with_an_empty_or_short_uuid_or_timestamp_is_dropped() {
        let rec = |uuid: &str, ts: &str| {
            format!(
                r#"{{"type":"assistant","uuid":"{uuid}","timestamp":"{ts}","message":{{"content":"a long enough typed answer here"}}}}"#
            )
        };
        let good_ts = "2026-12-01T21:03:48.268Z";
        assert!(parse_record(&rec("0123abcd-4567", good_ts)).is_some());
        assert!(parse_record(&rec("", good_ts)).is_none());
        assert!(parse_record(&rec("0123abc", good_ts)).is_none());
        assert!(parse_record(&rec("0123ABCD-4567", good_ts)).is_none());
        assert!(parse_record(&rec("0123abcd", "")).is_none());
        assert!(parse_record(&rec("0123abcd", "2026-12-01T21:03")).is_none());
    }

    #[test]
    fn is_noise_project_matches_tmp_and_cache_names_only() {
        for n in [
            "-tmp-claude-1000-x",
            "-home-marius--cache-cc-tmp-x",
            "-tmp-prompt-test-ab12cd34",
        ] {
            assert!(is_noise_project(n), "{n}");
        }
        for n in [
            "-home-marius-tmp",
            "-home-marius-work-claude-codescout",
            "-home-marius-cache-notes",
        ] {
            assert!(!is_noise_project(n), "{n}");
        }
    }

    #[test]
    fn source_filter_selects_by_profile_project_and_session() {
        let s = SourceFile {
            profile: ".claude-albert".into(),
            project: "-home-m-work-codescout".into(),
            session_id: "abcd1234-0000".into(),
            path: PathBuf::new(),
        };
        let f = |p: Option<&str>, j: Option<&str>, i: Option<&str>| SourceFilter {
            profile: p.map(Into::into),
            project: j.map(Into::into),
            session: i.map(Into::into),
            all: false,
        };
        assert!(f(None, None, None).selects(&s));
        assert!(f(Some(".claude-albert"), None, None).selects(&s));
        assert!(!f(Some(".claude"), None, None).selects(&s));
        assert!(f(None, Some("work-code"), None).selects(&s));
        assert!(!f(None, Some("Work-code"), None).selects(&s));
        assert!(f(None, None, Some("abcd")).selects(&s));
        assert!(!f(None, None, Some("1234")).selects(&s));
    }

    fn rec(kind: &str, content: serde_json::Value) -> String {
        json!({"type": kind, "uuid": "0a1b2c3d-1111", "timestamp": "2026-12-01T10:00:00.000Z",
               "cwd": "/w", "gitBranch": "main", "isSidechain": false,
               "message": {"content": content}})
        .to_string()
    }

    #[test]
    fn a_typed_user_string_becomes_an_operator_turn() {
        let t = parse_record(&rec("user", json!("please fix the failing build now"))).unwrap();
        assert_eq!(t.speaker, Speaker::Operator);
        assert_eq!(t.uuid, "0a1b2c3d-1111");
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

    fn with(kind: &str, content: &str, key: &str, val: serde_json::Value) -> String {
        let mut r: serde_json::Value = serde_json::from_str(&rec(kind, json!(content))).unwrap();
        r[key] = val;
        r.to_string()
    }

    const LONG: &str = "a long enough typed prompt text";

    #[test]
    fn a_human_origin_string_turn_is_kept() {
        let line = with("user", LONG, "origin", json!({"kind": "human"}));
        assert_eq!(parse_record(&line).unwrap().text, LONG);
    }

    #[test]
    fn peer_and_task_notification_origins_are_dropped() {
        for kind in ["peer", "task-notification"] {
            let line = with("user", LONG, "origin", json!({"kind": kind}));
            assert!(parse_record(&line).is_none(), "{kind}");
        }
    }

    #[test]
    fn a_record_without_origin_follows_the_old_heuristics() {
        assert!(parse_record(&rec("user", json!(LONG))).is_some());
        assert!(parse_record(&rec("user", json!("short"))).is_none());
    }

    #[test]
    fn compact_summary_meta_and_api_error_records_are_dropped() {
        let l = with("user", LONG, "isCompactSummary", json!(true));
        assert!(parse_record(&l).is_none());
        let l = with("user", LONG, "isMeta", json!(true));
        assert!(parse_record(&l).is_none());
        let l = with("assistant", LONG, "isApiErrorMessage", json!(true));
        assert!(parse_record(&l).is_none());
        // the same records without the flag are kept
        assert!(parse_record(&rec("assistant", json!(LONG))).is_some());
    }

    #[test]
    fn a_malformed_line_returns_none() {
        assert!(parse_record("{not json").is_none());
        assert!(parse_record("").is_none());
        assert!(parse_record(r#"{"type":"summary"}"#).is_none());
    }

    #[test]
    fn discover_finds_sources_under_projects_directories_sorted() {
        let tmp = tempfile::tempdir().unwrap();
        let root_b = tmp.path().join(".claude-b").join("projects");
        let root_a = tmp.path().join(".claude").join("projects");
        std::fs::create_dir_all(root_b.join("-p2")).unwrap();
        std::fs::create_dir_all(root_a.join("-p1").join("nested")).unwrap();
        std::fs::write(root_b.join("-p2").join("s2.jsonl"), "").unwrap();
        std::fs::write(root_a.join("-p1").join("s1.jsonl"), "").unwrap();
        std::fs::write(root_a.join("-p1").join("notes.txt"), "").unwrap();
        std::fs::write(root_a.join("-p1").join("nested").join("deep.jsonl"), "").unwrap();
        std::fs::write(root_a.join("loose.jsonl"), "").unwrap();
        let missing = tmp.path().join("gone").join("projects");
        let found = discover(&[root_b.clone(), root_a.clone(), missing]);
        let got: Vec<(String, String, String)> = found
            .iter()
            .map(|s| (s.profile.clone(), s.project.clone(), s.session_id.clone()))
            .collect();
        assert_eq!(
            got,
            vec![
                (".claude".into(), "-p1".into(), "s1".into()),
                (".claude-b".into(), "-p2".into(), "s2".into()),
            ]
        );
        assert_eq!(found[0].path, root_a.join("-p1").join("s1.jsonl"));
    }
}
