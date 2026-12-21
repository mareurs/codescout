use serde_json::{json, Value};

use super::*;
use crate::librarian::lifecycle::collection::collection_readme;
use crate::librarian::lifecycle::schema::parse_schema;
use crate::librarian::tracker_migration::mapping::{
    parse_mapping, ExtraRecordSpec, IndexTableSpec, Override, PossibleSpec, SectionSpec,
    SourceSpec, StatusSource,
};
use crate::librarian::tracker_migration::records::partition_problems;
use crate::markdown::frontmatter::{self, Frontmatter};

const X: &str = "docs/trackers/x.md";
const F1_PATH: &str = "docs/boxes/quality/x/2026-08-01-first-thing.md";
const F2_PATH: &str = "docs/boxes/quality/x/2026-08-02-second-thing.md";
const README: &str = "docs/boxes/quality/x/readme.md";
const BOX_README: &str = "docs/boxes/quality/readme.md";
const F1_ROW: &str = "| F-1 | open | First, see F-2 | 2026-08-01 |";
const F2_ROW: &str = "| F-2 | fixed | Second | 2026-08-02 |";

/// Lines 1-3 frontmatter; 4-12 preamble and index (header 8, rows F-1 at 10 and F-2 at 11);
/// F-1 13-17; F-2 18-22.
const TRACKER: &str = "\
---
title: X log
---
# X log

Preamble cites F-2.

| ID | Status | Title | Opened |
|---|---|---|---|
| F-1 | open | First, see F-2 | 2026-08-01 |
| F-2 | fixed | Second | 2026-08-02 |

## F-1 — First thing

**Status:** open
See F-2 and [F-2](x.md).

## F-2 — Second thing

**Status:** fixed
**Closed:** 2026-09-01
Body two.
";

/// Lines 13-17 rewritten (`F-2` defined; the link text is left), blank line 17 dropped
/// before the row line, and the row verbatim.
const F1_BODY: &str = "## F-1 — First thing\n\n**Status:** open\nSee [[quality-x:F-2]] and [F-2](x.md).\n\n**Index row:** | F-1 | open | First, see F-2 | 2026-08-01 |";
const F2_BODY: &str = "## F-2 — Second thing\n\n**Status:** fixed\n**Closed:** 2026-09-01\nBody two.\n\n**Index row:** | F-2 | fixed | Second | 2026-08-02 |";
/// `readme_body`, then lines 4-12 rewritten: prose and table cells alike.
const README_BODY: &str = "Findings of x.\n\n# X log\n\nPreamble cites [[quality-x:F-2]].\n\n| ID | Status | Title | Opened |\n|---|---|---|---|\n| [[quality-x:F-1]] | open | First, see [[quality-x:F-2]] | 2026-08-01 |\n| [[quality-x:F-2]] | fixed | Second | 2026-08-02 |";

const BASE: &str = r#"
readme_body = "Findings of x."
entry_kind = "finding"
status_source = "body_label"
sidecar = "retire"

[[sources]]
path = "docs/trackers/x.md"
kind = "file"

[target]
box = "quality"
lifetime = "ledger"

[schema]
entry_kinds = ["finding"]
initial_status = "open"
hot_cap = 10
stale_after = "30d"

[schema.statuses]
open = "open"
parked = "deferred"
fixed = "terminal"

[status_map]
open = "open"
fixed = "fixed"

[columns]
opened = "created"

[[sections]]
source = "docs/trackers/x.md"
start = 4
to = "readme"
"#;

fn d(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn mapping() -> Mapping {
    parse_mapping(BASE).expect("BASE parses")
}

/// A `file` source whose every line was last changed on 2026-08-10.
fn source(path: &str, text: &str) -> SourceText {
    SourceText {
        path: path.into(),
        kind: SourceKind::File,
        text: text.into(),
        blame: vec![d("2026-08-10"); text.lines().count()],
        fixed_stem: None,
    }
}

fn plan_with(
    m: &Mapping,
    sources: Vec<SourceText>,
    other: &BTreeMap<String, String>,
    keys: &BTreeMap<String, BTreeSet<String>>,
    existing: Option<(&CollectionSchema, Option<&str>, Vec<ExistingEntry>)>,
) -> MigrationPlan {
    plan_migration(&MigrationInput {
        mapping: m,
        sources,
        other_markdown: other,
        key_paths: keys,
        existing,
        reserved: &BTreeSet::new(),
        now: d("2026-11-16"),
    })
}

fn plan(m: &Mapping, text: &str) -> MigrationPlan {
    plan_with(
        m,
        vec![source(X, text)],
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    )
}

fn body(text: &str) -> String {
    frontmatter::parse(text)
        .unwrap()
        .1
        .trim_matches('\n')
        .to_string()
}

fn fm(text: &str) -> Frontmatter {
    frontmatter::parse(text).unwrap().0.unwrap()
}

fn assert_problem(p: &MigrationPlan, msg: &str) {
    assert!(
        p.problems.iter().any(|x| x == msg),
        "missing {msg:?} in {:#?}",
        p.problems
    );
}

fn no_problems(p: &MigrationPlan) {
    assert_eq!(p.problems, Vec::<String>::new());
}

fn keys(p: &MigrationPlan) -> Vec<&str> {
    p.writes.keys().map(String::as_str).collect()
}

/// A mapping names a box and a lifetime: the collection goes to `docs/boxes/<box>/<stem>`, its
/// readme says the lifetime, its key (and so the key every rewritten citation takes) is the readme
/// key `<box>-<collection>`, and the readme of the missing box is planned. Breaks if the folder,
/// the lifetime line, the key or the box readme is the old layout's or missing.
#[test]
fn a_mapping_targets_a_box_and_a_lifetime() {
    let p = plan(&mapping(), TRACKER);
    no_problems(&p);
    assert_eq!(p.target_dir, "docs/boxes/quality/x");
    assert_eq!(p.readme_path.as_deref(), Some(README));
    assert_eq!(fm(&p.writes[README]).extra["lifetime"], json!("ledger"));
    assert!(!fm(&p.writes[README]).extra.contains_key("ended"));
    assert_eq!((p.old_key.as_str(), p.new_key.as_str()), ("x", "quality-x"));
    assert_eq!(
        p.writes[BOX_README],
        "---\nkind: box\ntitle: Quality\n---\n\n# Quality\n"
    );
}

/// `ended = true` on a stream writes `ended: <today>` into the readme. An ended stream holds only
/// terminal entries (`box end` ends a stream only then), so the open F-1 is refused with the keys
/// that settle it and its entry is not planned, while the terminal F-2 is (review I2, scenario
/// F). Breaks if the line is not written or carries another date, or if an open record is planned
/// into an ended stream (apply would write it and delete the source).
#[test]
fn ended_writes_the_ended_line() {
    let p = plan(&ended_stream(), TRACKER);
    assert_eq!(
        p.problems,
        vec!["F-1: target.ended is true, and the status \"open\" is not terminal. Map it to a terminal status in status_map, or set overrides.F-1.status."]
    );
    let readme = fm(&p.writes[README]);
    assert_eq!(readme.extra["lifetime"], json!("stream"));
    assert_eq!(readme.extra["ended"], json!("2026-11-16"));
    assert_eq!(keys(&p), vec![BOX_README, F2_PATH, README]);
}

/// `target.collection` names the collection; without it the collection takes the stem of the
/// first source. Breaks if the name is ignored, or the default is not the stem.
#[test]
fn the_collection_is_the_stem_unless_the_mapping_names_it() {
    let text = BASE.replace(
        "lifetime = \"ledger\"",
        "lifetime = \"ledger\"\ncollection = \"findings\"",
    );
    let p = plan(&parse_mapping(&text).unwrap(), TRACKER);
    no_problems(&p);
    assert_eq!(p.target_dir, "docs/boxes/quality/findings");
    assert_eq!(p.new_key, "quality-findings");
    assert!(p
        .writes
        .contains_key("docs/boxes/quality/findings/2026-08-01-first-thing.md"));
    assert!(body(&p.writes["docs/boxes/quality/findings/readme.md"])
        .contains("Preamble cites [[quality-findings:F-2]]."));
}

/// The box readme is planned only when the box has none: a readme at `docs/boxes/<box>/readme.md`
/// (its key is the box key) stops it. Breaks if an existing box readme is overwritten.
#[test]
fn the_box_readme_is_planned_only_when_the_box_is_missing() {
    let keys_held = BTreeMap::from([("quality".to_string(), set(&[BOX_README]))]);
    let p = plan_with(
        &mapping(),
        vec![source(X, TRACKER)],
        &BTreeMap::new(),
        &keys_held,
        None,
    );
    no_problems(&p);
    assert!(!p.writes.contains_key(BOX_README), "{:?}", keys(&p));
    assert!(p.writes.contains_key(README));
}

/// The readme key `<box>-<collection>` and, for a box the plan makes, the box key must be free:
/// a document elsewhere that holds one is a problem that names it and the target key to change.
/// The join can collide across boxes too: `a-b/c` and `a/b-c` both give `a-b-c`. Breaks if a clash
/// is planned over in silence.
#[test]
fn a_readme_key_held_elsewhere_is_a_problem() {
    let keys_held = BTreeMap::from([
        ("quality-x".to_string(), set(&["docs/notes/quality-x.md"])),
        ("quality".to_string(), set(&["docs/notes/quality.md"])),
    ]);
    let p = plan_with(
        &mapping(),
        vec![source(X, TRACKER)],
        &BTreeMap::new(),
        &keys_held,
        None,
    );
    assert_eq!(
        p.problems,
        vec![
            "the collection readme key quality-x is already used by docs/notes/quality-x.md. Set target.collection or target.box.",
            "the box key quality is already used by docs/notes/quality.md. Set target.box.",
        ]
    );

    let joined = parse_mapping(&BASE.replace("box = \"quality\"", "box = \"a\"").replace(
        "lifetime = \"ledger\"",
        "lifetime = \"ledger\"\ncollection = \"b-c\"",
    ))
    .unwrap();
    let keys_held = BTreeMap::from([("a-b-c".to_string(), set(&["docs/boxes/a-b/c/readme.md"]))]);
    let p = plan_with(
        &joined,
        vec![source(X, TRACKER)],
        &BTreeMap::new(),
        &keys_held,
        None,
    );
    assert_eq!(p.target_dir, "docs/boxes/a/b-c");
    assert_eq!(
        p.problems,
        vec!["the collection readme key a-b-c is already used by docs/boxes/a-b/c/readme.md. Set target.collection or target.box."]
    );
}

/// `plan_migration` with the words `codescout box` reserves.
fn plan_reserved(m: &Mapping, path: &str, reserved: &[&str]) -> MigrationPlan {
    plan_migration(&MigrationInput {
        mapping: m,
        sources: vec![source(path, TRACKER)],
        other_markdown: &BTreeMap::new(),
        key_paths: &BTreeMap::new(),
        existing: None,
        reserved: &set(reserved),
        now: d("2026-11-16"),
    })
}

const RESERVED_WHY: &str = "is reserved: codescout box reads it as a command or a verb";

/// A box named by a reserved word is never opened by `codescout box <name>`; `box new` and `box
/// migrate` refuse it, so the plan does. Breaks if `target.box` is not checked against the set.
#[test]
fn a_reserved_box_name_is_a_problem() {
    let m = parse_mapping(&BASE.replace("box = \"quality\"", "box = \"help\"")).unwrap();
    let p = plan_reserved(&m, X, &["help", "timeline"]);
    assert_eq!(
        p.problems,
        vec![format!(
            "target.box \"help\" {RESERVED_WHY}. Set target.box."
        )]
    );
}

/// The same for a collection that `target.collection` names. Breaks if the named collection is
/// not checked.
#[test]
fn a_reserved_collection_name_is_a_problem() {
    let m = parse_mapping(&BASE.replace(
        "lifetime = \"ledger\"",
        "lifetime = \"ledger\"\ncollection = \"timeline\"",
    ))
    .unwrap();
    let p = plan_reserved(&m, X, &["help", "timeline"]);
    assert_eq!(
        p.problems,
        vec![format!(
            "target.collection \"timeline\" {RESERVED_WHY}. Set target.collection."
        )]
    );
}

/// A collection named by the stem of its first source (`decisions.md`) is checked too, and the
/// refusal names the source the name came from. Breaks if only an explicit name is checked.
#[test]
fn a_reserved_stem_is_a_problem_that_names_its_source() {
    let path = "docs/trackers/decisions.md";
    let m = parse_mapping(&BASE.replace(X, path)).unwrap();
    let p = plan_reserved(&m, path, &["decisions", "help"]);
    assert_eq!(
        p.problems,
        vec![format!(
            "the collection takes the stem of {path}, \"decisions\", which {RESERVED_WHY}. Set target.collection."
        )]
    );
}

/// `plan_migration` is public and `Mapping` can be built without `parse_mapping`: a box or a
/// collection that is no plain name, and a lifetime that is no lifetime, come back as problems,
/// not as a panic. Breaks if the planner trusts the mapping's names or lifetime.
#[test]
fn a_hand_built_mapping_with_bad_names_is_a_problem_not_a_panic() {
    let mut m = mapping();
    m.target.r#box = "Bad Box".into();
    m.target.collection = Some("a/b".into());
    let p = plan(&m, TRACKER);
    assert_eq!(
        p.problems,
        vec![
            "target.box \"Bad Box\" is not a plain name. Use lowercase letters and digits, with one hyphen between runs, and not 16 hex digits.",
            "target.collection \"a/b\" is not a plain name. Use lowercase letters and digits, with one hyphen between runs, and not 16 hex digits.",
        ]
    );
    assert!(
        p.writes.is_empty() && p.deletes.is_empty(),
        "{:?}",
        keys(&p)
    );

    let mut m = mapping();
    m.target.lifetime = "ledgers".into();
    let p = plan(&m, TRACKER);
    assert!(
        p.problems.iter().any(|x| x.contains("lifetime")),
        "{:?}",
        p.problems
    );
    assert!(!p.writes.contains_key(README));
}

#[test]
fn a_migrated_entry_carries_no_log() {
    let p = plan(&mapping(), TRACKER);
    no_problems(&p);
    for path in [F1_PATH, F2_PATH] {
        let text = &p.writes[path];
        assert!(!text.contains("log:"), "{text}");
        let parsed = fm(text);
        assert!(!parsed.extra.contains_key("log"), "{text}");
        let meta = crate::librarian::lifecycle::entry::parse_entry(&parsed).unwrap();
        assert!(meta.log.is_empty(), "{text}");
    }
}

fn range_of<'a>(p: &'a MigrationPlan, token: &str) -> &'a OwnedRange {
    p.ranges
        .iter()
        .find(|r| matches!(&r.owner, Owner::Record { token: Some(t), .. } if t == token))
        .unwrap_or_else(|| panic!("no range for {token}: {:#?}", p.ranges))
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn slug_override(slug: &str) -> Override {
    Override {
        slug: Some(slug.into()),
        ..no_override()
    }
}

fn no_override() -> Override {
    Override {
        status: None,
        created: None,
        closed: None,
        revisit_by: None,
        slug: None,
        fields: BTreeMap::new(),
    }
}

/// Breaks if the readme or an entry is not written, a body loses the rewrite or the row line,
/// the source or the sidecar is not deleted, or the review lists change.
#[test]
fn a_two_record_tracker_plans_two_entries_and_a_readme() {
    let p = plan(&mapping(), TRACKER);
    no_problems(&p);
    assert_eq!(p.target_dir, "docs/boxes/quality/x");
    assert_eq!(p.readme_path.as_deref(), Some(README));
    assert_eq!(keys(&p), vec![BOX_README, F1_PATH, F2_PATH, README]);
    assert_eq!(body(&p.writes[F1_PATH]), F1_BODY);
    assert_eq!(body(&p.writes[F2_PATH]), F2_BODY);
    assert_eq!(body(&p.writes[README]), README_BODY);
    let f1 = fm(&p.writes[F1_PATH]);
    assert_eq!(f1.status.as_deref(), Some("open"));
    assert_eq!(f1.title.as_deref(), Some("First thing"));
    assert_eq!(f1.extra["created"], json!("2026-08-01"));
    assert_eq!(f1.extra["entry_kind"], json!("finding"));
    // TRACKER declares no sidecar, so only the source goes.
    assert_eq!(p.deletes, set(&[X]));
    assert_eq!(p.defined, set(&["F-1", "F-2"]));
    assert_eq!((p.old_key.as_str(), p.new_key.as_str()), ("x", "quality-x"));
    assert_eq!(
        p.review.derived_dates,
        vec!["F-1: status_since", "F-2: status_since"]
    );
    assert_eq!(
        p.review.skipped_rewrites,
        vec!["F-1: 1 rewritten, skipped 1 in link text, 0 in URLs, 0 next to ( or !"]
    );
    assert!(p.review.no_row.is_empty() && p.review.row_only.is_empty());
}

/// A terminal record is archived where it stands: flat in the collection folder, with
/// `archived: <today>` in its frontmatter; a live record has no such line. Breaks if a terminal
/// entry goes to an `archive/` folder (no place below a collection), loses its closed date, or a
/// live entry is archived.
#[test]
fn a_terminal_record_is_archived_where_it_stands() {
    let p = plan(&mapping(), TRACKER);
    no_problems(&p);
    let f2 = fm(&p.writes[F2_PATH]);
    assert_eq!(f2.status.as_deref(), Some("fixed"));
    assert_eq!(f2.extra["closed"], json!("2026-09-01"));
    assert_eq!(f2.extra["created"], json!("2026-08-02"));
    assert_eq!(f2.extra["archived"], json!("2026-11-16"));
    assert!(
        p.writes.keys().all(|k| !k.contains("/archive/")),
        "{:?}",
        keys(&p)
    );
    let f1 = fm(&p.writes[F1_PATH]);
    assert!(!f1.extra.contains_key("closed") && !f1.extra.contains_key("archived"));
}

/// `ended = true` on a stream, BASE made a stream.
fn ended_stream() -> Mapping {
    let text = BASE
        .replace(
            "lifetime = \"ledger\"",
            "lifetime = \"stream\"\nended = true",
        )
        .replace(
            "hot_cap = 10",
            "exit_when = \"every finding is settled\"\nhot_cap = 10",
        );
    parse_mapping(&text).expect("an ended stream parses")
}

/// An ended stream whose records are all terminal: every entry sits flat in the collection folder
/// with an `archived:` line, and the readme says `ended:`. Breaks if an ended stream goes to
/// another folder, or a terminal record of it is refused.
#[test]
fn an_ended_stream_keeps_its_entries_in_its_folder() {
    let mut m = ended_stream();
    m.overrides.insert(
        "F-1".into(),
        Override {
            status: Some("fixed".into()),
            ..no_override()
        },
    );
    let p = plan(&m, TRACKER);
    no_problems(&p);
    assert_eq!(p.target_dir, "docs/boxes/quality/x");
    assert_eq!(keys(&p), vec![BOX_README, F1_PATH, F2_PATH, README]);
    for path in [F1_PATH, F2_PATH] {
        assert_eq!(fm(&p.writes[path]).extra["archived"], json!("2026-11-16"));
    }
    assert_eq!(fm(&p.writes[README]).extra["ended"], json!("2026-11-16"));
}

/// Breaks if a raw status that `status_map` lacks gets a default status.
#[test]
fn an_unmapped_status_is_a_problem() {
    let mut m = mapping();
    m.status_map.remove("fixed");
    let p = plan(&m, TRACKER);
    assert_problem(
            &p,
            "F-2: status value \"fixed\" is not in status_map. Add it to status_map, or set overrides.F-2.status.",
        );
    assert!(!p.writes.contains_key(F2_PATH));
}

/// A status of another type of the collection names the record, the kind and the override.
#[test]
fn a_status_outside_the_kinds_type_is_a_problem() {
    let schema = parse_schema(&fm(
        "---\ntitle: X\nlifetime: ledger\ntypes: [task, bug]\n---\n",
    ))
    .unwrap();
    let mut m = existing_mapping();
    m.entry_kind = crate::librarian::tracker_migration::mapping::EntryKindRule::One("task".into());
    let p = plan_with(
        &m,
        vec![source(X, TRACKER)],
        &BTreeMap::new(),
        &BTreeMap::new(),
        Some((&schema, None, Vec::new())),
    );
    assert_problem(
        &p,
        "F-2: status \"fixed\" is not a status of kind \"task\" (its statuses: blocked, done, dropped, open, superseded, taken). Set overrides.F-2.status.",
    );
}

/// `### F-1a — Sub` (line 17) is token-shaped and inside F-1. Breaks if the planner plans a
/// possible record that nothing settled, or refuses one that `possibles_inside` settled.
#[test]
fn an_unsettled_possible_record_is_a_problem() {
    let text = TRACKER.replace(
        "See F-2 and [F-2](x.md).\n",
        "See F-2 and [F-2](x.md).\n### F-1a — Sub\n",
    );
    let mut m = mapping();
    let p = plan(&m, &text);
    assert_problem(
            &p,
            "possible record F-1a at line 17 of docs/trackers/x.md is inside record F-1. Add it to records_extra or possibles_inside.",
        );
    m.possibles_inside.push(PossibleSpec {
        source: X.into(),
        line: 17,
    });
    let p = plan(&m, &text);
    no_problems(&p);
    assert_eq!(range_of(&p, "F-1").lines, 13..=18);
    assert!(body(&p.writes[F1_PATH]).contains("\n### F-1a — Sub\n"));
}

/// Row F-3 (line 12) has no heading. Breaks if the row-only record is lost, gets a range that
/// owns source lines, or its body is not the synthesised heading plus the row line.
#[test]
fn a_row_only_record_gets_a_synthesised_heading() {
    let row3 = "| F-3 | open | Third | 2026-08-03 |";
    let text = TRACKER.replace(&format!("{F2_ROW}\n"), &format!("{F2_ROW}\n{row3}\n"));
    let mut m = mapping();
    m.row_title_column = Some("Title".into());
    m.status_none = Some("open".into());
    let p = plan(&m, &text);
    no_problems(&p);
    let want = format!("## F-3 — Third\n\n**Index row:** {row3}");
    let path = "docs/boxes/quality/x/2026-08-03-third.md";
    assert_eq!(body(&p.writes[path]), want);
    assert_eq!(fm(&p.writes[path]).title.as_deref(), Some("Third"));
    let r = range_of(&p, "F-3");
    assert_eq!(r.source, X);
    assert!(r.lines.is_empty(), "{:?}", r.lines);
    assert_eq!(expected_body(&text, r, &p.defined, "x", "quality-x"), want);
    assert_eq!(p.review.row_only, vec!["F-3"]);
    assert!(p.defined.contains("F-3"));
    assert_eq!(range_of(&p, "F-1").lines, 14..=18);
}

/// The row of F-1 holds a bare `F-2`. Breaks if the row line is rewritten, moved, or appended
/// before the rewrite of the range.
#[test]
fn the_index_row_line_is_verbatim_and_not_rewritten() {
    let p = plan(&mapping(), TRACKER);
    let b = body(&p.writes[F1_PATH]);
    assert!(b.ends_with(&format!("\n\n**Index row:** {F1_ROW}")), "{b}");
    assert!(b.contains("See [[quality-x:F-2]] and"), "{b}");
    let r = range_of(&p, "F-1");
    assert_eq!(
        expected_body(TRACKER, r, &p.defined, "x", "quality-x"),
        F1_BODY
    );
    let mut no_row = r.clone();
    no_row.owner = Owner::Record {
        entry: F1_PATH.into(),
        token: Some("F-1".into()),
        heading: None,
        row: None,
    };
    assert_eq!(
        expected_body(TRACKER, &no_row, &p.defined, "x", "quality-x"),
        "## F-1 — First thing\n\n**Status:** open\nSee [[quality-x:F-2]] and [F-2](x.md).\n"
    );
}

/// Breaks if a mapped column is not written, a value its enum refuses is accepted, or a
/// column that names an undeclared field passes.
#[test]
fn columns_become_declared_fields() {
    let text = BASE.replace(
            "[schema.statuses]",
            "[schema.fields]\nlabel = { type = \"scalar\" }\narea = { type = \"enum\", values = [\"core\"] }\n\n[schema.statuses]",
        );
    let mut m = parse_mapping(&text).unwrap();
    m.columns.insert("Title".into(), "label".into());
    let p = plan(&m, TRACKER);
    no_problems(&p);
    assert_eq!(
        fm(&p.writes[F1_PATH]).extra["label"],
        json!("First, see F-2")
    );
    assert_eq!(fm(&p.writes[F2_PATH]).extra["label"], json!("Second"));

    m.columns.insert("status".into(), "area".into());
    m.columns.insert("id".into(), "nope".into());
    let p = plan(&m, TRACKER);
    assert_problem(
            &p,
            "F-1: the cell \"open\" of column \"status\" is not a value of field \"area\". Change the cell, or remove columns.status.",
        );
    assert_problem(
            &p,
            "F-2: the cell \"fixed\" of column \"status\" is not a value of field \"area\". Change the cell, or remove columns.status.",
        );
    assert_problem(
        &p,
        "columns.id names field \"nope\", which the collection does not declare",
    );
}

/// Breaks if a column mapped to a `ref` field is written or passes without a problem.
#[test]
fn a_column_mapped_to_a_ref_field_is_a_problem() {
    let text = BASE.replace(
        "[schema.statuses]",
        "[schema.fields]\ncase = { type = \"ref\", to = \"cases\" }\n\n[schema.statuses]",
    );
    let mut m = parse_mapping(&text).unwrap();
    m.columns.insert("Title".into(), "case".into());
    let p = plan(&m, TRACKER);
    assert_problem(
        &p,
        "F-1: column \"Title\" maps to the ref field \"case\", and a migration does not write refs. Remove columns.Title.",
    );
    assert!(
        !p.writes[F1_PATH].contains("case:"),
        "{}",
        p.writes[F1_PATH]
    );
}

/// Breaks if a column mapped to a `number` or `date` field is written or passes without a problem.
#[test]
fn a_column_mapped_to_a_number_or_date_field_is_a_problem() {
    for (ty, word) in [("number", "number"), ("date", "date")] {
        let text = BASE.replace(
            "[schema.statuses]",
            &format!("[schema.fields]\nwhen = {{ type = \"{ty}\" }}\n\n[schema.statuses]"),
        );
        let mut m = parse_mapping(&text).unwrap();
        m.columns.insert("Title".into(), "when".into());
        let p = plan(&m, TRACKER);
        assert_problem(
            &p,
            &format!("F-1: column \"Title\" maps to the {word} field \"when\", and a cell is text, not a {word}. Remove columns.Title."),
        );
        assert!(
            !p.writes[F1_PATH].contains("when:"),
            "{}",
            p.writes[F1_PATH]
        );
    }
}

/// Breaks if a `shorten` record keeps its source body, or is not listed in `shortened`.
#[test]
fn a_shortened_record_is_listed() {
    let mut m = mapping();
    m.shorten.insert("F-1".into(), "Short.".into());
    let p = plan(&m, TRACKER);
    no_problems(&p);
    assert_eq!(body(&p.writes[F1_PATH]), "Short.");
    assert_eq!(p.shortened, set(&[F1_PATH]));
    assert_eq!(body(&p.writes[F2_PATH]), F2_BODY);
}

/// Breaks if a key that another file holds is not refused, if the message does not name both
/// and the `slug` override, or if the override does not settle it.
#[test]
fn a_key_collision_names_the_slug_override() {
    let mut m = mapping();
    let held = BTreeMap::from([(
        "2026-08-01-first-thing".to_string(),
        set(&["docs/issues/2026-08-01-first-thing.md"]),
    )]);
    let p = plan_with(&m, vec![source(X, TRACKER)], &BTreeMap::new(), &held, None);
    assert_problem(
            &p,
            "F-1: the key 2026-08-01-first-thing is already used by docs/issues/2026-08-01-first-thing.md. Set overrides.F-1.slug.",
        );
    m.overrides.insert("F-1".into(), slug_override("first-alt"));
    let p = plan_with(&m, vec![source(X, TRACKER)], &BTreeMap::new(), &held, None);
    no_problems(&p);
    assert!(p
        .writes
        .contains_key("docs/boxes/quality/x/2026-08-01-first-alt.md"));
}

/// Breaks if a title with no ASCII letter or digit panics, passes, or names no override.
#[test]
fn an_unsluggable_title_is_refused_not_a_panic() {
    let text = "## R-1 — 日本語\n\n**Status:** open\n";
    let mut m = mapping();
    m.sections.clear();
    let p = plan(&m, text);
    assert_eq!(
        p.problems,
        vec!["R-1: the title \"日本語\" gives no file name. Set overrides.R-1.slug."]
    );
    m.overrides.insert("R-1".into(), slug_override("r-one"));
    let p = plan(&m, text);
    no_problems(&p);
    let path = "docs/boxes/quality/x/2026-08-10-r-one.md";
    assert_eq!(fm(&p.writes[path]).title.as_deref(), Some("日本語"));
}

/// The key space of a re-run holds the entries and the readme of the first run. Breaks if a
/// path that the plan writes, or a source it deletes, counts as a collision.
#[test]
fn a_rerun_does_not_collide_with_its_own_untracked_entries() {
    let m = mapping();
    let mut held = BTreeMap::from([
        ("2026-08-01-first-thing".to_string(), set(&[F1_PATH])),
        ("2026-08-02-second-thing".to_string(), set(&[F2_PATH])),
        ("x".to_string(), set(&[X])),
        ("quality-x".to_string(), set(&[README])),
        ("quality".to_string(), set(&[BOX_README])),
    ]);
    let p = plan_with(&m, vec![source(X, TRACKER)], &BTreeMap::new(), &held, None);
    no_problems(&p);
    held.insert(
        "quality-x".into(),
        set(&[README, "docs/boxes/other/quality-x.md"]),
    );
    let p = plan_with(&m, vec![source(X, TRACKER)], &BTreeMap::new(), &held, None);
    assert_eq!(
            p.problems,
            vec!["the collection readme key quality-x is already used by docs/boxes/other/quality-x.md. Set target.collection or target.box."]
        );
}

/// The key changes from the source stem to the readme key `<box>-<collection>`. Breaks if another
/// file's bare token is rewritten (a non-empty token set), if its old-key citation is left, if an
/// unchanged file is written, or if a named collection does not change the new key.
#[test]
fn a_key_change_rewrites_old_key_citations_in_other_files_only() {
    let other = BTreeMap::from([
        (
            "docs/notes.md".to_string(),
            "See F-1 and [[x:F-1]].\n".to_string(),
        ),
        ("docs/plain.md".to_string(), "See F-2.\n".to_string()),
    ]);
    let mut m = mapping();
    let p = plan_with(&m, vec![source(X, TRACKER)], &other, &BTreeMap::new(), None);
    no_problems(&p);
    assert_eq!(
        p.writes["docs/notes.md"],
        "See F-1 and [[quality-x:F-1]].\n"
    );
    assert!(!p.writes.contains_key("docs/plain.md"));

    m.target.collection = Some("y".into());
    let p = plan_with(&m, vec![source(X, TRACKER)], &other, &BTreeMap::new(), None);
    no_problems(&p);
    assert_eq!((p.old_key.as_str(), p.new_key.as_str()), ("x", "quality-y"));
    assert_eq!(
        p.writes["docs/notes.md"],
        "See F-1 and [[quality-y:F-1]].\n"
    );
    assert!(!p.writes.contains_key("docs/plain.md"));
    let f1 = &p.writes["docs/boxes/quality/y/2026-08-01-first-thing.md"];
    assert!(body(f1).contains("See [[quality-y:F-2]] and"));
}

/// A source whose stem is already the readme key (`quality-x.md` into `quality/x`) keeps its key:
/// nothing outside is rewritten and the bare tokens take that key. Breaks if a key change is
/// assumed when the two keys are equal.
#[test]
fn a_source_named_like_its_readme_key_keeps_its_key() {
    let path = "docs/trackers/quality-x.md";
    let text = BASE.replace(X, path).replace(
        "lifetime = \"ledger\"",
        "lifetime = \"ledger\"\ncollection = \"x\"",
    );
    let m = parse_mapping(&text).unwrap();
    let other = BTreeMap::from([(
        "docs/notes.md".to_string(),
        "[[quality-x:F-1]]\n".to_string(),
    )]);
    let p = plan_with(
        &m,
        vec![source(path, TRACKER)],
        &other,
        &BTreeMap::new(),
        None,
    );
    no_problems(&p);
    assert_eq!(
        (p.old_key.as_str(), p.new_key.as_str()),
        ("quality-x", "quality-x")
    );
    assert!(!p.writes.contains_key("docs/notes.md"));
    assert_eq!(body(&p.writes[F1_PATH]), F1_BODY);
}

fn existing_schema() -> CollectionSchema {
    let extra: BTreeMap<String, Value> = serde_json::from_value(json!({
        "lifetime": "ledger",
        "entry_kinds": ["finding"],
        "statuses": {"open": "open", "parked": "deferred", "fixed": "terminal"},
        "initial_status": "open"
    }))
    .unwrap();
    let text = collection_readme("X", &extra, "").unwrap();
    parse_schema(&fm(&text)).unwrap()
}

fn existing_mapping() -> Mapping {
    let mut m = mapping();
    m.target.existing = true;
    m.schema = None;
    m.sections[0].to = "drop".into();
    m
}

/// Breaks if an equal entry is written again, a missing one is not added, a changed one is
/// overwritten or skipped without a problem, or the readme is written in existing mode.
#[test]
fn existing_mode_adds_only_missing_tokens_and_refuses_a_changed_one() {
    let m = existing_mapping();
    let schema = existing_schema();
    let entry = |body: &str| ExistingEntry {
        rel_path: F1_PATH.into(),
        text: format!("---\nkind: entry\ntitle: First thing\n---\n\n{body}\n"),
        token: Some("F-1".into()),
    };
    let none = BTreeMap::new();
    let p = plan_with(
        &m,
        vec![source(X, TRACKER)],
        &none,
        &BTreeMap::new(),
        Some((&schema, None, vec![entry(F1_BODY)])),
    );
    no_problems(&p);
    assert_eq!(keys(&p), vec![F2_PATH]);
    assert_eq!(p.readme_path, None);
    assert!(matches!(&range_of(&p, "F-1").owner, Owner::Record { entry, .. } if entry == F1_PATH));
    assert_eq!(
        p.review.dropped,
        vec![
            "docs/trackers/x.md frontmatter title: \"X log\"",
            "docs/trackers/x.md lines 4-12 (\"# X log\")"
        ]
    );

    let p = plan_with(
        &m,
        vec![source(X, TRACKER)],
        &none,
        &BTreeMap::new(),
        Some((
            &schema,
            None,
            vec![entry("## F-1 — First thing\n\nChanged.")],
        )),
    );
    assert_eq!(
            p.problems,
            vec!["F-1: entry docs/boxes/quality/x/2026-08-01-first-thing.md exists and its body is not the body of the record at line 13 of docs/trackers/x.md. Make the two equal, or remove the entry."]
        );
    assert!(!p.writes.contains_key(F1_PATH));

    // A readme section has nowhere to go when the readme is not written.
    let mut m = existing_mapping();
    m.sections[0].to = "readme".into();
    let p = plan_with(
        &m,
        vec![source(X, TRACKER)],
        &none,
        &BTreeMap::new(),
        Some((&schema, None, vec![])),
    );
    assert_problem(
            &p,
            "the section at line 4 of docs/trackers/x.md goes to readme, but target.existing is true and the readme is not written. Set its sections entry to drop.",
        );
}

/// Breaks if a `files` entry gets a dated stem, or its title or body change.
#[test]
fn a_files_source_keeps_its_lowercase_stem() {
    let mut m = mapping();
    m.sources = vec![SourceSpec {
        path: "docs/trackers/ic".into(),
        kind: "files".into(),
        level: None,
        exclude: Vec::new(),
    }];
    m.sections.clear();
    m.columns.clear();
    let text = "## IC-10 — Cluster ten\n\n**Status:** open\nBody.\n";
    let mut s = source("docs/trackers/ic/IC-10.md", text);
    s.kind = SourceKind::Whole;
    s.fixed_stem = Some("ic-10".into());
    let p = plan_with(&m, vec![s], &BTreeMap::new(), &BTreeMap::new(), None);
    no_problems(&p);
    let path = "docs/boxes/quality/ic/ic-10.md";
    assert_eq!(
        keys(&p),
        vec![
            path,
            "docs/boxes/quality/ic/readme.md",
            "docs/boxes/quality/readme.md"
        ]
    );
    assert_eq!(
        body(&p.writes[path]),
        "## IC-10 — Cluster ten\n\n**Status:** open\nBody."
    );
    assert_eq!(
        fm(&p.writes[path]).title.as_deref(),
        Some("IC-10 — Cluster ten")
    );
    assert_eq!(
        p.ranges,
        vec![OwnedRange {
            source: "docs/trackers/ic/IC-10.md".into(),
            lines: 1..=4,
            owner: Owner::Record {
                entry: path.into(),
                token: None,
                heading: None,
                row: None,
            },
        }]
    );
    // The text declares no sidecar, so only the source goes.
    assert_eq!(p.deletes, set(&["docs/trackers/ic/IC-10.md"]));
}
/// `sidecar = retire` deletes the sidecar that the source declares in its own frontmatter and no
/// other. The name that the path gives is not proof of ownership: `rel_path_for` is not
/// injective, so `docs/trackers/a/b.md` gives the name of the sidecar of `docs/trackers/a-b.md`.
/// Breaks if the plan deletes the derived path of a source that does not declare it.
#[test]
fn retire_deletes_only_the_sidecar_the_source_declares() {
    let m = mapping();
    let shared = "docs/augmentations/docs-trackers-a-b.yaml";
    let p = plan_with(
        &m,
        vec![source("docs/trackers/a/b.md", TRACKER)],
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    );
    assert!(
        !p.deletes.contains(shared),
        "a source that declares no sidecar must not delete the one its name gives: {:?}",
        p.deletes
    );

    let declared = format!(
        "---\nexpects_augmentation: {shared}\n---\n## IC-10 — Cluster ten\n\n**Status:** open\nBody.\n"
    );
    let p = plan_with(
        &m,
        vec![source("docs/trackers/a-b.md", &declared)],
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    );
    assert!(
        p.deletes.contains(shared),
        "the source that declares the sidecar deletes it: {:?}",
        p.deletes
    );
}

/// Final review C1: the entry frontmatter replaces the source frontmatter. Breaks if a source
/// key is not listed in `review.dropped` with its value, `kind`, `status` and `title` included:
/// the planner reads none of them.
#[test]
fn source_frontmatter_keys_no_entry_keeps_are_listed_as_dropped() {
    let mut m = mapping();
    m.sources = vec![SourceSpec {
        path: "docs/trackers/ic".into(),
        kind: "files".into(),
        level: None,
        exclude: Vec::new(),
    }];
    m.sections.clear();
    m.columns.clear();
    let text = "---\nkind: tracker\nstatus: active\ntitle: 'cluster ten'\nowners:\n- marius\ntags:\n- defect-classes\n- blast-radius\ntopic: issue clusters\n---\n\n## IC-10 — Cluster ten\n\n**Status:** open\nBody.\n";
    let mut s = source("docs/trackers/ic/IC-10.md", text);
    s.kind = SourceKind::Whole;
    s.fixed_stem = Some("ic-10".into());
    let p = plan_with(&m, vec![s], &BTreeMap::new(), &BTreeMap::new(), None);
    no_problems(&p);
    assert_eq!(
        p.review.dropped,
        vec![
            "docs/trackers/ic/IC-10.md frontmatter kind: \"tracker\"",
            "docs/trackers/ic/IC-10.md frontmatter owners: [\"marius\"]",
            "docs/trackers/ic/IC-10.md frontmatter status: \"active\"",
            "docs/trackers/ic/IC-10.md frontmatter tags: [\"defect-classes\",\"blast-radius\"]",
            "docs/trackers/ic/IC-10.md frontmatter title: \"cluster ten\"",
            "docs/trackers/ic/IC-10.md frontmatter topic: \"issue clusters\"",
        ]
    );
    // TRACKER's frontmatter holds only `title`; the planner does not read it, so it is listed.
    assert_eq!(
        plan(&mapping(), TRACKER).review.dropped,
        vec!["docs/trackers/x.md frontmatter title: \"X log\""]
    );
}

/// Final review M-b (Task 8 M5): a `files` entry keeps its stem as its key, so citations of it
/// stay valid. An override `slug` changes that key, and check does not look for `[[stem]]`
/// citations. Breaks if the change is not listed, or if an entry that keeps its key is listed.
#[test]
fn a_slug_override_on_a_files_source_lists_the_key_change() {
    let mut m = mapping();
    m.sources = vec![SourceSpec {
        path: "docs/trackers/ic".into(),
        kind: "files".into(),
        level: None,
        exclude: Vec::new(),
    }];
    m.sections.clear();
    m.columns.clear();
    let text = "## IC-10 — Cluster ten\n\n**Status:** open\nBody.\n";
    let files_source = || {
        let mut s = source("docs/trackers/ic/IC-10.md", text);
        s.kind = SourceKind::Whole;
        s.fixed_stem = Some("ic-10".into());
        s
    };
    let p = plan_with(
        &m,
        vec![files_source()],
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    );
    assert_eq!(p.review.renamed_keys, Vec::<String>::new());

    m.overrides
        .insert("ic-10".into(), slug_override("cluster-ten"));
    let p = plan_with(
        &m,
        vec![files_source()],
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    );
    no_problems(&p);
    assert_eq!(
        p.review.renamed_keys,
        vec!["ic-10: overrides.ic-10.slug changes the key of docs/trackers/ic/IC-10.md from ic-10 to 2026-08-10-cluster-ten. A [[ic-10]] citation then stops resolving, and check does not look for one."]
    );
}

/// Breaks if a range is lost, doubled or given to the wrong owner, or if a section with no
/// `sections` entry gets a default owner.
#[test]
fn the_plan_ranges_tile_every_source() {
    let p = plan(&mapping(), TRACKER);
    let record = |entry: &str, token: &str, row: &str| Owner::Record {
        entry: entry.into(),
        token: Some(token.into()),
        heading: None,
        row: Some(row.into()),
    };
    let r = |lines: Lines, owner: Owner| OwnedRange {
        source: X.into(),
        lines,
        owner,
    };
    assert_eq!(
        p.ranges,
        vec![
            r(1..=3, Owner::Frontmatter),
            r(4..=12, Owner::Readme),
            r(13..=17, record(F1_PATH, "F-1", F1_ROW)),
            r(18..=22, record(F2_PATH, "F-2", F2_ROW)),
        ]
    );
    let lines: Vec<Lines> = p.ranges.iter().map(|r| r.lines.clone()).collect();
    assert!(partition_problems(22, &lines).is_empty());

    let mut m = mapping();
    m.sections.clear();
    let p = plan(&m, TRACKER);
    assert_problem(
        &p,
        "section at line 4 of docs/trackers/x.md (\"# X log\") has no sections entry",
    );
    assert_problem(&p, "lines 4-12 of docs/trackers/x.md have no owner");
    assert!(p.ranges.iter().all(|r| !r.lines.contains(&4)));
}

/// `### R-9b` (line 17) in `records_extra` cuts F-1, so `### Notes` (19-21) becomes a section
/// that the inventory (split without extras) never listed. Breaks if that section gets an
/// owner without a `sections` entry, or if the entry does not settle it.
#[test]
fn a_section_the_inventory_never_listed_needs_a_sections_entry() {
    let text = TRACKER.replace(
        "See F-2 and [F-2](x.md).\n",
        "See F-2 and [F-2](x.md).\n### R-9b — Extra\nText.\n### Notes\nMore.\n",
    );
    let mut m = mapping();
    m.records_extra.push(ExtraRecordSpec {
        source: X.into(),
        line: 17,
        token: "R-9b".into(),
    });
    m.status_none = Some("open".into());
    let p = plan(&m, &text);
    assert_problem(
        &p,
        "section at line 19 of docs/trackers/x.md (\"### Notes\") has no sections entry",
    );
    assert_problem(&p, "lines 19-21 of docs/trackers/x.md have no owner");
    assert!(p.ranges.iter().all(|r| !r.lines.contains(&19)));

    m.sections.push(SectionSpec {
        source: X.into(),
        start: 19,
        to: "drop".into(),
        confirm: false,
    });
    let p = plan(&m, &text);
    no_problems(&p);
    assert_eq!(range_of(&p, "F-1").lines, 13..=16);
    assert_eq!(range_of(&p, "R-9b").lines, 17..=18);
    assert_eq!(
        p.review.dropped,
        vec![
            "docs/trackers/x.md frontmatter title: \"X log\"",
            "docs/trackers/x.md lines 19-21 (\"### Notes\")"
        ]
    );
    assert_eq!(p.review.no_row, vec!["R-9b"]);
}

/// Breaks if a `sections` or `possibles_inside` entry that names nothing passes.
#[test]
fn stale_sections_and_possibles_inside_entries_are_problems() {
    let mut m = mapping();
    m.sections.push(SectionSpec {
        source: X.into(),
        start: 99,
        to: "drop".into(),
        confirm: false,
    });
    m.possibles_inside.push(PossibleSpec {
        source: X.into(),
        line: 5,
    });
    let p = plan(&m, TRACKER);
    assert_eq!(
        p.problems,
        vec![
            "the possibles_inside entry at line 5 of docs/trackers/x.md names no possible record",
            "the sections entry at line 99 of docs/trackers/x.md names no section",
        ]
    );
}

/// Breaks if a mapped status or entry kind that the collection does not declare passes, in a
/// new collection or an existing one, or if a constant status goes through `status_map`.
#[test]
fn mapped_values_must_be_declared_by_the_collection() {
    let mut m = mapping();
    m.status_map.insert("fixed".into(), "done".into());
    m.status_none = Some("gone".into());
    m.overrides.insert(
        "F-1".into(),
        Override {
            status: Some("nope".into()),
            ..no_override()
        },
    );
    m.entry_kind = crate::librarian::tracker_migration::mapping::EntryKindRule::One("bug".into());
    let p = plan(&m, TRACKER);
    assert_eq!(
        p.problems,
        vec![
            "status_map \"fixed\" = \"done\": \"done\" is not a declared status of the collection",
            "status_none \"gone\" is not a declared status of the collection",
            "overrides.F-1.status \"nope\" is not a declared status of the collection",
            "entry_kind \"bug\" is not a declared entry kind of the collection",
        ]
    );

    let mut m = mapping();
    m.status_source = StatusSource::Constant("x".into());
    let p = plan(&m, TRACKER);
    assert_eq!(
        p.problems,
        vec!["status_source constant \"x\" is not a declared status of the collection"]
    );
    m.status_source = StatusSource::Constant("parked".into());
    m.status_map.clear();
    m.overrides.insert(
        "F-1".into(),
        Override {
            revisit_by: Some(d("2026-12-01")),
            ..no_override()
        },
    );
    m.overrides.insert(
        "F-2".into(),
        Override {
            revisit_by: Some(d("2026-12-01")),
            ..no_override()
        },
    );
    let p = plan(&m, TRACKER);
    no_problems(&p);
    assert_eq!(
        fm(&p.writes["docs/boxes/quality/x/2026-08-02-second-thing.md"])
            .status
            .as_deref(),
        Some("parked")
    );

    let mut m = existing_mapping();
    m.status_map.insert("fixed".into(), "done".into());
    let schema = existing_schema();
    let p = plan_with(
        &m,
        vec![source(X, TRACKER)],
        &BTreeMap::new(),
        &BTreeMap::new(),
        Some((&schema, None, vec![])),
    );
    assert_eq!(
        p.problems,
        vec![
            "status_map \"fixed\" = \"done\": \"done\" is not a declared status of the collection"
        ]
    );
}

/// Breaks if a second row for one token in one index table is silently dropped or chosen.
#[test]
fn the_same_token_twice_in_one_index_table_is_refused() {
    let text = TRACKER.replace(
        &format!("{F2_ROW}\n"),
        &format!("{F2_ROW}\n| F-1 | open | Again | 2026-08-05 |\n"),
    );
    let p = plan(&mapping(), &text);
    assert_problem(
        &p,
        "token F-1 has two rows in the index table at line 8 of docs/trackers/x.md. Keep one row.",
    );
}

/// Breaks if a `WriteProblem` text reaches `problems`, or the message does not name the token
/// and the override that settles it.
#[test]
fn a_date_problem_names_the_override_not_the_raw_write_problem() {
    let text = TRACKER.replace("**Closed:** 2026-09-01", "**Closed:** 2027-01-01");
    let p = plan(&mapping(), &text);
    assert_eq!(
        p.problems,
        vec!["F-2: closed 2027-01-01 is after today. Set overrides.F-2.closed."]
    );
}

/// Breaks if a token defined twice (in two sources, or twice in one) is planned.
#[test]
fn a_token_defined_twice_is_refused() {
    let mut m = mapping();
    m.sources.push(SourceSpec {
        path: "docs/trackers/x-archive.md".into(),
        kind: "file".into(),
        level: None,
        exclude: Vec::new(),
    });
    let archive = source(
        "docs/trackers/x-archive.md",
        "## F-1 — Again\n\n**Status:** open\n",
    );
    let p = plan_with(
        &m,
        vec![source(X, TRACKER), archive],
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    );
    assert_problem(
            &p,
            "token F-1 is defined at line 13 of docs/trackers/x.md and at line 1 of docs/trackers/x-archive.md. Keep one definition.",
        );

    let text = format!("{TRACKER}\n## F-1 — Again\n\n**Status:** open\n");
    let p = plan(&mapping(), &text);
    assert_problem(
            &p,
            "token F-1 has two record headings in docs/trackers/x.md, at line 13 and at line 24. Keep one.",
        );
}

/// F-2 gets F-1's title and date and stays live, so both render to
/// `docs/boxes/quality/x/2026-08-01-first-thing.md`. Breaks if the second record silently
/// overwrites the first in `writes`.
#[test]
fn two_records_with_one_key_are_refused() {
    let text = TRACKER
        .replace("## F-2 — Second thing", "## F-2 — First thing")
        .replace(
            "**Status:** fixed\n**Closed:** 2026-09-01\n",
            "**Status:** open\n",
        )
        .replace(F2_ROW, "| F-2 | open | Second | 2026-08-01 |");
    let p = plan(&mapping(), &text);
    assert_eq!(
        p.problems,
        vec!["F-1 and F-2 both get the key 2026-08-01-first-thing. Set overrides.F-2.slug."]
    );
}

/// A second index table (section 24, header 26) also lists F-2. Breaks if a row is taken
/// without `index_table`, or if `index_table` does not pick the row of its own table.
#[test]
fn a_token_in_two_index_tables_needs_index_table() {
    let again = "| F-2 | fixed | Second again | 2026-08-02 |";
    let text = format!(
            "{TRACKER}\n## Archive index\n\n| ID | Status | Title | Opened |\n|---|---|---|---|\n{again}\n"
        );
    let mut m = mapping();
    m.sections.push(SectionSpec {
        source: X.into(),
        start: 24,
        to: "drop".into(),
        confirm: false,
    });
    let p = plan(&m, &text);
    assert_eq!(
            p.problems,
            vec!["token F-2 has rows in the index tables of the sections at line 4 of docs/trackers/x.md and line 24 of docs/trackers/x.md. Set index_table to the first line of the section that holds the table to use."]
        );

    for (start, row) in [(4, F2_ROW), (24, again)] {
        m.index_table = Some(IndexTableSpec::Line(start));
        let p = plan(&m, &text);
        no_problems(&p);
        let b = body(&p.writes[F2_PATH]);
        assert!(
            b.ends_with(&format!("\n\n**Index row:** {row}")),
            "index_table {start}: {b}"
        );
    }
}

/// Final review I1 (scenario E): two folded sources whose index sections both start at line 3,
/// and F-1 has a row in each. Breaks if the refusal names the table line instead of the section
/// line, if the bare `index_table = 3` picks a silent winner (plan P-R8), or if the table form
/// does not pick the row of the source it names.
#[test]
fn index_table_names_the_source_when_two_sources_hold_a_table_at_one_line() {
    const REV: &str = "docs/trackers/rev.md";
    const ARC: &str = "docs/trackers/rev-archive.md";
    let rev = "# Rev\n\n## Index\n\n| ID | Status |\n|---|---|\n| F-1 | open |\n| F-2 | open |\n\n## F-2 — Two\n\n**Status:** open\nTwo.\n";
    let arc = "# Rev archive\n\n## Index\n\n| ID | Status |\n|---|---|\n| F-1 | fixed |\n\n## F-1 — One\n\n**Status:** open\nOne.\n";
    let mapping_with = |index_table: &str| {
        let mut text = format!(
            "{index_table}\nentry_kind = \"finding\"\nstatus_source = \"body_label\"\nhot_view_none = \"test\"\n"
        );
        for path in [REV, ARC] {
            text.push_str(&format!(
                "[[sources]]\npath = \"{path}\"\nkind = \"file\"\n"
            ));
        }
        text.push_str("[target]\nbox = \"quality\"\nlifetime = \"ledger\"\n[schema]\nentry_kinds = [\"finding\"]\ninitial_status = \"open\"\n[schema.statuses]\nopen = \"open\"\nfixed = \"terminal\"\n[status_map]\nopen = \"open\"\n");
        for path in [REV, ARC] {
            for start in [1, 3] {
                text.push_str(&format!(
                    "[[sections]]\nsource = \"{path}\"\nstart = {start}\nto = \"readme\"\n"
                ));
            }
        }
        parse_mapping(&text).expect("the mapping parses")
    };
    let run = |m: &Mapping| {
        plan_with(
            m,
            vec![source(REV, rev), source(ARC, arc)],
            &BTreeMap::new(),
            &BTreeMap::new(),
            None,
        )
    };
    let refusal = "token F-1 has rows in the index tables of the sections at line 3 of docs/trackers/rev.md and line 3 of docs/trackers/rev-archive.md. Set index_table to { source = \"<path>\", start = <line> }: the source and the first line of the section that holds the table to use.";
    for index_table in ["", "index_table = 3"] {
        let p = run(&mapping_with(index_table));
        assert_eq!(p.problems, vec![refusal], "with {index_table:?}");
    }
    for (path, row) in [(REV, "| F-1 | open |"), (ARC, "| F-1 | fixed |")] {
        let p = run(&mapping_with(&format!(
            "index_table = {{ source = \"{path}\", start = 3 }}"
        )));
        no_problems(&p);
        let Owner::Record { entry, .. } = &range_of(&p, "F-1").owner else {
            unreachable!()
        };
        let b = body(&p.writes[entry]);
        assert!(
            b.ends_with(&format!("\n\n**Index row:** {row}")),
            "{path}: {b}"
        );
    }
}

/// The mapping folds `x.md` and `x-archive.md`; F-9 is the archive's one record.
fn folded() -> (Mapping, Vec<SourceText>) {
    let mut m = mapping();
    m.sources.push(SourceSpec {
        path: "docs/trackers/x-archive.md".into(),
        kind: "file".into(),
        level: None,
        exclude: Vec::new(),
    });
    let archive = source(
        "docs/trackers/x-archive.md",
        "## F-9 — Old\n\n**Status:** open\n",
    );
    (m, vec![source(X, TRACKER), archive])
}

const FOLDED: &str = "which this run deletes; that citation would stop resolving. Rewrite it first, or fold the sources one at a time.";

/// Breaks if a citation of a non-first source's key (entry or file form) in another file
/// passes: that source is deleted and only the first key is rewritten.
#[test]
fn a_citation_of_a_folded_sources_key_in_another_file_is_refused() {
    let (m, sources) = folded();
    let other = BTreeMap::from([
        (
            "docs/x.md".to_string(),
            "a\nb\nc\nSee [[x-archive:F-9]] and [[x-archive]].\n".to_string(),
        ),
        ("docs/y.md".to_string(), "[[x-archive]]\n".to_string()),
    ]);
    let p = plan_with(&m, sources, &other, &BTreeMap::new(), None);
    assert_eq!(
        p.problems,
        vec![
            format!("docs/x.md line 4 cites x-archive, {FOLDED}"),
            format!("docs/y.md line 1 cites x-archive, {FOLDED}"),
        ]
    );
}

/// Breaks if the same citation inside a carried record body (line 22) or a readme section
/// (line 6) passes.
#[test]
fn a_citation_of_a_folded_sources_key_in_a_carried_body_is_refused() {
    let (m, mut sources) = folded();
    sources[0] = source(
        X,
        &TRACKER.replace("Body two.", "Body two, see [[x-archive:F-9]]."),
    );
    let p = plan_with(&m, sources, &BTreeMap::new(), &BTreeMap::new(), None);
    assert_eq!(
        p.problems,
        vec![format!(
            "docs/trackers/x.md line 22 cites x-archive, {FOLDED}"
        )]
    );

    let (m, mut sources) = folded();
    sources[0] = source(
        X,
        &TRACKER.replace("Preamble cites F-2.", "Preamble cites [[x-archive]]."),
    );
    let p = plan_with(&m, sources, &BTreeMap::new(), &BTreeMap::new(), None);
    assert_eq!(
        p.problems,
        vec![format!(
            "docs/trackers/x.md line 6 cites x-archive, {FOLDED}"
        )]
    );
}

/// Breaks if a citation of the FIRST source's key is refused instead of rewritten, or if a
/// single-source run refuses a key that no source of the run has.
#[test]
fn the_first_sources_key_is_still_rewritten_and_one_source_is_unchanged() {
    let (mut m, sources) = folded();
    m.target.collection = Some("y".into());
    let other = BTreeMap::from([("docs/notes.md".to_string(), "[[x:F-1]]\n".to_string())]);
    let p = plan_with(&m, sources, &other, &BTreeMap::new(), None);
    no_problems(&p);
    assert_eq!(p.writes["docs/notes.md"], "[[quality-y:F-1]]\n");

    let other = BTreeMap::from([(
        "docs/notes.md".to_string(),
        "[[x-archive:F-9]]\n".to_string(),
    )]);
    let p = plan_with(
        &mapping(),
        vec![source(X, TRACKER)],
        &other,
        &BTreeMap::new(),
        None,
    );
    no_problems(&p);
}
/// The index section (4-12) is dropped, so the row of F-1 (line 10) lives only in F-1's entry
/// body, verbatim. Breaks if a folded-source citation in that row passes: in new mode, in
/// existing mode (where every section is dropped), and in a row-only record's row (line 12).
#[test]
fn a_folded_source_citation_in_a_carried_index_row_is_refused() {
    let row = TRACKER.replace("First, see F-2", "First, see [[x-archive:F-9]]");
    let (mut m, mut sources) = folded();
    m.sections[0].to = "drop".into();
    sources[0] = source(X, &row);
    let p = plan_with(&m, sources, &BTreeMap::new(), &BTreeMap::new(), None);
    assert_eq!(
        p.problems,
        vec![format!(
            "docs/trackers/x.md line 10 cites x-archive, {FOLDED}"
        )]
    );

    let (_, mut sources) = folded();
    sources[0] = source(X, &row);
    let mut m = existing_mapping();
    m.sources = folded().0.sources;
    let schema = existing_schema();
    let p = plan_with(
        &m,
        sources,
        &BTreeMap::new(),
        &BTreeMap::new(),
        Some((&schema, None, vec![])),
    );
    assert_eq!(
        p.problems,
        vec![format!(
            "docs/trackers/x.md line 10 cites x-archive, {FOLDED}"
        )]
    );

    let row3 = "| F-3 | open | Third | 2026-08-03 [[x-archive:F-9]] |";
    let (mut m, mut sources) = folded();
    m.sections[0].to = "drop".into();
    m.row_title_column = Some("Title".into());
    m.status_none = Some("open".into());
    sources[0] = source(
        X,
        &TRACKER.replace(&format!("{F2_ROW}\n"), &format!("{F2_ROW}\n{row3}\n")),
    );
    let p = plan_with(&m, sources, &BTreeMap::new(), &BTreeMap::new(), None);
    assert_eq!(
        p.problems,
        vec![format!(
            "docs/trackers/x.md line 12 cites x-archive, {FOLDED}"
        )]
    );
}

/// The key always changes, from the stem `x` to the readme key `quality-x`, and the row of F-1
/// (line 10) keeps `[[x:F-1]]` verbatim: nothing rewrites it. Breaks if that old-key citation in
/// a row passes.
#[test]
fn an_old_key_citation_in_a_carried_index_row_is_refused() {
    let mut m = mapping();
    m.sections[0].to = "drop".into();
    let text = TRACKER.replace("First, see F-2", "First, see [[x:F-1]]");
    let p = plan(&m, &text);
    assert_eq!(
        p.problems,
        vec!["docs/trackers/x.md line 10 has an index row that cites x. The row is carried verbatim and the key changes to quality-x, so that citation would stop resolving. Rewrite the citation first."]
    );
}

/// Breaks if a row citation that still resolves is refused: the new key, a foreign repo, or a
/// citation inside a code span. A run with no such citation stays clean.
#[test]
fn a_row_citation_that_still_resolves_is_not_refused() {
    let with_row = |cell: &str| TRACKER.replace("First, see F-2", cell);
    let (mut m, mut sources) = folded();
    m.sections[0].to = "drop".into();
    sources[0] = source(X, &with_row("First, see [[quality-x:F-1]]"));
    no_problems(&plan_with(
        &m,
        sources,
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    ));

    let (_, mut sources) = folded();
    sources[0] = source(
        X,
        &with_row("First, see [[other/x-archive:F-9]] and `[[x-archive:F-9]]`"),
    );
    no_problems(&plan_with(
        &m,
        sources,
        &BTreeMap::new(),
        &BTreeMap::new(),
        None,
    ));

    let mut m = mapping();
    m.sections[0].to = "drop".into();
    m.target.collection = Some("y".into());
    no_problems(&plan(
        &m,
        &with_row("First, see [[quality-y:F-1]], [[other/x:F-1]] and `[[x:F-1]]`"),
    ));
    no_problems(&plan(&m, TRACKER));
}

#[test]
fn target_and_override_fields_satisfy_required_enum_and_validate_values() {
    let extra: BTreeMap<String, Value> = serde_json::from_value(json!({
        "lifetime": "ledger",
        "entry_kinds": ["finding"],
        "statuses": {"open": "open", "fixed": "terminal"},
        "initial_status": "open",
        "fields": {
            "severity": {
                "type": "enum",
                "values": ["high", "med", "low"],
                "required": true
            }
        }
    }))
    .unwrap();
    let schema_text = collection_readme("Bugs", &extra, "").unwrap();
    let schema = parse_schema(&fm(&schema_text)).unwrap();

    let mut m = existing_mapping();
    m.status_map.insert("fixed".into(), "fixed".into());
    m.target
        .fields
        .insert("severity".into(), toml::Value::String("low".into()));
    m.overrides.insert(
        "F-2".into(),
        Override {
            fields: BTreeMap::from([("severity".into(), toml::Value::String("high".into()))]),
            ..no_override()
        },
    );
    let p = plan_with(
        &m,
        vec![source(X, TRACKER)],
        &BTreeMap::new(),
        &BTreeMap::new(),
        Some((&schema, None, vec![])),
    );
    no_problems(&p);
    assert_eq!(fm(&p.writes[F1_PATH]).extra["severity"], json!("low"));
    assert_eq!(fm(&p.writes[F2_PATH]).extra["severity"], json!("high"));

    // Undeclared field and bad enum value are reported clearly.
    let mut bad = existing_mapping();
    bad.target
        .fields
        .insert("bogus".into(), toml::Value::String("x".into()));
    bad.target
        .fields
        .insert("severity".into(), toml::Value::String("urgent".into()));
    bad.overrides.insert(
        "F-1".into(),
        Override {
            fields: BTreeMap::from([("missing".into(), toml::Value::String("y".into()))]),
            ..no_override()
        },
    );
    let p = plan_with(
        &bad,
        vec![source(X, TRACKER)],
        &BTreeMap::new(),
        &BTreeMap::new(),
        Some((&schema, None, vec![])),
    );
    assert_problem(
        &p,
        "target.fields.bogus names field \"bogus\", which the collection does not declare",
    );
    assert_problem(
        &p,
        "overrides.F-1.fields.missing names field \"missing\", which the collection does not declare",
    );
    assert_problem(
        &p,
        "target.fields.severity: \"urgent\" is not a value of field \"severity\" (one of high, med, low)",
    );
}
