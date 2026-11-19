//! Which memory topics the refresh prompt tells the agent to read.
//!
//! The prompt being rewritten has about 30 lines: entry points, key abstractions, search tips,
//! a navigation strategy and project rules. Four topics feed those sections. A store of dated
//! session close-outs holds dozens more that feed none of them, and a read line for each cost the
//! agent one call per topic. Ledger entry A-103 of `albert-feedback`.

/// The topics that feed the sections of the system prompt.
const CORE: [&str; 4] = ["project-overview", "architecture", "conventions", "gotchas"];

/// The `memory(action="read")` lines for the refresh prompt.
///
/// When the store holds at least one core topic, only the core topics that exist get a line, and a
/// last line names how many topics were left out and how to list them. When the store holds none,
/// every topic gets a line: the names are unknown to us, so nothing may be dropped. The prompt
/// being rewritten (`system-prompt`) is never an input.
pub(super) fn memory_read_lines(topics: &[String]) -> String {
    let candidates: Vec<&String> = topics
        .iter()
        .filter(|t| t.as_str() != "system-prompt")
        .collect();
    let core: Vec<&String> = CORE
        .iter()
        .filter_map(|name| candidates.iter().copied().find(|t| t.as_str() == *name))
        .collect();
    let (chosen, left_out) = if core.is_empty() {
        (candidates.clone(), 0)
    } else {
        let left_out = candidates.len() - core.len();
        (core, left_out)
    };
    let mut lines: Vec<String> = chosen
        .iter()
        .map(|t| format!("  - memory(action=\"read\", topic=\"{t}\")"))
        .collect();
    if left_out > 0 {
        lines.push(format!(
            "  - {left_out} other topic(s) exist and are not listed: read one only if it names an \
             entry point you need (memory(action=\"list\") shows them)"
        ));
    }
    lines.join("\n")
}
