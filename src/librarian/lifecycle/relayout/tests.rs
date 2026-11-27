use super::*;
use crate::librarian::lifecycle::testkit::d;

const TODAY: &str = "2026-11-24";

/// A collection readme with a title, in LF. A collection readme has no `summary:` key in this
/// repository.
fn readme(title: &str) -> String {
    format!("---\nkind: collection\ntitle: {title}\nentry_kinds:\n- bug\n---\n# {title}\n")
}

/// A collection readme with a title and a `summary:` (single-quoted), in LF.
fn readme_with_summary(title: &str, summary: &str) -> String {
    format!("---\nkind: collection\ntitle: {title}\nsummary: '{summary}'\nentry_kinds:\n- bug\n---\n# {title}\n")
}

/// The old collection `docs/trackers/<lifecycle>/<key>/` with `names` as its files (relative to the
/// folder) and `readme` as its readme text.
fn old(lifecycle: &str, key: &str, names: &[&str], readme: Option<&str>) -> OldCollection {
    let dir = format!("docs/trackers/{lifecycle}/{key}");
    OldCollection {
        key: key.to_string(),
        lifetime: if lifecycle == "ledgers" {
            Lifetime::Ledger
        } else {
            Lifetime::Stream
        },
        files: names.iter().map(|n| format!("{dir}/{n}")).collect(),
        dir,
        readme: readme.map(str::to_string),
    }
}

fn files(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn mapping(json: &str) -> Mapping {
    parse_mapping(json).unwrap()
}

fn reserved() -> BTreeSet<String> {
    ["help", "new", "list", "tests"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

fn input<'a>(
    mapping: &'a Mapping,
    old: Vec<OldCollection>,
    text_files: &'a BTreeMap<String, String>,
) -> RelayoutInput<'a> {
    RelayoutInput {
        mapping,
        old,
        text_files,
        existing_boxes: BTreeSet::new(),
        reserved: reserved(),
        root_ledger: None,
        moved: Vec::new(),
        today: d(TODAY),
    }
}

fn plan_of(m: &Mapping, old: Vec<OldCollection>, tf: &BTreeMap<String, String>) -> RelayoutPlan {
    plan_relayout(&input(m, old, tf))
}

// ---- the mapping --------------------------------------------------------------------------

#[test]
fn an_empty_mapping_skips_the_recorded_evidence() {
    let m = parse_mapping("{}").unwrap();
    assert!(m.boxes.is_empty());
    assert_eq!(m.skip, [".codescout/audit/", "docs/research/data/"]);
    assert_eq!(Mapping::default(), m);
    let m = parse_mapping(r#"{"boxes": {"quality": ["bugs"]}, "skip": ["x/"]}"#).unwrap();
    assert_eq!(m.boxes["quality"], ["bugs"]);
    assert_eq!(m.skip, ["x/"]);
}

#[test]
fn parse_mapping_refuses_every_problem_at_once() {
    let err = parse_mapping(
        r#"{"boxes": {"Bad": ["x"], "q": ["x", "Y_y"], "e": [], "r": ["z", "z"]}, "skip": [""]}"#,
    )
    .unwrap_err();
    assert_eq!(err.len(), 6, "{err:#?}");
    for needle in ["\"Bad\"", "\"Y_y\"", "\"x\"", "\"e\"", "\"z\"", "skip"] {
        assert!(
            err.iter().any(|e| e.contains(needle)),
            "{needle} missing from {err:#?}"
        );
    }
    // A map of box to collections without the `boxes` key is an unknown field, and the
    // refusal shows the form it takes.
    let err = parse_mapping(r#"{"runtime": ["runtime"]}"#).unwrap_err();
    assert_eq!(err.len(), 1, "{err:#?}");
    assert!(err[0].contains("\"boxes\""), "{}", err[0]);
    assert!(parse_mapping("not json").is_err());
}

// ---- moves, readmes, boxes ----------------------------------------------------------------

#[test]
fn an_unmapped_collection_becomes_a_box_of_one() {
    let r = readme_with_summary("Bugs", "What breaks.");
    let m = Mapping::default();
    let plan = plan_of(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &["readme.md", "2026-11-01-x.md"],
            Some(&r),
        )],
        &files(&[]),
    );
    assert_eq!(plan.problems, Vec::<String>::new());
    assert_eq!(
        plan.moves,
        pairs(&[
            (
                "docs/trackers/ledgers/bugs/2026-11-01-x.md",
                "docs/boxes/bugs/bugs/2026-11-01-x.md"
            ),
            (
                "docs/trackers/ledgers/bugs/readme.md",
                "docs/boxes/bugs/bugs/readme.md"
            ),
        ])
    );
    assert_eq!(
        plan.box_readmes,
        pairs(&[(
            "docs/boxes/bugs/readme.md",
            "---\nkind: box\ntitle: Bugs\nsummary: What breaks.\n---\n\n# Bugs\n"
        )])
    );
    assert_eq!(
        plan.verb_dirs,
        pairs(&[
            (
                ".codescout/box/scripts/bugs",
                "docs/boxes/bugs/bugs/scripts"
            ),
            (
                ".codescout/box/state/bugs",
                ".codescout/box/state/bugs/bugs"
            ),
        ])
    );
    assert_eq!(plan.readmes.len(), 1);
    assert_eq!(plan.readmes[0].0, "docs/boxes/bugs/bugs/readme.md");
    // `bugs` is now the key of the box readme, so `[[bugs]]` stays and resolves to it.
    assert_eq!(plan.keys, Vec::<(String, String)>::new());
    // The box readme the plan writes is one the box loader reads.
    let parsed = crate::librarian::lifecycle::box_folder::parse_box_readme(
        crate::librarian::lifecycle::testkit::k("bugs"),
        &plan.box_readmes[0].1,
    )
    .unwrap();
    assert_eq!(parsed.summary.as_deref(), Some("What breaks."));
}

#[test]
fn a_mapped_collection_moves_into_its_box() {
    let horizon = readme_with_summary("Horizon", "Where it goes: next.");
    let adr = readme_with_summary("Decisions", "What was decided.");
    let m = mapping(r#"{"boxes": {"knowledge": ["horizon", "adr"]}}"#);
    let plan = plan_of(
        &m,
        vec![
            old("ledgers", "adr", &["readme.md"], Some(&adr)),
            old(
                "ledgers",
                "horizon",
                &["readme.md", "2026-01-01-h.md"],
                Some(&horizon),
            ),
        ],
        &files(&[]),
    );
    assert_eq!(plan.problems, Vec::<String>::new());
    assert_eq!(
        plan.moves,
        pairs(&[
            (
                "docs/trackers/ledgers/adr/readme.md",
                "docs/boxes/knowledge/adr/readme.md"
            ),
            (
                "docs/trackers/ledgers/horizon/2026-01-01-h.md",
                "docs/boxes/knowledge/horizon/2026-01-01-h.md"
            ),
            (
                "docs/trackers/ledgers/horizon/readme.md",
                "docs/boxes/knowledge/horizon/readme.md"
            ),
        ])
    );
    // One box readme; its summary is the first collection's of the mapping (horizon, not adr),
    // quoted because it holds a ':'.
    assert_eq!(plan.box_readmes.len(), 1);
    assert_eq!(plan.box_readmes[0].0, "docs/boxes/knowledge/readme.md");
    let parsed = crate::librarian::lifecycle::box_folder::parse_box_readme(
        crate::librarian::lifecycle::testkit::k("knowledge"),
        &plan.box_readmes[0].1,
    )
    .unwrap();
    assert_eq!(parsed.title, "Knowledge");
    assert_eq!(parsed.summary.as_deref(), Some("Where it goes: next."));
    assert_eq!(
        plan.keys,
        pairs(&[("adr", "knowledge-adr"), ("horizon", "knowledge-horizon")])
    );
    assert_eq!(
        plan.verb_dirs,
        pairs(&[
            (
                ".codescout/box/scripts/adr",
                "docs/boxes/knowledge/adr/scripts"
            ),
            (
                ".codescout/box/scripts/horizon",
                "docs/boxes/knowledge/horizon/scripts"
            ),
            (
                ".codescout/box/state/adr",
                ".codescout/box/state/knowledge/adr"
            ),
            (
                ".codescout/box/state/horizon",
                ".codescout/box/state/knowledge/horizon"
            ),
        ])
    );
}

#[test]
fn a_box_that_exists_gets_no_box_readme() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs"]}}"#);
    let r = readme("Bugs");
    let tf = files(&[]);
    let mut inp = input(
        &m,
        vec![old("ledgers", "bugs", &["readme.md"], Some(&r))],
        &tf,
    );
    inp.existing_boxes.insert("quality".into());
    let plan = plan_relayout(&inp);
    assert_eq!(plan.box_readmes, Vec::<(String, String)>::new());
    assert_eq!(plan.moves.len(), 1);
}

#[test]
fn a_collection_key_that_names_a_box_keeps_its_citations() {
    let m = mapping(r#"{"boxes": {"runtime": ["runtime", "residuals"]}}"#);
    let tf = files(&[(
        "docs/a.md",
        "[[runtime]] and [[residuals]] and [[runtime#R-1]]\n",
    )]);
    let plan = plan_of(
        &m,
        vec![
            old(
                "ledgers",
                "runtime",
                &["readme.md"],
                Some(&readme("Runtime")),
            ),
            old(
                "streams",
                "residuals",
                &["readme.md"],
                Some(&readme("Residuals")),
            ),
        ],
        &tf,
    );
    assert_eq!(plan.keys, pairs(&[("residuals", "runtime-residuals")]));
    assert_eq!(
        plan.rewrites,
        [Rewrite {
            path: "docs/a.md".into(),
            text: "[[runtime]] and [[runtime-residuals]] and [[runtime#R-1]]\n".into(),
            count: 1,
        }]
    );
}

#[test]
fn a_readme_gains_lifetime_after_title_byte_for_byte() {
    let crlf = "---\r\nkind: collection\r\ntitle: Bugs\r\nentry_kinds: [bug]\r\n---\r\nBody\r\n";
    let lf_stream = "---\nkind: collection\ntitle: Recon\nexit_when: done\n---\n";
    // A folded title: the line goes after its continuation lines, not inside the scalar.
    let folded = "---\ntitle: >-\n  A long\n  title\n# a comment\nentry_kinds: [f]\n---\n";
    let m = Mapping::default();
    let plan = plan_of(
        &m,
        vec![
            old("ledgers", "bugs", &["readme.md"], Some(crlf)),
            old("streams", "recon", &["readme.md"], Some(lf_stream)),
            old("ledgers", "long", &["readme.md"], Some(folded)),
        ],
        &files(&[]),
    );
    assert_eq!(plan.problems, Vec::<String>::new());
    assert_eq!(plan.by_hand, Vec::<(String, String)>::new());
    assert_eq!(
        plan.readmes,
        pairs(&[
            (
                "docs/boxes/bugs/bugs/readme.md",
                "---\r\nkind: collection\r\ntitle: Bugs\r\nlifetime: ledger\r\nentry_kinds: [bug]\r\n---\r\nBody\r\n"
            ),
            (
                "docs/boxes/long/long/readme.md",
                "---\ntitle: >-\n  A long\n  title\nlifetime: ledger\n# a comment\nentry_kinds: [f]\n---\n"
            ),
            (
                "docs/boxes/recon/recon/readme.md",
                "---\nkind: collection\ntitle: Recon\nlifetime: stream\nexit_when: done\n---\n"
            ),
        ])
    );
}

#[test]
fn a_readme_with_lifetime_no_title_or_no_frontmatter_is_said() {
    let has = "---\ntitle: A\nlifetime: ledger\n---\n";
    let disagrees = "---\ntitle: B\nlifetime: 'stream'\n---\n";
    let untitled = "---\nkind: collection\n---\n";
    let bare = "# no frontmatter\n";
    let m = Mapping::default();
    let plan = plan_of(
        &m,
        vec![
            old("ledgers", "a", &["readme.md"], Some(has)),
            old("ledgers", "b", &["readme.md"], Some(disagrees)),
            old("ledgers", "c", &["readme.md"], Some(untitled)),
            old("ledgers", "e", &["readme.md"], Some(bare)),
        ],
        &files(&[]),
    );
    // Only the untitled readme changes: its line goes last in the frontmatter.
    assert_eq!(
        plan.readmes,
        pairs(&[(
            "docs/boxes/c/c/readme.md",
            "---\nkind: collection\nlifetime: ledger\n---\n"
        )])
    );
    let hands: Vec<&str> = plan.by_hand.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        hands,
        [
            "docs/boxes/b/b/readme.md",
            "docs/boxes/c/c/readme.md",
            "docs/boxes/e/e/readme.md"
        ]
    );
    assert!(plan.by_hand[0].1.contains("stream"), "{:?}", plan.by_hand);
    assert!(plan.by_hand[1].1.contains("title"), "{:?}", plan.by_hand);
    assert!(
        plan.by_hand[2].1.contains("lifetime: ledger"),
        "{:?}",
        plan.by_hand
    );
    // Every readme still moves.
    assert_eq!(plan.moves.len(), 4);
}

// ---- the citation rewriter ---------------------------------------------------------------

fn bugs_paths() -> Vec<(String, String)> {
    pairs(&[("docs/trackers/ledgers/bugs", "docs/boxes/quality/bugs")])
}

fn horizon_keys() -> Vec<(String, String)> {
    pairs(&[("horizon", "knowledge-horizon")])
}

fn rw(text: &str) -> (String, usize) {
    rewrite_citations(text, &bugs_paths(), &horizon_keys())
}

#[test]
fn rewrite_citations_respects_folder_boundaries() {
    assert_eq!(
        rw("see docs/trackers/ledgers/bugs/x.md now"),
        ("see docs/boxes/quality/bugs/x.md now".to_string(), 1)
    );
    for same in [
        "docs/trackers/ledgers/bugs-old/x.md",
        "docs/trackers/ledgers/bugsy",
        "horizon is a word",
        "[[horizons]] [[horizon-old]] [horizon] [[ horizon]]",
    ] {
        assert_eq!(rw(same), (same.to_string(), 0), "{same}");
    }
    assert_eq!(
        rw("```\ncat docs/trackers/ledgers/bugs/x.md\n```\n"),
        (
            "```\ncat docs/boxes/quality/bugs/x.md\n```\n".to_string(),
            1
        )
    );
    assert_eq!(
        rw("[[horizon]] and [[horizon#R-2]]"),
        (
            "[[knowledge-horizon]] and [[knowledge-horizon#R-2]]".to_string(),
            2
        )
    );
    assert_eq!(
        rw("[[horizon:R-2]] [[horizon|the horizon]]"),
        (
            "[[knowledge-horizon:R-2]] [[knowledge-horizon|the horizon]]".to_string(),
            2
        )
    );
}

#[test]
fn rewrite_citations_reads_the_neighbours_of_a_path() {
    let rewritten = [
        // End of text, a link target, backticks, a line number, an anchor, a quote, a bracket.
        ("docs/trackers/ledgers/bugs", "docs/boxes/quality/bugs"),
        (
            "[x](docs/trackers/ledgers/bugs/a.md)",
            "[x](docs/boxes/quality/bugs/a.md)",
        ),
        ("`docs/trackers/ledgers/bugs`", "`docs/boxes/quality/bugs`"),
        (
            "docs/trackers/ledgers/bugs/a.md:12",
            "docs/boxes/quality/bugs/a.md:12",
        ),
        (
            "docs/trackers/ledgers/bugs#top",
            "docs/boxes/quality/bugs#top",
        ),
        (
            "\"docs/trackers/ledgers/bugs\"",
            "\"docs/boxes/quality/bugs\"",
        ),
        ("[docs/trackers/ledgers/bugs]", "[docs/boxes/quality/bugs]"),
        (
            "docs/trackers/ledgers/bugs: the ledger",
            "docs/boxes/quality/bugs: the ledger",
        ),
        // The end of a sentence and a comma.
        (
            "in docs/trackers/ledgers/bugs.",
            "in docs/boxes/quality/bugs.",
        ),
        (
            "docs/trackers/ledgers/bugs, then",
            "docs/boxes/quality/bugs, then",
        ),
        // A '/' before is a boundary: an absolute path into the checkout moves too.
        (
            "/r/docs/trackers/ledgers/bugs/a.md",
            "/r/docs/boxes/quality/bugs/a.md",
        ),
        (
            "../../docs/trackers/ledgers/bugs/a.md",
            "../../docs/boxes/quality/bugs/a.md",
        ),
        // CRLF: the '\r' is whitespace, and it stays.
        (
            "a docs/trackers/ledgers/bugs\r\nb",
            "a docs/boxes/quality/bugs\r\nb",
        ),
    ];
    for (text, want) in rewritten {
        assert_eq!(rw(text), (want.to_string(), 1), "{text:?}");
    }
    let untouched = [
        // A name character before: another path.
        "xdocs/trackers/ledgers/bugs/a.md",
        "my-docs/trackers/ledgers/bugs/a.md",
        "my_docs/trackers/ledgers/bugs/a.md",
        // A '.' followed by a name character is part of the name: a flat file, not the folder.
        "docs/trackers/ledgers/bugs.md",
        "docs/trackers/ledgers/bugs_old",
    ];
    for text in untouched {
        assert_eq!(rw(text), (text.to_string(), 0), "{text:?}");
    }
}

#[test]
fn of_two_keys_where_one_is_the_prefix_of_the_other_each_takes_its_own() {
    let paths = pairs(&[
        ("docs/trackers/ledgers/bugs", "docs/boxes/quality/bugs"),
        (
            "docs/trackers/ledgers/bugs-old",
            "docs/boxes/archive/bugs-old",
        ),
    ]);
    let keys = pairs(&[("bugs", "quality-bugs"), ("bugs-old", "archive-bugs-old")]);
    let (out, n) = rewrite_citations(
        "docs/trackers/ledgers/bugs-old/a.md docs/trackers/ledgers/bugs/b.md [[bugs-old]] [[bugs]]",
        &paths,
        &keys,
    );
    assert_eq!(
        out,
        "docs/boxes/archive/bugs-old/a.md docs/boxes/quality/bugs/b.md [[archive-bugs-old]] [[quality-bugs]]"
    );
    assert_eq!(n, 4);
}

#[test]
fn a_verb_path_already_in_the_new_form_is_left() {
    // A box of one: the new path starts with the old one.
    let paths = pairs(&[(
        ".codescout/box/scripts/bugs",
        ".codescout/box/scripts/bugs/bugs",
    )]);
    let (out, n) = rewrite_citations(
        "old .codescout/box/scripts/bugs/find.py new .codescout/box/scripts/bugs/bugs/find.py",
        &paths,
        &[],
    );
    assert_eq!(
        out,
        "old .codescout/box/scripts/bugs/bugs/find.py new .codescout/box/scripts/bugs/bugs/find.py"
    );
    assert_eq!(n, 1);
    // Run again over its own output: nothing changes.
    assert_eq!(rewrite_citations(&out, &paths, &[]), (out.clone(), 0));
}

// ---- what is left for a hand, and what is not read -----------------------------------------

#[test]
fn a_frontmatter_hit_is_left_for_a_hand() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs"], "knowledge": ["horizon"]}}"#);
    let text = "---\ntitle: X\nsource: docs/trackers/ledgers/bugs/a.md\nrelated: '[[horizon]]'\n---\nBody docs/trackers/ledgers/bugs/a.md and [[horizon]]\n";
    let tf = files(&[("docs/issues/x.md", text)]);
    let plan = plan_of(
        &m,
        vec![
            old("ledgers", "bugs", &["readme.md"], Some(&readme("Bugs"))),
            old(
                "ledgers",
                "horizon",
                &["readme.md"],
                Some(&readme("Horizon")),
            ),
        ],
        &tf,
    );
    assert_eq!(
        plan.rewrites,
        [Rewrite {
            path: "docs/issues/x.md".into(),
            text: "---\ntitle: X\nsource: docs/trackers/ledgers/bugs/a.md\nrelated: '[[horizon]]'\n---\nBody docs/boxes/quality/bugs/a.md and [[knowledge-horizon]]\n".into(),
            count: 2,
        }]
    );
    assert_eq!(
        plan.by_hand,
        pairs(&[
            ("docs/issues/x.md:3", "in frontmatter"),
            ("docs/issues/x.md:4", "in frontmatter"),
        ])
    );
}

#[test]
fn a_relative_link_whose_target_moves_is_rewritten_to_the_new_place() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs", "frictions"]}}"#);
    let tf = files(&[
        // Outside the trackers: the link points into a folder that moves.
        (
            "docs/conventions/c.md",
            "Intro\nSee [the bug](../trackers/ledgers/bugs/2026-x.md#why).\n",
        ),
        // A flat tracker beside the lifecycle folders.
        (
            "docs/trackers/frictions/f.md",
            "[ledger](../ledgers/frictions/readme.md)\n",
        ),
        // Inside a moved collection: a sibling collection of the same box, the same collection,
        // a file outside docs/trackers at the same depth, a URL, an anchor and a repository path.
        (
            "docs/trackers/ledgers/bugs/2026-x.md",
            "[a](../frictions/2026-f.md) [b](2026-y.md) [c](../../../issues/i.md) [d](https://x.y/a) [e](#top) [f](docs/trackers/ledgers/bugs/2026-y.md)\n",
        ),
        // Reference definitions: a repository path behind `..` is rewritten, a path relative to
        // docs/ is left for a hand.
        (
            "docs/notes.md",
            "text\n\n[rewritten]: ../docs/trackers/ledgers/bugs/2026-x.md\n[by-hand]: trackers/ledgers/bugs/2026-x.md\n",
        ),
    ]);
    let plan = plan_of(
        &m,
        vec![
            old(
                "ledgers",
                "bugs",
                &["readme.md", "2026-x.md", "2026-y.md"],
                Some(&readme("Bugs")),
            ),
            old(
                "ledgers",
                "frictions",
                &["readme.md", "2026-f.md"],
                Some(&readme("Frictions")),
            ),
        ],
        &tf,
    );
    // Every relative link that the move breaks is rewritten to the place its target lands, from the
    // place the file lands: the link text and a `#fragment` stay.
    assert_eq!(plan.by_hand, Vec::<(String, String)>::new());
    let text_of = |path: &str| {
        plan.rewrites
            .iter()
            .find(|r| r.path == path)
            .map(|r| r.text.clone())
            .unwrap_or_else(|| panic!("{path} is not rewritten: {:#?}", plan.rewrites))
    };
    assert_eq!(
        text_of("docs/conventions/c.md"),
        "Intro\nSee [the bug](../boxes/quality/bugs/2026-x.md#why).\n"
    );
    assert_eq!(
        text_of("docs/trackers/frictions/f.md"),
        "[ledger](../../boxes/quality/frictions/readme.md)\n"
    );
    assert!(text_of("docs/notes.md").contains("[by-hand]: boxes/quality/bugs/2026-x.md"));
    // The repository paths are rewritten; the relative links of the moved entry still hold.
    assert_eq!(plan.rewrites.len(), 4, "{:#?}", plan.rewrites);
    assert!(text_of("docs/notes.md").contains("[rewritten]: ../docs/boxes/quality/bugs/2026-x.md"));
    let entry = &plan.rewrites[0];
    assert_eq!(entry.path, "docs/boxes/quality/bugs/2026-x.md");
    assert!(entry
        .text
        .contains("[f](docs/boxes/quality/bugs/2026-y.md)"));
    assert!(entry.text.contains("[a](../frictions/2026-f.md)"));
}

#[test]
fn skipped_prefixes_are_listed_and_not_read() {
    let m = Mapping::default();
    let tempting = "---\nsource: docs/trackers/ledgers/bugs/a.md\n---\ndocs/trackers/ledgers/bugs/a.md [x](../trackers/ledgers/bugs/a.md)\n";
    let tf = files(&[
        (".codescout/audit/a.jsonl", tempting),
        (".codescout/audit/b.jsonl", tempting),
        ("docs/plain.md", "nothing here\n"),
    ]);
    let plan = plan_of(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &["readme.md"],
            Some(&readme("Bugs")),
        )],
        &tf,
    );
    assert_eq!(plan.skipped, [".codescout/audit/"]);
    assert_eq!(plan.rewrites, Vec::<Rewrite>::new());
    assert_eq!(plan.by_hand, Vec::<(String, String)>::new());
}

// ---- late branches, clashes and refusals ---------------------------------------------------

#[test]
fn a_late_entry_in_an_old_folder_without_readme_moves_to_the_kept_mapping() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs"]}}"#);
    let tf = files(&[
        (
            "docs/boxes/quality/bugs/readme.md",
            "---\ntitle: Bugs\nlifetime: ledger\n---\n",
        ),
        (
            "docs/boxes/quality/readme.md",
            "---\nkind: box\ntitle: Quality\n---\n",
        ),
        ("docs/trackers/ledgers/bugs/2026-11-25-late.md", "late\n"),
    ]);
    let mut inp = input(
        &m,
        vec![old("ledgers", "bugs", &["2026-11-25-late.md"], None)],
        &tf,
    );
    inp.existing_boxes.insert("quality".into());
    let plan = plan_relayout(&inp);
    assert_eq!(plan.problems, Vec::<String>::new());
    assert_eq!(
        plan.moves,
        pairs(&[(
            "docs/trackers/ledgers/bugs/2026-11-25-late.md",
            "docs/boxes/quality/bugs/2026-11-25-late.md"
        )])
    );
    assert_eq!(plan.readmes, Vec::<(String, String)>::new());
    assert_eq!(plan.box_readmes, Vec::<(String, String)>::new());
    assert_eq!(plan.verb_dirs, Vec::<(String, String)>::new());
    // The late folder's old key is rewritten like the first run rewrote it.
    assert_eq!(plan.keys, pairs(&[("bugs", "quality-bugs")]));
}

#[test]
fn a_late_entry_with_no_collection_to_go_to_is_a_problem() {
    let m = Mapping::default();
    let tf = files(&[]);
    let plan = plan_of(
        &m,
        vec![old("ledgers", "bugs", &["2026-11-25-late.md"], None)],
        &tf,
    );
    assert_eq!(plan.problems.len(), 1, "{:?}", plan.problems);
    assert!(plan.problems[0].contains("docs/trackers/ledgers/bugs"));
    assert_eq!(plan.moves, Vec::<(String, String)>::new());
}

#[test]
fn a_key_in_two_lifecycle_folders_is_a_problem_not_a_merge() {
    let m = Mapping::default();
    let plan = plan_of(
        &m,
        vec![
            old(
                "ledgers",
                "bugs",
                &["readme.md", "a.md"],
                Some(&readme("B")),
            ),
            old(
                "streams",
                "bugs",
                &["readme.md", "b.md"],
                Some(&readme("B")),
            ),
            old("ledgers", "ok", &["readme.md"], Some(&readme("Ok"))),
        ],
        &files(&[]),
    );
    assert_eq!(plan.problems.len(), 1, "{:?}", plan.problems);
    assert!(plan.problems[0].contains("docs/trackers/ledgers/bugs"));
    assert!(plan.problems[0].contains("docs/trackers/streams/bugs"));
    // Neither folder moves; the rest of the plan stands.
    assert!(plan.moves.iter().all(|(from, _)| !from.contains("/bugs/")));
    assert_eq!(plan.moves.len(), 1);
}

#[test]
fn a_mapping_naming_a_missing_collection_is_reported_not_invented() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs", "typo"]}}"#);
    let plan = plan_of(
        &m,
        vec![old("ledgers", "bugs", &["readme.md"], Some(&readme("B")))],
        &files(&[]),
    );
    assert_eq!(plan.problems.len(), 1, "{:?}", plan.problems);
    assert!(plan.problems[0].contains("typo"));
    assert!(plan.moves.iter().all(|(_, to)| !to.contains("typo")));
    assert!(plan.keys.iter().all(|(old, _)| old != "typo"));
}

#[test]
fn a_reserved_box_or_collection_name_is_a_problem() {
    let m = mapping(r#"{"boxes": {"help": ["bugs"]}}"#);
    let plan = plan_of(
        &m,
        vec![
            old("ledgers", "bugs", &["readme.md"], Some(&readme("B"))),
            old("ledgers", "new", &["readme.md"], Some(&readme("N"))),
        ],
        &files(&[]),
    );
    assert_eq!(plan.problems.len(), 2, "{:?}", plan.problems);
    assert!(plan.problems.iter().any(|p| p.contains("\"help\"")));
    assert!(plan.problems.iter().any(|p| p.contains("\"new\"")));
    assert_eq!(plan.moves, Vec::<(String, String)>::new());
}

#[test]
fn a_destination_that_exists_is_a_problem() {
    let m = Mapping::default();
    let tf = files(&[("docs/boxes/bugs/bugs/a.md", "already\n")]);
    let plan = plan_of(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &["readme.md", "a.md"],
            Some(&readme("B")),
        )],
        &tf,
    );
    assert_eq!(plan.problems.len(), 1, "{:?}", plan.problems);
    assert!(plan.problems[0].contains("docs/boxes/bugs/bugs/a.md"));
}

#[test]
fn two_readmes_that_would_share_a_key_are_a_problem() {
    let m = mapping(r#"{"boxes": {"a-b": ["c"], "a": ["b-c"]}}"#);
    let plan = plan_of(
        &m,
        vec![
            old("ledgers", "c", &["readme.md"], Some(&readme("C"))),
            old("ledgers", "b-c", &["readme.md"], Some(&readme("BC"))),
        ],
        &files(&[]),
    );
    assert_eq!(plan.problems.len(), 1, "{:?}", plan.problems);
    assert!(plan.problems[0].contains("a-b-c"), "{}", plan.problems[0]);
}

#[test]
fn an_archived_entry_moves_flat_and_gains_archived() {
    let m = Mapping::default();
    let tf = files(&[(
        "docs/trackers/ledgers/bugs/archive/2026-x.md",
        "---\ntitle: X\nstatus: fixed\n---\nbody\n",
    )]);
    let plan = plan_of(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &["readme.md", "archive/2026-x.md", "notes/n.md"],
            Some(&readme("B")),
        )],
        &tf,
    );
    assert!(plan.moves.contains(&(
        "docs/trackers/ledgers/bugs/archive/2026-x.md".to_string(),
        "docs/boxes/bugs/bugs/2026-x.md".to_string()
    )));
    assert_eq!(
        plan.rewrites,
        [Rewrite {
            path: "docs/boxes/bugs/bugs/2026-x.md".into(),
            text: format!("---\ntitle: X\nstatus: fixed\narchived: {TODAY}\n---\nbody\n"),
            count: 0,
        }]
    );
    // A file in any other folder below the collection has no place in a box.
    assert_eq!(plan.problems.len(), 1, "{:?}", plan.problems);
    assert!(plan.problems[0].contains("notes/n.md"));
}

// A by-hand line names a line of the file as it is AFTER the run: the operator opens the moved file,
// and the run has put a `lifetime:` line into the frontmatter of a readme by then. The line of a
// citation below it was counted in the text before that line went in, one too few.
// mutation: count the by-hand lines of a readme in the text before `lifetime:` is inserted.
#[test]
fn a_by_hand_line_of_a_readme_is_a_line_of_the_readme_the_run_leaves() {
    let m = Mapping::default();
    // A frontmatter is never rewritten: a citation in one is listed by hand, below the title.
    let readme_text =
        "---\ntitle: B\nsource: docs/trackers/ledgers/frictions/2026-f.md\n---\nbody\n";
    let plan = plan_of(
        &m,
        vec![
            old("ledgers", "bugs", &["readme.md"], Some(readme_text)),
            old(
                "ledgers",
                "frictions",
                &["readme.md", "2026-f.md"],
                Some(&readme("F")),
            ),
        ],
        &files(&[]),
    );
    let (path, text) = plan
        .readmes
        .iter()
        .find(|(p, _)| p == "docs/boxes/bugs/bugs/readme.md")
        .expect("the readme gains lifetime");
    let line_of_citation = text
        .lines()
        .position(|l| l.contains("source: docs/trackers/ledgers/frictions/2026-f.md"))
        .expect("the citation is in the moved readme")
        + 1;
    assert_eq!(
        plan.by_hand,
        pairs(&[(&format!("{path}:{line_of_citation}"), "in frontmatter")])
    );
}

// A relative link that the move breaks is rewritten, from the place the file lands to the place its
// target lands; one that holds is left as it is.
// mutation: `relative_to` climbs one folder too many or too few, `fixed_relative_link` drops the
// `#fragment`, or a link that holds is rewritten.
#[test]
fn relative_to_climbs_out_of_the_folder_and_descends_into_the_target() {
    assert_eq!(relative_to("docs/a/b", "docs/a/c/x.md"), "../c/x.md");
    assert_eq!(relative_to("docs/a", "docs/a/x.md"), "x.md");
    assert_eq!(
        relative_to("docs/trackers/frictions", "docs/boxes/q/x.md"),
        "../../boxes/q/x.md"
    );
    assert_eq!(relative_to("docs/a", "docs/a"), ".");
    assert_eq!(relative_to("docs/a/b", "docs/a"), "..");
    assert_eq!(relative_to("", "docs/x.md"), "docs/x.md");
}

#[test]
fn a_relative_link_keeps_its_fragment_and_a_link_that_holds_is_not_touched() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs"]}}"#);
    let tf = files(&[(
        "docs/conventions/c.md",
        "[a](../trackers/ledgers/bugs/2026-x.md#why) [b](https://x.y/z) [c](other.md) [d](#top) [e](../trackers/ledgers/bugs/2026-y.md)\n",
    )]);
    let plan = plan_of(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &["readme.md", "2026-x.md", "2026-y.md"],
            Some(&readme("B")),
        )],
        &tf,
    );
    assert_eq!(plan.by_hand, Vec::<(String, String)>::new());
    assert_eq!(
        plan.rewrites[0].text,
        "[a](../boxes/quality/bugs/2026-x.md#why) [b](https://x.y/z) [c](other.md) [d](#top) [e](../boxes/quality/bugs/2026-y.md)\n"
    );
    assert_eq!(plan.rewrites[0].count, 2);
}

// The entry files of an old collection (`add --attach`, `--attach --hidden`) keep their place
// relative to the collection: `files/<entry>/` and `.hidden/<entry>/` are folders a box collection
// holds. A citation of one is rewritten with its folder.
// mutation: refuse a file below `files/` or `.hidden/` as a folder below the collection, or flatten
// it into the collection folder.
#[test]
fn the_entry_files_of_a_collection_move_with_it_to_the_same_place() {
    let m = Mapping::default();
    let tf = files(&[
        (
            "docs/trackers/ledgers/bugs/files/2026-x/a.txt",
            "attached\n",
        ),
        (
            "docs/notes.md",
            "see docs/trackers/ledgers/bugs/files/2026-x/a.txt\n",
        ),
    ]);
    let plan = plan_of(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &[
                "readme.md",
                "2026-x.md",
                "files/2026-x/a.txt",
                ".hidden/2026-x/b.txt",
            ],
            Some(&readme("B")),
        )],
        &tf,
    );
    assert_eq!(plan.problems, Vec::<String>::new());
    for (from, to) in [
        (
            "docs/trackers/ledgers/bugs/files/2026-x/a.txt",
            "docs/boxes/bugs/bugs/files/2026-x/a.txt",
        ),
        (
            "docs/trackers/ledgers/bugs/.hidden/2026-x/b.txt",
            "docs/boxes/bugs/bugs/.hidden/2026-x/b.txt",
        ),
    ] {
        assert!(
            plan.moves.contains(&(from.to_string(), to.to_string())),
            "{from}: {:?}",
            plan.moves
        );
    }
    assert!(plan.rewrites.contains(&Rewrite {
        path: "docs/notes.md".into(),
        text: "see docs/boxes/bugs/bugs/files/2026-x/a.txt\n".into(),
        count: 1,
    }));
}

// ---- idempotence --------------------------------------------------------------------------

/// Apply `plan` to the in-memory tree `tree` the way `codescout box migrate --apply` does: moves,
/// readmes, box readmes, verb folders in two phases (every source is taken out before any is put
/// back, so a pair whose `to` lies inside another pair's `from` cannot carry a sibling along),
/// rewrites.
fn apply(tree: &mut BTreeMap<String, String>, plan: &RelayoutPlan) {
    for (from, to) in &plan.moves {
        let text = tree.remove(from).unwrap_or_default();
        tree.insert(to.clone(), text);
    }
    for (path, text) in plan.readmes.iter().chain(&plan.box_readmes) {
        tree.insert(path.clone(), text.clone());
    }
    // Phase 1: take every source folder out.
    let mut taken: Vec<(String, String)> = Vec::new();
    for (from, to) in &plan.verb_dirs {
        let below: Vec<String> = tree
            .keys()
            .filter(|p| p.starts_with(&format!("{from}/")))
            .cloned()
            .collect();
        for p in below {
            let text = tree.remove(&p).unwrap();
            taken.push((format!("{to}{}", &p[from.len()..]), text));
        }
    }
    // Phase 2: put each one at its destination.
    for (path, text) in taken {
        assert!(tree.insert(path.clone(), text).is_none(), "{path} existed");
    }
    for r in &plan.rewrites {
        tree.insert(r.path.clone(), r.text.clone());
    }
}

/// The old collections of `tree`, as `codescout box migrate` lists them.
fn scan_old(tree: &BTreeMap<String, String>) -> Vec<OldCollection> {
    let mut by_dir: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for path in tree.keys() {
        let parts: Vec<&str> = path.split('/').collect();
        if parts.len() >= 5
            && parts[0] == "docs"
            && parts[1] == "trackers"
            && ["ledgers", "streams", "temp"].contains(&parts[2])
        {
            by_dir
                .entry((parts[2].to_string(), parts[3].to_string()))
                .or_default()
                .push(path.clone());
        }
    }
    by_dir
        .into_iter()
        .map(|((lifecycle, key), files)| {
            let dir = format!("docs/trackers/{lifecycle}/{key}");
            OldCollection {
                readme: tree.get(&format!("{dir}/readme.md")).cloned(),
                lifetime: if lifecycle == "ledgers" {
                    Lifetime::Ledger
                } else {
                    Lifetime::Stream
                },
                key,
                dir,
                files,
            }
        })
        .collect()
}

fn boxes_of(tree: &BTreeMap<String, String>) -> BTreeSet<String> {
    tree.keys()
        .filter_map(|p| {
            let rest = p.strip_prefix("docs/boxes/")?;
            let (b, file) = rest.split_once('/')?;
            (file == "readme.md").then(|| b.to_string())
        })
        .collect()
}

fn is_sorted<T: Ord>(v: &[T]) -> bool {
    v.windows(2).all(|w| w[0] <= w[1])
}

#[test]
fn a_second_plan_after_the_moves_is_empty() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs"], "knowledge": ["horizon"]}}"#);
    let mut tree = files(&[
        ("docs/trackers/ledgers/bugs/readme.md", &readme("Bugs")),
        (
            "docs/trackers/ledgers/bugs/2026-a.md",
            "---\ntitle: A\nsource: docs/trackers/ledgers/bugs/2026-b.md\n---\nSee [[horizon]], docs/trackers/ledgers/bugs/2026-b.md and [b](2026-b.md).\n",
        ),
        ("docs/trackers/ledgers/bugs/2026-b.md", "Body of b, [[runtime]].\n"),
        ("docs/trackers/ledgers/horizon/readme.md", &readme("Horizon")),
        ("docs/trackers/ledgers/runtime/readme.md", &readme("Runtime")),
        (
            "docs/trackers/streams/recon/readme.md",
            "---\r\ntitle: Recon\r\nexit_when: done\r\n---\r\nSee docs/trackers/streams/recon/x.md\r\n",
        ),
        ("docs/trackers/streams/recon/x.md", "x\n"),
        ("docs/trackers/temp/flat.md", "a flat file, docs/trackers/ledgers/bugs/2026-a.md\n"),
        (
            ".codescout/box/scripts/bugs/find.py",
            "\"\"\"Find. Lives in .codescout/box/scripts/bugs/find.py.\"\"\"\n",
        ),
        (
            "docs/conventions/c.md",
            "[the bug](../trackers/ledgers/bugs/2026-a.md) and .codescout/box/state/bugs/x\n",
        ),
        (".codescout/audit/a.jsonl", "docs/trackers/ledgers/bugs/2026-a.md\n"),
    ]);
    let first_input = RelayoutInput {
        mapping: &m,
        old: scan_old(&tree),
        text_files: &tree.clone(),
        existing_boxes: boxes_of(&tree),
        reserved: reserved(),
        root_ledger: None,
        moved: Vec::new(),
        today: d(TODAY),
    };
    let first = plan_relayout(&first_input);
    assert_eq!(first.problems, Vec::<String>::new());
    assert!(!first.is_empty());
    assert_eq!(first.moves.len(), 7);
    assert_eq!(
        first
            .box_readmes
            .iter()
            .map(|(p, _)| p.as_str())
            .collect::<Vec<_>>(),
        [
            "docs/boxes/knowledge/readme.md",
            "docs/boxes/quality/readme.md",
            "docs/boxes/recon/readme.md",
            "docs/boxes/runtime/readme.md",
        ]
    );
    // Deterministic: every list is sorted, and a second call gives the same plan.
    assert!(is_sorted(&first.moves));
    assert!(is_sorted(&first.readmes));
    assert!(is_sorted(&first.box_readmes));
    assert!(is_sorted(&first.verb_dirs));
    assert!(is_sorted(&first.by_hand));
    assert!(first.rewrites.windows(2).all(|w| w[0].path <= w[1].path));
    assert_eq!(plan_relayout(&first_input), first);

    apply(&mut tree, &first);
    assert!(tree
        .keys()
        .all(|p| !p.starts_with("docs/trackers/ledgers/")));
    assert_eq!(
        tree["docs/boxes/quality/bugs/2026-a.md"],
        "---\ntitle: A\nsource: docs/trackers/ledgers/bugs/2026-b.md\n---\nSee [[knowledge-horizon]], docs/boxes/quality/bugs/2026-b.md and [b](2026-b.md).\n"
    );
    assert_eq!(
        tree["docs/boxes/quality/bugs/scripts/find.py"],
        "\"\"\"Find. Lives in docs/boxes/quality/bugs/scripts/find.py.\"\"\"\n"
    );
    assert_eq!(
        tree["docs/boxes/recon/recon/readme.md"],
        "---\r\ntitle: Recon\r\nlifetime: stream\r\nexit_when: done\r\n---\r\nSee docs/boxes/recon/recon/x.md\r\n"
    );

    let second = plan_relayout(&RelayoutInput {
        mapping: &m,
        old: scan_old(&tree),
        text_files: &tree,
        existing_boxes: boxes_of(&tree),
        reserved: reserved(),
        root_ledger: None,
        moved: Vec::new(),
        today: d(TODAY),
    });
    assert!(second.is_empty(), "{second:#?}");
    // `skipped` says what was not read; it is no work left.
    assert_eq!(second.skipped, [".codescout/audit/"]);
}

// ---- fix round 1 ------------------------------------------------------------------------

/// The tree of a box `runtime` that holds the collections `runtime` and `residuals`, each with
/// verbs and state, and a note that cites a verb in both its old and its new form.
fn runtime_tree(with_runtime_scripts: bool) -> BTreeMap<String, String> {
    let mut tree = files(&[
        ("docs/trackers/ledgers/runtime/readme.md", &readme("Runtime")),
        ("docs/trackers/streams/residuals/readme.md", &readme("Residuals")),
        (
            ".codescout/box/scripts/residuals/x.py",
            "# .codescout/box/scripts/residuals/x.py\n",
        ),
        (".codescout/box/state/residuals/t.json", "{}\n"),
        (".codescout/box/state/runtime/s.json", "{}\n"),
        (
            "docs/notes.md",
            "old .codescout/box/scripts/residuals/x.py new docs/boxes/runtime/residuals/scripts/x.py\n",
        ),
    ]);
    if with_runtime_scripts {
        tree.insert(".codescout/box/scripts/runtime/a.py".into(), "a\n".into());
    }
    tree
}

fn runtime_plan(
    m: &Mapping,
    tree: &BTreeMap<String, String>,
    root_ledger: Option<&str>,
) -> RelayoutPlan {
    plan_relayout(&RelayoutInput {
        mapping: m,
        old: scan_old(tree),
        text_files: tree,
        existing_boxes: boxes_of(tree),
        reserved: reserved(),
        root_ledger: root_ledger.map(str::to_string),
        moved: Vec::new(),
        today: d(TODAY),
    })
}

#[test]
fn a_box_named_like_its_collection_takes_every_verb_folder_once() {
    let m = mapping(r#"{"boxes": {"runtime": ["runtime", "residuals"]}}"#);
    let mut tree = runtime_tree(true);
    let plan = runtime_plan(&m, &tree, None);
    assert_eq!(plan.problems, Vec::<String>::new());
    apply(&mut tree, &plan);
    for path in [
        "docs/boxes/runtime/residuals/scripts/x.py",
        "docs/boxes/runtime/runtime/scripts/a.py",
        ".codescout/box/state/runtime/residuals/t.json",
        ".codescout/box/state/runtime/runtime/s.json",
    ] {
        assert!(
            tree.contains_key(path),
            "{path} missing: {:#?}",
            tree.keys()
        );
    }
    // A citation already in its new form is left; the old one is rewritten once.
    assert_eq!(
        tree["docs/notes.md"],
        "old docs/boxes/runtime/residuals/scripts/x.py new docs/boxes/runtime/residuals/scripts/x.py\n"
    );
    assert_eq!(
        tree["docs/boxes/runtime/residuals/scripts/x.py"],
        "# docs/boxes/runtime/residuals/scripts/x.py\n"
    );
    let second = runtime_plan(&m, &tree, None);
    assert!(second.is_empty(), "{second:#?}");
}

// The root ledger's verbs are the root verbs, files at the top of the old scripts folder: the
// planner plans no folder for them (`codescout box migrate` moves those files to
// `docs/boxes/scripts/`). Its state folder nests like any other.
// mutation: plan a scripts folder for the root ledger, or skip its state folder.
#[test]
fn the_root_ledger_keeps_its_verbs_at_the_root_and_moves_its_state() {
    let m = mapping(r#"{"boxes": {"runtime": ["runtime", "residuals"]}}"#);
    let mut tree = runtime_tree(false);
    let plan = runtime_plan(&m, &tree, Some("runtime/runtime"));
    assert_eq!(
        plan.verb_dirs,
        pairs(&[
            (
                ".codescout/box/scripts/residuals",
                "docs/boxes/runtime/residuals/scripts"
            ),
            (
                ".codescout/box/state/residuals",
                ".codescout/box/state/runtime/residuals"
            ),
            (
                ".codescout/box/state/runtime",
                ".codescout/box/state/runtime/runtime"
            ),
        ])
    );
    apply(&mut tree, &plan);
    assert!(tree.contains_key("docs/boxes/runtime/residuals/scripts/x.py"));
    assert!(tree.contains_key(".codescout/box/state/runtime/runtime/s.json"));
    assert!(runtime_plan(&m, &tree, Some("runtime/runtime")).is_empty());
}

#[test]
fn a_path_already_in_the_new_form_of_any_pair_is_left() {
    let paths = pairs(&[
        (
            ".codescout/box/scripts/residuals",
            ".codescout/box/scripts/runtime/residuals",
        ),
        (
            ".codescout/box/scripts/runtime",
            ".codescout/box/scripts/runtime/runtime",
        ),
    ]);
    let text = ".codescout/box/scripts/runtime/residuals/x.py .codescout/box/scripts/residuals/x.py .codescout/box/scripts/runtime/a.py";
    assert_eq!(
        rewrite_citations(text, &paths, &[]),
        (
            ".codescout/box/scripts/runtime/residuals/x.py .codescout/box/scripts/runtime/residuals/x.py .codescout/box/scripts/runtime/runtime/a.py".to_string(),
            2
        )
    );
}

#[test]
fn a_title_block_with_a_blank_line_keeps_lifetime_out_of_the_scalar() {
    let block = "---\ntitle: |\n  First\n\n  Second\nentry_kinds: [f]\n---\n";
    let m = Mapping::default();
    let plan = plan_of(
        &m,
        vec![old("ledgers", "b", &["readme.md"], Some(block))],
        &files(&[]),
    );
    assert_eq!(
        plan.readmes,
        pairs(&[(
            "docs/boxes/b/b/readme.md",
            "---\ntitle: |\n  First\n\n  Second\nlifetime: ledger\nentry_kinds: [f]\n---\n"
        )])
    );
    // A blank line that no indented line follows ends the value.
    let blank_end = "---\ntitle: A\n\nentry_kinds: [f]\n---\n";
    let plan = plan_of(
        &m,
        vec![old("ledgers", "b", &["readme.md"], Some(blank_end))],
        &files(&[]),
    );
    assert_eq!(
        plan.readmes[0].1,
        "---\ntitle: A\nlifetime: ledger\n\nentry_kinds: [f]\n---\n"
    );
}

#[test]
fn a_box_readme_has_no_summary_when_its_first_collection_has_none() {
    let m = Mapping::default();
    let plan = plan_of(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &["readme.md"],
            Some(&readme("Bugs")),
        )],
        &files(&[]),
    );
    assert_eq!(
        plan.box_readmes,
        pairs(&[(
            "docs/boxes/bugs/readme.md",
            "---\nkind: box\ntitle: Bugs\n---\n\n# Bugs\n"
        )])
    );
}

// A mapping that puts a collection a first run already moved into another box cannot be applied:
// migrate moves collections out of `docs/trackers`, not between boxes. The problem names where the
// collection is and the move that regroups it, not only that it does not exist.
// mutation: the problem keeps the old text, which says no collection exists.
#[test]
fn a_mapping_that_regroups_a_moved_collection_names_where_it_is_and_the_git_mv() {
    let m = mapping(r#"{"boxes": {"runtime": ["recon", "ghost"]}}"#);
    let tf = files(&[("docs/boxes/recon/recon/readme.md", &readme("Recon"))]);
    let plan = plan_of(&m, Vec::new(), &tf);
    assert_eq!(
        plan.problems,
        [
            "the mapping puts ghost in runtime, and no collection ghost exists in docs/trackers or in docs/boxes/runtime",
            "the mapping puts recon in runtime, and recon is already in box recon: migrate does not move a collection between boxes; run git mv docs/boxes/recon/recon docs/boxes/runtime/recon (and its folders under .codescout/box/scripts and .codescout/box/state, if it has any), then run it again",
        ]
    );
}

// A rerun after a late branch: a file an earlier run moved still points, by a relative link, at a
// collection that moves only now. The link is rewritten like one in a file that moves in this run,
// and a link that holds, or that points at a place nothing moves, is left alone.
// mutation: a file that stays where it is has its relative links skipped.
#[test]
fn a_rerun_rewrites_a_relative_link_in_a_file_an_earlier_run_moved() {
    let m = Mapping::default();
    let tf = files(&[
        ("docs/boxes/bugs/bugs/readme.md", &readme("Bugs")),
        (
            "docs/boxes/bugs/bugs/e.md",
            "[late](../../../trackers/ledgers/recon/y.md) [kept](../../../../README.md) [same](readme.md)\n",
        ),
    ]);
    let mut i = input(
        &m,
        vec![old(
            "ledgers",
            "recon",
            &["readme.md", "y.md"],
            Some(&readme("Recon")),
        )],
        &tf,
    );
    i.moved = pairs(&[("docs/trackers/ledgers/bugs", "docs/boxes/bugs/bugs")]);
    let plan = plan_relayout(&i);
    assert_eq!(plan.by_hand, Vec::<(String, String)>::new());
    let e = plan
        .rewrites
        .iter()
        .find(|r| r.path == "docs/boxes/bugs/bugs/e.md")
        .unwrap_or_else(|| panic!("e.md is not rewritten: {:#?}", plan.rewrites));
    assert_eq!(
        e.text,
        "[late](../../recon/recon/y.md) [kept](../../../../README.md) [same](readme.md)\n"
    );
    assert_eq!(e.count, 1);
}

// A late branch cites an entry of a collection an earlier run moved: the citation is rewritten, and
// a pair whose old folder moves now is left to the move.
// mutation: leave `moved` out of the rewriter's paths, or let a `moved` pair win over a folder that
// moves now.
#[test]
fn a_citation_of_a_collection_an_earlier_run_moved_is_rewritten() {
    let m = Mapping::default();
    let tf = files(&[
        ("docs/boxes/quality/bugs/readme.md", &readme("Bugs")),
        (
            "docs/late.md",
            "See docs/trackers/ledgers/bugs/x.md and docs/trackers/ledgers/recon/y.md.\n",
        ),
    ]);
    let mut i = input(
        &m,
        vec![old(
            "ledgers",
            "recon",
            &["readme.md"],
            Some(&readme("Recon")),
        )],
        &tf,
    );
    i.moved = pairs(&[
        ("docs/trackers/ledgers/bugs", "docs/boxes/quality/bugs"),
        ("docs/trackers/ledgers/recon", "docs/boxes/elsewhere/recon"),
    ]);
    let plan = plan_relayout(&i);
    assert_eq!(plan.problems, Vec::<String>::new());
    assert_eq!(plan.rewrites.len(), 1, "{:?}", plan.rewrites);
    assert_eq!(
        plan.rewrites[0].text,
        "See docs/boxes/quality/bugs/x.md and docs/boxes/recon/recon/y.md.\n"
    );
    assert_eq!(plan.rewrites[0].count, 2);
    // With nothing left to move, the citation alone keeps the plan from being empty.
    let mut i = input(&m, Vec::new(), &tf);
    i.moved = pairs(&[("docs/trackers/ledgers/bugs", "docs/boxes/quality/bugs")]);
    assert!(!plan_relayout(&i).is_empty());
}

// A late branch cites a collection by its old key (`[[bugs]]`) after the first run gave the readme
// the key `<box>-<collection>`: a rerun rewrites it like the first run did, for a collection an
// earlier run moved and for a late folder that moves now. An old key that is a box key, or that a
// document of the repository holds, keeps its citations: they resolve.
// mutation: give no key pair to an earlier-moved collection or a readme-less late folder, or
// rewrite a key some document holds.
#[test]
fn a_rerun_rewrites_the_old_key_of_a_collection_an_earlier_run_moved() {
    let m = mapping(r#"{"boxes": {"quality": ["bugs", "recon", "notes"]}}"#);
    let tf = files(&[
        (
            "docs/boxes/quality/readme.md",
            "---\nkind: box\ntitle: Quality\n---\n",
        ),
        ("docs/boxes/quality/bugs/readme.md", &readme("Bugs")),
        ("docs/boxes/quality/recon/readme.md", &readme("Recon")),
        ("docs/boxes/quality/notes/readme.md", &readme("Notes")),
        (
            "docs/boxes/runtime/readme.md",
            "---\nkind: box\ntitle: Runtime\n---\n",
        ),
        ("docs/boxes/runtime/runtime/readme.md", &readme("Runtime")),
        // A document holds the key `notes`: `[[notes]]` resolves to it.
        ("docs/notes.md", "A page.\n"),
        ("docs/trackers/ledgers/bugs/2026-12-01-late.md", "late\n"),
        (
            "docs/late.md",
            "[[bugs]], [[recon#F-1]], [[notes]], [[runtime]]\n",
        ),
    ]);
    let mut i = input(
        &m,
        vec![old("ledgers", "bugs", &["2026-12-01-late.md"], None)],
        &tf,
    );
    i.existing_boxes = ["quality", "runtime"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    i.moved = pairs(&[
        ("docs/trackers/streams/recon", "docs/boxes/quality/recon"),
        ("docs/trackers/ledgers/notes", "docs/boxes/quality/notes"),
        (
            "docs/trackers/ledgers/runtime",
            "docs/boxes/runtime/runtime",
        ),
    ]);
    let plan = plan_relayout(&i);
    assert_eq!(plan.problems, Vec::<String>::new());
    assert_eq!(
        plan.keys,
        pairs(&[("bugs", "quality-bugs"), ("recon", "quality-recon")])
    );
    assert!(
        plan.rewrites.contains(&Rewrite {
            path: "docs/late.md".into(),
            text: "[[quality-bugs]], [[quality-recon#F-1]], [[notes]], [[runtime]]\n".into(),
            count: 2,
        }),
        "{:?}",
        plan.rewrites
    );
    // With nothing left to move and nothing to rewrite, the key pairs alone are no work.
    let tf = files(&[("docs/boxes/quality/recon/readme.md", &readme("Recon"))]);
    let none = Mapping::default();
    let mut i = input(&none, Vec::new(), &tf);
    i.moved = pairs(&[("docs/trackers/streams/recon", "docs/boxes/quality/recon")]);
    let plan = plan_relayout(&i);
    assert_eq!(plan.keys, pairs(&[("recon", "quality-recon")]));
    assert!(plan.is_empty(), "{plan:?}");
}

// An archived entry lands in its collection folder, not in an `archive/` below it, so a citation of
// it drops the `archive/`: for a collection that moves now, and for one an earlier run moved. A
// second pass over the rewritten text changes nothing.
// mutation: drop the `<old>/archive` pairs, or let the shorter folder pair win over them.
#[test]
fn a_citation_of_an_archived_entry_points_where_the_entry_lands() {
    let m = Mapping::default();
    let note = "Fixed: docs/trackers/ledgers/bugs/archive/x.md, done: docs/trackers/streams/recon/archive/y.md, live: docs/trackers/ledgers/bugs/z.md\n";
    let tf = files(&[
        ("docs/boxes/recon/recon/readme.md", &readme("Recon")),
        ("docs/note.md", note),
    ]);
    let mut i = input(
        &m,
        vec![old(
            "ledgers",
            "bugs",
            &["readme.md", "archive/x.md", "z.md"],
            Some(&readme("Bugs")),
        )],
        &tf,
    );
    i.moved = pairs(&[("docs/trackers/streams/recon", "docs/boxes/recon/recon")]);
    let plan = plan_relayout(&i);
    assert_eq!(plan.problems, Vec::<String>::new());
    let rewritten = plan
        .rewrites
        .iter()
        .find(|r| r.path == "docs/note.md")
        .unwrap_or_else(|| panic!("{:?}", plan.rewrites));
    assert_eq!(
        rewritten.text,
        "Fixed: docs/boxes/bugs/bugs/x.md, done: docs/boxes/recon/recon/y.md, live: docs/boxes/bugs/bugs/z.md\n"
    );
    assert_eq!(rewritten.count, 3);
    assert_eq!(
        rewrite_citations(
            &rewritten.text,
            &pairs(&[
                ("docs/trackers/ledgers/bugs", "docs/boxes/bugs/bugs"),
                ("docs/trackers/ledgers/bugs/archive", "docs/boxes/bugs/bugs"),
            ]),
            &[]
        ),
        (rewritten.text.clone(), 0)
    );
}
