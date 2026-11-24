//! The core verb `codescout box <key> end`: a stream whose work is done moves under
//! `docs/trackers/streams/archive/<key>/`, and the root view says which streams can end and which
//! are stalled.
//!
//! A stream ends when no entry is open and no file of it fails to be judged: an entry that is not
//! terminal (a status the readme does not declare counts as not terminal), an entry file that does
//! not parse, a file that cannot be read, a nested readme or a second readme each refuse it, and the
//! refusal names the file. An empty stream ends. A ledger and a scratch box are not ended here, a
//! folder already at the archive path is never replaced, and a linked worktree is refused where the
//! write gate is closed ([`worktree_write_refusal`]); on a checkout whose gate is open the stream
//! moves in the worktree's own folder.
//!
//! A `fixed` or `mitigated` bug entry that declares no fix pair refuses too: the door's `move` and
//! `update` refuse to archive it (`refuse_unanchored_archive`), and the archive path takes it out of
//! the doctor sweep that asks for the pair, so `end` asks the same question of each live entry.
//!
//! The move is one `std::fs::rename` of the folder, under the project write lock, so a stream moves
//! whole or not at all. The door's `move` moves one catalogued file by id; it cannot move a folder.
//! The key of every file stays the same (the archive path gives the same keys, see `layout::place`).
//! What the move leaves behind depends on the checkout.
//!
//! On a checkout that has not opted in to the derived index the catalog is not told: the artifact
//! id is `sha256(absolute path)`, so each moved file has its row under the old id with its events,
//! links and vectors, and a reindex makes a new, empty row under the new id. Each moved file needs
//! `doc(action="graft", from_id=<old id>, into_id=<new id>)` to carry its history over. The answer
//! says how many files moved, how many of them have a catalog row and how many of those hold
//! events ([`catalog_counts`]).
//!
//! On a checkout whose write gate is open (E6a-R8) the derived index reads the files and needs no
//! row, so the answer has no row count and no reindex step. Typed events stay keyed by the hash of
//! the old path until events have a file home, so the answer keeps one count: the moved files
//! whose old id holds typed events ([`typed_event_files`]), each listed with its old and new id and
//! the sentence that they stay under the old id and the `graft` call that carries them (`next`). In a
//! linked worktree the old id of a file is the one a derived read gives it: the id of the
//! worktree's own row where the old catalog holds one at the worktree's path, else the hash of the
//! path under the main checkout. `doc(graft)` gives the new id a row when the derived index holds
//! the file and the old catalog has none (E6b-R25; in a worktree that row is the worktree path's,
//! and the graft answers both ids). A move with no such file says nothing about the catalog.
//!
//! Nothing is committed. The answer is the new path, then the two lines that stage and commit the
//! move (`git add -A -- <old> <new>`, `git commit -m … -- <old> <new>`; a stream git never tracked
//! has only `<new>` in both), then the catalog step.
//!
//! `git add -A` stages every file git does not ignore, so a stream with a `.hidden/` folder moves
//! only when git ignores that folder at the archive path ([`prepare_hidden_for`]): `end` adds the
//! line `.hidden/` to `.gitignore` when it is missing, and says so with the line that commits it;
//! when git would still see the folder (a `!` line overrides it) the end is refused before anything
//! moves.
//!
//! The box keeps two more folders beside its stream: the copy of its verbs
//! (`.codescout/box/scripts/<key>`) and the state of their runs (`.codescout/box/state/<key>`). The
//! end removes both ([`release_folders`]): the verb copy when git holds it with no change below it,
//! the state folder always. A verb copy that git does not hold, or that has changes, stays. The
//! answer names what went on a `released:` line and what stayed on a `left:` line, and the two commit
//! lines carry each tracked folder it removed.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use chrono::NaiveDate;
use serde_json::json;

use super::files::{gitignore_dirty, hidden_added, prepare_hidden_for, with_gitignore_note};
use super::names::{SCRIPTS_DIR, STATE_DIR};
use super::promote::quoted;
use super::record::commit_line;
use super::write::{context_of, project_flag, refused, worktree_write_refusal, Refusal};
use crate::cli::hot_view::Outcome;
use crate::librarian::catalog::{artifact, events, Catalog};
use crate::librarian::ids::artifact_id_from_abs;
use crate::librarian::lifecycle::collection::{
    load_collection_lenient, CollectionLoadError, LoadedCollection,
};
use crate::librarian::lifecycle::entry::class_of;
use crate::librarian::lifecycle::layout::HIDDEN_DIR;
use crate::librarian::lifecycle::schema::{Lifetime, StatusClass};
use crate::librarian::lifecycle::tree::TreeProblem;
use crate::librarian::tools::doc_ref::{old_ids, OldIds};
use crate::librarian::tools::doctor::refuse_unanchored_archive;
use crate::librarian::tools::LibrarianRecoverableError;

/// How many names a refusal lists before it counts the rest.
const NAMED: usize = 3;

/// The folder of the streams this verb moves between, until `end` writes `ended:` in the readme
/// (plan task 6).
const STREAMS_DIR: &str = "docs/trackers/streams";

/// The folder of the live stream `key`, repo-relative.
fn stream_dir(key: &str) -> String {
    format!("{STREAMS_DIR}/{key}")
}

/// The folder an ended stream `key` moves to, repo-relative.
fn archive_dir(key: &str) -> String {
    format!("{STREAMS_DIR}/archive/{key}")
}

/// An entry of the stream that is not terminal.
struct Open {
    rel: String,
    status: String,
}

/// What stands between a stream and its end, read from the loaded folder.
struct Readiness {
    /// Entries that parsed, live and archived.
    entries: usize,
    /// Entries whose status is not declared terminal.
    open: Vec<Open>,
    /// Files that cannot be judged, by path: why.
    unjudged: BTreeMap<String, String>,
    /// Live `fixed` or `mitigated` bug entries with no fix pair, which the archive path would keep
    /// from the doctor sweep ([`refuse_unanchored_archive`]): path, status, the guard's remedy.
    unanchored: Vec<Unanchored>,
}

/// A bug entry the archive guard refuses.
struct Unanchored {
    rel: String,
    status: String,
    hint: Option<String>,
}

/// The text of a tree problem after the `<path>: ` it starts with.
fn why(problem: &TreeProblem, path: &str) -> String {
    let text = problem.to_string();
    match text.strip_prefix(&format!("{path}: ")) {
        Some(rest) => rest.to_string(),
        None => text,
    }
}

/// Read how far the stream `loaded` is from its end. An entry file that did not parse, a file that
/// could not be read and a file below a nested readme or beside a second readme (none of them an
/// entry of the stream) are `unjudged`: nothing says they are terminal.
fn readiness(root: &Path, loaded: &LoadedCollection) -> Readiness {
    let node = loaded.node();
    let mut unjudged = BTreeMap::new();
    for file in &loaded.unread {
        unjudged.insert(file.rel_path.clone(), file.reason.clone());
    }
    for path in &node.unparsed {
        let reason = loaded
            .tree
            .problems
            .iter()
            .find(|p| p.to_string().starts_with(&format!("{path}: ")))
            .map_or_else(
                || "does not parse as an entry".to_string(),
                |p| why(p, path),
            );
        unjudged.entry(path.clone()).or_insert(reason);
    }
    for problem in &loaded.tree.problems {
        if let TreeProblem::DuplicateReadme(path) = problem {
            unjudged
                .entry(path.clone())
                .or_insert_with(|| why(problem, path));
        }
    }
    let open = node
        .entries
        .iter()
        .filter(|e| class_of(&node.schema, &e.meta) != Some(StatusClass::Terminal))
        .map(|e| Open {
            rel: e.rel_path.clone(),
            status: e.meta.status.clone(),
        })
        .collect();
    // The door's guard for a file that moves under `archive/`: a live entry only (one already below
    // an `archive/` folder was outside the check). The kind is the catalog's, `entry`.
    let unanchored = node
        .entries
        .iter()
        .filter(|e| !e.archived && matches!(e.meta.status.as_str(), "fixed" | "mitigated"))
        .filter_map(|e| {
            let content = std::fs::read_to_string(root.join(&e.rel_path)).ok()?;
            let refused = refuse_unanchored_archive("entry", &e.meta.status, &content, "end");
            let err = refused.err()?;
            Some(Unanchored {
                rel: e.rel_path.clone(),
                status: e.meta.status.clone(),
                hint: err
                    .downcast_ref::<LibrarianRecoverableError>()
                    .and_then(|r| r.hint.clone()),
            })
        })
        .collect();
    Readiness {
        entries: node.entries.len(),
        open,
        unjudged,
        unanchored,
    }
}

/// What the root view says of one live stream.
pub(super) struct StreamView {
    /// At least one entry, all terminal, every file judged, and the archive path is free.
    pub(super) can_end: bool,
    /// Entries that are not terminal.
    pub(super) open: usize,
    /// The readme's `stale_after`, in days.
    pub(super) stale_after: Option<u32>,
}

/// The view of the live stream `loaded` for the root report; `None` for a ledger or a scratch box.
pub(super) fn stream_view(root: &Path, loaded: &LoadedCollection) -> Option<StreamView> {
    if loaded.schema().lifetime != Lifetime::Stream {
        return None;
    }
    let ready = readiness(root, loaded);
    let key = loaded.address.collection.to_string();
    Some(StreamView {
        can_end: ready.entries > 0
            && ready.open.is_empty()
            && ready.unjudged.is_empty()
            && ready.unanchored.is_empty()
            && !root.join(archive_dir(&key)).exists(),
        open: ready.open.len(),
        stale_after: loaded.node().schema.stale_after_days,
    })
}

/// The days since the last commit that touched the stream `key`, as of `today`; `None` when git
/// cannot say or no commit touched the folder.
pub(super) fn quiet_days(root: &Path, today: NaiveDate, key: &str) -> Option<i64> {
    let day = super::open::git(root, &["log", "-1", "--format=%cs", "--", &stream_dir(key)])?;
    let last = NaiveDate::parse_from_str(day.trim(), "%Y-%m-%d").ok()?;
    Some((today - last).num_days())
}

/// `a`, `b` and `c`, or `a`, `b`, `c` and `N more`.
fn named(items: &[String]) -> String {
    let shown = items
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join("; ");
    match items.len().saturating_sub(NAMED) {
        0 => shown,
        more => format!("{shown}; and {more} more"),
    }
}

/// `1 file`, `2 files`.
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The arguments of `end`: there are none.
fn parse(args: &[String]) -> Result<(), Refusal> {
    match args.first().map(String::as_str) {
        None => Ok(()),
        Some("--project") => Err(Refusal::new(project_flag("end"))),
        Some(other) => Err(Refusal {
            reason: format!("`end` takes no arguments, and `{other}` was given"),
            hint: Some("usage: codescout box <key> end".to_string()),
        }),
    }
}

/// `codescout box <key> end` in the checkout `root`: refuse a linked worktree where the write
/// cannot run there ([`worktree_write_refusal`]) and an argument, take the project write lock and
/// end the stream ([`end_in`]).
pub async fn end(root: &Path, key: &str, args: &[String], json: bool) -> Result<Outcome> {
    if let Some(r) = worktree_write_refusal(root, key, "end") {
        return Ok(refused(json, &r));
    }
    if let Err(r) = parse(args) {
        return Ok(refused(json, &r));
    }
    let ctx = context_of(root).await?;
    let _lock = crate::cli::write_lock::take(&ctx, &format!("box {key} end")).await?;
    Ok(end_in(root, key, json, Some(catalog_ask(&ctx))))
}

/// What `end` asks of the catalog about the files that moved, and through which handle: the
/// context's catalog (`ctx.catalog`) and nothing else.
enum CatalogAsk<'a> {
    /// The old arm: which moved files have a row at the old path, and which of those hold events
    /// ([`catalog_counts`]); the answer then names the reindex and graft steps.
    Rows(&'a parking_lot::Mutex<Catalog>),
    /// A checkout whose write gate is open (E6a-R8): the derived index does not need a row, so the
    /// row count and the reindex step go. Typed events stay keyed by the hash of the old path until
    /// a graft carries them, so the one question is which moved files hold them
    /// ([`typed_event_files`]); the answer lists them with the graft call of each.
    TypedEvents(&'a parking_lot::Mutex<Catalog>, Result<OldIds, String>),
}

/// The question `end` asks of `ctx`'s catalog: [`CatalogAsk::TypedEvents`] when the write gate is
/// open ([`derived_writes_open`](crate::librarian::tools::derived_writes_open)), else
/// [`CatalogAsk::Rows`].
fn catalog_ask(ctx: &crate::librarian::tools::ToolContext) -> CatalogAsk<'_> {
    match crate::librarian::tools::derived_writes_open(ctx) {
        Ok(Some(project)) => CatalogAsk::TypedEvents(
            &ctx.catalog,
            old_ids(ctx, project).map_err(|e| format!("{e:#}")),
        ),
        _ => CatalogAsk::Rows(&ctx.catalog),
    }
}

/// Move the stream `key` to its archive path, when nothing stands in the way ([`ended`] says what the
/// checks are). `catalog`, when given, is asked about the files that moved ([`CatalogAsk`]); the
/// lock is held for the queries alone, never across the move or a git call.
fn end_in(root: &Path, key: &str, json: bool, catalog: Option<CatalogAsk<'_>>) -> Outcome {
    match ended(root, key) {
        Ok(moved) => match catalog {
            Some(CatalogAsk::TypedEvents(c, ids)) => {
                let kept = ids.and_then(|ids| typed_event_files(&c.lock(), &ids, &moved));
                derived_answer(json, key, &moved, &kept)
            }
            Some(CatalogAsk::Rows(c)) => {
                let counts = catalog_counts(&c.lock(), root, &moved);
                answer(json, key, &moved, Some(&counts))
            }
            None => answer(json, key, &moved, None),
        },
        Err(r) => refused(json, &r),
    }
}

/// What a finished move did.
struct Moved {
    old: String,
    new: String,
    /// The tracked-or-not files that moved, as paths of the old folder.
    files: Vec<String>,
    /// Whether git tracks anything under the old folder.
    old_tracked: bool,
    /// The folders of the box, beside its stream, that `end` removed.
    released: Vec<Released>,
    /// The folders of the box that `end` left: path and why.
    left: Vec<String>,
    /// Whether this end added the line `.hidden/` to `.gitignore`.
    gitignore: bool,
    /// Whether the printed commit line of `.gitignore` also takes changes no commit has.
    gitignore_dirty: bool,
}

/// A folder of the box, beside its stream, that `end` removed.
struct Released {
    path: String,
    /// Whether git tracked it, so the removal needs staging.
    tracked: bool,
}

/// Every file below `dir` (repo-relative, `/`-separated), as repo-relative `/` paths.
fn files_below(root: &Path, dir: &str, out: &mut Vec<String>) {
    let Ok(read) = std::fs::read_dir(root.join(dir)) else {
        return;
    };
    for e in read.flatten() {
        let Some(name) = e.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let rel = format!("{dir}/{name}");
        match e.file_type() {
            Ok(t) if t.is_dir() => files_below(root, &rel, out),
            Ok(_) => out.push(rel),
            Err(_) => {}
        }
    }
}

/// The refusal that follows a failed move: nothing moved, and what to do.
fn move_failed(key: &str, old: &str, new: &str, why: &std::io::Error) -> Refusal {
    Refusal {
        reason: format!("cannot move `{old}` to `{new}`: {why}; nothing was moved"),
        hint: Some(format!(
            "fix the cause (permissions, a file another program holds), then run \
             `codescout box {key} end` again"
        )),
    }
}

/// Create the parent of `to` and move the folder `from` there with `rename`. A parent this call
/// created is removed again when the move fails, so a failed end leaves no empty `archive/`.
fn move_dir(
    from: &Path,
    to: &Path,
    rename: impl Fn(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let parent = to.parent();
    let made = parent.is_some_and(|p| !p.exists());
    if let Some(p) = parent {
        std::fs::create_dir_all(p)?;
    }
    rename(from, to).inspect_err(|_| {
        if let Some(p) = parent.filter(|_| made) {
            // Only an empty folder goes: `remove_dir` refuses one that holds anything.
            let _ = std::fs::remove_dir(p);
        }
    })
}

/// Release the folders the box `key` keeps beside its stream: the copy of its verbs
/// (`.codescout/box/scripts/<key>`) and the state of their runs (`.codescout/box/state/<key>`).
/// An ended stream has no use for either, and a `box missing` line per folder stays in the root view
/// while they remain. One rule keeps this to what can be undone:
///
/// - the verb copy goes when git holds it and shows no change below it, so a checkout restores it;
///   a copy git does not hold, or one with changes, stays and is named in `left`;
/// - the state folder goes whatever git says: its own `.gitignore` keeps it out of the repository,
///   and a verb only caches there.
///
/// A folder that cannot be removed stays too, and is named. Nothing here fails the end: the stream
/// has moved by now.
fn release_folders(root: &Path, key: &str) -> (Vec<Released>, Vec<String>) {
    let (mut released, mut left) = (Vec::new(), Vec::new());
    for (dir, is_state) in [
        (format!("{SCRIPTS_DIR}/{key}"), false),
        (format!("{STATE_DIR}/{key}"), true),
    ] {
        if !root.join(&dir).is_dir() {
            continue;
        }
        let tracked = crate::cli::boxes::open::git(root, &["ls-files", "--", &dir])
            .map(|listed| !listed.is_empty());
        let changed = crate::cli::boxes::open::git(root, &["status", "--porcelain", "--", &dir])
            .map(|listed| !listed.is_empty());
        if !is_state {
            let why = match (tracked, changed) {
                (Some(true), Some(false)) => None,
                (Some(true), _) => Some("has changes that are not committed"),
                (Some(false), _) => Some("not committed: git does not hold it"),
                (None, _) => Some("not committed: git cannot say whether it holds it"),
            };
            if let Some(why) = why {
                left.push(format!("{dir} ({why})"));
                continue;
            }
        }
        match std::fs::remove_dir_all(root.join(&dir)) {
            Ok(()) => released.push(Released {
                path: dir,
                tracked: tracked == Some(true),
            }),
            Err(e) => left.push(format!("{dir} (cannot remove it: {e})")),
        }
    }
    (released, left)
}

/// The checks and the move: the stream is a live stream, `streams/archive/<key>` is free, no entry is
/// open, every file is judged and no fixed bug lacks its fix pair.
fn ended(root: &Path, key: &str) -> Result<Moved, Refusal> {
    let (old, new) = (stream_dir(key), archive_dir(key));
    let loaded = match load_collection_lenient(root, key) {
        Ok(loaded) => loaded,
        Err(CollectionLoadError::NotFound(_)) if root.join(&new).is_dir() => {
            return Err(Refusal {
                reason: format!("the stream `{key}` has ended already: it is `{new}`"),
                hint: Some("nothing to move; its entries are in that folder".to_string()),
            })
        }
        Err(e) => {
            return Err(Refusal {
                reason: e.to_string(),
                hint: Some(
                    "`codescout box` lists the boxes; run `codescout box <key> end` with the \
                     key of a stream"
                        .to_string(),
                ),
            })
        }
    };
    match loaded.schema().lifetime {
        Lifetime::Stream => {}
        Lifetime::Ledger => {
            return Err(Refusal {
                reason: format!("box `{key}` is a ledger, and a ledger has no end"),
                hint: Some("`end` moves a stream whose work is done to streams/archive".into()),
            })
        }
    }
    if root.join(&new).exists() {
        return Err(Refusal {
            reason: format!(
                "`{new}` exists already, so `{key}` cannot move there; nothing was moved"
            ),
            hint: Some(format!(
                "move or rename `{new}` by hand, then run `codescout box {key} end` again"
            )),
        });
    }
    let ready = readiness(root, &loaded);
    if !ready.unjudged.is_empty() {
        let files: Vec<String> = ready
            .unjudged
            .iter()
            .map(|(path, why)| format!("`{path}` ({why})"))
            .collect();
        return Err(Refusal {
            reason: format!(
                "box `{key}` has {} that cannot be judged: {}",
                count(files.len(), "file", "files"),
                named(&files)
            ),
            hint: Some(format!(
                "an entry that cannot be read does not count as closed: fix the file, then run \
                 `codescout box {key} end` again"
            )),
        });
    }
    if !ready.open.is_empty() {
        let items: Vec<String> = ready
            .open
            .iter()
            .map(|o| format!("`{}` (status `{}`)", o.rel, o.status))
            .collect();
        return Err(Refusal {
            reason: format!(
                "box `{key}` has {} not closed: {}",
                count(items.len(), "entry", "entries"),
                named(&items)
            ),
            hint: Some(format!(
                "close each one (codescout box {key} close <entry> <status>), then run \
                 `codescout box {key} end` again"
            )),
        });
    }
    if let Some(first) = ready.unanchored.first() {
        let items: Vec<String> = ready
            .unanchored
            .iter()
            .map(|u| format!("`{}` (status `{}`)", u.rel, u.status))
            .collect();
        let remedy = first.hint.as_deref().unwrap_or_default();
        return Err(Refusal {
            reason: format!(
                "box `{key}` has {} with no fix pair, which the archive would keep from the \
                 doctor sweep: {}",
                count(items.len(), "bug entry", "bug entries"),
                named(&items)
            ),
            hint: Some(
                format!(
                "give each entry a fix pair, or set another status, then run `codescout box {key} \
                 end` again. {remedy}"
            )
                .trim_end()
                .to_string(),
            ),
        });
    }
    let gitignore = if root.join(&old).join(HIDDEN_DIR).is_dir() {
        prepare_hidden_for(
            root,
            &new,
            &format!(
                "the stream `{key}` has local files below .hidden/, which `git add -A` stages \
                 unless git ignores them"
            ),
            "move them to files/<entry-key>/ to commit them, or delete them",
            "nothing was moved",
        )?
    } else {
        false
    };
    let dirty = gitignore_dirty(root, gitignore);
    let mut files = Vec::new();
    files_below(root, &old, &mut files);
    files.sort();
    let old_tracked = crate::cli::boxes::open::git(root, &["ls-files", "--", &old])
        .is_none_or(|listed| !listed.is_empty());
    move_dir(&root.join(&old), &root.join(&new), |from, to| {
        std::fs::rename(from, to)
    })
    .map_err(|e| with_gitignore_note(move_failed(key, &old, &new, &e), key, gitignore, dirty))?;
    let (released, left) = release_folders(root, key);
    Ok(Moved {
        old,
        new,
        files,
        old_tracked,
        released,
        left,
        gitignore,
        gitignore_dirty: dirty,
    })
}

/// How many moved files have a catalog row, and how many of those rows hold events.
#[derive(Debug, PartialEq, Eq)]
struct CatalogCounts {
    rows: usize,
    with_events: usize,
    /// `(path, old id, new id)` of each row found.
    pairs: Vec<(String, String, String)>,
}

/// Ask the catalog about each file that moved (`moved.files`, paths of the old folder under `root`): the row at
/// the old path ([`artifact_id_from_abs`]; the catalog is not changed by the move), whether it holds
/// events, and the id the file gets at the new path.
///
/// A read error of the catalog is an error of the whole call: a row it could not read is not a row
/// that is not there.
fn catalog_counts(cat: &Catalog, root: &Path, moved: &Moved) -> Result<CatalogCounts, String> {
    let mut counts = CatalogCounts {
        rows: 0,
        with_events: 0,
        pairs: Vec::new(),
    };
    for rel in &moved.files {
        let old_id = artifact_id_from_abs(&root.join(rel));
        let row = artifact::get(cat, &old_id).map_err(|e| e.to_string())?;
        if row.is_none() {
            continue;
        }
        counts.rows += 1;
        let event = events::latest_for_artifact(cat, &old_id).map_err(|e| e.to_string())?;
        if event.is_some() {
            counts.with_events += 1;
        }
        let new_rel = format!("{}{}", moved.new, &rel[moved.old.len()..]);
        counts.pairs.push((
            rel.clone(),
            old_id,
            artifact_id_from_abs(&root.join(new_rel)),
        ));
    }
    Ok(counts)
}

/// `(path, old id, new id)` of a moved file whose old id holds typed events.
type KeptFile = (String, String, String);

/// Which moved files hold typed events under their old id, as `(path, old id, new id)` (E6a-R8):
/// the old id is the one `ids` gives the old path ([`OldIds::id_for`]; the move does not change the
/// catalog), and the new id is the one it gives the new path.
///
/// `ids` is the session's: in a linked worktree (on a checkout whose write gate is
/// open) an old path has the id of the worktree's own row where the old catalog holds one at the
/// worktree's path, else the hash of the path under the main checkout (E4a-R8), the id a derived
/// read gives the same document; elsewhere the hash of the path under the git root. So the count of
/// files with typed events is the one a read of those files would see.
///
/// A file holds typed events when the catalog has at least one for that id
/// ([`events::latest_for_artifact`]). A file with no event is not listed, whether or not the
/// catalog has a row for it: the derived index needs no row, so a row is not a fact `end` reports.
///
/// A read error of the catalog is an error of the whole call: an event it could not read is not an
/// event that is not there.
fn typed_event_files(cat: &Catalog, ids: &OldIds, moved: &Moved) -> Result<Vec<KeptFile>, String> {
    let mut kept = Vec::new();
    for rel in &moved.files {
        let old_id = ids.id_for(rel);
        let event = events::latest_for_artifact(cat, &old_id).map_err(|e| e.to_string())?;
        if event.is_none() {
            continue;
        }
        let new_rel = format!("{}{}", moved.new, &rel[moved.old.len()..]);
        kept.push((rel.clone(), old_id, ids.id_for(&new_rel)));
    }
    Ok(kept)
}

/// The sentence when moved files hold typed events: they stay keyed by the hash of the old path
/// until a graft carries them; each `kept_under_old_id` entry names that call (`next`). `graft`
/// gives the new id a row when the derived index holds the file and the old catalog has none
/// (E6b-R25).
const TYPED_EVENTS_STEP: &str =
    "typed events of these files stay under the id of the old path; carry each to the new path \
     with doc(action=\"graft\", from_id=<old_id>, into_id=<new_id>, force=true)";

/// The sentence when the catalog could not be read, so no file was checked for typed events.
const TYPED_EVENTS_UNREADABLE: &str =
    "typed events not counted: the catalog could not be read; the typed events of a moved file stay \
     under the id of the old path (the hash of its old path), and doc(action=\"graft\", \
     from_id=<old_id>, into_id=<new_id>, force=true) carries them to the new path";

/// The `graft` call that carries the typed events of one moved file from its old id to its new one.
fn graft_call(old: &str, new: &str) -> String {
    format!("doc(action=\"graft\", from_id=\"{old}\", into_id=\"{new}\", force=true)")
}

/// The answer of an end on a checkout whose write gate is open (E6a-R8): the new folder, the two
/// commit lines and how many files moved, then, only when the catalog holds typed events for moved
/// files (or could not be read), the sentence that they stay under the old id and the graft that
/// carries them, and one line per file; under `--json` one object with the same
/// (`kept_under_old_id`, each entry with its `next` graft call). A move with no such file says
/// nothing about the catalog.
fn derived_answer(
    json: bool,
    key: &str,
    moved: &Moved,
    kept: &Result<Vec<KeptFile>, String>,
) -> Outcome {
    let (add, commit) = commit_lines_of(key, moved);
    let files = moved_count(moved);
    let (moved_line, note) = match kept {
        Ok(k) if k.is_empty() => (files, None),
        Ok(k) => (
            format!("{files}; {} with typed events", k.len()),
            Some(TYPED_EVENTS_STEP),
        ),
        Err(_) => (files, Some(TYPED_EVENTS_UNREADABLE)),
    };
    let stdout = if json {
        let mut v = json!({
            "done": true, "box": key, "from": moved.old, "to": moved.new,
            "add": add, "commit": commit, "files": moved.files.len(),
        });
        folder_fields(&mut v, moved);
        gitignore_field(&mut v, key, moved);
        match kept {
            Ok(k) if k.is_empty() => {}
            Ok(k) => {
                v["typed_events"] = json!(k.len());
                v["kept_under_old_id"] = json!(k
                    .iter()
                    .map(
                        |(path, old, new)| json!({"path": path, "old_id": old, "new_id": new,
                                                   "next": graft_call(old, new)})
                    )
                    .collect::<Vec<_>>());
            }
            Err(why) => v["catalog_error"] = json!(why),
        }
        format!("{v}\n")
    } else {
        let mut text = format!(
            "{}\n{add}\n{commit}\n{moved_line}\n{}{}",
            moved.new,
            folder_lines(moved),
            gitignore_lines(key, moved)
        );
        if let Some(note) = note {
            text.push_str(note);
            text.push('\n');
        }
        // One line per file whose typed events stay under the old id.
        for (path, old, new) in kept.iter().flatten() {
            text.push_str(&format!("  {path}: old_id={old} new_id={new}\n"));
        }
        text
    };
    Outcome { code: 0, stdout }
}

/// The two lines that stage and commit the move of `old` to `new`, and the removal of each tracked
/// folder in `removed`; a folder git never tracked is not a path of either (`git add` refuses a
/// pathspec that matches nothing).
fn commit_lines(
    key: &str,
    old: &str,
    new: &str,
    old_tracked: bool,
    removed: &[&str],
) -> (String, String) {
    let mut paths = Vec::new();
    if old_tracked {
        paths.push(quoted(old));
    }
    paths.push(quoted(new));
    paths.extend(removed.iter().map(|p| quoted(p)));
    let paths = paths.join(" ");
    let message = quoted(&format!("docs(trackers): {key}: ended"));
    (
        format!("git add -A -- {paths}"),
        format!("git commit -m {message} -- {paths}"),
    )
}

/// The commit lines of the move `moved`, with the tracked folders it released.
fn commit_lines_of(key: &str, moved: &Moved) -> (String, String) {
    let removed: Vec<&str> = moved
        .released
        .iter()
        .filter(|r| r.tracked)
        .map(|r| r.path.as_str())
        .collect();
    commit_lines(key, &moved.old, &moved.new, moved.old_tracked, &removed)
}

/// The `released:` and `left:` lines of a text answer: the folders of the box beside its stream.
/// Empty when the box has none.
fn folder_lines(moved: &Moved) -> String {
    let mut text = String::new();
    if !moved.released.is_empty() {
        let paths: Vec<&str> = moved.released.iter().map(|r| r.path.as_str()).collect();
        text.push_str(&format!("released: {}\n", paths.join(", ")));
    }
    if !moved.left.is_empty() {
        text.push_str(&format!("left: {}\n", moved.left.join("; ")));
    }
    text
}

/// The same two facts in a JSON answer, each key only when it has something to say.
fn folder_fields(v: &mut serde_json::Value, moved: &Moved) {
    if !moved.released.is_empty() {
        v["released"] = json!(moved
            .released
            .iter()
            .map(|r| r.path.as_str())
            .collect::<Vec<_>>());
    }
    if !moved.left.is_empty() {
        v["left"] = json!(moved.left);
    }
}

/// `N files moved`, with `(M hidden)` when M of them are below `.hidden/`, which the git lines leave.
fn moved_count(moved: &Moved) -> String {
    let hidden_dir = format!("{}/{HIDDEN_DIR}/", moved.old);
    let hidden = moved
        .files
        .iter()
        .filter(|f| f.starts_with(&hidden_dir))
        .count();
    let files = count(moved.files.len(), "file", "files");
    if hidden == 0 {
        format!("{files} moved")
    } else {
        format!("{files} moved ({hidden} hidden)")
    }
}

/// The lines of a text answer when this end added the line `.hidden/` to `.gitignore`: what it did
/// and the line that commits it. Empty when it added nothing.
fn gitignore_lines(key: &str, moved: &Moved) -> String {
    if !moved.gitignore {
        return String::new();
    }
    let line = commit_line(key, "ignore", ".hidden/", &[".gitignore"]).unwrap_or_else(|why| why);
    format!("{}\n{line}\n", hidden_added(moved.gitignore_dirty))
}

/// The same fact in a JSON answer: a `gitignore` object, only when the line was added.
fn gitignore_field(v: &mut serde_json::Value, key: &str, moved: &Moved) {
    if moved.gitignore {
        let line = commit_line(key, "ignore", ".hidden/", &[".gitignore"]);
        v["gitignore"] = json!({
            "path": ".gitignore", "note": hidden_added(moved.gitignore_dirty), "commit": line.as_ref().ok(),
        });
    }
}

/// What the catalog needs after the folder moved, as a command and a sentence.
const CATALOG_STEP: &str = "the catalog rows of the old paths keep their events, links and vectors, and \
     librarian(action=\"reindex\") makes new, empty rows at the new paths: reindex first, then graft each \
     old row into its new one with doc(action=\"graft\", from_id=<old id>, into_id=<new id>); graft only \
     previews until force=true, and with force=true it deletes the old row after it moved its history";

/// The step when the catalog could not be read, so no row was counted.
const CATALOG_UNREADABLE: &str = "catalog unreadable, rows not counted: run librarian(action=\"reindex\") \
     then graft each moved file by hand (doc(action=\"graft\", from_id=<old id>, into_id=<new id>); \
     graft only previews until force=true, and with force=true it deletes the old row)";

/// The answer of an end: the new folder, the two commit lines, how many files moved and what the
/// catalog holds for them (`counts`: `None` when no catalog was asked, an `Err` when it could not be
/// read), the catalog step; under `--json` one object with the same.
fn answer(
    json: bool,
    key: &str,
    moved: &Moved,
    counts: Option<&Result<CatalogCounts, String>>,
) -> Outcome {
    let (add, commit) = commit_lines_of(key, moved);
    let files = moved_count(moved);
    let (moved_line, step) = match counts {
        Some(Ok(c)) => (
            format!(
                "{files}; {} have a catalog row, {} of those with events",
                c.rows, c.with_events
            ),
            CATALOG_STEP,
        ),
        Some(Err(_)) => (files, CATALOG_UNREADABLE),
        None => (files, CATALOG_STEP),
    };
    let stdout = if json {
        let mut v = json!({
            "done": true, "box": key, "from": moved.old, "to": moved.new,
            "add": add, "commit": commit, "files": moved.files.len(), "next": step,
        });
        folder_fields(&mut v, moved);
        gitignore_field(&mut v, key, moved);
        match counts {
            Some(Ok(c)) => {
                v["catalog_rows"] = json!(c.rows);
                v["catalog_rows_with_events"] = json!(c.with_events);
                v["graft"] = json!(c
                    .pairs
                    .iter()
                    .map(
                        |(path, from, into)| json!({"path": path, "from_id": from, "into_id": into})
                    )
                    .collect::<Vec<_>>());
            }
            Some(Err(why)) => v["catalog_error"] = json!(why),
            None => {}
        }
        format!("{v}\n")
    } else {
        format!(
            "{}\n{add}\n{commit}\n{moved_line}\n{}{}{step}\n",
            moved.new,
            folder_lines(moved),
            gitignore_lines(key, moved)
        )
    };
    Outcome { code: 0, stdout }
}

#[cfg(test)]
mod tests {
    use super::super::open::open_root;
    use super::super::tests::Repo;
    use super::*;
    use crate::librarian::identity::key::key_of;
    use crate::librarian::lifecycle::collection::load_collection_dir;
    use crate::librarian::tools::ToolContext;
    use serde_json::Value;

    fn readme_text(extra: &str) -> String {
        format!(
            "---\ntitle: S\nlifetime: stream\nentry_kinds: [f]\nstatuses: {{open: open, done: terminal}}\ninitial_status: open\nexit_when: it ships\n{extra}---\nThe readme body.\n"
        )
    }

    fn stream(r: &Repo, key: &str, extra: &str) {
        r.write(
            &format!("{}/readme.md", stream_dir(key)),
            &readme_text(extra),
        );
    }

    fn entry(r: &Repo, key: &str, name: &str, status: &str) {
        r.write(
            &format!("{}/{name}.md", stream_dir(key)),
            &format!(
                "---\nentry_kind: f\ntitle: {name}\nstatus: {status}\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\nBody of {name}.\n"
            ),
        );
    }

    fn git_with(dir: &Path, args: &[&str], committer_date: Option<&str>) -> String {
        let mut cmd = std::process::Command::new("git");
        cmd.current_dir(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args);
        for var in crate::util::git_env::GIT_REDIRECTING_ENV {
            cmd.env_remove(var);
        }
        if let Some(date) = committer_date {
            cmd.env("GIT_COMMITTER_DATE", date);
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8(out.stdout)
            .unwrap()
            .trim_end()
            .to_string()
    }

    fn git(dir: &Path, args: &[&str]) -> String {
        git_with(dir, args, None)
    }

    /// Commit everything under `path` with the committer date `date` (the author date stays now).
    fn commit_at(r: &Repo, path: &str, date: &str) {
        git(r.path(), &["add", "-A", "--", path]);
        git_with(
            r.path(),
            &["commit", "-q", "-m", "c", "--", path],
            Some(date),
        );
    }

    fn old_exists(r: &Repo, key: &str) -> bool {
        r.path().join(stream_dir(key)).join("readme.md").is_file()
    }

    fn archived_exists(r: &Repo, key: &str) -> bool {
        r.path().join(archive_dir(key)).exists()
    }

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 22).unwrap()
    }

    fn root_text(r: &Repo) -> String {
        open_root(r.path(), Err("none"), today(), false)
            .unwrap()
            .stdout
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_stream_with_an_open_entry_refuses_and_prints_that_entry() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-done", "done");
        entry(&r, "s", "2026-11-17-still-going", "open");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert!(
            first.contains("docs/boxes/s/s/2026-11-17-still-going.md")
                && first.contains("status `open`"),
            "{out:?}"
        );
        assert!(
            !first.contains("2026-11-17-done.md"),
            "only the open one: {out:?}"
        );
        assert!(
            old_exists(&r, "s") && !archived_exists(&r, "s"),
            "nothing moved"
        );
        // The control: closing it lets the same stream end, so the refusal was the open entry.
        entry(&r, "s", "2026-11-17-still-going", "done");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(archived_exists(&r, "s") && !old_exists(&r, "s"));
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_stream_with_an_entry_file_that_does_not_parse_refuses_and_prints_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-fine", "done");
        r.write(
            "docs/boxes/s/s/2026-11-17-broken.md",
            "---\ntitle: no other field\n---\n",
        );
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert!(
            first.contains("docs/boxes/s/s/2026-11-17-broken.md")
                && first.contains("cannot be judged"),
            "{out:?}"
        );
        assert!(
            old_exists(&r, "s") && !archived_exists(&r, "s"),
            "nothing moved"
        );
        // The control: a parsable terminal entry in its place lets the stream end.
        entry(&r, "s", "2026-11-17-broken", "done");
        assert_eq!(end_in(r.path(), "s", false, None).code, 0);
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_stream_with_an_unreadable_entry_file_refuses_and_prints_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-fine", "done");
        std::fs::write(
            r.path().join("docs/boxes/s/s/2026-11-17-bytes.md"),
            [0xff, 0xfe, b'\n'],
        )
        .unwrap();
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .lines()
                .next()
                .unwrap()
                .contains("docs/boxes/s/s/2026-11-17-bytes.md"),
            "{out:?}"
        );
        assert!(old_exists(&r, "s") && !archived_exists(&r, "s"));
    }

    #[test]
    #[ignore = "needs Task 6: delete (nested readmes are gone)"]
    fn end_on_a_stream_with_a_file_below_a_nested_readme_refuses_and_prints_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-fine", "done");
        r.write("docs/boxes/s/s/sub/readme.md", "nested\n");
        r.write("docs/boxes/s/s/sub/2026-11-17-hidden.md", "x\n");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .lines()
                .next()
                .unwrap()
                .contains("docs/boxes/s/s/sub/"),
            "{out:?}"
        );
        assert!(old_exists(&r, "s") && !archived_exists(&r, "s"));
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_stream_with_every_entry_terminal_moves_it_and_every_key_still_resolves() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        entry(&r, "s", "2026-11-18-two", "done");
        let before = load_collection_dir(r.path(), &stream_dir("s")).unwrap();
        let old_paths: Vec<String> = ["readme", "2026-11-17-one", "2026-11-18-two"]
            .iter()
            .map(|n| format!("{}/{n}.md", stream_dir("s")))
            .collect();
        let keys_before: Vec<String> = old_paths
            .iter()
            .map(|p| key_of(p).unwrap().to_string())
            .collect();
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            !r.path().join(stream_dir("s")).exists(),
            "the old folder is gone"
        );
        assert_eq!(
            out.stdout.lines().next().unwrap(),
            "docs/trackers/streams/archive/s"
        );
        let new_paths: Vec<String> = ["readme", "2026-11-17-one", "2026-11-18-two"]
            .iter()
            .map(|n| format!("{}/{n}.md", archive_dir("s")))
            .collect();
        for p in &new_paths {
            assert!(r.path().join(p).is_file(), "{p} moved");
        }
        let keys_after: Vec<String> = new_paths
            .iter()
            .map(|p| key_of(p).unwrap().to_string())
            .collect();
        assert_eq!(keys_after, keys_before, "the keys do not change");
        let after = load_collection_dir(r.path(), &archive_dir("s")).unwrap();
        assert!(after.tree.problems.is_empty(), "{:?}", after.tree.problems);
        assert_eq!(after.address, before.address);
        let entry_keys = |c: &LoadedCollection| -> Vec<String> {
            c.node().entries.iter().map(|e| e.key.to_string()).collect()
        };
        assert_eq!(entry_keys(&after), entry_keys(&before));
        assert_eq!(entry_keys(&after).len(), 2);
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_an_empty_stream_moves_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(archived_exists(&r, "s") && !old_exists(&r, "s"));
        assert!(r.path().join(archive_dir("s")).join("readme.md").is_file());
    }

    /// The verb copy and the state folder a box keeps beside its stream, written the way `box new`
    /// and a verb run write them. Returns `(scripts, state)`, repo-relative.
    fn verb_copy(r: &Repo, key: &str) -> (String, String) {
        let scripts = format!(".codescout/box/scripts/{key}");
        let state = format!(".codescout/box/state/{key}");
        r.write(&format!("{scripts}/sweep.py"), "\"\"\"Sweep.\"\"\"\n");
        r.write(
            &format!("{scripts}/tests/test_sweep.py"),
            "def test_sweep():\n    pass\n",
        );
        super::super::run_verb::make_state_dir(&r.path().join(&state)).unwrap();
        r.write(&format!("{state}/seen.json"), "{}\n");
        (scripts, state)
    }

    #[test]
    fn end_releases_the_verb_copy_and_the_state_folder_of_the_box() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let (scripts, state) = verb_copy(&r, "s");
        commit_at(&r, &scripts, "2026-11-17T00:00:00Z");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            !r.path().join(&scripts).exists() && !r.path().join(&state).exists(),
            "both folders are gone: {out:?}"
        );
        assert!(
            out.stdout
                .lines()
                .any(|l| l == format!("released: {scripts}, {state}")),
            "the answer names what it removed: {out:?}"
        );
        // The printed lines stage the removal too, so the tree is clean once they ran.
        let lines: Vec<&str> = out.stdout.lines().collect();
        let paths = format!("docs/trackers/streams/archive/s {scripts}");
        assert_eq!(lines[1], format!("git add -A -- {paths}"), "{out:?}");
        assert!(lines[2].ends_with(&format!("-- {paths}")), "{out:?}");
        git(
            r.path(),
            &[
                "add",
                "-A",
                "--",
                "docs/trackers/streams/archive/s",
                &scripts,
            ],
        );
        // Every change is staged: nothing is left modified or untracked, and the removal is one.
        let status = git(r.path(), &["status", "--porcelain"]);
        assert!(
            status
                .lines()
                .all(|l| l.starts_with("D  ") || l.starts_with("A  ")),
            "{status}"
        );
        assert!(
            status.contains("D  .codescout/box/scripts/s/sweep.py"),
            "{status}"
        );
    }

    #[test]
    fn end_leaves_a_verb_copy_git_does_not_hold_and_names_it() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let (scripts, state) = verb_copy(&r, "s");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "the stream still ends: {out:?}");
        assert!(archived_exists(&r, "s") && !old_exists(&r, "s"));
        assert!(
            r.path().join(&scripts).join("sweep.py").is_file(),
            "an uncommitted copy cannot be restored, so it stays: {out:?}"
        );
        assert!(!r.path().join(&state).exists(), "the state folder goes");
        assert!(
            out.stdout.lines().any(|l| l.starts_with("left: ")
                && l.contains(&scripts)
                && l.contains("not committed")),
            "{out:?}"
        );
        assert!(
            out.stdout
                .lines()
                .any(|l| l == format!("released: {state}")),
            "{out:?}"
        );
    }

    #[test]
    fn end_leaves_a_verb_copy_with_changes_git_does_not_hold() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let (scripts, _state) = verb_copy(&r, "s");
        commit_at(&r, &scripts, "2026-11-17T00:00:00Z");
        r.write(
            &format!("{scripts}/sweep.py"),
            "\"\"\"Sweep, edited by hand.\"\"\"\n",
        );
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            std::fs::read_to_string(r.path().join(&scripts).join("sweep.py"))
                .unwrap()
                .contains("edited by hand"),
            "the edit is not lost: {out:?}"
        );
        assert!(
            out.stdout
                .lines()
                .any(|l| l.starts_with("left: ") && l.contains(&scripts) && l.contains("changes")),
            "{out:?}"
        );
        assert!(
            !out.stdout
                .lines()
                .any(|l| l.starts_with("released: ") && l.contains(&scripts)),
            "{out:?}"
        );
    }

    #[test]
    fn end_says_nothing_of_folders_a_box_does_not_have() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let out = end_in(r.path(), "s", true, None);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert!(
            v.get("released").is_none() && v.get("left").is_none(),
            "{v}"
        );
        let p = Repo::new();
        stream(&p, "s", "");
        entry(&p, "s", "2026-11-17-one", "done");
        let out = end_in(p.path(), "s", false, None);
        assert!(
            !out.stdout
                .lines()
                .any(|l| l.starts_with("released:") || l.starts_with("left:")),
            "{out:?}"
        );
    }

    #[test]
    fn end_json_lists_the_folders_it_released_and_left() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let (scripts, state) = verb_copy(&r, "s");
        commit_at(&r, &scripts, "2026-11-17T00:00:00Z");
        let out = end_in(r.path(), "s", true, None);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["released"], serde_json::json!([scripts, state]), "{v}");
        assert!(v.get("left").is_none(), "{v}");
        let p = Repo::new();
        stream(&p, "s", "");
        entry(&p, "s", "2026-11-17-one", "done");
        let (scripts, _) = verb_copy(&p, "s");
        let out = end_in(p.path(), "s", true, None);
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(v["left"].as_array().unwrap().len(), 1, "{v}");
        assert!(v["left"][0].as_str().unwrap().contains(&scripts), "{v}");
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_ledger_is_refused() {
        let r = Repo::new();
        r.ledger("l");
        let out = end_in(r.path(), "l", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.starts_with("NOT DONE — box `l` is a ledger"),
            "{out:?}"
        );
        assert!(r.path().join("docs/boxes/l/l/readme.md").is_file());
        assert!(
            !r.path().join("docs/trackers/streams").exists(),
            "nothing created"
        );
        // A scratch box is refused too, and it stays.
        r.write("docs/boxes/t/t/readme.md", &readme_text(""));
        let out = end_in(r.path(), "t", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("scratch box"), "{out:?}");
        assert!(r.path().join("docs/boxes/t/t/readme.md").is_file());
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_with_an_existing_archive_folder_is_refused_and_moves_nothing() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        r.write("docs/trackers/streams/archive/s/sentinel.txt", "keep me\n");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout
                .lines()
                .next()
                .unwrap()
                .contains("docs/trackers/streams/archive/s"),
            "{out:?}"
        );
        assert!(old_exists(&r, "s"));
        assert!(r.path().join("docs/boxes/s/s/2026-11-17-one.md").is_file());
        assert_eq!(
            std::fs::read_to_string(
                r.path()
                    .join("docs/trackers/streams/archive/s/sentinel.txt")
            )
            .unwrap(),
            "keep me\n"
        );
        assert!(!r
            .path()
            .join("docs/trackers/streams/archive/s/readme.md")
            .exists());
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_names_a_stream_that_has_ended_already() {
        let r = Repo::new();
        stream(&r, "s", "");
        assert_eq!(end_in(r.path(), "s", false, None).code, 0);
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("has ended already"), "{out:?}");
    }

    #[test]
    fn end_takes_no_arguments() {
        assert!(parse(&[]).is_ok());
        let one = parse(&["x".to_string()]).unwrap_err();
        assert!(one.reason.contains("takes no arguments"), "{one:?}");
        let project = parse(&["--project".to_string(), "d".to_string()]).unwrap_err();
        assert!(
            project.reason.contains("--project is not a flag of `end`"),
            "{project:?}"
        );
    }

    #[tokio::test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    async fn end_in_a_linked_worktree_is_refused() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let wt = r.path().join("wt");
        git(r.path(), &["worktree", "add", "-q", wt.to_str().unwrap()]);
        let main = crate::util::fs::to_forward_slash(&std::fs::canonicalize(r.path()).unwrap());
        let out = end(&wt, "s", &[], false).await.unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout
                .contains(&format!("linked worktree of the main checkout {main}:")),
            "{out:?}"
        );
        assert!(
            out.stdout
                .contains(&format!("codescout box --project {main} s end …")),
            "{out:?}"
        );
        assert!(
            wt.join("docs/boxes/s/s/readme.md").is_file(),
            "the stream stays"
        );
        assert!(
            !wt.join("docs/trackers/streams/archive").exists(),
            "nothing moved"
        );
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_prints_the_add_and_commit_lines_for_both_folders_and_commits_nothing() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let head = git(r.path(), &["rev-parse", "HEAD"]);
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        let (old, new) = ("docs/boxes/s/s", "docs/trackers/streams/archive/s");
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines[0], new);
        assert_eq!(lines[1], format!("git add -A -- {old} {new}"));
        assert_eq!(
            lines[2],
            format!("git commit -m 'docs(trackers): s: ended' -- {old} {new}")
        );
        assert_eq!(lines[3], "2 files moved", "{out:?}");
        assert!(
            lines[4].contains("librarian(action=\"reindex\")")
                && lines[4].contains("doc(action=\"graft\""),
            "{out:?}"
        );
        assert_eq!(git(r.path(), &["rev-parse", "HEAD"]), head, "no commit");
        assert_eq!(git(r.path(), &["diff", "--cached", "--name-only"]), "");
        // The printed lines run as printed, and commit the move of both folders in one commit.
        for line in [lines[1], lines[2]] {
            let line = line.replace(
                "git commit",
                "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false -c core.hooksPath=/dev/null commit",
            );
            let ran = std::process::Command::new("sh")
                .current_dir(r.path())
                .args(["-c", &line])
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "{line}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
        let mut committed: Vec<String> = git(
            r.path(),
            &["show", "--name-only", "--no-renames", "--format=", "HEAD"],
        )
        .lines()
        .map(str::to_string)
        .collect();
        committed.sort();
        assert_eq!(
            committed,
            [
                "docs/trackers/streams/archive/s/2026-11-17-one.md",
                "docs/trackers/streams/archive/s/readme.md",
                "docs/boxes/s/s/2026-11-17-one.md",
                "docs/boxes/s/s/readme.md",
            ]
        );
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
        // `--json` carries the same lines.
        let r2 = Repo::new();
        stream(&r2, "s", "");
        let v: Value = serde_json::from_str(&end_in(r2.path(), "s", true, None).stdout).unwrap();
        assert_eq!(v["done"], true, "{v}");
        assert_eq!(v["to"], new, "{v}");
        // A stream git never saw has only the new folder in the line.
        assert_eq!(v["add"], format!("git add -A -- {new}"), "{v}");
        assert_eq!(v["files"], 1, "{v}");
    }

    /// `end` moves the stream folder, so the files of its entries go with it and keep their state:
    /// the archived box reads them as the live one did, and `check` finds nothing.
    #[test]
    fn end_moves_the_files_with_the_stream() {
        use super::super::files::{entry_files, file_report, FileReport};
        let r = Repo::new();
        r.write(".gitignore", ".hidden/\n");
        stream(&r, "s", "");
        let k = "2026-11-17-one";
        entry(&r, "s", k, "done");
        r.write(&format!("{}/files/{k}/a.py", stream_dir("s")), "A");
        r.write(&format!("{}/.hidden/{k}/b.pdf", stream_dir("s")), "B");
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        let (old, new) = (stream_dir("s"), archive_dir("s"));
        assert!(!r.path().join(&old).exists(), "the old folder is gone");
        assert!(r.path().join(format!("{new}/files/{k}/a.py")).is_file());
        assert!(r.path().join(format!("{new}/.hidden/{k}/b.pdf")).is_file());
        let listed: Vec<(String, bool)> = entry_files(r.path(), &new, k)
            .into_iter()
            .map(|f| (f.rel, f.hidden))
            .collect();
        assert_eq!(
            listed,
            [
                (format!(".hidden/{k}/b.pdf"), true),
                (format!("files/{k}/a.py"), false)
            ]
        );
        let loaded = load_collection_dir(r.path(), &new).unwrap();
        assert!(
            loaded.tree.problems.is_empty(),
            "{:?}",
            loaded.tree.problems
        );
        assert_eq!(file_report(r.path(), &loaded), FileReport::default());
        assert!(
            !out.stdout.contains("b.pdf") && !out.stdout.contains(".hidden"),
            "{out:?}"
        );
        // The printed lines commit a.py at its new path, and never the hidden file.
        let lines: Vec<&str> = out.stdout.lines().collect();
        for line in [lines[1], lines[2]] {
            let line = line.replace(
                "git commit",
                "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false -c core.hooksPath=/dev/null commit",
            );
            let ran = std::process::Command::new("sh")
                .current_dir(r.path())
                .args(["-c", &line])
                .output()
                .unwrap();
            assert!(ran.status.success(), "{line}: {ran:?}");
        }
        let committed = git(
            r.path(),
            &["show", "--name-only", "--no-renames", "--format=", "HEAD"],
        );
        assert!(
            committed
                .lines()
                .any(|l| l == format!("{new}/files/{k}/a.py")),
            "{committed}"
        );
        assert!(
            committed
                .lines()
                .any(|l| l == format!("{old}/files/{k}/a.py")),
            "{committed}"
        );
        assert!(!committed.contains("b.pdf"), "{committed}");
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
    }

    /// A stream whose `.hidden/` git would see after the move (a `!` line overrides the line `.hidden/`)
    /// is refused before anything moves: the printed `git add -A` would stage the local files.
    #[test]
    fn end_refuses_when_git_would_see_the_hidden_folder_and_moves_nothing() {
        let r = Repo::new();
        r.write(".gitignore", ".hidden/\n");
        r.write("docs/.gitignore", "!.hidden/\n");
        stream(&r, "s", "");
        let k = "2026-11-17-one";
        entry(&r, "s", k, "done");
        r.write(&format!("{}/.hidden/{k}/diary.txt", stream_dir("s")), "D");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.starts_with("NOT DONE — "), "{out:?}");
        assert!(
            out.stdout.contains("docs/.gitignore") && out.stdout.contains("nothing was moved"),
            "names the override: {out:?}"
        );
        assert!(
            old_exists(&r, "s") && !archived_exists(&r, "s"),
            "nothing moved"
        );
    }

    /// The commit line of `.gitignore` takes the whole file, so a peer's uncommitted edit of it rides
    /// along: `end` says so in one line after the note, in the text and in the `gitignore` object.
    #[test]
    fn end_warns_when_gitignore_holds_other_uncommitted_changes() {
        for json in [false, true] {
            let r = Repo::new();
            r.write(".gitignore", "target/\n");
            stream(&r, "s", "");
            let k = "2026-11-17-one";
            entry(&r, "s", k, "done");
            git(r.path(), &["add", "-A"]);
            git(r.path(), &["commit", "-q", "-m", "first"]);
            r.write(&format!("{}/.hidden/{k}/diary.txt", stream_dir("s")), "D");
            r.write(".gitignore", "target/\npeer/\n");
            let out = end_in(r.path(), "s", json, None);
            assert_eq!(out.code, 0, "{out:?}");
            let warning = "also holds changes no commit has";
            if json {
                let v: serde_json::Value = serde_json::from_str(&out.stdout).unwrap();
                let note = v["gitignore"]["note"].as_str().unwrap();
                assert!(
                    note.starts_with(super::super::files::HIDDEN_ADDED),
                    "{note}"
                );
                assert!(note.contains(warning), "{note}");
            } else {
                assert!(out.stdout.contains(warning), "{out:?}");
            }
        }
    }

    /// A stream with hand-placed local files and no line `.hidden/` in `.gitignore`: `end` adds the
    /// line, says so with its own commit line, and the printed lines of the move stage no hidden file.
    #[test]
    fn end_adds_the_hidden_line_and_its_lines_never_stage_a_hidden_file() {
        let r = Repo::new();
        stream(&r, "s", "");
        let k = "2026-11-17-one";
        entry(&r, "s", k, "done");
        r.write(&format!("{}/files/{k}/a.py", stream_dir("s")), "A");
        git(r.path(), &["add", "-A"]);
        git(r.path(), &["commit", "-q", "-m", "first"]);
        r.write(&format!("{}/.hidden/{k}/diary.txt", stream_dir("s")), "D");
        r.write(&format!("{}/.hidden/loose.txt", stream_dir("s")), "L");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            std::fs::read_to_string(r.path().join(".gitignore"))
                .unwrap()
                .lines()
                .any(|l| l == ".hidden/"),
            "the line is added"
        );
        assert!(
            out.stdout.contains(super::super::files::HIDDEN_ADDED),
            "{out:?}"
        );
        assert!(
            out.stdout.lines().any(|l| l
                == "git add -- .gitignore && git commit -m 'docs(trackers): s: ignore .hidden/' -- .gitignore"),
            "{out:?}"
        );
        assert!(out.stdout.contains("5 files moved (2 hidden)"), "{out:?}");
        let lines: Vec<&str> = out.stdout.lines().collect();
        let ran = std::process::Command::new("sh")
            .current_dir(r.path())
            .args(["-c", lines[1]])
            .output()
            .unwrap();
        assert!(ran.status.success(), "{}: {ran:?}", lines[1]);
        let staged = git(r.path(), &["diff", "--cached", "--name-only"]);
        assert!(!staged.contains(".hidden"), "{staged}");
        assert!(
            staged.contains(&format!("{}/files/{k}/a.py", archive_dir("s"))),
            "{staged}"
        );
    }

    /// A move that fails after `end` added the line `.hidden/` says the line stays and prints its
    /// commit line: the next `end` finds the line and says nothing of it.
    // mutation: the move-failed refusal leaves out the gitignore note.
    #[cfg(unix)]
    #[test]
    fn a_move_that_fails_after_the_line_was_added_says_the_line_stays_with_its_commit_line() {
        use std::os::unix::fs::PermissionsExt;
        // Root ignores file modes, so the rename would succeed.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let r = Repo::new();
        stream(&r, "s", "");
        let k = "2026-11-17-one";
        entry(&r, "s", k, "done");
        r.write(&format!("{}/.hidden/{k}/diary.txt", stream_dir("s")), "D");
        // The archive folder exists and takes no new entry, so the rename fails.
        let archive = r.path().join("docs/trackers/streams/archive");
        std::fs::create_dir_all(&archive).unwrap();
        std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o555)).unwrap();
        let out = end_in(r.path(), "s", false, None);
        std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(out.code, 2, "{out:?}");
        assert!(
            out.stdout.contains("cannot move") && out.stdout.contains("nothing was moved"),
            "{out:?}"
        );
        assert!(
            std::fs::read_to_string(r.path().join(".gitignore"))
                .unwrap()
                .lines()
                .any(|l| l == ".hidden/"),
            "the line is added"
        );
        assert!(
            out.stdout
                .contains("this call added the line .hidden/ to .gitignore; it stays there"),
            "{out:?}"
        );
        assert!(
            out.stdout.lines().any(|l| l
                == "git add -- .gitignore && git commit -m 'docs(trackers): s: ignore .hidden/' -- .gitignore"),
            "{out:?}"
        );
        assert!(old_exists(&r, "s") && !archived_exists(&r, "s"));
    }

    /// The count of an end names the hidden files among the files moved, which its git lines leave.
    #[test]
    fn end_counts_the_hidden_files_it_moved_apart() {
        let r = Repo::new();
        r.write(".gitignore", ".hidden/\n");
        stream(&r, "s", "");
        let k = "2026-11-17-one";
        entry(&r, "s", k, "done");
        r.write(&format!("{}/.hidden/{k}/b.pdf", stream_dir("s")), "B");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        assert!(
            out.stdout.lines().any(|l| l == "3 files moved (1 hidden)"),
            "{out:?}"
        );
        assert!(!out.stdout.contains(".gitignore"), "{out:?}");
        let plain = Repo::new();
        stream(&plain, "s", "");
        let out = end_in(plain.path(), "s", false, None);
        assert!(out.stdout.lines().any(|l| l == "1 file moved"), "{out:?}");
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn the_root_view_lists_a_stream_with_all_entries_terminal_as_can_end_and_leaves_out_an_empty_one(
    ) {
        let r = Repo::new();
        for key in ["a", "b", "c", "d", "e"] {
            stream(&r, key, "");
        }
        entry(&r, "a", "2026-11-17-one", "done");
        // `b` is empty.
        entry(&r, "c", "2026-11-17-one", "open");
        entry(&r, "d", "2026-11-17-one", "done");
        r.write(
            "docs/boxes/d/d/2026-11-17-bad.md",
            "---\ntitle: no other field\n---\n",
        );
        entry(&r, "e", "2026-11-17-one", "done");
        let text = root_text(&r);
        assert!(text.contains("\ncan end: a, e\n"), "{text}");
        assert!(
            text.find("boxes:").unwrap() < text.find("can end:").unwrap(),
            "the existing root text comes first: {text}"
        );
        let json: Value = serde_json::from_str(
            &open_root(r.path(), Err("none"), today(), true)
                .unwrap()
                .stdout,
        )
        .unwrap();
        assert_eq!(json["can_end"], serde_json::json!(["a", "e"]), "{json}");
        // An end that has a folder at its archive path is not offered.
        r.write("docs/trackers/streams/archive/e/x.txt", "x\n");
        assert!(root_text(&r).contains("\ncan end: a\n"));
        // A root with no stream that can end has no such line.
        let none = Repo::new();
        stream(&none, "b", "");
        assert!(!root_text(&none).contains("can end:"));
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn the_root_view_lists_a_stream_with_open_entries_and_no_commit_for_stale_after_as_stalled() {
        let r = Repo::new();
        // Old and open, with a stale_after: stalled.
        stream(&r, "old", "stale_after: 14d\n");
        entry(&r, "old", "2026-11-17-one", "open");
        entry(&r, "old", "2026-11-17-two", "open");
        entry(&r, "old", "2026-11-17-three", "done");
        commit_at(&r, "docs/boxes/old/old", "2026-10-01T12:00:00 +0000");
        // Recent: not stalled.
        stream(&r, "fresh", "stale_after: 14d\n");
        entry(&r, "fresh", "2026-11-17-one", "open");
        commit_at(&r, "docs/boxes/fresh/fresh", "2026-11-20T12:00:00 +0000");
        // Old but no stale_after: not stalled.
        stream(&r, "nolimit", "");
        entry(&r, "nolimit", "2026-11-17-one", "open");
        commit_at(
            &r,
            "docs/boxes/nolimit/nolimit",
            "2026-10-01T12:00:00 +0000",
        );
        // Old, with a stale_after, but nothing open: not stalled (it can end).
        stream(&r, "finished", "stale_after: 14d\n");
        entry(&r, "finished", "2026-11-17-one", "done");
        commit_at(
            &r,
            "docs/boxes/finished/finished",
            "2026-10-01T12:00:00 +0000",
        );
        // Open and never committed: git cannot say how long it is quiet.
        stream(&r, "unsaved", "stale_after: 14d\n");
        entry(&r, "unsaved", "2026-11-17-one", "open");
        let text = root_text(&r);
        let stalled: Vec<&str> = text.lines().filter(|l| l.starts_with("stalled:")).collect();
        assert_eq!(
            stalled,
            ["stalled: old (2 open, no commit for 52 days)"],
            "{text}"
        );
        assert!(text.contains("\ncan end: finished\n"), "{text}");
        let json: Value = serde_json::from_str(
            &open_root(r.path(), Err("none"), today(), true)
                .unwrap()
                .stdout,
        )
        .unwrap();
        assert_eq!(
            json["stalled"],
            serde_json::json!([{"key": "old", "open": 2, "days": 52}]),
            "{json}"
        );
    }

    /// A stream of the readme that declares `fixed` and the kind `bug`, with one bug entry.
    fn bug_stream(r: &Repo, key: &str, status: &str, extra_frontmatter: &str) {
        r.write(
            &format!("{}/readme.md", stream_dir(key)),
            "---\ntitle: S\nlifetime: stream\nentry_kinds: [f, bug]\nstatuses: {open: open, done: terminal, fixed: terminal, mitigated: terminal}\ninitial_status: open\nexit_when: it ships\n---\nThe readme body.\n",
        );
        r.write(
            &format!("{}/2026-11-17-a-bug.md", stream_dir(key)),
            &format!(
                "---\nentry_kind: bug\ntitle: a bug\nstatus: {status}\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n{extra_frontmatter}---\nBody.\n"
            ),
        );
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_stream_with_a_fixed_bug_and_no_fix_pair_refuses_and_a_fix_pair_lets_it_end() {
        let r = Repo::new();
        bug_stream(&r, "s", "fixed", "");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert!(
            first.contains("docs/boxes/s/s/2026-11-17-a-bug.md")
                && first.contains("status `fixed`")
                && first.contains("no fix pair"),
            "{out:?}"
        );
        assert!(
            out.stdout.contains("no_fix_commit") || out.stdout.contains("patch-id"),
            "the remedy is named: {out:?}"
        );
        assert!(
            old_exists(&r, "s") && !archived_exists(&r, "s"),
            "nothing moved"
        );
        assert!(
            !root_text(&r).contains("can end:"),
            "the root does not offer it"
        );
        // The control: the same entry with the fix pair of the door's guard ends.
        r.write(
            "docs/boxes/s/s/2026-11-17-a-bug.md",
            "---\nentry_kind: bug\ntitle: a bug\nstatus: fixed\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\nBody.\n\n## Fix provenance\n\n- **SHA:** `5a72304c` (`experiments`)\n- **patch-id:** `e9f8df63b911`\n",
        );
        assert!(root_text(&r).contains("\ncan end: s\n"));
        assert_eq!(end_in(r.path(), "s", false, None).code, 0);
        // `mitigated` is guarded the same way, and `no_fix_commit:` is a pair.
        let r = Repo::new();
        bug_stream(&r, "m", "mitigated", "");
        assert_eq!(end_in(r.path(), "m", false, None).code, 2);
        bug_stream(&r, "m", "mitigated", "no_fix_commit: doc note only\n");
        assert_eq!(end_in(r.path(), "m", false, None).code, 0);
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn a_status_the_readme_does_not_declare_counts_as_open() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-odd", "zzz");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        let first = out.stdout.lines().next().unwrap();
        assert!(
            first.contains("2026-11-17-odd.md") && first.contains("status `zzz`"),
            "named as an open entry, not as an unreadable file: {out:?}"
        );
        assert!(!first.contains("cannot be judged"), "{out:?}");
        assert!(!root_text(&r).contains("can end:"));
        assert!(old_exists(&r, "s"));
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn a_stream_is_stalled_after_stale_after_days_and_not_at_exactly_that_many() {
        let r = Repo::new();
        // today is 2026-11-22: 2026-11-08 is 14 days back, 2026-11-07 is 15.
        for (key, date) in [("edge", "2026-11-08"), ("past", "2026-11-07")] {
            stream(&r, key, "stale_after: 14d\n");
            entry(&r, key, "2026-11-17-one", "open");
            commit_at(
                &r,
                &format!("docs/boxes/{key}/{key}"),
                &format!("{date}T12:00:00 +0000"),
            );
        }
        let text = root_text(&r);
        let stalled: Vec<&str> = text.lines().filter(|l| l.starts_with("stalled:")).collect();
        assert_eq!(
            stalled,
            ["stalled: past (1 open, no commit for 15 days)"],
            "exactly the limit is not stalled, one day more is: {text}"
        );
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn a_stream_git_never_tracked_prints_add_and_commit_lines_with_only_the_new_folder() {
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        let out = end_in(r.path(), "s", false, None);
        assert_eq!(out.code, 0, "{out:?}");
        let new = "docs/trackers/streams/archive/s";
        let lines: Vec<&str> = out.stdout.lines().collect();
        assert_eq!(lines[1], format!("git add -A -- {new}"), "{out:?}");
        assert_eq!(
            lines[2],
            format!("git commit -m 'docs(trackers): s: ended' -- {new}"),
            "{out:?}"
        );
        // The printed lines run as printed, though the old folder matches nothing in git.
        for line in [lines[1], lines[2]] {
            let line = line.replace(
                "git commit",
                "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false -c core.hooksPath=/dev/null commit",
            );
            let ran = std::process::Command::new("sh")
                .current_dir(r.path())
                .args(["-c", &line])
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "{line}: {}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }
        let mut committed: Vec<String> =
            git(r.path(), &["show", "--name-only", "--format=", "HEAD"])
                .lines()
                .map(str::to_string)
                .collect();
        committed.sort();
        assert_eq!(
            committed,
            [
                "docs/trackers/streams/archive/s/2026-11-17-one.md",
                "docs/trackers/streams/archive/s/readme.md",
            ]
        );
        assert_eq!(git(r.path(), &["status", "--porcelain"]), "");
        // The control: a tracked folder keeps both paths (the test above this one's sibling).
        let t = Repo::new();
        stream(&t, "s", "");
        git(t.path(), &["add", "-A"]);
        git(t.path(), &["commit", "-q", "-m", "first"]);
        let out = end_in(t.path(), "s", false, None);
        assert!(
            out.stdout
                .contains("git add -A -- docs/boxes/s/s docs/trackers/streams/archive/s"),
            "{out:?}"
        );
    }

    #[test]
    fn a_failed_move_leaves_no_empty_archive_folder_and_names_the_next_step() {
        let r = Repo::new();
        stream(&r, "s", "");
        let (from, to) = (
            r.path().join(stream_dir("s")),
            r.path().join(archive_dir("s")),
        );
        let fail = |_: &Path, _: &Path| {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "denied",
            ))
        };
        let err = move_dir(&from, &to, fail).unwrap_err();
        assert!(
            !r.path().join("docs/trackers/streams/archive").exists(),
            "the archive folder this call made is removed"
        );
        assert!(from.join("readme.md").is_file(), "the stream stays");
        let refusal = move_failed("s", &stream_dir("s"), &archive_dir("s"), &err);
        assert!(refusal.reason.contains("nothing was moved"), "{refusal:?}");
        assert!(refusal.reason.contains("denied"), "{refusal:?}");
        assert!(
            refusal
                .hint
                .as_deref()
                .unwrap()
                .contains("codescout box s end"),
            "{refusal:?}"
        );
        // An archive folder that held something before stays.
        r.write("docs/trackers/streams/archive/other/readme.md", "x\n");
        assert!(move_dir(&from, &to, fail).is_err());
        assert!(r
            .path()
            .join("docs/trackers/streams/archive/other/readme.md")
            .is_file());
        // And it moves for real with a real rename.
        move_dir(&from, &to, |a, b| std::fs::rename(a, b)).unwrap();
        assert!(to.join("readme.md").is_file());
    }

    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn the_refusals_that_had_no_next_step_name_one() {
        let r = Repo::new();
        let out = end_in(r.path(), "nosuch", false, None);
        assert_eq!(out.code, 2, "{out:?}");
        assert!(out.stdout.contains("codescout box <key> end"), "{out:?}");
        stream(&r, "s", "");
        assert_eq!(end_in(r.path(), "s", false, None).code, 0);
        let out = end_in(r.path(), "s", false, None);
        assert!(out.stdout.contains("has ended already"), "{out:?}");
        assert!(out.stdout.contains("nothing to move"), "{out:?}");
    }

    #[test]
    fn the_catalog_counts_name_the_files_with_a_row_and_the_rows_with_events() {
        use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
        use crate::librarian::catalog::events::{insert, EventRow};
        let r = Repo::new();
        stream(&r, "s", "");
        entry(&r, "s", "2026-11-17-one", "done");
        entry(&r, "s", "2026-11-18-two", "done");
        let root = r.path();
        let cat = Catalog::open_in_memory().unwrap();
        // The readme and `one` have rows; only `one` has an event; `two` has no row.
        let rows = ["readme", "2026-11-17-one"];
        for name in rows {
            let id = artifact_id_from_abs(&root.join(format!("{}/{name}.md", stream_dir("s"))));
            upsert(&cat, &TestArtifactRowBuilder::new(&id).build()).unwrap();
        }
        let one =
            artifact_id_from_abs(&root.join(format!("{}/2026-11-17-one.md", stream_dir("s"))));
        insert(
            &cat,
            &EventRow {
                id: "01H".into(),
                artifact_id: one.clone(),
                kind: "note".into(),
                payload: "{}".into(),
                anchor_commit: None,
                head_commit: None,
                author: None,
                created_at: 1,
            },
        )
        .unwrap();
        let moved = Moved {
            old: stream_dir("s"),
            new: archive_dir("s"),
            files: ["readme", "2026-11-17-one", "2026-11-18-two"]
                .iter()
                .map(|n| format!("{}/{n}.md", stream_dir("s")))
                .collect(),
            old_tracked: false,
            released: Vec::new(),
            left: Vec::new(),
            gitignore: false,
            gitignore_dirty: false,
        };
        let counts = catalog_counts(&cat, root, &moved).unwrap();
        assert_eq!((counts.rows, counts.with_events), (2, 1), "{counts:?}");
        let new_one =
            artifact_id_from_abs(&root.join(format!("{}/2026-11-17-one.md", archive_dir("s"))));
        assert!(
            counts.pairs.contains(&(
                format!("{}/2026-11-17-one.md", stream_dir("s")),
                one,
                new_one.clone()
            )),
            "{counts:?}"
        );
        let counted = Ok(counts);
        let counts = counted.as_ref().unwrap();
        let out = answer(false, "s", &moved, Some(&counted));
        assert!(
            out.stdout
                .contains("3 files moved; 2 have a catalog row, 1 of those with events"),
            "{out:?}"
        );
        let v: Value =
            serde_json::from_str(&answer(true, "s", &moved, Some(&counted)).stdout).unwrap();
        assert_eq!(v["catalog_rows"], 2, "{v}");
        assert_eq!(v["catalog_rows_with_events"], 1, "{v}");
        assert_eq!(v["graft"].as_array().unwrap().len(), 2, "{v}");
        assert!(v["graft"].to_string().contains(&new_one), "{v}");
        // The step says what graft does, and how it is gated.
        assert!(out.stdout.contains("reindex first"), "{out:?}");
        assert!(
            out.stdout.contains("only previews until force=true"),
            "{out:?}"
        );
        assert!(out.stdout.contains("deletes the old row"), "{out:?}");
        let _ = counts;
    }

    #[test]
    fn a_catalog_that_cannot_be_read_is_not_counted_as_no_row() {
        let r = Repo::new();
        stream(&r, "s", "");
        let root = r.path();
        let cat = Catalog::open_in_memory().unwrap();
        // The row exists; the table is then unreadable.
        let id = artifact_id_from_abs(&root.join(format!("{}/readme.md", stream_dir("s"))));
        crate::librarian::catalog::artifact::upsert(
            &cat,
            &crate::librarian::catalog::artifact::TestArtifactRowBuilder::new(&id).build(),
        )
        .unwrap();
        let moved = Moved {
            old: stream_dir("s"),
            new: archive_dir("s"),
            files: vec![format!("{}/readme.md", stream_dir("s"))],
            old_tracked: false,
            released: Vec::new(),
            left: Vec::new(),
            gitignore: false,
            gitignore_dirty: false,
        };
        assert_eq!(
            catalog_counts(&cat, root, &moved).unwrap().rows,
            1,
            "control"
        );
        cat.conn
            .execute_batch("PRAGMA foreign_keys = OFF; DROP TABLE artifact;")
            .unwrap();
        let counts = catalog_counts(&cat, root, &moved);
        assert!(counts.is_err(), "{counts:?}");
        let out = answer(false, "s", &moved, Some(&counts));
        assert!(
            out.stdout.contains(
                "catalog unreadable, rows not counted: run librarian(action=\"reindex\") then graft each moved file by hand"
            ),
            "{out:?}"
        );
        assert!(
            !out.stdout.contains("have a catalog row"),
            "no count is printed: {out:?}"
        );
        let v: Value =
            serde_json::from_str(&answer(true, "s", &moved, Some(&counts)).stdout).unwrap();
        assert!(
            v["catalog_error"].is_string() && v.get("catalog_rows").is_none(),
            "{v}"
        );
    }

    // ---- The derived arm (E6a Task 4, R8) ----------------------------------------------------

    const ONE: &str = "2026-11-17-one";
    const TWO: &str = "2026-11-18-two";

    fn done_entry(name: &str) -> String {
        format!(
            "---\nentry_kind: f\ntitle: {name}\nstatus: done\nstatus_since: 2026-11-17\ncreated: 2026-11-17\n---\nBody of {name}.\n"
        )
    }

    /// The id the old catalog keys the file `name` of the stream `s` by (the hash of its path).
    fn old_id_of(root: &Path, name: &str) -> String {
        artifact_id_from_abs(&root.join(format!("{}/{name}.md", stream_dir("s"))))
    }

    /// A committed checkout holding the done stream `s` (a readme and two entries) and a context
    /// over it, whose old catalog holds a row for each of the three files and one typed event, on
    /// the file `ONE` only. `variant`: `open` (opted in, write gate open), `switch` (opted in,
    /// rollback switch set) or `not opted in` (no derived index).
    fn stream_fixture(variant: &str) -> (tempfile::TempDir, std::path::PathBuf, ToolContext) {
        use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
        use crate::librarian::catalog::events::{insert, EventRow};
        use crate::librarian::derived::testkit::{committed_checkout, opted_in};
        use crate::librarian::tools::testfixture::plain;
        use crate::librarian::tools::TestToolContextBuilder;
        use crate::librarian::workspace::Root;

        let readme = readme_text("");
        let (one, two) = (done_entry(ONE), done_entry(TWO));
        let readme_path = format!("{}/readme.md", stream_dir("s"));
        let (one_path, two_path) = (
            format!("{}/{ONE}.md", stream_dir("s")),
            format!("{}/{TWO}.md", stream_dir("s")),
        );
        let files = [
            (readme_path.as_str(), readme.as_str()),
            (one_path.as_str(), one.as_str()),
            (two_path.as_str(), two.as_str()),
        ];
        let (tmp, root) = if variant == "not opted in" {
            let tmp = tempfile::tempdir().unwrap();
            let root = std::fs::canonicalize(tmp.path()).unwrap().join("checkout");
            committed_checkout(&root, &files);
            (tmp, root)
        } else {
            opted_in(&files)
        };
        let cat = Catalog::open_in_memory().unwrap();
        for name in ["readme", ONE, TWO] {
            let id = old_id_of(&root, name);
            upsert(&cat, &TestArtifactRowBuilder::new(&id).build()).unwrap();
        }
        insert(
            &cat,
            &EventRow {
                id: "01H".into(),
                artifact_id: old_id_of(&root, ONE),
                kind: "note".into(),
                payload: "{}".into(),
                anchor_commit: None,
                head_commit: None,
                author: None,
                created_at: 1,
            },
        )
        .unwrap();
        let mut builder = TestToolContextBuilder::new(cat)
            .with_root(Root {
                name: "r".into(),
                path: root.clone(),
            })
            .with_current_project(std::sync::Arc::new(plain(&root)));
        if variant != "not opted in" {
            builder = builder.with_derived_reads();
        }
        if variant == "switch" {
            builder = builder.with_derived_writes_off();
        }
        let ctx = builder.build();
        assert_eq!(
            crate::librarian::tools::derived_writes_open(&ctx)
                .unwrap()
                .is_some(),
            variant == "open",
            "precondition: the write gate ({variant})"
        );
        (tmp, root, ctx)
    }

    /// R8, E6b-R25: on a checkout whose write gate is open `end` reports no row count and no reindex
    /// step; it lists the moved files whose old id holds typed events, and those only (here `ONE`,
    /// not the readme or `TWO`, which have rows but no events), and names the graft that carries
    /// them: the sentence, and under --json each entry's `next` with the call filled in.
    // mutation: drop `"next"` from the `kept_under_old_id` entries in `derived_answer`.
    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_derived_checkout_names_the_graft_step_for_files_with_typed_events() {
        let (_tmp, root, ctx) = stream_fixture("open");
        let one = old_id_of(&root, ONE);
        let new_one = artifact_id_from_abs(&root.join(format!("{}/{ONE}.md", archive_dir("s"))));

        let out = end_in(&root, "s", false, Some(catalog_ask(&ctx)));

        assert_eq!(out.code, 0, "{out:?}");
        assert!(archived_dir_exists(&root) && !root.join(stream_dir("s")).exists());
        let text = &out.stdout;
        assert!(text.contains("3 files moved"), "{text}");
        for gone in ["have a catalog row", "reindex", "catalog rows", "no step"] {
            assert!(!text.contains(gone), "{gone:?} is not said: {text}");
        }
        assert!(
            text.contains("1 with typed events") && text.contains(TYPED_EVENTS_STEP),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "  {}/{ONE}.md: old_id={one} new_id={new_one}",
                stream_dir("s")
            )),
            "the line of ONE names both ids: {text}"
        );
        for other in ["readme", TWO] {
            assert!(
                !text.contains(&old_id_of(&root, other)),
                "{other} holds no typed events: {text}"
            );
        }

        // The same, under --json.
        let (_tmp, root, ctx) = stream_fixture("open");
        let out = end_in(&root, "s", true, Some(catalog_ask(&ctx)));
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        for gone in [
            "catalog_rows",
            "catalog_rows_with_events",
            "catalog_error",
            "graft",
            "next",
        ] {
            assert!(v.get(gone).is_none(), "{gone}: {v}");
        }
        assert_eq!(v["files"], 3, "{v}");
        assert_eq!(v["typed_events"], 1, "{v}");
        let (old, new) = (
            old_id_of(&root, ONE),
            artifact_id_from_abs(&root.join(format!("{}/{ONE}.md", archive_dir("s")))),
        );
        assert_eq!(
            v["kept_under_old_id"],
            json!([{"path": format!("{}/{ONE}.md", stream_dir("s")),
            "old_id": old, "new_id": new,
            "next": format!(
                "doc(action=\"graft\", from_id=\"{old}\", into_id=\"{new}\", force=true)"
            )}]),
            "{v}"
        );
    }

    /// E6b-R25 (the ledger's R8 residual): after `end` on a checkout whose rows are not kept, the
    /// graft `end` names for a moved file with typed events runs. The new path has no row, so
    /// `graft` makes it through `ensure_old_row` (the id `end` named, in a plain checkout), folds the
    /// old row into it and carries the event; the answer names both ids, the document by
    /// `rel_path`, and no absolute path.
    // mutation: return `Ok(None)` from `graft::rowless_destination` (the graft then refuses
    // "unknown into_id", as before E6b).
    #[tokio::test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    async fn graft_into_a_new_path_with_no_row_rows_it_and_carries_the_events() {
        use crate::librarian::catalog::{artifact, events};
        let (_tmp, root, ctx) = stream_fixture("open");
        assert!(
            !crate::librarian::tools::row_upkeep::old_rows_maintained(&ctx, &root),
            "precondition: a checkout whose rows are not kept"
        );
        let new_rel = format!("{}/{ONE}.md", archive_dir("s"));
        let from = old_id_of(&root, ONE);
        let into = artifact_id_from_abs(&root.join(&new_rel));
        let out = end_in(&root, "s", true, Some(catalog_ask(&ctx)));
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v["kept_under_old_id"][0]["next"],
            json!(graft_call(&from, &into)),
            "{v}"
        );
        assert!(
            artifact::get(&ctx.catalog.lock(), &into).unwrap().is_none(),
            "precondition: the new path has no row"
        );

        let done = doc_call(
            &ctx,
            json!({"action": "graft", "from_id": from, "into_id": into, "force": true}),
        )
        .await
        .unwrap();

        assert_eq!(done["grafted"], json!(true), "{done}");
        assert_eq!(done["into_id"], json!(into), "{done}");
        assert_eq!(done["requested_into_id"], json!(into), "{done}");
        assert_eq!(done["rel_path"], json!(new_rel), "{done}");
        assert_eq!(done["row"], json!("inserted"), "{done}");
        assert_eq!(done["report"]["events_repointed"], json!(1), "{done}");
        assert!(!done.to_string().contains(&root.display().to_string()));
        let cat = ctx.catalog.lock();
        let row = artifact::get(&cat, &into)
            .unwrap()
            .expect("the new path has its row");
        assert_eq!(row.abs_path, root.join(&new_rel));
        assert!(
            artifact::get(&cat, &from).unwrap().is_none(),
            "the old row is folded"
        );
        assert_eq!(
            events::latest_for_artifact(&cat, &into)
                .unwrap()
                .map(|e| e.id),
            Some("01H".to_string()),
            "the typed event moved to the new id"
        );
    }

    /// The `doc` tool's answer to `args` on `ctx`, as an agent's call reaches it.
    async fn doc_call(ctx: &ToolContext, args: Value) -> anyhow::Result<Value> {
        let doc = crate::librarian::tools::all_tools()
            .into_iter()
            .find(|t| t.name() == "doc")
            .unwrap();
        doc.call(ctx, args).await
    }

    /// E6b-R25: a dry run of that graft makes no row, and says which row `force=true` would make
    /// (its id, its `rel_path`, how it comes by it) and that it grafts into it.
    // mutation: call `ensure_old_row` in the dry run instead of `planned_old_row`.
    #[tokio::test]
    #[ignore = "needs Task 6: after it end moves no file, so no path change to graft; delete or rewrite"]
    async fn a_graft_dry_run_into_a_path_with_no_row_creates_no_row() {
        use crate::librarian::tools::testfixture::catalog_snapshot;
        let (_tmp, root, ctx) = stream_fixture("open");
        let new_rel = format!("{}/{ONE}.md", archive_dir("s"));
        let from = old_id_of(&root, ONE);
        let into = artifact_id_from_abs(&root.join(&new_rel));
        end_in(&root, "s", false, Some(catalog_ask(&ctx)));
        let before = catalog_snapshot(&ctx, &root);

        let dry = doc_call(
            &ctx,
            json!({"action": "graft", "from_id": from, "into_id": into}),
        )
        .await
        .unwrap();

        assert_eq!(dry["dry_run"], json!(true), "{dry}");
        assert_eq!(dry["grafted"], json!(false), "{dry}");
        assert_eq!(dry["into_id"], json!(into), "{dry}");
        assert_eq!(dry["requested_into_id"], json!(into), "{dry}");
        assert_eq!(
            dry["would_make_row"],
            json!({"id": into, "rel_path": new_rel, "made": "inserted"}),
            "{dry}"
        );
        assert_eq!(dry["would_survive"]["rel_path"], json!(new_rel), "{dry}");
        assert_eq!(dry["would_delete_row"]["id"], json!(from), "{dry}");
        assert_eq!(dry["would_move"]["has_events"], json!(true), "{dry}");
        assert!(
            dry["hint"].as_str().unwrap().contains(&format!(
                "force=true makes the row `{into}` for `{new_rel}`"
            )),
            "{dry}"
        );
        assert_eq!(
            catalog_snapshot(&ctx, &root),
            before,
            "a dry run creates no row"
        );
    }

    /// E6b-R25, M-4: in a linked worktree `end` names the main path's hash as the new id (the id a
    /// derived read gives the file). The graft rows the worktree's own path through
    /// `ensure_old_row` and grafts into the id that returns, the worktree path's hash, and answers
    /// both: `into_id` the row it grafted into, `requested_into_id` the id it was given. No row is
    /// made at the main checkout's path.
    // mutation: graft into `a.into_id` instead of `ensured.id` (the graft then refuses "unknown
    // into_id").
    #[tokio::test]
    #[ignore = "needs Task 6: after it end moves no file, so no path change to graft; delete or rewrite"]
    async fn graft_in_a_worktree_grafts_into_the_id_ensure_old_row_returns_and_answers_both() {
        use crate::librarian::catalog::artifact::{self, upsert, TestArtifactRowBuilder};
        use crate::librarian::catalog::events::{self, insert, EventRow};
        use crate::librarian::tools::testfixture::derived_ctx;

        let readme = readme_text("");
        let (one, two) = (done_entry(ONE), done_entry(TWO));
        let (readme_path, one_path, two_path) = (
            format!("{}/readme.md", stream_dir("s")),
            format!("{}/{ONE}.md", stream_dir("s")),
            format!("{}/{TWO}.md", stream_dir("s")),
        );
        let (_tmp, main, wt, project) = crate::librarian::derived::testkit::linked_worktree(&[
            (readme_path.as_str(), readme.as_str()),
            (one_path.as_str(), one.as_str()),
            (two_path.as_str(), two.as_str()),
        ]);
        let ctx = derived_ctx(project, &[]);
        // TWO: the worktree holds a row at its own path, and an event sits under that id.
        let from = artifact_id_from_abs(&wt.join(&two_path));
        {
            let cat = ctx.catalog.lock();
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(&from)
                    .with_abs_path(wt.join(&two_path))
                    .build(),
            )
            .unwrap();
            insert(
                &cat,
                &EventRow {
                    id: "01B".into(),
                    artifact_id: from.clone(),
                    kind: "note".into(),
                    payload: "{}".into(),
                    anchor_commit: None,
                    head_commit: None,
                    author: None,
                    created_at: 1,
                },
            )
            .unwrap();
        }
        let new_rel = format!("{}/{TWO}.md", archive_dir("s"));
        let requested = artifact_id_from_abs(&main.join(&new_rel));
        let out = end_in(&wt, "s", true, Some(catalog_ask(&ctx)));
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v["kept_under_old_id"][0]["next"],
            json!(graft_call(&from, &requested)),
            "precondition: `end` names the main path's hash: {v}"
        );

        let done = doc_call(
            &ctx,
            json!({"action": "graft", "from_id": from, "into_id": requested, "force": true}),
        )
        .await
        .unwrap();

        let grafted_into = artifact_id_from_abs(&wt.join(&new_rel));
        assert_ne!(grafted_into, requested, "precondition: two different ids");
        assert_eq!(done["grafted"], json!(true), "{done}");
        assert_eq!(done["into_id"], json!(grafted_into), "{done}");
        assert_eq!(done["requested_into_id"], json!(requested), "{done}");
        assert_eq!(done["rel_path"], json!(new_rel), "{done}");
        let cat = ctx.catalog.lock();
        assert_eq!(
            artifact::get(&cat, &grafted_into)
                .unwrap()
                .map(|row| row.abs_path),
            Some(wt.join(&new_rel)),
            "the row is the worktree path's"
        );
        assert!(
            artifact::get(&cat, &requested).unwrap().is_none(),
            "no row at the main checkout's path"
        );
        assert_eq!(
            events::latest_for_artifact(&cat, &grafted_into)
                .unwrap()
                .map(|e| e.id),
            Some("01B".to_string())
        );
    }

    fn archived_dir_exists(root: &Path) -> bool {
        root.join(archive_dir("s")).is_dir()
    }

    /// R8: with no moved file holding a typed event the answer says nothing about the catalog: the
    /// new folder, the two commit lines and the count of files, and under --json no catalog key
    /// and no `next`.
    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_derived_checkout_without_typed_events_says_nothing_about_the_catalog() {
        let (_tmp, root, ctx) = stream_fixture("open");
        ctx.catalog
            .lock()
            .conn
            .execute_batch("DELETE FROM events")
            .unwrap();

        let out = end_in(&root, "s", false, Some(catalog_ask(&ctx)));

        assert_eq!(out.code, 0, "{out:?}");
        let (old, new) = (stream_dir("s"), archive_dir("s"));
        let (add, commit) = commit_lines("s", &old, &new, true, &[]);
        assert_eq!(
            out.stdout,
            format!("{new}\n{add}\n{commit}\n3 files moved\n")
        );

        let (_tmp, root, ctx) = stream_fixture("open");
        ctx.catalog
            .lock()
            .conn
            .execute_batch("DELETE FROM events")
            .unwrap();
        let out = end_in(&root, "s", true, Some(catalog_ask(&ctx)));
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        assert_eq!(
            v,
            json!({"done": true, "box": "s", "from": old, "to": new,
                   "add": add, "commit": commit, "files": 3}),
            "{v}"
        );
    }

    /// A catalog that cannot be read is not "no typed events": the answer says the events were not
    /// counted, that they stay under the old id and which graft carries them, with no reindex step.
    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn a_derived_end_whose_catalog_cannot_be_read_says_so() {
        let (_tmp, root, ctx) = stream_fixture("open");
        ctx.catalog
            .lock()
            .conn
            .execute_batch("DROP TABLE events")
            .unwrap();

        let out = end_in(&root, "s", false, Some(catalog_ask(&ctx)));

        assert_eq!(out.code, 0, "{out:?}");
        assert!(out.stdout.contains("3 files moved"), "{out:?}");
        assert!(
            out.stdout.contains("typed events not counted")
                && out.stdout.contains("stay under the id of the old path")
                && out.stdout.contains(
                    "doc(action=\"graft\", from_id=<old_id>, into_id=<new_id>, force=true) \
                     carries them to the new path"
                ),
            "{out:?}"
        );
        assert!(!out.stdout.contains("reindex"), "{out:?}");
        let (_tmp, root, ctx) = stream_fixture("open");
        ctx.catalog
            .lock()
            .conn
            .execute_batch("DROP TABLE events")
            .unwrap();
        let v: Value =
            serde_json::from_str(&end_in(&root, "s", true, Some(catalog_ask(&ctx))).stdout)
                .unwrap();
        assert!(
            v["catalog_error"].is_string()
                && v.get("graft").is_none()
                && v.get("kept_under_old_id").is_none()
                && v.get("next").is_none(),
            "{v}"
        );
    }

    /// A checkout that has not opted in, and an opted-in one with the rollback switch set, end as
    /// before: the whole answer (text and --json) equals what `catalog_counts` and `answer` make of
    /// the same moved files, row count, reindex step and all.
    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_on_a_checkout_that_has_not_opted_in_is_unchanged() {
        for variant in ["not opted in", "switch"] {
            for json in [false, true] {
                let (_tmp, root, ctx) = stream_fixture(variant);
                let moved = Moved {
                    old: stream_dir("s"),
                    new: archive_dir("s"),
                    files: [format!("{ONE}.md"), format!("{TWO}.md"), "readme.md".into()]
                        .iter()
                        .map(|n| format!("{}/{n}", stream_dir("s")))
                        .collect(),
                    old_tracked: true,
                    released: Vec::new(),
                    left: Vec::new(),
                    gitignore: false,
                    gitignore_dirty: false,
                };
                let counts = catalog_counts(&ctx.catalog.lock(), &root, &moved);
                let before = answer(json, "s", &moved, Some(&counts));
                assert!(before.stdout.contains("reindex"), "the base: {before:?}");

                let out = end_in(&root, "s", json, Some(catalog_ask(&ctx)));

                assert_eq!(out.stdout, before.stdout, "{variant} (json: {json})");
                assert_eq!(out.code, before.code);
                if !json {
                    assert!(
                        out.stdout.contains(
                            "3 files moved; 3 have a catalog row, 1 of those with events"
                        ),
                        "{out:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_failed_move_keeps_an_empty_archive_folder_that_was_there_before() {
        let r = Repo::new();
        stream(&r, "s", "");
        let archive = r.path().join("docs/trackers/streams/archive");
        std::fs::create_dir_all(&archive).unwrap();
        let (from, to) = (
            r.path().join(stream_dir("s")),
            r.path().join(archive_dir("s")),
        );
        let fail = |_: &Path, _: &Path| Err(std::io::Error::other("denied"));
        assert!(move_dir(&from, &to, fail).is_err());
        assert!(
            archive.is_dir(),
            "an empty archive folder that existed stays"
        );
        assert!(from.join("readme.md").is_file());
    }

    /// E6a-R7 and R8: `end` in a linked worktree of an opted-in checkout moves the worktree's
    /// folder and leaves the main checkout's as it was, and counts the typed events by the old ids
    /// a derived read gives (E4a-R8): events under the id of the path in the main checkout are
    /// counted for a file the worktree holds no row for, events under the id of a row at the
    /// worktree's own path for a file it does; the new id of both is the main checkout's path.
    // mutation: hash the old ids from `root.join(rel)` (the worktree's path) in `typed_event_files`.
    #[test]
    #[ignore = "needs Task 6 (end writes ended: and moves no folder)"]
    fn end_in_a_linked_worktree_moves_the_worktrees_folder_and_counts_typed_events_by_the_derived_old_ids(
    ) {
        use super::super::door::worktree_testkit::snapshot;
        use crate::librarian::catalog::artifact::{upsert, TestArtifactRowBuilder};
        use crate::librarian::catalog::events::{insert, EventRow};
        use crate::librarian::tools::testfixture::derived_ctx;

        let readme = readme_text("");
        let (one, two) = (done_entry(ONE), done_entry(TWO));
        let (readme_path, one_path, two_path) = (
            format!("{}/readme.md", stream_dir("s")),
            format!("{}/{ONE}.md", stream_dir("s")),
            format!("{}/{TWO}.md", stream_dir("s")),
        );
        let (_tmp, main, wt, project) = crate::librarian::derived::testkit::linked_worktree(&[
            (readme_path.as_str(), readme.as_str()),
            (one_path.as_str(), one.as_str()),
            (two_path.as_str(), two.as_str()),
        ]);
        let ctx = derived_ctx(project, &[]);
        let event = |id: &str, artifact: String| EventRow {
            id: id.into(),
            artifact_id: artifact,
            kind: "note".into(),
            payload: "{}".into(),
            anchor_commit: None,
            head_commit: None,
            author: None,
            created_at: 1,
        };
        {
            let cat = ctx.catalog.lock();
            // ONE: its events sit under the id of the main checkout's path (the row there is the
            // main checkout's), with no row at the worktree's path.
            let one_id = artifact_id_from_abs(&main.join(&one_path));
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(&one_id)
                    .with_abs_path(main.join(&one_path))
                    .build(),
            )
            .unwrap();
            insert(&cat, &event("01A", one_id)).unwrap();
            // TWO: the worktree holds a row at its own path, and the events sit under that id.
            let two_id = artifact_id_from_abs(&wt.join(&two_path));
            upsert(
                &cat,
                &TestArtifactRowBuilder::new(&two_id)
                    .with_abs_path(wt.join(&two_path))
                    .build(),
            )
            .unwrap();
            insert(&cat, &event("01B", two_id)).unwrap();
        }
        let main_before = snapshot(&main);

        let out = end_in(&wt, "s", true, Some(catalog_ask(&ctx)));

        assert_eq!(out.code, 0, "{out:?}");
        assert!(wt.join(archive_dir("s")).is_dir() && !wt.join(stream_dir("s")).exists());
        assert_eq!(
            snapshot(&main),
            main_before,
            "the main checkout is as it was"
        );
        let v: Value = serde_json::from_str(&out.stdout).unwrap();
        let new_of = |name: &str| {
            artifact_id_from_abs(&main.join(format!("{}/{name}.md", archive_dir("s"))))
        };
        assert_eq!(v["typed_events"], 2, "{v}");
        let one_old = artifact_id_from_abs(&main.join(&one_path));
        let two_old = artifact_id_from_abs(&wt.join(&two_path));
        assert_eq!(
            v["kept_under_old_id"],
            json!([
                {"path": one_path, "old_id": one_old, "new_id": new_of(ONE),
                 "next": graft_call(&one_old, &new_of(ONE))},
                {"path": two_path, "old_id": two_old, "new_id": new_of(TWO),
                 "next": graft_call(&two_old, &new_of(TWO))},
            ]),
            "{v}"
        );
    }
}
