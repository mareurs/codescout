//! The key index and the decision document set: the I/O layer of the box timeline.
//!
//! A decision cites other documents with label lines such as `**Rests on:** [[key]]`, and the
//! cited document may sit in another box. This module finds the file a key names and parses only
//! the files a box's decisions need, never the whole tree:
//!
//! - [`repo_markdown`] lists the repository's markdown the way the lifecycle scan does: tracked
//!   files and untracked files git does not ignore, because a new decision is the record before
//!   anyone commits it (git, not a directory walk).
//! - [`KeyIndex`] maps each key to the paths that spell it; only a key with exactly one path is
//!   a citation that can be followed.
//! - [`load_for_box`] reads the box's own documents, then every document they cite, then the
//!   documents the cited decisions cite, then the successor each `**Superseded by:**` line names.
//! - [`DocSet::from_texts`] builds the same set from in-memory texts, with one shared parser.
//!
//! Every file read goes through the read door (`read_door`).

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::time::SystemTime;

use anyhow::{anyhow, bail};
use chrono::NaiveDate;

use super::anchor_cache::{
    default_cache_path, target_cache_key, AnchorHashCache, CachedCut, FileStamp, StampLookup,
};

use crate::librarian::identity::key::{key_of, Key};
use crate::librarian::kg::ontology::{classify_relation_label, RelationDirection};
use crate::librarian::kg::repo_graph::RepoGraph;
use crate::librarian::lifecycle::anchor::document::read_doc_anchors;
use crate::librarian::lifecycle::anchor::{hash_text, Anchor, AnchorTarget, Source};
use crate::librarian::lifecycle::box_folder::{is_dangling_entry, DANGLING_SYMLINK};
use crate::librarian::lifecycle::checks::local_target;
use crate::librarian::lifecycle::collection::LoadedCollection;
use crate::librarian::lifecycle::entry::{parse_entry, EntryMeta};
use crate::librarian::lifecycle::layout::{place, Placement, Role, BOXES_DIR};
use crate::librarian::lifecycle::relations::{relations_outside_events, Relation};
use crate::librarian::lifecycle::scan::{
    git, is_tracker_file, portable_reason, require_top_level, GitFor,
};
use crate::librarian::lifecycle::tree::{closed_of, EntryNode};
use crate::librarian::read_door::{self, ReadDoor, ReadError};
use crate::markdown::frontmatter;

/// The `entry_kind` of a decision.
pub const DECISION_KIND: &str = "decision";
/// The label of the line that names the document that replaced this one (compared without case,
/// as `relations::is_backward` compares labels).
pub(super) const SUPERSEDED_BY: &str = "Superseded by";

/// The line that closes a decision in favor of `new_key`: the label [`SUPERSEDED_BY`] as the loader
/// parses it, so the writer and the reader of the line cannot drift apart.
pub fn superseded_by_line(new_key: &str) -> String {
    format!("**{SUPERSEDED_BY}:** [[{new_key}]]")
}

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

/// Whether `path` is absent from disk (`NotFound`, including a dangling symlink). Any other error
/// (such as permission denied) is not treated as missing so an unreadable file stays in the index.
pub(crate) fn is_missing_on_disk(path: &Path) -> bool {
    matches!(
        std::fs::metadata(path),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    )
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

    /// Drop paths that `is_missing` reports gone from every key that currently names two or more
    /// paths. A key whose paths are all gone is removed so it resolves to [`Resolution::None`];
    /// one with a single survivor resolves to [`Resolution::One`].
    ///
    /// Single-path keys are left untouched: the loader discovers a missing unique file if and when
    /// it tries to read it, avoiding a `stat` per file across the whole repository.
    pub fn prune_missing_many(&mut self, mut is_missing: impl FnMut(&str) -> bool) {
        self.by_key.retain(|_, paths| {
            if paths.len() > 1 {
                paths.retain(|p| !is_missing(p));
            }
            !paths.is_empty()
        });
    }

    /// The paths `key` names.
    pub fn resolve(&self, key: &Key) -> Resolution<'_> {
        match self.by_key.get(key) {
            None => Resolution::None,
            Some(paths) if paths.is_empty() => Resolution::None,
            Some(paths) if paths.len() == 1 => {
                Resolution::One(paths.iter().next().expect("one path").as_str())
            }
            Some(paths) => Resolution::Many(paths.iter().map(String::as_str).collect()),
        }
    }
}

/// The repo-relative paths of the markdown files of the checkout at `root`, sorted and
/// `/`-separated: tracked files and untracked files git does not ignore (`ls-files --cached
/// --others --exclude-standard`, as the lifecycle scan lists them), so a decision written but not
/// yet committed is in the index. A path git lists twice (a merge conflict lists one per stage; a
/// file deleted from disk is still listed as tracked) appears once. A path that is not UTF-8 is
/// dropped: git lists it, but it cannot spell a key. `root` must be the top level of a git
/// checkout: every project has git (operator decision of 2026-11-18), so a directory with no
/// repository is an error that says to run `git init`; a subfolder of a repository is an error
/// that says it is not the top level.
pub fn repo_markdown(root: &Path) -> anyhow::Result<Vec<String>> {
    repo_markdown_with(root, &git)
}

fn repo_markdown_with(root: &Path, git_for: GitFor) -> anyhow::Result<Vec<String>> {
    // Git's messages are read to tell "no repository" from every other failure, so they are
    // asked for in the C locale.
    let c_locale = |dir: &Path| -> Command {
        let mut cmd = git_for(dir);
        cmd.env("LC_ALL", "C");
        cmd
    };
    if let Err(e) = require_top_level(root, &c_locale) {
        if e.to_string().contains("not a git repository") {
            bail!(
                "this directory is not a git repository; the timeline reads the files git lists, \
                 so run `git init` at the project root (every project has git)"
            );
        }
        return Err(e);
    }
    let out = c_locale(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
            "--",
            ":(icase)*.md",
        ])
        .output()
        .map_err(|e| anyhow!("cannot run `git` to list the markdown files: {e}"))?;
    if !out.status.success() {
        bail!(
            "cannot list the markdown files: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let paths: BTreeSet<String> = out
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .filter_map(|p| std::str::from_utf8(p).ok())
        .filter(|p| !crate::librarian::lifecycle::layout::is_box_support_path(p))
        .map(str::to_string)
        .collect();
    Ok(paths.into_iter().collect())
}

/// One parsed document of the set.
#[derive(Clone, Debug, PartialEq)]
pub struct Doc {
    pub key: Key,
    pub rel_path: String,
    /// Where the file sits under `docs/boxes/<box>/<collection>/`; `None` for any other file.
    pub placement: Option<Placement>,
    /// `Some` only when the frontmatter parses as an entry. A document whose frontmatter is
    /// broken therefore reads as a non-decision; box `check` is what reports it.
    pub meta: Option<EntryMeta>,
    /// Standalone frontmatter anchors for non-entry documents (such as specs and plans).
    pub doc_anchors: Vec<Anchor>,
    /// Whether a standalone non-entry document is live (`status` not in `ENDED_STATUSES`).
    pub doc_live: bool,
    /// Every `File` or `Entry` citation on a label line.
    pub relations: Vec<Relation>,
    /// The frontmatter `closed` date of any document.
    pub closed: Option<NaiveDate>,
}

/// The documents a box's decisions need, and the index that resolves keys over the repository's
/// markdown (or, for [`DocSet::from_texts`], over exactly the given paths).
#[derive(Clone, Debug, PartialEq)]
pub struct DocSet {
    /// Keyed by `rel_path`.
    pub docs: BTreeMap<String, Doc>,
    /// Every path of the listing except the files that were gone from the disk when the loader
    /// went to read them or checked a shared key.
    pub index: KeyIndex,
    /// Files outside `docs/boxes` that were cited but could not be read (not UTF-8, a symlink
    /// out of the repository, deny-listed): repo-relative path to the reason, which names no
    /// machine path.
    pub unreadable: BTreeMap<String, String>,
    /// The entry files of the loaded documents that do not parse as an entry, by the rule of
    /// `CollectionNode::unparsed`. None of them is a decision to a reader of `docs`, so an answer
    /// that lists decisions names them.
    pub unparsed: BTreeSet<String>,
    /// The entry files that are a symlink to nothing: path to the reason. An entry file that cannot
    /// be read for any other reason fails the load.
    pub unread: BTreeMap<String, String>,
}

impl DocSet {
    /// The document `key` names. `Err` unless the key names exactly one path and that document is
    /// in the set. The error is what the index says: `One` means the key is unique but its file
    /// was not loaded (beyond the loader's depth, or unreadable, see [`DocSet::unreadable`]);
    /// `None` also covers a file that was gone from the disk.
    pub fn doc_of(&self, key: &Key) -> Result<&Doc, Resolution<'_>> {
        match self.index.resolve(key) {
            Resolution::One(path) => self.docs.get(path).ok_or(Resolution::One(path)),
            other => Err(other),
        }
    }

    /// The document a supersession chain follows for `key`: the document of [`DocSet::doc_of`] when
    /// the key names one document, and when other files (a plan, a spec) share the key's stem, the
    /// one decision among the loaded documents it names. `None` when the key names no loaded
    /// document, or when it names several decisions or none of them. A reader of a supersession
    /// chain needs this, because a decision is often named like the plan it carries out, and a
    /// refusal of the shared key would end the walk as a dangling link does.
    pub fn decision_of(&self, key: &Key) -> Option<&Doc> {
        match self.index.resolve(key) {
            Resolution::One(path) => self.docs.get(path),
            Resolution::Many(paths) => {
                let mut decisions = paths
                    .into_iter()
                    .filter_map(|path| self.docs.get(path))
                    .filter(|doc| DocSet::is_decision(doc));
                let first = decisions.next()?;
                decisions.next().is_none().then_some(first)
            }
            Resolution::None => None,
        }
    }

    /// Why the file at `path` could not be read, when the loader tried and failed.
    pub fn unreadable(&self, path: &str) -> Option<&str> {
        self.unreadable.get(path).map(String::as_str)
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
        let mut unparsed = BTreeSet::new();
        for (rel_path, text) in docs {
            let doc = parse_doc(&rel_path, &text);
            if is_unparsed_entry(&rel_path, doc.as_ref()) {
                unparsed.insert(rel_path.clone());
            }
            if let Some(doc) = doc {
                parsed.insert(rel_path.clone(), doc);
            }
            paths.push(rel_path);
        }
        DocSet {
            docs: parsed,
            index: KeyIndex::from_paths(paths),
            unreadable: BTreeMap::new(),
            unparsed,
            unread: BTreeMap::new(),
        }
    }
}

/// Parse one document. `None` when its path gives no key. A frontmatter block that does not
/// parse leaves `meta` and `closed` empty (the document reads as a non-decision; box `check`
/// reports the broken block); the relations come from the body either way.
fn parse_doc(rel_path: &str, text: &str) -> Option<Doc> {
    let key = key_of(rel_path).ok()?;
    let (meta, closed) = match frontmatter::parse(text) {
        Ok((Some(fm), _)) => (parse_entry(&fm).ok(), closed_of(&fm)),
        _ => (None, None),
    };
    let standalone = if meta.is_none() {
        read_doc_anchors(text)
    } else {
        Default::default()
    };
    Some(Doc {
        key,
        rel_path: rel_path.to_string(),
        placement: place(rel_path).and_then(Result::ok),
        doc_live: meta.is_some() || standalone.live,
        doc_anchors: standalone.anchors,
        meta,
        relations: relations_outside_events(text),
        closed,
    })
}

/// The document of an entry that a collection load parsed: what [`parse_doc`] gives for its text.
fn doc_of_entry(entry: &EntryNode) -> Doc {
    Doc {
        key: entry.key.clone(),
        rel_path: entry.rel_path.clone(),
        placement: place(&entry.rel_path).and_then(Result::ok),
        doc_live: true,
        doc_anchors: Vec::new(),
        meta: Some(entry.meta.clone()),
        relations: entry.relations.clone(),
        closed: entry.closed,
    }
}

/// Whether the file `rel_path`, parsed as `doc`, sits where an entry sits and is none.
fn is_unparsed_entry(rel_path: &str, doc: Option<&Doc>) -> bool {
    doc.is_none_or(|d| d.meta.is_none()) && is_entry_path(rel_path)
}

/// Whether `rel_path` is the place of an entry file of a collection.
fn is_entry_path(rel_path: &str) -> bool {
    place(rel_path).is_some_and(|p| p.is_ok_and(|p| p.role == Role::Entry))
}

/// The paths a document's relations cite that name exactly one file, and every file of a key
/// that a `**Supersedes:**` line names (the decision it replaces may share its stem with a plan;
/// the reader of the line picks the decision, [`DocSet::decision_of`]). Only a citation with no
/// repo qualifier is followed (`checks::local_target`): another repository's document is not in
/// this checkout.
fn cited_paths<'a>(doc: &Doc, index: &'a KeyIndex) -> Vec<&'a str> {
    followed_paths(doc.relations.iter(), index, |r| {
        r.label.eq_ignore_ascii_case(super::SUPERSEDES)
    })
}

/// The paths `relations` cite whose key names exactly one file; for a relation `takes_all` accepts,
/// every file of a key that several files share.
fn followed_paths<'a, 'r>(
    relations: impl Iterator<Item = &'r Relation>,
    index: &'a KeyIndex,
    takes_all: impl Fn(&Relation) -> bool,
) -> Vec<&'a str> {
    relations
        .filter_map(|r| Some((r, local_target(r)?)))
        .flat_map(|(r, key)| match index.resolve(key) {
            Resolution::One(path) => vec![path],
            Resolution::Many(paths) if takes_all(r) => paths,
            Resolution::Many(_) | Resolution::None => Vec::new(),
        })
        .collect()
}

/// The paths a document's `**Superseded by:**` lines name. A key that several files share (a
/// decision and a plan with one stem) names all of them: the reader of the chain picks the
/// decision among them ([`DocSet::decision_of`]), so every one is loaded.
fn successor_paths<'a>(doc: &Doc, index: &'a KeyIndex) -> Vec<&'a str> {
    followed_paths(
        doc.relations
            .iter()
            .filter(|r| r.label.eq_ignore_ascii_case(SUPERSEDED_BY)),
        index,
        |_| true,
    )
}

/// Reads and parses files one batch at a time, and remembers what became of each path.
struct Loader<'r> {
    root: &'r Path,
    door: ReadDoor,
    /// The root as the door and the OS may spell it, for `portable_reason`.
    canonical_root: Option<std::path::PathBuf>,
    docs: BTreeMap<String, Doc>,
    /// Listed paths whose file was gone from the disk.
    missing: BTreeSet<String>,
    unreadable: BTreeMap<String, String>,
    unparsed: BTreeSet<String>,
    unread: BTreeMap<String, String>,
    /// Every path already tried, whatever came of it.
    seen: BTreeSet<String>,
    /// Entries the caller has read and parsed, by path: taken in place of a second read.
    known: BTreeMap<&'r str, &'r EntryNode>,
}

impl<'r> Loader<'r> {
    fn new(root: &'r Path) -> Loader<'r> {
        Loader {
            root,
            door: read_door::for_project(root),
            canonical_root: root.canonicalize().ok(),
            docs: BTreeMap::new(),
            missing: BTreeSet::new(),
            unreadable: BTreeMap::new(),
            unparsed: BTreeSet::new(),
            unread: BTreeMap::new(),
            seen: BTreeSet::new(),
            known: BTreeMap::new(),
        }
    }

    /// Read and parse each of `paths` not tried before. A file gone from the disk is noted in
    /// `missing`. Any other failed read is an error when the file is under `docs/boxes` (a box
    /// that cannot be read whole must not be judged), and is noted in `unreadable` otherwise: a
    /// cited document outside the trackers only supplies a citation or a `closed:` date.
    fn load<'p>(&mut self, paths: impl IntoIterator<Item = &'p str>) -> anyhow::Result<()> {
        for rel_path in paths {
            if !self.seen.insert(rel_path.to_string()) {
                continue;
            }
            if let Some(entry) = self.known.get(rel_path) {
                self.docs.insert(rel_path.to_string(), doc_of_entry(entry));
                continue;
            }
            match self.door.text(&self.root.join(rel_path)) {
                Ok(text) => {
                    let doc = parse_doc(rel_path, &text);
                    if is_unparsed_entry(rel_path, doc.as_ref()) {
                        self.unparsed.insert(rel_path.to_string());
                    }
                    if let Some(doc) = doc {
                        self.docs.insert(rel_path.to_string(), doc);
                    }
                }
                Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                    if is_entry_path(rel_path) && is_dangling_entry(&self.root.join(rel_path)) {
                        self.unread
                            .insert(rel_path.to_string(), DANGLING_SYMLINK.to_string());
                    }
                    self.missing.insert(rel_path.to_string());
                }
                Err(e) => {
                    let reason = self.reason(&e, rel_path);
                    if is_tracker_file(rel_path) {
                        bail!(
                            "cannot read tracker file `{rel_path}`: {reason}; \
                             the box cannot be judged without it"
                        );
                    }
                    self.unreadable.insert(rel_path.to_string(), reason);
                }
            }
        }
        Ok(())
    }

    fn reason(&self, e: &ReadError, rel_path: &str) -> String {
        let roots: Vec<&Path> = std::iter::once(self.root)
            .chain(self.canonical_root.as_deref())
            .collect();
        portable_reason(e, &roots, rel_path)
    }

    /// Record any path of a multi-path key in `index` that is gone from disk in `self.missing`,
    /// and drop it from `index`. A path already visited by [`Self::load`] or supplied via
    /// `self.known` is not re-statted.
    fn prune_missing_many(&mut self, index: &mut KeyIndex) {
        index.prune_missing_many(|rel_path| {
            if self.missing.contains(rel_path) {
                return true;
            }
            if self.seen.contains(rel_path) || self.known.contains_key(rel_path) {
                return false;
            }
            let gone = is_missing_on_disk(&self.root.join(rel_path));
            if gone {
                self.missing.insert(rel_path.to_string());
            }
            gone
        });
    }
}

/// Whether `path` lies below the folder `dir` (repo-relative; a trailing `/` is ignored).
fn is_under(path: &str, dir: &str) -> bool {
    path.strip_prefix(dir.trim_end_matches('/'))
        .is_some_and(|rest| rest.starts_with('/'))
}

/// The documents the decisions of the boxes in `box_dirs` need, over the markdown of `root` (see
/// [`repo_markdown`]): every markdown file under each collection folder (archived entries included),
/// then every document those cite, then every document the cited decisions cite (one level
/// further), then the successor each loaded document's `**Superseded by:**` line names. Only a
/// citation with no repo qualifier is followed, and a cited key that names two files or none adds
/// no document (a successor key, and a key a `**Supersedes:**` line names, loads every file that
/// shares it); the returned index holds every listed path whose file exists, so a reader can say
/// why a key did not resolve. Only the files named above are parsed.
pub fn load_for_box(graph: &RepoGraph, box_dirs: &[String]) -> anyhow::Result<DocSet> {
    load_for_box_in(graph, repo_markdown(graph.root())?, box_dirs)
}

/// [`load_for_box`] of the boxes `judged`, for a caller that has loaded collections: an entry of
/// `loaded` is taken as it was parsed there and its file is not read again. `loaded` adds no
/// document to the set; it may hold more boxes than `judged`, whose entries are taken when cited.
pub fn load_for_loaded(
    graph: &RepoGraph,
    judged: &[&LoadedCollection],
    loaded: &[&LoadedCollection],
) -> anyhow::Result<DocSet> {
    let dirs: Vec<String> = judged.iter().map(|l| l.dir.clone()).collect();
    let known = loaded
        .iter()
        .flat_map(|l| &l.node().entries)
        .map(|e| (e.rel_path.as_str(), e))
        .collect();
    load_with(graph, repo_markdown(graph.root())?, &dirs, known)
}

/// [`load_for_box`] over a list of the repository's markdown (see [`repo_markdown`]) that the
/// caller already holds, so a caller that needs the list for more than the load lists it once.
pub fn load_for_box_in(
    graph: &RepoGraph,
    listed: Vec<String>,
    box_dirs: &[String],
) -> anyhow::Result<DocSet> {
    load_with(graph, listed, box_dirs, BTreeMap::new())
}

/// [`load_for_box_in`] with the entries `known` to the caller, by path ([`Loader::known`]).
fn load_with(
    graph: &RepoGraph,
    listed: Vec<String>,
    box_dirs: &[String],
    known: BTreeMap<&str, &EntryNode>,
) -> anyhow::Result<DocSet> {
    let box_paths: Vec<&str> = listed
        .iter()
        .map(String::as_str)
        .filter(|p| box_dirs.iter().any(|d| is_under(p, d)))
        .collect();
    let listed_set: BTreeSet<&str> = listed.iter().map(String::as_str).collect();
    let index_of = |missing: &BTreeSet<String>| {
        KeyIndex::from_paths(listed.iter().filter(|p| !missing.contains(*p)).cloned())
    };
    let mut loader = Loader::new(graph.root());
    loader.known = known;

    // The box itself.
    loader.load(box_paths.iter().copied())?;
    // A file gone from the disk names nothing: box files were tried above, and any multi-path key
    // is checked before following citations so a tracked-but-deleted twin does not mask a
    // surviving file or inflate the document count.
    let mut index = index_of(&loader.missing);
    loader.prune_missing_many(&mut index);

    // Transitive closure over cited documents, incoming inverse/symmetric KG edges, and
    // `**Superseded by:**` chains across any number of hops.
    loop {
        let loaded_keys: BTreeSet<&str> = loader.docs.values().map(|d| d.key.as_str()).collect();
        let incoming: Vec<String> = graph
            .incoming_relations(&listed)
            .iter()
            .filter(|r| loaded_keys.contains(r.target.as_str()))
            .map(|r| r.source.clone())
            .collect();
        let next: BTreeSet<String> = loader
            .docs
            .values()
            .flat_map(|d| {
                cited_paths(d, &index)
                    .into_iter()
                    .chain(successor_paths(d, &index))
                    .map(str::to_owned)
            })
            .chain(
                incoming
                    .into_iter()
                    .filter(|p| listed_set.contains(p.as_str())),
            )
            .filter(|p| !loader.seen.contains(p.as_str()) && !loader.missing.contains(p.as_str()))
            .collect();
        if next.is_empty() {
            break;
        }
        loader.load(next.iter().map(String::as_str))?;
    }

    // A listed file that was gone from the disk names nothing: a key that only it spelled
    // resolves to no document.
    let index = index_of(&loader.missing);
    Ok(DocSet {
        docs: loader.docs,
        index,
        unreadable: loader.unreadable,
        unparsed: loader.unparsed,
        unread: loader.unread,
    })
}

/// [`load_for_box`] over every collection folder under `docs/boxes/<box>/`, ended collections
/// included (a folder is a collection when a listed file places in it).
pub fn load_all_decision_boxes(graph: &RepoGraph) -> anyhow::Result<DocSet> {
    let listed = repo_markdown(graph.root())?;
    let dirs: BTreeSet<String> = listed
        .iter()
        .filter(|p| is_under(p, BOXES_DIR))
        .filter_map(|p| place(p).and_then(Result::ok))
        .map(|placement| placement.collection_dir)
        .collect();
    let dirs: Vec<String> = dirs.into_iter().collect();
    load_for_box_in(graph, listed, &dirs)
}

/// Failure modes of [`load_for_entry_from_conn`]: SQLite errors let the caller fall back to the
/// full `RepoGraph`, whereas an unreadable tracker file produces an empty `suspect` list matching
/// `load_for_box`.
#[derive(Debug)]
pub enum EntryLoadError {
    Sql(rusqlite::Error),
    Io(anyhow::Error),
}

fn forward_foundation_targets(doc: &Doc) -> Vec<&Key> {
    let empty_custom = BTreeSet::new();
    doc.relations
        .iter()
        .filter_map(|r| {
            let target = local_target(r).filter(|k| **k != doc.key)?;
            let res = classify_relation_label(&r.label, &empty_custom)?;
            (res.direction == RelationDirection::Forward
                && matches!(res.canonical_rel.as_str(), "rests_on" | "implements"))
            .then_some(target)
        })
        .collect()
}

/// Load ONLY the single entry `rel_path` and its transitive `rests_on` / `implements` foundation
/// closure (including inverse `Supports` / `Implemented by` edges) using an open `derived.db`
/// connection, without listing all repository markdown or parsing the rest of the entry's box.
/// Every file read still goes through [`Loader`] (`read_door`).
pub fn load_for_entry_from_conn(
    root: &Path,
    conn: &rusqlite::Connection,
    rel_path: &str,
) -> Result<DocSet, EntryLoadError> {
    let mut loader = Loader::new(root);
    loader.load([rel_path]).map_err(EntryLoadError::Io)?;

    // Single scan of `document` keys + `skipped` paths so resolving cited keys never triggers
    // per-key full table scans on `document`.
    let mut paths_by_key: BTreeMap<String, Vec<String>> = BTreeMap::new();
    {
        let mut stmt = conn
            .prepare_cached("SELECT \"key\", rel_path FROM document WHERE \"key\" IS NOT NULL")
            .map_err(EntryLoadError::Sql)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(EntryLoadError::Sql)?;
        for row in rows {
            let (key, path) = row.map_err(EntryLoadError::Sql)?;
            paths_by_key.entry(key).or_default().push(path);
        }
    }
    let skipped_paths: Vec<String> = conn
        .prepare_cached("SELECT rel_path FROM skipped")
        .map_err(EntryLoadError::Sql)?
        .query_map([], |r| r.get(0))
        .map_err(EntryLoadError::Sql)?
        .collect::<rusqlite::Result<_>>()
        .map_err(EntryLoadError::Sql)?;
    for sp in skipped_paths {
        if let Ok(k) = key_of(&sp) {
            paths_by_key
                .entry(k.as_str().to_owned())
                .or_default()
                .push(sp);
        }
    }

    // Inverse foundation edges (`Supports`, `Implemented by`) across the checkout: small set,
    // queried once instead of loading the entire collection or scanning all markdown files.
    let inverse_foundation: Vec<(String, String)> = conn
        .prepare_cached(
            "SELECT DISTINCT src_rel_path, COALESCE(dst_key, target_key) AS target \
             FROM edge \
             WHERE origin IN ('body_rel', 'frontmatter_ref') AND kind != 'malformed' \
               AND (dst_key IS NOT NULL OR (target_key IS NOT NULL AND target_repo IS NULL)) \
               AND direction = 'inverse' \
               AND canonical_rel IN ('rests_on', 'implements')",
        )
        .map_err(EntryLoadError::Sql)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(EntryLoadError::Sql)?
        .collect::<rusqlite::Result<_>>()
        .map_err(EntryLoadError::Sql)?;

    let mut index_paths: BTreeSet<String> = BTreeSet::new();
    index_paths.insert(rel_path.to_owned());
    let mut resolved_keys: BTreeSet<String> = BTreeSet::new();

    loop {
        let mut keys_to_resolve: BTreeSet<String> = BTreeSet::new();
        for doc in loader.docs.values() {
            keys_to_resolve.insert(doc.key.as_str().to_owned());
            for target in forward_foundation_targets(doc) {
                keys_to_resolve.insert(target.as_str().to_owned());
            }
        }
        for k in keys_to_resolve {
            if resolved_keys.insert(k.clone()) {
                if let Some(paths) = paths_by_key.get(&k) {
                    index_paths.extend(paths.iter().cloned());
                }
            }
        }

        let mut index = KeyIndex::from_paths(
            index_paths
                .iter()
                .filter(|p| !loader.missing.contains(*p))
                .cloned(),
        );
        loader.prune_missing_many(&mut index);
        let loaded_keys: BTreeSet<&str> = loader.docs.values().map(|d| d.key.as_str()).collect();

        let mut next: BTreeSet<String> = BTreeSet::new();
        for doc in loader.docs.values() {
            for target in forward_foundation_targets(doc) {
                if let Resolution::One(p) = index.resolve(target) {
                    if !loader.seen.contains(p) {
                        next.insert(p.to_owned());
                    }
                }
            }
        }
        for (src, target) in &inverse_foundation {
            if loaded_keys.contains(target.as_str())
                && !loader.seen.contains(src.as_str())
                && !loader.missing.contains(src.as_str())
            {
                next.insert(src.clone());
                index_paths.insert(src.clone());
            }
        }

        if next.is_empty() {
            break;
        }
        loader
            .load(next.iter().map(String::as_str))
            .map_err(EntryLoadError::Io)?;
    }

    let mut index = KeyIndex::from_paths(
        index_paths
            .iter()
            .filter(|p| !loader.missing.contains(*p))
            .cloned(),
    );
    loader.prune_missing_many(&mut index);
    Ok(DocSet {
        docs: loader.docs,
        index,
        unreadable: loader.unreadable,
        unparsed: loader.unparsed,
        unread: loader.unread,
    })
}

/// What an anchor's target hashes to in the working tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnchorState {
    /// The hash of the target, in a file that equals `HEAD` (or when git cannot say).
    Hash(String),
    /// The hash of the target, in a file that differs from `HEAD` (staged or unstaged edits). The
    /// edit may lie outside the target, so this hash can equal the written one.
    Edited(String),
    /// The target cannot be hashed; the text says why and names no machine path.
    Gone(String),
}

/// The hash of `t` in the file as it is on disk now (uncommitted edits included).
pub fn hash_in_worktree(root: &Path, t: &AnchorTarget) -> AnchorState {
    WorktreeHasher::new(root).hash(t)
}

/// The files, relative to `root`, that differ from `HEAD` in the working tree or the index (one
/// `git diff HEAD` covers both). An empty set when git cannot answer.
fn uncommitted_files(root: &Path) -> BTreeSet<String> {
    let out = git(root)
        .args(["diff", "--name-only", "--no-renames", "--no-ext-diff", "-z"])
        .args(["--relative", "HEAD", "--"])
        .output();
    match out {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect(),
        _ => BTreeSet::new(),
    }
}

#[derive(Clone)]
struct LoadedFile {
    source: Rc<Source>,
    stamp: Option<FileStamp>,
}

/// [`hash_in_worktree`] for many targets of one judgement: the read door is opened once, and each
/// file is read and parsed once however many targets cut text out of it. The files are read as
/// they are on disk when first asked for; a hasher is for one judgement, not a long-lived cache.
///
/// Unchanged regular files may reuse cut hashes from the per-checkout resident anchor cache after
/// passing `stat`, the racy-file guard, and `ReadDoor::refusal`.
pub struct WorktreeHasher<'r> {
    root: &'r Path,
    loader: Loader<'r>,
    files: RefCell<BTreeMap<String, Result<LoadedFile, AnchorState>>>,
    /// The files that differ from `HEAD`, asked of git once, at the first hash.
    uncommitted: OnceCell<BTreeSet<String>>,
    /// Files already cleared by `ReadDoor::refusal` for this hasher's cache hits.
    door_ok: RefCell<BTreeSet<String>>,
    cache_path: Option<PathBuf>,
    cache: RefCell<Option<AnchorHashCache>>,
}

impl<'r> WorktreeHasher<'r> {
    pub fn new(root: &'r Path) -> WorktreeHasher<'r> {
        WorktreeHasher {
            root,
            loader: Loader::new(root),
            files: RefCell::new(BTreeMap::new()),
            uncommitted: OnceCell::new(),
            door_ok: RefCell::new(BTreeSet::new()),
            cache_path: default_cache_path(root),
            cache: RefCell::new(None),
        }
    }

    #[cfg(all(test, unix))]
    pub(crate) fn with_cache_path(root: &'r Path, cache_path: PathBuf) -> WorktreeHasher<'r> {
        WorktreeHasher {
            root,
            loader: Loader::new(root),
            files: RefCell::new(BTreeMap::new()),
            uncommitted: OnceCell::new(),
            door_ok: RefCell::new(BTreeSet::new()),
            cache_path: Some(cache_path),
            cache: RefCell::new(None),
        }
    }

    pub fn hash(&self, t: &AnchorTarget) -> AnchorState {
        let path = t.path();
        if let Some(file) = self.files.borrow().get(path).cloned() {
            return self.hash_loaded(path, t, file);
        }

        let target_key = target_cache_key(t);
        let stamp = if self.cache_path.is_some() {
            match FileStamp::of_regular(&self.root.join(path)) {
                StampLookup::Missing => {
                    let gone = AnchorState::Gone("file is missing".to_string());
                    self.files
                        .borrow_mut()
                        .insert(path.to_string(), Err(gone.clone()));
                    return gone;
                }
                StampLookup::Regular(stamp) => Some(stamp),
                StampLookup::Bypass => None,
            }
        } else {
            None
        };

        if let Some(ref stamp) = stamp {
            let cached = {
                let mut slot = self.cache.borrow_mut();
                let cache = slot.get_or_insert_with(|| {
                    AnchorHashCache::load(self.cache_path.clone(), SystemTime::now())
                });
                cache.get(path, stamp, &target_key)
            };
            if let Some(cut) = cached {
                if self.door_admits(path) {
                    return self.state_of_cut(path, cut);
                }
            }
        }

        let file = self.read(path, stamp);
        self.files
            .borrow_mut()
            .insert(path.to_string(), file.clone());
        self.hash_loaded(path, t, file)
    }

    fn hash_loaded(
        &self,
        path: &str,
        t: &AnchorTarget,
        file: Result<LoadedFile, AnchorState>,
    ) -> AnchorState {
        match file {
            Ok(loaded) => {
                let cut = match loaded.source.cut(t) {
                    Ok(text) => CachedCut::Hash(hash_text(&text)),
                    Err(e) => CachedCut::Gone(e.to_string()),
                };
                if let Some(stamp) = loaded.stamp {
                    let mut slot = self.cache.borrow_mut();
                    let cache = slot.get_or_insert_with(|| {
                        AnchorHashCache::load(self.cache_path.clone(), SystemTime::now())
                    });
                    cache.insert(path, stamp, target_cache_key(t), cut.clone());
                }
                self.state_of_cut(path, cut)
            }
            Err(gone) => gone,
        }
    }

    fn state_of_cut(&self, path: &str, cut: CachedCut) -> AnchorState {
        match cut {
            CachedCut::Hash(h) if self.differs_from_head(path) => AnchorState::Edited(h),
            CachedCut::Hash(h) => AnchorState::Hash(h),
            CachedCut::Gone(why) => AnchorState::Gone(why),
        }
    }

    /// Whether `ReadDoor` admits `path` without reading its bytes. Memoized per file for this
    /// hasher; a refusal returns `false` so the caller falls through to [`Self::read`] and emits
    /// the exact door refusal message.
    fn door_admits(&self, path: &str) -> bool {
        if self.door_ok.borrow().contains(path) {
            return true;
        }
        if self.loader.door.refusal(&self.root.join(path)).is_none() {
            self.door_ok.borrow_mut().insert(path.to_string());
            true
        } else {
            false
        }
    }

    /// Whether the file differs from `HEAD`, in the working tree or the index. When git cannot
    /// answer (no commit yet, not a checkout, `git` missing), no file is said to differ.
    fn differs_from_head(&self, path: &str) -> bool {
        self.uncommitted
            .get_or_init(|| uncommitted_files(self.root))
            .contains(path)
    }

    fn read(&self, path: &str, stamp: Option<FileStamp>) -> Result<LoadedFile, AnchorState> {
        match self.loader.door.text(&self.root.join(path)) {
            Ok(text) => Ok(LoadedFile {
                source: Rc::new(Source::new(&text)),
                stamp,
            }),
            Err(ReadError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(AnchorState::Gone("file is missing".to_string()))
            }
            Err(e) => Err(AnchorState::Gone(format!(
                "file cannot be read: {}",
                self.loader.reason(&e, path)
            ))),
        }
    }
}

impl Drop for WorktreeHasher<'_> {
    fn drop(&mut self) {
        if let Some(cache) = self.cache.get_mut().as_mut() {
            cache.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::librarian::lifecycle::anchor::{hash_text, target_text, AnchorTarget};
    use crate::librarian::lifecycle::testkit::k;
    use std::path::Path;

    const README: &str = "---\ntitle: L\nlifetime: ledger\nentry_kinds: [decision]\nstatuses: {open: open, superseded: terminal}\ninitial_status: open\nreview_every: 30d\n---\n";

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
    fn superseded_by_line_is_what_the_loader_reads_back() {
        for new_key in ["2026-11-10-new", "2026-11-10-a-b-c"] {
            let r = Repo::new();
            r.track("docs/boxes/l/l/readme.md", README);
            let body = format!("{}\n", superseded_by_line(new_key));
            r.track("docs/boxes/l/l/old.md", &decision("", &body));
            let set =
                load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
            let old = set.doc_of(&k("old")).unwrap();
            let found: Vec<_> = old
                .relations
                .iter()
                .filter(|rel| rel.label.eq_ignore_ascii_case(SUPERSEDED_BY))
                .collect();
            assert_eq!(found.len(), 1, "{new_key}: {:?}", old.relations);
            assert!(
                matches!(
                    &found[0].reference,
                    crate::librarian::identity::grammar::Reference::File { key, .. }
                        if *key == k(new_key)
                ),
                "{new_key}: {:?}",
                found[0].reference
            );
        }
    }

    #[test]
    fn load_for_box_in_gives_the_docset_of_load_for_box() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track("docs/boxes/l/l/a.md", &decision("", "x\n"));
        r.track(
            "docs/boxes/l/l/b.md",
            &decision("", "**Rests on:** [[a]]\n"),
        );
        // Written but not added: git lists it, so both paths must load it.
        r.write("docs/boxes/l/l/c.md", &decision("", "untracked\n"));
        let dirs = ["docs/boxes/l/l".to_string()];
        let listed = repo_markdown(r.root()).unwrap();
        assert!(listed.iter().any(|p| p.ends_with("/c.md")), "{listed:?}");
        let via_list = load_for_box_in(&RepoGraph::new(r.root()), listed, &dirs).unwrap();
        let direct = load_for_box(&RepoGraph::new(r.root()), &dirs).unwrap();
        assert_eq!(paths(&via_list), paths(&direct));
        assert_eq!(via_list.docs, direct.docs);
        assert!(paths(&via_list).contains(&"docs/boxes/l/l/c.md"));
    }

    // mutation: take `closed` or `relations` of `doc_of_entry` as empty, or put every known entry in
    // the set (then the uncited `z.md` is in it).
    #[test]
    fn the_docset_of_loaded_boxes_is_the_docset_of_load_for_box() {
        use crate::librarian::lifecycle::collection::load_collection_lenient;
        let r = Repo::new();
        for key in ["l", "s"] {
            r.track(&format!("docs/boxes/{key}/{key}/readme.md"), README);
        }
        let anchor = format!("anchors:\n  - \"src/a.rs sha256:{}\"\n", "0".repeat(64));
        r.track(
            "docs/boxes/l/l/a.md",
            &decision(&anchor, "**Rests on:** [[b]] and [[p]]\n"),
        );
        r.track(
            "docs/boxes/l/l/old.md",
            &decision(
                "archived: 2026-10-03\nclosed: 2026-10-02\n",
                "**Superseded by:** [[a]]\n",
            ),
        );
        r.track(
            "docs/boxes/l/l/broken.md",
            "---\nentry_kind: decision\n---\nx\n",
        );
        r.track(
            "docs/boxes/s/s/b.md",
            &decision("closed: 2026-10-04\n", "x\n"),
        );
        r.track("docs/boxes/s/s/z.md", &decision("", "nobody cites it\n"));
        r.track("docs/p.md", "---\nstatus: active\n---\nA plan.\n");
        let load = |key: &str| load_collection_lenient(r.root(), key).unwrap();
        let (l, s) = (load("l"), load("s"));
        let graph = RepoGraph::new(r.root());

        let read = load_for_box(&graph, std::slice::from_ref(&l.dir)).unwrap();
        assert_eq!(load_for_loaded(&graph, &[&l], &[&l, &s]).unwrap(), read);
        assert_eq!(load_for_loaded(&graph, &[&l], &[&l]).unwrap(), read);
        assert_eq!(
            paths(&read),
            [
                "docs/boxes/l/l/a.md",
                "docs/boxes/l/l/broken.md",
                "docs/boxes/l/l/old.md",
                "docs/boxes/l/l/readme.md",
                "docs/boxes/s/s/b.md",
                "docs/p.md",
            ]
        );
        assert_eq!(
            read.docs["docs/boxes/l/l/old.md"].closed,
            NaiveDate::from_ymd_opt(2026, 10, 2)
        );
        assert_eq!(read.docs["docs/boxes/l/l/a.md"].relations.len(), 2);

        // The entry is the one the caller loaded, of the judged box and of a cited one: its file is
        // not read a second time. mutation: set `known` after the box itself is loaded.
        r.write(
            "docs/boxes/l/l/old.md",
            &decision("closed: 2026-11-11\n", "x\n"),
        );
        r.write(
            "docs/boxes/s/s/b.md",
            &decision("closed: 2026-11-11\n", "x\n"),
        );
        let again = load_for_loaded(&graph, &[&l], &[&l, &s]).unwrap();
        assert_eq!(again.docs, read.docs);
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
    fn load_for_box_follows_citations_transitively_across_any_number_of_hops() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[b]]\n"),
        );
        r.track("docs/boxes/s/s/readme.md", README);
        r.track(
            "docs/boxes/s/s/b.md",
            &decision("", "**Rests on:** [[c]]\n"),
        );
        r.track("docs/boxes/m/m/readme.md", README);
        r.track(
            "docs/boxes/m/m/c.md",
            &decision("", "**Rests on:** [[d]]\n"),
        );
        r.track("docs/boxes/m/m/d.md", &decision("", "end\n"));
        r.track("docs/boxes/m/m/unrelated.md", &decision("", "not cited\n"));
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert_eq!(
            paths(&set),
            [
                "docs/boxes/l/l/a.md",
                "docs/boxes/l/l/readme.md",
                "docs/boxes/m/m/c.md",
                "docs/boxes/m/m/d.md",
                "docs/boxes/s/s/b.md",
            ]
        );
        assert!(matches!(
            set.index.resolve(&k("unrelated")),
            Resolution::One("docs/boxes/m/m/unrelated.md")
        ));
        let a = set.doc_of(&k("a")).unwrap();
        assert!(DocSet::is_decision(a));
        assert_eq!(a.relations.len(), 1);
        assert!(set.doc_of(&k("b")).is_ok());
        assert!(set.doc_of(&k("d")).is_ok());
        // `unrelated` is unique in the index and was never loaded.
        assert!(matches!(
            set.doc_of(&k("unrelated")),
            Err(Resolution::One(_))
        ));
        assert!(matches!(set.doc_of(&k("zz")), Err(Resolution::None)));
    }

    #[test]
    fn an_archived_entry_and_transitive_non_decision_citations_are_loaded() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/2026-10-01-old.md",
            &decision(
                "closed: 2026-10-02\narchived: 2026-10-03\n",
                "**Rests on:** [[note]]\n",
            ),
        );
        r.track("docs/research/note.md", "**Rests on:** [[far]]\n");
        r.track("docs/research/far.md", "x\n");
        r.track("docs/research/untouched.md", "y\n");
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert_eq!(
            paths(&set),
            [
                "docs/boxes/l/l/2026-10-01-old.md",
                "docs/boxes/l/l/readme.md",
                "docs/research/far.md",
                "docs/research/note.md",
            ]
        );
        let old = set.doc_of(&k("2026-10-01-old")).unwrap();
        assert_eq!(
            old.closed,
            Some(crate::librarian::lifecycle::testkit::d("2026-10-02"))
        );
        assert!(old.placement.is_some());
        let note = set.doc_of(&k("note")).unwrap();
        assert!(note.meta.is_none() && note.placement.is_none() && !DocSet::is_decision(note));
    }

    #[test]
    fn a_cited_key_with_two_files_or_none_adds_no_document() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[twin]] [[ghost]]\n"),
        );
        r.track("docs/one/twin.md", "x\n");
        r.track("docs/two/twin.md", "x\n");
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert_eq!(
            paths(&set),
            ["docs/boxes/l/l/a.md", "docs/boxes/l/l/readme.md"]
        );
        assert!(matches!(set.index.resolve(&k("twin")), Resolution::Many(v) if v.len() == 2));
        assert!(matches!(set.doc_of(&k("twin")), Err(Resolution::Many(_))));
        assert!(matches!(set.index.resolve(&k("ghost")), Resolution::None));
    }

    #[test]
    fn the_successor_named_by_a_superseded_by_line_is_loaded() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        // `old` is in the box; its successor sits in another box and cites nothing.
        r.track(
            "docs/boxes/l/l/old.md",
            &decision("", "## Closed\n\n**Superseded by:** [[new]]\n"),
        );
        r.track("docs/boxes/m/m/readme.md", README);
        r.track(
            "docs/boxes/m/m/new.md",
            &decision("", "**Supersedes:** [[old]]\n"),
        );
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert!(set.doc_of(&k("new")).is_ok(), "{:?}", paths(&set));
    }
    #[test]
    fn a_successor_whose_key_is_also_a_plan_stem_is_loaded() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/old.md",
            &decision("", "## Closed\n\n**Superseded by:** [[new]]\n"),
        );
        // The successor sits in another box and a plan file shares its stem.
        r.track("docs/boxes/m/m/readme.md", README);
        r.track(
            "docs/boxes/m/m/new.md",
            &decision("", "**Supersedes:** [[old]]\n"),
        );
        r.track("docs/plans/new.md", "# a plan\n");
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        let held = set.decision_of(&k("new"));
        assert_eq!(
            held.map(|d| d.rel_path.as_str()),
            Some("docs/boxes/m/m/new.md"),
            "{:?}",
            paths(&set)
        );
    }
    #[test]
    fn a_superseded_decision_whose_key_is_also_a_plan_stem_is_loaded() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/new.md",
            &decision("", "**Supersedes:** [[far]]\n"),
        );
        // The decision it replaces sits in another box and a plan file shares its stem.
        r.track("docs/boxes/m/m/readme.md", README);
        r.track("docs/boxes/m/m/far.md", &decision("", ""));
        r.track("docs/plans/far.md", "# a plan\n");
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert_eq!(
            set.decision_of(&k("far")).map(|d| d.rel_path.as_str()),
            Some("docs/boxes/m/m/far.md"),
            "{:?}",
            paths(&set)
        );
    }

    #[test]
    fn an_untracked_markdown_file_that_git_does_not_ignore_is_in_the_index() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.write("docs/boxes/l/l/loose.md", &decision("", "x\n"));
        let listed = repo_markdown(r.root()).unwrap();
        assert_eq!(
            listed,
            ["docs/boxes/l/l/loose.md", "docs/boxes/l/l/readme.md"]
        );
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert!(matches!(
            set.index.resolve(&k("loose")),
            Resolution::One("docs/boxes/l/l/loose.md")
        ));
        assert!(DocSet::is_decision(set.doc_of(&k("loose")).unwrap()));
    }

    #[test]
    fn a_gitignored_markdown_file_is_not_in_the_index() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.write(".gitignore", "ignored.md\n");
        r.write("docs/boxes/l/l/ignored.md", &decision("", "x\n"));
        let listed = repo_markdown(r.root()).unwrap();
        assert_eq!(listed, ["docs/boxes/l/l/readme.md"]);
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert!(matches!(set.index.resolve(&k("ignored")), Resolution::None));
    }

    #[test]
    fn a_cited_file_deleted_from_the_disk_resolves_to_none() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[b]]\n"),
        );
        r.track("docs/boxes/m/m/b.md", &decision("", "x\n"));
        r.git(&["commit", "-q", "-m", "c"]);
        // Still listed by git as tracked, gone from the disk.
        std::fs::remove_file(r.root().join("docs/boxes/m/m/b.md")).unwrap();
        assert!(repo_markdown(r.root())
            .unwrap()
            .contains(&"docs/boxes/m/m/b.md".to_string()));
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert!(set.doc_of(&k("a")).is_ok());
        assert!(matches!(set.doc_of(&k("b")), Err(Resolution::None)));
        assert!(set.unreadable.is_empty());
    }

    // mutation: drop the box's missing files from the index only at the end, after the citations
    // were followed against an index that still held them.
    #[test]
    fn a_key_whose_twin_in_the_box_is_gone_from_the_disk_is_followed_to_the_survivor() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[twin]]\n"),
        );
        r.track("docs/boxes/l/l/twin.md", &decision("", "gone\n"));
        r.track("docs/research/twin.md", "the survivor\n");
        r.git(&["commit", "-q", "-m", "c"]);
        // Still listed by git as tracked, gone from the disk.
        std::fs::remove_file(r.root().join("docs/boxes/l/l/twin.md")).unwrap();
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        let survivor = set.doc_of(&k("twin")).map(|d| d.rel_path.as_str());
        assert_eq!(survivor, Ok("docs/research/twin.md"), "{:?}", paths(&set));
    }

    #[test]
    fn prune_missing_many_resolves_survivor_drops_empty_and_skips_single_path_keys() {
        let mut ix = KeyIndex::from_paths([
            "docs/a/one-gone.md".to_string(),
            "docs/b/one-gone.md".to_string(),
            "docs/a/both-gone.md".to_string(),
            "docs/b/both-gone.md".to_string(),
            "docs/a/three.md".to_string(),
            "docs/b/three.md".to_string(),
            "docs/c/three.md".to_string(),
            "docs/only/unique.md".to_string(),
        ]);
        let mut checked = BTreeSet::new();
        ix.prune_missing_many(|p| {
            checked.insert(p.to_string());
            matches!(
                p,
                "docs/a/one-gone.md"
                    | "docs/a/both-gone.md"
                    | "docs/b/both-gone.md"
                    | "docs/b/three.md"
                    | "docs/only/unique.md"
            )
        });
        assert!(
            !checked.contains("docs/only/unique.md"),
            "single-path keys must not be statted: {checked:?}"
        );
        assert_eq!(
            ix.resolve(&k("one-gone")),
            Resolution::One("docs/b/one-gone.md")
        );
        assert_eq!(ix.resolve(&k("both-gone")), Resolution::None);
        assert_eq!(
            ix.resolve(&k("three")),
            Resolution::Many(vec!["docs/a/three.md", "docs/c/three.md"])
        );
        assert_eq!(
            ix.resolve(&k("unique")),
            Resolution::One("docs/only/unique.md")
        );
    }

    #[test]
    fn a_cited_key_with_two_tracked_files_outside_the_box_follows_the_survivor_when_one_is_deleted()
    {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[twin]]\n"),
        );
        r.track("docs/boxes/m/m/readme.md", README);
        r.track("docs/boxes/m/m/twin.md", &decision("", "deleted\n"));
        r.track("docs/boxes/n/n/readme.md", README);
        r.track(
            "docs/boxes/n/n/twin.md",
            &decision("", "**Rests on:** [[leaf]]\n"),
        );
        r.track("docs/boxes/n/n/leaf.md", &decision("", "transitive\n"));
        r.git(&["commit", "-q", "-m", "c"]);

        // Tracked in box m, removed from disk without staging.
        std::fs::remove_file(r.root().join("docs/boxes/m/m/twin.md")).unwrap();
        let graph = RepoGraph::new(r.root());
        let narrow = load_for_box(&graph, &["docs/boxes/l/l".to_string()]).unwrap();
        let full = load_all_decision_boxes(&graph).unwrap();

        assert_eq!(
            narrow.doc_of(&k("twin")).map(|d| d.rel_path.as_str()),
            Ok("docs/boxes/n/n/twin.md"),
            "{:?}",
            paths(&narrow)
        );
        assert_eq!(
            narrow.index.resolve(&k("twin")),
            full.index.resolve(&k("twin"))
        );
        assert!(
            narrow.doc_of(&k("leaf")).is_ok(),
            "transitive citations of the surviving twin must be loaded: {:?}",
            paths(&narrow)
        );
    }

    #[test]
    fn a_cited_key_with_both_tracked_files_deleted_resolves_to_none_like_full_load() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[twin]]\n"),
        );
        r.track("docs/boxes/m/m/readme.md", README);
        r.track("docs/boxes/m/m/twin.md", &decision("", "gone 1\n"));
        r.track("docs/boxes/n/n/readme.md", README);
        r.track("docs/boxes/n/n/twin.md", &decision("", "gone 2\n"));
        r.git(&["commit", "-q", "-m", "c"]);

        std::fs::remove_file(r.root().join("docs/boxes/m/m/twin.md")).unwrap();
        std::fs::remove_file(r.root().join("docs/boxes/n/n/twin.md")).unwrap();

        let graph = RepoGraph::new(r.root());
        let narrow = load_for_box(&graph, &["docs/boxes/l/l".to_string()]).unwrap();
        let full = load_all_decision_boxes(&graph).unwrap();

        assert_eq!(narrow.index.resolve(&k("twin")), Resolution::None);
        assert_eq!(
            narrow.index.resolve(&k("twin")),
            full.index.resolve(&k("twin"))
        );
        assert!(matches!(narrow.doc_of(&k("twin")), Err(Resolution::None)));
    }

    #[test]
    fn a_cited_key_with_three_tracked_files_and_one_deleted_reports_two_documents() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[trio]]\n"),
        );
        r.track("docs/boxes/m/m/readme.md", README);
        r.track("docs/boxes/m/m/trio.md", &decision("", "gone\n"));
        r.track("docs/boxes/n/n/readme.md", README);
        r.track("docs/boxes/n/n/trio.md", &decision("", "kept 1\n"));
        r.track("docs/boxes/p/p/readme.md", README);
        r.track("docs/boxes/p/p/trio.md", &decision("", "kept 2\n"));
        r.git(&["commit", "-q", "-m", "c"]);

        std::fs::remove_file(r.root().join("docs/boxes/m/m/trio.md")).unwrap();

        let graph = RepoGraph::new(r.root());
        let narrow = load_for_box(&graph, &["docs/boxes/l/l".to_string()]).unwrap();
        let full = load_all_decision_boxes(&graph).unwrap();

        assert_eq!(
            narrow.index.resolve(&k("trio")),
            Resolution::Many(vec!["docs/boxes/n/n/trio.md", "docs/boxes/p/p/trio.md"])
        );
        assert_eq!(
            narrow.index.resolve(&k("trio")),
            full.index.resolve(&k("trio"))
        );
    }

    #[test]
    fn an_unstaged_move_of_a_cited_entry_between_boxes_resolves_to_the_new_path() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[moved]]\n"),
        );
        r.track("docs/boxes/m/m/readme.md", README);
        let moved_text = decision("", "moved body\n");
        r.track("docs/boxes/m/m/moved.md", &moved_text);
        r.track("docs/boxes/n/n/readme.md", README);
        r.git(&["commit", "-q", "-m", "c"]);

        // Unstaged move from box m to box n: old tracked path is gone, new path is untracked.
        std::fs::remove_file(r.root().join("docs/boxes/m/m/moved.md")).unwrap();
        r.write("docs/boxes/n/n/moved.md", &moved_text);

        let graph = RepoGraph::new(r.root());
        let narrow = load_for_box(&graph, &["docs/boxes/l/l".to_string()]).unwrap();
        let full = load_all_decision_boxes(&graph).unwrap();

        assert_eq!(
            narrow.doc_of(&k("moved")).map(|d| d.rel_path.as_str()),
            Ok("docs/boxes/n/n/moved.md")
        );
        assert_eq!(
            narrow.index.resolve(&k("moved")),
            full.index.resolve(&k("moved"))
        );
    }

    #[test]
    fn a_cited_unreadable_file_outside_the_trackers_is_recorded_and_the_load_succeeds() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[bin]]\n"),
        );
        std::fs::create_dir_all(r.root().join("docs/research")).unwrap();
        std::fs::write(r.root().join("docs/research/bin.md"), [0xff, 0xfe, b'x']).unwrap();
        r.git(&["add", "--", "docs/research/bin.md"]);
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert!(set.doc_of(&k("a")).is_ok());
        let reason = set.unreadable("docs/research/bin.md").expect("recorded");
        assert!(!reason.is_empty());
        assert!(
            !reason.contains(r.root().to_str().unwrap()),
            "the reason names a machine path: {reason}"
        );
        assert!(set.unreadable("docs/boxes/l/l/a.md").is_none());
        // Unique, but not loaded.
        assert!(matches!(set.doc_of(&k("bin")), Err(Resolution::One(_))));
        assert!(DocSet::from_texts([]).unreadable.is_empty());
    }

    #[test]
    fn an_unreadable_file_under_the_trackers_fails_the_load_without_a_machine_path() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        std::fs::write(r.root().join("docs/boxes/l/l/bin.md"), [0xff, 0xfe, b'x']).unwrap();
        r.git(&["add", "--", "docs/boxes/l/l/bin.md"]);
        let err = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()])
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("cannot read tracker file `docs/boxes/l/l/bin.md`"),
            "{err}"
        );
        assert!(!err.contains(r.root().to_str().unwrap()), "{err}");
    }

    #[test]
    fn a_repo_qualified_citation_does_not_load_a_local_document_of_the_same_key() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track(
            "docs/boxes/l/l/a.md",
            &decision("", "**Rests on:** [[other-repo/b]]\n"),
        );
        r.track("docs/boxes/m/m/b.md", &decision("", "x\n"));
        let set = load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert_eq!(
            paths(&set),
            ["docs/boxes/l/l/a.md", "docs/boxes/l/l/readme.md"]
        );
    }

    #[test]
    fn a_root_without_git_names_git_init() {
        let dir = tempfile::tempdir().unwrap();
        // A TMPDIR inside a checkout must not change the result: git may not look above the
        // temporary directory.
        let ceiling = dir.path().parent().unwrap().to_path_buf();
        let capped = move |d: &Path| {
            let mut cmd = git(d);
            cmd.env("GIT_CEILING_DIRECTORIES", &ceiling);
            cmd
        };
        let err = repo_markdown_with(dir.path(), &capped)
            .unwrap_err()
            .to_string();
        assert!(err.contains("git init"), "{err}");
        assert!(!err.contains(dir.path().to_str().unwrap()), "{err}");
    }

    #[test]
    fn a_subfolder_of_a_repository_is_not_the_top_level_and_is_not_told_to_git_init() {
        let r = Repo::new();
        r.track("docs/a.md", "x\n");
        let err = repo_markdown(&r.root().join("docs"))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("is not the top level of its git checkout"),
            "{err}"
        );
        assert!(!err.contains("git init"), "{err}");
        let err = load_for_box(&RepoGraph::new(&r.root().join("docs")), &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("is not the top level"), "{err}");
    }

    #[test]
    fn load_all_decision_boxes_reads_every_collection_folder() {
        let r = Repo::new();
        r.track("docs/boxes/l/l/readme.md", README);
        r.track("docs/boxes/l/l/a.md", &decision("", "x\n"));
        r.track("docs/boxes/s/s/readme.md", README);
        r.track("docs/boxes/s/s/2026-10-01-b.md", &decision("", "x\n"));
        // The old layout is not read.
        r.track("docs/trackers/streams/gone/readme.md", README);
        r.track("docs/boxes/t/t/readme.md", README);
        r.track("docs/elsewhere/notes.md", "x\n");
        let set = load_all_decision_boxes(&RepoGraph::new(r.root())).unwrap();
        assert_eq!(
            paths(&set),
            [
                "docs/boxes/l/l/a.md",
                "docs/boxes/l/l/readme.md",
                "docs/boxes/s/s/2026-10-01-b.md",
                "docs/boxes/s/s/readme.md",
                "docs/boxes/t/t/readme.md",
            ]
        );
    }

    #[test]
    fn from_texts_parses_like_load_for_box_and_indexes_exactly_those_paths() {
        let text = decision("closed: 2026-10-05\n", "**Rests on:** [[b]]\n");
        let set = DocSet::from_texts([
            ("docs/boxes/l/l/a.md".to_string(), text.clone()),
            ("docs/boxes/l/l/b.md".to_string(), decision("", "x\n")),
        ]);
        assert_eq!(paths(&set), ["docs/boxes/l/l/a.md", "docs/boxes/l/l/b.md"]);
        let a = set.doc_of(&k("a")).unwrap();
        assert_eq!(a.rel_path, "docs/boxes/l/l/a.md");
        assert_eq!(a.key, k("a"));
        assert!(DocSet::is_decision(a));
        assert_eq!(a.relations.len(), 1);
        assert_eq!(
            a.closed,
            Some(crate::librarian::lifecycle::testkit::d("2026-10-05"))
        );
        assert!(a
            .placement
            .as_ref()
            .is_some_and(|p| p.address.collection.leaf() == &k("l")));
        assert!(matches!(
            set.index.resolve(&k("b")),
            Resolution::One("docs/boxes/l/l/b.md")
        ));
        assert!(matches!(set.index.resolve(&k("c")), Resolution::None));
        // The same text through the loader gives the same `Doc`.
        let r = Repo::new();
        r.track("docs/boxes/l/l/a.md", &text);
        r.track("docs/boxes/l/l/b.md", &decision("", "x\n"));
        let loaded =
            load_for_box(&RepoGraph::new(r.root()), &["docs/boxes/l/l".to_string()]).unwrap();
        assert_eq!(loaded.docs["docs/boxes/l/l/a.md"], *a);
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
        // The file now differs from HEAD, so the state says the hash is of an uncommitted text.
        assert_eq!(
            edited,
            AnchorState::Edited(hash_text(&target_text("one\nthree\n", &t).unwrap()))
        );
        assert_ne!(edited, AnchorState::Hash(committed));
    }

    #[test]
    fn hash_in_worktree_marks_a_file_that_differs_from_head_in_the_index_or_the_worktree() {
        let r = Repo::new();
        r.track("src/f.txt", "one\n");
        r.track("src/g.txt", "one\n");
        r.track("src/h.txt", "one\n");
        r.git(&["commit", "-q", "-m", "c"]);
        let target = |p: &str| AnchorTarget::File {
            path: p.to_string(),
        };
        // f: edited in the working tree. g: edited and staged. h: untouched.
        r.write("src/f.txt", "two\n");
        r.track("src/g.txt", "two\n");
        assert!(matches!(
            hash_in_worktree(r.root(), &target("src/f.txt")),
            AnchorState::Edited(_)
        ));
        assert!(matches!(
            hash_in_worktree(r.root(), &target("src/g.txt")),
            AnchorState::Edited(_)
        ));
        assert!(matches!(
            hash_in_worktree(r.root(), &target("src/h.txt")),
            AnchorState::Hash(_)
        ));
    }

    #[test]
    fn a_worktree_hasher_reads_a_file_once_and_hashes_as_hash_in_worktree_does() {
        let r = Repo::new();
        let src = "fn alpha() {\n    1\n}\n\nfn beta() {\n    2\n}\n";
        r.track("src/x.rs", src);
        let alpha = AnchorTarget::Symbol {
            path: "src/x.rs".to_string(),
            name_path: "alpha".to_string(),
            scope: crate::librarian::lifecycle::anchor::AnchorScope::Full,
        };
        let beta = AnchorTarget::Symbol {
            path: "src/x.rs".to_string(),
            name_path: "beta".to_string(),
            scope: crate::librarian::lifecycle::anchor::AnchorScope::Full,
        };
        let gone = AnchorTarget::File {
            path: "src/none.txt".to_string(),
        };
        let hasher = WorktreeHasher::new(r.root());
        assert_eq!(hasher.hash(&alpha), hash_in_worktree(r.root(), &alpha));
        assert_eq!(hasher.hash(&gone), hash_in_worktree(r.root(), &gone));
        // The file is on the hasher's books now: an edit on disk is not read again.
        r.write("src/x.rs", &src.replace("    2", "    3"));
        assert_ne!(hash_in_worktree(r.root(), &beta), hasher.hash(&beta));
        assert_eq!(
            hasher.hash(&beta),
            AnchorState::Hash(hash_text(&target_text(src, &beta).unwrap()))
        );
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

    #[cfg(unix)]
    #[test]
    fn worktree_hasher_reuses_cached_hashes_and_invalidates_on_edit_delete_or_symlink() {
        let r = Repo::new();
        let src = "fn alpha() {\n    1\n}\n\nfn beta() {\n    2\n}\n";
        r.track("src/x.rs", src);
        r.git(&["commit", "-q", "-m", "init"]);

        // Backdate mtime past the racy-file guard so the cache entry is eligible for hits.
        let file_path = r.root().join("src/x.rs");
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        std::fs::File::options()
            .write(true)
            .open(&file_path)
            .unwrap()
            .set_modified(old)
            .unwrap();

        let cache_dir = tempfile::tempdir().unwrap();
        let cache_path = cache_dir.path().join("anchors.json");
        let alpha = AnchorTarget::Symbol {
            path: "src/x.rs".to_string(),
            name_path: "alpha".to_string(),
            scope: crate::librarian::lifecycle::anchor::AnchorScope::Full,
        };
        let expected_hash = hash_text(&target_text(src, &alpha).unwrap());

        // Cold run: reads disk, populates cache on Drop.
        {
            let cold = WorktreeHasher::with_cache_path(r.root(), cache_path.clone());
            assert_eq!(cold.hash(&alpha), AnchorState::Hash(expected_hash.clone()));
            assert!(
                cold.files.borrow().contains_key("src/x.rs"),
                "cold run must read the file from disk"
            );
        }
        assert!(
            cache_path.exists(),
            "cold run must persist the anchor cache"
        );

        // Warm run: serves from cache without reading src/x.rs into `self.files`.
        {
            let warm = WorktreeHasher::with_cache_path(r.root(), cache_path.clone());
            assert_eq!(warm.hash(&alpha), AnchorState::Hash(expected_hash.clone()));
            assert!(
                warm.files.borrow().is_empty(),
                "warm cache hit must not read or parse the source file"
            );
        }

        // Editing the file invalidates the stamp and returns AnchorState::Edited(new_hash).
        let edited_src = "fn alpha() {\n    999\n}\n\nfn beta() {\n    2\n}\n";
        r.write("src/x.rs", edited_src);
        let edited_hash = hash_text(&target_text(edited_src, &alpha).unwrap());
        {
            let after_edit = WorktreeHasher::with_cache_path(r.root(), cache_path.clone());
            assert_eq!(
                after_edit.hash(&alpha),
                AnchorState::Edited(edited_hash.clone())
            );
        }

        // Deleting the file reports Gone("file is missing") immediately.
        std::fs::remove_file(&file_path).unwrap();
        {
            let after_delete = WorktreeHasher::with_cache_path(r.root(), cache_path.clone());
            assert_eq!(
                after_delete.hash(&alpha),
                AnchorState::Gone("file is missing".to_string())
            );
        }

        // Replacing the file with an escaping symlink must be refused by ReadDoor, never hit cache.
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("secret.rs");
        std::fs::write(&secret, src).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&secret)
            .unwrap()
            .set_modified(old)
            .unwrap();
        std::os::unix::fs::symlink(&secret, &file_path).unwrap();
        {
            let after_link = WorktreeHasher::with_cache_path(r.root(), cache_path);
            let state = after_link.hash(&alpha);
            assert!(
                matches!(state, AnchorState::Gone(ref msg) if msg.starts_with("file cannot be read:")),
                "escaping symlink must be refused by ReadDoor, got {state:?}"
            );
        }
    }

    /// An instrument, not a check: what the reader costs on this repository (run it in release).
    /// Prints the markdown file count, the milliseconds for the listing plus the key index, and
    /// the milliseconds for `load_all_decision_boxes`.
    #[test]
    #[ignore]
    fn measure_load_all_decision_boxes_on_this_repository() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let start = std::time::Instant::now();
        let tracked = repo_markdown(root).unwrap();
        let count = tracked.len();
        let index = KeyIndex::from_paths(tracked);
        let index_ms = start.elapsed().as_millis();
        drop(index);
        assert!(count > 0, "the instrument measured an empty repository");
        let start = std::time::Instant::now();
        let set = load_all_decision_boxes(&RepoGraph::new(root)).unwrap();
        let load_ms = start.elapsed().as_millis();
        println!("markdown files: {count}");
        println!("repo_markdown + KeyIndex: {index_ms} ms");
        println!(
            "load_all_decision_boxes: {load_ms} ms ({} documents parsed)",
            set.docs.len()
        );
    }
}
