//! The lifecycle tree: every box document under `docs/boxes/<box>/<collection>/` placed in its
//! collection, parsed against that collection's schema, with the problems found on the way. The
//! box readmes `docs/boxes/<box>/readme.md` are read too, for their problems only.
//!
//! Pure: `build` reads only the documents handed to it. `DocInput` carries a path and a text,
//! no date, so no later check can read a git commit date (anti-goal 2).

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use super::address::Address;
use super::box_folder::{box_readme_of, parse_box_readme};
use super::entry::{parse_date, parse_entry, EntryError, EntryMeta, KEY_ARCHIVED};
use super::layout::{place, reserved_text, Placement, PlacementError, Role, BOXES_DIR};
use super::relations::{relations_outside_events, Relation};
use super::schema::{parse_schema, CollectionSchema, SchemaError};
use crate::librarian::identity::key::{key_of, Key};
use crate::markdown::frontmatter::{self, Frontmatter};

/// One document handed to [`LifecycleTree::build`]: its repo-relative path and its text.
/// The identity index's input type, shared so both models read one document set.
pub use crate::librarian::identity::index::DocInput;

/// One tracker entry that parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct EntryNode {
    pub rel_path: String,
    pub key: Key,
    /// The entry's frontmatter has an `archived:` key.
    pub archived: bool,
    pub meta: EntryMeta,
    pub relations: Vec<Relation>,
    /// The frontmatter `closed` date of this file ([`closed_of`]).
    pub closed: Option<NaiveDate>,
}

/// One collection whose readme gave a valid schema, with the entries found below it.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionNode {
    pub address: Address,
    /// Repo-relative folder of the collection: `docs/boxes/<box>/<collection>`.
    pub dir: String,
    /// The readme carries `ended:` (a stream that ended where it stands).
    pub ended: bool,
    pub schema: CollectionSchema,
    pub entries: Vec<EntryNode>,
    /// Repo-relative paths of the entry files placed in this collection (archived ones
    /// included) that did not become an `entries` node, in path order: frontmatter that fails
    /// `parse_entry`, a frontmatter block that does not parse, or a file name that is no key.
    /// A check that reasons about the whole stream must know they exist.
    pub unparsed: Vec<String>,
}

/// Something wrong with the tree that is not a lifecycle check on a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeProblem {
    /// A file below `docs/boxes/` has no valid place (or an entry file name is no key).
    Placement(PlacementError),
    /// A box folder with no readme, or a box readme that does not parse. `rel_path` is the
    /// readme's path, `docs/boxes/<box>/readme.md`, whether it exists or not.
    BoxReadme { rel_path: String, error: String },
    /// A box readme with no collection folder beside it.
    EmptyBox { box_key: Key },
    /// A second readme in one collection folder (a name `is_folder_index` reads as a readme,
    /// whatever its case). Only the first in path order is the collection's readme, parsed as
    /// its schema whether that succeeds or not; every later one is not read as a schema or an
    /// entry, so it gives no `Schema` or `Frontmatter` problem of its own. The payload is the
    /// skipped file's repo-relative path, never the kept readme's.
    DuplicateReadme(String),
    /// An entry with no collection readme above it.
    OrphanEntry(String),
    /// A collection readme whose schema fails; the collection and its entries are left out.
    /// `rel_path` is the readme's repo-relative path.
    Schema {
        rel_path: String,
        errors: Vec<SchemaError>,
    },
    /// An entry whose frontmatter does not parse as an entry; it is left out of `entries`
    /// and its path is listed in its collection's `unparsed`.
    Entry {
        rel_path: String,
        key: Key,
        errors: Vec<EntryError>,
    },
    /// A tracker file whose frontmatter block does not parse; it is left out.
    Frontmatter { rel_path: String, detail: String },
}

/// One line that starts with the repo-relative path of the file at fault, then what is wrong.
/// Several problems of one file join with ` | `. An inner text may carry a `; remedy` of its own
/// (`SchemaError::FieldNameReserved`, `KeyError`); each `; ` is written `, ` here, so the `; ` a
/// caller appends between a problem and its remedy is the only one in the text.
impl std::fmt::Display for TreeProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fn bar<E: std::fmt::Display>(errors: &[E]) -> String {
            errors
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join(" | ")
        }
        let text = match self {
            TreeProblem::Placement(PlacementError::NotMarkdown(path)) => {
                format!("{path}: is not a markdown file")
            }
            TreeProblem::Placement(PlacementError::OutsideCollection(path)) => format!(
                "{path}: sits in no collection; a file belongs in {BOXES_DIR}/<box>/<collection>/"
            ),
            TreeProblem::Placement(PlacementError::BadKey { rel_path, error }) => {
                format!("{rel_path}: its name is not a valid key ({error})")
            }
            TreeProblem::Placement(PlacementError::ReservedSegment { rel_path, segment }) => {
                format!("{rel_path}: {}", reserved_text(segment).replace("; ", ", "))
            }
            TreeProblem::BoxReadme { rel_path, error } => format!("{rel_path}: {error}"),
            TreeProblem::EmptyBox { box_key } => {
                format!("{BOXES_DIR}/{box_key}/readme.md: the box holds no collection folder")
            }
            TreeProblem::DuplicateReadme(path) => format!(
                "{path}: is another readme in its collection folder (only the first in path \
                 order is the readme)"
            ),
            TreeProblem::OrphanEntry(path) => {
                format!("{path}: no collection readme above this file")
            }
            TreeProblem::Schema { rel_path, errors } => {
                format!("{rel_path}: {}", bar(errors))
            }
            TreeProblem::Entry {
                rel_path, errors, ..
            } => format!("{rel_path}: {}", bar(errors)),
            TreeProblem::Frontmatter { rel_path, detail } => format!("{rel_path}: {detail}"),
        };
        f.write_str(&text.replace("; ", ", "))
    }
}

/// The placed, parsed tracker tree.
#[derive(Clone, Debug, PartialEq)]
pub struct LifecycleTree {
    pub collections: Vec<CollectionNode>,
    pub problems: Vec<TreeProblem>,
    /// The frontmatter `closed:` date of every input document that has one, keyed by the
    /// document's key. When two documents share a key, the later date is kept.
    pub closed_dates: BTreeMap<Key, NaiveDate>,
}

/// The `closed:` date of a document, when it declares a real ISO date.
pub(super) fn closed_of(fm: &Frontmatter) -> Option<NaiveDate> {
    fm.extra
        .get("closed")
        .and_then(|v| v.as_str())
        .and_then(parse_date)
}

impl LifecycleTree {
    /// Place and parse `docs`. The result does not depend on the order of `docs`: they are read
    /// in the raw byte order of `rel_path`, and in a folder with several readmes the first in
    /// that order is the readme (see `TreeProblem::DuplicateReadme`).
    pub fn build(docs: impl IntoIterator<Item = DocInput>) -> LifecycleTree {
        let mut docs: Vec<DocInput> = docs.into_iter().collect();
        docs.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

        let mut problems = Vec::new();
        let mut closed_dates: BTreeMap<Key, NaiveDate> = BTreeMap::new();
        let mut collections: BTreeMap<String, CollectionNode> = BTreeMap::new();
        // Collections whose readme failed: their entries are skipped, not orphaned.
        let mut failed: BTreeSet<String> = BTreeSet::new();
        // Collection folders whose readme has been met: the first in path order is the readme,
        // whether it parses or not, and a later one is a `DuplicateReadme`.
        let mut readme_seen: BTreeSet<String> = BTreeSet::new();
        // The boxes with a readme (parsed or not), and the boxes that hold a placed file.
        let mut box_readmes: BTreeSet<Key> = BTreeSet::new();
        let mut boxes_used: BTreeSet<Key> = BTreeSet::new();
        // An entry file is queued with its frontmatter, or with `None` when the frontmatter
        // block did not parse: the second pass still has to count it against its collection.
        let mut pending: Vec<(&DocInput, Placement, Option<Frontmatter>)> = Vec::new();

        for doc in &docs {
            let parsed = frontmatter::parse(&doc.text);
            if let Ok((Some(fm), _)) = &parsed {
                if let (Some(closed), Ok(key)) = (closed_of(fm), key_of(&doc.rel_path)) {
                    let slot = closed_dates.entry(key).or_insert(closed);
                    *slot = (*slot).max(closed);
                }
            }
            match box_readme_of(&doc.rel_path) {
                None => {}
                Some(Err(e)) => {
                    problems.push(TreeProblem::Placement(e));
                    continue;
                }
                Some(Ok(box_key)) => {
                    // A second readme of one box folder is one more problem of the same file.
                    if box_readmes.insert(box_key.clone()) {
                        if let Err(error) = parse_box_readme(box_key, &doc.text) {
                            problems.push(TreeProblem::BoxReadme {
                                rel_path: doc.rel_path.clone(),
                                error,
                            });
                        }
                    } else {
                        problems.push(TreeProblem::DuplicateReadme(doc.rel_path.clone()));
                    }
                    continue;
                }
            }
            let placement = match place(&doc.rel_path) {
                None => continue,
                Some(Err(e)) => {
                    problems.push(TreeProblem::Placement(e));
                    continue;
                }
                Some(Ok(p)) => p,
            };
            boxes_used.insert(placement.address.box_key.clone());
            if placement.role == Role::CollectionReadme
                && !readme_seen.insert(placement.collection_dir.clone())
            {
                // Not read as a schema or an entry: no schema or frontmatter problem, nothing but
                // the duplicate. Its frontmatter was parsed above, so a `closed:` value still
                // counts for `closed_dates`, as for every other file.
                problems.push(TreeProblem::DuplicateReadme(doc.rel_path.clone()));
                continue;
            }
            let fm = match parsed {
                Ok((fm, _)) => fm.unwrap_or_default(),
                Err(e) => {
                    problems.push(TreeProblem::Frontmatter {
                        rel_path: doc.rel_path.clone(),
                        detail: e.to_string(),
                    });
                    match placement.role {
                        Role::CollectionReadme => {
                            failed.insert(placement.collection_dir);
                        }
                        Role::Entry => pending.push((doc, placement, None)),
                    }
                    continue;
                }
            };
            match placement.role {
                Role::Entry => pending.push((doc, placement, Some(fm))),
                Role::CollectionReadme => match parse_schema(&fm) {
                    Ok(schema) => {
                        collections
                            .entry(placement.collection_dir.clone())
                            .or_insert(CollectionNode {
                                address: placement.address,
                                dir: placement.collection_dir,
                                ended: schema.ended.is_some(),
                                schema,
                                entries: Vec::new(),
                                unparsed: Vec::new(),
                            });
                    }
                    Err(errors) => {
                        problems.push(TreeProblem::Schema {
                            rel_path: doc.rel_path.clone(),
                            errors,
                        });
                        failed.insert(placement.collection_dir);
                    }
                },
            }
        }

        for box_key in boxes_used.difference(&box_readmes) {
            problems.push(TreeProblem::BoxReadme {
                rel_path: format!("{BOXES_DIR}/{box_key}/readme.md"),
                error: "the box folder has no readme; write one with kind: box and a title"
                    .to_string(),
            });
        }
        for box_key in box_readmes.difference(&boxes_used) {
            problems.push(TreeProblem::EmptyBox {
                box_key: box_key.clone(),
            });
        }

        for (doc, placement, fm) in pending {
            let Some(collection) = collections.get_mut(&placement.collection_dir) else {
                // A file with broken frontmatter already has its `Frontmatter` problem: no
                // orphan on top of it.
                if fm.is_some() && !failed.contains(&placement.collection_dir) {
                    problems.push(TreeProblem::OrphanEntry(doc.rel_path.clone()));
                }
                continue;
            };
            // Whatever keeps a file from becoming an `EntryNode` lists it in `unparsed`, so no
            // collection-level check judges the stream without it.
            let Some(fm) = fm else {
                collection.unparsed.push(doc.rel_path.clone());
                continue;
            };
            let key = match key_of(&doc.rel_path) {
                Ok(key) => key,
                Err(e) => {
                    collection.unparsed.push(doc.rel_path.clone());
                    problems.push(TreeProblem::Placement(PlacementError::BadKey {
                        rel_path: doc.rel_path.clone(),
                        error: e,
                    }));
                    continue;
                }
            };
            match parse_entry(&fm) {
                Ok(meta) => collection.entries.push(EntryNode {
                    rel_path: doc.rel_path.clone(),
                    key,
                    archived: fm.extra.contains_key(KEY_ARCHIVED),
                    meta,
                    relations: relations_outside_events(&doc.text),
                    closed: closed_of(&fm),
                }),
                Err(errors) => {
                    collection.unparsed.push(doc.rel_path.clone());
                    problems.push(TreeProblem::Entry {
                        rel_path: doc.rel_path.clone(),
                        key,
                        errors,
                    });
                }
            }
        }

        LifecycleTree {
            collections: collections.into_values().collect(),
            problems,
            closed_dates,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::schema::Lifetime;
    use crate::librarian::lifecycle::testkit::{
        d, doc, entry, k, with_box_readmes, BOX, LEDGER, STREAM, STREAM_NO_EXIT,
    };

    /// The tree of `docs` with a box readme for every box that holds a placed file: these tests
    /// are about collections, and a box with no readme is a problem of its own.
    fn build(docs: impl IntoIterator<Item = DocInput>) -> LifecycleTree {
        LifecycleTree::build(with_box_readmes(docs.into_iter().collect()))
    }

    const BUG: &str = "---\nkind: bug\nstatus: fixed\nclosed: 2026-10-06\n---\n";

    #[test]
    fn a_collection_gets_its_entries_archived_flags_relations_and_the_closed_dates() {
        let t = build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                &entry("open", "", "**Rests on:** [[2026-10-05-the-bug]]\n"),
            ),
            doc(
                "docs/boxes/l/l/2026-10-01-b.md",
                &entry("fixed", "closed: 2026-10-02\narchived: 2026-10-03\n", ""),
            ),
            doc("docs/boxes/l/l/2026-10-01-c.md", &entry("open", "", "")),
            doc("docs/issues/2026-10-05-the-bug.md", BUG),
        ]);
        assert!(t.problems.is_empty(), "{:?}", t.problems);
        assert_eq!(t.collections.len(), 1);
        let c = &t.collections[0];
        assert_eq!(
            (c.address.to_string(), c.schema.lifetime, c.ended),
            ("l/l".to_string(), Lifetime::Ledger, false)
        );
        assert_eq!(c.dir, "docs/boxes/l/l");
        let got: Vec<(&str, bool)> = c
            .entries
            .iter()
            .map(|e| (e.key.as_str(), e.archived))
            .collect();
        assert_eq!(
            got,
            [
                ("2026-10-01-a", false),
                ("2026-10-01-b", true),
                ("2026-10-01-c", false)
            ]
        );
        let a = &c.entries[0];
        assert_eq!(a.relations.len(), 1);
        assert_eq!(a.relations[0].label, "Rests on");
        // The closed dates of the archived entry and of the bug file, both keyed by `key_of`.
        assert_eq!(
            t.closed_dates.get(&k("2026-10-01-b")),
            Some(&d("2026-10-02"))
        );
        assert_eq!(
            t.closed_dates.get(&k("2026-10-05-the-bug")),
            Some(&d("2026-10-06"))
        );
        assert_eq!(t.closed_dates.len(), 2);
    }

    #[test]
    fn a_box_with_entry_files_has_no_tree_problem() {
        let t = LifecycleTree::build([
            doc("docs/boxes/l/readme.md", "---\nkind: box\ntitle: L\n---\n"),
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc("docs/boxes/l/l/2026-10-01-a.md", &entry("open", "", "")),
            doc("docs/boxes/l/l/files/2026-10-01-a/a.pdf", "x"),
            doc("docs/boxes/l/l/files/2026-10-01-a/readme.md", "# n\n"),
            doc("docs/boxes/l/l/.hidden/2026-10-01-a/b.pdf", "x"),
        ]);
        assert!(t.problems.is_empty(), "{:?}", t.problems);
        assert_eq!(t.collections.len(), 1);
        assert_eq!(t.collections[0].entries.len(), 1);
    }

    #[test]
    fn the_result_does_not_depend_on_input_order() {
        let docs = vec![
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc("docs/boxes/l/l/2026-10-01-a.md", &entry("open", "", "")),
            doc("docs/boxes/l/l/2026-10-02-b.md", &entry("open", "", "")),
            doc("docs/boxes/s/s/readme.md", STREAM),
            doc("docs/boxes/s/s/2026-10-01-c.md", &entry("open", "", "")),
            doc(
                "docs/boxes/s/s/2026-10-02-d.md",
                &entry("done", "closed: 2026-10-03\n", ""),
            ),
            // Two problems (two orphans) and one closed date, so no part of the comparison is empty.
            doc(
                "docs/boxes/lost-one/lost-one/2026-10-01-e.md",
                &entry("open", "", ""),
            ),
            doc(
                "docs/boxes/lost-two/lost-two/2026-10-01-f.md",
                &entry("open", "", ""),
            ),
            doc("docs/issues/2026-10-05-the-bug.md", BUG),
        ];
        let mut rev = docs.clone();
        rev.reverse();
        let forward = build(docs);
        let backward = build(rev);
        assert_eq!(forward.collections.len(), 2);
        assert_eq!(forward.problems.len(), 2);
        assert_eq!(forward.closed_dates.len(), 2);
        // `LifecycleTree` is `PartialEq`: a whole-tree comparison, not a rendering of it.
        assert_eq!(forward, backward);
    }

    #[test]
    fn an_entry_with_no_readme_above_it_is_an_orphan_and_misplaced_files_are_placement_problems() {
        let t = build([
            doc(
                "docs/boxes/no-readme/no-readme/2026-10-01-lost.md",
                &entry("open", "", ""),
            ),
            doc("docs/boxes/loose.md", LEDGER),
            doc("docs/boxes/loose/loose.md", &entry("open", "", "")),
            doc("docs/boxes/b/Bad_Name/readme.md", LEDGER),
        ]);
        assert!(t.collections.is_empty());
        assert!(t.problems.contains(&TreeProblem::OrphanEntry(
            "docs/boxes/no-readme/no-readme/2026-10-01-lost.md".into()
        )));
        let placement: Vec<&PlacementError> = t
            .problems
            .iter()
            .filter_map(|p| match p {
                TreeProblem::Placement(e) => Some(e),
                _ => None,
            })
            .collect();
        assert_eq!(placement.len(), 3, "{:?}", t.problems);
        assert!(placement.iter().any(
            |e| matches!(e, PlacementError::OutsideCollection(p) if p == "docs/boxes/loose.md")
        ));
        assert!(placement
            .iter()
            .any(|e| matches!(e, PlacementError::OutsideCollection(p) if p == "docs/boxes/loose/loose.md")));
        assert!(placement.iter().any(|e| matches!(
            e,
            PlacementError::BadKey { rel_path, .. }
                if rel_path == "docs/boxes/b/Bad_Name/readme.md"
        )));
    }

    #[test]
    fn a_folder_below_a_collection_is_a_collection_of_its_own() {
        let t = build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc("docs/boxes/l/l/2026-10-01-a.md", &entry("open", "", "")),
            doc("docs/boxes/l/l/reports/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/reports/2026-10-01-r.md",
                &entry("open", "", ""),
            ),
            doc(
                "docs/boxes/l/l/archive/2026-10-01-s.md",
                &entry("open", "", ""),
            ),
        ]);
        // A folder with a readme is a collection; one without is no collection, and its entry
        // is an orphan.
        assert_eq!(
            t.problems,
            [TreeProblem::OrphanEntry(
                "docs/boxes/l/l/archive/2026-10-01-s.md".into()
            )]
        );
        let mut dirs: Vec<&str> = t.collections.iter().map(|c| c.dir.as_str()).collect();
        dirs.sort_unstable();
        assert_eq!(dirs, ["docs/boxes/l/l", "docs/boxes/l/l/reports"]);
        // Each collection keeps only its own entry.
        for c in &t.collections {
            assert_eq!(c.entries.len(), 1, "{}", c.dir);
        }
        let outer = t
            .collections
            .iter()
            .find(|c| c.dir == "docs/boxes/l/l")
            .unwrap();
        assert_eq!(outer.entries[0].key.as_str(), "2026-10-01-a");
    }

    #[test]
    fn a_failing_schema_is_reported_once_and_its_entries_are_skipped_silently() {
        let t = build([
            doc("docs/boxes/s/s/readme.md", STREAM_NO_EXIT),
            doc("docs/boxes/s/s/2026-10-01-a.md", &entry("open", "", "")),
            doc("docs/boxes/s/s/2026-10-02-b.md", &entry("open", "", "")),
        ]);
        assert!(t.collections.is_empty());
        assert_eq!(
            t.problems,
            [TreeProblem::Schema {
                rel_path: "docs/boxes/s/s/readme.md".into(),
                errors: vec![SchemaError::ExitRequired]
            }]
        );
    }

    #[test]
    fn a_bad_entry_is_reported_and_left_out() {
        let t = build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                "---\nentry_kind: f\n---\n",
            ),
        ]);
        assert!(t.collections[0].entries.is_empty());
        assert!(matches!(
            t.problems.as_slice(),
            [TreeProblem::Entry { rel_path, key, errors }]
                if rel_path == "docs/boxes/l/l/2026-10-01-a.md"
                    && key.as_str() == "2026-10-01-a"
                    && !errors.is_empty()
        ));
    }

    #[test]
    fn a_bad_key_names_the_file_for_a_collection_folder_and_for_an_entry_stem() {
        let t = build([
            doc("docs/boxes/b/Bad_Name/readme.md", LEDGER),
            doc(
                "docs/boxes/b/Bad_Name/2026-10-01-a.md",
                &entry("open", "", ""),
            ),
            doc("docs/boxes/Bad_Box/c/readme.md", LEDGER),
            doc("docs/boxes/c/c/readme.md", LEDGER),
            doc("docs/boxes/c/c/Bad_Stem.md", &entry("open", "", "")),
        ]);
        let mut got: Vec<&str> = t
            .problems
            .iter()
            .filter_map(|p| match p {
                TreeProblem::Placement(PlacementError::BadKey { rel_path, error }) => {
                    // The error carries the offending NAME; the problem carries the FILE.
                    assert!(
                        rel_path.ends_with(".md") && rel_path.starts_with("docs/boxes/"),
                        "{rel_path} {error:?}"
                    );
                    Some(rel_path.as_str())
                }
                _ => None,
            })
            .collect();
        got.sort_unstable();
        assert_eq!(
            got,
            [
                "docs/boxes/Bad_Box/c/readme.md",
                "docs/boxes/b/Bad_Name/2026-10-01-a.md",
                "docs/boxes/b/Bad_Name/readme.md",
                "docs/boxes/c/c/Bad_Stem.md",
            ]
        );
    }

    #[test]
    fn an_unparsed_entry_is_listed_in_its_collection_archived_or_not() {
        let t = build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-z.md",
                "---\nentry_kind: f\narchived: 2026-10-02\n---\n",
            ),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                "---\nentry_kind: f\n---\n",
            ),
            doc("docs/boxes/l/l/2026-10-02-ok.md", &entry("open", "", "")),
        ]);
        assert_eq!(
            t.collections[0].unparsed,
            [
                "docs/boxes/l/l/2026-10-01-a.md",
                "docs/boxes/l/l/2026-10-01-z.md"
            ]
        );
        assert_eq!(t.collections[0].entries.len(), 1);
    }

    #[test]
    fn a_tracker_file_with_broken_frontmatter_is_a_problem_and_a_file_outside_is_silent() {
        let t = build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                "---\nentry_kind: [unclosed\n---\n",
            ),
            doc(
                "docs/issues/2026-10-05-broken.md",
                "---\nkind: bug\nclosed: 2026-10-06\n",
            ),
        ]);
        assert!(t.collections[0].entries.is_empty());
        assert!(matches!(
            t.problems.as_slice(),
            [TreeProblem::Frontmatter { rel_path, .. }]
                if rel_path == "docs/boxes/l/l/2026-10-01-a.md"
        ));
        assert!(t.closed_dates.is_empty());
    }

    #[test]
    fn an_entry_file_the_tree_cannot_read_is_listed_unparsed_and_keeps_its_problem_once() {
        let t = build([
            doc("docs/boxes/s/s/readme.md", STREAM),
            doc(
                "docs/boxes/s/s/2026-10-01-done.md",
                &entry("done", "closed: 2026-10-03\n", ""),
            ),
            doc("docs/boxes/s/s/Bad_Stem.md", &entry("open", "", "")),
            doc(
                "docs/boxes/s/s/2026-10-02-broken.md",
                "---\nentry_kind: [unclosed\n---\n",
            ),
        ]);
        assert_eq!(
            t.collections[0].unparsed,
            [
                "docs/boxes/s/s/2026-10-02-broken.md",
                "docs/boxes/s/s/Bad_Stem.md"
            ]
        );
        assert_eq!(t.collections[0].entries.len(), 1);
        // Each file keeps its one problem and gains no second one (no orphan, no entry error).
        assert_eq!(t.problems.len(), 2, "{:?}", t.problems);
        assert!(t.problems.iter().any(|p| matches!(
            p,
            TreeProblem::Placement(PlacementError::BadKey { rel_path, .. })
                if rel_path == "docs/boxes/s/s/Bad_Stem.md"
        )));
        assert!(t.problems.iter().any(|p| matches!(
            p,
            TreeProblem::Frontmatter { rel_path, .. }
                if rel_path == "docs/boxes/s/s/2026-10-02-broken.md"
        )));
    }

    #[test]
    fn a_broken_entry_in_a_folder_with_no_readme_is_still_only_a_frontmatter_problem() {
        let t = build([doc(
            "docs/boxes/no-readme/no-readme/2026-10-02-broken.md",
            "---\nentry_kind: [unclosed\n---\n",
        )]);
        assert!(t.collections.is_empty());
        assert!(matches!(
            t.problems.as_slice(),
            [TreeProblem::Frontmatter { .. }]
        ));
    }

    #[test]
    fn a_broken_readme_frontmatter_is_one_problem_and_does_not_orphan_its_entries() {
        let t = build([
            doc("docs/boxes/l/l/readme.md", "---\ntitle: [oops\n---\n"),
            doc("docs/boxes/l/l/2026-10-01-a.md", &entry("open", "", "")),
        ]);
        assert!(t.collections.is_empty());
        assert!(matches!(
            t.problems.as_slice(),
            [TreeProblem::Frontmatter { .. }]
        ));
    }

    #[test]
    fn a_second_readme_in_one_folder_is_a_problem_and_the_first_in_path_order_decides() {
        // `README.md` sorts before `readme.md` (raw bytes), so `README.md` is the readme. The
        // second one is broken, and still gives only the duplicate: it is not read at all.
        let docs = vec![
            doc("docs/boxes/l/l/README.md", LEDGER),
            doc("docs/boxes/l/l/readme.md", "---\ntitle: [unclosed\n---\n"),
            doc("docs/boxes/l/l/2026-10-01-a.md", &entry("open", "", "")),
        ];
        let mut rev = docs.clone();
        rev.reverse();
        for input in [docs, rev] {
            let t = build(input);
            assert_eq!(
                t.problems,
                [TreeProblem::DuplicateReadme(
                    "docs/boxes/l/l/readme.md".into()
                )]
            );
            assert_eq!(t.collections.len(), 1);
            assert_eq!(t.collections[0].entries.len(), 1);
        }
    }

    #[test]
    fn the_first_readme_decides_even_when_it_is_broken() {
        let t = build([
            doc("docs/boxes/l/l/README.md", "---\ntitle: [unclosed\n---\n"),
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc("docs/boxes/l/l/2026-10-01-a.md", &entry("open", "", "")),
        ]);
        // The good second readme does not rescue the collection, and its entry is no orphan.
        assert!(t.collections.is_empty(), "{:?}", t.collections);
        assert!(matches!(
            t.problems.as_slice(),
            [
                TreeProblem::Frontmatter { rel_path, .. },
                TreeProblem::DuplicateReadme(dup),
            ] if rel_path == "docs/boxes/l/l/README.md"
                && dup == "docs/boxes/l/l/readme.md"
        ));
    }

    #[test]
    fn three_readmes_in_one_folder_give_two_problems() {
        // Input order is not path order; path order is `README.md`, `Readme.md`, `readme.md`.
        let t = build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc("docs/boxes/l/l/README.md", LEDGER),
            doc("docs/boxes/l/l/Readme.md", LEDGER),
        ]);
        assert_eq!(
            t.problems,
            [
                TreeProblem::DuplicateReadme("docs/boxes/l/l/Readme.md".into()),
                TreeProblem::DuplicateReadme("docs/boxes/l/l/readme.md".into()),
            ]
        );
        assert_eq!(t.collections.len(), 1);
    }

    #[test]
    fn the_same_collection_key_in_two_folders_is_not_a_duplicate() {
        // `s` and `x` are collection names in two boxes each: the duplicate test is per folder,
        // not per name.
        let t = build([
            doc("docs/boxes/a/s/readme.md", STREAM),
            doc("docs/boxes/b/s/readme.md", STREAM),
            doc("docs/boxes/a/x/readme.md", LEDGER),
            doc("docs/boxes/b/x/readme.md", STREAM),
        ]);
        assert!(t.problems.is_empty(), "{:?}", t.problems);
        assert_eq!(t.collections.len(), 4);
    }

    #[test]
    fn closed_dates_skip_unparseable_values_and_keys_and_keep_the_later_of_two() {
        let t = build([
            doc(
                "docs/a/2026-01-01-impossible.md",
                "---\nclosed: 2026-02-30\n---\n",
            ),
            doc("docs/a/2026-01-01-prose.md", "---\nclosed: soon\n---\n"),
            doc("docs/a/Bad_Key.md", "---\nclosed: 2026-01-01\n---\n"),
            doc(
                "docs/a/2026-01-01-quoted.md",
                "---\nclosed: \"2026-03-04\"\n---\n",
            ),
            doc("docs/a/x/dup.md", "---\nclosed: 2026-03-04\n---\n"),
            doc("docs/b/dup.md", "---\nclosed: 2026-05-06\n---\n"),
            doc("docs/b/no-frontmatter.md", "# just a body\n"),
        ]);
        let got: Vec<(&str, NaiveDate)> = t
            .closed_dates
            .iter()
            .map(|(key, date)| (key.as_str(), *date))
            .collect();
        assert_eq!(
            got,
            [
                ("2026-01-01-quoted", d("2026-03-04")),
                ("dup", d("2026-05-06"))
            ]
        );
    }

    #[test]
    fn every_tree_problem_displays_with_its_path() {
        let path = "docs/boxes/s/s/x.md";
        let all = [
            TreeProblem::Placement(PlacementError::NotMarkdown(path.into())),
            TreeProblem::Placement(PlacementError::OutsideCollection(path.into())),
            TreeProblem::Placement(PlacementError::BadKey {
                rel_path: path.into(),
                error: Key::parse("Bad_Name").unwrap_err(),
            }),
            TreeProblem::BoxReadme {
                rel_path: path.into(),
                error: "the box folder has no readme; write one with kind: box and a title".into(),
            },
            TreeProblem::DuplicateReadme(path.into()),
            TreeProblem::OrphanEntry(path.into()),
            TreeProblem::Schema {
                rel_path: path.into(),
                errors: vec![SchemaError::ExitRequired, SchemaError::NoTerminalStatus],
            },
            TreeProblem::Entry {
                rel_path: path.into(),
                key: k("x"),
                errors: vec![
                    EntryError::Missing("status"),
                    EntryError::Missing("created"),
                ],
            },
            TreeProblem::Frontmatter {
                rel_path: path.into(),
                detail: "malformed frontmatter YAML: x".into(),
            },
        ];
        // No wildcard: a new variant fails to compile here until a case is added above.
        let _exhaustive = |p: &TreeProblem| match p {
            TreeProblem::Placement(_)
            | TreeProblem::BoxReadme { .. }
            | TreeProblem::EmptyBox { .. }
            | TreeProblem::DuplicateReadme(_)
            | TreeProblem::OrphanEntry(_)
            | TreeProblem::Schema { .. }
            | TreeProblem::Entry { .. }
            | TreeProblem::Frontmatter { .. } => (),
        };
        for problem in &all {
            let text = problem.to_string();
            assert!(text.starts_with(&format!("{path}: ")), "{text}");
            assert!(text.len() > path.len() + 2, "{text}");
            assert!(!text.contains('\n'), "{text}");
        }
        // The inner texts of a real `KeyError` and a real `SchemaError` carry a `; remedy` of
        // their own; the one `; ` of a caller's problem-and-remedy must stay unique.
        for problem in &all {
            assert!(!problem.to_string().contains("; "), "{problem}");
        }
        assert!(
            all[2].to_string().contains(", rename the file"),
            "{}",
            all[2]
        );
        assert!(TreeProblem::Schema {
            rel_path: path.into(),
            errors: vec![SchemaError::FieldNameReserved { name: "key".into() }],
        }
        .to_string()
        .contains("no write can set), give the field another name"));
        // Several problems of one file join with a bar, never with `; ` (a remedy's separator).
        let schema = all[6].to_string();
        assert!(schema.contains("`exit_when` is required"), "{schema}");
        assert!(schema.contains(" | no status word"), "{schema}");
        assert!(all[7].to_string().contains(" | "), "{}", all[7]);
    }

    #[test]
    fn an_empty_box_names_its_readme() {
        let text = TreeProblem::EmptyBox { box_key: k("q") }.to_string();
        assert_eq!(
            text,
            "docs/boxes/q/readme.md: the box holds no collection folder"
        );
    }

    #[test]
    fn an_entry_with_archived_in_its_frontmatter_is_archived() {
        let t = build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc("docs/boxes/l/l/2026-10-01-live.md", &entry("open", "", "")),
            doc(
                "docs/boxes/l/l/2026-10-01-old.md",
                &entry("fixed", "closed: 2026-10-02\narchived: 2026-10-03\n", ""),
            ),
        ]);
        assert!(t.problems.is_empty(), "{:?}", t.problems);
        let got: Vec<(&str, bool)> = t.collections[0]
            .entries
            .iter()
            .map(|e| (e.key.as_str(), e.archived))
            .collect();
        assert_eq!(got, [("2026-10-01-live", false), ("2026-10-01-old", true)]);
        // `archived` is no declared field of the entry.
        assert!(t.collections[0].entries[1].meta.fields.is_empty());
    }

    #[test]
    fn an_ended_stream_is_ended_where_it_stands() {
        let ended = STREAM.replace(
            "exit_when: it ships\n",
            "exit_when: it ships\nended: 2026-10-05\n",
        );
        let t = build([
            doc("docs/boxes/b/done/readme.md", &ended),
            doc(
                "docs/boxes/b/done/2026-10-01-a.md",
                &entry("done", "closed: 2026-10-04\n", ""),
            ),
            doc("docs/boxes/b/live/readme.md", STREAM),
        ]);
        assert!(t.problems.is_empty(), "{:?}", t.problems);
        let got: Vec<(String, &str, bool, usize)> = t
            .collections
            .iter()
            .map(|c| {
                (
                    c.address.to_string(),
                    c.dir.as_str(),
                    c.ended,
                    c.entries.len(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("b/done".to_string(), "docs/boxes/b/done", true, 1),
                ("b/live".to_string(), "docs/boxes/b/live", false, 0),
            ]
        );
        // Its entries are not archived by the end of their collection.
        assert!(!t.collections[0].entries[0].archived);
    }

    #[test]
    fn a_box_folder_needs_a_readme_and_a_box_readme_needs_a_collection() {
        let t = LifecycleTree::build([
            // A box with a collection and no readme.
            doc("docs/boxes/bare/c/readme.md", LEDGER),
            // A box readme that does not parse as one.
            doc("docs/boxes/bad/readme.md", "---\ntitle: Bad\n---\n"),
            doc("docs/boxes/bad/c/readme.md", LEDGER),
            // A box with a readme and no collection.
            doc("docs/boxes/empty/readme.md", BOX),
            // A box folder that is no plain name.
            doc("docs/boxes/Bad_Box/readme.md", BOX),
            // A good box.
            doc("docs/boxes/good/readme.md", BOX),
            doc("docs/boxes/good/c/readme.md", LEDGER),
        ]);
        assert_eq!(t.collections.len(), 3);
        let mut texts: Vec<String> = t.problems.iter().map(ToString::to_string).collect();
        texts.sort();
        assert_eq!(texts.len(), 4, "{texts:?}");
        assert!(
            texts[0].starts_with("docs/boxes/Bad_Box/readme.md: its name is not a valid key"),
            "{texts:?}"
        );
        assert!(
            texts[1].starts_with("docs/boxes/bad/readme.md: kind is"),
            "{texts:?}"
        );
        assert_eq!(
            texts[2],
            "docs/boxes/bare/readme.md: the box folder has no readme, write one with kind: box and a title"
        );
        assert_eq!(
            texts[3],
            "docs/boxes/empty/readme.md: the box holds no collection folder"
        );
    }
}
