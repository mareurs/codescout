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
//!    the layer has one, the commit's otherwise ([`scan_paths`]).
//! 3. The stored base, repo name and every stored document's entry tokens, in one read
//!    transaction: a base that is no longer the plan's runs the full path (`BaseMoved`) before
//!    anything is parsed. Then, on the texts alone, whether the key index's input changes: whether
//!    each planned path is a document in the stored index and in the new state, and the set of
//!    entry tokens it defines in each.
//! 4. Each reread document's parse products, from the cache or parsed, and its sidecar, made as
//!    the full path makes them ([`prepare`]); then the key index of the new state, built from the
//!    stored tokens of the unchanged documents and the new tokens of the reread ones.
//! 5. The history step ([`history_step`]), outside every write transaction.
//! 6. `BEGIN IMMEDIATE`, and the stored base read again (E4b1-R8): when it is the plan's, the write
//!    goes on; when it is the target's, another refresh wrote what this one would, and nothing is
//!    written (`Incremental { reread: 0 }`); any other base rolls back and runs the full path
//!    (`BaseMoved`).
//! 7. Under the lock: the planned paths' rows deleted from each table that names a document
//!    ([`DOCUMENT_TABLES`]) and their `problem` rows by `origin`; the new rows stored by
//!    [`store_prepared`] (the full path's own writes) against the new key index; when step 3 found
//!    the key index's input changed, the rows of the unchanged documents that depend on it brought
//!    to the new index ([`reresolve`]: every `owner_key`, the edges the index decides, the problems
//!    with no `origin`; only the rows that differ are written); the `checkout` row's root, commit
//!    and digest updated (the repo name and its source are part of the digest, so they are
//!    unchanged); `worktree_layer` replaced; the planned paths' parse-cache rows synced
//!    ([`incremental::sync_cache_of_paths`]); the history settled; the report's counts taken as
//!    the tables' totals (E4b1-R16).
//!
//! The key index is the one a full build makes over the new state, and every row that depends on
//! it is either stored against it or re-resolved, so the result dumps equal to a fresh index
//! refreshed once to the same commit and layer (E4b1-R3). With the key index's input unchanged,
//! the stored rows of the unchanged documents already agree with it, and the re-resolution is
//! skipped.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::Context;
use rusqlite::types::ValueRef;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};

use super::build::{
    collection_readme_of, edge_dst_key, edge_kind, history_step, insert_problem, json_array,
    prepare, problem_row, rebuild_from, reference_of_edge, store_layer, store_prepared, BuildInput,
    BuildReport, ChangeCounts, CollectionKgFacts, CollectionReadmeFacts, FullReason, Parser,
    Prepared, RefreshWork,
};
use super::changes::{plan, Base, RefreshPlan};
use super::history;
use super::incremental::{self, CacheKey};
use super::scan::{blob_text, scan_commit, scan_paths, ScannedFile};
use super::worktree::{laid_over, stored_skips_match, Layer};
use crate::librarian::identity::index::{defined_tokens, KeyIndex};
use crate::librarian::identity::key::{is_folder_index, key_of, Key};
use crate::librarian::identity::repo_name::RepoName;
use crate::librarian::lifecycle::layout::{place, Role};
use crate::markdown::frontmatter;

/// The tables whose rows each belong to one document, and the column that names it: a
/// proportional write deletes the rows of the reread paths from each. `problem` is not here: its
/// rows of one document are those whose `origin` is the document.
const DOCUMENT_TABLES: [(&str, &str); 9] = [
    ("anchor", "src_rel_path"),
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
    // key index's input is compared on the texts, before anything is parsed: a base that moved
    // goes full with nothing parsed twice.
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
    let index_changed = index_input_changed(&stored.tokens, &reread, &paths);
    let prepared = prepare(conn, input, parser, true, files)?;
    let collection_schemas =
        resolve_collection_schemas(conn, input, parser, layer, &paths, &prepared)?;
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
        // The layer's rows do not say which skip a path is, so the target is also the stored
        // state only when the stored skip reasons are the layer's.
        if now.as_ref() == Some(&target) && stored_skips_match(&tx, layer)? {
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
    store_prepared(
        &tx,
        &prepared,
        &index,
        &collection_schemas,
        false,
        &mut report,
    )?;
    if index_changed {
        reresolve(&tx, &index, &mut report)
            .context("re-resolving the rows the key index decides")?;
    }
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

/// The kinds of a stored edge whose row the key index decides: a `File` or `Entry` citation of
/// this repository. The other kinds are decided by the document that holds the edge, so a
/// proportional write that leaves the document unchanged leaves them as they are: `local` (a bare
/// token resolves against its own document's tokens and key), `cross_repo` (the repo name, part of
/// the inputs digest) and `malformed` (the text alone). A bare token its document does not define
/// stores no edge.
const INDEX_EDGE_KINDS: [&str; 6] = [
    "file",
    "entry",
    "unknown_key",
    "key_collision",
    "undefined_token",
    "ambiguous_token",
];

/// Bring every row that depends on the key index to what `index` gives it (E4b1-R9), writing only
/// the rows that differ: each document's `owner_key`, the `kind` and `dst_key` of each edge of
/// [`INDEX_EDGE_KINDS`] (its citation read back by [`reference_of_edge`] and resolved from its
/// `src_rel_path`, as the full path resolves it), and the problems with no `origin` (replaced
/// together when they differ as a multiset). It runs under the write lock after the reread
/// documents are stored, so their rows already agree with `index` and are not written again.
fn reresolve(tx: &Connection, index: &KeyIndex, report: &mut BuildReport) -> anyhow::Result<()> {
    let owners: Vec<(String, Option<String>)> = tx
        .prepare("SELECT rel_path, owner_key FROM document")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()
        .context("reading the stored owner keys")?;
    for (rel_path, stored) in owners {
        let owner = key_of(&rel_path)
            .ok()
            .and_then(|key| index.owner(&key))
            .map(Key::as_str);
        if owner != stored.as_deref() {
            tx.prepare_cached("UPDATE document SET owner_key = ?2 WHERE rel_path = ?1")?
                .execute(params![rel_path, owner])
                .with_context(|| format!("updating the owner key of {rel_path}"))?;
        }
    }

    let kinds = INDEX_EDGE_KINDS
        .iter()
        .map(|kind| format!("'{kind}'"))
        .collect::<Vec<_>>()
        .join(", ");
    type StoredEdge = (
        String,
        i64,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let edges: Vec<StoredEdge> = tx
        .prepare(&format!(
            "SELECT src_rel_path, ord, kind, target_repo, target_key, target_token, dst_key \
             FROM edge WHERE kind IN ({kinds})"
        ))?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()
        .context("reading the stored edges the key index decides")?;
    for (src_rel_path, ord, kind, repo, key, token, dst_key) in edges {
        let reference = reference_of_edge(repo.as_deref(), key.as_deref(), token.as_deref())
            .with_context(|| format!("reading back edge {ord} of {src_rel_path}"))?;
        let resolution = index.resolve(&src_rel_path, &reference);
        let new_kind = edge_kind(&resolution)
            .with_context(|| format!("edge {ord} of {src_rel_path} resolves to no edge"))?;
        let new_dst = edge_dst_key(&resolution);
        if (new_kind, new_dst) != (kind.as_str(), dst_key.as_deref()) {
            tx.prepare_cached(
                "UPDATE edge SET kind = ?3, dst_key = ?4 WHERE src_rel_path = ?1 AND ord = ?2",
            )?
            .execute(params![src_rel_path, ord, new_kind, new_dst])
            .with_context(|| format!("updating edge {ord} of {src_rel_path}"))?;
        }
    }

    type ProblemCells = (String, Option<String>, String);
    let mut stored: Vec<ProblemCells> = tx
        .prepare("SELECT kind, \"key\", rel_paths FROM problem WHERE origin IS NULL")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()
        .context("reading the stored key index problems")?;
    stored.sort();
    let mut new: Vec<ProblemCells> = index
        .problems()
        .iter()
        .map(|problem| {
            let (kind, key, rel_paths, _) = problem_row(problem);
            (kind.to_owned(), key, json_array(&rel_paths))
        })
        .collect();
    new.sort();
    if new != stored {
        tx.execute("DELETE FROM problem WHERE origin IS NULL", [])
            .context("deleting the stored key index problems")?;
        for problem in index.problems() {
            insert_problem(tx, report, problem_row(problem))
                .context("storing a key index problem")?;
        }
    }
    Ok(())
}

/// Resolve `collection_dir -> Option<CollectionKgFacts>` for every collection touched by
/// `prepared`, combining reread readmes in `prepared` with unchanged stored readmes (read from
/// `parse_cache`, or directly from layer/commit text without invoking `parser.parse` when the
/// cache was cleared).
fn resolve_collection_schemas(
    conn: &Connection,
    input: &BuildInput,
    parser: &Parser,
    layer: &Layer,
    paths: &BTreeSet<String>,
    prepared: &Prepared,
) -> anyhow::Result<BTreeMap<String, Option<CollectionKgFacts>>> {
    let needed_dirs: BTreeSet<String> = prepared
        .documents
        .iter()
        .filter_map(|doc| match place(&doc.rel_path) {
            Some(Ok(pl)) if matches!(pl.role, Role::Entry | Role::CollectionReadme) => {
                Some(pl.collection_dir)
            }
            _ => None,
        })
        .collect();
    if needed_dirs.is_empty() {
        return Ok(BTreeMap::new());
    }

    let mut candidates: Vec<(String, CollectionReadmeFacts)> = prepared
        .documents
        .iter()
        .zip(&prepared.parsed)
        .filter_map(|(doc, parsed)| {
            let facts = parsed.products.collection_readme.as_ref()?;
            needed_dirs
                .contains(&facts.collection_dir)
                .then(|| (doc.rel_path.clone(), facts.clone()))
        })
        .collect();

    let rules_hash = incremental::rules_hash(&input.rules);
    let layer_upserts: BTreeMap<&str, &str> = layer
        .upserts
        .iter()
        .filter_map(|f| {
            f.text
                .as_ref()
                .ok()
                .map(|t| (f.rel_path.as_str(), t.as_str()))
        })
        .collect();

    for dir in &needed_dirs {
        let low = format!("{dir}/");
        // `'0'` is ASCII 0x30, immediately after `'/'` (0x2F), bounding direct and nested children.
        let high = format!("{dir}0");
        let stored_readmes: Vec<(String, String)> = conn
            .prepare_cached(
                "SELECT rel_path, sha256 FROM document \
                 WHERE rel_path >= ?1 AND rel_path < ?2 ORDER BY rel_path",
            )?
            .query_map(params![low, high], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()
            .with_context(|| format!("reading stored readmes of {dir}"))?;
        for (rel_path, sha256) in stored_readmes {
            if paths.contains(&rel_path) || !is_folder_index(&rel_path) {
                continue;
            }
            let Some(Ok(pl)) = place(&rel_path) else {
                continue;
            };
            if pl.role != Role::CollectionReadme || &pl.collection_dir != dir {
                continue;
            }
            let key = CacheKey {
                sha256,
                rel_path: rel_path.clone(),
                rules_hash: rules_hash.clone(),
                parser_version: parser.version.to_owned(),
            };
            let facts = match incremental::load(conn, &key)? {
                Some(cached) => cached.collection_readme,
                None => {
                    let text = match layer_upserts.get(rel_path.as_str()) {
                        Some(t) => Some((*t).to_owned()),
                        None => blob_text(input.repo, input.commit, &rel_path)?,
                    };
                    let fm = text
                        .as_deref()
                        .and_then(|t| frontmatter::parse(t).ok())
                        .and_then(|(fm, _)| fm);
                    collection_readme_of(&rel_path, fm.as_ref())
                }
            };
            if let Some(facts) = facts {
                candidates.push((rel_path, facts));
            }
        }
    }

    candidates.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = BTreeMap::new();
    for (_, facts) in candidates {
        out.entry(facts.collection_dir).or_insert(facts.kg);
    }
    Ok(out)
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

    // A dirty file whose layer row (state and hash) is the one the index stored has the rows the
    // index holds: a refresh does not read it again. This is what a checkout with hundreds of
    // dirty documents pays on every call otherwise (about 17 ms each). A commit that changes the
    // committed text of a dirty file names its path, and the path is read again.
    // mutation: put every stored and every new layer path into the reread set again: the second
    // refresh reads two paths, not none; or leave out a path whose hash changed: its edit is not
    // seen and the dump differs from the fresh one; or leave out the paths of the tree diff.
    #[test]
    fn a_dirty_file_whose_layer_row_did_not_change_is_not_read_again() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        let doc =
            |t: &str| format!("---\ntitle: {t}\n---\n# {t}\n\n## F-1 — an entry\n\nSee [[c]].\n");
        let (a, b) = (doc("A"), doc("B"));
        committed_checkout(
            &root,
            &[
                REPO_TOML,
                ("docs/a.md", &a),
                ("docs/b.md", &b),
                ("docs/c.md", "# C\n"),
            ],
        );
        let title = |conn: &Connection, rel: &str| -> String {
            conn.query_row(
                "SELECT title FROM document WHERE rel_path = ?1",
                [rel],
                |r| r.get(0),
            )
            .unwrap()
        };
        let mut conn = open_in_memory().unwrap();
        layered(&mut conn, &root);

        // Two files become dirty: both are new in the layer, so both are read.
        std::fs::write(root.join("docs/a.md"), doc("A one")).unwrap();
        std::fs::write(root.join("docs/b.md"), doc("B one")).unwrap();
        let report = layered(&mut conn, &root);
        assert_eq!(report.work, incremental(2));

        // Nothing changed since: nothing is read.
        let report = layered(&mut conn, &root);
        assert_eq!(report.work, incremental(0));
        assert_eq!(dump_all(&conn), fresh_layered_dump(&root));

        // One of the two changes again: that one is read, and the other is not.
        std::fs::write(root.join("docs/b.md"), doc("B two")).unwrap();
        let report = layered(&mut conn, &root);
        assert_eq!(report.work, incremental(1));
        assert_eq!(dump_all(&conn), fresh_layered_dump(&root));
        assert_eq!(title(&conn, "docs/b.md"), "B two");
        assert_eq!(title(&conn, "docs/a.md"), "A one");

        // One reverts to the commit's text: it leaves the layer, so it is read; the other stays.
        std::fs::write(root.join("docs/a.md"), &a).unwrap();
        let report = layered(&mut conn, &root);
        assert_eq!(report.work, incremental(1));
        assert_eq!(dump_all(&conn), fresh_layered_dump(&root));
        assert_eq!(title(&conn, "docs/a.md"), "A");
        assert_eq!(title(&conn, "docs/b.md"), "B two");

        // A commit that changes the committed text of a dirty file names its path: it is read
        // again, though its layer row is the stored one.
        let dirty_c = "---\ntitle: C dirty\n---\n# C dirty\n";
        std::fs::write(root.join("docs/c.md"), dirty_c).unwrap();
        let report = layered(&mut conn, &root);
        assert_eq!(report.work, incremental(1));
        std::fs::write(root.join("docs/c.md"), "# C committed again\n").unwrap();
        for args in [
            &["add", "docs/c.md"][..],
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.com",
                "commit",
                "--quiet",
                "-m",
                "c again",
            ],
        ] {
            let status = std::process::Command::new("git")
                .args(args)
                .current_dir(&root)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?}");
        }
        std::fs::write(root.join("docs/c.md"), dirty_c).unwrap();
        let report = layered(&mut conn, &root);
        assert_eq!(
            report.work,
            incremental(1),
            "c.md is in the diff of the commit"
        );
        assert_eq!(dump_all(&conn), fresh_layered_dump(&root));
        assert_eq!(title(&conn, "docs/c.md"), "C dirty");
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

    /// A layer of one file, `docs/b.md`, skipped for `reason`: the row is `(docs/b.md, modified,
    /// NULL)` whatever the reason.
    fn skip_layer(reason: crate::librarian::derived::scan::Skip) -> Layer {
        Layer {
            upserts: vec![ScannedFile {
                rel_path: "docs/b.md".to_owned(),
                sha256: String::new(),
                text: Err(reason),
            }],
            removed: BTreeSet::new(),
            rows: vec![crate::librarian::derived::worktree::LayerRow {
                rel_path: "docs/b.md".to_owned(),
                state: "modified",
                sha256: None,
            }],
        }
    }

    // A skip's layer row does not say which skip it is. mutation: take a stored base equal to the
    // target in `(rel_path, state, sha256)` for the target, whatever the stored skip reasons: the
    // `symlink` row of the other writer stays where this refresh's `read_refused` belongs.
    #[test]
    fn a_target_another_writer_wrote_with_another_skip_reason_is_not_ours() {
        use crate::librarian::derived::scan::Skip;
        let f = fixture(&[REPO_TOML, ("docs/a.md", "# A\n"), ("docs/b.md", "# B\n")]);
        let dir = tempfile::tempdir().unwrap();
        let (path, mut conn) = file_index(dir.path());
        refresh_to(&mut conn, &f.repo, f.first);
        let commit = f.repo.find_commit(f.first).unwrap();
        let input = BuildInput::from_commit(&f.repo, &commit, Path::new(ROOT)).unwrap();

        let report = refresh_between(
            &mut conn,
            &input,
            &Parser::PRODUCTION,
            &skip_layer(Skip::ReadRefused),
            None,
            &|| {
                let mut other = schema::open(&path).unwrap();
                let other_layer = skip_layer(Skip::Symlink);
                refresh(&mut other, &input, &Parser::PRODUCTION, &other_layer, None).unwrap();
            },
        )
        .unwrap();

        assert_eq!(report.work, RefreshWork::Full(FullReason::BaseMoved));
        let mut oracle = open_in_memory().unwrap();
        let layer = skip_layer(Skip::ReadRefused);
        refresh(&mut oracle, &input, &Parser::PRODUCTION, &layer, None).unwrap();
        assert_eq!(dump_all(&conn), dump_all(&oracle));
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
    /// `(kind, dst_key)` of the edge `ord` of the document at `src`.
    fn edge(conn: &Connection, src: &str, ord: i64) -> (String, Option<String>) {
        conn.query_row(
            "SELECT kind, dst_key FROM edge WHERE src_rel_path = ?1 AND ord = ?2",
            params![src, ord],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
    }

    fn owner_key(conn: &Connection, rel_path: &str) -> Option<String> {
        conn.query_row(
            "SELECT owner_key FROM document WHERE rel_path = ?1",
            [rel_path],
            |r| r.get(0),
        )
        .unwrap()
    }

    fn kind_and_dst(kind: &str, dst: Option<&str>) -> (String, Option<String>) {
        (kind.to_owned(), dst.map(str::to_owned))
    }

    /// One commit of `files` on `parent`, a refresh of `conn` to it that must reread `reread`
    /// paths proportionally, and the dump of the result against a fresh index's.
    fn proportional_step(
        conn: &mut Connection,
        f: &Fixture,
        parent: &mut git2::Oid,
        name: &str,
        files: &[(&str, &str)],
        reread: usize,
    ) {
        let oid = f.commit(&[*parent], files);
        *parent = oid;
        let report = refresh_to(conn, &f.repo, oid);
        assert_eq!(report.work, incremental(reread), "{name}");
        assert_eq!(dump_all(conn), fresh_dump(&f.repo, oid), "{name}");
    }

    // mutation: skip the re-resolution of `owner_key`, or of the `ambiguous_token` edges, or of
    // the problems with no origin, or keep the old origin-NULL rows beside the new ones, or build
    // the index from the reread documents alone: an unchanged document keeps what the old index
    // gave it.
    #[test]
    fn index_changes_reach_unchanged_documents() {
        let a = (
            "docs/a.md",
            "# A\n\nSee [[c]], [[led:T-1]] and [[ledger:T-9]].\n",
        );
        let x = ("docs/led/x.md", "# X\n\n## T-1 — x\n");
        let ledger = "# Ledger\n\n## T-8 — eight\n";
        let appended = format!("{ledger}\n## T-9 — nine\n");
        let c = ("docs/c.md", "# C\n");
        let more = ("docs/more/c.md", "# C again\n");
        let readme = ("docs/led/README.md", "# Led\n");
        let y = ("docs/led/y.md", "# Y\n\n## T-1 — y\n");
        let f = fixture(&[REPO_TOML, a, x, ("docs/ledger.md", ledger)]);
        let mut parent = f.first;
        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        assert_eq!(
            edge(&conn, "docs/a.md", 0),
            kind_and_dst("unknown_key", None)
        );
        assert_eq!(
            edge(&conn, "docs/a.md", 1),
            kind_and_dst("unknown_key", None)
        );
        assert_eq!(
            edge(&conn, "docs/a.md", 2),
            kind_and_dst("undefined_token", None)
        );
        assert_eq!(owner_key(&conn, "docs/led/x.md"), None);
        let index_problems =
            |conn: &Connection| count(conn, "SELECT count(*) FROM problem WHERE origin IS NULL");

        proportional_step(
            &mut conn,
            &f,
            &mut parent,
            "a new document defines the key an unchanged one cites",
            &[REPO_TOML, a, x, ("docs/ledger.md", ledger), c],
            1,
        );
        assert_eq!(edge(&conn, "docs/a.md", 0), kind_and_dst("file", Some("c")));

        proportional_step(
            &mut conn,
            &f,
            &mut parent,
            "a second document takes the key",
            &[REPO_TOML, a, x, ("docs/ledger.md", ledger), c, more],
            1,
        );
        assert_eq!(
            edge(&conn, "docs/a.md", 0),
            kind_and_dst("key_collision", None)
        );
        assert_eq!(index_problems(&conn), 1, "the duplicate_key row");

        proportional_step(
            &mut conn,
            &f,
            &mut parent,
            "a folder index appears",
            &[REPO_TOML, a, x, ("docs/ledger.md", ledger), c, more, readme],
            1,
        );
        assert_eq!(owner_key(&conn, "docs/led/x.md").as_deref(), Some("led"));
        assert_eq!(
            edge(&conn, "docs/a.md", 1),
            kind_and_dst("entry", Some("x"))
        );

        proportional_step(
            &mut conn,
            &f,
            &mut parent,
            "an entry section is appended to a cited ledger",
            &[
                REPO_TOML,
                a,
                x,
                ("docs/ledger.md", &appended),
                c,
                more,
                readme,
            ],
            1,
        );
        assert_eq!(
            edge(&conn, "docs/a.md", 2),
            kind_and_dst("entry", Some("ledger"))
        );

        proportional_step(
            &mut conn,
            &f,
            &mut parent,
            "a second owned document defines the cited token",
            &[
                REPO_TOML,
                a,
                x,
                ("docs/ledger.md", &appended),
                c,
                more,
                readme,
                y,
            ],
            1,
        );
        assert_eq!(
            edge(&conn, "docs/a.md", 1),
            kind_and_dst("ambiguous_token", None)
        );

        proportional_step(
            &mut conn,
            &f,
            &mut parent,
            "the second definer and the second holder of the key leave",
            &[REPO_TOML, a, x, ("docs/ledger.md", &appended), c, readme],
            2,
        );
        assert_eq!(edge(&conn, "docs/a.md", 0), kind_and_dst("file", Some("c")));
        assert_eq!(
            edge(&conn, "docs/a.md", 1),
            kind_and_dst("entry", Some("x"))
        );
        assert_eq!(index_problems(&conn), 0, "the duplicate_key row is gone");
    }
    // mutation: compare only the kind of a re-resolved edge, not its `dst_key`: an `entry` edge
    // whose definer moves to another key keeps the old key.
    #[test]
    fn an_entry_edge_follows_its_definer_to_another_key() {
        let a = ("docs/a.md", "# A\n\nSee [[led:T-1]].\n");
        let readme = ("docs/led/README.md", "# Led\n");
        let definer = "# X\n\n## T-1 — x\n";
        let f = fixture(&[REPO_TOML, a, readme, ("docs/led/x.md", definer)]);
        let mut parent = f.first;
        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        assert_eq!(
            edge(&conn, "docs/a.md", 0),
            kind_and_dst("entry", Some("x")),
            "the premise"
        );

        proportional_step(
            &mut conn,
            &f,
            &mut parent,
            "the definer of the cited token is renamed",
            &[REPO_TOML, a, readme, ("docs/led/z.md", definer)],
            2,
        );
        assert_eq!(
            edge(&conn, "docs/a.md", 0),
            kind_and_dst("entry", Some("z")),
            "the kind stays `entry`, the stored key follows the definer"
        );
    }

    // mutation: write every `owner_key` and every edge the key index decides, or replace the
    // problems with no origin, whether or not they differ: the change count is the whole index's.
    #[test]
    fn an_index_change_writes_only_the_rows_it_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
        // Notes 0 to 58 committed: note 58 cites the absent note 59 twice.
        let texts: Vec<(String, String)> = (0..59)
            .map(|i| (format!("docs/note-{i:02}.md"), note(i, "c")))
            .collect();
        // A document with an invalid key: the key index has a problem row to keep.
        let mut files: Vec<(&str, &str)> = vec![REPO_TOML, ("docs/Bad Name.md", "# Bad\n")];
        files.extend(texts.iter().map(|(p, t)| (p.as_str(), t.as_str())));
        committed_checkout(&root, &files);
        let mut conn = open_in_memory().unwrap();
        layered(&mut conn, &root);
        assert_eq!(edge(&conn, "docs/note-58.md", 0).0, "unknown_key");
        assert_eq!(
            count(&conn, "SELECT count(*) FROM problem WHERE origin IS NULL"),
            1
        );

        std::fs::write(root.join("docs/note-59.md"), note(59, "c")).unwrap();
        let before = conn.total_changes();
        let report = layered(&mut conn, &root);
        let changed = conn.total_changes() - before;

        assert_eq!(report.work, incremental(1));
        assert_eq!(
            report.history,
            HistoryWork::Reused,
            "no history row written"
        );
        assert_eq!(dump_all(&conn), fresh_layered_dump(&root));
        assert_eq!(
            edge(&conn, "docs/note-58.md", 0),
            kind_and_dst("file", Some("note-59"))
        );
        assert_eq!(
            edge(&conn, "docs/note-58.md", 1),
            kind_and_dst("entry", Some("note-59"))
        );
        let own = count(
            &conn,
            "SELECT (SELECT count(*) FROM entry WHERE rel_path = 'docs/note-59.md') \
             + (SELECT count(*) FROM edge WHERE src_rel_path = 'docs/note-59.md') \
             + (SELECT count(*) FROM chunk WHERE rel_path = 'docs/note-59.md')",
        );
        // The new document's rows (its entries, edges and chunks, and its `document` row), its
        // layer row, its cache row, the checkout row and the two edges of note 58: nothing else.
        // The `problem` row of `docs/Bad Name.md` is not rewritten.
        assert_eq!(
            changed,
            own + 1 + 1 + 1 + 1 + 2,
            "rows changed; the new document holds {own} besides its document row"
        );
    }

    // mutation: read the tokens with an inner join (a document that defines no entry is not in
    // the index), or of the valid-key documents alone, or one token per document: the index made
    // from the stored rows resolves or reports otherwise than the one made from the texts.
    #[test]
    fn stored_entry_rows_give_the_same_index_as_the_texts() {
        use crate::librarian::identity::grammar::Reference;
        use crate::librarian::identity::index::DocInput;
        use crate::librarian::identity::key::Key;

        let docs: [(&str, &str); 8] = [
            (
                "docs/trackers/ledgers/readme.md",
                "# Ledgers\n\n## L-1 — top\n",
            ),
            (
                "docs/trackers/ledgers/frictions/readme.md",
                "# Frictions\n\n## FR-1 — in the index\n",
            ),
            (
                "docs/trackers/ledgers/frictions/2026-11-11-fr-two.md",
                "## FR-2 — own file\n\n## FR-2 — again\n\n## FR-4 — more\n",
            ),
            ("docs/trackers/ledgers/logs/a-log.md", "## F-1 — a\n"),
            ("docs/trackers/ledgers/logs/b-log.md", "## F-1 — b\n"),
            ("docs/one/dup.md", "## D-1 — one\n"),
            ("docs/two/dup.md", "# Two, no entry\n"),
            ("docs/Bad Name.md", "## X-1 — in a bad name\n"),
        ];
        let mut files = vec![REPO_TOML];
        files.extend(docs);
        let f = fixture(&files);
        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);

        let stored = read_index_input(&conn).unwrap().unwrap();
        let mut paths: Vec<&str> = docs.iter().map(|d| d.0).collect();
        paths.sort_unstable();
        assert_eq!(
            stored.tokens.keys().map(String::as_str).collect::<Vec<_>>(),
            paths,
            "every document, the one with no entry and the one with an invalid key included"
        );
        let home = RepoName::parse("home").unwrap();
        assert_eq!(stored.repo_name, home);
        let from_rows = KeyIndex::from_tokens(stored.repo_name, stored.tokens);
        let from_texts = KeyIndex::build(
            home,
            docs.iter().map(|&(rel_path, text)| DocInput {
                rel_path: rel_path.to_owned(),
                text: text.to_owned(),
            }),
        );

        let k = |s: &str| Key::parse(s).unwrap();
        let file = |key: &str| Reference::File {
            repo: None,
            key: k(key),
        };
        let entry = |key: &str, token: &str| Reference::Entry {
            repo: None,
            key: k(key),
            token: token.to_owned(),
        };
        let references = [
            file("frictions"),
            file("dup"),
            file("nowhere"),
            entry("frictions", "FR-1"),
            entry("frictions", "FR-2"),
            entry("frictions", "FR-4"),
            entry("ledgers", "F-1"),
            entry("ledgers", "X-1"),
            entry("dup", "D-1"),
            Reference::Bare {
                token: "FR-2".into(),
            },
            Reference::File {
                repo: Some(RepoName::parse("elsewhere").unwrap()),
                key: k("frictions"),
            },
            Reference::Malformed {
                raw: "[[ bad ]]".into(),
            },
        ];
        let sources = [
            "docs/x.md",
            "docs/trackers/ledgers/frictions/2026-11-11-fr-two.md",
        ];
        for src in sources {
            for reference in &references {
                assert_eq!(
                    from_rows.resolve(src, reference),
                    from_texts.resolve(src, reference),
                    "{src}: {reference:?}"
                );
            }
        }
        assert_eq!(from_rows.problems(), from_texts.problems());
        assert!(
            from_texts.problems().len() >= 2,
            "precondition: an invalid key and a collision"
        );
        for key in ["frictions", "a-log", "dup"] {
            assert_eq!(from_rows.owner(&k(key)), from_texts.owner(&k(key)), "{key}");
        }
        for token in ["X-1", "FR-2", "F-1", "D-1"] {
            assert_eq!(
                from_rows.definers_of(token),
                from_texts.definers_of(token),
                "{token}"
            );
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

    #[test]
    fn editing_a_collection_readme_relations_or_ref_fields_reprojects_entries_proportionally() {
        let base_readme = "---\ntitle: Comp\nlifetime: ledger\nentry_kinds: [fragment, feature]\n\
            statuses: {current: open, dropped: terminal}\ninitial_status: current\n---\n";
        let kg_readme = "---\ntitle: Comp\nlifetime: ledger\nentry_kinds: [fragment, feature]\n\
            statuses: {current: open, dropped: terminal}\ninitial_status: current\n\
            fields:\n  linked: {type: ref, to: comp}\n\
            relations:\n  provides: {to_types: [feature]}\n---\n";
        let frag =
            "---\nentry_kind: fragment\ntitle: F1\nstatus: current\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\nlinked: feat-1\n---\n**Provides:** [[feat-1]]\n";
        let feat =
            "---\nentry_kind: feature\ntitle: Feat\nstatus: current\nstatus_since: 2026-12-01\n\
            created: 2026-12-01\n---\nFeature.\n";
        let bystander = "# Bystander\n\nUntouched prose.\n";

        let f = fixture(&[
            REPO_TOML,
            ("docs/boxes/ce/comp/readme.md", base_readme),
            ("docs/boxes/ce/comp/frag-1.md", frag),
            ("docs/boxes/ce/comp/feat-1.md", feat),
            ("docs/bystander.md", bystander),
        ]);
        let next = f.commit(
            &[f.first],
            &[
                REPO_TOML,
                ("docs/boxes/ce/comp/readme.md", kg_readme),
                ("docs/boxes/ce/comp/frag-1.md", frag),
                ("docs/boxes/ce/comp/feat-1.md", feat),
                ("docs/bystander.md", bystander),
            ],
        );

        let mut conn = open_in_memory().unwrap();
        refresh_to(&mut conn, &f.repo, f.first);
        // Before `readme.md` declares `provides` and `linked: {type: ref}`, `**Provides:**` is a
        // `prose_cite` and `linked` produces no `frontmatter_ref` edge.
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM edge WHERE canonical_rel IS NOT NULL"
            ),
            0
        );

        let report = refresh_to(&mut conn, &f.repo, next);
        assert!(
            matches!(report.work, RefreshWork::Incremental { reread: 3 }),
            "{:?}",
            report.work
        );
        assert_eq!(dump_all(&conn), fresh_dump(&f.repo, next));
        assert_eq!(
            count(
                &conn,
                "SELECT count(*) FROM edge WHERE canonical_rel IN ('provides', 'linked')"
            ),
            2
        );
    }
    /// The randomized test of E4b1-R3 and its model of a checkout; Unix only, for the symlinks.
    #[cfg(unix)]
    mod random_edits {
        use super::*;
        use crate::librarian::derived::testkit::git;
        use crate::librarian::identity::key_space::KEY_SPACE_FILE_REL;
        use crate::librarian::text::event_text::{render_event_section, EventText};

        /// A linear congruential generator (Knuth's MMIX constants): the random test's one source of
        /// choices, so a seed replays its sequence exactly.
        struct Lcg(u64);

        impl Lcg {
            fn below(&mut self, n: usize) -> usize {
                self.0 = self
                    .0
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                ((self.0 >> 33) % n as u64) as usize
            }

            fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
                &items[self.below(items.len())]
            }
        }

        /// The ordinary document paths: two keys held twice (`n0`, `n2`), a folder index's folder
        /// (`led`, `sub`, `n1`, and an invalid one), and a ledger.
        const POOL: [&str; 11] = [
            "docs/n0.md",
            "docs/n1.md",
            "docs/n2.md",
            "docs/led/n3.md",
            "docs/led/n4.md",
            "docs/sub/n0.md",
            "docs/n1/n5.md",
            "docs/Bad Dir/n6.md",
            "docs/ledger.md",
            "docs/other/n1.md",
            "docs/sub/n2.md",
        ];
        /// The documents that take a key another pool path holds.
        const COLLIDING: [&str; 3] = ["docs/sub/n0.md", "docs/other/n1.md", "docs/sub/n2.md"];
        /// Folder indexes: two usable, one whose key `n1` collides with `docs/n1.md`, one whose
        /// folder gives no valid key, and a second index of `led` (two indexes in one folder).
        const READMES: [&str; 5] = [
            "docs/led/README.md",
            "docs/sub/README.md",
            "docs/n1/README.md",
            "docs/Bad Dir/README.md",
            "docs/led/readme.md",
        ];
        /// Documents with an invalid key (a space, a hex-shaped stem): their tokens still count.
        const INVALID: [&str; 2] = ["docs/Bad Name.md", "docs/0123456789abcdef.md"];
        const SIDECARS: [&str; 2] = ["docs/side/s0.yaml", "docs/side/s1.yaml"];
        /// A document whose name holds `\`: while a change touches it, every refresh plans full
        /// (`UnspellablePath`, E4b1-R7).
        const UNSPELLABLE: &str = "docs/back\\slash.md";
        /// The committed key-space files the toggle cycles through: none, one that takes the
        /// `led` folder (its folder index and its two definers of `T-1`) out of the documents, and
        /// one that takes the colliding `sub` documents and the `n1` folder out.
        const SPACES: [Option<&str>; 3] = [
            None,
            Some("exclude = [\"docs/led\"]\n"),
            Some("exclude = [\"docs/sub\", \"docs/n1\"]\n"),
        ];
        /// The step kind that toggles the key space and commits: the inputs digest changes.
        const KIND_SPACE: usize = 24;
        /// The step kind that adds or removes [`UNSPELLABLE`].
        const KIND_UNSPELLABLE: usize = 25;
        /// The kinds of step [`World::step`] takes (several numbers name one kind: a commit, a body
        /// edit and the frontmatter edits are drawn more often).
        const KINDS: usize = 26;
        const CITED_KEYS: [&str; 10] = [
            "n0", "n1", "n2", "n3", "n4", "n5", "led", "sub", "ledger", "zz",
        ];

        /// One markdown file of the random test's model, rendered by [`Doc::text`].
        #[derive(Clone, Debug, Default, PartialEq)]
        struct Doc {
            body: u32,
            tokens: Vec<u32>,
            cites: Vec<String>,
            events: Vec<String>,
            events_first: bool,
            /// 0: no entry document; 1: an entry document; 2: one whose entry frontmatter does not
            /// parse (`entry_unparsed`).
            entry: u8,
            augment: Option<&'static str>,
            /// A symlink, not a file.
            link: bool,
            /// The text as written, in place of the rendering (a file left with conflict markers).
            raw: Option<String>,
        }

        impl Doc {
            fn text(&self) -> String {
                if let Some(raw) = &self.raw {
                    return raw.clone();
                }
                let mut fm = String::new();
                match self.entry {
                    1 => fm.push_str(
                        "entry_kind: finding\nstatus_since: 2026-11-01\ncreated: 2026-10-30\n",
                    ),
                    2 => fm.push_str("entry_kind: finding\n"),
                    _ => {}
                }
                if let Some(decl) = self.augment {
                    fm.push_str(&format!("kind: tracker\nexpects_augmentation: {decl}\n"));
                }
                let mut text = if fm.is_empty() {
                    String::new()
                } else {
                    format!("---\ntitle: D{}\nstatus: open\n{fm}---\n", self.body)
                };
                text.push_str(&format!("# D{}\n\n", self.body));
                let mut events = String::new();
                if !self.events.is_empty() {
                    events.push_str("## Events\n\n");
                    for id in &self.events {
                        events.push_str(&render_event_section(&EventText {
                            id: id.clone(),
                            kind: "note".to_owned(),
                            created_at_ms: 1_794_637_800_000,
                            author: Some("alice".to_owned()),
                            anchor_commit: None,
                            head_commit: None,
                            parent: None,
                            resolves: None,
                            source: None,
                            mutates: vec!["[[n0]]".to_owned()],
                            payload: serde_json::json!({ "text": format!("event {id}") }),
                        }));
                    }
                    events.push('\n');
                }
                if self.events_first {
                    text.push_str(&events);
                }
                for t in &self.tokens {
                    text.push_str(&format!(
                        "## T-{t} — s{t}\n\ntext {} of T-{t}\n\n",
                        self.body
                    ));
                }
                if let Some((first, rest)) = self.cites.split_first() {
                    text.push_str(&format!(
                        "## Refs\n\n**Depends on:** {first}\n\nAlso {}.\n\n",
                        rest.join(" ")
                    ));
                }
                if !self.events_first {
                    text.push_str(&events);
                }
                text
            }
        }

        /// The checkout the random test edits, what its working tree holds and what its `HEAD` holds.
        struct World {
            root: PathBuf,
            docs: BTreeMap<String, Doc>,
            committed: BTreeMap<String, Doc>,
            /// Paths left conflicted in the git index until the next commit.
            conflicted: BTreeSet<String>,
            next: u32,
            /// The index in [`SPACES`] of the key-space file the working tree holds.
            space: usize,
            /// Whether the working tree holds [`UNSPELLABLE`] (kept out of `docs`, so that no other
            /// step touches it).
            unspellable: bool,
        }

        impl World {
            fn counter(&mut self) -> u32 {
                self.next += 1;
                self.next
            }

            fn cite(&mut self, rng: &mut Lcg) -> String {
                let key = rng.pick(&CITED_KEYS);
                let t = 1 + rng.below(4);
                match rng.below(7) {
                    0 | 1 => format!("[[{key}]]"),
                    2 | 3 => format!("[[{key}:T-{t}]]"),
                    4 => format!("[[home/{key}:T-{t}]]"),
                    5 => format!("[[elsewhere/{key}]]"),
                    _ => "[[Not A Key]]".to_owned(),
                }
            }

            fn new_doc(&mut self, rng: &mut Lcg, min_tokens: usize) -> Doc {
                let tokens = (0..min_tokens + rng.below(3))
                    .map(|_| 1 + rng.below(4) as u32)
                    .collect();
                let cites = (0..1 + rng.below(3)).map(|_| self.cite(rng)).collect();
                Doc {
                    body: self.counter(),
                    tokens,
                    cites,
                    ..Doc::default()
                }
            }

            /// Make the working tree's `rel_path` what the model says: absent, a link, or the text.
            fn write(&self, rel_path: &str) {
                let path = self.root.join(rel_path);
                if std::fs::symlink_metadata(&path).is_ok() {
                    std::fs::remove_file(&path).unwrap();
                }
                let Some(doc) = self.docs.get(rel_path) else {
                    return;
                };
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                if doc.link {
                    std::os::unix::fs::symlink("n0.md", &path).unwrap();
                } else {
                    std::fs::write(&path, doc.text()).unwrap();
                }
            }

            fn set(&mut self, rel_path: &str, doc: Option<Doc>) {
                match doc {
                    Some(doc) => self.docs.insert(rel_path.to_owned(), doc),
                    None => self.docs.remove(rel_path),
                };
                self.write(rel_path);
            }

            /// The documents a step may edit: present and not conflicted (and, with `regular`, not a
            /// link).
            fn editable(&self, regular: bool) -> Vec<String> {
                self.docs
                    .iter()
                    .filter(|(p, d)| !self.conflicted.contains(*p) && !(regular && d.link))
                    .map(|(p, _)| p.clone())
                    .collect()
            }

            fn absent<'a>(&self, paths: &[&'a str]) -> Vec<&'a str> {
                paths
                    .iter()
                    .copied()
                    .filter(|p| !self.docs.contains_key(*p))
                    .collect()
            }

            /// Edit one regular document of the model with `edit`, which says what it did; `None`
            /// when there is none to edit.
            fn edit(
                &mut self,
                rng: &mut Lcg,
                edit: impl FnOnce(&mut Self, &mut Lcg, &mut Doc) -> String,
            ) -> Option<String> {
                let paths = self.editable(true);
                if paths.is_empty() {
                    return None;
                }
                let rel_path = rng.pick(&paths).clone();
                let mut doc = self.docs[&rel_path].clone();
                doc.raw = None;
                let what = edit(self, rng, &mut doc);
                self.set(&rel_path, Some(doc));
                Some(format!("{what} in {rel_path}"))
            }

            fn commit(&mut self) -> String {
                git(&self.root, &["add", "-A"]);
                git(
                    &self.root,
                    &[
                        "-c",
                        "user.name=T",
                        "-c",
                        "user.email=t@example.invalid",
                        "commit",
                        "--quiet",
                        "--allow-empty",
                        "-m",
                        "step",
                    ],
                );
                self.committed = self.docs.clone();
                self.conflicted.clear();
                "commit".to_owned()
            }

            /// Leave the tracked `rel_path` conflicted: three stages in the git index and conflict
            /// markers in the working tree.
            fn conflict(&mut self, rel_path: &str) {
                let repo = git2::Repository::open(&self.root).unwrap();
                let mut index = repo.index().unwrap();
                index.remove(Path::new(rel_path), 0).unwrap();
                for (stage, side) in [(1u16, "base"), (2, "ours"), (3, "theirs")] {
                    let id = repo.blob(format!("# {side}\n").as_bytes()).unwrap();
                    index
                        .add(&git2::IndexEntry {
                            ctime: git2::IndexTime::new(0, 0),
                            mtime: git2::IndexTime::new(0, 0),
                            dev: 0,
                            ino: 0,
                            mode: 0o100_644,
                            uid: 0,
                            gid: 0,
                            file_size: 0,
                            id,
                            flags: (stage << 12) | (rel_path.len().min(0xfff) as u16),
                            flags_extended: 0,
                            path: rel_path.as_bytes().to_vec(),
                        })
                        .unwrap();
                }
                index.write().unwrap();
                let raw = "<<<<<<< ours\n# ours\n=======\n# theirs\n>>>>>>> theirs\n".to_owned();
                self.conflicted.insert(rel_path.to_owned());
                self.set(
                    rel_path,
                    Some(Doc {
                        raw: Some(raw),
                        ..Doc::default()
                    }),
                );
            }

            /// One edit of the working tree (or a commit) of kind `kind`, below [`KINDS`]; what it
            /// did. A kind with nothing to act on commits instead.
            fn step(&mut self, rng: &mut Lcg, kind: usize) -> String {
                let done = match kind {
                    0 => {
                        let paths = self.absent(&POOL);
                        (!paths.is_empty()).then(|| {
                            let rel_path = *rng.pick(&paths);
                            let doc = self.new_doc(rng, 0);
                            self.set(rel_path, Some(doc));
                            format!("add {rel_path}")
                        })
                    }
                    1 => {
                        let paths = self.editable(false);
                        (!paths.is_empty()).then(|| {
                            let rel_path = rng.pick(&paths).clone();
                            self.set(&rel_path, None);
                            format!("delete {rel_path}")
                        })
                    }
                    2 => {
                        let from = self.editable(false);
                        let to = self.absent(&POOL);
                        (!from.is_empty() && !to.is_empty()).then(|| {
                            let from = rng.pick(&from).clone();
                            let to = *rng.pick(&to);
                            let doc = self.docs.get(&from).cloned();
                            self.set(&from, None);
                            self.set(to, doc);
                            format!("rename {from} to {to}")
                        })
                    }
                    3 | 4 => self.edit(rng, |w, rng, doc| {
                        doc.body = w.counter();
                        doc.cites = (0..1 + rng.below(3)).map(|_| w.cite(rng)).collect();
                        "body edit".to_owned()
                    }),
                    5 => self.edit(rng, |_, rng, doc| {
                        let t = 1 + rng.below(4) as u32;
                        doc.tokens.push(t);
                        format!("append T-{t}")
                    }),
                    6 => self.edit(rng, |_, rng, doc| {
                        if doc.tokens.is_empty() {
                            return "no entry to remove".to_owned();
                        }
                        let t = doc.tokens.remove(rng.below(doc.tokens.len()));
                        format!("remove T-{t}")
                    }),
                    7 => {
                        let rel_path = *rng.pick(&READMES);
                        if self.conflicted.contains(rel_path) {
                            None
                        } else if self.docs.contains_key(rel_path) {
                            self.set(rel_path, None);
                            Some(format!("remove {rel_path}"))
                        } else {
                            let doc = self.new_doc(rng, 1);
                            self.set(rel_path, Some(doc));
                            Some(format!("add {rel_path}"))
                        }
                    }
                    8 => {
                        let paths = self.absent(&COLLIDING);
                        (!paths.is_empty()).then(|| {
                            let rel_path = *rng.pick(&paths);
                            let doc = self.new_doc(rng, 1);
                            self.set(rel_path, Some(doc));
                            format!("add the colliding {rel_path}")
                        })
                    }
                    9 => {
                        let rel_path = *rng.pick(&INVALID);
                        if self.conflicted.contains(rel_path) {
                            None
                        } else {
                            let doc = self.new_doc(rng, 1);
                            self.set(rel_path, Some(doc));
                            Some(format!("write the invalid-key {rel_path}"))
                        }
                    }
                    10 => {
                        let paths = self.editable(false);
                        (!paths.is_empty()).then(|| {
                            let rel_path = rng.pick(&paths).clone();
                            let mut doc = self.docs[&rel_path].clone();
                            doc.link = !doc.link;
                            let what = if doc.link { "a link" } else { "a file again" };
                            self.set(&rel_path, Some(doc));
                            format!("make {rel_path} {what}")
                        })
                    }
                    11 => {
                        let rel_path = *rng.pick(&SIDECARS);
                        let path = self.root.join(rel_path);
                        let what = match rng.below(6) {
                            0 => {
                                let _ = std::fs::remove_file(&path);
                                "remove".to_owned()
                            }
                            1 => {
                                std::fs::write(&path, "prompt: [unclosed\n").unwrap();
                                "break".to_owned()
                            }
                            _ => {
                                let text = format!("prompt: P{}\n", self.counter());
                                std::fs::write(&path, text).unwrap();
                                "edit".to_owned()
                            }
                        };
                        Some(format!("{what} the sidecar {rel_path}"))
                    }
                    12 | 20 => self.edit(rng, |_, _, doc| {
                        // Each declaration in turn: one that gives a row comes first.
                        let cycle = [
                            None,
                            Some("true"),
                            Some("docs/side/s0.yaml"),
                            Some("docs/side/gone.yaml"),
                            Some("docs/side/s1.yaml"),
                        ];
                        let at = cycle.iter().position(|d| *d == doc.augment).unwrap();
                        doc.augment = cycle[(at + 1) % cycle.len()];
                        format!("declare augmentation {:?}", doc.augment)
                    }),
                    13 | 21 => self.edit(rng, |w, rng, doc| match rng.below(3) {
                        0 if !doc.events.is_empty() => {
                            doc.events.pop();
                            "remove an event".to_owned()
                        }
                        1 if !doc.events.is_empty() => {
                            doc.events_first = !doc.events_first;
                            doc.events.rotate_left(1);
                            "move the events".to_owned()
                        }
                        _ => {
                            doc.events.push(format!("e-{}", w.counter()));
                            "add an event".to_owned()
                        }
                    }),
                    14 | 22 => self.edit(rng, |_, _, doc| {
                        // None, then an entry document, then one that does not parse.
                        doc.entry = (doc.entry + 1) % 3;
                        format!("entry document state {}", doc.entry)
                    }),
                    15 => {
                        let mut paths: BTreeSet<String> = self.docs.keys().cloned().collect();
                        paths.extend(self.committed.keys().cloned());
                        let changed: Vec<String> = paths
                            .into_iter()
                            .filter(|p| {
                                !self.conflicted.contains(p)
                                    && self.docs.get(p) != self.committed.get(p)
                            })
                            .collect();
                        (!changed.is_empty()).then(|| {
                            let rel_path = rng.pick(&changed).clone();
                            let doc = self.committed.get(&rel_path).cloned();
                            self.set(&rel_path, doc);
                            format!("revert {rel_path} in the working tree")
                        })
                    }
                    16 => {
                        let tracked: Vec<String> = self
                            .committed
                            .iter()
                            .filter(|(p, d)| !d.link && !self.conflicted.contains(*p))
                            .map(|(p, _)| p.clone())
                            .collect();
                        (!tracked.is_empty()).then(|| {
                            let rel_path = rng.pick(&tracked).clone();
                            self.conflict(&rel_path);
                            format!("conflict {rel_path}")
                        })
                    }
                    KIND_SPACE => {
                        self.space = (self.space + 1) % SPACES.len();
                        let path = self.root.join(KEY_SPACE_FILE_REL);
                        match SPACES[self.space] {
                            Some(text) => std::fs::write(&path, text).unwrap(),
                            None => std::fs::remove_file(&path).unwrap(),
                        }
                        self.commit();
                        Some(format!("key space {} and commit", self.space))
                    }
                    KIND_UNSPELLABLE => {
                        let path = self.root.join(UNSPELLABLE);
                        let what = if self.unspellable {
                            std::fs::remove_file(&path).unwrap();
                            "remove"
                        } else {
                            let doc = self.new_doc(rng, 1);
                            std::fs::write(&path, doc.text()).unwrap();
                            "add"
                        };
                        self.unspellable = !self.unspellable;
                        // Left in the working tree (a layer path) or committed (a path of the diff).
                        let committed = rng.below(2) == 0;
                        if committed {
                            self.commit();
                        }
                        let how = if committed { " and commit" } else { "" };
                        Some(format!("{what} the unspellable {UNSPELLABLE}{how}"))
                    }
                    _ => Some(self.commit()),
                };
                done.unwrap_or_else(|| self.commit())
            }
        }

        /// The rows of `table` in the index in `conn`.
        fn rows_in(conn: &Connection, table: &str) -> u64 {
            count(conn, &format!("SELECT count(*) FROM {table}"))
        }

        // mutation: any of `index_changes_reach_unchanged_documents`'s; or a reread set that misses a
        // dependency (a sidecar, a layer path, a renamed path): some step's dump differs.
        #[test]
        fn random_edit_sequences_refresh_equal_to_a_fresh_index() {
            const STEPS: usize = 40;
            let mut kinds_seen: BTreeSet<String> = BTreeSet::new();
            let mut problems_seen: BTreeSet<String> = BTreeSet::new();
            for seed in [11_u64, 4_242, 987_654_321] {
                let tmp = tempfile::tempdir().unwrap();
                let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
                let mut rng = Lcg(seed);
                let mut world = World {
                    root: root.clone(),
                    docs: BTreeMap::new(),
                    committed: BTreeMap::new(),
                    conflicted: BTreeSet::new(),
                    next: 0,
                    space: 0,
                    unspellable: false,
                };
                let mut start: Vec<(String, String)> =
                    vec![(REPO_TOML.0.into(), REPO_TOML.1.into())];
                // `docs/led/README.md` owns two documents that both define `T-1`, which `docs/n0.md`
                // cites: the start holds an `ambiguous_token` edge for the steps to change.
                for rel_path in [
                    "docs/n0.md",
                    "docs/n1.md",
                    "docs/led/README.md",
                    "docs/led/n3.md",
                    "docs/led/n4.md",
                    "docs/ledger.md",
                ] {
                    let mut doc = world.new_doc(&mut rng, 1);
                    if rel_path.starts_with("docs/led/n") {
                        doc.tokens.push(1);
                    }
                    if rel_path == "docs/n0.md" {
                        doc.cites.push("[[led:T-1]]".to_owned());
                    }
                    start.push((rel_path.to_owned(), doc.text()));
                    world.docs.insert(rel_path.to_owned(), doc);
                }
                for sidecar in SIDECARS {
                    start.push((sidecar.to_owned(), "prompt: P0\n".to_owned()));
                }
                let files: Vec<(&str, &str)> = start
                    .iter()
                    .map(|(p, t)| (p.as_str(), t.as_str()))
                    .collect();
                committed_checkout(&root, &files);
                world.committed = world.docs.clone();

                let mut kept = open_in_memory().unwrap();
                layered(&mut kept, &root);
                let mut works: BTreeMap<String, usize> = BTreeMap::new();
                let mut forced_seen: BTreeMap<String, usize> = BTreeMap::new();
                let (mut entry_docs, mut events, mut augmentations) = (false, false, false);
                let mut order: Vec<usize> = (0..KINDS).collect();
                for i in (1..order.len()).rev() {
                    order.swap(i, rng.below(i + 1));
                }
                for step in 0..STEPS {
                    // Every kind once, in a seeded order, then seeded draws: no kind goes unused.
                    let kind = order.get(step).copied().unwrap_or_else(|| rng.below(KINDS));
                    let what = world.step(&mut rng, kind);
                    let report = layered(&mut kept, &root);
                    let work = match report.work {
                        RefreshWork::Incremental { .. } => "Incremental".to_owned(),
                        RefreshWork::Full(reason) => format!("Full({reason:?})"),
                    };
                    *works.entry(work).or_default() += 1;
                    // The steps that force the full path see their reason; the dump below holds
                    // after a full step as after a proportional one, and the next proportional
                    // step builds on what the full one wrote.
                    let forced = match kind {
                        KIND_SPACE => Some(FullReason::InputsChanged),
                        KIND_UNSPELLABLE => Some(FullReason::UnspellablePath),
                        _ => None,
                    };
                    if let Some(reason) = forced {
                        assert_eq!(
                            report.work,
                            RefreshWork::Full(reason),
                            "seed {seed}, step {step} ({what}): the forced reason"
                        );
                        *forced_seen.entry(format!("{reason:?}")).or_default() += 1;
                    }
                    let (got, want) = (dump_all(&kept), fresh_layered_dump(&root));
                    for (table, rows) in &want {
                        assert_eq!(
                            got.get(table),
                            Some(rows),
                            "seed {seed}, step {step} ({what}): table {table}"
                        );
                    }
                    assert_eq!(got, want, "seed {seed}, step {step} ({what})");
                    if what.starts_with("key space 1 ") {
                        // The excluded folder's files are skipped, not documents.
                        assert_eq!(
                            count(
                                &kept,
                                "SELECT count(*) FROM document WHERE rel_path LIKE 'docs/led/%'"
                            ),
                            0,
                            "seed {seed}, step {step}: the premise"
                        );
                        let led_files = world.docs.keys().any(|p| p.starts_with("docs/led/"));
                        let outside = count(
                            &kept,
                            "SELECT count(*) FROM skipped WHERE reason = 'outside_key_space'",
                        );
                        assert_eq!(
                            outside > 0,
                            led_files,
                            "seed {seed}, step {step}: the premise"
                        );
                    }
                    if let Some(rel_path) = what.strip_prefix("conflict ") {
                        let state: String = kept
                            .query_row(
                                "SELECT state FROM worktree_layer WHERE rel_path = ?1",
                                [rel_path],
                                |r| r.get(0),
                            )
                            .unwrap();
                        assert_eq!(state, "conflicted", "seed {seed}, step {step}: the premise");
                    }
                    if let Some(rel_path) = what.strip_prefix("entry document state 1 in ") {
                        let rows = kept
                            .query_row(
                                "SELECT count(*) FROM entry_doc WHERE rel_path = ?1",
                                [rel_path],
                                |r| r.get::<_, i64>(0),
                            )
                            .unwrap();
                        assert_eq!(rows, 1, "seed {seed}, step {step}: the premise");
                    }
                    entry_docs |= rows_in(&kept, "entry_doc") > 0;
                    events |= rows_in(&kept, "event") > 0;
                    augmentations |= rows_in(&kept, "augmentation") > 0;
                    for row in &got["edge"] {
                        kinds_seen.insert(row[3].clone());
                    }
                    for row in &got["problem"] {
                        problems_seen.insert(row[0].clone());
                    }
                }
                eprintln!("seed {seed}: {works:?}");
                assert!(
                    entry_docs && events && augmentations,
                    "seed {seed}: the generator must make an entry document ({entry_docs}), an \
                     event ({events}) and an augmentation row ({augmentations}) at some step"
                );
                for reason in ["InputsChanged", "UnspellablePath"] {
                    assert!(
                        forced_seen.get(reason).copied().unwrap_or(0) > 0,
                        "seed {seed}: no step forced Full({reason}): {forced_seen:?}"
                    );
                }
                assert!(
                    works.get("Incremental").copied().unwrap_or(0) >= STEPS / 2,
                    "seed {seed}: most steps must exercise the proportional write: {works:?}"
                );
            }
            // Every kind of edge and every problem the key index decides occurs at some step.
            for kind in [
                "file",
                "entry",
                "unknown_key",
                "key_collision",
                "undefined_token",
                "ambiguous_token",
                "local",
                "cross_repo",
                "malformed",
            ] {
                assert!(
                    kinds_seen.contains(&format!("T:{kind}")),
                    "edge kind {kind} never occurs: {kinds_seen:?}"
                );
            }
            for kind in ["invalid_key", "duplicate_key"] {
                assert!(
                    problems_seen.contains(&format!("T:{kind}")),
                    "problem {kind} never occurs: {problems_seen:?}"
                );
            }
        }
    }
}
