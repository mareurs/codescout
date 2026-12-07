//! Codescout's own prose, cut to the tools that a server serves.
//!
//! A server started with `--only-tool` or `--exclude-tool` withholds some tools. Its instructions,
//! status lines and auto-delivered guides are written for the full set, so a unit of that prose
//! that names a withheld tool sends the agent to a tool it does not have. [`withhold_prose`] drops
//! each such unit. With no tool withheld it returns its input unchanged, so a server that serves
//! every tool sends the same bytes as before.

/// Phrases that name a tool only to forbid it. A prohibition does not send the agent to the tool,
/// and the contrast is the part of its line that works: `Who calls X → references(symbol, path) —
/// NOT grep` is the routing line the model follows (`quickref_does_not_carry_the_refuted_call_graph_routing`).
/// So these mentions do not make a unit depend on the tool they name.
const PROHIBITIONS: &[&str] = &["NOT grep"];

/// The kind of one unit of prose. A unit is dropped or kept whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Blank,
    /// An HTML comment line: a marker such as `<!-- auto-injected get_guide('x') -->`. Never
    /// dropped on its own, because it is not an instruction.
    Comment,
    /// A `#` heading, with its level.
    Heading(usize),
    /// A list item with its indented continuation lines, or a paragraph of consecutive lines.
    Block,
    /// A table row, or one line inside a fenced code block.
    Line,
    /// A ``` fence line.
    Fence,
}

struct Unit<'a> {
    text: String,
    lines: Vec<&'a str>,
    kind: Kind,
}

/// Drop every unit of `text` that names a tool in `withheld`, as a whole word, outside the
/// [`PROHIBITIONS`]. A heading that names one drops its whole section; a heading whose section
/// held prose and holds none after the cut is dropped too.
pub fn withhold_prose(text: &str, withheld: &[String]) -> String {
    if withheld.is_empty() {
        return text.to_string();
    }
    let units = units_of(text);
    let n = units.len();
    let names = |u: &Unit| withheld.iter().any(|tool| names_tool(&u.text, tool));

    let mut keep: Vec<bool> = units
        .iter()
        .map(|u| match u.kind {
            Kind::Blank | Kind::Comment | Kind::Fence | Kind::Heading(_) => true,
            Kind::Block | Kind::Line => !names(u),
        })
        .collect();

    // The end (exclusive) of the section a heading at `i` opens.
    let section_end = |i: usize, level: usize| {
        (i + 1..n)
            .find(|&j| matches!(units[j].kind, Kind::Heading(l) if l <= level))
            .unwrap_or(n)
    };
    for i in 0..n {
        if let Kind::Heading(level) = units[i].kind {
            if names(&units[i]) {
                keep[i..section_end(i, level)].fill(false);
            }
        }
    }
    // Deepest headings first, so a sub-heading dropped for an empty section empties its parent.
    let is_prose = |j: usize| matches!(units[j].kind, Kind::Block | Kind::Line | Kind::Heading(_));
    for i in (0..n).rev() {
        if let Kind::Heading(level) = units[i].kind {
            let body = i + 1..section_end(i, level);
            let had_prose = body.clone().any(&is_prose);
            let has_prose = body.clone().any(|j| keep[j] && is_prose(j));
            if had_prose && !has_prose {
                keep[i..body.end].fill(false);
            }
        }
    }

    if keep.iter().all(|k| *k) {
        return text.to_string();
    }
    let mut out: Vec<&Unit> = Vec::new();
    let mut dropped_since_last = false;
    for (unit, kept) in units.iter().zip(&keep) {
        if !kept {
            dropped_since_last = true;
            continue;
        }
        // A cut leaves two blank units side by side, or a blank at the head; keep none extra.
        // Blank runs of the source stay.
        if unit.kind == Kind::Blank
            && dropped_since_last
            && out.last().is_none_or(|u| u.kind == Kind::Blank)
        {
            continue;
        }
        // A fence that closes right after its opening line held only dropped lines.
        if unit.kind == Kind::Fence
            && dropped_since_last
            && out.last().is_some_and(|u| u.kind == Kind::Fence)
        {
            out.pop();
            dropped_since_last = true;
            continue;
        }
        dropped_since_last = false;
        out.push(unit);
    }
    // A cut that reaches the end leaves the blank lines before it at the tail; the caller joins
    // the next segment with its own. Blank lines that end the source after a kept unit stay.
    if dropped_since_last {
        while out.last().is_some_and(|u| u.kind == Kind::Blank) {
            out.pop();
        }
    }
    out.iter().flat_map(|u| u.lines.iter().copied()).collect()
}

/// Drop sentences naming a tool in `withheld` from a single short hint/note string, keeping
/// explanatory sentences that name no withheld tool. Returns an empty string when every
/// sentence named a withheld tool.
pub fn withhold_hint_text(text: &str, withheld: &[String]) -> String {
    if withheld.is_empty() {
        return text.to_string();
    }
    let mut kept = Vec::new();
    for line in text.lines() {
        let mut line_kept = Vec::new();
        let parts: Vec<&str> = line.split(". ").collect();
        for (i, part) in parts.iter().enumerate() {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let sentence = if i + 1 < parts.len() {
                format!("{trimmed}.")
            } else {
                trimmed.to_string()
            };
            if !withheld.iter().any(|tool| names_tool(&sentence, tool)) {
                line_kept.push(sentence);
            }
        }
        if !line_kept.is_empty() {
            kept.push(line_kept.join(" "));
        }
    }
    kept.join("\n")
}

/// Filter codescout's own indented state lines (`  Hint: `, `  Warning: `, `  Note: `) in a
/// compact-text tool response so they do not direct the caller to a tool in `withheld`, while
/// leaving all non-state lines (result rows, code, file content) untouched.
pub fn withhold_compact_state_lines(text: &str, withheld: &[String]) -> String {
    if withheld.is_empty() {
        return text.to_string();
    }
    let prefixes = ["  Hint: ", "  Warning: ", "  Note: "];
    let mut changed = false;
    let mut out_lines: Vec<String> = Vec::new();
    let had_trailing_newline = text.ends_with('\n');
    for line in text.lines() {
        if let Some(prefix) = prefixes.iter().find(|p| line.starts_with(*p)) {
            let body = &line[prefix.len()..];
            let cut = withhold_hint_text(body, withheld);
            if cut != body {
                changed = true;
                if cut.is_empty() {
                    // Drop the emptied state line and any single blank separator line right above it.
                    if out_lines.last().is_some_and(|l| l.is_empty()) {
                        out_lines.pop();
                    }
                    continue;
                }
                out_lines.push(format!("{prefix}{cut}"));
                continue;
            }
        }
        out_lines.push(line.to_string());
    }
    if !changed {
        return text.to_string();
    }
    let mut joined = out_lines.join("\n");
    if had_trailing_newline {
        joined.push('\n');
    }
    joined
}

/// Whether `text` holds a line that is neither blank nor an HTML comment: false for a block that
/// [`withhold_prose`] cut down to its markers.
pub fn holds_prose(text: &str) -> bool {
    text.lines().any(|line| {
        let t = line.trim();
        !t.is_empty() && !t.starts_with("<!--")
    })
}

fn units_of(text: &str) -> Vec<Unit<'_>> {
    let mut units: Vec<Unit> = Vec::new();
    let mut in_fence = false;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        let t = bare.trim_start();
        let indented = bare.len() != t.len();
        let kind = if t.starts_with("```") {
            in_fence = !in_fence;
            Kind::Fence
        } else if in_fence {
            Kind::Line
        } else if t.is_empty() {
            Kind::Blank
        } else if t.starts_with("<!--") {
            Kind::Comment
        } else if !indented && t.starts_with('#') {
            let level = t.chars().take_while(|c| *c == '#').count();
            if t[level..].starts_with(' ') {
                Kind::Heading(level)
            } else {
                Kind::Block
            }
        } else if t.starts_with('|') {
            Kind::Line
        } else {
            let continues = units.last().is_some_and(|u| u.kind == Kind::Block)
                && (indented || !starts_list_item(t));
            if continues {
                let last = units.last_mut().expect("checked above");
                last.text.push_str(bare);
                last.text.push('\n');
                last.lines.push(line);
                continue;
            }
            Kind::Block
        };
        units.push(Unit {
            text: format!("{bare}\n"),
            lines: vec![line],
            kind,
        });
    }
    units
}

fn starts_list_item(t: &str) -> bool {
    if ["- ", "* ", "+ "].iter().any(|m| t.starts_with(m)) {
        return true;
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") "))
}

/// Whether `text` names `tool` as a whole word outside the [`PROHIBITIONS`].
fn names_tool(text: &str, tool: &str) -> bool {
    let mut masked = text.to_string();
    for phrase in PROHIBITIONS {
        masked = masked.replace(phrase, "");
    }
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    masked.match_indices(tool).any(|(at, _)| {
        let before = masked[..at].chars().next_back();
        let after = masked[at + tool.len()..].chars().next();
        !before.is_some_and(is_word) && !after.is_some_and(is_word)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn nothing_withheld_returns_the_input_unchanged() {
        let text = "a\n\n- b `memory`\n";
        assert_eq!(withhold_prose(text, &[]), text);
    }

    #[test]
    fn a_list_item_goes_with_its_continuation_lines() {
        let text = "1. use read_file\n   on imports.\n2. use symbols\n";
        assert_eq!(withhold_prose(text, &w(&["read_file"])), "2. use symbols\n");
    }

    #[test]
    fn a_name_inside_a_longer_identifier_is_not_a_mention() {
        let text = "- symbol_at(path)\n- symbols(path)\n";
        assert_eq!(
            withhold_prose(text, &w(&["symbols"])),
            "- symbol_at(path)\n"
        );
    }

    #[test]
    fn a_prohibition_does_not_make_its_line_depend_on_the_tool() {
        let text = "- Who calls X → references(symbol, path) — NOT grep\n- Exact → grep(p)\n";
        assert_eq!(
            withhold_prose(text, &w(&["grep"])),
            "- Who calls X → references(symbol, path) — NOT grep\n"
        );
    }

    #[test]
    fn every_prohibition_is_a_phrase_of_the_static_instructions() {
        for phrase in PROHIBITIONS {
            assert!(
                crate::prompts::SERVER_INSTRUCTIONS.contains(phrase),
                "`{phrase}` is in PROHIBITIONS but not in the server instructions: remove it"
            );
        }
    }

    #[test]
    fn a_heading_whose_section_empties_goes_too() {
        let text = "## Keep\n\n- symbols\n\n## Deeper guidance\n\nA → get_guide(\"box\").\nB → get_guide(\"scribe\").\n";
        assert_eq!(
            withhold_prose(text, &w(&["get_guide"])),
            "## Keep\n\n- symbols\n"
        );
    }

    #[test]
    fn a_heading_that_names_a_withheld_tool_drops_its_section() {
        let text = "## `memory` topics\n\n- a\n\n## Other\n\n- b\n";
        assert_eq!(withhold_prose(text, &w(&["memory"])), "## Other\n\n- b\n");
    }

    #[test]
    fn comment_markers_stay_and_a_block_of_only_markers_holds_no_prose() {
        let text = "\n<!-- auto-injected get_guide('x') -->\nLoad `memory(action=\"list\")`.\n<!-- end auto-injected get_guide('x') -->\n";
        let cut = withhold_prose(text, &w(&["memory", "get_guide"]));
        assert_eq!(
            cut,
            "\n<!-- auto-injected get_guide('x') -->\n<!-- end auto-injected get_guide('x') -->\n"
        );
        assert!(!holds_prose(&cut));
        assert!(holds_prose(text));
    }

    #[test]
    fn a_code_line_goes_alone_and_an_emptied_fence_goes_whole() {
        let text = "Query:\n\n```\ngrep P @cmd_a\nread_file(\"@tool_x\")\n```\n\n```\ngrep Q @cmd_b\n```\n\nEnd.\n";
        assert_eq!(
            withhold_prose(text, &w(&["grep"])),
            "Query:\n\n```\nread_file(\"@tool_x\")\n```\n\nEnd.\n"
        );
    }

    #[test]
    fn a_cut_that_reaches_the_end_leaves_no_blank_tail() {
        assert_eq!(
            withhold_prose("- a\n\n- memory\n", &w(&["memory"])),
            "- a\n"
        );
        // Blank lines that end the source after a kept unit stay.
        assert_eq!(
            withhold_prose("- memory\n- a\n\n", &w(&["memory"])),
            "- a\n\n"
        );
    }

    #[test]
    fn a_wrapped_paragraph_goes_whole() {
        let text = "Run the index\nbefore a search.\n\nKeep.\n";
        assert_eq!(withhold_prose(text, &w(&["index"])), "Keep.\n");
    }

    #[test]
    fn withhold_hint_text_keeps_explanation_and_drops_withheld_directive() {
        let hint = "No chunks are indexed under project id `agno`, and no project of this \
                    workspace holds any, so nothing could match. Run index(action=\"build\").";
        assert_eq!(
            withhold_hint_text(hint, &w(&["index"])),
            "No chunks are indexed under project id `agno`, and no project of this \
             workspace holds any, so nothing could match."
        );
        assert_eq!(
            withhold_hint_text(
                "Run index(action=\"build\") here to index them.",
                &w(&["index"])
            ),
            ""
        );
    }

    #[test]
    fn withhold_compact_state_lines_cuts_only_state_lines_and_keeps_result_rows() {
        let text = "0 results\n\n  Hint: No chunks indexed. Run index(action=\"build\").\n";
        assert_eq!(
            withhold_compact_state_lines(text, &w(&["index"])),
            "0 results\n\n  Hint: No chunks indexed.\n"
        );
        let emptied = "0 results\n\n  Hint: Run index(action=\"build\").";
        assert_eq!(
            withhold_compact_state_lines(emptied, &w(&["index"])),
            "0 results"
        );
        let with_code = "1 result\n  src/index.rs:10  fn index() {}";
        assert_eq!(
            withhold_compact_state_lines(with_code, &w(&["index"])),
            with_code
        );
    }
}
