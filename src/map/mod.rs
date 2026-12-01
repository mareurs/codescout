//! The project map: a short, fixed-shape orientation text rendered from a repository's
//! memory topics and box collections. Pure on its input; the sources are gathered elsewhere.
//!
//! The rule is the one in `docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md`
//! ("The map"): one row per question, at most [`MAP_MAX_ROWS`] rows, at most [`MAP_BUDGET`]
//! characters. `scripts/evals/onboarding-map-find-test/make_map.py` is the reference rendering.

pub mod gather;

/// Maximum length of the rendered text, in characters.
// cap-class: RESULT_CAP map.budget — probed
pub const MAP_BUDGET: usize = 500;
/// Maximum number of rows (the header line is not a row).
// cap-class: RESULT_CAP map.rows — probed
pub const MAP_MAX_ROWS: usize = 8;

/// The first line of a rendered map.
pub const MAP_HEADER: &str = "Project map (read before searching):";
const LAST_ROW: &str = "anything else to record: codescout box add";
/// The last row of a repository with no root ledger, where `codescout box add` refuses.
const NO_LEDGER_ROW: &str = "boxes: run codescout box; it says how to make the root ledger";

/// Memory rows shown by name; the rest fold into one `N more topics` row.
// cap-class: RESULT_CAP map.memory_rows — probed
const MEMORY_CAP: usize = 3;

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
    /// Full address, for example `quality/bugs`. `render` prints it verbatim inside a row and
    /// relies on `gather` having validated it: it comes from `collection_addresses`, whose
    /// segments are `[a-z0-9]+(-[a-z0-9]+)*`, so it holds no whitespace and no backtick.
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
    /// Whether the root ledger exists: `codescout box add` works only then.
    pub root_ledger: bool,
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
    let mut text = String::from(MAP_HEADER);
    for r in rows {
        text.push_str("\n- ");
        text.push_str(r);
    }
    text
}

/// Render the map. At most [`MEMORY_CAP`] memory rows show (the first existing topics of the
/// fixed list); every other topic folds into one `N more topics` row. When the rows exceed
/// the budget they drop in this order: the project row (whole, never truncated), then box rows
/// from the end. The header and the last row never drop.
///
/// A dropped box row is counted in `N more collections`. The project row is the one row dropped
/// without a count: it is optional and no caller supplies it today. A named memory row never drops at
/// these bounds: with every box row and the project row gone, the three named rows, `N more
/// topics`, `N more collections` and the last row are six rows and well under the budget (pinned
/// by `memory_rows_fit_when_every_other_row_has_dropped`).
pub fn render(src: &MapSources) -> String {
    let mut topics: Vec<&str> = src.memories.iter().map(String::as_str).collect();
    topics.sort_unstable();
    topics.dedup();
    let fixed: Vec<(&str, &str)> = MEMORY_ROWS
        .iter()
        .copied()
        .filter(|(_, t)| topics.contains(t))
        .take(MEMORY_CAP)
        .collect();
    let mut memory: Vec<String> = fixed
        .iter()
        .map(|(label, topic)| format!("{label}: memory {topic}"))
        .collect();
    let folded = topics.len() - fixed.len();
    if folded > 0 {
        memory.push(format!("{folded} more topics: memory(action=\"list\")"));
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
    debug_assert!(
        src.boxes
            .iter()
            .all(|b| !b.address.contains(|c: char| c.is_whitespace() || c == '`')),
        "a box address holds whitespace or a backtick"
    );
    let total = src.boxes.len();
    let mut project = src
        .entry_points
        .as_deref()
        .map(one_line)
        .filter(|s| !s.is_empty())
        .map(|s| format!("entry points: {s}"));

    let last_row = if src.root_ledger {
        LAST_ROW
    } else {
        NO_LEDGER_ROW
    };
    loop {
        let mut rows = memory.clone();
        rows.extend(
            picked
                .iter()
                .map(|(l, b)| format!("{l}: codescout box {}", b.address)),
        );
        let rest = total - picked.len();
        if rest > 0 {
            rows.push(format!("{rest} more collections: codescout box"));
        }
        rows.extend(project.clone());
        rows.push(last_row.to_string());
        let text = assemble(&rows);
        if rows.len() <= MAP_MAX_ROWS && text.chars().count() <= MAP_BUDGET {
            return text;
        }
        if project.take().is_some() || picked.pop().is_some() {
            continue;
        }
        // Unreachable at these bounds (see above): a memory row is never dropped, since one
        // dropped without a count would hide a topic. Header and last row only is the safe answer.
        debug_assert!(false, "memory rows alone exceed the map bounds: {text}");
        return assemble(&[last_row.to_string()]);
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

    /// Sources of a repository with the root ledger and nothing else.
    fn ledger() -> MapSources {
        MapSources {
            root_ledger: true,
            ..Default::default()
        }
    }

    fn mem(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    // Goldens: the output of `scripts/evals/onboarding-map-find-test/make_map.py` on the tree
    // a test describes, byte for byte, with `MapSources` as the same tree in plain data. To
    // build a tree: `touch <tree>/.codescout/memories/<topic>.md` for each memory topic, and
    // for each collection write `<tree>/docs/boxes/<box>/<coll>/readme.md` as `---`, an optional
    // `template: <t>` line, `---` (a folder without a readme is no collection). The root ledger
    // is the collection `runtime/runtime`: a tree that holds it is a `root_ledger: true` tree,
    // and `MapSources.boxes` then lists `b("runtime/runtime", None)` too.

    // This repository's shape, with the root ledger. Tree a: the 6 fixed topics and 22 others
    // (`o0`..`o21`); collections `knowledge/adr` (`template: adr`), `misc/c0`..`misc/c36`,
    // `quality/bugs`, `quality/frictions`, `runtime/runtime`.
    // python3 scripts/evals/onboarding-map-find-test/make_map.py <tree a>
    #[test]
    fn matches_make_map_py_on_this_repository_shape() {
        let mut memories = mem(&[
            "development-commands",
            "gotchas",
            "architecture",
            "conventions",
            "domain-glossary",
            "project-overview",
        ]);
        memories.extend((0..22).map(|i| format!("o{i}")));
        let mut boxes = vec![b("knowledge/adr", Some("adr"))];
        boxes.extend((0..37).map(|i| b(&format!("misc/c{i}"), None)));
        boxes.push(b("quality/bugs", None));
        boxes.push(b("quality/frictions", None));
        boxes.push(b("runtime/runtime", None));
        let src = MapSources {
            memories,
            boxes,
            entry_points: None,
            root_ledger: true,
        };
        let golden = "Project map (read before searching):\n\
- commands: memory development-commands\n\
- traps: memory gotchas\n\
- architecture: memory architecture\n\
- 25 more topics: memory(action=\"list\")\n\
- bugs: codescout box quality/bugs\n\
- decisions: codescout box knowledge/adr\n\
- 39 more collections: codescout box\n\
- anything else to record: codescout box add";
        assert_eq!(render(&src), golden);
    }

    // A tree with the root ledger and nothing else. Tree b: the one collection `runtime/runtime`.
    // python3 scripts/evals/onboarding-map-find-test/make_map.py <tree b>
    #[test]
    fn matches_make_map_py_on_a_tree_with_only_the_root_ledger() {
        let src = MapSources {
            boxes: vec![b("runtime/runtime", None)],
            ..ledger()
        };
        let golden = "Project map (read before searching):\n\
- 1 more collections: codescout box\n\
- anything else to record: codescout box add";
        assert_eq!(render(&src), golden);
    }

    // A tree with no ledger. Tree d: the one collection `quality/bugs`.
    // python3 scripts/evals/onboarding-map-find-test/make_map.py <tree d>
    #[test]
    fn the_last_row_names_the_call_that_makes_the_ledger_when_there_is_none() {
        let src = MapSources {
            boxes: vec![b("quality/bugs", None)],
            ..Default::default()
        };
        let golden = "Project map (read before searching):\n\
- bugs: codescout box quality/bugs\n\
- boxes: run codescout box; it says how to make the root ledger";
        assert_eq!(render(&src), golden);
        // Tree e: an empty directory. python3 scripts/evals/onboarding-map-find-test/make_map.py <tree e>
        assert_eq!(
            render(&MapSources::default()),
            "Project map (read before searching):\n- boxes: run codescout box; it says how to make the root ledger"
        );
    }

    // Tree b (only the root ledger) and a two-line entry-points text:
    // python3 scripts/evals/onboarding-map-find-test/make_map.py <tree b> "$(printf 'src/main.rs\n  cargo build')"
    #[test]
    fn matches_make_map_py_on_a_short_entry_points_text() {
        let src = MapSources {
            boxes: vec![b("runtime/runtime", None)],
            entry_points: Some("src/main.rs\n  cargo build".to_string()),
            ..ledger()
        };
        let golden = "Project map (read before searching):\n\
- 1 more collections: codescout box\n\
- entry points: src/main.rs cargo build\n\
- anything else to record: codescout box add";
        assert_eq!(render(&src), golden);
    }

    // A 360-character entry-points text does not fit beside the rows: the project row drops
    // whole and every other row stays.
    // Tree c: topics `gotchas`, `development-commands`; collections `knowledge/adr`,
    // `quality/bugs` (`template: issues`), `quality/frictions`, `runtime/runtime`.
    // python3 scripts/evals/onboarding-map-find-test/make_map.py <tree c> "$(printf 'src/main.rs; cargo build --release; %.0s' 1 2 3 4 5 6 7 8 9 10)"
    #[test]
    fn matches_make_map_py_on_a_long_entry_points_text() {
        let src = MapSources {
            memories: mem(&["gotchas", "development-commands"]),
            boxes: vec![
                b("knowledge/adr", None),
                b("quality/bugs", Some("issues")),
                b("quality/frictions", None),
                b("runtime/runtime", None),
            ],
            entry_points: Some("src/main.rs; cargo build --release; ".repeat(10)),
            root_ledger: true,
        };
        let golden = "Project map (read before searching):\n\
- commands: memory development-commands\n\
- traps: memory gotchas\n\
- bugs: codescout box quality/bugs\n\
- decisions: codescout box knowledge/adr\n\
- frictions: codescout box quality/frictions\n\
- 1 more collections: codescout box\n\
- anything else to record: codescout box add";
        assert_eq!(render(&src), golden);
    }

    #[test]
    fn a_long_project_row_never_evicts_a_box_row() {
        let src = MapSources {
            boxes: vec![b("a/adr", Some("adr")), b("a/bugs", Some("issues"))],
            entry_points: Some("é".repeat(600)),
            ..ledger()
        };
        let text = render(&src);
        assert!(text.contains("- bugs: codescout box a/bugs"), "{text}");
        assert!(text.contains("- decisions: codescout box a/adr"), "{text}");
        assert!(!text.contains("entry points"), "{text}");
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
            ..ledger()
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
                "3 more topics",
                "anything else to record"
            ]
        );
    }

    #[test]
    fn unknown_topics_collapse_into_one_row() {
        let src = MapSources {
            memories: mem(&["gotchas", "zeta", "alpha", "alpha"]),
            ..ledger()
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
            render(&ledger()),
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
            root_ledger: true,
        };
        let text = render(&src);
        assert!(
            text.chars().count() <= MAP_BUDGET,
            "{}",
            text.chars().count()
        );
        assert!(text.lines().count() - 1 <= MAP_MAX_ROWS, "{text}");
        assert!(text.ends_with("- anything else to record: codescout box add"));
        assert!(text.contains("- bugs: codescout box a/bugs"), "{text}");
        assert!(text.contains("- decisions: codescout box a/adr"), "{text}");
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
            root_ledger: true,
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

    /// The number a `N more <what>` row opens with, or 0 when the text has no such row.
    fn more_count(text: &str, what: &str) -> usize {
        text.lines()
            .find(|l| l.contains(&format!("more {what}")))
            .and_then(|l| l.trim_start_matches("- ").split(' ').next())
            .map_or(0, |n| n.parse().unwrap())
    }

    #[test]
    fn memory_cap_folds_every_other_topic_into_a_counted_more_topics_row() {
        let mut memories = mem(&[
            "development-commands",
            "gotchas",
            "architecture",
            "conventions",
        ]);
        memories.extend((0..9).map(|i| format!("o{i}")));
        let text = render(&MapSources {
            memories,
            ..ledger()
        });
        assert_eq!(
            text.lines().filter(|l| l.contains(": memory ")).count(),
            MEMORY_CAP
        );
        // 13 topics, 3 shown by name.
        assert!(text.contains("10 more topics"), "{text}");
        assert_eq!(more_count(&text, "topics"), 10, "{text}");
    }

    #[test]
    fn an_over_row_cap_map_counts_every_dropped_box_row() {
        // 3 memory rows + `N more topics` + 3 box rows + `N more collections` + the last row
        // is 9 rows against `MAP_MAX_ROWS`: one box row drops and the count says so.
        let mut boxes = vec![
            b("a/bugs", Some("issues")),
            b("a/adr", Some("adr")),
            b("a/frictions", None),
        ];
        boxes.extend((0..4).map(|i| b(&format!("m/c{i}"), None)));
        let mut memories = mem(&["development-commands", "gotchas", "architecture"]);
        memories.push("extra".to_string());
        let text = render(&MapSources {
            memories,
            boxes,
            entry_points: None,
            root_ledger: true,
        });
        assert!(text.lines().count() - 1 <= MAP_MAX_ROWS, "{text}");
        let named = text
            .lines()
            .filter(|l| l.contains(": codescout box ") && !l.contains("more collections"))
            .filter(|l| !l.contains("anything else"))
            .count();
        assert_eq!(named, 2, "{text}");
        assert!(text.contains("5 more collections"), "{text}");
        assert_eq!(more_count(&text, "collections"), 5, "{text}");
    }

    #[test]
    fn an_over_budget_map_counts_every_dropped_box_row() {
        let long = "x".repeat(150);
        let boxes = vec![
            b(&format!("{long}/bugs"), Some("issues")),
            b(&format!("{long}/adr"), Some("adr")),
            b(&format!("{long}/frictions"), None),
            b("m/other", None),
        ];
        let text = render(&MapSources {
            memories: mem(&["development-commands", "gotchas"]),
            boxes,
            entry_points: None,
            root_ledger: true,
        });
        assert!(text.chars().count() <= MAP_BUDGET, "{text}");
        let named = text
            .lines()
            .filter(|l| l.contains(": codescout box ") && !l.contains("more collections"))
            .filter(|l| !l.contains("anything else"))
            .count();
        assert!(named < 3, "{text}");
        assert!(text.contains("more collections"), "{text}");
        assert_eq!(more_count(&text, "collections"), 4 - named, "{text}");
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "whitespace or a backtick")]
    fn an_address_that_gather_would_not_give_is_caught_in_debug() {
        render(&MapSources {
            boxes: vec![b("a/b c", None)],
            ..ledger()
        });
    }

    /// Pins the claim in `render`'s doc comment. It does not fail on a render that drops
    /// memory rows; it fails if the constants move so that they would have to.
    #[test]
    fn memory_rows_fit_when_every_other_row_has_dropped() {
        let mut memories = mem(&["development-commands", "gotchas", "architecture"]);
        memories.extend((0..40).map(|i| format!("topic-with-a-long-name-{i}")));
        let text = render(&MapSources {
            memories,
            boxes: (0..200).map(|i| b(&format!("m/c{i}"), None)).collect(),
            entry_points: None,
            root_ledger: true,
        });
        assert!(
            text.contains("- architecture: memory architecture"),
            "{text}"
        );
        assert_eq!(more_count(&text, "topics"), 40, "{text}");
        assert_eq!(more_count(&text, "collections"), 200, "{text}");
        assert!(text.chars().count() <= MAP_BUDGET - 100, "{text}");
    }

    #[test]
    fn row_text_is_one_line_each() {
        let src = MapSources {
            memories: mem(&["gotchas"]),
            boxes: vec![b("a/bugs", Some("issues"))],
            entry_points: Some("src/main.rs\n  cargo build\n".to_string()),
            root_ledger: true,
        };
        let text = render(&src);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], MAP_HEADER);
        assert!(lines[1..].iter().all(|l| l.starts_with("- ")), "{text}");
        assert!(
            text.contains("- entry points: src/main.rs cargo build\n"),
            "{text}"
        );
    }
}
