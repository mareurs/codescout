//! The default box layout: five boxes, each with the rule that says what belongs in it.

use std::collections::BTreeMap;
use std::path::Path;

use super::open::collection_summary;
use crate::librarian::lifecycle::box_folder::collection_addresses;

/// The collections whose name repeats their box on purpose: the root ledger and the constitution.
const FIXED_NAMES: [&str; 2] = ["runtime/runtime", "constitution/constitution"];
/// The box that holds the collections the codescout skills write.
const SKILL_BOX: &str = "codescout";
/// The collections the codescout skills write: they belong in [`SKILL_BOX`].
const SKILL_COLLECTIONS: [&str; 4] = ["recon", "hygiene", "pika", "prompt-hamsa"];

/// The five default boxes, in order: the box key and its filing rule. The rule is one line; a new
/// box of that key gets it as the lead line of its readme.
pub const DEFAULT_BOXES: [(&str, &str); 5] = [
    (
        "codescout",
        "A codescout skill, hook or tool writes it, or it measures codescout tool use.",
    ),
    (
        "quality",
        "A defect or a gap that someone found: something is wrong or missing.",
    ),
    (
        "knowledge",
        "Read to learn what is true or what was decided.",
    ),
    (
        "runtime",
        "Read to decide what to do next; the root ledger lives here.",
    ),
    (
        "knowledge-log",
        "The log of one work stream, kept as history.",
    ),
];

/// The filing rule of `box_key`, when it is one of the [`DEFAULT_BOXES`].
pub fn filing_rule(box_key: &str) -> Option<&'static str> {
    DEFAULT_BOXES
        .iter()
        .find(|(key, _)| *key == box_key)
        .map(|(_, rule)| *rule)
}

/// The notes of the layout drift in the live collections of `root`, one line each: advisory, never
/// a finding. In order: a collection named as its box (`runtime/runtime` and
/// `constitution/constitution` are fixed names and stay), a skill's collection outside the box
/// `codescout`, and collections whose readmes open with the same sentence. A collection with no
/// readable readme gives no summary and so no note of the third kind.
pub fn layout_notes(root: &Path) -> Vec<String> {
    let mut repeated = Vec::new();
    let mut skills = Vec::new();
    let mut by_summary: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for address in collection_addresses(root) {
        let (box_key, name) = (address.box_key.as_str(), address.collection.as_str());
        let full = address.to_string();
        if box_key == name && !FIXED_NAMES.contains(&full.as_str()) {
            repeated.push(format!(
                "{full} repeats its box name; move it: codescout box mv {full} <box>/<name>"
            ));
        }
        if box_key != SKILL_BOX && SKILL_COLLECTIONS.contains(&name) {
            skills.push(format!(
                "{full} is a skill's collection; move it: codescout box mv {full} {SKILL_BOX}/{name}"
            ));
        }
        let summary = collection_summary(root, &address.dir());
        if !summary.is_empty() {
            by_summary.entry(summary).or_default().push(full);
        }
    }
    let mut groups: Vec<Vec<String>> = by_summary
        .into_values()
        .filter(|group| group.len() > 1)
        .map(|mut group| {
            group.sort();
            group
        })
        .collect();
    groups.sort();
    repeated.sort();
    skills.sort();
    let same = groups.iter().map(|group| {
        format!(
            "{} carry the same summary; edit the readme of each",
            group.join(", ")
        )
    });
    repeated.into_iter().chain(skills).chain(same).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repository whose `files` are `(path, text)` pairs.
    fn repo(files: &[(&str, &str)]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let path = t.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        t
    }

    /// A collection readme whose first sentence is `summary`.
    fn readme(summary: &str) -> String {
        format!("---\ntitle: T\nlifetime: ledger\n---\n# T\n\n{summary}\n")
    }

    #[test]
    fn a_repeated_box_name_is_a_note_but_not_the_root_ledger() {
        let t = repo(&[
            (
                "docs/boxes/bugs/bugs/readme.md",
                &readme("Bugs of one kind."),
            ),
            (
                "docs/boxes/runtime/runtime/readme.md",
                &readme("The ledger."),
            ),
            (
                "docs/boxes/constitution/constitution/readme.md",
                &readme("The rules."),
            ),
        ]);
        assert_eq!(
            layout_notes(t.path()),
            ["bugs/bugs repeats its box name; move it: codescout box mv bugs/bugs <box>/<name>"]
        );
    }

    #[test]
    fn a_skill_collection_outside_codescout_is_a_note_with_its_mv_command() {
        let t = repo(&[
            ("docs/boxes/runtime/recon/readme.md", &readme("Recon one.")),
            (
                "docs/boxes/notes/hygiene/readme.md",
                &readme("Hygiene one."),
            ),
            ("docs/boxes/notes/pika/readme.md", &readme("Pika one.")),
            (
                "docs/boxes/notes/prompt-hamsa/readme.md",
                &readme("Hamsa one."),
            ),
            ("docs/boxes/notes/other/readme.md", &readme("Other one.")),
        ]);
        let notes = layout_notes(t.path());
        assert_eq!(notes.len(), 4, "{notes:?}");
        assert!(
            notes.contains(&"notes/hygiene is a skill's collection; move it: codescout box mv notes/hygiene codescout/hygiene".to_string()),
            "{notes:?}"
        );
        assert!(
            notes.contains(&"runtime/recon is a skill's collection; move it: codescout box mv runtime/recon codescout/recon".to_string()),
            "{notes:?}"
        );
        // Sorted by address.
        let mut sorted = notes.clone();
        sorted.sort();
        assert_eq!(notes, sorted);
    }

    #[test]
    fn the_same_collection_in_codescout_is_not() {
        let t = repo(&[
            (
                "docs/boxes/codescout/recon/readme.md",
                &readme("Recon one."),
            ),
            (
                "docs/boxes/codescout/hygiene/readme.md",
                &readme("Hygiene one."),
            ),
            ("docs/boxes/codescout/pika/readme.md", &readme("Pika one.")),
            (
                "docs/boxes/codescout/prompt-hamsa/readme.md",
                &readme("Hamsa one."),
            ),
        ]);
        assert_eq!(layout_notes(t.path()), Vec::<String>::new());
    }

    #[test]
    fn two_collections_with_one_summary_are_one_note() {
        let t = repo(&[
            ("docs/boxes/a/two/readme.md", &readme("Same words. More.")),
            ("docs/boxes/a/one/readme.md", &readme("Same words. Other.")),
            ("docs/boxes/b/three/readme.md", &readme("Same words.")),
            ("docs/boxes/b/four/readme.md", &readme("Different words.")),
            // No text beyond the heading: no summary, no note.
            (
                "docs/boxes/c/empty-a/readme.md",
                "---\ntitle: T\n---\n# T\n",
            ),
            (
                "docs/boxes/c/empty-b/readme.md",
                "---\ntitle: T\n---\n# T\n",
            ),
        ]);
        assert_eq!(
            layout_notes(t.path()),
            ["a/one, a/two, b/three carry the same summary; edit the readme of each"]
        );
    }

    #[test]
    fn the_notes_come_repeat_then_skill_then_summary() {
        let t = repo(&[
            ("docs/boxes/a/a/readme.md", &readme("Same words.")),
            ("docs/boxes/b/b/readme.md", &readme("Own b.")),
            ("docs/boxes/z/pika/readme.md", &readme("Same words.")),
        ]);
        let notes = layout_notes(t.path());
        assert_eq!(notes.len(), 4, "{notes:?}");
        assert!(notes[0].starts_with("a/a repeats"), "{notes:?}");
        assert!(notes[1].starts_with("b/b repeats"), "{notes:?}");
        assert!(notes[2].starts_with("z/pika is a skill"), "{notes:?}");
        assert!(notes[3].starts_with("a/a, z/pika carry"), "{notes:?}");
    }

    #[test]
    fn a_repository_with_no_boxes_has_no_note() {
        let t = repo(&[]);
        assert!(layout_notes(t.path()).is_empty());
    }

    /// A repository with the root ledger and the three drifts.
    fn drifted() -> tempfile::TempDir {
        repo(&[
            ("docs/boxes/runtime/readme.md", crate::librarian::lifecycle::testkit::BOX),
            (
                "docs/boxes/runtime/runtime/readme.md",
                "---\ntitle: R\nlifetime: ledger\nentry_kinds: [note]\nfields:\n  topics:\n    type: list\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
            ),
            ("docs/boxes/bugs/bugs/readme.md", &readme("Bugs of one kind.")),
            ("docs/boxes/notes/recon/readme.md", &readme("Shared line.")),
            ("docs/boxes/notes/other/readme.md", &readme("Shared line.")),
        ])
    }

    const THREE: [&str; 3] = [
        "bugs/bugs repeats its box name; move it: codescout box mv bugs/bugs <box>/<name>",
        "notes/recon is a skill's collection; move it: codescout box mv notes/recon codescout/recon",
        "notes/other, notes/recon carry the same summary; edit the readme of each",
    ];

    #[test]
    fn layout_notes_do_not_change_the_exit_code() {
        let t = drifted();
        let mut out = Vec::new();
        let got = super::super::root::check_root(Err("no binary"), t.path(), false, &[], &mut out)
            .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(got.code, 0, "{text}");
        for line in THREE {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
    }

    #[test]
    fn the_json_object_has_layout_notes() {
        let t = drifted();
        let mut out = Vec::new();
        let got = super::super::root::check_root(Err("no binary"), t.path(), true, &[], &mut out)
            .unwrap();
        assert_eq!(got.code, 0, "{}", got.stdout);
        let object: serde_json::Value = serde_json::from_str(&got.stdout).unwrap();
        assert_eq!(object["layout_notes"], serde_json::json!(THREE));
        // No drift: the key is an empty array.
        let clean = repo(&[
            ("docs/boxes/runtime/readme.md", crate::librarian::lifecycle::testkit::BOX),
            (
                "docs/boxes/runtime/runtime/readme.md",
                "---\ntitle: R\nlifetime: ledger\nentry_kinds: [note]\nfields:\n  topics:\n    type: list\nstatuses: {open: open, done: terminal}\ninitial_status: open\n---\n",
            ),
        ]);
        let got = super::super::root::check_root(
            Err("no binary"),
            clean.path(),
            true,
            &[],
            &mut Vec::new(),
        )
        .unwrap();
        let object: serde_json::Value = serde_json::from_str(&got.stdout).unwrap();
        assert_eq!(object["layout_notes"], serde_json::json!([]));
    }

    #[test]
    fn the_five_boxes_have_one_rule_each() {
        assert_eq!(DEFAULT_BOXES.len(), 5);
        let keys: Vec<&str> = DEFAULT_BOXES.iter().map(|(key, _)| *key).collect();
        assert_eq!(
            keys,
            [
                "codescout",
                "quality",
                "knowledge",
                "runtime",
                "knowledge-log"
            ]
        );
        assert_eq!(
            filing_rule("quality"),
            Some("A defect or a gap that someone found: something is wrong or missing.")
        );
        assert_eq!(
            filing_rule("knowledge-log"),
            Some("The log of one work stream, kept as history.")
        );
        assert_eq!(filing_rule("notes"), None);
    }

    #[test]
    fn every_rule_text_is_pinned() {
        for (key, rule) in [
            (
                "codescout",
                "A codescout skill, hook or tool writes it, or it measures codescout tool use.",
            ),
            (
                "quality",
                "A defect or a gap that someone found: something is wrong or missing.",
            ),
            (
                "knowledge",
                "Read to learn what is true or what was decided.",
            ),
            (
                "runtime",
                "Read to decide what to do next; the root ledger lives here.",
            ),
            (
                "knowledge-log",
                "The log of one work stream, kept as history.",
            ),
        ] {
            assert_eq!(filing_rule(key), Some(rule), "{key}");
        }
    }
}
