//! The entry table: one collection's entries as plain rows, and the markdown table that lists
//! them.
//!
//! Pure: `rows` reads an already-built `LifecycleTree`; `render_markdown` writes the rows as a
//! GFM table whose entry cell cites the entry (`[[<key>]] <title>`), so the rendered table is
//! itself valid grammar.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Serialize, Serializer};
use serde_json::Value;

use super::address::{Address, CollectionPath};
use super::entry::{class_of, revisit_date};
use super::schema::StatusClass;
use super::tree::LifecycleTree;
use crate::librarian::identity::key::Key;

/// One entry of a collection, flattened for listing.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct EntryRow {
    #[serde(serialize_with = "key_as_str")]
    pub key: Key,
    pub entry_kind: String,
    pub title: String,
    pub status: String,
    /// The day the entry last took or reconfirmed its current `status`: writing the same status
    /// again advances it to that day.
    pub status_since: NaiveDate,
    /// The class the collection's schema gives `status`; `None` when the schema names no class
    /// for the word.
    pub class: Option<StatusClass>,
    pub created: NaiveDate,
    pub closed: Option<NaiveDate>,
    /// The one revisit date ([`revisit_date`]): the written `revisit_by`, else the backstop date of
    /// an entry that names only its event.
    pub revisit_by: Option<NaiveDate>,
    /// The event the entry waits on, as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revisit_when: Option<String>,
    pub archived: bool,
    /// Every non-reserved extra frontmatter key of the entry, as read: declared in the
    /// collection schema or not.
    pub fields: BTreeMap<String, Value>,
}

pub(super) fn key_as_str<S: Serializer>(key: &Key, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(key.as_str())
}

/// A collection path as the string `a/b`, one key for a path of one.
pub(super) fn path_as_str<S: Serializer>(path: &CollectionPath, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(path)
}

/// The entries of the collection at `collection`, newest `created` first and then by key;
/// `None` when the tree has no such collection. Archived entries (an `archived:` key in the
/// frontmatter) are left out unless `include_archived`.
pub fn rows(
    tree: &LifecycleTree,
    collection: &Address,
    include_archived: bool,
) -> Option<Vec<EntryRow>> {
    let mut nodes = tree
        .collections
        .iter()
        .filter(|c| &c.address == collection)
        .peekable();
    nodes.peek()?;
    let mut out: Vec<EntryRow> = nodes
        .flat_map(|c| {
            c.entries
                .iter()
                .filter(move |e| include_archived || !e.archived)
                .map(move |e| EntryRow {
                    key: e.key.clone(),
                    entry_kind: e.meta.entry_kind.clone(),
                    title: e.meta.title.clone(),
                    status: e.meta.status.clone(),
                    status_since: e.meta.status_since,
                    class: class_of(&c.schema, &e.meta),
                    created: e.meta.created,
                    closed: e.meta.closed,
                    revisit_by: revisit_date(
                        e.meta.revisit_by,
                        e.meta.revisit_when.as_deref(),
                        e.meta.status_since,
                        c.schema.stale_after_days,
                    ),
                    revisit_when: e.meta.revisit_when.clone(),
                    archived: e.archived,
                    fields: e.meta.fields.clone(),
                })
        })
        .collect();
    out.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| a.key.cmp(&b.key)));
    Some(out)
}

/// One table cell's text: a newline or carriage return becomes a space, and `|` and `[` are
/// escaped, so the cell stays one cell and its text can never open a citation.
pub(super) fn cell(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\n' | '\r' => out.push(' '),
            '|' => out.push_str("\\|"),
            '[' => out.push_str("\\["),
            c => out.push(c),
        }
    }
    out
}

fn date_cell(d: Option<NaiveDate>) -> String {
    d.map(|d| d.to_string()).unwrap_or_default()
}

/// The rows as a GFM table with the columns `Entry | Kind | Status | Created | Closed |
/// Archived`. The entry cell is `[[<key>]] <title>`; the `Archived` cell is `yes` for an archived
/// row and empty otherwise.
///
/// Guaranteed: each row cites its own entry key once, as a wiki link; a title (or any other
/// text cell) cannot add a wiki-link citation or break its row, because `|` and `[` are
/// escaped and a newline becomes a space.
///
/// Not guaranteed: a bare token in a title (`R-91`) is still read as a bare token by
/// `grammar::extract`, and a bare token resolves only inside the document that hosts the table.
/// A caller that writes the table into a file must decide whether to neutralise bare tokens first.
pub fn render_markdown(rows: &[EntryRow]) -> String {
    let mut out = String::from(
        "| Entry | Kind | Status | Created | Closed | Archived |\n|---|---|---|---|---|---|\n",
    );
    for r in rows {
        out.push_str(&format!(
            "| [[{}]] {} | {} | {} | {} | {} | {} |\n",
            r.key,
            cell(&r.title),
            cell(&r.entry_kind),
            cell(&r.status),
            r.created,
            date_cell(r.closed),
            if r.archived { "yes" } else { "" },
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::identity::grammar::{self, Reference};
    use crate::librarian::lifecycle::testkit::{doc, k, LEDGER};

    /// The address `<c>/<c>` of the fixtures' collection `c`.
    fn a(c: &str) -> Address {
        Address {
            box_key: k(c),
            collection: CollectionPath::single(k(c)),
        }
    }
    use crate::librarian::lifecycle::tree::LifecycleTree;

    /// An entry of kind `f` whose status and created dates are `created`; `extra` is more
    /// frontmatter lines. The same shape as `testkit::entry`, with the created date a parameter.
    fn entry_created(status: &str, created: &str, extra: &str) -> String {
        format!("---\nentry_kind: f\ntitle: t\nstatus: {status}\nstatus_since: {created}\ncreated: {created}\n{extra}---\n")
    }

    /// An open entry whose `title:` line carries `title_yaml` verbatim (so a test chooses the
    /// YAML quoting).
    fn titled(title_yaml: &str) -> String {
        format!("---\nentry_kind: f\ntitle: {title_yaml}\nstatus: open\nstatus_since: 2026-10-01\ncreated: 2026-10-01\n---\n")
    }

    /// The markdown table of a ledger `l` holding the one entry `text`.
    fn table_of(text: &str) -> String {
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc("docs/boxes/l/l/2026-10-01-old.md", text),
        ]);
        render_markdown(&rows(&tree, &a("l"), false).unwrap())
    }

    /// Unescaped `|` in one table line: a backslash escapes the character after it.
    fn separators(line: &str) -> usize {
        let mut n = 0;
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    chars.next();
                }
                '|' => n += 1,
                _ => {}
            }
        }
        n
    }

    /// How many table cells the Markdown parser finds in `md`.
    fn cells(md: &str) -> usize {
        use pulldown_cmark::{Event, Options, Parser, Tag};
        Parser::new_ext(md, Options::ENABLE_TABLES)
            .filter(|e| matches!(e, Event::Start(Tag::TableCell)))
            .count()
    }

    #[test]
    fn rows_sort_newest_first_and_hide_the_archive_by_default() {
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-old.md",
                &entry_created("open", "2026-10-01", ""),
            ),
            doc(
                "docs/boxes/l/l/2026-11-01-new.md",
                &entry_created("open", "2026-11-01", ""),
            ),
            doc(
                "docs/boxes/l/l/2026-09-01-gone.md",
                &entry_created(
                    "fixed",
                    "2026-09-01",
                    "closed: 2026-09-02\narchived: 2026-09-03\n",
                ),
            ),
        ]);
        let l = a("l");
        let live: Vec<String> = rows(&tree, &l, false)
            .unwrap()
            .iter()
            .map(|r| r.key.to_string())
            .collect();
        assert_eq!(live, ["2026-11-01-new", "2026-10-01-old"]);
        assert_eq!(rows(&tree, &l, true).unwrap().len(), 3);
        assert!(rows(&tree, &a("nope"), false).is_none());
    }

    #[test]
    fn the_markdown_table_cites_each_entry_in_the_grammar() {
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-old.md",
                &entry_created("open", "2026-10-01", ""),
            ),
        ]);
        let md = render_markdown(&rows(&tree, &a("l"), false).unwrap());
        assert!(md.starts_with("| Entry | Kind | Status | Created | Closed | Archived |\n"));
        assert!(md.contains("[[2026-10-01-old]] t"));
        let cites = grammar::extract(&md);
        assert_eq!(cites.len(), 1);
    }

    #[test]
    fn a_row_carries_status_since_apart_from_created() {
        let d = crate::librarian::lifecycle::testkit::d;
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                "---\nentry_kind: f\ntitle: t\nstatus: open\nstatus_since: 2026-10-20\ncreated: 2026-10-01\n---\n",
            ),
        ]);
        let r = rows(&tree, &a("l"), false).unwrap();
        let row = &r[0];
        assert_eq!(row.status_since, d("2026-10-20"));
        assert_eq!(row.created, d("2026-10-01"));
        let json = serde_json::to_value(row).unwrap();
        assert_eq!(json["status_since"], "2026-10-20");
    }

    #[test]
    fn a_row_carries_the_entry_and_its_class_and_serialises() {
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-w.md",
                &entry_created(
                    "waiting",
                    "2026-10-01",
                    "revisit_by: 2026-12-01\nowner: sam\n",
                ),
            ),
            doc(
                "docs/boxes/l/l/2026-10-02-x.md",
                &entry_created("fixed", "2026-10-02", "closed: 2026-10-03\n"),
            ),
        ]);
        let r = rows(&tree, &a("l"), false).unwrap();
        let (x, w) = (&r[0], &r[1]);
        assert_eq!(x.key, k("2026-10-02-x"));
        assert_eq!(
            (
                x.entry_kind.as_str(),
                x.title.as_str(),
                x.status.as_str(),
                x.class,
                x.closed,
                x.revisit_by,
                x.archived
            ),
            (
                "f",
                "t",
                "fixed",
                Some(StatusClass::Terminal),
                Some(crate::librarian::lifecycle::testkit::d("2026-10-03")),
                None,
                false
            )
        );
        assert_eq!(w.class, Some(StatusClass::Blocked));
        assert_eq!(
            w.revisit_by,
            Some(crate::librarian::lifecycle::testkit::d("2026-12-01"))
        );
        assert_eq!(w.fields["owner"], serde_json::json!("sam"));

        let json = serde_json::to_value(w).unwrap();
        assert_eq!(json["key"], "2026-10-01-w");
        assert_eq!(json["class"], "blocked");
        assert_eq!(json["created"], "2026-10-01");
        assert_eq!(json["closed"], serde_json::Value::Null);
        assert_eq!(json["archived"], false);
        assert_eq!(json["fields"]["owner"], "sam");
    }
    #[test]
    fn table_columns_match_the_serialised_row() {
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-w.md",
                &entry_created("waiting", "2026-10-01", ""),
            ),
        ]);
        let row = &rows(&tree, &a("l"), false).unwrap()[0];
        let json = serde_json::to_value(row).unwrap();
        let mut serialised: Vec<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        let mut declared: Vec<&str> = crate::librarian::lifecycle::schema::TABLE_COLUMNS.to_vec();
        serialised.sort_unstable();
        declared.sort_unstable();
        assert_eq!(serialised, declared);
    }

    #[test]
    fn the_table_prints_the_closed_date_and_cites_each_row() {
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-b.md",
                &entry_created("fixed", "2026-10-01", "closed: 2026-10-04\n"),
            ),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                &entry_created("open", "2026-10-01", ""),
            ),
        ]);
        let r = rows(&tree, &a("l"), false).unwrap();
        let md = render_markdown(&r);
        assert!(md.contains("| [[2026-10-01-a]] t | f | open | 2026-10-01 |  |  |\n"));
        assert!(md.contains("| [[2026-10-01-b]] t | f | fixed | 2026-10-01 | 2026-10-04 |  |\n"));
        assert_eq!(grammar::extract(&md).len(), 2);
    }

    /// The keys of `rows`, in order.
    fn keys(rows: &[EntryRow]) -> Vec<&str> {
        rows.iter().map(|r| r.key.as_str()).collect()
    }

    #[test]
    fn rows_of_one_day_sort_by_key_not_by_path() {
        // Path order puts `...-a-b.md` before `...-a.md` (`-` is 0x2D, `.` is 0x2E); key order is the opposite.
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-a-b.md",
                &entry_created("open", "2026-10-01", ""),
            ),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                &entry_created("open", "2026-10-01", ""),
            ),
        ]);
        let r = rows(&tree, &a("l"), false).unwrap();
        assert_eq!(keys(&r), ["2026-10-01-a", "2026-10-01-a-b"]);
    }

    #[test]
    fn a_live_and_an_archived_entry_of_one_day_sort_by_key_not_by_path() {
        // The archived entry sorts by its key among the live ones.
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-01-z.md",
                &entry_created("open", "2026-10-01", ""),
            ),
            doc(
                "docs/boxes/l/l/2026-10-01-a.md",
                &entry_created(
                    "fixed",
                    "2026-10-01",
                    "closed: 2026-10-02\narchived: 2026-10-03\n",
                ),
            ),
        ]);
        let r = rows(&tree, &a("l"), true).unwrap();
        assert_eq!(keys(&r), ["2026-10-01-a", "2026-10-01-z"]);
        assert_eq!((r[0].archived, r[1].archived), (true, false));
    }

    #[test]
    fn two_collections_of_one_name_keep_their_own_rows_and_classes() {
        // The same word `parked` is `blocked` in the ledger `a/c` and `deferred` in the stream
        // `b/c`.
        let ledger = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [f]\nstatuses: {open: open, parked: blocked, fixed: terminal}\ninitial_status: open\nreview_every: 30d\n---\n";
        let stream = "---\ntitle: S\nlifetime: stream\nentry_kinds: [f]\nstatuses: {open: open, parked: deferred, fixed: terminal}\ninitial_status: open\nexit_when: it ships\n---\n";
        let tree = LifecycleTree::build([
            doc("docs/boxes/a/c/readme.md", ledger),
            doc(
                "docs/boxes/a/c/2026-10-01-p.md",
                &entry_created("parked", "2026-10-01", "revisit_by: 2026-12-01\n"),
            ),
            doc("docs/boxes/b/c/readme.md", stream),
            doc(
                "docs/boxes/b/c/2026-10-02-q.md",
                &entry_created("parked", "2026-10-02", "revisit_by: 2026-12-01\n"),
            ),
        ]);
        assert_eq!(tree.collections.len(), 2);
        let in_box = |b: &str| Address {
            box_key: k(b),
            collection: CollectionPath::single(k("c")),
        };
        let r = rows(&tree, &in_box("a"), false).unwrap();
        assert_eq!(keys(&r), ["2026-10-01-p"]);
        assert_eq!(r[0].class, Some(StatusClass::Blocked));
        let r = rows(&tree, &in_box("b"), false).unwrap();
        assert_eq!(keys(&r), ["2026-10-02-q"]);
        assert_eq!(r[0].class, Some(StatusClass::Deferred));
    }

    #[test]
    fn an_empty_collection_renders_the_header_only() {
        let tree = LifecycleTree::build([doc("docs/boxes/l/l/readme.md", LEDGER)]);
        let r = rows(&tree, &a("l"), false).unwrap();
        assert!(r.is_empty());
        let md = render_markdown(&r);
        assert_eq!(md.lines().count(), 2);
        assert!(grammar::extract(&md).is_empty());
    }

    #[test]
    fn a_title_with_a_pipe_stays_in_one_cell() {
        let md = table_of(&titled("\"a | b\""));
        let row = md.lines().nth(2).unwrap();
        assert!(row.contains("a \\| b"), "{row}");
        assert_eq!(separators(row), 7, "{row}");
        assert_eq!(cells(&md), 12, "{md}");
    }

    #[test]
    fn a_title_with_an_escaped_pipe_of_its_own_stays_in_one_cell() {
        // The title is `a\|b`: the backslash must not turn the pipe escape into an escaped backslash.
        let md = table_of(&titled("\"a\\\\|b\""));
        let row = md.lines().nth(2).unwrap();
        assert_eq!(cells(&md), 12, "{row}");
    }

    #[test]
    fn a_title_that_starts_with_a_backslash_still_makes_no_citation() {
        // The title is `\[[x]]`: every `[` is escaped, so the backslash opens no link.
        let md = table_of(&titled("\"\\\\[[x]]\""));
        let cites = grammar::extract(&md);
        assert_eq!(cites.len(), 1, "{md}");
    }

    #[test]
    fn a_title_with_a_wiki_link_makes_no_extra_citation() {
        let md = table_of(&titled("\"see [[other-doc]] now\""));
        let cites = grammar::extract(&md);
        assert_eq!(cites.len(), 1, "{md}");
        assert!(matches!(cites[0].reference, Reference::File { .. }));
        assert!(
            md.contains("[[2026-10-01-old]] see \\[\\[other-doc]] now"),
            "{md}"
        );
    }

    #[test]
    fn a_title_with_a_newline_stays_on_one_line() {
        let md = table_of(&titled("\"first\\nsecond\\rthird\""));
        assert_eq!(md.lines().count(), 3, "{md:?}");
        assert!(
            md.contains("[[2026-10-01-old]] first second third"),
            "{md:?}"
        );
        assert_eq!(cells(&md), 12);
    }

    #[test]
    fn the_other_text_cells_are_escaped_too() {
        let row = EntryRow {
            key: k("2026-10-01-a"),
            entry_kind: "k|[[x]]".into(),
            title: "t".into(),
            status: "s|[[y]]\n".into(),
            status_since: crate::librarian::lifecycle::testkit::d("2026-10-01"),
            class: None,
            created: crate::librarian::lifecycle::testkit::d("2026-10-01"),
            closed: None,
            revisit_by: None,
            revisit_when: None,
            archived: false,
            fields: Default::default(),
        };
        let md = render_markdown(&[row]);
        assert_eq!(md.lines().count(), 3, "{md:?}");
        assert_eq!(grammar::extract(&md).len(), 1, "{md}");
        assert_eq!(cells(&md), 12, "{md}");
    }
    /// P-R5: the table lists archived entries too (`doc(get)` asks for them), so a reader must
    /// tell them apart: the `Archived` column says `yes` for an archived row and nothing else.
    #[test]
    fn the_archived_column_prints_yes_for_an_archived_row() {
        let tree = LifecycleTree::build([
            doc("docs/boxes/l/l/readme.md", LEDGER),
            doc(
                "docs/boxes/l/l/2026-10-02-live.md",
                &entry_created("open", "2026-10-02", ""),
            ),
            doc(
                "docs/boxes/l/l/2026-10-01-gone.md",
                &entry_created(
                    "fixed",
                    "2026-10-01",
                    "closed: 2026-10-03\narchived: 2026-10-04\n",
                ),
            ),
        ]);
        let md = render_markdown(&rows(&tree, &a("l"), true).unwrap());
        let lines: Vec<&str> = md.lines().collect();
        assert_eq!(
            lines[..2],
            [
                "| Entry | Kind | Status | Created | Closed | Archived |",
                "|---|---|---|---|---|---|"
            ],
            "{md}"
        );
        assert_eq!(
            lines[2],
            "| [[2026-10-02-live]] t | f | open | 2026-10-02 |  |  |"
        );
        assert_eq!(
            lines[3],
            "| [[2026-10-01-gone]] t | f | fixed | 2026-10-01 | 2026-10-03 | yes |"
        );
        assert_eq!(cells(&md), 18, "{md}");
    }

    /// Prints a census of this repository's tracked markdown under the lifecycle model. Run by hand.
    #[test]
    #[ignore = "reads this repository's tracked markdown and prints; run by hand with --nocapture"]
    fn census_of_this_repo_under_the_lifecycle_model() {
        use crate::librarian::lifecycle::layout::{place, BOXES_DIR};
        use crate::librarian::lifecycle::tree::{DocInput, TreeProblem};
        use std::collections::BTreeMap;

        let root = env!("CARGO_MANIFEST_DIR");
        let listed = std::process::Command::new("git")
            .args(["ls-files", "-z", "*.md"])
            .current_dir(root)
            .output()
            .expect("git ls-files runs");
        assert!(
            listed.status.success(),
            "git ls-files failed: {}",
            String::from_utf8_lossy(&listed.stderr)
        );
        let paths: Vec<String> = String::from_utf8_lossy(&listed.stdout)
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect();

        // Only files below the tracker root can be placed; the others are not read.
        let prefix = format!("{BOXES_DIR}/");
        let (mut docs, mut unreadable, mut flat_legacy, mut other_legacy) = (Vec::new(), 0, 0, 0);
        for p in paths.iter().filter(|p| p.starts_with(&prefix)) {
            if place(p).is_none() {
                if p[prefix.len()..].contains('/') {
                    other_legacy += 1;
                } else {
                    flat_legacy += 1;
                }
            }
            match std::fs::read_to_string(std::path::Path::new(root).join(p)) {
                Ok(text) => docs.push(DocInput {
                    rel_path: p.clone(),
                    text,
                }),
                Err(_) => unreadable += 1,
            }
        }
        let read = docs.len();
        let tree = LifecycleTree::build(docs);

        let mut per_lifecycle: BTreeMap<&str, usize> = BTreeMap::new();
        for c in &tree.collections {
            *per_lifecycle.entry(c.schema.lifetime.name()).or_default() += 1;
        }
        let entries: usize = tree.collections.iter().map(|c| c.entries.len()).sum();
        let mut problems: BTreeMap<&str, usize> = BTreeMap::new();
        for p in &tree.problems {
            let name = match p {
                TreeProblem::Placement(_) => "Placement",
                TreeProblem::BoxReadme { .. } => "BoxReadme",
                TreeProblem::EmptyBox { .. } => "EmptyBox",
                TreeProblem::DuplicateReadme(_) => "DuplicateReadme",
                TreeProblem::OrphanEntry(_) => "OrphanEntry",
                TreeProblem::Schema { .. } => "Schema",
                TreeProblem::Entry { .. } => "Entry",
                TreeProblem::Frontmatter { .. } => "Frontmatter",
            };
            *problems.entry(name).or_default() += 1;
        }

        println!("census: tracked .md files: {}", paths.len());
        println!("census: read {read} document(s) under {prefix} ({unreadable} unreadable)");
        for (lifetime, n) in &per_lifecycle {
            println!("census: {lifetime} collections: {n}");
        }
        println!("census: entries: {entries}");
        println!("census: tree problems: {}", tree.problems.len());
        for (name, n) in &problems {
            println!("census:   {name}: {n}");
        }
        println!("census: files directly in {prefix}: {flat_legacy}");
        println!("census: box readmes and misplaced files below {prefix}: {other_legacy}");
        assert!(read > 0, "the walk read no document");
    }
}
