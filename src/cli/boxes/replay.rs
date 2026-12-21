//! `codescout box relayout [--to <ref>] [--apply] [--json]`: replay on this branch the collection
//! moves that `<ref>` recorded in `docs/boxes/moves.toml`, with the plan of `box mv`, so the branch
//! merges into `<ref>` with no layout conflict.
//!
//! A record that this branch's own map holds at the same place with the same id is done here and
//! skipped. Every other record is read in order, against the layout the due moves before it
//! leave, so a chain (`a -> b`, then `b -> c`) replays in one run. It is due when its source folder
//! is there and its destination is not, or holds none of the source's files (they move in one by
//! one; a file of the same bytes on both sides stays one). A file of other bytes on both sides
//! refuses the run. Any other record is skipped: its collection is not on this branch. A box a
//! move makes gets `<ref>`'s readme when `<ref>` has one.
//!
//! A file of a moved collection that this branch did not change goes the way of `<ref>`
//! ([`Settled`]): it takes the bytes `<ref>` has where the last move leaves it, and goes when
//! `<ref>` has nothing there. A rewrite of this branch's own would conflict with an edit `<ref>`
//! made after its move. Nothing is lost: only bytes that `HEAD` holds are replaced or removed.
//!
//! Citations are rewritten only in the files this branch changed since its merge base with
//! `<ref>`, and in the other files of the moved collections (untracked ones too): any other file
//! merges to `<ref>`'s version, which `<ref>` already rewrote. Every move of the run reads the same
//! files, at the place the moves before it left them ([`Scope`]). What `box mv` lists by hand is
//! listed, never refused.
//!
//! `--apply` takes the project write lock, refuses while a path it writes holds uncommitted
//! changes, runs each due move, writes `<ref>`'s map byte for byte, commits nothing and prints the
//! commit line. It never appends a record. `box mv`'s limit (the tip of the target) is not read.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Context;
use serde_json::json;

use super::migrate::{
    commit_line_for, dirty_paths, fields, git, lock, named, refresh_derived, refused, Touched,
};
use super::moves::{self, MoveRecord, MOVES_FILE};
use super::mv::{self, files_below, plan_scoped, Plan};
use super::names::STATE_DIR;
use super::target::resolve_target;
use super::{BoxArgs, Evaluated};
use crate::cli::hot_view::{one_line, Outcome};
use crate::librarian::lifecycle::address::{parse_target, Address, Target};
use crate::librarian::lifecycle::layout::BOXES_DIR;
use crate::util::text::shell_quote;

/// The usage of `codescout box relayout`, the answer of every spelling of its help.
pub const RELAYOUT_USAGE: &str = concat!(
    "codescout box relayout [--to <ref>] [--apply] [--json]\n",
    "  Replay on this branch the collection moves <ref> recorded in docs/boxes/moves.toml, as box mv\n",
    "  makes them, so the branch merges into <ref> with no layout conflict. <ref> defaults to the\n",
    "  target branch (codescout box target). The run reads <ref> at the commit it names when the\n",
    "  run starts, and prints that commit: relayout to <ref> at <id>.\n",
    "  A record this branch's own moves.toml holds at the same place is skipped. Any other record is\n",
    "  due when its collection is here and its destination is not, or holds none of its files (they\n",
    "  move in one by one; a file of the same bytes on both sides stays one; one of other bytes is\n",
    "  refused and named). Records are read in order, so a chain of moves replays in one run.\n",
    "  A box a move makes gets <ref>'s readme when <ref> has one.\n",
    "  A file of a moved collection that this branch did not change since its merge base with <ref>\n",
    "  takes <ref>'s version, or is left out when <ref> removed it (the collection's readme stays).\n",
    "  One this branch edited and <ref> removed is kept, and listed as a conflict for you to settle\n",
    "  in the merge.\n",
    "  Citations are rewritten only in the files this branch changed, and in the other files of the\n",
    "  moved collections. What box mv lists by hand is listed, never refused.\n",
    "  A dry run (the default) lists the due moves and their rewrites, and writes nothing. --apply\n",
    "  moves them, writes <ref>'s moves.toml, commits nothing and prints the commit line.\n",
    "  Refused: a moves.toml at <ref> that does not parse, and (--apply) a path it writes that holds\n",
    "  uncommitted changes.\n",
    "  --json  {\"ref\", \"at\" (the commit id), \"due\": [{\"id\", \"from\", \"to\", \"chained\"}], \"skipped\", \"rewrites\" (files),\n",
    "          \"rewritten\": [[path, citations]], \"by_hand\": [[path, line or null]],\n",
    "          \"from_ref\" (count of the unchanged files that take <ref>'s version),\n",
    "          \"left_out\": [path] (removed on <ref>, unchanged here),\n",
    "          \"conflicts\": [path] (removed on <ref>, edited here),\n",
    "          \"applied\", \"derived_index\", \"commit\"}\n",
    "          A stop: {\"done\": false, \"failed\", \"applied\", \"due\", \"at\", \"not_settled\": [[path, command]],\n",
    "          \"after_the_rerun\": [[path, command]] (run after the next relayout, before its commit), \"commit\"}\n",
    "          Paths are those of before the run, also after --apply.\n",
    "          chained: an earlier due move changes its folders, so a dry run leaves its rewrites\n",
    "          out of rewrites and rewritten.\n",
);

/// The short usage a refusal of the words names.
const SHORT_USAGE: &str = "codescout box relayout [--to <ref>] [--apply] [--json]";

/// How many by-hand places the text names before it counts the rest.
const SHOWN: usize = 10;

/// Whether the call is `codescout box relayout`.
pub(super) fn is_relayout(args: &BoxArgs) -> bool {
    args.key.as_deref() == Some("relayout")
}

/// Whether the call asks for the help of `relayout`: `--help` the parser took, or `--help` or
/// `-h` among the words after it.
pub(super) fn asks_for_help(args: &BoxArgs) -> bool {
    is_relayout(args)
        && (args.help
            || args
                .verb
                .iter()
                .chain(args.args.iter())
                .any(|a| super::is_help_word(a)))
}

/// Run `codescout box relayout`.
pub(super) async fn relayout_run(args: &BoxArgs, cwd: &Path) -> Evaluated {
    let json = super::wants_json(args);
    let root = match super::project_root(args, cwd) {
        Ok(root) => root,
        Err(e) => {
            let reason = one_line(&e);
            return Evaluated {
                outcome: super::not_done(json, &reason),
                root: None,
                reason,
            };
        }
    };
    let words: Vec<String> = args.verb.iter().chain(args.args.iter()).cloned().collect();
    let mut outcome = relayout(&root, &words, args.help, json).await;
    outcome.stdout = super::record::commit_line_from(&outcome.stdout, &root, cwd, json);
    let reason = super::refusal_reason(&outcome.stdout);
    Evaluated {
        outcome,
        root: Some(root),
        reason,
    }
}

/// The words after `relayout`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Options {
    to: Option<String>,
    apply: bool,
    json: bool,
    help: bool,
}

/// The words after `relayout`. A bare word is the `<ref>` of `--to`, as `--to=<ref>` is.
fn options(words: &[String]) -> Result<Options, String> {
    let mut opts = Options::default();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let named_ref = match word.as_str() {
            "--apply" => {
                opts.apply = true;
                continue;
            }
            "--json" => {
                opts.json = true;
                continue;
            }
            "--help" | "-h" => {
                opts.help = true;
                continue;
            }
            "--to" => match words.next() {
                Some(r) if !r.starts_with('-') => r.clone(),
                _ => return Err("`--to` takes a branch or a commit".to_string()),
            },
            other => match other.strip_prefix("--to=") {
                Some(r) if !r.is_empty() => r.to_string(),
                _ if other.starts_with('-') => {
                    return Err(format!("`relayout` does not take `{other}`"))
                }
                _ => other.to_string(),
            },
        };
        if let Some(first) = &opts.to {
            return Err(format!(
                "`relayout` follows one ref, and `{named_ref}` is a second after `{first}`"
            ));
        }
        opts.to = Some(named_ref);
    }
    Ok(opts)
}

/// A record that is due here.
struct Due {
    rec: MoveRecord,
    from: Address,
    to: Address,
    /// The destination folder is there already: the files move in one by one.
    into_existing: bool,
    /// An earlier due move of this run changes one of its folders, so it is planned only once that
    /// move is applied.
    chained: bool,
    /// Where the files of the source are before the run, and the files of the same bytes at the
    /// destination: both copies get the same rewrites, so they are still the same when one goes.
    files: Vec<String>,
}

/// The address `text` of a record of the map at `rref`, or the refusal that names it.
fn address(text: &str, rref: &str) -> Result<Address, String> {
    match parse_target(text) {
        Ok(Target::Address(a)) => Ok(a),
        _ => Err(format!(
            "{MOVES_FILE} at {rref} holds {text:?}, which is not a collection address <box>/<collection>"
        )),
    }
}

/// The files of a folder: each path relative to it, and where that file is on the disk now.
type Files = BTreeMap<String, PathBuf>;

/// The folders of the checkout as the due moves before a record leave them. A folder is read from
/// the disk the first time it is asked for.
struct Layout<'a> {
    root: &'a Path,
    folders: BTreeMap<String, Option<Files>>,
}

impl Layout<'_> {
    /// The files below `dir`, or `None` when the folder is not there.
    fn files(&mut self, dir: &str) -> Option<Files> {
        let root = self.root;
        self.folders
            .entry(dir.to_string())
            .or_insert_with(|| {
                let path = root.join(dir);
                path.is_dir().then(|| {
                    files_below(&path)
                        .into_iter()
                        .map(|f| {
                            let at = path.join(&f);
                            (f, at)
                        })
                        .collect()
                })
            })
            .clone()
    }
}

/// The records of `recs` that are due in the checkout `root`, in order, and how many are skipped;
/// or the refusal of a record that is no address, or of files on both sides of a move. A record
/// that `ours` (this branch's own map) holds at the same place with the same id is done here and
/// skipped. Any other record is read against the layout the due moves before it leave.
fn due_moves(
    root: &Path,
    recs: &[MoveRecord],
    ours: &[MoveRecord],
    rref: &str,
) -> Result<(Vec<Due>, usize), String> {
    let mut layout = Layout {
        root,
        folders: BTreeMap::new(),
    };
    let mut changed: BTreeSet<String> = BTreeSet::new();
    let (mut due, mut skipped, mut both) = (Vec::new(), 0, Vec::new());
    for (index, rec) in recs.iter().enumerate() {
        let (from, to) = (address(&rec.from, rref)?, address(&rec.to, rref)?);
        // The folder test alone would read a collection made later at the old address as the one
        // that moved.
        if ours.get(index).is_some_and(|o| o.id == rec.id) {
            skipped += 1;
            continue;
        }
        let (from_dir, to_dir) = (from.dir(), to.dir());
        let source = match layout.files(&from_dir) {
            Some(source) if from_dir != to_dir => source,
            _ => {
                skipped += 1;
                continue;
            }
        };
        let there = layout.files(&to_dir);
        if let Some(there) = &there {
            let shared: Vec<String> = source
                .iter()
                .filter(|(f, at)| there.get(*f).is_some_and(|t| !mv::same_file(at, t)))
                .map(|(f, _)| format!("{to_dir}/{f}"))
                .collect();
            if !shared.is_empty() {
                both.extend(shared);
                continue;
            }
        }
        let twins = source
            .keys()
            .filter_map(|f| there.as_ref().and_then(|t| t.get(f)));
        let files = source
            .values()
            .chain(twins)
            .filter_map(|at| at.strip_prefix(root).ok())
            .map(|rel| rel.to_string_lossy().into_owned())
            .collect();
        let chained = changed.contains(&from_dir) || changed.contains(&to_dir);
        let mut merged = there.clone().unwrap_or_default();
        for (f, at) in source {
            merged.entry(f).or_insert(at);
        }
        layout.folders.insert(from_dir.clone(), None);
        layout.folders.insert(to_dir.clone(), Some(merged));
        changed.insert(from_dir);
        changed.insert(to_dir);
        due.push(Due {
            rec: rec.clone(),
            from,
            to,
            into_existing: there.is_some(),
            chained,
            files,
        });
    }
    if !both.is_empty() {
        return Err(format!(
            "{} file(s) of a collection {rref} moved are at its destination here too: {}; rename or \
             remove one side, then run it again",
            both.len(),
            named(&both)
        ));
    }
    Ok((due, skipped))
}

/// The commit `rref` names now: the run reads `<ref>` at this one commit.
fn ref_commit(root: &Path, rref: &str) -> anyhow::Result<String> {
    let spec = format!("{rref}^{{commit}}");
    let id = git(root, &["rev-parse", "--verify", "--end-of-options", &spec])?;
    Ok(String::from_utf8_lossy(&id).trim().to_string())
}

/// The merge base of this branch and the commit `at`.
fn merge_base(root: &Path, at: &str) -> anyhow::Result<String> {
    let base = git(root, &["merge-base", "HEAD", at])?;
    Ok(String::from_utf8_lossy(&base).trim().to_string())
}

/// The files this branch changed since the commit `base`, the ones it deleted too, named from
/// `root`; a file outside `root` is left out.
fn changed_since(root: &Path, base: &str) -> anyhow::Result<BTreeSet<String>> {
    let diff = git(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            "--relative",
            base,
            "HEAD",
            "--",
        ],
    )?;
    Ok(fields(&diff).into_iter().flatten().collect())
}

/// What a commit holds at a path: the mode of git, and the object.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Held {
    mode: String,
    oid: String,
}

impl Held {
    fn is_regular(&self) -> bool {
        self.mode.starts_with("100")
    }
}

/// Every file of the commit `rev` below `root`, named from `root`: `ls-tree` lists the folder it
/// runs in. A tree git cannot read is an error, so a path that is not in
/// the answer is not in the commit.
fn files_at(root: &Path, rev: &str) -> anyhow::Result<BTreeMap<String, Held>> {
    let listed = git(root, &["ls-tree", "-r", "-z", rev])?;
    // A name that is not UTF-8 is left out: no path of the run can be equal to it.
    fields(&listed)
        .into_iter()
        .flatten()
        .map(|line| {
            let (what, path) = line
                .split_once('\t')
                .with_context(|| format!("cannot read a line of git ls-tree {rev}: {line:?}"))?;
            let mut words = what.split(' ');
            match (words.next(), words.next(), words.next()) {
                (Some(mode), Some(_), Some(oid)) => Ok((
                    path.to_string(),
                    Held {
                        mode: mode.to_string(),
                        oid: oid.to_string(),
                    },
                )),
                _ => anyhow::bail!("cannot read a line of git ls-tree {rev}: {line:?}"),
            }
        })
        .collect()
}

/// The paths of `files` whose bytes on the disk are the ones `HEAD` holds. `git status` is not
/// asked: it hides an edit of a path marked `--assume-unchanged`.
fn same_as_head<'a>(
    root: &Path,
    files: &BTreeMap<&'a str, &Held>,
) -> anyhow::Result<BTreeSet<&'a str>> {
    let mut same = BTreeSet::new();
    let mut regular: Vec<(&str, &str)> = Vec::new();
    for (&path, held) in files {
        let at = root.join(path);
        let on_disk = std::fs::symlink_metadata(&at)
            .with_context(|| format!("cannot read {path}"))?
            .file_type();
        if held.is_regular() && on_disk.is_file() {
            regular.push((path, &held.oid));
        } else if held.mode == "120000" && on_disk.is_symlink() {
            let target = std::fs::read_link(&at).with_context(|| format!("cannot read {path}"))?;
            let bytes = git(root, &["cat-file", "blob", &held.oid])?;
            if target.to_string_lossy().as_bytes() == bytes {
                same.insert(path);
            }
        }
    }
    for some in regular.chunks(1000) {
        let mut args = vec!["hash-object", "--"];
        args.extend(some.iter().map(|(path, _)| *path));
        let ids = String::from_utf8_lossy(&git(root, &args)?).into_owned();
        same.extend(
            some.iter()
                .zip(ids.lines())
                .filter(|((_, oid), id)| oid == id)
                .map(|((path, _), _)| *path),
        );
    }
    Ok(same)
}

/// The files of the moved collections whose end `<ref>` settles, and the ones it leaves to a
/// human. "Place" is where the last move of the run leaves a file.
#[derive(Default)]
struct Settled {
    /// The paths before the run of the files that take `<ref>`'s version or go: no move rewrites
    /// them.
    files: BTreeSet<String>,
    /// Each place that gets `<ref>`'s version, with its object when the bytes are other ones.
    take: BTreeMap<String, Option<String>>,
    /// The places of the files that go.
    remove: BTreeSet<String>,
    /// The paths before the run of the files that go.
    left_out: BTreeSet<String>,
    /// The paths before the run of the files this branch changed and `<ref>` removed.
    conflicts: BTreeSet<String>,
    /// For each place, the moves that carry a file of it there: the index in `due`, and the path
    /// of the file before that move.
    carried: BTreeMap<String, BTreeSet<(usize, String)>>,
}

/// Settle the files of the collections `due` moves against `<ref>` at the commit `at`; `base` is
/// the merge base. Two files of the same bytes that end at one place are settled together: the
/// place is this branch's when one of them is.
fn settle(root: &Path, at: &str, base: &str, due: &[Due]) -> anyhow::Result<Settled> {
    let mut settled = Settled::default();
    if due.is_empty() {
        return Ok(settled);
    }
    let (at_base, here, there) = (
        files_at(root, base)?,
        files_at(root, "HEAD")?,
        files_at(root, at)?,
    );
    let mut places: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for file in due.iter().flat_map(|d| &d.files) {
        let mut by = BTreeSet::new();
        let place = due.iter().enumerate().fold(file.clone(), |at, (n, d)| {
            match moved(&at, &d.from.dir(), &d.to.dir()) {
                Some(next) => {
                    by.insert((n, at));
                    next
                }
                None => at,
            }
        });
        settled.carried.entry(place.clone()).or_default().extend(by);
        places.entry(place).or_default().insert(file);
    }
    let unchanged: BTreeMap<&str, &Held> = places
        .values()
        .flatten()
        .filter_map(|&f| {
            let held = here.get(f)?;
            (at_base.get(f) == Some(held)).then_some((f, held))
        })
        .collect();
    let untouched = same_as_head(root, &unchanged)?;
    let readmes: BTreeSet<String> = due
        .iter()
        .map(|d| format!("{}/readme.md", d.to.dir()))
        .collect();
    for (place, files) in places {
        let ours = files.iter().any(|f| !untouched.contains(f));
        let owned = || files.iter().map(|f| f.to_string());
        match there.get(&place) {
            Some(theirs) => {
                // A link is never written through: one that differs stays this branch's.
                let takes = |f: &&str| {
                    here.get(*f)
                        .is_some_and(|h| h == theirs || (h.is_regular() && theirs.is_regular()))
                };
                if ours || !files.iter().all(takes) {
                    continue;
                }
                settled.files.extend(owned());
                let other = !files
                    .iter()
                    .all(|f| here.get(*f).is_some_and(|h| h.oid == theirs.oid));
                settled
                    .take
                    .insert(place, other.then(|| theirs.oid.clone()));
            }
            None if readmes.contains(&place) => {}
            None if ours => settled.conflicts.extend(
                files
                    .iter()
                    .filter(|f| at_base.contains_key(**f))
                    .map(|f| f.to_string()),
            ),
            None => {
                settled.files.extend(owned());
                settled.left_out.extend(owned());
                settled.remove.insert(place);
            }
        }
    }
    Ok(settled)
}

/// `path` after the folder `from` moved to `to`; `None` when it is not below `from`.
fn moved(path: &str, from: &str, to: &str) -> Option<String> {
    let rest = path.strip_prefix(from).filter(|r| r.starts_with('/'))?;
    Some(format!("{to}{rest}"))
}

/// The files every plan of the run reads for a mention: the ones this branch changed, and the ones
/// of the moved collections that `<ref>` does not settle. Each is held by its path now, with its
/// path before the run (two when a move kept one of two identical files).
struct Scope(BTreeMap<String, BTreeSet<String>>);

impl Scope {
    /// The files of `paths`, at their places before the run.
    fn new(paths: impl IntoIterator<Item = String>) -> Self {
        Scope(
            paths
                .into_iter()
                .map(|p| (p.clone(), BTreeSet::from([p])))
                .collect(),
        )
    }

    /// Follow the files below the folder `from` to the folder `to`. No file is read at its old
    /// path again: that is the place of another collection when a later move takes it.
    fn follow(&mut self, from: &str, to: &str) {
        for (path, before) in std::mem::take(&mut self.0) {
            let path = moved(&path, from, to).unwrap_or(path);
            self.0.entry(path).or_default().extend(before);
        }
    }

    /// The paths before the run of the file at `path` now.
    fn before(&self, path: &str) -> Vec<String> {
        self.0
            .get(path)
            .map_or_else(|| vec![path.to_string()], |b| b.iter().cloned().collect())
    }

    /// What `plan`, made in this scope, rewrites and leaves by hand, by the paths before the run,
    /// so an apply reports the files its dry run listed.
    fn report(&self, plan: &Plan) -> Report {
        let edits = plan
            .edits
            .iter()
            .flat_map(|e| self.before(&e.rel).into_iter().map(|p| (p, e.count)))
            .collect();
        let by_hand = plan
            .by_hand
            .iter()
            .flat_map(|(at, why)| {
                let (path, line) = place(at, why);
                self.before(path)
                    .into_iter()
                    .map(move |p| (p, line, why.clone()))
            })
            .collect();
        Report { edits, by_hand }
    }
}

/// What one move rewrites (path, citations) and leaves by hand (path, line of a frontmatter, why).
struct Report {
    edits: Vec<(String, usize)>,
    by_hand: Vec<(String, Option<u64>, String)>,
}

/// A by-hand place of a plan as its path and, for a line of a frontmatter, the line.
fn place<'a>(at: &'a str, why: &str) -> (&'a str, Option<u64>) {
    if why == mv::IN_FRONTMATTER {
        if let Some((path, line)) = at.rsplit_once(':') {
            if let Ok(line) = line.parse() {
                return (path, Some(line));
            }
        }
    }
    (at, None)
}

/// The plan of the due move `d` as the checkout stands now: it reads the files of `scope` for a
/// mention.
fn plan_of(root: &Path, scope: &Scope, d: &Due) -> Result<Plan, String> {
    let paths = scope.0.keys().cloned().collect();
    plan_scoped(root, &d.rec.from, &d.rec.to, Some(&paths))
        .map_err(|why| format!("{} -> {}: {why}", d.rec.from, d.rec.to))
}

/// The paths a plan writes, for the dirty check and the commit line: [`Plan::touched`] and the
/// state folders.
fn touched_by(plan: &Plan) -> Touched {
    let mut touched = plan.touched();
    if let Some((from, to)) = &plan.state {
        touched.dirs.insert(from.clone());
        touched.dirs.insert(to.clone());
    }
    touched
}

/// The paths the due moves of `steps` may write, known before any write: the map; the folder,
/// state folder and box readme of each side of every due move; what the plan of each move that is
/// not chained writes; and, for a chained move, each file of `scope` that names its source. A file
/// that names an address between two links of a chain is read by no plan made before the run.
fn guarded(root: &Path, scope: &Scope, steps: &[(&Due, Option<Plan>)]) -> Touched {
    let mut guard = Touched::default();
    guard.files.insert(MOVES_FILE.to_string());
    for (d, plan) in steps {
        for side in [&d.from, &d.to] {
            guard.dirs.insert(side.dir());
            guard
                .dirs
                .insert(format!("{STATE_DIR}/{}/{}", side.box_key, side.collection));
            guard
                .files
                .insert(format!("{BOXES_DIR}/{}/readme.md", side.box_key));
        }
        match plan {
            Some(plan) => guard.extend(touched_by(plan)),
            None => {
                for path in scope.0.keys() {
                    let names_it = std::fs::read_to_string(root.join(path))
                        .is_ok_and(|text| mv::mentions(&text, &d.from, &d.to));
                    if names_it {
                        guard.files.insert(path.clone());
                    }
                }
            }
        }
    }
    guard
}

/// The paths of `dirty` that `touched` holds, sorted, once each.
fn held(dirty: &[String], touched: &Touched) -> Vec<String> {
    dirty
        .iter()
        .filter(|p| touched.holds(p))
        .cloned()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// The commit line of a relayout to `rref` that wrote `touched`.
fn commit_line(root: &Path, rref: &str, touched: &Touched) -> Result<String, String> {
    let subject = format!("docs(boxes): relayout to {rref}'s layout");
    let message = format!(
        "git commit -m {} --",
        shell_quote(&subject).unwrap_or_else(|| "'docs(boxes): relayout'".to_string())
    );
    commit_line_for(root, touched, &message, false)
}

/// Write `bytes` to `path` whole: into a new file beside it, then one rename over it, so a run that
/// stops never leaves a file half written. A file that is there keeps its permissions.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_whole_with(path, bytes, |file, bytes| file.write_all(bytes))
}

/// [`write_whole`], with the step that writes the bytes into the new file as a parameter.
fn write_whole_with(
    path: &Path,
    bytes: &[u8],
    fill: impl FnOnce(&mut std::fs::File, &[u8]) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let name = path.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "the path names no file")
    })?;
    let mut scratch = std::ffi::OsString::from(".");
    scratch.push(name);
    scratch.push(format!(".relayout-{}", std::process::id()));
    let scratch = path.with_file_name(scratch);
    let written = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&scratch)?;
        fill(&mut file, bytes)?;
        if let Ok(was) = std::fs::metadata(path) {
            file.set_permissions(was.permissions())?;
        }
        std::fs::rename(&scratch, path)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&scratch);
    }
    written
}

/// The command that gives `place` the bytes it has at the commit `at`, from any folder.
fn show_command(root: &Path, at: &str, place: &str) -> String {
    let spec = format!("{at}:./{place}");
    match (
        shell_quote(&root.to_string_lossy()),
        shell_quote(&spec),
        shell_quote(&root.join(place).to_string_lossy()),
    ) {
        (Some(dir), Some(spec), Some(to)) => format!("git -C {dir} show {spec} > {to}"),
        _ => format!("by hand: its name holds a line break; take its bytes from {spec}"),
    }
}

/// The command that removes `place`, from any folder.
fn remove_command(root: &Path, place: &str) -> String {
    match shell_quote(&root.join(place).to_string_lossy()) {
        Some(path) => format!("rm -- {path}"),
        None => "by hand: its name holds a line break; remove it".to_string(),
    }
}

/// `codescout box relayout` in the checkout `root`, with the words after `relayout`.
pub(super) async fn relayout(root: &Path, words: &[String], help: bool, json: bool) -> Outcome {
    relayout_with(root, words, help, json, || {}).await
}

/// [`relayout`], which calls `resolved` once it has resolved `<ref>` to a commit and before it
/// reads anything of `<ref>`: a test moves `<ref>` there.
async fn relayout_with(
    root: &Path,
    words: &[String],
    help: bool,
    json: bool,
    resolved: impl FnOnce(),
) -> Outcome {
    let opts = match options(words) {
        Ok(opts) => opts,
        Err(why) => return super::not_done(json, &format!("{why}; usage: {SHORT_USAGE}")),
    };
    let json = json || opts.json;
    if help || opts.help {
        return Outcome {
            code: 0,
            stdout: super::help_stdout(json, RELAYOUT_USAGE.to_string()),
        };
    }
    let rref = match opts.to {
        Some(rref) => rref,
        None => match resolve_target(root) {
            Ok(Some(t)) => t.branch,
            Ok(None) => {
                return super::not_done(
                    json,
                    "no target branch (codescout box target names none): name the branch to \
                     follow with --to <ref>",
                )
            }
            Err(e) => {
                return super::not_done(
                    json,
                    &format!(
                        "the target branch is unknown: {}; name the branch to follow with \
                         --to <ref>",
                        one_line(&e)
                    ),
                )
            }
        },
    };
    let _guard = if opts.apply {
        match lock(root, "box relayout").await {
            Ok(guard) => Some(guard),
            Err(e) => return super::not_done(json, &one_line(&e)),
        }
    } else {
        None
    };
    // Every read of `<ref>` is a read of this one commit: a commit that lands on `<ref>` during
    // the run would mix in, and a file read as absent there is removed here.
    let at = match ref_commit(root, &rref) {
        Ok(at) => at,
        Err(e) => {
            return super::not_done(
                json,
                &format!("cannot resolve {rref} to a commit: {}", one_line(&e)),
            )
        }
    };
    resolved();
    // One read of `<ref>`'s map: the records replayed are the records of the text written. A map
    // that does not parse is refused: read as empty, it would say nothing is due.
    let (text, recs) = match moves::map_at_as(root, &at, &rref) {
        Ok(map) => map,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let ours = match moves::read_map(root) {
        Ok(ours) => ours,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let found = merge_base(root, &at)
        .and_then(|base| changed_since(root, &base).map(|changed| (base, changed)));
    let (base, changed) = match found {
        Ok(found) => found,
        Err(e) => {
            return super::not_done(
                json,
                &format!(
                    "cannot tell what this branch changed since it left {rref}: {}",
                    one_line(&e)
                ),
            )
        }
    };
    let (due, skipped) = match due_moves(root, &recs, &ours, &rref) {
        Ok(found) => found,
        Err(why) => return super::not_done(json, &why),
    };
    let settled = match settle(root, &at, &base, &due) {
        Ok(settled) => settled,
        Err(e) => {
            return super::not_done(
                json,
                &format!(
                    "cannot compare the moved files with {rref}: {}",
                    one_line(&e)
                ),
            )
        }
    };
    // A path the branch deleted is no file: a move would carry it onto a live one.
    let mut scope = Scope::new(
        changed
            .into_iter()
            .filter(|p| std::fs::symlink_metadata(root.join(p)).is_ok())
            .chain(due.iter().flat_map(|d| d.files.iter().cloned()))
            .filter(|p| !settled.files.contains(p)),
    );
    // The plan of each move that no earlier move of the run changes; a chained move is planned
    // when the moves before it are applied.
    let mut steps: Vec<(&Due, Option<Plan>)> = Vec::new();
    for d in &due {
        if d.chained {
            steps.push((d, None));
            continue;
        }
        match plan_of(root, &scope, d) {
            Ok(plan) => steps.push((d, Some(plan))),
            Err(why) => return super::not_done(json, &why),
        }
    }
    if !opts.apply {
        let steps: Vec<_> = steps
            .iter()
            .map(|(d, plan)| (*d, plan.as_ref().map(|p| scope.report(p))))
            .collect();
        return render(json, &rref, &at, &steps, skipped, &settled, None);
    }
    let dirty = match dirty_paths(root) {
        Ok(dirty) => dirty,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let held_now = held(&dirty, &guarded(root, &scope, &steps));
    if !held_now.is_empty() {
        return refused(
            json,
            &format!(
                "{} path(s) this run writes hold uncommitted changes: {}; commit or stash them, \
                 then run it again",
                held_now.len(),
                named(&held_now)
            ),
            &[],
        );
    }
    let here = std::fs::read(root.join(MOVES_FILE)).ok();
    if due.is_empty()
        && text
            .as_ref()
            .is_none_or(|t| Some(t.as_bytes()) == here.as_deref())
    {
        let nothing = Applied {
            derived: None,
            commit: None,
        };
        return render(json, &rref, &at, &[], skipped, &settled, Some(nothing));
    }
    // Read before the first write: a version git cannot read stops the run whole.
    let mut theirs: Vec<(&String, Vec<u8>)> = Vec::new();
    for (place, oid) in &settled.take {
        let Some(oid) = oid else { continue };
        match git(root, &["cat-file", "blob", oid]) {
            Ok(bytes) => theirs.push((place, bytes)),
            Err(e) => {
                return super::not_done(
                    json,
                    &format!("cannot read {place} at {rref}: {}", one_line(&e)),
                )
            }
        }
    }
    let mut touched = Touched::default();
    touched.files.insert(MOVES_FILE.to_string());
    let mut done: Vec<(&Due, Option<Report>)> = Vec::new();
    let removed: Vec<&String> = settled.remove.iter().collect();
    let take = |place: &String| Left {
        place: place.clone(),
        command: show_command(root, &at, place),
        after_the_rerun: false,
    };
    let remove = |place: &String| Left {
        place: place.clone(),
        command: remove_command(root, place),
        after_the_rerun: false,
    };
    // The places the first `applied` moves carried a file to or toward, and with `failed`, the
    // move that stopped part way, the files it moved. A second run settles none of them: it
    // settles the files of the moves due then, and a moved file is this branch's change against
    // the merge base. One a later move carries on reaches its place in the second run.
    let carried = |applied: usize, failed: Option<usize>| -> Vec<Left> {
        let done = |(n, before): &(usize, String)| {
            *n < applied
                || (failed == Some(*n) && std::fs::symlink_metadata(root.join(before)).is_err())
        };
        let places = theirs.iter().map(|(place, _)| (*place, true));
        let places = places.chain(removed.iter().map(|place| (*place, false)));
        let places = places.filter_map(|(place, taken)| {
            let by = settled.carried.get(place)?;
            let left = if taken { take(place) } else { remove(place) };
            by.iter().any(done).then(|| Left {
                after_the_rerun: !by.iter().all(done),
                ..left
            })
        });
        places.collect()
    };
    let stop = |touched: &Touched, applied: usize, wrote: bool, reason: String, left: &[Left]| {
        let commit = wrote.then(|| commit_line(root, &rref, touched));
        stopped(
            json,
            &rref,
            &at,
            (applied, due.len()),
            &reason,
            commit,
            left,
        )
    };
    for (n, d) in due.iter().enumerate() {
        let plan = match plan_of(root, &scope, d) {
            Ok(plan) => plan,
            Err(why) => return stop(&touched, n, n > 0, why, &carried(n, None)),
        };
        // A backstop: the guard above already holds every path a chained move writes.
        let held_late = held(&dirty, &touched_by(&plan));
        if !held_late.is_empty() {
            let why = format!(
                "{} -> {}: {} path(s) it writes held uncommitted changes before the run: {}",
                d.rec.from,
                d.rec.to,
                held_late.len(),
                named(&held_late)
            );
            return stop(&touched, n, n > 0, why, &carried(n, None));
        }
        touched.extend(touched_by(&plan));
        if let Err(e) = mv::apply(root, &plan) {
            let why = format!("{} -> {}: {e:#}", d.rec.from, d.rec.to);
            return stop(&touched, n, true, why, &carried(n, Some(n)));
        }
        // A box the move makes gets `<ref>`'s readme when `<ref>` has one, so an edit `<ref>` made
        // to it after its move merges with no conflict.
        if let Some(readme) = &plan.box_made {
            if let Ok(bytes) = git(root, &["show", &format!("{at}:./{readme}")]) {
                if let Err(e) = write_whole(&root.join(readme), &bytes) {
                    let why = format!("cannot write {readme}: {e}");
                    let mut left = carried(n + 1, None);
                    left.push(take(readme));
                    return stop(&touched, n + 1, true, why, &left);
                }
            }
        }
        done.push((d, Some(scope.report(&plan))));
        scope.follow(&plan.from.dir(), &plan.to.dir());
        if let Some((from, to)) = &plan.state {
            scope.follow(from, to);
        }
    }
    // Every place lies in the destination of a move, which `touched` holds. No move is due after
    // the moves, so a run that stops here names each place it leaves, with its command.
    let left = |taken: usize, gone: usize| -> Vec<Left> {
        let taken = theirs[taken..].iter().map(|(place, _)| take(place));
        taken
            .chain(removed[gone..].iter().map(|place| remove(place)))
            .collect()
    };
    for (n, (place, bytes)) in theirs.iter().enumerate() {
        if let Err(e) = write_whole(&root.join(place), bytes) {
            let why = format!("cannot write {place}: {e}");
            return stop(&touched, due.len(), true, why, &left(n, 0));
        }
    }
    for (n, place) in removed.iter().enumerate() {
        let path = root.join(place);
        if let Err(e) = std::fs::remove_file(&path) {
            let why = format!("cannot remove {place}: {e}");
            return stop(&touched, due.len(), true, why, &left(theirs.len(), n));
        }
        // It takes an empty folder only.
        let _ = path.parent().map(std::fs::remove_dir);
    }
    if let Some(text) = &text {
        if let Err(e) = write_whole(&root.join(MOVES_FILE), text.as_bytes()) {
            let why = format!("cannot write {MOVES_FILE}: {e}");
            return stop(&touched, due.len(), !due.is_empty(), why, &[]);
        }
    }
    let derived = refresh_derived(root).await;
    let applied = Applied {
        derived,
        commit: Some(commit_line(root, &rref, &touched)),
    };
    render(json, &rref, &at, &done, skipped, &settled, Some(applied))
}

/// What an apply did after the moves: the derived index and the commit line (`None`: nothing was
/// written).
struct Applied {
    derived: Option<String>,
    commit: Option<Result<String, String>>,
}

/// The failure of an apply that stopped after `applied` of `of` moves, with the commit line of
/// what it wrote (`None`: it wrote nothing). `left` names each place of the run that is not
/// settled, with the command that settles it: a second run settles none of them, because the move
/// that would is not due again. A second run applies the moves left and writes the map. `at` is the
/// commit `rref` was read at.
fn stopped(
    json: bool,
    rref: &str,
    at: &str,
    (applied, of): (usize, usize),
    reason: &str,
    commit: Option<Result<String, String>>,
    left: &[Left],
) -> Outcome {
    let commit = commit.map(|c| c.unwrap_or_else(|why| format!("by hand: {why}")));
    let stdout = if json {
        let pairs = |later: bool| {
            left.iter()
                .filter(|l| l.after_the_rerun == later)
                .map(|l| json!([l.place, l.command]))
                .collect::<Vec<_>>()
        };
        let v = json!({
            "done": false, "failed": reason, "applied": applied, "due": of, "at": at,
            "not_settled": pairs(false), "after_the_rerun": pairs(true),
            "commit": commit,
        });
        format!("{v}\n")
    } else {
        let mut out =
            format!("failed: {reason} ({rref} read at {at})\n{applied} of {of} move(s) applied");
        match &commit {
            Some(line) => {
                out.push_str("; what was written stays");
                if !left.is_empty() {
                    out.push_str("; a re-run settles none of the places below");
                }
                out.push('\n');
                for l in left {
                    let when = match l.after_the_rerun {
                        true => ", after the re-run, before its commit",
                        false => "",
                    };
                    out.push_str(&format!("not settled {}{when}: {}\n", l.place, l.command));
                }
                let then = match applied < of {
                    true => "it applies the moves left and writes",
                    false => "no move is due then, and it writes",
                };
                out.push_str(&format!(
                    "commit: {line}\nthen run codescout box relayout again: {then} {MOVES_FILE}\n"
                ));
            }
            None => out.push_str("; nothing was written\n"),
        }
        out
    };
    Outcome { code: 1, stdout }
}

/// A place a stopped run leaves to a human, with the command that settles it.
struct Left {
    place: String,
    command: String,
    /// The file reaches the place only when a second run applies the moves left, so the command
    /// runs after that run, before its commit line, which takes the place too.
    after_the_rerun: bool,
}

/// Add `lines` to `out`, each after `label`: the first [`SHOWN`], then how many more there are.
fn list(out: &mut String, label: &str, lines: impl ExactSizeIterator<Item = String>) {
    let more = lines.len().saturating_sub(SHOWN);
    for line in lines.take(SHOWN) {
        out.push_str(&format!("{label} {line}\n"));
    }
    if more > 0 {
        out.push_str(&format!("{label} and {more} more; --json lists them all\n"));
    }
}

/// The answer of a dry run or an apply that went through; `at` is the commit `rref` was read at.
fn render(
    json: bool,
    rref: &str,
    at: &str,
    steps: &[(&Due, Option<Report>)],
    skipped: usize,
    settled: &Settled,
    applied: Option<Applied>,
) -> Outcome {
    let reports = || steps.iter().filter_map(|(_, report)| report.as_ref());
    let mut rewritten: BTreeMap<&str, usize> = BTreeMap::new();
    for (path, count) in reports().flat_map(|r| r.edits.iter()) {
        *rewritten.entry(path.as_str()).or_default() += count;
    }
    let by_hand: BTreeSet<_> = reports().flat_map(|r| r.by_hand.iter()).collect();
    let commit = applied
        .as_ref()
        .and_then(|a| a.commit.as_ref())
        .map(|c| c.clone().unwrap_or_else(|why| format!("by hand: {why}")));
    if json {
        let v = json!({
            "ref": rref,
            "at": at,
            "due": steps
                .iter()
                .map(|(d, _)| {
                    json!({"id": d.rec.id, "from": d.rec.from, "to": d.rec.to, "chained": d.chained})
                })
                .collect::<Vec<_>>(),
            "skipped": skipped,
            "rewrites": rewritten.len(),
            "rewritten": rewritten.iter().map(|(p, n)| json!([p, n])).collect::<Vec<_>>(),
            "by_hand": by_hand.iter().map(|(path, line, _)| json!([path, line])).collect::<Vec<_>>(),
            "from_ref": settled.take.len(),
            "left_out": settled.left_out,
            "conflicts": settled.conflicts,
            "applied": applied.is_some(),
            "derived_index": applied.as_ref().and_then(|a| a.derived.clone()),
            "commit": commit,
        });
        return Outcome {
            code: 0,
            stdout: format!("{v}\n"),
        };
    }
    let mut out = format!(
        "relayout to {rref} at {at}: {} move(s) due, {skipped} skipped\n",
        steps.len()
    );
    for (d, report) in steps {
        let into = if d.into_existing {
            "; into the folder there, file by file"
        } else {
            ""
        };
        let Some(report) = report else {
            out.push_str(&format!(
                "due {} -> {} ({}): its rewrites are known once the move before it is applied{into}\n",
                d.rec.from, d.rec.to, d.rec.id
            ));
            continue;
        };
        let citations: usize = report.edits.iter().map(|(_, n)| n).sum();
        out.push_str(&format!(
            "due {} -> {} ({}): {} file(s) rewritten ({citations} citation(s)){into}\n",
            d.rec.from,
            d.rec.to,
            d.rec.id,
            report.edits.len()
        ));
        for (path, count) in report.edits.iter().take(SHOWN) {
            out.push_str(&format!("rewrite {path}: {count} citation(s)\n"));
        }
        if report.edits.len() > SHOWN {
            out.push_str(&format!(
                "rewrite and {} more file(s); --json lists them all\n",
                report.edits.len() - SHOWN
            ));
        }
    }
    if !settled.take.is_empty() {
        out.push_str(&format!(
            "{} file(s) this branch did not change take {rref}'s version\n",
            settled.take.len()
        ));
    }
    let left_out = settled.left_out.iter();
    list(
        &mut out,
        "left out",
        left_out.map(|p| format!("{p}: removed on {rref}, untouched here")),
    );
    let conflicts = settled.conflicts.iter();
    list(
        &mut out,
        "conflict",
        conflicts.map(|p| {
            format!("{p}: removed on {rref}, changed here; kept, for you to settle in the merge")
        }),
    );
    list(
        &mut out,
        "by hand",
        by_hand.iter().map(|(path, line, why)| {
            let line = line.map_or_else(String::new, |n| format!(":{n}"));
            format!("{path}{line}: {why}")
        }),
    );
    let summary = match (&applied, &commit) {
        (None, _) if steps.is_empty() => {
            format!("no move is due: this branch has {rref}'s layout; a dry run, nothing written")
        }
        (None, _) => "a dry run, nothing written: run it again with --apply".to_string(),
        (Some(_), None) => {
            format!("no move is due: this branch has {rref}'s layout; nothing written")
        }
        (Some(_), Some(_)) => {
            format!("applied, {MOVES_FILE} is {rref}'s copy; nothing committed")
        }
    };
    out.push_str(&format!("summary: {summary}\n"));
    if let Some(derived) = applied.as_ref().and_then(|a| a.derived.as_ref()) {
        out.push_str(&format!("derived index: {derived}\n"));
    }
    if let Some(commit) = commit {
        out.push_str(&format!("commit: {commit}\n"));
    }
    Outcome {
        code: 0,
        stdout: out,
    }
}

#[cfg(test)]
mod tests {
    use super::super::mv::tests::{commit_all, fill, put, read};
    use super::super::target;
    use super::*;

    /// A repository whose target `dev` ran `box mv <from> <to> --apply` for each of `moves` and
    /// committed each, with the checkout on `work`, cut from `dev` before the moves. Both have the
    /// files of `base` (path, text).
    async fn behind_moves(base: &[(&str, &str)], moves: &[(&str, &str)]) -> target::tests::Fixture {
        let f = target::tests::fixture(true, true, None);
        let r = f.t.repo.path();
        // The write lock of a verb is no file of the history (a real project ignores it).
        put(r, ".git/info/exclude", "/.codescout/write.lock*\n");
        fill(r, false);
        for (path, text) in base {
            put(r, path, text);
        }
        commit_all(r, "layout");
        f.t.g(&["branch", "-f", "dev", "HEAD"]);
        f.t.g(&["branch", "work"]);
        f.t.g(&["checkout", "-q", "dev"]);
        for (from, to) in moves {
            let words = [*from, *to, "--apply"].map(String::from);
            let out = mv::mv(r, &words, false, false).await;
            assert_eq!(out.code, 0, "{from} -> {to}: {}", out.stdout);
            commit_all(r, &format!("docs(boxes): move {from} to {to}"));
        }
        f.t.g(&["checkout", "-q", "work"]);
        f
    }

    /// [`behind_moves`] for the move of `runtime/recon` to the box `codescout`; with `chain`, then
    /// for its move on to `codescout/ops/recon`.
    async fn behind(chain: bool) -> target::tests::Fixture {
        let moves = [
            ("runtime/recon", "codescout"),
            ("codescout/recon", "codescout/ops/recon"),
        ];
        behind_moves(&[], &moves[..if chain { 2 } else { 1 }]).await
    }

    async fn run(root: &Path, words: &[&str]) -> Outcome {
        let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        relayout(root, &words, false, false).await
    }

    fn parse(out: &Outcome) -> serde_json::Value {
        serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
    }

    /// Run the commit line `out` printed, in the repository of `f`.
    fn commit_by_the_printed_line(f: &target::tests::Fixture, out: &Outcome) {
        let line = out
            .stdout
            .lines()
            .find_map(|l| l.strip_prefix("commit: "))
            .unwrap_or_else(|| panic!("no commit line: {}", out.stdout));
        let ran = std::process::Command::new("sh")
            .args(["-c", line])
            .current_dir(f.t.repo.path())
            .env("HOME", f.t.home.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "{line}: {}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }

    // mutation: the dry run writes, or a due record is left out, or it is read from the working
    // tree in place of the target.
    #[tokio::test]
    async fn a_dry_run_lists_the_due_move_and_writes_nothing() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        let out = run(r, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let s = &out.stdout;
        assert!(
            s.starts_with("relayout to dev at ") && s.contains(": 1 move(s) due, 0 skipped\n"),
            "{s}"
        );
        assert!(s.contains("due runtime/recon -> codescout/recon ("), "{s}");
        assert!(s.contains("a dry run, nothing written"), "{s}");
        assert!(!s.contains("commit: "), "{s}");
        assert!(r.join("docs/boxes/runtime/recon/e1.md").is_file());
        assert!(!r.join("docs/boxes/codescout").exists());
        assert!(!r.join(MOVES_FILE).exists());
        let v = parse(&run(r, &["--json"]).await);
        let theirs = moves::moves_at(r, "dev").unwrap();
        assert_eq!(v["due"][0]["id"], theirs[0].id, "{v}");
        assert_eq!(v["due"][0]["to"], "codescout/recon", "{v}");
        assert_eq!(v["ref"], "dev", "the target is the default ref: {v}");
        assert_eq!(v["applied"], false, "{v}");
        assert_eq!(v["commit"], serde_json::Value::Null, "{v}");
    }

    /// The bytes of `path` at the commit `rev`.
    fn shown(f: &target::tests::Fixture, rev: &str, path: &str) -> String {
        let out =
            f.t.git()
                .run(&["show", &format!("{rev}:{path}")], None)
                .unwrap();
        assert!(out.status.success(), "{rev}:{path}");
        String::from_utf8(out.stdout).unwrap()
    }

    // mutation: the commit `<ref>` was read at is not printed, or another commit (`HEAD`, the merge
    // base) is printed in its place, in the text or in the JSON.
    #[tokio::test]
    async fn the_commit_the_ref_was_read_at_is_printed_in_the_text_and_the_json() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        let at = f.t.g(&["rev-parse", "dev"]);
        let first = format!("relayout to dev at {at}: 1 move(s) due, 0 skipped\n");
        let out = run(r, &[]).await;
        assert!(out.stdout.starts_with(&first), "{}", out.stdout);
        assert_eq!(parse(&run(r, &["--json"]).await)["at"], at);
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.starts_with(&first), "{}", out.stdout);
        commit_by_the_printed_line(&f, &out);
        let v = parse(&run(r, &["--apply", "--json"]).await);
        assert_eq!(v["at"], at, "nothing is due, and the commit is named: {v}");
    }

    // mutation: a read of the run (the map, the merge base, the files, the box readme) names `<ref>`, not the
    // commit it had at the start, so a commit that lands on `<ref>` during the run mixes in: the
    // map of one commit with the files of the other, and an entry only the newer commit removed
    // is deleted here.
    #[tokio::test]
    async fn a_ref_that_moves_during_the_run_is_read_at_the_commit_it_had_at_the_start() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        let start = f.t.g(&["rev-parse", "dev"]);
        let e1 = "docs/boxes/codescout/recon/e1.md";
        let e2 = "docs/boxes/codescout/recon/e2.md";
        let readme = "docs/boxes/codescout/readme.md";
        let mine = format!("{}mine\n", read(r, "docs/boxes/runtime/recon/e2.md"));
        put(r, "docs/boxes/runtime/recon/e2.md", &mine);
        put(r, "docs/work.md", "# Work\n");
        commit_all(r, "work: an edit and another file");
        // The later commit merges this branch, so its merge base with the branch is the branch's
        // tip: read there, the branch's own edit of e2 would look untouched and be replaced.
        f.t.g(&["checkout", "-q", "dev"]);
        f.t.g(&["merge", "-q", "--no-edit", "work"]);
        f.t.g(&["checkout", "-q", "work"]);
        let map = format!("{}# later\n", shown(&f, "dev", MOVES_FILE));
        on_dev(
            &f,
            &[
                (e1, None),
                (readme, Some("---\ntitle: Later\n---\n")),
                (MOVES_FILE, Some(&map)),
            ],
        );
        let later = f.t.g(&["rev-parse", "dev"]);
        assert_eq!(
            f.t.g(&["merge-base", "work", &later]),
            f.t.g(&["rev-parse", "work"])
        );
        f.t.g(&["branch", "-f", "dev", &start]);
        let words = ["--apply".to_string()];
        // The seam: `dev` moves once the run has resolved it, before any read of it.
        let out = relayout_with(r, &words, false, false, || {
            f.t.g(&["update-ref", "refs/heads/dev", &later]);
        })
        .await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(
            f.t.g(&["rev-parse", "dev"]),
            later,
            "dev moved during the run"
        );
        assert!(r.join(e1).is_file(), "{}", out.stdout);
        assert_eq!(read(r, e1), shown(&f, &start, e1), "{}", out.stdout);
        assert!(!out.stdout.contains("left out"), "{}", out.stdout);
        assert_eq!(read(r, e2), mine, "{}", out.stdout);
        assert_eq!(read(r, readme), shown(&f, &start, readme));
        assert_eq!(read(r, MOVES_FILE), shown(&f, &start, MOVES_FILE));
        assert!(
            out.stdout
                .starts_with(&format!("relayout to dev at {start}: 1 move(s) due")),
            "{}",
            out.stdout
        );
    }

    // mutation: the target's map, its box readme or the changes of this branch are read from the
    // top of the repository, so in a subdirectory nothing is due, a citation of this branch stays, a
    // dirty file is not seen, or the box the move makes has a readme of its own.
    #[tokio::test]
    async fn a_project_in_a_subdirectory_follows_the_target() {
        let f = target::tests::fixture(true, true, None);
        let top = f.t.repo.path();
        put(top, ".git/info/exclude", "/sub/.codescout/write.lock*\n");
        let r = &top.join("sub");
        fill(r, false);
        commit_all(top, "layout");
        f.t.g(&["branch", "-f", "dev", "HEAD"]);
        f.t.g(&["branch", "work"]);
        f.t.g(&["checkout", "-q", "dev"]);
        let words = ["runtime/recon", "codescout", "--apply"].map(String::from);
        let out = mv::mv(r, &words, false, false).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let readme = "docs/boxes/codescout/readme.md";
        let edited = format!("{}\nEdited on dev.\n", read(r, readme));
        put(r, readme, &edited);
        commit_all(top, "docs(boxes): move");
        f.t.g(&["checkout", "-q", "work"]);
        put(r, "docs/notes.md", "Read [[runtime-recon]].\n");
        commit_all(top, "work");
        let out = run(r, &[]).await;
        assert!(
            out.stdout.starts_with(&format!(
                "relayout to dev at {}: 1 move(s) due, 0 skipped\n",
                f.t.g(&["rev-parse", "dev"])
            )),
            "{}",
            out.stdout
        );
        // A file the run writes and that holds an uncommitted change stops it.
        put(r, "docs/notes.md", "Read [[runtime-recon]] now.\n");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.contains("docs/notes.md"), "{}", out.stdout);
        commit_all(top, "work: now");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/codescout/recon/e1.md").is_file());
        assert!(!r.join("docs/boxes/runtime/recon").exists());
        assert_eq!(read(r, "docs/notes.md"), "Read [[codescout-recon]] now.\n");
        assert_eq!(read(r, readme), edited);
        assert_eq!(moves::read_map(r).unwrap().len(), 1);
    }

    // mutation: the apply appends a record or writes a map of its own, or an entry the branch
    // added stays behind.
    #[tokio::test]
    async fn apply_moves_the_collection_and_copies_the_targets_map() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        put(
            r,
            "docs/boxes/runtime/recon/e3.md",
            "---\nkind: entry\ntitle: Three\n---\n\nbody\n",
        );
        commit_all(r, "work: an entry");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        for e in ["e1.md", "e2.md", "e3.md", "readme.md"] {
            assert!(
                r.join("docs/boxes/codescout/recon").join(e).is_file(),
                "{e}"
            );
        }
        assert!(!r.join("docs/boxes/runtime/recon").exists());
        assert!(r
            .join(".codescout/box/state/codescout/recon/state.json")
            .is_file());
        let theirs =
            f.t.git()
                .run(&["show", &format!("dev:{MOVES_FILE}")], None)
                .unwrap();
        assert!(theirs.status.success());
        assert_eq!(
            std::fs::read(r.join(MOVES_FILE)).unwrap(),
            theirs.stdout,
            "byte for byte"
        );
        let recs = moves::parse_moves(&read(r, MOVES_FILE)).unwrap();
        assert_eq!(recs.len(), 1, "no record of its own: {recs:?}");
        assert!(
            out.stdout
                .contains("commit: git ls-files -z -dmo --exclude-standard -- "),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout
                .contains("git commit -m 'docs(boxes): relayout to dev'\\''s layout' --"),
            "{}",
            out.stdout
        );
    }

    // mutation: a moved file, a box readme, the state or the map differ from the target's, or the
    // printed commit line leaves a written path out, so the merge into the target conflicts.
    #[tokio::test]
    async fn after_the_printed_commit_the_branch_merges_into_the_target_with_no_conflict() {
        for chain in [false, true] {
            let f = behind(chain).await;
            let r = f.t.repo.path();
            put(
                r,
                "docs/boxes/runtime/recon/e3.md",
                "---\nkind: entry\ntitle: Three\n---\n\nSee [[runtime-recon]].\n",
            );
            put(r, "docs/notes.md", "Read [[runtime-recon]].\n");
            commit_all(r, "work");
            let out = run(r, &["--to", "dev", "--apply"]).await;
            assert_eq!(out.code, 0, "chain={chain}: {}", out.stdout);
            commit_by_the_printed_line(&f, &out);
            assert_eq!(f.t.g(&["status", "--porcelain"]), "", "chain={chain}");
            let merged =
                f.t.git()
                    .run(&["merge", "--no-edit", "-q", "dev"], None)
                    .unwrap();
            assert!(
                merged.status.success(),
                "chain={chain}: {}{}",
                String::from_utf8_lossy(&merged.stdout),
                String::from_utf8_lossy(&merged.stderr)
            );
            let dir = if chain {
                "codescout/ops/recon"
            } else {
                "codescout/recon"
            };
            let key = dir.replace('/', "-");
            assert!(r.join(format!("docs/boxes/{dir}/e3.md")).is_file());
            assert_eq!(
                read(r, &format!("docs/boxes/{dir}/e3.md")),
                format!("---\nkind: entry\ntitle: Three\n---\n\nSee [[{key}]].\n")
            );
            assert_eq!(read(r, "docs/notes.md"), format!("Read [[{key}]].\n"));
        }
    }

    // mutation: a chain is planned against the checkout as it stood before the run, so the
    // second move of the chain is skipped; or the JSON dry run does not mark the move whose
    // rewrites it has not counted.
    #[tokio::test]
    async fn a_chain_of_moves_replays_in_one_run() {
        let f = behind(true).await;
        let r = f.t.repo.path();
        let v = parse(&run(r, &["--json"]).await);
        assert_eq!(v["due"][0]["chained"], false, "{v}");
        assert_eq!(v["due"][1]["chained"], true, "{v}");
        let out = run(r, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout
                .contains("due codescout/recon -> codescout/ops/recon (",)
                && out
                    .stdout
                    .contains("its rewrites are known once the move before it is applied"),
            "{}",
            out.stdout
        );
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(parse(&out)["due"].as_array().unwrap().len(), 2);
        assert!(r.join("docs/boxes/codescout/ops/recon/e1.md").is_file());
        assert!(!r.join("docs/boxes/codescout/recon").exists());
        assert!(!r.join("docs/boxes/runtime/recon").exists());
    }

    // mutation: a record whose source is gone is applied again, or makes the rerun fail; a rerun
    // with nothing due writes or prints a commit line.
    #[tokio::test]
    async fn a_record_whose_from_is_absent_is_skipped() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_by_the_printed_line(&f, &out);
        let out = run(r, &["--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let v = parse(&out);
        assert_eq!(v["due"], serde_json::json!([]), "{v}");
        assert_eq!(v["skipped"], 1, "{v}");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.contains("no move is due"), "{}", out.stdout);
        assert!(!out.stdout.contains("commit: "), "{}", out.stdout);
        assert_eq!(f.t.g(&["status", "--porcelain"]), "");
    }

    // mutation: the citation scope is every tracked file (as box mv's), so a file the branch did
    // not touch is rewritten and conflicts with the target's rewrite; or the scope leaves out the
    // files the branch changed.
    #[tokio::test]
    async fn citations_are_rewritten_only_in_files_the_branch_changed() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        put(r, "docs/notes.md", "Read [[runtime-recon]].\n");
        commit_all(r, "work: notes");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(read(r, "docs/notes.md"), "Read [[codescout-recon]].\n");
        assert!(read(r, "CLAUDE.md").contains("[[runtime-recon]]"));
        assert!(read(r, "docs/boxes/quality/bugs/b1.md").contains("[[runtime-recon]]"));
        assert_eq!(
            read(r, ".codescout/box/roles.toml"),
            "[roles]\nrecon = \"runtime/recon\"\n"
        );
        // The moved collection is in scope: its own citations follow it.
        assert!(read(r, "docs/boxes/codescout/recon/e1.md")
            .contains("See [[codescout-recon:R-2]] and docs/boxes/codescout/recon/e2.md."));
    }

    // mutation: an existing destination is refused as box mv refuses it, or its own file is lost.
    #[tokio::test]
    async fn an_existing_destination_takes_the_entries_file_by_file() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        put(
            r,
            "docs/boxes/codescout/recon/e9.md",
            "---\nkind: entry\ntitle: Nine\n---\n\nmine\n",
        );
        commit_all(r, "work: the destination");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout.contains("into the folder there, file by file"),
            "{}",
            out.stdout
        );
        for e in ["e1.md", "e2.md", "e9.md", "readme.md"] {
            assert!(
                r.join("docs/boxes/codescout/recon").join(e).is_file(),
                "{e}"
            );
        }
        assert_eq!(
            read(r, "docs/boxes/codescout/recon/e9.md"),
            "---\nkind: entry\ntitle: Nine\n---\n\nmine\n"
        );
        assert!(!r.join("docs/boxes/runtime/recon").exists());
    }

    // mutation: a file on both sides is overwritten, or the refusal does not name it.
    #[tokio::test]
    async fn a_name_on_both_sides_is_refused_and_named() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        put(r, "docs/boxes/codescout/recon/e1.md", "mine\n");
        commit_all(r, "work: a clash");
        for words in [&[][..], &["--apply"][..]] {
            let out = run(r, words).await;
            assert_eq!(out.code, 2, "{}", out.stdout);
            assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
            assert!(
                out.stdout.contains("docs/boxes/codescout/recon/e1.md"),
                "{}",
                out.stdout
            );
        }
        assert_eq!(read(r, "docs/boxes/codescout/recon/e1.md"), "mine\n");
        assert!(r.join("docs/boxes/runtime/recon/e1.md").is_file());
    }

    // mutation: the dirty check is skipped, or it does not name the path.
    #[tokio::test]
    async fn uncommitted_files_under_a_moved_collection_are_refused() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        let path = "docs/boxes/runtime/recon/e2.md";
        let edited = format!("{}\nmore\n", read(r, path));
        std::fs::write(r.join(path), &edited).unwrap();
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(out.stdout.contains(path), "{}", out.stdout);
        assert_eq!(read(r, path), edited);
        assert!(!r.join("docs/boxes/codescout").exists());
        assert!(!r.join(MOVES_FILE).exists());
    }

    // mutation: a map at the target that does not parse is read as an empty one, so nothing is
    // due, or the refusal does not name the file.
    #[tokio::test]
    async fn an_unreadable_map_on_the_target_is_refused_and_named() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        f.t.g(&["checkout", "-q", "dev"]);
        put(r, MOVES_FILE, "[[move]\n");
        commit_all(r, "a broken map");
        f.t.g(&["checkout", "-q", "work"]);
        for words in [&[][..], &["--apply"][..]] {
            let out = run(r, words).await;
            assert_eq!(out.code, 2, "{}", out.stdout);
            assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
            assert!(out.stdout.contains(MOVES_FILE), "{}", out.stdout);
            assert!(out.stdout.contains("does not parse"), "{}", out.stdout);
            assert!(out.stdout.contains("dev"), "{}", out.stdout);
            assert_eq!(out.stdout.trim_end().lines().count(), 1, "{}", out.stdout);
        }
        assert!(r.join("docs/boxes/runtime/recon").is_dir());
    }

    // mutation: a by-hand item refuses the run, or the scope does not bound what is listed.
    #[tokio::test]
    async fn by_hand_items_are_reported_and_do_not_refuse() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        let e1 = format!("{}\nmine\n", read(r, "docs/boxes/runtime/recon/e1.md"));
        put(r, "docs/boxes/runtime/recon/e1.md", &e1);
        commit_all(r, "work: an edit of e1");
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let v = parse(&out);
        assert_eq!(
            v["by_hand"],
            serde_json::json!([["docs/boxes/runtime/recon/e1.md", 4]]),
            "the frontmatter line is listed; src/x.rs, which the branch did not touch, is not: {v}"
        );
        assert_eq!(v["applied"], true, "{v}");
        assert!(r.join("docs/boxes/codescout/recon/e1.md").is_file());
    }

    // mutation: with no target and no --to the run goes on, or an unknown target is read as none.
    #[tokio::test]
    async fn with_no_ref_to_follow_it_is_refused_and_says_why() {
        let f = target::tests::fixture(false, true, None);
        let out = run(f.t.repo.path(), &[]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(
            out.stdout.starts_with("NOT DONE — no target branch"),
            "{}",
            out.stdout
        );
        let f = behind(false).await;
        let r = f.t.repo.path();
        put(r, ".codescout/box/roles.toml", "[branch\n");
        commit_all(r, "a broken roles file");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(
            out.stdout
                .starts_with("NOT DONE — the target branch is unknown: .codescout/box/roles.toml"),
            "{}",
            out.stdout
        );
        assert!(r.join("docs/boxes/runtime/recon").is_dir());
    }

    // mutation: the dry run prints counts only, drops the cap of box mv's list, or JSON loses the
    // path and the count of each rewrite.
    #[tokio::test]
    async fn a_dry_run_lists_each_rewrite_as_box_mv_does() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        put(r, "docs/notes.md", "Read [[runtime-recon]].\n");
        let e1 = format!("{}\nmine\n", read(r, "docs/boxes/runtime/recon/e1.md"));
        put(r, "docs/boxes/runtime/recon/e1.md", &e1);
        for n in 0..11 {
            put(
                r,
                &format!("docs/more/n{n:02}.md"),
                "See [[runtime-recon]].\n",
            );
        }
        commit_all(r, "work: citations");
        let out = run(r, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let s = &out.stdout;
        assert!(
            s.contains("due runtime/recon -> codescout/recon (")
                && s.contains("): 13 file(s) rewritten"),
            "{s}"
        );
        assert!(
            s.contains("rewrite docs/more/n00.md: 1 citation(s)\n"),
            "{s}"
        );
        assert_eq!(s.matches("\nrewrite docs/").count(), 10, "{s}");
        assert!(
            s.contains("rewrite and 3 more file(s); --json lists them all\n"),
            "{s}"
        );
        let v = parse(&run(r, &["--json"]).await);
        assert_eq!(v["rewrites"], 13, "{v}");
        let rewritten = v["rewritten"].as_array().unwrap();
        assert_eq!(rewritten.len(), 13, "{v}");
        assert!(
            rewritten.contains(&serde_json::json!(["docs/notes.md", 1])),
            "{v}"
        );
        assert!(
            rewritten.contains(&serde_json::json!(["docs/boxes/runtime/recon/e1.md", 2])),
            "{v}"
        );
    }

    // mutation: the guard before any write leaves out a changed file that names only the address
    // between two links of a chain, so the run stops after the first move with files written.
    #[tokio::test]
    async fn a_dirty_file_naming_the_middle_of_a_chain_is_refused_before_any_write() {
        let f = behind(true).await;
        let r = f.t.repo.path();
        put(r, "docs/mid.md", "Next: [[codescout-recon]].\n");
        commit_all(r, "work: a citation of the middle address");
        put(r, "docs/mid.md", "Next: [[codescout-recon]], edited.\n");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 2, "{}", out.stdout);
        assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
        assert!(out.stdout.contains("docs/mid.md"), "{}", out.stdout);
        assert!(r.join("docs/boxes/runtime/recon/e1.md").is_file());
        assert!(!r.join("docs/boxes/codescout").exists());
        assert!(!r.join(MOVES_FILE).exists());
        assert_eq!(
            read(r, "docs/mid.md"),
            "Next: [[codescout-recon]], edited.\n"
        );
    }

    // mutation: a run that stopped after writing prints no commit line, or one when it wrote
    // nothing; or a place to settle after the re-run is listed as one to settle now.
    #[test]
    fn a_stopped_run_prints_the_commit_line_of_what_it_wrote() {
        let line = "git ls-files -z -dmo --exclude-standard -- a | xargs -0 git add -- && git commit -m x -- a";
        let out = stopped(
            false,
            "dev",
            "c0",
            (1, 2),
            "a -> b: boom",
            Some(Ok(line.to_string())),
            &[],
        );
        assert_eq!(out.code, 1);
        assert!(
            out.stdout
                .starts_with("failed: a -> b: boom (dev read at c0)\n1 of 2"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout.contains(&format!("\ncommit: {line}\n")),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout.ends_with(
                "\nthen run codescout box relayout again: it applies the moves left and writes docs/boxes/moves.toml\n"
            ),
            "{}",
            out.stdout
        );
        let left = |place: &str, after_the_rerun| Left {
            place: place.to_string(),
            command: format!("rm -- {place}"),
            after_the_rerun,
        };
        let left = [left("a/x.md", false), left("a/y.md", true)];
        let out = stopped(
            false,
            "dev",
            "c0",
            (1, 2),
            "boom",
            Some(Ok(line.to_string())),
            &left,
        );
        assert!(
            out.stdout.contains("\nnot settled a/x.md: rm -- a/x.md\n")
                && out.stdout.contains(
                    "\nnot settled a/y.md, after the re-run, before its commit: rm -- a/y.md\n"
                ),
            "{}",
            out.stdout
        );
        let out = stopped(
            true,
            "dev",
            "c0",
            (1, 2),
            "boom",
            Some(Ok(line.to_string())),
            &left,
        );
        let v = parse(&out);
        assert_eq!(v["commit"], line);
        assert_eq!(v["at"], "c0");
        assert_eq!(
            v["not_settled"],
            serde_json::json!([["a/x.md", "rm -- a/x.md"]])
        );
        assert_eq!(
            v["after_the_rerun"],
            serde_json::json!([["a/y.md", "rm -- a/y.md"]])
        );
        let out = stopped(false, "dev", "c0", (0, 2), "boom", None, &[]);
        assert!(!out.stdout.contains("commit:"), "{}", out.stdout);
        assert!(out.stdout.contains("nothing was written"), "{}", out.stdout);
    }

    // mutation: the new bytes go into the file itself, so a write that fails half way leaves a
    // half-written file; or the scratch file stays beside it; or the file loses its mode.
    #[test]
    fn a_write_that_fails_half_way_leaves_the_old_file_whole() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("e1.md");
        std::fs::write(&path, "old text\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
        let names = || {
            let mut names: Vec<String> = std::fs::read_dir(dir.path())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        let half = |file: &mut std::fs::File, bytes: &[u8]| {
            file.write_all(&bytes[..bytes.len() / 2])?;
            Err(std::io::Error::other("the disk is full"))
        };
        let failed = write_whole_with(&path, b"the new text, longer\n", half).unwrap_err();
        assert_eq!(failed.to_string(), "the disk is full");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old text\n");
        assert_eq!(names(), ["e1.md"]);
        write_whole(&path, b"new\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new\n");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
        assert_eq!(names(), ["e1.md"]);
    }

    // mutation: a run that stops at a write or a removal after the last move says that a re-run
    // takes up the rest, which settles nothing (no move is due), or names no place left, or gives
    // no command that settles it, or the commands do not bring the branch to the target's files.
    #[tokio::test]
    async fn a_stop_after_the_moves_names_each_place_left_and_its_command() {
        let entry = |n: &str| format!("---\nkind: entry\ntitle: {n}\n---\n\nbody\n");
        let (x1, x2) = (entry("X1"), entry("X2"));
        let base = [
            ("docs/boxes/runtime/recon/sub/x1.md", x1.as_str()),
            ("docs/boxes/runtime/recon/sub/x2.md", x2.as_str()),
        ];
        let f = behind_moves(&base, &[("runtime/recon", "codescout")]).await;
        let r = f.t.repo.path();
        let (p1, p2) = (
            "docs/boxes/codescout/recon/sub/x1.md",
            "docs/boxes/codescout/recon/sub/x2.md",
        );
        let theirs = format!("{x1}Edited on dev.\n");
        on_dev(&f, &[(p1, Some(&theirs)), (p2, None)]);
        let at = f.t.g(&["rev-parse", "dev"]);
        put(r, "docs/work.md", "# Work\n");
        commit_all(r, "work: another file");
        // A folder that takes no new file and gives none up, moved whole by the move.
        if !locked(&r.join("docs/boxes/runtime/recon/sub")) {
            return;
        }
        let out = run(r, &["--apply"]).await;
        set_mode(&r.join("docs/boxes/codescout/recon/sub"), 0o755);
        let s = &out.stdout;
        assert_eq!(out.code, 1, "{s}");
        assert!(
            s.starts_with(&format!("failed: cannot write {p1}: ")),
            "{s}"
        );
        assert!(s.contains(&format!(" (dev read at {at})\n1 of 1")), "{s}");
        let quote = |p: &Path| shell_quote(&p.to_string_lossy()).unwrap();
        let show = format!(
            "not settled {p1}: git -C {} show {at}:./{p1} > {}\n",
            quote(r),
            quote(&r.join(p1))
        );
        let rm = format!("not settled {p2}: rm -- {}\n", quote(&r.join(p2)));
        assert!(s.contains("1 of 1 move(s) applied; what was written stays; a re-run settles none of the places below\n"), "{s}");
        assert!(s.contains(&show) && s.contains(&rm), "{s}");
        assert!(!s.contains("takes up where this run stopped"), "{s}");
        assert!(
            s.ends_with(
                "then run codescout box relayout again: no move is due then, and it writes docs/boxes/moves.toml\n"
            ),
            "{s}"
        );
        let mut names: Vec<String> = std::fs::read_dir(r.join("docs/boxes/codescout/recon/sub"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert!(
            names.iter().all(|n| n == "x1.md" || n == "x2.md"),
            "{names:?}"
        );
        // The printed commands, the commit line and a second run bring the target's files.
        settle_by_the_printed_lines(&out, false);
        commit_by_the_printed_line(&f, &out);
        let again = run(r, &["--apply"]).await;
        assert_eq!(again.code, 0, "{}", again.stdout);
        commit_by_the_printed_line(&f, &again);
        let (clean, said) = merge_dev(&f);
        assert!(clean, "{said}");
        assert_eq!(read(r, p1), theirs);
        assert!(!r.join(p2).exists());
    }

    fn set_mode(dir: &Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    /// Make `dir` take no new file and give none up; false, with a line on stderr, where
    /// permissions do not bind this user (root), and the folder is as it was.
    fn locked(dir: &Path) -> bool {
        set_mode(dir, 0o555);
        if std::fs::write(dir.join("probe"), "").is_ok() {
            let _ = std::fs::remove_file(dir.join("probe"));
            set_mode(dir, 0o755);
            eprintln!("skipped: permissions do not bind this user, so no write fails");
            return false;
        }
        true
    }

    /// Run each `not settled` command `out` printed: with `after_the_rerun`, the ones to run after
    /// a second run, else the others. How many ran.
    fn settle_by_the_printed_lines(out: &Outcome, after_the_rerun: bool) -> usize {
        let mut ran = 0;
        for line in out.stdout.lines() {
            let Some((place, command)) = line
                .strip_prefix("not settled ")
                .and_then(|l| l.split_once(": "))
            else {
                continue;
            };
            if place.ends_with(", after the re-run, before its commit") != after_the_rerun {
                continue;
            }
            let done = std::process::Command::new("sh")
                .args(["-c", command])
                .output()
                .unwrap();
            assert!(done.status.success(), "{command}");
            ran += 1;
        }
        ran
    }

    // mutation: a stop during the moves names no place that the moves already applied leave
    // unsettled (a second run settles none of them), or names a place a second run settles, or
    // the commands do not bring the branch to the target's files.
    #[tokio::test]
    async fn a_stop_during_the_moves_names_the_places_the_applied_moves_leave() {
        let f = behind_moves(&[], &TWO).await;
        let r = f.t.repo.path();
        let (e1, e2) = (
            "docs/boxes/codescout/recon/e1.md",
            "docs/boxes/codescout/recon/e2.md",
        );
        let b1 = "docs/boxes/codescout/bugs/b1.md";
        let theirs = |p: &str| format!("{}Edited on dev.\n", shown(&f, "dev", p));
        let (t2, t1) = (theirs(e2), theirs(b1));
        on_dev(&f, &[(e2, Some(&t2)), (e1, None), (b1, Some(&t1))]);
        let at = f.t.g(&["rev-parse", "dev"]);
        put(r, "docs/work.md", "# Work\n");
        commit_all(r, "work: another file");
        // The second move cannot take its folder to another box.
        let bugs = r.join("docs/boxes/quality/bugs");
        if !locked(&bugs) {
            return;
        }
        let out = run(r, &["--apply"]).await;
        set_mode(&bugs, 0o755);
        let s = &out.stdout;
        assert_eq!(out.code, 1, "{s}");
        assert!(
            s.starts_with("failed: quality/bugs -> codescout/bugs: "),
            "{s}"
        );
        assert!(s.contains(&format!(" (dev read at {at})\n")), "{s}");
        assert!(
            s.contains("\n1 of 2 move(s) applied; what was written stays; a re-run settles none of the places below\n"),
            "{s}"
        );
        let quote = |p: &Path| shell_quote(&p.to_string_lossy()).unwrap();
        let show = format!(
            "not settled {e2}: git -C {} show {at}:./{e2} > {}\n",
            quote(r),
            quote(&r.join(e2))
        );
        let rm = format!("not settled {e1}: rm -- {}\n", quote(&r.join(e1)));
        assert!(s.contains(&show) && s.contains(&rm), "{s}");
        assert!(
            !s.contains(b1),
            "the second run settles the second move: {s}"
        );
        assert!(
            s.ends_with("then run codescout box relayout again: it applies the moves left and writes docs/boxes/moves.toml\n"),
            "{s}"
        );
        assert_eq!(settle_by_the_printed_lines(&out, false), 2);
        commit_by_the_printed_line(&f, &out);
        let again = run(r, &["--apply"]).await;
        assert_eq!(again.code, 0, "{}", again.stdout);
        commit_by_the_printed_line(&f, &again);
        let (clean, said) = merge_dev(&f);
        assert!(clean, "{said}");
        assert_eq!(read(r, e2), t2);
        assert_eq!(read(r, b1), t1);
        assert!(!r.join(e1).exists());
    }

    // mutation: a stop inside a chain names no place of a file the applied link carried and a later
    // link carries on (a second run keeps the branch's text there), or names it as one to settle now,
    // where the file is not yet.
    #[tokio::test]
    async fn a_stop_inside_a_chain_names_the_places_to_settle_after_the_rerun() {
        let f = behind(true).await;
        let r = f.t.repo.path();
        let end = "docs/boxes/codescout/ops/recon/e2.md";
        let t2 = format!("{}Edited on dev.\n", shown(&f, "dev", end));
        on_dev(&f, &[(end, Some(&t2))]);
        let at = f.t.g(&["rev-parse", "dev"]);
        // The branch has the box and the first destination already: the first link moves the files
        // in one by one, and the box folder, locked, takes no `ops` folder for the second link.
        let readme = "docs/boxes/codescout/readme.md";
        let box_readme = shown(&f, "dev", readme);
        put(r, readme, &box_readme);
        let recon = read(r, "docs/boxes/runtime/recon/readme.md");
        put(r, "docs/boxes/codescout/recon/readme.md", &recon);
        put(
            r,
            "docs/boxes/codescout/recon/x.md",
            "---\nkind: entry\ntitle: X\n---\n\nx\n",
        );
        commit_all(r, "work: the box and a collection");
        let boxed = r.join("docs/boxes/codescout");
        if !locked(&boxed) {
            return;
        }
        let out = run(r, &["--apply"]).await;
        set_mode(&boxed, 0o755);
        let s = &out.stdout;
        assert_eq!(out.code, 1, "{s}");
        assert!(
            s.contains(&format!(" (dev read at {at})\n1 of 2 move(s) applied; ")),
            "{s}"
        );
        let quote = |p: &Path| shell_quote(&p.to_string_lossy()).unwrap();
        let later = format!(
            "not settled {end}, after the re-run, before its commit: git -C {} show {at}:./{end} > {}\n",
            quote(r),
            quote(&r.join(end))
        );
        assert!(s.contains(&later), "{s}");
        assert!(!s.contains(&format!("not settled {end}: ")), "{s}");
        commit_by_the_printed_line(&f, &out);
        let again = run(r, &["--apply"]).await;
        assert_eq!(again.code, 0, "{}", again.stdout);
        // The re-run's commit line takes the settled place too.
        assert!(settle_by_the_printed_lines(&out, true) >= 1);
        assert_eq!(read(r, end), t2);
        commit_by_the_printed_line(&f, &again);
        assert_eq!(f.t.g(&["status", "--porcelain"]), "");
        let (clean, said) = merge_dev(&f);
        assert!(clean, "{said}");
        assert_eq!(read(r, end), t2);
    }

    // mutation: a move that stops part way, file by file into a folder the branch has, names no
    // place of a file it moved before it stopped (a second run moves the rest and keeps the
    // branch's text there), or names a place of a file it did not move; or the move takes the
    // collection's readme before a file that sorts after it, so the re-run refuses the rest.
    #[tokio::test]
    async fn a_move_that_stops_part_way_names_the_places_of_the_files_it_moved() {
        let z = "---\nkind: entry\ntitle: Z\n---\n\nz\n";
        let f = behind_moves(
            &[("docs/boxes/runtime/recon/z/x.md", z)],
            &[("runtime/recon", "codescout")],
        )
        .await;
        let r = f.t.repo.path();
        let (e2, x) = (
            "docs/boxes/codescout/recon/e2.md",
            "docs/boxes/codescout/recon/z/x.md",
        );
        let theirs = |p: &str| format!("{}Edited on dev.\n", shown(&f, "dev", p));
        let (t2, tx) = (theirs(e2), theirs(x));
        on_dev(&f, &[(e2, Some(&t2)), (x, Some(&tx))]);
        let at = f.t.g(&["rev-parse", "dev"]);
        // The branch has the box and the destination already, so the move goes file by file; the
        // folder `z` there, locked, takes no file: the files before it move; the one for it stays,
        // and so does the collection's readme, which moves last, so a re-run finds the collection.
        let readme = "docs/boxes/codescout/readme.md";
        let box_readme = shown(&f, "dev", readme);
        put(r, readme, &box_readme);
        let recon = read(r, "docs/boxes/runtime/recon/readme.md");
        put(r, "docs/boxes/codescout/recon/readme.md", &recon);
        put(
            r,
            "docs/boxes/codescout/recon/z/y.md",
            "---\nkind: entry\ntitle: Y\n---\n\ny\n",
        );
        commit_all(r, "work: the box and a collection");
        let z_dir = r.join("docs/boxes/codescout/recon/z");
        if !locked(&z_dir) {
            return;
        }
        let out = run(r, &["--apply"]).await;
        set_mode(&z_dir, 0o755);
        let s = &out.stdout;
        assert_eq!(out.code, 1, "{s}");
        assert!(
            s.starts_with("failed: runtime/recon -> codescout/recon: "),
            "{s}"
        );
        assert!(
            s.contains(&format!(" (dev read at {at})\n0 of 1 move(s) applied; what was written stays; a re-run settles none of the places below\n")),
            "{s}"
        );
        let quote = |p: &Path| shell_quote(&p.to_string_lossy()).unwrap();
        let show = format!(
            "\nnot settled {e2}: git -C {} show {at}:./{e2} > {}\n",
            quote(r),
            quote(&r.join(e2))
        );
        assert!(s.contains(&show), "{s}");
        // e1, moved too, differs on dev by the citations dev's move rewrote; x did not move.
        let e1 = "docs/boxes/codescout/recon/e1.md";
        assert!(s.contains(&format!("\nnot settled {e1}: ")), "{s}");
        assert!(!s.contains(&format!("not settled {x}")), "{s}");
        assert_eq!(settle_by_the_printed_lines(&out, false), 2);
        commit_by_the_printed_line(&f, &out);
        let again = run(r, &["--apply"]).await;
        assert_eq!(again.code, 0, "{}", again.stdout);
        commit_by_the_printed_line(&f, &again);
        let (clean, said) = merge_dev(&f);
        assert!(clean, "{said}");
        assert_eq!(read(r, e2), t2);
        assert_eq!(read(r, x), tx);
    }

    // mutation: a stop at a removal after the moves names a file it already wrote, or does not name
    // the removal it could not make.
    #[tokio::test]
    async fn a_stop_at_a_removal_names_only_the_places_left() {
        let x2 = "---\nkind: entry\ntitle: X2\n---\n\nbody\n";
        let f = behind_moves(
            &[("docs/boxes/runtime/recon/sub/x2.md", x2)],
            &[("runtime/recon", "codescout")],
        )
        .await;
        let r = f.t.repo.path();
        let e2 = "docs/boxes/codescout/recon/e2.md";
        let gone = "docs/boxes/codescout/recon/sub/x2.md";
        let t2 = format!("{}Edited on dev.\n", shown(&f, "dev", e2));
        on_dev(&f, &[(e2, Some(&t2)), (gone, None)]);
        // The removal on dev leaves its folders empty here: the move takes the folder whole.
        for dir in ["codescout/recon/sub", "codescout/recon", "codescout"] {
            let _ = std::fs::remove_dir(r.join("docs/boxes").join(dir));
        }
        let at = f.t.g(&["rev-parse", "dev"]);
        put(r, "docs/work.md", "# Work\n");
        commit_all(r, "work: another file");
        if !locked(&r.join("docs/boxes/runtime/recon/sub")) {
            return;
        }
        let out = run(r, &["--apply"]).await;
        set_mode(&r.join("docs/boxes/codescout/recon/sub"), 0o755);
        let s = &out.stdout;
        assert_eq!(out.code, 1, "{s}");
        assert!(
            s.starts_with(&format!("failed: cannot remove {gone}: ")),
            "{s}"
        );
        assert!(s.contains(&format!(" (dev read at {at})\n1 of 1")), "{s}");
        let rm = format!(
            "\nnot settled {gone}: rm -- {}\n",
            shell_quote(&r.join(gone).to_string_lossy()).unwrap()
        );
        assert!(s.contains(&rm), "{s}");
        assert_eq!(s.matches("not settled ").count(), 1, "{s}");
        assert_eq!(read(r, e2), t2, "the write before the removal is done");
    }

    // mutation: a box the move makes gets the generated stub while the target edited its readme,
    // so the merge into the target conflicts on it (add/add).
    #[tokio::test]
    async fn a_box_the_move_makes_takes_the_targets_readme() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        f.t.g(&["checkout", "-q", "dev"]);
        let edited =
            "---\nkind: box\ntitle: Codescout\n---\n\n# Codescout\n\nWhat this box is for.\n";
        put(r, "docs/boxes/codescout/readme.md", edited);
        commit_all(r, "dev: the box readme");
        f.t.g(&["checkout", "-q", "work"]);
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(read(r, "docs/boxes/codescout/readme.md"), edited);
        commit_by_the_printed_line(&f, &out);
        let merged =
            f.t.git()
                .run(&["merge", "--no-edit", "-q", "dev"], None)
                .unwrap();
        assert!(
            merged.status.success(),
            "{}{}",
            String::from_utf8_lossy(&merged.stdout),
            String::from_utf8_lossy(&merged.stderr)
        );
        assert_eq!(f.t.g(&["status", "--porcelain"]), "");
        assert_eq!(read(r, "docs/boxes/codescout/readme.md"), edited);
        // The merge took the branch's readme as it is: no conflict, no change.
        assert_eq!(
            f.t.g(&["diff", "dev", "--", "docs/boxes/codescout/readme.md"]),
            ""
        );
    }

    // mutation: the due test reads folders only, so a collection the target made later at an old
    // address is moved into the collection that left it.
    #[tokio::test]
    async fn a_record_this_branchs_own_map_holds_is_skipped() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        f.t.g(&["checkout", "-q", "dev"]);
        // A new collection at the old address, with the readme the moved one has.
        put(
            r,
            "docs/boxes/runtime/recon/readme.md",
            "---\nkind: collection\ntitle: Recon\n---\n",
        );
        put(
            r,
            "docs/boxes/runtime/recon/n1.md",
            "---\nkind: entry\ntitle: New\n---\n\nSee [[runtime-recon]].\n",
        );
        put(r, "docs/later.md", "The new one: [[runtime-recon]].\n");
        commit_all(r, "dev: a new collection at the old address");
        f.t.g(&["checkout", "-q", "-b", "after", "dev"]);
        put(
            r,
            "docs/later.md",
            "The new one: [[runtime-recon]], mine.\n",
        );
        commit_all(r, "after: an edit");
        let v = parse(&run(r, &["--to", "dev", "--json"]).await);
        assert_eq!(v["due"], serde_json::json!([]), "{v}");
        assert_eq!(v["skipped"], 1, "{v}");
        let out = run(r, &["--to", "dev", "--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(out.stdout.contains("no move is due"), "{}", out.stdout);
        assert!(r.join("docs/boxes/runtime/recon/n1.md").is_file());
        assert!(!r.join("docs/boxes/codescout/recon/n1.md").exists());
        assert_eq!(
            read(r, "docs/later.md"),
            "The new one: [[runtime-recon]], mine.\n"
        );
        assert_eq!(f.t.g(&["status", "--porcelain"]), "");
    }

    // mutation: a branch with no map of its own is refused, or skips every record.
    #[tokio::test]
    async fn a_branch_with_no_map_falls_back_to_the_folder_test() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        assert!(!r.join(MOVES_FILE).exists(), "the branch has no map");
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let v = parse(&out);
        assert_eq!(v["due"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["skipped"], 0, "{v}");
        assert!(r.join("docs/boxes/codescout/recon/e1.md").is_file());
        assert!(!r.join("docs/boxes/runtime/recon").exists());
    }

    /// The readme `codescout box new <template> <key> --title Recon` writes, made by the code the
    /// verb runs (`door_input`, then `collection_readme`).
    fn box_new_readme(template: &str, key: &str) -> String {
        let t = super::super::templates::builtin()
            .into_iter()
            .find(|t| t.name == template)
            .unwrap_or_else(|| panic!("the built-in template {template}"));
        let args = super::super::new::NewArgs {
            key: Some(key.to_string()),
            title: "Recon".to_string(),
            owner: None,
            exit_when: None,
        };
        let (_, v) = super::super::new::door_input(&t, &args).unwrap();
        let extra: BTreeMap<String, serde_json::Value> =
            serde_json::from_value(v["extra"].clone()).unwrap();
        crate::librarian::lifecycle::collection::collection_readme(
            "Recon",
            &extra,
            v["body"].as_str().unwrap(),
        )
        .unwrap()
    }

    // mutation: a readme.md on both sides is refused when the bytes are the same, or one of other
    // bytes is overwritten or kept silently.
    #[tokio::test]
    async fn a_readme_on_both_sides_is_one_when_the_bytes_are_the_same() {
        let source = box_new_readme("worklog", "runtime/recon");
        let same = box_new_readme("worklog", "codescout/recon");
        let other = box_new_readme("issues", "codescout/recon");
        assert_eq!(source, same, "one template, one readme");
        assert_ne!(source, other, "two templates, two readmes");
        for (readme, ok) in [(&same, true), (&other, false)] {
            let f = behind(false).await;
            let r = f.t.repo.path();
            put(r, "docs/boxes/runtime/recon/readme.md", &source);
            put(r, "docs/boxes/codescout/recon/readme.md", readme);
            put(
                r,
                "docs/boxes/codescout/recon/e9.md",
                "---\nkind: entry\ntitle: Nine\n---\n\nmine\n",
            );
            commit_all(r, "work: both readmes made by box new");
            let out = run(r, &["--apply"]).await;
            assert_eq!(&read(r, "docs/boxes/codescout/recon/readme.md"), readme);
            if ok {
                assert_eq!(out.code, 0, "{}", out.stdout);
                for e in ["e1.md", "e2.md", "e9.md"] {
                    assert!(
                        r.join("docs/boxes/codescout/recon").join(e).is_file(),
                        "{e}"
                    );
                }
                assert!(!r.join("docs/boxes/runtime/recon").exists());
            } else {
                assert_eq!(out.code, 2, "{}", out.stdout);
                assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
                assert!(
                    out.stdout.contains("docs/boxes/codescout/recon/readme.md"),
                    "{}",
                    out.stdout
                );
                assert!(r.join("docs/boxes/runtime/recon/e1.md").is_file());
            }
        }
    }

    // mutation: only a readme.md may stay one, so an identical entry is refused; or the copy at the
    // destination is left out of the rewrite, so the two differ once the source is rewritten and
    // the run stops half done.
    #[tokio::test]
    async fn an_identical_entry_on_both_sides_stays_one() {
        for committed in [true, false] {
            let f = behind(false).await;
            let r = f.t.repo.path();
            // e1 cites its own collection, so the move rewrites it.
            let e1 = read(r, "docs/boxes/runtime/recon/e1.md");
            put(r, "docs/boxes/codescout/recon/e1.md", &e1);
            if committed {
                commit_all(r, "work: the same entry at the destination");
            }
            let out = run(r, &["--apply"]).await;
            assert_eq!(out.code, 0, "committed={committed}: {}", out.stdout);
            let kept = read(r, "docs/boxes/codescout/recon/e1.md");
            assert!(kept.contains("See [[codescout-recon:R-2]]"), "{kept}");
            assert!(r.join("docs/boxes/codescout/recon/e2.md").is_file());
            assert!(!r.join("docs/boxes/runtime/recon").exists());
        }
    }

    // mutation: a later move looks for a file at the place an earlier move of the run took it from,
    // so its citation stays old; or the apply reports other rewrites than the dry run.
    #[tokio::test]
    async fn a_file_an_earlier_move_took_along_is_rewritten_by_a_later_move() {
        let f = behind_moves(
            &[],
            &[
                ("runtime/recon", "codescout"),
                ("quality/bugs", "codescout"),
            ],
        )
        .await;
        let r = f.t.repo.path();
        put(
            r,
            "docs/boxes/runtime/recon/e3.md",
            "---\nkind: entry\ntitle: Three\nrelated: '[[quality-bugs]]'\n---\n\nSee [[runtime-recon]] and [[quality-bugs]].\n",
        );
        commit_all(r, "work: an entry that cites the other collection");
        let dry = parse(&run(r, &["--json"]).await);
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let wrote = parse(&out);
        assert_eq!(
            read(r, "docs/boxes/codescout/recon/e3.md"),
            "---\nkind: entry\ntitle: Three\nrelated: '[[quality-bugs]]'\n---\n\nSee [[codescout-recon]] and [[codescout-bugs]].\n"
        );
        assert!(
            dry["rewritten"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!(["docs/boxes/runtime/recon/e3.md", 2])),
            "{dry}"
        );
        for field in ["rewrites", "rewritten", "by_hand"] {
            assert_eq!(dry[field], wrote[field], "{field}");
        }
    }

    // mutation: an entry the branch never touched keeps its old citations, or gets one of `<ref>`'s
    // two rewrites of a line, so the merge conflicts on it.
    #[tokio::test]
    async fn an_untouched_entry_gets_every_rewrite_the_target_made() {
        let cites =
            "---\nkind: entry\ntitle: Nine\n---\n\nSee [[runtime-recon]] and [[quality-bugs]].\n";
        let f = behind_moves(
            &[
                ("docs/boxes/runtime/recon/e9.md", cites),
                ("docs/boxes/quality/bugs/b9.md", cites),
            ],
            &[
                ("runtime/recon", "codescout"),
                ("quality/bugs", "codescout"),
            ],
        )
        .await;
        let r = f.t.repo.path();
        put(r, "docs/work.md", "# Work\n");
        commit_all(r, "work: another file");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        commit_by_the_printed_line(&f, &out);
        f.t.g(&["merge", "-q", "--no-edit", "dev"]);
        for entry in ["recon/e9.md", "bugs/b9.md"] {
            assert!(read(r, &format!("docs/boxes/codescout/{entry}"))
                .contains("See [[codescout-recon]] and [[codescout-bugs]]."));
        }
    }

    /// The two moves of the tests of what `<ref>` did after its moves.
    const TWO: [(&str, &str); 2] = [
        ("runtime/recon", "codescout"),
        ("quality/bugs", "codescout"),
    ];

    /// An entry of 40 lines that ends with `body`.
    fn long_entry(body: &str) -> String {
        let lines: String = (0..40)
            .map(|n| format!("Line {n} tells the fact {}.\n", n * 7919))
            .collect();
        format!("---\nkind: entry\ntitle: Nine\n---\n\n{lines}\n{body}")
    }

    /// Commit on `dev` the text of each path (`None`: the file goes), and go back to the branch.
    fn on_dev(f: &target::tests::Fixture, files: &[(&str, Option<&str>)]) {
        f.t.g(&["checkout", "-q", "dev"]);
        for (path, text) in files {
            match text {
                Some(text) => put(f.t.repo.path(), path, text),
                None => std::fs::remove_file(f.t.repo.path().join(path)).unwrap(),
            }
        }
        commit_all(f.t.repo.path(), "dev: edits after the moves");
        f.t.g(&["checkout", "-q", "work"]);
    }

    /// Merge `dev`: whether git finds it clean, and what it says.
    fn merge_dev(f: &target::tests::Fixture) -> (bool, String) {
        let merged = f.t.git().run(&["merge", "--no-edit", "dev"], None).unwrap();
        let said = [merged.stdout, merged.stderr].concat();
        (
            merged.status.success(),
            String::from_utf8_lossy(&said).into_owned(),
        )
    }

    // mutation: an entry the branch never touched gets the branch's own rewrite, so an edit `<ref>`
    // made after its move on the citing line, or directly below it, conflicts; or the file is
    // reported as a rewrite.
    #[tokio::test]
    async fn an_untouched_entry_takes_the_targets_version() {
        type Edit = fn(&str) -> String;
        let edited: Edit = |t| t.replace("is open", "is fixed");
        let appended: Edit = |t| format!("{t}- log: fixed\n");
        for (case, body, edit) in [
            ("edited", "See [[runtime-recon:R-1]] is open.\n", edited),
            ("appended", "See [[runtime-recon:R-1]].\n", appended),
            ("own", "See [[quality-bugs:R-1]].\n", appended),
        ] {
            let entry = long_entry(body);
            let f = behind_moves(&[("docs/boxes/quality/bugs/b9.md", &entry)], &TWO).await;
            let r = f.t.repo.path();
            let b9 = "docs/boxes/codescout/bugs/b9.md";
            let moved =
                f.t.git()
                    .run(&["show", &format!("dev:{b9}")], None)
                    .unwrap();
            let theirs = edit(&String::from_utf8(moved.stdout).unwrap());
            on_dev(&f, &[(b9, Some(&theirs))]);
            put(r, "docs/work.md", "# Work\n");
            commit_all(r, "work: another file");
            let dry_text = run(r, &[]).await.stdout;
            let dry = parse(&run(r, &["--json"]).await);
            let out = run(r, &["--apply"]).await;
            assert_eq!(out.code, 0, "{case}: {}", out.stdout);
            assert_eq!(read(r, b9), theirs, "{case}");
            // e1, e2 and the readme of recon; b1, b9 and the readme of bugs.
            assert_eq!(dry["from_ref"], 6, "{case}: {dry}");
            assert_eq!(dry["rewrites"], 0, "{case}: {dry}");
            for field in ["rewritten", "by_hand", "left_out", "conflicts"] {
                assert_eq!(dry[field], serde_json::json!([]), "{case} {field}: {dry}");
            }
            for text in [&dry_text, &out.stdout] {
                assert!(
                    text.contains("\n6 file(s) this branch did not change take dev's version\n"),
                    "{case}: {text}"
                );
                assert!(!text.contains("rewrite docs/"), "{case}: {text}");
            }
            commit_by_the_printed_line(&f, &out);
            assert_eq!(f.t.g(&["status", "--porcelain"]), "", "{case}");
            let (clean, said) = merge_dev(&f);
            assert!(clean, "{case}: {said}");
            assert_eq!(read(r, b9), theirs, "{case}");
        }
    }

    // mutation: an entry the branch edited or added takes `<ref>`'s version too, so the branch's
    // text is lost.
    #[tokio::test]
    async fn a_changed_entry_keeps_the_branchs_text() {
        let entry = long_entry("See [[runtime-recon:R-1]].\n");
        let f = behind_moves(&[("docs/boxes/quality/bugs/b9.md", &entry)], &TWO).await;
        let r = f.t.repo.path();
        let theirs = long_entry("See [[codescout-recon:R-1]], dev's.\n");
        on_dev(
            &f,
            &[
                ("docs/boxes/codescout/bugs/b9.md", Some(&theirs)),
                ("docs/boxes/codescout/bugs/n1.md", Some(&theirs)),
            ],
        );
        let mine = long_entry("See [[runtime-recon:R-1]], mine.\n");
        put(r, "docs/boxes/quality/bugs/b9.md", &mine);
        put(r, "docs/boxes/quality/bugs/n1.md", &mine);
        commit_all(r, "work: an edit and an entry");
        let dry = parse(&run(r, &["--json"]).await);
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        for entry in ["b9", "n1"] {
            assert_eq!(
                read(r, &format!("docs/boxes/codescout/bugs/{entry}.md")),
                long_entry("See [[codescout-recon:R-1]], mine.\n"),
                "{entry}"
            );
        }
        for v in [&dry, &parse(&out)] {
            assert_eq!(
                v["rewritten"],
                serde_json::json!([
                    ["docs/boxes/quality/bugs/b9.md", 1],
                    ["docs/boxes/quality/bugs/n1.md", 1]
                ]),
                "{v}"
            );
            assert_eq!(v["from_ref"], 5, "{v}");
            assert_eq!(v["conflicts"], serde_json::json!([]), "{v}");
        }
    }

    // mutation: a file git does not track counts as one the branch did not change, so its only
    // copy is overwritten or removed; also when it is the copy of a tracked file at the
    // destination; or a move reads the files of its own collection only.
    #[tokio::test]
    async fn an_untracked_file_is_never_overwritten_or_removed() {
        let f = behind_moves(&[], &TWO).await;
        let r = f.t.repo.path();
        let there = "docs/boxes/codescout/recon";
        on_dev(
            &f,
            &[
                (&format!("{there}/u1.md"), Some("dev's\n")),
                (&format!("{there}/e2.md"), Some("dev's\n")),
                (&format!("{there}/e1.md"), None),
            ],
        );
        let mine = "See [[runtime-recon]] and [[quality-bugs]].\n";
        put(r, "docs/boxes/runtime/recon/u1.md", mine);
        put(r, "docs/boxes/runtime/recon/u2.md", mine);
        for copied in ["e1.md", "e2.md"] {
            let text = read(r, &format!("docs/boxes/runtime/recon/{copied}"));
            put(r, &format!("{there}/{copied}"), &text);
        }
        let dry = parse(&run(r, &["--json"]).await);
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        for new in ["u1.md", "u2.md"] {
            assert_eq!(
                read(r, &format!("{there}/{new}")),
                "See [[codescout-recon]] and [[codescout-bugs]].\n",
                "{new}"
            );
        }
        assert!(read(r, &format!("{there}/e1.md")).contains("See [[codescout-recon:R-2]]"));
        assert!(read(r, &format!("{there}/e2.md")).ends_with("\nbody\n"));
        for v in [&dry, &parse(&out)] {
            assert_eq!(v["from_ref"], 3, "b1 and the two readmes: {v}");
            assert_eq!(v["left_out"], serde_json::json!([]), "{v}");
            // The merge base has e1, and `dev` removed it: what stays here is for a human.
            assert_eq!(
                v["conflicts"],
                serde_json::json!(["docs/boxes/runtime/recon/e1.md"]),
                "{v}"
            );
        }
    }

    // mutation: `<ref>`'s version is looked for where one move of a chain puts the file, not where
    // the last one leaves it, or the dry run cannot count the files of a chain.
    #[tokio::test]
    async fn an_untouched_entry_of_a_chain_takes_the_targets_version_at_its_end() {
        let f = behind(true).await;
        let r = f.t.repo.path();
        let end = "docs/boxes/codescout/ops/recon/e1.md";
        let theirs =
            "---\nkind: entry\ntitle: One\n---\n\nSee [[codescout-ops-recon:R-2]], fixed.\n";
        // And a new collection at the middle address, with another e1.
        on_dev(
            &f,
            &[
                (end, Some(theirs)),
                ("docs/boxes/codescout/recon/e1.md", Some("another\n")),
            ],
        );
        put(r, "docs/work.md", "# Work\n");
        commit_all(r, "work: another file");
        let dry = parse(&run(r, &["--json"]).await);
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(read(r, end), theirs);
        assert_eq!(dry["from_ref"], 3, "{dry}");
        assert!(
            out.stdout
                .contains("\n3 file(s) this branch did not change take dev's version\n"),
            "{}",
            out.stdout
        );
        commit_by_the_printed_line(&f, &out);
        let (clean, said) = merge_dev(&f);
        assert!(clean, "{said}");
        assert_eq!(read(r, end), theirs);
    }

    // mutation: an untouched entry `<ref>` removed stays, so the merge stops on a rename/delete; or
    // it goes and the output does not name it, or the list has no cap, or the commit line leaves
    // the removal out.
    #[tokio::test]
    async fn an_untouched_entry_the_target_removed_is_left_out() {
        let names: Vec<String> = (10..22).map(|n| format!("x{n}.md")).collect();
        let old: Vec<String> = names
            .iter()
            .map(|n| format!("docs/boxes/runtime/recon/{n}"))
            .collect();
        let new: Vec<String> = names
            .iter()
            .map(|n| format!("docs/boxes/codescout/recon/{n}"))
            .collect();
        let entry = long_entry("See [[runtime-recon]].\n");
        let base: Vec<(&str, &str)> = old.iter().map(|p| (p.as_str(), entry.as_str())).collect();
        let f = behind_moves(&base, &TWO).await;
        let r = f.t.repo.path();
        let gone: Vec<(&str, Option<&str>)> = new.iter().map(|p| (p.as_str(), None)).collect();
        on_dev(&f, &gone);
        put(r, "docs/work.md", "# Work\n");
        commit_all(r, "work: another file");
        let dry_text = run(r, &[]).await.stdout;
        let dry = parse(&run(r, &["--json"]).await);
        assert!(r.join(&old[0]).is_file(), "a dry run writes nothing");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(dry["left_out"], serde_json::json!(old), "{dry}");
        assert_eq!(dry["conflicts"], serde_json::json!([]), "{dry}");
        assert_eq!(dry["rewrites"], 0, "{dry}");
        for text in [&dry_text, &out.stdout] {
            assert!(
                text.contains(&format!(
                    "\nleft out {}: removed on dev, untouched here\n",
                    old[0]
                )),
                "{text}"
            );
            assert_eq!(text.matches("\nleft out docs/").count(), 10, "{text}");
            assert!(
                text.contains("\nleft out and 2 more; --json lists them all\n"),
                "{text}"
            );
        }
        for path in old.iter().chain(&new) {
            assert!(!r.join(path).exists(), "{path}");
        }
        commit_by_the_printed_line(&f, &out);
        assert_eq!(f.t.g(&["status", "--porcelain"]), "");
        let (clean, said) = merge_dev(&f);
        assert!(clean, "{said}");
        assert!(!r.join(&new[0]).exists());
    }

    // mutation: an entry the branch edited goes with `<ref>`'s removal, or stays and is not named,
    // though the merge stops on it; or one the branch added is named or removed.
    #[tokio::test]
    async fn a_changed_entry_the_target_lacks_is_kept() {
        let entry = long_entry("See [[runtime-recon:R-1]].\n");
        let b9 = "docs/boxes/quality/bugs/b9.md";
        let f = behind_moves(&[(b9, &entry)], &TWO).await;
        let r = f.t.repo.path();
        on_dev(&f, &[("docs/boxes/codescout/bugs/b9.md", None)]);
        let mine = long_entry("See [[runtime-recon:R-1]], mine.\n");
        put(r, b9, &mine);
        put(
            r,
            "docs/boxes/quality/bugs/n1.md",
            "See [[quality-bugs]].\n",
        );
        commit_all(r, "work: an edit and an entry");
        let dry_text = run(r, &[]).await.stdout;
        let dry = parse(&run(r, &["--json"]).await);
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(
            read(r, "docs/boxes/codescout/bugs/b9.md"),
            long_entry("See [[codescout-recon:R-1]], mine.\n")
        );
        assert_eq!(
            read(r, "docs/boxes/codescout/bugs/n1.md"),
            "See [[codescout-bugs]].\n"
        );
        assert_eq!(dry["conflicts"], serde_json::json!([b9]), "{dry}");
        assert_eq!(dry["left_out"], serde_json::json!([]), "{dry}");
        assert_eq!(dry["rewrites"], 2, "{dry}");
        for text in [&dry_text, &out.stdout] {
            assert!(
                text.contains(&format!("\nconflict {b9}: removed on dev, changed here")),
                "{text}"
            );
            assert_eq!(text.matches("\nconflict ").count(), 1, "{text}");
        }
        commit_by_the_printed_line(&f, &out);
        let (clean, said) = merge_dev(&f);
        assert!(
            !clean && said.contains("CONFLICT (rename/delete)"),
            "{said}"
        );
        assert!(!said.contains("n1.md"), "n1 is no conflict: {said}");
    }

    // mutation: the readme of the collection is removed as an entry is, so the folder that moved
    // is no collection.
    #[tokio::test]
    async fn the_collection_readme_stays_when_the_target_lacks_it() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        on_dev(&f, &[("docs/boxes/codescout/recon/readme.md", None)]);
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(r.join("docs/boxes/codescout/recon/readme.md").is_file());
        let v = parse(&out);
        for field in ["left_out", "conflicts"] {
            assert_eq!(v[field], serde_json::json!([]), "{field}: {v}");
        }
        assert_eq!(v["from_ref"], 2, "{v}");
    }

    // mutation: a failed read of `<ref>`'s files is taken as "not there", so the entries of the
    // folder git cannot read are removed; or a version that cannot be read stops the run with
    // files written.
    #[tokio::test]
    async fn files_of_the_target_that_git_cannot_read_stop_the_run() {
        for lost in [
            "dev:docs/boxes/codescout/recon",
            "dev:docs/boxes/codescout/recon/e1.md",
        ] {
            let f = behind(false).await;
            let r = f.t.repo.path();
            let id = f.t.g(&["rev-parse", lost]);
            let id = id.trim();
            std::fs::remove_file(r.join(".git/objects").join(&id[..2]).join(&id[2..])).unwrap();
            let out = run(r, &["--apply"]).await;
            assert_eq!(out.code, 2, "{lost}: {}", out.stdout);
            assert!(out.stdout.starts_with("NOT DONE — "), "{}", out.stdout);
            assert!(out.stdout.contains("dev"), "{}", out.stdout);
            assert_eq!(out.stdout.trim_end().lines().count(), 1, "{}", out.stdout);
            for e in ["e1.md", "e2.md", "readme.md"] {
                assert!(r.join("docs/boxes/runtime/recon").join(e).is_file(), "{e}");
            }
            assert!(!r.join("docs/boxes/codescout").exists(), "{lost}");
        }
    }

    // mutation: "unchanged" is read from the commits alone, so an edit that `git status` is told
    // not to show, which no commit holds, is overwritten or removed.
    #[tokio::test]
    async fn a_file_whose_bytes_head_does_not_hold_is_kept() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        on_dev(
            &f,
            &[
                ("docs/boxes/codescout/recon/e1.md", Some("dev's\n")),
                ("docs/boxes/codescout/recon/e2.md", None),
            ],
        );
        for e in ["e1.md", "e2.md"] {
            let path = format!("docs/boxes/runtime/recon/{e}");
            f.t.g(&["update-index", "--assume-unchanged", &path]);
            put(r, &path, "mine\n");
        }
        assert_eq!(f.t.g(&["status", "--porcelain"]), "");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        for e in ["e1.md", "e2.md"] {
            let path = format!("docs/boxes/codescout/recon/{e}");
            assert_eq!(read(r, &path), "mine\n", "{e}");
        }
    }

    // mutation: a link the branch did not change is written through, so the file it names gets
    // `<ref>`'s bytes of the link.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_untouched_link_is_not_written_through() {
        let f = behind(false).await;
        let r = f.t.repo.path();
        let (here, there) = ("docs/boxes/runtime/recon", "docs/boxes/codescout/recon");
        // The merge base holds the links, so both branches start again from a commit with them.
        for link in ["l1.md", "l2.md"] {
            std::os::unix::fs::symlink("e2.md", r.join(here).join(link)).unwrap();
        }
        commit_all(r, "base: two links");
        f.t.g(&["checkout", "-q", "-B", "dev"]);
        let words = ["runtime/recon", "codescout", "--apply"].map(String::from);
        assert_eq!(mv::mv(r, &words, false, false).await.code, 0);
        for link in ["l1.md", "l2.md"] {
            std::fs::remove_file(r.join(there).join(link)).unwrap();
        }
        std::os::unix::fs::symlink("e1.md", r.join(there).join("l1.md")).unwrap();
        commit_all(r, "dev: the move, one link to another file, one link gone");
        f.t.g(&["checkout", "-q", "work"]);
        let e2 = read(r, &format!("{here}/e2.md"));
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert_eq!(read(r, &format!("{there}/e2.md")), e2);
        let link = std::fs::read_link(r.join(there).join("l1.md")).unwrap();
        assert_eq!(link, Path::new("e2.md"));
        assert!(std::fs::symlink_metadata(r.join(there).join("l2.md")).is_err());
        assert_eq!(
            parse(&out)["left_out"],
            serde_json::json!([format!("{here}/l2.md")])
        );
    }

    // mutation: a path the branch deleted stays in the scope and follows a move onto a live file,
    // so the apply reports a file that was not there.
    #[tokio::test]
    async fn a_file_the_branch_carried_itself_is_reported_once() {
        let e3 = "---\nkind: entry\ntitle: Three\n---\n\nSee [[quality-bugs]] here.\n";
        let f = behind_moves(&[("docs/boxes/runtime/recon/e3.md", e3)], &TWO).await;
        let r = f.t.repo.path();
        let carried = "docs/boxes/codescout/recon/e3.md";
        std::fs::create_dir_all(r.join("docs/boxes/codescout/recon")).unwrap();
        f.t.g(&["mv", "docs/boxes/runtime/recon/e3.md", carried]);
        commit_all(r, "work: carried by hand");
        let dry = parse(&run(r, &["--json"]).await);
        let out = run(r, &["--apply", "--json"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let wrote = parse(&out);
        assert!(read(r, carried).contains("See [[codescout-bugs]] here."));
        assert_eq!(dry["rewritten"], serde_json::json!([[carried, 1]]), "{dry}");
        for field in ["rewrites", "rewritten", "by_hand", "from_ref"] {
            assert_eq!(dry[field], wrote[field], "{field}");
        }
    }

    // mutation: a file that moved is still read at its old place, where a later move put another
    // collection, so a citation of the new one is rewritten as if it named the old one; or the
    // scope holds a folder whose name only starts with the one that moved.
    #[test]
    fn the_scope_follows_a_folder_and_forgets_its_old_place() {
        let mut scope = Scope::new(["a/x/1.md", "a/xy/2.md", "b/1.md", "c.md"].map(String::from));
        scope.follow("a/x", "b");
        scope.follow("b", "a/x/deep");
        let now: Vec<&String> = scope.0.keys().collect();
        assert_eq!(now, ["a/x/deep/1.md", "a/xy/2.md", "c.md"]);
        assert_eq!(scope.before("a/x/deep/1.md"), ["a/x/1.md", "b/1.md"]);
        assert_eq!(scope.before("c.md"), ["c.md"]);
    }

    // mutation: the copies of an identical file are looked for at their places before the run, so
    // a move between two links of a chain rewrites one of them only and the run stops half done.
    #[tokio::test]
    async fn an_identical_file_at_the_end_of_a_chain_stays_one() {
        let f = behind_moves(
            &[],
            &[
                ("runtime/recon", "codescout"),
                ("quality/bugs", "codescout"),
                ("codescout/recon", "codescout/ops/recon"),
            ],
        )
        .await;
        let r = f.t.repo.path();
        let e1 = format!(
            "{}\nAlso [[quality-bugs]].\n",
            read(r, "docs/boxes/runtime/recon/e1.md")
        );
        put(r, "docs/boxes/runtime/recon/e1.md", &e1);
        put(r, "docs/boxes/codescout/ops/recon/e1.md", &e1);
        commit_all(r, "work: the same entry at the last destination");
        let out = run(r, &["--apply"]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        let kept = read(r, "docs/boxes/codescout/ops/recon/e1.md");
        assert!(kept.contains("See [[codescout-ops-recon:R-2]]"), "{kept}");
        assert!(kept.contains("Also [[codescout-bugs]]."), "{kept}");
        assert!(!r.join("docs/boxes/codescout/recon").exists());
        assert!(!r.join("docs/boxes/runtime/recon").exists());
    }

    // mutation: a link to the other copy reads as a file of the same bytes, so the only real copy
    // is deleted and the link dangles.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_on_one_side_is_refused_and_the_real_file_stays() {
        let (source, dest) = ("docs/boxes/runtime/recon", "docs/boxes/codescout/recon");
        for (real, link, to) in [
            (source, dest, "../../runtime/recon/e1.md"),
            (dest, source, "../../codescout/recon/e1.md"),
        ] {
            let f = behind(false).await;
            let r = f.t.repo.path();
            let e1 = read(r, &format!("{source}/e1.md"));
            std::fs::remove_file(r.join(source).join("e1.md")).unwrap();
            put(r, &format!("{real}/e1.md"), &e1);
            std::fs::create_dir_all(r.join(link)).unwrap();
            std::os::unix::fs::symlink(to, r.join(link).join("e1.md")).unwrap();
            assert_eq!(read(r, &format!("{link}/e1.md")), e1, "the link resolves");
            commit_all(r, "work: one copy is a link to the other");
            let out = run(r, &["--apply"]).await;
            assert_eq!(out.code, 2, "{link}: {}", out.stdout);
            assert!(
                out.stdout.contains("docs/boxes/codescout/recon/e1.md"),
                "{}",
                out.stdout
            );
            let at = r.join(real).join("e1.md");
            assert!(std::fs::symlink_metadata(&at).unwrap().is_file(), "{real}");
            assert_eq!(std::fs::read_to_string(&at).unwrap(), e1);
            assert!(!r.join(MOVES_FILE).exists());
        }
    }

    // mutation: a spelling of the help is not routed to the usage of `relayout`.
    #[test]
    fn every_spelling_of_the_help_prints_the_usage() {
        let f = target::tests::fixture(true, true, None);
        let root = f.t.repo.path();
        let forms: [(&str, Option<&str>, &[&str], bool); 4] = [
            ("relayout", None, &[], true),
            ("relayout", Some("--help"), &[], false),
            ("relayout", Some("--to"), &["dev", "-h"], false),
            ("help", Some("relayout"), &[], false),
        ];
        for (key, verb, rest, help) in forms {
            let args = BoxArgs {
                key: Some(key.to_string()),
                verb: verb.map(str::to_string),
                args: rest.iter().map(|s| s.to_string()).collect(),
                project: Some(root.to_path_buf()),
                json: false,
                help,
                root_form: false,
            };
            let out = super::super::evaluate(
                &args,
                root,
                chrono::NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
                Err("no binary in a unit test"),
            );
            assert_eq!(out.code, 0, "{key} {verb:?} {rest:?}: {}", out.stdout);
            assert!(
                out.stdout.contains(RELAYOUT_USAGE),
                "{key} {verb:?} {rest:?}: {}",
                out.stdout
            );
        }
        assert!(super::super::core::ROOT_HELP.contains("codescout box relayout"));
    }

    // mutation: `--to` loses its value, a second ref is taken, or an unknown flag is accepted.
    #[test]
    fn the_options_read_the_ref_and_the_flags() {
        let w = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let want = |to: &str, apply: bool| Options {
            to: Some(to.into()),
            apply,
            json: false,
            help: false,
        };
        assert_eq!(
            options(&w(&["--to", "dev", "--apply"])),
            Ok(want("dev", true))
        );
        assert_eq!(
            options(&w(&["--to=origin/dev"])),
            Ok(want("origin/dev", false))
        );
        assert_eq!(options(&w(&["dev"])), Ok(want("dev", false)));
        assert!(options(&w(&["--to"])).is_err());
        assert!(options(&w(&["--to", "--apply"])).is_err());
        assert!(options(&w(&["dev", "main"])).is_err());
        assert!(options(&w(&["--force"])).is_err());
        assert_eq!(options(&w(&[])), Ok(Options::default()));
    }
}
