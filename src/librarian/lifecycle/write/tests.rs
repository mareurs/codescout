use super::*;

const README: &str = "## Intro\nintro text\n\n## Entry template\nFirst paragraph.\n\nSecond paragraph.\n\n### Sub\nsub text\n\n## After\nafter text\n";
const EXPECTED: &str = "First paragraph.\n\nSecond paragraph.\n\n### Sub\nsub text";

#[test]
fn the_template_is_the_section_up_to_the_next_h2() {
    assert_eq!(entry_template(README).as_deref(), Some(EXPECTED));
}

#[test]
fn the_template_is_none_when_absent_or_empty() {
    assert_eq!(entry_template("## Intro\ntext\n"), None);
    assert_eq!(entry_template("## Entry template\n\n\n## Next\nx\n"), None);
    assert_eq!(entry_template("## Entry template\n"), None);
}

#[test]
fn a_fenced_heading_neither_starts_nor_ends_the_section() {
    let ignored = "```\n## Entry template\nnot a template\n```\n## Other\n";
    assert_eq!(entry_template(ignored), None);
    let kept = "## Entry template\nbefore\n```\n## Other\ninside\n```\nafter\n## End\n";
    assert_eq!(
        entry_template(kept).as_deref(),
        Some("before\n```\n## Other\ninside\n```\nafter")
    );
}

#[test]
fn the_heading_must_be_exactly_level_two() {
    for heading in [
        "### Entry template",
        "## Entry templates",
        "##Entry template",
    ] {
        let body = format!("{heading}\ntext\n");
        assert_eq!(entry_template(&body), None, "{heading}");
    }
}

#[test]
fn a_crlf_readme_body_works() {
    let crlf = README.replace('\n', "\r\n");
    assert_eq!(entry_template(&crlf).as_deref(), Some(EXPECTED));
}

#[test]
fn split_sections_separates_the_intro_and_the_sections() {
    let s = split_sections("# T\nintro\n\n## A\na1\n\n## B\nb1\n");
    assert_eq!(s.intro, "# T\nintro");
    assert_eq!(
        s.sections,
        vec![
            Section {
                heading_line: "## A".into(),
                heading: "A".into(),
                text: "## A\na1".into()
            },
            Section {
                heading_line: "## B".into(),
                heading: "B".into(),
                text: "## B\nb1".into()
            },
        ]
    );
}

#[test]
fn a_body_with_no_section_is_all_intro() {
    let s = split_sections("# T\nonly an intro\n");
    assert_eq!(s.intro, "# T\nonly an intro");
    assert!(s.sections.is_empty());
}

#[test]
fn a_fenced_heading_does_not_split() {
    let s = split_sections("## A\n```\n## not a section\n```\nend\n## B\nb\n");
    assert_eq!(s.sections.len(), 2);
    assert_eq!(s.sections[0].text, "## A\n```\n## not a section\n```\nend");
    assert_eq!(s.sections[1].heading, "B");
}

#[test]
fn a_triple_hash_line_stays_in_its_section() {
    let s = split_sections("## A\n### Sub\nx\n## B\ny\n");
    assert_eq!(s.sections[0].text, "## A\n### Sub\nx");
}

#[test]
fn the_heading_is_the_text_after_the_marks_trimmed() {
    let s = split_sections("##  Spaced out  \nx\n");
    assert_eq!(s.sections[0].heading, "Spaced out");
    assert_eq!(s.sections[0].heading_line, "##  Spaced out  ");
}

#[test]
fn crlf_lines_split_like_lf_lines() {
    let lf = split_sections(README);
    let crlf = split_sections(&README.replace('\n', "\r\n"));
    assert_eq!(lf, crlf);
}

// ---- new_entry -------------------------------------------------------------------------------

use crate::librarian::lifecycle::entry::{parse_entry, validate_entry, EntryError, EntryMeta};
use crate::librarian::lifecycle::naming::StemError;
use crate::librarian::lifecycle::schema::{parse_schema, CollectionSchema, FieldType};
use crate::librarian::lifecycle::testkit::{d, fm};
use crate::librarian::statements::Validity;
use crate::markdown::frontmatter::{self, Frontmatter};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const SCHEMA_YAML: &str = "title: F\nlifetime: ledger\nentry_kinds: [friction, note]\nstatuses: {open: open, waiting: blocked, parked: deferred, fixed: terminal, wontfix: terminal}\ninitial_status: open\nfields:\n  severity: {type: enum, values: [low, high]}\n";
const DIR: &str = "docs/boxes/f/f";
const ACTOR: &str = "codescout:test";

fn schema() -> CollectionSchema {
    parse_schema(&fm(&format!("{SCHEMA_YAML}key_style: dated\n"))).unwrap()
}

fn name_schema() -> CollectionSchema {
    parse_schema(&fm(&format!("{SCHEMA_YAML}key_style: name\n"))).unwrap()
}

fn input<'a>(kind: &'a str, title: &'a str) -> NewEntry<'a> {
    NewEntry {
        entry_kind: kind,
        title,
        status: None,
        tags: Vec::new(),
        valid: None,
        revisit_by: None,
        revisit_when: None,
        fields: BTreeMap::new(),
        body: None,
    }
}

fn make(input: &NewEntry<'_>) -> Result<EntryFile, Vec<WriteProblem>> {
    new_entry(&schema(), DIR, None, input, d("2026-11-14"), ACTOR)
}

/// Parse a document the way a reader would: the frontmatter and the body after it.
fn read(text: &str) -> (Frontmatter, String) {
    let (fm, body) = frontmatter::parse(text).unwrap();
    (fm.unwrap(), body.to_string())
}

fn meta(text: &str) -> EntryMeta {
    parse_entry(&read(text).0).unwrap()
}

fn invalid(problems: &[WriteProblem]) -> Vec<EntryProblem> {
    problems
        .iter()
        .find_map(|p| match p {
            WriteProblem::Invalid(ps) => Some(ps.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// The schema of `schema()` whose field `severity` is `required: true`.
fn required_schema() -> CollectionSchema {
    let yaml = SCHEMA_YAML.replace("values: [low, high]", "values: [low, high], required: true");
    parse_schema(&fm(&format!("{yaml}key_style: dated\n"))).unwrap()
}

// A field the readme declares `required: true` is asked of a NEW entry only: `new_entry` refuses one
// without it and names the field and its type, and an entry that already lacks it stays valid and
// keeps every later write.
// mutation: `new_entry` skips the check; `validate_entry` demands the field of every entry.
#[test]
fn a_required_field_is_demanded_at_add_and_of_no_existing_entry() {
    let schema = required_schema();
    let refused = new_entry(
        &schema,
        DIR,
        None,
        &input("friction", "No severity"),
        d("2026-11-14"),
        ACTOR,
    )
    .unwrap_err();
    assert!(
        matches!(
            invalid(&refused).as_slice(),
            [EntryProblem::FieldRequired { field, .. }] if field == "severity"
        ),
        "{refused:?}"
    );
    let mut with = input("friction", "With severity");
    with.fields.insert("severity".into(), json!("high"));
    new_entry(&schema, DIR, None, &with, d("2026-11-14"), ACTOR).unwrap();

    let old = make(&input("friction", "Old one")).unwrap();
    assert!(validate_entry(&schema, &meta(&old.text)).is_empty());
    change_status(&old.text, &schema, "fixed", None, d("2026-11-15"), ACTOR).unwrap();
}

// An edit cannot remove a required field that the entry holds. It can still change the value, and an
// entry that never had the field keeps taking a delete of it as the no-op it is.
// mutation: `apply_fields` allows the delete; it refuses every delete of a required field, held or
// not; it refuses a new value too.
#[test]
fn an_edit_cannot_remove_a_required_field_that_the_entry_holds() {
    let schema = required_schema();
    let mut with = input("friction", "With severity");
    with.fields.insert("severity".into(), json!("high"));
    let held = new_entry(&schema, DIR, None, &with, d("2026-11-14"), ACTOR)
        .unwrap()
        .text;
    for delete in [None, Some(Value::Null)] {
        let refused = change_fields(&held, &schema, &edits(&[("severity", delete)])).unwrap_err();
        assert_eq!(refused, [WriteProblem::FieldKept("severity".into())]);
    }
    change_fields(&held, &schema, &edits(&[("severity", Some(json!("low")))])).unwrap();

    let lacking = make(&input("friction", "Old one")).unwrap().text;
    change_fields(&lacking, &schema, &edits(&[("severity", None)])).unwrap();
}

// A required field belongs to the type of the entry's kind: in a ledger of two types, `severity` of
// `bug` is asked of a bug and of no task.
// mutation: `new_entry` or `apply_fields` reads `required_fields`, the union of every type.
#[test]
fn a_required_field_of_one_type_binds_no_kind_of_another() {
    let schema = parse_schema(&fm("title: R\nlifetime: ledger\ntypes: [bug, task]\n")).unwrap();
    let add = |new: &NewEntry<'_>| new_entry(&schema, DIR, None, new, d("2026-11-14"), ACTOR);
    let delete = edits(&[("severity", None)]);

    add(&input("task", "A task")).unwrap();
    add(&input("residual", "A residual")).unwrap();
    let refused = add(&input("bug", "No severity")).unwrap_err();
    assert!(
        matches!(
            invalid(&refused).as_slice(),
            [EntryProblem::FieldRequired { field, .. }] if field == "severity"
        ),
        "{refused:?}"
    );

    let mut bug = input("bug", "A bug");
    bug.fields.insert("severity".into(), json!("high"));
    let bug = add(&bug).unwrap().text;
    assert_eq!(
        change_fields(&bug, &schema, &delete).unwrap_err(),
        [WriteProblem::FieldKept("severity".into())]
    );

    let mut task = input("task", "A task with a severity");
    task.fields.insert("severity".into(), json!("low"));
    let task = add(&task).unwrap().text;
    let kept = change_fields(&task, &schema, &delete).unwrap();
    assert!(!meta(&kept).fields.contains_key("severity"), "{kept}");
}

// `required` is a boolean; any other value is a readme error that names the field.
// mutation: `required: maybe` reads as false.
#[test]
fn required_that_is_not_a_boolean_is_a_schema_error() {
    let yaml = SCHEMA_YAML.replace(
        "values: [low, high]",
        "values: [low, high], required: maybe",
    );
    let errs = parse_schema(&fm(&format!("{yaml}key_style: dated\n"))).unwrap_err();
    assert!(
        errs.iter().any(|e| e.to_string().contains("severity")),
        "{errs:?}"
    );
}

#[test]
fn a_new_entry_reads_back_clean() {
    let file = make(&input("friction", "Wrong default")).unwrap();
    assert_eq!(file.rel_path, "docs/boxes/f/f/2026-11-14-wrong-default.md");
    assert_eq!(file.key.as_str(), "2026-11-14-wrong-default");
    let m = meta(&file.text);
    assert_eq!(m.status, "open");
    assert_eq!(m.title, "Wrong default");
    assert_eq!(m.entry_kind, "friction");
    assert_eq!(m.created, d("2026-11-14"));
    assert_eq!(m.status_since, d("2026-11-14"));
    assert_eq!(m.closed, None);
    assert_eq!(m.revisit_by, None);
    assert!(validate_entry(&schema(), &m).is_empty());
}

#[test]
fn the_file_carries_kind_entry_and_no_id() {
    let file = make(&input("friction", "Wrong default")).unwrap();
    let (fm, _) = read(&file.text);
    assert_eq!(fm.kind.as_deref(), Some("entry"));
    assert_eq!(fm.id, None);
}

/// The schema of `schema()` with the tags `retrieval` and `readiness` declared.
fn tagged_schema() -> CollectionSchema {
    parse_schema(&fm(&format!(
        "{SCHEMA_YAML}key_style: dated\nentry_tags: [retrieval, readiness]\n"
    )))
    .unwrap()
}

// mutation: `validate_entry` skips the `entry_tags` loop.
#[test]
fn a_collection_that_declares_its_tags_refuses_another_at_add_and_names_the_list() {
    let mut i = input("friction", "Tagged");
    i.tags = vec!["retrieval".into()];
    let ok = new_entry(&tagged_schema(), DIR, None, &i, d("2026-11-14"), ACTOR).unwrap();
    assert_eq!(meta(&ok.text).tags, vec!["retrieval".to_string()]);

    i.tags = vec!["retreival".into()];
    let problems = new_entry(&tagged_schema(), DIR, None, &i, d("2026-11-14"), ACTOR).unwrap_err();
    assert_eq!(
        invalid(&problems),
        vec![EntryProblem::TagUndeclared {
            tag: "retreival".into(),
            declared: vec!["retrieval".into(), "readiness".into()],
        }]
    );
    assert!(
        problems[0]
            .to_string()
            .contains("(the tags are: retrieval, readiness)"),
        "{}",
        problems[0]
    );
}

#[test]
fn a_collection_that_declares_no_tags_takes_any_tag() {
    let mut i = input("friction", "Tagged");
    i.tags = vec!["anything-at-all".into()];
    assert!(make(&i).is_ok());
}

// mutation: `update_entry` does not re-validate the tags it sets.
#[test]
fn an_edit_refuses_an_undeclared_tag_and_takes_a_declared_one() {
    let spec = |t: &str| UpdateSpec {
        tags: Some(vec![t.to_string()]),
        ..UpdateSpec::default()
    };
    let text = doc("open");
    let ok = update_entry(&text, &tagged_schema(), &spec("readiness"), d1(), ACTOR).unwrap();
    assert_eq!(meta(&ok).tags, vec!["readiness".to_string()]);
    let problems =
        update_entry(&text, &tagged_schema(), &spec("readyness"), d1(), ACTOR).unwrap_err();
    assert!(
        matches!(invalid(&problems).as_slice(), [EntryProblem::TagUndeclared { tag, .. }] if tag == "readyness"),
        "{problems:?}"
    );
}

#[test]
fn tags_valid_and_fields_are_written() {
    let mut i = input("friction", "Tagged");
    i.tags = vec!["a".into(), "b".into()];
    i.valid = Some("dated 2026-11-14");
    i.fields.insert("severity".into(), json!("high"));
    let m = meta(&make(&i).unwrap().text);
    assert_eq!(m.tags, vec!["a".to_string(), "b".to_string()]);
    assert_eq!(m.valid, Some(Validity::Dated("2026-11-14".into())));
    assert_eq!(m.fields["severity"], json!("high"));
    assert_eq!(m.fields.len(), 1);
}

#[test]
fn a_terminal_status_sets_closed_today() {
    let mut i = input("friction", "Done already");
    i.status = Some("fixed");
    let m = meta(&make(&i).unwrap().text);
    assert_eq!(m.status, "fixed");
    assert_eq!(m.closed, Some(d("2026-11-14")));
}

#[test]
fn an_undeclared_kind_or_status_is_refused_naming_the_word() {
    let mut i = input("bug", "X");
    i.status = Some("nope");
    let problems = make(&i).unwrap_err();
    assert!(problems.contains(&WriteProblem::KindUndeclared("bug".into())));
    assert!(problems.contains(&WriteProblem::StatusUndeclared("nope".into())));
    assert!(!problems
        .iter()
        .any(|p| matches!(p, WriteProblem::Invalid(_))));
}

#[test]
fn a_blocked_or_deferred_status_needs_revisit_by() {
    for status in ["waiting", "parked"] {
        let mut i = input("friction", "Later");
        i.status = Some(status);
        let problems = make(&i).unwrap_err();
        assert!(
            invalid(&problems).contains(&EntryProblem::RevisitMissing {
                status: status.into()
            }),
            "{status}: {problems:?}"
        );
        i.revisit_by = Some(d("2026-12-01"));
        let m = meta(&make(&i).unwrap().text);
        assert_eq!(m.status, status);
        assert_eq!(m.revisit_by, Some(d("2026-12-01")));
    }
}

/// The refusal of a `revisit_by` on `status` in [`schema`]: the statuses that do take one, in name order.
fn not_needed(status: &str) -> WriteProblem {
    WriteProblem::RevisitNotNeeded {
        status: status.into(),
        misnamed: None,
        takers: vec!["parked".into(), "waiting".into()],
    }
}

/// Breaks if a refused `revisit_by` names no status that would take it: the agent then has no way to
/// find the status without opening the readme.
#[test]
fn a_refused_revisit_by_names_the_statuses_that_take_one() {
    let mut i = input("friction", "Not later");
    i.status = Some("open");
    i.revisit_by = Some(d("2026-12-01"));
    let problems = make(&i).unwrap_err();
    let text = problems.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        text,
        ["status \"open\" takes no revisit_by date or revisit_when event; remove it, or give the entry a status that takes one: parked, waiting"]
    );
}

/// Breaks if the refusal of a collection with no blocked or deferred status still promises a status
/// that takes a date, or gives no reason (the readme is then the thing to change).
#[test]
fn a_refused_revisit_by_says_when_no_status_of_the_collection_takes_one() {
    let schema = parse_schema(&fm(
        "title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, waiting: open, fixed: terminal}\ninitial_status: open\nkey_style: dated\n",
    ))
    .unwrap();
    let mut i = input("friction", "Not later");
    i.revisit_by = Some(d("2026-12-01"));
    let problems = new_entry(&schema, DIR, None, &i, d("2026-11-14"), ACTOR).unwrap_err();
    let text = problems.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        text,
        ["status \"open\" takes no revisit_by date or revisit_when event; remove it, because no status of this collection is blocked or deferred, the classes that take one"]
    );
    // The same text on a change of status and on a bare `revisit_by`.
    let stored = new_entry(
        &schema,
        DIR,
        None,
        &input("friction", "Stored"),
        d("2026-11-14"),
        ACTOR,
    )
    .unwrap()
    .text;
    let spec = UpdateSpec {
        revisit_by: Some(d("2026-12-01")),
        ..UpdateSpec::default()
    };
    let refused = update_entry(&stored, &schema, &spec, d("2026-11-15"), ACTOR).unwrap_err();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0]
            .to_string()
            .ends_with("the classes that take one"),
        "{refused:?}"
    );
}

/// Breaks if a status named like a class it does not have (`blocked: open`, as the `issues`
/// template declares it) is refused with "no status of this collection is blocked", which reads as
/// a contradiction: the text must name the class the status has, and the readme fix.
/// docs/boxes/quality/frictions/2026-12-18-a-collection-whose-status-is-named-blocked-but-has-class.md
#[test]
fn a_refused_revisit_on_a_status_named_like_another_class_names_its_class() {
    let schema = parse_schema(&fm(
        "title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, blocked: open, done: terminal}\ninitial_status: open\nkey_style: dated\n",
    ))
    .unwrap();
    let mut i = input("friction", "Waits");
    i.status = Some("blocked");
    i.revisit_by = Some(d("2026-12-01"));
    let problems = new_entry(&schema, DIR, None, &i, d("2026-11-14"), ACTOR).unwrap_err();
    let text = problems.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(
        text,
        ["status \"blocked\" takes no revisit_by date or revisit_when event: this collection gives it the class open, and only the classes blocked and deferred take one; remove it, or give blocked the class blocked or deferred in the collection readme"]
    );
    // A status whose name is no class word keeps the plain text.
    i.status = Some("open");
    let problems = new_entry(&schema, DIR, None, &i, d("2026-11-14"), ACTOR).unwrap_err();
    assert!(
        problems[0]
            .to_string()
            .ends_with("because no status of this collection is blocked or deferred, the classes that take one"),
        "{problems:?}"
    );
}

#[test]
fn a_revisit_by_on_an_open_or_terminal_status_is_refused() {
    for status in ["open", "fixed"] {
        let mut i = input("friction", "Not later");
        i.status = Some(status);
        i.revisit_by = Some(d("2026-12-01"));
        let problems = make(&i).unwrap_err();
        assert!(
            problems.contains(&not_needed(status)),
            "{status}: {problems:?}"
        );
    }
}

#[test]
fn the_body_is_the_input_else_the_template_else_empty() {
    let body_of = |template: Option<&str>, body: Option<&str>| {
        let mut i = input("friction", "Bodies");
        i.body = body;
        let file = new_entry(&schema(), DIR, template, &i, d("2026-11-14"), ACTOR).unwrap();
        read(&file.text).1
    };
    assert_eq!(
        body_of(Some("template text"), Some("input text")),
        frontmatter::render_body("input text")
    );
    assert_eq!(
        body_of(Some("template text"), None),
        frontmatter::render_body("template text")
    );
    assert_eq!(body_of(None, None), frontmatter::render_body(""));
}

#[test]
fn a_title_that_is_not_one_line_with_a_slug_is_a_title_problem() {
    for title in ["???", "   ", "日本語", "", "two\nlines", "two\rlines"] {
        let problems = make(&input("friction", title)).unwrap_err();
        assert!(
            problems.contains(&WriteProblem::Title(title.into())),
            "{title:?}: {problems:?}"
        );
    }
}

#[test]
fn a_hard_title_reads_back_identical() {
    let title = "Fix: \"quote\" # hash";
    let file = make(&input("friction", title)).unwrap();
    assert_eq!(meta(&file.text).title, title);
}

#[test]
fn a_template_starting_with_a_fence_stays_body() {
    let template = "---\nnot frontmatter\n---\ntext";
    let file = new_entry(
        &schema(),
        DIR,
        Some(template),
        &input("friction", "Fenced"),
        d("2026-11-14"),
        ACTOR,
    )
    .unwrap();
    let (_, body) = read(&file.text);
    assert!(body.contains(template), "{body:?}");
    assert_eq!(meta(&file.text).title, "Fenced");
}

#[test]
fn a_name_style_collection_refuses_the_reserved_stem_and_a_hex_shaped_one() {
    let go = |title: &str| {
        new_entry(
            &name_schema(),
            DIR,
            None,
            &input("friction", title),
            d("2026-11-14"),
            ACTOR,
        )
        .unwrap_err()
    };
    assert!(go("readme")
        .iter()
        .any(|p| matches!(p, WriteProblem::Stem(StemError::ReservedName(_)))));
    let hex = format!("{}{}", "0123456789", "abcdef");
    assert!(go(&hex)
        .iter()
        .any(|p| matches!(p, WriteProblem::Stem(StemError::BadKey(_)))));
    let ok = new_entry(
        &name_schema(),
        DIR,
        None,
        &input("friction", "Plain name"),
        d("2026-11-14"),
        ACTOR,
    )
    .unwrap();
    assert_eq!(ok.key.as_str(), "plain-name");
}

#[test]
fn fields_are_declared_typed_and_never_reserved() {
    let with = |name: &str, value: Value, schema: &CollectionSchema| {
        let mut i = input("friction", "Fields");
        i.fields.insert(name.into(), value);
        new_entry(schema, DIR, None, &i, d("2026-11-14"), ACTOR).unwrap_err()
    };
    let s = schema();
    let bad_type = with("severity", json!("medium"), &s);
    assert!(
        invalid(&bad_type)
            .iter()
            .any(|p| matches!(p, EntryProblem::FieldType { field, .. } if field == "severity")),
        "{bad_type:?}"
    );
    assert!(
        with("colour", json!("red"), &s).contains(&WriteProblem::FieldUndeclared("colour".into()))
    );
    assert!(
        with("created", json!("x"), &s).contains(&WriteProblem::FieldReserved("created".into()))
    );
    let mut declared = schema();
    declared.fields.insert("status".into(), FieldType::Scalar);
    assert!(with("status", json!("x"), &declared)
        .contains(&WriteProblem::FieldReserved("status".into())));
}

#[test]
fn a_null_field_is_not_written() {
    let mut i = input("friction", "Null field");
    i.fields.insert("severity".into(), Value::Null);
    let file = make(&i).unwrap();
    let (fm, _) = read(&file.text);
    assert!(!file.text.contains("severity"), "{}", file.text);
    assert!(!fm.extra.contains_key("severity"));
    assert!(!meta(&file.text).fields.contains_key("severity"));
}

#[test]
fn a_reserved_entry_key_is_never_a_field_even_when_the_schema_declares_it() {
    for name in crate::librarian::lifecycle::entry::RESERVED {
        let mut declared = schema();
        declared.fields.insert(name.into(), FieldType::Scalar);
        let mut i = input("friction", "Reserved");
        i.fields.insert(name.into(), json!("x"));
        let problems = new_entry(&declared, DIR, None, &i, d("2026-11-14"), ACTOR).unwrap_err();
        assert!(
            problems.contains(&WriteProblem::FieldReserved(name.into())),
            "{name}: {problems:?}"
        );
    }
}

#[test]
fn a_valid_that_names_no_class_is_invalid() {
    for valid in ["forever", "dated 2026-02-30"] {
        let mut i = input("friction", "Validity");
        i.valid = Some(valid);
        let problems = make(&i).unwrap_err();
        assert!(
            invalid(&problems)
                .iter()
                .any(|p| matches!(p, EntryProblem::Unparsed(_))),
            "{valid}: {problems:?}"
        );
    }
}

#[test]
fn a_four_backtick_fence_is_not_closed_by_three_backticks() {
    let readme = "## Entry template\n````\n```\n## Other\n````\nafter\n## End\nx\n";
    assert_eq!(
        entry_template(readme).as_deref(),
        Some("````\n```\n## Other\n````\nafter")
    );
}

#[test]
fn problems_print_with_their_own_display_text() {
    let inner = EntryProblem::RevisitMissing {
        status: "waiting".into(),
    };
    let text = WriteProblem::Invalid(vec![inner.clone()]).to_string();
    assert!(text.contains(&inner.to_string()), "{text}");
    let stem = StemError::ReservedName("readme".into());
    let text = WriteProblem::Stem(stem.clone()).to_string();
    assert!(text.contains(&stem.to_string()), "{text}");
}

// ---- change_status ---------------------------------------------------------------------------

fn d0() -> NaiveDate {
    d("2026-11-01")
}

fn d1() -> NaiveDate {
    d("2026-11-14")
}

fn x() -> NaiveDate {
    d("2026-12-01")
}

fn y() -> NaiveDate {
    d("2026-12-24")
}

/// A document `new_entry` wrote on `d0`.
fn doc_with(status: &str, revisit_by: Option<NaiveDate>, body: Option<&str>) -> String {
    let mut i = input("friction", "Status moves");
    i.status = Some(status);
    i.revisit_by = revisit_by;
    i.body = body;
    i.fields.insert("severity".into(), json!("high"));
    new_entry(&schema(), DIR, None, &i, d0(), ACTOR)
        .unwrap()
        .text
}

fn doc(status: &str) -> String {
    doc_with(status, None, None)
}

fn change(
    text: &str,
    status: &str,
    revisit_by: Option<NaiveDate>,
) -> Result<String, Vec<WriteProblem>> {
    change_status(text, &schema(), status, revisit_by, d1(), ACTOR)
}

#[test]
fn rewriting_the_same_status_advances_status_since() {
    let before = doc("open");
    let after = change(&before, "open", None).unwrap();
    let (b, a) = (meta(&before), meta(&after));
    assert_eq!(b.status_since, d0());
    assert_eq!(a.status, "open");
    assert_eq!(a.status_since, d1());
    assert_eq!(a.closed, None);
    assert_eq!(a.log.len(), 2);
    assert_eq!(
        a,
        EntryMeta {
            status_since: d1(),
            log: a.log.clone(),
            ..b
        }
    );
}

#[test]
fn closing_sets_status_since_and_closed() {
    let m = meta(&change(&doc("open"), "fixed", None).unwrap());
    assert_eq!(m.status, "fixed");
    assert_eq!(m.status_since, d1());
    assert_eq!(m.closed, Some(d1()));
}

#[test]
fn terminal_to_terminal_keeps_closed() {
    let m = meta(&change(&doc("fixed"), "wontfix", None).unwrap());
    assert_eq!(m.status, "wontfix");
    assert_eq!(m.status_since, d1());
    assert_eq!(m.closed, Some(d0()));
    let same = meta(&change(&doc("fixed"), "fixed", None).unwrap());
    assert_eq!(same.status_since, d1());
    assert_eq!(same.closed, Some(d0()));
}

#[test]
fn reopening_removes_closed() {
    let m = meta(&change(&doc("fixed"), "open", None).unwrap());
    assert_eq!(m.status, "open");
    assert_eq!(m.status_since, d1());
    assert_eq!(m.closed, None);
}

#[test]
fn a_hand_reopened_entry_is_repaired() {
    let text = doc("open").replacen("status: open\n", "status: open\nclosed: 2026-11-01\n", 1);
    assert_eq!(meta_unvalidated(&text).closed, Some(d0()));
    let m = meta(&change(&text, "open", None).unwrap());
    assert_eq!(m.closed, None);
    assert_eq!(m.status, "open");
}

/// `parse_entry` only: the input of a repair is not a valid entry, so it cannot go through `meta`.
fn meta_unvalidated(text: &str) -> EntryMeta {
    parse_entry(&read(text).0).unwrap()
}

#[test]
fn a_blocked_or_deferred_target_needs_revisit_by_and_the_call_wins() {
    for status in ["waiting", "parked"] {
        let problems = change(&doc("open"), status, None).unwrap_err();
        assert!(
            invalid(&problems).contains(&EntryProblem::RevisitMissing {
                status: status.into()
            }),
            "{status}: {problems:?}"
        );
        let m = meta(&change(&doc("open"), status, Some(x())).unwrap());
        assert_eq!(m.status, status);
        assert_eq!(m.revisit_by, Some(x()));
    }
    let stored = doc_with("waiting", Some(x()), None);
    let kept = meta(&change(&stored, "parked", None).unwrap());
    assert_eq!(kept.status, "parked");
    assert_eq!(kept.revisit_by, Some(x()));
    let won = meta(&change(&stored, "parked", Some(y())).unwrap());
    assert_eq!(won.revisit_by, Some(y()));
}

#[test]
fn an_open_or_terminal_target_drops_the_stored_revisit_by_and_refuses_an_argument() {
    let stored = doc_with("waiting", Some(x()), None);
    let open = meta(&change(&stored, "open", None).unwrap());
    assert_eq!(open.status, "open");
    assert_eq!(open.revisit_by, None);
    let fixed = meta(&change(&stored, "fixed", None).unwrap());
    assert_eq!(fixed.status, "fixed");
    assert_eq!(fixed.revisit_by, None);
    assert_eq!(fixed.closed, Some(d1()));
    for status in ["open", "fixed"] {
        let problems = change(&stored, status, Some(y())).unwrap_err();
        assert_eq!(problems, vec![not_needed(status)]);
    }
}

#[test]
fn a_terminal_entry_without_closed_is_repaired() {
    let text: String = doc("fixed")
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("closed:"))
        .collect();
    assert_eq!(meta_unvalidated(&text).closed, None);
    let m = meta(&change(&text, "wontfix", None).unwrap());
    assert_eq!(m.status, "wontfix");
    assert_eq!(m.closed, Some(d1()));
    assert_eq!(m.status_since, d1());
}

#[test]
fn a_stale_closed_is_not_kept_when_a_non_terminal_entry_closes() {
    let text = doc("open").replacen("status: open\n", "status: open\nclosed: 2026-11-01\n", 1);
    assert_eq!(meta_unvalidated(&text).closed, Some(d0()));
    let m = meta(&change(&text, "fixed", None).unwrap());
    assert_eq!(m.closed, Some(d1()));
}

#[test]
fn an_undeclared_word_is_refused() {
    let problems = change(&doc("open"), "nope", None).unwrap_err();
    assert!(problems.contains(&WriteProblem::StatusUndeclared("nope".into())));
}

#[test]
fn no_frontmatter_bad_yaml_and_a_non_entry_are_named() {
    assert_eq!(
        change("just text", "fixed", None).unwrap_err(),
        vec![WriteProblem::NoFrontmatter]
    );
    let bad = change("---\nkind: [unclosed\n---\nbody\n", "fixed", None).unwrap_err();
    assert!(
        matches!(bad.as_slice(), [WriteProblem::BadYaml(_)]),
        "{bad:?}"
    );
    let no_created = "---\nkind: entry\nstatus: open\ntitle: T\nentry_kind: friction\nstatus_since: 2026-11-01\n---\nbody\n";
    let problems = change(no_created, "fixed", None).unwrap_err();
    assert!(
        invalid(&problems)
            .iter()
            .any(|p| matches!(p, EntryProblem::Unparsed(_))),
        "{problems:?}"
    );
}

#[test]
fn an_invalid_input_is_not_returned_as_ok() {
    let text = doc("open").replace("entry_kind: friction", "entry_kind: bug");
    assert!(text.contains("entry_kind: bug"));
    let problems = change(&text, "open", None).unwrap_err();
    assert!(
        invalid(&problems).contains(&EntryProblem::KindUndeclared("bug".into())),
        "{problems:?}"
    );
}

#[test]
fn a_crlf_document_works() {
    let lf = doc_with("open", None, Some("line one\nline two\n"));
    let crlf = lf.replace('\n', "\r\n");
    let after = change(&crlf, "fixed", None).unwrap();
    assert_eq!(meta(&after).status, "fixed");
    assert_eq!(read(&after).1, read(&crlf).1);
    assert!(read(&after).1.contains("line one\r\nline two\r\n"));
}

#[test]
fn body_and_unknown_keys_survive() {
    let body = "# Heading\n\ntext with --- and\n```\ncode\n```\n\n\ntrailing  \n";
    let before = doc_with("open", None, Some(body)).replacen(
        "status: open\n",
        "status: open\nowners: [marius]\ntopic: x\n",
        1,
    );
    assert!(before.contains("owners: [marius]") && before.contains("topic: x"));
    let after = change(&before, "fixed", None).unwrap();
    assert_eq!(read(&after).1, read(&before).1);
    let (fm_after, _) = read(&after);
    assert_eq!(fm_after.owners, vec!["marius".to_string()]);
    assert_eq!(fm_after.topic.as_deref(), Some("x"));
    let m = meta(&after);
    assert_eq!(m.fields["severity"], json!("high"));
    assert_eq!(m.title, "Status moves");
    assert_eq!(m.created, d0());
}

// ---- change_fields ---------------------------------------------------------------------------

fn edits(list: &[(&str, Option<Value>)]) -> BTreeMap<String, Option<Value>> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.clone()))
        .collect()
}

fn alter(text: &str, list: &[(&str, Option<Value>)]) -> Result<String, Vec<WriteProblem>> {
    change_fields(text, &schema(), &edits(list))
}

/// A valid document with no `severity`.
fn bare() -> String {
    make(&input("friction", "Field edits")).unwrap().text
}

#[test]
fn a_declared_field_is_set_and_deleted() {
    let set = alter(&bare(), &[("severity", Some(json!("high")))]).unwrap();
    assert_eq!(meta(&set).fields["severity"], json!("high"));
    for gone in [None, Some(Value::Null)] {
        let m = meta(&alter(&set, &[("severity", gone)]).unwrap());
        assert!(!m.fields.contains_key("severity"), "{:?}", m.fields);
    }
}

#[test]
fn an_undeclared_field_is_refused_naming_it() {
    assert_eq!(
        alter(&bare(), &[("colour", Some(json!("red")))]).unwrap_err(),
        vec![WriteProblem::FieldUndeclared("colour".into())]
    );
}

#[test]
fn a_reserved_name_refusal_names_the_reserved_set_and_never_advises_declaring_it() {
    // `log` is the name an agent is most likely to try to repair; `valid` and `status` are
    // reserved too. Each call site that refuses a reserved name carries the same text.
    for name in ["log", "valid", "status"] {
        let mut i = input("friction", "Reserved text");
        i.fields.insert(name.into(), json!("x"));
        let from_new = new_entry(&schema(), DIR, None, &i, d("2026-11-14"), ACTOR).unwrap_err();
        let from_change =
            change_fields(&doc("open"), &schema(), &edits(&[(name, Some(json!("x")))]))
                .unwrap_err();
        for problems in [from_new, from_change] {
            let text = problems
                .iter()
                .find(|p| matches!(p, WriteProblem::FieldReserved(n) if n == name))
                .unwrap_or_else(|| panic!("{name}: {problems:?}"))
                .to_string();
            assert!(!text.contains("declare it under fields"), "{text}");
            for reserved in crate::markdown::frontmatter::RESERVED_KEYS
                .iter()
                .chain(crate::librarian::lifecycle::entry::RESERVED.iter())
            {
                assert!(text.contains(reserved), "{reserved} missing from {text}");
            }
            assert!(!text.contains("doc("), "no tool named: {text}");
            assert!(
                text.contains("written by the write path")
                    && text.contains("status, revisit_by, revisit_when, title, tags, valid")
                    && text.contains("cannot be set as a field"),
                "{text}"
            );
        }
    }
}

#[test]
fn the_not_loggable_texts_name_the_whole_rule_including_the_newline() {
    let rule = crate::librarian::lifecycle::log::CARRYABLE_RULE;
    assert!(rule.contains("newline"), "{rule}");
    for problem in [
        WriteProblem::StatusNotLoggable("a\nb".into()),
        WriteProblem::StoredStatusNotLoggable("a\nb".into()),
    ] {
        let text = problem.to_string();
        assert!(text.contains(rule), "{text}");
    }
}

#[test]
fn a_reserved_key_is_refused_here() {
    let text = doc("fixed");
    let names = ["status", "closed", "title", "owners", "entry_kind"];
    // Also with a schema that declares them: the reserved refusal must not rest on "undeclared".
    let mut declared = schema();
    for name in names {
        declared.fields.insert(name.into(), FieldType::Scalar);
    }
    for (schema, name) in [schema(), declared]
        .iter()
        .flat_map(|s| names.map(|n| (s, n)))
    {
        for edit in [Some(json!("x")), None, Some(Value::Null)] {
            let got = change_fields(&text, schema, &edits(&[(name, edit.clone())])).unwrap_err();
            assert_eq!(
                got,
                vec![WriteProblem::FieldReserved(name.into())],
                "{name} {edit:?}"
            );
        }
    }
}
fn two_anchors() -> Vec<crate::librarian::lifecycle::anchor::Anchor> {
    let h = "b".repeat(64);
    ["src/a.rs#f", "scripts/g.sh"]
        .iter()
        .map(|t| {
            crate::librarian::lifecycle::anchor::Anchor::parse(&format!("{t} sha256:{h}")).unwrap()
        })
        .collect()
}

#[test]
fn set_anchors_writes_then_an_empty_list_removes_the_key() {
    let anchors = two_anchors();
    let written = set_anchors(&doc("open"), &anchors).unwrap();
    // The `#` of a symbol target stays inside one scalar: the read-back is the input, in order.
    assert_eq!(read_entry(&written).unwrap().anchors, anchors);
    let cleared = set_anchors(&written, &[]).unwrap();
    assert!(!cleared.contains("anchors:"), "{cleared}");
    assert!(read_entry(&cleared).unwrap().anchors.is_empty());
}

#[test]
fn set_anchors_replaces_the_list_and_leaves_the_rest_of_the_entry() {
    let anchors = two_anchors();
    let first = set_anchors(&doc("open"), &anchors).unwrap();
    let second = set_anchors(&first, &anchors[1..]).unwrap();
    let m = read_entry(&second).unwrap();
    assert_eq!(m.anchors, anchors[1..].to_vec());
    assert_eq!(m.status, "open");
    assert_eq!(m.entry_kind, read_entry(&doc("open")).unwrap().entry_kind);
}

#[test]
fn set_anchors_replaces_a_list_that_does_not_read_and_refuses_another_defect() {
    let anchors = two_anchors();
    let with = |item: &str| doc("open").replacen("---\n", &format!("---\nanchors: {item}\n"), 1);
    for bad in ["5", "['not an anchor']"] {
        let broken = with(bad);
        assert!(
            read_entry(&broken).is_err(),
            "the fixture is corrupt: {bad}"
        );
        let repaired = set_anchors(&broken, &anchors).unwrap();
        assert_eq!(read_entry(&repaired).unwrap().anchors, anchors, "{bad}");
    }
    let two_faults = with("5").replacen("status: open\n", "", 1);
    assert!(
        set_anchors(&two_faults, &anchors).is_err(),
        "a missing status still refuses"
    );
}

#[test]
fn set_anchors_on_a_document_with_no_frontmatter_is_refused() {
    let problems = set_anchors("just text\n", &two_anchors()).unwrap_err();
    assert!(
        problems.contains(&WriteProblem::NoFrontmatter),
        "{problems:?}"
    );
}

#[test]
fn document_anchors_are_written_on_a_spec_with_no_entry_fields() {
    let doc = "---\nkind: spec\nstatus: draft\ntitle: T\n---\n\n# T\n";
    let a = Anchor::parse(
        "src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000",
    )
    .unwrap();
    let out = set_document_anchors(doc, &[a]).unwrap();
    assert!(out.contains("anchors:\n- src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000\n"), "{out}");
    assert!(out.ends_with("\n# T\n"), "{out}");
}

#[test]
fn a_heading_anchor_that_a_bare_yaml_item_would_misread_round_trips() {
    let hash = "0".repeat(64);
    let doc = "---\nstatus: draft\ntitle: T\n---\n\n# T\n";
    for target in ["docs/p.md#Task 1: Index", "docs/p.md#Issue #12"] {
        let a = Anchor::parse(&format!("{target} sha256:{hash}")).unwrap();
        let out = set_document_anchors(doc, std::slice::from_ref(&a)).unwrap();
        let read = crate::librarian::lifecycle::anchor::document::read_doc_anchors(&out);
        assert!(read.unread.is_empty(), "{target}: {out}");
        assert_eq!(read.anchors, [a], "{target}: {out}");
        assert!(out.contains("status: draft\ntitle: T\n"), "{out}");
    }
}

#[test]
fn a_blank_line_or_a_comment_inside_the_old_list_does_not_leave_old_anchors_behind() {
    let hash = "0".repeat(64);
    let a = Anchor::parse(&format!("src/new.rs#f sha256:{hash}")).unwrap();
    for gap in ["\n", "# a note\n"] {
        let doc = format!(
            "---\nstatus: draft\nanchors:\n- src/a.rs#a sha256:{hash}\n{gap}- src/b.rs#b sha256:{hash}\ntitle: T\n---\n\n# T\n"
        );
        let out = set_document_anchors(&doc, std::slice::from_ref(&a)).unwrap();
        let read = crate::librarian::lifecycle::anchor::document::read_doc_anchors(&out);
        assert_eq!(read.anchors, std::slice::from_ref(&a), "gap {gap:?}: {out}");
        let cleared = set_document_anchors(&doc, &[]).unwrap();
        let (fm, _) = crate::markdown::frontmatter::parse(&cleared).unwrap();
        let fm = fm.expect("the frontmatter still parses after the list is cleared");
        assert_eq!(fm.title.as_deref(), Some("T"), "gap {gap:?}: {cleared}");
        assert!(!fm.extra.contains_key("anchors"), "gap {gap:?}: {cleared}");
    }
}

#[test]
fn document_anchors_add_a_block_to_a_file_with_no_frontmatter() {
    let doc = "# Plain spec\n\nbody\n";
    let a = Anchor::parse(
        "src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000",
    )
    .unwrap();
    let out = set_document_anchors(doc, &[a]).unwrap();
    assert_eq!(
        out,
        "---\nanchors:\n- src/a.rs#f sha256:0000000000000000000000000000000000000000000000000000000000000000\n---\n\n# Plain spec\n\nbody\n"
    );
}

#[test]
fn an_empty_list_on_a_file_with_no_frontmatter_changes_nothing() {
    let doc = "# Plain\n";
    assert_eq!(set_document_anchors(doc, &[]).unwrap(), doc);
}

#[test]
fn document_anchors_keep_the_status_of_a_crlf_document() {
    let doc = "---\r\nkind: spec\r\nstatus: archived\r\n---\r\n\r\n# T\r\n";
    let a = Anchor::parse(&format!("src/a.rs#f sha256:{}", "0".repeat(64))).unwrap();
    let out = set_document_anchors(doc, &[a]).unwrap();
    let fm = frontmatter::parse(&out)
        .unwrap()
        .0
        .expect("one frontmatter block");
    assert_eq!(fm.status.as_deref(), Some("archived"), "{out:?}");
    assert!(fm.extra.contains_key("anchors"), "{out:?}");
    assert_eq!(out.matches("anchors:").count(), 1, "{out:?}");
}

#[test]
fn set_anchors_still_refuses_a_spec() {
    let doc = "---\nkind: spec\ntitle: T\n---\n";
    assert!(set_anchors(doc, &[]).is_err());
}

#[test]
fn anchors_is_refused_as_a_field_on_create_and_update() {
    let mut i = input("friction", "Anchored");
    i.fields
        .insert("anchors".into(), json!(["src/a.rs sha256:x"]));
    let problems = make(&i).unwrap_err();
    assert!(
        problems.contains(&WriteProblem::FieldReserved("anchors".into())),
        "{problems:?}"
    );
    for edit in [Some(json!(["x"])), None, Some(Value::Null)] {
        let got = change_fields(
            &doc("open"),
            &schema(),
            &edits(&[("anchors", edit.clone())]),
        )
        .unwrap_err();
        assert_eq!(
            got,
            vec![WriteProblem::FieldReserved("anchors".into())],
            "{edit:?}"
        );
    }
    let got = upd(
        &doc("open"),
        &with_fields(&[("anchors", Some(json!(["x"])))]),
    )
    .unwrap_err();
    assert!(
        got.contains(&WriteProblem::FieldReserved("anchors".into())),
        "{got:?}"
    );
}

#[test]
fn a_wrongly_typed_value_is_invalid() {
    let problems = alter(&bare(), &[("severity", Some(json!("medium")))]).unwrap_err();
    assert!(
        invalid(&problems)
            .iter()
            .any(|p| matches!(p, EntryProblem::FieldType { field, .. } if field == "severity")),
        "{problems:?}"
    );
}

#[test]
fn body_and_other_keys_survive() {
    let body = "# Heading\n\ntext with --- and\n```\ncode\n```\n\n\ntrailing  \n";
    let before = doc_with("open", None, Some(body)).replacen(
        "status: open\n",
        "status: open\nowners: [marius]\ntopic: x\n",
        1,
    );
    assert!(before.contains("owners: [marius]") && before.contains("topic: x"));
    let after = alter(&before, &[("severity", Some(json!("low")))]).unwrap();
    assert_eq!(read(&after).1, read(&before).1);
    let (fm_after, _) = read(&after);
    assert_eq!(fm_after.owners, vec!["marius".to_string()]);
    assert_eq!(fm_after.topic.as_deref(), Some("x"));
    let m = meta(&after);
    assert_eq!(m.fields["severity"], json!("low"));
    assert_eq!(m.title, "Status moves");
    assert_eq!(m.status, "open");
    assert_eq!(m.created, d0());
    assert_eq!(m.status_since, d0());
}

#[test]
fn an_empty_edit_returns_a_valid_document_unchanged_and_an_invalid_one_as_err() {
    let clean = doc("open");
    assert_eq!(alter(&clean, &[]).unwrap(), clean);
    let bad = doc("open").replace("entry_kind: friction", "entry_kind: bug");
    assert!(bad.contains("entry_kind: bug"));
    let problems = alter(&bad, &[]).unwrap_err();
    assert!(
        invalid(&problems).contains(&EntryProblem::KindUndeclared("bug".into())),
        "{problems:?}"
    );
}

#[test]
fn a_mixed_batch_is_refused_naming_the_bad_field() {
    let got = alter(
        &bare(),
        &[
            ("severity", Some(json!("high"))),
            ("colour", Some(json!("red"))),
        ],
    )
    .unwrap_err();
    assert_eq!(got, vec![WriteProblem::FieldUndeclared("colour".into())]);
}

#[test]
fn a_stray_undeclared_key_can_be_deleted() {
    let stray = bare().replacen("status: open\n", "status: open\ncolour: red\n", 1);
    assert!(stray.contains("colour: red"));
    let problems = alter(&stray, &[]).unwrap_err();
    assert!(
        invalid(&problems).contains(&EntryProblem::FieldUndeclared("colour".into())),
        "{problems:?}"
    );
    for gone in [None, Some(Value::Null)] {
        let fixed = alter(&stray, &[("colour", gone)]).unwrap();
        assert!(!fixed.contains("colour"), "{fixed}");
    }
    assert_eq!(
        alter(&stray, &[("colour", Some(json!("blue")))]).unwrap_err(),
        vec![WriteProblem::FieldUndeclared("colour".into())]
    );
}

/// The table columns no declared field may take and `is_reserved_name` does not list: `key`,
/// `class`, `archived`, `fields`.
fn table_only_names() -> Vec<&'static str> {
    crate::librarian::lifecycle::schema::TABLE_COLUMNS
        .iter()
        .copied()
        .filter(|n| !is_reserved_name(n))
        .collect()
}

// mutation: leave the table columns out of both checks; refuse the delete of a carried stray
// table-column key too; drop the columns from the text.
#[test]
fn a_table_column_name_is_reserved_when_set_on_either_write_path() {
    let names = table_only_names();
    // `archived` is a table column and an entry key (`entry::RESERVED`), so it is not here.
    assert!(
        names.contains(&"class") && !names.contains(&"archived"),
        "{names:?}"
    );
    for name in names {
        // The field-edit path.
        assert_eq!(
            alter(&bare(), &[(name, Some(json!("x")))]).unwrap_err(),
            vec![WriteProblem::FieldReserved(name.into())],
            "{name}"
        );
        // The create path.
        let mut i = input("friction", "Reserved column");
        i.fields.insert(name.into(), json!("x"));
        let problems = make(&i).unwrap_err();
        assert!(
            problems.contains(&WriteProblem::FieldReserved(name.into())),
            "{name}: {problems:?}"
        );
        assert!(
            !problems.contains(&WriteProblem::FieldUndeclared(name.into())),
            "{name}: its remedy, declare it under fields, cannot work: {problems:?}"
        );
    }
}

/// A stray key a person put in by hand is repaired by deleting it, and that stays true for a name
/// that is a table column: reserving the name for a SET must not take the repair away.
#[test]
fn a_stray_table_column_key_can_still_be_deleted() {
    for name in table_only_names() {
        let stray = bare().replacen("status: open\n", &format!("status: open\n{name}: x\n"), 1);
        assert!(stray.contains(&format!("{name}: x")), "{name}");
        for gone in [None, Some(Value::Null)] {
            let fixed = alter(&stray, &[(name, gone)]).unwrap();
            assert!(!fixed.contains(&format!("{name}: x")), "{name}: {fixed}");
        }
    }
}

#[test]
fn the_reserved_text_lists_the_table_columns() {
    let text = WriteProblem::FieldReserved("created".into()).to_string();
    let list = text
        .split("(reserved: ")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .unwrap();
    let listed: Vec<&str> = list.split(", ").collect();
    for name in table_only_names() {
        assert!(listed.contains(&name), "{name} missing from: {list}");
    }
}

#[test]
fn deleting_an_undeclared_key_the_document_lacks_is_refused() {
    for gone in [None, Some(Value::Null)] {
        assert_eq!(
            alter(&bare(), &[("colour", gone)]).unwrap_err(),
            vec![WriteProblem::FieldUndeclared("colour".into())]
        );
    }
    // A declared key that is absent still deletes, as a no-op.
    let same = alter(&bare(), &[("severity", None)]).unwrap();
    assert_eq!(same, bare());
}

#[test]
fn an_empty_edit_returns_a_hand_laid_document_byte_for_byte() {
    let hand = "---\nkind: entry\nstatus: open\ntitle: 'Hand laid'\ntags: [a, b]\nowners: [marius]\ncreated: 2026-11-01\nentry_kind: friction\nseverity: 'high'\nstatus_since: 2026-11-01\n---\n\nbody   \n";
    assert_eq!(meta(hand).fields["severity"], json!("high"));
    assert_eq!(alter(hand, &[]).unwrap(), hand);
}

#[test]
fn no_frontmatter_and_bad_yaml_are_named() {
    assert_eq!(
        alter("just text", &[("severity", Some(json!("low")))]).unwrap_err(),
        vec![WriteProblem::NoFrontmatter]
    );
    let bad = alter("---\nkind: [unclosed\n---\nbody\n", &[]).unwrap_err();
    assert!(
        matches!(bad.as_slice(), [WriteProblem::BadYaml(_)]),
        "{bad:?}"
    );
}

// ---- revisit rule ----------------------------------------------------------------------------

#[test]
fn new_entry_refuses_a_past_revisit_by() {
    let today = d("2026-11-14");
    let yesterday = d("2026-11-13");
    let mut i = input("friction", "Late");
    i.status = Some("waiting");
    i.revisit_by = Some(yesterday);
    let problems = new_entry(&schema(), DIR, None, &i, today, ACTOR).unwrap_err();
    assert_eq!(problems, vec![WriteProblem::RevisitPast(yesterday)]);
    // A date equal to today is allowed: the doctor fires only when `revisit_by < today`.
    i.revisit_by = Some(today);
    let m = meta(
        &new_entry(&schema(), DIR, None, &i, today, ACTOR)
            .unwrap()
            .text,
    );
    assert_eq!(m.revisit_by, Some(today));
}

#[test]
fn change_status_refuses_a_past_revisit_by_and_a_stored_past_date() {
    // (a) the call's own date is before today (today is `d1()`, 2026-11-14).
    let past = d("2026-11-13");
    assert_eq!(
        change(&doc("open"), "waiting", Some(past)).unwrap_err(),
        vec![WriteProblem::RevisitPast(past)]
    );
    // A date equal to today is allowed.
    let m = meta(&change(&doc("open"), "waiting", Some(d1())).unwrap());
    assert_eq!(m.revisit_by, Some(d1()));
    // (b) no call date, and the stored one is before today.
    let stale = d("2026-11-10");
    let stored = doc_with("waiting", Some(stale), None);
    assert_eq!(
        change(&stored, "parked", None).unwrap_err(),
        vec![WriteProblem::RevisitPast(stale)]
    );
    // A fresh date from the call replaces the stale stored one.
    let m = meta(&change(&stored, "parked", Some(x())).unwrap());
    assert_eq!(m.revisit_by, Some(x()));
    // (c) an open or terminal target drops the stored past date.
    for status in ["open", "fixed"] {
        let m = meta(&change(&stored, status, None).unwrap());
        assert_eq!(m.status, status);
        assert_eq!(m.revisit_by, None);
    }
}

#[test]
fn a_blank_body_is_the_template() {
    let body_of = |body: Option<&str>| {
        let mut i = input("friction", "Blank");
        i.body = body;
        let file = new_entry(
            &schema(),
            DIR,
            Some("template text"),
            &i,
            d("2026-11-14"),
            ACTOR,
        )
        .unwrap();
        read(&file.text).1
    };
    let template = body_of(None);
    assert_eq!(template, frontmatter::render_body("template text"));
    for blank in ["  \n", "", " \t\r\n\n"] {
        assert_eq!(body_of(Some(blank)), template, "{blank:?}");
    }
    // A body with text keeps its own text.
    assert_eq!(body_of(Some("mine")), frontmatter::render_body("mine"));
}

#[test]
fn every_problem_text_names_its_remedy() {
    let entry_problem = |status: &str| EntryProblem::RevisitMissing {
        status: status.into(),
    };
    let hex_stem =
        entry_stem(name_schema().key_style, d("2026-11-14"), "0123456789abcdef").unwrap_err();
    let all = vec![
        WriteProblem::KindUndeclared("bug".into()),
        WriteProblem::StatusUndeclared("nope".into()),
        task_refuses_fixed(),
        WriteProblem::Title("???".into()),
        WriteProblem::Stem(StemError::ReservedName("readme".into())),
        WriteProblem::Stem(hex_stem),
        WriteProblem::BadYaml("did not find expected ']'".into()),
        WriteProblem::NoFrontmatter,
        WriteProblem::FieldUndeclared("colour".into()),
        WriteProblem::FieldReserved("log".into()),
        WriteProblem::FieldKept("severity".into()),
        not_needed("open"),
        WriteProblem::RevisitPast(d("2026-11-13")),
        WriteProblem::EmptyUpdate,
        WriteProblem::StatusNotLoggable("a -> b".into()),
        WriteProblem::StoredStatusNotLoggable("a -> b".into()),
        WriteProblem::KindFixed,
        WriteProblem::KindNotRepairable("bug".into()),
        WriteProblem::DateOrder {
            field: "closed",
            date: d("2026-07-01"),
            created: d("2026-08-01"),
        },
        WriteProblem::DateInFuture {
            field: "created",
            date: d("2026-12-01"),
        },
        WriteProblem::ClosedMismatch { terminal: true },
        WriteProblem::ClosedMismatch { terminal: false },
        WriteProblem::FixedStem("Not A Key".into()),
        WriteProblem::Invalid(vec![entry_problem("waiting")]),
        // Several inner problems must not add a second separator.
        WriteProblem::Invalid(vec![entry_problem("waiting"), entry_problem("parked")]),
        // `parse_entry` collects several errors at once; `Unparsed` carries them all.
        WriteProblem::Invalid(vec![EntryProblem::Unparsed(vec![
            EntryError::Missing("created"),
            EntryError::Missing("status_since"),
        ])]),
    ];
    // No wildcard: a new variant fails to compile here until a case is added above.
    let _exhaustive = |p: &WriteProblem| match p {
        WriteProblem::KindUndeclared(_)
        | WriteProblem::StatusUndeclared(_)
        | WriteProblem::StatusNotOfKind { .. }
        | WriteProblem::Title(_)
        | WriteProblem::Stem(_)
        | WriteProblem::BadYaml(_)
        | WriteProblem::NoFrontmatter
        | WriteProblem::FieldUndeclared(_)
        | WriteProblem::FieldReserved(_)
        | WriteProblem::FieldKept(_)
        | WriteProblem::RevisitNotNeeded { .. }
        | WriteProblem::RevisitPast(_)
        | WriteProblem::EmptyUpdate
        | WriteProblem::StatusNotLoggable(_)
        | WriteProblem::StoredStatusNotLoggable(_)
        | WriteProblem::KindFixed
        | WriteProblem::KindNotRepairable(_)
        | WriteProblem::DateOrder { .. }
        | WriteProblem::DateInFuture { .. }
        | WriteProblem::ClosedMismatch { .. }
        | WriteProblem::FixedStem(_)
        | WriteProblem::Invalid(_) => (),
    };
    const OPENERS: [&str; 8] = [
        "pass", "use", "remove", "declare", "fix", "give", "name", "edit",
    ];
    for problem in all {
        let text = problem.to_string();
        let parts: Vec<&str> = text.split("; ").collect();
        assert_eq!(parts.len(), 2, "{text}");
        assert!(parts.iter().all(|p| !p.trim().is_empty()), "{text}");
        assert!(
            OPENERS.iter().any(|o| parts[1].starts_with(o)),
            "the remedy of {text:?} must start with one of {OPENERS:?}"
        );
    }
}

// ---- update_entry ----------------------------------------------------------------------------

fn upd(text: &str, spec: &UpdateSpec<'_>) -> Result<String, Vec<WriteProblem>> {
    update_entry(text, &schema(), spec, d1(), ACTOR)
}

fn with_fields(list: &[(&str, Option<Value>)]) -> UpdateSpec<'static> {
    UpdateSpec {
        fields: edits(list),
        ..UpdateSpec::default()
    }
}

/// A document hand-edited into two defects: an undeclared status and an undeclared stray key.
fn stray_doc() -> String {
    let text = doc("open").replacen("status: open\n", "status: wip\nbogus: 1\n", 1);
    assert!(text.contains("status: wip\nbogus: 1\n"), "{text}");
    text
}

#[test]
fn one_update_repairs_a_stray_key_and_a_bad_status() {
    let text = stray_doc();
    let spec = UpdateSpec {
        status: Some("open"),
        fields: edits(&[("bogus", None)]),
        ..UpdateSpec::default()
    };
    let fixed = upd(&text, &spec).unwrap();
    let m = meta(&fixed);
    assert!(validate_entry(&schema(), &m).is_empty());
    assert_eq!(m.status, "open");
    assert_eq!(m.status_since, d1());
    assert!(!fixed.contains("\nbogus:"), "{fixed}");
}

#[test]
fn two_separate_calls_cannot_repair_the_same_document() {
    // Call B of the write-core spec still holds: each function re-reads its own result.
    let text = stray_doc();
    let problems = change(&text, "open", None).unwrap_err();
    assert!(!invalid(&problems).is_empty(), "{problems:?}");
    let problems = alter(&text, &[("bogus", None)]).unwrap_err();
    assert!(!invalid(&problems).is_empty(), "{problems:?}");
}

#[test]
fn update_entry_sets_title_tags_and_valid_together() {
    let spec = UpdateSpec {
        title: Some("A new title"),
        tags: Some(vec![" a ".into(), "".into(), "b".into(), "a".into()]),
        valid: Some(Some("dated 2026-11-14")),
        ..UpdateSpec::default()
    };
    let text = upd(&doc("open"), &spec).unwrap();
    let m = meta(&text);
    assert_eq!(m.title, "A new title");
    assert_eq!(m.tags, vec!["a".to_string(), "b".to_string()]);
    assert_eq!(m.valid, Some(Validity::Dated("2026-11-14".into())));
    // The body and the untouched status_since survive.
    assert_eq!(read(&text).1, read(&doc("open")).1);
    assert_eq!(m.status_since, d0());
    let removed = UpdateSpec {
        valid: Some(None),
        ..UpdateSpec::default()
    };
    let text = upd(&text, &removed).unwrap();
    assert_eq!(meta(&text).valid, None);
    assert!(!text.contains("\nvalid:"), "{text}");
    // `Some(vec![])` clears the tags.
    let cleared = UpdateSpec {
        tags: Some(Vec::new()),
        ..UpdateSpec::default()
    };
    assert!(meta(&upd(&text, &cleared).unwrap()).tags.is_empty());
}

#[test]
fn a_valid_that_names_no_class_is_invalid_in_an_update() {
    let spec = UpdateSpec {
        valid: Some(Some("forever")),
        ..UpdateSpec::default()
    };
    let problems = upd(&doc("open"), &spec).unwrap_err();
    assert!(!invalid(&problems).is_empty(), "{problems:?}");
}

#[test]
fn a_title_with_a_line_break_is_refused() {
    for title in ["two\nlines", "two\rlines", "???", ""] {
        let spec = UpdateSpec {
            title: Some(title),
            ..UpdateSpec::default()
        };
        assert_eq!(
            upd(&doc("open"), &spec).unwrap_err(),
            vec![WriteProblem::Title(title.into())],
            "{title:?}"
        );
    }
}

#[test]
fn an_empty_spec_is_refused() {
    assert_eq!(
        upd(&doc("open"), &UpdateSpec::default()).unwrap_err(),
        vec![WriteProblem::EmptyUpdate]
    );
}

#[test]
fn entry_kind_cannot_change() {
    let problems = upd(
        &doc("open"),
        &with_fields(&[("entry_kind", Some(json!("note")))]),
    )
    .unwrap_err();
    assert_eq!(problems, vec![WriteProblem::KindFixed]);
    assert!(problems[0].to_string().contains("fixed"), "{problems:?}");
    // The other refusals of the same call are still collected.
    let both = upd(
        &doc("open"),
        &with_fields(&[
            ("entry_kind", Some(json!("note"))),
            ("colour", Some(json!("red"))),
        ]),
    )
    .unwrap_err();
    assert!(both.contains(&WriteProblem::KindFixed), "{both:?}");
    assert!(
        both.contains(&WriteProblem::FieldUndeclared("colour".into())),
        "{both:?}"
    );
}

#[test]
fn a_document_that_does_not_parse_as_an_entry_is_not_repaired() {
    let text: String = doc("open")
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("created:"))
        .collect();
    let spec = UpdateSpec {
        title: Some("Retitled"),
        ..UpdateSpec::default()
    };
    let problems = upd(&text, &spec).unwrap_err();
    assert!(
        invalid(&problems)
            .iter()
            .any(|p| matches!(p, EntryProblem::Unparsed(errors) if errors.contains(&EntryError::Missing("created")))),
        "{problems:?}"
    );
}

#[test]
fn an_undeclared_entry_kind_is_not_repaired_and_the_refusal_names_it() {
    let text = doc("open").replacen("entry_kind: friction\n", "entry_kind: bug\n", 1);
    assert!(text.contains("entry_kind: bug\n"), "{text}");
    let spec = UpdateSpec {
        title: Some("Retitled"),
        ..UpdateSpec::default()
    };
    let problems = upd(&text, &spec).unwrap_err();
    assert_eq!(
        problems,
        vec![WriteProblem::KindNotRepairable("bug".into())]
    );
    let shown = problems[0].to_string();
    assert!(
        shown.contains("\"bug\"") && shown.contains("cannot change"),
        "{shown}"
    );
}

#[test]
fn an_entry_with_closed_missing_is_repaired_by_a_terminal_status_write() {
    let text: String = doc("fixed")
        .split_inclusive('\n')
        .filter(|l| !l.starts_with("closed:"))
        .collect();
    let spec = UpdateSpec {
        status: Some("wontfix"),
        ..UpdateSpec::default()
    };
    let m = meta(&upd(&text, &spec).unwrap());
    assert_eq!(m.status, "wontfix");
    assert_eq!(m.closed, Some(d1()));
    assert_eq!(m.status_since, d1());
}

#[test]
fn title_only_update_ignores_a_past_revisit_by() {
    let stale = d("2026-11-10");
    let stored = doc_with("waiting", Some(stale), None);
    let spec = UpdateSpec {
        title: Some("Retitled"),
        ..UpdateSpec::default()
    };
    let m = meta(&upd(&stored, &spec).unwrap());
    assert_eq!(m.title, "Retitled");
    assert_eq!(m.revisit_by, Some(stale));
    assert_eq!(m.status_since, d0());
}

#[test]
fn an_overdue_blocked_entry_takes_a_new_date_with_a_status_write() {
    let stored = doc_with("waiting", Some(d("2026-11-10")), None);
    let spec = UpdateSpec {
        status: Some("waiting"),
        revisit_by: Some(x()),
        ..UpdateSpec::default()
    };
    let m = meta(&upd(&stored, &spec).unwrap());
    assert_eq!(m.status, "waiting");
    assert_eq!(m.revisit_by, Some(x()));
    assert_eq!(m.status_since, d1());
}

#[test]
fn revisit_by_alone_redates_and_keeps_status_since() {
    let stored = doc_with("waiting", Some(d("2026-11-10")), None);
    let spec = UpdateSpec {
        revisit_by: Some(x()),
        ..UpdateSpec::default()
    };
    let m = meta(&upd(&stored, &spec).unwrap());
    assert_eq!(m.status, "waiting");
    assert_eq!(m.revisit_by, Some(x()));
    assert_eq!(m.status_since, d0());
    // A date equal to today is allowed.
    let today = UpdateSpec {
        revisit_by: Some(d1()),
        ..UpdateSpec::default()
    };
    assert_eq!(meta(&upd(&stored, &today).unwrap()).revisit_by, Some(d1()));
}

#[test]
fn revisit_by_alone_on_an_open_entry_is_refused() {
    let spec = UpdateSpec {
        revisit_by: Some(x()),
        ..UpdateSpec::default()
    };
    assert_eq!(
        upd(&doc("open"), &spec).unwrap_err(),
        vec![not_needed("open")]
    );
}

#[test]
fn revisit_by_alone_in_the_past_is_refused() {
    let past = d("2026-11-13");
    let spec = UpdateSpec {
        revisit_by: Some(past),
        ..UpdateSpec::default()
    };
    assert_eq!(
        upd(&doc_with("waiting", Some(x()), None), &spec).unwrap_err(),
        vec![WriteProblem::RevisitPast(past)]
    );
}

// ---- revisit_when ----------------------------------------------------------------------------

fn when_spec<'a>(status: Option<&'a str>, phrase: &'a str) -> UpdateSpec<'a> {
    UpdateSpec {
        status,
        revisit_when: Some(phrase),
        ..UpdateSpec::default()
    }
}

/// Breaks if blocking still demands a date when the agent names the event it waits on.
#[test]
fn blocking_with_only_revisit_when_writes_it() {
    let m = meta(
        &upd(
            &doc("open"),
            &when_spec(Some("waiting"), "the operator rules"),
        )
        .unwrap(),
    );
    assert_eq!(m.status, "waiting");
    assert_eq!(m.revisit_when.as_deref(), Some("the operator rules"));
    assert_eq!(m.revisit_by, None);
}

#[test]
fn blocking_with_neither_is_revisit_missing() {
    let spec = UpdateSpec {
        status: Some("waiting"),
        ..UpdateSpec::default()
    };
    assert_eq!(
        invalid(&upd(&doc("open"), &spec).unwrap_err()),
        vec![EntryProblem::RevisitMissing {
            status: "waiting".into()
        }]
    );
}

/// Breaks if a move between two waiting classes drops the event, or a move out of them keeps a
/// stale event or date.
#[test]
fn blocked_to_deferred_keeps_revisit_when_and_leaving_removes_both_keys() {
    let waiting = upd(&doc("open"), &when_spec(Some("waiting"), "e")).unwrap();
    let parked = UpdateSpec {
        status: Some("parked"),
        ..UpdateSpec::default()
    };
    assert_eq!(
        meta(&upd(&waiting, &parked).unwrap())
            .revisit_when
            .as_deref(),
        Some("e")
    );
    let both = upd(&doc_with("waiting", Some(x()), None), &when_spec(None, "e")).unwrap();
    for target in ["open", "fixed"] {
        let spec = UpdateSpec {
            status: Some(target),
            ..UpdateSpec::default()
        };
        for stored in [&waiting, &both] {
            let text = upd(stored, &spec).unwrap();
            let m = meta(&text);
            assert_eq!((m.revisit_by, m.revisit_when), (None, None), "{target}");
            assert!(
                !text.lines().any(|l| l.starts_with("revisit_when:")),
                "{target}: {text}"
            );
        }
    }
}

#[test]
fn revisit_when_alone_on_an_open_entry_is_revisit_not_needed() {
    assert_eq!(
        upd(&doc("open"), &when_spec(None, "e")).unwrap_err(),
        vec![not_needed("open")]
    );
}

/// Breaks if a phrase given alone keeps a stored date that would decide the revisit over it, re-dates
/// the status, or logs nothing (or logs a phrase that did not change).
#[test]
fn revisit_when_alone_on_a_waiting_entry_replaces_the_date_and_logs_both() {
    let stored = doc_with("waiting", Some(x()), None);
    let text = upd(&stored, &when_spec(None, "a Windows host exists")).unwrap();
    let m = meta(&text);
    assert_eq!(m.revisit_when.as_deref(), Some("a Windows host exists"));
    assert_eq!(m.revisit_by, None);
    assert_eq!(m.status_since, d0());
    assert_eq!(edited(&text), ["revisit_by", "revisit_when"]);
    let again = upd(&text, &when_spec(None, "a Windows host exists")).unwrap();
    assert_eq!(log_of(&again), log_of(&text));
}

/// Breaks if re-blocking on an event is refused for a stored date that has passed: the agent that
/// names the event would have to invent a new date.
#[test]
fn reblocking_with_revisit_when_replaces_a_past_stored_date() {
    let stored = doc_with("waiting", Some(d("2026-11-10")), None);
    let m = meta(&upd(&stored, &when_spec(Some("waiting"), "e")).unwrap());
    assert_eq!((m.revisit_by, m.revisit_when.as_deref()), (None, Some("e")));
}

/// Breaks if a date and an event given together lose one, or a new date drops the stored event.
#[test]
fn a_date_given_with_or_after_an_event_keeps_both() {
    let both = UpdateSpec {
        status: Some("waiting"),
        revisit_by: Some(x()),
        revisit_when: Some("e"),
        ..UpdateSpec::default()
    };
    let text = upd(&doc("open"), &both).unwrap();
    let m = meta(&text);
    assert_eq!(
        (m.revisit_by, m.revisit_when.as_deref()),
        (Some(x()), Some("e"))
    );
    let redate = UpdateSpec {
        revisit_by: Some(y()),
        ..UpdateSpec::default()
    };
    let m = meta(&upd(&text, &redate).unwrap());
    assert_eq!(
        (m.revisit_by, m.revisit_when.as_deref()),
        (Some(y()), Some("e"))
    );
}

#[test]
fn new_entry_blocked_with_revisit_when_is_valid_and_open_with_it_is_refused() {
    let mut i = input("friction", "Waits on an event");
    i.status = Some("waiting");
    i.revisit_when = Some("the operator rules");
    let m = meta(&make(&i).unwrap().text);
    assert_eq!(m.revisit_when.as_deref(), Some("the operator rules"));
    assert_eq!(m.revisit_by, None);
    i.status = Some("open");
    assert!(make(&i).unwrap_err().contains(&not_needed("open")));
}

/// Breaks if `revisit_when` can be written as a declared field, around the checks of the write.
#[test]
fn revisit_when_given_as_a_field_is_reserved() {
    let spec = with_fields(&[("revisit_when", Some(json!("e")))]);
    assert!(upd(&doc_with("waiting", Some(x()), None), &spec)
        .unwrap_err()
        .contains(&WriteProblem::FieldReserved("revisit_when".into())));
}

#[test]
fn update_entry_collects_the_refusals_of_every_part() {
    let spec = UpdateSpec {
        status: Some("nope"),
        title: Some("two\nlines"),
        fields: edits(&[("colour", Some(json!("red")))]),
        ..UpdateSpec::default()
    };
    let problems = upd(&doc("open"), &spec).unwrap_err();
    assert!(problems.contains(&WriteProblem::StatusUndeclared("nope".into())));
    assert!(problems.contains(&WriteProblem::Title("two\nlines".into())));
    assert!(problems.contains(&WriteProblem::FieldUndeclared("colour".into())));
}

#[test]
fn update_entry_re_reads_its_result() {
    // A wrongly typed value passes every pre-check and is caught by the one re-read.
    let problems = upd(
        &doc("open"),
        &with_fields(&[("severity", Some(json!("medium")))]),
    )
    .unwrap_err();
    assert!(!invalid(&problems).is_empty(), "{problems:?}");
}

// ---- render_entry ----------------------------------------------------------------------------

fn dates(created: &str, since: &str, closed: Option<&str>) -> EntryDates {
    EntryDates {
        created: d(created),
        status_since: d(since),
        closed: closed.map(d),
    }
}

fn rules(refuse_past_revisit: bool, fixed_stem: Option<&str>) -> RenderRules {
    RenderRules {
        refuse_past_revisit,
        fixed_stem: fixed_stem.map(str::to_string),
        created_by: None,
    }
}

fn render(
    input: &NewEntry<'_>,
    dates: &EntryDates,
    rules: &RenderRules,
) -> Result<EntryFile, Vec<WriteProblem>> {
    render_entry(&schema(), DIR, None, input, dates, d("2026-11-15"), rules)
}

#[test]
fn render_entry_writes_the_three_dates_it_is_given() {
    let mut i = input("friction", "Old and closed");
    i.status = Some("fixed");
    let file = render(
        &i,
        &dates("2026-08-01", "2026-09-01", Some("2026-10-01")),
        &rules(true, None),
    )
    .unwrap();
    let m = meta(&file.text);
    assert_eq!(m.created, d("2026-08-01"));
    assert_eq!(m.status_since, d("2026-09-01"));
    assert_eq!(m.closed, Some(d("2026-10-01")));
}

#[test]
fn render_entry_builds_the_dated_stem_from_created() {
    let i = input("friction", "Old one");
    let file = render(
        &i,
        &dates("2026-08-01", "2026-08-01", None),
        &rules(true, None),
    )
    .unwrap();
    assert_eq!(file.rel_path, format!("{DIR}/2026-08-01-old-one.md"));
    assert_eq!(file.key.as_str(), "2026-08-01-old-one");
}

#[test]
fn render_entry_uses_a_fixed_stem() {
    let i = input("friction", "Whatever the title says");
    let file = render(
        &i,
        &dates("2026-08-01", "2026-08-01", None),
        &rules(true, Some("ic-16-declared-not-wired")),
    )
    .unwrap();
    assert_eq!(file.rel_path, format!("{DIR}/ic-16-declared-not-wired.md"));
    assert_eq!(file.key.as_str(), "ic-16-declared-not-wired");
    // A stem that is not a key, and the reserved stem, get their own refusal.
    for bad in ["Not A Key", "readme"] {
        let problems = render(
            &i,
            &dates("2026-08-01", "2026-08-01", None),
            &rules(true, Some(bad)),
        )
        .unwrap_err();
        assert_eq!(problems, vec![WriteProblem::FixedStem(bad.to_string())]);
    }
}

#[test]
fn render_entry_with_a_fixed_stem_needs_no_slug_in_the_title() {
    let when = dates("2026-08-01", "2026-08-01", None);
    let file = render(
        &input("friction", "日本語"),
        &when,
        &rules(true, Some("ic-16-x")),
    )
    .unwrap();
    assert_eq!(file.rel_path, format!("{DIR}/ic-16-x.md"));
    // An empty title or one with a line break is still refused, with or without a fixed stem.
    for title in ["", "two\nlines"] {
        let problems = render(
            &input("friction", title),
            &when,
            &rules(true, Some("ic-16-x")),
        )
        .unwrap_err();
        assert!(
            problems.contains(&WriteProblem::Title(title.to_string())),
            "{problems:?}"
        );
    }
    // Without a fixed stem the unsluggable title is a Title problem.
    let problems = render(&input("friction", "日本語"), &when, &rules(true, None)).unwrap_err();
    assert_eq!(problems, vec![WriteProblem::Title("日本語".to_string())]);
}

#[test]
fn render_entry_refuses_dates_out_of_order() {
    let mut i = input("friction", "Backwards");
    i.status = Some("fixed");
    let problems = render(
        &i,
        &dates("2026-08-01", "2026-07-01", Some("2026-07-15")),
        &rules(true, None),
    )
    .unwrap_err();
    assert!(
        problems.contains(&WriteProblem::DateOrder {
            field: "status_since",
            date: d("2026-07-01"),
            created: d("2026-08-01"),
        }),
        "{problems:?}"
    );
    assert!(
        problems.contains(&WriteProblem::DateOrder {
            field: "closed",
            date: d("2026-07-15"),
            created: d("2026-08-01"),
        }),
        "{problems:?}"
    );
}

#[test]
fn render_entry_refuses_a_date_after_now() {
    let i = input("friction", "From the future");
    let problems = render(
        &i,
        &dates("2026-12-01", "2026-12-01", None),
        &rules(true, None),
    )
    .unwrap_err();
    assert!(
        problems.contains(&WriteProblem::DateInFuture {
            field: "created",
            date: d("2026-12-01"),
        }),
        "{problems:?}"
    );
}

#[test]
fn render_entry_refuses_closed_mismatch() {
    let open = input("friction", "Open with closed");
    let problems = render(
        &open,
        &dates("2026-08-01", "2026-08-01", Some("2026-09-01")),
        &rules(true, None),
    )
    .unwrap_err();
    assert!(
        problems.contains(&WriteProblem::ClosedMismatch { terminal: false }),
        "{problems:?}"
    );
    let mut done = input("friction", "Terminal without closed");
    done.status = Some("fixed");
    let problems = render(
        &done,
        &dates("2026-08-01", "2026-08-01", None),
        &rules(true, None),
    )
    .unwrap_err();
    assert!(
        problems.contains(&WriteProblem::ClosedMismatch { terminal: true }),
        "{problems:?}"
    );
}

#[test]
fn render_entry_keeps_a_past_revisit_by_when_the_rule_is_off() {
    let mut i = input("friction", "Parked long ago");
    i.status = Some("parked");
    i.revisit_by = Some(d("2026-10-01"));
    let when = dates("2026-08-01", "2026-08-01", None);
    let m = meta(&render(&i, &when, &rules(false, None)).unwrap().text);
    assert_eq!(m.revisit_by, Some(d("2026-10-01")));
    let problems = render(&i, &when, &rules(true, None)).unwrap_err();
    assert_eq!(problems, vec![WriteProblem::RevisitPast(d("2026-10-01"))]);
}

// ---- the entry log ---------------------------------------------------------------------------

use crate::librarian::lifecycle::log::{LogEvent, LogItem};

fn log_of(text: &str) -> Vec<LogItem> {
    meta(text).log
}

#[test]
fn a_new_entry_carries_one_created_item() {
    let file = make(&input("friction", "Has a log")).unwrap();
    assert_eq!(
        log_of(&file.text),
        [LogItem {
            date: d("2026-11-14"),
            event: LogEvent::Created {
                status: "open".into()
            },
            actor: ACTOR.into()
        }]
    );
}

#[test]
fn a_status_change_appends_a_changed_item() {
    let log = log_of(&change(&doc("open"), "fixed", None).unwrap());
    assert_eq!(log.len(), 2);
    assert_eq!(
        log[1],
        LogItem {
            date: d1(),
            event: LogEvent::Changed {
                from: "open".into(),
                to: "fixed".into()
            },
            actor: ACTOR.into()
        }
    );
}

#[test]
fn a_second_reconfirmation_on_the_same_day_adds_nothing() {
    let once = change(&doc("open"), "open", None).unwrap();
    assert_eq!(log_of(&once).len(), 2);
    assert_eq!(
        log_of(&once)[1].event,
        LogEvent::Confirmed {
            status: "open".into()
        }
    );
    assert_eq!(change(&once, "open", None).unwrap(), once);
}

#[test]
fn an_entry_without_a_log_gets_one_item_on_its_first_change() {
    let old = render_entry(
        &schema(),
        DIR,
        None,
        &input("friction", "Old entry"),
        &EntryDates {
            created: d0(),
            status_since: d0(),
            closed: None,
        },
        d0(),
        &rules(true, None),
    )
    .unwrap()
    .text;
    assert!(!old.contains("log:"), "{old}");
    assert!(log_of(&old).is_empty());
    let log = log_of(&change(&old, "fixed", None).unwrap());
    assert_eq!(log.len(), 1);
    assert_eq!(
        log[0].event,
        LogEvent::Changed {
            from: "open".into(),
            to: "fixed".into()
        }
    );
}

#[test]
fn a_tags_update_adds_no_item() {
    let waiting = doc_with("waiting", Some(x()), None);
    let spec = UpdateSpec {
        tags: Some(vec!["a".into()]),
        ..UpdateSpec::default()
    };
    assert_eq!(log_of(&upd(&waiting, &spec).unwrap()), log_of(&waiting));
}

fn edited(text: &str) -> Vec<String> {
    log_of(text)
        .into_iter()
        .filter_map(|item| match item.event {
            LogEvent::Edited { field } => Some(field),
            _ => None,
        })
        .collect()
}

#[test]
fn a_title_a_field_a_revisit_and_a_valid_each_add_one_edited_item() {
    let waiting = doc_with("waiting", Some(x()), None);
    let before = log_of(&waiting);
    for (spec, field) in [
        (
            UpdateSpec {
                revisit_by: Some(y()),
                ..UpdateSpec::default()
            },
            "revisit_by",
        ),
        (with_fields(&[("severity", Some(json!("low")))]), "severity"),
        (
            UpdateSpec {
                title: Some("New title"),
                ..UpdateSpec::default()
            },
            "title",
        ),
        (
            UpdateSpec {
                valid: Some(Some("dated 2026-11-14")),
                ..UpdateSpec::default()
            },
            "valid",
        ),
    ] {
        let log = log_of(&upd(&waiting, &spec).unwrap());
        assert_eq!(log.len(), before.len() + 1, "{field}");
        assert_eq!(log[..before.len()], before[..], "{field}");
        assert_eq!(
            log[before.len()],
            LogItem {
                date: d1(),
                event: LogEvent::Edited {
                    field: field.into()
                },
                actor: ACTOR.into()
            },
            "{field}"
        );
    }
}

#[test]
fn an_update_that_sets_what_is_already_there_adds_no_item() {
    let waiting = doc_with("waiting", Some(x()), None);
    let first = UpdateSpec {
        title: Some("Kept"),
        valid: Some(Some("dated 2026-11-14")),
        ..with_fields(&[("severity", Some(json!("low")))])
    };
    let base = upd(&waiting, &first).unwrap();
    assert_eq!(edited(&base), ["severity", "title", "valid"]);
    let again = UpdateSpec {
        revisit_by: Some(x()),
        ..first
    };
    assert_eq!(log_of(&upd(&base, &again).unwrap()), log_of(&base));
}

#[test]
fn deleting_a_field_that_was_set_adds_an_item_and_deleting_an_absent_one_adds_none() {
    let later = d1().checked_add_days(chrono::Days::new(1)).unwrap();
    let delete = with_fields(&[("severity", None)]);
    let text = update_entry(&doc("open"), &schema(), &delete, later, ACTOR).unwrap();
    assert_eq!(edited(&text), ["severity"]);
    assert_eq!(log_of(&text).last().unwrap().date, later);
    let again = update_entry(&text, &schema(), &delete, later, ACTOR).unwrap();
    assert_eq!(log_of(&again), log_of(&text));
}

#[test]
fn the_edited_items_of_one_update_come_in_field_order_then_title() {
    let spec = UpdateSpec {
        title: Some("New title"),
        ..with_fields(&[("severity", Some(json!("low")))])
    };
    assert_eq!(
        edited(&upd(&doc("open"), &spec).unwrap()),
        ["severity", "title"]
    );
}

#[test]
fn a_status_the_grammar_cannot_carry_is_refused() {
    let odd = odd_schema("open");
    let text = new_entry(
        &odd,
        DIR,
        None,
        &input("friction", "Odd status"),
        d0(),
        ACTOR,
    )
    .unwrap()
    .text;
    let problems = change_status(&text, &odd, "a -> b", None, d1(), ACTOR).unwrap_err();
    assert_eq!(problems, [WriteProblem::StatusNotLoggable("a -> b".into())]);
}

#[test]
fn an_actor_with_whitespace_is_stored_as_one_token() {
    let text = new_entry(
        &schema(),
        DIR,
        None,
        &input("friction", "Odd actor"),
        d0(),
        "codescout: a b",
    )
    .unwrap()
    .text;
    assert_eq!(log_of(&text)[0].actor, "codescout:_a_b");
}

#[test]
fn fifty_changes_give_fifty_one_items_in_order() {
    let mut text = doc("open");
    for n in 0..50u64 {
        let day = d0().checked_add_days(chrono::Days::new(n + 1)).unwrap();
        let status = if n % 2 == 0 { "waiting" } else { "open" };
        let revisit =
            (status == "waiting").then(|| day.checked_add_days(chrono::Days::new(30)).unwrap());
        text = change_status(&text, &schema(), status, revisit, day, ACTOR).unwrap();
    }
    let log = log_of(&text);
    assert_eq!(log.len(), 51);
    assert!(log.windows(2).all(|w| w[0].date <= w[1].date));
}

fn with_null_log() -> String {
    let old = render_entry(
        &schema(),
        DIR,
        None,
        &input("friction", "Null log"),
        &EntryDates {
            created: d0(),
            status_since: d0(),
            closed: None,
        },
        d0(),
        &rules(true, None),
    )
    .unwrap()
    .text;
    let out = old.replacen("status: open\n", "status: open\nlog: null\n", 1);
    assert!(
        out.contains("log: null\n") && !out.contains("log:\n"),
        "{out}"
    );
    out
}

#[test]
fn a_null_log_is_an_empty_one_and_the_first_status_write_appends() {
    let text = with_null_log();
    assert!(log_of(&text).is_empty());
    let log = log_of(&change(&text, "fixed", None).unwrap());
    assert_eq!(
        log.iter().map(|i| i.event.clone()).collect::<Vec<_>>(),
        [LogEvent::Changed {
            from: "open".into(),
            to: "fixed".into()
        }]
    );
}

#[test]
fn update_entry_appends_the_item_of_a_status_write() {
    let spec = UpdateSpec {
        status: Some("fixed"),
        ..UpdateSpec::default()
    };
    let log = log_of(&upd(&doc("open"), &spec).unwrap());
    assert_eq!(
        log[1],
        LogItem {
            date: d1(),
            event: LogEvent::Changed {
                from: "open".into(),
                to: "fixed".into()
            },
            actor: ACTOR.into()
        }
    );
    let text = update_entry(&doc("open"), &schema(), &spec, d1(), "codescout: a b").unwrap();
    assert_eq!(log_of(&text)[1].actor, "codescout:_a_b");
}

#[test]
fn a_status_and_a_title_in_one_update_add_a_change_and_an_edit() {
    let spec = UpdateSpec {
        status: Some("fixed"),
        title: Some("New title"),
        ..UpdateSpec::default()
    };
    let log = log_of(&upd(&doc("open"), &spec).unwrap());
    assert_eq!(log.len(), 3);
    assert!(matches!(log[1].event, LogEvent::Changed { .. }));
    assert_eq!(
        log[2].event,
        LogEvent::Edited {
            field: "title".into()
        }
    );
}

/// A schema holding a status word the log grammar cannot carry. `parse_schema` refuses such a
/// word, so the word is inserted after parsing: this builds the state the defensive
/// `StatusNotLoggable` branches of `write` guard against.
fn odd_schema(initial: &str) -> CollectionSchema {
    let mut schema = parse_schema(
        &fm("title: F\nlifetime: ledger\nentry_kinds: [friction]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nkey_style: dated\n"),
    )
    .unwrap();
    schema.statuses.insert(
        "a -> b".into(),
        crate::librarian::lifecycle::schema::StatusClass::Open,
    );
    schema.initial_status = initial.into();
    schema
}

#[test]
fn a_stored_status_the_grammar_cannot_carry_is_named_as_the_entrys_own() {
    let odd = odd_schema("open");
    let mut i = input("friction", "Stored odd");
    i.status = Some("a -> b");
    let stored = render_entry(
        &odd,
        DIR,
        None,
        &i,
        &EntryDates {
            created: d0(),
            status_since: d0(),
            closed: None,
        },
        d0(),
        &RenderRules {
            refuse_past_revisit: true,
            fixed_stem: None,
            created_by: None,
        },
    )
    .unwrap()
    .text;
    assert_eq!(
        change_status(&stored, &odd, "done", None, d1(), ACTOR).unwrap_err(),
        [WriteProblem::StoredStatusNotLoggable("a -> b".into())]
    );
    let open = new_entry(&odd, DIR, None, &input("friction", "Open one"), d0(), ACTOR)
        .unwrap()
        .text;
    assert_eq!(
        change_status(&open, &odd, "a -> b", None, d1(), ACTOR).unwrap_err(),
        [WriteProblem::StatusNotLoggable("a -> b".into())]
    );
}

#[test]
fn an_initial_status_the_grammar_cannot_carry_refuses_the_creation() {
    let odd = odd_schema("a -> b");
    let problems = new_entry(
        &odd,
        DIR,
        None,
        &input("friction", "Odd start"),
        d0(),
        ACTOR,
    )
    .unwrap_err();
    assert_eq!(problems, [WriteProblem::StatusNotLoggable("a -> b".into())]);
}

#[test]
fn the_creation_item_names_the_status_the_entry_starts_in() {
    let log = log_of(&doc_with("waiting", Some(x()), None));
    assert_eq!(log.len(), 1);
    assert_eq!(
        log[0].event,
        LogEvent::Created {
            status: "waiting".into()
        }
    );
}

#[test]
fn dedupe_compares_with_the_last_item_only_and_a_later_day_appends() {
    let mut text = doc("open");
    for status in ["fixed", "open", "fixed"] {
        text = change(&text, status, None).unwrap();
    }
    assert_eq!(log_of(&text).len(), 4);
    let once = change(&doc("open"), "open", None).unwrap();
    let later = d1().checked_add_days(chrono::Days::new(1)).unwrap();
    let twice = change_status(&once, &schema(), "open", None, later, ACTOR).unwrap();
    let log = log_of(&twice);
    assert_eq!(log.len(), 3);
    assert_eq!(log[2].date, later);
    assert_eq!(
        log[2].event,
        LogEvent::Confirmed {
            status: "open".into()
        }
    );
}

// ---- the lifecycle of the entry's type -------------------------------------------------------

/// The schema of a ledger whose readme names the types `types_line` (`type: law`, `types: [..]`).
fn typed(types_line: &str) -> CollectionSchema {
    parse_schema(&fm(&format!("title: R\nlifetime: ledger\n{types_line}\n"))).unwrap()
}

fn added(schema: &CollectionSchema, kind: &str) -> String {
    new_entry(schema, DIR, None, &input(kind, "One"), d0(), ACTOR)
        .unwrap()
        .text
}

fn close_in_mixed_ledger(kind: &str, status: &str) -> Vec<WriteProblem> {
    let schema = typed("types: [bug, task]");
    let text = added(&schema, kind);
    change_status(&text, &schema, status, None, d1(), ACTOR).unwrap_err()
}

fn added_status(kind: &str) -> String {
    meta(&added(&typed("types: [task, decision]"), kind)).status
}

fn added_status_in_law_ledger(kind: &str) -> String {
    meta(&added(&typed("type: law"), kind)).status
}

fn task_refuses_fixed() -> WriteProblem {
    WriteProblem::StatusNotOfKind {
        status: "fixed".into(),
        kind: "task".into(),
        allowed: ["blocked", "done", "dropped", "open", "superseded", "taken"]
            .map(String::from)
            .to_vec(),
    }
}

#[test]
fn a_status_of_another_type_is_refused_in_a_mixed_ledger() {
    // types: [bug, task]; a task entry closed `fixed`.
    let problems = close_in_mixed_ledger("task", "fixed");
    assert!(problems.contains(&task_refuses_fixed()), "{problems:?}");
}

#[test]
fn the_refusal_of_a_status_of_another_type_lists_the_statuses_of_the_kind() {
    assert_eq!(
        task_refuses_fixed().to_string(),
        "status \"fixed\" is not a status of kind \"task\"; use one of its statuses: blocked, done, dropped, open, superseded, taken"
    );
}

#[test]
fn a_new_entry_given_a_status_of_another_type_is_refused() {
    let mut i = input("task", "One");
    i.status = Some("fixed");
    let problems = new_entry(&typed("types: [bug, task]"), DIR, None, &i, d0(), ACTOR).unwrap_err();
    assert_eq!(problems, [task_refuses_fixed()]);
}

#[test]
fn a_new_entry_starts_at_the_initial_status_of_its_kinds_type() {
    // types: [task, decision]; add --kind decision with no status.
    assert_eq!(added_status("decision"), "accepted");
    assert_eq!(added_status("residual"), "open");
}

#[test]
fn a_kind_alias_takes_its_types_lifecycle() {
    // type: law; add --kind gotcha.
    assert_eq!(added_status_in_law_ledger("gotcha"), "new");
}
