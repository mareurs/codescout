//! The refresh of the derived index to a commit and a working-tree layer (E4b1-R13): the one way
//! [`update`](super::incremental::update) and
//! [`update_with_working_tree`](super::worktree::update_with_working_tree) write. It either runs
//! the full write path ([`rebuild_from`]: every table rewritten, reported as `Full` with the
//! plan's reason) or rewrites the rows of the changed documents alone (`Incremental { reread }`,
//! the count of paths read again). [`build_full`](super::build::build_full) never plans.
//!
//! The proportional write, in order:
//!
//! 1. The plan ([`plan`], in its own read transaction).
//! 2. The new state of each planned path: absent when the layer removes it, the layer's file when
//!    the layer has one, the commit's otherwise ([`scan_paths`]); each document's parse products,
//!    from the cache or parsed, and its sidecar, made as the full path makes them ([`prepare`]).
//! 3. The stored base, repo name and every stored document's entry tokens, in one read
//!    transaction: a base that is no longer the plan's runs the full path (`BaseMoved`). Then the
//!    key index's input is compared for each planned path: whether it is a document in the stored
//!    index and in the new state, and the set of entry tokens it defines in each. Any difference
//!    runs the full path (`IndexChanged`): the rows that depend on the key index (every
//!    document's `owner_key`, the other documents' edges, the problems with no `origin`) are not
//!    rewritten here.
//! 4. The history step ([`history_step`]), outside every write transaction.
//! 5. `BEGIN IMMEDIATE`, and the stored base read again (E4b1-R8): when it is the plan's, the write
//!    goes on; when it is the target's, another refresh wrote what this one would, and nothing is
//!    written (`Incremental { reread: 0 }`); any other base rolls back and runs the full path
//!    (`BaseMoved`).
//! 6. Under the lock: the planned paths' rows deleted from each table that names a document
//!    ([`DOCUMENT_TABLES`]) and their `problem` rows by `origin`; the new rows stored by
//!    [`store_prepared`] (the full path's own writes) against the key index built from the stored
//!    tokens of the unchanged documents and the new tokens of the reread ones; the `checkout` row's
//!    root, commit and digest updated (the repo name and its source are part of the digest, so they
//!    are unchanged); `worktree_layer` replaced; the planned paths' parse-cache rows synced
//!    ([`incremental::sync_cache_of_paths`]); the history settled; the report's counts taken as
//!    the tables' totals (E4b1-R16).
//!
//! With the key index's input unchanged, the index is the one a full build makes, so every row
//! that depends on it is what a full build stores, and the result dumps equal to a fresh index
//! refreshed once to the same commit and layer (E4b1-R3).

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Context;
use rusqlite::types::ValueRef;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

use super::build::{
    history_step, prepare, rebuild_from, store_layer, store_prepared, BuildInput, BuildReport,
    ChangeCounts, FullReason, Parser, RefreshWork,
};
use super::changes::{plan, Base, RefreshPlan};
use super::history;
use super::incremental;
use super::scan::{scan_commit, scan_paths, ScannedFile};
use super::worktree::{laid_over, Layer};
use crate::librarian::identity::index::{defined_tokens, KeyIndex};
use crate::librarian::identity::repo_name::RepoName;

/// The tables whose rows each belong to one document, and the column that names it: a
/// proportional write deletes the rows of the reread paths from each. `problem` is not here: its
/// rows of one document are those whose `origin` is the document.
const DOCUMENT_TABLES: [(&str, &str); 8] = [
    ("document", "rel_path"),
    ("entry", "rel_path"),
    ("event", "rel_path"),
    ("entry_doc", "rel_path"),
    ("edge", "src_rel_path"),
    ("chunk", "rel_path"),
    ("augmentation", "rel_path"),
    ("skipped", "rel_path"),
];

/// Bring the index in `conn` to `input.commit` with `layer` laid over it (an empty layer for the
/// commit alone), by the proportional write when the plan allows one and by the full path
/// otherwise (module doc). `changes` is reported and stores nothing.
pub(super) fn refresh(
    conn: &mut Connection,
    input: &BuildInput,
    parser: &Parser,
    layer: &Layer,
    changes: Option<ChangeCounts>,
) -> anyhow::Result<BuildReport> {
    refresh_between(conn, input, parser, layer, changes, &|| {})
}

/// [`refresh`] with `between_plan_and_write` run after the history step and before the write lock
/// is taken (E4b1-R17): a test's place to let another connection write, or to see that no lock is
/// held. Production passes a no-op through [`refresh`].
pub(super) fn refresh_between(
    conn: &mut Connection,
    input: &BuildInput,
    parser: &Parser,
    layer: &Layer,
    changes: Option<ChangeCounts>,
    between_plan_and_write: &dyn Fn(),
) -> anyhow::Result<BuildReport> {
    let (base, paths) = match plan(conn, input, parser, layer).context("planning the refresh")? {
        RefreshPlan::Full(reason) => return full(conn, input, parser, layer, changes, reason),
        RefreshPlan::Incremental { base, paths } => (base, paths),
    };

    // Every read, parse and sidecar read happens before the write lock, as on the full path. The
    // key index's input needs the texts alone, so it is checked before anything is parsed: a
    // refresh that goes full parses each document once.
    let files = new_state(input, layer, &paths)?;
    let stored = match read_index_input(conn)? {
        Some(stored) if stored.base == base => stored,
        _ => return full(conn, input, parser, layer, changes, FullReason::BaseMoved),
    };
    let reread: BTreeMap<String, Vec<String>> = files
        .iter()
        .filter_map(|f| {
            f.text
                .as_ref()
                .ok()
                .map(|text| (f.rel_path.clone(), defined_tokens(text)))
        })
        .collect();
    if index_input_changed(&stored.tokens, &reread, &paths) {
        return full(
            conn,
            input,
            parser,
            layer,
            changes,
            FullReason::IndexChanged,
        );
    }
    let prepared = prepare(conn, input, parser, true, files)?;
    let mut tokens = stored.tokens;
    tokens.retain(|rel_path, _| !paths.contains(rel_path));
    tokens.extend(reread);
    let index = KeyIndex::from_tokens(stored.repo_name, tokens);

    let (walked, history_work) = history_step(conn, input, true)?;
    between_plan_and_write();

    let target = Base {
        commit_sha: input.commit.id().to_string(),
        inputs_digest: input
            .inputs_digest(parser.version)
            .context("digesting the refresh's inputs")?,
        layer: {
            let mut rows: Vec<(String, String, Option<String>)> = layer
                .rows
                .iter()
                .map(|row| {
                    (
                        row.rel_path.clone(),
                        row.state.to_owned(),
                        row.sha256.clone(),
                    )
                })
                .collect();
            rows.sort();
            rows
        },
    };
    let mut report = BuildReport {
        changes,
        history: history_work,
        work: RefreshWork::Incremental {
            reread: paths.len(),
        },
        ..BuildReport::default()
    };

    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .context("taking the write lock of the refresh")?;
    let now = read_base(&tx)?;
    if now.as_ref() != Some(&base) {
        if now.as_ref() == Some(&target) {
            // Another refresh wrote this target: dropping `tx` rolls back a transaction that
            // wrote nothing.
            report.work = RefreshWork::Incremental { reread: 0 };
            count_rows(&tx, &mut report)?;
            return Ok(report);
        }
        drop(tx);
        return full(conn, input, parser, layer, changes, FullReason::BaseMoved);
    }

    for rel_path in &paths {
        for (table, column) in DOCUMENT_TABLES {
            tx.prepare_cached(&format!("DELETE FROM {table} WHERE {column} = ?1"))?
                .execute([rel_path])
                .with_context(|| format!("deleting the {table} rows of {rel_path}"))?;
        }
        tx.prepare_cached("DELETE FROM problem WHERE origin = ?1")?
            .execute([rel_path])
            .with_context(|| format!("deleting the problem rows of {rel_path}"))?;
    }
    store_prepared(&tx, &prepared, &index, false, &mut report)?;
    tx.execute(
        "UPDATE checkout SET root = ?1, commit_sha = ?2, inputs_digest = ?3",
        params![
            input.root.to_string_lossy(),
            target.commit_sha,
            target.inputs_digest
        ],
    )
    .context("updating the checkout row")?;
    tx.execute("DELETE FROM worktree_layer", [])?;
    store_layer(&tx, &layer.rows)?;
    incremental::sync_cache_of_paths(&tx, &paths, &prepared.parsed)
        .context("writing the parse cache")?;
    // Under the write lock the reuse is checked again, as on the full path.
    history::settle(&tx, input.repo, input.commit, walked.as_ref())
        .context("writing the git history")?;
    count_rows(&tx, &mut report)?;
    tx.commit()?;
    Ok(report)
}

/// The full write path ([`rebuild_from`] with the cache), the commit's scan with `layer` laid over
/// it, reported as `Full(reason)`.
fn full(
    conn: &mut Connection,
    input: &BuildInput,
    parser: &Parser,
    layer: &Layer,
    changes: Option<ChangeCounts>,
    reason: FullReason,
) -> anyhow::Result<BuildReport> {
    let mut report = rebuild_from(
        conn,
        input,
        parser,
        true,
        changes,
        &|| {
            Ok(laid_over(
                scan_commit(input.repo, input.commit, &input.space)?,
                layer,
            ))
        },
        &layer.rows,
    )?;
    report.work = RefreshWork::Full(reason);
    Ok(report)
}

/// The new state of `paths`, as the full path's scan lists it: a path the layer removes is
/// absent, a path the layer has a file for is that file, and any other is the commit's
/// ([`scan_paths`]: absent when the commit holds no `.md` blob there). Sorted by path.
fn new_state(
    input: &BuildInput,
    layer: &Layer,
    paths: &BTreeSet<String>,
) -> anyhow::Result<Vec<ScannedFile>> {
    let upserts: BTreeMap<&str, &ScannedFile> = layer
        .upserts
        .iter()
        .map(|f| (f.rel_path.as_str(), f))
        .collect();
    let mut files: Vec<ScannedFile> = Vec::new();
    let mut from_commit: BTreeSet<String> = BTreeSet::new();
    for rel_path in paths {
        if layer.removed.contains(rel_path) {
            continue;
        }
        match upserts.get(rel_path.as_str()) {
            Some(file) => files.push((*file).clone()),
            None => {
                from_commit.insert(rel_path.clone());
            }
        }
    }
    files.extend(
        scan_paths(input.repo, input.commit, &input.space, &from_commit)
            .context("reading the changed paths of the commit")?,
    );
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(files)
}

/// What the key index is built from, as the index stores it, and the base it was read with.
struct IndexInput {
    base: Base,
    repo_name: RepoName,
    /// Every stored document, with the tokens of its `entry` rows (none for a document that
    /// defines none).
    tokens: BTreeMap<String, Vec<String>>,
}

/// The stored base, the stored repo name and every stored document's entry tokens, in one read
/// transaction; `None` when there is no `checkout` row. A base (the commit, the digest and the
/// layer) decides every stored row (E4b1-R3), so the tokens read with the plan's base are that
/// base's.
fn read_index_input(conn: &Connection) -> anyhow::Result<Option<IndexInput>> {
    // Dropped without a commit: a rollback of a transaction that wrote nothing.
    let tx = conn
        .unchecked_transaction()
        .context("opening the read transaction of the stored key index input")?;
    let Some(base) = read_base(&tx)? else {
        return Ok(None);
    };
    let name: String = tx
        .query_row("SELECT repo_name FROM checkout", [], |r| r.get(0))
        .context("reading the stored repo name")?;
    let repo_name = RepoName::parse(&name).context("the stored repo name")?;
    let mut tokens: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut statement = tx.prepare(
        "SELECT d.rel_path, e.token FROM document d LEFT JOIN entry e ON e.rel_path = d.rel_path",
    )?;
    let mut rows = statement.query([])?;
    while let Some(r) = rows.next()? {
        let defined = tokens.entry(r.get(0)?).or_default();
        if let Some(token) = r.get::<_, Option<String>>(1)? {
            defined.push(token);
        }
    }
    Ok(Some(IndexInput {
        base,
        repo_name,
        tokens,
    }))
}

/// Whether a path of `paths` changes what the key index is built from: it is a document on one
/// side alone (added, removed, skipped or no longer skipped), or the set of entry tokens it
/// defines differs (the order and repeats of the tokens do not count).
fn index_input_changed(
    stored: &BTreeMap<String, Vec<String>>,
    reread: &BTreeMap<String, Vec<String>>,
    paths: &BTreeSet<String>,
) -> bool {
    fn set(tokens: &[String]) -> BTreeSet<&str> {
        tokens.iter().map(String::as_str).collect()
    }
    paths.iter().any(|rel_path| {
        stored.get(rel_path).map(|t| set(t)) != reread.get(rel_path).map(|t| set(t))
    })
}

/// The stored base: the `checkout` row's commit and digest and the `worktree_layer` rows,
/// sorted; `None` when there is no `checkout` row. A stored path that is not UTF-8 is read
/// lossily: it then equals no base a plan makes, whose paths hold no U+FFFD.
fn read_base(conn: &Connection) -> anyhow::Result<Option<Base>> {
    let Some((commit_sha, inputs_digest)) = conn
        .query_row("SELECT commit_sha, inputs_digest FROM checkout", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()
        .context("reading the stored checkout")?
    else {
        return Ok(None);
    };
    let mut layer: Vec<(String, String, Option<String>)> = conn
        .prepare("SELECT rel_path, state, sha256 FROM worktree_layer")?
        .query_map([], |r| {
            let rel_path = match r.get_ref(0)? {
                ValueRef::Text(bytes) | ValueRef::Blob(bytes) => {
                    String::from_utf8_lossy(bytes).into_owned()
                }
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
    layer.sort();
    Ok(Some(Base {
        commit_sha,
        inputs_digest,
        layer,
    }))
}

/// Set the report's counts to the tables' totals (E4b1-R16).
fn count_rows(conn: &Connection, report: &mut BuildReport) -> anyhow::Result<()> {
    let total = |table: &str| -> anyhow::Result<usize> {
        let n: i64 = conn
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .with_context(|| format!("counting the {table} rows"))?;
        Ok(n as usize)
    };
    report.documents = total("document")?;
    report.entries = total("entry")?;
    report.edges = total("edge")?;
    report.chunks = total("chunk")?;
    report.skipped = total("skipped")?;
    report.problems = total("problem")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::*;
    use crate::librarian::derived::build::HistoryWork;
    use crate::librarian::derived::schema::{self, dump_all, open_in_memory};
    use crate::librarian::derived::testkit::{
        commit_files, committed_checkout, fixed_sig, repo_with, tree_of, FILE, LINK,
    };
    use crate::librarian::derived::worktree::update_with_working_tree;

    const ROOT: &str = "/fixture/root";
    const REPO_TOML: (&str, &str) = (".codescout/repo.toml", "name = \"home\"\n");

    type Dump = BTreeMap<String, Vec<Vec<String>>>;
    type Entries<'a> = &'a [(&'a str, u32, &'a [u8])];

    /// A repository whose commits a test names by id: the first is `HEAD`'s, and no ref moves
    /// after it.
    struct Fixture {
        _dir: tempfile::TempDir,
        repo: git2::Repository,
        first: git2::Oid,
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
        let first = repo.head().unwrap().peel_to_commit().unwrap().id();
        Fixture {
            _dir: dir,
            repo,
            first,
        }
    }

    impl Fixture {
        /// A commit holding exactly `files` (regular files) on top of `parents` (none: a root
        /// commit that shares no history with the others).
        fn commit(&self, parents: &[git2::Oid], files: &[(&str, &str)]) -> git2::Oid {
            let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, t)| (p, t.as_bytes())).collect();
            let parents: Vec<git2::Commit> = parents
                .iter()
                .map(|&id| self.repo.find_commit(id).unwrap())
                .collect();
            let parents: Vec<&git2::Commit> = parents.iter().collect();
            commit_files(&self.repo, &bytes, &parents, "next")
        }

        /// A child of `parent` holding exactly `entries` (`path`, `mode`, `bytes`).
        fn commit_entries(&self, parent: git2::Oid, entries: Entries) -> git2::Oid {
            let tree = self.repo.find_tree(tree_of(&self.repo, entries)).unwrap();
            let parent = self.repo.find_commit(parent).unwrap();
            let sig = fixed_sig();
            self.repo
                .commit(None, &sig, &sig, "next", &tree, &[&parent])
                .unwrap()
        }
    }

    /// A refresh of the index in `conn` to `oid` with no working-tree layer, `between` run
    /// between the plan and the write.
    fn refresh_with(
        conn: &mut Connection,
        repo: &git2::Repository,
        oid: git2::Oid,
        between: &dyn Fn(),
    ) -> BuildReport {
        let commit = repo.find_commit(oid).unwrap();
        let input = BuildInput::from_commit(repo, &commit, Path::new(ROOT)).unwrap();
        refresh_between(
            conn,
            &input,
            &Parser::PRODUCTION,
            &Layer::default(),
            None,
            between,
        )
        .unwrap()
    }

    /// [`refresh`] of the index in `conn` to `oid` with no working-tree layer.
    fn refresh_to(conn: &mut Connection, repo: &git2::Repository, oid: git2::Oid) -> BuildReport {
        let commit = repo.find_commit(oid).unwrap();
        let input = BuildInput::from_commit(repo, &commit, Path::new(ROOT)).unwrap();
        refresh(conn, &input, &Parser::PRODUCTION, &Layer::default(), None).unwrap()
    }

    /// The dump of a fresh index refreshed once to `oid`: the oracle (E4b1-R3).
    fn fresh_dump(repo: &git2::Repository, oid: git2::Oid) -> Dump {
        let mut conn = open_in_memory().unwrap();
        let report = refresh_to(&mut conn, repo, oid);
        assert_eq!(report.work, RefreshWork::Full(FullReason::NoCheckout));
        dump_all(&conn)
    }

    fn incremental(reread: usize) -> RefreshWork {
        RefreshWork::Incremental { reread }
    }

    fn count(conn: &Connection, sql: &str) -> u64 {
        conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap() as u64
    }

    /// The index file in `dir`, opened as production opens it: a second connection can open it.
    fn file_index(dir: &Path) -> (PathBuf, Connection) {
        let path = dir.join("derived.db");
        let conn = schema::open(&path).unwrap();
        (path, conn)
    }

    /// `words` words seeded by `seed`, one paragraph.
    fn paragraph(seed: &str, words: usize) -> String {
        (0..words)
            .map(|w| format!("w{seed}x{w}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Note `i` of 60: two entries, two citations of the next note, four paragraphs of about
    /// 1,500 characters (several chunks); `seed` varies the text of its third paragraph.
    fn note(i: usize, seed: &str) -> String {
        let next = (i + 1) % 60;
        format!(
            "# Note {i}\n\n## E-{a} — first\n\n{p1}\n\n{p2}\n\n## E-{b} — second\n\n\
             See [[note-{next:02}]] and [[note-{next:02}:E-{c}]].\n\n{p3}\n\n{p4}\n",
            a = i * 10 + 1,
            b = i * 10 + 2,
            c = next * 10 + 1,
            p1 = paragraph(&format!("{i}a"), 180),
            p2 = paragraph(&format!("{i}b"), 180),
            p3 = paragraph(&format!("{i}{seed}"), 180),
            p4 = paragraph(&format!("{i}d"), 180),
        )
    }

    // mutation: delete a table's rows of the reread paths and not insert them again (`chunk`), or
    // rewrite every table: the dump differs, or the change count is the whole index's.
    #[test]
    fn a_body_edit_rewrites_only_its_document() {
        let paths: Vec<String> = (0..60).map(|i| format!("docs/note-{i:02}.md")).collect();
        let first: Vec<String> = (0..60).map(|i| note(i, "c")).collect();
        let mut files: Vec<(&str, &str)> = vec![REPO_TOML];
        files.extend(
            paths
                .iter()
                .map(String::as_str)
                .zip(first.iter().map(String::as_str)),
        );
        let f = fixture(&files);
        let edited = note(7, "edited");
        files[1 + 7].1 = &edited;
        let next = f.commit(&[f.first], &files);

        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        assert!(
            count(&conn, "SELECT count(*) FROM chunk") >= 3 * 60,
            "precondition: several chunks per document"
        );
        let before = conn.total_changes();
        let report = refresh_to(&mut conn, &f.repo, next);
        let changed = conn.total_changes() - before;

        assert_eq!(report.work, incremental(1));
        assert_eq!(report.history, HistoryWork::Extended { commits: 1 });
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, next));
        let untouched = count(
            &conn,
            "SELECT (SELECT count(*) FROM document WHERE rel_path <> 'docs/note-07.md') \
             + (SELECT count(*) FROM entry WHERE rel_path <> 'docs/note-07.md') \
             + (SELECT count(*) FROM edge WHERE src_rel_path <> 'docs/note-07.md') \
             + (SELECT count(*) FROM chunk WHERE rel_path <> 'docs/note-07.md')",
        );
        assert!(
            changed < untouched,
            "{changed} rows changed; the 59 untouched documents hold {untouched}"
        );
        // The counts are the tables' totals (E4b1-R16).
        assert_eq!(report.documents, 60);
        assert_eq!(
            report.chunks as u64,
            count(&conn, "SELECT count(*) FROM chunk")
        );
        assert_eq!(report.entries, 120);
        assert_eq!(report.edges, 120);
    }

    /// The layered refresh at `HEAD` of the checkout at `root`.
    fn layered(conn: &mut Connection, root: &Path) -> BuildReport {
        let repo = git2::Repository::open(root).unwrap();
        let head = repo.head().unwrap().peel_to_commit().unwrap();
        let input = BuildInput::from_commit(&repo, &head, root).unwrap();
        update_with_working_tree(conn, &input).unwrap()
    }

    /// The dump of a fresh index given one layered refresh of the checkout at `root`.
    fn fresh_layered_dump(root: &Path) -> Dump {
        let mut conn = open_in_memory().unwrap();
        let report = layered(&mut conn, root);
        assert_eq!(report.work, RefreshWork::Full(FullReason::NoCheckout));
        dump_all(&conn)
    }

    // mutation: read a layer path from the commit instead of the working tree, or keep the stored
    // layer path out of the reread set: the edit or its revert is not seen.
    #[test]
    fn a_working_tree_edit_and_its_revert_refresh_proportionally() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        let a = "---\ntitle: A\n---\n# A\n\n## F-1 — an entry\n\nSee [[b]].\n";
        let edited = "---\ntitle: A edited\n---\n# A\n\n## F-1 — an entry\n\nSee [[b]] again.\n";
        committed_checkout(
            &root,
            &[REPO_TOML, ("docs/a.md", a), ("docs/b.md", "# B\n")],
        );
        let mut conn = open_in_memory().unwrap();
        layered(&mut conn, &root);

        std::fs::write(root.join("docs/a.md"), edited).unwrap();
        let report = layered(&mut conn, &root);
        assert_eq!(report.work, incremental(1));
        assert_eq!(report.history, HistoryWork::Reused);
        assert_eq!(dump_all(&conn), fresh_layered_dump(&root));
        let title: String = conn
            .query_row(
                "SELECT title FROM document WHERE rel_path = 'docs/a.md'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(title, "A edited");

        std::fs::write(root.join("docs/a.md"), a).unwrap();
        let report = layered(&mut conn, &root);
        assert_eq!(report.work, incremental(1));
        assert_eq!(dump_all(&conn), fresh_layered_dump(&root));
        assert_eq!(count(&conn, "SELECT count(*) FROM worktree_layer"), 0);
    }

    // mutation: diff from the new commit's parent instead of the stored commit: the reset is not
    // seen as the one edit it is.
    #[test]
    fn a_reset_to_an_unrelated_commit_refreshes_proportionally_and_equal() {
        let files = [
            REPO_TOML,
            ("docs/a.md", "# A\n\n## F-1 — one\n\nSee [[b]].\n"),
            ("docs/b.md", "# B\n\nplain\n"),
            ("docs/c.md", "# C\n\nSee [[a:F-1]].\n"),
        ];
        let f = fixture(&files);
        let mut edited = files;
        edited[2].1 = "# B\n\nedited on an orphan line\n";
        let orphan = f.commit(&[], &edited);

        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        let report = refresh_to(&mut conn, &f.repo, orphan);
        assert_eq!(report.work, incremental(1));
        assert_eq!(report.history, HistoryWork::Walked);
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, orphan));
    }

    /// A tracker whose frontmatter declares the sidecar `docs/s.yaml`.
    const DECLARING: &str =
        "---\nkind: tracker\nstatus: active\nexpects_augmentation: docs/s.yaml\n---\n# T\n";

    // mutation: keep the stored `augmentation` row, or the `problem` rows whose origin is a
    // reread path: the sidecar's new prompt, or its return after a removal, is not seen.
    #[test]
    fn an_edited_sidecar_alone_refreshes_equal() {
        let with = |prompt| {
            vec![
                REPO_TOML,
                ("docs/t.md", DECLARING),
                ("docs/s.yaml", prompt),
                ("docs/other.md", "# Other\n"),
            ]
        };
        let f = fixture(&with("prompt: P\n"));
        let edited = f.commit(&[f.first], &with("prompt: Q\n"));
        let removed = f.commit(
            &[edited],
            &[
                REPO_TOML,
                ("docs/t.md", DECLARING),
                ("docs/other.md", "# Other\n"),
            ],
        );
        let restored = f.commit(&[removed], &with("prompt: R\n"));

        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        let mut last = dump_all(&conn);
        for (name, oid) in [
            ("edited", edited),
            ("removed", removed),
            ("restored", restored),
        ] {
            let report = refresh_to(&mut conn, &f.repo, oid);
            assert_eq!(report.work, incremental(1), "{name}");
            let dump = dump_all(&conn);
            assert_eq!(dump, fresh_dump(&f.repo, oid), "{name}");
            assert_ne!(
                dump, last,
                "the premise: the {name} sidecar changes the index"
            );
            last = dump;
        }
    }

    type CacheRows = Vec<(String, String)>;

    fn cache_and_documents(conn: &Connection) -> (CacheRows, CacheRows) {
        let rows = |sql: &str| -> CacheRows {
            conn.prepare(sql)
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap()
        };
        (
            rows("SELECT sha256, rel_path FROM parse_cache ORDER BY rel_path, sha256"),
            rows("SELECT sha256, rel_path FROM document ORDER BY rel_path, sha256"),
        )
    }

    // mutation: write the cache with `sync_cache` over the reread documents alone, or leave the
    // cache rows of the reread paths as they were: the cache loses a document or keeps an old one.
    #[test]
    fn the_parse_cache_holds_exactly_the_documents_after_a_proportional_refresh() {
        let a1 = ("docs/a.md", "# A\n\nfirst\n");
        let b1 = ("docs/b.md", "# B\n\nfirst\n");
        let c = ("docs/c.md", "# C\n");
        let f = fixture(&[REPO_TOML, a1, b1, c]);
        let one = f.commit(
            &[f.first],
            &[REPO_TOML, ("docs/a.md", "# A\n\nsecond\n"), b1, c],
        );
        let two = f.commit(
            &[one],
            &[
                REPO_TOML,
                ("docs/a.md", "# A\n\nthird\n"),
                ("docs/b.md", "# B\n\nsecond\n"),
                c,
            ],
        );
        let back = f.commit(&[two], &[REPO_TOML, a1, b1, c]);

        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        for (oid, reread) in [(one, 1), (two, 2), (back, 2)] {
            let report = refresh_to(&mut conn, &f.repo, oid);
            assert_eq!(report.work, incremental(reread));
            let (cache, documents) = cache_and_documents(&conn);
            assert_eq!(cache, documents);
            assert_eq!(cache.len(), report.documents);
            assert_eq!(dump_all(&conn), fresh_dump(&f.repo, oid));
        }
    }

    /// Three states of one repository: `a` and `b` as first committed, `a` edited, `b` edited.
    fn three_states() -> (Fixture, git2::Oid, git2::Oid) {
        let a = ("docs/a.md", "# A\n\nfirst\n");
        let b = ("docs/b.md", "# B\n\nfirst\n");
        let f = fixture(&[REPO_TOML, a, b]);
        let a_edited = f.commit(
            &[f.first],
            &[REPO_TOML, ("docs/a.md", "# A\n\nsecond\n"), b],
        );
        let b_edited = f.commit(
            &[f.first],
            &[REPO_TOML, a, ("docs/b.md", "# B\n\nsecond\n")],
        );
        (f, a_edited, b_edited)
    }

    // mutation: skip the check of the base under the write lock: the plan from the first commit
    // rewrites `b` alone over the index another refresh moved to `a_edited`, which keeps its `a`.
    #[test]
    fn a_plan_made_before_another_refresh_falls_back_to_full() {
        let (f, a_edited, b_edited) = three_states();
        let dir = tempfile::tempdir().unwrap();
        let (path, mut conn) = file_index(dir.path());
        refresh_to(&mut conn, &f.repo, f.first);

        let report = refresh_with(&mut conn, &f.repo, b_edited, &|| {
            let mut other = schema::open(&path).unwrap();
            assert_eq!(
                refresh_to(&mut other, &f.repo, a_edited).work,
                incremental(1)
            );
        });

        assert_eq!(report.work, RefreshWork::Full(FullReason::BaseMoved));
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, b_edited));
    }

    // mutation: skip the check of the base under the write lock, or rewrite the paths although
    // the stored state is already the target: rows are written.
    #[test]
    fn a_refresh_whose_target_another_writer_already_wrote_commits_nothing() {
        let (f, a_edited, _) = three_states();
        let dir = tempfile::tempdir().unwrap();
        let (path, mut conn) = file_index(dir.path());
        refresh_to(&mut conn, &f.repo, f.first);

        let before = conn.total_changes();
        let report = refresh_with(&mut conn, &f.repo, a_edited, &|| {
            let mut other = schema::open(&path).unwrap();
            refresh_to(&mut other, &f.repo, a_edited);
        });

        assert_eq!(report.work, incremental(0));
        assert_eq!(conn.total_changes(), before, "no row written");
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, a_edited));
        assert_eq!(report.documents, 2);
    }

    // mutation: open the write transaction before the history step (the probe's lock attempt
    // fails), or run the history step on the write transaction (`extend` cannot open its read
    // transaction inside it, and the refresh fails).
    #[test]
    fn the_history_walk_never_runs_inside_the_write_lock() {
        let (f, a_edited, _) = three_states();
        let unrelated = f.commit(
            &[],
            &[
                REPO_TOML,
                ("docs/a.md", "# A\n\nfirst\n"),
                ("docs/b.md", "# B\n\nthird\n"),
            ],
        );
        let dir = tempfile::tempdir().unwrap();
        let (path, mut conn) = file_index(dir.path());
        refresh_to(&mut conn, &f.repo, f.first);

        let probed = Cell::new(0);
        // Runs after the history step and before the write lock: another connection takes the
        // write lock at once, so this one holds no lock after its history step.
        let probe = || {
            let other = Connection::open(&path).unwrap();
            other.busy_timeout(Duration::ZERO).unwrap();
            other
                .execute_batch("BEGIN IMMEDIATE; ROLLBACK;")
                .expect("the write lock is free between the history step and the write");
            probed.set(probed.get() + 1);
        };
        let report = refresh_with(&mut conn, &f.repo, a_edited, &probe);
        assert_eq!(report.history, HistoryWork::Extended { commits: 1 });
        assert_eq!(report.work, incremental(1));
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, a_edited));

        let report = refresh_with(&mut conn, &f.repo, unrelated, &probe);
        assert_eq!(report.history, HistoryWork::Walked);
        assert_eq!(report.work, incremental(2));
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, unrelated));
        assert_eq!(probed.get(), 2);
    }

    // mutation: compare the stored documents alone, or the token lists in order, or skip the
    // check: an added or removed document, or a changed token set, is written proportionally and
    // the other documents' edges keep what the old index gave them.
    #[test]
    fn an_index_input_change_runs_full_until_task_5() {
        let a = ("docs/a.md", "# A\n\n## F-1 — one\n\n## F-2 — two\n");
        let b = ("docs/b.md", "# B\n\nSee [[c]], [[a:F-1]] and [[a:F-3]].\n");
        let c = ("docs/c.md", "# C\n");
        let f = fixture(&[REPO_TOML, a, b]);
        let added = f.commit(&[f.first], &[REPO_TOML, a, b, c]);
        let tokens = f.commit(
            &[added],
            &[
                REPO_TOML,
                ("docs/a.md", "# A\n\n## F-3 — three\n\n## F-2 — two\n"),
                b,
                c,
            ],
        );
        let reordered = f.commit(
            &[tokens],
            &[
                REPO_TOML,
                (
                    "docs/a.md",
                    "# A\n\n## F-2 — two\n\nmoved\n\n## F-3 — three\n",
                ),
                b,
                c,
            ],
        );
        let removed = f.commit(
            &[reordered],
            &[
                REPO_TOML,
                (
                    "docs/a.md",
                    "# A\n\n## F-2 — two\n\nmoved\n\n## F-3 — three\n",
                ),
                b,
            ],
        );

        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        for (name, oid, work) in [
            (
                "a document added",
                added,
                RefreshWork::Full(FullReason::IndexChanged),
            ),
            (
                "a token set changed",
                tokens,
                RefreshWork::Full(FullReason::IndexChanged),
            ),
            (
                "the same tokens in another order",
                reordered,
                incremental(1),
            ),
            (
                "a document removed",
                removed,
                RefreshWork::Full(FullReason::IndexChanged),
            ),
        ] {
            let report = refresh_to(&mut conn, &f.repo, oid);
            assert_eq!(report.work, work, "{name}");
            assert_eq!(dump_all(&conn), fresh_dump(&f.repo, oid), "{name}");
        }
    }

    // mutation: keep the stored `skipped` rows of the reread paths: the old reason stays beside
    // the new one.
    #[test]
    fn a_skip_that_changes_its_reason_refreshes_proportionally() {
        let f = fixture_of(&[
            (REPO_TOML.0, FILE, REPO_TOML.1.as_bytes()),
            ("docs/a.md", FILE, b"# A\n"),
            ("docs/s.md", LINK, b"a.md"),
        ]);
        let next = f.commit_entries(
            f.first,
            &[
                (REPO_TOML.0, FILE, REPO_TOML.1.as_bytes()),
                ("docs/a.md", FILE, b"# A\n"),
                ("docs/s.md", FILE, b"\xff\xfe not utf-8"),
            ],
        );
        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        let report = refresh_to(&mut conn, &f.repo, next);
        assert_eq!(report.work, incremental(1));
        assert_eq!(report.skipped, 1);
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, next));
    }

    // mutation: a derived table that neither `DOCUMENT_TABLES` nor the rest of the proportional
    // write covers: its rows of a reread path would be kept.
    #[test]
    fn the_proportional_write_covers_every_derived_table() {
        let mut covered: Vec<&str> = DOCUMENT_TABLES.iter().map(|&(table, _)| table).collect();
        // `problem` by `origin`, the one `checkout` row by update, `worktree_layer` replaced.
        covered.extend(["problem", "checkout", "worktree_layer"]);
        covered.sort();
        let mut derived = crate::librarian::derived::build::DERIVED_TABLES.to_vec();
        derived.sort();
        assert_eq!(covered, derived);
    }
}
