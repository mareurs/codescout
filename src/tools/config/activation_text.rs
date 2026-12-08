//! The text an agent reads for `workspace(action="activate")`.
//!
//! The activation value stays a JSON object for the code that reads it; this module is its
//! inline wire form. JSON syntax was about half of the response, and no program parses it.

use serde_json::Value;

/// The first word of an activation's text. The server finds an activation by it, so that the
/// `## Project Status (details)` block does not repeat what the response holds.
pub(crate) const ACTIVATION_HEAD: &str = "activated ";

/// The keys `activation_text` renders itself, or leaves out on purpose.
const KNOWN: &[&str] = &[
    "status",
    "project",
    "project_root",
    "read_only",
    "startup_project",
    "languages",
    "index",
    "memories",
    "memory_namespaces",
    "moved",
    "workspace",
    "hint",
    "project_hints",
    "worktree",
    "security_profile",
    "auto_registered_libs",
    "repo_name_unconfirmed",
    "repo_name_error",
    "legacy_semantic_index",
    "concurrent_activation_warning",
    // `call_content` carries these itself: the guide as a block of its own, the notices as a
    // prefix of the text.
    "_guide_hint",
    "_workspace_notice",
    "corrections",
];

/// Render an activation value as text. A key this function does not know is written as
/// `key: <json>`, so a new field cannot disappear without a trace.
pub(super) fn activation_text(result: &Value) -> String {
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let mode = if result["read_only"].as_bool().unwrap_or(false) {
        "ro"
    } else {
        "rw"
    };
    let mut lines = vec![format!(
        "{ACTIVATION_HEAD}{} ({mode}) at {} · moved: {}",
        text(&result["project"]),
        text(&result["project_root"]),
        text(&result["moved"]),
    )];

    if let Some(w) = result["concurrent_activation_warning"].as_str() {
        lines.push(format!("⚠ concurrent_activation_warning: {w}"));
    }
    if let Some(note) = result.get("repo_name_unconfirmed") {
        lines.push(format!(
            "⚠ repo_name_unconfirmed: {} ({})",
            text(&note["instruction"]),
            text(&note["action"]),
        ));
    }
    if let Some(e) = result["repo_name_error"].as_str() {
        lines.push(format!("⚠ repo_name_error: {e}"));
    }
    if let Some(index) = result.get("index") {
        lines.push(index_line(index));
    }
    if let Some(projects) = result["workspace"].as_array() {
        let named: Vec<String> = projects
            .iter()
            .map(|p| {
                let on = list(&p["depends_on"]);
                let on = if on.is_empty() {
                    on
                } else {
                    format!(", depends on {on}")
                };
                format!("{} ({}{on})", text(&p["id"]), text(&p["root"]))
            })
            .collect();
        lines.push(format!("projects: {}", named.join(", ")));
    }
    let languages = list(&result["languages"]);
    if !languages.is_empty() {
        lines.push(format!("languages: {languages}"));
    }
    // The SessionStart hook already listed the topics of the project the server started with.
    if !result["startup_project"].as_bool().unwrap_or(false) {
        lines.push(memories_line(result));
    }
    if let Some(profile) = result["security_profile"].as_str() {
        lines.push(format!("security_profile: {profile}"));
    }
    if let Some(libs) = result.get("auto_registered_libs") {
        let without = libs["without_source"].as_u64().unwrap_or(0);
        let without = if without > 0 {
            format!(" ({without} without source)")
        } else {
            String::new()
        };
        lines.push(format!(
            "auto-registered libs: {}{without}",
            libs["count"].as_u64().unwrap_or(0)
        ));
    }
    if let Some(hints) = result.get("project_hints") {
        lines.push(not_onboarded_line(hints));
    }
    if let Some(tree) = result.get("worktree") {
        lines.push(format!(
            "linked worktree of {}: {}",
            text(&tree["main_root"]),
            text(&tree["memories_are_this_checkouts"]),
        ));
        if let Some(h) = tree["topology_hint"].as_str() {
            lines.push(h.to_string());
        }
    }
    if let Some(legacy) = result.get("legacy_semantic_index") {
        lines.push(format!(
            "legacy index {}: {}",
            text(&legacy["path"]),
            text(&legacy["hint"]),
        ));
    }
    if let Some(h) = result["hint"].as_str() {
        lines.push(h.to_string());
    }
    for (key, value) in result.as_object().into_iter().flatten() {
        if !KNOWN.contains(&key.as_str()) {
            match value.as_str() {
                Some(s) => lines.push(format!("{key}: {s}")),
                None => lines.push(format!("{key}: {value}")),
            }
        }
    }
    lines.join("\n")
}

/// The strings of a JSON array, comma-separated.
fn list(value: &Value) -> String {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `index: <status>`, with the distance when behind and the remedy when there is one. The two
/// commit ids stay out: `workspace(action='status')` holds them.
fn index_line(index: &Value) -> String {
    let status = index["status"].as_str().unwrap_or("unknown");
    let behind = match index["behind_commits"].as_u64() {
        Some(1) => " by 1 commit".to_string(),
        Some(n) if n > 1 => format!(" by {n} commits"),
        _ => String::new(),
    };
    let remedy = if status == "behind" {
        " — run codescout index".to_string()
    } else {
        index["hint"]
            .as_str()
            .map(|h| format!(" — {h}"))
            .unwrap_or_default()
    };
    format!("index: {status}{behind}{remedy}")
}

fn memories_line(result: &Value) -> String {
    let topics = list(&result["memories"]);
    let folders: Vec<String> = result["memory_namespaces"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(name, count)| format!("{name}/ {count}"))
        .collect();
    match (topics.is_empty(), folders.is_empty()) {
        (true, true) => "memories: none".to_string(),
        (_, true) => format!("memories: {topics}"),
        _ => format!("memories: {topics} (+ {})", folders.join(", ")),
    }
}

/// The manifest-derived hints of a project with no `onboarding` memory.
fn not_onboarded_line(hints: &Value) -> String {
    let mut found: Vec<String> = ["primary_language", "manifest"]
        .iter()
        .filter_map(|k| hints[*k].as_str().map(str::to_string))
        .collect();
    let entries = list(&hints["entry_points"]);
    if !entries.is_empty() {
        found.push(format!("entry points {entries}"));
    }
    let mut line = "not onboarded".to_string();
    if !found.is_empty() {
        line.push_str(&format!(": {}", found.join(", ")));
    }
    if hints["language_scan_partial"].as_bool() == Some(true) {
        line.push_str(" (partial language scan)");
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn home() -> Value {
        json!({
            "status": "ok",
            "project": "demo",
            "project_root": "/w/demo",
            "read_only": false,
            "startup_project": true,
            "languages": ["python", "rust"],
            "index": {"status": "behind", "behind_commits": 6, "last_indexed_commit": "aaaa",
                      "head_commit": "bbbb", "hint": "Index is behind HEAD; run codescout index to catch up."},
            "memories": ["architecture", "gotchas"],
            "memory_namespaces": {"research": 4},
            "moved": "every caller",
            "workspace": [
                {"id": "demo", "root": ".", "languages": ["rust"], "depends_on": []},
                {"id": "web", "root": "web", "languages": ["typescript"], "depends_on": ["demo"]},
            ],
            "_guide_hint": "First call this session for topic 'x'."
        })
    }

    #[test]
    fn the_startup_project_is_a_few_lines_without_the_memory_names() {
        assert_eq!(
            activation_text(&home()),
            "activated demo (rw) at /w/demo · moved: every caller\n\
             index: behind by 6 commits — run codescout index\n\
             projects: demo (.), web (web, depends on demo)\n\
             languages: python, rust"
        );
    }

    /// The SessionStart hook lists the topics of the project the server started with; for
    /// another project nothing else does.
    #[test]
    fn another_project_lists_its_memory_topics_and_the_way_back() {
        let mut v = home();
        v["startup_project"] = json!(false);
        v["hint"] = json!("Switched project (read-write) — remember to go back.");

        let text = activation_text(&v);

        assert!(
            text.contains("\nmemories: architecture, gotchas (+ research/ 4)"),
            "{text}"
        );
        assert!(text.contains("\nSwitched project (read-write)"), "{text}");
    }

    #[test]
    fn every_conditional_field_reaches_the_text() {
        let mut v = home();
        v["concurrent_activation_warning"] = json!("another caller moved it");
        v["security_profile"] = json!("root");
        v["auto_registered_libs"] = json!({"count": 12, "without_source": 3});
        v["project_hints"] = json!({"primary_language": "rust", "manifest": "Cargo.toml",
            "entry_points": ["src/main.rs"], "onboarded": false, "language_scan_partial": true});
        v["worktree"] = json!({"main_root": "/w/main", "memories_are_this_checkouts": "3 topics",
            "topology": "inferred", "topology_hint": "auto-detected"});
        v["repo_name_unconfirmed"] = json!({"suggested": "demo", "action": "codescout onboard --repo-name demo",
            "instruction": "Ask the user to confirm the repo name."});
        v["legacy_semantic_index"] = json!({"path": "/w/demo/old.db", "hint": "Run it."});
        v["some_later_field"] = json!({"n": 1});

        let text = activation_text(&v);

        for needle in [
            "⚠ concurrent_activation_warning: another caller moved it",
            "security_profile: root",
            "auto-registered libs: 12 (3 without source)",
            "not onboarded: rust, Cargo.toml, entry points src/main.rs (partial language scan)",
            "linked worktree of /w/main: 3 topics",
            "auto-detected",
            "⚠ repo_name_unconfirmed: Ask the user to confirm the repo name. (codescout onboard --repo-name demo)",
            "legacy index /w/demo/old.db: Run it.",
            "some_later_field: {\"n\":1}",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
        }
        assert!(!text.contains("_guide_hint"), "{text}");
    }
}
