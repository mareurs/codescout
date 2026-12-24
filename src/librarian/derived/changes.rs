//! The refresh plan (E4b1-R7): given the stored index and a new target (a commit and a
//! working-tree layer), rewrite every table, and why, or reread only the documents whose rows the
//! change can reach.
//!
//! [`plan`] goes full, in this order, when the index holds no `checkout` row (`NoCheckout`); when
//! the stored inputs digest is not the new one (`InputsChanged`); when the stored commit, its tree
//! or an object the diff from it reads is not in the object database (`CommitUnreadable`); and when
//! a path of the change cannot be named by its spelling (`UnspellablePath`, below). Otherwise the
//! paths to reread are:
//!
//! - every `.md` path (extension compared case-sensitively, as the scan does) on either side of
//!   the tree diff from the stored commit to the new one: libgit2's tree-to-tree diff over every
//!   path, with no rename detection, each path read as the tree's bytes;
//! - every path of the stored `worktree_layer` and of the new layer, except a path that holds the
//!   same row in both (the same state, and the same hash of bytes that were read): the index
//!   already holds that document, and a refresh does not read it again. The tree diff above reads
//!   such a path anyway when it names it;
//! - every document whose stored rows depend on a path of the diff (any extension): its
//!   `augmentation.sidecar_rel_path`, or the sidecar path of its `sidecar_missing` or
//!   `sidecar_invalid` problem, is a path of the diff, lies under one (a file or a link on its way
//!   changed), or has one under it (it became, or stopped being, a directory).
//!
//! A path is unspellable when it is not valid UTF-8 or holds `\` or U+FFFD: the scan spells a name
//! that is not UTF-8 lossily, so one spelling can name two files, and a reread by spelling would
//! drop or keep rows wrongly. Every path of the diff (any extension, either side), of either layer
//! and every document a sidecar marks is checked; one unspellable path plans a full rebuild.
//!
//! The stored rows are read in one read transaction, so they are one snapshot; what the plan read
//! is its [`Base`], which the write checks again under its lock (E4b1-R8).

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Context;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension};

use super::build::{BuildInput, FullReason, Parser};
use super::history::{is_absent_object, present};
use super::worktree::Layer;
use crate::librarian::identity::key::is_folder_index;
use crate::librarian::lifecycle::layout::{place, Role};

/// What the plan read of the stored index, for the write to check again under its lock (E4b1-R8):
/// the stored commit, the stored inputs digest, and the stored `worktree_layer` rows as
/// `(rel_path, state, sha256)`, sorted.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Base {
    pub(super) commit_sha: String,
    pub(super) inputs_digest: String,
    pub(super) layer: Vec<(String, String, Option<String>)>,
}

/// What a refresh does: rewrite every table (and why), or reread `paths` over `base`.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum RefreshPlan {
    Full(FullReason),
    Incremental {
        base: Base,
        /// The document paths to read again from the new target. Each is valid UTF-8 without `\`
        /// or U+FFFD.
        paths: BTreeSet<String>,
    },
}

/// The plan of a refresh of the index in `conn` to `input` (its commit) with `layer` (the
/// working-tree layer over it; empty for a refresh to the commit alone), under the rules of the
/// module doc. The digest compared is `input.inputs_digest(parser.version)`. It writes nothing.
pub(super) fn plan(
    conn: &Connection,
    input: &BuildInput,
    parser: &Parser,
    layer: &Layer,
) -> anyhow::Result<RefreshPlan> {
    let Some(stored) = read_stored(conn)? else {
        return Ok(RefreshPlan::Full(FullReason::NoCheckout));
    };
    let digest = input
        .inputs_digest(parser.version)
        .context("digesting the refresh's inputs")?;
    if stored.inputs_digest != digest {
        return Ok(RefreshPlan::Full(FullReason::InputsChanged));
    }
    let Some(changed) = changed_paths(input.repo, &stored.commit_sha, input.commit)? else {
        return Ok(RefreshPlan::Full(FullReason::CommitUnreadable));
    };

    // Every path of the change, any extension, either side; then either layer.
    let Some(changed) = changed
        .iter()
        .map(|bytes| spelled(bytes).map(str::to_owned))
        .collect::<Option<BTreeSet<String>>>()
    else {
        return Ok(RefreshPlan::Full(FullReason::UnspellablePath));
    };
    let Some(mut stored_layer) = stored
        .layer
        .into_iter()
        .map(|(rel_path, state, sha256)| spelled(&rel_path).map(|p| (p.to_owned(), state, sha256)))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(RefreshPlan::Full(FullReason::UnspellablePath));
    };
    stored_layer.sort();
    if layer
        .rows
        .iter()
        .any(|row| spelled(row.rel_path.as_bytes()).is_none())
    {
        return Ok(RefreshPlan::Full(FullReason::UnspellablePath));
    }

    let mut paths: BTreeSet<String> = changed
        .iter()
        .filter(|p| p.ends_with(".md"))
        .cloned()
        .collect();
    // A layer path that holds the same row as stored (the same state and a hash of bytes that were
    // read) is the document the index already holds: it is not read again. A path that the tree
    // diff names is read anyway, by the first rule above. A row with no hash says nothing of what
    // was read (a removal, a link, a refusal), so it is always read again.
    let stored_rows: BTreeMap<&str, (&str, &Option<String>)> = stored_layer
        .iter()
        .map(|(path, state, sha256)| (path.as_str(), (state.as_str(), sha256)))
        .collect();
    let held: BTreeSet<&str> = layer
        .rows
        .iter()
        .filter(|row| row.sha256.is_some())
        .filter(|row| {
            stored_rows
                .get(row.rel_path.as_str())
                .is_some_and(|(state, sha256)| *state == row.state && **sha256 == row.sha256)
        })
        .map(|row| row.rel_path.as_str())
        .collect();
    paths.extend(
        stored_layer
            .iter()
            .map(|(p, _, _)| p)
            .filter(|p| !held.contains(p.as_str()))
            .cloned(),
    );
    paths.extend(
        layer
            .rows
            .iter()
            .filter(|row| !held.contains(row.rel_path.as_str()))
            .map(|row| row.rel_path.clone()),
    );
    for (document, sidecar) in &stored.sidecars {
        if !reaches(&changed, sidecar) {
            continue;
        }
        // A stored path is valid UTF-8, but it may hold `\` or U+FFFD.
        if spelled(document.as_bytes()).is_none() {
            return Ok(RefreshPlan::Full(FullReason::UnspellablePath));
        }
        paths.insert(document.clone());
    }
    // When a collection readme changes (added, modified, or deleted), every stored document in
    // that collection folder must be re-projected so its body `relations:` classification and
    // frontmatter `type: ref` edges stay equivalent to `build_full`.
    let affected_collections: BTreeSet<String> = paths
        .iter()
        .filter(|p| is_folder_index(p))
        .filter_map(|p| match place(p) {
            Some(Ok(pl)) if pl.role == Role::CollectionReadme => Some(pl.collection_dir),
            _ => None,
        })
        .collect();
    for dir in affected_collections {
        if let Some(members) = stored.collection_docs.get(&dir) {
            for doc in members {
                if spelled(doc.as_bytes()).is_none() {
                    return Ok(RefreshPlan::Full(FullReason::UnspellablePath));
                }
                paths.insert(doc.clone());
            }
        }
    }
    Ok(RefreshPlan::Incremental {
        base: Base {
            commit_sha: stored.commit_sha,
            inputs_digest: stored.inputs_digest,
            layer: stored_layer,
        },
        paths,
    })
}

/// What [`plan`] reads of the stored index, in one read transaction.
struct Stored {
    commit_sha: String,
    inputs_digest: String,
    /// `worktree_layer` rows, the path as the stored bytes.
    layer: Vec<(Vec<u8>, String, Option<String>)>,
    /// `(document, sidecar path)`: each document whose stored rows depend on a sidecar path, by its
    /// `augmentation` row or its `sidecar_missing` or `sidecar_invalid` problem row.
    sidecars: Vec<(String, String)>,
    /// `collection_dir -> stored document rel_paths` for collections under `docs/boxes/`.
    collection_docs: BTreeMap<String, Vec<String>>,
}

/// The stored rows [`plan`] reads, as one snapshot: `None` when there is no `checkout` row.
fn read_stored(conn: &Connection) -> anyhow::Result<Option<Stored>> {
    // Dropped without a commit: a rollback of a transaction that wrote nothing.
    let tx = conn
        .unchecked_transaction()
        .context("opening the read transaction of the refresh plan")?;
    let Some((commit_sha, inputs_digest)) = tx
        .query_row("SELECT commit_sha, inputs_digest FROM checkout", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .context("reading the stored checkout")?
    else {
        return Ok(None);
    };
    let layer = tx
        .prepare("SELECT rel_path, state, sha256 FROM worktree_layer ORDER BY rel_path")?
        .query_map([], |r| {
            // The bytes as stored, so a path that is not UTF-8 is seen and not an error.
            let rel_path = match r.get_ref(0)? {
                ValueRef::Text(bytes) | ValueRef::Blob(bytes) => bytes.to_vec(),
                other => {
                    return Err(rusqlite::Error::InvalidColumnType(
                        0,
                        "rel_path".to_owned(),
                        other.data_type(),
                    ))
                }
            };
            Ok((rel_path, r.get(1)?, r.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()
        .context("reading the stored working-tree layer")?;
    let mut sidecars: Vec<(String, String)> = tx
        .prepare(
            "SELECT rel_path, sidecar_rel_path FROM augmentation \
             WHERE sidecar_rel_path IS NOT NULL",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()
        .context("reading the stored augmentation rows")?;
    let problems: Vec<(String, String)> = tx
        .prepare(
            "SELECT origin, rel_paths FROM problem \
             WHERE kind IN ('sidecar_missing', 'sidecar_invalid') AND origin IS NOT NULL",
        )?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()
        .context("reading the stored sidecar problems")?;
    for (origin, rel_paths) in problems {
        // The document's path first, then the sidecar's (`build::read_augmentation`).
        let rel_paths: Vec<String> = serde_json::from_str(&rel_paths)
            .with_context(|| format!("reading the sidecar problem of {origin}"))?;
        for sidecar in rel_paths.into_iter().skip(1) {
            sidecars.push((origin.clone(), sidecar));
        }
    }
    let mut collection_docs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let box_docs: Vec<String> = tx
        .prepare("SELECT rel_path FROM document WHERE rel_path LIKE 'docs/boxes/%'")?
        .query_map([], |r| {
            let bytes = match r.get_ref(0)? {
                ValueRef::Text(b) | ValueRef::Blob(b) => b,
                other => {
                    return Err(rusqlite::Error::InvalidColumnType(
                        0,
                        "rel_path".to_owned(),
                        other.data_type(),
                    ))
                }
            };
            Ok(String::from_utf8_lossy(bytes).into_owned())
        })?
        .collect::<rusqlite::Result<_>>()
        .context("reading the stored box document paths")?;
    for doc_path in box_docs {
        if let Some(Ok(pl)) = place(&doc_path) {
            if matches!(pl.role, Role::Entry | Role::CollectionReadme) {
                collection_docs
                    .entry(pl.collection_dir)
                    .or_default()
                    .push(doc_path);
            }
        }
    }
    Ok(Some(Stored {
        commit_sha,
        inputs_digest,
        layer,
        sidecars,
        collection_docs,
    }))
}

/// Every path of the tree diff from the stored commit `stored_sha` to `commit`, either side of
/// each delta, as bytes; `None` when the stored commit is not a commit of the object database, or
/// its tree or an object the diff reads is absent ([`is_absent_object`]). Any other failure is an
/// error.
///
/// libgit2's own tree-to-tree diff over every path, with no rename detection (a rename is its two
/// paths) and case-sensitive (a tree-to-tree diff ignores case only when asked to). The paths are
/// the tree's bytes, never respelled.
fn changed_paths(
    repo: &git2::Repository,
    stored_sha: &str,
    commit: &git2::Commit,
) -> anyhow::Result<Option<Vec<Vec<u8>>>> {
    let Ok(oid) = git2::Oid::from_str(stored_sha) else {
        return Ok(None);
    };
    let Some(object) =
        present(repo.find_object(oid, None)).with_context(|| format!("reading {stored_sha}"))?
    else {
        return Ok(None);
    };
    let Ok(stored) = object.into_commit() else {
        return Ok(None);
    };
    let Some(old_tree) =
        present(stored.tree()).with_context(|| format!("reading the tree of {stored_sha}"))?
    else {
        return Ok(None);
    };
    let new_tree = commit
        .tree()
        .with_context(|| format!("reading the tree of {}", commit.id()))?;
    let diff = match repo.diff_tree_to_tree(
        Some(&old_tree),
        Some(&new_tree),
        Some(&mut git2::DiffOptions::new()),
    ) {
        Ok(diff) => diff,
        Err(e) if is_absent_object(&e) => return Ok(None),
        Err(e) => {
            return Err(e).with_context(|| format!("diffing {stored_sha} to {}", commit.id()))
        }
    };
    let mut paths = Vec::new();
    for delta in diff.deltas() {
        for file in [delta.old_file(), delta.new_file()] {
            if let Some(path) = file.path_bytes() {
                paths.push(path.to_vec());
            }
        }
    }
    Ok(Some(paths))
}

/// `bytes` as a path a reread can name: valid UTF-8 without `\` or U+FFFD, or `None`.
fn spelled(bytes: &[u8]) -> Option<&str> {
    let path = std::str::from_utf8(bytes).ok()?;
    (!path.contains(['\\', '\u{fffd}'])).then_some(path)
}

/// Whether a change of `changed` can change what a declared `sidecar` path reads as: the path
/// itself changed, a path under it changed (it became, or stopped being, a directory), or a path
/// it lies under changed (a directory on its way became, or stopped being, a file or a link).
fn reaches(changed: &BTreeSet<String>, sidecar: &str) -> bool {
    if changed.contains(sidecar) {
        return true;
    }
    let under = format!("{sidecar}/");
    if changed
        .range(under.clone()..)
        .next()
        .is_some_and(|path| path.starts_with(&under))
    {
        return true;
    }
    sidecar
        .match_indices('/')
        .any(|(i, _)| changed.contains(&sidecar[..i]))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::librarian::derived::build::{build_full, parse_document, rebuild_from};
    use crate::librarian::derived::history::is_absent_object;
    use crate::librarian::derived::scan::scan_commit;
    use crate::librarian::derived::schema::open_in_memory;
    use crate::librarian::derived::testkit::{
        commit_files, delete_loose_object, fixed_sig, repo_with, tree_of, FILE, LINK,
    };
    use crate::librarian::derived::worktree::LayerRow;

    const ROOT: &str = "/fixture/root";

    type Entries<'a> = &'a [(&'a str, u32, &'a [u8])];

    /// A repository whose `HEAD` commit, `base`, holds `files` (regular files).
    struct Fixture {
        dir: tempfile::TempDir,
        repo: git2::Repository,
        base: git2::Oid,
    }

    fn fixture(files: &[(&str, &str)]) -> Fixture {
        let entries: Vec<(&str, u32, &[u8])> = files
            .iter()
            .map(|&(p, t)| (p, FILE, t.as_bytes()))
            .collect();
        fixture_of(&entries)
    }

    fn fixture_of(entries: Entries) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let repo = repo_with(dir.path(), entries);
        let base = repo.head().unwrap().peel_to_commit().unwrap().id();
        Fixture { dir, repo, base }
    }

    impl Fixture {
        /// A child of `parent` holding exactly `entries`; no ref moves.
        fn child(&self, parent: git2::Oid, entries: Entries) -> git2::Oid {
            let tree = self.repo.find_tree(tree_of(&self.repo, entries)).unwrap();
            let parent = self.repo.find_commit(parent).unwrap();
            let sig = fixed_sig();
            self.repo
                .commit(None, &sig, &sig, "next", &tree, &[&parent])
                .unwrap()
        }

        /// A child of `parent` holding exactly `files` (regular files).
        fn child_files(&self, parent: git2::Oid, files: &[(&str, &str)]) -> git2::Oid {
            let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, t)| (p, t.as_bytes())).collect();
            let parent = self.repo.find_commit(parent).unwrap();
            commit_files(&self.repo, &bytes, &[&parent], "next")
        }

        /// A child of `parent` whose root tree is `parent`'s with `edit` applied by hand, so an
        /// entry name can be raw bytes.
        fn child_raw(
            &self,
            parent: git2::Oid,
            edit: impl FnOnce(&git2::Repository, &mut git2::TreeBuilder),
        ) -> git2::Oid {
            let parent = self.repo.find_commit(parent).unwrap();
            let tree_id = {
                let base = parent.tree().unwrap();
                let mut root = self.repo.treebuilder(Some(&base)).unwrap();
                edit(&self.repo, &mut root);
                root.write().unwrap()
            };
            let tree = self.repo.find_tree(tree_id).unwrap();
            let sig = fixed_sig();
            self.repo
                .commit(None, &sig, &sig, "raw", &tree, &[&parent])
                .unwrap()
        }

        /// The repository opened again: a handle with nothing in its object cache.
        fn reopened(&self) -> git2::Repository {
            git2::Repository::open(self.dir.path()).unwrap()
        }
    }

    /// An index built from `oid` by `build_full`.
    fn built(repo: &git2::Repository, oid: git2::Oid) -> Connection {
        let mut conn = open_in_memory().unwrap();
        let commit = repo.find_commit(oid).unwrap();
        let input = BuildInput::from_commit(repo, &commit, Path::new(ROOT)).unwrap();
        build_full(&mut conn, &input).unwrap();
        conn
    }

    fn plan_with(
        conn: &Connection,
        repo: &git2::Repository,
        oid: git2::Oid,
        parser: &Parser,
        layer: &Layer,
    ) -> RefreshPlan {
        let commit = repo.find_commit(oid).unwrap();
        let input = BuildInput::from_commit(repo, &commit, Path::new(ROOT)).unwrap();
        plan(conn, &input, parser, layer).unwrap()
    }

    /// The plan to `oid` with the production parser and no working-tree layer.
    fn plan_to(conn: &Connection, repo: &git2::Repository, oid: git2::Oid) -> RefreshPlan {
        plan_with(conn, repo, oid, &Parser::PRODUCTION, &Layer::default())
    }

    fn paths_of(plan: RefreshPlan) -> BTreeSet<String> {
        match plan {
            RefreshPlan::Incremental { paths, .. } => paths,
            RefreshPlan::Full(reason) => panic!("planned full: {reason:?}"),
        }
    }

    fn set(paths: &[&str]) -> BTreeSet<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    fn stored_digest(conn: &Connection) -> String {
        conn.query_row("SELECT inputs_digest FROM checkout", [], |r| r.get(0))
            .unwrap()
    }

    /// A layer of `rows` alone: the plan reads nothing else of it.
    fn layer_of(rows: &[(&str, &'static str, Option<&str>)]) -> Layer {
        Layer {
            rows: rows
                .iter()
                .map(|&(rel_path, state, sha256)| LayerRow {
                    rel_path: rel_path.to_owned(),
                    state,
                    sha256: sha256.map(str::to_owned),
                })
                .collect(),
            ..Layer::default()
        }
    }

    const FILES: &[(&str, &str)] = &[("a.md", "# A\n"), ("docs/x.md", "# X\n")];

    // mutation: skip the digest check, compare the digest of another parser, or treat an absent
    // stored tree or subtree as an error: one case plans otherwise.
    #[test]
    fn plan_names_each_full_reason() {
        let f = fixture(FILES);

        // Nothing built into the index yet.
        let empty = open_in_memory().unwrap();
        assert_eq!(
            plan_to(&empty, &f.repo, f.base),
            RefreshPlan::Full(FullReason::NoCheckout)
        );

        let conn = built(&f.repo, f.base);
        // The control: the same commit and parser, nothing to reread.
        assert_eq!(
            plan_to(&conn, &f.repo, f.base),
            RefreshPlan::Incremental {
                base: Base {
                    commit_sha: f.base.to_string(),
                    inputs_digest: stored_digest(&conn),
                    layer: Vec::new(),
                },
                paths: BTreeSet::new(),
            }
        );

        // A rules edit: the commit gains a `librarian.toml`.
        let rules = f.child_files(
            f.base,
            &[
                FILES[0],
                FILES[1],
                (
                    ".codescout/librarian.toml",
                    "[[rule]]\nglob = \"docs/**\"\nkind = \"spec\"\n",
                ),
            ],
        );
        assert_eq!(
            plan_to(&conn, &f.repo, rules),
            RefreshPlan::Full(FullReason::InputsChanged)
        );

        // Another parser version at the same commit.
        let other = Parser {
            version: "another",
            parse: &parse_document,
        };
        assert_eq!(
            plan_with(&conn, &f.repo, f.base, &other, &Layer::default()),
            RefreshPlan::Full(FullReason::InputsChanged)
        );

        // The stored commit's tree is gone, or a subtree the diff must read is.
        for which in ["the root tree", "the docs subtree"] {
            let f = fixture(FILES);
            let conn = built(&f.repo, f.base);
            let next = f.child_files(f.base, &[FILES[0], ("docs/x.md", "# X edited\n")]);
            let gone = {
                let tree = f.repo.find_commit(f.base).unwrap().tree().unwrap();
                match which {
                    "the root tree" => tree.id(),
                    _ => tree.get_name("docs").unwrap().id(),
                }
            };
            delete_loose_object(&f.repo, gone);
            let repo = f.reopened();
            assert!(
                repo.find_tree(gone).is_err_and(|e| is_absent_object(&e)),
                "the premise: {which} reads as absent"
            );
            assert_eq!(
                plan_to(&conn, &repo, next),
                RefreshPlan::Full(FullReason::CommitUnreadable),
                "{which}"
            );
        }
    }

    // mutation: treat an absent stored commit as an error, or diff from the new commit's parent
    // instead of the stored commit: the plan errs or lists a path.
    #[test]
    fn a_stored_commit_that_is_gone_plans_full() {
        let f = fixture(FILES);
        let conn = built(&f.repo, f.base);
        let next = f.child_files(f.base, &[FILES[0], ("docs/x.md", "# X edited\n")]);
        delete_loose_object(&f.repo, f.base);
        let repo = f.reopened();
        assert!(
            repo.find_commit(f.base)
                .is_err_and(|e| is_absent_object(&e)),
            "the premise: the stored commit reads as absent"
        );
        assert_eq!(
            plan_to(&conn, &repo, next),
            RefreshPlan::Full(FullReason::CommitUnreadable)
        );

        // A stored id that names an object that is no commit names no readable commit either.
        let blob = repo.blob(b"not a commit").unwrap();
        conn.execute("UPDATE checkout SET commit_sha = ?1", [blob.to_string()])
            .unwrap();
        assert_eq!(
            plan_to(&conn, &repo, next),
            RefreshPlan::Full(FullReason::CommitUnreadable)
        );
    }

    // mutation: check the commit before the digest, or the spelling before the commit: the
    // reason differs.
    #[test]
    fn the_checks_run_in_their_order() {
        let f = fixture(FILES);
        let conn = built(&f.repo, f.base);
        let next = f.child_files(f.base, &[FILES[0], ("docs/x.md", "# X edited\n")]);
        delete_loose_object(&f.repo, f.base);
        let repo = f.reopened();
        let other = Parser {
            version: "another",
            parse: &parse_document,
        };
        let unspellable = layer_of(&[("a\\b.md", "added", None)]);

        // No row first, whatever else is wrong.
        let empty = open_in_memory().unwrap();
        assert_eq!(
            plan_with(&empty, &repo, next, &other, &unspellable),
            RefreshPlan::Full(FullReason::NoCheckout)
        );
        // The digest before the commit.
        assert_eq!(
            plan_with(&conn, &repo, next, &other, &unspellable),
            RefreshPlan::Full(FullReason::InputsChanged)
        );
        // The commit before the spelling.
        assert_eq!(
            plan_with(&conn, &repo, next, &Parser::PRODUCTION, &unspellable),
            RefreshPlan::Full(FullReason::CommitUnreadable)
        );
    }

    // mutation: drop the check of either side of the diff, of a non-markdown path, of either
    // layer, of `\` or of U+FFFD: that case plans a reread.
    #[test]
    fn an_unspellable_path_plans_full() {
        let unspellable = RefreshPlan::Full(FullReason::UnspellablePath);
        type Edit = Box<dyn FnOnce(&git2::Repository, &mut git2::TreeBuilder)>;
        let blob_named = |name: &'static [u8]| -> Edit {
            Box::new(move |repo, root| {
                let blob = repo.blob(b"# N\n").unwrap();
                root.insert(name, blob, FILE as i32).unwrap();
            })
        };
        let cases: Vec<(&str, Edit)> = vec![
            ("a non-UTF-8 leaf name", blob_named(b"a\xff.md")),
            (
                "a non-UTF-8 directory name",
                Box::new(|repo, root| {
                    let blob = repo.blob(b"# N\n").unwrap();
                    let mut sub = repo.treebuilder(None).unwrap();
                    sub.insert("x.md", blob, FILE as i32).unwrap();
                    let sub = sub.write().unwrap();
                    root.insert(&b"d\xff"[..], sub, 0o040000).unwrap();
                }),
            ),
            ("a U+FFFD name", blob_named("a\u{fffd}.md".as_bytes())),
            ("a backslash name", blob_named(b"a\\b.md")),
            ("a non-UTF-8 name of no document", blob_named(b"n\xff.txt")),
        ];
        for (name, edit) in cases {
            let f = fixture(FILES);
            let conn = built(&f.repo, f.base);
            let added = f.child_raw(f.base, edit);
            assert_eq!(plan_to(&conn, &f.repo, added), unspellable, "{name} added");

            // The old side of the diff: a stored commit holding the name, a new one without it.
            let conn = built(&f.repo, added);
            let removed = f.child_files(added, FILES);
            assert_eq!(
                plan_to(&conn, &f.repo, removed),
                unspellable,
                "{name} removed"
            );
        }

        // A stored layer row of such a name, and a new layer row.
        let f = fixture(FILES);
        for name in [&b"a\xff.md"[..], b"a\\b.md", "a\u{fffd}.md".as_bytes()] {
            let conn = built(&f.repo, f.base);
            conn.execute(
                "INSERT INTO worktree_layer (rel_path, state, sha256) \
                 VALUES (CAST(?1 AS TEXT), 'added', NULL)",
                [name],
            )
            .unwrap();
            let kind: String = conn
                .query_row("SELECT typeof(rel_path) FROM worktree_layer", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(kind, "text", "the premise: a text row");
            assert_eq!(
                plan_to(&conn, &f.repo, f.base),
                unspellable,
                "stored layer row {}",
                String::from_utf8_lossy(name)
            );
        }
        let conn = built(&f.repo, f.base);
        for name in ["a\\b.md", "a\u{fffd}.md"] {
            assert_eq!(
                plan_with(
                    &conn,
                    &f.repo,
                    f.base,
                    &Parser::PRODUCTION,
                    &layer_of(&[(name, "added", None)])
                ),
                unspellable,
                "new layer row {name}"
            );
        }

        // A document a changed sidecar marks: its name holds `\`, and only the sidecar changed.
        let f = fixture(FILES);
        let doc = declaring("s.yaml");
        let with_doc = f.child_raw(f.base, |repo, root| {
            let text = repo.blob(doc.as_bytes()).unwrap();
            root.insert("a\\b.md", text, FILE as i32).unwrap();
            let sidecar = repo.blob(b"prompt: P\n").unwrap();
            root.insert("s.yaml", sidecar, FILE as i32).unwrap();
        });
        let conn = built(&f.repo, with_doc);
        let sidecar_of: String = conn
            .query_row(
                "SELECT sidecar_rel_path FROM augmentation WHERE rel_path = 'a\\b.md'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            sidecar_of, "s.yaml",
            "the premise: the document depends on it"
        );
        let edited = f.child_raw(with_doc, |repo, root| {
            let sidecar = repo.blob(b"prompt: Q\n").unwrap();
            root.insert("s.yaml", sidecar, FILE as i32).unwrap();
        });
        assert_eq!(
            plan_to(&conn, &f.repo, edited),
            unspellable,
            "a marked document"
        );
    }

    // mutation: detect renames (`d.md` and `e.md` become one delta, or `d.md` is lost), filter
    // by another extension rule, or list only one side: the set differs.
    #[test]
    fn plan_lists_exactly_the_changed_paths() {
        let f = fixture(&[
            ("a.md", "# A\n"),
            ("c.md", "# C\n"),
            (
                "d.md",
                "# D, long enough to be found as the same file when renamed\n",
            ),
            ("notes.txt", "notes\n"),
            ("same.md", "# Same\n"),
        ]);
        let conn = built(&f.repo, f.base);
        let next = f.child_files(
            f.base,
            &[
                ("a.md", "# A edited\n"),
                ("b.md", "# B\n"),
                (
                    "e.md",
                    "# D, long enough to be found as the same file when renamed\n",
                ),
                ("notes.txt", "notes edited\n"),
                ("same.md", "# Same\n"),
            ],
        );
        assert_eq!(
            plan_to(&conn, &f.repo, next),
            RefreshPlan::Incremental {
                base: Base {
                    commit_sha: f.base.to_string(),
                    inputs_digest: stored_digest(&conn),
                    layer: Vec::new(),
                },
                paths: set(&["a.md", "b.md", "c.md", "d.md", "e.md"]),
            }
        );
    }

    // mutation: list only the stored layer, or only the new one, or leave the stored rows out of
    // the base: the set or the base differs.
    #[test]
    fn layer_paths_on_either_side_are_listed() {
        let f = fixture(FILES);
        let mut conn = open_in_memory().unwrap();
        {
            let commit = f.repo.find_commit(f.base).unwrap();
            let input = BuildInput::from_commit(&f.repo, &commit, Path::new(ROOT)).unwrap();
            let stored = [LayerRow {
                rel_path: "x.md".to_owned(),
                state: "added",
                sha256: Some("ab".to_owned()),
            }];
            rebuild_from(
                &mut conn,
                &input,
                &Parser::PRODUCTION,
                false,
                None,
                &|| scan_commit(&f.repo, &commit, &input.space),
                &stored,
            )
            .unwrap();
        }
        let plan = plan_with(
            &conn,
            &f.repo,
            f.base,
            &Parser::PRODUCTION,
            &layer_of(&[("y.md", "modified", Some("cd"))]),
        );
        let RefreshPlan::Incremental { base, paths } = plan else {
            panic!("planned full: {plan:?}");
        };
        assert_eq!(paths, set(&["x.md", "y.md"]));
        assert_eq!(
            base.layer,
            [("x.md".to_owned(), "added".to_owned(), Some("ab".to_owned()))]
        );
        assert_eq!(base.commit_sha, f.base.to_string());
        assert_eq!(base.inputs_digest, stored_digest(&conn));
    }

    /// A tracker's text whose frontmatter declares the sidecar `decl`.
    fn declaring(decl: &str) -> String {
        format!("---\nkind: tracker\nstatus: active\nexpects_augmentation: {decl}\n---\n# T\n")
    }

    /// What the index stores of `docs/t.md`'s augmentation: its row and its problem rows.
    fn augmentation_of(conn: &Connection) -> Vec<String> {
        let mut rows: Vec<String> = conn
            .prepare(
                "SELECT 'row ' || coalesce(sidecar_rel_path, '') || ' ' || coalesce(prompt, '') \
                 FROM augmentation WHERE rel_path = 'docs/t.md' \
                 UNION ALL SELECT kind || ' ' || rel_paths FROM problem \
                 WHERE origin = 'docs/t.md'",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        rows.sort();
        rows
    }

    // mutation: drop the `augmentation` lookup, the `sidecar_missing`/`sidecar_invalid` lookup,
    // the "a diff path under the sidecar" rule or the "the sidecar under a diff path" rule: that
    // case lists no document.
    #[test]
    fn an_edited_sidecar_alone_marks_its_document() {
        let good: &[u8] = b"prompt: P\n";
        type Case<'a> = (
            &'a str,
            &'a str,
            Vec<(&'a str, u32, &'a [u8])>,
            Vec<(&'a str, u32, &'a [u8])>,
        );
        let cases: Vec<Case> = vec![
            (
                "an edited sidecar",
                "docs/s.yaml",
                vec![("docs/s.yaml", FILE, good)],
                vec![("docs/s.yaml", FILE, b"prompt: Q\n")],
            ),
            (
                "a missing sidecar added",
                "docs/s.yaml",
                vec![],
                vec![("docs/s.yaml", FILE, good)],
            ),
            (
                "a missing sidecar's path becomes a directory",
                "docs/s.yaml",
                vec![],
                vec![("docs/s.yaml/x.txt", FILE, b"x")],
            ),
            (
                "a sidecar path that is a directory stops being one",
                "docs/s.yaml",
                vec![("docs/s.yaml/x.txt", FILE, b"x")],
                vec![],
            ),
            (
                "a missing sidecar's directory becomes a link",
                "docs/aug/s.yaml",
                vec![],
                vec![("docs/aug", LINK, b"../elsewhere")],
            ),
        ];
        for (name, decl, before, after) in cases {
            let doc = declaring(decl);
            let unchanged = declaring("docs/u.yaml");
            // `docs/u.md` declares a sidecar of its own that no commit changes, and `other.md`
            // declares none: neither is listed.
            let common: Vec<(&str, u32, &[u8])> = vec![
                ("docs/t.md", FILE, doc.as_bytes()),
                ("docs/u.md", FILE, unchanged.as_bytes()),
                ("docs/u.yaml", FILE, good),
                ("other.md", FILE, b"# Other\n"),
            ];
            let mut first = common.clone();
            first.extend(before.iter().copied());
            let mut second = common.clone();
            second.extend(after.iter().copied());
            let f = fixture_of(&first);
            let next = f.child(f.base, &second);
            let conn = built(&f.repo, f.base);
            // The premise: what the index stores of the document changes with the commit.
            assert_ne!(
                augmentation_of(&conn),
                augmentation_of(&built(&f.repo, next)),
                "{name}"
            );
            assert_eq!(
                paths_of(plan_to(&conn, &f.repo, next)),
                set(&["docs/t.md"]),
                "{name}"
            );
        }
    }
}
