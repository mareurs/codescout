//! The key index and the decision document set: the I/O layer of the box timeline.
//!
//! A decision cites other documents with label lines such as `**Rests on:** [[key]]`, and the
//! cited document may sit in another box. This module finds the file a key names and parses only
//! the files a box's decisions need, never the whole tree:
//!
//! - [`tracked_markdown`] lists the repository's tracked markdown (git, not a directory walk).
//! - [`KeyIndex`] maps each key to the paths that spell it; only a key with exactly one path is
//!   a citation that can be followed.
//! - [`load_for_box`] reads the box's own documents, then every document they cite, then the
//!   documents the cited decisions cite, then the successor each `**Superseded by:**` line names.
//! - [`DocSet::from_texts`] builds the same set from in-memory texts, with one shared parser.
//!
//! Every file read goes through the read door (`read_door`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{anyhow, bail};
use chrono::NaiveDate;

use crate::librarian::frontmatter;
use crate::librarian::identity::grammar::Reference;
use crate::librarian::identity::key::{key_of, Key};
use crate::librarian::lifecycle::anchor::{hash_text, target_text, AnchorTarget};
use crate::librarian::lifecycle::entry::{parse_entry, EntryMeta};
use crate::librarian::lifecycle::layout::{place, Placement, TRACKERS_DIR};
use crate::librarian::lifecycle::relations::{relations, Relation};
use crate::librarian::lifecycle::scan::git;
use crate::librarian::lifecycle::tree::closed_of;
use crate::librarian::read_door::{self, ReadError};

/// The `entry_kind` of a decision.
const DECISION_KIND: &str = "decision";
/// The label of the line that names the document that replaced this one (compared without case,
/// as `relations::is_backward` compares labels).
const SUPERSEDED_BY: &str = "Superseded by";

/// What a key names in the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution<'a> {
    /// Exactly one path.
    One(&'a str),
    /// Two or more paths, in path order: the reader cannot tell which one a citation means.
    Many(Vec<&'a str>),
    /// No path.
    None,
}

/// Key to repository paths, built from file names alone: no file is read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyIndex {
    by_key: BTreeMap<Key, BTreeSet<String>>,
}

impl KeyIndex {
    /// Index `paths` (repo-relative, `/`-separated). A path that gives no key (not markdown, or a
    /// name outside the key grammar) can never be cited, so it is not indexed.
    pub fn from_paths<I: IntoIterator<Item = String>>(paths: I) -> KeyIndex {
        let mut by_key: BTreeMap<Key, BTreeSet<String>> = BTreeMap::new();
        for path in paths {
            if let Ok(key) = key_of(&path) {
                by_key.entry(key).or_default().insert(path);
            }
        }
        KeyIndex { by_key }
    }

    /// The paths `key` names.
    pub fn resolve(&self, key: &Key) -> Resolution<'_> {
        match self.by_key.get(key) {
            None => Resolution::None,
            Some(paths) if paths.len() == 1 => {
                Resolution::One(paths.iter().next().expect("one path").as_str())
            }
            Some(paths) => Resolution::Many(paths.iter().map(String::as_str).collect()),
        }
    }
}

/// The repo-relative paths of the markdown files git tracks at `root`, sorted, `/`-separated.
/// Untracked files are not listed. `root` must be the top level of a git checkout: every project
/// has git (operator decision of 2026-11-18), so anything else is an error that says to run
/// `git init`.
pub fn tracked_markdown(root: &Path) -> anyhow::Result<Vec<String>> {
    require_git_top_level(root)?;
    let out = git(root)
        .args(["ls-files", "-z", "--", ":(icase)*.md"])
        .output()
        .map_err(|e| {
            anyhow!(
                "cannot run `git` to list the markdown of `{}`: {e}",
                root.display()
            )
        })?;
    if !out.status.success() {
        bail!(
            "cannot list the tracked markdown of `{}`: {}",
            root.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    // Git lists a path with a merge conflict once per stage. A path that is not UTF-8 cannot
    // spell a key, so it has no place in a key index.
    let paths: BTreeSet<String> = out
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .filter_map(|p| std::str::from_utf8(p).ok())
        .map(str::to_string)
        .collect();
    Ok(paths.into_iter().collect())
}

/// The error for a directory that is not the top of a git checkout.
fn require_git_top_level(root: &Path) -> anyhow::Result<()> {
    let not_git = || {
        anyhow!(
            "`{}` is not the top level of a git repository; the timeline reads tracked files, \
             so run `git init` there (every project has git)",
            root.display()
        )
    };
    let out = git(root)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .map_err(|e| anyhow!("cannot run `git` at `{}`: {e}", root.display()))?;
    if !out.status.success() {
        return Err(not_git());
    }
    let top = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
    match (Path::new(&top).canonicalize(), root.canonicalize()) {
        (Ok(top), Ok(root_real)) if top == root_real => Ok(()),
        _ => Err(not_git()),
    }
}

/// One parsed document of the set.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub key: Key,
    pub rel_path: String,
    /// Where the file sits under `docs/trackers/<lifecycle>/`; `None` for any other file.
    pub placement: Option<Placement>,
    /// `Some` only when the frontmatter parses as an entry.
    pub meta: Option<EntryMeta>,
    /// Every `File` or `Entry` citation on a label line.
    pub relations: Vec<Relation>,
    /// The frontmatter `closed` date of any document.
    pub closed: Option<NaiveDate>,
}

/// The documents a box's decisions need, and the index that resolves keys over the whole
/// repository (or, for [`DocSet::from_texts`], over exactly the given paths).
#[derive(Clone, Debug, PartialEq)]
pub struct DocSet {
    /// Keyed by `rel_path`.
    pub docs: BTreeMap<String, Doc>,
    pub index: KeyIndex,
}

impl DocSet {
    /// The document `key` names. `Err` unless the key names exactly one path and that document is
    /// in the set. The error is what the index says: `One` means the key is unique but its file
    /// was not loaded.
    pub fn doc_of(&self, key: &Key) -> Result<&Doc, Resolution<'_>> {
        match self.index.resolve(key) {
            Resolution::One(path) => self.docs.get(path).ok_or(Resolution::One(path)),
            other => Err(other),
        }
    }

    /// Whether `doc` is an entry of kind `decision`.
    pub fn is_decision(doc: &Doc) -> bool {
        doc.meta
            .as_ref()
            .is_some_and(|m| m.entry_kind == DECISION_KIND)
    }

    /// The set of `docs` (repo-relative path and file text), parsed exactly as [`load_for_box`]
    /// parses what it reads. The index holds exactly these paths.
    pub fn from_texts<I: IntoIterator<Item = (String, String)>>(docs: I) -> DocSet {
        let mut parsed = BTreeMap::new();
        let mut paths = Vec::new();
        for (rel_path, text) in docs {
            if let Some(doc) = parse_doc(&rel_path, &text) {
                parsed.insert(rel_path.clone(), doc);
            }
            paths.push(rel_path);
        }
        DocSet {
            docs: parsed,
            index: KeyIndex::from_paths(paths),
        }
    }
}

/// Parse one document. `None` when its path gives no key. A frontmatter block that does not
/// parse leaves `meta` and `closed` empty; the relations come from the body either way.
fn parse_doc(rel_path: &str, text: &str) -> Option<Doc> {
    let key = key_of(rel_path).ok()?;
    let (meta, closed) = match frontmatter::parse(text) {
        Ok((Some(fm), _)) => (parse_entry(&fm).ok(), closed_of(&fm)),
        _ => (None, None),
    };
    Some(Doc {
        key,
        rel_path: rel_path.to_string(),
        placement: place(rel_path).and_then(Result::ok),
        meta,
        relations: relations(text),
        closed,
    })
}

/// The paths a document's relations cite that name exactly one file. Only a citation with no repo
/// qualifier is followed, as `checks::local_target` does: another repository's document is not
/// in this checkout.
fn cited_paths<'a>(doc: &Doc, index: &'a KeyIndex) -> Vec<&'a str> {
    unique_paths(doc.relations.iter(), index)
}

/// The key a relation cites in this repository: a `File` or `Entry` citation with no repo qualifier.
fn local_key(r: &Relation) -> Option<&Key> {
    match &r.reference {
        Reference::File { repo: None, key }
        | Reference::Entry {
            repo: None, key, ..
        } => Some(key),
        _ => None,
    }
}

/// The paths `relations` cite whose key names exactly one file.
fn unique_paths<'a, 'r>(
    relations: impl Iterator<Item = &'r Relation>,
    index: &'a KeyIndex,
) -> Vec<&'a str> {
    relations
        .filter_map(local_key)
        .filter_map(|key| match index.resolve(key) {
            Resolution::One(path) => Some(path),
            _ => None,
        })
        .collect()
}

/// The paths a document's `**Superseded by:**` lines name that resolve to exactly one file.
fn successor_paths<'a>(doc: &Doc, index: &'a KeyIndex) -> Vec<&'a str> {
    unique_paths(
        doc.relations
            .iter()
            .filter(|r| r.label.eq_ignore_ascii_case(SUPERSEDED_BY)),
        index,
    )
}

/// Read and parse `paths` not yet in `docs`. A tracked file that is gone from the disk (deleted,
/// not yet staged) is left out; any other failed read is an error naming the file.
fn load_paths<'p>(
    root: &Path,
    paths: impl IntoIterator<Item = &'p str>,
    docs: &mut BTreeMap<String, Doc>,
) -> anyhow::Result<()> {
    let door = read_door::for_project(root);
    for rel_path in paths {
        if docs.contains_key(rel_path) {
            continue;
        }
        let text = match door.text(&root.join(rel_path)) {
            Ok(text) => text,
            Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => bail!("cannot read `{rel_path}`: {}", e.into_anyhow()),
        };
        if let Some(doc) = parse_doc(rel_path, &text) {
            docs.insert(rel_path.to_string(), doc);
        }
    }
    Ok(())
}

/// Whether `path` lies below the folder `dir` (repo-relative; a trailing `/` is ignored).
fn is_under(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir.trim_end_matches('/'))
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The documents the decisions of the boxes in `box_dirs` need, over the tracked markdown of
/// `root`: every markdown file under each box folder (its `archive/` part included), then every
/// document those cite, then every document the cited decisions cite (one level further), then
/// the successor each loaded document's `**Superseded by:**` line names. A cited key that names
/// two files or none adds no document; the returned index still holds every tracked path, so a
/// reader can say why. Only these files are parsed.
pub fn load_for_box(root: &Path, box_dirs: &[String]) -> anyhow::Result<DocSet> {
    load_with(root, tracked_markdown(root)?, box_dirs)
}

fn load_with(root: &Path, tracked: Vec<String>, box_dirs: &[String]) -> anyhow::Result<DocSet> {
    let box_paths: Vec<&str> = tracked
        .iter()
        .map(String::as_str)
        .filter(|p| box_dirs.iter().any(|d| is_under(p, d)))
        .collect();
    let index = KeyIndex::from_paths(tracked.iter().cloned());
    let mut docs: BTreeMap<String, Doc> = BTreeMap::new();

    // The box itself.
    load_paths(root, box_paths.iter().copied(), &mut docs)?;

    // What the box's documents cite.
    let cited: BTreeSet<&str> = box_paths
        .iter()
        .filter_map(|p| docs.get(*p))
        .flat_map(|d| cited_paths(d, &index))
        .collect();
    load_paths(root, cited.iter().copied(), &mut docs)?;

    // What the cited decisions cite: one level further, and no more.
    let second: BTreeSet<&str> = cited
        .iter()
        .filter_map(|p| docs.get(*p))
        .filter(|d| DocSet::is_decision(d))
        .flat_map(|d| cited_paths(d, &index))
        .collect();
    load_paths(root, second.iter().copied(), &mut docs)?;

    // The successors of everything loaded, following a chain of supersessions to its end.
    loop {
        let successors: BTreeSet<&str> = docs
            .values()
            .flat_map(|d| successor_paths(d, &index))
            .filter(|p| !docs.contains_key(*p))
            .collect();
        let before = docs.len();
        load_paths(root, successors, &mut docs)?;
        if docs.len() == before {
            break;
        }
    }
    Ok(DocSet { docs, index })
}

/// [`load_for_box`] over every collection folder under `docs/trackers/{ledgers,streams,temp}`,
/// archived collections included (a folder is a collection when a tracked file places in it).
pub fn load_all_decision_boxes(root: &Path) -> anyhow::Result<DocSet> {
    let tracked = tracked_markdown(root)?;
    let dirs: BTreeSet<String> = tracked
        .iter()
        .filter(|p| is_under(p, TRACKERS_DIR))
        .filter_map(|p| place(p).and_then(Result::ok))
        .map(|placement| placement.collection_dir)
        .collect();
    let dirs: Vec<String> = dirs.into_iter().collect();
    load_with(root, tracked, &dirs)
}

/// What an anchor's target hashes to in the working tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnchorState {
    Hash(String),
    /// The target cannot be hashed; the text says why.
    Gone(String),
}

/// The hash of `t` in the file as it is on disk now (uncommitted edits included).
pub fn hash_in_worktree(root: &Path, t: &AnchorTarget) -> AnchorState {
    let door = read_door::for_project(root);
    let text = match door.text(&root.join(t.path())) {
        Ok(text) => text,
        Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            return AnchorState::Gone("file is missing".to_string())
        }
        Err(e) => return AnchorState::Gone(format!("file cannot be read: {}", e.into_anyhow())),
    };
    match target_text(&text, t) {
        Ok(cut) => AnchorState::Hash(hash_text(&cut)),
        Err(e) => AnchorState::Gone(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::anchor::{hash_text, target_text, AnchorTarget};
    use crate::librarian::lifecycle::testkit::k;
    use std::path::Path;

    const README: &str = "---\ntitle: L\nentry_kinds: [decision]\nstatuses: {open: open, superseded: terminal}\ninitial_status: open\nreview_every: 30d\n---\n";

    /// A temporary git repository with the machine's git configuration shut out (this machine
    /// signs commits).
    struct Repo(tempfile::TempDir);

    impl Repo {
        fn new() -> Repo {
            let repo = Repo(tempfile::tempdir().unwrap());
            repo.git(&["init", "-q"]);
            repo
        }
        fn root(&self) -> &Path {
            self.0.path()
        }
        fn git(&self, args: &[&str]) {
            let mut cmd = crate::librarian::lifecycle::scan::git(self.root());
            let out = cmd
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        fn write(&self, rel: &str, text: &str) {
            let p = self.root().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        /// Write and `git add`.
        fn track(&self, rel: &str, text: &str) {
            self.write(rel, text);
            self.git(&["add", "--", rel]);
        }
    }

    /// A decision entry whose body is `body`.
    fn decision(extra: &str, body: &str) -> String {
        format!(
            "---\nentry_kind: decision\ntitle: t\nstatus: open\nstatus_since: 2026-10-01\ncreated: 2026-10-01\n{extra}---\n{body}"
        )
    }

    fn paths(set: &DocSet) -> Vec<&str> {
        set.docs.keys().map(String::as_str).collect()
    }

    #[test]
    fn a_key_with_two_files_resolves_to_many_and_a_unique_key_to_one() {
        let ix = KeyIndex::from_paths([
            "docs/a/x.md".to_string(),
            "docs/b/x.md".to_string(),
            "docs/c/y.md".to_string(),
        ]);
        assert!(matches!(ix.resolve(&k("x")), Resolution::Many(v) if v.len() == 2));
        assert!(matches!(
            ix.resolve(&k("y")),
            Resolution::One("docs/c/y.md")
        ));
        assert!(matches!(ix.resolve(&k("z")), Resolution::None));
    }

    #[test]
    fn load_for_box_follows_a_citation_into_another_box_and_one_level_further() {
        let r = Repo::new();
        r.track("docs/trackers/ledgers/l/readme.md", README);
        r.track(
            "docs/trackers/ledgers/l/a.md",
            &decision("", "**Rests on:** [[b]]\n"),
        );
        r.track("docs/trackers/streams/s/readme.md", README);
        r.track(
            "docs/trackers/streams/s/b.md",
            &decision("", "**Rests on:** [[c]]\n"),
        );
        r.track("docs/trackers/ledgers/m/readme.md", README);
        r.track(
            "docs/trackers/ledgers/m/c.md",
            &decision("", "**Rests on:** [[d]]\n"),
        );
        r.track("docs/trackers/ledgers/m/d.md", &decision("", "end\n"));
        let set = load_for_box(r.root(), &["docs/trackers/ledgers/l".to_string()]).unwrap();
        assert_eq!(
            paths(&set),
            [
                "docs/trackers/ledgers/l/a.md",
                "docs/trackers/ledgers/l/readme.md",
                "docs/trackers/ledgers/m/c.md",
                "docs/trackers/streams/s/b.md",
            ]
        );
        // The index still covers every tracked file, so a reader can name a cited key that was
        // not parsed.
        assert!(matches!(
            set.index.resolve(&k("d")),
            Resolution::One("docs/trackers/ledgers/m/d.md")
        ));
        let a = set.doc_of(&k("a")).unwrap();
        assert!(DocSet::is_decision(a));
        assert_eq!(a.relations.len(), 1);
        assert!(set.doc_of(&k("b")).is_ok());
        // `d` is unique but was not loaded: the error carries what the index says.
        assert!(matches!(set.doc_of(&k("d")), Err(Resolution::One(_))));
        assert!(matches!(set.doc_of(&k("zz")), Err(Resolution::None)));
    }

    #[test]
    fn the_archive_part_of_a_box_is_loaded_and_a_cited_non_decision_is_not_followed() {
        let r = Repo::new();
        r.track("docs/trackers/ledgers/l/readme.md", README);
        r.track(
            "docs/trackers/ledgers/l/archive/2026-10-01-old.md",
            &decision("closed: 2026-10-02\n", "**Rests on:** [[note]]\n"),
        );
        // A plain document cited by a decision is loaded; what it cites is a level too far.
        r.track("docs/research/note.md", "**Rests on:** [[far]]\n");
        r.track("docs/research/far.md", "x\n");
        let set = load_for_box(r.root(), &["docs/trackers/ledgers/l".to_string()]).unwrap();
        assert_eq!(
            paths(&set),
            [
                "docs/research/note.md",
                "docs/trackers/ledgers/l/archive/2026-10-01-old.md",
                "docs/trackers/ledgers/l/readme.md",
            ]
        );
        let old = set.doc_of(&k("2026-10-01-old")).unwrap();
        assert_eq!(
            old.closed,
            Some(crate::librarian::lifecycle::testkit::d("2026-10-02"))
        );
        assert!(old.placement.as_ref().is_some_and(|p| p.archived));
        let note = set.doc_of(&k("note")).unwrap();
        assert!(note.meta.is_none() && note.placement.is_none() && !DocSet::is_decision(note));
    }

    #[test]
    fn a_cited_key_with_two_files_or_none_adds_no_document() {
        let r = Repo::new();
        r.track("docs/trackers/ledgers/l/readme.md", README);
        r.track(
            "docs/trackers/ledgers/l/a.md",
            &decision("", "**Rests on:** [[twin]] [[ghost]]\n"),
        );
        r.track("docs/one/twin.md", "x\n");
        r.track("docs/two/twin.md", "x\n");
        let set = load_for_box(r.root(), &["docs/trackers/ledgers/l".to_string()]).unwrap();
        assert_eq!(
            paths(&set),
            [
                "docs/trackers/ledgers/l/a.md",
                "docs/trackers/ledgers/l/readme.md"
            ]
        );
        assert!(matches!(set.index.resolve(&k("twin")), Resolution::Many(v) if v.len() == 2));
        assert!(matches!(set.doc_of(&k("twin")), Err(Resolution::Many(_))));
        assert!(matches!(set.index.resolve(&k("ghost")), Resolution::None));
    }

    #[test]
    fn the_successor_named_by_a_superseded_by_line_is_loaded() {
        let r = Repo::new();
        r.track("docs/trackers/ledgers/l/readme.md", README);
        // `old` is in the box; its successor sits in another box and cites nothing.
        r.track(
            "docs/trackers/ledgers/l/old.md",
            &decision("", "## Closed\n\n**Superseded by:** [[new]]\n"),
        );
        r.track("docs/trackers/ledgers/m/readme.md", README);
        r.track(
            "docs/trackers/ledgers/m/new.md",
            &decision("", "**Supersedes:** [[old]]\n"),
        );
        let set = load_for_box(r.root(), &["docs/trackers/ledgers/l".to_string()]).unwrap();
        assert!(set.doc_of(&k("new")).is_ok(), "{:?}", paths(&set));
    }

    #[test]
    fn an_untracked_markdown_file_is_not_in_the_index() {
        let r = Repo::new();
        r.track("docs/trackers/ledgers/l/readme.md", README);
        r.write("docs/trackers/ledgers/l/loose.md", &decision("", "x\n"));
        let tracked = tracked_markdown(r.root()).unwrap();
        assert_eq!(tracked, ["docs/trackers/ledgers/l/readme.md"]);
        let ix = KeyIndex::from_paths(tracked);
        assert!(matches!(ix.resolve(&k("loose")), Resolution::None));
        let set = load_for_box(r.root(), &["docs/trackers/ledgers/l".to_string()]).unwrap();
        assert_eq!(paths(&set), ["docs/trackers/ledgers/l/readme.md"]);
    }

    #[test]
    fn load_all_decision_boxes_reads_every_collection_folder_and_its_archive() {
        let r = Repo::new();
        r.track("docs/trackers/ledgers/l/readme.md", README);
        r.track("docs/trackers/ledgers/l/a.md", &decision("", "x\n"));
        r.track("docs/trackers/streams/s/readme.md", README);
        r.track(
            "docs/trackers/streams/s/archive/2026-10-01-b.md",
            &decision("", "x\n"),
        );
        r.track("docs/trackers/streams/archive/gone/readme.md", README);
        r.track("docs/trackers/temp/t/readme.md", README);
        r.track("docs/elsewhere/notes.md", "x\n");
        let set = load_all_decision_boxes(r.root()).unwrap();
        assert_eq!(
            paths(&set),
            [
                "docs/trackers/ledgers/l/a.md",
                "docs/trackers/ledgers/l/readme.md",
                "docs/trackers/streams/archive/gone/readme.md",
                "docs/trackers/streams/s/archive/2026-10-01-b.md",
                "docs/trackers/streams/s/readme.md",
                "docs/trackers/temp/t/readme.md",
            ]
        );
    }

    #[test]
    fn from_texts_parses_like_load_for_box_and_indexes_exactly_those_paths() {
        let text = decision("closed: 2026-10-05\n", "**Rests on:** [[b]]\n");
        let set = DocSet::from_texts([
            ("docs/trackers/ledgers/l/a.md".to_string(), text.clone()),
            (
                "docs/trackers/ledgers/l/b.md".to_string(),
                decision("", "x\n"),
            ),
        ]);
        assert_eq!(
            paths(&set),
            [
                "docs/trackers/ledgers/l/a.md",
                "docs/trackers/ledgers/l/b.md"
            ]
        );
        let a = set.doc_of(&k("a")).unwrap();
        assert_eq!(a.rel_path, "docs/trackers/ledgers/l/a.md");
        assert_eq!(a.key, k("a"));
        assert!(DocSet::is_decision(a));
        assert_eq!(a.relations.len(), 1);
        assert_eq!(
            a.closed,
            Some(crate::librarian::lifecycle::testkit::d("2026-10-05"))
        );
        assert!(a.placement.as_ref().is_some_and(|p| p.collection == k("l")));
        assert!(matches!(
            set.index.resolve(&k("b")),
            Resolution::One("docs/trackers/ledgers/l/b.md")
        ));
        assert!(matches!(set.index.resolve(&k("c")), Resolution::None));
        // The same text through the loader gives the same `Doc`.
        let r = Repo::new();
        r.track("docs/trackers/ledgers/l/a.md", &text);
        r.track("docs/trackers/ledgers/l/b.md", &decision("", "x\n"));
        let loaded = load_for_box(r.root(), &["docs/trackers/ledgers/l".to_string()]).unwrap();
        assert_eq!(loaded.docs["docs/trackers/ledgers/l/a.md"], *a);
    }

    #[test]
    fn hash_in_worktree_reads_the_uncommitted_text() {
        let r = Repo::new();
        r.track("src/f.txt", "one\ntwo\n");
        r.git(&["commit", "-q", "-m", "c"]);
        let t = AnchorTarget::File {
            path: "src/f.txt".to_string(),
        };
        let committed = hash_text(&target_text("one\ntwo\n", &t).unwrap());
        assert_eq!(
            hash_in_worktree(r.root(), &t),
            AnchorState::Hash(committed.clone())
        );
        r.write("src/f.txt", "one\nthree\n");
        let edited = hash_in_worktree(r.root(), &t);
        assert_eq!(
            edited,
            AnchorState::Hash(hash_text(&target_text("one\nthree\n", &t).unwrap()))
        );
        assert_ne!(edited, AnchorState::Hash(committed));
    }

    #[test]
    fn hash_in_worktree_names_a_missing_file_and_an_unhashable_target() {
        let r = Repo::new();
        let gone = AnchorTarget::File {
            path: "src/none.txt".to_string(),
        };
        assert_eq!(
            hash_in_worktree(r.root(), &gone),
            AnchorState::Gone("file is missing".to_string())
        );
        r.write("src/g.txt", "x\n");
        let bad = AnchorTarget::Heading {
            path: "src/g.txt".to_string(),
            heading: "# Nope".to_string(),
        };
        let expected = target_text("x\n", &bad).unwrap_err().to_string();
        assert_eq!(
            hash_in_worktree(r.root(), &bad),
            AnchorState::Gone(expected)
        );
    }

    #[test]
    fn a_root_without_git_names_git_init() {
        let dir = tempfile::tempdir().unwrap();
        let err = tracked_markdown(dir.path()).unwrap_err().to_string();
        assert!(err.contains("git init"), "{err}");
        let err = load_for_box(dir.path(), &[]).unwrap_err().to_string();
        assert!(err.contains("git init"), "{err}");
    }

    /// An instrument, not a check: what the reader costs on this repository (run it in release).
    /// Prints the tracked markdown count, the milliseconds for the listing plus the key index, and
    /// the milliseconds for `load_all_decision_boxes`.
    #[test]
    #[ignore]
    fn measure_load_all_decision_boxes_on_this_repository() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let start = std::time::Instant::now();
        let tracked = tracked_markdown(root).unwrap();
        let count = tracked.len();
        let index = KeyIndex::from_paths(tracked);
        let index_ms = start.elapsed().as_millis();
        drop(index);
        assert!(count > 0, "the instrument measured an empty repository");
        let start = std::time::Instant::now();
        let set = load_all_decision_boxes(root).unwrap();
        let load_ms = start.elapsed().as_millis();
        println!("tracked markdown files: {count}");
        println!("tracked_markdown + KeyIndex: {index_ms} ms");
        println!(
            "load_all_decision_boxes: {load_ms} ms ({} documents parsed)",
            set.docs.len()
        );
    }
}
