//! `codescout box relayout [--to <ref>] [--apply] [--json]`: replay on this branch the collection
//! moves that `<ref>` recorded in `docs/boxes/moves.toml`, with the plan of `box mv`, so the branch
//! merges into `<ref>` with no layout conflict.
//!
//! The records are read in order, each against the layout the due moves before it leave, so a
//! chain (`a -> b`, then `b -> c`) replays in one run. A record is due when its source folder is
//! there and its destination is not, or holds none of the source's files (they move in one by
//! one). A file on both sides refuses the run. Any other record is skipped: its move is done here,
//! or its collection is not on this branch. The due test reads folders, never a record's id.
//!
//! Citations are rewritten only in the files this branch changed since its merge base with
//! `<ref>`, and in the moved collection: a file the branch did not touch merges to `<ref>`'s
//! version, which `<ref>` already rewrote. What `box mv` lists by hand is listed, never refused.
//!
//! `--apply` takes the project write lock, refuses while a path it writes holds uncommitted
//! changes, runs each due move, writes `<ref>`'s map byte for byte, commits nothing and prints the
//! commit line. It never appends a record. `box mv`'s limit (the tip of the target) is not read.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::json;

use super::migrate::{
    commit_line_for, dirty_paths, fields, git, lock, named, refresh_derived, refused, Touched,
};
use super::moves::{self, MoveRecord, MOVES_FILE};
use super::mv::{self, files_below, plan_scoped, Plan};
use super::target::resolve_target;
use super::{BoxArgs, Evaluated};
use crate::cli::hot_view::{one_line, Outcome};
use crate::librarian::lifecycle::address::{parse_target, Address, Target};
use crate::util::text::shell_quote;

/// The usage of `codescout box relayout`, the answer of every spelling of its help.
pub const RELAYOUT_USAGE: &str = concat!(
    "codescout box relayout [--to <ref>] [--apply] [--json]\n",
    "  Replay on this branch the collection moves <ref> recorded in docs/boxes/moves.toml, as box mv\n",
    "  makes them, so the branch merges into <ref> with no layout conflict. <ref> defaults to the\n",
    "  target branch (codescout box target).\n",
    "  A record is due when its collection is here and its destination is not, or holds none of its\n",
    "  files (they move in one by one; a file on both sides is refused and named). Records are read\n",
    "  in order, so a chain of moves replays in one run. Any other record is skipped.\n",
    "  Citations are rewritten only in the files this branch changed since its merge base with\n",
    "  <ref>, and in the moved collections. What box mv lists by hand is listed, never refused.\n",
    "  A dry run (the default) lists the due moves and writes nothing. --apply moves them, writes\n",
    "  <ref>'s moves.toml, commits nothing and prints the commit line.\n",
    "  Refused: a moves.toml at <ref> that does not parse, and (--apply) a path it writes that holds\n",
    "  uncommitted changes.\n",
    "  --json  {\"ref\", \"due\": [{\"id\", \"from\", \"to\"}], \"skipped\", \"rewrites\" (files),\n",
    "          \"by_hand\": [[path, line or null]], \"applied\", \"commit\"}\n",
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

/// The folders of the checkout as the due moves before a record leave them: the files of a folder
/// are read from the disk the first time it is asked for.
struct Layout<'a> {
    root: &'a Path,
    folders: BTreeMap<String, Option<BTreeSet<String>>>,
}

impl Layout<'_> {
    /// The files below `dir` (relative to it), or `None` when the folder is not there.
    fn files(&mut self, dir: &str) -> Option<BTreeSet<String>> {
        let root = self.root;
        self.folders
            .entry(dir.to_string())
            .or_insert_with(|| {
                let path = root.join(dir);
                path.is_dir()
                    .then(|| files_below(&path).into_iter().collect())
            })
            .clone()
    }
}

/// The records of `recs` that are due in the checkout `root`, in order, and how many are skipped;
/// or the refusal of a record that is no address, or of files on both sides of a move. Each record
/// is read against the layout the due moves before it leave.
fn due_moves(root: &Path, recs: &[MoveRecord], rref: &str) -> Result<(Vec<Due>, usize), String> {
    let mut layout = Layout {
        root,
        folders: BTreeMap::new(),
    };
    let mut changed: BTreeSet<String> = BTreeSet::new();
    let (mut due, mut skipped, mut both) = (Vec::new(), 0, Vec::new());
    for rec in recs {
        let (from, to) = (address(&rec.from, rref)?, address(&rec.to, rref)?);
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
                .intersection(there)
                .map(|f| format!("{to_dir}/{f}"))
                .collect();
            if !shared.is_empty() {
                both.extend(shared);
                continue;
            }
        }
        let chained = changed.contains(&from_dir) || changed.contains(&to_dir);
        let mut merged = there.clone().unwrap_or_default();
        merged.extend(source);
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

/// The plan of the due move `d` as the checkout stands now: it reads for a mention the files of
/// `changed` and the files of the collection.
fn plan_of(root: &Path, changed: &BTreeSet<String>, d: &Due) -> Result<Plan, String> {
    let dir = d.from.dir();
    let mut scope = changed.clone();
    scope.extend(
        files_below(&root.join(&dir))
            .into_iter()
            .map(|f| format!("{dir}/{f}")),
    );
    plan_scoped(root, &d.rec.from, &d.rec.to, Some(&scope))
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
    // A map that does not parse is refused: read as empty, it would say nothing is due.
    let recs = match moves::moves_at(root, &rref) {
        Ok(recs) => recs,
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
    let (due, skipped) = match due_moves(root, &recs, &rref) {
        Ok(found) => found,
        Err(why) => return super::not_done(json, &why),
    };
    // The plan of each move that no earlier move of the run changes; a chained move is planned
    // when the moves before it are applied.
    let mut steps: Vec<(&Due, Option<Plan>)> = Vec::new();
    for d in &due {
        if d.chained {
            steps.push((d, None));
            continue;
        }
        match plan_of(root, &changed, d) {
            Ok(plan) => steps.push((d, Some(plan))),
            Err(why) => return super::not_done(json, &why),
        }
    }
    if !opts.apply {
        return render(json, &rref, &steps, skipped, None);
    }
    let dirty = match dirty_paths(root) {
        Ok(dirty) => dirty,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
    let mut guarded = Touched::default();
    guarded.files.insert(MOVES_FILE.to_string());
    for (d, plan) in &steps {
        match plan {
            Some(plan) => guarded.extend(touched_by(plan)),
            None => {
                guarded.dirs.insert(d.from.dir());
                guarded.dirs.insert(d.to.dir());
            }
        }
    }
    let held_now = held(&dirty, &guarded);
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
    let text = match moves::map_text_at(root, &rref) {
        Ok(text) => text,
        Err(e) => return super::not_done(json, &one_line(&e)),
    };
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
    let mut done: Vec<(&Due, Option<Plan>)> = Vec::new();
    for (n, d) in due.iter().enumerate() {
        let plan = match plan_of(root, &changed, d) {
            Ok(plan) => plan,
            Err(why) => return stopped(json, n, due.len(), &why),
        };
        // A chained move's paths are known only now: they are held against the paths that were
        // dirty before the run.
        let held_late = held(&dirty, &touched_by(&plan));
        if !held_late.is_empty() {
            return stopped(
                json,
                n,
                due.len(),
                &format!(
                    "{} -> {}: {} path(s) it writes held uncommitted changes before the run: {}",
                    d.rec.from,
                    d.rec.to,
                    held_late.len(),
                    named(&held_late)
                ),
            );
        }
        if let Err(e) = mv::apply(root, &plan) {
            return stopped(
                json,
                n,
                due.len(),
                &format!("{} -> {}: {e:#}", d.rec.from, d.rec.to),
            );
        }
        touched.extend(touched_by(&plan));
        done.push((d, Some(plan)));
    }
    if let Some(text) = &text {
        if let Err(e) = std::fs::write(root.join(MOVES_FILE), text) {
            return stopped(
                json,
                due.len(),
                due.len(),
                &format!("cannot write {MOVES_FILE}: {e}"),
            );
        }
    }
    let derived = refresh_derived(root).await;
    let subject = format!("docs(boxes): relayout to {rref}'s layout");
    let message = format!(
        "git commit -m {} --",
        shell_quote(&subject).unwrap_or_else(|| "'docs(boxes): relayout'".to_string())
    );
    let commit = commit_line_for(root, &touched, &message, false);
    let applied = Applied {
        derived,
        commit: Some(commit),
    };
    render(json, &rref, &done, skipped, Some(applied))
}

/// What an apply did after the moves: the derived index and the commit line (`None`: nothing was
/// written).
struct Applied {
    derived: Option<String>,
    commit: Option<Result<String, String>>,
}

/// The failure of an apply that stopped after `applied` of `of` moves.
fn stopped(json: bool, applied: usize, of: usize, reason: &str) -> Outcome {
    let stdout = if json {
        format!(
            "{}\n",
            json!({"done": false, "failed": reason, "applied": applied, "due": of})
        )
    } else {
        format!(
            "failed: {reason}\n{applied} of {of} move(s) applied; what was written stays: commit it, \
             then run codescout box relayout again: it takes up where this run stopped\n"
        )
    };
    Outcome { code: 1, stdout }
}

/// A by-hand place as `[path, line]`: the line of a frontmatter, or null for a whole file.
fn place(at: &str, why: &str) -> serde_json::Value {
    if why == mv::IN_FRONTMATTER {
        if let Some((path, line)) = at.rsplit_once(':') {
            if let Ok(line) = line.parse::<u64>() {
                return json!([path, line]);
            }
        }
    }
    json!([at, null])
}

fn render(
    json: bool,
    rref: &str,
    steps: &[(&Due, Option<Plan>)],
    skipped: usize,
    applied: Option<Applied>,
) -> Outcome {
    let plans = || steps.iter().filter_map(|(_, plan)| plan.as_ref());
    let rewritten: BTreeSet<&str> = plans()
        .flat_map(|p| p.edits.iter().map(|e| e.rel.as_str()))
        .collect();
    let by_hand: BTreeSet<(String, String)> =
        plans().flat_map(|p| p.by_hand.iter().cloned()).collect();
    let commit = applied
        .as_ref()
        .and_then(|a| a.commit.as_ref())
        .map(|c| c.clone().unwrap_or_else(|why| format!("by hand: {why}")));
    if json {
        let v = json!({
            "ref": rref,
            "due": steps
                .iter()
                .map(|(d, _)| json!({"id": d.rec.id, "from": d.rec.from, "to": d.rec.to}))
                .collect::<Vec<_>>(),
            "skipped": skipped,
            "rewrites": rewritten.len(),
            "by_hand": by_hand.iter().map(|(at, why)| place(at, why)).collect::<Vec<_>>(),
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
    for (d, plan) in steps {
        let how = match plan {
            Some(p) => {
                let citations: usize = p.edits.iter().map(|e| e.count).sum();
                format!(
                    "{} file(s) rewritten ({citations} citation(s))",
                    p.edits.len()
                )
            }
            None => "planned once the move before it is applied".to_string(),
        };
        let into = if d.into_existing {
            "; into the folder there, file by file"
        } else {
            ""
        };
        out.push_str(&format!(
            "due {} -> {} ({}): {how}{into}\n",
            d.rec.from, d.rec.to, d.rec.id
        ));
    }
    for (at, why) in by_hand.iter().take(SHOWN) {
        out.push_str(&format!("by hand {at}: {why}\n"));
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

    /// A repository whose target `dev` ran `box mv runtime/recon codescout --apply` and committed
    /// it (with `chain`, then `box mv codescout/recon codescout/ops/recon --apply` too), with the
    /// checkout on `work`, cut from `dev` before the moves.
    async fn behind(chain: bool) -> target::tests::Fixture {
        let f = target::tests::fixture(true, true, None);
        let r = f.t.repo.path();
        // The write lock of a verb is no file of the history (a real project ignores it).
        put(r, ".git/info/exclude", "/.codescout/write.lock*\n");
        fill(r, false);
        commit_all(r, "layout");
        f.t.g(&["branch", "-f", "dev", "HEAD"]);
        f.t.g(&["branch", "work"]);
        f.t.g(&["checkout", "-q", "dev"]);
        let mut moves = vec![("runtime/recon", "codescout")];
        if chain {
            moves.push(("codescout/recon", "codescout/ops/recon"));
        }
        for (from, to) in moves {
            let words: Vec<String> = [from, to, "--apply"]
                .iter()
                .map(|w| w.to_string())
                .collect();
            let out = mv::mv(r, &words, false, false).await;
            assert_eq!(out.code, 0, "{from} -> {to}: {}", out.stdout);
            commit_all(r, &format!("docs(boxes): move {from} to {to}"));
        }
        f.t.g(&["checkout", "-q", "work"]);
        f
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
    // second move of the chain is skipped.
    #[tokio::test]
    async fn a_chain_of_moves_replays_in_one_run() {
        let f = behind(true).await;
        let r = f.t.repo.path();
        let out = run(r, &[]).await;
        assert_eq!(out.code, 0, "{}", out.stdout);
        assert!(
            out.stdout
                .contains("due codescout/recon -> codescout/ops/recon (",)
                && out
                    .stdout
                    .contains("planned once the move before it is applied"),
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
