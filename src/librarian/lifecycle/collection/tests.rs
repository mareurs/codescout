use super::*;
use crate::librarian::identity::key::Key;
use crate::librarian::lifecycle::address::Target;
use crate::librarian::lifecycle::layout::PlacementError;
use crate::librarian::lifecycle::schema::{KeyStyle, Lifetime, SchemaError};
use crate::librarian::lifecycle::testkit::{entry, LEDGER, STREAM, STREAM_NO_EXIT};
use crate::librarian::lifecycle::tree::TreeProblem;
use std::fs;

/// A temp checkout holding `files` (repo-relative path, text).
fn checkout(files: &[(&str, &str)]) -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    for (rel, text) in files {
        let path = t.path().join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    t
}

fn ledger_with_template() -> String {
    format!("{LEDGER}# L\n\n## Entry template\nWrite what happened.\n\n## After\nx\n")
}

fn address(s: &str) -> Address {
    match crate::librarian::lifecycle::address::parse_target(s) {
        Ok(Target::Address(a)) => a,
        other => panic!("{s}: {other:?}"),
    }
}

#[test]
fn finds_a_collection_by_its_address_and_by_its_bare_name() {
    let t = checkout(&[
        ("docs/boxes/q/a/readme.md", LEDGER),
        ("docs/boxes/q/b/readme.md", STREAM),
    ]);
    for (target, lifetime, dir) in [
        ("a", Lifetime::Ledger, "docs/boxes/q/a"),
        ("q/a", Lifetime::Ledger, "docs/boxes/q/a"),
        ("b", Lifetime::Stream, "docs/boxes/q/b"),
    ] {
        let loaded = load_collection(t.path(), target).unwrap();
        assert_eq!(
            loaded.address,
            address(dir.trim_start_matches("docs/boxes/"))
        );
        assert_eq!(loaded.schema().lifetime, lifetime);
        assert_eq!(loaded.dir, dir);
        assert_eq!(loaded.node().dir, dir);
        assert!(!loaded.node().ended);
        assert_eq!(loaded.template, None);
        assert_eq!(loaded.schema(), &loaded.node().schema);
    }
}

#[test]
fn an_ended_collection_loads_where_it_stands() {
    let ended = STREAM.replace(
        "exit_when: it ships\n",
        "exit_when: it ships\nended: 2026-10-05\n",
    );
    let t = checkout(&[("docs/boxes/q/old/readme.md", &ended)]);
    let loaded = load_collection(t.path(), "old").unwrap();
    assert_eq!(loaded.dir, "docs/boxes/q/old");
    assert!(loaded.node().ended);
}

#[test]
fn a_bare_name_resolves_when_one_box_holds_it() {
    let t = checkout(&[
        ("docs/boxes/quality/bugs/readme.md", LEDGER),
        ("docs/boxes/quality/inbox/readme.md", LEDGER),
        // A folder with no readme is no collection, so `bugs` is still held by one box.
        ("docs/boxes/runtime/bugs/2026-10-01-x.md", "x"),
    ]);
    assert_eq!(resolve(t.path(), "bugs").unwrap(), address("quality/bugs"));
    assert_eq!(
        resolve(t.path(), "quality/bugs").unwrap(),
        address("quality/bugs")
    );
    assert!(is_live_collection(t.path(), "bugs"));
    assert!(matches!(
        resolve(t.path(), "runtime/bugs"),
        Err(CollectionLoadError::NotFound(target)) if target == "runtime/bugs"
    ));
    assert!(matches!(
        resolve(t.path(), "nope"),
        Err(CollectionLoadError::NotFound(target)) if target == "nope"
    ));
}

#[test]
fn a_bare_name_two_boxes_hold_is_ambiguous_and_names_both() {
    let t = checkout(&[
        ("docs/boxes/work/inbox/readme.md", LEDGER),
        ("docs/boxes/quality/inbox/readme.md", STREAM),
    ]);
    match load_collection(t.path(), "inbox") {
        Err(e @ CollectionLoadError::Ambiguous { .. }) => {
            let text = e.to_string();
            let CollectionLoadError::Ambiguous { key, addresses } = e else {
                unreachable!()
            };
            assert_eq!(key, "inbox");
            assert_eq!(addresses, [address("quality/inbox"), address("work/inbox")]);
            assert!(
                text.contains("quality/inbox, work/inbox") && text.contains("address"),
                "{text}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(!is_live_collection(t.path(), "inbox"));
}

/// The root box is the default: a bare name that `runtime` holds goes to it, whatever another box
/// holds. An address still opens the other box, and two boxes with no `runtime` stay ambiguous.
#[test]
fn a_bare_name_the_default_box_holds_goes_to_it() {
    let t = checkout(&[
        ("docs/boxes/runtime/probes/readme.md", LEDGER),
        ("docs/boxes/knowledge/probes/readme.md", LEDGER),
        ("docs/boxes/quality/probes/readme.md", LEDGER),
    ]);
    assert_eq!(
        resolve(t.path(), "probes").unwrap(),
        address("runtime/probes")
    );
    assert!(is_live_collection(t.path(), "probes"));
    for other in ["knowledge/probes", "quality/probes"] {
        assert_eq!(resolve(t.path(), other).unwrap(), address(other), "{other}");
    }
    // Without a `runtime` holder the same name is ambiguous and names every holder.
    let t = checkout(&[
        ("docs/boxes/knowledge/probes/readme.md", LEDGER),
        ("docs/boxes/quality/probes/readme.md", LEDGER),
    ]);
    assert!(matches!(
        resolve(t.path(), "probes"),
        Err(CollectionLoadError::Ambiguous { addresses, .. }) if addresses.len() == 2
    ));
}

#[test]
fn an_address_resolves_even_when_the_bare_name_is_ambiguous() {
    let t = checkout(&[
        ("docs/boxes/runtime/inbox/readme.md", LEDGER),
        ("docs/boxes/quality/inbox/readme.md", STREAM),
    ]);
    let loaded = load_collection(t.path(), "runtime/inbox").unwrap();
    assert_eq!(loaded.address, address("runtime/inbox"));
    assert_eq!(loaded.schema().lifetime, Lifetime::Ledger);
    assert!(is_live_collection(t.path(), "quality/inbox"));
}

#[test]
fn a_readme_key_resolves_to_the_collection_it_names_when_no_bare_name_does() {
    // `codescout box recon` prints `key runtime-recon`: the key a citation uses must open it too.
    let t = checkout(&[
        ("docs/boxes/runtime/recon/readme.md", STREAM),
        ("docs/boxes/runtime/residuals/readme.md", LEDGER),
        ("docs/boxes/runtime/runtime/readme.md", LEDGER),
    ]);
    for (target, want) in [
        ("runtime-recon", "runtime/recon"),
        ("runtime-residuals", "runtime/residuals"),
        ("runtime-runtime", "runtime/runtime"),
    ] {
        assert_eq!(
            resolve(t.path(), target).unwrap(),
            address(want),
            "{target}"
        );
        assert!(is_live_collection(t.path(), target), "{target}");
    }
    // A bare name still resolves as it did.
    assert_eq!(
        resolve(t.path(), "recon").unwrap(),
        address("runtime/recon")
    );
    // A key that names nothing stays NotFound.
    assert!(matches!(
        resolve(t.path(), "runtime-nope"),
        Err(CollectionLoadError::NotFound(target)) if target == "runtime-nope"
    ));
}

#[test]
fn a_bare_name_beats_a_readme_key_and_two_readme_keys_are_ambiguous() {
    let t = checkout(&[
        ("docs/boxes/x/runtime-recon/readme.md", LEDGER),
        ("docs/boxes/runtime/recon/readme.md", STREAM),
        ("docs/boxes/a-b/c/readme.md", LEDGER),
        ("docs/boxes/a/b-c/readme.md", LEDGER),
    ]);
    // `runtime-recon` is a collection name in box x and the readme key of runtime/recon: the name wins.
    assert_eq!(
        resolve(t.path(), "runtime-recon").unwrap(),
        address("x/runtime-recon")
    );
    // `a-b-c` is the readme key of both a-b/c and a/b-c: refuse, name both.
    match resolve(t.path(), "a-b-c") {
        Err(CollectionLoadError::Ambiguous { key, addresses }) => {
            assert_eq!(key, "a-b-c");
            assert_eq!(addresses, [address("a/b-c"), address("a-b/c")]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_dir_is_read_without_a_trailing_separator() {
    let t = checkout(&[("docs/boxes/a/a/readme.md", LEDGER)]);
    for dir in ["docs/boxes/a/a/", r"docs\boxes\a\a", "./docs/boxes/a/a"] {
        let loaded = load_collection_dir(t.path(), dir).unwrap();
        assert_eq!(loaded.dir, "docs/boxes/a/a", "{dir}");
    }
}

#[test]
fn lists_live_and_archived_entries_and_the_template() {
    let t = checkout(&[
        ("docs/boxes/f/f/readme.md", &ledger_with_template()),
        ("docs/boxes/f/f/2026-10-01-a.md", &entry("open", "", "")),
        ("docs/boxes/f/f/2026-10-02-b.md", &entry("open", "", "")),
        (
            "docs/boxes/f/f/old.md",
            &entry("fixed", "closed: 2026-09-02\narchived: 2026-09-03\n", ""),
        ),
    ]);
    let loaded = load_collection(t.path(), "f").unwrap();
    let node = loaded.node();
    assert_eq!(node.entries.len(), 3);
    assert_eq!(node.entries.iter().filter(|e| e.archived).count(), 1);
    let archived = node.entries.iter().find(|e| e.archived).unwrap();
    assert_eq!(archived.rel_path, "docs/boxes/f/f/old.md");
    assert_eq!(loaded.template.as_deref(), Some("Write what happened."));
    assert!(
        loaded.tree.problems.is_empty(),
        "{:?}",
        loaded.tree.problems
    );
}

#[test]
fn a_readme_in_upper_case_is_found() {
    let t = checkout(&[
        ("docs/boxes/a/a/README.md", &ledger_with_template()),
        ("docs/boxes/a/a/2026-10-01-x.md", &entry("open", "", "")),
    ]);
    let loaded = load_collection(t.path(), "a").unwrap();
    assert_eq!(loaded.node().entries.len(), 1);
    assert_eq!(loaded.template.as_deref(), Some("Write what happened."));
}

#[test]
fn a_second_readme_is_a_tree_problem_and_not_a_failure() {
    let t = checkout(&[
        ("docs/boxes/a/a/README.md", &ledger_with_template()),
        ("docs/boxes/a/a/readme.md", LEDGER),
    ]);
    let loaded = load_collection(t.path(), "a").unwrap();
    assert_eq!(loaded.template.as_deref(), Some("Write what happened."));
    assert!(loaded.tree.problems.iter().any(|p| matches!(
        p,
        TreeProblem::DuplicateReadme(path) if path == "docs/boxes/a/a/readme.md"
    )));
}

#[test]
fn an_unknown_key_is_not_found() {
    let t = checkout(&[("docs/boxes/a/a/readme.md", LEDGER)]);
    assert!(matches!(
        load_collection(t.path(), "nope"),
        Err(CollectionLoadError::NotFound(key)) if key == "nope"
    ));
    // A folder with no readme is no collection.
    let t = checkout(&[("docs/boxes/a/a/2026-10-01-x.md", "x")]);
    assert!(matches!(
        load_collection(t.path(), "a"),
        Err(CollectionLoadError::NotFound(_))
    ));
}

// The dir-level loaders are the ones `get_table`, `lifecycle_update`, `lifecycle_anchors` and the
// decisions read call: they refuse on the old layout too.
// mutation: put the check in `load_collection_in` only.
#[test]
fn an_old_layout_refuses_the_dir_level_loaders_too() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("docs/trackers/ledgers/bugs");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("readme.md"), "x\n").unwrap();
    let new = dir.path().join("docs/boxes/runtime/bugs");
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(new.join("readme.md"), "x\n").unwrap();
    let dir_path = "docs/boxes/runtime/bugs";
    assert!(matches!(
        load_collection_dir(dir.path(), dir_path),
        Err(CollectionLoadError::OldLayout)
    ));
    assert!(matches!(
        load_collection_dir_lenient(dir.path(), dir_path),
        Err(CollectionLoadError::OldLayout)
    ));
}

// mutation: drop the old-layout check at the start of the load, and the new layout is read beside it.
#[test]
fn an_old_layout_refuses_the_load_before_any_collection_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("docs/trackers/ledgers/bugs");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("readme.md"), "x\n").unwrap();
    for target in ["bugs", "runtime/bugs"] {
        assert!(
            matches!(
                load_collection(dir.path(), target),
                Err(CollectionLoadError::OldLayout)
            ),
            "{target}"
        );
        assert!(matches!(
            load_collection_lenient(dir.path(), target),
            Err(CollectionLoadError::OldLayout)
        ));
    }
}

#[test]
fn a_bad_key_is_refused_before_any_read() {
    // The root does not exist: a read would not give `BadKey`.
    let nowhere = Path::new("/nonexistent-collection-root");
    for key in ["../x", "", "Bad", "a/B/c", "A/b", "a_b", "..", "a//b"] {
        assert!(
            matches!(load_collection(nowhere, key), Err(CollectionLoadError::BadKey(k)) if k == key),
            "{key:?}"
        );
    }
}

#[test]
fn a_broken_schema_is_broken_with_a_readable_problem() {
    let t = checkout(&[("docs/boxes/s/s/readme.md", STREAM_NO_EXIT)]);
    match load_collection(t.path(), "s") {
        Err(CollectionLoadError::Broken(problems)) => {
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(
                problems[0].contains("docs/boxes/s/s/readme.md"),
                "{problems:?}"
            );
            assert!(problems[0].contains("exit_when"), "{problems:?}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_readme_whose_frontmatter_does_not_parse_is_broken() {
    let t = checkout(&[("docs/boxes/a/a/readme.md", "---\ntitle: [unclosed\n---\n")]);
    assert!(matches!(
        load_collection(t.path(), "a"),
        Err(CollectionLoadError::Broken(p)) if p.len() == 1 && p[0].contains("readme.md")
    ));
}

#[test]
fn an_entry_problem_does_not_break_the_collection() {
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        (
            "docs/boxes/a/a/2026-10-01-x.md",
            "---\nentry_kind: [unclosed\n---\n",
        ),
    ]);
    let loaded = load_collection(t.path(), "a").unwrap();
    assert!(loaded.node().entries.is_empty());
    assert_eq!(loaded.node().unparsed.len(), 1);
    assert_eq!(loaded.tree.problems.len(), 1);
}

#[cfg(unix)]
#[test]
fn a_sibling_collection_with_an_unreadable_file_does_not_affect_the_result() {
    use std::os::unix::fs::PermissionsExt;
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        ("docs/boxes/b/b/readme.md", LEDGER),
        ("docs/boxes/b/b/2026-10-01-x.md", &entry("open", "", "")),
    ]);
    let locked = t.path().join("docs/boxes/b/b/2026-10-01-x.md");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&locked).is_ok() {
        // As root the mode does not stop a read, so the file is not unreadable here.
        eprintln!("skipped: the test user can read a mode 000 file (running as root)");
        return;
    }
    let loaded = load_collection(t.path(), "a").unwrap();
    assert!(loaded.node().entries.is_empty());
    // The unreadable file is in the other folder: that collection reports it.
    assert!(matches!(
        load_collection(t.path(), "b"),
        Err(CollectionLoadError::Unreadable(p)) if p.contains("docs/boxes/b/b/2026-10-01-x.md")
    ));
}

/// A box of two good entries and a third entry file whose body holds the bytes `\xff\xfe`: not
/// UTF-8, so the read door refuses it.
const BAD_ENTRY: &str = "docs/boxes/a/a/2026-10-03-bad.md";

fn box_with_a_non_utf8_entry() -> tempfile::TempDir {
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        ("docs/boxes/a/a/2026-10-01-one.md", &entry("open", "", "")),
        ("docs/boxes/a/a/2026-10-02-two.md", &entry("open", "", "")),
    ]);
    let mut bytes = entry("open", "", "").into_bytes();
    bytes.extend_from_slice(&[0xff, 0xfe]);
    fs::write(t.path().join(BAD_ENTRY), bytes).unwrap();
    t
}

#[test]
fn load_collection_still_refuses_a_collection_with_an_unreadable_entry_file() {
    let t = box_with_a_non_utf8_entry();
    match load_collection(t.path(), "a") {
        Err(CollectionLoadError::Unreadable(text)) => {
            assert!(text.starts_with(&format!("{BAD_ENTRY}: ")), "{text}");
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        load_collection_dir(t.path(), "docs/boxes/a/a"),
        Err(CollectionLoadError::Unreadable(_))
    ));
    // The strict loader reports nothing as unread: it refuses instead.
    let t = checkout(&[("docs/boxes/a/a/readme.md", LEDGER)]);
    assert!(load_collection(t.path(), "a").unwrap().unread.is_empty());
}

#[test]
fn load_collection_lenient_reads_the_rest_of_a_collection_with_an_unreadable_entry_file() {
    let t = box_with_a_non_utf8_entry();
    let strict_reason = match load_collection(t.path(), "a") {
        Err(CollectionLoadError::Unreadable(text)) => text
            .strip_prefix(&format!("{BAD_ENTRY}: "))
            .expect("the refusal names the file first")
            .to_string(),
        other => panic!("{other:?}"),
    };
    let loaded = load_collection_lenient(t.path(), "a").unwrap();
    let mut got: Vec<&str> = loaded
        .node()
        .entries
        .iter()
        .map(|e| e.rel_path.as_str())
        .collect();
    got.sort();
    assert_eq!(
        got,
        [
            "docs/boxes/a/a/2026-10-01-one.md",
            "docs/boxes/a/a/2026-10-02-two.md"
        ]
    );
    assert_eq!(loaded.node().unparsed, [BAD_ENTRY]);
    assert_eq!(
        loaded.unread,
        [Unread {
            rel_path: BAD_ENTRY.to_string(),
            reason: strict_reason.clone(),
        }]
    );
    // The reason is the one the refusal carries: no checkout root in it, no `; `.
    assert!(!strict_reason.is_empty());
    assert!(
        !loaded.unread[0]
            .reason
            .contains(&t.path().display().to_string()),
        "{:?}",
        loaded.unread
    );
    assert!(!loaded.unread[0].reason.contains("; "));
    // The folder-level loader has the same lenient twin.
    let by_dir = load_collection_dir_lenient(t.path(), "docs/boxes/a/a").unwrap();
    assert_eq!(by_dir.unread, loaded.unread);
}

#[test]
fn load_collection_lenient_still_refuses_an_unreadable_readme() {
    for readme in ["docs/boxes/a/a/readme.md", "docs/boxes/a/a/README.md"] {
        let t = checkout(&[("docs/boxes/a/a/2026-10-01-one.md", &entry("open", "", ""))]);
        let mut bytes = LEDGER.as_bytes().to_vec();
        bytes.extend_from_slice(&[0xff, 0xfe]);
        fs::write(t.path().join(readme), bytes).unwrap();
        match load_collection_lenient(t.path(), "a") {
            Err(CollectionLoadError::Unreadable(text)) => {
                assert!(text.starts_with(&format!("{readme}: ")), "{text}");
            }
            other => panic!("{readme}: {other:?}"),
        }
        assert!(matches!(
            load_collection_dir_lenient(t.path(), "docs/boxes/a/a"),
            Err(CollectionLoadError::Unreadable(_))
        ));
    }
}

#[test]
fn load_collection_lenient_still_refuses_an_unreadable_second_readme() {
    // Inside a collection folder `place` knows two roles of a Markdown file: the readme (any
    // case, directly in the folder, the duplicate included) and the entry file. A second readme
    // that cannot be read is a readme, not an entry file: the lenient loader does not tolerate it.
    let t = checkout(&[
        ("docs/boxes/a/a/README.md", LEDGER),
        ("docs/boxes/a/a/2026-10-01-one.md", &entry("open", "", "")),
    ]);
    let rel = "docs/boxes/a/a/readme.md";
    assert!(matches!(
        crate::librarian::lifecycle::layout::place(rel),
        Some(Ok(p)) if p.role == Role::CollectionReadme
    ));
    fs::write(t.path().join(rel), [0xff, 0xfe]).unwrap();
    match load_collection_lenient(t.path(), "a") {
        Err(CollectionLoadError::Unreadable(text)) => {
            assert!(text.starts_with(&format!("{rel}: ")), "{text}");
        }
        other => panic!("{other:?}"),
    }
    // A file with a stem that is no key is still an entry file by `place`: the tree judges its
    // name, so the lenient loader tolerates its unreadable text like any entry file.
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        ("docs/boxes/a/a/2026-10-01-one.md", &entry("open", "", "")),
    ]);
    let odd = "docs/boxes/a/a/Bad_Name.md";
    assert!(matches!(
        crate::librarian::lifecycle::layout::place(odd),
        Some(Ok(p)) if p.role == Role::Entry
    ));
    fs::write(t.path().join(odd), [0xff, 0xfe]).unwrap();
    let loaded = load_collection_lenient(t.path(), "a").unwrap();
    assert_eq!(loaded.unread.len(), 1);
    assert_eq!(loaded.unread[0].rel_path, odd);
}

#[test]
fn load_collection_lenient_has_no_unread_files_when_all_read() {
    let t = checkout(&[
        ("docs/boxes/f/f/readme.md", &ledger_with_template()),
        ("docs/boxes/f/f/2026-10-01-a.md", &entry("open", "", "")),
    ]);
    let lenient = load_collection_lenient(t.path(), "f").unwrap();
    assert!(lenient.unread.is_empty(), "{:?}", lenient.unread);
    // Lenient and strict agree on a box that reads whole.
    assert_eq!(lenient, load_collection(t.path(), "f").unwrap());
}

#[test]
fn load_collection_lenient_refuses_what_the_strict_loader_refuses_besides_unreadable_files() {
    let t = checkout(&[("docs/boxes/a/a/readme.md", LEDGER)]);
    assert!(matches!(
        load_collection_lenient(t.path(), "nope"),
        Err(CollectionLoadError::NotFound(_))
    ));
    assert!(matches!(
        load_collection_lenient(t.path(), "../x"),
        Err(CollectionLoadError::BadKey(_))
    ));
    assert!(matches!(
        load_collection_dir_lenient(t.path(), "docs/trackers/ledgers"),
        Err(CollectionLoadError::NotACollectionDir(_))
    ));
    let t = checkout(&[("docs/boxes/s/s/readme.md", STREAM_NO_EXIT)]);
    assert!(matches!(
        load_collection_lenient(t.path(), "s"),
        Err(CollectionLoadError::Broken(_))
    ));
}

#[test]
fn an_unread_entry_file_is_an_unparsed_file_of_the_tree() {
    let t = box_with_a_non_utf8_entry();
    let loaded = load_collection_lenient(t.path(), "a").unwrap();
    // Listed once in `unparsed`, so no check judges the collection without it.
    assert_eq!(
        loaded
            .node()
            .unparsed
            .iter()
            .filter(|p| *p == BAD_ENTRY)
            .count(),
        1
    );
    assert_eq!(loaded.unread.len(), 1);
    // The missing fields of its empty text are no finding: the tree holds no problem for the
    // file, which `unread` names with the real reason.
    assert!(
        !loaded
            .tree
            .problems
            .iter()
            .any(|p| p.to_string().contains(BAD_ENTRY)),
        "{:?}",
        loaded.tree.problems
    );
    assert!(
        loaded.tree.problems.is_empty(),
        "{:?}",
        loaded.tree.problems
    );
}

#[test]
fn a_really_invalid_entry_file_keeps_its_problem_beside_an_unread_one() {
    let t = box_with_a_non_utf8_entry();
    let invalid = "docs/boxes/a/a/2026-10-04-invalid.md";
    fs::write(t.path().join(invalid), "---\nentry_kind: [unclosed\n---\n").unwrap();
    let no_fields = "docs/boxes/a/a/2026-10-05-no-fields.md";
    fs::write(t.path().join(no_fields), "---\ntitle: only a title\n---\n").unwrap();
    let loaded = load_collection_lenient(t.path(), "a").unwrap();
    assert_eq!(loaded.unread.len(), 1);
    assert_eq!(loaded.unread[0].rel_path, BAD_ENTRY);
    let problems: Vec<String> = loaded.tree.problems.iter().map(|p| p.to_string()).collect();
    assert!(problems.iter().any(|p| p.contains(invalid)), "{problems:?}");
    assert!(
        loaded.tree.problems.iter().any(|p| matches!(
            p,
            TreeProblem::Entry { rel_path, .. } if rel_path == no_fields
        )),
        "{problems:?}"
    );
    assert!(
        !problems.iter().any(|p| p.contains(BAD_ENTRY)),
        "{problems:?}"
    );
    // The strict loader files the same problems for a box that reads whole.
    fs::remove_file(t.path().join(BAD_ENTRY)).unwrap();
    let strict = load_collection(t.path(), "a").unwrap();
    let lenient = load_collection_lenient(t.path(), "a").unwrap();
    assert_eq!(strict, lenient);
    assert!(
        strict.tree.problems.len() >= 2,
        "{:?}",
        strict.tree.problems
    );
}

#[test]
fn load_collection_lenient_still_refuses_an_unreadable_nested_readme() {
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        ("docs/boxes/a/a/2026-10-01-one.md", &entry("open", "", "")),
    ]);
    let nested = "docs/boxes/a/a/sub/readme.md";
    fs::create_dir_all(t.path().join(nested).parent().unwrap()).unwrap();
    fs::write(t.path().join(nested), [0xff, 0xfe]).unwrap();
    match load_collection_lenient(t.path(), "a") {
        Err(CollectionLoadError::Unreadable(text)) => {
            assert!(text.starts_with(&format!("{nested}: ")), "{text}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_unreadable_file_below_a_collection_folder_refuses_the_lenient_load() {
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        ("docs/boxes/a/a/2026-10-01-one.md", &entry("open", "", "")),
    ]);
    // A file in a folder below the collection is in no collection, so it is no entry file that
    // the lenient loader may leave unread.
    let below = "docs/boxes/a/a/sub/2026-10-01-x.md";
    fs::create_dir_all(t.path().join(below).parent().unwrap()).unwrap();
    fs::write(t.path().join(below), [0xff, 0xfe]).unwrap();
    match load_collection_lenient(t.path(), "a") {
        Err(CollectionLoadError::Unreadable(text)) => {
            assert!(text.starts_with(&format!("{below}: ")), "{text}");
        }
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn a_readme_that_links_out_of_the_root_is_unreadable() {
    let outside = checkout(&[("secret.md", LEDGER)]);
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("docs/boxes/x/x");
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(outside.path().join("secret.md"), dir.join("readme.md")).unwrap();
    match load_collection(t.path(), "x") {
        Err(CollectionLoadError::Unreadable(text)) => {
            assert!(text.contains("docs/boxes/x/x/readme.md"), "{text}");
            assert!(
                !text.contains(&outside.path().display().to_string()),
                "{text}"
            );
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_dir_that_is_not_a_collection_is_refused() {
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        ("docs/boxes/a/a/sub/readme.md", LEDGER),
        ("docs/boxes/entries-only/entries-only/2026-10-01-x.md", "x"),
        ("docs/other/readme.md", LEDGER),
    ]);
    for dir in [
        "docs/trackers/ledgers",
        "docs/trackers",
        "docs/boxes/a/a/archive",
        "docs/boxes/entries-only/entries-only",
        "docs/boxes/missing/missing",
        "docs/boxes/b/Bad_Name",
        "docs/boxes/a",
        "docs/boxes/a/a/..",
        "docs/other",
        "",
    ] {
        assert!(
            matches!(
                load_collection_dir(t.path(), dir),
                Err(CollectionLoadError::NotACollectionDir(d)) if d == dir
            ),
            "{dir:?}"
        );
    }
}

#[test]
fn every_load_error_text_names_its_remedy() {
    // Real inner texts: a schema error and a key error each carry a `; remedy` of their own.
    let inner: Vec<String> = [
        TreeProblem::Schema {
            rel_path: "docs/boxes/x/x/readme.md".into(),
            errors: vec![SchemaError::FieldNameReserved { name: "key".into() }],
        },
        TreeProblem::Placement(PlacementError::BadKey {
            rel_path: "docs/boxes/x/x/Bad_Name.md".into(),
            error: Key::parse("Bad_Name").unwrap_err(),
        }),
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    let all = [
        CollectionLoadError::BadKey("../x".into()),
        CollectionLoadError::NotFound("x".into()),
        CollectionLoadError::Ambiguous {
            key: "x".into(),
            addresses: vec![address("a/x"), address("b/x")],
        },
        CollectionLoadError::NotACollectionDir("docs".into()),
        CollectionLoadError::Unreadable("docs/boxes/x/x/readme.md: denied".into()),
        CollectionLoadError::Broken(inner),
        CollectionLoadError::OldLayout,
    ];
    // No wildcard: a new variant fails to compile here until a case is added above.
    let _exhaustive = |e: &CollectionLoadError| match e {
        CollectionLoadError::BadKey(_)
        | CollectionLoadError::NotFound(_)
        | CollectionLoadError::Ambiguous { .. }
        | CollectionLoadError::NotACollectionDir(_)
        | CollectionLoadError::Unreadable(_)
        | CollectionLoadError::Broken(_)
        | CollectionLoadError::OldLayout => (),
    };
    const OPENERS: [&str; 8] = [
        "pass", "use", "remove", "declare", "fix", "give", "name", "run",
    ];
    for e in all {
        let text = e.to_string();
        let parts: Vec<&str> = text.split("; ").collect();
        assert_eq!(parts.len(), 2, "{text}");
        assert!(parts.iter().all(|p| !p.trim().is_empty()), "{text}");
        assert!(
            OPENERS.iter().any(|o| parts[1].starts_with(o)),
            "the remedy of {text:?} must start with one of {OPENERS:?}"
        );
    }
}

#[test]
fn a_readme_with_a_reserved_field_name_is_broken_with_one_separator() {
    let readme = "---\ntitle: T\nlifetime: ledger\nentry_kinds: [k]\nstatuses: {open: open, done: terminal}\ninitial_status: open\nfields:\n  status: {type: scalar}\n---\n";
    let t = checkout(&[("docs/boxes/x/x/readme.md", readme)]);
    let err = load_collection(t.path(), "x").unwrap_err();
    let text = err.to_string();
    assert!(
        matches!(&err, CollectionLoadError::Broken(p) if p.len() == 1 && p[0].contains("reserved")),
        "{text}"
    );
    assert_eq!(text.split("; ").count(), 2, "{text}");
    assert!(text.contains("give the field another name"), "{text}");
    assert!(text.ends_with("; fix each problem named"), "{text}");
}

#[test]
fn a_broken_collection_joins_its_problems_with_a_bar() {
    let text = CollectionLoadError::Broken(vec!["a: one".into(), "b: two".into()]).to_string();
    assert!(text.contains("a: one | b: two"), "{text}");
}

// ---- collection_readme ----

/// A schema `extra` map from a JSON object literal.
fn extra_of(v: serde_json::Value) -> BTreeMap<String, Value> {
    v.as_object().unwrap().clone().into_iter().collect()
}

fn ledger_extra() -> BTreeMap<String, Value> {
    extra_of(serde_json::json!({
        "lifetime": "ledger",
        "entry_kinds": ["friction"],
        "statuses": {"open": "open", "parked": "deferred", "fixed": "terminal"},
        "initial_status": "open",
        "key_style": "dated",
        "fields": {
            "severity": {"type": "enum", "values": ["low", "med", "high"]},
            "covers": {"type": "list"}
        },
        "owner": "the team",
        "writer": "the agent",
        "review_every": "30d"
    }))
}

fn stream_extra() -> BTreeMap<String, Value> {
    extra_of(serde_json::json!({
        "lifetime": "stream",
        "entry_kinds": ["step"],
        "statuses": {"open": "open", "done": "terminal"},
        "initial_status": "open",
        "exit_when": "it ships"
    }))
}

#[test]
fn a_full_ledger_readme_renders_and_parses() {
    let body = "# Frictions\n\n## Entry template\nWrite what happened.\n";
    let text = collection_readme("Frictions", &ledger_extra(), body).unwrap();
    assert!(text.starts_with("---\n"), "{text}");
    assert!(text.ends_with("Write what happened.\n"), "{text}");
    let (fm, rest) = frontmatter::parse(&text).unwrap();
    let fm = fm.unwrap();
    assert!(rest.contains("# Frictions"));
    let schema = parse_schema(&fm).unwrap();
    assert_eq!(schema.title, "Frictions");
    assert_eq!(schema.entry_kinds, vec!["friction".to_string()]);
    assert_eq!(schema.statuses.len(), 3);
    assert_eq!(schema.initial_status, "open");
    assert_eq!(schema.key_style, KeyStyle::Dated);
    assert_eq!(schema.fields.len(), 2);
    assert_eq!(schema.owner.as_deref(), Some("the team"));
    assert_eq!(schema.writer.as_deref(), Some("the agent"));
    assert_eq!(schema.review_every_days, Some(30));
    assert_eq!(schema.exit_when, None);
    // A stream renders with its `exit_when`.
    let text = collection_readme("Steps", &stream_extra(), "").unwrap();
    let (fm, _) = frontmatter::parse(&text).unwrap();
    let schema = parse_schema(&fm.unwrap()).unwrap();
    assert_eq!(schema.exit_when.as_deref(), Some("it ships"));
}

#[test]
fn a_collection_readme_with_the_hot_view_keys_renders_and_parses() {
    let mut extra = ledger_extra();
    extra.insert("hot_cap".into(), serde_json::json!(5));
    extra.insert("stale_after".into(), serde_json::json!("45d"));
    let text = collection_readme("Frictions", &extra, "").unwrap();
    let (fm, _) = frontmatter::parse(&text).unwrap();
    let schema = parse_schema(&fm.unwrap()).unwrap();
    assert_eq!(schema.hot_cap, Some(5));
    assert_eq!(schema.stale_after_days, Some(45));
}

#[test]
fn a_collection_readme_can_carry_commit() {
    let mut extra = ledger_extra();
    extra.insert("commit".into(), serde_json::json!("new-entries"));
    let text = collection_readme("Frictions", &extra, "").unwrap();
    let (fm, _) = frontmatter::parse(&text).unwrap();
    let schema = parse_schema(&fm.unwrap()).unwrap();
    assert_eq!(
        schema.commit,
        crate::librarian::lifecycle::schema::CommitMode::NewEntries,
        "{text}"
    );
}

#[test]
fn a_stream_without_exit_when_is_refused() {
    let mut extra = stream_extra();
    extra.remove("exit_when");
    let errs = collection_readme("Steps", &extra, "").unwrap_err();
    assert!(errs.contains(&SchemaError::ExitRequired), "{errs:?}");
}

#[test]
fn a_ledger_with_exit_when_is_refused() {
    let mut extra = ledger_extra();
    extra.insert("exit_when".into(), Value::from("never"));
    let errs = collection_readme("Frictions", &extra, "").unwrap_err();
    assert!(errs.contains(&SchemaError::ExitRefused), "{errs:?}");
}

#[test]
fn an_unknown_status_class_is_refused() {
    let mut extra = ledger_extra();
    extra.insert(
        "statuses".into(),
        serde_json::json!({"open": "open", "napping": "sleepy", "fixed": "terminal"}),
    );
    let errs = collection_readme("Frictions", &extra, "").unwrap_err();
    assert_eq!(
        errs,
        vec![SchemaError::UnknownClass {
            word: "napping".into(),
            class: "sleepy".into()
        }]
    );
}

#[test]
fn the_readme_carries_kind_collection_and_no_id() {
    let text = collection_readme("Frictions", &ledger_extra(), "x").unwrap();
    let (fm, _) = frontmatter::parse(&text).unwrap();
    let fm = fm.unwrap();
    assert_eq!(fm.kind.as_deref(), Some("collection"));
    assert_eq!(fm.title.as_deref(), Some("Frictions"));
    assert_eq!(fm.id, None);
    assert!(!text.contains("\nid:"), "{text}");
}

#[test]
fn an_empty_title_is_missing_title() {
    for title in ["", "   "] {
        let errs = collection_readme(title, &ledger_extra(), "").unwrap_err();
        assert_eq!(errs, vec![SchemaError::MissingTitle], "{title:?}");
    }
}

#[test]
fn an_unknown_key_in_extra_is_refused_naming_the_key() {
    // `id` and `kind` are reserved: `frontmatter::write` would drop them without a word, so
    // they are refused here like any other key the schema does not read.
    for key in ["colour", "id", "kind"] {
        let mut extra = ledger_extra();
        extra.insert(key.into(), Value::from("red"));
        let errs = collection_readme("Frictions", &extra, "").unwrap_err();
        assert_eq!(errs.len(), 1, "{key}: {errs:?}");
        match &errs[0] {
            SchemaError::Malformed { detail, .. } => {
                assert!(detail.contains(&format!("{key:?}")), "{key}: {detail}");
                assert!(detail.contains("; "), "problem; remedy: {detail}");
                assert!(detail.contains("entry_kinds"), "names the keys: {detail}");
            }
            other => panic!("{key}: {other:?}"),
        }
    }
}

#[test]
fn the_rendered_readme_loads_through_load_collection_dir() {
    let body = "# Frictions\n\n## Entry template\nWrite what happened.\n\n## After\nx\n";
    let text = collection_readme("Frictions", &ledger_extra(), body).unwrap();
    let t = checkout(&[("docs/boxes/quality/frictions/readme.md", &text)]);
    let loaded = load_collection_dir(t.path(), "docs/boxes/quality/frictions").unwrap();
    assert_eq!(loaded.address, address("quality/frictions"));
    assert_eq!(loaded.schema().lifetime, Lifetime::Ledger);
    assert_eq!(loaded.schema().title, "Frictions");
    assert_eq!(loaded.schema().review_every_days, Some(30));
    assert_eq!(loaded.template.as_deref(), Some("Write what happened."));
    assert!(
        loaded.tree.problems.is_empty(),
        "{:?}",
        loaded.tree.problems
    );
}

#[test]
fn a_collection_readme_keeps_entry_cap_and_anchored_kinds() {
    // `collection_readme` takes only the keys of `SCHEMA_KEYS` and `parse_schema` reads only the keys
    // it knows, so a key that one of them did not know would be dropped without a word.
    let mut extra = extra_of(serde_json::json!({
        "lifetime": "ledger",
        "entry_kinds": ["law", "gotcha"],
        "statuses": {"new": "open", "in-force": "deferred", "gone": "terminal"},
        "initial_status": "new"
    }));
    extra.insert("entry_cap".into(), serde_json::json!(8192));
    extra.insert("anchored_kinds".into(), serde_json::json!(["law"]));
    extra.insert("shared_anchor_kinds".into(), serde_json::json!(["gotcha"]));
    extra.insert("judged_kinds".into(), serde_json::json!(["law"]));
    let text = collection_readme("Laws", &extra, "").unwrap();
    assert!(text.contains("entry_cap: 8192"), "{text}");
    let (fm, _) = frontmatter::parse(&text).unwrap();
    let schema = parse_schema(&fm.unwrap()).unwrap();
    assert_eq!(schema.entry_cap, Some(8192), "{text}");
    assert_eq!(schema.anchored_kinds, ["law"], "{text}");
    assert_eq!(schema.shared_anchor_kinds, ["gotcha"], "{text}");
    assert_eq!(schema.judged_kinds, ["law"], "{text}");
}

#[test]
fn a_collection_readme_keeps_the_files_contract() {
    let mut extra = extra_of(serde_json::json!({
        "lifetime": "ledger",
        "entry_kinds": ["case"],
        "statuses": {"new": "open", "labelled": "deferred", "gone": "terminal"},
        "initial_status": "new"
    }));
    extra.insert(
        "files".into(),
        serde_json::json!({"case": {"statuses": ["labelled"], "required": ["expected.json"]}}),
    );
    let text = collection_readme("Cases", &extra, "").unwrap();
    assert!(text.contains("files:"), "{text}");
    let (fm, _) = frontmatter::parse(&text).unwrap();
    let schema = parse_schema(&fm.unwrap()).unwrap();
    assert_eq!(schema.files["case"].required, ["expected.json"], "{text}");
}

/// A load that fails because the collection is not there is `missing`: no folder answers, or the
/// target is no key. Every other failure is a collection that exists and cannot be read.
// mutation: make `is_missing` true for `Unreadable`.
#[test]
fn only_a_collection_that_is_not_there_is_missing() {
    assert!(CollectionLoadError::NotFound("a/b".into()).is_missing());
    assert!(CollectionLoadError::BadKey("A".into()).is_missing());
    assert!(!CollectionLoadError::Unreadable("a/b/readme.md: denied".into()).is_missing());
    assert!(!CollectionLoadError::NotACollectionDir("docs".into()).is_missing());
    assert!(!CollectionLoadError::Ambiguous {
        key: "bugs".into(),
        addresses: Vec::new(),
    }
    .is_missing());
}

fn nested_checkout() -> tempfile::TempDir {
    checkout(&[
        ("docs/boxes/harness/evals/cm/readme.md", LEDGER),
        ("docs/boxes/harness/evals/cl/readme.md", LEDGER),
        ("docs/boxes/other/cm2/readme.md", LEDGER),
    ])
}

// mutation: compare the typed target with the whole address only, or with the leaf only.
#[test]
fn resolve_reads_a_nested_address_a_suffix_and_a_leaf() {
    let t = nested_checkout();
    for target in ["harness/evals/cm", "evals/cm", "cm"] {
        assert_eq!(
            resolve(t.path(), target).unwrap(),
            address("harness/evals/cm"),
            "{target}"
        );
    }
    // The readme key still opens it.
    assert_eq!(
        resolve(t.path(), "harness-evals-cm").unwrap(),
        address("harness/evals/cm")
    );
    // A suffix compares whole segments, and a group is no collection.
    for target in ["vals/cm", "harness/evals", "evals/cl/cm", "harness/cm"] {
        assert!(
            matches!(
                resolve(t.path(), target),
                Err(CollectionLoadError::NotFound(_))
            ),
            "{target}"
        );
    }
}

// mutation: stop at the first match of a suffix, or list only one candidate.
#[test]
fn a_leaf_in_two_groups_is_ambiguous() {
    let t = nested_checkout();
    fs::create_dir_all(t.path().join("docs/boxes/harness/other/cm")).unwrap();
    fs::write(
        t.path().join("docs/boxes/harness/other/cm/readme.md"),
        LEDGER,
    )
    .unwrap();
    match resolve(t.path(), "cm") {
        Err(CollectionLoadError::Ambiguous { addresses, .. }) => {
            assert_eq!(
                addresses,
                [address("harness/evals/cm"), address("harness/other/cm")]
            );
        }
        other => panic!("{other:?}"),
    }
    // A longer suffix tells them apart.
    assert_eq!(
        resolve(t.path(), "other/cm").unwrap(),
        address("harness/other/cm")
    );
}

// mutation: let a suffix match beat an address that holds a readme, or skip the default box.
#[test]
fn an_address_that_holds_a_readme_resolves_to_itself_before_a_suffix_does() {
    let t = checkout(&[
        ("docs/boxes/evals/cm/readme.md", LEDGER),
        ("docs/boxes/harness/evals/cm/readme.md", LEDGER),
        ("docs/boxes/runtime/x/y/readme.md", LEDGER),
        ("docs/boxes/other/x/y/readme.md", LEDGER),
    ]);
    assert_eq!(resolve(t.path(), "evals/cm").unwrap(), address("evals/cm"));
    // Two suffix matches: the one in the default box wins.
    assert_eq!(resolve(t.path(), "x/y").unwrap(), address("runtime/x/y"));
    assert_eq!(
        resolve(t.path(), "other/x/y").unwrap(),
        address("other/x/y")
    );
}

/// The write verbs take a box with an `unread` file for one that no write goes into, and the strict
/// load they use skips a dangling link: so it must not be in `unread`.
#[cfg(unix)]
#[test]
fn an_entry_that_is_a_symlink_to_nothing_is_named_apart_from_the_unread_files() {
    let t = checkout(&[
        ("docs/boxes/a/a/readme.md", LEDGER),
        ("docs/boxes/a/a/2026-10-01-one.md", &entry("open", "", "")),
    ]);
    let link = |name: &str| {
        let path = t.path().join("docs/boxes/a/a").join(name);
        std::os::unix::fs::symlink("nowhere", path).unwrap();
    };
    link("2026-10-03-bad.md");
    // The lock an editor keeps beside a file it has open.
    link(".#2026-10-01-one.md");
    for load in [load_collection, load_collection_lenient] {
        let loaded = load(t.path(), "a").unwrap();
        assert_eq!(loaded.node().entries.len(), 1);
        assert!(loaded.unread.is_empty(), "{:?}", loaded.unread);
        assert!(loaded.node().unparsed.is_empty() && loaded.tree.problems.is_empty());
        let named: Vec<&str> = loaded
            .not_read()
            .iter()
            .map(|u| u.rel_path.as_str())
            .collect();
        assert_eq!(named, [BAD_ENTRY]);
        assert!(loaded.dangling[0].reason.contains("symlink"));
    }
}
