//! The project map: a short, fixed-shape orientation text rendered from a repository's
//! memory topics and box collections. Pure on its input; the sources are gathered elsewhere.
//!
//! The rule is the one in `docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md`
//! ("The map"): one row per question, at most [`MAP_MAX_ROWS`] rows, at most [`MAP_BUDGET`]
//! characters. `scripts/evals/onboarding-map-find-test/make_map.py` is the reference rendering.

/// Maximum length of the rendered text, in characters.
pub const MAP_BUDGET: usize = 500;
/// Maximum number of rows (the header line is not a row).
pub const MAP_MAX_ROWS: usize = 8;

const HEADER: &str = "Project map (read before searching):";
const LAST_ROW: &str = "anything else to record: codescout box add";

/// Memory topics shown by name, in order: (row label, topic).
const MEMORY_ROWS: [(&str, &str); 6] = [
    ("commands", "development-commands"),
    ("traps", "gotchas"),
    ("architecture", "architecture"),
    ("conventions", "conventions"),
    ("glossary", "domain-glossary"),
    ("overview", "project-overview"),
];

/// One box collection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoxRow {
    /// Full address, for example `quality/bugs`.
    pub address: String,
    /// The last path part, for example `bugs`.
    pub key: String,
    /// The `template:` key of the collection readme, when it has one.
    pub template: Option<String>,
}

/// Everything `render` reads.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MapSources {
    /// Names of the memory topics that exist.
    pub memories: Vec<String>,
    /// Every box collection, in address order.
    pub boxes: Vec<BoxRow>,
    /// Entry points and build command, from the project files.
    pub entry_points: Option<String>,
}

/// The collection that answers one question: a template match or a key match, the one
/// called `preferred` first, else the first by address.
fn pick<'a>(
    boxes: &'a [BoxRow],
    template: Option<&str>,
    keys: &[&str],
    preferred: &str,
) -> Option<&'a BoxRow> {
    let matches = |b: &&BoxRow| {
        template.is_some_and(|t| b.template.as_deref() == Some(t)) || keys.contains(&b.key.as_str())
    };
    boxes
        .iter()
        .filter(matches)
        .find(|b| b.key == preferred)
        .or_else(|| boxes.iter().find(matches))
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn assemble(rows: &[String]) -> String {
    let mut text = String::from(HEADER);
    for r in rows {
        text.push_str("\n- ");
        text.push_str(r);
    }
    text
}

/// Render the map. When the rows exceed the budget they are dropped from the least to the
/// most important: box rows from the end, the `N more collections` row, the project row,
/// memory rows from the end. The last row is always present and `N more` stays accurate.
pub fn render(src: &MapSources) -> String {
    let mut memory: Vec<String> = Vec::new();
    for (label, topic) in MEMORY_ROWS {
        if src.memories.iter().any(|m| m == topic) {
            memory.push(format!("{label}: memory {topic}"));
        }
    }
    let mut other: Vec<&str> = src
        .memories
        .iter()
        .map(String::as_str)
        .filter(|m| !MEMORY_ROWS.iter().any(|(_, t)| t == m))
        .collect();
    other.sort_unstable();
    other.dedup();
    if !other.is_empty() {
        memory.push(format!(
            "{} more topics: memory(action=\"list\")",
            other.len()
        ));
    }

    let candidates = [
        (
            "bugs",
            pick(&src.boxes, Some("issues"), &["bugs", "issues"], "bugs"),
        ),
        ("decisions", pick(&src.boxes, Some("adr"), &["adr"], "adr")),
        (
            "frictions",
            pick(&src.boxes, None, &["frictions"], "frictions"),
        ),
    ];
    let mut picked: Vec<(&str, &BoxRow)> = Vec::new();
    for (label, hit) in candidates {
        if let Some(b) = hit {
            if !picked.iter().any(|(_, p)| p.address == b.address) {
                picked.push((label, b));
            }
        }
    }
    let total = src.boxes.len();
    let project = src
        .entry_points
        .as_deref()
        .map(one_line)
        .filter(|s| !s.is_empty())
        .map(|s| format!("entry points: {s}"));

    let mut show_more = true;
    let mut show_project = project.is_some();
    loop {
        let mut rows = memory.clone();
        rows.extend(
            picked
                .iter()
                .map(|(l, b)| format!("{l}: codescout box {}", b.address)),
        );
        let rest = total - picked.len();
        if show_more && rest > 0 {
            rows.push(format!("{rest} more collections: codescout box"));
        }
        if show_project {
            rows.extend(project.clone());
        }
        rows.push(LAST_ROW.to_string());
        let text = assemble(&rows);
        if rows.len() <= MAP_MAX_ROWS && text.chars().count() <= MAP_BUDGET {
            return text;
        }
        if picked.pop().is_some() {
        } else if show_more {
            show_more = false;
        } else if show_project {
            show_project = false;
        } else if memory.pop().is_none() {
            return assemble(&[LAST_ROW.to_string()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(address: &str, template: Option<&str>) -> BoxRow {
        BoxRow {
            address: address.to_string(),
            key: address.rsplit('/').next().unwrap().to_string(),
            template: template.map(str::to_string),
        }
    }

    fn mem(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn renders_the_reference_text_for_this_repository_shape() {
        let mut boxes = vec![
            b("knowledge/adr", Some("adr")),
            b("quality/bugs", None),
            b("quality/frictions", None),
        ];
        boxes.extend((0..37).map(|i| b(&format!("misc/c{i}"), None)));
        let src = MapSources {
            memories: mem(&["development-commands", "gotchas"]),
            boxes,
            entry_points: None,
        };
        let expected = "Project map (read before searching):\n\
- commands: memory development-commands\n\
- traps: memory gotchas\n\
- bugs: codescout box quality/bugs\n\
- decisions: codescout box knowledge/adr\n\
- frictions: codescout box quality/frictions\n\
- 37 more collections: codescout box\n\
- anything else to record: codescout box add";
        assert_eq!(render(&src), expected);
    }

    #[test]
    fn memory_rows_follow_the_fixed_order() {
        let src = MapSources {
            memories: mem(&[
                "project-overview",
                "domain-glossary",
                "conventions",
                "architecture",
                "gotchas",
                "development-commands",
            ]),
            ..Default::default()
        };
        let text = render(&src);
        let labels: Vec<&str> = text
            .lines()
            .skip(1)
            .map(|l| l.trim_start_matches("- ").split(':').next().unwrap())
            .collect();
        assert_eq!(
            labels,
            [
                "commands",
                "traps",
                "architecture",
                "conventions",
                "glossary",
                "overview",
                "anything else to record"
            ]
        );
    }

    #[test]
    fn unknown_topics_collapse_into_one_row() {
        let src = MapSources {
            memories: mem(&["gotchas", "zeta", "alpha", "alpha"]),
            ..Default::default()
        };
        let text = render(&src);
        assert!(
            text.contains("\n- 2 more topics: memory(action=\"list\")"),
            "{text}"
        );
        assert!(!text.contains("zeta"), "{text}");
    }

    #[test]
    fn an_empty_repository_renders_only_the_last_row() {
        assert_eq!(
            render(&MapSources::default()),
            "Project map (read before searching):\n- anything else to record: codescout box add"
        );
    }

    #[test]
    fn text_never_exceeds_500_characters_and_8_rows() {
        let mut boxes = vec![
            b("a/bugs", Some("issues")),
            b("a/adr", Some("adr")),
            b("a/frictions", None),
        ];
        boxes.extend((0..197).map(|i| b(&format!("long-box-name/collection-number-{i}"), None)));
        let src = MapSources {
            memories: (0..30).map(|i| format!("topic-{i}")).collect(),
            boxes,
            entry_points: Some("src/main.rs; cargo build ".repeat(20)),
        };
        let text = render(&src);
        assert!(
            text.chars().count() <= MAP_BUDGET,
            "{}",
            text.chars().count()
        );
        assert!(text.lines().count() - 1 <= MAP_MAX_ROWS, "{text}");
        assert!(text.ends_with("- anything else to record: codescout box add"));
    }

    #[test]
    fn dropped_box_rows_keep_the_more_row_accurate() {
        let long = "x".repeat(150);
        let src = MapSources {
            memories: mem(&["development-commands", "gotchas"]),
            boxes: vec![
                b(&format!("{long}/bugs"), Some("issues")),
                b(&format!("{long}/adr"), Some("adr")),
                b(&format!("{long}/frictions"), None),
            ],
            entry_points: None,
        };
        let text = render(&src);
        assert!(text.chars().count() <= MAP_BUDGET);
        let shown = text
            .lines()
            .filter(|l| {
                l.contains(": codescout box ")
                    && !l.contains("more collections")
                    && !l.contains("anything else")
            })
            .count();
        let more: usize = text
            .lines()
            .find(|l| l.contains("more collections"))
            .and_then(|l| l.trim_start_matches("- ").split(' ').next())
            .map_or(0, |n| n.parse().unwrap());
        assert_eq!(shown + more, 3, "{text}");
    }

    #[test]
    fn row_text_is_one_line_each() {
        let src = MapSources {
            memories: mem(&["gotchas"]),
            boxes: vec![b("a/bugs", Some("issues"))],
            entry_points: Some("src/main.rs\n  cargo build\n".to_string()),
        };
        let text = render(&src);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], HEADER);
        assert!(lines[1..].iter().all(|l| l.starts_with("- ")), "{text}");
        assert!(
            text.contains("- entry points: src/main.rs cargo build\n"),
            "{text}"
        );
    }
}
