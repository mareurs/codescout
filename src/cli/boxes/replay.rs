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
//! Citations are rewritten only in the files this branch changed since its merge base with
//! `<ref>`, and in the moved collections: any other file merges to `<ref>`'s version, which
//! `<ref>` already rewrote. Every move of the run reads the same files, at the place the moves
//! before it left them ([`Scope`]). What `box mv` lists by hand is listed, never refused.
//!
//! `--apply` takes the project write lock, refuses while a path it writes holds uncommitted
//! changes, runs each due move, writes `<ref>`'s map byte for byte, commits nothing and prints the
//! commit line. It never appends a record. `box mv`'s limit (the tip of the target) is not read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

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
    "  target branch (codescout box target).\n",
    "  A record this branch's own moves.toml holds at the same place is skipped. Any other record is\n",
    "  due when its collection is here and its destination is not, or holds none of its files (they\n",
    "  move in one by one; a file of the same bytes on both sides stays one; one of other bytes is\n",
    "  refused and named). Records are read in order, so a chain of moves replays in one run.\n",
    "  A box a move makes gets <ref>'s readme when <ref> has one.\n",
    "  Citations are rewritten only in the files this branch changed since its merge base with\n",
    "  <ref>, and in the moved collections. What box mv lists by hand is listed, never refused.\n",
    "  A dry run (the default) lists the due moves and their rewrites, and writes nothing. --apply\n",
    "  moves them, writes <ref>'s moves.toml, commits nothing and prints the commit line.\n",
    "  Refused: a moves.toml at <ref> that does not parse, and (--apply) a path it writes that holds\n",
    "  uncommitted changes.\n",
    "  --json  {\"ref\", \"due\": [{\"id\", \"from\", \"to\", \"chained\"}], \"skipped\", \"rewrites\" (files),\n",
    "          \"rewritten\": [[path, citations]], \"by_hand\": [[path, line or null]], \"applied\",\n",
    "          \"derived_index\", \"commit\"}\n",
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

/// The files this branch changed since its merge base with `rref`.
fn changed_since_base(root: &Path, rref: &str) -> anyhow::Result<BTreeSet<String>> {
    let base = git(root, &["merge-base", "HEAD", rref])?;
    let base = String::from_utf8_lossy(&base).trim().to_string();
    let diff = git(
        root,
        &[
            "diff",
            "--name-only",
            "-z",
            "--no-renames",
            &base,
            "HEAD",
            "--",
        ],
    )?;
    Ok(fields(&diff).into_iter().flatten().collect())
}

/// The files every plan of the run reads for a mention: the ones this branch changed and the ones
/// of the moved collections. Each is held by its path now, with its path before the run (two when
/// a move kept one of two identical files).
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
            let path = match path.strip_prefix(from).filter(|rest| rest.starts_with('/')) {
                Some(rest) => format!("{to}{rest}"),
                None => path,
            };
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

/// `codescout box relayout` in the checkout `root`, with the words after `relayout`.
pub(super) async fn relayout(root: &Path, words: &[String], help: bool, json: bool) -> Outcome {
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
    // One read of `<ref>`'s map: the records replayed are the records of the text written. A map
    // that does not parse is refused: read as empty, it would say nothing is due.
    let (text, recs) = match moves::map_at(root, &rref) {
        Ok(map) => map,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let ours = match moves::read_map(root) {
        Ok(ours) => ours,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let changed = match changed_since_base(root, &rref) {
        Ok(changed) => changed,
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
    let mut scope = Scope::new(
        changed
            .into_iter()
            .chain(due.iter().flat_map(|d| d.files.iter().cloned())),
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
        return render(json, &rref, &steps, skipped, None);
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
        return render(json, &rref, &[], skipped, Some(nothing));
    }
    let mut touched = Touched::default();
    touched.files.insert(MOVES_FILE.to_string());
    let mut done: Vec<(&Due, Option<Report>)> = Vec::new();
    let stop = |touched: &Touched, applied: usize, wrote: bool, reason: String| {
        let commit = wrote.then(|| commit_line(root, &rref, touched));
        stopped(json, applied, due.len(), &reason, commit)
    };
    for (n, d) in due.iter().enumerate() {
        let plan = match plan_of(root, &scope, d) {
            Ok(plan) => plan,
            Err(why) => return stop(&touched, n, n > 0, why),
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
            return stop(&touched, n, n > 0, why);
        }
        touched.extend(touched_by(&plan));
        if let Err(e) = mv::apply(root, &plan) {
            let why = format!("{} -> {}: {e:#}", d.rec.from, d.rec.to);
            return stop(&touched, n, true, why);
        }
        // A box the move makes gets `<ref>`'s readme when `<ref>` has one, so an edit `<ref>` made
        // to it after its move merges with no conflict.
        if let Some(readme) = &plan.box_made {
            if let Ok(bytes) = git(root, &["show", &format!("{rref}:{readme}")]) {
                if let Err(e) = std::fs::write(root.join(readme), bytes) {
                    let why = format!("cannot write {readme}: {e}");
                    return stop(&touched, n + 1, true, why);
                }
            }
        }
        done.push((d, Some(scope.report(&plan))));
        scope.follow(&plan.from.dir(), &plan.to.dir());
        if let Some((from, to)) = &plan.state {
            scope.follow(from, to);
        }
    }
    if let Some(text) = &text {
        if let Err(e) = std::fs::write(root.join(MOVES_FILE), text) {
            let why = format!("cannot write {MOVES_FILE}: {e}");
            return stop(&touched, due.len(), !due.is_empty(), why);
        }
    }
    let derived = refresh_derived(root).await;
    let applied = Applied {
        derived,
        commit: Some(commit_line(root, &rref, &touched)),
    };
    render(json, &rref, &done, skipped, Some(applied))
}

/// What an apply did after the moves: the derived index and the commit line (`None`: nothing was
/// written).
struct Applied {
    derived: Option<String>,
    commit: Option<Result<String, String>>,
}

/// The failure of an apply that stopped after `applied` of `of` moves, with the commit line of
/// what it wrote (`None`: it wrote nothing).
fn stopped(
    json: bool,
    applied: usize,
    of: usize,
    reason: &str,
    commit: Option<Result<String, String>>,
) -> Outcome {
    let commit = commit.map(|c| c.unwrap_or_else(|why| format!("by hand: {why}")));
    let stdout = if json {
        format!(
            "{}\n",
            json!({"done": false, "failed": reason, "applied": applied, "due": of, "commit": commit})
        )
    } else {
        let mut out = format!("failed: {reason}\n{applied} of {of} move(s) applied");
        match &commit {
            Some(line) => out.push_str(&format!(
                "; what was written stays: commit it, then run codescout box relayout again, which \
                 takes up where this run stopped\ncommit: {line}\n"
            )),
            None => out.push_str("; nothing was written\n"),
        }
        out
    };
    Outcome { code: 1, stdout }
}

fn render(
    json: bool,
    rref: &str,
    steps: &[(&Due, Option<Report>)],
    skipped: usize,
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
        "relayout to {rref}: {} move(s) due, {skipped} skipped\n",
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
    for (path, line, why) in by_hand.iter().take(SHOWN) {
        let line = line.map_or_else(String::new, |n| format!(":{n}"));
        out.push_str(&format!("by hand {path}{line}: {why}\n"));
    }
    if by_hand.len() > SHOWN {
        out.push_str(&format!(
            "by hand and {} more; --json lists them all\n",
            by_hand.len() - SHOWN
        ));
    }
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
            s.starts_with("relayout to dev: 1 move(s) due, 0 skipped\n"),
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
    // nothing.
    #[test]
    fn a_stopped_run_prints_the_commit_line_of_what_it_wrote() {
        let line = "git ls-files -z -dmo --exclude-standard -- a | xargs -0 git add -- && git commit -m x -- a";
        let out = stopped(false, 1, 2, "a -> b: boom", Some(Ok(line.to_string())));
        assert_eq!(out.code, 1);
        assert!(
            out.stdout.starts_with("failed: a -> b: boom\n1 of 2"),
            "{}",
            out.stdout
        );
        assert!(
            out.stdout.contains(&format!("\ncommit: {line}\n")),
            "{}",
            out.stdout
        );
        let out = stopped(true, 1, 2, "boom", Some(Ok(line.to_string())));
        assert_eq!(parse(&out)["commit"], line);
        let out = stopped(false, 0, 2, "boom", None);
        assert!(!out.stdout.contains("commit:"), "{}", out.stdout);
        assert!(out.stdout.contains("nothing was written"), "{}", out.stdout);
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

    // mutation: a move reads the files of its own collection only, so a line of an entry the
    // branch never touched gets one of `<ref>`'s two rewrites, and the merge conflicts on it.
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
