//! The knowledge graph of one checkout as one read command sees it.
//!
//! A command that judges many boxes asks for the graph once per box, and for the relations that
//! point at a box once per hop of its citations. Each answer needs the derived index (a `git
//! status` to know it is current) or a read of every document, so a command makes one
//! [`RepoGraph`] and passes it down: each part is loaded when it is first asked for, and once.
//! It writes nothing on disk. Each part shows the checkout as it was when it was first asked for:
//! one part is of one state, and two parts can be of two when another process refreshes the index
//! between them. A command that writes makes a new one after the write.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::datalog::{evaluate_kg, evaluate_work_dag, KgDerived, KgInput, WorkDag};
use super::hydrate::kg_input_from;
use super::ontology::{classify_relation_label, RelationDirection};
use crate::librarian::derived::index_reads::IndexReads;
use crate::librarian::lifecycle::checks::local_target;
use crate::librarian::lifecycle::relations::relations_outside_events;
use crate::librarian::read_door;

/// A typed relation written on the far side: `source` (a path) names `target` (a key).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IncomingRelation {
    pub source: String,
    pub target: String,
}

pub struct RepoGraph {
    root: PathBuf,
    index: IndexReads,
    incoming: OnceCell<Vec<IncomingRelation>>,
    input: OnceCell<KgInput>,
    derived: OnceCell<KgDerived>,
    work_dag: OnceCell<WorkDag>,
}

impl RepoGraph {
    pub fn new(root: &Path) -> RepoGraph {
        RepoGraph {
            root: root.to_path_buf(),
            index: IndexReads::new(root),
            incoming: OnceCell::new(),
            input: OnceCell::new(),
            derived: OnceCell::new(),
            work_dag: OnceCell::new(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn input(&self) -> &KgInput {
        self.input
            .get_or_init(|| kg_input_from(&self.root, Some(&self.index)))
    }

    pub fn derived(&self) -> &KgDerived {
        self.derived.get_or_init(|| evaluate_kg(self.input()))
    }

    pub fn work_dag(&self) -> &WorkDag {
        self.work_dag
            .get_or_init(|| evaluate_work_dag(self.input(), self.derived()))
    }

    /// Execute a read-only closure against the derived SQLite index of this checkout, reusing the
    /// same `IndexReads` handle that `input()` / `incoming_relations()` share so a fallback never
    /// opens the index twice.
    pub(crate) fn read_index<T>(&self, f: impl Fn(&Connection) -> Option<T>) -> Option<T> {
        self.index.read(f)
    }

    /// The inverse (`Supports`, `Implemented by`) and symmetric (`Conflicts with`, `Contradicts`,
    /// `Excludes`) typed relations of the repository, sorted: from the derived index, else from a
    /// lenient read of each file of `listed`, the repository's markdown (see
    /// [`repo_markdown`](crate::librarian::lifecycle::timeline::load::repo_markdown)).
    pub fn incoming_relations(&self, listed: &[String]) -> &[IncomingRelation] {
        self.incoming.get_or_init(|| {
            self.index
                .read(|conn| stored_incoming(conn).ok())
                .unwrap_or_else(|| read_incoming(&self.root, listed))
        })
    }
}

/// `dst_key` is null when the citation names no one document or entry (a key that two files hold, a
/// token its document does not define). The relation still points at the key as written, and a
/// document of that key can be in the box that asks.
fn stored_incoming(conn: &Connection) -> rusqlite::Result<Vec<IncomingRelation>> {
    conn.prepare_cached(
        "SELECT DISTINCT src_rel_path, COALESCE(dst_key, target_key) AS target FROM edge \
         WHERE origin IN ('body_rel', 'frontmatter_ref') AND kind != 'malformed' \
         AND (dst_key IS NOT NULL OR (target_key IS NOT NULL AND target_repo IS NULL)) \
         AND (direction IN ('inverse', 'symmetric') OR canonical_rel = 'conflicts_with') \
         ORDER BY src_rel_path, target",
    )?
    .query_map([], |r| {
        Ok(IncomingRelation {
            source: r.get(0)?,
            target: r.get(1)?,
        })
    })?
    .collect()
}

fn read_incoming(root: &Path, listed: &[String]) -> Vec<IncomingRelation> {
    let door = read_door::for_project(root);
    let no_custom = BTreeSet::new();
    let mut found = BTreeSet::new();
    for source in listed {
        let Ok(text) = door.text(&root.join(source)) else {
            continue;
        };
        for relation in relations_outside_events(&text) {
            let Some(target) = local_target(&relation) else {
                continue;
            };
            let points_back =
                classify_relation_label(&relation.label, &no_custom).is_some_and(|label| {
                    matches!(
                        label.direction,
                        RelationDirection::Inverse | RelationDirection::Symmetric
                    ) && matches!(
                        label.canonical_rel.as_str(),
                        "rests_on" | "implements" | "conflicts_with" | "supersedes"
                    )
                });
            if points_back {
                found.insert(IncomingRelation {
                    source: source.clone(),
                    target: target.as_str().to_owned(),
                });
            }
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::librarian::derived::reader::open_fresh;
    use crate::librarian::derived::testkit::{git, linked_worktree, opted_in};
    use crate::librarian::lifecycle::timeline::load::repo_markdown;

    const README: &str = "---\ntitle: Rules\nlifetime: ledger\nentry_kinds: [decision]\n\
        statuses: {accepted: open, superseded: terminal}\ninitial_status: accepted\n\
        anchored_kinds: [decision]\n---\nRules.\n";

    fn entry(title: &str, body: &str) -> String {
        format!(
            "---\nentry_kind: decision\ntitle: {title}\nstatus: accepted\n\
             status_since: 2026-12-01\ncreated: 2026-12-01\n---\n{body}\n"
        )
    }

    fn files() -> Vec<(&'static str, String)> {
        vec![
            ("docs/boxes/w/w/readme.md", README.to_owned()),
            (
                "docs/boxes/w/w/one.md",
                entry("One", "## Relations\n\n**Supports:** [[two]]"),
            ),
            ("docs/boxes/w/w/two.md", entry("Two", "Cites [[three]].")),
            (
                "docs/boxes/w/w/three.md",
                entry("Three", "## Relations\n\n**Contradicts:** [[one]]"),
            ),
        ]
    }

    fn borrowed<'a>(files: &'a [(&'static str, String)]) -> Vec<(&'static str, &'a str)> {
        files.iter().map(|(p, t)| (*p, t.as_str())).collect()
    }

    /// Every file under `.codescout/`, with its bytes.
    fn on_disk(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
        std::fs::read_dir(root.join(".codescout"))
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_file())
            .map(|p| (p.clone(), std::fs::read(&p).unwrap()))
            .collect()
    }

    /// `root` answers from an index, writes nothing, and gives what a read of every document gives.
    #[track_caller]
    fn answers_from_an_index(root: &Path, state: &str) {
        let before = on_disk(root);
        let graph = RepoGraph::new(root);
        assert_eq!(
            graph.index.read(|_| Some(())),
            Some(()),
            "{state}: read without an index"
        );
        let read = kg_input_from(root, None);
        assert_eq!(graph.input().docs, read.docs, "{state}: documents");
        assert_eq!(graph.input().edges, read.edges, "{state}: edges");
        assert_eq!(graph.input().anchors, read.anchors, "{state}: anchors");
        let listed = repo_markdown(root).unwrap();
        assert_eq!(
            graph.incoming_relations(&listed),
            read_incoming(root, &listed),
            "{state}: incoming relations"
        );
        assert_eq!(on_disk(root), before, "{state}: a read changed .codescout/");
    }

    #[test]
    fn a_read_of_an_index_that_is_behind_scans_nothing_and_writes_nothing() {
        let files = files();
        let (_tmp, root) = opted_in(&borrowed(&files));
        drop(open_fresh(&root).unwrap());
        answers_from_an_index(&root, "current");

        let write = |path: &str, text: &str| std::fs::write(root.join(path), text).unwrap();
        write(
            "docs/boxes/w/w/two.md",
            &entry("Two again", "## Relations\n\n**Supports:** [[one]]"),
        );
        answers_from_an_index(&root, "an edit");

        write(
            "docs/boxes/w/w/four.md",
            &entry(
                "Four",
                "## Relations\n\n**Supports:** [[three]], [[two:Z-9]], [[gone]], [[Bad Key!]]",
            ),
        );
        std::fs::create_dir_all(root.join("docs/other")).unwrap();
        write("docs/other/three.md", "# A second three\n");
        answers_from_an_index(&root, "a new file, and a key two files hold");
        let relations = RepoGraph::new(&root)
            .incoming_relations(&repo_markdown(&root).unwrap())
            .to_vec();
        let from_four: Vec<&str> = relations
            .iter()
            .filter(|r| r.source.ends_with("four.md"))
            .map(|r| r.target.as_str())
            .collect();
        assert_eq!(from_four, ["gone", "three", "two"]);

        std::fs::remove_file(root.join("docs/boxes/w/w/one.md")).unwrap();
        answers_from_an_index(&root, "a deleted file");

        git(&root, &["add", "-A"]);
        git(
            &root,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-qm",
                "more",
            ],
        );
        answers_from_an_index(&root, "a commit");

        git(&root, &["checkout", "-q", "HEAD~1"]);
        answers_from_an_index(&root, "an older commit");
    }

    #[test]
    fn a_linked_worktree_with_no_index_reads_from_the_main_checkouts() {
        let files = files();
        let (_tmp, main, worktree, _proj) = linked_worktree(&borrowed(&files));
        assert_eq!(RepoGraph::new(&worktree).index.read(|_| Some(())), None);
        drop(open_fresh(&main).unwrap());
        // The main checkout's own edit is not the worktree's.
        std::fs::write(
            main.join("docs/boxes/w/w/two.md"),
            entry("Main only", "Nothing."),
        )
        .unwrap();
        drop(open_fresh(&main).unwrap());
        std::fs::write(
            worktree.join("docs/boxes/w/w/three.md"),
            entry("Worktree only", "Cites [[two]]."),
        )
        .unwrap();
        let before = on_disk(&main);
        answers_from_an_index(&worktree, "a linked worktree");
        assert_eq!(on_disk(&main), before, "the read changed the main checkout");
    }

    #[test]
    fn a_command_keeps_the_graph_of_its_first_question() {
        let files = files();
        let (_tmp, root) = opted_in(&borrowed(&files));
        drop(open_fresh(&root).unwrap());
        let graph = RepoGraph::new(&root);
        let docs = graph.input().docs.len();
        std::fs::write(root.join("docs/late.md"), "# Late\n").unwrap();
        assert_eq!(graph.input().docs.len(), docs);
        assert_eq!(RepoGraph::new(&root).input().docs.len(), docs + 1);
    }
}
